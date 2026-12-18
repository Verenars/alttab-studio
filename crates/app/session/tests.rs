use super::*;
use alttab_core::{Entry, History, Window};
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
fn missing_owners_skip_known_and_restricted_processes_before_lookup() {
    let mut session = single_window();
    session.restricted.insert(14);
    let mut targets = HashMap::from([(12, "Visible".to_owned())]);
    let mut looked_up = Vec::new();
    for pid in [12, 13, 14, -1, 13, 15] {
        session.add_missing_owner(&mut targets, pid, || {
            looked_up.push(pid);
            (pid != 15).then(|| "Minimized".to_owned())
        });
    }
    assert_eq!(looked_up, [13, 15]);
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[&12], "Visible");
    assert_eq!(targets[&13], "Minimized");
}

#[test]
fn same_app_shortcut_can_switch_to_the_only_other_minimized_document() {
    let mut s = single_window();
    assert_eq!(s.pending_minimized(), Some(12));
    assert!(s.enrich(12, "Demo", vec![minimized(50.)], &History::default()));
    assert!(
        s.deck
            .current()
            .is_some_and(|entry| entry.minimized && entry.window.title == "B")
    );
    assert_eq!(s.pending_minimized(), None);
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
    assert_eq!(s.pending_minimized(), None);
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
    assert_eq!(s.pending_minimized(), None);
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

#[test]
fn all_minimized_switch_uses_the_front_owner_and_honors_direction() {
    for reverse in [false, true] {
        let mut s = single_window();
        s.deck = Deck::new(Vec::new(), 12, if reverse { -2 } else { 2 });
        s.reverse = reverse;
        assert_eq!(s.pending_minimized(), Some(12));
        let mut other = minimized(450.);
        other.title = "C".into();
        assert!(s.enrich(12, "Demo", vec![minimized(10.), other], &History::default()));
        assert_eq!(
            s.deck.current().map(|e| e.window.title.as_str()),
            Some(if reverse { "C" } else { "B" })
        );
        assert_eq!(s.pending_minimized(), None);
    }
}

#[test]
fn empty_search_or_restricted_owner_cannot_trigger_a_dock_restore() {
    let mut s = single_window();
    s.deck = Deck::new(Vec::new(), 12, 2);
    s.restricted.insert(12);
    assert_eq!(s.pending_minimized(), None);
    assert!(!s.enrich(12, "Demo", vec![minimized(10.)], &History::default()));
    assert!(s.deck.matches().is_empty());
    s.restricted.clear();
    s.searching = true;
    assert_eq!(s.pending_minimized(), None);
    s.searching = false;
    s.same_app = false;
    assert_eq!(s.pending_minimized(), None);
}

#[test]
fn a_delayed_filter_cannot_redirect_a_manual_choice_to_the_next_app() {
    let mut s = session_with_id(0);
    s.same_app = false;
    s.include_windowless = false;
    let mut next = s.deck.entries()[0].clone();
    next.window.pid = 20;
    next.window.id = 3;
    s.deck = Deck::new(vec![s.deck.entries()[0].clone(), next], 0, 0);
    s.navigated = true;
    assert!(!s.enrich(12, "Demo", Vec::new(), &History::default()));
    assert_eq!(s.deck.current().map(|e| e.window.pid), Some(12));
    s.deck.advance(1);
    assert!(s.enrich(12, "Demo", Vec::new(), &History::default()));
    assert_eq!(s.deck.current().map(|e| e.window.pid), Some(20));
}

#[test]
fn grouped_filters_distinguish_empty_apps_from_minimized_documents() {
    for (include_empty, include_minimized, empty) in [
        (false, true, true),
        (false, true, false),
        (true, false, true),
        (true, false, false),
    ] {
        let mut s = session_with_id(0);
        s.group = true;
        s.same_app = false;
        s.minimized = include_minimized;
        s.include_windowless = include_empty;
        let windows = if empty {
            Vec::new()
        } else {
            vec![minimized(15.), minimized(460.)]
        };
        let keep = if empty {
            include_empty
        } else {
            include_minimized
        };
        assert_eq!(s.enrich(12, "Demo", windows, &History::default()), !keep);
        assert_eq!(s.deck.matches().len(), usize::from(keep));
        assert_eq!(s.deck.entries().len(), 1);
        assert!(s.deck.entries()[0].app_only());
        assert_eq!(s.pending_minimized(), None);
    }
}
