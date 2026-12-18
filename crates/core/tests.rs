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
    let mut foreign = entry(2, 1);
    foreign.minimized = true;
    assert!(deck.enrich(1, |_| Some("Yeni"), vec![foreign, entry(1, 0)]));
    assert_eq!(deck.entries().len(), 3);
    assert_eq!(deck.entries()[0].window.title, "İŞ Işığı");
    assert_eq!(deck.entries()[1].window.title, "Yeni");
    assert!(deck.entries()[2].window.title.is_empty());
    assert!(!deck.enrich(1, |_| Some("İkinci"), vec![]));
}

#[test]
fn excluded_placeholder_does_not_swallow_late_minimized_documents() {
    let mut pending = entry(1, 0);
    pending.window.id = 0;
    let mut deck = Deck::new(vec![pending.clone(), entry(2, 0)], 2, 0);
    deck.exclude(0);
    pending.minimized = true;
    assert!(deck.enrich(1, |_| None, vec![pending.clone(), pending]));
    assert_eq!(deck.matches(), [1, 2, 3]);
    assert!(deck.entries()[0].app_only());
    assert!(deck.entries()[2..].iter().all(|entry| entry.minimized));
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
        minimized: false,
        hidden: false,
    }
}

#[test]
fn minimized_windows_replace_only_their_own_placeholder() {
    let mut pending = entry(2, 0);
    pending.window.id = 0;
    let mut deck = Deck::new(vec![entry(1, 0), pending.clone()], 1, 1);
    let mut minimized = pending;
    minimized.minimized = true;
    assert!(deck.enrich(2, |_| None, vec![minimized.clone()]));
    assert_eq!(deck.entries().len(), 2);
    assert!(deck.entries()[1].minimized);
    assert!(deck.enrich(2, |_| None, vec![minimized]));
    assert_eq!(deck.entries().len(), 3);
    assert!(!deck.entries()[0].minimized);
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
    let mut extra = entry(1, 0);
    extra.window.id = 0;
    extra.minimized = true;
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
    let mut extra = entry(4, 0);
    extra.minimized = true;
    extra.window.id = 0;
    assert!(deck.enrich(4, |_| None, vec![extra]));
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
fn display_uses_largest_intersection() {
    let displays = [[0., 0., 2560., 1440.], [-2560., -150., 2560., 1440.]];
    assert_eq!(display([-800., -60., 1000., 700.], &displays), 1);
    assert_eq!(display([-50., 0., 800., 500.], &displays), 0);
}
