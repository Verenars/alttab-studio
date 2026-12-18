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

Hold **⌥ Option** and press **Tab** to highlight the previous window. Keep pressing Tab to cycle, then release Option to switch. Windows minimized to the Dock stay in the list by default.

<p align="center">
  <img src="docs/normal.png" width="470" alt="Two demo windows in preview mode with per-window controls on the highlighted card">
</p>

The menu bar app uses AppKit and ships with a **Turkish interface**. The screenshots use two demo windows. The source release includes the Rust workspace, app icon and local packaging tools.

## Features

- **Window history** keeps the current window first and promotes recently selected windows. Switch between documents in one app or group cards by application.
- **Search** matches app names and window titles. Typing `isigi` also finds `Işığı`.
- **Window controls** appear when you hover over a card. Quit the app, close a window, minimize or restore it, or toggle full screen. Right-click for more actions. Force Quit requires confirmation and can discard unsaved work.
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

<details>
<summary>Optional local signing and upgrades</summary>

If you have a local development identity, you can use it explicitly for repeat builds.

```sh
ALT_TAB_SIGN_IDENTITY="Apple Development" cargo app-package
codesign --verify --strict --verbose=2 "dist/AltTab Studio.app"
```

Keep the identity on your Mac. Changing the signature can cause macOS to ask for permission again. Replace the copy in Applications after quitting it. Running two copies can cause shortcut conflicts.

</details>

## Permissions and privacy

| Feature | What to enable |
| --- | --- |
| Select and manage individual windows | Use **macOS izinleri → Uygulama denetimi**. In System Settings, open **Privacy & Security → System & App Protection Override** and select the apps you want to control. |
| Window previews | Use **macOS izinleri → Ekran kaydı izni…** and enable **Pencere önizlemeleri**. If macOS requests a restart, quit and reopen the app. |
| Start at login | Enable **Oturum açıldığında başlat** only if desired. |

When access is limited, a restricted application may appear as one card. Restoring a specific minimized document requires access to that app. See [Apple’s explanation of per-app access](https://support.apple.com/en-us/149699).

The app registers specific shortcuts. It requests still images for the visible page when previews are enabled and releases the images when the panel closes. Focus history holds at most 48 records in memory, with hashed titles. Preferences are stored in macOS user defaults. See [security and privacy](SECURITY.md) before sharing diagnostics.

## Shortcuts

| While switching | Action |
| --- | --- |
| ⌥ Tab / ⌥ ⇧ Tab | Cycle forward / backward |
| ⌥ + grave accent | Cycle within the front app. Add Shift to reverse. The physical key varies by layout. |
| Release ⌥, press Return or click a card | Activate the selection |
| Esc | Cancel |
| Arrow keys, Home, End, Page Up, Page Down | Navigate the list |
| ⌥ S or ⌘ F | Start searching. ⌘ Delete clears the query and leaves search. |
| 1–9 | Select a card on the current page in normal mode when search is off |
| ⌥ W / ⌥ M / ⌥ F | Close / minimize or restore / toggle full screen |
| ⌥ H / ⌥ Q | Hide or show / request normal app quit |
| F1 or ⌘ / | Show shortcut help |

Window actions apply only while the panel is open. When search is active, letter keys enter text. If another app owns ⌥ Tab, use **Geçiş panelini aç** in the menu bar. After resolving the conflict, select **⌥ Tab kullanılamıyor · Yeniden dene**.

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
