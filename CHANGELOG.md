# Changelog

## Unreleased

- Restore a minimized document on a quick same-app switch even when every document is in the Dock. Respect reverse order and preserve explicit selections when window information arrives late.
- Apply the windowless and minimized filters to grouped apps. Choose the correct display at shared edges and show only shortcuts available in the current panel.
- Recheck the target before changing a visible window. Discard stale focus operations and alerts, and allow AppKit callbacks while a dialog is open.
- Coalesce preview discovery, keep useful captures when search narrows, and count outstanding screenshots across switches. Refresh verified cached icons after dismissal.
- Observe changes to running apps, activation policies and process IDs. Reuse verified app icons while still checking windows and permissions on each switch.
- Prepare six empty cards at startup. [Shortcut measurements](docs/performance.md#optiontab-after-142) show faster compact repeats and slower normal repeats.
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
