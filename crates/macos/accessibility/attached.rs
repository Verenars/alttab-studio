//! Sheets and popovers among the visible windows.
//!
//! WindowServer lists them like any other window. Their application does not, so
//! no request can bring one of them forward. They belong to a window behind them.

use super::{AxWindow, desktops, snapshot};
use alttab_core::{Window, attachments, same_frame};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// The shortcut waits for all answers together no longer than this. A slower
/// application keeps its cards.
const PATIENCE: Duration = Duration::from_millis(25);

/// Take sheets and popovers out of a list of visible windows. An application is
/// asked only about a window that looks like one and that it has not listed
/// before, and only if `permits` allows it.
pub fn drop_attached(visible: &mut Vec<Window>, permits: impl Fn(i32) -> bool) {
    let deadline = Instant::now() + PATIENCE;
    let parts = parts(visible, desktops::is_known, |pid| {
        let asks = Instant::now() < deadline && permits(pid);
        asks.then(|| {
            let listed = snapshot::glance(pid, deadline)?;
            let own = visible.iter().filter(|window| window.pid == pid);
            desktops::note_listed(&listed, &own.cloned().collect::<Vec<_>>());
            Ok(listed)
        })
    });
    visible.retain(|window| !parts.contains(&window.id));
}

/// The windows that are a part of another one. `known` tells which windows their
/// application has listed before. A sheet never is. `ask` gets the list of one
/// application. Without an answer all its windows count as separate.
fn parts(
    visible: &[Window],
    known: impl Fn(u32) -> bool,
    ask: impl Fn(i32) -> Option<Result<Vec<AxWindow>, String>>,
) -> Vec<u32> {
    let mut answers = HashMap::new();
    let mut parts = Vec::new();
    for (part, whole) in attachments(visible) {
        let (part, whole) = (&visible[part], &visible[whole]);
        if known(part.id) || parts.contains(&part.id) {
            continue;
        }
        let answer = answers.entry(part.pid).or_insert_with(|| ask(part.pid));
        if let Some(Ok(listed)) = answer
            && is_part(part, whole, listed)
        {
            parts.push(part.id);
        }
    }
    parts
}

/// Whether the application lists the window behind but not the one on it. For
/// WindowServer the shadow of a dialog can be a part of its frame, but not for
/// the application. Compare the centers instead.
fn is_part(part: &Window, whole: &Window, listed: &[AxWindow]) -> bool {
    let center = |[x, y, w, h]: [f64; 4]| [x + w / 2.0, y + h / 2.0, 0.0, 0.0];
    let (whole, others): (Vec<_>, Vec<_>) = listed
        .iter()
        .filter(|window| !window.minimized)
        .partition(|window| same_frame(window.bounds, whole.bounds));
    let itself = |window: &&AxWindow| same_frame(center(window.bounds), center(part.bounds));
    !whole.is_empty() && !others.iter().any(itself)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCUMENT: [f64; 4] = [270.0, 758.0, 520.0, 372.0];
    const SHEET: [f64; 4] = [325.0, 821.0, 410.0, 246.0];

    fn window(id: u32, bounds: [f64; 4]) -> Window {
        Window {
            id,
            pid: i32::MAX,
            app: "Editör".into(),
            title: String::new(),
            bounds,
        }
    }

    fn listed(bounds: &[[f64; 4]]) -> Vec<AxWindow> {
        let window = |&bounds| AxWindow {
            title: String::new(),
            bounds,
            minimized: false,
        };
        bounds.iter().map(window).collect()
    }

    #[test]
    fn a_dialog_the_application_does_not_list_belongs_to_the_window_behind_it() {
        let [sheet, document] = [window(2, SHEET), window(1, DOCUMENT)];
        let part = |bounds: &[[f64; 4]]| is_part(&sheet, &document, &listed(bounds));
        assert!(part(&[DOCUMENT]));
        assert!(part(&[DOCUMENT, [180.0, 808.0, 520.0, 372.0]]));
        // An alert of its own is listed without its shadow.
        assert!(!part(&[[400.0, 896.0, 260.0, 96.0], DOCUMENT]));
        assert!(!part(&[SHEET, DOCUMENT]));
        // The answer is about other windows than the snapshot.
        assert!(!part(&[]));
        assert!(!part(&[[180.0, 808.0, 520.0, 372.0]]));
        let mut docked = listed(&[DOCUMENT]);
        docked[0].minimized = true;
        assert!(!is_part(&sheet, &document, &docked));
    }

    #[test]
    fn a_question_on_a_save_dialog_goes_with_it() {
        let question = window(3, [335.0, 830.0, 390.0, 200.0]);
        let visible = [question, window(2, SHEET), window(1, DOCUMENT)];
        let answer = |_| Some(Ok(listed(&[DOCUMENT])));
        assert_eq!(parts(&visible, |_| false, answer), [3, 2]);
    }

    #[test]
    fn a_window_that_was_listed_before_raises_no_question() {
        let visible = [window(2, SHEET), window(1, DOCUMENT)];
        let answer = |_| Some(Ok(listed(&[DOCUMENT])));
        assert_eq!(parts(&visible, |id| id == 1, answer), [2]);
        assert!(parts(&visible, |id| id == 2, |_| panic!("asked")).is_empty());
    }

    #[test]
    fn windows_stay_without_an_answer() {
        let mut visible = vec![window(2, SHEET), window(1, DOCUMENT)];
        // The process does not exist, and the second time asking is not allowed.
        for permitted in [true, false] {
            drop_attached(&mut visible, |_| permitted);
            assert_eq!(visible.len(), 2);
        }
    }
}
