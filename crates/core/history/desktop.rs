//! Replay random use of a simulated Mac with several desktops. The switcher
//! sees activations, changes of desktop and window snapshots, never the focus
//! changes inside an application.

use super::History;
use crate::{Entry, State, Window};
use std::collections::HashSet;

/// Small deterministic generator (xorshift64) for reproducible sessions.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn pick(&mut self, rows: &[Entry]) -> Entry {
        rows[self.below(rows.len())].clone()
    }
}

struct Mac {
    /// WindowServer order across all desktops, front first.
    windows: Vec<Entry>,
    /// Desktop of each window, by identifier.
    places: Vec<usize>,
    showing: usize,
    /// The true focus order that the switcher should recover, latest first.
    focused: Vec<u32>,
    /// Windows focused since the switcher last learned which one is in use.
    visited: HashSet<u32>,
    front: i32,
    history: History,
}

impl Mac {
    fn new(random: &mut Random, desktops: usize) -> Self {
        let mut mac = Self {
            windows: Vec::new(),
            places: vec![0],
            showing: 0,
            focused: Vec::new(),
            visited: HashSet::new(),
            front: 0,
            history: History::default(),
        };
        for pid in 1..=3 + random.below(4) as i32 {
            for _ in 0..=random.below(3) {
                let window = window(pid, mac.windows.len() as u32 + 1);
                mac.places.push(random.below(desktops));
                mac.windows.push(window.clone());
                if mac.place(&window) != mac.showing && !mac.observed() {
                    mac.open_panel();
                }
                mac.focus(&window, false);
            }
        }
        mac
    }

    fn place(&self, entry: &Entry) -> usize {
        self.places[entry.window.id as usize]
    }

    /// Windows on one desktop, front first.
    fn on(&self, desktop: usize) -> Vec<Entry> {
        let mut rows = self.windows.clone();
        rows.retain(|e| self.place(e) == desktop);
        rows
    }

    /// Give a window focus as macOS does, then report what the app can observe.
    fn focus(&mut self, target: &Entry, whole_app: bool) {
        let (pid, id) = (target.window.pid, target.window.id);
        let moved = self.showing != self.place(target);
        self.showing = self.place(target);
        let mut windows = std::mem::take(&mut self.windows);
        // Stable: raised windows keep their own order.
        windows.sort_by_key(|e| {
            let raised = whole_app && e.window.pid == pid && self.place(e) == self.showing;
            !(e.window.id == id || raised)
        });
        self.windows = windows;
        self.focused.retain(|&old| old != id);
        self.focused.insert(0, id);
        if self.front != pid {
            self.front = pid;
            self.visited.clear();
            self.history.activated(pid);
            self.history.focused(&target.window);
        }
        if moved {
            self.visited.clear();
            self.history.arrived(&target.window);
        }
        self.visited.insert(id);
    }

    /// Whether the switcher knows the window in use. A click inside an
    /// application goes unnoticed until the next activation or panel.
    fn observed(&self) -> bool {
        self.visited.len() == 1
    }

    /// The snapshot in z-order, then the windows on other desktops in an order
    /// that says nothing about their use.
    fn open_panel(&mut self) -> Vec<Entry> {
        let mut rows = self.on(self.showing);
        let mut away = self.windows.clone();
        away.retain(|e| self.place(e) != self.showing);
        away.sort_by_key(|e| e.window.id);
        rows.extend(away.into_iter().map(|e| Entry {
            state: State::Away,
            ..e
        }));
        self.history.sort(&mut rows, self.front, |_| false);
        self.visited = self.focused.first().copied().into_iter().collect();
        rows
    }
}

fn window(pid: i32, id: u32) -> Entry {
    Entry {
        window: Window {
            pid,
            id,
            app: String::new(),
            title: String::new(),
            bounds: [0., 0., 500., 300.],
        },
        screen: 0,
        state: State::Visible,
    }
}

fn ids(rows: &[Entry]) -> Vec<u32> {
    rows.iter().map(|e| e.window.id).collect()
}

/// Visible windows of one application.
fn of_app(rows: &[Entry], pid: i32) -> Vec<u32> {
    ids(rows)
        .into_iter()
        .zip(rows)
        .filter_map(|(id, e)| (e.window.pid == pid && e.state == State::Visible).then_some(id))
        .collect()
}

/// Two sequences leave no trace: returning to a window within the same
/// application between two observations, and clicking another window of the
/// application just before leaving the desktop. Every other sequence must offer
/// the true previous window, wherever it is.
#[test]
fn quick_switch_always_offers_the_previously_focused_window() {
    for desktops in [1, 3] {
        let (mut panels, mut crossings) = (0, 0);
        for seed in 1..=200 {
            let mut random = Random(seed * 7919 + 13);
            let mut mac = Mac::new(&mut random, desktops);
            for step in 0..200 {
                match random.below(8) {
                    0 | 1 => {
                        // Click any window on this desktop, possibly in another
                        // application.
                        let target = random.pick(&mac.on(mac.showing));
                        if target.window.pid != mac.front
                            || !mac.visited.contains(&target.window.id)
                        {
                            mac.focus(&target, false);
                        }
                    }
                    2 => {
                        // The Dock raises an application's windows together and
                        // prefers those on this desktop.
                        let pid = random.pick(&mac.windows).window.pid;
                        let own = |e: &&Entry| e.window.pid == pid;
                        let here = mac.on(mac.showing);
                        let top = here.iter().find(own).or(mac.windows.iter().find(own));
                        if let Some(top) = top.cloned().filter(|top| {
                            pid != mac.front && (mac.place(top) == mac.showing || mac.observed())
                        }) {
                            mac.focus(&top, true);
                        }
                    }
                    3 if desktops > 1 => {
                        // Swipe. macOS gives focus to the front window there.
                        let next = mac.on(random.below(desktops));
                        if let Some(top) = next
                            .first()
                            .filter(|top| mac.place(top) != mac.showing && mac.observed())
                        {
                            mac.focus(top, false);
                        }
                    }
                    _ => {
                        let rows = mac.open_panel();
                        assert_eq!(
                            ids(&rows)[..2],
                            mac.focused[..2],
                            "desktops={desktops} seed={seed} step={step}"
                        );
                        let here = mac.on(mac.showing);
                        for pid in 1..=6 {
                            assert_eq!(of_app(&rows, pid), of_app(&here, pid));
                        }
                        panels += 1;
                        crossings += usize::from(rows[1].state == State::Away);
                        let target = if random.below(3) > 0 {
                            rows[1].clone()
                        } else {
                            random.pick(&rows)
                        };
                        mac.history.selected(&target);
                        mac.focus(&target, false);
                    }
                }
            }
        }
        assert!(panels > 18_000, "{panels}");
        assert_eq!(crossings > 5_000, desktops > 1, "{crossings}");
    }
}
