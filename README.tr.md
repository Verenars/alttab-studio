<p align="center">
  <img src="docs/icon.png" width="108" alt="AltTab Studio simgesi">
</p>

<h1 align="center">AltTab Studio</h1>

<p align="center">Apple silicon · macOS 27.3+ · Rust 2024 · MIT</p>
<p align="center">
  <a href="README.md">English</a> ·
  <a href="docs/performance.md">Performans ölçümleri</a> ·
  <a href="CHANGELOG.md">Sürüm notları</a>
</p>

AltTab Studio, macOS menü çubuğunda çalışan Türkçe bir pencere değiştiricisidir. **⌥ Option** tuşunu basılı tutup **Tab** ile pencereler arasında gezin. Option tuşunu bıraktığınızda seçtiğiniz pencere açılır. Küçültülmüş pencereler varsayılan olarak listede kalır.

## Kurulum

Apple silicon işlemcili bir Mac, macOS 27.3 veya üzeri, en az macOS 27.3 SDK içeren Xcode ya da Command Line Tools ve [kararlı Rust](https://rustup.rs/) 1.100 veya üzeri gerekir. Kaynak arşivini açın ya da depoyu klonlayın. Terminalde proje kökünden çalıştırın.

```sh
xcrun --sdk macosx --show-sdk-version
cargo app-package
open dist
```

1. Çalışan bir AltTab Studio kopyası varsa menüden çıkın. Finder’da `dist` içindeki **AltTab Studio.app** dosyasını **Uygulamalar** klasörüne sürükleyin.
2. Kurulu kopyayı açın. Menü çubuğunda üst üste iki dikdörtgen simgesi görünür. Dock simgesi yoktur.
3. Menüden aşağıda açıklanan izinleri ayarlayın. Paneli ⌥ Tab ile veya uygulamayı Finder’dan tekrar açarak deneyin.

Paketleyici varsayılan olarak yerel kullanım için geçici bir imza oluşturur. Apple hesabı veya sertifika gerekmez. `target-cpu=native` kullanıldığı için uygulamayı çalıştıracağınız Mac’te derleyin. Depoda hazır uygulama paketi veya noter onaylı kurulum dosyası bulunmuyor.

## Kullanım

⌥ Tab ile paneli açın. ⌥ tuşunu basılı tutup imleci bir kartın üzerine getirin. **Normal ve kompakt görünümde** soldan sağa mor düğme uygulamadan çıkar, kırmızı yalnızca o pencereyi kapatır, sarı küçültür veya geri getirir, yeşil tam ekranı değiştirir. Penceresi olmayan uygulamalarda yalnızca uygun uygulama işlemleri gösterilir. Mor düğme uygulamanın kendi kaydetme uyarılarını korur. Sadece klavyeyle geçiş yaparken farenin konumu geçiş sırasını etkilemez.

Düğme sırası ve harf kısayolları için [AltTab’ın kart davranışı](https://github.com/lwouis/alt-tab-macos/blob/HEAD/src/switcher/main-window/TileOverView.swift) ve [varsayılan kısayolları](https://github.com/lwouis/alt-tab-macos/blob/HEAD/src/preferences/Preferences.swift) örnek alınmıştır. Uygulama ve kontroller Rust ile yazılmıştır.

| Tuş veya hareket | Sonuç |
| --- | --- |
| ⌥ Tab | Önceki pencereye geçer. ⌥ basılıyken Tab ile ilerler. |
| ⌥ ⇧ Tab | Ters yönde ilerler. |
| ⌥ ve ters tırnak | Aynı uygulamanın pencerelerinde dolaşır. Fiziksel tuş konumu klavyeye göre değişebilir. |
| ⌥ tuşunu bırakma, Return veya karta tıklama | Seçimi açar. |
| Esc | Seçimi iptal eder. |
| Oklar, Home, End, Page Up, Page Down, kaydırma | Pencereler ve sayfalar arasında gezinir. |
| ⌥ S veya ⌘ F, ardından yazma | Uygulama adı veya pencere başlığıyla arar. Eylem harflerini ve sayıları arama metni olarak girer. ⌘ ⌫ aramayı temizler ve arama modundan çıkar. |
| 1–9 | Normal görünümde, arama kapalıyken sayfadaki kartı seçer. |
| ⌥ W veya ⌘ W | Kırmızı düğme ile aynı şekilde tek pencereyi kapatır. |
| ⌥ M veya ⌘ M | Sarı düğmeyle küçültür veya geri alır. |
| ⌥ F veya ⌃ ⌘ F | Uygulama destekliyorsa yeşil düğmeyle tam ekran durumunu değiştirir. |
| ⌘ Z | Uygulamanın pencere büyütme düğmesini çalıştırır. |
| ⌥ H veya ⌘ H | Uygulamayı gizler veya gösterir. |
| ⌥ Q veya ⌘ Q | Seçilen uygulamaya normal çıkış isteği gönderir. |
| Sağ tık veya Control ile tıklama | Kartın işlem menüsünü açar. Zorla çıkış ayrıca onay ister ve kaydedilmemiş verileri kaybettirebilir. |
| F1 veya ⌘ / | Kısayolları gösterir. |

Pencere işlemlerinin kısayolları yalnızca panel açıkken geçerlidir. **Paneli Finder’dan veya menü çubuğundan açtıysanız ya da arama yapıyorsanız ⌘ kısayollarını kullanın.** Paneli ⌥ Tab veya ⌥ + ters tırnak ile açtığınızda, arama kapalıyken ⌥ tuşunu basılı tutarak harf kısayollarını da kullanabilirsiniz.

Aramaya Q, W, M, F, H veya S ile başlamak için önce ⌥ S veya ⌘ F kullanın. Son harfi silince arama açık kalır. Türkçe karakterleri sadeleştirerek de arayabilirsiniz. Örneğin “isigi” ile “Işığı” eşleşir. Menüden açılan panelde doğrudan yazabilirsiniz. Kompakt görünüm önizlemelere ara verir ve normal görünüme dönüldüğünde önceki tercihi korur. Her kartın düğmeleri, başka bir kart seçili olsa bile tıkladığınız karta uygulanır. Finder ve arka plan süreçlerine uygulamadan çıkma komutu gönderilmez. Birden fazla pencerenin başlığı ve konumu aynıysa uygulama güvenli biçimde ayırt edemediği pencereyi kapatmaz.

### Menü çubuğu

- **Kompakt görünüm** önizlemeleri durdurur. Aynı uygulamanın birden çok belgesi aynı sayfadaysa pencere başlıkları gösterilir. Kartın üzerine gelince geçerli işlemler görünür.
- **Saydamlığı azalt** düz bir arka plan kullanır. macOS’te saydamlığı azaltma açıksa uygulama buna otomatik uyar.
- **Pencere filtreleri** ile imlecin bulunduğu ekranı, uygulama gruplamasını, küçültülmüş pencereleri, gizli uygulamaları ve penceresiz uygulamaları ayarlayabilirsiniz. Son üçü varsayılan olarak açıktır. Gruplamada her uygulama için tek kart bulunur. Tek pencereye yönelik işlemler için gruplamayı kapatın.
- **Aynı uygulamada geçiş** açıkken ⌥ ve ters tırnak yalnızca öndeki uygulamanın belgelerini gösterir. ⇧ ekleyerek ters yönde geçebilirsiniz.
- Kısayol başka bir uygulama tarafından kullanılıyorsa menüden paneli açabilirsiniz. Çakışma giderilince **⌥ Tab kullanılamıyor · Yeniden dene** ile kısayolu yeniden kaydedin.
- **Oturum açıldığında başlat** ayarını değiştirdiğinizde macOS ayrıca onay isteyebilir.

### Deneme pencereleri

Görüntüler iki geçici AppKit penceresiyle alınmıştır. İmlecin bulunduğu kartın düğmeleri açıktır. Ekran görüntüsü yalnızca paneli içerdiği için masaüstü arka planı görünmez.

![Normal görünümde iki test penceresinin önizlemesi](docs/normal.png)

![Kompakt görünümde küçültülmüş B penceresi ve geri yükleme düğmesi](docs/compact.png)

![Saydamlığı azaltılmış kompakt görünümde dört işlem düğmesi](docs/solid.png)

## macOS 27.3 izinleri

1. **Sistem Ayarları → Gizlilik ve Güvenlik → Sistem ve Uygulama Korumasını Geçersiz Kılma** bölümünü açın. AltTab Studio menüsündeki **macOS izinleri → Uygulama denetimi** komutu da bu bölüme götürür.
2. **+** ile kurulu AltTab Studio kopyasını seçin. Gerekirse dosya seçicide ⇧ ⌘ G ile `/Applications/AltTab Studio.app` yolunu girin. Zaten listeleniyorsa ayrıntılarını açın.
3. **Uygulama Seç** ile yalnızca pencerelerini yönetmek istediğiniz uygulamaları belirleyin. Sistem **Önce Sor** seçeneği sunarsa erişim için ek bir istem çıkabilir. [Apple’ın izin kapsamı açıklaması](https://support.apple.com/en-us/149699) bu iznin hangi denetimleri sağladığını anlatır.
4. Küçük resimler için menüden **macOS izinleri → Ekran kaydı izni…** bölümünü açın ve **Pencere önizlemeleri** seçeneğini etkinleştirin. macOS yeniden başlatma isterse AltTab Studio’yu kapatıp açın.

Denetim izni olmayan süreçler için tek bir uygulama kartı gösterilir. Pencerelerin her biri için ayrı kart ve kesin geri yükleme, hedef uygulamaya erişim gerektirir. Varsayılan olarak küçültülmüş pencereler dahildir. Penceresi görünmeyen uygulamalar Dock’taki gibi yeniden açılabilir. Bu durumda hangi pencerenin açılacağına hedef uygulama karar verir. **Yalnızca imlecin bulunduğu ekran** açıkken konumu bilinmeyen arka plan uygulamaları listeden çıkar. Görünür pencereler geçerli masaüstünden alınır. Panel dışında aynı uygulama içindeki belge geçişlerinde sistemin pencere sırası ve son bilinen seçimler kullanılır.

## Kaynak kullanımı

- 1.4.1’de pencere kimliklerinin eşleştirilmesi büyük listelerde geçici 512 baytlık bir dizinden yararlanır. Süreç ile pencere kimlikleri doğrulanır. Küçültülmüş belgelerde ve kimlik çakışmalarında normal arama kuralları geçerlidir.
- Normal başlangıçta en fazla sekiz uygulama simgesi önceden hazırlanır. Bu işlem tek seferliktir. İlk panel isteği kalan simge hazırlığını durdurur. macOS bildirimleriyle çalışan uygulamalardaki değişiklikler izlenir. Süreç kimliği veya etkinleştirme politikası değiştiğinde ilgili kayıt yenilenir. Pencere listesi ve izinler her açılışta yeniden okunur.
- Panelin saydamlık ayarı değişmemişse pencere listesi okunurken panel klavye odağını alır. Yeni kartlar hazır olduğunda görünür. Liste için bekleme bütçesi 180 ms’dir. Geç sonuçlar yeni bir geçişe karışmaz.
- Panel yeniden açıldığında önce öne getirilir ve hemen klavye odağını alır. Kapanışta pencere ekran sırasından çıkarılır. Kartlardaki belge başlıkları, arama metni, uygulama adları ve görseller silinir. Boş alanların yerleşimi ile sabit sıra numaraları korunur.
- Başlangıçta altı boş kart hazırlanır. Panelin konumu, boyutu ve kart sayısı geçiş sırasında yeniden hesaplanır. Uygulama menü çubuğunda başlatılırken kendi panel numarasıyla arka planda bir kez Core Graphics sorgusu yapar. Bu sorgu ekran görüntüsü almaz, sonucu saklamaz ve `--show` ile hemen açılışta çalışmaz.
- Panel kapalıyken etkin uygulama değişiklikleri NSWorkspace bildirimlerinden alınır. Pencere taraması, klavye sorgulama zamanlayıcısı veya ekran akışı çalışmaz. Global kısayollar sisteme kaydedilir.
- Geçiş sırasında tuş bırakma olayı işlenir. Olayı kaçırmamak için yalnızca ⌥ basılıyken 16 ms aralıklı yedek kontrol yapılır.
- Önizlemeler açıksa ScreenCaptureKit görünür sayfada pencere başına bir kare alır. Aynı anda en fazla bir pencere listesi sorgusu ve iki görüntü isteği yürür. Önceki panelden kalan istekler de bu sınıra dahildir. Arama sonuçları daraldığında görünür kalan kartların istekleri devam eder. Pencerenin oranı korunur. 1× ekranda en fazla 194 × 100, 2× ekranda en fazla 388 × 200 piksel istenir. Panel kapanınca görseller bırakılır. Uygulama bunları diske yazmaz veya ağ üzerinden göndermez.
- Aynı sayfada gezinirken seçim vurgusu eski ve yeni kartla sınırlıdır. Gerektiğinde sayaç veya başlık da güncellenir. En fazla 16 uygulama simgesi saklanır. 20 saniyeden eski bir simgeye tekrar ihtiyaç duyulursa uygulamanın kimliği doğrulanır, mevcut simge hemen gösterilir ve panel kapanınca yenilenir.
- Geçiş geçmişi yalnızca bellekte en fazla 48 kayıt tutar. Pencere başlıkları geçmişe düz metin olarak yazılmaz.
- Uygulama kaynakları ve paketleme araçları Rust’tır. [objc2-app-kit](https://docs.rs/objc2-app-kit/0.3.2/objc2_app_kit/) üzerinden yerel arayüz bileşenleri kullanılır. AppKit, Core Graphics, Accessibility, ScreenCaptureKit ve ServiceManagement işletim sistemine erişmek için gereklidir. Rust bağlayıcılarında bulunmayan Carbon kısayol işlevleri ve 27.3 izin sabitleri için dar FFI kullanılır. Projede C, Swift, Objective-C kaynağı veya `-sys` bağımlılığı yoktur.

## Proje yapısı

Kök [Cargo.toml](Cargo.toml) sürümü, bağımlılık sürümlerini, release profilini ve denetim kurallarını yönetir. Dört paket tek bir `Cargo.lock` kullanır. Paketlerin giriş dosyaları kendi dizinlerindeki manifestte belirtilir.

| Paket | Görev | Proje içi bağımlılıklar |
| --- | --- | --- |
| [alttab-core](crates/core/lib.rs) | Pencere modeli, arama, sıralama, ekran eşleme ve seçim | Yok |
| [alttab-macos](crates/macos/lib.rs) | Pencere listesi, erişim, odak, kısayollar, tercihler ve önizleme | `core` |
| [alttab-studio](crates/app/main.rs) | Uygulama yaşam döngüsü, geçiş oturumu ve AppKit arayüzü | `core`, `macos` |
| [alttab-tools](crates/tools/Cargo.toml) | Performans ölçümü, simge üretimi ve imzalı paket hazırlama | `core` |

Seçim ve arama davranışı için [Deck](crates/core/deck.rs), görünür pencere kuralları için [oturum politikası](crates/app/session/candidates.rs), komut yönlendirmesi için [denetleyici](crates/app/controller.rs), kart ve panel görünümü için [arayüz modülleri](crates/app/ui.rs) başlangıç noktalarıdır. Çekirdek ve araçlar `unsafe` kullanımını derleme sırasında reddeder. İki kütüphanenin dışa açtığı API belgelenmek zorundadır.

## Derleme ve doğrulama

1.4.2 sürümü Rust 1.100.1, edition 2024 ve macOS SDK 27.3 ile denendi. GitHub Actions, hata ayıklama ve sürüm testlerinin tamamını çalıştırır. Uygulamanın minimum macOS sürümünü ve paket imzasını ayrıca doğrular. `.cargo/config.toml` derleyicide `target-cpu=native` kullanır. Çıktıyı başka işlemciler için yeniden derleyin.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked --release
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --locked --no-deps
cargo bench-core
cargo app-package
codesign --verify --strict --verbose=2 "dist/AltTab Studio.app"
```

`cargo test -p alttab-core --locked` yalnızca platformdan bağımsız çekirdeği sınar. `cargo bench-core` aynı çekirdeği 12, 48 ve 192 yapay pencereyle çalıştırır. Simgeyi yeniden üretmek gerektiğinde `cargo app-icon` komutu `assets/AltTab.icns` dosyasını yeniler. Geliştirme için uygulamayı `cargo studio` ile açın. Tanı için `cargo studio --release -- --diagnose` kullanın.

Paketleyici yalnızca uygulamayı release profilinde derler, `assets/Info.plist` şablonuna çalışma alanı sürümünü yazar ve `dist/AltTab Studio.app` üretir. Paketleyici yalnızca geçici (ad hoc) imza kullanır. İmza değişince macOS izinlerin yeniden verilmesini isteyebilir. Güncelleme öncesi çalışan kopyayı menüden kapatın. İki kopyayı aynı anda başlatmak global kısayol çakışmasına yol açar.

Kurulu paketin izinlerini ve pencere listesi sürelerini kendi işlem kimliğiyle ölçmek için aşağıdaki komutları çalıştırın. Terminalden doğrudan açılan ikili farklı izinler devralabilir.

```sh
report="$(mktemp)"
open -g -W -n --stdout "$report" "/Applications/AltTab Studio.app" --args --diagnose
cat "$report"
rm "$report"
```

`ax=None`, `ax=Selected` ve `ax=All` sırasıyla erişimin bulunmadığını, seçili uygulamalara verildiğini veya tüm uygulamaları kapsadığını belirtir. `window_list_us` 100 WindowServer listeleme örneğini ölçer. Bu değer uçtan uca ekran gecikmesini ölçmez.


## Lisans ve katkı

Proje [MIT Lisansı](LICENSE) ile sunuluyor. Bağımlılıklar ve tasarım esin kaynakları [THIRD_PARTY.md](THIRD_PARTY.md) dosyasında listeleniyor. Hata bildirirken gerçek pencere başlıklarını ve kişisel bilgileri çıkartın. [Katkı rehberi](CONTRIBUTING.md) · [Güvenlik ve gizlilik](SECURITY.md)
