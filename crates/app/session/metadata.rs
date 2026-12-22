//! Merge one application's asynchronous accessibility results into a live deck.
use super::Session;
use alttab_core::{Entry, History, State, Window, same_frame};
use alttab_macos::{
    accessibility::{self, AppWindows, AxWindow, Reach},
    catalog, permissions,
};
use objc2::MainThreadMarker;
use objc2_app_kit::NSRunningApplication;
use std::collections::{HashMap, HashSet, hash_map::Entry as Slot};

/// Ask an application for the windows missing from the visible snapshot. This
/// waits for the application. Without an answer its card has to stay as it is.
pub(crate) fn ask(pid: i32, reach: Reach, include_windowless: bool) -> Option<AppWindows> {
    if !permissions::check_action(pid) {
        return None;
    }
    let Ok(windows) = accessibility::windows(pid, reach) else {
        return None;
    };
    // Windows on a desktop that was never visited can be missing here as well.
    // Do not take their application for one without windows.
    let certain = include_windowless
        || reach == Reach::CurrentDesktop
        || !windows.is_empty()
        || catalog::elsewhere(pid).is_ok_and(|windows| windows.is_empty());
    certain.then_some(windows)
}

impl Session {
    /// Read AX only for missing titles and for windows that are not in the
    /// visible snapshot.
    pub(crate) fn metadata_targets(&self, mtm: MainThreadMarker) -> Vec<(i32, String)> {
        if !self.needs_answers() {
            return Vec::new();
        }
        let late = self.minimized || self.away;
        let mut apps = HashMap::new();
        let mut placeholders = HashSet::new();
        for entry in self.deck.entries() {
            let placeholder = entry.state == State::Windowless;
            if (!self.group || placeholder)
                && self.permits(entry.window.pid)
                && entry.state != State::Hidden
                && (entry.window.title.is_empty() || late)
            {
                if placeholder {
                    placeholders.insert(entry.window.pid);
                }
                apps.entry(entry.window.pid)
                    .or_insert_with(|| entry.window.app.clone());
            }
        }
        if !self.group && late && !self.same_app && self.filter.is_some() {
            // Only owners missing from this display need an extra lookup.
            // AX bounds determine which of their windows belong here.
            for app in catalog::regular_apps(mtm) {
                self.add_missing_owner(&mut apps, app.pid, || {
                    if app.application.isHidden() {
                        return None;
                    }
                    app.application.localizedName().map(|name| name.to_string())
                });
            }
        } else if late && self.same_app {
            self.add_missing_owner(&mut apps, self.front, || {
                NSRunningApplication::runningApplicationWithProcessIdentifier(self.front)
                    .and_then(|a| a.localizedName())
                    .map(|name| name.to_string())
            });
        }
        let mut targets: Vec<_> = apps.into_iter().collect();
        // Query the highlighted app first, then the visible app placeholders.
        let selected = self.deck.current().map(|e| e.window.pid);
        targets.sort_by_key(|(pid, _)| (Some(*pid) != selected, !placeholders.contains(pid), *pid));
        targets
    }

    /// Which windows to remember when an application is asked.
    pub(crate) fn reach(&self) -> Reach {
        if self.away {
            Reach::AllDesktops
        } else {
            Reach::CurrentDesktop
        }
    }

    /// Whether an application without a visible window belongs in the list.
    /// While windows on other desktops are left out, one that has only those
    /// counts as an application without windows, or nothing would lead back to
    /// it from a window in full screen.
    fn keeps(&self, windows: &AppWindows) -> bool {
        let away = self.away && !windows.away.is_empty();
        if windows.here.iter().any(|w| w.minimized) {
            self.minimized || away
        } else {
            self.include_windowless || away || !windows.here.is_empty()
        }
    }

    /// Carry on with the answer of a [`Self::pending`] application after an
    /// early release. The result is the card that would be highlighted if the
    /// answer had arrived in time.
    pub(crate) fn settle(&mut self, pid: i32, answer: Option<AppWindows>, history: &History) {
        self.answered.insert(pid);
        if let Some(windows) = answer {
            let app = self.deck.current().map(|entry| entry.window.app.clone());
            self.enrich(pid, &app.unwrap_or_default(), windows, history);
        }
    }

    pub(super) fn add_missing_owner(
        &self,
        targets: &mut HashMap<i32, String>,
        pid: i32,
        lookup: impl FnOnce() -> Option<String>,
    ) {
        if pid > 0
            && self.permits(pid)
            && let Slot::Vacant(slot) = targets.entry(pid)
            && let Some(name) = lookup()
        {
            slot.insert(name);
        }
    }

    pub(crate) fn enrich(
        &mut self,
        pid: i32,
        app: &str,
        windows: AppWindows,
        history: &History,
    ) -> bool {
        if !self.permits(pid) || self.leaving.contains(&pid) {
            return false;
        }
        self.answered.insert(pid);
        // Windowless is known only after a successful AX response. Keep
        // unsupported or unauthorized apps reachable through their Dock entry.
        if !self.keeps(&windows)
            && let Some(index) = self
                .deck
                .entries()
                .iter()
                .position(|entry| entry.window.pid == pid && entry.state == State::Windowless)
        {
            // Never let a late AX result redirect a user's explicit choice
            // to the next app just before Option is released.
            let chosen = self
                .deck
                .selected()
                .map(|position| self.deck.matches()[position]);
            if self.navigated && chosen == Some(index) {
                return false;
            }
            self.deck.exclude(index);
            return true;
        }
        // Grouped cards need only the filter verdict, never per-window rows.
        if self.group {
            return false;
        }
        let automatic =
            self.same_app && !self.navigated && !self.searching && self.deck.query().is_empty();
        let advance_after_enrich = automatic
            && match self.deck.entries() {
                [] => self.reverse,
                // The window in use, not one to return to.
                [only] => only.state == State::Visible,
                _ => false,
            };

        let AppWindows { mut here, away } = windows;
        let mut late = Vec::new();
        if self.minimized {
            let docked = here.extract_if(.., |w| w.minimized);
            let docked = docked.map(|ax| minimized(pid, app, ax));
            late.extend(docked.filter_map(|w| self.describe(w, State::Minimized)));
        }
        let listed = |id| self.deck.entries().iter().any(|e| e.window.id == id);
        if self.away {
            let unlisted = away.iter().filter(|window| !listed(window.id));
            late.extend(unlisted.filter_map(|w| self.describe(w.clone(), State::Away)));
        }
        history.rank_late(&mut late, listed);
        let title_for = |entry: &Entry| {
            if entry.state == State::Away {
                away.iter()
                    .find(|window| window.id == entry.window.id)
                    .map(|window| window.title.as_str())
            } else {
                unique_title(&here, entry.window.bounds)
            }
        };
        let changed = self.deck.enrich(pid, title_for, late);
        if changed && advance_after_enrich && self.deck.matches().len() > 1 {
            self.deck.advance(if self.reverse { -1 } else { 1 });
        }
        changed
    }
}

/// A title is safe to attach only if a single on-screen AX window matches.
fn unique_title(windows: &[AxWindow], bounds: [f64; 4]) -> Option<&str> {
    let mut matches = windows
        .iter()
        .filter(|w| !w.minimized && same_frame(w.bounds, bounds));
    let first = matches.next()?;
    (matches.next().is_none() && !first.title.is_empty()).then_some(first.title.as_str())
}

/// AX supplies no WindowServer ID for a minimized document. In particular,
/// a rapid switch must never inherit the currently visible document's ID.
fn minimized(pid: i32, app: &str, ax: AxWindow) -> Window {
    Window {
        pid,
        id: 0,
        app: app.to_owned(),
        title: ax.title,
        bounds: ax.bounds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minimized_or_ambiguous_match_never_supplies_a_visible_title() {
        let bounds = [20., 50., 300., 200.];
        let window = |name: &str, minimized| AxWindow {
            title: name.to_owned(),
            bounds,
            minimized,
        };
        let mut windows = vec![window("Hidden", true)];
        assert_eq!(unique_title(&windows, bounds), None);
        windows.push(window("Visible", false));
        assert_eq!(
            unique_title(&windows, [21., 50., 300., 200.]),
            Some("Visible")
        );
        assert_eq!(unique_title(&windows, [22., 50., 300., 200.]), None);
        windows.push(window("Other", false));
        assert_eq!(unique_title(&windows, bounds), None);
    }
}
