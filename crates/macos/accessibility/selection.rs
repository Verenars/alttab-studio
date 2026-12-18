//! Resolve CG metadata against AX candidates without querying another process.

use super::{Action, AxWindow, valid_frame};

pub(super) fn choose<'a, T>(
    entries: &'a [(AxWindow, T)],
    title: &str,
    bounds: [f64; 4],
    was_minimized: bool,
    action: Action,
) -> Option<&'a (AxWindow, T)> {
    if !valid_frame(bounds) {
        return None;
    }
    let unique = |test: &dyn Fn(&AxWindow) -> bool| {
        let mut matches = entries.iter().filter(|(w, _)| test(w));
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    };
    // Allow at most one point of fractional rounding between CG and AX.
    let same_frame = |w: &AxWindow| {
        w.bounds
            .iter()
            .zip(bounds)
            .all(|(x, y)| (x - y).abs() <= 1.0)
    };
    let same_title = |w: &AxWindow| !title.is_empty() && w.title == title;
    let matching = |w: &AxWindow| same_frame(w) && (title.is_empty() || same_title(w));
    let exact = unique(&|w| w.minimized == was_minimized && matching(w));
    if exact.is_some() || action != Action::Raise {
        return exact;
    }
    if was_minimized {
        // Activation may have already restored this window. Require a unique
        // exact match across both states before focusing a visible copy.
        return unique(&matching).filter(|(w, _)| !w.minimized);
    }
    // Only follow a moved or renamed window if it is still visible. Never
    // unminimize another document because it shares one of those properties.
    unique(&|w| !w.minimized && same_title(w))
        .or_else(|| unique(&|w| !w.minimized && same_frame(w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: [f64; 4] = [-1536.0, -100.0, 800.0, 600.0];
    const RIGHT: [f64; 4] = [50.0, 40.0, 800.0, 600.0];
    const STRICT: [Action; 4] = [
        Action::Close,
        Action::Minimize,
        Action::ToggleFullScreen,
        Action::ToggleZoom,
    ];

    fn window(title: &str, bounds: [f64; 4]) -> (AxWindow, ()) {
        (
            AxWindow {
                title: title.into(),
                bounds,
                minimized: false,
            },
            (),
        )
    }

    #[test]
    fn rejects_identical_windows_instead_of_picking_the_first() {
        let entries = [window("Dosya", LEFT), window("Dosya", LEFT)];
        for action in STRICT.into_iter().chain([Action::Raise]) {
            assert!(choose(&entries, "Dosya", LEFT, false, action).is_none());
        }
    }

    #[test]
    fn a_visible_document_can_share_title_and_frame_with_a_minimized_copy() {
        let mut entries = [window("Dosya", LEFT), window("Dosya", LEFT)];
        entries[0].0.minimized = true;
        for action in STRICT.into_iter().chain([Action::Raise]) {
            let selected = choose(&entries, "Dosya", LEFT, false, action);
            assert!(selected.is_some_and(|(w, _)| !w.minimized));
            let minimized = choose(&entries, "Dosya", LEFT, true, action);
            assert!(minimized.is_some_and(|(w, _)| w.minimized));
        }
    }

    #[test]
    fn a_disappeared_visible_window_never_restores_a_minimized_sibling() {
        let mut entries = [window("Dosya", RIGHT)];
        entries[0].0.minimized = true;
        assert!(choose(&entries, "Dosya", LEFT, false, Action::Raise).is_none());
    }

    #[test]
    fn activation_can_restore_before_the_async_raise() {
        let entries = [window("Dosya", LEFT), window("Başka", RIGHT)];
        let restored = choose(&entries, "Dosya", LEFT, true, Action::Raise);
        assert!(restored.is_some_and(|(w, _)| !w.minimized && w.title == "Dosya"));
        // A stale minimized card may never mutate its now-visible sibling.
        for action in STRICT {
            assert!(choose(&entries, "Dosya", LEFT, true, action).is_none());
        }
        assert!(choose(&entries, "Dosya", RIGHT, true, Action::Raise).is_none());
    }

    #[test]
    fn invalid_target_is_not_matched_by_title_alone() {
        let entries = [window("A", LEFT)];
        for bounds in [[0.0; 4], [f64::NAN, 0.0, 100.0, 100.0]] {
            assert!(choose(&entries, "A", bounds, false, Action::Raise).is_none());
        }
    }

    #[test]
    fn overlapping_windows_require_a_distinguishing_title() {
        let entries = [window("1", LEFT), window("2", LEFT)];
        for action in STRICT.into_iter().chain([Action::Raise]) {
            assert!(choose(&entries, "", LEFT, false, action).is_none());
            let selected = choose(&entries, "2", LEFT, false, action);
            assert_eq!(selected.map(|(w, _)| w.title.as_str()), Some("2"));
        }
    }

    #[test]
    fn unique_frame_matches_redacted_or_repeated_titles() {
        let entries = [window("Dosya", LEFT), window("Dosya", RIGHT)];
        let mut rounded = LEFT;
        rounded[0] -= 0.5;
        for name in ["", "Dosya"] {
            for action in STRICT {
                let selected = choose(&entries, name, rounded, false, action);
                assert_eq!(selected.map(|(w, _)| w.bounds), Some(LEFT));
            }
        }
    }

    #[test]
    fn stale_geometry_or_title_is_only_allowed_for_focus() {
        let entries = [window("A", LEFT), window("B", RIGHT)];
        for (name, bounds) in [("A", RIGHT), ("C", LEFT)] {
            let selected = choose(&entries, name, bounds, false, Action::Raise);
            assert_eq!(selected.map(|(w, _)| w.title.as_str()), Some("A"));
            for action in STRICT {
                assert!(choose(&entries, name, bounds, false, action).is_none());
            }
        }
    }
}
