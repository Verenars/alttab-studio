//! Observe application changes without polling or reading other apps' windows.

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{MainThreadMarker, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
    NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol, NSOperationQueue};
use std::{ptr::NonNull, sync::Arc};

/// The notification center retains its block. That block holds only a weak
/// callback reference, so pending notifications become inert after teardown.
#[must_use = "dropping the observer stops application tracking"]
pub struct FocusObserver {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
    callback: Arc<fn(i32)>,
}

impl Drop for FocusObserver {
    fn drop(&mut self) {
        // SAFETY: This is the retained registration token from this exact center.
        unsafe { self.center.removeObserver(self.token.as_ref()) };
    }
}

/// Register at main-thread startup to receive the frontmost app immediately.
/// All subsequent activations are delivered on the main operation queue.
pub fn observe(callback: fn(i32)) -> FocusObserver {
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let callback = Arc::new(callback);
    let listener = Arc::downgrade(&callback);
    let block = RcBlock::new(move |note: NonNull<NSNotification>| {
        // SAFETY: Foundation keeps the notification live throughout this block.
        // The dictionary key is a process-lifetime NSString exported by AppKit.
        let (note, key) = unsafe { (note.as_ref(), NSWorkspaceApplicationKey) };
        if let Some(callback) = listener.upgrade()
            && let Some(info) = note.userInfo()
            && let Some(object) = info.objectForKey(key)
            && let Some(app) = object.downcast_ref::<NSRunningApplication>()
        {
            // Use the event payload. A later activation may have already
            // changed frontmostApplication when several events arrive together.
            report(app, *callback);
        }
    });
    // SAFETY: The immutable notification name is exported by AppKit. The copied
    // block captures only a Send + Sync weak function pointer and runs on main.
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceDidActivateApplicationNotification),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &block,
        )
    };
    let observer = FocusObserver {
        center,
        token,
        callback,
    };
    let initial = Arc::downgrade(&observer.callback);
    let seed = move || {
        if let Some(callback) = initial.upgrade()
            && let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication()
        {
            report(&app, *callback);
        }
    };
    if MainThreadMarker::new().is_some() {
        seed();
    } else {
        DispatchQueue::main().exec_async(seed);
    }
    observer
}

fn report(app: &NSRunningApplication, callback: fn(i32)) {
    let pid = app.processIdentifier();
    if external(pid, app.activationPolicy()) && !app.isTerminated() {
        callback(pid);
    }
}

fn external(pid: i32, policy: NSApplicationActivationPolicy) -> bool {
    pid > 0
        && pid.cast_unsigned() != std::process::id()
        && policy == NSApplicationActivationPolicy::Regular
}

#[cfg(test)]
mod tests {
    use super::{NSApplicationActivationPolicy as Policy, external};

    #[test]
    fn ignores_helpers_the_switcher_and_invalid_processes() {
        let own = std::process::id().cast_signed();
        let other = if own == 7 { 8 } else { 7 };
        assert!(external(other, Policy::Regular));
        for pid in [-1, 0, own] {
            assert!(!external(pid, Policy::Regular));
        }
        for policy in [Policy::Accessory, Policy::Prohibited] {
            assert!(!external(other, policy));
        }
    }
}
