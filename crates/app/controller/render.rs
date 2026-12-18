//! Present the active page first. Attach previews and AX metadata only while
//! the originating switch is current.

use super::{Controller, generation, update};
use crate::{session::Session, ui::icons::Icons};
use alttab_macos::{accessibility, catalog, permissions, preview};
use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::NSImage;
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGImage;
use objc2_foundation::NSSize;

/// Register observers once, then warm a bounded number of icons. Each
/// queued request yields to a switch. No window content is read here.
pub(super) fn prepare_icons(mtm: MainThreadMarker) {
    let initial = generation();
    for app in catalog::regular_apps(mtm)
        .into_iter()
        .take(Icons::STARTUP_LIMIT)
    {
        DispatchQueue::main().exec_async(move || {
            if generation() == initial
                && !app.application.isTerminated()
                && app.application.processIdentifier() == app.pid
            {
                update(|controller| {
                    let _ = controller.icons.get(app.pid, Some(&app.application));
                });
            }
        });
    }
}

/// Refresh after dismissal, one icon per main-queue turn. If another switch
/// starts, the remaining entries stay marked until that panel closes.
pub(super) fn refresh_icons(requested: u64) {
    DispatchQueue::main().exec_async(move || {
        if generation() == requested && update(|app| app.icons.refresh_one()) {
            refresh_icons(requested);
        }
    });
}

impl Controller {
    pub(super) fn render(&mut self) {
        let Some(session) = &mut self.active else {
            return;
        };
        session.opening.mark("modifiers");
        let page = session.page(&mut self.icons);
        session.opening.mark("page");
        self.panel
            .render(session.screen, page, &mut session.opening);
        if session.pressed.is_none() {
            let point = self.panel.pointer();
            session.opening.mark("pointer");
            self.panel.toolbar.update(session.hovered(point));
        }
        session.opening.mark("hover");
        if !session.shown {
            if self.trace {
                eprintln!(
                    "panel={} ordered in {:?}",
                    self.panel.number(),
                    session.began.elapsed()
                );
                session.opening.report();
                eprintln!("panel_key_visible={}", self.panel.ready_for_input());
            }
            session.shown = true;
        }
        if session.preview_enabled {
            request_previews(session);
        }
    }
}

fn request_previews(session: &mut Session) {
    let ids = session.visible_ids();
    if ids == session.requested {
        return;
    }
    session.previews.retain(|id, _| ids.contains(id));
    // Narrowing a search doesn't make work for the surviving cards stale.
    if !ids.is_empty() && ids.iter().all(|id| session.requested.contains(id)) {
        preview::restrict(&ids);
        session.requested = ids;
        return;
    }
    let needed = ids
        .iter()
        .filter(|id| !session.previews.contains_key(id))
        .copied()
        .collect();
    session.requested = ids;
    preview::request(
        session.generation,
        needed,
        session.resolution,
        preview_ready,
    );
}

fn preview_ready(generation: u64, id: u32, img: CFRetained<CGImage>) {
    update(|app| {
        if let Some(session) = &mut app.active
            && session.generation == generation
        {
            let range = session.range();
            let Some(slot) = session.deck.matches()[range.clone()]
                .iter()
                .position(|&index| session.deck.entries()[index].window.id == id)
            else {
                return;
            };
            let size = NSSize::new(
                CGImage::width(Some(&img)) as f64,
                CGImage::height(Some(&img)) as f64,
            );
            let image = NSImage::initWithCGImage_size(NSImage::alloc(), &img, size);
            app.panel
                .preview(slot, session.grid.card(slot, range.len()), &image);
            session.previews.insert(id, image);
            if app.trace {
                eprintln!(
                    "preview {}x{} at {:?}",
                    size.width,
                    size.height,
                    session.began.elapsed()
                );
            }
        }
    });
}

pub(super) fn load_metadata(session: &Session, mtm: MainThreadMarker) {
    let targets = session.metadata_targets(mtm);
    if targets.is_empty() {
        return;
    }
    let requested = session.generation;
    let qos = GlobalQueueIdentifier::QualityOfService(DispatchQoS::UserInitiated);
    DispatchQueue::global_queue(qos).exec_async(move || {
        for (pid, app_name) in targets {
            if generation() != requested {
                break;
            }
            if permissions::check_action(pid)
                && let Ok(windows) = accessibility::windows(pid)
            {
                DispatchQueue::main().exec_async(move || {
                    update(|app| {
                        if let Some(session) = &mut app.active
                            && session.generation == requested
                            && session.enrich(pid, &app_name, windows, &app.history)
                        {
                            app.render();
                        }
                    })
                });
            }
        }
    });
}
