//! İşlemler tablosunun saf mantığı: süzme, sıralama, seçim, satır penceresi ve "neden" açıklaması.
//!
//! Burada iced yok. Tablonun gösterdiği liste DURUM değildir: her seferinde işlemlerden ve
//! sorgudan (`TableQuery`) yeniden türetilir (`apply`). Durumda yalnızca kullanıcının seçtikleri
//! (sorgu, seçili işlemin kimliği) durur. Gerekçe ve ölçüm: ADR 0022.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::ops::Range;

use cuzdan_core::category::Category;
use cuzdan_core::money::Money;
use cuzdan_core::normalize::normalize;
use cuzdan_core::rules::{RuleMatch, RuleSet};
use cuzdan_core::transaction::Transaction;

// --- Sorgu ------------------------------------------------------------------------------------

/// Kategori süzgeci.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CategoryFilter {
    /// Bütün işlemler.
    #[default]
    All,
    /// Yalnızca kategorisi olmayanlar.
    Uncategorized,
    /// Yalnızca bu kategoridekiler.
    Only(Category),
}

/// Sıralanabilen sütunlar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    /// Tarih.
    Date,
    /// Tutar (işaretli: giderler eksi).
    Amount,
}

/// Sıralama yönü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Küçükten büyüğe (eskiden yeniye; en büyük giderden gelire).
    Ascending,
    /// Büyükten küçüğe.
    Descending,
}

/// Hangi sütuna, hangi yönde sıralandığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort {
    /// Sütun.
    pub column: SortColumn,
    /// Yön.
    pub direction: Direction,
}

impl Default for Sort {
    /// Varsayılan: en yeni işlem üstte.
    fn default() -> Self {
        Sort {
            column: SortColumn::Date,
            direction: Direction::Descending,
        }
    }
}

impl Sort {
    /// Başlığa tıklanınca: aynı sütunsa yön çevrilir, başka sütunsa o sütunun doğal yönüyle başlanır.
    ///
    /// Doğal yönler: tarih için en yeni üstte, tutar için en büyük GİDER üstte. Tutarlar işaretli
    /// olduğu için en büyük gider (−892) en küçük sayıdır; yani "küçükten büyüğe".
    pub fn toggled(self, column: SortColumn) -> Sort {
        if self.column == column {
            let direction = match self.direction {
                Direction::Ascending => Direction::Descending,
                Direction::Descending => Direction::Ascending,
            };
            return Sort { column, direction };
        }
        let direction = match column {
            SortColumn::Date => Direction::Descending,
            SortColumn::Amount => Direction::Ascending,
        };
        Sort { column, direction }
    }
}

/// Tablonun sorgusu: arama, süzgeçler, sıralama.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableQuery {
    /// Açıklamada aranan metin (Türkçe harf ve büyük/küçük harf duyarsız). Boşsa süzmez.
    pub search: String,
    /// Kategori süzgeci.
    pub category: CategoryFilter,
    /// En az bu kadar (mutlak değer): 500 ₺ hem 500 ₺'lik gideri hem geliri kapsar. `None`: süzmez.
    pub min_amount: Option<Money>,
    /// Sıralama.
    pub sort: Sort,
}

// --- Tablonun verisi ------------------------------------------------------------------------------

/// Tablonun verisi: ayın işlemleri ve her birinin aramada kullanılan normalize edilmiş açıklaması.
// [TASARIM] Normalize edilmiş açıklamalar YÜKLEMEDE bir kez hesaplanır (arka plan iş parçacığında).
// İlk sürümde `apply` her aramada her açıklamayı yeniden normalize ediyordu: 100.000 işlemde
// 16,4 ms, yani 60 fps'lik bir karenin tamamı. Önceden hesaplayınca ~2 ms (ölçüm: ADR 0022).
// [OGREN] Alanlar ÖZEL (private): `transactions[i]` ile `search_keys[i]` aynı işleme ait olmalı.
// Dışarıdan biri `transactions`'a eleman ekleyebilseydi bu değişmez (invariant) sessizce bozulurdu.
// Alanları gizleyip tek kurucu (`new`) bırakınca kural tipin içinde kalır: iki liste hep birlikte
// kurulur ve değiştirilemez. "Geçerli olmayan durumu temsil edilemez yap" ilkesinin bir hâli.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableData {
    transactions: Vec<Transaction>,
    search_keys: Vec<String>,
}

impl TableData {
    /// İşlemleri alır (sahipliğini) ve her birinin arama anahtarını hesaplar.
    pub fn new(transactions: Vec<Transaction>) -> TableData {
        let search_keys = transactions
            .iter()
            .map(|t| normalize(&t.description))
            .collect();
        TableData {
            transactions,
            search_keys,
        }
    }

    /// İşlemler, depo sırasıyla (tarih, id).
    pub fn transactions(&self) -> &[Transaction] {
        &self.transactions
    }
}

// --- Süzme ve sıralama ----------------------------------------------------------------------------

// [OGREN] Dönüş tipi `Vec<&'a Transaction>`: işlemleri KOPYALAMADAN, yalnızca onlara işaret eden
// referansları süzüp sıralıyoruz. Bir referans 8 bayttır; bir `Transaction` ise açıklama metni
// ve kategorisiyle onlarca bayt ve iki ayrı yığın (heap) ayırması. 100.000 işlemde fark büyüktür.
// `'a`, "dönen liste, girdi diliminden uzun yaşayamaz" demektir; derleyici bunu çağıranda denetler.
// [KIYAS] C#'ta `transactions.Where(...).OrderBy(...).ToList()` de nesneleri kopyalamaz, çünkü
// sınıflar zaten referanstır. Rust'ta değer ile referans arasındaki seçim açıktır ve tipte görünür.
/// İşlemleri sorguya göre süzer ve sıralar.
///
/// # Örnek
/// ```
/// use chrono::NaiveDate;
/// use cuzdan_core::money::Money;
/// use cuzdan_core::transaction::Transaction;
/// use cuzdan_gui::table::{apply, TableData, TableQuery};
///
/// let day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
/// let data = TableData::new(vec![
///     Transaction::new(1, day, "MİGROS".into(), Money::from_kurus(-500), None),
///     Transaction::new(2, day, "KAFE".into(), Money::from_kurus(-200), None),
/// ]);
/// let query = TableQuery { search: "migros".into(), ..TableQuery::default() };
/// let rows = apply(&data, &query);
/// assert_eq!(rows.len(), 1);
/// assert_eq!(rows[0].id, 1);
/// ```
pub fn apply<'a>(data: &'a TableData, query: &TableQuery) -> Vec<&'a Transaction> {
    // Arama metni bir kez normalize edilir; açıklamalarınki `TableData`'da hazır.
    let needle = normalize(query.search.trim());
    let min_amount = query.min_amount.map(|money| money.kurus().unsigned_abs());

    // [OGREN] Yineleyici zinciri (iterator chain): `filter` adımları tembeldir (lazy), hiçbir şey
    // `collect` çağrılana kadar çalışmaz ve ara liste oluşmaz. Her işlem üç süzgeçten SIRAYLA
    // geçer; ilk başarısız süzgeçte bırakılır (ucuz olanlar önce: arama en pahalısıdır).
    // [OGREN] `zip`: iki yineleyiciyi eş adımlarla yürütür ve çiftler (`(işlem, anahtar)`) üretir.
    // Dizinle erişime (`search_keys[i]`) gerek kalmaz; sınır denetimi ve panik olasılığı da kalmaz.
    let mut rows: Vec<&Transaction> = data
        .transactions
        .iter()
        .zip(&data.search_keys)
        .filter(|(t, _)| matches_category(t, &query.category))
        .filter(|(t, _)| min_amount.is_none_or(|min| t.amount.kurus().unsigned_abs() >= min))
        .filter(|(_, key)| needle.is_empty() || key.contains(&needle))
        .map(|(t, _)| t)
        .collect();

    sort_rows(&mut rows, query.sort);
    rows
}

fn matches_category(transaction: &Transaction, filter: &CategoryFilter) -> bool {
    match filter {
        CategoryFilter::All => true,
        CategoryFilter::Uncategorized => transaction.category.is_none(),
        CategoryFilter::Only(wanted) => transaction.category.as_ref() == Some(wanted),
    }
}

// [OGREN] KARARLI SIRALAMA (stable sort): `sort_by_key` eşit anahtarlı öğelerin GİRDİDEKİ
// sırasını korur. Depo işlemleri (tarih, id) sırasıyla verir; tutara göre sıraladığımızda aynı
// tutardaki işlemler kendi aralarında tarih sırasında kalır. Ekranda "aynı tutarlılar her
// tıklamada yer değiştiriyor" gibi bir titreme olmaz. `sort_unstable_by_key` daha hızlıdır ama
// bu garantiyi vermez.
// `Reverse(anahtar)`: `Ord`'u ters çeviren sarmalayıcı. Büyükten küçüğe sıralamak için
// karşılaştırma closure'u yazmak yerine anahtarı sarmalamak yeter.
// [DIKKAT] Ters yönde de kararlılık korunur: `Reverse` yalnızca anahtarın sırasını çevirir, eşit
// anahtarlıların girdi sırasını değil. Yani "tarihe göre azalan" sıralamada aynı günün işlemleri
// hâlâ id'ye göre ARTAN sıradadır.
fn sort_rows(rows: &mut [&Transaction], sort: Sort) {
    match (sort.column, sort.direction) {
        (SortColumn::Date, Direction::Ascending) => rows.sort_by_key(|t| t.date),
        (SortColumn::Date, Direction::Descending) => rows.sort_by_key(|t| Reverse(t.date)),
        (SortColumn::Amount, Direction::Ascending) => rows.sort_by_key(|t| t.amount),
        (SortColumn::Amount, Direction::Descending) => rows.sort_by_key(|t| Reverse(t.amount)),
    }
}

/// Süzülen satırların sayısı ve tutar toplamı (araç satırının sağında gösterilir).
pub fn totals(rows: &[&Transaction]) -> (usize, Money) {
    (rows.len(), rows.iter().map(|t| t.amount).sum())
}

/// Ayda geçen kategoriler, ada göre sıralı ve tekrarsız (süzgeç düğmeleri).
pub fn categories(transactions: &[Transaction]) -> Vec<&Category> {
    // [OGREN] `BTreeSet<&Category>`: hem tekrarları atar hem sıralı tutar; `Category` `Ord`
    // türettiği için referansı da karşılaştırılabilir (`&T: Ord`, `T: Ord` ise). Yine kopya yok.
    let unique: BTreeSet<&Category> = transactions
        .iter()
        .filter_map(|t| t.category.as_ref())
        .collect();
    unique.into_iter().collect()
}

// --- Seçim ----------------------------------------------------------------------------------------

// [TASARIM] Seçim SATIR NUMARASIYLA değil işlemin KİMLİĞİYLE (`id`) tutulur. Satır numarası
// süzgeç ya da sıralama değişince başka bir işlemi gösterir hâle gelirdi; kimlik ise aynı işlemi
// gösterir. "Seçim süzgeç değişince korunur" kuralı bu tercihten bedavaya çıkar: işlem hâlâ
// listedeyse seçili kalır (`keep_selection`).
/// Seçili işlem süzülmüş listede hâlâ var mı? Varsa seçim korunur, yoksa kalkar.
pub fn keep_selection(rows: &[&Transaction], selected: Option<u32>) -> Option<u32> {
    selected.filter(|id| rows.iter().any(|t| t.id == *id))
}

/// Satırdaki konumu (0'dan başlar); seçim yoksa ya da listede değilse `None`.
pub fn position(rows: &[&Transaction], selected: Option<u32>) -> Option<usize> {
    let id = selected?;
    rows.iter().position(|t| t.id == id)
}

/// `j`/`k` ile bir sonraki (`forward`) ya da önceki satır. Seçim yoksa `j` ilk, `k` son satırı
/// seçer. Uçlarda durur, başa sarmaz: sarmak hızlı basışta "neredeyim?" sorusu doğurur.
pub fn step(rows: &[&Transaction], selected: Option<u32>, forward: bool) -> Option<u32> {
    let last = rows.len().checked_sub(1)?;
    let index = match (position(rows, selected), forward) {
        (None, true) => 0,
        (None, false) => last,
        (Some(index), true) => (index + 1).min(last),
        (Some(index), false) => index.saturating_sub(1),
    };
    rows.get(index).map(|t| t.id)
}

// --- Satır penceresi (sanallaştırma) ---------------------------------------------------------------

/// Bir tablo satırının yüksekliği (piksel). Sabit olması, kaydırma konumundan satır numarasını
/// bölmeyle bulmayı mümkün kılar.
pub const ROW_HEIGHT: f32 = 32.0;

/// Görünen alanın üstüne ve altına fazladan çizilen satır: hızlı kaydırmada kenarda boşluk görünmez.
const OVERSCAN: usize = 10;

/// Kaydırılabilir alanın o anki durumu.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Viewport {
    /// Yukarıdan ne kadar kaydırıldığı (piksel).
    pub offset: f32,
    /// Görünen yükseklik (piksel). İlk çizimden önce bilinmez: 0.
    pub height: f32,
}

// [TASARIM] SANALLAŞTIRMA (virtualization): 100.000 satır için 100.000 widget kurmak yerine
// yalnızca ekranda görünenleri (+ `OVERSCAN`) kurarız; üstte ve altta kalanların yerini aynı
// yükseklikte boş alan (`Space`) tutar, böylece kaydırma çubuğu doğru boyda kalır.
// Ölçüm ve karar: ADR 0022.
/// `total` satırdan hangilerinin çizileceği.
pub fn visible_rows(total: usize, viewport: Viewport) -> Range<usize> {
    // Yükseklik henüz bilinmiyorsa (ilk çizim) bir ekranı dolduracak kadar varsay.
    let height = if viewport.height > 0.0 {
        viewport.height
    } else {
        1_000.0
    };
    let first = rows_in(viewport.offset).saturating_sub(OVERSCAN);
    let last = (rows_in(viewport.offset + height) + 1 + OVERSCAN).min(total);
    first.min(last)..last
}

// [OGREN] `f32 → usize`: standart kütüphanede `From`/`TryFrom` YOK, çünkü kayan noktalı sayının
// kesirli, eksi, sonsuz ya da NaN olabileceği durumlar için tek doğru cevap yok. `as` dönüşümü
// burada tanımlı ve güvenlidir: Rust 1.45'ten beri "doyurur" (saturating): NaN → 0, eksi → 0,
// çok büyük → `usize::MAX`. Hiçbir zaman tanımsız davranış ya da panik olmaz. Önce `floor` ile
// kesri açıkça atıyoruz ki niyet okunsun.
fn rows_in(pixels: f32) -> usize {
    (pixels / ROW_HEIGHT).floor() as usize
}

/// Seçilen satır görünür alanın dışındaysa kaydırılacak yeni konum; içindeyse `None`.
pub fn scroll_to_reveal(index: usize, viewport: Viewport) -> Option<f32> {
    let top = row_top(index);
    let bottom = top + ROW_HEIGHT;
    if top < viewport.offset {
        Some(top)
    } else if viewport.height > 0.0 && bottom > viewport.offset + viewport.height {
        Some(bottom - viewport.height)
    } else {
        None
    }
}

/// `index`. satırın üst kenarı (piksel).
pub fn row_top(index: usize) -> f32 {
    // `usize → f32` için de `From` yok (bkz. M14, `Fraction`). `u16` üzerinden gitmek burada
    // yetmez (65.535 satırdan fazlası olabilir); `u32` → `f64` kayıpsızdır, sonra `f32`'ye
    // yuvarlamak piksel için yeterince hassastır (16 milyon piksele kadar tam).
    let index = u32::try_from(index).unwrap_or(u32::MAX);
    (f64::from(index) * f64::from(ROW_HEIGHT)) as f32
}

// --- Kategorinin nedeni --------------------------------------------------------------------------

/// Bir işlemin kategorisinin neden o olduğu (ayrıntı panelinde gösterilir).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason<'a> {
    /// Kategoriyi bugünkü kurallardan biri veriyor.
    Rule(RuleMatch<'a>),
    /// İşlemin kategorisi var ama bugünkü kurallar BAŞKA bir kategori diyor: elle atanmış ya da
    /// kurallar işlem kaydedildikten sonra değişmiş.
    Differs(RuleMatch<'a>),
    /// İşlemin kategorisi var ama hiçbir kural eşleşmiyor: elle atanmış.
    Manual,
    /// Kategorisiz kaydedilmiş ama artık bir kural eşleşiyor (kural sonradan eklenmiş).
    NowMatches(RuleMatch<'a>),
    /// Kategorisiz ve hiçbir kural eşleşmiyor.
    NoRule,
}

// [OGREN] Dönüş tipindeki `'a` YALNIZCA `rules`'a bağlı: açıklama (`RuleMatch::pattern`) ve
// kategori kuralın içinden ödünç alınır, işlemden değil. Bu yüzden imzada `transaction` için ayrı
// bir ömür var (ve elision ile yazılmıyor). İkisine aynı `'a`'yı verseydik derleyici yine kabul
// ederdi ama çağıran, işlemi de kurallar kadar yaşatmak zorunda kalırdı; gereksiz bir kısıt.
/// İşlemin kayıtlı kategorisini bugünkü kurallarla karşılaştırıp nedenini söyler.
pub fn reason<'a>(transaction: &Transaction, rules: &'a RuleSet) -> Reason<'a> {
    match (
        &transaction.category,
        rules.explain(&transaction.description),
    ) {
        (Some(category), Some(found)) if found.category == category => Reason::Rule(found),
        (Some(_), Some(found)) => Reason::Differs(found),
        (Some(_), None) => Reason::Manual,
        (None, Some(found)) => Reason::NowMatches(found),
        (None, None) => Reason::NoRule,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn tx(id: u32, day: u32, description: &str, kurus: i64, category: Option<&str>) -> Transaction {
        Transaction::new(
            id,
            NaiveDate::from_ymd_opt(2026, 12, day).unwrap(),
            description.to_string(),
            Money::from_kurus(kurus),
            category.map(|name| Category::new(name).unwrap()),
        )
    }

    /// Depo sırasıyla (tarih, id).
    fn sample() -> TableData {
        TableData::new(vec![
            tx(1, 1, "MAAŞ", 4_500_000, Some("Gelir")),
            tx(2, 2, "MİGROS ATAŞEHİR", -89_220, Some("Market")),
            tx(3, 2, "KAFE MOLA", -8_550, Some("Yeme-İçme")),
            tx(4, 5, "BİLİNMEYEN POS", -12_000, None),
            tx(5, 9, "migros jet", -8_550, Some("Market")),
        ])
    }

    fn ids(rows: &[&Transaction]) -> Vec<u32> {
        rows.iter().map(|t| t.id).collect()
    }

    fn query() -> TableQuery {
        TableQuery::default()
    }

    #[test]
    fn default_query_shows_everything_newest_first() {
        let items = sample();
        assert_eq!(ids(&apply(&items, &query())), [5, 4, 2, 3, 1]);
    }

    #[test]
    fn search_ignores_case_and_turkish_letters() {
        let items = sample();
        let search = TableQuery {
            search: "  Migros ".into(),
            ..query()
        };
        assert_eq!(ids(&apply(&items, &search)), [5, 2]);

        let dotted = TableQuery {
            search: "bilinmeyen".into(),
            ..query()
        };
        assert_eq!(ids(&apply(&items, &dotted)), [4]);
    }

    #[test]
    fn category_filters() {
        let items = sample();
        let uncategorized = TableQuery {
            category: CategoryFilter::Uncategorized,
            ..query()
        };
        assert_eq!(ids(&apply(&items, &uncategorized)), [4]);

        let market = TableQuery {
            category: CategoryFilter::Only(Category::new("Market").unwrap()),
            ..query()
        };
        assert_eq!(ids(&apply(&items, &market)), [5, 2]);
    }

    #[test]
    fn minimum_amount_compares_absolute_values() {
        let items = sample();
        let at_least_100 = TableQuery {
            min_amount: Some(Money::from_kurus(10_000)),
            ..query()
        };
        // Gelir (45.000) ve 892,20 / 120,00'lik giderler; 85,50'likler düşer.
        assert_eq!(ids(&apply(&items, &at_least_100)), [4, 2, 1]);
    }

    #[test]
    fn filters_combine() {
        let items = sample();
        let combined = TableQuery {
            search: "migros".into(),
            min_amount: Some(Money::from_kurus(10_000)),
            ..query()
        };
        assert_eq!(ids(&apply(&items, &combined)), [2]);
    }

    #[test]
    fn amount_sort_is_stable_for_equal_amounts() {
        let items = sample();
        let by_amount = TableQuery {
            sort: Sort::default().toggled(SortColumn::Amount),
            ..query()
        };
        // En büyük gider üstte; 3 ve 5 aynı tutarda (−85,50): girdi sırası (3, 5) korunur.
        assert_eq!(ids(&apply(&items, &by_amount)), [2, 4, 3, 5, 1]);

        let reversed = TableQuery {
            sort: by_amount.sort.toggled(SortColumn::Amount),
            ..query()
        };
        assert_eq!(ids(&apply(&items, &reversed)), [1, 3, 5, 4, 2]);
    }

    #[test]
    fn same_day_keeps_repository_order_even_when_descending() {
        let items = sample();
        // 2 ve 3 aynı gün (2 Aralık); azalan tarih sıralamasında da 2, 3'ten önce.
        let rows = apply(&items, &query());
        let same_day: Vec<u32> = rows
            .iter()
            .filter(|t| t.date.to_string() == "2026-12-02")
            .map(|t| t.id)
            .collect();
        assert_eq!(same_day, [2, 3]);
    }

    #[test]
    fn toggling_sort() {
        let date_desc = Sort::default();
        let date_asc = date_desc.toggled(SortColumn::Date);
        assert_eq!(date_asc.direction, Direction::Ascending);
        let amount = date_asc.toggled(SortColumn::Amount);
        assert_eq!(
            amount,
            Sort {
                column: SortColumn::Amount,
                direction: Direction::Ascending
            }
        );
    }

    #[test]
    fn nothing_matches_gives_an_empty_list_and_zero_totals() {
        let items = sample();
        let none = TableQuery {
            search: "yok böyle bir şey".into(),
            ..query()
        };
        let rows = apply(&items, &none);
        assert!(rows.is_empty());
        assert_eq!(totals(&rows), (0, Money::ZERO));
    }

    #[test]
    fn totals_sum_signed_amounts() {
        let items = sample();
        let rows = apply(&items, &query());
        assert_eq!(totals(&rows), (5, Money::from_kurus(4_381_680)));
    }

    #[test]
    fn categories_are_unique_and_sorted() {
        let items = sample();
        let names: Vec<&str> = categories(items.transactions())
            .iter()
            .map(|c| c.name())
            .collect();
        assert_eq!(names, ["Gelir", "Market", "Yeme-İçme"]);
    }

    #[test]
    fn selection_survives_a_filter_that_keeps_the_row() {
        let items = sample();
        let all = apply(&items, &query());
        let migros = apply(
            &items,
            &TableQuery {
                search: "migros".into(),
                ..query()
            },
        );
        assert_eq!(keep_selection(&migros, Some(2)), Some(2));
        assert_eq!(keep_selection(&migros, Some(3)), None, "kafe süzüldü");
        assert_eq!(keep_selection(&all, None), None);
    }

    #[test]
    fn stepping_through_rows_stops_at_the_ends() {
        let items = sample();
        let rows = apply(&items, &query()); // [5, 4, 2, 3, 1]
        assert_eq!(step(&rows, None, true), Some(5));
        assert_eq!(step(&rows, None, false), Some(1));
        assert_eq!(step(&rows, Some(5), true), Some(4));
        assert_eq!(step(&rows, Some(5), false), Some(5), "başta durur");
        assert_eq!(step(&rows, Some(1), true), Some(1), "sonda durur");
        assert_eq!(step(&[], None, true), None);
    }

    #[test]
    fn visible_rows_cover_the_viewport_plus_overscan() {
        let viewport = Viewport {
            offset: 3_200.0, // 100. satır
            height: 640.0,   // 20 satır
        };
        assert_eq!(visible_rows(100_000, viewport), 90..131);
        // Başta: eksiye gitmez.
        let top = Viewport {
            offset: 0.0,
            height: 640.0,
        };
        assert_eq!(visible_rows(100_000, top), 0..31);
        // Az satır: toplamı aşmaz.
        assert_eq!(visible_rows(5, top), 0..5);
        assert_eq!(visible_rows(0, top), 0..0);
    }

    #[test]
    fn visible_rows_before_the_first_layout() {
        // Yükseklik bilinmiyor: bir ekranlık varsayım, boş tablo değil.
        let range = visible_rows(100_000, Viewport::default());
        assert_eq!(range.start, 0);
        assert!(range.end > 20);
    }

    #[test]
    fn scrolling_reveals_rows_outside_the_viewport() {
        let viewport = Viewport {
            offset: 320.0, // 10. satır üstte
            height: 320.0, // 10 satır görünür: 10..20
        };
        assert_eq!(scroll_to_reveal(12, viewport), None);
        assert_eq!(
            scroll_to_reveal(9, viewport),
            Some(288.0),
            "yukarıda: üste hizala"
        );
        assert_eq!(
            scroll_to_reveal(20, viewport),
            Some(352.0),
            "aşağıda: alta hizala"
        );
    }

    #[test]
    fn reason_compares_the_stored_category_with_todays_rules() {
        let rules = RuleSet::from_toml_str(
            "[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n\n\
             [[kural]]\nkategori = \"Yeme-İçme\"\niceren = [\"kafe\"]\n",
        )
        .unwrap();

        let by_rule = tx(1, 1, "MİGROS", -100, Some("Market"));
        assert!(
            matches!(reason(&by_rule, &rules), Reason::Rule(found) if found.pattern == "migros")
        );

        let reassigned = tx(2, 1, "MİGROS", -100, Some("Ev"));
        assert!(matches!(reason(&reassigned, &rules), Reason::Differs(_)));

        let manual = tx(3, 1, "KİRA ARALIK", -100, Some("Ev"));
        assert_eq!(reason(&manual, &rules), Reason::Manual);

        let pending = tx(4, 1, "KAFE MOLA", -100, None);
        assert!(matches!(reason(&pending, &rules), Reason::NowMatches(_)));

        let unknown = tx(5, 1, "BİLİNMEYEN POS", -100, None);
        assert_eq!(reason(&unknown, &rules), Reason::NoRule);
    }
}
