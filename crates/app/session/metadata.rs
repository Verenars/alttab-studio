//! Merge one application's asynchronous accessibility results into a live deck.
use super::Session;
use alttab_core::{Entry, History, Window};
use alttab_macos::{accessibility::AxWindow, catalog};
use objc2::MainThreadMarker;
use objc2_app_kit::NSRunningApplication;
use std::collections::{HashMap, HashSet, hash_map::Entry as Slot};

impl Session {
    /// Read AX only for missing titles or explicit minimized-window support.
    pub(crate) fn metadata_targets(&self, mtm: MainThreadMarker) -> Vec<(i32, String)> {
        // Grouped cards need AX only to distinguish a minimized owner from
        // a windowless one when the two filters have different values.
        if !self.ax || (self.group && self.minimized == self.include_windowless) {
            return Vec::new();
        }
        let mut apps = HashMap::new();
        let mut placeholders = HashSet::new();
        for entry in self.deck.entries() {
            if (!self.group || entry.app_only())
                && self.permits(entry.window.pid)
                && !entry.hidden
                && (entry.window.title.is_empty() || self.minimized)
            {
                if entry.app_only() {
                    placeholders.insert(entry.window.pid);
                }
                apps.entry(entry.window.pid)
                    .or_insert_with(|| entry.window.app.clone());
            }
        }
        if !self.group && self.minimized && !self.same_app && self.filter.is_some() {
            // Only owners missing from this display need an extra lookup.
            // AX bounds determine which of their minimized windows belong here.
            for app in catalog::regular_apps(mtm) {
                self.add_missing_owner(&mut apps, app.pid, || {
                    if app.application.isHidden() {
                        return None;
                    }
                    app.application.localizedName().map(|name| name.to_string())
                });
            }
        } else if self.minimized && self.same_app {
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
        mut windows: Vec<AxWindow>,
        history: &History,
    ) -> bool {
        if !self.permits(pid) {
            return false;
        }
        // Windowless is known only after a successful AX response. Keep
        // unsupported or unauthorized apps reachable through their Dock entry.
        let has_minimized = windows.iter().any(|w| w.minimized);
        if ((!self.minimized && has_minimized) || (!self.include_windowless && windows.is_empty()))
            && let Some(index) = self
                .deck
                .entries()
                .iter()
                .position(|entry| entry.window.pid == pid && entry.app_only())
        {
            // Never let a late AX result redirect a user's explicit choice
            // to the next app just before Option is released.
            if self.navigated && self.deck.matches().get(self.deck.cursor()) == Some(&index) {
                return false;
            }
            self.deck.exclude(index);
            return true;
        }
        // Grouped cards need only the filter verdict, never per-window rows.
        if self.group {
            return false;
        }
        self.front_windows_known |= pid == self.front;
        let automatic =
            self.same_app && !self.navigated && !self.searching && self.deck.query().is_empty();
        let advance_after_enrich = automatic
            && match self.deck.entries() {
                [] => self.reverse,
                [only] => only.window.id != 0,
                _ => false,
            };

        let mut minimized = Vec::new();
        if self.minimized {
            for ax in windows.extract_if(.., |w| w.minimized) {
                let screen = alttab_core::display(ax.bounds, &self.screens);
                if self.filter.is_none_or(|wanted| screen == wanted) {
                    minimized.push(minimized_entry(pid, app, ax, screen));
                }
            }
            history.rank_minimized(&mut minimized);
        }
        let changed = self.deck.enrich(
            pid,
            |window| unique_title(&windows, window.bounds),
            minimized,
        );
        if changed && advance_after_enrich && self.deck.matches().len() > 1 {
            self.deck.advance(if self.reverse { -1 } else { 1 });
        }
        changed
    }
}

/// A title is safe to attach only if a single on-screen AX window matches.
fn unique_title(windows: &[AxWindow], bounds: [f64; 4]) -> Option<&str> {
    let mut matches = windows.iter().filter(|w| {
        !w.minimized
            && w.bounds
                .iter()
                .zip(bounds)
                .all(|(a, b)| (a - b).abs() <= 1.)
    });
    let first = matches.next()?;
    (matches.next().is_none() && !first.title.is_empty()).then_some(first.title.as_str())
}

/// AX supplies no WindowServer ID for a minimized document. In particular,
/// a rapid switch must never inherit the currently visible document's ID.
pub(crate) fn minimized_entry(pid: i32, app: &str, ax: AxWindow, screen: usize) -> Entry {
    Entry {
        window: Window {
            pid,
            id: 0,
            app: app.to_owned(),
            title: ax.title,
            bounds: ax.bounds,
        },
        screen,
        minimized: true,
        hidden: false,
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
