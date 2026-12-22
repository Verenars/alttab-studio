//! Main-thread event routing. AppKit callbacks enter through this module.
//! A switch owns its timers and requests only while the panel is in use.

mod actions;
mod commands;
mod input;
mod pointer;
mod render;
mod switching;
mod tracking;
mod withdrawal;

pub(crate) use commands::{command, sync_shortcuts};
pub(crate) use input::input;
pub(crate) use pointer::{
    end_tracking, on_toolbar, pointer_entered, pointer_exited, toolbar_action,
};
pub(crate) use switching::{dismiss, ensure_panel_focus, lost_focus};
pub(crate) use tracking::{activated, desktop_changed, return_focus, terminated};

use crate::{
    session::Session,
    ui::{icons::Icons, menu::Menu, panel::Panel},
};
use alttab_core::History;
use alttab_macos::{
    catalog,
    focus::ClickObserver,
    hotkeys::{self, HotKeys},
    permissions::Scope,
    preferences::OptionKey as Pref,
};
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_foundation::NSTimer;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

struct Controller {
    mtm: MainThreadMarker,
    panel: Panel,
    /// Requests to each application. One can wait for a dialog of its target.
    queues: HashMap<i32, DispatchRetained<DispatchQueue>>,
    menu: Menu,
    shortcuts: HotKeys,
    history: History,
    /// The application in use, even while one of our own dialogs is active.
    external: i32,
    icons: Icons,
    active: Option<Session>,
    /// Ended before the highlighted application had answered.
    settling: Option<Session>,
    /// The generation that began when the panel closed without a choice.
    idle: Option<u64>,
    timer: Option<Retained<NSTimer>>,
    /// Present while the panel can outlast a loss of focus. It then closes when
    /// the user clicks in another application.
    clicks: Option<ClickObserver>,
    trace: bool,
}

thread_local! {
    static STATE: RefCell<Option<Controller>> = const { RefCell::new(None) };
}

// Starting and finishing each advance the generation. Background workers can
// discard obsolete work without touching the main thread's controller.
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

fn advance_generation() -> u64 {
    GENERATION.fetch_add(1, Ordering::AcqRel).wrapping_add(1)
}

/// AppKit can synchronously send a resign notification during orderOut:.
/// Ignore nested updates and report false for nested hit tests.
fn update<R: Default>(f: impl FnOnce(&mut Controller) -> R) -> R {
    STATE.with(|state| {
        let Ok(mut state) = state.try_borrow_mut() else {
            return R::default();
        };
        state.as_mut().map_or_else(R::default, f)
    })
}

pub(crate) fn start(mtm: MainThreadMarker, show: bool, trace: bool) -> Result<(), String> {
    let mut shortcuts = hotkeys::register(switching::hotkey)?;
    let same = !Pref::DisableSameApp.enabled() && Scope::current() != Scope::None;
    if let Err(error) = shortcuts.set_same_app_enabled(same) {
        eprintln!("{error}");
    }
    if !shortcuts.tab_available() {
        eprintln!("⌥ Tab kullanılamıyor. Menüden yeniden deneyin.");
    }
    let menu = Menu::new(mtm);
    menu.update(
        mtm,
        shortcuts.same_app_available(),
        shortcuts.tab_available(),
    );
    if trace {
        eprintln!(
            "ready ax={:?} capture={} same_app={}",
            Scope::current(),
            catalog::capture_allowed(),
            shortcuts.same_app_available()
        );
    }
    let app = Controller {
        mtm,
        shortcuts,
        history: History::default(),
        external: 0,
        icons: Icons::default(),
        menu,
        panel: Panel::new(mtm),
        queues: HashMap::new(),
        timer: None,
        clicks: None,
        active: None,
        settling: None,
        idle: None,
        trace,
    };
    // An immediate --show already needs a fresh list. Avoid competing with it.
    if !show {
        catalog::prepare_panel(app.panel.number(), trace);
        render::prepare_icons(mtm);
    }
    STATE.with(|state| state.replace(Some(app)));
    if show {
        DispatchQueue::main().exec_async(|| switching::shortcut(0));
    }
    Ok(())
}

/// The explicit --diagnose path runs before the UI or hotkeys are installed.
pub(crate) fn diagnose() -> Result<(), String> {
    let own_pid = std::process::id().cast_signed();
    let list = catalog::list(own_pid)?;
    println!(
        "windows={} ax={:?} screen_capture={}",
        list.len(),
        Scope::current(),
        catalog::capture_allowed()
    );
    let mut samples = Vec::with_capacity(100);
    for _ in 0..100 {
        let start = Instant::now();
        std::hint::black_box(catalog::list(own_pid)?);
        samples.push(start.elapsed().as_micros());
    }
    samples.sort_unstable();
    println!(
        "window_list_us n=100 median={} p95={}",
        samples[49], samples[94]
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{STATE, update};

    #[test]
    fn hit_test_declines_before_start_and_during_reentrant_updates() {
        assert!(!update(|_| true));
        STATE.with(|state| {
            let _borrow = state.borrow_mut();
            assert!(!update(|_| true));
        });
    }
}
