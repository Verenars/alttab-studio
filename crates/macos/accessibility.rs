//! Public macOS Accessibility APIs for individual windows.
//!
//! Keep AX handles local to one request. WindowServer does not expose a public
//! mapping from its numeric window IDs to Accessibility elements, so we check
//! a fresh snapshot of the target process before acting. Windows on other
//! desktops are the one exception, because no snapshot contains them.

mod actions;
mod attached;
mod desktops;
mod selection;
mod snapshot;
mod trust;

use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFRetained, CFString, CFType};
use std::{
    ptr::{NonNull, null},
    time::Duration,
};

pub use actions::perform;
pub use attached::drop_attached;
pub use desktops::{
    AppWindows, Arrival, Reach, away, forget, insist, reveal, unknown_owners, windows,
};
pub use trust::{all_allowed, bundle_allowed, trusted};

const QUERY_TIMEOUT: Duration = Duration::from_millis(75);

type Element = CFRetained<AXUIElement>;

/// A request against one freshly identified window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    /// Restore a minimized window if necessary, then request focus.
    Raise,
    /// Send the matching window to the Dock.
    Minimize,
    /// Press the native close button so the app can ask about unsaved work.
    Close,
    /// Invert the window's full-screen state if the app exposes it.
    ToggleFullScreen,
    /// Press the native zoom button to switch between window sizes.
    ToggleZoom,
}

/// Window metadata that can leave the AX request queue.
#[derive(Clone, Debug)]
pub struct AxWindow {
    /// Empty if the target supplies no title.
    pub title: String,
    /// `[x, y, width, height]` in points from the main display's top left.
    pub bounds: [f64; 4],
    /// Snapshot of the Dock state, used to distinguish overlapping windows.
    pub minimized: bool,
}

fn valid_frame(bounds: [f64; 4]) -> bool {
    bounds.iter().all(|v| v.is_finite()) && bounds[2] > 0.0 && bounds[3] > 0.0
}

/// The only match, or nothing if there are several.
fn unique<T>(mut matches: impl Iterator<Item = T>) -> Option<T> {
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn prepare(element: &AXUIElement, pid: i32) -> Result<(), String> {
    let mut owner = 0;
    // SAFETY: This live AX element gets its own positive timeout. The pid
    // output points to a writable pid_t for the entire synchronous call.
    unsafe {
        check(element.set_messaging_timeout(QUERY_TIMEOUT.as_secs_f32()))?;
        check(element.pid(NonNull::from(&mut owner)))?;
    }
    if owner != pid {
        return Err("Pencerenin uygulama kimliği eşleşmiyor.".into());
    }
    Ok(())
}

fn attribute(element: &AXUIElement, name: &'static str) -> Result<CFRetained<CFType>, String> {
    let mut raw = null();
    // SAFETY: The output is writable for the call. Copy returns a +1 reference
    // on success, transferred exactly once to CFRetained.
    unsafe {
        check(
            element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut raw)),
        )?;
        let ptr = NonNull::new(raw.cast_mut()).ok_or("Pencere özelliği eksik.")?;
        Ok(CFRetained::from_raw(ptr))
    }
}

fn check(status: AXError) -> Result<(), String> {
    match status {
        AXError::Success => Ok(()),
        AXError::APIDisabled => {
            Err("Gizlilik ve Güvenlik ayarlarından bu uygulama için denetim izni verin.".into())
        }
        AXError::CannotComplete => Err("Uygulama zamanında yanıt vermedi.".into()),
        AXError::InvalidUIElement => Err("Pencere artık kullanılamıyor.".into()),
        AXError::AttributeUnsupported
        | AXError::ActionUnsupported
        | AXError::NotImplemented
        | AXError::NoValue => Err("Bu pencere istenen işlemi desteklemiyor.".into()),
        _ => Err(format!("Pencere işlemi başarısız oldu (AX {}).", status.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_actions_do_not_mask_permission_or_timeout_errors() {
        for code in [
            AXError::NoValue,
            AXError::AttributeUnsupported,
            AXError::ActionUnsupported,
            AXError::NotImplemented,
        ] {
            assert!(check(code).is_err_and(|message| message.contains("desteklemiyor")));
        }
        assert!(check(AXError::APIDisabled).is_err_and(|message| message.contains("izni")));
        assert!(check(AXError::CannotComplete).is_err_and(|message| message.contains("zamanında")));
    }

    #[test]
    fn invalid_pid_is_rejected_before_messaging() {
        let invalid = alttab_core::Window {
            id: 1,
            pid: -1,
            app: String::new(),
            title: String::new(),
            bounds: [0.0, 0.0, 800.0, 600.0],
        };
        assert!(windows(0, Reach::AllDesktops).is_err());
        assert!(perform(&invalid, false, Action::Raise, || true).is_err());
    }
}
