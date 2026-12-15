# M15 — İşlemler tablosu

## 1. Bu aşamada ne yaptık?
Masaüstü uygulamasında İşlemler ekranı (`2`) artık çalışıyor. Ayın işlemleri bir tabloda duruyor;
açıklamada arama yapılabiliyor (`/` ile odaklanılır, Türkçe harf ve büyük/küçük harf duyarsız).
Tablo kategoriye ve "en az" tutara göre süzülebiliyor; Tarih ve Tutar başlıklarına tıklayınca
sıralanıyor. `j`/`k` satırlar arasında gezdiriyor, `Enter` sağdaki ayrıntı panelini açıp kapatıyor.
Panel işlemi ve **kategorisinin nedenini** gösteriyor: "Kural: açıklama "migros" içeriyor" ya da
"Hiçbir kural eşleşmedi". Süzgeç değişince seçili işlem hâlâ listedeyse seçili kalıyor. Tablo
100.000 işlemde de akıcı (ölçümler ADR 0022'de).

## 2. Kodu okuma sırası
1. `crates/cuzdan-core/src/rules.rs`: `MatchKind`, `RuleMatch<'a>`, `Matcher::find`, sonra
   `RuleSet::explain`. `categorize` artık `explain`'in üstüne kurulu (tek doğruluk kaynağı).
   `find` üstündeki `[OGREN]` ömür kısaltmasını (elision) anlatıyor: dönen `&str` neden `&self`'e
   bağlı.
2. `crates/cuzdan-gui/src/table.rs`: aşamanın çekirdeği, iced'siz. Şu sırayla oku:
   - `TableQuery` ve `Sort::toggled`.
   - `TableData`: özel alanlar ve değişmez (invariant) üzerine `[OGREN]` yorumu.
   - `apply`: `Vec<&'a Transaction>`, yineleyici zinciri ve `zip`.
   - `sort_rows`: kararlı sıralama ve `Reverse`; `[DIKKAT]` yorumunu kaçırma.
   - `keep_selection`, `position`, `step`: seçim neden kimlikle tutuluyor.
   - `visible_rows`, `rows_in`, `row_top`, `scroll_to_reveal`: satır penceresi ve
     `f32 ↔ usize` dönüşümleri.
   - `reason`: ömrü yalnızca kurallara bağlı dönüş.
   Testler her davranışın örneği.
3. `crates/cuzdan-gui/benches/table.rs`: neyin nasıl ölçüldüğü. Sonuçlar ADR 0022'de.
4. `data.rs`, `load`: `month_transactions` satırındaki "son kullanımdan sonra taşıma" yorumu.
5. `state.rs`:
   - `TableState` (durumda ne var, ne yok) ve yeni `Message`/`Effect` kolları (`Effect` neden
     artık `Eq` değil).
   - `update` içindeki tablo kolları, `after_query_change`, `refresh_selection`.
   - `step_selection` ve `rows_of`: derleyici günlüğündeki E0506'nın çözümü.
   - `parse_min_amount`. Testler `// --- İşlemler tablosu ---` başlığının altında.
6. `app.rs`: `map_key` (yeni tuşlar ve yakalanan tuşlar üzerine `[DIKKAT]`), ardından `perform`
   içindeki `Effect::FocusSearch` / `Effect::ScrollTableTo` → widget işlemleri (`operation`).
7. `view.rs`: `transactions` → `category_chips` → `transaction_table` (satır penceresi burada
   uygulanıyor) → `table_row` → `detail` → `reason_text`.
8. `crates/cuzdan-cli/src/main.rs`: `Command::Gui`'ye eklenen `--kurallar` ve
   `load_rules_or_default`.

## 3. Tasarım kararları
- **Liste türetilir, seçim kimlikle tutulur, satırlar pencereyle çizilir.** Ölçümler ve "akıcı"nın
  tanımı (bir kare, 16,7 ms): [ADR 0022](../kararlar/0022-tablo-verisi-turetilir-secim-kimlikle.md).
- **Önce ölç, sonra iyileştir.** İlk sürümde arama her satırı her tuşta normalize ediyordu. Ölçüm
  16,4 ms gösterdi, yani bir karenin tamamı. Normalize edilmiş açıklamalar yüklemeye (`TableData`)
  taşındı ve arama 3,3 ms'ye indi. Geri kalan her şey ilk hâliyle yeterince hızlıydı;
  dokunulmadı.
- **Neden ayrıntısı çekirdekte.** "Hangi kural, hangi kalıp" bilgisi kural motorunun içinde
  (`RuleSet::explain`); arayüz yalnızca kayıtlı kategoriyle karşılaştırıp beş durumdan birini seçiyor
  (`table::Reason`). TUI ve CLI de aynı fonksiyonu kullanabilir.
- **Panel açıkken Kategori sütunu gizlenir.** En küçük pencerede (1024 px) Açıklama sütununa hiç yer
  kalmıyordu; ekran denemesinde görüldü. Kategori panelde zaten yazıyor.
- **"En az" mutlak değere bakar.** 500 ₺ hem 500 ₺'lik gideri hem geliri kapsar. Geçersiz metin
  süzgeci kaldırır ve kutu kırmızıya döner, eski değerde takılı kalmaz.
- **Ertelenenler.** EKRANLAR'daki "kaynak dosya ve satır" bilgisi saklanmıyor (bir şema göçü ister)
  → M17 (İçe aktarma ekranı). "Kategoriyi değiştir" → M16 (Kategorisiz kutusu ile aynı akış).
  `Enter` şimdilik yalnızca paneli açıp kapatıyor. Parmak izi panelde yok: `fingerprints` bir
  işlemin kaçıncı tekrar olduğunu bütün listeye bakarak bulur, tek işlem için yanıltıcı olurdu.
  Yerine kayıt numarası gösteriliyor.

## 4. Derleyici günlüğü

**E0506: cannot assign to `self.table.selected` because it is borrowed**
```text
let rows = self.visible_rows();
           ---- `self.table.selected` is borrowed here
self.table.selected = table::step(&rows, self.table.selected, forward);
^^^^^^^^^^^^^^^^^^^ `self.table.selected` is assigned to here but it was already borrowed
match table::position(&rows, self.table.selected) {
                      ----- borrow later used here
```
- **Neden:** `visible_rows(&self)` bir METOT. İmzası "`self`'in tamamını ödünç alıyorum ve dönen
  referanslar ondan geliyor" diyor. Derleyici metodun gövdesine bakmaz, yalnızca imzaya güvenir.
  `rows` yaşadıkça `self`'in hiçbir alanına yazılamaz. Aynı kalıp `refresh_selection`'da hata
  VERMEDİ: orada `rows` atamadan sonra kullanılmıyor, ödünç son kullanımda bitiyor (NLL).
- **Çözüm:** serbest bir fonksiyon, `rows_of(&self.data, &self.table.query)`. Artık ödünç yalnızca
  iki alana ait; `self.table.selected` ayrı bir alan olduğu için ona yazmak serbest.
- **Ne öğretiyor:** Rust bir fonksiyonun içinde **ayrık alan ödünçlerini** (disjoint field borrows)
  ayırt eder, ama metot sınırını geçince edemez. C#'ta böyle bir kısıt yok; Rust'ta bu,
  "aynı veriye aynı anda hem okuyan hem yazan iki yol olamaz" kuralının bedeli. Çözüm hemen hep
  aynı: ödüncü daralt (yalnızca gereken alanları ver).

**E0004: non-exhaustive patterns: `Effect::FocusSearch` and `Effect::ScrollTableTo(_)` not covered**
- **Neden:** `state.rs`'de `Effect`'e iki yeni kol eklendi; `app.rs`'deki `match effect` onları
  bilmiyordu.
- **Çözüm:** iki kolu da `perform`'a ekledik (`operation::focus`, `operation::scroll_to`).
- **Ne öğretiyor:** `match`'in eksiksizlik (exhaustiveness) denetimi bir yapılacaklar listesi gibi
  çalışır. Yeni bir yan etki eklemek, onu yürütmeyi unutmayı imkânsız kılar. `_ => {}` gibi bir
  "geri kalanı" kolu yazmamamızın sebebi bu: o kol bu hatayı susturur.

**E0255: the name `text_input` is defined multiple times**
```text
use iced::widget::{button, container, text_input};
                                      ---------- previous import of the value `text_input` here
pub fn text_input(palette: Palette, invalid: bool) -> impl Fn(&Theme, text_input::Status) ...
```
- **Neden:** `theme.rs` hem `text_input` modülünü içe aktarıyor (stil tipleri için:
  `text_input::Style`) hem de aynı adla bir fonksiyon tanımlıyordu. `iced::widget::text_input` hem
  bir modül hem bir fonksiyondur; `use` ikisini birden getirir. Fonksiyon adı da değer ad alanında
  (value namespace) çakıştı.
- **Çözüm:** stil fonksiyonunun adı `theme::input` oldu.
- **Ne öğretiyor:** Rust'ta adların iki ayrı ad alanı var: tipler/modüller ve değerler/fonksiyonlar.
  Bir `use` ikisine birden ad getirebilir. M14'teki gölgeleme (glob içe aktarma) olayının tersi:
  orada glob'u yerel tanım sessizce ezdi; açık (`use a::b`) içe aktarmada ise çakışma hatadır.

## 5. İleri okuma
- The Rust Book, 4.2 "References and Borrowing" ve 5.3 "Method Syntax" (`&self` ödüncü).
- The Rustonomicon, "Splitting Borrows" (ayrık alan ödünçleri ve sınırları).
- `std` dokümanı: `slice::sort_by_key` (kararlılık garantisi) ve `std::cmp::Reverse`.
- Rust Reference, "Numeric cast" (`as`; kayan noktalı sayıdan tamsayıya doyuran dönüşüm, Rust 1.45).
- iced 0.14: `widget::operation` (`focus`, `scroll_to`), `scrollable::Viewport`, `Row::wrap`.
- criterion kullanım kılavuzu: `iter_batched` ve `BatchSize` (kurulum süresini ölçümden ayırmak).
