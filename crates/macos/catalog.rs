//! Front-to-back, on-demand snapshots of the current macOS desktop.
//!
//! WindowServer supplies geometry even if macOS redacts window titles. Taking a
//! snapshot never asks for permission, captures pixels or starts a stream.

mod applications;
mod desktop;
mod pending;

use std::time::Instant;

use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2_core_graphics::{
    CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess, CGWindowListCopyWindowInfo,
    CGWindowListOption, kCGNullWindowID,
};

pub use applications::{RegularApp, regular_apps};
pub use desktop::{Place, elsewhere, list, list_for, locate};
pub use pending::Pending;

/// Check Screen Recording access without opening a system dialog.
pub fn capture_allowed() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Use only in response to an explicit request from the user.
pub fn request_capture() -> bool {
    CGRequestScreenCaptureAccess()
}

fn panel_id(number: isize) -> Option<u32> {
    u32::try_from(number)
        .ok()
        .filter(|id| *id != kCGNullWindowID)
}

/// Pay Core Graphics' first metadata request cost once, off the main thread.
/// Only the app's own panel is addressed. Never retain a snapshot or wait
/// for this request on the shortcut path.
pub fn prepare_panel(number: isize, trace: bool) {
    let Some(id) = panel_id(number) else {
        return;
    };
    let qos = GlobalQueueIdentifier::QualityOfService(DispatchQoS::Utility);
    DispatchQueue::global_queue(qos).exec_async(move || {
        let began = trace.then(Instant::now);
        let info = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, id);
        if let Some(start) = began {
            eprintln!(
                "panel_init_us={} records={}",
                start.elapsed().as_micros(),
                info.as_ref().map_or(0, |entries| entries.len())
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_preparation_requires_a_valid_window_number() {
        for number in [-1, 0, isize::MAX] {
            assert_eq!(panel_id(number), None);
        }
        assert_eq!(panel_id(49), Some(49));
    }
}
