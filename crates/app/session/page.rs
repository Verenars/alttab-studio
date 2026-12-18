//! Build a page and route pointer hits using the same slot geometry.
use super::Session;
use crate::ui::{
    icons::Icons,
    layout::Grid,
    paint::{Card, Page},
    toolbar::{Row, Selection, Shortcuts},
};
use objc2::rc::Retained;
use objc2_app_kit::NSImage;

impl Session {
    pub(crate) fn hovered(&mut self, point: objc2_foundation::NSPoint) -> Option<Row> {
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
            shortcuts: Shortcuts::for_session(
                self.holding,
                self.searching || !self.deck.query().is_empty(),
            ),
            window: (!self.ax || self.can_manage()) && !entry.hidden && !entry.app_only(),
        })
    }

    pub(crate) fn visible_ids(&self) -> Vec<u32> {
        self.range()
            .map(|i| self.deck.entries()[self.deck.matches()[i]].window.id)
            .filter(|id| *id != 0)
            .collect()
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
            let detail = if entry.hidden {
                "Gizli".to_owned()
            } else if entry.app_only() {
                "Arka planda".to_owned()
            } else if entry.minimized {
                if w.title.is_empty() {
                    "Küçültüldü".to_string()
                } else {
                    w.title.replace(['\r', '\n'], " ")
                }
            } else if let Some(count) = self.counts.get(&w.pid) {
                if *count > 1 {
                    format!("{count} pencere")
                } else {
                    format!("Ekran {}", entry.screen + 1)
                }
            } else if !w.title.is_empty() && w.title != w.app {
                w.title.replace(['\r', '\n'], " ")
            } else {
                format!(
                    "Ekran {}  ·  {:.0} × {:.0}",
                    entry.screen + 1,
                    w.bounds[2],
                    w.bounds[3]
                )
            };
            cards.push(Card {
                minimized: entry.minimized,
                hidden: entry.hidden,
                app: w.app.clone(),
                detail,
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
            total: self.deck.matches().len(),
            holding: self.holding,
            searching: self.searching || !self.deck.query().is_empty(),
        }
    }
}
