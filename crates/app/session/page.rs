//! Build a page and route pointer hits using the same slot geometry.
use super::Session;
use crate::ui::{
    icons::Icons,
    layout::Grid,
    paint::{Card, Page},
    toolbar::{Row, Selection, Shortcuts},
};
use alttab_core::{Entry, State};
use alttab_macos::preview::Scope;
use objc2::rc::Retained;
use objc2_app_kit::NSImage;
use objc2_foundation::NSPoint;

impl Session {
    /// The card at a point in the panel, by entry index, and where on the card
    /// the point is.
    pub(crate) fn card_at(&self, point: NSPoint) -> Option<(usize, NSPoint)> {
        let range = self.range();
        let slot = self.grid.hit(point, range.len())?;
        let index = *self.deck.matches().get(range.start + slot)?;
        let card = self.grid.card(slot, range.len()).origin;
        let place = NSPoint::new(point.x - card.x, self.grid.height - point.y - card.y);
        Some((index, place))
    }

    pub(crate) fn hovered(&mut self, point: NSPoint) -> Option<Row> {
        let range = self.range();
        let slot = self.grid.hit(point, range.len())?;
        let index = self.deck.matches()[range.start + slot];
        let entry = &self.deck.entries()[index];
        let pid = entry.window.pid;
        let can_quit = *self
            .can_quit
            .entry(pid)
            .or_insert_with(|| crate::ui::app_actions::can_quit_pid(pid));
        Some(Row {
            selection: Selection::new(index, entry),
            area: self.grid.card(slot, range.len()),
            can_quit,
            shortcuts: Shortcuts::for_session(self.holding, self.in_search()),
            window: (!self.ax || self.can_manage()) && entry.manageable(),
        })
    }

    /// Windows on the current page that can have a preview.
    pub(crate) fn wanted_previews(&self) -> (Vec<u32>, Scope) {
        let mut scope = Scope::OnScreen;
        let ids = self
            .range()
            .map(|i| &self.deck.entries()[self.deck.matches()[i]])
            .filter(|entry| entry.window.id != 0)
            .map(|entry| {
                if entry.state == State::Away {
                    scope = Scope::AllDesktops;
                }
                entry.window.id
            })
            .collect();
        (ids, scope)
    }

    /// The line below the application name.
    pub(super) fn detail(&self, entry: &Entry) -> String {
        let w = &entry.window;
        let count = self.counts.get(&w.pid).copied();
        // Repeating the application's name says nothing about the window.
        let title =
            (!w.title.is_empty() && w.title != w.app).then(|| w.title.replace(['\r', '\n'], " "));
        match (entry.state, count) {
            (State::Hidden, _) => "Gizli".to_owned(),
            (State::Windowless, _) => "Arka planda".to_owned(),
            (State::Minimized, _) => title.unwrap_or_else(|| "Küçültüldü".to_owned()),
            (State::Visible | State::Away, Some(count @ 2..)) => format!("{count} pencere"),
            (State::Away, _) => title.unwrap_or_else(|| "Başka masaüstünde".to_owned()),
            (State::Visible, Some(_)) => format!("Ekran {}", entry.screen + 1),
            (State::Visible, None) => title.unwrap_or_else(|| {
                format!(
                    "Ekran {}  ·  {:.0} × {:.0}",
                    entry.screen + 1,
                    w.bounds[2],
                    w.bounds[3]
                )
            }),
        }
    }

    pub(crate) fn page(&mut self, icons: &mut Icons) -> Page {
        // The panel follows the filtered count, even when metadata arrives late.
        self.grid = Grid::new(
            self.deck.matches().len(),
            self.grid.compact,
            self.screen.size,
        );
        let mut cards = Vec::with_capacity(self.range().len());
        let apps = std::mem::take(&mut self.initial_apps);
        // Repeated documents from one app share an icon for this render.
        let mut previous: Option<(i32, Option<Retained<NSImage>>)> = None;
        for i in self.range() {
            let entry = &self.deck.entries()[self.deck.matches()[i]];
            let w = &entry.window;
            let icon = match &previous {
                Some((pid, image)) if *pid == w.pid => image.clone(),
                _ => {
                    let known = apps
                        .iter()
                        .find(|app| app.pid == w.pid)
                        .map(|app| &app.application);
                    let image = icons.get(w.pid, known);
                    previous = Some((w.pid, image.clone()));
                    image
                }
            };
            cards.push(Card {
                state: entry.state,
                app: w.app.clone(),
                detail: self.detail(entry),
                icon,
                preview: self.previews.get(&w.id).cloned(),
            });
        }
        let mode = if self.same_app {
            "Aynı uygulama"
        } else if self.group {
            "Uygulamalar"
        } else {
            "Pencereler"
        };
        Page {
            grid: self.grid,
            mode,
            query: self.deck.query().to_owned(),
            cards,
            index: self.deck.cursor(),
            highlighted: self.deck.selected().is_some(),
            total: self.deck.matches().len(),
            holding: self.holding,
            searching: self.in_search(),
        }
    }
}
