//! Small main-thread working set of application icons. A PID alone is not an
//! identity: retaining its NSRunningApplication lets us reject a reused PID.
use objc2::rc::Retained;
use objc2_app_kit::{NSImage, NSRunningApplication};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const LIMIT: usize = 16;
const REFRESH: Duration = Duration::from_secs(20);

/// A pending refresh belongs to its cache entry and disappears on eviction.
#[derive(Debug, PartialEq, Eq)]
enum Refresh {
    Checked(Instant),
    Pending,
}

impl Refresh {
    fn hit(&mut self, now: Instant) {
        if let Self::Checked(last) = self
            && now.duration_since(*last) >= REFRESH
        {
            *self = Self::Pending;
        }
    }
}

struct Icon {
    pid: i32,
    app: Retained<NSRunningApplication>,
    image: Retained<NSImage>,
    refresh: Refresh,
}

impl Icon {
    fn belongs_to(&self, current: &NSRunningApplication) -> bool {
        std::ptr::eq(current, &*self.app) || current == &*self.app
    }
}

#[derive(Default)]
pub(crate) struct Icons(VecDeque<Icon>);

impl Icons {
    pub(crate) const STARTUP_LIMIT: usize = LIMIT / 2;

    /// A current workspace object proves that the cached icon belongs to
    /// this process. Without a snapshot, ask LaunchServices about termination.
    pub(crate) fn get(
        &mut self,
        pid: i32,
        current: Option<&Retained<NSRunningApplication>>,
    ) -> Option<Retained<NSImage>> {
        if let Some(index) = self.0.iter().position(|e| e.pid == pid)
            && let Some(mut item) = self.0.remove(index)
            && current.map_or_else(
                || !item.app.isTerminated() && item.app.processIdentifier() == pid,
                |app| item.belongs_to(app),
            )
        {
            item.refresh.hit(Instant::now());
            let image = item.image.clone();
            self.0.push_front(item);
            return Some(image);
        }
        let app = current
            .cloned()
            .or_else(|| NSRunningApplication::runningApplicationWithProcessIdentifier(pid))?;
        let image = app.icon()?;
        self.0.truncate(LIMIT - 1);
        self.0.push_front(Icon {
            pid,
            app,
            image: image.clone(),
            refresh: Refresh::Checked(Instant::now()),
        });
        Some(image)
    }

    fn pending(&self) -> Option<usize> {
        self.0
            .iter()
            .position(|item| item.refresh == Refresh::Pending)
    }

    pub(crate) fn needs_refresh(&self) -> bool {
        self.pending().is_some()
    }

    /// After the panel closes, refresh one icon and report whether more remain.
    pub(crate) fn refresh_one(&mut self) -> bool {
        let Some(index) = self.pending() else {
            return false;
        };
        let item = &mut self.0[index];
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(item.pid)
            && app.processIdentifier() == item.pid
            && !app.isTerminated()
            && !item.app.isTerminated()
            && item.belongs_to(&app)
        {
            // Throttle retries even when LaunchServices temporarily has no icon.
            if let Some(image) = app.icon() {
                item.image = image;
            }
            item.refresh = Refresh::Checked(Instant::now());
        } else {
            self.0.remove(index);
        }
        self.needs_refresh()
    }
}

#[cfg(test)]
mod tests {
    use super::{Icons, REFRESH, Refresh};
    use std::time::{Duration, Instant};

    #[test]
    fn frequent_hits_do_not_postpone_or_duplicate_a_refresh() {
        let start = Instant::now();
        let mut refresh = Refresh::Checked(start);
        refresh.hit(start + REFRESH - Duration::from_nanos(1));
        assert_eq!(refresh, Refresh::Checked(start));
        refresh.hit(start + REFRESH);
        assert_eq!(refresh, Refresh::Pending);
        refresh.hit(start + REFRESH * 2);
        assert_eq!(refresh, Refresh::Pending);
    }

    #[test]
    fn nothing_is_scheduled_without_a_stale_hit() {
        let mut icons = Icons::default();
        assert!(!icons.needs_refresh());
        assert!(!icons.refresh_one());
    }
}
