//! Compare the optimized ordering with the original linear lookup rules.
//! Each fixture uses the screen number as a unique, immutable source index.

use super::History;
use crate::{Entry, Window};

/// Resolve every stamp against the original front-pinned snapshot. Build the
/// answer by appending source indices, independently of the in-place reorder.
fn reference(history: &mut History, input: &[Entry], front: i32, grouped: bool) -> Vec<usize> {
    let mut rows = input.to_vec();
    let active = rows
        .iter()
        .position(|e| e.window.pid == front && e.window.id != 0);
    let mut taken = vec![false; rows.len()];
    let mut order = Vec::new();
    if let Some(index) = active {
        let first = rows.remove(index);
        order.push(first.screen);
        rows.insert(0, first);
        taken[0] = true;
    }
    for stamp in history.recent.iter().rev() {
        if let Some(index) = stamp.find(&rows, grouped, &history.hasher)
            && !taken[index]
        {
            order.push(rows[index].screen);
            taken[index] = true;
        }
    }
    if active.is_some() {
        history.selected(&rows[0]);
    }
    for (entry, used) in rows.iter().zip(taken) {
        if !used {
            order.push(entry.screen);
        }
    }
    order
}

fn row(index: usize, pid: i32, id: u32, title: String, x: f64) -> Entry {
    Entry {
        window: Window {
            pid,
            id,
            app: String::new(),
            title,
            bounds: [x, 0., 500., 300.],
        },
        screen: index,
        minimized: id == 0,
        hidden: false,
    }
}

fn snapshot(count: usize, mixed: bool) -> Vec<Entry> {
    (0..count)
        .map(|i| {
            // Coprime cycles create ID collisions across owners, and eventually
            // duplicate (pid, id) pairs. The other profile has unique visible IDs.
            let pid = (i % 7 + 1) as i32;
            let id = if mixed { i % 11 + 1 } else { i + 1 };
            let mut entry = row(
                i,
                pid,
                id as u32,
                format!("Belge {}", i % 4),
                (i % 9) as f64 * 10.,
            );
            if mixed {
                match i % 13 {
                    0 | 1 => {
                        entry.hidden = i.is_multiple_of(13);
                        entry.window.id = 0;
                        entry.window.title.clear();
                        entry.window.bounds = [0.; 4];
                    }
                    2..=5 => {
                        entry.minimized = true;
                        entry.window.id = 0;
                    }
                    _ => {}
                }
            }
            entry
        })
        .collect()
}

#[test]
fn ordering_matches_linear_reference_across_sizes_and_focus_changes() {
    for count in (0..=65).chain([96, 127, 128, 192]) {
        for mixed in [false, true] {
            let input = snapshot(count, mixed);
            let mut actual = History::default();
            let mut oracle = History::default();
            for history in [&mut actual, &mut oracle] {
                for e in input.iter().step_by(3) {
                    history.selected(e);
                }
            }
            // Reuse both histories so a missing or incorrect focus update on
            // one pass changes the expected order on the next.
            for (front, grouped) in [(0, false), (5, false), (3, true), (1, false), (0, true)] {
                // Exercise the all-visible fast path before introducing
                // application-only records and a process absent from the list.
                if front == 3 {
                    for history in [&mut actual, &mut oracle] {
                        history.activated(99);
                        history.activated(4);
                    }
                }
                let expected = reference(&mut oracle, &input, front, grouped);
                let mut rows = input.clone();
                actual.sort(&mut rows, front, grouped);
                assert_eq!(
                    rows.iter().map(|e| e.screen).collect::<Vec<_>>(),
                    expected,
                    "count={count} mixed={mixed} front={front} grouped={grouped}"
                );
            }
        }
    }
}

#[test]
fn minimized_title_and_frame_competition_preserves_ambiguous_order() {
    let mut rows = vec![
        row(0, 7, 0, "ortak".into(), 0.),
        row(1, 7, 0, "ortak".into(), 10.5),
        row(2, 7, 0, "tek".into(), 20.),
        row(3, 7, 0, "eş".into(), 30.),
        row(4, 7, 0, "eş".into(), 30.),
    ];
    let mut history = History::default();
    // Duplicate title resolves by frame, unique title beats a competing frame,
    // and a fully ambiguous match must not promote either candidate.
    history.selected(&row(0, 7, 41, "ortak".into(), 10.));
    history.selected(&row(0, 7, 42, "tek".into(), 0.));
    history.selected(&row(0, 7, 43, "eş".into(), 30.));
    history.activated(8);
    history.activated(7);
    let expected = reference(&mut history, &rows, 0, false);
    assert_eq!(expected, [2, 1, 0, 3, 4]);
    history.rank_minimized(&mut rows);
    assert_eq!(rows.iter().map(|e| e.screen).collect::<Vec<_>>(), expected);
}

#[test]
fn collisions_and_identical_ids_in_other_processes_keep_the_first_exact_match() {
    // All windows occupy one index slot, despite having different identities.
    let mut input = snapshot(24, false);
    for (i, entry) in input.iter_mut().enumerate() {
        entry.window.id = 257 + 256 * i as u32;
    }
    input[1].window.id = input[0].window.id;
    input[8].window.id = input[1].window.id;
    let mut original = History::default();
    let mut optimized = History::default();
    for h in [&mut original, &mut optimized] {
        for entry in input.iter().skip(3).take(8) {
            h.selected(entry);
        }
        h.selected(&input[1]);
    }
    let expected = reference(&mut original, &input, 0, false);
    assert_eq!(expected[0], 1);
    optimized.sort(&mut input, 0, false);
    assert!(input.iter().map(|e| e.screen).eq(expected));
}
