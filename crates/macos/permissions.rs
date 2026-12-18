//! macOS 27.3 distinguishes limited per-application control from global trust.
//! Permission checks are advisory and refreshed on every invocation.

use crate::accessibility;
use objc2_app_kit::NSRunningApplication;

/// The switcher's current control permission across external applications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// No control permission reported by the system.
    None,
    /// Look up access for each application by bundle identifier.
    Selected,
    /// The system granted control across all applications.
    All,
}

impl Scope {
    /// Refresh the permission state without prompting.
    pub fn current() -> Self {
        if accessibility::all_allowed(false) {
            Self::All
        } else if accessibility::trusted(false) {
            Self::Selected
        } else {
            Self::None
        }
    }

    /// Menu caption for this scope.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Uygulama denetimi • İzin yok…",
            Self::Selected => "Uygulama denetimi • Seçili uygulamalar…",
            Self::All => "Uygulama denetimi • Tüm uygulamalar…",
        }
    }

    /// Check a process for discovery. Use [`check_action`] for a fresh check
    /// immediately before sending a command.
    pub fn permits(self, pid: i32) -> bool {
        self.permits_with(pid, query_access)
    }

    fn permits_with(self, pid: i32, query: impl FnOnce(i32) -> bool) -> bool {
        match self {
            Self::All => external(pid),
            Self::None => false,
            Self::Selected => external(pid) && query(pid),
        }
    }
}

fn external(pid: i32) -> bool {
    pid > 0 && pid.cast_unsigned() != std::process::id()
}

/// AXUIElement.h (macOS 27.3) counts global permission as a grant for each
/// individual app. A targeted lookup covers both cases with one AX query.
/// A process without a bundle ID can only be checked against global access.
pub fn check_action(pid: i32) -> bool {
    external(pid) && query_access(pid)
}

fn query_access(pid: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .and_then(|app| app.bundleIdentifier())
        .map_or_else(
            || accessibility::all_allowed(false),
            |bundle| accessibility::bundle_allowed(bundle.as_ref(), false),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scope_excludes_invalid_pids_and_the_switcher_itself() {
        for pid in [-1, 0, std::process::id().cast_signed()] {
            for scope in [Scope::None, Scope::Selected, Scope::All] {
                let mut queried = false;
                assert!(!scope.permits_with(pid, |_| {
                    queried = true;
                    true
                }));
                assert!(!queried);
            }
        }
    }

    #[test]
    fn only_selected_scope_queries_the_target_and_uses_its_current_grant() {
        let other = if std::process::id() == 1 { 2 } else { 1 };
        for scope in [Scope::All, Scope::None, Scope::Selected] {
            for grant in [true, false] {
                let mut queried = None;
                let allowed = scope.permits_with(other, |pid| {
                    queried = Some(pid);
                    grant
                });
                assert_eq!(queried, (scope == Scope::Selected).then_some(other));
                assert_eq!(allowed, scope == Scope::All || queried.is_some() && grant);
            }
        }
    }
}
