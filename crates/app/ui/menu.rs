//! The status item owns the entire settings and permissions UI.
use crate::controller;
use alttab_macos::{
    catalog, hotkeys,
    permissions::Scope,
    preferences::{self, OptionKey},
};
use objc2::{MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject, sel};
use objc2_app_kit::{
    NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSString, ns_string};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(isize)]
pub(crate) enum Command {
    Open = 1,
    Retry,
    Opaque,
    Hidden,
    Windowless,
    Compact,
    Screen,
    Group,
    SameApp,
    Previews,
    Minimized,
    OtherDesktops,
    Accessibility,
    AllApps,
    Capture,
    Login,
    Help,
    Quit,
}

impl Command {
    /// Convert AppKit tags at the UI boundary. A separator, a submenu or
    /// an invalid sender can never produce a command.
    fn from_tag(tag: isize) -> Option<Self> {
        use Command::*;
        [
            Open,
            Retry,
            Opaque,
            Hidden,
            Windowless,
            Compact,
            Screen,
            Group,
            SameApp,
            Previews,
            Minimized,
            OtherDesktops,
            Accessibility,
            AllApps,
            Capture,
            Login,
            Help,
            Quit,
        ]
        .into_iter()
        .find(|command| *command as isize == tag)
    }
}

define_class!(
    // SAFETY: NSObject subclass with no custom layout or deallocation.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ATSMenuTarget"]
    struct Target;
    // SAFETY: NSObject already implements NSObjectProtocol.
    unsafe impl NSObjectProtocol for Target {}
    // SAFETY: menuNeedsUpdate: is called on the main thread with a live NSMenu.
    unsafe impl NSMenuDelegate for Target {
        #[unsafe(method(menuNeedsUpdate:))]
        fn refresh(&self, menu: &NSMenu) {
            refresh_items(menu);
        }
    }
    impl Target {
        #[unsafe(method(choose:))]
        fn choose(&self, sender: &NSMenuItem) {
            if let Some(command) = Command::from_tag(sender.tag()) {
                dispatch2::DispatchQueue::main().exec_async(move || controller::command(command));
            }
        }
    }
);

/// The input source can change while the app is running.
fn same_app_title(mtm: MainThreadMarker) -> String {
    format!("Aynı uygulamada geçiş     ⌥ {}", hotkeys::same_app_key(mtm))
}

fn refresh_items(menu: &NSMenu) {
    let scope = Scope::current();
    let ax = scope != Scope::None;
    if let Some(row) = menu.itemWithTag(Command::Accessibility as isize) {
        row.setTitle(&NSString::from_str(scope.label()));
    }
    if let Some(row) = menu.itemWithTag(Command::AllApps as isize) {
        row.setHidden(scope == Scope::All);
    }
    if let Some(row) = menu.itemWithTag(Command::SameApp as isize) {
        row.setTitle(&NSString::from_str(&same_app_title(menu.mtm())));
    }
    let same = controller::sync_shortcuts(ax);
    for (tag, value) in [
        (Command::Accessibility, ax),
        (Command::Capture, catalog::capture_allowed()),
        (Command::Login, preferences::login_enabled()),
        (Command::SameApp, same),
    ] {
        if let Some(item) = menu.itemWithTag(tag as isize) {
            item.setState(isize::from(value));
        }
    }
    if let Some(item) = menu.itemWithTag(Command::Previews as isize) {
        let compact = OptionKey::Compact.enabled();
        item.setEnabled(!compact);
        item.setState(isize::from(!compact && OptionKey::Previews.enabled()));
    }
    for command in [Command::Windowless, Command::OtherDesktops] {
        if let Some(item) = menu.itemWithTag(command as isize) {
            item.setEnabled(ax);
        }
    }
    if let Some(item) = menu.itemWithTag(Command::Group as isize) {
        item.setEnabled(ax);
        item.setState(isize::from(!ax || OptionKey::GroupApps.enabled()));
    }
}

pub(crate) struct Menu {
    status: Retained<NSStatusItem>,
    target: Retained<Target>,
}

impl Menu {
    pub(crate) fn new(mtm: MainThreadMarker) -> Self {
        let status =
            NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = status.button(mtm) {
            button.setToolTip(Some(ns_string!("AltTab Studio  ·  ⌥ Tab")));
            if let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                ns_string!("rectangle.on.rectangle"),
                Some(ns_string!("AltTab Studio")),
            ) {
                image.setTemplate(true);
                button.setImage(Some(&image));
            } else {
                button.setTitle(ns_string!("⌥⇥"));
            }
        }
        // SAFETY: Target inherits NSObject's default initializer and has no ivars.
        let target = unsafe { msg_send![Target::alloc(mtm), init] };
        Self { status, target }
    }

    pub(crate) fn update(&self, mtm: MainThreadMarker, same: bool, tab: bool) {
        use Command::*;
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("AltTab Studio"));
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*self.target)));
        let add = |parent: &NSMenu, name: &str, command: Command, active: bool| {
            // SAFETY: selector is implemented by Target with the NSMenuItem action
            // signature. The status item and its target have the same owner.
            let row = unsafe {
                let row = NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(name),
                    Some(sel!(choose:)),
                    ns_string!(""),
                );
                row.setTarget(Some(&self.target));
                row
            };
            row.setTag(command as isize);
            row.setState(isize::from(active));
            parent.addItem(&row);
        };
        let item = |name: &str, command, active| add(&menu, name, command, active);
        let submenu = |name: &str| {
            let row = NSMenuItem::new(mtm);
            let title = NSString::from_str(name);
            let children = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
            children.setAutoenablesItems(false);
            children.setDelegate(Some(ProtocolObject::from_ref(&*self.target)));
            row.setTitle(&title);
            row.setSubmenu(Some(&children));
            menu.addItem(&row);
            children
        };
        let line = || menu.addItem(&NSMenuItem::separatorItem(mtm));
        let section = |title: &str| {
            menu.addItem(&NSMenuItem::sectionHeaderWithTitle(
                &NSString::from_str(title),
                mtm,
            ))
        };
        item(
            if tab {
                "Geçiş panelini aç     ⌥⇥"
            } else {
                "Geçiş panelini aç"
            },
            Open,
            false,
        );
        if !tab {
            item("⌥ Tab kullanılamıyor · Yeniden dene", Retry, false);
        }
        line();
        section("Görünüm");
        item("Kompakt görünüm", Compact, OptionKey::Compact.enabled());
        item(
            "Pencere önizlemeleri",
            Previews,
            OptionKey::Previews.enabled(),
        );
        item("Saydamlığı azalt", Opaque, OptionKey::Opaque.enabled());
        let filters = submenu("Pencere filtreleri");
        for (name, command, pref) in [
            (
                "Yalnızca imlecin bulunduğu ekran",
                Screen,
                OptionKey::CurrentScreen,
            ),
            ("Uygulamaya göre grupla", Group, OptionKey::GroupApps),
            (
                "Küçültülmüş pencereleri göster",
                Minimized,
                OptionKey::IncludeMinimized,
            ),
            (
                "Diğer masaüstlerindeki pencereleri göster",
                OtherDesktops,
                OptionKey::IncludeOtherDesktops,
            ),
            (
                "Gizli uygulamaları göster",
                Hidden,
                OptionKey::IncludeHidden,
            ),
            (
                "Penceresiz uygulamaları göster",
                Windowless,
                OptionKey::IncludeWindowless,
            ),
        ] {
            add(&filters, name, command, pref.enabled());
        }
        line();
        section("Sistem");
        item(&same_app_title(mtm), SameApp, same);
        let privacy = submenu("macOS izinleri");
        let scope = Scope::current();
        add(&privacy, scope.label(), Accessibility, scope != Scope::None);
        add(
            &privacy,
            "Tüm uygulamalar için denetim izni iste…",
            AllApps,
            false,
        );
        add(
            &privacy,
            "Ekran kaydı izni…",
            Capture,
            catalog::capture_allowed(),
        );
        item(
            "Oturum açıldığında başlat",
            Login,
            preferences::login_enabled(),
        );
        line();
        item("AltTab Studio hakkında ve kısayollar", Help, false);
        item("AltTab Studio’dan çık", Quit, false);
        if let Some(row) = menu.itemWithTag(Quit as isize) {
            row.setKeyEquivalent(ns_string!("q"));
        }
        self.status.setMenu(Some(&menu));
    }
}

#[cfg(test)]
mod tests {
    use super::Command;

    #[test]
    fn only_command_tags_are_dispatched() {
        for tag in Command::Open as isize..=Command::Quit as isize {
            assert_eq!(Command::from_tag(tag).map(|c| c as isize), Some(tag));
        }
        for tag in [-1, 0, Command::Quit as isize + 1, isize::MAX] {
            assert_eq!(Command::from_tag(tag), None);
        }
    }
}
