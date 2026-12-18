//! Whole-application actions are separate from window-specific AX requests.
use super::dialogs;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAlert, NSAlertSecondButtonReturn, NSAlertStyle, NSApplication, NSApplicationActivationPolicy,
    NSRunningApplication,
};
use objc2_foundation::{NSComparisonResult, NSString, ns_string};

pub(crate) fn can_quit_pid(pid: i32) -> bool {
    pid > 0
        && NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .is_some_and(|app| !app.isTerminated() && can_quit(&app))
}

fn can_quit(app: &NSRunningApplication) -> bool {
    quit_allowed(app.activationPolicy(), app.bundleIdentifier().as_deref())
}

fn quit_allowed(policy: NSApplicationActivationPolicy, bundle: Option<&NSString>) -> bool {
    // Bundle IDs are case-insensitive. Compare in Foundation without creating
    // a Rust string each time the switcher first shows a card's controls.
    policy == NSApplicationActivationPolicy::Regular
        && bundle.is_none_or(|id| {
            id.caseInsensitiveCompare(ns_string!("com.apple.finder")) != NSComparisonResult::Same
        })
}

pub(crate) fn toggle_hidden(mtm: MainThreadMarker, app: &NSRunningApplication) {
    if app.isHidden() {
        let shown = app.unhide();
        let activated =
            app.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions::empty());
        if !shown && !activated {
            dialogs::alert(
                mtm,
                "Uygulama gösterilemedi",
                "macOS uygulamayı öne getiremedi.",
            );
        }
    } else if !app.hide() {
        dialogs::alert(
            mtm,
            "Uygulama gizlenemedi",
            "macOS bu uygulamayı gizleyemedi.",
        );
    }
}

fn question(
    mtm: MainThreadMarker,
    title: &str,
    detail: &str,
    choice: &str,
) -> objc2::rc::Retained<NSAlert> {
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(detail));
    let cancel = alert.addButtonWithTitle(ns_string!("Vazgeç"));
    cancel.setKeyEquivalent(ns_string!("\r"));
    let action = alert.addButtonWithTitle(&NSString::from_str(choice));
    action.setHasDestructiveAction(true);
    alert
}

/// The retained process object fixes the target across the force-quit
/// confirmation, even if a PID is subsequently reused. Never escalate on failure.
pub(crate) fn request_quit(
    mtm: MainThreadMarker,
    app: &NSRunningApplication,
    name: &str,
    force: bool,
) {
    if app.isTerminated() {
        return;
    }
    if !can_quit(app) {
        dialogs::alert(
            mtm,
            "Bu uygulamadan çıkılamıyor",
            "Finder ve arka plan işlemleri için çıkış işlemi kullanılamaz.",
        );
        return;
    }
    let accepted = if force {
        NSApplication::sharedApplication(mtm).activate();
        let confirm = question(
            mtm,
            &format!("{name} zorla kapatılsın mı?"),
            "Kaydedilmemiş değişiklikler kaybolabilir. Bu işlemi yalnızca uygulama yanıt vermiyorsa kullanın.",
            "Zorla Çık",
        );
        if confirm.runModal() != NSAlertSecondButtonReturn {
            return;
        }
        app.isTerminated() || app.forceTerminate()
    } else {
        // Ask the target to perform its standard macOS Quit command, including
        // that app's own save and cancellation dialogs.
        app.terminate()
    };
    if !accepted {
        dialogs::alert(
            mtm,
            "Uygulamadan çıkılamadı",
            "macOS çıkış isteğini kabul etmedi.",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{NSApplicationActivationPolicy as Policy, ns_string, quit_allowed};

    #[test]
    fn finder_and_background_processes_are_protected() {
        for id in [
            ns_string!("com.apple.finder"),
            ns_string!("com.apple.Finder"),
        ] {
            assert!(!quit_allowed(Policy::Regular, Some(id)));
        }
        for policy in [Policy::Accessory, Policy::Prohibited] {
            assert!(!quit_allowed(policy, None));
        }
        assert!(quit_allowed(
            Policy::Regular,
            Some(ns_string!("local.test.Finder"))
        ));
    }
}
