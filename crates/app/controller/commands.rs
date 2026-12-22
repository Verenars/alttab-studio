//! Status menu actions. Only explicit user commands may request permission.

use super::{Controller, tracking, update};
use crate::ui::{dialogs, menu::Command};
use alttab_macos::{
    accessibility, catalog,
    permissions::Scope,
    preferences::{self, OptionKey as Pref},
};
use objc2_app_kit::NSApplication;

pub(crate) fn sync_shortcuts(ax: bool) -> bool {
    update(|app| {
        app.sync_same_app(ax);
        app.shortcuts.same_app_available()
    })
}

pub(crate) fn command(command: Command) {
    update(|app| app.run_command(command));
}

impl Controller {
    /// Permissions may change while the app is running. The menu shows whether
    /// the shortcut works, so a collision needs no alert here.
    pub(super) fn sync_same_app(&mut self, ax: bool) {
        let enabled = ax && !Pref::DisableSameApp.enabled();
        if let Err(error) = self.shortcuts.set_same_app_enabled(enabled)
            && self.trace
        {
            eprintln!("{error}");
        }
    }

    fn run_command(&mut self, command: Command) {
        let mtm = self.mtm;
        match command {
            Command::Open => {
                self.finish(None);
                if let Err(message) = self.begin(0) {
                    dialogs::alert(mtm, "Panel açılamadı", &message);
                }
                return;
            }
            Command::Quit => {
                self.finish(None);
                NSApplication::sharedApplication(mtm).terminate(None);
            }
            Command::Retry => {
                if let Err(error) = self.shortcuts.retry_tab() {
                    dialogs::alert(
                        mtm,
                        "⌥ Tab kaydedilemedi",
                        &format!(
                            "{error}\nBu kısayolu kullanan diğer uygulamayı kontrol edip yeniden deneyin."
                        ),
                    );
                }
            }
            Command::Compact => Pref::Compact.toggle(),
            Command::Opaque => Pref::Opaque.toggle(),
            Command::Windowless => Pref::IncludeWindowless.toggle(),
            Command::Hidden => Pref::IncludeHidden.toggle(),
            Command::Screen => Pref::CurrentScreen.toggle(),
            Command::Group => Pref::GroupApps.toggle(),
            Command::Minimized => Pref::IncludeMinimized.toggle(),
            Command::OtherDesktops => {
                Pref::IncludeOtherDesktops.toggle();
                tracking::desktop_changed();
            }
            Command::SameApp => {
                if Scope::current() == Scope::None {
                    dialogs::guide(mtm, None);
                    return;
                }
                let enabled = !self.shortcuts.same_app_available();
                match self.shortcuts.set_same_app_enabled(enabled) {
                    Ok(()) => {
                        if Pref::DisableSameApp.enabled() == enabled {
                            Pref::DisableSameApp.toggle();
                        }
                    }
                    Err(e) => dialogs::alert(mtm, "Kısayol kullanılamıyor", &e),
                }
            }
            Command::Previews => toggle_previews(),
            Command::Accessibility => {
                if Scope::current() == Scope::None {
                    dialogs::guide(mtm, None);
                } else {
                    dialogs::privacy("Accessibility");
                }
            }
            Command::AllApps => {
                if !accessibility::all_allowed(true) {
                    dialogs::privacy("Accessibility");
                }
            }
            Command::Capture => {
                if catalog::capture_allowed() || !catalog::request_capture() {
                    dialogs::privacy("ScreenCapture");
                }
            }
            Command::Login => {
                if let Err(e) = preferences::toggle_login() {
                    dialogs::alert(mtm, "Başlangıç ayarı kaydedilemedi", &e);
                }
            }
            Command::Help => dialogs::help(mtm),
        }
        self.menu.update(
            mtm,
            self.shortcuts.same_app_available(),
            self.shortcuts.tab_available(),
        );
    }
}

fn toggle_previews() {
    if Pref::Previews.enabled() || catalog::capture_allowed() || catalog::request_capture() {
        Pref::Previews.toggle();
        if Pref::Previews.enabled() && Pref::Compact.enabled() {
            Pref::Compact.toggle();
        }
    } else {
        dialogs::privacy("ScreenCapture");
    }
}
