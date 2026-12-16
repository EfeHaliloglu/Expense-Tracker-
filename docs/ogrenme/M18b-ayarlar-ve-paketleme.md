# M18b — Ayarlar, komut paleti, erişilebilirlik ve paketleme

## 1. Bu aşamada ne yaptık?
Masaüstü uygulaması günlük kullanıma hazır:

- **Ayarlar ekranı (`7`):**
  - tema seçimi (açık / koyu / sistem; küçük önizlemelerle)
  - bütün klavye kısayollarının listesi (`?`)
  - kur güncelleme
  - Telegram bildirimlerinin ayarlı olup olmadığı (anahtar gösterilmeden)
  - uygulamanın okuduğu dosyaların yolları ve "Klasörü aç"
- **Koyu tema:** her ekranda çalışıyor; "Sistem" seçiliyse Windows'un ayarı değişince uygulama da
  değişiyor.
- **Komut paleti (`Ctrl+K`):** uygulamanın her eylemi adıyla aranıp çalıştırılıyor.
- **Masaüstü ikilisi:** `walleteria.exe` çift tıklamayla konsol penceresi olmadan açılıyor, Gezgin'de
  kendi ikonuyla görünüyor. Açılamazsa nedeni bir ileti kutusunda yazıyor.

## 2. Kodu okuma sırası
1. `crates/cuzdan-gui/src/settings.rs`: `ThemeChoice`, `parse` / `with_theme`. `toml_edit` ile
   yorum koruma M18a'daki gibi; iki `[DIKKAT]` aynı tuzakların küçük hâli.
2. `crates/cuzdan-gui/src/files.rs`: `replace_file` (M18a'dan taşındı) ve `open_folder`.
   `#[cfg(target_os = ...)]` için `[OGREN]` burada.
3. `crates/cuzdan-gui/src/theme.rs`:
   - `LIGHT_THEME` / `DARK_THEME` ve `iced_theme`: iced'in kendi teması da aynı paletten.
   - `input`: odak göstergesi.
   - Testlerdeki `luminance` / `contrast`: WCAG denetimi.
4. `crates/cuzdan-gui/src/state.rs`:
   - `State::is_dark`.
   - `handle`'ın başı: palet açıkken oklar, `Enter` ve `Esc` ona gider.
   - `update_commands`: komutun mesajı aynı `handle`'a geri verilir.
   - Testler `// --- Tema ve komut paleti (M18b) ---` altında.
5. `crates/cuzdan-gui/src/commands.rs`: `Command`, `search`, `CommandPalette`, `update`, `SHORTCUTS`.
6. `crates/cuzdan-gui/src/app.rs`:
   - `boot`'ta `system::theme()`, `subscription`'da `theme_changes` ve `event::listen_with`.
   - `captured_escape` (`[DIKKAT]`), `App::theme`, `show_startup_error`.
7. `crates/cuzdan-gui/src/view.rs` (`view`: kök hep `stack`, `[DIKKAT]`), sonra `view/commands.rs`
   (`overlay`) ve `view/settings.rs`.
8. `crates/cuzdan-gui/src/icon.rs`: `ico` ve `bmp_image` (ikili dosya biçimi yazmak, `as_chunks`).
9. `crates/cuzdan-cli/src/lib.rs` (bir paket, birden çok hedef), `desktop.rs` (`GuiArgs`, `run_gui`),
   `setup.rs`, `src/bin/walleteria.rs` (`windows_subsystem`, `describe`), `build.rs`,
   `walleteria.rc`.

## 3. Tasarım kararları
- **İki ikili, tek paket:** `cuzdan` konsol programı kalır, `walleteria` konsolsuz açılır. Ayrıntı:
  [ADR 0027](../kararlar/0027-masaustu-ikilisi-ve-arayuz-ayarlari.md).
- **Tema `arayuz.toml`'da:** veritabanında değil, öteki ayarların yanında. Elle düzenlenebilir,
  `toml_edit` ile yorumlar korunur (ADR 0027).
- **Kısayol listesi tek kaynak:** `commands::SHORTCUTS` hem Ayarlar ekranında hem testte kullanılıyor.
  `every_listed_shortcut_is_mapped` testi, listedeki her tek tuşun `map_key`'de bir mesaja çıktığını
  denetler.
- **Komut paleti erişilebilirliğin bir parçası:** iced 0.14'te düğmeler klavye odağı almıyor; `Tab`
  yalnızca giriş kutularını geziyor. Klavyeyle her eyleme ulaşmanın yolu `Ctrl+K`.
- **Erişilebilirlik denetimi test olarak:**
  - Metin renkleri her iki temada, kullanıldıkları her zemine karşı ≥ 4,5:1.
  - Grafik işaretleri ve odak halkası ≥ 3:1.
  - Odaktaki kutunun kenarı 2 px: renk tek ipucu olmasın.
  - Seçili tema kartı da kalın kenar ve "seçili" yazısıyla ayrışıyor.
- **Yer tutucu ekran kalktı:** M13'ten beri "bu ekran MXX'te yapılacak" diyen ekran artık yok; her
  ekran yapıldı.

### Yeni crate
- **`embed-resource`** (yalnızca derleme bağımlılığı): `.rc` kaynak dosyasını Windows'un kaynak
  derleyicisiyle derleyip bağlayıcıya verir; başka işletim sistemlerinde hiçbir şey yapmaz.
  Alternatifler:
  - `winresource` / `winres`: aynı iş, ama kendi kaynak dosyalarını üretir ve daha çok ayar ister.
  - Elle `rc.exe` çağırmak: SDK yolunu bulmak ve MinGW/MSVC farkını çözmek bizim işimiz olurdu.
  - İkonu hiç gömmemek: pencere ve görev çubuğu ikonu zaten çalışma zamanında geliyor (M14).
    `.exe` Gezgin'de ve masaüstü kısayolunda yine genel ikonla görünürdü.
- **`toml_edit`** artık `cuzdan-gui`'de de var (aynı sürüm, M18a'da çekirdeğe gelmişti).

`.ico` dosyası her derlemede üretilmiyor. `cargo run -p cuzdan-gui --example ikon` ile bir kez üretilip
commit'leniyor. Derleme betiği SVG çiziciyi (resvg) ikinci kez, betik için derlemesin diye.
`the_committed_ico_matches_the_generated_layout` testi SVG değişip dosya unutulursa kırmızı yanar.

### Ekran denemesi (sentetik veritabanı, karalama klasöründeki ayar dosyaları)
- **Tema:** `tema = "koyu"` ile açılış koyu. Özet, İşlemler, Bütçe ve kenar çubuğu tutarlı. Grafikler
  tema değişince yeniden çiziliyor (`caches.clear`).
- **Komut paleti:**
  - `Ctrl+K` açtı, "tema" yazınca üç komut kaldı.
  - `↑` baştan sona sardı. Seçim `Enter` ile çalıştı: ekran anında açık temaya geçti, dosyaya
    `tema = "acik"` yazıldı.
  - `Esc` paleti kapattı, alttaki İşlemler tablosu yerinde kaldı.
- **Ayarlar ekranı:** beş bölüm de görünüyor. "Klasörü aç" ekranda denenmedi: Gezgin kullanıcının
  masaüstünde açılırdı. Yalnızca derleniyor ve `open_folder`'ın klasör açma kısmı yazıldı.
- **Release `walleteria.exe`:**
  - Exe başlığındaki alt sistem 2 (GUI). `cuzdan.exe` 3 (konsol) kaldı, debug `walleteria.exe` 3.
  - Açılınca hiçbir `conhost.exe` çocuk süreci yok; Gezgin ikonu Walleteria.
- **Bozuk kural dosyasıyla açılış:** ileti kutusu "kural dosyası geçersiz: TOML parse error at line 2"
  diyor. İlk denemede ayrıştırma hatası iki kez yazıyordu (aşağıda).
- **Test aracı notu:** `PostMessage` ile gönderilen ok tuşu "genişletilmiş tuş" bayrağı olmadan
  numara tuşu sanıldı. Pencere büyüdü, ayrıntı paneli açıldı. Bayrak eklenince (`key3.ps1`)
  doğru çalıştı. Fare tekerleği iletileri iced'e ulaşmadı; Ayarlar'ın alt kısmı pencere uzatılarak
  görüldü.

## 4. Derleyici günlüğü

**E0769: tuple variant `Command::Gui` written as struct variant**
```text
701 |             Command::Gui {
    |             ^^^^^^^^^^^^^ help: use the tuple variant pattern syntax instead
```
- **Neden:** `Gui { budget, rules, .. }` alanlı varyantı `Gui(GuiArgs)` oldu (bayraklar ortak bir
  `Args` struct'ında). Testteki desen eski biçimdeydi.
- **Çözüm:** `Command::Gui(args) => { assert_eq!(args.budget, ..) }`.
- **Ne öğretiyor:** varyantın biçimi (birim, demet, struct) desenin biçimini belirler; derleyici
  hangisine çevrileceğini de söylüyor.

**E0027: pattern does not mention field `interface`**
- **Neden:** `--arayuz` bayrağı eklenince struct varyantına yeni bir alan geldi; testteki desen
  alanları tek tek sayıyordu.
- **Ne öğretiyor:** struct deseni de `match` gibi kapsamlıdır. Bir alanı bilerek atlamak için `..`
  yazılır; yazılmadıysa derleyici yeni alanı görmezden gelmeye izin vermez. Bu yüzden testler
  bayrağın varsayılanını da denetler hâle geldi.

**E0433: cannot find module or crate `fs` in this scope** (testlerde)
- **Neden:** `replace_file` `budget.rs`'ten `files.rs`'e taşınınca `use std::fs;` da gitti. Test
  modülü `use super::*;` ile onu dolaylı olarak alıyordu.
- **Çözüm:** test modülüne kendi `use std::fs;`'i.
- **Ne öğretiyor:** `use super::*` üst modülün içe aktardıklarını da getirir (glob). Kolaydır, ama
  üst modül değişince testin neye dayandığı görünmez olur.

**clippy::chunks_exact_to_as_chunks**
```text
119 |         for pixel in row.chunks_exact(4) {
    |                          ^^^^^^^^^^^^^^^ help: consider using `as_chunks` instead
```
- **Neden:** parça boyutu sabit (4 bayt = bir piksel). `chunks_exact(4)` her parçayı boyutu
  çalışma zamanında belli olan bir dilim (`&[u8]`) olarak verir; `pixel[2]` sınır denetimi ister.
- **Çözüm:** `as_chunks::<4>()` `&[[u8; 4]]` verir: `for [red, green, blue, alpha] in ..` diye
  desenle açılır.
- **Ne öğretiyor:** boyutu tipe taşımak (const generic) hem okunurluk hem güvenlik kazandırır.

### Testlerin ve denemenin yakaladıkları
- `the_open_palette_takes_arrows_enter_and_escape` ilk yazıldığında yanlış komut bekliyordu: "ayar"
  yalnızca bir komuta uyuyordu ("kısayolları" içinde "ayar" yok). Seçim sarmalayıp 0'da kaldı.
  Testin varsayımı düzeltildi.
- Yalnızca yorum içeren bir `arayuz.toml`'a tema yazılınca yorum anahtarın ALTINA düştü. M18a'daki
  tuzağın aynısı: yorumlar belgenin `trailing` kısmındadır. Önceki taşındı.
- Paletin açılması kök widget'ı `row`'dan `stack`'e çevirseydi alttaki ekranın widget durumu
  (kaydırma, imleç) sıfırlanırdı. Kök hep `stack` (`view::view`, `[DIKKAT]`).
- İleti kutusunda hata iki kez yazıyordu: `{error:#}` nedenler zincirini ekliyor, ama hata tipimiz
  nedeni zaten kendi metnine katıyor. `describe` tekrarı ayıklıyor (testli).

## 5. İleri okuma
- The Cargo Book: "Build Scripts", "Cargo Targets" (`[[bin]]`, `src/bin/`, kütüphane + ikili).
- The Rust Reference: "Conditional compilation" (`cfg`, `cfg_attr`) ve "The `windows_subsystem`
  attribute".
- WCAG 2.2: 1.4.3 (metin kontrastı), 1.4.11 (metin dışı kontrast), 2.4.11 / 2.4.13 (odak görünümü).
- iced 0.14: `widget::stack`, `opaque`, `mouse_area`, `system::theme_changes`, `event::listen_with`.
- clap: "Derive tutorial", `#[derive(Args)]` ve `#[command(flatten)]`.
- Microsoft Docs: "ICO file format", `BITMAPINFOHEADER`.
