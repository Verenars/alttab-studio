//! Preferences are scoped to the signed app's own defaults domain. The rate of a
//! held key is the one setting of macOS that is read here.
use objc2_app_kit::NSEvent;
use objc2_foundation::{NSString, NSUserDefaults, ns_string};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

/// Keys in the current application's defaults domain.
#[derive(Clone, Copy)]
pub enum OptionKey {
    /// Use the compact layout without window previews.
    Compact,
    /// Limit results to the current display.
    CurrentScreen,
    /// Request one-shot thumbnails when capture is permitted.
    Previews,
    /// Include windows minimized to the Dock.
    IncludeMinimized,
    /// Include windows on desktops that are not showing.
    IncludeOtherDesktops,
    /// Show applications hidden by the user.
    IncludeHidden,
    /// Show running applications with no available windows.
    IncludeWindowless,
    /// Request a solid background even when macOS allows transparency.
    Opaque,
    /// Leave Option+grave and its reverse shortcut unregistered.
    DisableSameApp,
    /// Present one entry per application in the global switcher.
    GroupApps,
}

impl OptionKey {
    fn key(self) -> &'static NSString {
        match self {
            Self::Compact => ns_string!("Compact"),
            Self::CurrentScreen => ns_string!("CurrentScreen"),
            Self::Previews => ns_string!("Previews"),
            Self::IncludeMinimized => ns_string!("IncludeMinimized"),
            Self::IncludeOtherDesktops => ns_string!("IncludeOtherDesktops"),
            Self::IncludeHidden => ns_string!("IncludeHidden"),
            Self::IncludeWindowless => ns_string!("IncludeWindowless"),
            Self::Opaque => ns_string!("Opaque"),
            Self::DisableSameApp => ns_string!("DisableSameApp"),
            Self::GroupApps => ns_string!("GroupApps"),
        }
    }

    /// Return the saved value, including first-run inclusion defaults.
    pub fn enabled(self) -> bool {
        let defaults = NSUserDefaults::standardUserDefaults();
        let key = self.key();
        if matches!(
            self,
            Self::IncludeMinimized
                | Self::IncludeOtherDesktops
                | Self::IncludeHidden
                | Self::IncludeWindowless
        ) && defaults.objectForKey(key).is_none()
        {
            return true;
        }
        defaults.boolForKey(key)
    }

    /// Invert the effective value, even if this key has never been written.
    pub fn toggle(self) {
        NSUserDefaults::standardUserDefaults().setBool_forKey(!self.enabled(), self.key());
    }
}

/// How long a key has to be held before it repeats, and the time between two
/// repeats, in seconds.
///
/// AppKit can report the factory values although the keyboard repeats as the
/// user chose in System Settings. Ask it only if there is no such choice.
pub fn key_repeat() -> (f64, f64) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let chosen = |key| seconds(defaults.doubleForKey(key));
    (
        chosen(ns_string!("InitialKeyRepeat")).unwrap_or_else(NSEvent::keyRepeatDelay),
        chosen(ns_string!("KeyRepeat")).unwrap_or_else(NSEvent::keyRepeatInterval),
    )
}

/// macOS stores both times in sixtieths of a second. A missing one reads as 0.
fn seconds(ticks: f64) -> Option<f64> {
    (ticks > 0.0).then_some(ticks / 60.0)
}

/// Whether macOS will start this app at login.
pub fn login_enabled() -> bool {
    // SAFETY: mainAppService is the current bundle's own login item on macOS 13+.
    unsafe { SMAppService::mainAppService().status() == SMAppServiceStatus::Enabled }
}

/// Change only this app's login item and show System Settings if approval is required.
pub fn toggle_login() -> Result<(), String> {
    // SAFETY: only register/unregister our own signed application at user request.
    unsafe {
        let service = SMAppService::mainAppService();
        if service.status() == SMAppServiceStatus::Enabled {
            service
                .unregisterAndReturnError()
                .map_err(|e| e.localizedDescription().to_string())?;
        } else {
            if service.status() != SMAppServiceStatus::RequiresApproval {
                service
                    .registerAndReturnError()
                    .map_err(|e| e.localizedDescription().to_string())?;
            }
            if service.status() == SMAppServiceStatus::RequiresApproval {
                SMAppService::openSystemSettingsLoginItems();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_repeat_is_stored_in_sixtieths_of_a_second() {
        assert_eq!(seconds(15.0), Some(0.25));
        assert_eq!(seconds(2.0).map(|s| (s * 1e3).round()), Some(33.0));
        assert_eq!(seconds(0.0), None);
    }
}
