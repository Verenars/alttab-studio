//! Shared geometry for the renderer and pointer hit-testing. Distances are points.
use objc2_foundation::{NSPoint, NSRect, NSSize};

pub(crate) fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Grid {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) columns: usize,
    pub(crate) capacity: usize,
    pub(crate) compact: bool,
    card: NSSize,
    gap: f64,
    top: f64,
}

impl Grid {
    /// Place the panel in the usable area of the target display, including
    /// displays to the left of or below the primary screen.
    pub(crate) fn centered(self, screen: NSRect) -> NSRect {
        rect(
            (screen.origin.x + (screen.size.width - self.width) * 0.5).floor(),
            (screen.origin.y + (screen.size.height - self.height) * 0.5).floor(),
            self.width,
            self.height,
        )
    }

    pub(crate) fn new(count: usize, compact: bool, screen: NSSize) -> Self {
        let (width, height, gap, max_cols, top, bottom) = if compact {
            (162., 122., 8., 8, 14., 38.)
        } else {
            (214., 204., 10., 6, 48., 16.)
        };
        let cols = (((screen.width - 88.) / (width + gap)) as usize).clamp(1, max_cols);
        let rows = (((screen.height - top - bottom - 40.) / (height + gap)) as usize).clamp(1, 2);
        let slots = count.clamp(1, cols * rows);
        let lines = slots.div_ceil(cols);
        let columns = slots.div_ceil(lines);
        let min_width = if compact { 206. } else { 356. };
        Grid {
            width: ((width + gap) * columns as f64 - gap + 32.)
                .max(min_width)
                .min(screen.width),
            height: top + bottom + (height + gap) * lines as f64 - gap,
            columns,
            capacity: columns * rows,
            compact,
            card: NSSize::new(width, height),
            gap,
            top,
        }
    }
    pub(crate) fn card(&self, slot: usize, count: usize) -> NSRect {
        let row = slot / self.columns;
        let in_row = (count - row * self.columns).min(self.columns);
        let step = self.card.width + self.gap;
        let x = ((self.width - step * in_row as f64 + self.gap) * 0.5).floor();
        rect(
            x + step * (slot % self.columns) as f64,
            self.top + row as f64 * (self.card.height + self.gap),
            self.card.width,
            self.card.height,
        )
    }
    pub(crate) fn hit(&self, point: NSPoint, count: usize) -> Option<usize> {
        // NSEvent locations start at bottom left. The view draws from top left.
        (0..count).find(|&i| {
            let card = self.card(i, count);
            (card.origin.x..card.origin.x + card.size.width).contains(&point.x)
                && (card.origin.y..card.origin.y + card.size.height)
                    .contains(&(self.height - point.y))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn centered_frame_preserves_size_and_respects_display_offsets() {
        for screen in [
            rect(0., 32., 1511., 917.),
            rect(-1920., -810., 1920., 1048.),
        ] {
            for compact in [true, false] {
                for count in [0, 1, 2, 5, 24] {
                    let grid = Grid::new(count, compact, screen.size);
                    let frame = grid.centered(screen);
                    assert_eq!(frame.size, NSSize::new(grid.width, grid.height));
                    for (offset, span, used) in [
                        (
                            frame.origin.x - screen.origin.x,
                            screen.size.width,
                            grid.width,
                        ),
                        (
                            frame.origin.y - screen.origin.y,
                            screen.size.height,
                            grid.height,
                        ),
                    ] {
                        assert!(offset >= 0.);
                        assert!((span - used - 2. * offset).abs() <= 1.);
                    }
                }
            }
        }
    }

    #[test]
    fn filtering_fits_two_cards_on_one_row() {
        let screen = NSSize::new(2560., 1440.);
        for compact in [true, false] {
            let full = Grid::new(26, compact, screen);
            let filtered = Grid::new(2, compact, screen);
            assert!(filtered.width < full.width && filtered.height < full.height);
            assert_eq!(filtered.columns, 2);
            assert_eq!(filtered.card(0, 2).origin.x, 16.);
        }
    }

    #[test]
    fn every_visible_slot_is_reachable() {
        for compact in [false, true] {
            for count in 1..90 {
                let grid = Grid::new(count, compact, NSSize::new(1280., 720.));
                let count = count.min(grid.capacity);
                for slot in 0..count {
                    let card = grid.card(slot, count);
                    assert!(card.origin.x >= 0. && card.origin.x + card.size.width <= grid.width);
                    assert!(card.origin.y + card.size.height < grid.height);
                    assert_eq!(
                        grid.hit(
                            NSPoint::new(card.origin.x + 4., grid.height - card.origin.y - 4.),
                            count
                        ),
                        Some(slot)
                    );
                }
                assert_eq!(grid.hit(NSPoint::new(0., 0.), count), None);
            }
        }
    }
}
