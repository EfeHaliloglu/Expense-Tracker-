# M13 — Masaüstü iskeleti (`cuzdan-gui`)

## 1. Bu aşamada ne yaptık?
`cuzdan gui` komutu artık bir masaüstü penceresi açıyor. Pencerede M12'de tasarlanan "Defter"
görünümü var: kenar çubuğu, ay seçici ve gerçek veriyle dolan Özet ekranı (gider, gelir, net,
kategorisiz sayısı, kategori dökümü, bütçe durumları). Veritabanı yoksa ya da boşsa "Defter boş"
ilk açılış ekranı görünüyor. Klavyeyle `1`–`7` ekran değiştiriyor, `←`/`→` ay değiştiriyor.
Diğer ekranlar şimdilik hangi aşamada geleceklerini söyleyen yer tutucular.
Veri arka planda yükleniyor; pencere hiçbir zaman donmuyor.

## 2. Kodu okuma sırası
1. `crates/cuzdan-gui/src/lib.rs`: dört parçalı Elm düzeni ve dışarıya açılan tek şey (`run`).
2. `theme.rs`: `Palette` (TOKENLAR.md'nin Rust hâli), `const fn rgb`, `include_bytes!` ile
   gömülen yazı tipleri, stil fonksiyonları (`primary_button`, `nav_button`). Buradaki
   `impl Fn` döndüren fonksiyonlar, iced'in stil sistemine nasıl bağlandığımızı gösterir.
3. `format.rs`: `amount`, `change_label`, `percent`, `month_title`, `month_progress`.
   Hepsi saf ve iced'den habersiz.
4. `data.rs`: `Snapshot`, `Loaded` ve `load`. Tek bir `find_all` ile bir ayın bütün verisi.
5. `state.rs`: önce `Screen` ve `Data`, sonra `Message` ve `Effect`, en son `State::update`.
   **En önemli dosya:** `update` saf; yan etkiyi `Effect` değeri olarak döndürüyor. Testlerine
   (`previous_month_loads_and_keeps_old_data_visible`) bak.
6. `app.rs`: `App<R>`, `App::perform` (Effect → Task), `load_in_background` (`spawn_blocking`),
   `subscription` ve `map_key` (klavye), `run` (pencere ayarları, fontlar).
7. `view.rs`: `view` → `sidebar` → `header`/`month_switcher` → `body` → `summary`/`figures` →
   `first_run`. Görünüm durumu yalnızca okur ve tıklamaları `Message` olarak bildirir.
8. `crates/cuzdan-cli/src/main.rs`: `run_gui`. Aynı generic `run` iki farklı depo tipiyle çağrılıyor.

## 3. Tasarım kararları
- **Veritabanı erişimi:** tek bağlantı `Arc<Mutex<R>>` içinde; her yükleme
  `Task::perform` + `spawn_blocking`. API ile aynı desen. Ayrıntı:
  [ADR 0019](../kararlar/0019-gui-veritabani-erisimi.md).
- **`update` yan etki yapmaz, istemi döndürür.** TUI'de (M08) `update` istenen işleri durumun
  içindeki `effects` listesine ekliyordu ve kabuk o listeyi boşaltıyordu. Burada iced `update`'e
  `&mut State` verdiği için istek doğrudan dönüş değeri (`Effect`). iced'in kendi `Task` tipini
  `state` modülüne sokmadık. Bu sayede
  testler `Effect::Load(Some(ay))` gibi değerleri `==` ile karşılaştırabiliyor; `Task` karşılaştırılamaz.
  - [KIYAS] Redux'taki "saf reducer + middleware'de yan etki" ayrımı.
- **Mesajlar ucuz kopyalanır.** iced mesajları `Clone` ister. Anlık görüntü `Loaded::Ready(Arc<Snapshot>)`
  içinde taşınıyor; `update` bu `Arc`'ı kopyalamadan, `match loaded` ile sahipliğini alarak duruma taşıyor.
  İlk taslakta `Arc<Loaded>` vardı ve içinden `Snapshot`'ı çıkarmak için `clone()` gerekiyordu.
  `Arc`'ı bir kat içeri almak bu kopyayı yok etti.
- **Ay sürerken yüzde gösterilmiyor.** Ayın 15'indeki harcamayı geçen ayın tamamıyla kıyaslamak
  her zaman "düşüş" gösterir. Doğrusu geçen ayın aynı dönemi; o hesap M14'teki grafik modeliyle
  gelecek. Şimdilik ay sürüyorsa "Geçen ayın tamamı X" yazıyor.
- **Arayüzün kendi sayı yazımı.** Türkçede yüzde işareti sayıdan önce gelir (`%7,6`) ve eksi
  işareti tipografik `−` (U+2212) olur. Çekirdeğin `Display`'i bunları değiştirmedi; CLI ve API
  ASCII çıktı vermeye devam ediyor. `format` modülü yalnızca sayısal değerleri (`tenths`, `kurus`) kullanıyor.
- **Saat yalnızca arayüzde.** Çalışma alanı `chrono`'yu `clock` özelliği olmadan alıyor: çekirdek
  "bugün"ü bilmez, testler deterministik kalır. `cuzdan-gui` `clock`'u kendi `Cargo.toml`'unda
  açıyor. Bugünün tarihi `State::new(today)` ile dışarıdan veriliyor; testler sabit bir gün kullanıyor.
- **Kenar çubuğunda yalnızca dosya adı.** Tam yol dar sütuna sığmıyor ve ekran görüntüsünde
  kullanıcı adını gösteriyor.

### Yeni crate'ler ve varlıklar
| Ne | Neden | Alternatifler |
|---|---|---|
| `iced 0.14` (`svg`, `tokio` özellikleri) | ADR 0018. `svg`: kenar çubuğu ikonları. `tokio`: `Task`'ların API ile aynı çalışma zamanında koşması. | `iced` varsayılan yürütücüsü (thread-pool): `spawn_blocking` yok. |
| `tokio` (`rt`) | `spawn_blocking` için. Zaten API'de kullanılıyor; yeni bir crate değil, yeni bir kullanıcı. | `std::thread::spawn` + kanal: iced'e bir future olarak bağlamak elle iş ister. |
| `chrono` `clock` özelliği | Bugünün tarihi (`Local::now`). | `std::time::SystemTime`: takvim günü ve saat dilimi elle hesaplanırdı. |
| IBM Plex Sans/Mono (`assets/fonts`, OFL lisansı) | Tasarımın yazı tipi; sistemde yüklü olmasına güvenmemek için ikili dosyaya gömüldü (`include_bytes!`, ~1 MB). | Sistem fontu: her makinede farklı görünür, `₺` glifi olmayabilir. |

## 4. Derleyici günlüğü
- **`unresolved import chrono::Local` / "the item is gated behind the `clock` feature".**
  Çalışma alanı `chrono`'yu `default-features = false` ile alıyor. → `Local` saat okuyan bir tip ve
  `clock` özelliğinin arkasında. → Yalnızca `cuzdan-gui`'nin `Cargo.toml`'unda
  `chrono = { workspace = true, features = ["clock"] }`. → **Ders:** Cargo özellikleri (features)
  derleme zamanında kod parçalarını açıp kapatır ve *toplanır*: bir crate bir özelliği açınca aynı
  derlemedeki herkes için açılır, kapatılamaz. Bu yüzden özellikler yalnızca "ek yetenek" eklemeli.
- **`enum RepositoryError is private`.** `cuzdan_core::repository::RepositoryError` yazmıştım;
  `repository.rs` içinde `use crate::error::RepositoryError;` var. → Sıradan `use`, adı yalnızca
  o modülün *içinde* görünür kılar. Dışarıya yeniden açmak için `pub use` gerekir. → Asıl yolu kullandım:
  `cuzdan_core::error::RepositoryError`. → **Ders:** `use` içe aktarır, `pub use` dışa da açar
  (re-export).
  - [KIYAS] C#'ta `using` yalnızca dosyanın kendisini etkiler; Rust'ta `pub use` ile bir modül
    başka bir modülün tipini kendi API'sinin parçası yapabilir.
- **`no method named max_width found for struct Row`.** → iced'de her widget'ın düzen metotları
  farklı; `Row` yalnızca `width`/`height` biliyor, `max_width` `Container`'da. → Satırı bir
  `container(...).max_width(980)` içine sardım. → **Ders:** iced'de düzen, widget'ları iç içe
  koyarak kurulur. CSS'teki gibi her öğenin her özelliği yok.
- **`evaluation panicked: The Subscription closure provided is not non-capturing` (E0080).**
  Bilerek denendi, sonra geri alındı. Klavye aboneliğine bir değişkeni yakalayan closure verdim
  (`move |e| map_key(e).filter(|_| offset == 0)`). Önce `cargo build` **hata vermedi**, çünkü
  `subscription<R>` generic ve kütüphanede hiçbir yerde somut bir tiple çağrılmıyor. Somut bir
  çağrı ekleyince (bir test içinde) hata çıktı. → iced, `filter_map` içinde
  `const { check_zero_sized::<F>() }` çalıştırıyor. Yakalama yapmayan closure'lar ve fonksiyonlar
  sıfır boyutludur; yakalayan closure yakaladığı veri kadar yer kaplar ve `const` blok derleme
  zamanında panikler. Bu denetim, generic kod somut tipe dönüştürülürken (monomorphization)
  çalışır. → Çözüm: düz bir fonksiyon (`map_key`) vermek.
  → **Ders 1:** Rust'ta her fonksiyonun ve closure'un kendine özgü bir tipi vardır; boyutu
  yakaladıklarından gelir. **Ders 2:** Bazı hatalar generic kod ilk kez somut bir tiple
  derlendiğinde çıkar. Bir kütüphane "derleniyor" diye her kullanımı da derlenecek sanma.
  iced bunu neden istiyor? Aboneliği fonksiyonun *tipine* göre tanıyor (`TypeId`); yakalanan
  değer değişse bile tip aynı kalacağı için iced farkı göremezdi.
- **Mantık hatası (derleyici yakalamadı):** Bütçe durumlarını `sort()` ile sıraladım. Ama
  `BudgetStatus`'un `Ord`'u "en ciddi olan en büyük" der, yani `sort` en riskliyi *sona* koyar.
  → `sort_by(|a, b| b.cmp(a))`. `budget_is_evaluated_for_the_shown_month_riskiest_first` testi
  bunu kilitliyor. → **Ders:** `Ord`'un yönü tipin anlamına bağlıdır; sıralamayı kullanan yer de
  bir test ister.

## 5. İleri okuma
- iced kitabı, "Architecture" ve "Runtime" bölümleri: <https://book.iced.rs>
- iced 0.14 API: `Task`, `Subscription`, `widget::rich_text`: <https://docs.rs/iced/0.14>
- The Rust Book, 16.3 "Shared-State Concurrency" (`Arc<Mutex<T>>`) ve 16.4 `Send`/`Sync`
- tokio, `spawn_blocking`: <https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html>
- The Cargo Book, "Features" ("Feature unification" bölümü)
- Rust Reference, "Closure types" (closure'un tipi ve yakalama)
