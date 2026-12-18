//! One-shot, memory-only ScreenCaptureKit thumbnails (macOS 26+).
//! The switcher creates no streams, dedicated threads or repeating timers.

mod capture;
mod resolution;

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGImage;

pub use resolution::Resolution;

const MAX_IN_FLIGHT: usize = 2;

type OnImage = fn(u64, u32, CFRetained<CGImage>);

#[derive(Clone, Copy)]
struct Batch {
    epoch: u64,
    generation: u64,
    on_image: OnImage,
    resolution: Resolution,
}

impl Batch {
    fn current(self) -> bool {
        SCHEDULER.current(self)
    }
}

struct Discovery {
    batch: Batch,
    ids: Vec<u32>,
}

struct Job {
    batch: Batch,
    id: u32,
    window: capture::Snapshot,
    size: (usize, usize),
}

struct Queue<T> {
    discovering: Option<u64>,
    waiting: Option<Discovery>,
    pending: VecDeque<T>,
    restricted_to: Option<Vec<u32>>,
    active: usize,
}

struct Scheduler<T> {
    epoch: AtomicU64,
    queue: Mutex<Queue<T>>,
}

impl<T> Scheduler<T> {
    const fn new() -> Self {
        Self {
            epoch: AtomicU64::new(0),
            queue: Mutex::new(Queue {
                discovering: None,
                waiting: None,
                pending: VecDeque::new(),
                restricted_to: None,
                active: 0,
            }),
        }
    }

    fn current(&self, batch: Batch) -> bool {
        batch.epoch == self.epoch.load(Ordering::Acquire)
    }

    /// A cancelled system request still owns its slot until its callback.
    /// Replacing a page discards only work that has not started yet.
    fn invalidate(&self, queue: &mut Queue<T>) -> u64 {
        let epoch = self.epoch.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        queue.waiting = None;
        queue.pending.clear();
        queue.restricted_to = None;
        epoch
    }

    fn cancel(&self) {
        if let Ok(mut queue) = self.queue.lock() {
            self.invalidate(&mut queue);
        }
    }

    fn request(
        &self,
        generation: u64,
        ids: Vec<u32>,
        resolution: Resolution,
        on_image: OnImage,
    ) -> Option<Discovery> {
        let mut queue = self.queue.lock().ok()?;
        let epoch = self.invalidate(&mut queue);
        if ids.is_empty() {
            return None;
        }
        let request = Discovery {
            batch: Batch {
                epoch,
                generation,
                on_image,
                resolution,
            },
            ids,
        };
        if queue.discovering.is_some() {
            queue.waiting = Some(request);
            return None;
        }
        queue.discovering = Some(epoch);
        Some(request)
    }

    fn permitted(&self, batch: Batch, check: impl FnOnce() -> bool) -> bool {
        // A quick tap can end while the permission check is in progress.
        self.current(batch) && check() && self.current(batch)
    }

    /// A stale discovery must release its own slot, never a newer one.
    /// Claim the latest replacement under the same lock before dispatching it.
    fn complete(&self, batch: Batch, jobs: VecDeque<T>) -> Option<Discovery> {
        let mut queue = self.queue.lock().ok()?;
        if queue.discovering != Some(batch.epoch) {
            return None;
        }
        if self.current(batch) {
            queue.pending = jobs;
        }
        let next = queue.waiting.take();
        queue.discovering = next.as_ref().map(|request| request.batch.epoch);
        next
    }

    fn restrict(&self, ids: &[u32]) {
        if let Ok(mut queue) = self.queue.lock() {
            if let Some(request) = queue.waiting.as_mut() {
                request.ids.retain(|id| ids.contains(id));
            } else if queue.discovering.is_some() || !queue.pending.is_empty() {
                // Discovery may still be constructing the original jobs.
                queue.restricted_to = Some(ids.to_vec());
            }
        }
    }

    fn take_next(&self, id: impl Fn(&T) -> u32) -> Option<T> {
        let mut queue = self.queue.lock().ok()?;
        if queue.active >= MAX_IN_FLIGHT {
            return None;
        }
        while let Some(job) = queue.pending.pop_front() {
            if queue
                .restricted_to
                .as_ref()
                .is_none_or(|ids| ids.contains(&id(&job)))
            {
                queue.active += 1;
                return Some(job);
            }
        }
        None
    }

    fn finished(&self) {
        if let Ok(mut queue) = self.queue.lock() {
            queue.active = queue.active.saturating_sub(1);
        }
    }
}

// Discovery and screenshot limits include cancelled calls macOS is finishing.
static SCHEDULER: Scheduler<Job> = Scheduler::new();

/// Call on the main thread. Only the given IDs are eligible, in caller order.
/// While discovery is busy, keep only the most recent page. Missing, protected
/// or inaccessible windows keep their existing icon.
pub fn request(generation: u64, ids: Vec<u32>, resolution: Resolution, on_image: OnImage) {
    if let Some(next) = SCHEDULER.request(generation, ids, resolution, on_image) {
        start_discovery(next);
    }
}

/// Narrow the current page on the main thread. Existing in-flight images
/// are still checked against the visible cards by the receiving session.
/// Use `request` for any expansion and `cancel` for an empty page.
pub fn restrict(ids: &[u32]) {
    SCHEDULER.restrict(ids);
}

/// Cancel on the main thread. System calls already in flight cannot be
/// withdrawn, but their results will be discarded, even if queued for drawing.
pub fn cancel() {
    SCHEDULER.cancel();
}

fn start_discovery(Discovery { batch, ids }: Discovery) {
    let qos = GlobalQueueIdentifier::QualityOfService(DispatchQoS::UserInitiated);
    DispatchQueue::global_queue(qos).exec_async(move || {
        if SCHEDULER.permitted(batch, crate::catalog::capture_allowed) {
            capture::discover(batch, ids);
        } else {
            discovery_finished(batch, VecDeque::new());
        }
    });
}

fn discovery_finished(batch: Batch, jobs: VecDeque<Job>) {
    if let Some(next) = SCHEDULER.complete(batch, jobs) {
        start_discovery(next);
    }
    pump();
}

fn finished() {
    SCHEDULER.finished();
}

fn pump() {
    while let Some(job) = SCHEDULER.take_next(|job| job.id) {
        // Never hold the queue lock while calling ScreenCaptureKit.
        if job.batch.current() {
            capture::submit(job);
        } else {
            finished();
        }
    }
}

#[cfg(test)]
mod tests;
