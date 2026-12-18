//! Search keys are computed lazily and live for one switcher session.

use super::Deck;
use crate::Window;

/// Accept the composed and decomposed forms of Turkish letters. Finder may
/// deliver decomposed file names while keyboard input is usually composed.
fn fold_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            'I' | 'İ' | 'ı' | 'Î' | 'î' => out.push('i'),
            'Ş' | 'ş' => out.push('s'),
            'Ğ' | 'ğ' => out.push('g'),
            'Ç' | 'ç' => out.push('c'),
            'Ü' | 'ü' | 'Û' | 'û' => out.push('u'),
            'Ö' | 'ö' => out.push('o'),
            'Â' | 'â' => out.push('a'),
            '\u{307}' if out.ends_with('i') => {}
            '\u{327}' if out.ends_with(['s', 'c']) => {}
            '\u{306}' if out.ends_with('g') => {}
            '\u{308}' if out.ends_with(['o', 'u']) => {}
            '\u{302}' if out.ends_with(['a', 'i', 'u']) => {}
            c if c.is_ascii() => out.push(c.to_ascii_lowercase()),
            c => out.extend(c.to_lowercase()),
        }
    }
}

fn index_text(out: &mut String, window: &Window) {
    out.clear();
    out.reserve(window.app.len() + window.title.len() + 1);
    fold_into(out, &window.app);
    out.push(' ');
    fold_into(out, &window.title);
}

impl Deck {
    /// Called after an AX batch updates titles, replaces placeholders or
    /// appends entries. Preserve the highlighted window, not its old position.
    pub(super) fn refresh(&mut self, pid: i32) {
        if self.query.is_empty() {
            // Without search, old records always match and keep their slots.
            // Discard a stale index now rather than rebuilding it needlessly.
            self.search.clear();
            let start = self.matches.last().map_or(0, |i| i + 1);
            self.matches.extend(
                (start..self.entries.len()).filter(|&i| self.excluded.get(i) != Some(&true)),
            );
            return;
        }
        let selected = self.matches.get(self.cursor).copied();
        for (line, entry) in self.search.iter_mut().zip(&self.entries) {
            if entry.window.pid == pid {
                index_text(line, &entry.window);
            }
        }
        self.rematch(false);
        self.cursor = 0;
        if let Some(index) = selected
            && let Ok(position) = self.matches.binary_search(&index)
        {
            self.cursor = position;
        }
    }

    /// Search application names and titles in any word order and select
    /// the first match. Extending a query narrows the previous results.
    pub fn filter(&mut self, query: String) {
        let narrower = !self.query.is_empty()
            && query.starts_with(&self.query)
            && self.search.len() == self.entries.len();
        self.query = query;
        self.rematch(narrower);
        self.cursor = 0;
    }

    fn rematch(&mut self, narrower: bool) {
        let mut search = String::with_capacity(self.query.len());
        fold_into(&mut search, &self.query);
        let mut words = search.split_whitespace();
        let Some(first) = words.next() else {
            self.matches.clear();
            self.matches
                .extend((0..self.entries.len()).filter(|&i| self.excluded.get(i) != Some(&true)));
            return;
        };
        let rest: Vec<_> = words.collect();
        self.search
            .reserve(self.entries.len().saturating_sub(self.search.len()));
        for entry in self.entries.iter().skip(self.search.len()) {
            let mut line = String::new();
            index_text(&mut line, &entry.window);
            self.search.push(line);
        }
        let matches = |&i: &usize| {
            let line = &self.search[i];
            line.contains(first) && rest.iter().all(|part| line.contains(part))
        };
        if narrower {
            self.matches.retain(matches);
        } else {
            self.matches.clear();
            self.matches.extend(
                (0..self.entries.len())
                    .filter(|&i| self.excluded.get(i) != Some(&true))
                    .filter(matches),
            );
        }
    }
}
