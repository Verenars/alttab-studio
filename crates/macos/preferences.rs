//! Preferences are scoped to the signed app's own defaults domain.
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
            Self::IncludeMinimized | Self::IncludeHidden | Self::IncludeWindowless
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
