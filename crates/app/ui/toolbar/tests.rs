use super::*;
fn row() -> Row {
    Row {
        selection: Selection {
            index: 1,
            pid: 30,
            id: 1,
            state: State::Visible,
        },
        area: rect(210., 40., 214., 204.),
        can_quit: true,
        window: true,
        shortcuts: Shortcuts::CommandOnly,
    }
}

#[test]
fn hit_testing_skips_gaps_and_removed_buttons() {
    let row = row();
    for frame in row.frames() {
        assert!(row.hit(NSPoint::new(frame.origin.x + 10., 60.)));
        assert!(!row.hit(NSPoint::new(frame.origin.x - 1., 60.)));
    }
    assert!(!row.hit(NSPoint::new(405., 60.)));
    assert!(!row.hit(NSPoint::new(220., 85.)));
}

#[test]
fn compact_and_standard_modes_share_the_same_actions() {
    for width in [162., 214.] {
        let mut row = row();
        row.area = rect(0., 0., width, 122.);
        for (i, key) in ACTIONS.iter().enumerate() {
            assert!(row.visible(key));
            let point = NSPoint::new(19. + 24. * i as f64, 20.);
            assert!(row.hit(point));
            assert!(point.x + 11. < width);
        }
    }
}

#[test]
fn only_supported_commands_are_clickable() {
    let mut row = row();
    row.can_quit = false;
    assert!(!row.hit(NSPoint::new(229., 60.)));
    row.selection.state = State::Minimized;
    assert!(!row.visible(&Key::FullScreen));
    assert!(row.visible(&Key::Minimize));
    row.window = false;
    assert!(!ACTIONS.iter().any(|k| row.visible(k)));
}

#[test]
fn window_replacing_placeholder_is_a_different_target() {
    let mut before = row().selection;
    before.id = 0;
    let after = Selection {
        state: State::Minimized,
        ..before
    };
    assert_ne!(before, after);
}

#[test]
fn option_hints_follow_the_actual_action_keys() {
    use crate::keys::{active_shortcut, interpret};
    use objc2_app_kit::NSEventModifierFlags as Flags;

    for (key, letter, command, flags) in [
        (Key::Quit, "q", "⌘Q", Flags::Command),
        (Key::Close, "w", "⌘W", Flags::Command),
        (Key::Minimize, "m", "⌘M", Flags::Command),
        (Key::FullScreen, "f", "⌃⌘F", Flags::Control | Flags::Command),
    ] {
        for holding in [false, true] {
            for searching in [false, true] {
                let hints = Shortcuts::for_session(holding, searching);
                let hint = hints.hint(&key);
                let action = active_shortcut(
                    Key::Text(letter.into()),
                    Flags::Option,
                    holding,
                    searching,
                    false,
                );
                assert_eq!(hint.contains('⌥'), action == key);
                assert_eq!(interpret(0, flags, letter, !searching, false, false), key);
                if holding && !searching {
                    assert_eq!(hint, format!("⌥{}  /  {command}", letter.to_uppercase()));
                } else {
                    assert_eq!(hint, command);
                }
            }
        }
    }
}

#[test]
fn starting_search_updates_the_same_hovered_row_without_retargeting() {
    let mut held = row();
    held.shortcuts = Shortcuts::for_session(true, false);
    let mut searching = held;
    searching.shortcuts = Shortcuts::for_session(true, true);
    assert_ne!(held, searching);
    assert_eq!(held.selection, searching.selection);
    assert_eq!(held.frames(), searching.frames());
    assert_eq!(searching.shortcuts, row().shortcuts);
}
