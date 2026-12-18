//! A switch starts with a fresh session and ends on release, cancellation
//! or loss of focus. Even an unrevealed panel must relinquish its focus.

use super::{Controller, advance_generation, render, update};
use crate::{keys::Key, session::Session};
use alttab_macos::{accessibility::Action, preferences::OptionKey as Pref, preview};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags};
use objc2_foundation::NSTimer;
use std::{ptr::NonNull, time::Instant};

pub(super) fn shortcut(step: i32) {
    update(|app| {
        if app.active.is_some() {
            app.key(Key::Next(step.signum() as isize));
        } else if let Err(error) = app.begin(step) {
            eprintln!("{error}");
        }
    });
}

pub(crate) fn lost_focus() {
    update(|app| app.finish(None));
}

pub(crate) fn ensure_panel_focus() {
    update(|app| {
        if app.active.as_ref().is_some_and(|s| !s.holding && s.shown) {
            app.panel.ensure_focus();
        }
    });
}

fn option_held() -> bool {
    NSEvent::modifierFlags_class().contains(Flags::Option)
}

/// FlagsChanged normally finishes immediately. This watchdog covers a key-up
/// missed during focus transfer and exists only for a held shortcut.
fn release_timer() -> Retained<NSTimer> {
    let block = RcBlock::new(|_: NonNull<NSTimer>| {
        if !option_held() {
            update(|app| app.finish(Some(Action::Raise)));
        }
    });
    // SAFETY: NSTimer copies this static block and invokes it on the main run
    // loop. Controller::finish invalidates the timer on every session exit.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.016, true, &block) }
}

impl Controller {
    pub(super) fn begin(&mut self, step: i32) -> Result<(), String> {
        let began = Instant::now();
        let generation = advance_generation();
        let prepare = self.panel.can_prepare() && (step == 0 || option_held());
        let started = Session::start(
            self.mtm,
            generation,
            step,
            &mut self.history,
            self.trace,
            began,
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
        // Permissions may change while the app is running.
        let _ = self
            .shortcuts
            .set_same_app_enabled(session.ax && !Pref::DisableSameApp.enabled());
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
            self.timer = Some(release_timer());
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, action: Option<Action>) {
        let Some(session) = self.active.take() else {
            return;
        };
        let finished = advance_generation();
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
        }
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
            self.commit(&session, action);
        }
        if self.icons.needs_refresh() {
            render::refresh_icons(finished);
        }
    }
}
