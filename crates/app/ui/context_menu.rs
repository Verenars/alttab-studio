//! The native context menu keeps the clicked card fixed until tracking ends.
use crate::keys::Key;
use alttab_core::{Entry, State};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags, NSMenu, NSMenuItem, NSView};
use objc2_foundation::{NSObject, NSString};
use std::cell::Cell;

define_class!(
    // SAFETY: The target owns one integer on the main thread, with no custom drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ATSContextTarget"]
    #[ivars = Cell<isize>]
    struct Target;
    impl Target {
        #[unsafe(method(pick:))]
        fn pick(&self, item:&NSMenuItem) {
            self.ivars().set(item.tag());
        }
    }
);

pub(crate) fn show(view: &NSView, event: &NSEvent, entry: &Entry, grouped: bool) -> Key {
    let mtm = view.mtm();
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    menu.setAllowsContextMenuPlugIns(false);
    menu.addItem(&NSMenuItem::sectionHeaderWithTitle(
        &NSString::from_str(&entry.window.app),
        mtm,
    ));
    let allocated = Target::alloc(mtm).set_ivars(Cell::new(-1));
    // SAFETY: All ivars are initialized before calling NSObject's initializer.
    let target: Retained<Target> = unsafe { msg_send![super(allocated), init] };
    let minimized = entry.state == State::Minimized;
    let commands = [
        (Key::Select, "Öne getir", ""),
        (Key::Close, "Pencereyi kapat", "w"),
        (
            Key::Minimize,
            if minimized { "Geri al" } else { "Küçült" },
            "m",
        ),
        (Key::FullScreen, "Tam ekranı aç / kapat", "f"),
        (Key::Zoom, "Büyüt / eski boyuta getir", "z"),
        (
            Key::Hide,
            if entry.state == State::Hidden {
                "Göster"
            } else {
                "Gizle"
            },
            "h",
        ),
        (Key::Quit, "Uygulamadan çık", "q"),
        (Key::ForceQuit, "Zorla çık…", ""),
        (Key::Help, "Klavye kısayolları", "/"),
    ];
    let can_quit = super::app_actions::can_quit_pid(entry.window.pid);
    for (i, (key, title, shortcut)) in commands.iter().enumerate() {
        if matches!(key, Key::Close | Key::Hide | Key::Help) {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        // SAFETY: pick: receives the actual menu item and the target remains
        // alive for the entire synchronous menu tracking session.
        let row = unsafe {
            let row = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(sel!(pick:)),
                &NSString::from_str(shortcut),
            );
            row.setTarget(Some(&target));
            row
        };
        if *key == Key::FullScreen {
            row.setKeyEquivalentModifierMask(Flags::Command | Flags::Control);
        }
        if (!can_quit && matches!(key, Key::Quit | Key::ForceQuit))
            || (grouped || !entry.manageable())
                && matches!(
                    key,
                    Key::Close | Key::Minimize | Key::Zoom | Key::FullScreen
                )
            || minimized && matches!(key, Key::Zoom | Key::FullScreen)
        {
            row.setEnabled(false);
        }
        row.setTag(i as isize);
        menu.addItem(&row);
    }
    NSMenu::popUpContextMenu_withEvent_forView(&menu, event, view);
    commands
        .get(target.ivars().get() as usize)
        .map_or(Key::Ignore, |row| row.0.clone())
}
