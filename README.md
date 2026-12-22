<p align="center">
  <img src="docs/icon.png" width="108" alt="AltTab Studio icon">
</p>

<h1 align="center">AltTab Studio</h1>

<p align="center"><strong>Switch between individual windows on macOS with Option + Tab.</strong></p>
<p align="center">Apple silicon · macOS 27.3+ · Rust 2024 · MIT</p>
<p align="center">
  <a href="README.tr.md">Türkçe kılavuz</a> ·
  <a href="#build-and-install">Build and install</a> ·
  <a href="docs/performance.md">Benchmarks</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

Hold **⌥ Option** and press **Tab** to highlight the previous window. Keep pressing Tab to cycle, then release Option to switch. Minimized windows and windows on other desktops or in full screen are in the list by default.

<p align="center">
  <img src="docs/normal.png" width="470" alt="Two demo windows in preview mode with per-window controls on the highlighted card">
</p>

The menu bar app uses AppKit and ships with a **Turkish interface**. The screenshots use two demo windows. The source release includes the Rust workspace, app icon and local packaging tools.

## Features

- **Window history** lists windows by when you last used them, including the ones you reached with a click. Switch between documents in one app or group cards by application. Save dialogs and popovers count as a part of their window.
- **Other desktops** are one step away. Select a window there or in full screen and macOS takes you to it. [What can be listed](#other-desktops)
- **Search** matches app names and window titles and ignores accents. Typing `isigi` finds `Işığı` and `resume` finds `Résumé`.
- **Window controls** appear when you hover over a card. Quit the app, close a window, minimize or restore it, or toggle full screen. Right-click for more actions. The panel stays open after closing, minimizing, hiding or quitting, so you can deal with several windows in a row. Force Quit requires confirmation and can discard unsaved work.
- **Compact mode** keeps the controls and pauses previews. Limit the list to the display under the pointer or include hidden apps and apps without open windows.

<p align="center">
  <img src="docs/compact.png" width="366" alt="Compact view with a minimized document and a restore button">
</p>

## Build and install

Use an Apple silicon Mac running macOS 27.3 or later, Xcode or Command Line Tools with the macOS 27.3 SDK or later, and [stable Rust](https://rustup.rs/) 1.100 or newer. Open a terminal in the extracted or cloned project directory.

```sh
xcrun --sdk macosx --show-sdk-version
cargo app-package
open dist
```

1. Quit any running copy of AltTab Studio. In Finder, drag **AltTab Studio.app** from `dist` to **Applications**.
2. Open the installed app. Look for the overlapping rectangles in the menu bar. The app has no Dock icon.
3. Configure access in the menu, then press **⌥ Tab**. Opening the app again in Finder also shows the panel.

The default command creates an ad hoc signed build for local use. No Apple account or signing secret is needed. The build uses `target-cpu=native`, so build on the Mac where you intend to run it. The repository contains no signed app bundle or notarized installer.

Changing the signature can cause macOS to ask for permission again. Keep only one copy running to avoid shortcut conflicts.

## Permissions and privacy

| Feature | What to enable |
| --- | --- |
| Select and manage individual windows | Use **macOS izinleri → Uygulama denetimi**. In System Settings, open **Privacy & Security → System & App Protection Override** and select the apps you want to control. |
| Window previews | Use **macOS izinleri → Ekran kaydı izni…** and enable **Pencere önizlemeleri**. If macOS requests a restart, quit and reopen the app. |
| Start at login | Enable **Oturum açıldığında başlat** only if desired. |

When access is limited, a restricted application may appear as one card. Restoring a specific minimized document requires access to that app. See [Apple’s explanation of per-app access](https://support.apple.com/en-us/149699).

The app registers specific shortcuts. When another app or desktop comes up, it reads the visible windows once to learn which one is in front. It asks an app about its windows only if it does not recognize one of them. It requests still images for the visible page when previews are enabled and releases the images when the panel closes. Focus history holds at most 48 records in memory, with hashed titles. Preferences are stored in macOS user defaults. See [security and privacy](SECURITY.md) before sharing diagnostics.

## Other desktops

Cards of windows on another desktop or in full screen carry a square with an arrow. Switch to such a window before closing, minimizing or resizing it. Quitting and hiding the app work from every card.

macOS tells other apps only about the main window of each app elsewhere. AltTab Studio adds the windows it has recognized on screen since it started. It looks for them when the panel opens and when another app or desktop comes up. Apart from the main windows, these can be missing until your next visit:

- Windows on a desktop you have not visited yet.
- Windows opened after the last look.
- Windows of one app with the same position and size. Without screen recording access their titles are unknown, and nothing else tells them apart.

The menu under **Pencere filtreleri** turns these windows off. An app that has no window on the current desktop then keeps a single card, like an app without windows.

If the desktop does not change, check **When switching to an application, switch to a Space with open windows for the application** in **System Settings → Desktop & Dock**. It is on by default, and switching has only been tested that way.

## Shortcuts

| While switching | Action |
| --- | --- |
| ⌥ Tab / ⌥ ⇧ Tab | Cycle forward / backward. Hold Tab to keep moving until the end of the list. |
| ⌥ + grave accent | Cycle within the front app. Add Shift to reverse. The menu and help show what this key types in your layout, for example `<` on Turkish Q. |
| Release ⌥, press Return or click a card | Activate the selection |
| Esc or a click outside the panel | Cancel |
| Arrow keys, Home, End, Page Up, Page Down | Navigate the list |
| ⌥ S or ⌘ F | Start searching. After ⌥ S you can release Option and type. ⌘ Delete clears the query and leaves search. |
| 1–9 | Select a card on the current page in normal mode when search is off |
| ⌘ W or ⌥ W | Close the selected window |
| ⌘ M or ⌥ M | Minimize or restore the selected window |
| ⌃ ⌘ F or ⌥ F | Toggle full screen |
| ⌘ H or ⌥ H | Hide or show the selected app |
| ⌘ Q or ⌥ Q | Request a normal app quit |
| F1 or ⌘ / | Show shortcut help |

After an action that puts a window away, no card is highlighted. Tab moves to the next one and releasing Option closes the panel without switching. If a document asks to be saved or an app refuses to quit, its card returns. The cards of an app that has quit leave the list.

Window actions apply only while the panel is open. **Use the Command shortcuts when opening the panel from Finder or the menu bar, or while searching.** Option-letter shortcuts work only when you keep Option held after starting a switch with ⌥ Tab or ⌥ + grave accent and search is off.

If another app owns ⌥ Tab, use **Geçiş panelini aç** in the menu bar. After resolving the conflict, select **⌥ Tab kullanılamıyor · Yeniden dene**.

## Development

| Package | Responsibility |
| --- | --- |
| [alttab-core](crates/core/lib.rs) | Selection, ordering and search with no third-party dependencies |
| [alttab-macos](crates/macos/lib.rs) | Window discovery, permissions, shortcuts, focus and capture |
| [alttab-studio](crates/app/main.rs) | Menu bar, AppKit views and session lifecycle |
| [alttab-tools](crates/tools/Cargo.toml) | Icon generation, local packaging and CPU benchmarks |

```sh
cargo test --locked -p alttab-core
cargo test --workspace --locked
cargo bench-core
```

The first command works without macOS. See [Contributing](CONTRIBUTING.md) for the full checks and [performance notes](docs/performance.md) for the measured workload and its limits.

## License and credits

AltTab Studio is licensed under the [MIT License](LICENSE). [AltTab for macOS](https://github.com/lwouis/alt-tab-macos) inspired the control order and letter shortcuts. See [third-party acknowledgments](THIRD_PARTY.md) for details and dependency licenses.
