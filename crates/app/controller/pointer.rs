//! Pointer navigation and native button tracking. Capture the exact window
//! on mouse-down so a metadata update cannot redirect a pending click.

use super::{Controller, update};
use crate::{
    keys::Key,
    ui::{context_menu, toolbar::Selection},
};
use alttab_core::{Deck, Entry};
use alttab_macos::accessibility::Action;
use objc2::{Message, rc::Retained};
use objc2_app_kit::{NSEvent, NSView};
use objc2_foundation::NSPoint;
use std::{
    ops::Range,
    time::{Duration, Instant},
};

pub(crate) fn pointer_entered() {
    update(Controller::refresh_hover);
}

pub(crate) fn pointer_exited() {
    update(|app| {
        if app.active.as_ref().is_some_and(|s| s.pressed.is_none()) {
            app.panel.toolbar.update(None);
        }
    });
}

pub(crate) fn on_toolbar(mut point: NSPoint) -> bool {
    update(|app| {
        let Some(session) = &mut app.active else {
            return false;
        };
        if session.just_shifted(Instant::now()) {
            return false;
        }
        point.y = session.grid.height - point.y;
        if let Some(row) = app.panel.toolbar.row
            && row.hit(point)
        {
            session.pressed = Some(row.selection);
            return true;
        }
        false
    })
}

pub(crate) fn end_tracking() {
    update(|app| {
        if let Some(session) = &mut app.active {
            session.pressed = None;
            app.refresh_hover();
        }
    });
}

pub(crate) fn toolbar_action(key: Key) {
    update(|app| {
        let Some(session) = &mut app.active else {
            return;
        };
        let Some(row) = app.panel.toolbar.row else {
            return;
        };
        let selected = session.pressed.take().unwrap_or(row.selection);
        if selected == row.selection
            && let Some(position) = tracked_position(&session.deck, session.range(), selected)
        {
            session.deck.select(position);
            app.key(key);
        }
    });
}

/// A right-clicked card and what its native menu needs to know about it.
pub(super) struct Choice {
    view: Retained<NSView>,
    generation: u64,
    selected: Selection,
    entry: Entry,
    grouped: bool,
}

impl Choice {
    /// Returns when the menu closes. Nothing may borrow the controller here.
    pub(super) fn run(self, event: &NSEvent) {
        let key = context_menu::show(&self.view, event, &self.entry, self.grouped);
        update(|app| app.choose(self.generation, self.selected, key));
    }
}

fn tracked_position(deck: &Deck, mut page: Range<usize>, selected: Selection) -> Option<usize> {
    let entry = deck.entries().get(selected.index)?;
    if selected != Selection::new(selected.index, entry) {
        return None;
    }
    page.find(|&position| deck.matches().get(position) == Some(&selected.index))
}

impl Controller {
    fn refresh_hover(&mut self) {
        if let Some(session) = &mut self.active
            && session.pressed.is_none()
        {
            self.panel
                .toolbar
                .update(session.hovered(self.panel.pointer()));
        }
    }

    pub(super) fn right_click(&mut self, event: &NSEvent) -> Option<Choice> {
        let session = self.active.as_mut()?;
        if session.just_shifted(Instant::now()) {
            return None;
        }
        let range = session.range();
        let slot = session.grid.hit(event.locationInWindow(), range.len())?;
        session.navigated = true;
        session.deck.select(range.start + slot);
        let choice = Choice {
            view: self.panel.view().retain(),
            generation: session.generation,
            selected: Selection::new(
                session.deck.matches()[range.start + slot],
                session.deck.current()?,
            ),
            entry: session.deck.current()?.clone(),
            grouped: session.ax && !session.can_manage(),
        };
        session.choosing = true;
        self.render();
        Some(choice)
    }

    fn choose(&mut self, generation: u64, selected: Selection, key: Key) {
        let Some(session) = self
            .active
            .as_mut()
            .filter(|session| session.generation == generation)
        else {
            return;
        };
        session.choosing = false;
        // Window information may have moved the card or replaced it.
        let cards = 0..session.deck.matches().len();
        if key != Key::Ignore
            && let Some(position) = tracked_position(&session.deck, cards, selected)
        {
            session.deck.select(position);
            self.key(key);
            self.focus_panel();
        } else {
            self.finish(None);
        }
    }

    pub(super) fn point(&mut self, location: NSPoint, clicked: bool) {
        let Some(session) = &mut self.active else {
            return;
        };
        if clicked && session.just_shifted(Instant::now()) {
            return;
        }
        let range = session.range();
        if !clicked && session.pressed.is_none() {
            self.panel.toolbar.update(session.hovered(location));
        }
        let Some(slot) = session.grid.hit(location, range.len()) else {
            return;
        };
        let next = range.start + slot;
        if !clicked
            && (session.holding
                || session.deck.selected() == Some(next)
                || session.began.elapsed() < Duration::from_millis(110))
        {
            return;
        }
        session.navigated = true;
        session.deck.select(next);
        if clicked {
            self.finish(Some(Action::Raise));
        } else {
            self.refresh_selection();
        }
    }

    pub(super) fn scroll(&mut self, event: &NSEvent) {
        let Some(session) = &mut self.active else {
            return;
        };
        if session
            .last_scroll
            .is_some_and(|t| t.elapsed() < Duration::from_millis(85))
        {
            return;
        }
        let delta = event.scrollingDeltaY() + event.scrollingDeltaX();
        if delta.abs() < 0.05 {
            return;
        }
        session.navigated = true;
        session.last_scroll = Some(Instant::now());
        session.deck.advance(if delta > 0. { -1 } else { 1 });
        self.refresh_selection();
    }
}

#[cfg(test)]
mod tests {
    use super::{Deck, Entry, Selection, tracked_position};
    use alttab_core::{State, Window};

    #[test]
    fn tracked_click_follows_its_window_but_never_a_replacement() {
        let mut entry = Entry {
            window: Window {
                id: 1,
                pid: 17,
                app: "Editor".into(),
                title: String::new(),
                bounds: [0.; 4],
            },
            screen: 0,
            state: State::Visible,
        };
        let first = entry.clone();
        entry.window.id = 2;
        let target = Selection::new(1, &entry);
        let mut deck = Deck::new(vec![first.clone(), entry], 17, 0);
        assert_eq!(tracked_position(&deck, 0..1, target), None);
        assert_eq!(tracked_position(&deck, 1..2, target), Some(1));

        deck.exclude(0);
        assert_eq!(tracked_position(&deck, 0..1, target), Some(0));
        let stale = Selection::new(1, &first);
        assert_eq!(tracked_position(&deck, 0..1, stale), None);
    }
}
