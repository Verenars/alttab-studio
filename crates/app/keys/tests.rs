use super::*;

#[test]
fn held_option_actions_use_the_layout_and_never_repeat() {
    for (text, action) in [
        ("w", Key::Close),
        ("M", Key::Minimize),
        ("f", Key::FullScreen),
        ("Q", Key::Quit),
        ("h", Key::Hide),
        ("s", Key::Search),
    ] {
        let press = |repeat| {
            let key = interpret(0, Flags::Option, text, true, false, repeat);
            active_shortcut(key, Flags::Option, true, false, repeat)
        };
        assert_eq!(press(false), action);
        assert_eq!(press(true), Key::Ignore);
    }
}

#[test]
fn action_letters_remain_text_during_search_or_outside_a_held_session() {
    let text = Key::Text("w".into());
    for (flags, holding, searching) in [
        (Flags::Option, true, true),
        (Flags::Option, false, false),
        (Flags::empty(), true, false),
        (Flags::Option | Flags::Shift, true, false),
        (Flags::Option | Flags::Command, true, false),
        (Flags::Option | Flags::Control, true, false),
        (Flags::Option | Flags::Function, true, false),
    ] {
        assert_eq!(
            active_shortcut(text.clone(), flags, holding, searching, false),
            text
        );
    }
}

#[test]
fn option_actions_preserve_dead_keys_unicode_and_command_shortcuts() {
    for text in ["", "ş", "ｗ", "w\u{301}", "ww", "b"] {
        let key = interpret(0x0d, Flags::Option, text, true, false, false);
        assert_eq!(
            active_shortcut(key.clone(), Flags::Option, true, false, false),
            key
        );
    }
    let flags = Flags::Option | Flags::Command;
    let key = interpret(0x0d, flags, "w", true, false, false);
    assert_eq!(active_shortcut(key, flags, true, true, false), Key::Close);
    let text = Key::Text("b".into());
    assert_eq!(
        active_shortcut(text.clone(), Flags::Option, true, false, true),
        text
    );
}

#[test]
fn navigation_repeats_with_or_without_option() {
    for flags in [Flags::empty(), Flags::Option] {
        for (code, expected) in [
            (0x30, Key::Glide(1)),
            (0x7b, Key::Glide(-1)),
            (0x7c, Key::Glide(1)),
            (0x7d, Key::Row(1)),
            (0x7e, Key::Row(-1)),
            (0x73, Key::First),
            (0x74, Key::Page(-1)),
            (0x77, Key::Last),
            (0x79, Key::Page(1)),
            (0x33, Key::Erase),
        ] {
            assert_eq!(interpret(code, flags, "", false, false, true), expected);
        }
        for (code, extra, step) in [
            (0x30, Flags::empty(), 1),
            (0x30, Flags::Shift, -1),
            (0x7b, Flags::empty(), -1),
            (0x7c, Flags::empty(), 1),
        ] {
            let press = |repeat| interpret(code, flags | extra, "", true, false, repeat);
            assert_eq!(press(false), Key::Next(step));
            assert_eq!(press(true), Key::Glide(step));
        }
    }
}

#[test]
fn one_shot_actions_respect_modifiers_and_never_repeat() {
    let cmd = Flags::Command;
    let none = Flags::empty();
    for (code, flags, text, expected) in [
        (0x35, none, "", Key::Cancel),
        (0x24, none, "\r", Key::Select),
        (0x4c, none, "", Key::Select),
        (0x31, none, " ", Key::Select),
        (0x7a, Flags::Function, "\u{f704}", Key::Help),
        (0x33, cmd, "\u{7f}", Key::Clear),
        (0x0d, cmd, "w", Key::Close),
        (0x2e, cmd, "m", Key::Minimize),
        (0x04, cmd, "h", Key::Hide),
        (0x0c, cmd, "q", Key::Quit),
        (0x03, cmd | Flags::Control, "f", Key::FullScreen),
        (0x06, cmd, "z", Key::Zoom),
        (0x2c, cmd, "/", Key::Help),
    ] {
        for modifiers in [flags, flags | Flags::Option] {
            assert_eq!(
                interpret(code, modifiers, text, true, false, false),
                expected
            );
            if !matches!(expected, Key::Close | Key::Quit) {
                assert_eq!(interpret(code, modifiers, "", true, false, false), expected);
            }
            assert_eq!(
                interpret(code, modifiers, text, true, false, true),
                Key::Ignore
            );
        }
    }
}

#[test]
fn ambiguous_input_cannot_trigger_close_or_quit_by_physical_position() {
    for code in [0x0c, 0x0d] {
        for text in ["", "ş", "ｗ", "q\u{301}", "\u{f705}"] {
            assert_eq!(
                interpret(code, Flags::Command, text, true, false, false),
                Key::Ignore
            );
        }
    }
}

#[test]
fn command_follows_layout_and_rejects_unrelated_shortcuts() {
    let cmd = Flags::Command | Flags::Option;
    let press = |code, extra, text| interpret(code, cmd | extra, text, true, false, false);
    assert_eq!(press(0x00, Flags::empty(), "Q"), Key::Quit);
    assert_eq!(press(0x0c, Flags::empty(), "a"), Key::Ignore);
    assert_eq!(press(0x1a, Flags::Shift, "/"), Key::Help);
    assert_eq!(press(0x0c, Flags::Shift, "Q"), Key::Ignore);
    assert_eq!(press(0x0d, Flags::Control, "w"), Key::Ignore);
    assert_eq!(press(0x03, Flags::empty(), "f"), Key::Search);
}

#[test]
fn digits_select_numbered_slots_only_before_search() {
    let flags = Flags::Option;
    for n in 1..=9 {
        let text = n.to_string();
        assert_eq!(
            interpret(0, flags, &text, true, false, false),
            Key::Digit(n)
        );
        assert_eq!(interpret(0, flags, &text, true, false, true), Key::Ignore);
        assert_eq!(
            interpret(0, flags, &text, true, true, false),
            Key::Text(text.clone())
        );
        assert_eq!(
            interpret(0, flags, &text, false, false, false),
            Key::Text(text)
        );
    }
    assert_eq!(
        interpret(0x16, flags, "", true, false, false),
        Key::Digit(6)
    );
    assert_eq!(
        interpret(0x5c, flags, "", true, false, false),
        Key::Digit(9)
    );
    assert_eq!(
        interpret(0x1d, flags, "0", true, false, false),
        Key::Text("0".into())
    );
}

#[test]
fn search_preserves_unicode_and_rejects_non_printing_events() {
    let press = |code, text| interpret(code, Flags::Option, text, false, false, false);
    assert_eq!(press(0x31, ""), Key::Text(" ".into()));
    assert_eq!(press(0, "ışığı"), Key::Text("ışığı".into()));
    assert_eq!(press(0, "e\u{301}"), Key::Text("e\u{301}".into()));
    for text in ["", "\r", "\t", "a\u{0}", "\u{f705}"] {
        assert_eq!(press(0, text), Key::Ignore);
    }
}
