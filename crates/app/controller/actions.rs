//! Commit the chosen entry only after dismissal. LaunchServices and AppKit
//! run on the main thread. AX requests for one application run in order.

use super::{
    Controller, generation, tracking, update,
    withdrawal::{Request, recheck},
};
use crate::{
    keys::Key,
    session::{Session, ask},
    ui::{app_actions, dialogs},
};
use alttab_core::{Entry, State, Window};
use alttab_macos::{
    accessibility::{self, Action, Arrival},
    permissions,
};
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use std::time::Duration;

/// Waits before each check that a window on another desktop came forward. The
/// first one lets the application become active. The change of desktop begins
/// about 100 ms after a request.
const ARRIVAL: &[Duration] = &[
    Duration::from_millis(50),
    Duration::from_millis(200),
    Duration::from_millis(350),
    Duration::from_millis(600),
];

const PERMISSION_MISSING: &str = "Bu uygulama için pencere denetimi izni gerekiyor.";

impl Controller {
    pub(super) fn application_action(&mut self, key: Key) {
        let Some(entry) = self.active.as_ref().and_then(|s| s.deck.current()) else {
            return;
        };
        let pid = entry.window.pid;
        let name = entry.window.app.clone();
        let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
            return self.finish(None);
        };
        let request = match key {
            Key::Hide if !app.isHidden() => {
                // hide() can report failure for an application that does hide.
                // The recheck finds out.
                app.hide();
                Request::Hide
            }
            Key::Quit if app_actions::can_quit(&app) => {
                if !app.terminate() {
                    self.finish(None);
                    return app_actions::report_refusal(self.mtm);
                }
                Request::Quit
            }
            // These bring up another window, which the panel must not cover.
            Key::Hide => {
                self.finish(None);
                return app_actions::show(self.mtm, &app);
            }
            Key::Quit => {
                self.finish(None);
                return app_actions::refuse_quit(self.mtm);
            }
            Key::ForceQuit => {
                self.finish(None);
                return app_actions::confirm_force_quit(self.mtm, app, &name);
            }
            _ => return,
        };
        if self.trace {
            eprintln!("application {request:?} pid={pid}");
        }
        if let Some(cards) = self.withdraw(request, pid, |_, entry| entry.window.pid == pid) {
            recheck(cards);
        }
    }

    pub(super) fn window_action(&mut self, key: Key) {
        let Some(session) = &self.active else {
            return;
        };
        let Some(entry) = session.deck.current() else {
            return;
        };
        let minimized = entry.state == State::Minimized;
        if !entry.manageable() || (minimized && matches!(key, Key::FullScreen | Key::Zoom)) {
            return;
        }
        if !permissions::check_action(entry.window.pid) {
            let name = entry.window.app.clone();
            self.finish(None);
            dialogs::guide(self.mtm, Some(&name));
            return;
        }
        if !session.permits(entry.window.pid) {
            self.finish(None);
            dialogs::alert(
                self.mtm,
                "İzin güncellendi",
                "Doğru pencereyi seçmek için paneli yeniden açın.",
            );
            return;
        }
        if !session.can_manage() {
            self.finish(None);
            dialogs::alert(
                self.mtm,
                "Önce bir pencere seçin",
                "Pencere işlemleri için menü çubuğundaki “Uygulamaya göre grupla” ayarını kapatın.",
            );
            return;
        }
        let action = match key {
            Key::Close => Action::Close,
            Key::Minimize if !minimized => Action::Minimize,
            // The result of these is a window the user wants to see.
            Key::Minimize => return self.finish(Some(Action::Raise)),
            Key::FullScreen => return self.finish(Some(Action::ToggleFullScreen)),
            Key::Zoom => return self.finish(Some(Action::ToggleZoom)),
            _ => return,
        };
        let entry = entry.clone();
        let index = session
            .deck
            .selected()
            .and_then(|position| session.deck.matches().get(position))
            .copied();
        let cards = self.withdraw(Request::Window, entry.window.pid, |i, _| Some(i) == index);
        self.dispatch_ax(&entry, action, move || {
            if let Some(cards) = cards {
                recheck(cards);
            }
        });
    }

    pub(super) fn commit(&mut self, session: Session, action: Action) {
        if action == Action::Raise
            && let Some(pid) = session.pending()
        {
            return self.settle(session, pid);
        }
        let Some(entry) = session.deck.current() else {
            return;
        };
        let manage = session.can_manage() && session.permits(entry.window.pid);
        let exact = session.needs_exact_focus(entry.window.pid);
        self.perform(entry, action, manage, exact);
    }

    /// A rapid Option release may precede the first AX result. Ask just the
    /// highlighted application, off the main thread. Its answer can take the
    /// card out, and the one that moves up may have to be asked in turn.
    /// Without a card, never send a Dock reopen event (it could create a new
    /// document).
    fn settle(&mut self, mut session: Session, pid: i32) {
        let requested = generation();
        let reach = session.reach();
        let include_windowless = session.include_windowless;
        session.previews.clear();
        self.settling = Some(session);
        self.queue(pid).exec_async(move || {
            if requested != generation() {
                return;
            }
            let answer = ask(pid, reach, include_windowless);
            DispatchQueue::main().exec_async(move || {
                if requested != generation() {
                    return;
                }
                update(|app| {
                    if let Some(mut session) = app.settling.take() {
                        if app.trace {
                            eprintln!("settle pid={pid} answered={}", answer.is_some());
                        }
                        session.settle(pid, answer, &app.history);
                        app.commit(session, Action::Raise);
                    }
                });
            });
        });
    }

    fn perform(&mut self, entry: &Entry, action: Action, manage: bool, exact: bool) {
        if action == Action::Raise {
            if entry.state == State::Away && manage {
                return self.reveal(entry.clone());
            }
            self.activate(entry);
        }
        let exact = exact || entry.state == State::Minimized;
        if manage && entry.manageable() && (action != Action::Raise || exact) {
            self.dispatch_ax(entry, action, || ());
        }
    }

    fn activate(&mut self, entry: &Entry) {
        let pid = entry.window.pid;
        let Some(target) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        else {
            return;
        };
        if target.isHidden() {
            target.unhide();
        }
        // LaunchServices sends the running app a reopen event, like clicking
        // its Dock icon. AX, when available, targets the exact minimized window.
        let ok = if entry.state == State::Windowless
            && let Some(url) = target.bundleURL()
        {
            NSWorkspace::sharedWorkspace().openURL(&url)
        } else {
            target.activateWithOptions(NSApplicationActivationOptions::empty())
        };
        if self.trace {
            eprintln!("activate pid={pid} accepted={ok}");
        }
        if ok {
            tracking::switched();
            self.history.selected(entry);
        }
    }

    /// macOS can show the desktop of an application's main window as soon as the
    /// application becomes active. Choose that window first, then make sure that
    /// no sibling on this desktop came forward instead.
    fn reveal(&mut self, entry: Entry) {
        let requested = generation();
        let trace = self.trace;
        self.queue(entry.window.pid).exec_async(move || {
            if generation() != requested {
                return;
            }
            let permitted = permissions::check_action(entry.window.pid);
            let chosen = if permitted {
                accessibility::reveal(&entry.window)
            } else {
                Err(PERMISSION_MISSING.into())
            };
            if trace || chosen.is_err() {
                eprintln!("AX Reveal {}", chosen.as_ref().err().map_or("ok", |e| e));
            }
            DispatchQueue::main().exec_async(move || {
                if generation() == requested {
                    update(|app| {
                        app.activate(&entry);
                        if permitted {
                            let queue = app.queue(entry.window.pid).clone();
                            follow(queue, entry.window, requested, trace, ARRIVAL);
                        }
                    });
                }
            });
        });
    }

    /// An application can be busy with a window that is closing or on its way
    /// out of the Dock. Its next request has to wait for that, but no request
    /// to another application does.
    fn queue(&mut self, pid: i32) -> &DispatchRetained<DispatchQueue> {
        const LABEL: &str = "com.local.alttabstudio.requests";
        self.queues
            .entry(pid)
            .or_insert_with(|| DispatchQueue::new(LABEL, DispatchQueueAttr::SERIAL))
    }

    /// A stalled target or a Dock restore animation must not stall AppKit.
    /// Do not replay a pending raise over a newer switch. `done` runs on the
    /// queue once the target has accepted the request.
    fn dispatch_ax(&mut self, entry: &Entry, action: Action, done: impl FnOnce() + Send + 'static) {
        let minimized = entry.state == State::Minimized;
        let w = entry.window.clone();
        let trace = self.trace;
        let requested = generation();
        self.queue(w.pid).exec_async(move || {
            let current = move || generation() == requested;
            if action == Action::Raise && !current() {
                return;
            }
            // Permissions may have changed while another request was running.
            let result = if permissions::check_action(w.pid) {
                accessibility::perform(&w, minimized, action, current)
            } else {
                Err(PERMISSION_MISSING.into())
            };
            if let Err(message) = result {
                eprintln!("AX {action:?} {message}");
                if action != Action::Raise || minimized {
                    DispatchQueue::main().exec_async(move || {
                        update(|app| app.report(requested, &message));
                    });
                }
            } else {
                if trace && (action != Action::Raise || current()) {
                    eprintln!("AX {action:?} ok");
                }
                done();
            }
        });
    }

    /// Tell the user about a failed request. The dialog takes the keyboard, so
    /// it must not appear over a newer switch or panel.
    fn report(&mut self, requested: u64, message: &str) {
        let now = generation();
        if now == requested || Some(now) == self.idle {
            self.finish(None);
            dialogs::alert(self.mtm, "Pencere değiştirilemedi", message);
        }
    }
}

/// Check after each wait whether a window on another desktop came forward, and
/// ask for it again if it did not. A newer switch ends this.
fn follow(
    queue: DispatchRetained<DispatchQueue>,
    window: Window,
    requested: u64,
    trace: bool,
    waits: &'static [Duration],
) {
    let Some((&wait, rest)) = waits.split_first() else {
        return;
    };
    let next = queue.clone();
    tracking::run_later(&queue, wait, move || {
        if generation() != requested {
            return;
        }
        let arrival = accessibility::insist(&window);
        if trace {
            eprintln!("AX Arrival {arrival:?}");
        }
        match arrival {
            Ok(Arrival::Settled) => {}
            Err(message) if rest.is_empty() => eprintln!("AX Arrival {message}"),
            _ => follow(next, window, requested, trace, rest),
        }
    });
}
