# M17 — İçe aktarma akışı ve arka plan görevleri

## 1. Bu aşamada ne yaptık?
Ekstre artık pencereden içe aktarılıyor. Dosya pencereye sürüklenip bırakılıyor ya da
"Dosya seç…" (`Ctrl+O`) ile seçiliyor. Uygulama dosyayı okuyup bir **önizleme** gösteriyor:

- algılanan biçim (listeden değiştirilebilir)
- kaç işlemin kaydedileceği, kaçının zaten kayıtlı olduğu, kaç satırın okunamadığı ve kaçının
  kategorisiz kalacağı
- okunamayan satırlar ve nedenleri, işlem tablosu

Veritabanı yalnızca "N işlemi kaydet" (`Enter`) ile değişiyor; "Vazgeç" (`Esc`) hiçbir şey
yazmıyor. Kenar çubuğundaki "Güncelle" TCMB kurlarını arka planda indiriyor: süre saniye saniye
görünüyor, "İptal" ile durduruluyor, ağ yoksa ne yapılacağını söyleyen bir hata çıkıyor. Bu
sırada arayüz donmuyor.

`cuzdan gui` artık veritabanı dosyası yoksa onu oluşturuyor (ADR 0025).

## 2. Kodu okuma sırası
1. `crates/cuzdan-core/src/repository.rs`: `TransactionRepository::already_saved`. Neden parmak
   izi değil işlem alıyor (`[TASARIM]`). Uygulaması `crates/cuzdan-store/src/sqlite.rs`'te, ortak
   test `crates/cuzdan-store/tests/repository_contract.rs`'te.
2. `crates/cuzdan-gui/src/import.rs`, iki yarısı var:
   - **Depoya dokunan, iced'i bilmeyen işler.** `read_statement` (boyut sınırı), `prepare` (iki
     trait'li sınır `R: TransactionRepository + RateStore`, `&R` neden yeterli), `commit` (neden
     YALNIZCA yeni işlemler değil hepsi verilir, `[DIKKAT]`). Hata tiplerinin neden `Failure`'a
     indirgendiği.
   - **Ekranın saf durum makinesi.** `Stage`, `ImportState`, `update`: `Prepared` kolundaki yarış
     durumu (`[DIKKAT]`), `Confirm` kolundaki `Arc::clone` sırası (`[OGREN]`), `Cancel`.
   - Testler: `preparing_and_cancelling_leaves_the_repository_unchanged`,
     `the_previewed_count_is_what_gets_saved_including_repeated_rows`,
     `a_late_result_of_an_abandoned_read_is_ignored`.
3. `crates/cuzdan-gui/src/rates.rs`: `RatesJob`, `RatesUpdate`, `describe_error` (hata metni
   teknik ayrıntıyı değil, yapılacak şeyi söyler).
4. `crates/cuzdan-gui/src/state.rs`:
   - `Message::UpdateRates` / `CancelRates` / `RatesUpdated` / `Tick` kolları.
   - `needs_clock`: aboneliği durumdan türetmek (`[OGREN]`).
   - `Notice`: bilgi bildirimleri 5 sn sonra kapanır, hatalar kapanmaz (`[TASARIM]`).
   - Testler: `enter_saves_the_shown_preview_and_escape_cancels_without_writing`,
     `a_cancelled_rate_update_ignores_its_late_result`.
5. `crates/cuzdan-gui/src/app.rs`:
   - `Store` üst trait'i ve kapsayıcı implementasyonu (`[OGREN]`).
   - `Effect::UpdateRates` kolunda `Task::abortable` (`[OGREN]` iptal edilebilir görev).
   - `pick_file` (`rfd::AsyncFileDialog`), `prepare_in_background` (`spawn_blocking`, kilidin
     dosya okunduktan SONRA alınması), `update_rates_in_background`.
   - `subscription`: `Subscription::batch`, `map_window` (sürükle-bırak) ve `map_key` (`Ctrl+O`).
6. `crates/cuzdan-gui/src/view/import.rs`: `screen` → `steps` → `choose` (`drop_zone`,
   `known_formats`, `recent`) → `preview_step` (`strip`, `row_errors`, `rows_table`) →
   `failure_box` → `done`.
7. `crates/cuzdan-cli/src/main.rs`: `run_gui` (`[TASARIM]`: neden artık veritabanını oluşturuyor)
   ve `load_registry_or_empty`.

## 3. Tasarım kararları
- **İki aşamalı onay, iptal için future'ı bırakmak, arayüzün veritabanını oluşturması.**
  Ayrıntı: [ADR 0025](../kararlar/0025-ice-aktarma-iki-asamali-onay.md).
- **"Zaten kayıtlı" kaydetmeden sayılır.** Depoya `already_saved` eklendi. Önizlemedeki sayı ile
  kayıttan sonraki gerçek sayı aynı hesaptan gelir (kabul kriteri, test).
- **Önizleme bir `Arc<ImportPreview>`.** Okuma sonucu arka plandan mesajla gelir. Mesajlar
  `Clone` olmalı, bir ekstrenin bütün işlemlerini her kopyada çoğaltmak da istemeyiz. `Arc` ile
  kopyalanan yalnızca sayaç.
- **Kur hatası yerinde çözülür.** Yabancı para birimli bir ekstrede kur yoksa önizleme "Kurları
  güncelle" düğmesini gösterir. Kurlar gelince aynı dosya kendiliğinden yeniden okunur
  (`retry_after_rates`). EKRANLAR §4 Ayarlar'a bağlantı diyordu, ama Ayarlar ekranı M18'de.
- **Son içe aktarmalar yalnızca bu oturum için.** Kalıcı liste için şema değişikliği gerekir
  (Fikir Havuzu).

### Yeni crate'ler
- **`rfd`** (dosya seçici): işletim sisteminin kendi "Aç" penceresi. iced'in kendi dosya seçicisi
  yok. Alternatifler:
  - `native-dialog`: benzer bir sarmalayıcı, ama iced örneklerinde ve topluluğunda yaygın olan
    `rfd`; async API'si de `Task::perform`'a doğrudan uyuyor. Engelleyen bir seçici `update`
    içinde çağrılsaydı pencere, seçici açıkken donardı.
  - `tinyfiledialogs`: C kütüphanesine bağlanıyor.
  - Kendi seçicimizi iced ile çizmek: büyük iş, ve kullanıcı alıştığı pencereyi kaybeder.

  `rfd`'nin `AsyncFileDialog`'u bir future döndürür; Windows'ta yalnızca `windows-sys`'i getirir,
  onu winit zaten kullanıyor.
- **`tokio-util`**: yalnızca `CancellationToken` için. `TcmbClient::fetch` (M10) imzasında onu
  istiyor. İptal `abortable` ile yapıldığından belirteç hiç tetiklenmiyor. Crate worker üzerinden
  zaten bağımlılık ağacındaydı; derlenen kod artmadı.
- `cuzdan-import` ve `cuzdan-worker` arayüze bağlandı: CLI'deki okuma ve kur kodu yeniden
  yazılmadı.

### Ekran denemesi (sentetik veritabanı kopyası)
- 82 işlemli veritabanında sentetik bir CSV (3 yeni işlem ve 1 bozuk satır) önizlendi: "3 / 0 /
  1 / 1", satır 4'ün nedeni Türkçe.
- "Vazgeç": kenar çubuğu hâlâ 82 işlem gösteriyor.
- "Kaydet": 85 işlem, Kategorisiz rozeti 19 → 20.
- Daha önce aktarılmış bir dosya: "Kaydedilecek 0, Zaten kayıtlı 80"; her satırın durumu "Zaten
  kayıtlı".
- Kur adresi kapalı bir porta verildi. Sayaç saniye saniye ilerledi ve pencere tepki vermeye
  devam etti. Yeniden denemeler bitince "Kurlar alınamadı: TCMB'ye ulaşılamadı…" hatası çıktı.
  Hata kendiliğinden kapanmıyor. "İptal" anında "Kur güncellemesi iptal edildi." gösterdi.

## 4. Derleyici günlüğü

**E0277: `dyn StatementParser` doesn't implement `Debug`**
```text
#[derive(Debug)]
pub struct GuiConfig { .. pub formats: FormatRegistry, .. }
                                      ^^^^^^^^^^^^^^ the trait `Debug` is not implemented for `FormatRegistry`
```
- **Neden:** `GuiConfig` `Debug` türetiyordu; yeni alanı `FormatRegistry` `Debug` değildi.
  `FormatRegistry`'ye de `#[derive(Debug)]` eklemek işe yaramaz. Derive her alanın `Debug`
  olmasını ister, oysa parser'lar `Box<dyn StatementParser>` olarak tutuluyor ve trait `Debug`'ı
  üst trait olarak istemiyor.
- **Çözüm:** `FormatRegistry` için elle bir `impl Debug`. Yalnızca biçim adlarını yazıyor
  (`debug_struct`). Trait'e `: Debug` eklemek de bir seçenekti, ama her parser'ı yalnızca
  günlük için `Debug` olmaya zorlardı.
- **Ne öğretiyor:** `derive` sihir değil, alan alan üretilen koddur. Bir alan trait'i
  sağlamıyorsa derive da sağlayamaz. Trait nesnesi (`dyn Trait`) yalnızca trait'in söz verdiği
  yetenekleri taşır.

**Aynı nedenden `Clone`:** `GuiConfig` `Clone` da türetiyordu ve `Box<dyn ..>` kopyalanamaz.
Burada çözüm `Clone`'u eklemek değil kaldırmaktı: yapılandırma zaten `Arc<GuiConfig>` olarak
paylaşılıyor, kopyasına hiç ihtiyaç yok. Bir trait'i sağlamakta zorlanınca önce "gerçekten
gerekli mi?" diye sormak gerek.

**(Sıra ters olsaydı) E0506: cannot assign to `state.stage` because it is borrowed**
```text
ImportMessage::Confirm => {
    let Stage::Preview(preview) = &state.stage else { .. };   // ödünç: state.stage'in içine bakar
    state.stage = Stage::Saving(Arc::clone(preview));          // aynı anda yazmak
    Outcome::Save(Arc::clone(preview))                         // ödünç burada hâlâ kullanılıyor
```
- **Neden:** `preview` `state.stage`'in içine işaret ediyor. `state.stage`'e yeni değer yazmak eski
  değeri (ve `preview`'un gösterdiği yeri) bırakır, sonraki satır ise o ödüncü kullanıyor.
- **Çözüm:** Önce `let preview = Arc::clone(preview);` ile sahipli bir kopya almak. Ödünç orada
  biter (NLL: ödünç son kullanıldığı yerde biter, blok sonunda değil). Ardından yazmak.
- **Ne öğretiyor:** C#'ta aynı kod derlenir ve `preview` eski nesneyi göstermeye devam eder (GC
  onu tutar). Rust'ta eski değer yazma anında bırakılır, derleyici de bırakılmış bir şeye
  bakılmasına izin vermez.

## 5. İleri okuma
- The Rust Book 17 "Fundamentals of Asynchronous Programming" (future'lar tembeldir, `.await`).
- Tokio dokümanı: `task::spawn_blocking` ("CPU-bound tasks and blocking code").
- iced 0.14: `Task::perform`, `Task::abortable` / `task::Handle`, `Subscription::batch`,
  `time::every`, `window::events`, `keyboard::listen`.
- `rfd` dokümanı: `AsyncFileDialog`.
- Rust Reference, "Implementations → Generic implementations" (kapsayıcı implementasyon) ve The
  Rust Book 20.2 "Supertraits".
