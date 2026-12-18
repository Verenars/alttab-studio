//! Merge one application's asynchronous accessibility results into a live deck.
use super::Session;
use alttab_core::{Entry, History, Window};
use alttab_macos::accessibility::AxWindow;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use std::collections::{HashMap, HashSet};

impl Session {
    /// Read AX only for missing titles or explicit minimized-window support.
    pub(crate) fn metadata_targets(&self) -> Vec<(i32, String)> {
        if !self.can_manage() {
            return Vec::new();
        }
        let mut apps = HashMap::new();
        let mut placeholders = HashSet::new();
        for entry in self.deck.entries() {
            if self.permits(entry.window.pid)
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
        if self.minimized && !self.same_app && self.filter.is_some() {
            let processes = NSWorkspace::sharedWorkspace().runningApplications();
            for i in 0..processes.count() {
                let app = processes.objectAtIndex(i);
                if !app.isHidden()
                    && app.activationPolicy()
                        == objc2_app_kit::NSApplicationActivationPolicy::Regular
                    && let Some(name) = app.localizedName()
                {
                    apps.entry(app.processIdentifier())
                        .or_insert_with(|| name.to_string());
                }
            }
        } else if self.minimized
            && self.same_app
            && let Some(name) =
                NSRunningApplication::runningApplicationWithProcessIdentifier(self.front)
                    .and_then(|a| a.localizedName())
        {
            apps.entry(self.front).or_insert_with(|| name.to_string());
        }
        let mut targets: Vec<_> = apps.into_iter().collect();
        // Query the highlighted app first, then the visible app placeholders.
        let selected = self.deck.current().map(|e| e.window.pid);
        targets.sort_by_key(|(pid, _)| (Some(*pid) != selected, !placeholders.contains(pid), *pid));
        targets
    }

    pub(crate) fn enrich(
        &mut self,
        pid: i32,
        app: &str,
        mut windows: Vec<AxWindow>,
        history: &History,
    ) -> bool {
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
            self.deck.exclude(index);
            return true;
        }
        self.front_windows_known |= pid == self.front;
        let advance_after_enrich = self.same_app
            && !self.navigated
            && !self.searching
            && self.deck.query().is_empty()
            && self.deck.matches().len() == 1
            && self
                .deck
                .entries()
                .first()
                .is_some_and(|e| e.window.id != 0);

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
