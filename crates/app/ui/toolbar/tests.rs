use super::*;
fn row() -> Row {
    Row {
        selection: Selection {
            index: 1,
            pid: 30,
            id: 1,
            minimized: false,
        },
        area: rect(210., 40., 214., 204.),
        can_quit: true,
        window: true,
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
    row.selection.minimized = true;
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
        minimized: true,
        ..before
    };
    assert_ne!(before, after);
}
