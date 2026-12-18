use super::*;
use std::cell::Cell;

fn global() -> Policy {
    Policy {
        scope: Scope::All,
        same_app: false,
        current_screen: false,
        group: false,
        minimized: false,
        windowless: false,
        hidden: false,
    }
}

#[test]
fn global_fallback_includes_minimized_apps_even_without_windowless_apps() {
    let mut policy = global();
    assert!(!policy.needs_apps());
    policy.minimized = true;
    assert!(policy.needs_apps());
    policy.current_screen = true;
    assert!(!policy.needs_apps());
    policy.current_screen = false;
    policy.same_app = true;
    assert!(!policy.needs_apps());
    assert!(
        Policy {
            hidden: true,
            ..global()
        }
        .needs_apps()
    );
    let mut empty_apps = Policy {
        windowless: true,
        ..global()
    };
    assert!(empty_apps.needs_apps());
    empty_apps.group = true;
    assert!(empty_apps.needs_apps());
    empty_apps.scope = Scope::None;
    assert!(!empty_apps.needs_apps());
}

#[test]
fn uninspectable_minimized_apps_remain_reachable() {
    let mut policy = Policy {
        minimized: true,
        ..global()
    };
    assert!(policy.include_placeholder(false, true));
    policy.minimized = false;
    assert!(!policy.include_placeholder(false, false));
    policy.windowless = true;
    assert!(!policy.include_placeholder(false, true));
    assert!(policy.include_placeholder(false, false));
    policy.group = true;
    assert!(policy.include_placeholder(false, false));
    policy.scope = Scope::None;
    assert!(!policy.include_placeholder(false, false));
}

#[test]
fn hidden_filter_is_independent_of_minimization() {
    assert!(
        Policy {
            hidden: true,
            ..global()
        }
        .include_placeholder(true, true)
    );
    assert!(
        !Policy {
            minimized: true,
            windowless: true,
            ..global()
        }
        .include_placeholder(true, false)
    );
}

fn snapshot() -> Vec<Entry> {
    [(1, 10, 1), (2, 10, 0), (3, 20, 0), (4, 10, 0), (5, 20, 0)]
        .into_iter()
        .map(|(id, pid, screen)| Entry {
            window: Window {
                id,
                pid,
                app: String::new(),
                title: String::new(),
                bounds: [0.; 4],
            },
            screen,
            minimized: false,
            hidden: false,
        })
        .collect()
}

#[test]
fn limited_access_groups_only_restricted_processes_after_display_filtering() {
    let policy = Policy {
        scope: Scope::Selected,
        current_screen: true,
        ..global()
    };
    let checks = Cell::new(0);
    let set = Candidates::from_snapshot(snapshot(), &policy, 20, Some(0), |pid| {
        checks.set(checks.get() + 1);
        pid == 20
    });
    assert_eq!(checks.get(), 2);
    assert_eq!(set.restricted, HashSet::from([10]));
    assert_eq!(set.counts, HashMap::from([(10, 2)]));
    assert_eq!(
        set.entries.iter().map(|e| e.window.id).collect::<Vec<_>>(),
        [3, 2, 5]
    );
}

#[test]
fn global_access_skips_application_checks_and_group_counts() {
    let checks = Cell::new(0);
    let set = Candidates::from_snapshot(snapshot(), &global(), 10, None, |_| {
        checks.set(checks.get() + 1);
        true
    });
    assert_eq!(checks.get(), 0);
    assert!(set.counts.is_empty());
    assert_eq!(set.entries.len(), 5);
}
