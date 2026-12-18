//! User-facing prompts and links to System Settings.
use crate::controller::after_update;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSWorkspace};
use objc2_foundation::{NSString, NSURL, ns_string};

pub(crate) fn alert(mtm: MainThreadMarker, title: &str, details: &str) {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(details));
    after_update(move || {
        alert.runModal();
    });
}

pub(crate) fn privacy(pane: &str) {
    let path = format!("x-apple.systempreferences:com.apple.preference.security?Privacy_{pane}");
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&path)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

pub(crate) fn help(mtm: MainThreadMarker) {
    alert(
        mtm,
        concat!("AltTab Studio ", env!("CARGO_PKG_VERSION"), " · Kısayollar"),
        "⌥ Tab ile ilerleyin. ⇧ ekleyerek geri dönün. ⌥ tuşunu bırakınca seçim açılır. Aynı uygulamada ⌥ ` ile geçiş yapın.\n\nPaneli Finder’dan veya menüden açtıysanız ya da arama yapıyorsanız ⌘ kısayollarını kullanın. Klavyeyle geçişte arama kapalıyken ⌥ tuşunu basılı tutarak harf kısayollarını da kullanabilirsiniz.\n\n⌘Q veya ⌥Q    Uygulamadan çık\n⌘W veya ⌥W    Pencereyi kapat\n⌘M veya ⌥M    Küçült veya geri al\n⌃⌘F veya ⌥F    Tam ekranı aç veya kapat\n⌘H veya ⌥H    Gizle veya göster\n⌘F veya ⌥S    Aramaya başla\n\nHer iki görünümde de kartın üzerine gelerek renkli düğmeleri kullanın. Sağ tık menüsünden diğer işlemlere ve Zorla Çık seçeneğine erişebilirsiniz.\n\n⌘ ⌫ aramadan çıkar. Oklarla gezinin. Normal görünümde 1–9 ile seçin. Return seçer, Esc iptal eder.\n\nPencere denetimi için Gizlilik ve Güvenlik → Sistem ve Uygulama Korumasını Geçersiz Kılma bölümünü açın. Önizlemeler için Ekran Kaydı izni gerekir.",
    );
}

pub(crate) fn guide(mtm: MainThreadMarker, app: Option<&str>) {
    let alert = NSAlert::new(mtm);
    let title = app.map_or_else(
        || "Uygulama denetimini ayarla".to_string(),
        |name| format!("{name} pencereleri için izin gerekiyor"),
    );
    alert.setMessageText(&NSString::from_str(&title));
    alert.setInformativeText(ns_string!("Gizlilik ve Güvenlik → Sistem ve Uygulama Korumasını Geçersiz Kılma bölümünü açın.\n\n+ düğmesinden AltTab Studio’yu ekleyin. Uygulama Seç ile yalnızca yönetmek istediğiniz uygulamalara izin verin.\n\nAltTab Studio listede zaten varsa ayrıntılarından uygulamaları seçin. Yeni izinler bir sonraki ⌥ Tab geçişinde kontrol edilir."));
    alert.addButtonWithTitle(ns_string!("Sistem Ayarları’nı Aç"));
    alert.addButtonWithTitle(ns_string!("Vazgeç"));
    after_update(move || {
        if alert.runModal() == NSAlertFirstButtonReturn {
            privacy("Accessibility");
        }
    });
}
