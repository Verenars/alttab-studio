//! Navigation, selection and incremental window metadata.

use crate::{Entry, State};

mod search;

/// An ordered snapshot and the user's selection within its filtered results.
/// [`Self::matches`] maps visible positions to stable [`Self::entries`] indices.
#[derive(Debug)]
pub struct Deck {
    entries: Vec<Entry>,
    matches: Vec<usize>,
    cursor: usize,
    // Position of the first card after the ones that were withdrawn. Nothing is
    // highlighted meanwhile and `cursor` only keeps the page in place.
    gap: Option<usize>,
    query: String,
    // Search storage is session-local and allocated only on first use.
    search: Vec<String>,
    excluded: Vec<bool>,
}

impl Deck {
    /// Begin a session. A positive direction skips the front window if present,
    /// a negative direction selects the last result and zero selects the first.
    /// A window that was left behind on another desktop is not in front.
    pub fn new(entries: Vec<Entry>, front: i32, direction: i32) -> Self {
        let count = entries.len();
        let active = entries
            .first()
            .is_some_and(|e| e.window.pid == front && e.state != State::Away);
        let mut deck = Self {
            entries,
            matches: (0..count).collect(),
            cursor: 0,
            gap: None,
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

    /// The entries that are not excluded, whether or not they match the search.
    pub fn listed(&self) -> impl Iterator<Item = &Entry> {
        let excluded = |index| self.excluded.get(index) == Some(&true);
        self.entries
            .iter()
            .enumerate()
            .filter(move |&(index, _)| !excluded(index))
            .map(|(_, entry)| entry)
    }

    /// Entry indices in display order, after filtering and exclusions.
    #[inline]
    pub fn matches(&self) -> &[usize] {
        &self.matches
    }

    /// Zero-based position in [`Self::matches`], or zero for an empty list.
    /// It marks the visible page even while no card is highlighted.
    #[inline]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Position of the highlighted card. `None` for an empty list and after
    /// [`Self::withdraw`], until the next step.
    #[inline]
    pub fn selected(&self) -> Option<usize> {
        (self.gap.is_none() && self.cursor < self.matches.len()).then_some(self.cursor)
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
            self.gap = None;
        }
    }

    /// The highlighted entry, or `None` when there is none.
    #[inline]
    pub fn current(&self) -> Option<&Entry> {
        self.matches
            .get(self.selected()?)
            .and_then(|i| self.entries.get(*i))
    }

    /// Move by a signed number of results, wrapping at either edge.
    pub fn advance(&mut self, delta: isize) {
        let count = self.matches.len();
        let mut rest = delta;
        if let Some(gap) = self.gap
            && count > 0
            && delta != 0
        {
            // The first step out of a gap reaches the card beside it.
            let neighbour = if delta > 0 { gap } else { gap + count - 1 };
            self.select(neighbour % count);
            rest -= delta.signum();
        }
        self.turn_page(1, rest);
    }

    /// Move one result without wrapping. A repeated key stops at the ends.
    pub fn nudge(&mut self, direction: isize) {
        let next = match self.gap {
            Some(gap) if direction > 0 => Some(gap),
            Some(gap) => gap.checked_sub(1),
            None => self.cursor.checked_add_signed(direction.signum()),
        };
        if let Some(position) = next {
            self.select(position);
        }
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
        if self.gap.is_some() {
            // Show where the selection is before moving it a long way.
            self.select(self.cursor);
        } else {
            self.turn_page(capacity, direction);
        }
    }

    fn turn_page(&mut self, capacity: usize, direction: isize) {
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
            if let Some(gap) = self.gap {
                self.rest_at(gap - usize::from(position < gap));
            } else if position < self.cursor || self.cursor == self.matches.len() {
                self.cursor = self.cursor.saturating_sub(1);
            }
        }
    }

    /// Take out every card the user has just closed, minimized or hidden, and
    /// highlight nothing. Neither releasing the shortcut nor pressing the key
    /// twice may then reach a window the user did not choose. The next step
    /// continues from the same place.
    ///
    /// Returns the entry indices, for a later [`Self::restore`].
    pub fn withdraw(&mut self, gone: impl Fn(usize, &Entry) -> bool) -> Vec<usize> {
        self.excluded.resize(self.entries.len(), false);
        let mut withdrawn = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            if !self.excluded[index] && gone(index, entry) {
                self.excluded[index] = true;
                withdrawn.push(index);
            }
        }
        if !withdrawn.is_empty() {
            let place = self.gap.unwrap_or(self.cursor).min(self.matches.len());
            let left = |index: &usize| !self.excluded[*index];
            let gap = self.matches[..place].iter().copied().filter(left).count();
            self.matches.retain(left);
            self.cursor = gap;
            self.rest_at(gap);
        }
        withdrawn
    }

    /// Show a withdrawn card again, for example because its document asks
    /// whether to save changes. `entry` describes the window as it is now. The
    /// highlight stays on the same card.
    pub fn restore(&mut self, index: usize, entry: Entry) {
        if self.excluded.get(index) == Some(&true) {
            self.excluded[index] = false;
            let place = self.place();
            self.entries[index] = entry;
            self.reindex(index);
            self.rematch(false);
            self.return_to(place);
        }
    }

    /// Highlight nothing, just before the card at `gap`. The page does not turn.
    fn rest_at(&mut self, gap: usize) {
        self.gap = Some(gap);
        self.cursor = self.cursor.min(self.matches.len().saturating_sub(1));
    }

    /// Remember the highlighted card, or the one after the gap, by entry index.
    fn place(&self) -> Place {
        match self.gap {
            Some(gap) => Place::Before(self.matches.get(gap).copied()),
            None => Place::On(self.matches.get(self.cursor).copied()),
        }
    }

    fn return_to(&mut self, place: Place) {
        match place {
            Place::On(card) => {
                self.cursor = card
                    .and_then(|index| self.matches.binary_search(&index).ok())
                    .unwrap_or(0);
            }
            Place::Before(next) => {
                let count = self.matches.len();
                self.rest_at(
                    next.map_or(count, |next| self.matches.partition_point(|&i| i < next)),
                );
            }
        }
    }

    /// Apply one process's metadata batch and refresh search only once.
    ///
    /// The callback supplies missing titles from the caller's snapshot. Already
    /// populated titles and other processes are untouched. Supply minimized
    /// windows and windows on other desktops in the desired order (see
    /// [`crate::History::rank_late`]). Returns whether any card changed. The
    /// selected entry is preserved while it remains visible.
    pub fn enrich<'a>(
        &mut self,
        pid: i32,
        title_for: impl Fn(&Entry) -> Option<&'a str>,
        late: Vec<Entry>,
    ) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            if entry.window.pid == pid
                && entry.window.title.is_empty()
                && let Some(title) = title_for(entry)
                && !title.is_empty()
            {
                entry.window.title.push_str(title);
                changed = true;
            }
        }
        changed |= self.merge(pid, late);
        if changed {
            self.refresh(pid);
        }
        changed
    }

    fn merge(&mut self, pid: i32, late: Vec<Entry>) -> bool {
        let mut pending = late.into_iter().filter(|entry| {
            entry.window.pid == pid && matches!(entry.state, State::Minimized | State::Away)
        });
        let Some(first) = pending.next() else {
            return false;
        };
        // The first window replaces its application's placeholder. All others
        // append, so indices of existing cards never shift.
        let slot = self.entries.iter().enumerate().position(|(i, entry)| {
            entry.window.pid == pid
                && entry.state == State::Windowless
                && self.excluded.get(i) != Some(&true)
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

/// A position that survives a rebuilt result list.
enum Place {
    On(Option<usize>),
    Before(Option<usize>),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Window;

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
            state: State::Minimized,
        };
        assert!(deck.enrich(7, |_| None, vec![extra]));
        deck.filter("   ".into());
        assert_eq!(deck.search.capacity(), 0);
        deck.filter("kitap".into());
        assert_eq!(deck.search.len(), 1);
    }
}
