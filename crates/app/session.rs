//! One switch. The controller owns it from the shortcut until the panel closes.
//! Only plain window data enters the core. Per-session artwork stays on the UI thread.
mod candidates;
mod metadata;
mod page;
mod repeat;
mod start;

#[cfg(test)]
mod tests;

pub(crate) use metadata::ask;
pub(crate) use repeat::Repeat;
pub(crate) use start::Request;

use crate::ui::{layout::Grid, toolbar::Selection};
use alttab_core::{Deck, Entry, State, Window};
use alttab_macos::{catalog::RegularApp, preview::Resolution};
use objc2::rc::Retained;
use objc2_app_kit::NSImage;
use objc2_foundation::NSRect;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

pub(crate) struct Session {
    pub(crate) generation: u64,
    pub(crate) deck: Deck,
    pub(crate) holding: bool,
    /// Present while the key of the shortcut stays down.
    pub(crate) repeat: Option<Repeat>,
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
    /// Until then macOS may move the focus because of what happened here.
    unsettled: Option<Instant>,
    /// When another card last came under the pointer by itself.
    pub(crate) shifted: Option<Instant>,
    /// Cards were taken out since the last single click.
    pub(crate) thinned: bool,
    /// A native context menu is tracking the pointer over the panel.
    pub(crate) choosing: bool,
    pub(crate) previews: HashMap<u32, Retained<NSImage>>,
    pub(crate) requested: Vec<u32>,
    pub(crate) preview_enabled: bool,
    pub(crate) resolution: Resolution,
    minimized: bool,
    /// Include windows on desktops that are not showing.
    away: bool,
    group: bool,
    restricted: HashSet<i32>,
    counts: HashMap<i32, usize>,
    pub(crate) include_windowless: bool,
    pub(crate) navigated: bool,
    reverse: bool,
    /// Applications whose windows are known, or that did not answer.
    answered: HashSet<i32>,
    /// Told to quit or hide here, or gone. An answer that is still on its way
    /// must not bring their windows back.
    pub(crate) leaving: HashSet<i32>,
    /// Windows whose cards were taken out and that will be looked for again.
    pub(crate) awaited: HashSet<u32>,
    screens: Vec<[f64; 4]>,
    filter: Option<usize>,
    front: i32,
}

impl Session {
    pub(crate) fn range(&self) -> std::ops::Range<usize> {
        let offset = self.deck.cursor() / self.grid.capacity * self.grid.capacity;
        offset..(offset + self.grid.capacity).min(self.deck.matches().len())
    }

    /// Typing letters goes to the search field, not to window commands.
    pub(crate) fn in_search(&self) -> bool {
        self.searching || !self.deck.query().is_empty()
    }

    /// Search is on but the user has not typed anything yet.
    pub(crate) fn awaits_query(&self) -> bool {
        self.searching && self.deck.query().is_empty()
    }

    /// Closing a window or an application of the ones in use makes macOS choose
    /// another key window within some time.
    pub(crate) fn unsettle(&mut self, now: Instant, settling: Duration) {
        self.unsettled = self.unsettled.max(now.checked_add(settling));
    }

    /// Whether the panel stays when it loses the focus. While Option is held
    /// the user is in the middle of a switch, whatever other applications do.
    pub(crate) fn outlasts_focus(&self, now: Instant) -> bool {
        self.holding || self.choosing || self.unsettled.is_some_and(|until| now < until)
    }

    /// Nothing is left to choose, and no search explains why.
    pub(crate) fn is_exhausted(&self) -> bool {
        self.deck.matches().is_empty() && !self.in_search()
    }

    /// A click so soon after the cards moved was meant for what was there
    /// before.
    pub(crate) fn just_shifted(&self, now: Instant) -> bool {
        self.shifted
            .is_some_and(|at| now.duration_since(at) < Duration::from_millis(300))
    }

    /// The first press of a double click can close a window with its button.
    /// Another card is under the pointer then. The second press must not open it.
    pub(crate) fn accepts_press(&mut self, count: isize) -> bool {
        self.thinned &= count > 1;
        !self.thinned
    }

    /// Take out the cards of an application that has quit. The next card takes
    /// over the highlight, unless the user chose the one that is gone.
    pub(crate) fn drop_application(&mut self, pid: i32) -> bool {
        self.leaving.insert(pid);
        let count = self.deck.matches().len();
        let own = |entry: &Entry| entry.window.pid == pid;
        if self.navigated && self.deck.current().is_some_and(own) {
            self.deck.withdraw(|_, entry| own(entry));
        } else {
            for index in 0..self.deck.entries().len() {
                if own(&self.deck.entries()[index]) {
                    self.deck.exclude(index);
                }
            }
        }
        self.deck.matches().len() != count
    }

    /// Show cards of an application again that had been taken out. `count` is the
    /// number of its open windows if the only card stands for all of them.
    pub(crate) fn put_back(&mut self, pid: i32, cards: Vec<(usize, Entry)>, count: Option<usize>) {
        self.leaving.remove(&pid);
        if let Some(count) = count {
            self.counts.insert(pid, count);
        }
        for (index, entry) in cards {
            self.deck.restore(index, entry);
        }
    }

    /// Whether window information can still change what is listed. Grouped
    /// cards need it only to find out why an application shows no window, and
    /// only if the filters treat the reasons differently.
    fn needs_answers(&self) -> bool {
        let alike = if self.include_windowless {
            self.minimized
        } else {
            !(self.minimized || self.away)
        };
        self.ax && !(self.group && alike)
    }

    /// The application to ask before an early release can be carried out. Its
    /// card may stand for several windows or be about to leave the list. The
    /// front application can have further documents out of sight.
    pub(crate) fn pending(&self) -> Option<i32> {
        if !self.needs_answers() {
            return None;
        }
        let pid = match self.deck.current() {
            Some(entry) if entry.state == State::Windowless => entry.window.pid,
            Some(entry) if entry.state != State::Visible => return None,
            _ if self.same_app
                && (self.minimized || self.away)
                && self.filter.is_none()
                && !self.navigated
                && !self.searching
                && self.deck.query().is_empty()
                && self.deck.entries().len() <= 1 =>
            {
                self.front
            }
            _ => return None,
        };
        (pid > 0 && self.permits(pid) && !self.answered.contains(&pid)).then_some(pid)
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

    /// Whether the only card of an application stands for all of its windows.
    pub(crate) fn has_one_card(&self, pid: i32) -> bool {
        self.group || self.restricted.contains(&pid)
    }

    /// A card for a window that was not in the snapshot, if the display filter
    /// lets it in.
    pub(crate) fn describe(&self, window: Window, state: State) -> Option<Entry> {
        let screen = alttab_core::display(window.bounds, &self.screens);
        let entry = Entry {
            window,
            screen,
            state,
        };
        self.filter
            .is_none_or(|wanted| wanted == screen)
            .then_some(entry)
    }
}
