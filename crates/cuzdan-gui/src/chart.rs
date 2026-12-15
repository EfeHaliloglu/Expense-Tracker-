//! Grafik modeli: grafiklerin çizilmeden önceki SAF hâli (`ChartModel` katmanı).
//!
//! Burada iced yok, piksel yok. Para tamsayı kuruş olarak kalır; çizim katmanının (`charts`)
//! ihtiyaç duyduğu tek şey 0 ile 1 arasındaki ORANLARDIR (`Fraction`). Piksel, `oran × genişlik`
//! ile en son adımda bulunur. Bu ayrım sayesinde "grafikte ne görünecek" sorusu pencere açmadan
//! test edilir; M05'teki "rapor hesaplar, sunum yazar" ayrımının görsel hâli.

use chrono::{Datelike, NaiveDate};
use cuzdan_core::budget::BudgetStatus;
use cuzdan_core::category::Category;
use cuzdan_core::money::Money;
use cuzdan_core::month::YearMonth;
use cuzdan_core::percent::Percent;
use cuzdan_core::report::MonthlyReport;
use cuzdan_core::transaction::Transaction;

// --- Oran ---------------------------------------------------------------------------------------

/// 0 ile 1 arasında bir oran, on binde bir hassasiyetle (`0` = 0, `10_000` = 1).
///
/// Çubuk boyu, gösterge doluluğu ve çizgideki noktaların konumu hep bu tipte tutulur.
///
/// # Örnek
/// ```
/// use cuzdan_core::money::Money;
/// use cuzdan_gui::chart::Fraction;
///
/// let half = Fraction::of(Money::from_kurus(5_000), Money::from_kurus(10_000));
/// assert_eq!(half.to_f32(), 0.5);
/// assert_eq!(half.along(300.0), 150.0); // 300 px'lik çubuğun 150 px'i dolu
/// ```
// [OGREN] Neden doğrudan `f32` değil de kendi tipimiz? Para `i64` kuruş; çizim kütüphanesi ise
// `f32` piksel ister. Aradaki dönüşüm iki tuzak taşır:
//
// 1. `i64 → f32` KAYIPLIDIR. `f32`'nin anlamlı kısmı (mantissa) 24 bittir: 2^24 = 16.777.216
//    kuruştan (≈ 167.772 ₺) büyük tutarlar tam temsil edilemez. Bu yüzden standart kütüphane
//    `From<i64> for f32` SAĞLAMAZ; `From` yalnızca kayıpsız dönüşümler için vardır (`From<u16>`
//    ve `From<i16>` vardır, çünkü 16 bit her zaman sığar). `as f32` derlenir ama sessizce yuvarlar.
// 2. Bölme sıfıra bölmeye, eksi değerler grafiğin dışına taşmaya yol açabilir.
//
// Çözüm: oranı TAMSAYIDA (`i128`) hesaplayıp 0..=10_000 aralığına sıkıştırmak ve sonucu `u16`
// olarak saklamak. `u16 → f32` dönüşümü `From` ile, yani kayıpsız ve derleyicinin onayıyla yapılır.
// Tip, "0 ile 1 arasında" kuralını da taşır: geçersiz bir `Fraction` oluşturulamaz (alan özel).
// [KIYAS] C#'ta `(float)longValue` derlenir ve aynı sessiz kaybı yaşar; Rust'ta kayıpsız yol
// `From`/`Into`, kayıplı yol açıkça yazılan `as`'tır. JS'te her sayı `double`'dır (53 bit) ve
// kayıp çok daha büyük sayılarda başlar ama yine vardır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Fraction(u16);

impl Fraction {
    /// Ölçek: 1 = 10.000.
    const SCALE: u16 = 10_000;

    /// Sıfır (boş çubuk, eksenin başı).
    pub const ZERO: Fraction = Fraction(0);

    /// Bir (dolu çubuk, eksenin sonu).
    pub const ONE: Fraction = Fraction(Fraction::SCALE);

    /// `part / whole` oranı, 0 ile 1 arasına sıkıştırılmış.
    ///
    /// `whole` sıfır ya da eksiyse (ölçülecek bir şey yok) ya da `part` eksiyse sonuç sıfır;
    /// `part`, `whole`'den büyükse (ör. limit aşıldı) sonuç bir. Çizim hiçbir zaman alanının
    /// dışına taşmaz; "aşıldı" bilgisi yazıyla verilir.
    pub fn of(part: Money, whole: Money) -> Fraction {
        Fraction::from_ratio(i128::from(part.kurus()), i128::from(whole.kurus()))
    }

    /// Ayın `day`. gününün `days` günlük eksendeki yeri: 0. gün başta, son gün sonda.
    pub fn of_days(day: u32, days: u32) -> Fraction {
        Fraction::from_ratio(i128::from(day), i128::from(days))
    }

    // [OGREN] `i128`: `i64 × 10_000` `i64`'e sığmayabilir (en büyük `i64` ≈ 9,2 × 10^18), ama
    // `i128`'e her zaman sığar. Çekirdekteki `Percent` de aynı yolu izler (bkz. M05). Taşma
    // olasılığını "nasılsa bu kadar para olmaz" diye değil, tiple ortadan kaldırıyoruz.
    fn from_ratio(part: i128, whole: i128) -> Fraction {
        if whole <= 0 || part <= 0 {
            return Fraction::ZERO;
        }
        if part >= whole {
            return Fraction::ONE;
        }
        // Buraya gelindiyse 0 < part < whole: sonuç 0..=10_000 aralığında. Yarımlar yukarı
        // yuvarlanır (`whole / 2` eklemek, tamsayı bölmesinin aşağı kesmesini dengeler).
        let scaled = (part * i128::from(Fraction::SCALE) + whole / 2) / whole;
        // [OGREN] `u16::try_from`: dönüşüm sığmazsa `Err` verir, `as u16` ise sessizce keserdi.
        // Yukarıdaki kontroller sayesinde hep sığar; sığmasaydı en güvenli değer "dolu"dur.
        u16::try_from(scaled).map_or(Fraction::ONE, Fraction)
    }

    /// On binde bir cinsinden değer: `0..=10_000`.
    pub fn per_ten_thousand(self) -> u16 {
        self.0
    }

    /// Çizim için `0.0..=1.0` aralığında kayan noktalı sayı.
    pub fn to_f32(self) -> f32 {
        f32::from(self.0) / f32::from(Fraction::SCALE)
    }

    /// `length` uzunluğunun bu oranı: piksel konumu ya da çubuk boyu.
    pub fn along(self, length: f32) -> f32 {
        self.to_f32() * length
    }
}

// --- Birikimli harcama ----------------------------------------------------------------------------

/// Özet ekranındaki çizgi grafiğinin verisi: bu ayın ve geçen ayın günlük birikimli gideri.
///
/// Dizin GÜNDÜR: `current[0]` ayın başıdır (hep sıfır), `current[15]` 15'inin sonundaki toplam.
/// Sıfırıncı nokta sayesinde çizgi sol alt köşeden başlar ve tek günlük veri bile bir çizgi olur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendingSeries {
    /// Gösterilen ay.
    pub month: YearMonth,
    /// Bu ayın birikimli gideri (pozitif). Ay sürüyorsa bugüne kadar, bittiyse ayın sonuna kadar.
    pub current: Vec<Money>,
    /// Geçen ayın birikimli gideri, ayın tamamı. Geçen ayda hiç işlem yoksa hepsi sıfır.
    pub previous: Vec<Money>,
}

impl SpendingSeries {
    /// İşlemlerden iki ayın serisini kurar. `today`, bu ayın nerede kesileceğini belirler.
    ///
    /// # Örnek
    /// ```
    /// use chrono::NaiveDate;
    /// use cuzdan_gui::chart::SpendingSeries;
    ///
    /// let month = "2026-12".parse().unwrap();
    /// let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
    /// let series = SpendingSeries::build(month, today, &[]);
    /// assert_eq!(series.elapsed_days(), 15); // ay sürüyor: bugüne kadar
    /// assert!(series.is_empty());
    /// ```
    pub fn build(month: YearMonth, today: NaiveDate, transactions: &[Transaction]) -> Self {
        let days = month.days_in_month();
        let shown_days = if month.contains(today) {
            // [DIKKAT] Bankalar bazen ileri tarihli (ör. ertesi günün valörlü) satır yazar. Bu
            // ay bugünden sonraki bir güne düşen bir gider varsa çizgi o güne kadar uzar; yoksa
            // özet şeridindeki "Gider" toplamı ile çizginin ucu birbirini tutmazdı.
            let last_expense_day = expenses(month, transactions)
                .map(|t| t.date.day())
                .max()
                .unwrap_or(0);
            today.day().max(last_expense_day)
        } else {
            // Geçmiş ay (ya da saat yanlışsa gelecekteki bir ay): ayın tamamı.
            days
        };

        let previous = match month.previous() {
            Some(previous) => cumulative(previous, previous.days_in_month(), transactions),
            None => Vec::new(),
        };

        SpendingSeries {
            month,
            current: cumulative(month, shown_days, transactions),
            previous,
        }
    }

    /// Çizgide gösterilen gün sayısı (ay sürüyorsa bugünün günü).
    pub fn elapsed_days(&self) -> u32 {
        day_count(&self.current)
    }

    /// Ay henüz bitmedi mi? (Çizgi ayın sonuna ulaşmadı.)
    pub fn is_partial(&self) -> bool {
        self.elapsed_days() < self.month.days_in_month()
    }

    /// Ayın geçen kısmı; ay bittiyse `None`. Bütçe göstergesindeki dikey çizgi bunu gösterir.
    pub fn elapsed(&self) -> Option<Fraction> {
        self.is_partial()
            .then(|| Fraction::of_days(self.elapsed_days(), self.month.days_in_month()))
    }

    /// Bu ayın çizginin ucundaki toplamı.
    pub fn current_total(&self) -> Money {
        last(&self.current)
    }

    /// Geçen ayın tamamı.
    pub fn previous_total(&self) -> Money {
        last(&self.previous)
    }

    /// Geçen ayın AYNI DÖNEMİNDEKİ gider: bu ay 15. gündeysek geçen ayın 1–15'i.
    ///
    /// Geçen ay daha kısaysa (31 Mart ↔ 28 Şubat) geçen ayın son günüyle karşılaştırılır.
    /// Önceki ay hiç hesaplanamıyorsa (`YearMonth` aralığının başı) `None`.
    pub fn previous_same_period(&self) -> Option<Money> {
        let last_index = self.previous.len().checked_sub(1)?;
        let day = usize::try_from(self.elapsed_days()).unwrap_or(usize::MAX);
        self.previous.get(day.min(last_index)).copied()
    }

    /// Yatay eksenin uzunluğu (gün): iki aydan uzun olanı. Böylece iki çizgi de sığar ve aynı
    /// gün iki çizgide aynı yatay konuma düşer.
    pub fn axis_days(&self) -> u32 {
        self.month.days_in_month().max(day_count(&self.previous))
    }

    /// Dikey eksenin üst sınırı: iki çizginin en yükseği. Birikimli toplam azalmadığı için
    /// her serinin en yüksek değeri son değeridir.
    pub fn scale_max(&self) -> Money {
        self.current_total().max(self.previous_total())
    }

    /// İki ayda da hiç gider yok mu? (Çizilecek çizgi yok.)
    pub fn is_empty(&self) -> bool {
        self.scale_max() == Money::ZERO
    }

    /// `day`. günün yatay konumu (0 = sol kenar, 1 = sağ kenar).
    pub fn x(&self, day: usize) -> Fraction {
        let day = u32::try_from(day).unwrap_or(u32::MAX);
        Fraction::of_days(day, self.axis_days())
    }

    /// Bir tutarın dikey konumu (0 = alt kenar, 1 = üst kenar).
    pub fn y(&self, value: Money) -> Fraction {
        Fraction::of(value, self.scale_max())
    }
}

/// Bir aydaki GİDER işlemleri.
fn expenses(month: YearMonth, transactions: &[Transaction]) -> impl Iterator<Item = &Transaction> {
    transactions
        .iter()
        .filter(move |t| month.contains(t.date) && t.is_expense())
}

/// Ayın 0. gününden `last_day`. gününe kadar birikimli gider; uzunluk `last_day + 1`.
fn cumulative(month: YearMonth, last_day: u32, transactions: &[Transaction]) -> Vec<Money> {
    let length = usize::try_from(last_day).map_or(0, |days| days + 1);
    let mut daily = vec![Money::ZERO; length];
    for expense in expenses(month, transactions) {
        let day = usize::try_from(expense.date.day()).unwrap_or(usize::MAX);
        // `get_mut`: gün aralık dışındaysa (`last_day`'den sonraysa) `None` döner, işlem
        // atlanır. Dizinle erişim (`daily[day]`) aynı durumda panik ederdi.
        if let Some(total) = daily.get_mut(day) {
            *total = *total + (-expense.amount);
        }
    }

    // [OGREN] `scan`: `fold` gibi bir birikim taşır ama her adımın ara sonucunu da yineleyiciye
    // verir. "Günlük tutarlar → o güne kadarki toplamlar" (prefix sum) tam olarak budur.
    // `running` closure'a `&mut` olarak gelir; `Some(..)` döndürmek "devam et" demektir.
    // [KIYAS] JS'te `let sum = 0; daily.map(d => (sum += d))`. Rust'ta dışarıdaki bir değişkeni
    // closure içinden değiştirmek de mümkün ama `scan` durumu yineleyicinin içinde tutar.
    daily
        .into_iter()
        .scan(Money::ZERO, |running, amount| {
            *running = *running + amount;
            Some(*running)
        })
        .collect()
}

/// Serinin kaç günü kapsadığı (0. nokta sayılmaz).
fn day_count(series: &[Money]) -> u32 {
    u32::try_from(series.len().saturating_sub(1)).unwrap_or(u32::MAX)
}

fn last(series: &[Money]) -> Money {
    series.last().copied().unwrap_or(Money::ZERO)
}

// --- Kategori çubukları -------------------------------------------------------------------------

/// Kategoriler grafiğinde bir satır.
// [OGREN] Ömür parametreli yapı (struct with a lifetime): `CategoryBar<'a>`, kategoriyi KOPYALAMAZ,
// raporun içindekini ödünç alır (`&'a Category`). `'a`, "bu çubuk, ödünç aldığı rapordan uzun
// yaşayamaz" demektir. Görünüm her çizimde raporu okuyup çubukları yeniden kurar ve hemen atar;
// kopyalamak (`Category` bir `String` taşır) gereksiz olurdu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CategoryBar<'a> {
    /// Kategori. "Diğer" ise kategorisiz harcamalardır (bkz. `uncategorized`).
    pub category: &'a Category,
    /// Bu ayki gider (pozitif).
    pub total: Money,
    /// Çubuğun boyu: en büyük kategori 1, diğerleri ona göre.
    pub length: Fraction,
    /// Toplam giderdeki payı.
    pub share: Option<Percent>,
    /// Kategorisiz mi? Gri ve kesikli kenarla çizilir (TOKENLAR.md, kategori paleti).
    pub uncategorized: bool,
}

/// Raporun kategori satırlarından çubuklar; sıra rapordaki gibi (büyükten küçüğe).
///
/// [TASARIM] Çubuk boyu TOPLAMA değil EN BÜYÜK kategoriye göredir: en büyük çubuk alanın
/// tamamını kullanır, küçükler arasındaki farklar da görünür kalır. Pay yüzdesi yanında yazılır.
pub fn category_bars(report: &MonthlyReport) -> Vec<CategoryBar<'_>> {
    let largest = report
        .categories
        .iter()
        .map(|line| line.total)
        .max()
        .unwrap_or(Money::ZERO);

    report
        .categories
        .iter()
        .map(|line| CategoryBar {
            category: &line.category,
            total: line.total,
            length: Fraction::of(line.total, largest),
            share: Percent::ratio(line.total, report.total_expense),
            uncategorized: line.category.is_other(),
        })
        .collect()
}

// --- Bütçe göstergeleri ---------------------------------------------------------------------------

/// Bir bütçe göstergesi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetGauge<'a> {
    /// Kategorinin bütçe durumu (limit, harcanan, seviye).
    pub status: &'a BudgetStatus,
    /// Göstergenin dolu kısmı; limit aşıldıysa 1 (aşım yazıyla belirtilir).
    pub fill: Fraction,
    /// Ayın geçen kısmı (dikey çizgi); ay bittiyse `None`.
    pub elapsed: Option<Fraction>,
}

/// Bütçe durumlarından göstergeler; sıra korunur (en riskli üstte).
pub fn budget_gauges(statuses: &[BudgetStatus], elapsed: Option<Fraction>) -> Vec<BudgetGauge<'_>> {
    statuses
        .iter()
        .map(|status| BudgetGauge {
            status,
            fill: Fraction::of(status.spent, status.limit),
            elapsed,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cuzdan_core::budget::Budget;

    fn money(kurus: i64) -> Money {
        Money::from_kurus(kurus)
    }

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn month(text: &str) -> YearMonth {
        text.parse().unwrap()
    }

    fn tx(id: u32, day: NaiveDate, kurus: i64, category: Option<&str>) -> Transaction {
        Transaction::new(
            id,
            day,
            format!("İŞLEM {id}"),
            money(kurus),
            category.map(|name| Category::new(name).unwrap()),
        )
    }

    // --- Fraction ---

    #[test]
    fn fraction_is_clamped_between_zero_and_one() {
        assert_eq!(Fraction::of(money(5), money(10)).per_ten_thousand(), 5_000);
        assert_eq!(Fraction::of(money(30), money(10)), Fraction::ONE);
        assert_eq!(Fraction::of(money(-30), money(10)), Fraction::ZERO);
        assert_eq!(Fraction::of(money(30), money(-10)), Fraction::ZERO);
    }

    #[test]
    fn fraction_of_nothing_is_zero_instead_of_a_division_by_zero() {
        assert_eq!(Fraction::of(Money::ZERO, Money::ZERO), Fraction::ZERO);
        assert_eq!(Fraction::of(money(1), Money::ZERO), Fraction::ZERO);
    }

    #[test]
    fn fraction_rounds_to_the_nearest_ten_thousandth() {
        // 1/3 = 0,33333… → 3.333; 2/3 = 0,66666… → 6.667 (yarım yukarı).
        assert_eq!(Fraction::of(money(1), money(3)).per_ten_thousand(), 3_333);
        assert_eq!(Fraction::of(money(2), money(3)).per_ten_thousand(), 6_667);
    }

    #[test]
    fn fraction_is_exact_for_amounts_that_f32_cannot_hold() {
        // 2^24 + 1 kuruş, `f32`'ye `as` ile çevrilince 2^24 olur. Oran tamsayıda hesaplandığı
        // için büyük tutarlarda da doğru: yarısı tam yarım.
        let big = money(i64::MAX);
        assert_eq!(Fraction::of(money(i64::MAX / 2), big).to_f32(), 0.5);
        let odd = money((1 << 24) + 1);
        assert_eq!(Fraction::of(odd, odd), Fraction::ONE);
    }

    #[test]
    fn fraction_converts_to_pixels() {
        let quarter = Fraction::of(money(1), money(4));
        assert_eq!(quarter.to_f32(), 0.25);
        assert_eq!(quarter.along(200.0), 50.0);
        assert_eq!(Fraction::ONE.along(320.0), 320.0);
    }

    // --- SpendingSeries ---

    #[test]
    fn empty_month_has_a_flat_series_and_nothing_to_draw() {
        let series = SpendingSeries::build(month("2026-11"), date(2026, 12, 15), &[]);
        assert_eq!(series.current.len(), 31, "30 gün + 0. nokta");
        assert!(series.current.iter().all(|value| *value == Money::ZERO));
        assert!(series.is_empty());
        assert_eq!(series.y(Money::ZERO), Fraction::ZERO);
    }

    #[test]
    fn series_is_cumulative_and_ignores_income() {
        let transactions = [
            tx(1, date(2026, 11, 2), -1_000, Some("Market")),
            tx(2, date(2026, 11, 2), -500, None),
            tx(3, date(2026, 11, 5), 4_500_000, Some("Maaş")),
            tx(4, date(2026, 11, 30), -2_000, Some("Faturalar")),
        ];
        let series = SpendingSeries::build(month("2026-11"), date(2026, 12, 15), &transactions);
        assert_eq!(series.current[0], Money::ZERO);
        assert_eq!(series.current[1], Money::ZERO);
        assert_eq!(series.current[2], money(1_500));
        assert_eq!(series.current[29], money(1_500), "gelir çizgiyi yükseltmez");
        assert_eq!(series.current[30], money(3_500));
        assert!(!series.is_partial());
        assert_eq!(series.elapsed(), None);
    }

    #[test]
    fn negative_net_month_still_draws_spending_upward() {
        // Gider geliri aşıyor (net eksi). Çizgi yalnızca gideri gösterir: hep artan ve pozitif.
        let transactions = [
            tx(1, date(2026, 11, 1), 10_000, Some("Maaş")),
            tx(2, date(2026, 11, 10), -50_000, Some("Kira")),
        ];
        let series = SpendingSeries::build(month("2026-11"), date(2026, 12, 15), &transactions);
        assert_eq!(series.current_total(), money(50_000));
        assert!(series.current.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(series.y(series.current_total()), Fraction::ONE);
    }

    #[test]
    fn single_day_still_makes_a_line() {
        // Ayın ilk günü: çizgi 0. noktadan 1. güne giden tek bir parça.
        let transactions = [tx(1, date(2026, 12, 1), -1_000, Some("Market"))];
        let series = SpendingSeries::build(month("2026-12"), date(2026, 12, 1), &transactions);
        assert_eq!(series.current, [Money::ZERO, money(1_000)]);
        assert_eq!(series.elapsed_days(), 1);
        assert_eq!(series.x(1), Fraction::of_days(1, 31));
        assert_eq!(series.elapsed(), Some(Fraction::of_days(1, 31)));
    }

    #[test]
    fn month_in_progress_stops_today() {
        let transactions = [
            tx(1, date(2026, 12, 3), -1_000, Some("Market")),
            tx(2, date(2026, 11, 20), -9_000, Some("Market")),
        ];
        let series = SpendingSeries::build(month("2026-12"), date(2026, 12, 15), &transactions);
        assert_eq!(series.elapsed_days(), 15);
        assert!(series.is_partial());
        assert_eq!(
            series.previous.len(),
            31,
            "geçen ay (Kasım) tam: 30 gün + 0. nokta"
        );
        assert_eq!(series.previous_total(), money(9_000));
    }

    #[test]
    fn future_dated_expense_extends_the_line() {
        let transactions = [tx(1, date(2026, 12, 18), -1_000, Some("Market"))];
        let series = SpendingSeries::build(month("2026-12"), date(2026, 12, 15), &transactions);
        assert_eq!(series.elapsed_days(), 18);
        assert_eq!(series.current_total(), money(1_000));
    }

    #[test]
    fn same_period_compares_with_the_same_days_of_last_month() {
        let transactions = [
            tx(1, date(2026, 11, 10), -1_000, Some("Market")),
            tx(2, date(2026, 11, 25), -5_000, Some("Market")),
            tx(3, date(2026, 12, 12), -2_000, Some("Market")),
        ];
        let series = SpendingSeries::build(month("2026-12"), date(2026, 12, 15), &transactions);
        // 15 Aralık'a kadar, 15 Kasım'a kadarla kıyaslanır: 25 Kasım'daki gider sayılmaz.
        assert_eq!(series.previous_same_period(), Some(money(1_000)));
        assert_eq!(series.previous_total(), money(6_000));
    }

    #[test]
    fn same_period_after_a_short_month_uses_its_last_day() {
        // 31 Mart, 28 günlük Şubat'la kıyaslanır: Şubat'ın tamamı.
        let transactions = [tx(1, date(2026, 2, 28), -7_000, Some("Market"))];
        let series = SpendingSeries::build(month("2026-03"), date(2026, 4, 2), &transactions);
        assert_eq!(series.previous.len(), 29);
        assert_eq!(series.previous_same_period(), Some(money(7_000)));
    }

    #[test]
    fn axis_fits_the_longer_month() {
        // Şubat gösteriliyor, geçen ay Ocak 31 gün: eksen 31 gün, iki çizgi de sığar.
        let february = SpendingSeries::build(month("2026-02"), date(2026, 3, 5), &[]);
        assert_eq!(february.axis_days(), 31);
        assert_eq!(february.x(31), Fraction::ONE);
        assert!(february.x(28) < Fraction::ONE);
    }

    #[test]
    fn scale_is_the_higher_of_the_two_months() {
        let transactions = [
            tx(1, date(2026, 11, 5), -8_000, Some("Market")),
            tx(2, date(2026, 12, 5), -2_000, Some("Market")),
        ];
        let series = SpendingSeries::build(month("2026-12"), date(2026, 12, 15), &transactions);
        assert_eq!(series.scale_max(), money(8_000));
        assert_eq!(series.y(money(2_000)).per_ten_thousand(), 2_500);
    }

    // --- Çubuklar ve göstergeler ---

    #[test]
    fn category_bars_are_relative_to_the_largest() {
        let transactions = [
            tx(1, date(2026, 11, 2), -4_000, Some("Market")),
            tx(2, date(2026, 11, 3), -1_000, None),
            tx(3, date(2026, 11, 4), -2_000, Some("Ulaşım")),
        ];
        let report = MonthlyReport::build(month("2026-11"), &transactions);
        let bars = category_bars(&report);
        let names: Vec<&str> = bars.iter().map(|bar| bar.category.name()).collect();
        assert_eq!(names, ["Market", "Ulaşım", "Diğer"]);
        assert_eq!(bars[0].length, Fraction::ONE);
        assert_eq!(bars[1].length.per_ten_thousand(), 5_000);
        assert_eq!(bars[2].length.per_ten_thousand(), 2_500);
        assert_eq!(bars[0].share, Some(Percent::from_tenths(571)));
        assert!(bars[2].uncategorized);
        assert!(!bars[0].uncategorized);
    }

    #[test]
    fn month_without_expenses_has_no_bars() {
        let report = MonthlyReport::build(month("2026-11"), &[]);
        assert!(category_bars(&report).is_empty());
    }

    #[test]
    fn exceeded_budget_fills_the_gauge_but_does_not_overflow() {
        let transactions = [
            tx(1, date(2026, 12, 3), -150_000, Some("Market")),
            tx(2, date(2026, 12, 4), -20_000, Some("Ulaşım")),
        ];
        let report = MonthlyReport::build(month("2026-12"), &transactions);
        let budget = Budget::from_toml_str(
            "[[limit]]\nkategori = \"Market\"\naylik = \"1.000,00\"\n\n\
             [[limit]]\nkategori = \"Ulaşım\"\naylik = \"800,00\"\n",
        )
        .unwrap();
        let statuses = budget.evaluate(&report);
        let elapsed = Some(Fraction::of_days(15, 31));
        let gauges = budget_gauges(&statuses, elapsed);

        let market = gauges
            .iter()
            .find(|gauge| gauge.status.category.name() == "Market")
            .unwrap();
        assert_eq!(market.fill, Fraction::ONE, "%150 → dolu, taşmaz");
        let transport = gauges
            .iter()
            .find(|gauge| gauge.status.category.name() == "Ulaşım")
            .unwrap();
        assert_eq!(transport.fill.per_ten_thousand(), 2_500);
        assert!(gauges.iter().all(|gauge| gauge.elapsed == elapsed));
    }
}
