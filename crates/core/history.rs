//! Bounded, in-memory focus history. Activation events need only a PID.

use crate::Entry;
use std::hash::{BuildHasher, RandomState};

mod index;
use index::WindowIndex;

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
    /// Record an external application activation without enumerating windows.
    /// A delayed notification for our own switch must not override the more
    /// precise window identity already supplied by `selected`.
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

    /// Record a committed switch, never an intermediate highlight.
    // Keep hashing and geometry conversion out of the ordering loop's caller.
    #[inline(never)]
    pub fn selected(&mut self, entry: &Entry) {
        let w = &entry.window;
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

    /// Input is in WindowServer order. Pin the actual front window even if
    /// focus changed outside the switcher, then promote each recent match once.
    /// Unseen windows keep their original relative order.
    pub fn sort(&mut self, entries: &mut [Entry], front: i32, grouped: bool) {
        let active = entries
            .iter()
            .position(|e| e.window.pid == front && e.window.id != 0);
        if let Some(index) = active
            && index != 0
        {
            entries[..=index].rotate_right(1);
        }
        self.rank(entries, usize::from(active.is_some()), grouped);
        if active.is_some() {
            // Capture the old focus before the user chooses the next one.
            // This makes consecutive quick switches alternate two windows.
            self.selected(&entries[0]);
        }
    }

    /// Sort one pending AX batch before it replaces an application placeholder.
    /// This leaves the current cursor and existing card positions untouched.
    pub fn rank_minimized(&self, entries: &mut [Entry]) {
        if entries.len() > 1 {
            self.rank(entries, 0, false);
        }
    }

    fn rank(&self, entries: &mut [Entry], mut next: usize, grouped: bool) {
        if self.recent.is_empty() || next + 1 >= entries.len() {
            return;
        }
        // Build a stable destination permutation without moving whole window
        // records on every promotion. Ordinary window lists fit on the stack.
        let mut local = [usize::MAX; 64];
        let mut extra;
        let ranks = if entries.len() <= local.len() {
            &mut local[..entries.len()]
        } else {
            extra = vec![usize::MAX; entries.len()];
            &mut extra[..]
        };
        if next == 1 {
            ranks[0] = 0;
        }
        // Grouping matches processes. Short snapshots and sparse histories
        // are cheaper to scan directly. Larger snapshots require wider slots.
        let mut index = WindowIndex::default();
        let indexed = !grouped
            && self.recent.len() >= 6
            && entries.len() >= 8
            && entries.len() <= u16::MAX as usize;
        if indexed {
            index.populate(entries);
        }
        for stamp in self.recent.iter().rev() {
            if next == entries.len() {
                break;
            }
            // Match against the entire list so an already promoted window
            // cannot make a previously ambiguous title appear unique.
            let matched = index
                .lookup(entries, stamp, indexed)
                .or_else(|| stamp.find(entries, grouped, &self.hasher));
            if let Some(position) = matched
                && ranks[position] == usize::MAX
            {
                ranks[position] = next;
                next += 1;
            }
        }
        // If every window was promoted, the permutation is already complete.
        if next < ranks.len() {
            for rank in ranks.iter_mut() {
                if *rank == usize::MAX {
                    *rank = next;
                    next += 1;
                }
            }
        }
        for i in 0..ranks.len() {
            while ranks[i] != i {
                let target = ranks[i];
                entries.swap(i, target);
                ranks.swap(i, target);
            }
        }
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

    fn find(&self, entries: &[Entry], grouped: bool, hasher: &RandomState) -> Option<usize> {
        let mut own = (0..entries.len()).filter(|&i| entries[i].window.pid == self.pid);
        if grouped {
            return own.next();
        }
        if self.application_only() {
            // First visible window is the best evidence for an app activation.
            // A batch of multiple minimized windows has no meaningful z-order.
            return own
                .clone()
                .find(|&i| entries[i].window.id != 0)
                .or_else(|| unique(own));
        }
        if self.id != 0
            && let Some(index) = entries
                .iter()
                .position(|e| e.window.id == self.id && e.window.pid == self.pid)
        {
            return Some(index);
        }

        // Minimized AX windows and hidden apps have no WindowServer ID.
        // Never match two distinct nonzero IDs, even if their titles agree.
        let fallback = |&i: &usize| self.id == 0 || entries[i].window.id == 0;
        if !own.clone().any(|i| fallback(&i)) {
            return None;
        }
        if let Some(title) = self.title
            && let Some(index) = unique(own.clone().filter(|&i| {
                let name = &entries[i].window.title;
                !name.is_empty() && hasher.hash_one(name) == title
            }))
            .filter(fallback)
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
            .filter(fallback)
        {
            return Some(index);
        }
        // A single application placeholder can lack both title and geometry.
        unique(own).filter(fallback)
    }
}

#[cfg(test)]
mod equivalence;
#[cfg(test)]
mod tests;
