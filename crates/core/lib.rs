//! Window ordering, search and selection with no operating-system dependencies.
//!
//! Start with a front-to-back snapshot, call [`prepare`] to apply the current
//! scope, then [`History::sort`] to apply recent focus changes. Create one
//! [`Deck`] per session. Its entry indices stay stable as metadata arrives.
//! Keep only the [`History`] between sessions.
//!
//! ```
//! use alttab_core::{Deck, Entry, History, State, Window, prepare};
//!
//! let mut entries: Vec<Entry> = (1..=3)
//!     .map(|pid| Entry {
//!         window: Window {
//!             pid,
//!             id: pid as u32,
//!             app: format!("Editor {pid}"),
//!             title: String::new(),
//!             bounds: [0., 0., 800., 600.],
//!         },
//!         screen: 0,
//!         state: State::Visible,
//!     })
//!     .collect();
//! let mut history = History::default();
//! prepare(&mut entries, 1, false, None, true);
//! history.sort(&mut entries, 1, |_| false);
//! let mut deck = Deck::new(entries, 1, 1);
//! assert_eq!(deck.current().map(|e| e.window.pid), Some(2));
//! deck.filter("editor 3".into());
//! assert_eq!(deck.matches(), &[2]);
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod catalog;
mod deck;
mod history;

pub use catalog::{Entry, State, Window, attachments, display, prepare, same_frame};
pub use deck::Deck;
pub use history::History;

#[cfg(test)]
mod tests;
