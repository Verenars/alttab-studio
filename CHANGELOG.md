# Changelog

## 1.5.0

**Finding windows**

- List windows on other desktops and in full screen. Selecting one takes you to its desktop, even if its app also has a window on the current one. A new filter in the menu leaves them out. [Limits](README.md#other-desktops)
- Order windows by actual use, including clicks and app changes outside the panel. Within an app, follow the system's front-to-back order instead of outdated records.
- Record menu-bar apps that own windows, and stop treating Finder's desktop as an open window.
- Stop listing save dialogs and popovers that belong to a window. While one was open, a quick switch led back to the same window.
- Start with the window used last when the list is limited to one display and the window in use is on another. Do not date a document in the Dock by a visible window of the same size.
- Ignore accents and typographic punctuation in the search. `resume` finds `Résumé`, `lodz` finds `Łódź`.

**Panel**

- Keep the panel open after closing, minimizing, hiding or quitting. The card leaves, nothing stays highlighted, and a second key press cannot reach a window you did not choose. If the document asks to be saved or the app refuses to quit, its card returns. The cards of an app that has quit leave the list.
- Keep the panel open while Option is held, even if the app in use quits or another one comes forward. Only Esc or a click elsewhere cancels the switch.
- Ignore a click in the moment after another card has moved under the pointer by itself, and the second press of a double click on a button that took a card out.
- Move along the list while Tab is held down, at the repeat rate chosen in System Settings, and stop at the end.
- Press ⌥ S, release Option and type with both hands. Return keeps the search open while there is no result.
- Give the keyboard to the app's own dialogs and hand it back afterwards. Switching works while a dialog is open.
- Show the key that ⌥ + grave accent really has in the current keyboard layout, for example `<` on Turkish Q.
- Keep loading previews while a context menu is open, and keep the panel under it.
- Stop reporting an error when an app answers late because it shows a save dialog, or when it hides without confirming.

**Reliability**

- Restore a minimized document on a quick same-app switch even when every document is in the Dock. Respect reverse order and preserve explicit selections when window information arrives late.
- Apply the filters to quick switches. An app that they leave out is passed by, even if Option is released before the app has described its windows.
- Apply the windowless and minimized filters to grouped apps. Choose the correct display at shared edges and show only shortcuts available in the current panel.
- Recheck the target before changing a visible window. Discard stale focus operations and alerts, and allow AppKit callbacks while a dialog is open.
- Coalesce preview discovery, keep useful captures when search narrows, and count outstanding screenshots across switches. Refresh verified cached icons after dismissal.
- Continue with previews if macOS leaves a request unanswered. A lost answer could end them until the next launch.
- Stop a dialog that blocks one app from delaying a switch to another.
- Observe changes to running apps, activation policies and process IDs. Reuse verified app icons while still checking windows and permissions on each switch.

**Performance and development**

- Prepare six empty cards at startup. [Shortcut measurements](docs/performance.md#optiontab-after-142) show faster compact repeats and slower normal repeats.
- Accept a slower ordering step, about 1.3 µs instead of 0.3 µs for 48 windows, in exchange for the new rules. [Measurements](docs/performance.md#ordering-in-150)
- Look up windows on other desktops with up to four requests at a time, while the panel takes the keyboard. [Opening times](docs/performance.md#windows-on-other-desktops-in-150)
- Check the ordering rules against random use of a simulated Mac with one and with three desktops.
- Use ad hoc signing exclusively in the packaging tool. Local development identities are no longer selected through the environment.

## 1.4.2

- Run the full debug and release test suites on GitHub's Apple silicon runners. Build the app separately with the macOS 27.3 SDK or newer and check that the executable and bundle agree on the minimum OS.
- Test per-app Accessibility decisions without querying the host's live permissions. Cover changes in grants and ensure invalid process IDs and the switcher itself never trigger a lookup.
- Verify the app's ad hoc signature on every macOS CI run. The installed app still requires macOS 27.3 or later.

## 1.4.1

- Look up visible windows by ID during history ordering, then verify the process and window identities. Keep the full matching rules for ambiguous or minimized documents.
- Check activation policies in up to three ordered batches on the system queue.
- Prepare up to eight icons once at startup. Skip pending work after switching begins.
- Compare the new ordering with the previous rules across 700 scenarios. [Measurements and trade-offs](docs/performance.md)

## 1.4.0

- Split the Rust workspace into core, macOS adapters, the application and tools.
- Use the production selection model in benchmarks and bring the icon and packaging tools under Cargo.
- Derive both macOS bundle version fields from the workspace version.

## 1.3.3

- Reuse empty native controls between panel openings while clearing window titles, search text and previews.
- Restore the centered icon after dismissing a card that displayed a thumbnail.
