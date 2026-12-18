//! Main-thread event routing. AppKit callbacks enter through this module.
//! A switch owns its timers and requests only while the panel is in use.

mod actions;
mod commands;
mod input;
mod pointer;
mod render;
mod switching;

pub(crate) use commands::{command, sync_shortcuts};
pub(crate) use input::input;
pub(crate) use pointer::{
    end_tracking, on_toolbar, pointer_entered, pointer_exited, toolbar_action,
};
pub(crate) use switching::{ensure_panel_focus, lost_focus};

use crate::{
    session::Session,
    ui::{icons::Icons, menu::Menu, panel::Panel},
};
use alttab_core::History;
use alttab_macos::{
    catalog,
    hotkeys::{self, HotKeys},
    permissions::Scope,
    preferences::OptionKey as Pref,
};
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_foundation::NSTimer;
use std::{
    cell::RefCell,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

struct Controller {
    mtm: MainThreadMarker,
    panel: Panel,
    actions: DispatchRetained<DispatchQueue>,
    menu: Menu,
    shortcuts: HotKeys,
    history: History,
    icons: Icons,
    active: Option<Session>,
    timer: Option<Retained<NSTimer>>,
    trace: bool,
}

thread_local! {
    static STATE: RefCell<Option<Controller>> = const { RefCell::new(None) };
    static AFTER_UPDATE: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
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

/// AppKit runs a nested event loop for modal alerts. Release the controller
/// first so that activation and focus callbacks can still update its state.
pub(crate) fn after_update(action: impl FnOnce() + 'static) {
    if STATE.with(|state| state.try_borrow().is_ok()) {
        action();
    } else {
        AFTER_UPDATE.with_borrow_mut(|queue| queue.push(Box::new(action)));
    }
}

/// AppKit can synchronously send a resign notification during orderOut:.
/// Ignore nested updates and report false for nested hit tests.
fn update<R: Default>(f: impl FnOnce(&mut Controller) -> R) -> R {
    STATE.with(|state| {
        let Ok(mut state) = state.try_borrow_mut() else {
            return R::default();
        };
        let result = state.as_mut().map_or_else(R::default, f);
        drop(state);
        for action in AFTER_UPDATE.take() {
            action();
        }
        result
    })
}

pub(crate) fn start(mtm: MainThreadMarker, show: bool, trace: bool) -> Result<(), String> {
    let mut shortcuts = hotkeys::register(switching::shortcut)?;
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
        icons: Icons::default(),
        menu,
        panel: Panel::new(mtm),
        actions: DispatchQueue::new("com.local.alttabstudio.actions", DispatchQueueAttr::SERIAL),
        timer: None,
        active: None,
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

pub(crate) fn activated(pid: i32) {
    update(|app| app.history.activated(pid));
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
    use super::{STATE, after_update, update};
    use std::{cell::Cell, rc::Rc};

    #[test]
    fn nested_updates_do_not_show_a_prompt_while_state_is_borrowed() {
        let shown = Rc::new(Cell::new(false));
        let flag = Rc::clone(&shown);
        STATE.with(|state| {
            let _borrow = state.borrow_mut();
            after_update(move || {
                assert!(STATE.with(|s| s.try_borrow_mut().is_ok()));
                flag.set(true);
            });
            update(|_| ());
            assert!(!shown.get());
        });
        update(|_| ());
        assert!(shown.get());
        let immediate = Rc::clone(&shown);
        after_update(move || immediate.set(false));
        assert!(!shown.get());
    }

    #[test]
    fn hit_test_declines_before_start_and_during_reentrant_updates() {
        assert!(!update(|_| true));
        STATE.with(|state| {
            let _borrow = state.borrow_mut();
            assert!(!update(|_| true));
        });
    }
}
