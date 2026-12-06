# M03 — Kural tabanlı kategorilendirme

## 1. Bu aşamada ne yaptık?
`cuzdan ice-aktar` artık her işleme açıklamasına bakarak bir kategori atıyor. Kurallar kodda değil `config/kurallar.toml` dosyasında: "açıklama `migros` içeriyorsa Market" gibi. Eşleştirme Türkçe harfe duyarlı bir normalizasyondan geçiyor, bu yüzden `MİGROS`, `Migros` ve `ığdır`/`IĞDIR` aynı kabul ediliyor. Kategorisi bulunamayan işlemler tabloda `-` ile görünüyor ve ayrıca listeleniyor; sonda kategori başına gider özeti de var. Bunun için `Category` kapalı bir enum'dan `Category(String)` newtype'ına çevrildi.

## 2. Kodu okuma sırası
1. `src/normalize.rs`: `normalize` ve testleri. Dosyanın başındaki `[DIKKAT]` yorumu (`to_lowercase()` neden Türkçe'de yanlış) ve `chars()` ile `bytes()` farkı.
2. `src/category.rs`: Yeni `Category(String)`. `git diff m02 m03 -- src/category.rs` ile eski enum'la karşılaştır.
3. `src/rules.rs`:
   - `Matcher` ve `Matcher::matches` (closure'lar, `any`).
   - `Rule`, `RuleSet` (neden ömür parametresi yok?).
   - `RuleSet::new` (kararlı sıralama), `categorize` (`find_map`), `categorize_all` (`&mut [..]`).
   - En sonda `RawRule::into_rule`: ham TOML → doğrulanmış `Rule`.
4. `config/kurallar.toml`: Kuralların gerçek hâli ve üstteki yorumlar.
5. `src/summary.rs`, `expense_by_category`: `HashMap`, `entry().or_insert()`, `as_ref()`.
6. `src/error.rs`: `CategoryError`, `RuleError`.
7. `src/main.rs`: `load_rules`, `run_import` içindeki `categorize_all(&mut ..)`, `print_report`.
8. `tests/import_fixtures.rs`: dosyanın sonundaki "M03" bölümü.

**Kavram haritası** (asıl açıklamalar kodda `[OGREN]` yorumlarında):
- Closure'lar ve `Fn` / `FnMut` / `FnOnce`: `Matcher::matches` üstündeki yorum, M02'deki `ok_or_else` ile bağlantılı.
- `find`, `find_map`, `any`: `rules.rs`.
- `HashMap` ve `entry` API'si: `summary.rs`.
- Değiştirilebilir ödünç alma (`&mut`): `categorize_all`.
- Referans tutan struct neden gerekmedi: `RuleSet` üstündeki yorum.

## 3. Tasarım kararları
- `Category` enum yerine newtype: [0006](../kararlar/0006-kategori-icin-newtype.md)
- Kural önceliği ve çakışma çözümü: [0007](../kararlar/0007-kural-eslesme-sirasi.md)
- **Normalizasyon neye uygulanır?** Açıklamaya ve `iceren`/`baslar` kalıplarına. Regex kalıbına uygulanmaz (`\d` bozulur); bu yüzden regex küçük ASCII yazılır. Bu bir ödünleşim: kullanıcıya küçük bir kural öğretir, karşılığında regex'in gücünü korur.
- **Ham → doğrulanmış tip (`RawRule` → `Rule`):** serde "tam olarak bir eşleştirici alanı" kuralını ifade edemediği için üç `Option` alanı okuyup `into_rule` içinde doğruluyoruz. `Rule` artık yalnızca geçerli durumları taşır (M02'deki "parse, don't validate" ilkesinin devamı).
- **TOML alan adları:** `kurallar.toml` ROADMAP'teki örneğe uyarak Türkçe (`kategori`, `iceren`, `oncelik`), `bicimler.toml` ise M02'de İngilizce alan adlarıyla yazılmıştı. Tutarsızlık bilinçli değil, ROADMAP örneğini izlemenin yan etkisi; istersen M05'te birini diğerine hizalarız.
- **`regex` crate'i:** Neden: `\b(bim|sok)\b` gibi kelime sınırı gerekli. `iceren` alt dizge aradığı için `sok` kelimesi `sokak` içinde de eşleşir. Alternatifler: kendi joker karakter eşleştiricimiz (kelime sınırı için yetersiz), `fancy-regex` (geriye dönük izleme ve lookaround destekler, ama bu yüzden kötü kalıplarda üstel süreye girebilir), `glob` (dosya yolları için). `regex` doğrusal zamanlıdır, kullanıcının yazdığı bir kalıp programı kilitleyemez.

## 4. Derleyici günlüğü

**Derleyici güdümlü refactor: hatalar dalgalar hâlinde gelir.** `Category` enum'unu `struct`'a çevirdim ve başka hiçbir dosyaya dokunmadan `cargo build` çalıştırdım. Derleyici "yapılacaklar listesini" üç dalgada verdi:

*Dalga 1: `E0599`, ad çözümleme (`demo.rs`'teki her `Some(Category::...)` için bir hata)*
```text
error[E0599]: no associated function or constant named `Groceries` found for struct `Category`
16 |  (2, "MİGROS ANKARA", -125_075, Some(Category::Groceries)),
```
Neden: Kaldırdığım varyantlar hâlâ kullanılıyordu. Çözüm: `demo.rs`'te kategoriler artık ad (`Some("Market")`) ve `Category::new` ile kuruluyor.

*Dalga 2: `E0599`, bu kez `summary.rs`*
```text
error[E0599]: no associated function or constant named `ALL` found for struct `Category`
55 |     for category in Category::ALL {
```
Neden: Derleyici ilk dalgayı bitirmeden bu hatayı göstermedi; ad çözümleme hataları temizlenince yeni dosya göründü. Öğrettiği: "hata listesi bitti" demek "iş bitti" demek değil; her dalga bir sonraki aşamaya geçmenin kapısı.

*Dalga 3: `E0507`, ödünç alma denetimi (borrow checker)*
Bu hatayı görmek için `Category::ALL` ve `Category::Other` yerlerini asgari şekilde yamadım ve derlemeyi tekrar çalıştırdım:
```text
error[E0507]: cannot move out of `t.category` which is behind a shared reference
60 |   .filter(|t| t.category.unwrap_or(Category::other()) == category)
   |                ^^^^^^^^^^ move occurs because `t.category` has type `Option<Category>`,
   |                           which does not implement the `Copy` trait
help: consider cloning the value if the performance cost is acceptable
   |   t.category.clone().unwrap_or(...)
```
Neden: Eskiden `Category` `Copy`'ydi, `unwrap_or` değeri kopyalıyordu. `String` içerince `Copy` gitti; `unwrap_or` içeriği TAŞIMAK ister ama `t` yalnızca ödünç alınmış. Çözüm: `as_ref()` ile `Option<&Category>` elde et, `unwrap_or(&other)` kullan. Derleyicinin önerdiği `.clone()` çalışırdı ama her işlemde gereksiz bir `String` kopyası olurdu (CLAUDE.md: son çare). Öğrettiği: `Copy` kaybı bir API değişikliğidir; derleyici onu tüm kullanım yerlerinde bulur.

**E0277, `regex::Error: Eq` sağlanmıyor (gerçek, `error.rs`)**
```text
error[E0277]: the trait bound `regex::Error: Eq` is not satisfied
99  | #[derive(Debug, Clone, PartialEq, Eq, Error)]
124 |     source: regex::Error,
```
Neden: `#[derive(Eq)]`, TÜM alanların `Eq` olmasını ister. `regex::Error` `PartialEq` uygular ama `Eq` uygulamaz. Çözüm: `RuleError`'dan `Eq`'yu kaldırdım; testler zaten `matches!` kullanıyor. Öğrettiği: bir tipin derive'ları, içerdiği tiplerin yeteneklerinin kesişimidir. `Eq` ile `PartialEq` farkı: `Eq` "eşitlik yansımalıdır (`a == a`)" sözüdür; içerdiğiniz tip (`regex::Error`) bu sözü vermediyse sizin tipiniz de veremez.

**Hiç hata almadığım ama dikkat edilmesi gereken yerler**
- `HashMap<&Category, Money>` bir ömür parametresi gerektirmedi: harita fonksiyonun içinde doğup ölüyor ve anahtar olarak aldığı referanslar (`other` ve işlemler) ondan uzun yaşıyor.
- `serde(deny_unknown_fields)` ile `flatten` birlikte güvenilir çalışmaz (serde belgelerinde uyarı var). Bu yüzden `RawRule`'da `flatten` kullanmadım, üç `Option` alanı tercih ettim.
- `HashMap` dolaşma sırası belirsiz. Yalnızca tutara göre sıralasaydım, eşit tutarlı iki kategorinin sırası çalıştırmadan çalıştırmaya değişebilirdi; bu yüzden ada göre ikinci bir anahtar ekledim ve test yazdım (`equal_totals_are_ordered_by_name_so_output_is_stable`).

## 5. İleri okuma
- The Rust Book: 8.3 (HashMap), 13.1 (Closures), 13.2 (Iterators), 4.2 (References and Borrowing, `&mut`), 6.2 (`Option`)
- Rust by Example: Closures (Capturing), HashMap, Iterator::find
- `std::collections::hash_map::Entry` dokümanı; `Option::as_ref`, `Option::cloned`, `bool::then_some`
- `regex` crate'i: "Syntax" bölümü (`\b`, gruplar); `regex` belgesindeki performans/doğrusal zaman notu
- Unicode: "Turkish i problem" (Türkçe `İ`/`ı` sorunu), kısa bir okuma
- **Önerilen alıştırma (ayrı dalda):** "Tutar şu değerden büyükse" koşulunu destekleyen yeni bir `Matcher` varyantı. Derleyici `match` içindeki eksik kolları gösterecek; ama `matches` yalnızca metin aldığı için imzanın nasıl değişmesi gerektiğini düşün.
