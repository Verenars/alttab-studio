//! ScreenCaptureKit discovery and one-shot image requests.
//! Never enter this module holding the scheduler lock.

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGImage;
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
    SCCaptureDynamicRange, SCContentFilter, SCScreenshotManager, SCShareableContent,
    SCStreamConfiguration, SCWindow,
};

use super::{Batch, Job, Scope, discovery_finished, finished, pump};

// SCWindow describes a read-only snapshot of a WindowServer window.
pub(super) struct Snapshot(Retained<SCWindow>);

// SAFETY: SCShareableContent.h exposes only atomic, read-only properties on
// SCWindow. ScreenCaptureKit supplies these immutable snapshots on its own
// queues. We transfer a retained reference between workers, never mutate it
// and never expose the object or a shared reference to the UI.
unsafe impl Send for Snapshot {}

pub(super) fn discover(batch: Batch, ids: Vec<u32>) {
    let callback = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            if !error.is_null() || content.is_null() || !batch.current() {
                discovery_finished(batch, Default::default());
                return;
            }
            // SAFETY: The block receives a live, non-null SCShareableContent for
            // this invocation. The returned array retains the window snapshots.
            let windows = unsafe { (*content).windows() };
            // At most one page of captures is requested. Retain only these
            // snapshots, even if ScreenCaptureKit exposes hundreds of windows.
            let mut available: Vec<Option<Job>> = (0..ids.len()).map(|_| None).collect();
            let mut remaining = ids.len();
            for index in 0..windows.count() {
                if remaining == 0 || !batch.current() {
                    break;
                }
                let window = windows.objectAtIndex(index);
                // SAFETY: The read-only SCWindow is retained throughout this iteration.
                let id = unsafe { window.windowID() };
                let Some(slot) = ids.iter().position(|&wanted| wanted == id) else {
                    continue;
                };
                if available[slot].is_some() {
                    continue;
                }
                // SAFETY: The snapshot owns its bounds for the entire callback.
                let frame = unsafe { window.frame() };
                let Some(size) = batch.resolution.fit(frame.size.width, frame.size.height) else {
                    continue;
                };
                available[slot] = Some(Job {
                    batch,
                    id,
                    window: Snapshot(window),
                    size,
                });
                remaining -= 1;
            }

            discovery_finished(batch, available.into_iter().flatten().collect());
        },
    );
    // SAFETY: ScreenCaptureKit copies this escaping block, which owns its
    // inputs and captures no UI state. The scope only selects what is listed.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true, batch.scope == Scope::OnScreen, &callback,
        );
    }
}

pub(super) fn submit(
    Job {
        batch,
        id,
        window,
        size,
    }: Job,
    ticket: u64,
) {
    let callback = RcBlock::new(move |output: *mut CGImage, error: *mut NSError| {
        if batch.current()
            && error.is_null()
            && let Some(ptr) = std::ptr::NonNull::new(output)
        {
            // SAFETY: The screenshot manager supplies a borrowed, immutable
            // CGImage. Retain one reference for delivery on the main queue.
            let image = unsafe { CFRetained::retain(ptr) };
            if batch
                .resolution
                .accepts(CGImage::width(Some(&image)), CGImage::height(Some(&image)))
            {
                DispatchQueue::main().exec_async(move || {
                    if batch.current() {
                        (batch.on_image)(batch.generation, id, image);
                    }
                });
            }
        }
        finished(ticket);
        pump();
    });
    // SAFETY: The retained snapshot is used for a single-window filter only.
    // The config is private until submission and has positive pixel sizes.
    // ScreenCaptureKit takes ownership of the escaping block's copy.
    unsafe {
        let filter =
            SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window.0);
        let config = SCStreamConfiguration::new();
        config.setWidth(size.0);
        config.setHeight(size.1);
        config.setShowsCursor(false);
        config.setIgnoreShadowsSingleWindow(true);
        config.setScalesToFit(true);
        config.setPreservesAspectRatio(true);
        config.setIncludeChildWindows(false);
        config.setCaptureDynamicRange(SCCaptureDynamicRange::SDR);
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&callback),
        );
    }
}
