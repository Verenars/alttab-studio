//! Execute a single command on the handle selected from a fresh snapshot.

use alttab_core::Window;
use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFBoolean, CFString, CFType};
use std::ptr::NonNull;

use super::{Action, QUERY_TIMEOUT, attribute, check, prepare, selection::choose, snapshot};
use crate::catalog;

/// Use the original card and Dock state to identify the target. The caller
/// activates the app and supplies a session check for interruptible raises.
/// Already committed edits remain independent of subsequent switches.
pub fn perform(
    target: &Window,
    was_minimized: bool,
    action: Action,
    current: impl Fn() -> bool,
) -> Result<(), String> {
    let pid = target.pid;
    let entries = snapshot::read(pid, was_minimized || action != Action::Raise)?;
    let (window, element) = choose(
        &entries,
        &target.title,
        target.bounds,
        was_minimized,
        action,
    )
    .ok_or("Pencere tekil olarak belirlenemedi. Listeyi yeniden açın.")?;
    if window.minimized && matches!(action, Action::ToggleFullScreen | Action::ToggleZoom) {
        return Err("Önce küçültülmüş pencereyi geri yükleyin.".into());
    }
    verify_target(target, was_minimized, action, || {
        catalog::list_for(std::process::id().cast_signed(), Some(pid))
    })?;
    match action {
        Action::Raise => {
            for step in focus_steps(window.minimized, current) {
                match step {
                    Focus::Restore => set_animated_flag(element, "AXMinimized", false)?,
                    Focus::Main => {
                        // Some apps implement AXRaise but not AXMain.
                        let _ = set_flag(element, "AXMain", true);
                    }
                    Focus::Raise => invoke(element, "AXRaise")?,
                }
            }
            Ok(())
        }
        Action::Minimize => set_animated_flag(element, "AXMinimized", true),
        // Preserve the target app's normal save dialogs.
        Action::Close => press_button(element, pid, "AXCloseButton"),
        Action::ToggleFullScreen => toggle_full_screen(element)
            .map_err(|reason| format!("Tam ekran modu değiştirilemedi. {reason}")),
        Action::ToggleZoom => press_button(element, pid, "AXZoomButton")
            .map_err(|reason| format!("Pencere boyutu değiştirilemedi. {reason}")),
    }
}

/// An AX sibling can be the only remaining match after the selected window
/// closes. Check the original WindowServer ID after obtaining the AX handle.
/// Minimized documents have only an AX identity.
fn verify_target(
    target: &Window,
    minimized: bool,
    action: Action,
    visible: impl FnOnce() -> Result<Vec<Window>, String>,
) -> Result<(), String> {
    if action == Action::Raise || minimized {
        return Ok(());
    }
    if target.id != 0
        && visible()?
            .iter()
            .any(|w| w.id == target.id && w.pid == target.pid && w.bounds == target.bounds)
    {
        Ok(())
    } else {
        Err("Seçilen pencere kapandı veya taşındı. Listeyi yeniden açın.".into())
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Focus {
    Restore,
    Main,
    Raise,
}

/// Check lazily before each write. Both the snapshot and a Dock restore can
/// outlast a subsequent switch, even on a serial AX queue.
fn focus_steps(minimized: bool, current: impl Fn() -> bool) -> impl Iterator<Item = Focus> {
    [Focus::Restore, Focus::Main, Focus::Raise]
        .into_iter()
        .skip(usize::from(!minimized))
        .take_while(move |_| current())
}

fn allow_animation(element: &AXUIElement) -> Result<(), String> {
    // Dock and Space animations may keep the target busy for several hundred ms.
    // SAFETY: The retained target was validated by prepare. The finite timeout
    // applies only to this handle on our serial action queue.
    check(unsafe { element.set_messaging_timeout(0.8) })
}

fn toggle_full_screen(window: &AXUIElement) -> Result<(), String> {
    // AXFullScreen is a dynamic attribute, not guaranteed by the SDK. Never
    // guess the current state or press another button if it is unavailable.
    let name = CFString::from_static_str("AXFullScreen");
    let mut writable = 0;
    // SAFETY: The validated window, CFString and writable Boolean outlive the call.
    check(unsafe { window.is_attribute_settable(&name, NonNull::from(&mut writable)) })?;
    if writable == 0 {
        return Err("Bu pencere tam ekran moduna geçişi desteklemiyor.".into());
    }
    let current = attribute(window, "AXFullScreen")?;
    let next = !flag(&current)?;
    set_animated_flag(window, "AXFullScreen", next)
}

pub(super) fn flag(value: &CFType) -> Result<bool, String> {
    value
        .downcast_ref::<CFBoolean>()
        .map(CFBoolean::as_bool)
        .ok_or_else(|| "Pencere durumu okunamadı.".into())
}

fn press_button(window: &AXUIElement, pid: i32, name: &'static str) -> Result<(), String> {
    let button = attribute(window, name)?
        .downcast::<AXUIElement>()
        .map_err(|_| "Pencere düğmesi bulunamadı.")?;
    prepare(&button, pid)?;
    let enabled = attribute(&button, "AXEnabled")?;
    if !flag(&enabled)? {
        return Err("Seçilen pencere düğmesi devre dışı.".into());
    }
    allow_animation(&button)?;
    // SAFETY: The button and the action CFString live through the call.
    check_press(unsafe { button.perform_action(&CFString::from_static_str("AXPress")) })
}

/// Closing a document may display a modal save dialog before replying. That
/// dialog belongs to the app, so a missing reply after a valid press is no
/// failure. Never press again: the window list shows whether it closed.
fn check_press(status: AXError) -> Result<(), String> {
    if status == AXError::CannotComplete {
        return Ok(());
    }
    check(status)
}

pub(super) fn set_flag(element: &AXUIElement, name: &'static str, value: bool) -> AXError {
    // SAFETY: AXMain, AXMinimized and AXFullScreen accept live CFBoolean objects.
    unsafe { element.set_attribute_value(&CFString::from_static_str(name), CFBoolean::new(value)) }
}

fn set_animated_flag(element: &AXUIElement, name: &'static str, value: bool) -> Result<(), String> {
    allow_animation(element)?;
    let status = set_flag(element, name, value);
    check_write(status, value, || {
        // SAFETY: This is the same retained target. Limit the readback to a
        // normal query even if the previous write exhausted its longer timeout.
        check(unsafe { element.set_messaging_timeout(QUERY_TIMEOUT.as_secs_f32()) })?;
        let actual = attribute(element, name)?;
        flag(&actual)
    })
}

/// A late response does not prove the animation failed. Check once on the same
/// AX element, without retrying the write or delaying ordinary successful calls.
fn check_write(
    status: AXError,
    expected: bool,
    read: impl FnOnce() -> Result<bool, String>,
) -> Result<(), String> {
    if status == AXError::CannotComplete && read()? == expected {
        return Ok(());
    }
    check(status)
}

pub(super) fn invoke(element: &AXUIElement, name: &'static str) -> Result<(), String> {
    // SAFETY: The AX element and action CFString live through the call.
    check(unsafe { element.perform_action(&CFString::from_static_str(name)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: u32) -> Window {
        Window {
            id,
            pid: 42,
            app: "Editör".into(),
            title: String::new(),
            bounds: [-200.0, 40.0, 800.0, 600.0],
        }
    }

    #[test]
    fn edits_reject_a_replacement_even_with_the_same_redacted_title_and_frame() {
        let selected = target(1);
        for action in [
            Action::Close,
            Action::Minimize,
            Action::ToggleZoom,
            Action::ToggleFullScreen,
        ] {
            let verify = |w| verify_target(&selected, false, action, || Ok(vec![w]));
            assert!(verify(target(1)).is_ok());
            assert!(verify(target(2)).is_err());
            assert!(
                verify(Window {
                    pid: 43,
                    ..target(1)
                })
                .is_err()
            );
            let mut moved = target(1);
            moved.bounds[0] += 50.;
            assert!(verify(moved).is_err());
            assert!(verify_target(&selected, false, action, || Err("snapshot".into())).is_err());
        }
    }

    #[test]
    fn raises_and_dock_windows_do_not_require_a_visible_record() {
        assert!(verify_target(&target(1), false, Action::Raise, || unreachable!()).is_ok());
        assert!(verify_target(&target(0), true, Action::Close, || unreachable!()).is_ok());
        assert!(verify_target(&target(0), false, Action::Close, || unreachable!()).is_err());
    }

    #[test]
    fn a_new_switch_cancels_each_remaining_focus_write() {
        use std::cell::Cell;

        let current = Cell::new(true);
        let mut steps = focus_steps(true, || current.get());
        assert_eq!(steps.next(), Some(Focus::Restore));
        current.set(false);
        assert_eq!(steps.next(), None);
        assert_eq!(focus_steps(true, || false).next(), None);

        current.set(true);
        let mut steps = focus_steps(false, || current.get());
        assert_eq!(steps.next(), Some(Focus::Main));
        current.set(false);
        assert_eq!(steps.next(), None);
        assert!(focus_steps(true, || true).eq([Focus::Restore, Focus::Main, Focus::Raise]));
    }

    #[test]
    fn window_flags_accept_only_native_booleans() {
        assert_eq!(flag(CFBoolean::new(true)), Ok(true));
        assert_eq!(flag(CFBoolean::new(false)), Ok(false));
        assert!(flag(&CFString::from_str("false")).is_err());
    }

    #[test]
    fn a_save_dialog_that_delays_the_reply_is_not_an_error() {
        for status in [AXError::Success, AXError::CannotComplete] {
            assert!(check_press(status).is_ok());
        }
        for status in [
            AXError::APIDisabled,
            AXError::InvalidUIElement,
            AXError::ActionUnsupported,
        ] {
            assert_eq!(check_press(status), check(status));
        }
    }

    #[test]
    fn late_animated_writes_are_verified_once_without_replaying() {
        for desired in [false, true] {
            assert!(check_write(AXError::Success, desired, || unreachable!()).is_ok());
            assert!(check_write(AXError::APIDisabled, desired, || unreachable!()).is_err());
            assert!(check_write(AXError::CannotComplete, desired, || Ok(desired)).is_ok());
            assert!(
                check_write(AXError::CannotComplete, desired, || Ok(!desired))
                    .is_err_and(|message| message.contains("zamanında"))
            );
            assert_eq!(
                check_write(AXError::CannotComplete, desired, || Err("izin".into())),
                Err("izin".into())
            );
        }
    }
}
