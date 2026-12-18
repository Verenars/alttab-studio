//! Execute a single command on the handle selected from a fresh snapshot.

use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFBoolean, CFString, CFType};
use std::ptr::NonNull;

use super::{Action, QUERY_TIMEOUT, attribute, check, prepare, selection::choose, snapshot};

/// Pass an empty title if WindowServer redacted it. The caller is responsible
/// for activating the application when raising a window. Preserve the card's
/// original Dock state to distinguish visible and minimized copies.
pub fn perform(
    pid: i32,
    title: &str,
    bounds: [f64; 4],
    was_minimized: bool,
    action: Action,
) -> Result<(), String> {
    let entries = snapshot::read(
        pid,
        was_minimized || action != Action::Raise,
        |w, element| (w, element),
    )?;
    let (window, element) = choose(&entries, title, bounds, was_minimized, action)
        .ok_or("Pencere tekil olarak belirlenemedi. Listeyi yeniden açın.")?;
    if window.minimized && matches!(action, Action::ToggleFullScreen | Action::ToggleZoom) {
        return Err("Önce küçültülmüş pencereyi geri yükleyin.".into());
    }
    match action {
        Action::Raise => {
            if window.minimized {
                set_animated_flag(element, "AXMinimized", false)?;
            }
            // Some apps only implement AXRaise. AXMain additionally sets the
            // document that receives focus when the application activates.
            let _ = set_flag(element, "AXMain", true);
            invoke(element, "AXRaise")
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

fn flag(value: &CFType) -> Result<bool, String> {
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
    // Closing a document may synchronously display a modal save dialog.
    // Leave time for it, but never send a second press on a missing reply.
    allow_animation(&button)?;
    invoke(&button, "AXPress")
}

fn set_flag(element: &AXUIElement, name: &'static str, value: bool) -> AXError {
    // SAFETY: AXMain, AXMinimized and AXFullScreen accept live CFBoolean objects.
    unsafe { element.set_attribute_value(&CFString::from_static_str(name), CFBoolean::new(value)) }
}

fn set_animated_flag(element: &AXUIElement, name: &'static str, value: bool) -> Result<(), String> {
    allow_animation(element)?;
    let status = set_flag(element, name, value);
    check_write(status, value, || {
        // SAFETY: This is the same retained target. Limit the readback to a
        // normal query even if the previous write exhausted its longer timeout.
        check(unsafe { element.set_messaging_timeout(QUERY_TIMEOUT) })?;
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

fn invoke(element: &AXUIElement, name: &'static str) -> Result<(), String> {
    // SAFETY: The AX element and action CFString live through the call.
    check(unsafe { element.perform_action(&CFString::from_static_str(name)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_flags_accept_only_native_booleans() {
        assert_eq!(flag(CFBoolean::new(true)), Ok(true));
        assert_eq!(flag(CFBoolean::new(false)), Ok(false));
        assert!(flag(&CFString::from_str("false")).is_err());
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
