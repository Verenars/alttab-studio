//! Reusable native AppKit controls. Only the card backgrounds are drawn here.
//! Unchanged labels and images avoid layout invalidation during keyboard repeats.
mod tile;
mod widgets;

use super::layout::{Grid, rect};
use alttab_core::State;
use objc2::rc::Retained;
use objc2_app_kit::{NSBezierPath, NSColor, NSImage, NSLineBreakMode, NSTextAlignment, NSView};
use objc2_foundation::{NSRect, NSString};
use std::cell::Cell;
use tile::Tile;
use widgets::{Label, Picture};

pub(crate) struct Card {
    pub(crate) app: String,
    pub(crate) detail: String,
    pub(crate) state: State,
    pub(crate) icon: Option<Retained<NSImage>>,
    pub(crate) preview: Option<Retained<NSImage>>,
}

pub(crate) struct Page {
    pub(crate) grid: Grid,
    pub(crate) mode: &'static str,
    pub(crate) query: String,
    pub(crate) cards: Vec<Card>,
    pub(crate) index: usize,
    /// False right after a card has left the panel, until the next step.
    pub(crate) highlighted: bool,
    pub(crate) total: usize,
    pub(crate) holding: bool,
    pub(crate) searching: bool,
}

impl Page {
    /// Slot of the highlighted card on this page.
    pub(crate) fn selected_slot(&self) -> Option<usize> {
        Some(self.index % self.grid.capacity)
            .filter(|&slot| self.highlighted && slot < self.cards.len())
    }
}

pub(crate) fn background(area: NSRect, selected: bool) {
    let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, 19., 19.);
    if selected {
        let accent = NSColor::controlAccentColor();
        accent.colorWithAlphaComponent(0.14).setFill();
        accent.setStroke();
        path.setLineWidth(2.5);
    } else {
        NSColor::labelColor()
            .colorWithAlphaComponent(0.055)
            .setFill();
        NSColor::separatorColor()
            .colorWithAlphaComponent(0.15)
            .setStroke();
        path.setLineWidth(1.);
    }
    path.fill();
    path.stroke();
}

struct Symbols {
    windows: Option<Retained<NSImage>>,
    search: Option<Retained<NSImage>>,
    minimized: Option<Retained<NSImage>>,
    hidden: Option<Retained<NSImage>>,
    away: Option<Retained<NSImage>>,
}

impl Symbols {
    fn new() -> Self {
        let symbol = |name: &str, alt: &str| {
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(name),
                Some(&NSString::from_str(alt)),
            )
        };
        Self {
            windows: symbol("rectangle.on.rectangle", "Pencereler"),
            search: symbol("magnifyingglass", "Ara"),
            minimized: symbol("minus.rectangle", "Küçültüldü"),
            hidden: symbol("eye.slash", "Gizli"),
            away: symbol("arrow.up.forward.square", "Başka masaüstünde"),
        }
    }

    fn status(&self, card: &Card) -> Option<&NSImage> {
        match card.state {
            State::Hidden => self.hidden.as_deref(),
            State::Minimized => self.minimized.as_deref(),
            State::Away => self.away.as_deref(),
            State::Visible | State::Windowless => None,
        }
    }
}

/// Distinguish same-app documents even when the search field occupies the footer.
fn compact_caption(cards: &[Card], slot: usize) -> &str {
    let card = &cards[slot];
    if card.state != State::Hidden
        && !card.detail.is_empty()
        && cards
            .iter()
            .enumerate()
            .any(|(i, other)| i != slot && other.app == card.app)
    {
        &card.detail
    } else {
        &card.app
    }
}

fn compact_detail(cards: &[Card], slot: usize) -> &str {
    let card = &cards[slot];
    if compact_caption(cards, slot) == card.app && !card.detail.is_empty() {
        &card.detail
    } else {
        &card.app
    }
}

fn query_text(query: &str) -> &str {
    if query.is_empty() {
        "Pencere ara…"
    } else {
        query
    }
}

/// Shown instead of a highlight: nothing opens until the user moves on.
const NEXT: &str = "⇥  Sonraki";

fn hint(page: &Page) -> String {
    if page.searching || page.total > page.grid.capacity {
        if page.total == 0 {
            "0 sonuç".into()
        } else if !page.highlighted {
            format!("– / {}", page.total)
        } else {
            format!("{} / {}", (page.index + 1).min(page.total), page.total)
        }
    } else if !page.highlighted && page.total > 0 {
        NEXT.into()
    } else if page.holding {
        "⌥S  Ara".into()
    } else {
        "↩  Seç     esc  İptal".into()
    }
}

pub(crate) struct Controls {
    symbols: Symbols,
    symbol: Picture,
    heading: Label,
    hint: Label,
    message: Label,
    tiles: Vec<Tile>,
    searching: Cell<bool>,
}

impl Controls {
    // Preallocate a small row of empty native views. No titles or images
    // are needed until the first snapshot. Grow on demand for larger pages.
    pub(crate) const INITIAL_SLOTS: usize = 6;

    pub(crate) fn new(view: &NSView) -> Self {
        let symbol = Picture::symbol(view);
        let heading = Label::new(view, 14., 0.23, false);
        heading.align(NSTextAlignment::Left);
        let hint = Label::new(view, 12., 0., false);
        hint.align(NSTextAlignment::Right);
        Self {
            symbols: Symbols::new(),
            symbol,
            heading,
            hint,
            message: Label::new(view, 13., 0.16, false),
            tiles: (0..Self::INITIAL_SLOTS).map(|_| Tile::new(view)).collect(),
            searching: Cell::new(false),
        }
    }

    /// A single thumbnail arrival only changes its own preview and icon.
    pub(crate) fn preview(&self, slot: usize, area: NSRect, image: &NSImage) {
        if let Some(tile) = self.tiles.get(slot) {
            tile.preview(area, image);
        }
    }

    /// Only for a panel that has already left the screen. A search or page
    /// change still uses clear() so unused slots never remain visible.
    pub(crate) fn dismiss(&self, page: &Page) {
        for (slot, tile) in self.tiles.iter().take(page.cards.len()).enumerate() {
            tile.dismiss(page, slot);
        }
        self.heading.erase();
        self.hint.erase();
        self.message.erase();
    }

    pub(crate) fn captions(&self, page: &Page) {
        let selected = page.selected_slot();
        let (w, h) = (page.grid.width, page.grid.height);
        let compact = page.grid.compact;
        if self.searching.replace(page.searching) != page.searching {
            self.heading.truncate(if page.searching {
                NSLineBreakMode::ByTruncatingHead
            } else {
                NSLineBreakMode::ByTruncatingTail
            });
        }
        if compact && !page.searching {
            self.symbol.clear();
            self.heading.clear();
            if page.total <= page.grid.capacity {
                self.hint.clear();
            }
            if !page.cards.is_empty() {
                let detail = selected.map_or(NEXT, |slot| compact_detail(&page.cards, slot));
                if page.total > page.grid.capacity {
                    self.hint
                        .show(&hint(page), rect(w - 83., h - 29., 66., 18.));
                    self.message.show(detail, rect(15., h - 30., w - 110., 20.));
                } else {
                    self.message.show(detail, rect(15., h - 30., w - 30., 20.));
                }
            }
        } else {
            let (left, top) = if compact { (17., h - 31.) } else { (23., 14.) };
            let side = if page.searching { 66. } else { 134. };
            let symbol = if page.searching {
                self.symbols.search.as_deref()
            } else {
                self.symbols.windows.as_deref()
            };
            self.symbol.show(symbol, rect(left, top + 2., 18., 16.));
            let title = if compact && page.query.is_empty() {
                "Ara…".to_owned()
            } else if page.searching {
                query_text(&page.query).to_owned()
            } else {
                format!("{}   ·   {}", page.mode, page.total)
            };
            self.heading.show(
                &title,
                rect(left + 24., top, w - 2. * left - 30. - side, 21.),
            );
            self.hint
                .show(&hint(page), rect(w - left - side, top + 2., side, 18.));
            if !page.cards.is_empty() {
                self.message.clear();
            }
        }
        if page.cards.is_empty() {
            let msg = if page.searching {
                "Eşleşen pencere yok"
            } else {
                "Pencere bulunamadı"
            };
            self.message.show(
                msg,
                rect(10., h * 0.5 - if compact { 22. } else { 0. }, w - 20., 21.),
            );
        }
    }

    pub(crate) fn update(&mut self, view: &NSView, page: &Page) {
        let grid = page.grid;
        self.captions(page);
        while self.tiles.len() < page.cards.len() {
            self.tiles.push(Tile::new(view));
        }
        for (i, tile) in self.tiles.iter().enumerate() {
            if i < page.cards.len() {
                tile.update(page, i, grid.card(i, page.cards.len()), &self.symbols);
            } else {
                tile.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests;
