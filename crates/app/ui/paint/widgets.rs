//! Native views shared by the page header and the individual tiles.
//! Geometry stays cached when a session ends. Content does not.
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSColor, NSFont, NSImage, NSImageScaling, NSImageView, NSLineBreakMode, NSTextAlignment,
    NSTextField, NSView,
};
use objc2_foundation::{NSRect, NSString, ns_string};
use std::cell::{Cell, RefCell};

// Closing drops session text and images but keeps each native view's geometry.
// Visibility is independent of the last frame, so reopening an unchanged
// layout does not trigger another setFrame call for every label and image.
pub(super) struct Label {
    field: Retained<NSTextField>,
    frame: Cell<Option<NSRect>>,
    shown: Cell<bool>,
    text: RefCell<String>,
}

impl Label {
    pub(super) fn new(view: &NSView, size: f64, weight: f64, secondary: bool) -> Self {
        let field = NSTextField::labelWithString(ns_string!(""), view.mtm());
        field.setHidden(true);
        field.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
        field.setMaximumNumberOfLines(1);
        field.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        field.setAllowsExpansionToolTips(true);
        field.setAlignment(NSTextAlignment::Center);
        if secondary {
            field.setTextColor(Some(&NSColor::secondaryLabelColor()));
        }
        view.addSubview(&field);
        Self {
            field,
            frame: Cell::new(None),
            shown: Cell::new(false),
            text: RefCell::new(String::new()),
        }
    }

    pub(super) fn digit(view: &NSView) -> Self {
        let label = Self::new(view, 11., 0.20, true);
        label
            .field
            .setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                11., 0.24,
            )));
        label
    }

    pub(super) fn align(&self, alignment: NSTextAlignment) {
        self.field.setAlignment(alignment);
    }

    pub(super) fn truncate(&self, mode: NSLineBreakMode) {
        self.field.setLineBreakMode(mode);
    }

    pub(super) fn show(&self, text: &str, frame: NSRect) {
        let reveal = !self.shown.replace(true);
        let old = self.frame.replace(Some(frame));
        if old != Some(frame) {
            self.field.setFrame(frame);
        }
        let mut current = self.text.borrow_mut();
        if *current != text {
            self.field.setStringValue(&NSString::from_str(text));
            current.clear();
            current.push_str(text);
        }
        if reveal {
            self.field.setHidden(false);
        }
    }

    // Once the entire panel is ordered out, erase the text without toggling
    // the view. An unchanged layout can reuse its visible subviews next time.
    pub(super) fn erase(&self) {
        if !self.text.borrow().is_empty() {
            self.field.setStringValue(ns_string!(""));
            self.text.take();
        }
    }

    pub(super) fn clear(&self) {
        if self.shown.replace(false) {
            self.field.setHidden(true);
            self.erase();
        }
    }
}

pub(super) struct Picture {
    view: Retained<NSImageView>,
    frame: Cell<Option<NSRect>>,
    shown: Cell<bool>,
}

impl Picture {
    pub(super) fn new(parent: &NSView) -> Self {
        let view = NSImageView::initWithFrame(NSImageView::alloc(parent.mtm()), NSRect::ZERO);
        view.setHidden(true);
        view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        view.setAnimates(false);
        parent.addSubview(&view);
        Self {
            view,
            frame: Cell::new(None),
            shown: Cell::new(false),
        }
    }

    pub(super) fn symbol(parent: &NSView) -> Self {
        let picture = Self::new(parent);
        picture
            .view
            .setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        picture
    }

    pub(super) fn erase(&self) {
        if self.shown.get() {
            self.view.setImage(None);
        }
    }

    pub(super) fn is_shown(&self) -> bool {
        self.shown.get()
    }

    pub(super) fn show(&self, image: Option<&NSImage>, frame: NSRect) {
        let Some(image) = image else {
            return self.clear();
        };
        let reveal = !self.shown.replace(true);
        let old = self.frame.replace(Some(frame));
        if old != Some(frame) {
            self.view.setFrame(frame);
        }
        // Session reuses the same retained NSImage for an icon or thumbnail.
        if reveal || self.view.image().is_none_or(|v| !std::ptr::eq(&*v, image)) {
            self.view.setImage(Some(image));
        }
        if reveal {
            self.view.setHidden(false);
        }
    }

    pub(super) fn move_to(&self, frame: NSRect) {
        if self.shown.get() && self.frame.get().is_some_and(|old| old != frame) {
            self.frame.set(Some(frame));
            self.view.setFrame(frame);
        }
    }

    pub(super) fn clear(&self) {
        if self.shown.replace(false) {
            self.view.setImage(None);
            self.view.setHidden(true);
        }
    }
}
