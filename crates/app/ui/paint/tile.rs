//! Layout and lifecycle of one reusable window card.
use super::{
    Page, Symbols, compact_caption, rect,
    widgets::{Label, Picture},
};
use objc2_app_kit::{NSImage, NSView};
use objc2_foundation::NSRect;

pub(super) struct Tile {
    icon: Picture,
    preview: Picture,
    status: Picture,
    name: Label,
    title: Label,
    digit: Label,
}

fn preview_area(area: NSRect) -> NSRect {
    rect(
        area.origin.x + 10.,
        area.origin.y + 41.,
        area.size.width - 20.,
        100.,
    )
}

fn small_icon(area: NSRect) -> NSRect {
    rect(area.origin.x + 9., area.origin.y + 106., 38., 38.)
}

fn large_icon(area: NSRect) -> NSRect {
    rect(
        area.origin.x + (area.size.width - 100.) * 0.5,
        area.origin.y + 40.,
        100.,
        100.,
    )
}

impl Tile {
    pub(super) fn new(view: &NSView) -> Self {
        let status = Picture::symbol(view);
        let digit = Label::digit(view);
        Self {
            preview: Picture::new(view),
            icon: Picture::new(view),
            status,
            name: Label::new(view, 13., 0.26, false),
            title: Label::new(view, 12., 0., true),
            digit,
        }
    }

    pub(super) fn clear(&self) {
        self.icon.clear();
        self.preview.clear();
        self.status.clear();
        self.name.clear();
        self.title.clear();
        self.digit.clear();
    }

    pub(super) fn preview(&self, area: NSRect, image: &NSImage) {
        self.preview.show(Some(image), preview_area(area));
        self.icon.move_to(small_icon(area));
    }

    /// Remove private data after ordering out the panel. The slot number
    /// is stable and contains no user content.
    pub(super) fn dismiss(&self, page: &Page, slot: usize) {
        if self.preview.is_shown() {
            self.preview.clear();
            self.icon
                .move_to(large_icon(page.grid.card(slot, page.cards.len())));
        }
        self.icon.erase();
        self.status.clear();
        self.name.erase();
        self.title.erase();
    }

    pub(super) fn update(&self, page: &Page, slot: usize, area: NSRect, symbols: &Symbols) {
        let card = &page.cards[slot];
        let (x, y, w) = (area.origin.x, area.origin.y, area.size.width);
        let compact = page.grid.compact;
        let numbered = !compact && slot < 9 && !page.searching;
        let status_x = x + w - if numbered { 54. } else { 31. };
        self.status
            .show(symbols.status(card), rect(status_x, y + 12., 18., 16.));
        if numbered {
            let digits = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
            self.digit
                .show(digits[slot], rect(x + w - 30., y + 12., 18., 16.));
        } else {
            self.digit.clear();
        }
        let icon = card.icon.as_deref().or(symbols.windows.as_deref());
        if compact {
            self.preview.clear();
            self.title.clear();
            self.icon
                .show(icon, rect(x + (w - 56.) * 0.5, y + 34., 56., 56.));
            self.name.show(
                compact_caption(&page.cards, slot),
                rect(x + 8., y + 92., w - 16., 20.),
            );
        } else {
            self.preview
                .show(card.preview.as_deref(), preview_area(area));
            self.icon.show(
                icon,
                if card.preview.is_some() {
                    small_icon(area)
                } else {
                    large_icon(area)
                },
            );
            self.name
                .show(&card.app, rect(x + 8., y + 148., w - 16., 20.));
            self.title
                .show(&card.detail, rect(x + 8., y + 170., w - 16., 18.));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::layout::Grid;
    use objc2_foundation::NSSize;
    #[test]
    fn resetting_after_a_preview_restores_the_centered_icon_for_each_slot() {
        for count in [1, 2, 3, 7, 11, 12] {
            let grid = Grid::new(count, false, NSSize::new(2560., 1440.));
            for i in 0..count {
                let area = grid.card(i, count);
                let large = large_icon(area);
                assert_ne!(small_icon(area), large);
                assert_eq!(large.size, NSSize::new(100., 100.));
                assert_eq!(large.origin.x + 50., area.origin.x + area.size.width * 0.5);
                assert_eq!(large.origin.y, area.origin.y + 40.);
            }
        }
    }
}
