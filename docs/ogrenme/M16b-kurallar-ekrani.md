# M16b — Kurallar ekranı

## 1. Bu aşamada ne yaptık?
Masaüstündeki Kurallar ekranı (`6`) artık çalışıyor. Kurallar **denenme sırasıyla** listeleniyor:
önce büyük öncelik, eşitse dosyada önce yazılan. Her satırda şunlar var:

- kategori
- eşleşme türü ve kalıplar
- öncelik
- kuralın bu ay kaç işleme kategori verdiği

Bu ay hiç kazanmayan kural kırmızı bir `0` ile işaretli: ya hiç eşleşmiyor ya da önündeki bir kural
onu hep gölgeliyor.

Sağdaki "Bir açıklama dene" kutusuna (`/` ile odaklanılır) bir açıklama yazınca şunlar görünüyor:

- kuralların gördüğü normalize edilmiş metin (`MİGROS` → `migros`)
- kazanan kural ve nedeni
- eşleşip sırası gelmeyen kurallar (sarı)

Tablodaki satırlar da aynı renklerle işaretleniyor.

## 2. Kodu okuma sırası
1. `crates/cuzdan-core/src/rules.rs`:
   - `RuleSet::matching`, aşamanın çekirdeği. Tembel yineleyici; iki `[OGREN]` yorumu var:
     neden tek kaynak, ve dönen yineleyici hangi ömürleri yakalıyor (M05'teki `use<'a>`'nın tersi).
   - Ardından onun üstüne kurulu üç kullanım: `explain` (`next`), `trace` (`collect`),
     `win_counts` (her açıklama için `next`).
   - `RankedMatch`, `Trace::winner` / `shadowed` (`get(1..)` neden), `rules()`,
     `Matcher::kind` / `patterns`.
   - Testler: `trace_shows_the_winner_and_the_rules_that_would_have_matched`,
     `win_counts_count_only_the_winning_rule`.
2. `crates/cuzdan-gui/src/state.rs`:
   - `CachedCounts` ve `refresh_rule_counts`: M16a'daki `CachedPreview` ile aynı kalıp, daha
     küçük.
   - `Message::ProbeChanged` ve `Escape` / `FocusSearch` kollarındaki Kurallar dalları.
   - Testler `// --- Kurallar ekranı ---` başlığının altında.
3. `crates/cuzdan-gui/src/view/rules.rs`: `screen` → `rule_table` → `verdict_of` → `rule_row` →
   `probe_panel` → `outcome_box`. `screen`'deki `then(|| ..)` ve `probe_panel`'deki `clone`
   yorumları.
4. `crates/cuzdan-gui/benches/inbox.rs`: `kural_sayilari_*` ölçümleri.

## 3. Tasarım kararları
- **Tek eşleştirme kaynağı, "kazanma" sayısı, önbellekteki sayılar.** Ayrıntı ve ölçümler:
  [ADR 0024](../kararlar/0024-kurallar-ekrani-tek-eslestirme-kaynagi.md).
- **Sütunlar birleşti.** EKRANLAR §6 altı sütun sayıyordu. Ekran denemesinde en küçük pencerede
  Eşleşme sütununa ~100 px kaldı ve kalıplar her virgülde alt satıra kaydı. Kategori, eşleşme ve
  deneme sonucu artık tek hücrede: kategori + rozet ("kazanır" / "eşleşirdi, sırası gelmedi"),
  altında eşleşme. Sabit genişlikli sütunlar yalnızca sayılar (#, Öncelik, Bu ay).
- **Yalnızca dosya adı.** Tam yol en küçük pencerede satırı bölüyordu.
- **Salt okunur.** Kural düzenleme, silme ve sıralama Fikir Havuzu'nda: dosyanın tamamını yeniden
  yazmayı gerektiriyor, M16a'nın "sona ekle, geri alırken kes" modeli yetmiyor.

## 4. Derleyici günlüğü

Bu aşamada öğretici bir derleyici hatası alınmadı. Bir hata ise yalnızca edition 2024 sayesinde
çıkmadı; ne olacağını yazmak öğretici:

**(Edition 2021'de olurdu) E0700: hidden type captures lifetime that does not appear in bounds**
```text
fn matching<'r>(&'r self, normalized: &str) -> impl Iterator<Item = RankedMatch<'r>> {
                                      ---- hidden type `FilterMap<..>` captures the anonymous lifetime
```
- **Neden:** dönen yineleyicinin içindeki closure `normalized`'ı kullanıyor, yani yineleyici ondan
  ödünç alıyor. Edition 2021'de `impl Trait` dönüşü yalnızca adı yazılan ömürleri (`'r`) yakalardı.
  `normalized`'ın adsız ömrü sınırda yoktu, derleyici reddederdi.
- **Çözüm (2021'de):** `-> impl Iterator<..> + '_` ya da `+ use<'r, '_>`. 2024'te gerek yok:
  imzadaki bütün ömürler kendiliğinden yakalanır.
- **Ne öğretiyor:** M05'teki `with_category`'de tam tersi gerekmişti: yakalamayı `use<'a>` ile
  daraltmıştık, çünkü yineleyici argümandan ödünç ALMIYORDU. Kural: yeni varsayılan "her şeyi
  yakala", `use<..>` onu daraltmak için. Ödünç gerçekten varsa hiçbir şey yazmaya gerek yok.

## 5. İleri okuma
- The Rust Book 13.2 "Processing a Series of Items with Iterators" (tembellik, `next`).
- Rust Reference, "Impl trait type → Capturing" ve edition guide, "RPIT lifetime capture rules"
  (2024).
- `std` dokümanı: `Iterator::enumerate`, `filter_map`, `slice::get` (aralıkla).
- iced 0.14: `rich_text` ve `span`, `container::Style` ile rozet.
