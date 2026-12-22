//! Platform-independent snapshot records and initial filtering.

use std::collections::HashSet;

/// A window description, detached from any native handle.
#[derive(Clone, Debug)]
pub struct Window {
    /// The window identifier, or zero if the system did not supply one.
    pub id: u32,
    /// Process identifier of the owner.
    pub pid: i32,
    /// User-visible application name.
    pub app: String,
    /// Empty when WindowServer omits the title, including for privacy.
    pub title: String,
    /// `[x, y, width, height]` in points relative to the main display's top left.
    pub bounds: [f64; 4],
}

/// What a card stands for, and so how a switch reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// A window on a desktop that is showing. No other state has a place in the
    /// window order.
    Visible,
    /// A window in the Dock. Switching restores it.
    Minimized,
    /// A window on a desktop that is not showing, for example in full screen.
    Away,
    /// An application that the user has hidden, with all its windows.
    Hidden,
    /// A running application without a known window. Never send window commands
    /// to such a placeholder.
    Windowless,
}

/// One switcher card, including minimized windows and application placeholders.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Window identity and searchable text.
    pub window: Window,
    /// Index into the session's display list.
    pub screen: usize,
    /// Where the window is at the moment, if there is one.
    pub state: State,
}

impl Entry {
    /// Whether commands such as closing can act on this window. They need one
    /// that is on screen or in the Dock. Switching works for every entry.
    pub fn manageable(&self) -> bool {
        matches!(self.state, State::Visible | State::Minimized)
    }
}

/// Whether two frames are the same. WindowServer and accessibility can differ by
/// a fraction of a point.
pub fn same_frame(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 1.0)
}

/// Return the index of the display with the greatest intersection.
///
/// Uses the first display on ties. Returns zero for an empty display list.
pub fn display(bounds: [f64; 4], displays: &[[f64; 4]]) -> usize {
    let [x, y, w, h] = bounds;
    let mut best = (0, 0.0);
    for (i, &[left, top, width, height]) in displays.iter().enumerate() {
        let area = ((x + w).min(left + width) - x.max(left)).max(0.0)
            * ((y + h).min(top + height) - y.max(top)).max(0.0);
        if area > best.1 {
            best = (i, area);
        }
    }
    best.0
}

/// Windows that may be a part of another one, such as a dialog that asks whether
/// to save its document. Only the application itself can tell.
///
/// Each of them lies on another window of the same application, but not in the
/// very same place. It is centered there, or it is smaller and has no title. The
/// result pairs its index with that of every such window, since a dialog can
/// open on another dialog. `windows` is in front-to-back order.
pub fn attachments(windows: &[Window]) -> Vec<(usize, usize)> {
    let area = |w: &Window| w.bounds[2] * w.bounds[3];
    let center = |w: &Window| w.bounds[0] + w.bounds[2] / 2.0;
    let overlap = |a: &Window, b: &Window| {
        (0..2).all(|i| {
            let end = |w: &Window| w.bounds[i] + w.bounds[i + 2];
            a.bounds[i] < end(b) && b.bounds[i] < end(a)
        })
    };
    let belongs = |part: &Window, whole: &Window| {
        let centered = (center(part) - center(whole)).abs() <= 1.0;
        let untitled = part.title.is_empty() && area(part) < area(whole);
        part.pid == whole.pid
            && (centered || untitled)
            && !same_frame(part.bounds, whole.bounds)
            && overlap(part, whole)
    };
    let mut pairs = Vec::new();
    for (i, part) in windows.iter().enumerate() {
        let behind = windows.iter().enumerate().skip(i + 1);
        let fitting = behind.filter(|(_, whole)| belongs(part, whole));
        pairs.extend(fitting.map(|(j, _)| (i, j)));
    }
    pairs
}

/// Filter a front-to-back snapshot and bring the current process's first
/// visible window to the front. Windows on other desktops follow the visible
/// ones. Display filtering precedes grouping so that an off-screen window
/// cannot hide a visible sibling.
///
/// With `individual_windows` disabled, keep one card per process.
pub fn prepare(
    entries: &mut Vec<Entry>,
    front: i32,
    same_app: bool,
    screen: Option<usize>,
    individual_windows: bool,
) {
    if same_app || screen.is_some() || !individual_windows {
        let mut seen = HashSet::new();
        entries.retain(|e| {
            (!same_app || e.window.pid == front)
                && screen.is_none_or(|s| s == e.screen)
                && (individual_windows || seen.insert(e.window.pid))
        });
    }
    if let Some(i) = entries
        .iter()
        .position(|e| e.window.pid == front && e.state != State::Away)
        && i != 0
    {
        entries[..=i].rotate_right(1);
    }
}
