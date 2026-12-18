//! Commit the chosen entry only after dismissal. LaunchServices and AppKit
//! run on the main thread. AX requests run in order on the actions queue.

use super::{Controller, generation, update};
use crate::{
    keys::Key,
    session::{Session, minimized_entry},
    ui::{app_actions, dialogs},
};
use alttab_core::Entry;
use alttab_macos::{
    accessibility::{self, Action},
    permissions,
};
use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};

impl Controller {
    pub(super) fn application_action(&mut self, key: Key) {
        if !matches!(key, Key::Hide | Key::Quit | Key::ForceQuit) {
            return;
        }
        let Some(entry) = self.active.as_ref().and_then(|s| s.deck.current()) else {
            return;
        };
        let pid = entry.window.pid;
        let name = entry.window.app.clone();
        self.finish(None);
        let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
            return;
        };
        if key == Key::Hide {
            app_actions::toggle_hidden(self.mtm, &app);
        } else {
            let mtm = self.mtm;
            super::after_update(move || {
                app_actions::request_quit(mtm, &app, &name, key == Key::ForceQuit);
            });
        }
    }

    pub(super) fn window_action(&mut self, key: Key) {
        let Some(session) = &self.active else {
            return;
        };
        let Some(entry) = session.deck.current() else {
            return;
        };
        if entry.hidden
            || entry.app_only()
            || (entry.minimized && matches!(key, Key::FullScreen | Key::Zoom))
        {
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
            Key::Minimize if entry.minimized => Action::Raise,
            Key::Minimize => Action::Minimize,
            Key::FullScreen => Action::ToggleFullScreen,
            Key::Zoom => Action::ToggleZoom,
            _ => return,
        };
        self.finish(Some(action));
    }

    pub(super) fn commit(&mut self, session: &Session, action: Action) {
        if action == Action::Raise
            && let Some(pid) = session.pending_minimized()
        {
            self.resolve_minimized(
                pid,
                session.deck.current().cloned(),
                session.reverse_minimized(),
            );
            return;
        }
        let Some(entry) = session.deck.current() else {
            return;
        };
        let manage = session.can_manage() && !entry.hidden && session.permits(entry.window.pid);
        let exact = session.needs_exact_focus(entry.window.pid);
        self.perform(entry, action, manage, exact);
    }

    /// A rapid Option release may precede the first AX result. Resolve just
    /// this application off the main thread. Without a selected card, never
    /// send a Dock reopen event on failure (it could create a new document).
    fn resolve_minimized(&self, pid: i32, fallback: Option<Entry>, reverse: bool) {
        let requested = generation();
        self.actions.exec_async(move || {
            if requested != generation() {
                return;
            }
            let mut choices = Vec::new();
            if permissions::check_action(pid)
                && let Ok(windows) = accessibility::windows(pid)
            {
                let (name, screen) = fallback
                    .as_ref()
                    .map_or(("", 0), |entry| (entry.window.app.as_str(), entry.screen));
                for window in windows.into_iter().filter(|w| w.minimized) {
                    choices.push(minimized_entry(pid, name, window, screen));
                }
            }
            DispatchQueue::main().exec_async(move || {
                if requested != generation() {
                    return;
                }
                update(|app| {
                    app.history.rank_minimized(&mut choices);
                    let entry = if reverse {
                        choices.last()
                    } else {
                        choices.first()
                    };
                    if let Some(entry) = entry.or(fallback.as_ref()) {
                        app.perform(entry, Action::Raise, true, true);
                    }
                });
            });
        });
    }

    fn perform(&mut self, entry: &Entry, action: Action, manage: bool, exact: bool) {
        let w = &entry.window;
        let Some(target) = NSRunningApplication::runningApplicationWithProcessIdentifier(w.pid)
        else {
            return;
        };
        if action == Action::Raise {
            if target.isHidden() {
                target.unhide();
            }
            // LaunchServices sends the running app a reopen event, like clicking
            // its Dock icon. AX, when available, targets the exact minimized window.
            let ok = if entry.app_only()
                && let Some(url) = target.bundleURL()
            {
                NSWorkspace::sharedWorkspace().openURL(&url)
            } else {
                target.activateWithOptions(NSApplicationActivationOptions::empty())
            };
            if self.trace {
                eprintln!("activate pid={} accepted={ok}", w.pid);
            }
            if ok {
                self.history.selected(entry);
            }
        }
        if manage && !entry.app_only() && (action != Action::Raise || entry.minimized || exact) {
            self.dispatch_ax(entry, action);
        }
    }

    /// A stalled target or a Dock restore animation must not stall AppKit.
    /// Do not replay a pending raise over a newer switch.
    fn dispatch_ax(&self, entry: &Entry, action: Action) {
        let minimized = entry.minimized;
        let w = entry.window.clone();
        let trace = self.trace;
        let requested = generation();
        self.actions.exec_async(move || {
            let current = move || generation() == requested;
            if action == Action::Raise && !current() {
                return;
            }
            // Permissions may have changed while another request was running.
            let result = if permissions::check_action(w.pid) {
                accessibility::perform(&w, minimized, action, current)
            } else {
                Err("Bu uygulama için pencere denetimi izni gerekiyor.".into())
            };
            if let Err(message) = result {
                eprintln!("AX {action:?} {message}");
                if action != Action::Raise || minimized {
                    DispatchQueue::main().exec_async(move || {
                        // A modal from a previous switch would steal key focus.
                        if current()
                            && let Some(mtm) = MainThreadMarker::new()
                        {
                            dialogs::alert(mtm, "Pencere değiştirilemedi", &message);
                        }
                    });
                }
            } else if trace && (action != Action::Raise || current()) {
                eprintln!("AX {action:?} ok");
            }
        });
    }
}
