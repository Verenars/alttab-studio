//! Navigation, selection and incremental window metadata.

use crate::{Entry, Window};

mod search;

/// An ordered snapshot and the user's selection within its filtered results.
/// [`Self::matches`] maps visible positions to stable [`Self::entries`] indices.
#[derive(Debug)]
pub struct Deck {
    entries: Vec<Entry>,
    matches: Vec<usize>,
    cursor: usize,
    query: String,
    // Search storage is session-local and allocated only on first use.
    search: Vec<String>,
    excluded: Vec<bool>,
}

impl Deck {
    /// Begin a session. A positive direction skips the front window if present,
    /// a negative direction selects the last result and zero selects the first.
    pub fn new(entries: Vec<Entry>, front: i32, direction: i32) -> Self {
        let count = entries.len();
        let active = entries.first().is_some_and(|e| e.window.pid == front);
        let mut deck = Self {
            entries,
            matches: (0..count).collect(),
            cursor: 0,
            query: String::new(),
            search: Vec::new(),
            excluded: Vec::new(),
        };
        if active || direction < 0 {
            deck.advance(direction.signum() as isize);
        }
        deck
    }

    /// All entries, including filtered or excluded cards.
    #[inline]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Entry indices in display order, after filtering and exclusions.
    #[inline]
    pub fn matches(&self) -> &[usize] {
        &self.matches
    }

    /// Zero-based position in [`Self::matches`], or zero for an empty list.
    #[inline]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The original search text, preserving spelling and case.
    #[inline]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Move to a result position. Ignore obsolete or out-of-range positions.
    #[inline]
    pub fn select(&mut self, position: usize) {
        if position < self.matches.len() {
            self.cursor = position;
        }
    }

    /// The highlighted entry, or `None` when no cards are visible.
    #[inline]
    pub fn current(&self) -> Option<&Entry> {
        self.matches
            .get(self.cursor)
            .and_then(|i| self.entries.get(*i))
    }

    /// Move by a signed number of results, wrapping at either edge.
    pub fn advance(&mut self, delta: isize) {
        self.change_page(1, delta);
    }

    /// Preserve the column when moving vertically, clamping on short rows.
    /// A single row behaves like a horizontal strip.
    pub fn change_row(&mut self, columns: usize, direction: isize) {
        if self.matches.len() <= columns {
            self.advance(direction);
        } else {
            self.change_page(columns, direction);
        }
    }

    /// Move by a signed number of pages, clamping to the last occupied slot
    /// on a partial page. A zero capacity leaves the selection untouched.
    pub fn change_page(&mut self, capacity: usize, direction: isize) {
        if capacity == 0 {
            return;
        }
        let pages = self.matches.len().div_ceil(capacity);
        if pages < 2 {
            return;
        }
        let page = self.cursor / capacity;
        let next = (page + direction.rem_euclid(pages as isize) as usize) % pages;
        self.cursor = (next * capacity + self.cursor % capacity).min(self.matches.len() - 1);
    }

    /// Exclude an entry index for the rest of the session without renumbering
    /// live cards. Ignored if the index is absent or already excluded.
    pub fn exclude(&mut self, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        self.excluded.resize(self.entries.len(), false);
        self.excluded[index] = true;
        if let Ok(position) = self.matches.binary_search(&index) {
            self.matches.remove(position);
            if position < self.cursor || self.cursor == self.matches.len() {
                self.cursor = self.cursor.saturating_sub(1);
            }
        }
    }

    /// Apply one process's metadata batch and refresh search only once.
    ///
    /// The callback supplies missing titles from the caller's snapshot. Already
    /// populated titles and other processes are untouched. Supply minimized
    /// entries in the desired order (see [`crate::History::rank_minimized`]).
    /// Returns whether any card changed. The selected entry is preserved while
    /// it remains visible.
    pub fn enrich<'a>(
        &mut self,
        pid: i32,
        title_for: impl Fn(&Window) -> Option<&'a str>,
        minimized: Vec<Entry>,
    ) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            let w = &mut entry.window;
            if w.pid == pid
                && w.title.is_empty()
                && let Some(title) = title_for(w)
                && !title.is_empty()
            {
                w.title.push_str(title);
                changed = true;
            }
        }
        changed |= self.merge_minimized(pid, minimized);
        if changed {
            self.refresh(pid);
        }
        changed
    }

    fn merge_minimized(&mut self, pid: i32, minimized: Vec<Entry>) -> bool {
        let mut pending = minimized
            .into_iter()
            .filter(|entry| entry.minimized && entry.window.pid == pid);
        let Some(first) = pending.next() else {
            return false;
        };
        // The first document replaces its application's placeholder. All
        // other documents append, so indices of existing cards never shift.
        let slot = self.entries.iter().enumerate().position(|(i, entry)| {
            entry.window.pid == pid && entry.app_only() && self.excluded.get(i) != Some(&true)
        });
        if let Some(index) = slot {
            self.entries[index] = first;
        } else {
            self.entries.push(first);
        }
        self.entries.extend(pending);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_storage_stays_lazy_until_a_real_query() {
        let mut deck = Deck::new(Vec::new(), 0, 0);
        let extra = Entry {
            window: Window {
                id: 0,
                pid: 7,
                app: "Editör".into(),
                title: "Kitap".into(),
                bounds: [0.; 4],
            },
            screen: 0,
            minimized: true,
            hidden: false,
        };
        assert!(deck.enrich(7, |_| None, vec![extra]));
        deck.filter("   ".into());
        assert_eq!(deck.search.capacity(), 0);
        deck.filter("kitap".into());
        assert_eq!(deck.search.len(), 1);
    }
}
