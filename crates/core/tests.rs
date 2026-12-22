//! Public API behavior through a complete session.

use super::*;

#[test]
fn selection_is_relative_to_matches_and_rejects_obsolete_positions() {
    let mut deck = Deck::new(vec![entry(1, 0), entry(2, 0), entry(12, 0)], 1, 0);
    deck.filter("UYGULAMA 2".into());
    assert_eq!(deck.query(), "UYGULAMA 2");
    assert_eq!(deck.matches(), [1, 2]);
    deck.select(1);
    deck.select(2);
    deck.select(usize::MAX);
    assert_eq!(deck.cursor(), 1);
    assert_eq!(deck.current().map(|e| e.window.pid), Some(12));
    deck.filter("hiçbiri".into());
    deck.select(1);
    assert!(deck.current().is_none());
    assert_eq!(deck.cursor(), 0);
}

#[test]
fn enrichment_only_updates_missing_titles_for_one_process() {
    let mut missing = entry(1, 0);
    missing.window.title.clear();
    let mut other = entry(2, 0);
    other.window.title.clear();
    let mut deck = Deck::new(vec![entry(1, 1), missing, other], 1, 0);
    assert!(!deck.enrich(1, |_| Some(""), vec![]));
    let foreign = placed(2, State::Minimized);
    assert!(deck.enrich(1, |_| Some("Yeni"), vec![foreign, entry(1, 0)]));
    assert_eq!(deck.entries().len(), 3);
    assert_eq!(deck.entries()[0].window.title, "İŞ Işığı");
    assert_eq!(deck.entries()[1].window.title, "Yeni");
    assert!(deck.entries()[2].window.title.is_empty());
    assert!(!deck.enrich(1, |_| Some("İkinci"), vec![]));
}

#[test]
fn excluded_placeholder_does_not_swallow_late_minimized_documents() {
    let mut deck = Deck::new(vec![placed(1, State::Windowless), entry(2, 0)], 2, 0);
    deck.exclude(0);
    let document = placed(1, State::Minimized);
    assert!(deck.enrich(1, |_| None, vec![document.clone(), document]));
    assert_eq!(deck.matches(), [1, 2, 3]);
    let states: Vec<_> = deck.entries().iter().map(|e| e.state).collect();
    use State::{Minimized, Visible, Windowless};
    assert_eq!(states, [Windowless, Visible, Minimized, Minimized]);
}

fn entry(pid: i32, screen: usize) -> Entry {
    Entry {
        window: Window {
            id: pid as u32,
            pid,
            app: format!("Uygulama {pid}"),
            title: "İŞ Işığı".into(),
            bounds: [0.; 4],
        },
        screen,
        state: State::Visible,
    }
}

/// WindowServer supplies an identifier only for windows on some desktop.
fn placed(pid: i32, state: State) -> Entry {
    let mut entry = Entry {
        state,
        ..entry(pid, 0)
    };
    if !matches!(state, State::Visible | State::Away) {
        entry.window.id = 0;
    }
    entry
}

#[test]
fn minimized_windows_replace_only_their_own_placeholder() {
    let mut deck = Deck::new(vec![entry(1, 0), placed(2, State::Windowless)], 1, 1);
    let minimized = placed(2, State::Minimized);
    assert!(deck.enrich(2, |_| None, vec![minimized.clone()]));
    assert_eq!(deck.entries().len(), 2);
    assert_eq!(deck.entries()[1].state, State::Minimized);
    assert!(deck.enrich(2, |_| None, vec![minimized]));
    assert_eq!(deck.entries().len(), 3);
    assert_eq!(deck.entries()[0].state, State::Visible);
}

#[test]
fn only_a_window_on_this_desktop_counts_as_the_front_one() {
    let left_behind = placed(3, State::Away);
    let rows = [entry(7, 0), left_behind.clone(), entry(9, 0)];
    let ids = |rows: &[Entry]| rows.iter().map(|e| e.window.id).collect::<Vec<_>>();
    let mut entries = rows.to_vec();
    prepare(&mut entries, 3, false, None, true);
    assert_eq!(ids(&entries), [7, 3, 9]);
    entries.push(entry(3, 0));
    prepare(&mut entries, 3, false, None, true);
    assert_eq!(ids(&entries), [3, 7, 3, 9]);
    assert_eq!(entries[0].state, State::Visible);

    // Nothing of the active application is in view. Going back to the window
    // used last is a switch of its own.
    for (rows, direction, expected) in [
        (vec![left_behind.clone(), entry(7, 0)], 1, 3),
        (vec![left_behind.clone(), entry(7, 0)], -1, 7),
        (vec![entry(3, 0), left_behind, entry(7, 0)], 1, 3),
    ] {
        let deck = Deck::new(rows, 3, direction);
        assert_eq!(deck.current().map(|e| e.window.pid), Some(expected));
        let away = deck.current().map(|e| e.state == State::Away);
        assert_eq!(away, Some(expected == 3));
    }
}

#[test]
fn commands_need_a_window_on_this_desktop_or_in_the_dock() {
    for (state, manageable) in [
        (State::Visible, true),
        (State::Minimized, true),
        (State::Away, false),
        (State::Hidden, false),
        (State::Windowless, false),
    ] {
        assert_eq!(placed(1, state).manageable(), manageable);
    }
}

#[test]
fn quick_switch_skips_front_and_wraps() {
    let mut deck = Deck::new(vec![entry(3, 0), entry(7, 1), entry(9, 0)], 3, 1);
    assert_eq!(deck.current().map(|e| e.window.pid), Some(7));
    deck.advance(-2);
    assert_eq!(deck.cursor(), 2);
    deck.advance(1);
    assert_eq!(deck.cursor(), 0);
}

#[test]
fn repeated_steps_stop_at_both_ends() {
    let mut deck = Deck::new((1..4).map(|p| entry(p, 0)).collect(), 1, 1);
    for expected in [2, 2] {
        deck.nudge(1);
        assert_eq!(deck.cursor(), expected);
    }
    for expected in [1, 0, 0] {
        deck.nudge(-1);
        assert_eq!(deck.cursor(), expected);
    }
    deck.filter("hiçbiri".into());
    deck.nudge(1);
    assert_eq!(deck.cursor(), 0);
    // A single press still wraps.
    deck.filter(String::new());
    deck.advance(-1);
    assert_eq!(deck.cursor(), 2);
}

#[test]
fn a_withdrawn_card_leaves_nothing_highlighted_until_the_next_step() {
    let start = || {
        let mut deck = Deck::new((1..6).map(|p| entry(p, 0)).collect(), 1, 1);
        assert_eq!(deck.withdraw(|_, e| e.window.pid == 2), [1]);
        // A release or a second key press has no target.
        assert!(deck.current().is_none());
        assert_eq!(deck.selected(), None);
        assert_eq!(deck.cursor(), 1);
        assert_eq!(deck.matches(), [0, 2, 3, 4]);
        deck
    };
    let pid = |deck: &Deck| deck.current().map(|e| e.window.pid);
    for (step, expected) in [(1, 3), (2, 4), (-1, 1), (-2, 5)] {
        let mut deck = start();
        deck.advance(step);
        assert_eq!(pid(&deck), Some(expected), "{step}");
    }
    for (step, expected) in [(1, 3), (-1, 1)] {
        let mut deck = start();
        deck.nudge(step);
        assert_eq!(pid(&deck), Some(expected), "{step}");
    }
    // A long move first shows where the selection is.
    let mut deck = start();
    deck.change_page(2, 1);
    assert_eq!(pid(&deck), Some(3));
    deck.change_page(2, 1);
    assert_eq!(pid(&deck), Some(5));
    let mut deck = start();
    deck.change_row(2, 1);
    assert_eq!(pid(&deck), Some(3));
    deck = start();
    deck.filter("4".into());
    assert_eq!(pid(&deck), Some(4));
}

#[test]
fn withdrawing_at_either_end_wraps_only_for_single_presses() {
    let mut deck = Deck::new((1..4).map(|p| entry(p, 0)).collect(), 1, -1);
    assert_eq!(deck.withdraw(|_, e| e.window.pid == 3), [2]);
    assert_eq!((deck.cursor(), deck.selected()), (1, None));
    deck.nudge(1);
    assert!(deck.current().is_none());
    deck.advance(1);
    assert_eq!(deck.selected(), Some(0));
    assert_eq!(deck.withdraw(|_, e| e.window.pid == 1), [0]);
    deck.nudge(-1);
    assert!(deck.current().is_none());
    deck.advance(-1);
    assert_eq!(deck.current().map(|e| e.window.pid), Some(2));
    // Withdrawing nothing keeps the selection. The last card leaves no target.
    assert!(deck.withdraw(|_, e| e.window.pid == 1).is_empty());
    assert_eq!(deck.selected(), Some(0));
    assert_eq!(deck.withdraw(|_, _| true), [1]);
    deck.advance(1);
    deck.nudge(-1);
    deck.change_page(6, 1);
    assert!(deck.current().is_none() && deck.matches().is_empty());
}

#[test]
fn a_document_that_stays_open_returns_to_its_place() {
    let mut deck = Deck::new((1..6).map(|p| entry(p, 0)).collect(), 1, 2);
    deck.filter("uygulama".into());
    deck.select(2);
    let closed = deck.withdraw(|index, _| index == 2);
    let hidden = deck.withdraw(|_, e| e.window.pid == 5);
    assert_eq!((closed.as_slice(), hidden.as_slice()), (&[2][..], &[4][..]));
    deck.restore(2, entry(3, 0));
    assert_eq!(deck.matches(), [0, 1, 2, 3]);
    assert!(deck.current().is_none());
    // The gap follows the card after it, so the next step is unchanged.
    deck.advance(1);
    assert_eq!(deck.current().map(|e| e.window.pid), Some(4));
    deck.restore(4, entry(5, 0));
    deck.restore(4, entry(9, 0));
    deck.restore(40, entry(9, 0));
    assert_eq!(deck.current().map(|e| e.window.pid), Some(4));
    assert_eq!(deck.matches(), [0, 1, 2, 3, 4]);
    // A restored card still has to match the search.
    deck.withdraw(|index, _| index == 0);
    deck.filter("uygulama 3".into());
    deck.restore(0, entry(1, 0));
    assert_eq!(deck.matches(), [2]);
}

#[test]
fn a_returning_card_shows_and_finds_its_window_as_it_is_now() {
    let mut docked = placed(2, State::Minimized);
    docked.window.title = "Taslak".into();
    let mut deck = Deck::new(vec![entry(1, 0), docked.clone(), entry(3, 0)], 1, 0);
    // The query builds the search index before the window comes back.
    deck.filter("taslak".into());
    assert_eq!(deck.withdraw(|index, _| index == 1), [1]);
    let mut open = docked;
    (open.window.id, open.state) = (40, State::Visible);
    open.window.title = "Taslak kopyası".into();
    deck.restore(1, open);
    assert_eq!(deck.matches(), [1]);
    let shown = &deck.entries()[1];
    assert_eq!((shown.window.id, shown.state), (40, State::Visible));
    deck.filter("kopyası".into());
    assert_eq!(deck.matches(), [1]);
}

/// The panel shows the page of the cursor.
#[test]
fn the_page_stays_while_nothing_is_highlighted() {
    const PAGE: usize = 12;
    // The last card of the first page and the first one of the second.
    for index in [PAGE - 1, PAGE] {
        let mut deck = Deck::new((1..=16).map(|p| entry(p, 0)).collect(), 1, 1);
        deck.select(index);
        deck.withdraw(|i, _| i == index);
        let page = deck.cursor() / PAGE;
        assert_eq!(page, index / PAGE);
        deck.exclude(3);
        assert_eq!(deck.cursor() / PAGE, page);
        deck.restore(index, entry(index as i32 + 1, 0));
        assert_eq!((deck.selected(), deck.cursor() / PAGE), (None, page));
        // The next step still leaves the card that returned behind.
        deck.advance(1);
        let next = deck.current().map(|e| e.window.pid);
        assert_eq!(next, Some(index as i32 + 2));
    }
}

#[test]
fn late_metadata_keeps_the_gap_in_place() {
    let pending = placed(3, State::Windowless);
    let mut deck = Deck::new(vec![entry(1, 0), entry(2, 0), pending], 1, 1);
    deck.withdraw(|_, e| e.window.pid == 2);
    let document = placed(3, State::Minimized);
    assert!(deck.enrich(3, |_| None, vec![document.clone(), document]));
    assert_eq!(deck.matches(), [0, 2, 3]);
    assert!(deck.current().is_none());
    deck.exclude(0);
    deck.advance(1);
    assert!(deck.current().is_some_and(|e| e.state == State::Minimized));
    assert_eq!(deck.selected(), Some(0));
}

/// Any mixture of closing, reopening, filtering and stepping keeps the cards
/// in snapshot order and never moves the highlight to another window by itself.
#[test]
fn random_edits_never_redirect_the_highlight() {
    let mut state = 0x9e37_79b9_u64;
    let mut random = |bound: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) as usize % bound
    };
    for _ in 0..400 {
        let count = 1 + random(14);
        let mut deck = Deck::new((1..=count as i32).map(|p| entry(p, 0)).collect(), 1, 1);
        let mut open = vec![true; count];
        for _ in 0..60 {
            let before = deck.current().map(|e| e.window.pid);
            let empty = deck.matches().is_empty();
            let target = random(count);
            let step = [1, -1][random(2)];
            match random(8) {
                0 | 1 => {
                    let gone = deck.withdraw(|index, _| index == target);
                    assert_eq!(gone.is_empty(), !std::mem::take(&mut open[target]));
                    assert!(gone.is_empty() || deck.current().is_none());
                }
                2 | 3 => {
                    deck.restore(target, entry(target as i32 + 1, 0));
                    open[target] = true;
                    // The only card of an emptied list may take the highlight.
                    assert!(empty || deck.current().map(|e| e.window.pid) == before);
                }
                4 => {
                    deck.exclude(target);
                    open[target] = false;
                    if before != Some(target as i32 + 1) {
                        assert_eq!(deck.current().map(|e| e.window.pid), before);
                    }
                }
                5 => deck.nudge(step),
                6 => deck.change_row(3, step),
                _ => {
                    deck.advance(step);
                    assert_eq!(deck.current().is_none(), deck.matches().is_empty());
                }
            }
            let expected: Vec<_> = (0..count).filter(|&i| open[i]).collect();
            assert_eq!(deck.matches(), expected);
            assert!(deck.cursor() < expected.len().max(1));
        }
    }
}

#[test]
fn short_rows_clamp_and_wrap_vertically() {
    let mut deck = Deck::new((1..8).map(|p| entry(p, 0)).collect(), 1, 0);
    deck.select(3);
    deck.change_row(4, 1);
    assert_eq!(deck.cursor(), 6);
    deck.change_row(4, -1);
    assert_eq!(deck.cursor(), 2);
    deck.select(0);
    deck.change_row(4, -1);
    assert_eq!(deck.cursor(), 4);
    deck.change_page(0, -1);
    assert_eq!(deck.cursor(), 4);
    deck.filter("2".into());
    deck.change_row(1, 1);
    assert_eq!(deck.cursor(), 0);
}

#[test]
fn late_ax_titles_and_minimized_windows_preserve_the_selected_card() {
    let mut missing = entry(1, 0);
    missing.window.title.clear();
    let mut deck = Deck::new(vec![missing, entry(2, 0), entry(3, 0)], 1, 0);
    deck.filter("isig".into());
    assert_eq!(deck.matches(), [1, 2]);
    deck.advance(1);
    let extra = placed(1, State::Minimized);
    let title = String::from("IŞIĞI");
    assert!(deck.enrich(1, |_| Some(&title), vec![extra]));
    assert_eq!(deck.matches(), [0, 1, 2, 3]);
    assert_eq!(deck.current().map(|e| e.window.pid), Some(3));
    deck.filter("isigi 1".into());
    assert_eq!(deck.matches(), [0, 3]);
    deck.filter("isigi".into());
    assert_eq!(deck.matches(), [0, 1, 2, 3]);
}

#[test]
fn excluded_indices_stay_out_of_search_and_incremental_updates() {
    let mut deck = Deck::new((1..4).map(|p| entry(p, 0)).collect(), 1, 1);
    deck.exclude(0);
    deck.exclude(0);
    deck.exclude(200);
    assert_eq!(deck.matches(), [1, 2]);
    assert_eq!(deck.current().map(|e| e.window.pid), Some(2));
    deck.filter("isigi".into());
    deck.exclude(2);
    assert!(!deck.enrich(3, |_| None, vec![]));
    deck.filter(String::new());
    assert!(deck.enrich(4, |_| None, vec![placed(4, State::Minimized)]));
    assert_eq!(deck.matches(), [1, 3]);
    deck.advance(1);
    deck.exclude(3);
    assert_eq!(deck.cursor(), 0);
    deck.exclude(1);
    assert!(deck.current().is_none());
    assert!(!deck.enrich(2, |_| None, vec![]));
    assert!(deck.matches().is_empty());
}

#[test]
fn search_accepts_turkish_text_in_both_unicode_forms() {
    let mut composed = entry(1, 0);
    let mut decomposed = entry(2, 0);
    composed.window.title = "İçişleri görüşü ışığı kâğıt".into();
    decomposed.window.title = "I\u{307}c\u{327}is\u{327}leri go\u{308}ru\u{308}s\u{327}u\u{308} ıs\u{327}ıg\u{306}ı ka\u{302}g\u{306}ıt".into();
    let mut deck = Deck::new(vec![composed, decomposed], 1, 0);
    for query in [
        "ICISLERI",
        "görüşü",
        "ISIGI",
        "go\u{308}ru\u{308}s\u{327}u\u{308} kagit",
        "  kâğıt  İÇİŞLERİ ",
    ] {
        deck.filter(query.into());
        assert_eq!(deck.matches(), [0, 1], "{query}");
    }
}

#[test]
fn search_ignores_accents_and_typographic_punctuation() {
    let title = "Crème brûlée • Ångström, Łódź, œuvre, Straße, Ahmet’in — Résumé";
    let decomposed = "Cre\u{300}me bru\u{302}le\u{301}e • A\u{30a}ngstro\u{308}m, Łódź, œuvre, \
        Straße, Ahmet’in\u{a0}—\u{a0}Re\u{301}sume\u{301}";
    let mut entries = [entry(1, 0), entry(2, 0), entry(3, 0)];
    entries[0].window.title = title.into();
    entries[1].window.title = decomposed.into();
    let mut deck = Deck::new(entries.to_vec(), 1, 0);
    for query in [
        "creme brulee",
        "ANGSTROM lodz",
        "Łódź",
        "oeuvre strasse",
        "ahmet'in - resume",
        "Ahmet’in —",
        "re\u{301}sume\u{301}",
    ] {
        deck.filter(query.into());
        assert_eq!(deck.matches(), [0, 1], "{query}");
    }
}

#[test]
fn search_keeps_marks_that_distinguish_letters_in_other_scripts() {
    let mut cyrillic = entry(1, 0);
    cyrillic.window.title = "МОЙ ФАЙЛ".into();
    let mut kana = entry(2, 0);
    kana.window.title = "か\u{3099}くせい".into();
    let mut deck = Deck::new(vec![cyrillic, kana], 1, 0);
    for (query, matches) in [("мой", vec![0]), ("мои", vec![]), ("か\u{3099}", vec![1])] {
        deck.filter(query.into());
        assert_eq!(deck.matches(), matches, "{query}");
    }
}

#[test]
fn partial_pages_clamp_and_wrap() {
    let mut deck = Deck::new((1..16).map(|p| entry(p, 0)).collect(), 1, 0);
    deck.select(9);
    deck.change_page(12, 1);
    assert_eq!(deck.cursor(), 14);
    deck.change_page(12, 1);
    assert_eq!(deck.cursor(), 2);
    deck.change_page(12, -1);
    assert_eq!(deck.cursor(), 14);
}

#[test]
fn reverse_and_missing_front() {
    let deck = Deck::new(vec![entry(1, 0), entry(2, 0), entry(3, 1)], 1, -1);
    assert_eq!(deck.cursor(), 2);
    let deck = Deck::new(deck.entries().to_vec(), 7, 1);
    assert_eq!(deck.cursor(), 0);
}

#[test]
fn turkish_search_is_order_and_case_insensitive() {
    let mut deck = Deck::new(vec![entry(1, 0), entry(2, 1)], 1, 1);
    deck.filter("isigi 1".into());
    assert_eq!(deck.matches(), [0]);
    deck.filter("boş".into());
    deck.advance(-1);
    assert!(deck.current().is_none());
    deck.filter(String::new());
    assert_eq!(deck.matches().len(), 2);
}

#[test]
fn monitor_filter_precedes_grouping() {
    let mut entries = vec![entry(1, 0), entry(2, 1), entry(1, 1), entry(2, 1)];
    prepare(&mut entries, 1, false, Some(1), false);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].window.pid, 1);
    assert_eq!(entries[0].screen, 1);
}

#[test]
fn same_app_keeps_each_window_when_trusted() {
    let mut entries = vec![entry(2, 0), entry(1, 1), entry(1, 0)];
    prepare(&mut entries, 1, true, None, true);
    assert_eq!(entries.len(), 2);
}

#[test]
fn only_a_centered_or_untitled_window_on_a_sibling_can_belong_to_it() {
    let window = |pid, title: &str, bounds| Window {
        title: title.into(),
        bounds,
        ..entry(pid, 0).window
    };
    let document = [270., 758., 520., 372.];
    let owner = window(1, "Rapor", document);
    let found = |front: Window| {
        // Another application lies between the two.
        let other = window(2, "", [280., 760., 300., 200.]);
        attachments(&[front, other, owner.clone()]) == [(0, 2)]
    };
    let sheet = [325., 821., 410., 246.];
    assert!(found(window(1, "", sheet)));
    assert!(found(window(1, "Kaydet", sheet)));
    assert!(!found(window(2, "Kaydet", sheet)));
    // Showing all folders makes a save dialog larger than a small document.
    assert!(found(window(1, "Kaydet", [130., 720., 800., 448.])));
    // A popover lies anywhere on its window and has no title.
    let popover = [740., 992., 246., 146.];
    assert!(found(window(1, "", popover)));
    assert!(!found(window(1, "Bul", popover)));
    assert!(!found(window(1, "", [740., 992., 800., 448.])));
    // Neither beside the window nor exactly on it.
    assert!(!found(window(1, "", [790., 758., 246., 146.])));
    assert!(!found(window(1, "", document)));
    // The document is in front of the smaller window.
    assert!(attachments(&[owner.clone(), window(1, "", popover)]).is_empty());
    // Rounding can leave one of two tiled windows a point shorter.
    let shorter = window(1, "", [270., 758., 520., 371.]);
    assert!(attachments(&[shorter, window(1, "", document)]).is_empty());
    // A save dialog asks in a dialog of its own whether to replace a file.
    let question = window(1, "", [335., 830., 390., 200.]);
    let nested = [question, window(1, "Kaydet", sheet), owner];
    assert_eq!(attachments(&nested), [(0, 1), (0, 2), (1, 2)]);
}

#[test]
fn display_uses_largest_intersection() {
    let displays = [[0., 0., 2560., 1440.], [-2560., -150., 2560., 1440.]];
    assert_eq!(display([-800., -60., 1000., 700.], &displays), 1);
    assert_eq!(display([-50., 0., 800., 500.], &displays), 0);
}

#[test]
fn search_ignores_vietnamese_pinyin_and_transliteration_marks() {
    let titles = [
        "Tiếng Việt",
        "Tie\u{302}\u{301}ng Vie\u{323}\u{302}t",
        "Nǐ hǎo Lǜ",
        "Kṛṣṇa Ẁ",
        "ƯỚC MƠ",
    ];
    let mut rows = vec![entry(1, 0); titles.len()];
    for (row, title) in rows.iter_mut().zip(titles) {
        row.window.title = title.into();
    }
    let mut deck = Deck::new(rows, 1, 0);
    for (query, matches) in [
        ("tieng viet", &[0, 1][..]),
        ("Tiếng Việt", &[0, 1]),
        ("ni hao lu", &[2]),
        ("krsna w", &[3]),
        ("uoc mo", &[4]),
    ] {
        deck.filter(query.into());
        assert_eq!(deck.matches(), matches, "{query}");
    }
}
