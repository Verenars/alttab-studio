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
            app_actions::request_quit(self.mtm, &app, &name, key == Key::ForceQuit);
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
        let Some(entry) = session.deck.current() else {
            return;
        };
        let manage = session.can_manage() && !entry.hidden && session.permits(entry.window.pid);
        if action == Action::Raise && manage && session.pending_minimized(entry) {
            self.resolve_minimized(entry.clone(), session.reverse_minimized());
            return;
        }
        let exact = session.needs_exact_focus(entry.window.pid);
        self.perform(entry, action, manage, exact);
    }

    /// A rapid Option release may precede the first AX result. Resolve just
    /// this application, off the main thread, before falling back to Dock reopen.
    fn resolve_minimized(&self, placeholder: Entry, reverse: bool) {
        let requested = generation();
        self.actions.exec_async(move || {
            if requested != generation() {
                return;
            }
            let pid = placeholder.window.pid;
            let mut choices = Vec::new();
            if permissions::check_action(pid)
                && let Ok(windows) = accessibility::windows(pid)
            {
                for window in windows.into_iter().filter(|w| w.minimized) {
                    choices.push(minimized_entry(
                        pid,
                        &placeholder.window.app,
                        window,
                        placeholder.screen,
                    ));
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
                    }
                    .unwrap_or(&placeholder);
                    app.perform(entry, Action::Raise, true, true);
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
            if action == Action::Raise && generation() != requested {
                return;
            }
            if let Err(message) =
                accessibility::perform(w.pid, &w.title, w.bounds, minimized, action)
            {
                eprintln!("AX {action:?} {message}");
                if action != Action::Raise || minimized {
                    DispatchQueue::main().exec_async(move || {
                        if let Some(mtm) = MainThreadMarker::new() {
                            dialogs::alert(mtm, "Pencere değiştirilemedi", &message);
                        }
                    });
                }
            } else if trace {
                eprintln!("AX {action:?} ok");
            }
        });
    }
}
