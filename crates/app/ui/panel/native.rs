//! Main-thread AppKit subclasses. Rust owns the native views and keeps only
//! layout and selection data in the canvas, never text or image contents.
use super::{Grid, rect};
use crate::{controller, ui::paint};
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBackingStoreType, NSBezierPath, NSColor, NSEvent,
    NSEventModifierFlags as Flags, NSEventType, NSGlassEffectView, NSPanel, NSPopUpMenuWindowLevel,
    NSTrackingArea, NSTrackingAreaOptions as Tracking, NSView, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSRect, ns_string};
use std::cell::Cell;

#[derive(Clone, Copy)]
pub(super) struct Drawing {
    pub(super) grid: Grid,
    pub(super) count: usize,
    pub(super) selected: Option<usize>,
    pub(super) opaque: bool,
}

define_class!(
    // SAFETY: NSView subclass confined to the main thread. Each method uses
    // the exact NSView selector signature and the drawing state is Copy.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "ATSCanvas"]
    #[ivars = Cell<Option<Drawing>>]
    pub(super) struct Canvas;

    impl Canvas {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool {
            true
        }

        #[unsafe(method(mouseEntered:))]
        fn entered(&self, _event: &NSEvent) {
            controller::pointer_entered();
        }

        #[unsafe(method(mouseExited:))]
        fn exited(&self, _event: &NSEvent) {
            controller::pointer_exited();
        }

        #[unsafe(method(drawRect:))]
        fn draw(&self, _dirty: NSRect) {
            if let Some(drawing) = self.ivars().get() {
                self.draw_cards(drawing);
            }
        }
    }
);

impl Canvas {
    fn draw_cards(&self, drawing: Drawing) {
        if drawing.opaque {
            NSColor::windowBackgroundColor().setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(self.bounds(), 24., 24.).fill();
        }
        for i in 0..drawing.count {
            let area = drawing.grid.card(i, drawing.count);
            if self.needsToDrawRect(outline(area)) {
                paint::background(area, Some(i) == drawing.selected);
            }
        }
    }
}

define_class!(
    // SAFETY: NSPanel permits overriding key status and event dispatch.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "ATSPanel"]
    pub(super) struct SwitchPanel;
    impl SwitchPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_be_key(&self) -> bool {
            true
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign(&self) {
            // SAFETY: forward to NSWindow's zero-argument void implementation.
            unsafe { let _: () = msg_send![super(self), resignKeyWindow]; }
            controller::lost_focus();
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn equivalent(&self, event: &NSEvent) -> bool {
            if event.r#type() == NSEventType::KeyDown
                && event.modifierFlags().contains(Flags::Command)
            {
                controller::input(event);
                true
            } else {
                false
            }
        }

        #[unsafe(method(sendEvent:))]
        fn send(&self, event: &NSEvent) {
            if event.r#type() == NSEventType::LeftMouseDown
                && !event.modifierFlags().contains(Flags::Control)
                && controller::on_toolbar(event.locationInWindow())
            {
                // SAFETY: AppKit tracks native buttons through mouse-up, which
                // lets the user drag away to cancel a pending action.
                unsafe { let _: () = msg_send![super(self), sendEvent: event]; }
                controller::end_tracking();
                return;
            }
            match event.r#type() {
                NSEventType::FlagsChanged | NSEventType::KeyDown | NSEventType::LeftMouseDown
                | NSEventType::RightMouseDown | NSEventType::MouseMoved | NSEventType::ScrollWheel => {
                    controller::input(event);
                }
                _ => {
                    // SAFETY: forward the original live event and selector to NSPanel.
                    unsafe { let _: () = msg_send![super(self), sendEvent: event]; }
                }
            }
        }
    }
);

/// Include the outer edge of the selection stroke in AppKit invalidations.
pub(super) fn outline(area: NSRect) -> NSRect {
    rect(
        area.origin.x - 2.,
        area.origin.y - 2.,
        area.size.width + 4.,
        area.size.height + 4.,
    )
}

pub(super) fn build(
    mtm: MainThreadMarker,
    initial: NSRect,
    opaque: bool,
) -> (Retained<SwitchPanel>, Retained<Canvas>) {
    let bounds = rect(0., 0., initial.size.width, initial.size.height);
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    // SAFETY: use the designated initializers with their exact signatures.
    // Set Rust ivars before invoking NSView's initWithFrame:.
    let (window, canvas): (Retained<SwitchPanel>, Retained<Canvas>) = unsafe {
        let allocated = SwitchPanel::alloc(mtm);
        let canvas = Canvas::alloc(mtm).set_ivars(Cell::new(None));
        (
            msg_send![allocated, initWithContentRect: initial, styleMask: style,
                backing: NSBackingStoreType::Buffered, defer: false],
            msg_send![super(canvas), initWithFrame: bounds],
        )
    };
    // SAFETY: the retained window can only be closed by dropping Panel.
    unsafe {
        window.setReleasedWhenClosed(false);
    }
    canvas.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    if opaque {
        window.setContentView(Some(&canvas));
    } else {
        let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), bounds);
        glass.setCornerRadius(30.);
        glass.setContentView(Some(&canvas));
        window.setContentView(Some(&glass));
    }
    // SAFETY: Canvas implements mouseExited: and mouseEntered:.
    // The area is attached to its owning view. No user info is passed.
    let tracking = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            NSRect::ZERO,
            Tracking::MouseEnteredAndExited | Tracking::ActiveAlways | Tracking::InVisibleRect,
            Some(&canvas),
            None,
        )
    };
    canvas.addTrackingArea(&tracking);
    window.setTitle(ns_string!("AltTab Studio"));
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setHasShadow(true);
    window.setHidesOnDeactivate(false);
    // Switching must keep working while one of our own dialogs is open.
    window.setWorksWhenModal(true);
    window.setAcceptsMouseMovedEvents(true);
    window.setLevel(NSPopUpMenuWindowLevel);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    (window, canvas)
}
