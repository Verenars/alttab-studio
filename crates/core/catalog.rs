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

/// One switcher card, including minimized windows and application placeholders.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Window identity and searchable text.
    pub window: Window,
    /// Index into the session's display list.
    pub screen: usize,
    /// Whether switching to this window requires restoring it.
    pub minimized: bool,
    /// Whether the owner application is hidden.
    pub hidden: bool,
}

impl Entry {
    /// A running application without a currently exposed WindowServer record.
    /// Never send window mutations to this placeholder.
    pub fn app_only(&self) -> bool {
        self.window.id == 0 && !self.minimized && !self.hidden
    }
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

/// Filter a front-to-back snapshot and bring the current process's first
/// visible window to the front. Display filtering precedes grouping so that
/// an off-screen window cannot hide a visible sibling.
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
    if let Some(i) = entries.iter().position(|e| e.window.pid == front)
        && i != 0
    {
        entries[..=i].rotate_right(1);
    }
}
