//! AX trust queries. Only explicit user actions may request a prompt.

use objc2_application_services::{AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, CFType};

// SAFETY: AXUIElement.h declares both symbols as immutable CFStringRef
// constants with process lifetime in the targeted macOS 27.3 SDK.
// objc2-application-services 0.3.2 does not bind them yet.
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionTargetBundleIdentifier: &'static CFString;
    static kAXTrustedCheckTargetAllApplications: &'static CFString;
}

/// An advisory check only. On macOS 27.3 access can vary by target process.
/// Set `prompt` only in response to an explicit user request.
pub fn trusted(prompt: bool) -> bool {
    let options = prompt.then(|| {
        // SAFETY: ApplicationServices exports this process-lifetime CFString.
        let key = unsafe { kAXTrustedCheckOptionPrompt };
        CFDictionary::from_slices(&[key], &[CFBoolean::new(true)])
    });
    // SAFETY: The optional CFString-to-CFBoolean dictionary lives through the call.
    unsafe { AXIsProcessTrustedWithOptions(options.as_deref().map(CFDictionary::as_opaque)) }
}

/// Check global access. A positive `trusted(false)` alone can mean partial access.
/// Only an explicit request for all applications should set `prompt` to true.
pub fn all_allowed(prompt: bool) -> bool {
    target_allowed(all_applications(), prompt)
}

fn all_applications() -> &'static CFString {
    // SAFETY: The SDK exports this immutable sentinel for the process lifetime.
    unsafe { kAXTrustedCheckTargetAllApplications }
}

/// Check just one application. Never turn a missing or reserved identifier
/// into a prompt for global access.
pub fn bundle_allowed(bundle: &CFString, prompt: bool) -> bool {
    if !valid_bundle(bundle, all_applications()) {
        return false;
    }
    target_allowed(bundle, prompt)
}

fn valid_bundle(bundle: &CFString, all: &CFString) -> bool {
    bundle != all
        && bundle.length() > 0
        && bundle
            .to_string()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
}

fn target_allowed(target: &CFString, prompt: bool) -> bool {
    // SAFETY: Both option keys are immutable, process-lifetime CFString constants.
    let keys = unsafe {
        [
            kAXTrustedCheckOptionTargetBundleIdentifier,
            kAXTrustedCheckOptionPrompt,
        ]
    };
    let options =
        CFDictionary::<CFString, CFType>::from_slices(&keys, &[target, CFBoolean::new(prompt)]);
    // SAFETY: AXUIElement.h specifies a CFString target and CFBoolean prompt.
    // The dictionary retains both values. Never cache permission results.
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_target_never_becomes_a_global_check() {
        // An otherwise valid identifier exercises the reserved-value check
        // independently of the spelling or availability of Apple's constant.
        let reserved = CFString::from_str("org.example.reserved");
        for bundle in [
            "",
            " ",
            "*",
            "com.apple.Finder\0",
            "com.apple.Finder,com.apple.Safari",
            "org.example.reserved",
        ] {
            assert!(!valid_bundle(&CFString::from_str(bundle), &reserved));
        }
        for bundle in ["com.apple.Finder", "app.example.my-app42"] {
            assert!(valid_bundle(&CFString::from_str(bundle), &reserved));
        }
    }
}
