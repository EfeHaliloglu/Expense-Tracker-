# M06 — Excel ve çoklu banka biçimi

## 1. Bu aşamada ne yaptık?
`cuzdan ice-aktar ekstre.xlsx` artık Excel ekstrelerini de okuyor ve `--bicim` yazmak zorunda değilsin: program dosyanın başlığına (ve Excel ise ilk baytlarına) bakıp tanımlı biçimlerden uygun olanı kendisi seçiyor ve "Biçim otomatik algılandı: ..." diyor. Tanınmayan dosyada hangi iki biçime en çok benzediğini ve hangi sütunların eksik olduğunu söylüyor. `cuzdan bicimler` tanımlı CSV ve Excel biçimlerini listeliyor.

## 2. Kodu okuma sırası
1. `src/parser.rs`: önce `StatementInput`, `Confidence`, `Detection`, sonra trait `StatementParser` (başındaki `[OGREN]` yorumu dyn uyumluluğu anlatıyor). Ardından CSV'nin `impl StatementParser` bloğundaki `detect` ve `parse`; eski `parse_statement` artık `parse_text`.
2. `src/format.rs`: `ExcelFormatConfig`, `ColumnMapping::required_columns`, `FormatFile.excel_formats`. `config/bicimler.toml` içindeki `[[excel_format]]` bloğu.
3. `src/excel.rs`: `ExcelParser` (`looks_like_excel`, `load_range`, `detect`, `parse`), hücre yardımcıları (`cell_text`, `cell_amount`) ve sınır fonksiyonu `number_to_money` (içindeki `[DIKKAT]`).
4. `src/registry.rs`: `FormatRegistry` (`Vec<Box<dyn StatementParser>>`), `by_name` ve `detect`, `DetectError` ve `no_match_message` (alıştırma).
5. `src/main.rs`: `run_import` içindeki `let parser: &dyn StatementParser = match format_name { ... }` ve `run_formats`; `src/render.rs`: `render_formats`.
6. `tests/fixtures/uret_xlsx.py` (fixture nasıl üretildi), `tests/detect_fixtures.rs`, `tests/cli_import.rs` sonundaki M06 testleri.

## 3. Tasarım kararları
- Generic mi trait nesnesi mi: [0011](../kararlar/0011-generic-mi-trait-object-mi.md). Kısa kural: tür çalışma zamanında seçiliyorsa `dyn`, derleme zamanında seçiliyorsa generic. M04'teki repository generic kaldı.
- **Parser artık baytı alır, metni değil.** M02'de "parser dosya açmaz, `&str` alır" demiştik; Excel ikili olduğu için `&str` yetmez. Sınır, "IO yok" ilkesini koruyacak biçimde `StatementInput { file_name, bytes }`'a kaydı: yine dosya AÇILMAZ, bellekteki bayt verilir. CSV kodlamayı kendisi çözer (`parse_text` testler için kaldı).
- **Güven puanı tamsayı ve "tam eşleşme" kuralı** (ADR 0011): kısmi eşleşme otomatik seçilmez, yalnızca ipucu olur.
- **Excel sayıları:** `f64` yalnızca sınır fonksiyonunda, kuruşun katı değilse hata (ADR 0011 "Sınırlar").
- **Fixture:** Elle yazılmış ve sabit zaman damgalı bir `.xlsx`; gerçek ekstre değil, `uret_xlsx.py` ile her seferinde bayt bayt aynı üretilir.

## 4. Derleyici günlüğü

**E0038, trait dyn uyumlu değil (deney, `parser.rs`)**
Geliştirirken almadım; trait'e bilerek bir generic metot ekleyip çıktıyı kaydettim, sonra geri aldım.
```text
error[E0038]: the trait `StatementParser` is not dyn compatible
 83 |     parsers: Vec<Box<dyn StatementParser>>,
    |                      ^^^^^^^^^^^^^^^^^^^ `StatementParser` is not dyn compatible
125 |     fn read_from<R: std::io::Read>(&self, _source: R) {}
    |        ^^^^^^^^^ ...because method `read_from` has generic type parameters
```
Neden: `dyn` çağrısı vtable'dan yapılır; vtable'da her olası `R` için ayrı bir satır olamaz, çünkü `R` derleme zamanında bilinmez. Hata, trait'in kendisinde değil, onu `dyn` olarak kullandığımız YERDE çıkıyor; ipucu `...because method ... has generic type parameters` satırında. Çözüm: generic'i kaldır (`&[u8]` al) ya da metoda `where Self: Sized` ekleyerek onu `dyn`'dan gizle. Öğrettiği: bir trait'i `dyn` yapmak, trait tasarımına kısıt koyar; `Self` döndürmek (`fn clone(&self) -> Self`) de aynı nedenle yasak.

**Clippy `unnecessary_sort_by` (gerçek, `registry.rs`)**
`scored.sort_by(|a, b| b.1.confidence.cmp(&a.1.confidence))` için `sort_by_key` ile `Reverse` önerdi. Öğrettiği: "büyükten küçüğe" sıralama için karşılaştırmanın tarafını çevirmek yerine `std::cmp::Reverse` sarmalayıcısı kullanılır (M05'te raporda da aynısını kullandık).

**Test hatası, elle metin dilimleme (gerçek, `registry.rs` testi)**
Bir TOML bloğunu `text.find("[[format]]")` ile dilimlemeye çalıştım; arama, dosyanın başındaki YORUM satırındaki `[[format]]` yazısını buldu ve TOML bozuldu. Ders: testte yapılandırmayı ayrıştırarak ya da küçük bir sabit şablondan üreterek kur; metni konum aratıp kesme (kırılgan). `ONE_FORMAT` sabitine geçtim.

**Hiç hata almadığım ama dikkat edilmesi gerekenler**
- `Cursor<&[u8]>` bir ömür parametresi taşır (`Workbook<'a>`); `open` fonksiyonu dönen değeri girdiye bağlamak için `Result<Workbook<'_>, _>` yazıyor, ömür elision bunu çözüyor.
- `static EMPTY: Data = Data::Empty;` ile "hücre yok" durumunda her seferinde yeni değer üretmeden referans döndürüyoruz (`excel::cell`). `static` programın tamamında yaşar, bu yüzden referansı istediğimiz kadar uzun tutabiliriz.
- `match full_matches.as_slice() { [one] => .., [] => .., several => .. }`: dilim desenleri (slice patterns) ile "tam bir eşleşme / hiç / birden çok" ayrımı tek `match`'te, `if len == 1` zincirinden daha okunur.

## 5. İleri okuma
- The Rust Book: 17.2 (Trait nesneleri), 10.2 (Traits), 15.1 (`Box<T>`), 18.3 (Pattern syntax: slice patterns)
- Rust Reference: "Dyn compatibility" (eski adıyla object safety)
- Rust by Example: Traits, `dyn`, `Box`
- `calamine` dokümanı: `Reader`, `Data`, `Range`, `open_workbook_auto_from_rs`
- Alıştırma (yapıldı): tanınmayan dosyada en yakın iki biçimi öneren hata mesajı. **Yeni alıştırma:** `[[excel_format]]`'a `sheet = "Sayfa2"` ekleyip `uret_xlsx.py`'ye ikinci sayfa ekle; yanlış sayfa adında hata mesajının mevcut sayfaları gösterdiğini doğrula.
