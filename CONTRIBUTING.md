# Contributing to AltTab Studio

Bug reports and pull requests are welcome in English or Turkish. Use fictional app and document names in examples. For sensitive reports, see [SECURITY.md](SECURITY.md).

## Pick the smallest useful test

- For search or ordering, add a failing example in [the core](crates/core/lib.rs). Check duplicate titles, minimized windows and the order of unmatched entries.
- For panel behavior, include the display, keyboard layout, modifier state, and which window should receive focus.
- For performance work, keep first openings separate from repeat openings. Report the sample count, median, test trigger and whether previews were enabled. See the [measurement notes](docs/performance.md).

## Check a change

Install the stable Rust toolchain and the Clippy and rustfmt components. On Linux or macOS, run the portable checks from the workspace root.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -p alttab-core -p alttab-tools -- -D warnings
cargo test --locked -p alttab-core -p alttab-tools
```

On a [supported Mac](README.md#build-and-install), run the native checks as well.

```sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked --release
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --locked --no-deps
cargo app-package
codesign --verify --strict --verbose=2 "dist/AltTab Studio.app"
```

The [CI workflow](.github/workflows/ci.yml) checks the portable crates on Linux and runs the full debug and release suites on an Apple silicon Mac. The tests and packaging tool target macOS 27.0 so they can run on the hosted machine. Keep unit tests independent of live Accessibility grants and symbols introduced after the host OS.

CI builds the app separately with the workspace deployment target and a compatible SDK. It checks the executable’s minimum OS against the bundle and verifies the ad hoc signature. It does not launch or publish the app. Test live permission prompts on a supported Mac.

For a manual smoke test, quit any other copy, open the local bundle and use two disposable documents. Check forward and reverse switching, Esc, search, restoring a minimized document and the hover controls in both layouts. Test reduced permissions if your change affects discovery or focus.

## Keep changes reviewable

The workspace version lives in [Cargo.toml](Cargo.toml). The packaging tool fills both bundle version fields. Keep the lockfile in sync and update [third-party acknowledgments](THIRD_PARTY.md) when dependencies change. The core and tools forbid unsafe Rust. Explain each necessary macOS safety boundary with a `// SAFETY:` comment.

Use `cargo app-icon` to regenerate the icon if its Rust source changes. Leave local signing files, installers and raw diagnostic logs out of commits.
