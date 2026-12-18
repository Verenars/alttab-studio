# Performance measurements

These are local measurements on an Apple M5 Ultra running macOS 27.3 with Rust 1.100.1. The machine was also running other applications. Results vary with window count, display layout, OS scheduling and the active app.

## Core ordering

```sh
cargo bench-core
```

The [benchmark](../crates/tools/bench.rs) uses synthetic windows and performs one warm-up batch and nine measured batches. Each ordering iteration reverses the snapshot, pins the current window, applies focus history and records the selection. The values below are medians across 36 runs per version, rotating the six possible version orders.

| Windows | 1.3.3 | 1.4.0 | 1.4.1 |
| ---: | ---: | ---: | ---: |
| 12 | 90.95 ns | 93.85 ns | 79.75 ns |
| 48 | 585.55 ns | 577.85 ns | 285.60 ns |
| 192 | 3,878.55 ns | 3,922.60 ns | 1,569.00 ns |

Ordering checksums and search match counts agreed across all three versions. Repeated search in 1.4.1 took 3.9% to 7.2% longer per key than in 1.4.0 in this run. The ordering improvement does not apply to every operation. [Raw CPU samples](siralama-1.4.1.csv)

## Panel readiness

For each version, six new processes opened the panel once and reopened it four more times. The test used the macOS reopen command on locally signed bundles with previews enabled in normal mode. The first request was sent about 630 ms after process startup. The app could prepare icons during this interval.

| Version | First opening, median | Repeated, median | Repeated, p95 |
| --- | ---: | ---: | ---: |
| 1.3.3 | 28.66 ms | 8.25 ms | 11.96 ms |
| 1.4.0 | 32.13 ms | 8.22 ms | 11.18 ms |
| 1.4.1 | 18.50 ms | 5.00 ms | 8.83 ms |

The timer starts in the controller when a switch begins. It stops after the initial controls, ordering and hover state are ready. Visibility and key focus were checked immediately afterwards. Process launch, thumbnail delivery and physical key-to-display latency are outside this measurement. All 90 openings were retained, including three earlier-version sessions that ended before the scripted Esc event. The `dismissed` column records cancellation without activating a selection. The `warm` column is 0 for the first opening in each process and 1 for subsequent openings.

The icon preparation shifts work to startup. Median resident memory shortly before the first request was 50.05 MiB in 1.4.0 and 50.69 MiB in 1.4.1. These samples do not measure long-term idle usage. [Panel timings](panel-1.4.1.csv) · [Startup samples](baslangic-1.4.1.csv)

## Option+Tab after 1.4.2

The following tests used automated Option+Tab events with two disposable documents in the foreground. The timer and focus checks were the same as above. Normal mode had previews enabled. Compact mode skips previews. Each cell shows the median in milliseconds for **1.4.2 → the catalog update**.

| Test | Normal first | Normal repeat | Compact first | Compact repeat |
| --- | ---: | ---: | ---: | ---: |
| Navigate after 176 ms | 16.53 → 13.65 | 4.85 → 5.59 | 14.76 → 10.99 | 5.01 → 3.43 |
| Navigate immediately | 10.48 → 14.94 | 4.29 → 4.35 | 14.65 → 14.49 | 4.63 → 3.91 |
| Installed app, immediate navigation | 16.69 → 12.07 | 5.28 → 5.72 | 17.34 → 10.38 | 4.90 → 4.13 |

The first two tests alternated builds and used six first openings and 48 repeats per build and layout. The installed app test used two first openings and 16 repeats per group, except for 13 normal repeats after the update. That run stopped when the test app lost focus. All 501 visible openings in these three series are included. Some simulated key releases occurred before Esc. Attempts ending before the panel appeared produced no readiness time.

Median time outside the focus step fell in both layouts. Normal repeat medians still rose in all three tests. AppKit's focus time varied enough that neither layout consistently met a 3.47 ms target. Registering observers and preparing six empty cards also adds work at process startup, outside the timer.

## Repeat a local panel check

Build with `cargo app-package` on a supported Mac. Quit other copies and start the bundle from a terminal.

```sh
"dist/AltTab Studio.app/Contents/MacOS/AltTabStudio" --trace
```

Use the menu to open the panel, dismiss it with Esc and repeat. Record the first `ordered in` time separately. Check `panel_key_visible=true` and compare the `phases_us` fields across runs. For shortcut tests, record those in a separate series. A terminal launch may have different permissions from launching the installed bundle through Finder. Keep raw logs private.

The samples through 1.4.1 predate the first public source snapshot. The repository contains the current benchmark and source, without the older executables or local test driver.
