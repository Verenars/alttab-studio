//! A key-capable, nonactivating panel. AppKit restores the previous key window
//! on dismissal. Only the switcher's own events are handled here.
mod native;

use super::{
    layout::{Grid, rect},
    paint::{Controls, Page},
    toolbar::Toolbar,
};
use alttab_macos::preferences::OptionKey;
use native::{Canvas, Drawing, SwitchPanel, outline};
use objc2::{DefinedClass, MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSImage, NSScreen, NSView, NSWorkspace};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect};

fn solid_background() -> bool {
    OptionKey::Opaque.enabled()
        || NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

/// A new panel and an ordered-out panel are both empty. Neither is on
/// screen, even transparently, until the user requests a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Presentation {
    Hidden,
    Preparing,
    Visible,
}

impl Presentation {
    fn can_prepare(self, same_appearance: bool) -> bool {
        self == Self::Hidden && same_appearance
    }

    fn dismiss(&mut self) -> Option<Self> {
        match self {
            Self::Hidden => None,
            Self::Preparing | Self::Visible => Some(std::mem::replace(self, Self::Hidden)),
        }
    }
}

pub(crate) struct Panel {
    state: Presentation,
    presented: bool,
    opaque: bool,
    window: Retained<SwitchPanel>,
    canvas: Retained<Canvas>,
    controls: Controls,
    pub(crate) toolbar: Toolbar,
    visible_page: Option<Page>,
}

impl Panel {
    pub(crate) fn new(mtm: MainThreadMarker) -> Self {
        // Start at the natural size for the reserved slots. render() always
        // uses the actual pointer display, current preferences and fresh count.
        let initial = NSScreen::mainScreen(mtm).map_or_else(
            || rect(0., 0., 458., 298.),
            |screen| {
                let visible = screen.visibleFrame();
                Grid::new(
                    Controls::INITIAL_SLOTS,
                    OptionKey::Compact.enabled(),
                    visible.size,
                )
                .centered(visible)
            },
        );
        let opaque = solid_background();
        let (window, canvas) = native::build(mtm, initial, opaque);
        let controls = Controls::new(&canvas);
        let toolbar = Toolbar::new(&canvas);
        Self {
            state: Presentation::Hidden,
            presented: false,
            opaque,
            window,
            canvas,
            controls,
            toolbar,
            visible_page: None,
        }
    }

    pub(crate) fn can_prepare(&self) -> bool {
        self.state.can_prepare(self.opaque == solid_background())
    }

    /// Overlap the nonactivating panel's focus request with WindowServer's
    /// snapshot. The previous page was cleared on hide. Only reveal the window
    /// after its new frame, labels and selection have all been installed.
    pub(crate) fn prepare(&mut self) {
        debug_assert_eq!(self.state, Presentation::Hidden);
        self.state = Presentation::Preparing;
        self.window.setAlphaValue(0.);
        if self.presented {
            // Reorder the existing surface before AppKit checks the cursor
            // position while taking key focus. Both calls are synchronous.
            self.window.orderFront(None);
            self.window.makeKeyWindow();
        } else {
            self.window.makeKeyAndOrderFront(None);
        }
    }

    /// Ordinary cursor steps leave the rest of the visible page untouched.
    pub(crate) fn select(&mut self, index: usize) -> bool {
        let Some(page) = &mut self.visible_page else {
            return false;
        };
        if page.index / page.grid.capacity != index / page.grid.capacity {
            return false;
        }
        let slot = index % page.grid.capacity;
        let Some(drawing) = self.canvas.ivars().get() else {
            return false;
        };
        if slot >= drawing.count {
            return false;
        }
        if drawing.selected != Some(slot) {
            page.index = index;
            let resumed = !std::mem::replace(&mut page.highlighted, true);
            let Drawing { grid, count, .. } = drawing;
            if resumed || grid.compact || page.searching || page.total > grid.capacity {
                self.controls.captions(page);
            }
            self.canvas.ivars().set(Some(Drawing {
                selected: Some(slot),
                ..drawing
            }));
            for slot in drawing.selected.into_iter().chain([slot]) {
                self.canvas
                    .setNeedsDisplayInRect(outline(grid.card(slot, count)));
            }
        }
        true
    }

    pub(crate) fn render(
        &mut self,
        screen: NSRect,
        page: Page,
        timing: &mut crate::timing::Opening,
    ) {
        if self.state == Presentation::Hidden && self.opaque != solid_background() {
            *self = Self::new(self.window.mtm());
        }
        timing.mark("appearance");
        let grid = page.grid;
        let frame = grid.centered(screen);

        if self.window.frame() != frame {
            self.window.setFrame_display(frame, false);
        }
        if self.canvas.frame().size != frame.size {
            self.canvas.setFrameSize(frame.size);
        }
        timing.mark("frame");
        self.controls.update(&self.canvas, &page);
        self.canvas.ivars().set(Some(Drawing {
            grid,
            count: page.cards.len(),
            selected: page.selected_slot(),
            opaque: self.opaque,
        }));
        self.visible_page = Some(page);
        timing.mark("controls");
        self.canvas.setNeedsDisplay(true);
        if self.state == Presentation::Preparing {
            self.window.setAlphaValue(1.);
            if !self.window.isVisible() || !self.window.isKeyWindow() {
                self.window.makeKeyAndOrderFront(None);
            }
            timing.mark("reveal");
        } else if !self.window.isVisible() {
            self.window.makeKeyAndOrderFront(None);
            timing.mark("order");
        }
        if self.state != Presentation::Visible {
            self.window.makeFirstResponder(None);
            self.state = Presentation::Visible;
            self.presented = true;
            timing.mark("responder");
        }
    }

    pub(crate) fn ensure_focus(&self) {
        if self.window.isVisible() && !self.window.isKeyWindow() {
            self.window.makeKeyWindow();
        }
    }

    pub(crate) fn view(&self) -> &NSView {
        &self.canvas
    }

    pub(crate) fn number(&self) -> isize {
        self.window.windowNumber()
    }

    pub(crate) fn ready_for_input(&self) -> bool {
        self.window.isVisible() && self.window.isKeyWindow() && self.window.alphaValue() == 1.
    }

    pub(crate) fn preview(&self, slot: usize, area: NSRect, image: &NSImage) {
        self.controls.preview(slot, area, image);
    }

    pub(crate) fn pointer(&self) -> NSPoint {
        self.window.mouseLocationOutsideOfEventStream()
    }

    /// Convert a point on the screen like those of mouse events.
    pub(crate) fn locate(&self, point: NSPoint) -> NSPoint {
        self.window.convertPointFromScreen(point)
    }

    pub(crate) fn hide(&mut self) {
        let Some(previous) = self.state.dismiss() else {
            return;
        };
        self.window.orderOut(None);
        if previous == Presentation::Preparing {
            self.window.setAlphaValue(1.);
            return;
        }
        self.toolbar.update(None);
        self.canvas.ivars().set(None);
        if let Some(page) = self.visible_page.take() {
            self.controls.dismiss(&page);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Presentation::*;

    #[test]
    fn early_release_returns_focus_even_before_content_is_visible() {
        let mut state = Preparing;
        assert_eq!(state.dismiss(), Some(Preparing));
        assert_eq!(state, Hidden);
        assert_eq!(state.dismiss(), None);
        assert!(state.can_prepare(true));
    }

    #[test]
    fn first_and_later_openings_can_prepare_when_appearance_matches() {
        let mut state = Hidden;
        assert_eq!(state.dismiss(), None);
        assert!(state.can_prepare(true));
        assert!(!state.can_prepare(false));
        assert!(!Preparing.can_prepare(true));
        state = Visible;
        assert!(!state.can_prepare(true));
        assert_eq!(state.dismiss(), Some(Visible));
        assert!(!state.can_prepare(false));
        assert!(state.can_prepare(true));
    }
}
