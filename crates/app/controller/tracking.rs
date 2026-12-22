//! Outside the panel macOS reports which application became active and that
//! another desktop came up, but not which window is in use. Read the window
//! list once afterwards. There is no polling, and an application is asked about
//! its windows only if one of them is not recognized.

use super::update;
use alttab_core::{History, Window};
use alttab_macos::{
    accessibility::{self, Reach},
    catalog, permissions,
    preferences::OptionKey as Pref,
};
use dispatch2::{DispatchQoS, DispatchQueue, DispatchTime, GlobalQueueIdentifier};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSRunningApplication};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

/// Windows leaving the Dock or changing Space need time to reach their final
/// order. Opening the panel earlier records the front window by itself.
const SETTLED: Duration = Duration::from_millis(400);

// Only the latest event of each kind can still use an answer.
static ACTIVATION: AtomicU64 = AtomicU64::new(0);
static DESKTOP: AtomicU64 = AtomicU64::new(0);

/// Supersede earlier events. The result tells whether this is still the latest.
fn latest(event: &'static AtomicU64) -> impl Fn() -> bool + Copy + Send + 'static {
    let requested = event.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    move || event.load(Ordering::Acquire) == requested
}

pub(crate) fn activated(pid: i32) {
    update(|app| {
        app.external = pid;
        app.history.activated(pid);
        if app.trace {
            eprintln!("active pid={pid}");
        }
    });
    look("activation", &ACTIVATION, History::focused);
}

pub(crate) fn terminated(pid: i32) {
    update(|app| app.terminated(pid));
}

pub(crate) fn desktop_changed() {
    look("desktop", &DESKTOP, History::arrived);
}

/// A switch in the panel names the window in use by itself. An answer that is
/// still on its way must not date another window after it.
pub(super) fn switched() {
    DESKTOP.fetch_add(1, Ordering::AcqRel);
}

/// Find out which window of the application in use is in front, and make sure
/// that all visible windows can be reached from another desktop later on.
fn look(cause: &'static str, event: &'static AtomicU64, date: fn(&mut History, &Window)) {
    let current = latest(event);
    let trace = update(|app| app.trace);
    if trace {
        eprintln!("changed {cause}");
    }
    read_later(None, SETTLED, current, move |windows| {
        let visible = windows.clone();
        DispatchQueue::main().exec_async(move || {
            if current() {
                update(|app| {
                    let front = visible.iter().find(|window| window.pid == app.external);
                    if let Some(window) = front {
                        date(&mut app.history, window);
                    }
                    if trace {
                        eprintln!("look {cause} front={:?}", front.map(|window| window.id));
                    }
                });
            }
        });
        let asked = remember(&windows, current);
        if trace {
            let failed = asked.iter().filter(|(_, answer)| answer.is_err());
            eprintln!(
                "known {cause} windows={} asked={} failed={:?}",
                windows.len(),
                asked.len(),
                failed.collect::<Vec<_>>()
            );
        }
    });
}

/// Ask the applications that own a window without a known handle. A failure
/// needs no report: the window stays unknown and its owner is asked again.
/// A later event has a later list, so stop there. While windows on other
/// desktops are left out, keep no handle at all.
fn remember(visible: &[Window], current: impl Fn() -> bool) -> Vec<(i32, Result<(), String>)> {
    if !Pref::IncludeOtherDesktops.enabled() {
        accessibility::forget();
        return Vec::new();
    }
    accessibility::unknown_owners(visible)
        .into_iter()
        .take_while(|_| current())
        .filter(|&pid| permissions::check_action(pid))
        .map(|pid| {
            (
                pid,
                accessibility::windows(pid, Reach::AllDesktops).map(|_| ()),
            )
        })
        .collect()
}

/// Read the visible windows of one or all applications once, after giving them
/// time to change. Everything here runs off the main thread, including `then`.
pub(super) fn read_later(
    only: Option<i32>,
    delay: Duration,
    current: impl Fn() -> bool + Send + 'static,
    then: impl FnOnce(Vec<Window>) + Send + 'static,
) {
    let read = move || {
        if current()
            && let Ok(windows) = catalog::list_for(std::process::id().cast_signed(), only)
        {
            then(windows);
        }
    };
    let qos = GlobalQueueIdentifier::QualityOfService(DispatchQoS::Utility);
    run_later(&DispatchQueue::global_queue(qos), delay, read);
}

pub(super) fn run_later(
    queue: &DispatchQueue,
    delay: Duration,
    work: impl FnOnce() + Send + 'static,
) {
    let scheduled = DispatchTime::try_from(delay).is_ok_and(|at| queue.after(at, work).is_ok());
    if !scheduled {
        eprintln!("Ertelenen iş zamanlanamadı.");
    }
}

/// Clicking in one of our dialogs can activate this app. Hand the keyboard back
/// to the one the user was working in, unless they have already moved on.
pub(crate) fn return_focus(mtm: MainThreadMarker) {
    let own = NSApplication::sharedApplication(mtm);
    if own.isActive()
        && let Some(target) =
            NSRunningApplication::runningApplicationWithProcessIdentifier(update(|app| {
                app.external
            }))
    {
        own.yieldActivationToApplication(&target);
        target.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}
