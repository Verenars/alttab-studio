//! Decide what belongs in a switch independently of panel focus and drawing.
use alttab_core::{Entry, Window};
use alttab_macos::catalog::RegularApp;
use alttab_macos::{permissions::Scope, preferences::OptionKey as Pref};
use std::collections::{HashMap, HashSet};

/// A consistent set of permission and preference decisions for one opening.
pub(super) struct Policy {
    pub(super) scope: Scope,
    pub(super) same_app: bool,
    pub(super) current_screen: bool,
    pub(super) group: bool,
    pub(super) minimized: bool,
    pub(super) windowless: bool,
    hidden: bool,
}

impl Policy {
    pub(super) fn read(same_app: bool) -> Self {
        let current_screen = Pref::CurrentScreen.enabled();
        let global = !same_app && !current_screen;
        let scope = Scope::current();
        Self {
            scope,
            same_app,
            current_screen,
            group: scope == Scope::None || (!same_app && Pref::GroupApps.enabled()),
            minimized: Pref::IncludeMinimized.enabled(),
            windowless: global && Pref::IncludeWindowless.enabled(),
            hidden: global && Pref::IncludeHidden.enabled(),
        }
    }

    /// Screen-specific AX lookup runs after the initial render. Avoid a system
    /// application list on the shortcut path when its results cannot be used.
    pub(super) fn needs_apps(&self) -> bool {
        !self.same_app
            && !self.current_screen
            && (self.hidden || self.minimized || (self.windowless && self.scope != Scope::None))
    }

    fn include_placeholder(&self, hidden: bool, restricted: bool) -> bool {
        if hidden {
            self.hidden
        } else {
            self.minimized || (self.windowless && self.scope != Scope::None && !restricted)
        }
    }
}

pub(super) struct Candidates {
    pub(super) entries: Vec<Entry>,
    pub(super) restricted: HashSet<i32>,
    pub(super) counts: HashMap<i32, usize>,
}

impl Candidates {
    pub(super) fn from_snapshot(
        mut entries: Vec<Entry>,
        policy: &Policy,
        front: i32,
        screen: Option<usize>,
        permits: impl Fn(i32) -> bool,
    ) -> Self {
        let mut restricted = HashSet::new();
        if policy.scope == Scope::Selected && !policy.group {
            let mut seen = HashSet::new();
            for entry in &entries {
                let pid = entry.window.pid;
                if seen.insert(pid) && !permits(pid) {
                    restricted.insert(pid);
                }
            }
        }

        let mut counts = HashMap::new();
        if policy.group || !restricted.is_empty() {
            for entry in &entries {
                let pid = entry.window.pid;
                if screen.is_none_or(|s| s == entry.screen)
                    && (policy.group || restricted.contains(&pid))
                {
                    *counts.entry(pid).or_default() += 1;
                }
            }
        }
        alttab_core::prepare(&mut entries, front, policy.same_app, screen, !policy.group);
        if !restricted.is_empty() {
            let mut seen = HashSet::new();
            entries.retain(|e| !restricted.contains(&e.window.pid) || seen.insert(e.window.pid));
        }
        Self {
            entries,
            restricted,
            counts,
        }
    }

    /// The last minimized window disappears from the visible snapshot. Keep
    /// its owner reachable until asynchronous AX metadata supplies a document.
    pub(super) fn include_apps(
        &mut self,
        policy: &Policy,
        target: usize,
        processes: &[RegularApp],
    ) {
        let listed: HashSet<_> = self.entries.iter().map(|e| e.window.pid).collect();
        for process in processes {
            let pid = process.pid;
            let app = &process.application;
            if listed.contains(&pid) {
                continue;
            }
            if policy.scope == Scope::Selected && !policy.scope.permits(pid) {
                self.restricted.insert(pid);
            }
            let hidden = app.isHidden();
            if policy.include_placeholder(hidden, self.restricted.contains(&pid))
                && let Some(name) = app.localizedName()
            {
                self.entries.push(Entry {
                    window: Window {
                        pid,
                        id: 0,
                        app: name.to_string(),
                        title: String::new(),
                        bounds: [0.; 4],
                    },
                    screen: target,
                    minimized: false,
                    hidden,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests;
