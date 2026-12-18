//! Take a fresh snapshot, determine the target display and resolve permissions
//! before presenting any entries. Keep the original front application across focus changes.
use super::{
    Session,
    candidates::{Candidates, Policy},
};
use crate::{timing::Opening, ui::layout::Grid};
use alttab_core::{Deck, Entry, History};
use alttab_macos::{
    catalog, permissions::Scope, preferences::OptionKey as Pref, preview::Resolution,
};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen, NSWorkspace};
use objc2_foundation::NSRect;
use std::{collections::HashMap, time::Instant};

impl Session {
    pub(crate) fn start(
        mtm: MainThreadMarker,
        generation: u64,
        step: i32,
        history: &mut History,
        trace: bool,
        began: Instant,
        prepare: Option<impl FnOnce()>,
    ) -> Result<Self, String> {
        let mut opening = Opening::start(trace, began);
        opening.mark("prepare_check");
        let front = NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map_or(0, |a| a.processIdentifier());
        let same_app = step.abs() == 2;
        opening.mark("front");
        let own = std::process::id().cast_signed();
        let only = same_app.then_some(front);
        let policy = Policy::read(same_app);
        let need_apps = policy.needs_apps();
        opening.mark("permission");
        // The frontmost application must be sampled before requesting panel focus.
        let pending = prepare.map(|focus| {
            let job = catalog::Pending::request(move || catalog::list_for(own, only));
            let apps = need_apps.then(catalog::RegularApps::request);
            opening.mark("dispatch");
            focus();
            opening.mark("focus");
            (job, apps)
        });
        let Displays {
            frames,
            target,
            visible,
            resolution,
        } = Displays::read(mtm, &mut opening)?;
        let filter = policy.current_screen.then_some(target);
        let (windows, app_job) = match pending {
            Some((job, apps)) => (job.collect()?, apps),
            None => (catalog::list_for(own, only)?, None),
        };
        opening.mark("snapshot_wait");
        let entries = windows
            .into_iter()
            .map(|window| {
                let screen = alttab_core::display(window.bounds, &frames);
                Entry {
                    window,
                    screen,
                    minimized: false,
                    hidden: false,
                }
            })
            .collect::<Vec<_>>();
        opening.mark("catalog");
        let mut candidates = Candidates::from_snapshot(entries, &policy, front, filter, |pid| {
            policy.scope.permits(pid)
        });
        if need_apps {
            let processes = match app_job {
                Some(job) => job.collect()?,
                None => catalog::regular_apps(),
            };
            opening.mark("app_wait");
            candidates.include_apps(&policy, target, processes);
        }
        let Candidates {
            mut entries,
            restricted,
            counts,
        } = candidates;
        let group = policy.group;
        opening.mark("apps");
        history.sort(&mut entries, front, group);
        let deck = Deck::new(entries, front, step);
        let compact = Pref::Compact.enabled();
        let grid = Grid::new(deck.entries().len(), compact, visible.size);
        opening.mark("sort");
        Ok(Self {
            generation,
            deck,
            holding: step != 0,
            ax: policy.scope != Scope::None,
            same_app,
            grid,
            screen: visible,
            began,
            opening,
            group,
            restricted,
            counts,
            include_windowless: policy.windowless,
            navigated: false,
            reverse: step < 0,
            front_windows_known: false,
            previews: HashMap::new(),
            requested: Vec::new(),
            shown: false,
            pressed: None,
            searching: false,
            can_quit: HashMap::new(),
            last_scroll: None,
            preview_enabled: !compact && Pref::Previews.enabled(),
            resolution,
            minimized: !group && policy.minimized,
            screens: frames,
            filter,
            front,
        })
    }
}

struct Displays {
    frames: Vec<[f64; 4]>,
    target: usize,
    visible: NSRect,
    resolution: Resolution,
}

impl Displays {
    fn read(mtm: MainThreadMarker, opening: &mut Opening) -> Result<Self, String> {
        let screens = NSScreen::screens(mtm);
        let main = screens.firstObject().ok_or("Ekran bulunamadı.")?.frame();
        opening.mark("screens");
        let mouse = NSEvent::mouseLocation();
        opening.mark("mouse");
        let mut target = 0;
        let mut visible = main;
        let mut frames = Vec::new();
        for i in 0..screens.count() {
            let screen = screens.objectAtIndex(i);
            let frame = screen.frame();
            let (x, y, w, h) = (
                frame.origin.x,
                frame.origin.y,
                frame.size.width,
                frame.size.height,
            );
            frames.push([x, main.size.height - y - h, w, h]);
            if (x..x + w).contains(&mouse.x) && (y..y + h).contains(&mouse.y) {
                target = i;
                visible = screen.visibleFrame();
            }
        }

        let resolution =
            Resolution::for_display(screens.objectAtIndex(target).backingScaleFactor());
        opening.mark("frames");
        Ok(Self {
            frames,
            target,
            visible,
            resolution,
        })
    }
}
