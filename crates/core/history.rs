//! Bounded, in-memory focus history. It says when an application had focus.
//! The snapshot's own order says which of its windows came forward last.

use crate::{Entry, State, Window};
use std::hash::{BuildHasher, RandomState};

mod order;
use order::Order;

const LIMIT: usize = 48;

/// The most recent 48 focus records. Titles are hashed using a per-history
/// random seed. No window text or image is retained here.
#[derive(Default)]
pub struct History {
    // Oldest first. Store only identifiers and per-process title hashes.
    recent: Vec<Stamp>,
    hasher: RandomState,
}

struct Stamp {
    pid: i32,
    id: u32,
    title: Option<u64>,
    bounds: [i32; 4],
}

impl History {
    /// Record an application activation. [`Self::focused`] can supply the
    /// window behind it later.
    ///
    /// A delayed notification for our own switch must not override the more
    /// precise window identity already supplied by [`Self::selected`].
    pub fn activated(&mut self, pid: i32) {
        if pid > 0 && self.recent.last().is_none_or(|last| last.pid != pid) {
            self.remember(Stamp {
                pid,
                id: 0,
                title: None,
                bounds: [0; 4],
            });
        }
    }

    /// Name the window behind the latest activation. Ignored if that window is
    /// known already or another record has followed, so a late answer never
    /// rewrites a newer switch.
    pub fn focused(&mut self, window: &Window) {
        if self
            .recent
            .last()
            .is_some_and(|last| last.pid == window.pid && last.application_only())
        {
            self.record(window);
        }
    }

    /// Record the front window after another desktop has come up. Moving that
    /// way between two windows of one application is no activation. Ignored if
    /// a different application was in use last.
    pub fn arrived(&mut self, window: &Window) {
        if self
            .recent
            .last()
            .is_some_and(|last| last.pid == window.pid)
        {
            self.record(window);
        }
    }

    /// Record a committed switch, never an intermediate highlight.
    pub fn selected(&mut self, entry: &Entry) {
        self.record(&entry.window);
    }

    fn record(&mut self, w: &Window) {
        self.remember(Stamp {
            pid: w.pid,
            id: w.id,
            title: (!w.title.is_empty()).then(|| self.hasher.hash_one(&w.title)),
            bounds: w.bounds.map(|n| n.round() as i32),
        });
    }

    fn remember(&mut self, mut stamp: Stamp) {
        self.recent.retain(|old| {
            if old.pid != stamp.pid {
                return true;
            }
            if old.application_only() {
                return false;
            }
            if stamp.id != 0 && old.id == stamp.id {
                // A later WindowServer snapshot may redact an AX title.
                stamp.title = stamp.title.or(old.title);
                return false;
            }
            // A restored AX window may now have a WindowServer identifier.
            !(old.id == 0 && old.bounds == stamp.bounds && old.title == stamp.title)
        });
        if self.recent.len() == LIMIT {
            self.recent.remove(0);
        }
        self.recent.push(stamp);
    }

    /// Input is in WindowServer order, followed by windows that have no place
    /// in it. Pin the actual front window even if focus changed outside the
    /// switcher, then apply the focus history. Visible windows of one
    /// application always keep their relative order. Windows that were never
    /// focused follow the others.
    ///
    /// `whole` tells whether the only card of a process stands for all of its
    /// windows. Any of them then dates the card.
    pub fn sort(&mut self, entries: &mut [Entry], front: i32, whole: impl Fn(i32) -> bool) {
        let active = entries
            .iter()
            .position(|e| e.window.pid == front && e.state == State::Visible);
        if let Some(index) = active
            && index != 0
        {
            entries[..=index].rotate_right(1);
        }
        self.rank(entries, usize::from(active.is_some()), |stamp, entries| {
            if whole(stamp.pid) {
                entries.iter().position(|e| e.window.pid == stamp.pid)
            } else {
                stamp.find(entries, &self.hasher)
            }
        });
        if active.is_some() {
            // Capture the old focus before the user chooses the next one.
            // This makes consecutive quick switches alternate two windows.
            self.selected(&entries[0]);
        }
    }

    /// Sort one application's late batch of minimized windows and windows on
    /// other desktops before it replaces a placeholder. This leaves the current
    /// cursor and existing card positions untouched.
    ///
    /// `listed` tells which windows have a card already. A document in the Dock
    /// has no identifier, so a record of one of those windows could be taken
    /// for its own if both have the same size or title.
    pub fn rank_late(&self, entries: &mut [Entry], listed: impl Fn(u32) -> bool) {
        if entries.len() > 1 {
            self.rank(entries, 0, |stamp, entries| {
                if stamp.id != 0 && listed(stamp.id) {
                    None
                } else {
                    stamp.find(entries, &self.hasher)
                }
            });
        }
    }

    /// Focusing a window raises it above its siblings. A record therefore
    /// dates the window it names and every sibling still lying above it. `find`
    /// returns the entry a record names.
    fn rank(
        &self,
        entries: &mut [Entry],
        pinned: usize,
        find: impl Fn(&Stamp, &[Entry]) -> Option<usize>,
    ) {
        if self.recent.is_empty() || pinned + 1 >= entries.len() {
            return;
        }
        let mut order = Order::new(entries.len());
        (0..pinned).for_each(|i| order.place(i));
        for (age, stamp) in self.recent.iter().enumerate().rev() {
            if order.is_complete() {
                break;
            }
            let named = find(stamp, entries);
            let last = match named.map(|i| entries[i].state) {
                Some(State::Visible) => named,
                // Focus left with its desktop, not to a sibling on this one.
                Some(State::Away) => None,
                Some(State::Minimized | State::Hidden | State::Windowless) | None => {
                    self.topmost(entries, &order, age)
                }
            };
            let above = last.map_or(0, |last| last + 1);
            for (i, entry) in entries.iter().enumerate().take(above) {
                if entry.window.pid == stamp.pid && entry.state == State::Visible {
                    order.place(i);
                }
            }
            // Minimized windows, hidden applications and windows on other
            // desktops have no z-order.
            if let Some(i) = named {
                order.place(i);
            }
        }
        order.apply(entries);
    }

    /// The record's own window is unknown, closed or out of reach. When it
    /// closed, focus moved to the application's topmost window. That cannot be
    /// the case if a window focused even earlier still covers it.
    fn topmost(&self, entries: &[Entry], order: &Order, age: usize) -> Option<usize> {
        let pid = self.recent[age].pid;
        let top = entries
            .iter()
            .position(|e| e.window.pid == pid && e.state == State::Visible)
            .filter(|&i| order.is_open(i))?;
        let covered = (0..top).any(|i| {
            let other = entries[i].window.pid;
            // Raising an application also lifts siblings that had no focus.
            // Only the first window of each application is evidence.
            order.is_open(i)
                && entries[..i].iter().all(|e| e.window.pid != other)
                && self.recent[..age].iter().any(|older| older.pid == other)
        });
        (!covered).then_some(top)
    }
}

fn unique(mut matches: impl Iterator<Item = usize>) -> Option<usize> {
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

impl Stamp {
    fn application_only(&self) -> bool {
        self.id == 0 && self.title.is_none() && self.bounds[2] == 0
    }

    /// The entry this record names, as opposed to another of its application.
    fn find(&self, entries: &[Entry], hasher: &RandomState) -> Option<usize> {
        let own = (0..entries.len()).filter(|&i| entries[i].window.pid == self.pid);
        if self.id != 0
            && let Some(index) = own.clone().find(|&i| entries[i].window.id == self.id)
        {
            return Some(index);
        }

        // Minimized AX windows and hidden apps have no WindowServer ID.
        // Never match two distinct nonzero IDs, even if their titles agree.
        let comparable = |&i: &usize| self.id == 0 || entries[i].window.id == 0;
        if !own.clone().any(|i| comparable(&i)) {
            return None;
        }
        if let Some(title) = self.title
            && let Some(index) = unique(own.clone().filter(|&i| {
                let name = &entries[i].window.title;
                !name.is_empty() && hasher.hash_one(name) == title
            }))
            .filter(comparable)
        {
            return Some(index);
        }
        if self.bounds[2] > 0
            && let Some(index) = unique(own.clone().filter(|&i| {
                entries[i]
                    .window
                    .bounds
                    .iter()
                    .zip(self.bounds)
                    .all(|(&a, b)| (a - f64::from(b)).abs() <= 1.0)
            }))
            .filter(comparable)
        {
            return Some(index);
        }
        // A single application placeholder can lack both title and geometry.
        // A batch of several minimized windows has no meaningful z-order. An
        // activation too short to be named still means the only window there
        // is on another desktop.
        unique(own).filter(|&i| {
            entries[i].window.id == 0
                || (self.application_only() && entries[i].state == State::Away)
        })
    }
}

#[cfg(test)]
mod desktop;
#[cfg(test)]
mod tests;
