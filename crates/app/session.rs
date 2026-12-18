//! One switch. The controller owns it until focus loss, release or cancellation.
//! Only plain window data enters the core. Per-session artwork stays on the UI thread.
mod candidates;
mod metadata;
mod page;
mod start;

#[cfg(test)]
mod tests;

pub(crate) use metadata::minimized_entry;

use crate::ui::{layout::Grid, toolbar::Selection};
use alttab_core::Deck;
use alttab_macos::{catalog::RegularApp, preview::Resolution};
use objc2::rc::Retained;
use objc2_app_kit::NSImage;
use objc2_foundation::NSRect;
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

pub(crate) struct Session {
    pub(crate) generation: u64,
    pub(crate) deck: Deck,
    pub(crate) holding: bool,
    pub(crate) ax: bool,
    pub(crate) same_app: bool,
    pub(crate) grid: Grid,
    pub(crate) screen: NSRect,
    pub(crate) shown: bool,
    // The first page can validate cached icons against this exact workspace
    // snapshot. Drop it immediately, before any asynchronous metadata arrives.
    initial_apps: Vec<RegularApp>,
    pub(crate) began: Instant,
    pub(crate) opening: crate::timing::Opening,
    pub(crate) pressed: Option<Selection>,
    pub(crate) searching: bool,
    can_quit: HashMap<i32, bool>,
    pub(crate) last_scroll: Option<Instant>,
    pub(crate) previews: HashMap<u32, Retained<NSImage>>,
    pub(crate) requested: Vec<u32>,
    pub(crate) preview_enabled: bool,
    pub(crate) resolution: Resolution,
    pub(crate) minimized: bool,
    group: bool,
    restricted: HashSet<i32>,
    counts: HashMap<i32, usize>,
    include_windowless: bool,
    pub(crate) navigated: bool,
    reverse: bool,
    front_windows_known: bool,
    screens: Vec<[f64; 4]>,
    filter: Option<usize>,
    front: i32,
}

impl Session {
    pub(crate) fn range(&self) -> std::ops::Range<usize> {
        let offset = self.deck.cursor() / self.grid.capacity * self.grid.capacity;
        offset..(offset + self.grid.capacity).min(self.deck.matches().len())
    }

    pub(crate) fn reverse_minimized(&self) -> bool {
        self.same_app && self.reverse
    }

    /// An early release may precede AX discovery. The front app can have
    /// either one visible document or all its documents in the Dock.
    pub(crate) fn pending_minimized(&self) -> Option<i32> {
        if !self.minimized || !self.can_manage() {
            return None;
        }
        if let Some(entry) = self.deck.current() {
            if entry.hidden || entry.minimized || !self.permits(entry.window.pid) {
                return None;
            }
            if entry.app_only() {
                return Some(entry.window.pid);
            }
        }
        (self.same_app
            && self.front > 0
            && self.permits(self.front)
            && !self.front_windows_known
            && self.filter.is_none()
            && !self.navigated
            && !self.searching
            && self.deck.query().is_empty()
            && self.deck.entries().len() <= 1)
            .then_some(self.front)
    }

    pub(crate) fn needs_exact_focus(&self, pid: i32) -> bool {
        self.filter.is_some()
            || self.same_app
            || self
                .deck
                .entries()
                .iter()
                .filter(|e| e.window.pid == pid)
                .nth(1)
                .is_some()
    }

    pub(crate) fn permits(&self, pid: i32) -> bool {
        self.ax && !self.restricted.contains(&pid)
    }

    pub(crate) fn can_manage(&self) -> bool {
        self.ax && !self.group
    }
}
