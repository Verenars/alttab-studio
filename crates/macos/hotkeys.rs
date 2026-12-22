//! Application-wide shortcuts via the public HIToolbox hot-key API.
//!
//! AppKit's global key monitor would require permission to observe unrelated
//! keystrokes. Carbon instead delivers only the shortcuts registered here,
//! directly on the application's main event loop. No polling or worker thread.

mod carbon;

use carbon::{Key, Listener, Target};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_foundation::{NSPoint, ns_string};
use std::cell::Cell;

// HIToolbox/Events.h: use physical key codes, independent of the input source.
const TAB: u32 = 0x30;
const GRAVE: u32 = 0x32;
const SHIFT: u32 = 1 << 9;
const OPTION: u32 = 1 << 11;
const SIGNATURE: u32 = u32::from_be_bytes(*b"AtRS");

// No borrowed Rust data crosses the callback boundary. Copy the function
// pointer before dispatch so the callback can even drop its own registration.
thread_local! {
    static HANDLER: Cell<Option<fn(Event)>> = const { Cell::new(None) };
}

/// What happened to a registered shortcut. Holding its key down produces one
/// press and, much later, one release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// ±1 switches between all windows, ±2 within the current application.
    /// Shift reverses the direction.
    Pressed(i32),
    /// The key went up. The modifiers may still be held.
    Released,
}

/// Keep this guard alive while switching is enabled. The opaque references
/// are !Send and !Sync so teardown always runs on the registering thread.
#[must_use = "dropping this guard unregisters the shortcuts"]
pub struct HotKeys {
    // Keep the listener before the keys. Rust drops it first, preventing any
    // further dispatch while the individual shortcuts are unregistered.
    _listener: Listener,
    target: Target,
    tab: Option<[Key; 2]>,
    same_app: Option<[Key; 2]>,
}

/// Register Option+Tab and its shifted variant. The caller enables the
/// same-app shortcuts separately, after checking application permissions.
pub fn register(handler: fn(Event)) -> Result<HotKeys, String> {
    let main = MainThreadMarker::new().ok_or("Kısayollar ana iş parçacığında kaydedilmelidir.")?;
    if HANDLER.get().is_some() {
        return Err("Kısayollar zaten kayıtlı.".into());
    }
    let target = Target::application(main)?;
    // A shortcut collision must not prevent the menu or recovery action
    // from starting. Same-app shortcuts are registered after the AX check.
    let tab = target.pair(TAB).ok();
    let listener = target.listen()?;
    HANDLER.set(Some(handler));
    Ok(HotKeys {
        _listener: listener,
        target,
        tab,
        same_app: None,
    })
}

/// What the same-application key types in the current input source. The grave
/// accent of a US layout is `<` on Turkish Q, `^` on German and `²` on French.
pub fn same_app_key(_: MainThreadMarker) -> String {
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,
        NSPoint::ZERO,
        NSEventModifierFlags::empty(),
        0.,
        0,
        None,
        ns_string!(""),
        ns_string!(""),
        false,
        GRAVE as u16,
    )
    .and_then(|event| event.charactersByApplyingModifiers(NSEventModifierFlags::empty()))
    .map(|text| text.to_string())
    .filter(|text| printable(text))
    .unwrap_or_else(|| "`".into())
}

/// A dead key types nothing by itself. Never show an invisible label.
fn printable(text: &str) -> bool {
    !text.trim().is_empty() && !text.chars().any(char::is_control)
}

impl HotKeys {
    /// Whether both directions of the global shortcut are registered.
    pub fn tab_available(&self) -> bool {
        self.tab.is_some()
    }

    /// Retry after a shortcut collision, preserving any existing registration.
    pub fn retry_tab(&mut self) -> Result<(), String> {
        if self.tab.is_none() {
            self.tab = Some(self.target.pair(TAB)?);
        }
        Ok(())
    }

    /// True only if both directions of the same-application shortcut are active.
    pub fn same_app_available(&self) -> bool {
        self.same_app.is_some()
    }

    /// Release the grave key for accent input or try registering it again.
    pub fn set_same_app_enabled(&mut self, enabled: bool) -> Result<(), String> {
        if enabled && self.same_app.is_none() {
            self.same_app = Some(self.target.pair(GRAVE)?);
        } else if !enabled {
            self.same_app = None;
        }
        Ok(())
    }
}

impl Drop for HotKeys {
    fn drop(&mut self) {
        HANDLER.set(None);
    }
}

#[repr(C)]
struct EventHotKeyId {
    signature: u32,
    id: u32,
}

impl EventHotKeyId {
    fn direction(&self) -> Option<i32> {
        if self.signature != SIGNATURE {
            return None;
        }
        let step = match self.id & !SHIFT {
            id if id == OPTION | TAB => 1,
            id if id == OPTION | GRAVE => 2,
            _ => return None,
        };
        Some(if self.id & SHIFT == 0 { step } else { -step })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_only_our_exact_shortcuts() {
        let direction = |id| {
            EventHotKeyId {
                signature: SIGNATURE,
                id,
            }
            .direction()
        };
        assert_eq!(direction(OPTION | TAB), Some(1));
        assert_eq!(direction(OPTION | SHIFT | TAB), Some(-1));
        assert_eq!(direction(OPTION | GRAVE), Some(2));
        assert_eq!(direction(OPTION | SHIFT | GRAVE), Some(-2));
        assert_eq!(direction(TAB), None);
        assert_eq!(direction(OPTION | 0x31), None);
        assert_eq!(
            EventHotKeyId {
                signature: 0,
                id: OPTION | TAB
            }
            .direction(),
            None
        );
    }

    #[test]
    fn dead_and_control_keys_fall_back_to_a_visible_label() {
        for text in ["<", "`", "§", "²"] {
            assert!(printable(text));
        }
        for text in ["", " ", "\t", "\u{10}", "\u{1b}"] {
            assert!(!printable(text));
        }
    }

    #[test]
    fn rejects_background_registration() {
        let result = std::thread::spawn(|| register(|_| {}).is_err()).join();
        assert!(matches!(result, Ok(true)));
    }
}
