# M02 — CSV içe aktarma

## 1. Bu aşamada ne yaptık?
`cuzdan ice-aktar <dosya> --bicim <ad>` artık bir banka ekstresini okuyor, işlemleri tablo olarak basıyor ve sonunda gelir, gider, okunan ve hatalı satır sayısını özetliyor. Banka biçimleri koda değil `config/bicimler.toml` dosyasına yazılıyor: ayırıcı, tarih biçimi, kodlama (UTF-8 ya da Windows-1254) ve sütun eşlemesi. `"1.234,56 TL"` gibi Türkçe tutarlar `Money`'ye çevriliyor. Bozuk satırlar tüm içe aktarmayı çökertmiyor; satır numarasıyla listelenip geçerli satırlar yine de okunuyor. Henüz hiçbir şey kaydedilmiyor (M04).

## 2. Kodu okuma sırası
1. `src/error.rs`: Tüm hata enum'ları. `MoneyParseError`, `ConfigError`, `ImportError`, `RowErrorKind` / `RowError`. İlk bakışta `thiserror` ve `#[from]` kalıbını gör.
2. `src/money.rs`, `impl FromStr for Money` ve altındaki yardımcılar (`strip_currency_suffix`, `split_sign`, `is_valid_integer_part`, `parse_fraction`). Önce dosyanın sonundaki `parse_*` testlerini oku; kenar durumları orada.
3. `src/encoding.rs`: `Encoding::decode`. Baytlar (`&[u8]`) → sahipli `String`.
4. `src/format.rs`: serde modelleri; `AmountLayout` etiketli enum'u ve `FormatFile::into_format` (`self` tüketen metod). Yanında `config/bicimler.toml`.
5. `src/parser.rs`: `StatementParser` trait'i, `ImportReport`, `ConfigurableCsvParser::parse_statement`, ardından `resolve_columns`, `parse_row`, `field<'r>`. Okuma sırası: önce `parse_statement`'ın döngüsü (hataları toplama), sonra `parse_row` (parse, don't validate).
6. `src/main.rs`: `run_import`, `load_format` (`impl AsRef<Path>`), `print_report`. `anyhow` yalnızca burada.
7. `tests/import_fixtures.rs` ve `tests/fixtures/*.csv`: Üç sentetik ekstrenin baştan sona sınanması.

**Kavram haritası** (asıl açıklamalar kodda `[OGREN]` yorumlarında):
- `&str` ile `String`: `encoding.rs` (`decode` neden `String` döner), `error.rs` (hata neden sahipli kopya taşır), `money.rs` (`strip_currency_suffix` neden `&str` döner, kopyalamaz).
- `Result` ve `?`: `parser.rs`, `parse_row` içinde `?` hem `RowErrorKind`'a hem de `From` ile `MoneyParseError` → `RowErrorKind::InvalidAmount` dönüşümüne dikkat et.
- İlk trait tanımın: `StatementParser`.
- serde etiketli enum: `AmountLayout`.

## 3. Tasarım kararları
- Hata yönetimi stratejisi (tipli enum'lar, hataları toplamak): [0004](../kararlar/0004-hata-yonetimi-stratejisi.md)
- Banka biçimleri yapılandırmayla: [0005](../kararlar/0005-bicimler-yapilandirma-ile.md)
- **Parser dosya açmaz, `&str` alır.** Dosya okuma ve kodlama çözme `main.rs`'in işi. Parser testleri bellekteki metinle çalışır, diske ihtiyaç yoktur.
- **Parse, don't validate:** `ConfigurableCsvParser::new` ayırıcıyı bir kez doğrular; başarılı dönen nesne her zaman geçerlidir. Satırlardan çıkan `Transaction` içinde `Money` ve `NaiveDate` zaten geçerli tiplerdir; sonraki kodun tekrar kontrol etmesi gerekmez.
- **Belirsizlik yerine ret:** `"1234.56"` (ABD biçimi) ve `"1,234"` (3 ondalık) hata verir. Sessizce yanlış okumak (100 kat sapma) bozuk satırdan çok daha pahalı.
- Fixture'lar tamamen sentetik. Tırnaklı alan (`"KAFE, TATLI"`, `"-85,50 TL"`) bilerek eklendi: Türkçe tutarda ondalık ayırıcı virgül olduğu için `,` ayırıcılı dosyalarda tırnak zorunlu.

**Crate seçimleri** (yeni bir crate eklemeden önce "gerçekten gerekli mi?" sorusu):

| Crate | Neden | Alternatifler ve neden seçilmedi |
|---|---|---|
| `csv` | Tırnaklı alan, ayırıcı ve satır numarası takibi doğru çalışıyor. | `line.split(';')` ile elle ayırma: tırnak içindeki ayırıcıda bozulur. |
| `serde` + `toml` | Yapılandırmayı struct'a ve enum'a derleme zamanı kodla okur. TOML yorum satırı destekler ve insan için okunaklı. | JSON: yorum satırı yok. RON/YAML: ekosistemde daha az yaygın ya da daha çok tuzaklı. Elle ayrıştırma: hata mesajları ve etiketli enum için çok kod. |
| `encoding_rs` | Windows-1254 → UTF-8 çevirisi; Firefox'un kullandığı olgun kütüphane. | Eski `encoding` crate'i: ekosistemde yerini `encoding_rs`'e bıraktı. Elle tablo: 128 karakterlik tabloyu yanlış yazma riski. |
| `thiserror` | Kütüphane hatalarında `Display`/`Error` kodunu üretir. | Elle yazmak: tekrar eden kod. `anyhow` kütüphanede: tip kaybı (bkz. ADR 0004). |
| `anyhow` | Yalnızca `main.rs`'te; her hatayı tek tipe toplar, `.with_context` ile bağlam ekler. | `Box<dyn Error>`: bağlam eklemek zor. `main`'de de tipli enum: uygulama katmanında fazla tören. |

`chrono` için ek özellik açılmadı: `parse_from_str` yalnızca `std` ile çalıştı (ADR 0003'teki çekince boşa çıktı).

## 4. Derleyici günlüğü

**E0106, eksik ömür belirteci (gerçek, `parser.rs`)**
```text
error[E0106]: missing lifetime specifier
fn field(record: &StringRecord, index: usize, column_name: &str) -> Result<&str, RowErrorKind>
  = help: this function's return type contains a borrowed value, but the signature
          does not say whether it is borrowed from `record` or `column_name`
help: consider introducing a named lifetime parameter
fn field<'a>(record: &'a StringRecord, ..., column_name: &'a str) -> Result<&'a str, ...>
```
Neden: İki referans girdisi, bir referans çıktısı. Ömür eleme kuralları burada çıkarım yapamaz. Çözüm: `fn field<'r>(record: &'r StringRecord, column: &Column) -> Result<&'r str, ..>`. Derleyicinin önerdiği `'a` ikisini birbirine bağlardı; oysa sonuç yalnızca `record`'dan ödünç alıyor (`column` yalnızca hata mesajı için kopyalanıyor). Öğrettiği: ömür, "bu çıktı hangi girdiden geliyor?" sorusunun cevabıdır; derleyici önerisi çalışır ama her zaman en doğrusu değildir. (M01'de bu hatayı bilerek tetiklemiştik; şimdi gerçek kodda kendiliğinden çıktı.)

**E0382, taşınmış değerin ödünç alınması (deney, `format.rs`)**
Bu hatayı geliştirirken almadım; `into_format` içinde `available` hesabını bilerek `self.formats.into_iter()`'den SONRAYA alıp derleyici çıktısını kaydettim, sonra dosyayı geri aldım.
```text
error[E0382]: borrow of moved value: `self.formats`
 let found = self.formats.into_iter().find(..);   // `self.formats` moved due to this method call
 let available = self.formats.iter()...           // value borrowed here after move
note: `into_iter` takes ownership of the receiver `self`
help: you can `clone` the value and consume it, but this might not be your desired behavior
```
Neden: `into_iter()` listeyi tüketir. Çözüm: hata mesajı için adları listeyi tüketmeden ÖNCE topla (kodda böyle). Derleyicinin `.clone()` önerisi çalışır ama CLAUDE.md'ye göre son çare; burada gerekmiyor. Öğrettiği: işlem sırası da sahiplik kararıdır.

**Hiç hata almadığım ama dikkat edilmesi gereken yerler**
- `ConfigError` `PartialEq` türetiyor; `toml::de::Error` buna izin veriyor. `csv::Error` izin vermediği için `RowErrorKind::Malformed` içinde `String` tuttum, `ImportError` ise `PartialEq` türetmiyor.
- `&text[text.len() - 2..]` bir karakterin ortasına denk gelirse panik atar (`"1ş2"` testi). `is_char_boundary` kontrolü bu yüzden var.

## 5. İleri okuma
- The Rust Book: 9 (Error Handling, özellikle `?` ve `From`), 10.3 (Lifetimes), 10.2 (Traits), 8.2 (Strings)
- Rust by Example: Error handling (`?`, `Box<dyn Error>`, wrapping errors), `FromStr`
- `serde.rs`: Enum representations (internally tagged)
- `thiserror` ve `anyhow` README'leri; `csv` crate'inin Tutorial'ı
- `encoding_rs` dokümanı: `decode_without_bom_handling_and_without_replacement`
