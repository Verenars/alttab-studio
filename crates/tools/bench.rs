//! Run `cargo bench-core` to time ordering and search on synthetic windows.
//! Uses the production core without accessing AppKit or WindowServer.
//! Each figure is the median of nine timed batches after one warm-up batch.

#![forbid(unsafe_code)]

use alttab_core::{Deck, Entry, History, Window};
use std::hint::black_box;
use std::time::Instant;

const BATCHES: usize = 9;

fn windows(n: usize) -> Vec<Entry> {
    let apps = [
        "Editör",
        "Tarayıcı",
        "Dosyalar",
        "Terminal",
        "Müzik",
        "Notlar",
    ];
    (0..n)
        .map(|i| Entry {
            window: Window {
                id: (i + 1) as u32,
                pid: (100 + i % apps.len()) as i32,
                app: apps[i % apps.len()].into(),
                title: if i % 3 == 0 {
                    format!("Gün ışığı • Proje {i} — Çalışma belgesi")
                } else {
                    format!("İstanbul — Toplantı notları {i}")
                },
                bounds: [i as f64 * 8., 0., 880., 560.],
            },
            screen: i % 2,
            minimized: false,
            hidden: false,
        })
        .collect()
}

fn measure(iterations: usize, mut run: impl FnMut()) -> f64 {
    let mut batch = || {
        let start = Instant::now();
        for _ in 0..iterations {
            run();
        }
        start.elapsed().as_nanos()
    };
    batch();
    let mut samples = std::array::from_fn::<_, BATCHES, _>(|_| batch());
    samples.sort_unstable();
    samples[BATCHES / 2] as f64 / iterations as f64
}

fn main() {
    const QUERIES: [&str; 10] = [
        "i",
        "is",
        "isi",
        "isig",
        "isigi",
        "isigi e",
        "isigi ed",
        "isigi edi",
        "isigi",
        "",
    ];
    println!("windows   ordering ns/pass   first key ns   repeat ns/key   matches   order");
    for n in [12, 48, 192] {
        let mut entries = windows(n);
        let mut history = History::default();
        for i in 0..n.min(48) {
            history.selected(&entries[i * 17 % n]);
        }
        let ordering = measure(96_000 / n, || {
            // Reverse the snapshot each time to avoid repeatedly sorting an
            // already ordered list. Both revisions include this small cost.
            entries.reverse();
            history.sort(black_box(&mut entries), 100, false);
            black_box(&entries);
        });
        let order = entries
            .iter()
            .fold(0u32, |sum, e| sum.rotate_left(3) ^ e.window.id);
        // Charge all initial search indexing to the first key. Prepare the
        // window lists outside the timed loop, using a fresh deck for each key.
        let first = {
            let iterations = 1_920 / n;
            let mut cold: Vec<_> = (0..iterations * (BATCHES + 1))
                .map(|_| Deck::new(windows(n), 100, 1))
                .collect();
            let mut i = 0;
            measure(iterations, || {
                cold[i].filter(black_box(QUERIES[0]).to_owned());
                black_box(cold[i].matches());
                i += 1;
            })
        };
        let mut deck = Deck::new(windows(n), 100, 1);
        let mut checksum = 0;
        let search = measure(12_000 / n, || {
            for query in QUERIES {
                deck.filter(black_box(query).to_owned());
                checksum += black_box(deck.matches()).len();
            }
        }) / QUERIES.len() as f64;
        println!("{n:7} {ordering:18.1} {first:14.1} {search:15.1} {checksum:9}   {order:08x}");
    }
}
