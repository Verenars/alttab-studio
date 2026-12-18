//! Application discovery for hidden, minimized and windowless processes.
//! The workspace snapshot is cheap, but reading each activation policy can
//! require system calls. Always recheck it, even for a known process.

use super::Pending;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use std::ops::Range;

type Apps = Vec<Retained<NSRunningApplication>>;
const MAX_BATCHES: usize = 3;
const BATCH_SIZE: usize = 32;

fn regular(app: &Retained<NSRunningApplication>) -> bool {
    app.activationPolicy() == NSApplicationActivationPolicy::Regular
}

/// Read a fresh snapshot synchronously when no panel preparation overlaps it.
pub fn regular_apps() -> Apps {
    autoreleasepool(|_| {
        let apps = NSWorkspace::sharedWorkspace().runningApplications();
        (0..apps.count())
            .map(|i| apps.objectAtIndex(i))
            .filter(regular)
            .collect()
    })
}

/// Balance the work without launching a job for each running process.
fn ranges(count: usize) -> impl Iterator<Item = Range<usize>> {
    let batches = count.div_ceil(BATCH_SIZE).min(MAX_BATCHES);
    let width = count.div_ceil(batches.max(1)).max(1);
    (0..count)
        .step_by(width)
        .map(move |start| start..start.saturating_add(width).min(count))
}

/// Bounded activation-policy queries for a single immutable workspace snapshot.
/// All jobs start before panel focus is requested and share the system queue.
pub struct RegularApps(Vec<Pending<Apps>>);

impl RegularApps {
    /// Copy only thread-safe application references to the workers. The
    /// original NSArray stays on the caller's thread.
    pub fn request() -> Self {
        let apps = NSWorkspace::sharedWorkspace().runningApplications();
        let jobs = ranges(apps.count())
            .map(|range| {
                let mut batch: Apps = range.map(|i| apps.objectAtIndex(i)).collect();
                Pending::request(move || {
                    autoreleasepool(|_| {
                        batch.retain(regular);
                        Ok(batch)
                    })
                })
            })
            .collect();
        Self(jobs)
    }

    /// Preserve workspace order regardless of completion order. Each deadline
    /// runs from dispatch. A failed batch invalidates the whole snapshot.
    pub fn collect(self) -> Result<Apps, String> {
        let mut all = Vec::new();
        for job in self.0 {
            all.extend(job.collect()?);
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_boundaries_cover_the_snapshot_once_in_workspace_order() {
        for count in 0..=300 {
            let parts: Vec<_> = ranges(count).collect();
            assert!(parts.len() <= MAX_BATCHES);
            assert!(parts.iter().all(|range| !range.is_empty()));
            assert!(parts.into_iter().flatten().eq(0..count));
        }
    }

    #[test]
    fn small_snapshots_use_at_most_one_worker() {
        assert_eq!(ranges(0).count(), 0);
        assert_eq!(ranges(BATCH_SIZE).count(), 1);
        assert_eq!(ranges(33).count(), 2);
        assert_eq!(
            ranges(90).map(|r| r.len()).collect::<Vec<_>>(),
            [30, 30, 30]
        );
    }
}
