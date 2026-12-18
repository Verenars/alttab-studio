//! One row of four window controls, shared by all cards. The pointer and the
//! keyboard cursor are independent, so a hover never commits a keyboard choice.
use super::layout::rect;
use crate::{controller, keys::Key};
use alttab_core::Entry;
use objc2::{MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSButton, NSCellImagePosition, NSColor, NSFocusRingType, NSImage, NSImageSymbolConfiguration,
    NSView,
};
use objc2_foundation::{NSArray, NSObject, NSPoint, NSRect, NSString, ns_string};

const ACTIONS: [Key; 4] = [Key::Quit, Key::Close, Key::Minimize, Key::FullScreen];

define_class!(
    // SAFETY: NSObject subclass with no extra state. AppKit dispatches button
    // actions on the main thread.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ATSToolbarTarget"]
    struct Target;
    impl Target {
        #[unsafe(method(choose:))]
        fn choose(&self, sender: &NSButton) {
            if sender.isEnabled() && !sender.isHidden() && let Ok(index) = usize::try_from(sender.tag())
                && let Some(key) = ACTIONS.into_iter().nth(index)
            {
                controller::toolbar_action(key);
            }
        }
    }
);

/// Entries can be enriched while a native button is tracking the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Selection {
    pub(crate) index: usize,
    pid: i32,
    id: u32,
    minimized: bool,
}

impl Selection {
    pub(crate) fn new(index: usize, entry: &Entry) -> Self {
        Self {
            index,
            pid: entry.window.pid,
            id: entry.window.id,
            minimized: entry.minimized,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Row {
    pub(crate) selection: Selection,
    pub(crate) area: NSRect,
    pub(crate) can_quit: bool,
    pub(crate) window: bool,
}

impl Row {
    fn visible(self, key: &Key) -> bool {
        match key {
            Key::Quit => self.can_quit,
            Key::Close | Key::Minimize => self.window,
            Key::FullScreen => self.window && !self.selection.minimized,
            _ => false,
        }
    }
    // Fixed positions prevent the close button moving under the pointer when
    // the hovered process cannot be quit (e.g. Finder).
    fn frames(self) -> [NSRect; 4] {
        std::array::from_fn(|i| {
            rect(
                self.area.origin.x + 8. + i as f64 * 24.,
                self.area.origin.y + 6.,
                22.,
                28.,
            )
        })
    }
    pub(crate) fn hit(self, point: NSPoint) -> bool {
        ACTIONS.iter().zip(self.frames()).any(|(key, frame)| {
            self.visible(key)
                && (frame.origin.x..frame.origin.x + frame.size.width).contains(&point.x)
                && (frame.origin.y..frame.origin.y + frame.size.height).contains(&point.y)
        })
    }
}

fn configure(button: &NSButton, key: &Key, minimized: bool) {
    let (symbol, title, shortcuts, color) = match key {
        Key::Quit => (
            "power.circle.fill",
            "Uygulamadan çık",
            "⌥Q  /  ⌘Q",
            NSColor::systemPurpleColor(),
        ),
        Key::Close => (
            "xmark.circle.fill",
            "Pencereyi kapat",
            "⌥W  /  ⌘W",
            NSColor::systemRedColor(),
        ),
        Key::Minimize if minimized => (
            "arrow.up.circle.fill",
            "Pencereyi geri al",
            "⌥M  /  ⌘M",
            NSColor::systemYellowColor(),
        ),
        Key::Minimize => (
            "minus.circle.fill",
            "Pencereyi küçült",
            "⌥M  /  ⌘M",
            NSColor::systemYellowColor(),
        ),
        Key::FullScreen => (
            "arrow.up.left.and.arrow.down.right.circle.fill",
            "Tam ekranı aç veya kapat",
            "⌥F  /  ⌃⌘F",
            NSColor::systemGreenColor(),
        ),
        _ => return,
    };
    let label = NSString::from_str(title);
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(symbol),
        Some(&label),
    );
    let colors =
        NSArray::from_retained_slice(&[NSColor::blackColor().colorWithAlphaComponent(0.66), color]);
    let config = NSImageSymbolConfiguration::configurationWithPointSize_weight(14., 0.18)
        .configurationByApplyingConfiguration(
            &NSImageSymbolConfiguration::configurationWithPaletteColors(&colors),
        );
    button.setToolTip(Some(&NSString::from_str(&format!(
        "{title}    {shortcuts}"
    ))));
    button.setSymbolConfiguration(Some(&config));
    button.setImage(image.as_deref());
}

pub(crate) struct Toolbar {
    buttons: [Retained<NSButton>; 4],
    restore_icon: bool,
    // NSControl's target is weak.
    _target: Retained<Target>,
    pub(crate) row: Option<Row>,
}

impl Toolbar {
    pub(crate) fn new(view: &NSView) -> Self {
        let mtm = view.mtm();
        // SAFETY: Target inherits the NSObject initializer.
        let target: Retained<Target> = unsafe { msg_send![Target::alloc(mtm), init] };
        let buttons = std::array::from_fn(|index| {
            // SAFETY: Target implements choose: with an NSButton sender and
            // remains retained by Toolbar for the lifetime of the buttons.
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    ns_string!(""),
                    Some(&target),
                    Some(sel!(choose:)),
                    mtm,
                )
            };
            button.setTag(index as isize);
            button.setHidden(true);
            button.setBordered(false);
            button.setImagePosition(NSCellImagePosition::ImageOnly);
            button.setRefusesFirstResponder(true);
            button.setFocusRingType(NSFocusRingType::None);
            button.setIgnoresMultiClick(true);
            configure(&button, &ACTIONS[index], false);
            view.addSubview(&button);
            button
        });
        Self {
            buttons,
            restore_icon: false,
            _target: target,
            row: None,
        }
    }
    pub(crate) fn update(&mut self, next: Option<Row>) {
        if self.row == next {
            return;
        }
        let old = self.row;
        self.row = next;
        // A pointer frequently crosses gaps between cards. Keep the last
        // symbol configuration while hidden; move only visible buttons.
        let frames = next.map(Row::frames);
        for (i, (button, key)) in self.buttons.iter().zip(&ACTIONS).enumerate() {
            let was_visible = old.is_some_and(|row| row.visible(key));
            let visible = next.is_some_and(|row| row.visible(key));
            if let (Some(row), Some(frames)) = (next, frames)
                && visible
            {
                if *key == Key::Minimize && self.restore_icon != row.selection.minimized {
                    self.restore_icon = row.selection.minimized;
                    configure(button, key, self.restore_icon);
                }
                if !was_visible || old.is_none_or(|old| old.area != row.area) {
                    button.setFrame(frames[i]);
                }
            }
            if visible != was_visible {
                button.setHidden(!visible);
            }
        }
    }
}

#[cfg(test)]
mod tests;
