//! Finder sends a reopen event to a running menu-bar app. Showing our existing
//! panel here gives that action a visible result without registering a second
//! set of shortcuts or activating a second application instance.
use crate::{controller, ui::menu::Command};
use objc2::{MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{NSApplication, NSApplicationDelegate};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol};

define_class!(
    // SAFETY: AppKit retains no custom Rust ivars in this NSObject subclass.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ATSDelegate"]
    pub(crate) struct Delegate;

    // SAFETY: The superclass already implements NSObjectProtocol.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: Both methods use AppKit's delegate signatures on the main thread.
    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _: &NSApplication, _: bool) -> bool {
            dispatch2::DispatchQueue::main().exec_async(|| controller::command(Command::Open));
            false
        }

        #[unsafe(method(applicationDidBecomeActive:))]
        fn became_active(&self, _: &NSNotification) {
            // LaunchServices can activate us after the nonactivating panel
            // was ordered. Recheck focus once the activation has completed.
            dispatch2::DispatchQueue::main().exec_async(controller::ensure_panel_focus);
        }

        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn displays_changed(&self, _: &NSNotification) {
            // The old card coordinates must never target a different display.
            controller::lost_focus();
        }
    }
);

pub(crate) fn install(app: &NSApplication) -> Retained<Delegate> {
    // SAFETY: Delegate inherits NSObject's standard init and has no ivars.
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(app.mtm()), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    delegate
}
