use super::*;
use alttab_core::{History, Window};
use alttab_macos::accessibility::AxWindow;

fn single_window() -> Session {
    session_with_id(7)
}

fn session_with_id(id: u32) -> Session {
    let frame = crate::ui::layout::rect(0., 0., 1200., 800.);
    let entry = Entry {
        window: Window {
            pid: 12,
            id,
            app: "Demo".into(),
            title: "A".into(),
            bounds: [40., 60., 480., 300.],
        },
        screen: 0,
        hidden: false,
        minimized: false,
    };
    Session {
        generation: 1,
        deck: Deck::new(vec![entry], 12, 2),
        holding: true,
        ax: true,
        same_app: true,
        grid: Grid::new(1, false, frame.size),
        screen: frame,
        shown: true,
        initial_apps: Vec::new(),
        began: Instant::now(),
        opening: Default::default(),
        pressed: None,
        searching: false,
        can_quit: HashMap::new(),
        last_scroll: None,
        previews: HashMap::new(),
        requested: Vec::new(),
        preview_enabled: false,
        resolution: Resolution::for_display(1.),
        minimized: true,
        group: false,
        restricted: HashSet::new(),
        counts: HashMap::new(),
        include_windowless: true,
        navigated: false,
        reverse: false,
        front_windows_known: false,
        screens: vec![[0., 0., 1200., 800.], [1200., 0., 1200., 800.]],
        filter: None,
        front: 12,
    }
}

fn minimized(x: f64) -> AxWindow {
    AxWindow {
        title: "B".into(),
        bounds: [x, 60., 480., 300.],
        minimized: true,
    }
}

#[test]
fn same_app_shortcut_can_switch_to_the_only_other_minimized_document() {
    let mut s = single_window();
    assert!(s.pending_minimized(&s.deck.entries()[0]));
    assert!(s.enrich(12, "Demo", vec![minimized(50.)], &History::default()));
    assert!(
        s.deck
            .current()
            .is_some_and(|entry| entry.minimized && entry.window.title == "B")
    );
    assert!(!s.pending_minimized(&s.deck.entries()[0]));
}

#[test]
fn reverse_quick_switch_uses_the_last_minimized_document_without_reusing_a_visible_id() {
    let mut s = single_window();
    s.reverse = true;
    assert!(s.reverse_minimized());
    let mut other = minimized(90.);
    other.title = "C".into();
    assert!(s.enrich(12, "Demo", vec![minimized(50.), other], &History::default()));
    assert!(
        s.deck
            .current()
            .is_some_and(|e| e.minimized && e.window.id == 0 && e.window.title == "C")
    );
    s.same_app = false;
    assert!(!s.reverse_minimized());
}

#[test]
fn delayed_metadata_never_moves_a_manual_selection() {
    let mut s = single_window();
    s.navigated = true;
    assert!(!s.pending_minimized(&s.deck.entries()[0]));
    assert!(s.enrich(12, "Demo", vec![minimized(50.)], &History::default()));
    assert!(
        s.deck
            .current()
            .is_some_and(|entry| entry.window.title == "A")
    );
}

#[test]
fn display_filter_skips_minimized_documents_on_other_screens() {
    let mut s = single_window();
    s.filter = Some(0);
    assert!(!s.pending_minimized(&s.deck.entries()[0]));
    assert!(!s.enrich(12, "Demo", vec![minimized(1260.)], &History::default()));
    assert_eq!(s.deck.matches(), vec![0]);
    assert!(s.needs_exact_focus(12));
}

#[test]
fn windowless_filter_waits_for_ax_and_preserves_minimized_windows() {
    let mut s = session_with_id(0);
    s.same_app = false;
    s.include_windowless = false;
    assert!(s.enrich(12, "Demo", vec![minimized(55.)], &History::default()));
    assert_eq!(s.deck.matches(), vec![0]);
    assert!(s.deck.entries()[0].minimized);
    let mut other = session_with_id(0);
    other.include_windowless = false;
    assert!(other.enrich(12, "Demo", Vec::new(), &History::default()));
    other.deck.filter("demo".into());
    assert!(other.deck.matches().is_empty());
}
