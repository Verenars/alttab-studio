use super::*;
use crate::Window;

fn entry(pid: i32, id: u32) -> Entry {
    Entry {
        window: Window {
            pid,
            id,
            app: String::new(),
            title: format!("Pencere {id}"),
            bounds: [f64::from(id) * 10., 0., 500., 300.],
        },
        state: if id == 0 {
            State::Minimized
        } else {
            State::Visible
        },
        screen: 0,
    }
}

/// No card stands for a whole application.
fn each_window(_: i32) -> bool {
    false
}

fn ids(items: &[Entry]) -> Vec<u32> {
    items.iter().map(|e| e.window.id).collect()
}

#[test]
fn external_activation_uses_the_previous_app_without_losing_window_history() {
    let mut history = History::default();
    history.selected(&entry(1, 11));
    history.selected(&entry(2, 22));
    history.activated(3);
    history.activated(4);
    let mut items = [
        entry(4, 44),
        entry(4, 45),
        entry(3, 33),
        entry(2, 22),
        entry(1, 11),
    ];
    history.sort(&mut items, 4, each_window);
    assert_eq!(ids(&items), [44, 33, 22, 11, 45]);
    history.selected(&items[1]);
    history.activated(3);
    history.sort(&mut items, 3, each_window);
    assert_eq!(ids(&items), [33, 44, 22, 11, 45]);
}

#[test]
fn delayed_activation_does_not_promote_a_sibling_over_previous_focus() {
    let mut history = History::default();
    history.selected(&entry(1, 11));
    history.selected(&entry(2, 22));
    history.activated(2);
    history.focused(&entry(2, 23).window);
    history.activated(0);
    let mut items = [entry(3, 33), entry(2, 22), entry(2, 23), entry(1, 11)];
    history.sort(&mut items, 3, each_window);
    assert_eq!(ids(&items), [33, 22, 11, 23]);
}

#[test]
fn an_activation_is_named_once_and_only_while_it_is_the_latest() {
    let mut history = History::default();
    history.activated(1);
    history.focused(&entry(1, 11).window);
    assert_eq!(history.recent[0].id, 11);
    // The window is known. A second answer must not replace it.
    history.focused(&entry(1, 12).window);
    history.activated(1);
    history.focused(&entry(1, 12).window);
    history.activated(2);
    history.focused(&entry(1, 12).window);
    // Another application took over before the reply arrived.
    history.activated(3);
    history.focused(&entry(2, 22).window);
    let known: Vec<_> = history.recent.iter().map(|s| (s.pid, s.id)).collect();
    assert_eq!(known, [(1, 11), (2, 0), (3, 0)]);
}

#[test]
fn clicks_inside_an_application_are_dated_by_the_window_order() {
    let mut history = History::default();
    history.selected(&entry(2, 22));
    history.activated(1);
    history.focused(&entry(1, 12).window);
    // The user then clicked 13 and 11. Neither click was reported.
    let mut items = [entry(1, 11), entry(1, 13), entry(1, 12), entry(2, 22)];
    history.sort(&mut items, 1, each_window);
    assert_eq!(ids(&items), [11, 13, 12, 22]);

    // An outdated record of 12 cannot move it above its newer sibling.
    let mut history = History::default();
    for (pid, id) in [(3, 33), (1, 12), (2, 22)] {
        history.selected(&entry(pid, id));
    }
    let mut items = [entry(2, 22), entry(1, 11), entry(1, 12), entry(3, 33)];
    history.sort(&mut items, 2, each_window);
    assert_eq!(ids(&items), [22, 11, 12, 33]);
}

#[test]
fn a_closed_window_leaves_its_place_to_the_application() {
    let mut history = History::default();
    for (pid, id) in [(3, 33), (1, 12), (2, 22)] {
        history.selected(&entry(pid, id));
    }
    // Closing 12 gave focus to 11 before the user switched to 22.
    let mut items = [entry(2, 22), entry(1, 11), entry(3, 33), entry(1, 13)];
    history.sort(&mut items, 2, each_window);
    assert_eq!(ids(&items), [22, 11, 33, 13]);
}

#[test]
fn a_window_on_another_space_does_not_promote_a_covered_sibling() {
    // 12 is on another Space. 11 lies below a window focused before 12.
    for named in [true, false] {
        let mut history = History::default();
        history.selected(&entry(1, 11));
        history.selected(&entry(3, 33));
        history.activated(1);
        if named {
            history.focused(&entry(1, 12).window);
        }
        history.activated(2);
        let mut items = [entry(2, 22), entry(3, 33), entry(1, 11)];
        history.sort(&mut items, 2, each_window);
        assert_eq!(ids(&items), [22, 33, 11]);
    }
    // A sibling lifted together with the front window is not evidence.
    let mut history = History::default();
    for (pid, id) in [(2, 23), (1, 12), (2, 22)] {
        history.selected(&entry(pid, id));
    }
    let mut items = [entry(2, 22), entry(2, 23), entry(1, 11)];
    history.sort(&mut items, 2, each_window);
    assert_eq!(ids(&items), [22, 11, 23]);
}

#[test]
fn a_window_on_another_desktop_is_dated_only_by_its_own_records() {
    let away = |id| Entry {
        state: State::Away,
        ..entry(1, id)
    };
    // The order of windows on other desktops says nothing about their use, and
    // using one of them is no evidence for a sibling on this desktop.
    let mut history = History::default();
    history.selected(&entry(3, 33));
    history.selected(&away(12));
    history.activated(2);
    let rows = [entry(2, 22), entry(1, 11), entry(3, 33), away(13), away(12)];
    let mut items = rows.clone();
    history.sort(&mut items, 2, each_window);
    assert_eq!(ids(&items), [22, 12, 33, 11, 13]);

    // Without a window of its own here, the active application pins nothing.
    let mut items = rows[1..].to_vec();
    history.sort(&mut items, 7, each_window);
    assert_eq!(ids(&items), [12, 33, 11, 13]);
    history.selected(&away(13));
    let mut items = [away(12), entry(3, 33), away(13)];
    history.sort(&mut items, 1, each_window);
    assert_eq!(ids(&items), [13, 12, 33]);
    // A late batch follows the same records.
    let mut late = [away(14), away(12), away(13)];
    history.rank_late(&mut late, |_| false);
    assert_eq!(ids(&late), [13, 12, 14]);
}

#[test]
fn moving_between_desktops_dates_only_the_application_in_use() {
    let mut history = History::default();
    history.selected(&entry(2, 22));
    history.selected(&entry(1, 11));
    // The same application is in front on the other desktop.
    history.arrived(&entry(1, 12).window);
    // Another one is, but its activation has not been reported yet.
    history.arrived(&entry(2, 23).window);
    let known: Vec<_> = history.recent.iter().map(|s| (s.pid, s.id)).collect();
    assert_eq!(known, [(2, 22), (1, 11), (1, 12)]);
    History::default().arrived(&entry(1, 11).window);
}

#[test]
fn minimized_batch_uses_saved_title_even_after_redaction_and_move() {
    let mut history = History::default();
    history.selected(&entry(2, 21));
    let mut redacted = entry(2, 21);
    redacted.window.title.clear();
    history.sort(std::slice::from_mut(&mut redacted), 2, each_window);
    history.activated(3);
    history.activated(2);
    let mut pending = [entry(2, 0), entry(2, 0)];
    pending[1].window.title = "Pencere 21".into();
    history.rank_late(&mut pending, |_| false);
    assert_eq!(pending[0].window.title, "Pencere 21");
    assert_eq!(history.recent.len(), 3);
}

#[test]
fn restored_window_does_not_leave_a_second_minimized_record() {
    let mut history = History::default();
    let mut pending = entry(2, 21);
    pending.window.id = 0;
    pending.state = State::Minimized;
    history.selected(&pending);
    history.selected(&entry(2, 21));
    assert_eq!(history.recent.len(), 1);
    assert_eq!(history.recent[0].id, 21);
}

#[test]
fn quick_switches_return_to_the_previous_window() {
    let mut history = History::default();
    let mut items = [entry(1, 11), entry(2, 22), entry(2, 23), entry(3, 33)];
    history.sort(&mut items, 1, each_window);
    history.selected(&items[1]);
    // New front application also raised a sibling above the old focus.
    items.rotate_left(1);
    history.sort(&mut items, 2, each_window);
    assert_eq!(ids(&items), [22, 11, 23, 33]);
    history.selected(&items[1]);
    history.sort(&mut items, 1, each_window);
    assert_eq!(ids(&items), [11, 22, 23, 33]);
    // Another app receives focus without going through the switcher.
    history.sort(&mut items, 3, each_window);
    assert_eq!(ids(&items), [33, 11, 22, 23]);
}

#[test]
fn siblings_keep_the_window_order_while_the_front_window_moves_first() {
    let mut history = History::default();
    history.selected(&entry(1, 12));
    history.selected(&entry(1, 11));
    let mut items = [entry(1, 11), entry(1, 13), entry(1, 12)];
    history.sort(&mut items, 1, each_window);
    assert_eq!(ids(&items), [11, 13, 12]);
    // Another application may draw above the active window without focus.
    let mut items = [entry(2, 21), entry(1, 12), entry(1, 11), entry(1, 14)];
    history.sort(&mut items, 1, each_window);
    assert_eq!(ids(&items), [12, 11, 21, 14]);
}

#[test]
fn grouped_and_hidden_placeholders_follow_the_application() {
    let mut history = History::default();
    history.selected(&entry(2, 20));
    let mut items = [entry(1, 1), entry(3, 3), entry(2, 21)];
    history.sort(&mut items, 1, each_window);
    assert_eq!(items[1].window.pid, 2);
    items.swap(1, 2);
    items[2].window.id = 0;
    items[2].window.title.clear();
    items[2].window.bounds = [0.; 4];
    items[2].state = State::Hidden;
    history.sort(&mut items, 1, each_window);
    assert_eq!(items[1].state, State::Hidden);
}

#[test]
fn minimized_windows_use_unique_titles_then_bounds() {
    let mut history = History::default();
    history.selected(&entry(2, 20));
    let mut items = [entry(1, 1), entry(2, 0), entry(2, 0)];
    items[2].window.title = "Pencere 20".into();
    history.sort(&mut items, 1, each_window);
    assert_eq!(items[1].window.title, "Pencere 20");
    items[1].window.title.clear();
    items[2].window.title.clear();
    items[2].window.bounds[0] = 200.5;
    history.sort(&mut items, 1, each_window);
    assert_eq!(items[1].window.bounds[0], 200.5);
    history.activated(3);
    history.selected(&items[1]);
    let mut restored = [entry(1, 1), entry(3, 33), entry(2, 20), entry(2, 23)];
    history.sort(&mut restored, 1, each_window);
    assert_eq!(ids(&restored), [1, 20, 33, 23]);
}

#[test]
fn ambiguous_titles_and_frames_do_not_reorder_windows() {
    let mut history = History::default();
    history.selected(&entry(2, 0));
    let mut items = [entry(3, 3), entry(2, 0), entry(2, 0)];
    history.sort(&mut items, 9, each_window);
    assert_eq!(items[0].window.pid, 3);
}

#[test]
fn unseen_windows_follow_in_their_original_order() {
    for count in [12, 64, 65, 192] {
        let mut history = History::default();
        let mut entries: Vec<_> = (1..=count).map(|id| entry(id as i32, id)).collect();
        let mut expected: Vec<_> = (1..=count).collect();
        for id in (2..=count).step_by(5).take(45) {
            history.selected(&entry(id as i32, id));
            expected.retain(|&n| n != id);
            expected.insert(0, id);
        }
        expected.retain(|&n| n != count);
        expected.insert(0, count);
        history.sort(&mut entries, count as i32, each_window);
        assert!(entries.iter().map(|e| e.window.id).eq(expected));
    }
}

#[test]
fn history_is_bounded_and_deduplicated() {
    let mut history = History::default();
    for id in 1..=60 {
        history.selected(&entry(1, id));
    }
    history.selected(&entry(1, 13));
    assert_eq!(history.recent.len(), LIMIT);
    assert!(history.recent.iter().all(|s| s.id > 12));
    assert_eq!(history.recent.last().map(|s| s.id), Some(13));
}

#[test]
fn a_short_visit_dates_the_only_window_on_another_desktop() {
    let mut history = History::default();
    for (pid, id) in [(1, 11), (3, 33), (2, 22)] {
        history.selected(&entry(pid, id));
    }
    // Left again before anyone could read which window was in front.
    history.activated(1);
    history.activated(2);
    let mut away = entry(1, 11);
    away.state = State::Away;
    let mut items = [entry(2, 22), entry(3, 33), away.clone()];
    history.sort(&mut items, 2, each_window);
    assert_eq!(ids(&items), [22, 11, 33]);
    // With two of them nobody knows which one it was. Keep the older record.
    let mut second = entry(1, 12);
    second.state = State::Away;
    let mut items = [entry(2, 22), entry(3, 33), second, away];
    history.sort(&mut items, 2, each_window);
    assert_eq!(ids(&items), [22, 33, 11, 12]);
}

#[test]
fn a_card_for_a_whole_application_is_dated_by_any_of_its_windows() {
    let mut history = History::default();
    for (pid, id) in [(1, 12), (3, 33), (1, 11), (2, 22)] {
        history.selected(&entry(pid, id));
    }
    // 11 is in full screen. Grouping keeps only 12 for application 1.
    let mut away = entry(1, 11);
    away.state = State::Away;
    let rows = vec![entry(2, 22), entry(3, 33), entry(1, 12), away];
    let mut items = rows.clone();
    crate::prepare(&mut items, 2, false, None, false);
    history.sort(&mut items, 2, |_| true);
    assert_eq!(ids(&items), [22, 12, 33]);
    // Only application 1 may be limited to a single card.
    let mut items = rows;
    items.pop();
    history.sort(&mut items, 2, |pid| pid == 1);
    assert_eq!(ids(&items), [22, 12, 33]);
}
