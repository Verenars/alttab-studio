use super::*;
use alttab_core::History;
use alttab_macos::{
    accessibility::{AppWindows, AxWindow},
    preview::Scope,
};
use objc2_foundation::NSPoint;

fn single_window() -> Session {
    session_with_id(7)
}

fn session_with_id(id: u32) -> Session {
    let frame = crate::ui::layout::rect(0., 0., 1200., 800.);
    let state = if id == 0 {
        State::Windowless
    } else {
        State::Visible
    };
    let entry = Entry {
        window: Window {
            pid: 12,
            id,
            app: "Demo".into(),
            title: "A".into(),
            bounds: [40., 60., 480., 300.],
        },
        screen: 0,
        state,
    };
    Session {
        generation: 1,
        deck: Deck::new(vec![entry], 12, 2),
        holding: true,
        repeat: None,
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
        unsettled: None,
        shifted: None,
        thinned: false,
        choosing: false,
        previews: HashMap::new(),
        requested: Vec::new(),
        preview_enabled: false,
        resolution: Resolution::for_display(1.),
        minimized: true,
        away: true,
        group: false,
        restricted: HashSet::new(),
        counts: HashMap::new(),
        include_windowless: true,
        navigated: false,
        reverse: false,
        answered: HashSet::new(),
        leaving: HashSet::new(),
        awaited: HashSet::new(),
        screens: vec![[0., 0., 1200., 800.], [1200., 0., 1200., 800.]],
        filter: None,
        front: 12,
    }
}

fn away_entry(window: Window, screen: usize) -> Entry {
    Entry {
        window,
        screen,
        state: State::Away,
    }
}

fn minimized(x: f64) -> AxWindow {
    AxWindow {
        title: "B".into(),
        bounds: [x, 60., 480., 300.],
        minimized: true,
    }
}

fn here(windows: Vec<AxWindow>) -> AppWindows {
    AppWindows {
        here: windows,
        away: Vec::new(),
    }
}

fn elsewhere(id: u32, title: &str) -> Window {
    Window {
        pid: 12,
        id,
        app: "Demo".into(),
        title: title.into(),
        bounds: [0., 0., 1200., 800.],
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
    assert_eq!(s.pending(), Some(12));
    assert!(s.enrich(12, "Demo", here(vec![minimized(50.)]), &History::default()));
    assert!(
        s.deck
            .current()
            .is_some_and(|entry| entry.state == State::Minimized && entry.window.title == "B")
    );
    assert_eq!(s.pending(), None);
}

#[test]
fn reverse_quick_switch_uses_the_last_minimized_document_without_reusing_a_visible_id() {
    let mut s = single_window();
    s.reverse = true;
    let mut other = minimized(90.);
    other.title = "C".into();
    assert!(s.enrich(
        12,
        "Demo",
        here(vec![minimized(50.), other]),
        &History::default()
    ));
    assert!(
        s.deck
            .current()
            .is_some_and(|e| e.state == State::Minimized && e.window.title == "C")
    );
    // Among other applications, reverse order concerns only their cards.
    let mut s = session_with_id(0);
    (s.same_app, s.reverse) = (false, true);
    let mut older = minimized(90.);
    older.title = "C".into();
    s.settle(
        12,
        Some(here(vec![minimized(50.), older])),
        &History::default(),
    );
    assert_eq!(s.deck.current().map(|e| e.window.title.as_str()), Some("B"));
}

#[test]
fn delayed_metadata_never_moves_a_manual_selection() {
    let mut s = single_window();
    s.navigated = true;
    assert_eq!(s.pending(), None);
    assert!(s.enrich(12, "Demo", here(vec![minimized(50.)]), &History::default()));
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
    assert_eq!(s.pending(), None);
    assert!(!s.enrich(
        12,
        "Demo",
        here(vec![minimized(1260.)]),
        &History::default()
    ));
    assert_eq!(s.deck.matches(), vec![0]);
    assert!(s.needs_exact_focus(12));
}

#[test]
fn windowless_filter_waits_for_ax_and_preserves_minimized_windows() {
    let mut s = session_with_id(0);
    s.same_app = false;
    s.include_windowless = false;
    assert!(s.enrich(12, "Demo", here(vec![minimized(55.)]), &History::default()));
    assert_eq!(s.deck.matches(), vec![0]);
    assert_eq!(s.deck.entries()[0].state, State::Minimized);
    let mut other = session_with_id(0);
    other.include_windowless = false;
    assert!(other.enrich(12, "Demo", AppWindows::default(), &History::default()));
    other.deck.filter("demo".into());
    assert!(other.deck.matches().is_empty());
}

#[test]
fn all_minimized_switch_uses_the_front_owner_and_honors_direction() {
    for reverse in [false, true] {
        let mut s = single_window();
        s.deck = Deck::new(Vec::new(), 12, if reverse { -2 } else { 2 });
        s.reverse = reverse;
        assert_eq!(s.pending(), Some(12));
        let mut other = minimized(450.);
        other.title = "C".into();
        assert!(s.enrich(
            12,
            "Demo",
            here(vec![minimized(10.), other]),
            &History::default()
        ));
        assert_eq!(
            s.deck.current().map(|e| e.window.title.as_str()),
            Some(if reverse { "C" } else { "B" })
        );
        assert_eq!(s.pending(), None);
    }
}

#[test]
fn empty_search_or_restricted_owner_cannot_trigger_a_dock_restore() {
    let mut s = single_window();
    s.deck = Deck::new(Vec::new(), 12, 2);
    s.restricted.insert(12);
    assert_eq!(s.pending(), None);
    assert!(!s.enrich(12, "Demo", here(vec![minimized(10.)]), &History::default()));
    assert!(s.deck.matches().is_empty());
    s.restricted.clear();
    s.searching = true;
    assert_eq!(s.pending(), None);
    s.searching = false;
    s.same_app = false;
    assert_eq!(s.pending(), None);
}

#[test]
fn a_delayed_filter_cannot_redirect_a_manual_choice_to_the_next_app() {
    let mut s = session_with_id(0);
    s.same_app = false;
    s.include_windowless = false;
    let mut next = s.deck.entries()[0].clone();
    next.window.pid = 20;
    next.window.id = 3;
    next.state = State::Visible;
    s.deck = Deck::new(vec![s.deck.entries()[0].clone(), next], 0, 0);
    s.navigated = true;
    assert!(!s.enrich(12, "Demo", AppWindows::default(), &History::default()));
    assert_eq!(s.deck.current().map(|e| e.window.pid), Some(12));
    s.deck.advance(1);
    assert!(s.enrich(12, "Demo", AppWindows::default(), &History::default()));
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
        assert_eq!(s.pending(), Some(12));
        assert_eq!(
            s.enrich(12, "Demo", here(windows), &History::default()),
            !keep
        );
        assert_eq!(s.deck.matches().len(), usize::from(keep));
        assert_eq!(s.deck.entries().len(), 1);
        assert_eq!(s.deck.entries()[0].state, State::Windowless);
        assert_eq!(s.pending(), None);
    }
}

#[test]
fn only_an_explicit_empty_search_outlives_the_held_shortcut() {
    let mut s = single_window();
    assert!(!s.in_search() && !s.awaits_query());
    s.searching = true;
    assert!(s.in_search() && s.awaits_query());
    // Letters typed while the shortcut is held are committed on release.
    s.deck.filter("demo".into());
    assert!(s.in_search() && !s.awaits_query());
    s.searching = false;
    assert!(s.in_search() && !s.awaits_query());
}

#[test]
fn the_panel_goes_by_its_focus_unless_the_user_is_busy_with_it() {
    let mut s = single_window();
    assert!(s.outlasts_focus(Instant::now()));
    // Option is up, for example to type a search with both hands.
    s.holding = false;
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    assert!(!s.outlasts_focus(start));
    s.choosing = true;
    assert!(s.outlasts_focus(start));
    s.choosing = false;
    s.unsettle(start, Duration::from_secs(2));
    assert!(s.outlasts_focus(after(1)));
    assert!(!s.outlasts_focus(after(2)));
    // An application that saves its documents first needs longer to quit. What
    // happens to another window meanwhile does not end the wait.
    s.unsettle(start, Duration::from_secs(10));
    s.unsettle(after(1), Duration::from_secs(2));
    assert!(s.outlasts_focus(after(9)));
    assert!(!s.outlasts_focus(after(10)));
}

#[test]
fn cards_that_move_by_themselves_protect_their_neighbours_from_a_click() {
    let mut s = single_window();
    let own = s.deck.entries()[0].clone();
    s.deck = Deck::new(vec![own; 4], 12, 0);
    let layout = |s: &mut Session| {
        s.grid = Grid::new(s.deck.matches().len(), false, s.screen.size);
        s.grid.centered(s.screen).origin
    };
    s.deck.withdraw(|index, _| index == 1);
    let before = layout(&mut s);
    // Near the top left corner of the last of three cards.
    let area = s.grid.card(2, 3).origin;
    let point = NSPoint::new(area.x + 20., s.grid.height - area.y - 15.);
    let screen = NSPoint::new(before.x + point.x, before.y + point.y);
    assert_eq!(s.card_at(point), Some((3, NSPoint::new(20., 15.))));
    assert_eq!(s.card_at(NSPoint::new(1., 1.)), None);
    let own = s.deck.entries()[1].clone();
    s.deck.restore(1, own);
    let after = layout(&mut s);
    let point = NSPoint::new(screen.x - after.x, screen.y - after.y);
    assert_ne!(s.card_at(point), Some((3, NSPoint::new(20., 15.))));
    // The protection ends before a new decision can follow.
    let start = Instant::now();
    assert!(!s.just_shifted(start));
    s.shifted = Some(start);
    assert!(s.just_shifted(start + Duration::from_millis(250)));
    assert!(!s.just_shifted(start + Duration::from_millis(300)));
}

#[test]
fn releasing_the_shortcut_after_closing_a_window_opens_nothing() {
    let mut s = single_window();
    let mut other = s.deck.entries()[0].clone();
    other.window.id = 8;
    s.deck = Deck::new(vec![s.deck.entries()[0].clone(), other], 12, 2);
    s.navigated = true;
    s.deck.withdraw(|index, _| index == 1);
    assert!(s.deck.current().is_none());
    assert_eq!(s.pending(), None);
    // The page stays in place and a late title does not select a card.
    assert_eq!(s.range(), 0..1);
    let documents = here(vec![minimized(50.)]);
    assert!(s.enrich(12, "Demo", documents, &History::default()));
    assert!(s.deck.current().is_none());
    assert_eq!(s.deck.matches().len(), 2);
}

#[test]
fn a_window_on_another_desktop_replaces_its_placeholder() {
    let mut s = session_with_id(0);
    s.same_app = false;
    s.include_windowless = false;
    assert_eq!(s.pending(), Some(12));
    let mut history = History::default();
    history.selected(&away_entry(elsewhere(4, "Tam ekran"), 0));
    let windows = AppWindows {
        here: vec![minimized(50.)],
        away: vec![elsewhere(5, "Eski"), elsewhere(4, "Tam ekran")],
    };
    assert!(s.enrich(12, "Demo", windows, &history));
    let rows: Vec<_> = s
        .deck
        .entries()
        .iter()
        .map(|e| (e.window.id, e.state))
        .collect();
    // The window used last comes first.
    use State::{Away, Minimized};
    assert_eq!(rows, [(4, Away), (0, Minimized), (5, Away)]);
    assert_eq!(s.pending(), None);
}

#[test]
fn a_remembered_window_is_listed_once_and_receives_its_own_title() {
    let mut s = single_window();
    let open = |title| away_entry(elsewhere(4, title), 0);
    s.deck = Deck::new(vec![s.deck.entries()[0].clone(), open("")], 12, 2);
    assert_eq!(s.deck.current().map(|e| e.window.id), Some(4));
    // A document in the Dock with the same frame must not lend its name.
    let mut twin = minimized(0.);
    twin.bounds = [0., 0., 1200., 800.];
    let windows = AppWindows {
        here: vec![twin],
        away: vec![elsewhere(4, "Tam ekran")],
    };
    assert!(s.enrich(12, "Demo", windows, &History::default()));
    assert_eq!(s.deck.entries().len(), 3);
    assert_eq!(s.deck.entries()[1].window.title, "Tam ekran");
    assert_eq!(s.deck.current().map(|e| e.window.id), Some(4));
}

#[test]
fn an_early_release_waits_for_windows_on_other_desktops() {
    let mut s = single_window();
    s.minimized = false;
    assert_eq!(s.pending(), Some(12));
    s.away = false;
    assert_eq!(s.pending(), None);
    s.away = true;
    let windows = AppWindows {
        here: Vec::new(),
        away: vec![elsewhere(4, "Tam ekran")],
    };
    assert!(s.enrich(12, "Demo", windows, &History::default()));
    assert_eq!(s.deck.current().map(|e| e.window.id), Some(4));
    assert_eq!(s.pending(), None);

    // Nothing is in front on this desktop, so the first card is the target. A
    // late document must not move the selection past it.
    s.minimized = true;
    let only = away_entry(elsewhere(4, "Tam ekran"), 0);
    s.deck = Deck::new(vec![only], 12, 2);
    let windows = here(vec![minimized(50.)]);
    assert!(s.enrich(12, "Demo", windows, &History::default()));
    assert_eq!(s.deck.current().map(|e| e.window.id), Some(4));
}

#[test]
fn each_filter_removes_only_applications_it_applies_to() {
    let away = || AppWindows {
        here: Vec::new(),
        away: vec![elsewhere(4, "Tam ekran")],
    };
    let both = || AppWindows {
        here: vec![minimized(50.)],
        ..away()
    };
    let docked = || here(vec![minimized(50.)]);
    for (minimized, elsewhere, windowless, windows, keep) in [
        // Without the other desktops, a window there counts as none at all.
        (true, false, true, away(), true),
        (true, false, false, away(), false),
        (false, true, false, away(), true),
        (false, true, true, docked(), false),
        (true, false, false, docked(), true),
        (true, false, false, both(), true),
        (false, true, false, both(), true),
        (false, false, true, both(), false),
    ] {
        let mut s = session_with_id(0);
        s.same_app = false;
        s.minimized = minimized;
        s.away = elsewhere;
        s.include_windowless = windowless;
        s.settle(12, Some(windows), &History::default());
        assert_eq!(!s.deck.matches().is_empty(), keep);
    }
}

/// The panel is often closed before the applications have described their
/// windows. That must not lead to a card the filters would have removed.
#[test]
fn an_early_release_reaches_the_same_card_as_a_late_one() {
    let answer = |pid| match pid {
        20 => AppWindows {
            here: Vec::new(),
            away: vec![Window {
                pid,
                ..elsewhere(4, "Tam ekran")
            }],
        },
        21 => here(vec![minimized(50.)]),
        22 => AppWindows::default(),
        _ => unreachable!("only placeholders are asked"),
    };
    let start = |order: [i32; 3], filters: u8, group, step| {
        let mut s = session_with_id(0);
        let card = |pid, state| {
            let mut entry = s.deck.entries()[0].clone();
            entry.window.pid = pid;
            entry.window.title.clear();
            entry.state = state;
            entry
        };
        let mut cards = vec![card(12, State::Visible)];
        cards.extend(order.map(|pid| card(pid, State::Windowless)));
        s.deck = Deck::new(cards, 12, step);
        (s.same_app, s.group, s.reverse) = (false, group, step < 0);
        (s.minimized, s.away) = (filters & 1 != 0, filters & 2 != 0);
        s.include_windowless = filters & 4 != 0;
        s
    };
    let history = History::default();
    let target = |s: &Session| {
        s.deck
            .current()
            .map(|e| (e.window.pid, e.window.title.clone(), e.state))
    };
    for order in [[20, 21, 22], [21, 22, 20], [22, 20, 21], [22, 21, 20]] {
        // With all three filters off no such card is listed to begin with.
        for filters in 1..8 {
            for (group, step) in [(false, 1), (false, -1), (true, 1), (true, -1)] {
                let mut late = start(order, filters, group, step);
                for pid in order {
                    late.enrich(pid, "Demo", answer(pid), &history);
                }
                let mut early = start(order, filters, group, step);
                let mut asked = Vec::new();
                while let Some(pid) = early.pending() {
                    assert!(!asked.contains(&pid), "asked twice");
                    asked.push(pid);
                    early.settle(pid, Some(answer(pid)), &history);
                }
                assert_eq!(
                    target(&early),
                    target(&late),
                    "order {order:?} filters {filters:03b} group {group} step {step}"
                );
            }
        }
    }
}

#[test]
fn an_application_that_does_not_answer_keeps_its_card() {
    let mut s = session_with_id(0);
    (s.same_app, s.include_windowless) = (false, false);
    s.settle(12, None, &History::default());
    assert_eq!(s.deck.current().map(|e| e.window.pid), Some(12));
    assert_eq!(s.pending(), None);
}

#[test]
fn the_display_filter_covers_windows_on_other_desktops() {
    let mut s = single_window();
    s.filter = Some(1);
    let mut second = elsewhere(5, "Sağ");
    second.bounds[0] = 1200.;
    let windows = AppWindows {
        here: Vec::new(),
        away: vec![elsewhere(4, "Sol"), second],
    };
    assert!(s.enrich(12, "Demo", windows, &History::default()));
    let ids: Vec<_> = s.deck.entries().iter().map(|e| e.window.id).collect();
    assert_eq!(ids, [7, 5]);
}

#[test]
fn only_a_window_on_another_desktop_widens_the_preview_request() {
    let mut s = session_with_id(0);
    assert_eq!(s.wanted_previews(), (Vec::new(), Scope::OnScreen));
    s = single_window();
    assert_eq!(s.wanted_previews(), (vec![7], Scope::OnScreen));
    let first = s.deck.entries()[0].clone();
    let other = away_entry(elsewhere(4, "Tam ekran"), 0);
    s.deck = Deck::new(vec![first, other], 12, 0);
    s.grid = Grid::new(2, false, s.screen.size);
    assert_eq!(s.wanted_previews(), (vec![7, 4], Scope::AllDesktops));
}

#[test]
fn a_card_explains_why_its_window_is_not_visible() {
    let mut s = single_window();
    let detail = |s: &Session, state, title: &str| {
        let mut entry = s.deck.entries()[0].clone();
        entry.state = state;
        entry.window.title = title.into();
        s.detail(&entry)
    };
    use State::{Away, Hidden, Minimized, Visible, Windowless};
    for state in [Visible, Away, Minimized] {
        assert_eq!(detail(&s, state, "Bir\nİki"), "Bir İki");
    }
    // The application's name is on the card already.
    for title in ["Demo", ""] {
        assert_eq!(detail(&s, Visible, title), "Ekran 1  ·  480 × 300");
        assert_eq!(detail(&s, Away, title), "Başka masaüstünde");
        assert_eq!(detail(&s, Minimized, title), "Küçültüldü");
    }
    assert_eq!(detail(&s, Hidden, "A"), "Gizli");
    assert_eq!(detail(&s, Windowless, ""), "Arka planda");
    // Grouped cards stand for all windows of an application.
    s.counts.insert(12, 1);
    assert_eq!(detail(&s, Visible, "A"), "Ekran 1");
    assert_eq!(detail(&s, Away, "A"), "A");
    s.counts.insert(12, 3);
    for state in [Visible, Away] {
        assert_eq!(detail(&s, state, "A"), "3 pencere");
    }
}

#[test]
fn the_second_press_of_a_double_click_counts_unless_the_first_one_took_a_card_out() {
    let mut s = single_window();
    assert!(s.accepts_press(1) && s.accepts_press(2));
    // The first press went to a button on a card.
    s.thinned = true;
    assert!(!s.accepts_press(2) && !s.accepts_press(3));
    assert!(s.accepts_press(1) && s.accepts_press(2));
}

#[test]
fn a_grouped_card_returns_with_the_windows_that_are_left() {
    let mut s = single_window();
    s.group = true;
    s.counts.insert(12, 3);
    s.leaving.insert(12);
    let gone = s.deck.withdraw(|_, _| true);
    // Two of them have closed. The last one asks whether to save changes.
    let mut left = s.deck.entries()[gone[0]].clone();
    left.window.id = 9;
    s.put_back(12, vec![(gone[0], left)], Some(1));
    let card = &s.deck.entries()[s.deck.matches()[0]];
    assert_eq!((card.window.id, s.detail(card).as_str()), (9, "Ekran 1"));
    assert!(s.leaving.is_empty());
}

#[test]
fn a_document_in_the_dock_is_not_dated_by_a_visible_window_of_the_same_size() {
    const LARGE: [f64; 4] = [0., 0., 1200., 800.];
    const SMALL: [f64; 4] = [40., 60., 480., 300.];
    let window = |id, title: &str, bounds| {
        let mut entry = single_window().deck.entries()[0].clone();
        (entry.window.id, entry.window.bounds) = (id, bounds);
        entry.window.title = title.into();
        entry
    };
    let docked = |title: &str, bounds| AxWindow {
        title: title.into(),
        bounds,
        minimized: true,
    };
    let mut history = History::default();
    history.selected(&window(9, "C", SMALL)); // Then sent to the Dock.
    let front = window(7, "A", LARGE);
    history.selected(&front);
    let mut s = single_window();
    s.deck = Deck::new(vec![front], 12, 2);
    let documents = here(vec![docked("B", LARGE), docked("C", SMALL)]);
    assert!(s.enrich(12, "Demo", documents, &history));
    assert_eq!(s.deck.current().map(|e| e.window.title.as_str()), Some("C"));
}

#[test]
fn a_late_answer_does_not_bring_back_an_application_that_was_told_to_go() {
    let mut s = single_window();
    s.same_app = false;
    let own = s.deck.entries()[0].clone();
    let mut other = own.clone();
    (other.window.pid, other.window.id) = (20, 3);
    s.deck = Deck::new(vec![other, own], 20, 1);
    s.navigated = true;
    s.leaving.insert(12);
    s.deck.withdraw(|_, entry| entry.window.pid == 12);
    let documents = || here(vec![minimized(50.)]);
    assert!(!s.enrich(12, "Demo", documents(), &History::default()));
    assert_eq!(s.deck.matches(), [0]);
    // It refused to quit. From now on its answers count again.
    s.leaving.clear();
    assert!(s.enrich(12, "Demo", documents(), &History::default()));
    assert_eq!(s.deck.matches(), [0, 2]);
}

#[test]
fn an_application_that_has_quit_never_passes_on_a_highlight_the_user_chose() {
    let start = |selected, navigated| {
        let mut s = single_window();
        let own = s.deck.entries()[0].clone();
        let cards = [(20, 3), (12, 7), (12, 8), (30, 4)].map(|(pid, id)| {
            let mut entry = own.clone();
            (entry.window.pid, entry.window.id) = (pid, id);
            entry
        });
        s.deck = Deck::new(cards.into(), 20, 0);
        s.deck.select(selected);
        s.navigated = navigated;
        s
    };
    for (selected, navigated, expected) in [
        (1, false, Some(4)),
        (1, true, None),
        (3, true, Some(4)),
        (0, true, Some(3)),
    ] {
        let mut s = start(selected, navigated);
        let highlighted = |s: &Session| s.deck.current().map(|e| e.window.id);
        assert!(s.drop_application(12));
        assert_eq!(s.deck.matches(), [0, 3]);
        assert_eq!(highlighted(&s), expected, "{selected} {navigated}");
        assert!(!s.drop_application(12) && !s.drop_application(99));
        assert_eq!(highlighted(&s), expected);
        // Its answer can still be on the way.
        let late = here(vec![minimized(50.)]);
        assert!(!s.enrich(12, "Demo", late, &History::default()));
        assert!(!s.is_exhausted());
    }
}
