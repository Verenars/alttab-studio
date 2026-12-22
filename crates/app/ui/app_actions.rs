//! Whole-application actions are separate from window-specific AX requests.
use super::dialogs;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSAlert, NSAlertSecondButtonReturn, NSAlertStyle, NSApplicationActivationOptions,
    NSApplicationActivationPolicy, NSRunningApplication,
};
use objc2_foundation::{NSComparisonResult, NSString, ns_string};

pub(crate) fn can_quit_pid(pid: i32) -> bool {
    pid > 0
        && NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .is_some_and(|app| !app.isTerminated() && can_quit(&app))
}

pub(crate) fn can_quit(app: &NSRunningApplication) -> bool {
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

pub(crate) fn show(mtm: MainThreadMarker, app: &NSRunningApplication) {
    let shown = app.unhide();
    let activated = app.activateWithOptions(NSApplicationActivationOptions::empty());
    if !shown && !activated {
        dialogs::alert(
            mtm,
            "Uygulama gösterilemedi",
            "macOS uygulamayı öne getiremedi.",
        );
    }
}

pub(crate) fn refuse_quit(mtm: MainThreadMarker) {
    dialogs::alert(
        mtm,
        "Bu uygulamadan çıkılamıyor",
        "Finder ve arka plan işlemleri için çıkış işlemi kullanılamaz.",
    );
}

pub(crate) fn report_refusal(mtm: MainThreadMarker) {
    dialogs::alert(
        mtm,
        "Uygulamadan çıkılamadı",
        "macOS çıkış isteğini kabul etmedi.",
    );
}

fn question(mtm: MainThreadMarker, title: &str, detail: &str, choice: &str) -> Retained<NSAlert> {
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

/// The retained process object fixes the target across the confirmation, even
/// if a PID is subsequently reused. A normal quit never escalates to this.
pub(crate) fn confirm_force_quit(
    mtm: MainThreadMarker,
    app: Retained<NSRunningApplication>,
    name: &str,
) {
    if app.isTerminated() {
        return;
    }
    if !can_quit(&app) {
        return refuse_quit(mtm);
    }
    let confirm = question(
        mtm,
        &format!("{name} zorla kapatılsın mı?"),
        "Kaydedilmemiş değişiklikler kaybolabilir. Bu işlemi yalnızca uygulama yanıt vermiyorsa kullanın.",
        "Zorla Çık",
    );
    dialogs::present(mtm, confirm, move |response| {
        if response == NSAlertSecondButtonReturn && !app.isTerminated() && !app.forceTerminate() {
            report_refusal(mtm);
        }
    });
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
