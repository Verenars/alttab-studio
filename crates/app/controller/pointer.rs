//! Pointer navigation and native button tracking. Capture the exact window
//! on mouse-down so a metadata update cannot redirect a pending click.

use super::{Controller, update};
use crate::{
    keys::Key,
    ui::{context_menu, toolbar::Selection},
};
use alttab_core::Deck;
use alttab_macos::accessibility::Action;
use objc2_app_kit::NSEvent;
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

    pub(super) fn context_menu(&mut self, event: &NSEvent) {
        let Some(session) = &mut self.active else {
            return;
        };
        let range = session.range();
        let Some(slot) = session.grid.hit(event.locationInWindow(), range.len()) else {
            return;
        };
        session.navigated = true;
        session.deck.select(range.start + slot);
        let Some(entry) = session.deck.current().cloned() else {
            return;
        };
        let grouped = session.ax && !session.can_manage();
        self.render();
        let key = context_menu::show(self.panel.view(), event, &entry, grouped);
        if key == Key::Ignore {
            self.finish(None);
        } else {
            self.key(key);
        }
    }

    pub(super) fn point(&mut self, location: NSPoint, clicked: bool) {
        let Some(session) = &mut self.active else {
            return;
        };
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
                || session.deck.cursor() == next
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
    use super::{Deck, Selection, tracked_position};
    use alttab_core::{Entry, Window};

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
            hidden: false,
            minimized: false,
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
