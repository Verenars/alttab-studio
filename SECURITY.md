# Security and privacy

## Report a sensitive issue

For a problem that could expose private content or cause an action on the wrong window, use **Security → Report a vulnerability** on GitHub if that option is available. If private reporting is disabled, open a public issue asking the maintainer to arrange a private channel. Keep the details private until that channel is available.

Include the app version, macOS version, affected permission scope and a minimal example with fictional titles. Omit signing material, personal file paths, live screenshots and raw logs.

## What the app handles

- **Window access.** The switcher asks macOS for window descriptions and uses Accessibility to manage selected windows. Grant access only to apps you want to manage. Review [Apple’s guide to scoped permissions](https://support.apple.com/en-us/149699).
- **Previews.** When enabled and permitted, the app requests still images of visible cards. Images remain in memory and are discarded on dismissal. Compact mode pauses preview requests.
- **History.** A maximum of 48 focus records are kept in memory. Titles in those records are hashed. The visible panel can still display sensitive titles and images.
- **Keyboard.** The app registers specific shortcuts and processes keys while its panel is active. It stores preferences in macOS user defaults.
- **Diagnostics.** Review output before sharing it. The `--diagnose` command prints window counts, permission scope and enumeration times. The optional `--trace` flag can also expose process identifiers and action timing.

## Build provenance

The repository is distributed as source. The packager uses ad hoc signing and never selects a developer certificate. Keep personal signing materials and independently signed builds outside the repository. A successful local signature check does not establish Apple notarization.
