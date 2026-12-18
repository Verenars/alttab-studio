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

struct Icon {
    pid: i32,
    app: Retained<NSRunningApplication>,
    image: Retained<NSImage>,
    loaded: Instant,
}

#[derive(Default)]
pub(crate) struct Icons(VecDeque<Icon>);

impl Icons {
    pub(crate) const STARTUP_LIMIT: usize = LIMIT / 2;

    pub(crate) fn get(&mut self, pid: i32) -> Option<Retained<NSImage>> {
        if let Some(index) = self.0.iter().position(|e| e.pid == pid)
            && let Some(item) = self.0.remove(index)
            && item.loaded.elapsed() < REFRESH
            && !item.app.isTerminated()
        {
            let image = item.image.clone();
            self.0.push_front(item);
            return Some(image);
        }
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
        let image = app.icon()?;
        self.0.truncate(LIMIT - 1);
        self.0.push_front(Icon {
            pid,
            app,
            image: image.clone(),
            loaded: Instant::now(),
        });
        Some(image)
    }
}
