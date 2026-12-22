//! Windows on desktops that are not showing, including those in full screen.
//!
//! `AXWindows` lists only the current desktop. A handle obtained there keeps
//! working from every other one, so remember each window that has been on
//! screen. WindowServer says which of them are still open and where. The main
//! window of an application is available from any desktop. Its other windows
//! stay unknown until their desktop has been visited once.

use super::{
    AxWindow, Element, actions, attribute, check, prepare,
    snapshot::{self, Description},
    unique,
};
use crate::catalog::{self, Place};
use alttab_core::{Window, same_frame};
use objc2_app_kit::NSRunningApplication;
use objc2_application_services::AXUIElement;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

/// How many windows to remember. Older ones are forgotten.
const LIMIT: usize = 128;

struct Handle(Element);

// SAFETY: An AXUIElement names an object in another process and has an atomic
// reference count. Nothing in it belongs to the thread that received it. The
// mutex around each handle admits one thread at a time.
unsafe impl Send for Handle {}

/// A window with a known handle. Its title is never kept.
struct Seen {
    id: u32,
    pid: i32,
    handle: Mutex<Handle>,
}

static SEEN: Mutex<Vec<Arc<Seen>>> = Mutex::new(Vec::new());

/// Identifiers of windows their applications have listed, the latest last. They
/// give no access, so they stay even while no handle is kept.
static LISTED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Never send a request from `work`. The shortcut waits for this lock.
fn with_seen<R: Default>(work: impl FnOnce(&mut Vec<Arc<Seen>>) -> R) -> R {
    SEEN.lock()
        .map_or_else(|_| R::default(), |mut seen| work(&mut seen))
}

fn learn(seen: &mut Vec<Arc<Seen>>, id: u32, pid: i32, element: Element) {
    // A window that was closed and opened again has a new handle.
    seen.retain(|old| old.id != id);
    if seen.len() == LIMIT {
        seen.remove(0);
    }
    seen.push(Arc::new(Seen {
        id,
        pid,
        handle: Mutex::new(Handle(element)),
    }));
}

/// Everything known about one application's windows.
#[derive(Clone, Debug, Default)]
pub struct AppWindows {
    /// On the desktop that is showing or in the Dock.
    pub here: Vec<AxWindow>,
    /// On other desktops, and within reach of [`reveal`].
    pub away: Vec<Window>,
}

impl AppWindows {
    /// Whether no window is known. The application can still have some on
    /// desktops that have not been visited yet.
    pub fn is_empty(&self) -> bool {
        self.here.is_empty() && self.away.is_empty()
    }
}

/// Which windows have to stay within reach once another desktop is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// None. Nothing is remembered. Only the main window is reported from
    /// another desktop, out of reach of [`reveal`].
    CurrentDesktop,
    /// All of them. Remember every window that is on screen.
    AllDesktops,
}

/// Read an application's windows, including minimized ones. This performs
/// synchronous cross-process requests.
///
/// # Errors
///
/// Fails without access to the application or if it does not answer in time.
pub fn windows(pid: i32, reach: Reach) -> Result<AppWindows, String> {
    let before = on_screen(pid)?;
    let mut listing = snapshot::list(pid)?;
    let main = listing.elsewhere.take();
    let (here, elements): (Vec<_>, Vec<_>) = listing.read(pid, false)?.into_iter().unzip();
    note_listed(&here, &before);
    if reach == Reach::CurrentDesktop {
        let main = main.map(|element| find_main(pid, &element)).transpose()?;
        let away = main.flatten().into_iter().collect();
        return Ok(AppWindows { here, away });
    }
    let new_main = main
        .map(|element| Ok::<_, String>(new_main(pid, &element)?.map(|id| (id, element))))
        .transpose()?
        .flatten();
    let visible = on_screen(pid)?;
    // The application may have answered from another desktop than the one in
    // the list. Remember nothing then. It will be asked again.
    if same_windows(&before, &visible) {
        let ids = identify(&here, &visible);
        with_seen(|seen| {
            // The front window comes last, because the latest is listed first.
            for (element, id) in elements.into_iter().zip(ids).rev() {
                if let Some(id) = id {
                    learn(seen, id, pid, element);
                }
            }
            if let Some((id, element)) = new_main {
                learn(seen, id, pid, element);
            }
        });
    }
    let away = reachable(&visible, Some(pid))?
        .into_iter()
        .map(|(window, seen)| titled(window, &seen))
        .collect();
    Ok(AppWindows { here, away })
}

fn on_screen(pid: i32) -> Result<Vec<Window>, String> {
    catalog::list_for(std::process::id().cast_signed(), Some(pid))
}

/// Whether both lists name the same windows. Their order does not matter.
fn same_windows(a: &[Window], b: &[Window]) -> bool {
    a.len() == b.len() && a.iter().all(|a| b.iter().any(|b| a.id == b.id))
}

/// The identifier of a main window that is on a desktop not visited yet.
fn new_main(pid: i32, element: &AXUIElement) -> Result<Option<u32>, String> {
    let known = with_seen(|seen| missing(seen, &[], Some(pid)));
    let is_main = |seen: &Arc<Seen>| seen.handle.lock().is_ok_and(|handle| *handle.0 == *element);
    if known.iter().any(is_main) {
        return Ok(None);
    }
    Ok(find_main(pid, element)?.map(|main| main.id))
}

/// The record of a main window on another desktop. Compare it with every window
/// of the application over there, not just with the known ones: windows in full
/// screen all have the same frame.
fn find_main(pid: i32, element: &AXUIElement) -> Result<Option<Window>, String> {
    let Ok(Description::Window(main)) = snapshot::describe(pid, element) else {
        return Ok(None); // It may have closed since.
    };
    let mut records = catalog::elsewhere(pid)?;
    let ids = identify(&[main], &records);
    records.retain(|record| ids.contains(&Some(record.id)));
    note(ids);
    Ok(records.pop())
}

/// Remember which of the `records` an application lists as its `windows`.
pub(super) fn note_listed(windows: &[AxWindow], records: &[Window]) {
    note(identify(windows, records));
}

fn note(ids: Vec<Option<u32>>) {
    if let Ok(mut listed) = LISTED.lock() {
        for id in ids.into_iter().flatten() {
            listed.retain(|&old| old != id);
            if listed.len() == LIMIT {
                listed.remove(0);
            }
            listed.push(id);
        }
    }
}

/// Whether an application has listed this window before. It never lists a sheet
/// or a popover.
pub(super) fn is_known(id: u32) -> bool {
    LISTED.lock().is_ok_and(|listed| listed.contains(&id))
}

/// Drop every handle. From then on no window on another desktop can be reached
/// until it has been seen again.
pub fn forget() {
    with_seen(Vec::clear);
}

/// Windows on other desktops, the ones seen last first. This asks only
/// WindowServer, so an application that does not respond cannot delay it.
/// `visible` is the current snapshot.
///
/// # Errors
///
/// Fails if WindowServer does not answer in time.
pub fn away(visible: &[Window], only: Option<i32>) -> Result<Vec<Window>, String> {
    let mut hidden = once_each(is_hidden);
    Ok(reachable(visible, only)?
        .into_iter()
        .map(|(window, _)| window)
        // Hiding an application leaves its windows in full screen where they are.
        .filter(|window| !hidden(window.pid))
        .collect())
}

/// An application that has quit is not hidden.
fn is_hidden(pid: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .is_some_and(|app| app.isHidden())
}

/// Test each application only once.
fn once_each(test: impl Fn(i32) -> bool) -> impl FnMut(i32) -> bool {
    let mut known = HashMap::new();
    move |pid| *known.entry(pid).or_insert_with(|| test(pid))
}

/// Its current record together with its handle.
type Reachable = (Window, Arc<Seen>);

/// Remembered windows that are open on another desktop.
fn reachable(visible: &[Window], only: Option<i32>) -> Result<Vec<Reachable>, String> {
    let known = with_seen(|seen| missing(seen, visible, only));
    let ids: Vec<_> = known.iter().map(|seen| seen.id).collect();
    let (away, gone) = sort_out(known, catalog::locate(&ids)?, once_each(is_hidden));
    if !gone.is_empty() {
        with_seen(|seen| seen.retain(|known| !gone.iter().any(|old| Arc::ptr_eq(old, known))));
    }
    Ok(away)
}

/// Tell the windows on other desktops from those to forget. A window that is
/// closed, minimized or behind another tab is seen again if it returns. One of
/// a hidden application can return on a desktop that is not showing.
fn sort_out(
    known: Vec<Arc<Seen>>,
    places: Vec<Place>,
    mut hidden: impl FnMut(i32) -> bool,
) -> (Vec<Reachable>, Vec<Arc<Seen>>) {
    let mut away = Vec::new();
    let mut gone = Vec::new();
    for (seen, place) in known.into_iter().zip(places) {
        match place {
            Place::Elsewhere(window) => away.push((window, seen)),
            Place::Nowhere if !hidden(seen.pid) => gone.push(seen),
            Place::Here | Place::Nowhere => {}
        }
    }
    (away, gone)
}

/// Owners of visible windows that could not be reached from another desktop.
pub fn unknown_owners(visible: &[Window]) -> Vec<i32> {
    let mut owners = with_seen(|seen| {
        visible
            .iter()
            .filter(|window| seen.iter().all(|known| known.id != window.id))
            .map(|window| window.pid)
            .collect::<Vec<_>>()
    });
    owners.sort_unstable();
    owners.dedup();
    owners
}

/// Make a window on another desktop the main window of its application. Once the
/// application becomes active, macOS can show its desktop. See [`insist`].
///
/// # Errors
///
/// Fails if the window was never seen or has closed since, and if its
/// application rejects the request or does not answer in time.
pub fn reveal(target: &Window) -> Result<(), String> {
    request(target, |window| {
        check(actions::set_flag(window, "AXMain", true))
    })
}

/// Progress of a switch to a window on another desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// The window is showing, or it is no longer open.
    Settled,
    /// Its application is active without it. The window was asked for again.
    Asked,
    /// Its application is not active yet.
    Waiting,
}

/// Check on a window whose application was activated after [`reveal`].
///
/// If the application also has a window on the current desktop, macOS brings
/// that one forward and goes on to the main window only some of the time. An
/// application that is already active changes the desktop on request.
///
/// # Errors
///
/// Fails for the same reasons as [`reveal`].
pub fn insist(target: &Window) -> Result<Arrival, String> {
    if !matches!(catalog::locate(&[target.id])?[..], [Place::Elsewhere(_)]) {
        return Ok(Arrival::Settled);
    }
    let app = snapshot::application(target.pid)?;
    let active = attribute(&app, "AXFrontmost")?;
    if !actions::flag(&active)? {
        return Ok(Arrival::Waiting);
    }
    request(target, |window| {
        // Some apps implement only one of the two.
        let main = check(actions::set_flag(window, "AXMain", true));
        actions::invoke(window, "AXRaise").or(main)
    })?;
    Ok(Arrival::Asked)
}

fn request(
    target: &Window,
    send: impl FnOnce(&AXUIElement) -> Result<(), String>,
) -> Result<(), String> {
    let seen = with_seen(|seen| {
        seen.iter()
            .find(|window| window.id == target.id && window.pid == target.pid)
            .cloned()
    })
    .ok_or("Pencere artık kullanılamıyor.")?;
    let handle = seen
        .handle
        .lock()
        .map_err(|_| "Pencere artık kullanılamıyor.")?;
    prepare(&handle.0, target.pid)?;
    send(&handle.0)
}

/// Remembered windows that are not on screen, the ones seen last first.
fn missing(seen: &[Arc<Seen>], visible: &[Window], only: Option<i32>) -> Vec<Arc<Seen>> {
    seen.iter()
        .rev()
        .filter(|known| only.is_none_or(|pid| pid == known.pid))
        .filter(|known| visible.iter().all(|window| window.id != known.id))
        .cloned()
        .collect()
}

/// Without permission to record the screen, macOS withholds the title.
fn titled(mut window: Window, seen: &Seen) -> Window {
    if window.title.is_empty()
        && let Ok(handle) = seen.handle.lock()
        && let Ok(Description::Window(described)) = snapshot::describe(seen.pid, &handle.0)
    {
        window.title = described.title;
    }
    window
}

/// WindowServer identifiers of Accessibility windows, by title and frame.
/// Nothing maps one to the other, so skip what is ambiguous in either list.
fn identify(windows: &[AxWindow], records: &[Window]) -> Vec<Option<u32>> {
    type Test = fn(&AxWindow, &Window) -> bool;
    let same_place: Test = |w, r| !w.minimized && same_frame(w.bounds, r.bounds);
    let same_title: Test =
        |w, r| !w.minimized && w.title == r.title && same_frame(w.bounds, r.bounds);
    windows
        .iter()
        .map(|window| {
            [same_title, same_place].into_iter().find_map(|test| {
                let record = unique(records.iter().filter(|record| test(window, record)))?;
                unique(windows.iter().filter(|other| test(other, record)))?;
                Some(record.id)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: [f64; 4] = [40.0, 60.0, 800.0, 600.0];
    const FULL: [f64; 4] = [0.0, 0.0, 2560.0, 1440.0];

    /// An application element stands in for a window. No request is sent.
    fn element(pid: i32) -> Element {
        // SAFETY: Creating an element only stores the positive pid.
        unsafe { AXUIElement::new_application(pid) }
    }

    fn described(title: &str, bounds: [f64; 4]) -> AxWindow {
        AxWindow {
            title: title.into(),
            bounds,
            minimized: false,
        }
    }

    fn record(id: u32, title: &str, bounds: [f64; 4]) -> Window {
        Window {
            id,
            pid: 7,
            app: "Editör".into(),
            title: title.into(),
            bounds,
        }
    }

    #[test]
    fn titles_tell_windows_with_the_same_frame_apart() {
        let windows = [described("A", FULL), described("B", FULL)];
        let records = [record(1, "B", FULL), record(2, "A", FULL)];
        assert_eq!(identify(&windows, &records), [Some(2), Some(1)]);
        // Two documents of the same name in the same place stay unknown.
        let twins = [described("A", FULL), described("A", FULL)];
        assert_eq!(identify(&twins, &records), [None, None]);
        let records = [record(1, "A", FULL), record(2, "A", FULL)];
        assert_eq!(identify(&windows, &records), [None, None]);
    }

    #[test]
    fn a_withheld_or_different_title_is_matched_by_a_unique_frame() {
        let windows = [described("A – Editör", PLACE), described("B", FULL)];
        for title in ["", "A"] {
            let mut rounded = PLACE;
            rounded[1] += 0.5;
            let records = [record(1, title, rounded), record(2, "B", FULL)];
            assert_eq!(identify(&windows, &records), [Some(1), Some(2)]);
        }
        let hidden = [record(1, "", FULL), record(2, "", FULL)];
        assert_eq!(identify(&windows, &hidden), [None, None]);
        assert_eq!(identify(&windows, &[]), [None, None]);
    }

    #[test]
    fn a_window_in_the_dock_never_receives_a_visible_identifier() {
        let mut windows = [described("A", PLACE), described("A", PLACE)];
        windows[0].minimized = true;
        assert_eq!(
            identify(&windows, &[record(5, "A", PLACE)]),
            [None, Some(5)]
        );
        assert_eq!(identify(&windows[..1], &[record(5, "A", PLACE)]), [None]);
    }

    #[test]
    fn the_latest_handle_replaces_the_old_one_and_the_list_is_bounded() {
        let mut seen = Vec::new();
        for id in 1..=LIMIT as u32 + 5 {
            learn(&mut seen, id, 7, element(7));
        }
        assert_eq!(seen.len(), LIMIT);
        assert_eq!(seen[0].id, 6);
        learn(&mut seen, 6, 7, element(8));
        assert_eq!(seen.len(), LIMIT);
        let last = seen.last().map(|window| (window.id, window.pid));
        assert_eq!(last, Some((6, 7)));
        let same = |window: &Seen, pid| window.handle.lock().is_ok_and(|h| h.0 == element(pid));
        assert!(seen.last().is_some_and(|window| same(window, 8)));
        assert!(seen.iter().filter(|window| window.id == 6).count() == 1);
    }

    #[test]
    fn a_window_stays_known_once_its_application_has_listed_it() {
        let [document, sheet] = [u32::MAX - 11, u32::MAX - 12];
        let records = [record(sheet, "", PLACE), record(document, "", FULL)];
        note_listed(&[described("A", FULL)], &records);
        assert!(is_known(document) && !is_known(sheet));
        // Handles are dropped while other desktops are left out.
        forget();
        assert!(is_known(document));
        // The latest ones replace it. No other test uses these numbers.
        let later = |n: usize| u32::MAX - 100 - n as u32;
        for n in 0..LIMIT {
            note_listed(&[described("A", FULL)], &[record(later(n), "", FULL)]);
        }
        assert!(is_known(later(0)) && !is_known(document));
    }

    #[test]
    fn only_windows_missing_from_the_screen_are_looked_up() {
        let mut seen = Vec::new();
        for (id, pid) in [(1, 7), (2, 7), (3, 8), (4, 8)] {
            learn(&mut seen, id, pid, element(pid));
        }
        let visible = [record(2, "", PLACE), record(9, "", PLACE)];
        let missing = |visible: &[Window], only| -> Vec<u32> {
            missing(&seen, visible, only).iter().map(|w| w.id).collect()
        };
        assert_eq!(missing(&visible, None), [4, 3, 1]);
        assert_eq!(missing(&visible, Some(7)), [1]);
        assert_eq!(missing(&[], Some(8)), [4, 3]);
        assert!(missing(&visible, Some(9)).is_empty());
    }

    #[test]
    fn a_hidden_application_keeps_its_windows_within_reach() {
        let mut seen = Vec::new();
        for (id, pid) in [(1, 7), (2, 7), (3, 8), (4, 8), (5, 8)] {
            learn(&mut seen, id, pid, element(pid));
        }
        let places = vec![
            Place::Nowhere,
            Place::Elsewhere(record(2, "", FULL)),
            Place::Nowhere,
            Place::Here,
            Place::Elsewhere(record(5, "", FULL)),
        ];
        let (away, gone) = sort_out(seen, places, |pid| pid == 7);
        assert_eq!(away.iter().map(|(w, _)| w.id).collect::<Vec<_>>(), [2, 5]);
        assert_eq!(gone.iter().map(|seen| seen.id).collect::<Vec<_>>(), [3]);
    }

    #[test]
    fn a_change_of_desktop_during_the_request_is_noticed() {
        let list = |ids: &[u32]| -> Vec<_> { ids.iter().map(|&id| record(id, "", FULL)).collect() };
        let both = list(&[1, 2]);
        assert!(same_windows(&[], &[]));
        assert!(same_windows(&both, &list(&[2, 1])));
        for other in [&[][..], &[1], &[1, 3], &[1, 2, 3]] {
            assert!(!same_windows(&both, &list(other)));
            assert!(!same_windows(&list(other), &both));
        }
    }

    #[test]
    fn a_window_that_was_never_seen_is_not_addressed() {
        let target = record(u32::MAX - 1, "", PLACE);
        assert!(reveal(&target).is_err_and(|e| e.contains("kullanılamıyor")));
        assert_eq!(unknown_owners(&[target.clone(), target]), [7]);
        assert!(unknown_owners(&[]).is_empty());
    }

    #[test]
    fn a_window_that_has_closed_is_not_asked_for_again() {
        let target = record(u32::MAX - 1, "", PLACE);
        // Without a login session there is no list to look it up in.
        assert!(matches!(insist(&target), Ok(Arrival::Settled) | Err(_)));
    }
}
