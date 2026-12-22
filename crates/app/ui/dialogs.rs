//! User-facing prompts and links to System Settings.
use crate::controller;
use alttab_macos::hotkeys;
use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSModalResponse, NSPanel, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSDefaultRunLoopMode, NSRunLoop, NSRunLoopMode, NSString, NSURL, ns_string,
};
use std::cell::Cell;

thread_local! {
    static HELP_OPEN: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn alert(mtm: MainThreadMarker, title: &str, details: &str) {
    present(mtm, message(mtm, title, details), |_| ());
}

fn message(mtm: MainThreadMarker, title: &str, details: &str) -> Retained<NSAlert> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(details));
    alert
}

/// Show a modal alert once the event, timer or dispatch block that asked for
/// it has returned. A dialog nested in a main-queue block would hold back
/// activation notices and previews until the user answered. Several requests
/// appear one after another because each waits for the default mode.
pub(crate) fn present(
    mtm: MainThreadMarker,
    alert: Retained<NSAlert>,
    answered: impl FnOnce(NSModalResponse) + 'static,
) {
    // macOS refuses to activate a menu-bar application after a shortcut. Like
    // the switcher itself, let the dialog take the keyboard without activating.
    let window = alert.window();
    if window.downcast_ref::<NSPanel>().is_some() {
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
    }
    let work = move || {
        let response = alert.runModal();
        controller::return_focus(mtm);
        answered(response);
    };
    // SAFETY: AppKit exports this immutable mode name. The marker proves that
    // the main run loop belongs to the current thread.
    unsafe { defer(&NSRunLoop::mainRunLoop(), NSDefaultRunLoopMode, work) };
}

/// Run `work` once, on the next pass of this run loop in the given mode.
///
/// # Safety
///
/// `run_loop` must belong to the calling thread. The work is not sendable.
unsafe fn defer(run_loop: &NSRunLoop, mode: &NSRunLoopMode, work: impl FnOnce() + 'static) {
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            work();
        }
    });
    // SAFETY: The caller runs this loop on the current thread, so the copied
    // block never crosses a thread boundary.
    unsafe { run_loop.performInModes_block(&NSArray::from_slice(&[mode]), &block) };
}

pub(crate) fn privacy(pane: &str) {
    let path = format!("x-apple.systempreferences:com.apple.preference.security?Privacy_{pane}");
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&path)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

pub(crate) fn help(mtm: MainThreadMarker) {
    // The panel can ask again while the text is still on screen.
    if HELP_OPEN.replace(true) {
        return;
    }
    let key = hotkeys::same_app_key(mtm);
    let text = message(
        mtm,
        concat!("AltTab Studio ", env!("CARGO_PKG_VERSION"), " · Kısayollar"),
        &format!(
            "⌥ Tab ile ilerleyin, Tab tuşunu basılı tutarak listeyi hızla gezin. ⇧ ekleyerek geri dönün. ⌥ tuşunu bırakınca seçim açılır. Aynı uygulamada ⌥ {key} ile geçiş yapın.\n\nPaneli Finder’dan veya menüden açtıysanız ya da arama yapıyorsanız ⌘ kısayollarını kullanın. Klavyeyle geçişte arama kapalıyken ⌥ tuşunu basılı tutarak harf kısayollarını da kullanabilirsiniz.\n\n⌘Q veya ⌥Q    Uygulamadan çık\n⌘W veya ⌥W    Pencereyi kapat\n⌘M veya ⌥M    Küçült veya geri al\n⌃⌘F veya ⌥F    Tam ekranı aç veya kapat\n⌘H veya ⌥H    Gizle veya göster\n⌘F veya ⌥S    Aramaya başla (⌥ tuşunu bırakıp yazabilirsiniz)\n\nÇıkma, kapatma, küçültme ve gizleme paneli açık bırakır. Ardından hiçbir kart seçili kalmaz. Tab sıradaki karta geçer, ⌥ tuşunu bırakmak paneli kapatır.\n\nHer iki görünümde de kartın üzerine gelerek renkli düğmeleri kullanın. Sağ tık menüsünden diğer işlemlere ve Zorla Çık seçeneğine erişebilirsiniz. Oklu kare, pencerenin başka bir masaüstünde veya tam ekranda olduğunu gösterir.\n\n⌘ ⌫ aramadan çıkar. Oklarla gezinin. Normal görünümde 1–9 ile seçin. Return seçer, Esc iptal eder.\n\nPencere denetimi için Gizlilik ve Güvenlik → Sistem ve Uygulama Korumasını Geçersiz Kılma bölümünü açın. Önizlemeler için Ekran Kaydı izni gerekir."
        ),
    );
    present(mtm, text, |_| HELP_OPEN.set(false));
}

pub(crate) fn guide(mtm: MainThreadMarker, app: Option<&str>) {
    let title = app.map_or_else(
        || "Uygulama denetimini ayarla".to_string(),
        |name| format!("{name} pencereleri için izin gerekiyor"),
    );
    let details = "Gizlilik ve Güvenlik → Sistem ve Uygulama Korumasını Geçersiz Kılma bölümünü açın.\n\n+ düğmesinden AltTab Studio’yu ekleyin. Uygulama Seç ile yalnızca yönetmek istediğiniz uygulamalara izin verin.\n\nAltTab Studio listede zaten varsa ayrıntılarından uygulamaları seçin. Yeni izinler bir sonraki ⌥ Tab geçişinde kontrol edilir.";
    let alert = message(mtm, &title, details);
    alert.addButtonWithTitle(ns_string!("Sistem Ayarları’nı Aç"));
    alert.addButtonWithTitle(ns_string!("Vazgeç"));
    present(mtm, alert, |response| {
        if response == NSAlertFirstButtonReturn {
            privacy("Accessibility");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::{NSDate, NSRunLoopCommonModes};
    use std::rc::Rc;

    #[test]
    fn deferred_work_waits_for_its_mode_and_runs_once() {
        let run_loop = NSRunLoop::currentRunLoop();
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let modal = ns_string!("local.test.modal");
        let spin = |mode| {
            for _ in 0..3 {
                run_loop.runMode_beforeDate(mode, &NSDate::now());
            }
        };
        // SAFETY: This test thread owns the current run loop. Foundation
        // exports both immutable mode names.
        unsafe {
            defer(&run_loop, NSDefaultRunLoopMode, move || {
                counter.set(counter.get() + 1);
            });
            // Keep both modes alive without a real input source.
            let idle = RcBlock::new(|_| ());
            let timer =
                objc2_foundation::NSTimer::timerWithTimeInterval_repeats_block(60., true, &idle);
            run_loop.addTimer_forMode(&timer, NSRunLoopCommonModes);
            run_loop.addTimer_forMode(&timer, modal);
            assert_eq!(count.get(), 0);
            spin(modal);
            assert_eq!(count.get(), 0);
            spin(NSDefaultRunLoopMode);
            assert_eq!(count.get(), 1);
            spin(NSDefaultRunLoopMode);
            timer.invalidate();
        }
        assert_eq!(count.get(), 1);
    }
}
