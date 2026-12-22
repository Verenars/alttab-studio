//! Take a fresh snapshot, determine the target display and resolve permissions
//! before presenting any entries. Keep the original front application across focus changes.
use super::{
    Session,
    candidates::{self, Candidates, Policy},
};
use crate::{timing::Opening, ui::layout::Grid};
use alttab_core::{Deck, Entry, History, State, Window};
use alttab_macos::{
    accessibility, catalog, permissions::Scope, preferences::OptionKey as Pref, preview::Resolution,
};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen, NSWorkspace};
use objc2_foundation::NSRect;
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

/// What the controller knows before the panel opens.
pub(crate) struct Request {
    pub(crate) generation: u64,
    /// Zero opens the panel without a held key.
    pub(crate) step: i32,
    /// The application in use when one of our own dialogs is in front.
    pub(crate) external: i32,
    pub(crate) began: Instant,
    pub(crate) trace: bool,
}

impl Session {
    pub(crate) fn start(
        mtm: MainThreadMarker,
        request: Request,
        history: &mut History,
        prepare: Option<impl FnOnce()>,
    ) -> Result<Self, String> {
        let Request {
            generation,
            step,
            external,
            began,
            trace,
        } = request;
        let mut opening = Opening::start(trace, began);
        opening.mark("prepare_check");
        let same_app = step.abs() == 2;
        let policy = Policy::read(same_app);
        opening.mark("permission");
        let initial_apps = if policy.needs_apps() {
            catalog::regular_apps(mtm)
        } else {
            Vec::new()
        };
        opening.mark("app_request");
        let own = std::process::id().cast_signed();
        let front = NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map_or(0, |a| a.processIdentifier());
        // One of our dialogs has no windows to offer. Use those behind it.
        let front = if same_app && front == own {
            external
        } else {
            front
        };
        opening.mark("front");
        let only = same_app.then_some(front);
        let (scope, include_away) = (policy.scope, policy.away);
        let read = move || {
            let mut visible = catalog::list_for(own, only)?;
            accessibility::drop_attached(&mut visible, |pid| scope.permits(pid));
            let away = if include_away {
                accessibility::away(&visible, only)?
            } else {
                Vec::new()
            };
            Ok::<_, String>((visible, away))
        };
        // The frontmost application must be sampled before requesting panel focus.
        let pending = prepare.map(|focus| {
            let job = catalog::Pending::request(read);
            opening.mark("dispatch");
            focus();
            opening.mark("focus");
            job
        });
        let Displays {
            frames,
            target,
            visible: area,
            resolution,
        } = Displays::read(mtm, &mut opening)?;
        let filter = policy.current_screen.then_some(target);
        let (visible, elsewhere) = match pending {
            Some(job) => job.collect()?,
            None => read()?,
        };
        opening.mark("snapshot_wait");
        let entry = |window: Window, state| Entry {
            screen: alttab_core::display(window.bounds, &frames),
            window,
            state,
        };
        let entries = visible
            .into_iter()
            .map(|window| entry(window, State::Visible))
            .chain(
                elsewhere
                    .into_iter()
                    .map(|window| entry(window, State::Away)),
            )
            .collect::<Vec<_>>();
        opening.mark("catalog");
        // Nothing is in use here if the display filter leaves that window out.
        let in_use = candidates::left_out(&entries, front, filter).map_or(front, |entry| {
            history.selected(entry);
            0
        });
        let owner = if same_app { front } else { in_use };
        let mut candidates = Candidates::from_snapshot(entries, &policy, owner, filter, |pid| {
            policy.scope.permits(pid)
        });
        opening.mark("candidates");
        if !initial_apps.is_empty() {
            candidates.include_apps(&policy, target, &initial_apps);
        }
        let Candidates {
            mut entries,
            restricted,
            counts,
        } = candidates;
        let group = policy.group;
        opening.mark("apps");
        history.sort(&mut entries, in_use, |pid| {
            group || restricted.contains(&pid)
        });
        let deck = Deck::new(entries, in_use, step);
        let compact = Pref::Compact.enabled();
        let grid = Grid::new(deck.entries().len(), compact, area.size);
        opening.mark("sort");
        Ok(Self {
            generation,
            deck,
            holding: step != 0,
            repeat: None,
            ax: policy.scope != Scope::None,
            same_app,
            grid,
            screen: area,
            began,
            opening,
            group,
            restricted,
            counts,
            include_windowless: policy.windowless,
            navigated: false,
            reverse: step < 0,
            answered: HashSet::new(),
            leaving: HashSet::new(),
            awaited: HashSet::new(),
            previews: HashMap::new(),
            requested: Vec::new(),
            shown: false,
            initial_apps,
            pressed: None,
            searching: false,
            can_quit: HashMap::new(),
            last_scroll: None,
            unsettled: None,
            shifted: None,
            thinned: false,
            choosing: false,
            preview_enabled: !compact && Pref::Previews.enabled(),
            resolution,
            minimized: policy.minimized,
            away: policy.away,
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
        let mut frames = Vec::with_capacity(screens.count());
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
            if contains_pointer([x, y, w, h], mouse.x, mouse.y) {
                target = i;
            }
        }

        let selected = screens.objectAtIndex(target);
        let visible = selected.visibleFrame();
        let resolution = Resolution::for_display(selected.backingScaleFactor());
        opening.mark("frames");
        Ok(Self {
            frames,
            target,
            visible,
            resolution,
        })
    }
}

/// Unflipped AppKit screen coordinates include the top and left edges.
fn contains_pointer([x, y, width, height]: [f64; 4], mx: f64, my: f64) -> bool {
    (x..x + width).contains(&mx) && y < my && my <= y + height
}

#[cfg(test)]
mod tests {
    use super::contains_pointer;

    #[test]
    fn screen_boundaries_belong_to_exactly_one_display() {
        let lower = [0., 0., 1512., 982.];
        let upper = [0., 982., 1920., 1080.];
        assert!(contains_pointer(lower, 100., 982.));
        assert!(!contains_pointer(upper, 100., 982.));
        assert!(contains_pointer(upper, 0., 982.5));
        assert!(contains_pointer(upper, 100., 2062.));
        assert!(!contains_pointer(lower, 1512., 50.));
        assert!(contains_pointer([-1512., 0., 1512., 982.], -1., 982.));
    }
}
