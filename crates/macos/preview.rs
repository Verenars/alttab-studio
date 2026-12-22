//! One-shot, memory-only ScreenCaptureKit thumbnails (macOS 26+).
//! The switcher creates no streams, dedicated threads or repeating timers.

mod capture;
mod resolution;

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGImage;

pub use resolution::Resolution;

const MAX_IN_FLIGHT: usize = 2;

/// macOS answers within a fraction of a second. After this long an answer is
/// lost, and its slot must not stay taken until the next launch.
const LEASE: Duration = Duration::from_secs(5);

type OnImage = fn(u64, u32, CFRetained<CGImage>);

/// Which windows a request may name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Windows on screen only, which keeps the list from macOS short.
    OnScreen,
    /// Also windows on desktops that are not showing.
    AllDesktops,
}

#[derive(Clone, Copy)]
struct Batch {
    epoch: u64,
    generation: u64,
    on_image: OnImage,
    resolution: Resolution,
    scope: Scope,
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

/// A system request that macOS has not answered yet.
#[derive(Clone, Copy)]
struct Slot {
    ticket: u64,
    since: Instant,
}

impl Slot {
    fn is_taken(&self, now: Instant) -> bool {
        now.duration_since(self.since) < LEASE
    }
}

struct Queue<T> {
    /// The ticket is the epoch of the batch.
    discovering: Option<Slot>,
    waiting: Option<Discovery>,
    pending: VecDeque<T>,
    restricted_to: Option<Vec<u32>>,
    active: Vec<Slot>,
    /// Images requested so far.
    tickets: u64,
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
                active: Vec::new(),
                tickets: 0,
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
        scope: Scope,
        on_image: OnImage,
        now: Instant,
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
                scope,
            },
            ids,
        };
        if queue.discovering.is_some_and(|slot| slot.is_taken(now)) {
            queue.waiting = Some(request);
            return None;
        }
        queue.discovering = Some(Slot {
            ticket: epoch,
            since: now,
        });
        Some(request)
    }

    fn permitted(&self, batch: Batch, check: impl FnOnce() -> bool) -> bool {
        // A quick tap can end while the permission check is in progress.
        self.current(batch) && check() && self.current(batch)
    }

    /// A stale discovery must release its own slot, never a newer one.
    /// Claim the latest replacement under the same lock before dispatching it.
    fn complete(&self, batch: Batch, jobs: VecDeque<T>, now: Instant) -> Option<Discovery> {
        let mut queue = self.queue.lock().ok()?;
        if queue.discovering.map(|slot| slot.ticket) != Some(batch.epoch) {
            return None;
        }
        if self.current(batch) {
            queue.pending = jobs;
        }
        let next = queue.waiting.take();
        queue.discovering = next.as_ref().map(|request| Slot {
            ticket: request.batch.epoch,
            since: now,
        });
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

    /// The next job and a ticket for [`Self::finished`].
    fn take_next(&self, id: impl Fn(&T) -> u32, now: Instant) -> Option<(T, u64)> {
        let mut queue = self.queue.lock().ok()?;
        queue.active.retain(|slot| slot.is_taken(now));
        if queue.active.len() >= MAX_IN_FLIGHT {
            return None;
        }
        while let Some(job) = queue.pending.pop_front() {
            if queue
                .restricted_to
                .as_ref()
                .is_none_or(|ids| ids.contains(&id(&job)))
            {
                queue.tickets = queue.tickets.wrapping_add(1);
                let ticket = queue.tickets;
                queue.active.push(Slot { ticket, since: now });
                return Some((job, ticket));
            }
        }
        None
    }

    fn finished(&self, ticket: u64) {
        if let Ok(mut queue) = self.queue.lock() {
            queue.active.retain(|slot| slot.ticket != ticket);
        }
    }
}

// Discovery and screenshot limits include cancelled calls macOS is finishing.
static SCHEDULER: Scheduler<Job> = Scheduler::new();

/// Call on the main thread. Only the given IDs are eligible, in caller order.
/// While discovery is busy, keep only the most recent page. Missing, protected
/// or inaccessible windows keep their existing icon.
pub fn request(
    generation: u64,
    ids: Vec<u32>,
    resolution: Resolution,
    scope: Scope,
    on_image: OnImage,
) {
    let now = Instant::now();
    if let Some(next) = SCHEDULER.request(generation, ids, resolution, scope, on_image, now) {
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
    if let Some(next) = SCHEDULER.complete(batch, jobs, Instant::now()) {
        start_discovery(next);
    }
    pump();
}

fn finished(ticket: u64) {
    SCHEDULER.finished(ticket);
}

fn pump() {
    while let Some((job, ticket)) = SCHEDULER.take_next(|job| job.id, Instant::now()) {
        // Never hold the queue lock while calling ScreenCaptureKit.
        if job.batch.current() {
            capture::submit(job, ticket);
        } else {
            finished(ticket);
        }
    }
}

#[cfg(test)]
mod tests;
