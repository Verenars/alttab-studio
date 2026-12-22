//! Observe changes of application and desktop, and clicks elsewhere, without
//! polling or reading other apps' windows.

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    MainThreadMarker,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSEvent, NSEventMask, NSRunningApplication, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceApplicationKey,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidTerminateApplicationNotification,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSObjectProtocol, NSOperationQueue,
};
use std::{ptr::NonNull, sync::Arc};

type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// Called on the main thread, with the process identifier of the application.
#[derive(Clone, Copy, Debug)]
pub struct Callbacks {
    /// Another application came to the front.
    pub activated: fn(i32),
    /// An application has quit or crashed.
    pub terminated: fn(i32),
    /// Another desktop is showing.
    pub desktop_changed: fn(),
}

/// The notification center retains its blocks. They hold only weak callback
/// references, so pending notifications become inert after teardown.
#[must_use = "dropping the observer stops application tracking"]
pub struct FocusObserver {
    center: Retained<NSNotificationCenter>,
    tokens: [Token; 3],
    callbacks: Arc<Callbacks>,
}

impl Drop for FocusObserver {
    fn drop(&mut self) {
        for token in &self.tokens {
            // SAFETY: These are the retained registration tokens from this
            // exact center.
            unsafe { self.center.removeObserver(token.as_ref()) };
        }
    }
}

/// Register at main-thread startup to receive the frontmost app immediately.
/// All subsequent changes are delivered on the main operation queue.
pub fn observe(callbacks: Callbacks) -> FocusObserver {
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let callbacks = Arc::new(callbacks);
    let listener = Arc::downgrade(&callbacks);
    let activation = RcBlock::new(move |note: NonNull<NSNotification>| {
        // SAFETY: Foundation keeps the notification live throughout this block.
        let note = unsafe { note.as_ref() };
        if let Some(callbacks) = listener.upgrade()
            && let Some(app) = subject(note)
        {
            report(&app, callbacks.activated);
        }
    });
    let listener = Arc::downgrade(&callbacks);
    let termination = RcBlock::new(move |note: NonNull<NSNotification>| {
        // SAFETY: Foundation keeps the notification live throughout this block.
        let note = unsafe { note.as_ref() };
        if let Some(callbacks) = listener.upgrade()
            && let Some(app) = subject(note)
        {
            (callbacks.terminated)(app.processIdentifier());
        }
    });
    let listener = Arc::downgrade(&callbacks);
    let desktop = RcBlock::new(move |_: NonNull<NSNotification>| {
        if let Some(callbacks) = listener.upgrade() {
            (callbacks.desktop_changed)();
        }
    });
    // SAFETY: AppKit exports these immutable notification names.
    let (activated, terminated, moved) = unsafe {
        (
            NSWorkspaceDidActivateApplicationNotification,
            NSWorkspaceDidTerminateApplicationNotification,
            NSWorkspaceActiveSpaceDidChangeNotification,
        )
    };
    let tokens = [
        subscribe(&center, activated, &activation),
        subscribe(&center, terminated, &termination),
        subscribe(&center, moved, &desktop),
    ];
    let observer = FocusObserver {
        center,
        tokens,
        callbacks,
    };
    let initial = Arc::downgrade(&observer.callbacks);
    let seed = move || {
        if let Some(callbacks) = initial.upgrade()
            && let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication()
        {
            report(&app, callbacks.activated);
        }
    };
    if MainThreadMarker::new().is_some() {
        seed();
    } else {
        DispatchQueue::main().exec_async(seed);
    }
    observer
}

fn subscribe(
    center: &NSNotificationCenter,
    name: &NSNotificationName,
    block: &RcBlock<dyn Fn(NonNull<NSNotification>)>,
) -> Token {
    // SAFETY: The copied blocks capture only a Send + Sync weak reference to
    // function pointers and run on the main queue.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(name),
            None,
            Some(&NSOperationQueue::mainQueue()),
            block,
        )
    }
}

/// The application that a notification is about. A later one may have changed
/// frontmostApplication already when several arrive together.
fn subject(note: &NSNotification) -> Option<Retained<NSRunningApplication>> {
    // SAFETY: AppKit exports this immutable dictionary key.
    let key = unsafe { NSWorkspaceApplicationKey };
    note.userInfo()?.objectForKey(key)?.downcast().ok()
}

fn report(app: &NSRunningApplication, callback: fn(i32)) {
    let pid = app.processIdentifier();
    if external(pid, app.activationPolicy()) && !app.isTerminated() {
        callback(pid);
    }
}

/// Menu-bar applications can own ordinary windows too. Only processes that can
/// never become active are left out.
fn external(pid: i32, policy: NSApplicationActivationPolicy) -> bool {
    pid > 0
        && pid.cast_unsigned() != std::process::id()
        && policy != NSApplicationActivationPolicy::Prohibited
}

/// Watches for clicks in other applications until it is dropped.
#[must_use = "dropping the observer stops it"]
pub struct ClickObserver {
    monitor: Retained<AnyObject>,
}

impl Drop for ClickObserver {
    fn drop(&mut self) {
        // SAFETY: AppKit returned this object for the monitor, which is removed
        // only here.
        unsafe { NSEvent::removeMonitor(&self.monitor) };
    }
}

/// Call `clicked` on the main thread whenever a mouse button goes down in
/// another application. Unlike keys, clicks can be watched without a permission.
pub fn observe_clicks(_: MainThreadMarker, clicked: fn()) -> Option<ClickObserver> {
    let buttons =
        NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    let block = RcBlock::new(move |_: NonNull<NSEvent>| clicked());
    let monitor = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(buttons, &block)?;
    Some(ClickObserver { monitor })
}

#[cfg(test)]
mod tests {
    use super::{NSApplicationActivationPolicy as Policy, external};

    #[test]
    fn ignores_background_processes_the_switcher_and_invalid_ids() {
        let own = std::process::id().cast_signed();
        let other = if own == 7 { 8 } else { 7 };
        for policy in [Policy::Regular, Policy::Accessory] {
            assert!(external(other, policy));
            for pid in [-1, 0, own] {
                assert!(!external(pid, policy));
            }
        }
        assert!(!external(other, Policy::Prohibited));
    }
}
