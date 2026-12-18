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
        minimized: id == 0,
        hidden: false,
        screen: 0,
    }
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
    history.sort(&mut items, 4, false);
    assert_eq!(items.each_ref().map(|e| e.window.id), [44, 33, 22, 11, 45]);
    history.selected(&items[1]);
    history.activated(3);
    history.sort(&mut items, 3, false);
    assert_eq!(items.each_ref().map(|e| e.window.id), [33, 44, 22, 11, 45]);
}

#[test]
fn delayed_activation_does_not_promote_a_sibling_over_previous_focus() {
    let mut history = History::default();
    history.selected(&entry(1, 11));
    history.selected(&entry(2, 22));
    history.activated(2);
    history.activated(0);
    let mut items = [entry(3, 33), entry(2, 23), entry(1, 11), entry(2, 22)];
    history.sort(&mut items, 3, false);
    assert_eq!(items.each_ref().map(|e| e.window.id), [33, 22, 11, 23]);
}

#[test]
fn minimized_batch_uses_saved_title_even_after_redaction_and_move() {
    let mut history = History::default();
    history.selected(&entry(2, 21));
    let mut redacted = entry(2, 21);
    redacted.window.title.clear();
    history.sort(std::slice::from_mut(&mut redacted), 2, false);
    history.activated(3);
    history.activated(2);
    let mut pending = [entry(2, 0), entry(2, 0)];
    pending[1].window.title = "Pencere 21".into();
    history.rank_minimized(&mut pending);
    assert_eq!(pending[0].window.title, "Pencere 21");
    assert_eq!(history.recent.len(), 3);
}

#[test]
fn restored_window_does_not_leave_a_second_minimized_record() {
    let mut history = History::default();
    let mut pending = entry(2, 21);
    pending.window.id = 0;
    pending.minimized = true;
    history.selected(&pending);
    history.selected(&entry(2, 21));
    assert_eq!(history.recent.len(), 1);
    assert_eq!(history.recent[0].id, 21);
}

#[test]
fn quick_switches_return_to_the_previous_window() {
    let mut history = History::default();
    let mut items = [entry(1, 11), entry(2, 22), entry(2, 23), entry(3, 33)];
    history.sort(&mut items, 1, false);
    history.selected(&items[1]);
    // New front application also raised a sibling above the old focus.
    items.rotate_left(1);
    history.sort(&mut items, 2, false);
    assert_eq!(items.each_ref().map(|e| e.window.id), [22, 11, 23, 33]);
    history.selected(&items[1]);
    history.sort(&mut items, 1, false);
    assert_eq!(items.each_ref().map(|e| e.window.id), [11, 22, 23, 33]);
    // Another app receives focus without going through the switcher.
    history.sort(&mut items, 3, false);
    assert_eq!(items.each_ref().map(|e| e.window.id), [33, 11, 22, 23]);
}

#[test]
fn two_windows_in_one_application_remain_distinct() {
    let mut history = History::default();
    history.selected(&entry(1, 12));
    history.selected(&entry(1, 11));
    let mut items = [entry(1, 11), entry(1, 13), entry(1, 12)];
    history.sort(&mut items, 1, false);
    assert_eq!(items[1].window.id, 12);
    items.swap(0, 1);
    history.sort(&mut items, 1, false);
    assert_eq!(items[1].window.id, 11);
}

#[test]
fn grouped_and_hidden_placeholders_follow_the_application() {
    let mut history = History::default();
    history.selected(&entry(2, 20));
    let mut items = [entry(1, 1), entry(3, 3), entry(2, 21)];
    history.sort(&mut items, 1, true);
    assert_eq!(items[1].window.pid, 2);
    items.swap(1, 2);
    items[2].window.id = 0;
    items[2].window.title.clear();
    items[2].window.bounds = [0.; 4];
    items[2].hidden = true;
    history.sort(&mut items, 1, false);
    assert!(items[1].hidden);
}

#[test]
fn minimized_windows_use_unique_titles_then_bounds() {
    let mut history = History::default();
    history.selected(&entry(2, 20));
    let mut items = [entry(1, 1), entry(2, 0), entry(2, 0)];
    items[2].window.title = "Pencere 20".into();
    history.sort(&mut items, 1, false);
    assert_eq!(items[1].window.title, "Pencere 20");
    items[1].window.title.clear();
    items[2].window.title.clear();
    items[2].window.bounds[0] = 200.5;
    history.sort(&mut items, 1, false);
    assert_eq!(items[1].window.bounds[0], 200.5);
    history.selected(&items[1]);
    let mut restored = [entry(1, 1), entry(2, 23), entry(2, 20)];
    history.sort(&mut restored, 1, false);
    assert_eq!(restored[1].window.id, 20);
}

#[test]
fn ambiguous_titles_and_frames_do_not_reorder_windows() {
    let mut history = History::default();
    history.selected(&entry(2, 0));
    let mut items = [entry(3, 3), entry(2, 0), entry(2, 0)];
    history.sort(&mut items, 9, false);
    assert_eq!(items[0].window.pid, 3);
}

#[test]
fn mru_permutation_preserves_unseen_order_across_stack_boundary() {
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
        history.sort(&mut entries, count as i32, false);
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
