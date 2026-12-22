//! A switch starts with a fresh session. It ends on release, on cancellation or
//! when the user turns to something else. Even an unrevealed panel must
//! relinquish its focus.

use super::{Controller, advance_generation, render, update};
use crate::{
    keys::Key,
    session::{Repeat, Request, Session},
};
use alttab_macos::{accessibility::Action, focus, hotkeys::Event, preferences, preview};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags, NSModalPanelRunLoopMode};
use objc2_foundation::{NSDefaultRunLoopMode, NSRunLoop, NSTimer};
use std::{
    ptr::NonNull,
    time::{Duration, Instant},
};

/// Starting to watch for clicks can take some milliseconds. Do not spend them
/// on a quick switch.
const WATCHED_AFTER: Duration = Duration::from_millis(200);

pub(super) fn hotkey(event: Event) {
    match event {
        Event::Pressed(step) => shortcut(step),
        Event::Released => update(|app| {
            if let Some(session) = &mut app.active {
                session.repeat = None;
            }
        }),
    }
}

pub(super) fn shortcut(step: i32) {
    update(|app| {
        let direction = step.signum() as isize;
        if app.active.is_some() {
            app.key(Key::Next(direction));
        } else if let Err(error) = app.begin(step) {
            eprintln!("{error}");
        }
        if let Some(session) = app.active.as_mut().filter(|s| s.holding) {
            let (delay, interval) = preferences::key_repeat();
            session.repeat = Repeat::new(direction, Instant::now(), delay, interval);
        }
    });
}

pub(crate) fn dismiss() {
    update(|app| app.finish(None));
}

/// Dismiss the panel when the user turns to something else. If macOS or another
/// application moved the focus by itself, take the keyboard back instead.
pub(crate) fn lost_focus() {
    update(|app| {
        let Some(session) = &app.active else {
            return;
        };
        let stays = session.outlasts_focus(Instant::now());
        if app.trace {
            eprintln!("focus lost stays={stays}");
        }
        if stays {
            DispatchQueue::main().exec_async(|| update(|app| app.focus_panel()));
        } else {
            app.finish(None);
        }
    });
}

/// Without regard to the focus, only this shows that the user is done with the
/// panel. The press can be over before macOS moves the focus.
fn clicked_elsewhere() {
    update(|app| {
        if app.trace {
            eprintln!("click elsewhere");
        }
        app.finish(None);
    });
}

pub(crate) fn ensure_panel_focus() {
    update(|app| {
        if app.active.as_ref().is_some_and(|s| !s.holding) {
            app.focus_panel();
        }
    });
}

fn option_held() -> bool {
    NSEvent::modifierFlags_class().contains(Flags::Option)
}

/// Exists only for a held shortcut. It repeats the shortcut and covers a key-up
/// missed during focus transfer. FlagsChanged normally finishes immediately.
fn holding_timer() -> Retained<NSTimer> {
    let block = RcBlock::new(|_: NonNull<NSTimer>| {
        let held = option_held();
        update(|app| if held { app.hold() } else { app.release() });
    });
    // SAFETY: The copied static block and the timer stay on the main run loop.
    // Controller::finish invalidates the timer on every session exit. AppKit and
    // Foundation export the immutable mode names.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(0.016, true, &block);
        // Our own dialogs run a modal loop. A mouse button being tracked must
        // still finish its click, so event tracking stays excluded.
        for mode in [NSDefaultRunLoopMode, NSModalPanelRunLoopMode] {
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, mode);
        }
        timer
    }
}

impl Controller {
    pub(super) fn focus_panel(&self) {
        if self.active.as_ref().is_some_and(|s| s.shown && !s.choosing) {
            self.panel.ensure_focus();
        }
    }

    /// A click in another application dismisses the panel even if a loss of
    /// focus does not.
    pub(super) fn watch_clicks(&mut self) {
        if self.clicks.is_none() {
            self.clicks = focus::observe_clicks(self.mtm, clicked_elsewhere);
        }
    }

    /// Runs again and again while Option is held.
    fn hold(&mut self) {
        let now = Instant::now();
        let lasts = |session: &Session| now.duration_since(session.began) > WATCHED_AFTER;
        if self.active.as_ref().is_some_and(lasts) {
            self.watch_clicks();
        }
        if let Some(session) = &mut self.active
            && let Some(repeat) = &mut session.repeat
            && repeat.due(now)
        {
            let direction = repeat.direction;
            self.key(Key::Glide(direction));
        }
    }

    /// Releasing Option opens the highlighted window. Straight after ⌥S it
    /// frees both hands for typing instead, and the panel stays open.
    pub(super) fn release(&mut self) {
        let Some(session) = self.active.as_mut().filter(|s| s.holding) else {
            return;
        };
        if !session.awaits_query() {
            self.finish(Some(Action::Raise));
            return;
        }
        session.holding = false;
        session.repeat = None;
        self.stop_timer();
        self.render();
    }

    fn stop_timer(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
        }
    }

    pub(super) fn begin(&mut self, step: i32) -> Result<(), String> {
        let began = Instant::now();
        let generation = advance_generation();
        self.settling = None;
        let prepare = self.panel.can_prepare() && (step == 0 || option_held());
        let started = Session::start(
            self.mtm,
            Request {
                generation,
                step,
                external: self.external,
                began,
                trace: self.trace,
            },
            &mut self.history,
            prepare.then_some(|| self.panel.prepare()),
        );
        let mut session = match started {
            Ok(session) => session,
            Err(message) => {
                self.panel.hide();
                return Err(message);
            }
        };
        session.opening.mark("preferences");
        self.sync_same_app(session.ax);
        self.active = Some(session);
        // Option may have been released while the snapshot was in flight.
        if step != 0 && !option_held() {
            self.finish(Some(Action::Raise));
            return Ok(());
        }
        self.render();
        if let Some(session) = &self.active {
            render::load_metadata(session, self.mtm);
        }
        if step != 0 {
            self.timer = Some(holding_timer());
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, action: Option<Action>) {
        let Some(session) = self.active.take() else {
            return;
        };
        self.clicks = None;
        let finished = advance_generation();
        let chosen = action.is_some() && session.deck.current().is_some();
        self.idle = (!chosen).then_some(finished);
        self.stop_timer();
        if session.preview_enabled {
            preview::cancel();
        }
        self.panel.hide();
        if self.trace {
            eprintln!(
                "finish {action:?} cursor={} held={:?}",
                session.deck.cursor(),
                session.began.elapsed()
            );
        }
        if let Some(action) = action {
            self.commit(session, action);
        }
        if self.icons.needs_refresh() {
            render::refresh_icons(finished);
        }
    }
}
