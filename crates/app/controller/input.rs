//! Decode AppKit events once. Hotkeys, toolbar buttons and context menus all
//! route their choices through the same keyboard actions.

use super::{Controller, update};
use crate::{
    keys::{self, Key},
    ui::dialogs,
};
use alttab_core::Deck;
use alttab_macos::accessibility::Action;
use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags, NSEventType};
use std::ops::Range;

pub(crate) fn input(event: &NSEvent) {
    let choice = match event.r#type() {
        NSEventType::RightMouseDown => update(|app| app.right_click(event)),
        NSEventType::LeftMouseDown if event.modifierFlags().contains(Flags::Control) => {
            update(|app| app.right_click(event))
        }
        _ => return update(|app| app.handle(event)),
    };
    // The menu runs its own event loop. Leave the controller free for previews
    // and window information that arrive in the meantime.
    if let Some(choice) = choice {
        choice.run(event);
    }
}

impl Controller {
    fn handle(&mut self, event: &NSEvent) {
        let Some(session) = &mut self.active else {
            return;
        };
        let flags = event.modifierFlags();
        match event.r#type() {
            NSEventType::FlagsChanged => {
                if !flags.contains(Flags::Option) {
                    self.release();
                }
            }
            NSEventType::LeftMouseDown => {
                if session.accepts_press(event.clickCount()) {
                    self.point(event.locationInWindow(), true);
                }
            }
            NSEventType::MouseMoved => self.point(event.locationInWindow(), false),
            NSEventType::ScrollWheel => self.scroll(event),
            NSEventType::KeyDown => {
                let chars = event
                    .charactersIgnoringModifiers()
                    .map_or_else(String::new, |s| s.to_string());
                let (holding, searching) = (session.holding, session.in_search());
                let repeat = event.isARepeat();
                let key = keys::interpret(
                    event.keyCode(),
                    flags,
                    &chars,
                    !searching,
                    session.grid.compact,
                    repeat,
                );
                self.key(keys::active_shortcut(
                    key, flags, holding, searching, repeat,
                ));
            }
            _ => {}
        }
    }

    pub(super) fn key(&mut self, key: Key) {
        let Some(session) = &mut self.active else {
            return;
        };
        if self.trace && !matches!(key, Key::Text(_)) {
            eprintln!("action={key:?}");
        }
        if key != Key::Ignore {
            session.navigated = true;
        }
        match key {
            Key::Cancel => self.finish(None),
            // Keep a query without results so that it can be corrected.
            Key::Select if session.deck.current().is_none() && session.in_search() => {}
            Key::Select => self.finish(Some(Action::Raise)),
            Key::Help => {
                self.finish(None);
                dialogs::help(self.mtm);
            }
            Key::Hide | Key::Quit | Key::ForceQuit => self.application_action(key),
            Key::Close | Key::Minimize | Key::FullScreen | Key::Zoom => self.window_action(key),
            Key::Digit(n) => {
                if let Some(position) = numbered_position(session.range(), n) {
                    session.deck.select(position);
                    self.finish(Some(Action::Raise));
                }
            }
            Key::Search | Key::Clear | Key::Erase | Key::Text(_) => {
                if edit_search(&mut session.deck, &mut session.searching, key) {
                    self.render();
                }
            }
            Key::Next(delta) => {
                session.deck.advance(delta);
                self.refresh_selection();
            }
            Key::Glide(direction) => {
                session.deck.nudge(direction);
                self.refresh_selection();
            }
            Key::Row(direction) => {
                session.deck.change_row(session.grid.columns, direction);
                self.refresh_selection();
            }
            Key::Page(direction) => {
                session.deck.change_page(session.grid.capacity, direction);
                self.refresh_selection();
            }
            Key::First => {
                session.deck.select(0);
                self.refresh_selection();
            }
            Key::Last => {
                session
                    .deck
                    .select(session.deck.matches().len().saturating_sub(1));
                self.refresh_selection();
            }
            Key::Ignore => {}
        }
    }

    /// If the page is unchanged, redraw only the old and new selection rings.
    pub(super) fn refresh_selection(&mut self) {
        if let Some(position) = self.active.as_ref().and_then(|s| s.deck.selected())
            && !self.panel.select(position)
        {
            self.render();
        }
    }
}

/// Digits are one-based and relative to the visible page, including a partial
/// last page. An absent digit must never commit the previous selection.
fn numbered_position(mut page: Range<usize>, digit: usize) -> Option<usize> {
    page.nth(digit.checked_sub(1)?)
}

/// An empty query still captures letters after Backspace. Only explicit Clear
/// restores the single-letter window commands.
fn edit_search(deck: &mut Deck, searching: &mut bool, key: Key) -> bool {
    match key {
        Key::Search => *searching = true,
        Key::Erase if !deck.query().is_empty() => {
            let mut query = deck.query().to_owned();
            query.pop();
            deck.filter(query);
        }
        Key::Clear => {
            *searching = false;
            deck.filter(String::new());
        }
        Key::Text(chars) if deck.query().len() + chars.len() <= 120 => {
            *searching = true;
            deck.filter(format!("{}{chars}", deck.query()));
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{Deck, Key, edit_search, numbered_position};

    #[test]
    fn digits_cannot_commit_a_missing_card_on_the_last_page() {
        assert_eq!(numbered_position(8..10, 1), Some(8));
        assert_eq!(numbered_position(8..10, 2), Some(9));
        assert_eq!(numbered_position(8..10, 3), None);
        assert_eq!(numbered_position(8..10, 0), None);
        assert_eq!(numbered_position(0..0, 1), None);
    }

    #[test]
    fn backspace_to_an_empty_query_keeps_window_commands_disabled() {
        let mut deck = Deck::new(Vec::new(), 0, 0);
        let mut searching = false;
        assert!(edit_search(
            &mut deck,
            &mut searching,
            Key::Text("ş".into())
        ));
        assert!(edit_search(&mut deck, &mut searching, Key::Erase));
        assert!(deck.query().is_empty());
        assert!(!edit_search(&mut deck, &mut searching, Key::Erase));
        assert!(searching);
        assert!(edit_search(&mut deck, &mut searching, Key::Clear));
        assert!(!searching);
    }
}
