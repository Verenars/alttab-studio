//! Search keys are computed lazily and live for one switcher session.

use super::Deck;
use crate::Window;

/// Compare text without case, accents or typographic punctuation. Finder may
/// deliver decomposed file names while keyboard input is usually composed.
fn fold_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            c if c.is_ascii() => out.push(c.to_ascii_lowercase()),
            // Marks of a decomposed Latin letter. Other scripts keep theirs.
            '\u{300}'..='\u{36f}' if out.ends_with(|c: char| c.is_ascii_alphabetic()) => {}
            c => match plain(c) {
                Some(text) => out.push_str(text),
                None => out.extend(c.to_lowercase()),
            },
        }
    }
}

/// What a user without the exact character on the keyboard would type.
fn plain(c: char) -> Option<&'static str> {
    Some(match c {
        'À'..='Å' | 'à'..='å' | 'Ā'..='ą' | 'Ǎ' | 'ǎ' | 'Ḁ' | 'ḁ' | 'ẚ' | 'Ạ'..='ặ' => {
            "a"
        }
        'Æ' | 'æ' => "ae",
        'Ḃ'..='ḇ' => "b",
        'Ç' | 'ç' | 'Ć'..='č' | 'Ḉ' | 'ḉ' => "c",
        'Ð' | 'ð' | 'Ď'..='đ' | 'Ḋ'..='ḓ' => "d",
        'È'..='Ë' | 'è'..='ë' | 'Ē'..='ě' | 'Ə' | 'ə' | 'Ḕ'..='ḝ' | 'Ẹ'..='ệ' => {
            "e"
        }
        'Ḟ' | 'ḟ' => "f",
        'Ĝ'..='ģ' | 'Ǧ' | 'ǧ' | 'Ḡ' | 'ḡ' => "g",
        'Ĥ'..='ħ' | 'Ḣ'..='ḫ' | 'ẖ' => "h",
        'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ'..='ı' | 'Ǐ' | 'ǐ' | 'Ḭ'..='ḯ' | 'Ỉ'..='ị' => {
            "i"
        }
        'Ĳ' | 'ĳ' => "ij",
        'Ĵ' | 'ĵ' | 'ǰ' => "j",
        'Ķ'..='ĸ' | 'Ǩ' | 'ǩ' | 'Ḱ'..='ḵ' => "k",
        'Ĺ'..='ł' | 'Ḷ'..='ḽ' => "l",
        'Ḿ'..='ṃ' => "m",
        'Ñ' | 'ñ' | 'Ń'..='ŋ' | 'Ǹ' | 'ǹ' | 'Ṅ'..='ṋ' => "n",
        'Ò'..='Ö' | 'Ø' | 'ò'..='ö' | 'ø' | 'Ō'..='ő' | 'Ơ' | 'ơ' | 'Ǒ' | 'ǒ' => "o",
        'Ǫ'..='ǭ' | 'Ṍ'..='ṓ' | 'Ọ'..='ợ' => "o",
        'Œ' | 'œ' => "oe",
        'Ṕ'..='ṗ' => "p",
        'Ŕ'..='ř' | 'Ṙ'..='ṟ' => "r",
        'Ś'..='š' | 'ſ' | 'Ș' | 'ș' | 'Ṡ'..='ṩ' | 'ẛ' => "s",
        'ß' | 'ẞ' => "ss",
        'Ţ'..='ŧ' | 'Ț' | 'ț' | 'Ṫ'..='ṱ' | 'ẗ' => "t",
        'Þ' | 'þ' => "th",
        'Ù'..='Ü' | 'ù'..='ü' | 'Ũ'..='ų' | 'Ư' | 'ư' | 'Ǔ'..='ǜ' => "u",
        'Ṳ'..='ṻ' | 'Ụ'..='ự' => "u",
        'Ṽ'..='ṿ' => "v",
        'Ŵ' | 'ŵ' | 'Ẁ'..='ẉ' | 'ẘ' => "w",
        'Ẋ'..='ẍ' => "x",
        'Ý' | 'ý' | 'ÿ' | 'Ŷ'..='Ÿ' | 'Ẏ' | 'ẏ' | 'ẙ' | 'Ỳ'..='ỹ' => "y",
        'Ź'..='ž' | 'Ẑ'..='ẕ' => "z",
        '\u{2018}' | '\u{2019}' | '\u{2bc}' => "'",
        '\u{201c}' | '\u{201d}' => "\"",
        '\u{2010}'..='\u{2015}' | '\u{2212}' => "-",
        '…' => "...",
        c if c.is_whitespace() => " ",
        _ => return None,
    })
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
        let place = self.place();
        for (line, entry) in self.search.iter_mut().zip(&self.entries) {
            if entry.window.pid == pid {
                index_text(line, &entry.window);
            }
        }
        self.rematch(false);
        self.return_to(place);
    }

    /// Update the search text of one entry that was replaced.
    pub(super) fn reindex(&mut self, index: usize) {
        if let Some(line) = self.search.get_mut(index) {
            index_text(line, &self.entries[index].window);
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
        self.gap = None;
    }

    pub(super) fn rematch(&mut self, narrower: bool) {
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
