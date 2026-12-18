# Changelog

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
