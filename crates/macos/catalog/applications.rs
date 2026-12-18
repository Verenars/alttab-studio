//! Each opening reads only the membership, PIDs and activation policies invalidated
//! by KVO. Window lists, hidden state and permissions are always read separately.

use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadMarker, define_class, msg_send, rc::Retained,
    runtime::AnyObject,
};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_foundation::{
    NSDictionary, NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration,
    NSString, ns_string,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
};

/// One snapshot of a running application. The PID can change independently
/// of membership. Compare retained objects when validating identity.
#[derive(Clone)]
pub struct RegularApp {
    /// Process identifier used to match a WindowServer record.
    pub pid: i32,
    /// Live application instance used for AppKit queries and icon validation.
    pub application: Retained<NSRunningApplication>,
}

impl RegularApp {
    fn snapshot(application: &Retained<NSRunningApplication>) -> Option<Self> {
        let pid = application.processIdentifier();
        (pid > 0).then(|| Self {
            pid,
            application: application.clone(),
        })
    }
}

define_class!(
    // SAFETY: The selector uses the exact Foundation signature. Its only
    // effect on any callback thread is an atomic invalidation.
    #[unsafe(super(NSObject))]
    #[name = "ATSActivationPolicyObserver"]
    #[ivars = AtomicBool]
    struct Observer;

    impl Observer {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn changed(&self, _key: Option<&NSString>, _object: Option<&AnyObject>,
            _change: Option<&NSDictionary>, _context: *mut c_void) {
            self.ivars().store(true, Ordering::Release);
        }
    }
);

struct Watch<T: ClassType<Super = NSObject>, const N: usize> {
    object: Retained<T>,
    observer: Retained<Observer>,
    keys: [&'static NSString; N],
}

impl<T: ClassType<Super = NSObject>, const N: usize> Watch<T, N> {
    fn new(object: Retained<T>, keys: [&'static NSString; N]) -> Self {
        let allocated = Observer::alloc().set_ivars(AtomicBool::new(true));
        // SAFETY: NSObject's designated initializer takes no arguments.
        let observer: Retained<Observer> = unsafe { msg_send![super(allocated), init] };
        for key in keys {
            // SAFETY: All registered keys are documented KVO properties. Watch
            // owns the observer and observed object until the matching removal.
            unsafe {
                object.as_super().addObserver_forKeyPath_options_context(
                    &observer,
                    key,
                    NSKeyValueObservingOptions::empty(),
                    null_mut(),
                );
            }
        }
        Self {
            object,
            observer,
            keys,
        }
    }

    /// Clear before reading so a notification during a read stays pending.
    fn changed(&self) -> bool {
        let flag = self.observer.ivars();
        flag.load(Ordering::Acquire) && flag.swap(false, Ordering::AcqRel)
    }
}

impl<T: ClassType<Super = NSObject>, const N: usize> Drop for Watch<T, N> {
    fn drop(&mut self) {
        for key in self.keys {
            // SAFETY: Called once per registration with the original observer,
            // key and context, while both objects are still retained.
            unsafe {
                self.object.as_super().removeObserver_forKeyPath_context(
                    &self.observer,
                    key,
                    null_mut(),
                )
            };
        }
    }
}

struct Application {
    watch: Watch<NSRunningApplication, 2>,
    regular: Option<RegularApp>,
}

struct Catalog {
    workspace: Watch<NSWorkspace, 1>,
    applications: Vec<Application>,
}

impl Catalog {
    fn new() -> Self {
        Self {
            workspace: Watch::new(
                NSWorkspace::sharedWorkspace(),
                [ns_string!("runningApplications")],
            ),
            applications: Vec::new(),
        }
    }

    fn refresh_membership(&mut self) {
        let mut previous: HashMap<_, _> = self
            .applications
            .drain(..)
            .map(|app| (Retained::as_ptr(&app.watch.object).addr(), app))
            .collect();
        let apps = self.workspace.object.runningApplications();
        for i in 0..apps.count() {
            let app = apps.objectAtIndex(i);
            // Previous objects remain retained throughout the diff. An
            // unrelated new process can never match on a recycled PID.
            let key = Retained::as_ptr(&app).addr();
            self.applications
                .push(previous.remove(&key).unwrap_or_else(|| Application {
                    watch: Watch::new(
                        app,
                        [
                            ns_string!("activationPolicy"),
                            ns_string!("processIdentifier"),
                        ],
                    ),
                    regular: None,
                }));
        }
        // Dropping leftover watches unsubscribes only the removed objects.
    }

    fn snapshot(&mut self) -> Vec<RegularApp> {
        if self.workspace.changed() {
            self.refresh_membership();
        }
        let mut regular = Vec::new();
        for app in &mut self.applications {
            if app.watch.changed() {
                app.regular = if app.watch.object.activationPolicy()
                    == NSApplicationActivationPolicy::Regular
                {
                    RegularApp::snapshot(&app.watch.object)
                } else {
                    None
                };
            }
            if let Some(item) = &app.regular {
                regular.push(item.clone());
            }
        }
        regular
    }
}

thread_local! {
    static CATALOG: RefCell<Catalog> = RefCell::new(Catalog::new());
}

/// Applications in workspace order. Each active subscription tracks the exact
/// application object. Changes cost one atomic store and never trigger polling.
pub fn regular_apps(_: MainThreadMarker) -> Vec<RegularApp> {
    CATALOG.with_borrow_mut(Catalog::snapshot)
}

#[cfg(test)]
mod tests {
    use super::Watch;
    use objc2::{DefinedClass, rc::autoreleasepool};
    use objc2_app_kit::{NSRunningApplication, NSWorkspace};
    use objc2_foundation::{NSObject, NSObjectNSKeyValueObserverNotification, NSString, ns_string};
    use std::sync::atomic::Ordering;

    fn notify(object: &NSObject, key: &NSString) {
        object.willChangeValueForKey(key);
        object.didChangeValueForKey(key);
    }

    #[test]
    fn native_policy_notifications_coalesce_and_stop_on_drop() {
        autoreleasepool(|_| {
            let app = NSRunningApplication::currentApplication();
            let key = ns_string!("activationPolicy");
            let pid = ns_string!("processIdentifier");
            let watch = Watch::new(app.clone(), [key, pid]);
            assert!(watch.changed());
            assert!(!watch.changed());
            notify(&app, key);
            notify(&app, key);
            assert!(watch.changed());
            assert!(!watch.changed());
            notify(&app, pid);
            assert!(watch.changed());
            let observer = watch.observer.clone();
            drop(watch);
            notify(&app, key);
            notify(&app, pid);
            assert!(!observer.ivars().load(Ordering::Acquire));
        });
    }

    #[test]
    fn workspace_change_invalidates_membership_once() {
        autoreleasepool(|_| {
            let workspace = NSWorkspace::sharedWorkspace();
            let key = ns_string!("runningApplications");
            let apps = Watch::new(workspace.clone(), [key]);
            assert!(apps.changed());
            assert!(!apps.changed());
            notify(&workspace, key);
            assert!(apps.changed());
            assert!(!apps.changed());
        });
    }
}
