# Cüzdan — Yol Haritası

Banka ekstrelerini içe aktaran, harcamaları kurallarla kategorize eden, aylık rapor ve bütçe uyarısı veren bir uygulama.

**Asıl amaç:** Rust'ı ve sistem tasarımını, bu projenin aşama aşama büyüyen kodunu okuyarak öğrenmek.
Çalışma kuralları, yorum etiketleri ve doküman şablonları `CLAUDE.md` dosyasında.

---

## İlerleme

- [x] M00 — Kurulum ve iskelet
- [x] M01 — Alan modeli
- [x] M02 — CSV içe aktarma
- [x] M03 — Kural tabanlı kategorilendirme
- [x] M04 — SQLite ile kalıcılık
- [x] M05 — Raporlar, bütçe ve alt komutlar
- [x] M06 — Excel ve çoklu banka biçimi
- [x] M07 — Workspace ve hexagonal mimari
- [x] M08 — Terminal arayüzü (TUI)
- [x] M09 — Web API (async)
- [x] M10 — Bildirimler, arka plan işleri ve çoklu para birimi
- [x] M11 — Yayına hazırlık (opsiyonel)

---

## Öğrenci rehberi: Her aşamadan sonra ne yapacağım?

1. **Notu oku:** `docs/ogrenme/MXX-*.md`
2. **Neyin değiştiğine bak:**
   - Özet: `git diff m01 m02 --stat`
   - Commit'leri sırayla gez: `git log --oneline m01..m02`
   - Tek dosya: `git diff m01 m02 -- src/money.rs`
3. **Kodu notta önerilen sırayla oku.** Açıklamaları bul: `git grep -n "\[OGREN\]"`, `git grep -n "\[TASARIM\]"`
4. **Çalıştır ve boz:** `cargo test` çalıştır. Sonra bilerek bir şeyi boz (bir `&` sil, bir `mut` kaldır, bir `.clone()` çıkar) ve derleyici mesajını oku. Hata kodlarının uzun açıklaması: `rustc --explain E0382`
5. **Alıştırmaları ayrı dalda yap:** `git switch -c alistirma/m02` → bitince `git switch main`
6. **Anlamadığını sor:** Claude Code'a dosya ve fonksiyon adıyla sor. Örnek: "`parse_amount` neden `String` değil de `&str` alıyor?"
7. Hazır olunca: **"devam"**

---

## Genel bakış

| Aşama | Konu | Ana Rust kavramları | Ana tasarım kavramı |
|---|---|---|---|
| M00 | Kurulum ve iskelet | cargo, crate, modül, makro | Proje yapısı |
| M01 | Alan modeli | struct, enum, impl, trait, **ownership & borrowing**, iterator | Geçersiz durumu temsil edilemez kılmak, değer nesneleri |
| M02 | CSV içe aktarma | `Result`, `?`, hata tipleri, `FromStr`, serde, `&str` / `String` | "Parse, don't validate", IO'yu mantıktan ayırmak |
| M03 | Kural tabanlı kategorilendirme | `HashMap`, closure, lifetime'a giriş, Unicode | Kural motoru, yapılandırma ile kod sınırı |
| M04 | SQLite ile kalıcılık | trait + generic, trait bound, `&mut`, `Drop` | Repository deseni, idempotency |
| M05 | Raporlar, bütçe, alt komutlar | `BTreeMap`, `Ord`, `impl Iterator`, clap alt komutları | Hesaplamayı sunumdan ayırmak |
| M06 | Excel ve çoklu banka biçimi | trait object (`dyn`), static / dynamic dispatch, `Box` | Registry ve strateji desenleri |
| M07 | Workspace ve hexagonal mimari | görünürlük, crate sınırları, entegrasyon testleri | Bağımlılığın tersine çevrilmesi, port & adapter |
| M08 | Terminal arayüzü | enum ile durum makinesi, `&mut self`, split borrow | Elm mimarisi, tek yönlü veri akışı |
| M09 | Web API | `async`/`await`, tokio, `Send`/`Sync`, `Arc` | Katmanlı servis, hata → HTTP eşlemesi |
| M10 | Bildirim, arka plan, çoklu para birimi | channel, `select!`, graceful shutdown | Olay güdümlü tasarım, dayanıklılık |
| M11 | Yayına hazırlık | benchmark, release profili | CI, sürümleme, ölçüme dayalı optimizasyon |

---

## M00 — Kurulum ve iskelet

**Amaç:** Projeyi ayağa kaldırmak ve Rust araç zinciriyle tanışmak.

**Yapılacaklar**
- `rustc --version` ve `cargo --version` ile kurulumu kontrol et. Rust kurulu değilse bana rustup ile nasıl kuracağımı anlat; kurulumu ben yaparım.
- Bu klasör zaten var (içinde CLAUDE.md ve ROADMAP.md duruyor). Bu yüzden `cargo new` değil, `cargo init --name cuzdan` kullan. Edition 2024 olsun.
- `git init` çalıştır. `.gitignore` içine `target/`, `data/` ve `.env` ekle.
- `clap` (derive) ile en basit CLI'ı yaz: `cuzdan --version` ve `cuzdan merhaba`.
- `README.md` ekle: proje ne, nasıl çalıştırılır.
- `docs/` iskeletini kur: `SOZLUK.md`, `MIMARI.md` (ilk hâli), `ogrenme/M00-kurulum.md`.

**Rust kavramları:** `cargo build/run/check/test`; `Cargo.toml` ile `Cargo.lock` farkı; crate, paket ve modül farkı; `fn main`; makrolar (`println!` neden `!` ile biter); derive makrolarına ilk bakış; `target/` klasörü; debug ve release derleme farkı.

**Kabul kriterleri**
- `cargo run -- --version` sürümü basıyor.
- `cargo run -- merhaba` Türkçe bir selam veriyor.
- İlk commit atıldı ve `m00` etiketi kondu.

**Önerilen alıştırma:** `merhaba` komutuna `--isim` parametresi ekle.

---

## M01 — Alan modeli (domain model)

**Amaç:** Uygulamanın kalbindeki tipleri tasarlamak ve Rust'ın tip sistemiyle sahiplik (ownership) modeline giriş yapmak. **Bu aşamada IO yok, dosya yok; sadece saf mantık var.**

**Yapılacaklar**
- `Money` newtype'ı yaz: değeri kuruş cinsinden `i64` olarak tutsun.
  - `Display` ile `1.234,56 ₺` biçiminde gösterilsin.
  - `Add`, `Sub`, `Neg` ve `Sum` trait'lerini implemente et.
- `Transaction` tipini yaz: id, tarih, açıklama, tutar ve kategori (opsiyonel) alanları olsun.
- `Category` enum'unu yaz. Varyant adları İngilizce olsun (`Groceries`, `Dining`, `Transport`, `Utilities`, `Subscriptions`, `Health`, `Entertainment`, `Other` …); ekranda `Display` ile Türkçe görünsünler.
- Gelir/gider ayrımı için işaretli tutar mı yoksa `Direction` enum'u mu kullanılacağına karar ver ve ADR ile açıkla.
- Tarihler için `chrono::NaiveDate` kullan (ADR'de kısa gerekçesi olsun).
- `cuzdan demo` alt komutu, elle yazılmış ~15 örnek işlem üzerinden şunları göstersin: toplam gider, kategori başına toplam ve en büyük 5 harcama.

**Rust kavramları**
- `struct`, `enum`, `impl` blokları
- `#[derive(Debug, Clone, PartialEq, Eq)]`
- Trait implementasyonu (`Display`, `Add`), newtype deseni
- **Sahiplik (ownership), taşıma (move), ödünç alma (`&` ve `&mut`)**: Hangi fonksiyon değeri sahiplenir, hangisi sadece ödünç alır?
- Slice'lar (`&[Transaction]`), `Vec`, `Option`
- Iterator zincirleri: `iter().filter().map().sum()`
- Modül sistemi: `mod`, `pub`, `use`
- `#[cfg(test)]` ile unit testler

**Tasarım kavramları:** Değer nesnesi (value object). "Geçersiz durumu temsil edilemez kıl" (make illegal states unrepresentable). IO'dan arınmış saf fonksiyonların test edilmesinin neden kolay olduğu.

**ADR'ler**
- `0001`: Para tipi (`f64`, `i64` kuruş, `rust_decimal` karşılaştırması)
- `0002`: Gelir/gider gösterimi

**Kabul kriterleri**
- `Money` için testler var: toplama, negatif değer, sıfır, binlik ayırıcı ve kuruş biçimlendirmesi.
- `cuzdan demo` doğru özeti basıyor.

**Önerilen alıştırma:** "Ortalama günlük harcama" hesaplayan bir fonksiyon yaz. Kuruşta bölme yaparken ne kaybettiğini düşün.

---

## M02 — CSV içe aktarma

**Amaç:** Dağınık ve Türkçe biçimli gerçek dünya verisini güvenli biçimde tiplere dönüştürmek.

**Yapılacaklar**
- `cuzdan ice-aktar <dosya> --bicim <ad>` komutu: Henüz kayıt yapmasın; okunan işlemleri tablo olarak göstersin ve sonunda bir özet versin.
- Biçim yapılandırması `config/bicimler.toml` dosyasında olsun:
  - ayırıcı (`;` veya `,`)
  - tarih biçimi (`31.12.2026`)
  - sütun eşlemesi
  - tutar düzeni: **ya** tek tutar sütunu **ya da** ayrı Borç/Alacak sütunları. Bunu serde ile bir tagged enum olarak modelle.
- Türkçe sayı ayrıştırma: `"1.234,56"`, `"-45,90"`, `"1.234,56 TL"` → `Money`. Bunun için `FromStr` implemente et.
- Karakter kodlaması: Bazı bankalar dosyaları Windows-1254 ile verir. `encoding_rs` ile UTF-8'e çevir.
- Hatalı satırlar tüm içe aktarmayı çökertmesin: Hatalar satır numarasıyla toplansın ve sonda raporlansın.
- `StatementParser` trait'ini tanımla. Şimdilik tek implementasyonu olsun: `ConfigurableCsvParser`.
- Parser dosya açmasın; `&str` veya `impl Read` alsın. Dosyayı açmak CLI katmanının işi.
- `tests/fixtures/` altına 3 sentetik ekstre koy:
  - `;` ayırıcılı, Borç/Alacak sütunlu
  - `,` ayırıcılı, tek tutar sütunlu
  - Windows-1254 kodlamalı
  - En az birinde bozuk satır olsun.

**Rust kavramları**
- `Result<T, E>` ve `?` operatörü
- `thiserror` ile hata enum'u; kütüphane hatası (`thiserror`) ile uygulama hatası (`anyhow`) arasındaki fark
- `From` ile hata dönüşümü, `FromStr` / `parse()`
- serde `Deserialize`, tagged enum'lar
- **`&str` ile `String` farkı** ve fonksiyon parametrelerinin neden genelde `&str` olduğu
- `Path` / `PathBuf`, `impl AsRef<Path>`
- İlk trait tanımı
- Lifetime'larla muhtemelen ilk karşılaşma: Derleyici günlüğüne yaz!

**Tasarım kavramları**
- "Parse, don't validate": Dış veri sınırda bir kez ayrıştırılır, içeride hep geçerli tipler dolaşır.
- IO'yu ayrıştırma mantığından ayırmak (test edilebilirlik).
- Hataları toplamak ile ilk hatada durmak arasındaki fark.

**ADR'ler**
- `0004`: Hata yönetimi stratejisi
- `0005`: Banka biçimlerinin kodla mı yapılandırmayla mı tanımlanacağı

**Kabul kriterleri**
- Üç fixture da doğru ayrışıyor.
- Bozuk satır içeren dosya kısmi sonuç ve hata listesi veriyor.
- Türkçe sayı ayrıştırmanın kenar durumları test ediliyor: binlik ayırıcı yokken, negatif değerde, boşluklu ve `TL` ekli değerlerde.

**Önerilen alıştırma:** Kendi bankanın ekstresi için `bicimler.toml` dosyasına yeni bir biçim ekle. Gerçek dosya `data/` klasöründe kalsın.

---

## M03 — Kural tabanlı kategorilendirme

**Amaç:** İşlemleri açıklamalarına göre otomatik kategorize etmek.

**Yapılacaklar**
- Kuralları `config/kurallar.toml` dosyasında tanımla. Örnek: `kategori = "Market"`, `iceren = ["MIGROS", "A101", "BIM"]`, `oncelik = 10`
- Eşleşme türlerini bir enum olarak modelle: `Matcher::Contains`, `StartsWith`, `Regex`.
- **Türkçe harf normalizasyonu:** `"MİGROS".to_lowercase()` beklediğin sonucu vermez (`İ` → `i̇`). Eşleştirmeden önce Türkçe harfleri tanıyan bir normalizasyon fonksiyonu yaz: ç→c, ğ→g, ı/İ/I→i, ö→o, ş→s, ü→u, ardından ASCII küçük harf. Bu fonksiyona bol test yaz.
- `cuzdan ice-aktar` artık kategorileri de göstersin. Kategorisi bulunamayan işlemler ayrıca listelensin.
- Kategoriler artık yapılandırmadan geldiği için `Category` enum'unu gözden geçir: Kapalı küme (enum) mı kalmalı, yoksa açık kümeye (`Category(String)` newtype) mi geçmeli? Refactor'u yap ve ADR yaz. Derleyicinin refactor sırasında nasıl yol gösterdiğini öğrenme notunda anlat.

**Rust kavramları**
- `HashMap`
- Closure'lar ve `Fn` / `FnMut` / `FnOnce` farkına giriş
- `find`, `find_map`, `any`
- Enum'larla davranış modellemek (`match`)
- Referans tutan struct ve lifetime parametresi: Gerekiyorsa kullan; gerekmiyorsa neden gerekmediğini açıkla.
- `String` ve Unicode: `chars()` ile `bytes()` farkı
- `regex` crate'i
- Derleyici güdümlü refactor

**Tasarım kavramları:** Kural motoru; öncelik ve çakışma çözümü; yapılandırma ile kod arasındaki sınır; açık/kapalı ilkesi.

**ADR'ler**
- `0006`: Kategori için enum mı newtype mı?
- `0007`: Kural eşleşme sırası ve çakışma çözümü

**Kabul kriterleri**
- Normalizasyon testleri var: `İSTANBUL`, `ŞOK`, `IĞDIR` / `ığdır`.
- Çakışan kurallarda önceliğin doğru işlediği test ediliyor.
- Fixture'lardaki işlemler beklenen kategorilere atanıyor.

**Önerilen alıştırma:** "Tutar şu değerden büyükse" koşulunu destekleyen yeni bir `Matcher` varyantı ekle.

---

## M04 — SQLite ile kalıcılık

**Amaç:** Verileri kalıcı olarak saklamak. Aynı ekstre iki kez içe aktarıldığında çift kayıt oluşmamalı.

**Yapılacaklar**
- `rusqlite` crate'ini `bundled` özelliğiyle ekle; böylece sistemde ayrıca SQLite kurulu olması gerekmez.
- Şemayı ve migration'ları kur: `PRAGMA user_version` tabanlı basit bir yaklaşım veya `rusqlite_migration`. Seçimini ADR ile açıkla.
- `TransactionRepository` trait'ini tanımla: `save_many`, `find_by_month`, `find_uncategorized` …
- İki implementasyon yaz:
  - `SqliteRepository`
  - testler için `InMemoryRepository`
- **İdempotent içe aktarma:** Her işlem için bir parmak izi (fingerprint) üret.
  - **Bilerek zor bir problem:** Aynı gün aynı yerde aynı tutarda iki kahve alırsan bunlar iki ayrı işlemdir, ama içerikten türetilen bir hash ikisini tek kayıt sayar. Mükemmel çözüm yok; ödünleşimleri ADR'de anlat.
- `cuzdan ice-aktar` artık kaydetsin ve sonucu bildirsin: "12 yeni, 30 zaten vardı".
- Veritabanı varsayılan olarak `data/cuzdan.db` dosyasında olsun; `--db` parametresiyle değiştirilebilsin.

**Rust kavramları**
- Trait tanımlama ve implementasyon
- Generic fonksiyonlar ve trait bound: `fn import<R: TransactionRepository>(repo: &mut R, …)`
- `impl Trait` parametre sözdizimi
- `&mut` ve "aynı anda tek değiştirici" kuralı
- `Drop` (bağlantının kapanması)
- Sahiplikle API tasarımı: `tx.commit()` neden `self` alıyor?
- **İsim çakışması:** Bizim `Transaction` tipimiz ile rusqlite'ın `Transaction` tipi aynı adı taşıyor. `use … as …` ile çöz. Bu `[DIKKAT]` etiketi için iyi bir yer.

**Tasarım kavramları:** Repository deseni, port & adapter'a giriş, idempotency, test dublörü (fake), migration.

**ADR'ler**
- `0008`: Migration yaklaşımı
- `0009`: İşlem kimliği ve parmak izi

**Kabul kriterleri**
- Aynı dosyayı iki kez içe aktarmak çift kayıt üretmiyor (test).
- Aynı gün aynı tutardaki iki meşru işlem kaybolmuyor (test).
- In-memory ve SQLite repository'ler **aynı ortak test setinden** geçiyor.

**Önerilen alıştırma:** Repository'ye `delete_by_month` ekle ve iki implementasyonu da güncelle. Derleyici hangi yerleri unuttuğunu sana söyleyecek.

---

## M05 — Raporlar, bütçe ve alt komutlar

**Amaç:** Verilerden anlamlı çıktılar üretmek ve CLI'ı olgunlaştırmak.

**Yapılacaklar**
- `cuzdan rapor --ay 2026-11`: kategori bazında toplamlar, önceki aya göre değişim (%) ve en büyük harcamalar.
- `cuzdan butce`: Limitler `config/butce.toml` dosyasından okunsun (kategori → aylık limit). Limitin %80'inde ve %100'ünde renkli uyarı verilsin.
- `cuzdan islemler --kategori Market --ay 2026-11`: işlemleri listelesin.
- Hesaplama ile çıktı ayrı modüllerde olsun:
  - Hesaplama: `MonthlyReport` struct'ı
  - Çıktı: terminal renderer'ı
  - Aynı rapor ileride TUI'de ve API'de de kullanılacak.
- Tablo çıktısı için `comfy-table` ya da `tabled` kullan (ADR gerekmez; notta kısa gerekçe yeterli).
- İsteğe bağlı: Terminal çıktısı için `insta` ile snapshot testleri.

**Rust kavramları**
- clap derive ile alt komutlar (alt komutlar bir enum'dur!)
- `BTreeMap` ile `HashMap` farkı (sıralı çıktı)
- `Ord` / `PartialOrd`: derive ve elle implementasyon
- `sort_by_key`, `fold`, gruplama
- `impl Iterator<Item = …>` döndürmek
- Tarih aritmetiği: ay başı/sonu, Şubat, artık yıl
- **Yüzde hesabında tamsayı bölme tuzağı**

**Tasarım kavramları:** Hesaplamayı sunumdan ayırmak; sorgu/komut ayrımına hafif giriş (CQRS); raporu bir değer olarak döndürmek.

**Kabul kriterleri**
- Rapor hesaplamalarının birim testleri var: boş ay, tek işlem, ay sınırı, Şubat.
- Bütçe eşiklerinin testleri var.

**Önerilen alıştırma:** Rapora "hafta içi / hafta sonu harcama karşılaştırması" bölümü ekle.

---

## M06 — Excel ve çoklu banka biçimi

**Amaç:** Birden fazla ekstre biçimini desteklemek ve dinamik dağıtımı (dynamic dispatch) öğrenmek.

**Yapılacaklar**
- `calamine` ile `.xlsx` / `.xls` ekstrelerini oku. Birçok Türk bankası ekstreyi Excel olarak verir.
- Artık birden fazla parser var. Hepsini bir kayıt defterinde (registry) tut: `Vec<Box<dyn StatementParser>>`.
- Otomatik biçim algılama ekle: Her parser dosyanın başına bakıp bir güven puanı döndürsün. `--bicim` verilmezse en yüksek puanlı parser seçilsin.
- `cuzdan bicimler` komutu tanınan biçimleri listelesin.
- Excel fixture'ı ekle (sentetik).

**Rust kavramları**
- Trait object (`dyn Trait`), `Box<dyn …>`
- **Static dispatch (generic) ile dynamic dispatch (`dyn`) farkı.** M04'teki generic yaklaşımla karşılaştır.
- Vtable kavramı
- Dyn uyumluluğu (eski adıyla object safety): Hangi trait'ler `dyn` olamaz ve neden?
- Heap ve stack, `Box`

**Tasarım kavramları:** Registry/eklenti deseni, strateji deseni, sezgisel (heuristic) algılama.

**ADR:** `0011`: Generic mi trait object mi?

**Kabul kriterleri**
- Excel fixture'ı doğru okunuyor.
- Tüm fixture'ların biçimi otomatik olarak doğru algılanıyor.
- Tanınmayan bir dosyada anlaşılır bir hata mesajı çıkıyor.

**Önerilen alıştırma:** Hiçbir parser'ın tanımadığı bir dosyada en yakın iki biçimi öneren bir hata mesajı yaz.

---

## M07 — Workspace ve hexagonal mimari

**Amaç:** Büyüyen tek crate'i sorumluluklarına göre ayırmak ve bağımlılık yönünü bilinçli olarak tasarlamak. **Bu bir refactor; davranış değişmemeli.**

**Yapılacaklar**
- Yeni yapı:
  ```text
  crates/
    cuzdan-core/     # alan modeli, kategorilendirme, raporlama, port'lar (trait'ler). IO bağımlılığı YOK.
    cuzdan-import/   # CSV / Excel parser'ları
    cuzdan-store/    # SQLite adapter'ı
    cuzdan-cli/      # main, clap, terminal çıktısı
  ```
- `cuzdan-core`'un `rusqlite`, `calamine` ve `clap` crate'lerine bağımlı **olmadığını** `cargo tree -p cuzdan-core` ile doğrula.
- Ortak bağımlılıkları `[workspace.dependencies]`, lint ayarlarını `[workspace.lints]` altına taşı.
- Entegrasyon testleri `tests/` klasöründe olsun; doc testleri de çalışsın.
- `tracing` ile yapılandırılmış log ekle: `RUST_LOG=debug cargo run -- …`
- `MIMARI.md` dosyasına hexagonal diyagramı ekle (mermaid).

**Rust kavramları**
- Cargo workspace
- `pub`, `pub(crate)` ve `pub(super)` farkı
- Crate kökü ve re-export (`pub use`)
- Feature flag'ler
- Unit, entegrasyon ve doc test farkı
- `cargo doc`, `cargo tree`, `tracing`

**Tasarım kavramları:** Hexagonal mimari (port & adapter), bağımlılığın tersine çevrilmesi (DIP), sabit çekirdek / değişken kenarlar. Modül sınırlarını derleyiciye zorlatmak: Core yanlışlıkla SQLite'a dokunursa kod derlenmez.

**ADR:** `0012`: Crate ayrımı ve bağımlılık yönü

**Kabul kriterleri**
- Tüm testler geçiyor ve CLI davranışı aynı.
- `cargo tree -p cuzdan-core` çıktısında IO crate'i yok.

**Önerilen alıştırma:** `cuzdan-core` içinden bilerek `rusqlite` kullanmayı dene ve neden derlenmediğini açıkla.

---

## M08 — Terminal arayüzü (TUI)

**Amaç:** Etkileşimli bir arayüz yazmak ve durum yönetimini öğrenmek. Core'u ayırmanın getirisini burada göreceksin.

**Yapılacaklar**
- `ratatui` + `crossterm` ile `cuzdan-tui` crate'ini oluştur.
- Ekranlar: aylık özet, işlem listesi (kaydırma ve filtre), kategorisiz işlemler.
- Kategorisiz bir işleme elle kategori atanabilsin. Ardından uygulama "Bunun için kural oluşturayım mı?" diye sorsun; onay gelirse kural `kurallar.toml` dosyasına eklensin.
- Klavye kısayolları ekranın altında görünsün.

**Rust kavramları**
- Olay döngüsü (event loop)
- Enum ile durum makinesi: `enum Screen`, `enum Mode`
- `&mut self` ile durum güncelleme
- UI kodunda borrow checker'ın klasik zorlukları: Aynı anda iki alanı ödünç almak (split borrows) ve çözümleri
- `Rc<RefCell<…>>` desenine neden başvurmadığımız
- `Drop` ve panic hook ile terminali her durumda eski hâline döndürmek

**Tasarım kavramları:** Elm mimarisi (Model → Update → View), tek yönlü veri akışı, UI'dan bağımsız uygulama çekirdeği.

**Kabul kriterleri**
- `update` fonksiyonu terminal olmadan test edilebiliyor: `fn update(state, event) -> state`.
- Panik olduğunda terminal bozulmuyor.

**Önerilen alıştırma:** İşlem listesine `/` ile açılan bir arama kutusu ekle.

---

## M09 — Web API (async)

**Amaç:** Async Rust'ı ve web servis tasarımını öğrenmek.

**Yapılacaklar**
- `axum` + `tokio` ile `cuzdan-api` crate'ini oluştur.
- Uç noktalar:
  - `GET /islemler?ay=2026-11&kategori=Market`
  - `GET /rapor/2026-11`
  - `POST /ice-aktar` (dosya yükleme)
  - `GET /butce`
- Yanıtlar JSON (serde) olsun. Domain hatalarını anlamlı HTTP durum kodlarına eşle (`IntoResponse`).
- **Kilit tasarım sorusu:** `rusqlite` senkron çalışır; async bir dünyada nasıl kullanılır? Seçenekler: `spawn_blocking`, bağlantı havuzu, async sürücü (`sqlx`). Repository trait'i senkron mu kalmalı, async mi olmalı? Kararını ADR ile açıkla.
- Basit bir API anahtarı middleware'i ekle.
- Entegrasyon testlerinde port açmadan test et: `tower::ServiceExt::oneshot`.
- README'ye `curl` örnekleri ekle.

**Rust kavramları**
- `async` / `await`; `Future` kavramı (Future'lar tembeldir!)
- tokio runtime
- **`Send`, `Sync` ve `'static` neden isteniyor?**
- `Arc` ile paylaşılan durum; `std::sync::Mutex` ile `tokio::sync::Mutex` farkı
- Extractor'lar
- Trait'lerde `async fn` ve dyn uyumluluğuyla ilişkisi
- Blocking kodun async runtime'ı neden kilitlediği

**Tasarım kavramları:** Katmanlı servis (handler → servis → repository), hata eşleme, kaynak adlandırma, sayfalama, middleware.

**ADR:** `0014`: Async ve veritabanı erişimi

**Kabul kriterleri**
- API testleri geçiyor.
- CLI, TUI ve API aynı core'u kullanıyor.

**Önerilen alıştırma:** `GET /islemler` için sayfalama ekle (`?sayfa=2&boyut=50`).

---

## M10 — Bildirimler, arka plan işleri ve çoklu para birimi

**Amaç:** Uzun süre çalışan, dayanıklı bir servis tasarlamak.

**Yapılacaklar**
- **Çoklu para birimi:** `Money`'ye para birimi ekle (`Currency` enum'u: TRY, USD, EUR …). Bu büyük bir refactor; derleyicinin seni nasıl yönlendirdiğini notta anlat. Farklı para birimlerini toplamak artık hata vermeli. Tasarım sorusu: Bu kontrol derleme zamanında mı, çalışma zamanında mı yapılmalı?
- **Kur servisi:** TCMB'nin herkese açık günlük kur XML'ini (`https://www.tcmb.gov.tr/kurlar/today.xml`) çeken bir servis yaz. Kurlar veritabanında önbelleklensin; raporlar TL karşılığını göstersin.
- **Bildirim:** Bütçe aşıldığında Telegram Bot API'sine doğrudan `reqwest` ile istek atarak bildirim gönder. Ağır bir bot framework'üne gerek yok. Token ortam değişkeninden okunsun.
- **Zamanlanmış işler:** tokio `interval` ile günlük kur çekme ve bütçe kontrolü.
- **Olay tabanlı akış:** `BudgetExceeded` gibi alan olayları bir channel'a yazılsın; bildirim işçisi bu channel'ı dinlesin.
- **Dayanıklılık:** Ağ hatalarında üstel geri çekilmeli yeniden deneme (exponential backoff), zaman aşımı, Ctrl+C ile düzgün kapanma.

**Rust kavramları**
- `tokio::sync::mpsc` ve `broadcast`
- `tokio::select!`
- Graceful shutdown (`CancellationToken`)
- `reqwest`; `quick-xml` + serde ile XML ayrıştırma
- `tracing` span'ları
- Ortam değişkenleri ve sır yönetimi
- İsteğe bağlı: Phantom type ile tip güvenli para birimi

**Tasarım kavramları:** Olay güdümlü mimari, üretici/tüketici deseni, dayanıklılık (retry, timeout), idempotent bildirim (aynı uyarı iki kez gönderilmemeli), önbellekleme, dış servisi bir port arkasına saklamak.

**ADR'ler**
- `0015`: Çoklu para birimi modeli
- `0016`: Bildirim teslim garantisi

**Kabul kriterleri**
- Kur servisi sahte bir HTTP sunucusuyla (`wiremock`) test ediliyor.
- Aynı bütçe uyarısı iki kez gönderilmiyor.
- Ctrl+C'de işler yarıda kalmadan kapanıyor.

**Önerilen alıştırma:** Telegram yerine e-posta gönderen ikinci bir bildirim adapter'ı yaz. Core'da hiçbir şeyi değiştirmen gerekmemeli.

---

## M11 — Yayına hazırlık (opsiyonel)

**Amaç:** Projeyi başkalarının da kullanabileceği hâle getirmek.

**Yapılacaklar**
- GitHub Actions: Linux, Windows ve macOS üzerinde fmt, clippy ve test.
- `criterion` ile benchmark: 100.000 sentetik işlemle içe aktarma ve rapor sürelerini ölç. Bir darboğaz bul ve iyileştir. **Ölçmeden optimizasyon yapılmaz.**
- Yapılandırma dosyalarını işletim sistemine uygun klasörden oku (`directories` crate).
- Sürüm binary'leri üret (`cargo-dist` veya cross-compile).
- `CHANGELOG.md` ekle ve semantic versioning uygula.

**Rust kavramları:** Release profili ve optimizasyon ayarları, `cargo bench`, profil çıkarmanın temelleri, `#[inline]` gibi ince ayarların çoğu zaman neden gereksiz olduğu.

**Tasarım kavramları:** CI/CD, sürümleme, ölçüme dayalı optimizasyon.

---

## Fikir Havuzu

_Claude Code kapsam dışı kalan fikirleri buraya ekler. Ben seçersem bir aşamaya taşırız._

- Tekrarlayan ödemeleri (abonelikleri) otomatik tespit etme
- Taksitli işlemleri tanıma
- PDF ekstre okuma
- API'nin üstüne basit bir web arayüzü
- Başlıktan önce açıklama/boş satır içeren ekstreler için biçim yapılandırmasına `skip_lines` alanı (ADR 0005'in "yapılandırmaya sığmayan ekstre" çekincesi)
- `ice-aktar` için hatalı satırlarda sıfırdan farklı çıkış kodu seçeneği (`--katı`), betiklerde kullanım için
- `ice-aktar --acikla`: her işlem için hangi kuralın eşleştiğini göstermek (ADR 0007: hata ayıklama kolaylığı)
- Bütçe/kural tanımlarındaki kategori adlarını bilinen adlara karşı doğrulamak, yazım hatası uyarısı (ADR 0006)
- Hesap (account) kavramı: parmak izine hesap kimliği eklemek ve birden çok hesabı ayrı izlemek (ADR 0009 sınır 2)
- Biçim yapılandırmasına isteğe bağlı `reference` (dekont no) sütunu: varsa parmak izi yerine kullanmak (ADR 0009)
- Kaydedilmemiş işlem için ayrı tip (`NewTransaction`): `id` yer tutucusunu ortadan kaldırmak
- `cuzdan yeniden-kategorile`: kurallar değişince depodaki işlemleri yeniden kategorilemek
- Rapora hafta içi / hafta sonu karşılaştırması (M05 alıştırması)
- `rapor --json`: raporu JSON olarak yazdırmak (M09 API ile aynı değer)
- `.xls` (eski Excel) için sentetik fixture: üretim aracı bulunursa `ornek_excel.xls` ekle (M06 sınırı)
- Excel için `skip_lines` / başlık satırını otomatik bulma (ADR 0011 sınır 3)
- Çok sayfalı Excel: tüm sayfaları birleştirme ya da sayfa başına biçim
- `rules` ve `budget` içindeki TOML ayrıştırmasını `cuzdan-import`/ayrı bir `cuzdan-config` crate'ine taşıyıp çekirdeği `toml`'dan da arındırmak (ADR 0012 sınır)
- `cargo deny` / `cargo machete` ile kullanılmayan bağımlılık ve lisans denetimi (M11 ile birlikte)
- `change_text` (yüzde değişim yazısı) `cuzdan-cli` ve `cuzdan-tui`'de tekrarlı: `Percent` üzerine ortak bir yere taşı (ADR 0013 sınır 2)
- TUI: arama sonucunda eşleşen kısmı vurgulama; kategori otomatik tamamlama; geri alma (undo); mouse desteği
- TUI için ConPTY/pty tabanlı gerçek-terminal duman testi (ADR 0013 sınır 1)
- API: `multipart/form-data` ile tarayıcıdan dosya yükleme; `/ice-aktar`'ı "içe aktarma işi" kaynağı olarak modellemek (`POST /ice-aktarmalar`, `GET /ice-aktarmalar/{id}`)
- API: OpenAPI/Swagger şeması üretmek (utoipa); istek hızı sınırı (tower-governor); istek kimliği (request id) ve `tower-http` TraceLayer
- API: bağlantı havuzu + WAL ile paralel okuma (ADR 0014 sınır 1); anahtar döndürme; TLS için rustls
- API: `.env` dosyasından `CUZDAN_API_KEY` okumak (dotenvy); `PATCH /islemler/{id}` ile kategori güncelleme (`set_category` portu hazır)
- Kategori/kural dosyasını (`kurallar.toml`) çalışırken yeniden yükleme (API ve TUI için)
- M10: e-posta `Notifier` adaptörü (ROADMAP alıştırması); birden çok kanal için `AlertKey`'e kanal adı
- M10: geri çekilmeye jitter (rastgele sapma) eklemek; `broadcast` kanalıyla birden çok abone
- M10: TUI'de yabancı para orijinal tutarını göstermek; `api --worker` ile API ve servisi tek süreçte çalıştırmak
- M10: bankanın verdiği TL karşılığı sütununu (`reference` benzeri) kurdan önce kullanmak; satır başına para birimi; kur düzelince eski işlemleri yeniden hesaplamak
- M10: TCMB `Unit != 1` (JPY) ve 0 ondalıklı birimler; geçmiş tarihli kur arşivi (`kurlar/YYYYMM/DDMMYYYY.xml`)
- M10: `.env` dosyasından Telegram ayarlarını okumak (dotenvy); `outbox` desenine geçiş (ADR 0016 seçenek 4)
- M10: gerçek Ctrl+C sinyaliyle uçtan uca kapanış testi
- M11: `cargo-dist` ile GitHub Release sayfası, kurulum betiği ve imzalı ikililer; CI'da benchmark karşılaştırması (regresyon uyarısı)
- M11: diske yazan SQLite ölçümü (fsync dahil); `Category`'yi `Arc<str>` yapıp işlem başına kopyayı kaldırmak (ölçüyle haklı çıkarsa); biçim algılamada yalnızca başlık baytlarını çözmek
- M11: ilk çalıştırmada `config/` örneklerini OS klasörüne kopyalayan `cuzdan kur-ayar`/`init` komutu
