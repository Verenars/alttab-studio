//! Composition root of the menu-bar application. AppKit runs on the main thread.
mod controller;
mod keys;
mod lifecycle;
mod session;
mod timing;
mod ui;

use alttab_macos::focus;
use objc2::{MainThreadMarker, rc::autoreleasepool};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

fn main() -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("Ana uygulama iş parçacığı bulunamadı.")?;
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|s| s == "--diagnose") {
        return autoreleasepool(|_| controller::diagnose());
    }
    let app = autoreleasepool(|_| {
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let show = args.iter().any(|s| s == "--show");
        let trace = args.iter().any(|s| s == "--trace");
        controller::start(mtm, show, trace)?;
        Ok::<_, String>(app)
    })?;
    let _delegate = lifecycle::install(&app);
    let _observer = focus::observe(focus::Callbacks {
        activated: controller::activated,
        terminated: controller::terminated,
        desktop_changed: controller::desktop_changed,
    });
    app.run();
    Ok(())
}
