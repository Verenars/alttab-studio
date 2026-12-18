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
        self.epoch == EPOCH.load(Ordering::Acquire)
    }
}

struct Job {
    batch: Batch,
    id: u32,
    window: capture::Snapshot,
    size: (usize, usize),
}

struct Queue {
    pending: VecDeque<Job>,
    active: usize,
}

// The cap also covers requests from a previous page that macOS is finishing.
static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    pending: VecDeque::new(),
    active: 0,
});
static EPOCH: AtomicU64 = AtomicU64::new(0);

/// Call on the main thread. Only the given IDs are eligible, in caller order.
/// Missing, protected or inaccessible windows keep their existing icon.
pub fn request(generation: u64, ids: Vec<u32>, resolution: Resolution, on_image: OnImage) {
    cancel();
    if ids.is_empty() {
        return;
    }
    let batch = Batch {
        epoch: EPOCH.load(Ordering::Acquire),
        generation,
        on_image,
        resolution,
    };
    let qos = GlobalQueueIdentifier::QualityOfService(DispatchQoS::UserInitiated);
    DispatchQueue::global_queue(qos).exec_async(move || {
        if !batch.current() || !crate::catalog::capture_allowed() {
            return;
        }
        // A quick tap can end while the permission check is in progress.
        if batch.current() {
            capture::discover(batch, ids);
        }
    });
}

/// Cancel on the main thread. System calls already in flight cannot be
/// withdrawn, but their results will be discarded, even if queued for drawing.
pub fn cancel() {
    EPOCH.fetch_add(1, Ordering::AcqRel);
    if let Ok(mut queue) = QUEUE.lock() {
        queue.pending.clear();
    }
}

fn enqueue(batch: Batch, pending: VecDeque<Job>) {
    if let Ok(mut queue) = QUEUE.lock()
        && batch.current()
    {
        queue.pending = pending;
    }
    pump();
}

fn take_next() -> Option<Job> {
    let mut queue = QUEUE.lock().ok()?;
    if queue.active >= MAX_IN_FLIGHT {
        return None;
    }
    let job = queue.pending.pop_front()?;
    queue.active += 1;
    Some(job)
}

fn finished() {
    if let Ok(mut queue) = QUEUE.lock() {
        queue.active = queue.active.saturating_sub(1);
    }
}

fn pump() {
    while let Some(job) = take_next() {
        // Never hold the queue lock while calling ScreenCaptureKit.
        if job.batch.current() {
            capture::submit(job);
        } else {
            finished();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Batch, EPOCH, Ordering, Resolution, cancel};

    #[test]
    fn cancel_invalidates_late_callbacks_even_when_reusing_generation() {
        let batch = Batch {
            epoch: EPOCH.load(Ordering::Acquire),
            generation: 12,
            resolution: Resolution::for_display(1.),
            on_image: |_, _, _| {},
        };
        assert!(batch.current());
        cancel();
        let next = Batch {
            epoch: EPOCH.load(Ordering::Acquire),
            ..batch
        };
        assert!(next.current());
        assert!(!batch.current());
    }
}
