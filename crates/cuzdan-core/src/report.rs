//! Aylık rapor: bir ayın harcama özetini bir DEĞER olarak hesaplar.
//!
//! Burada çıktı biçimlendirme YOK: `MonthlyReport` düz bir veri yapısıdır. Terminal tablosu
//! (`render`), ileride TUI (M08) ve web API (M09) aynı raporu kendi biçimlerinde gösterecek.
//! İlke: hesaplamayı sunumdan ayır.

use std::collections::BTreeMap;

use crate::category::Category;
use crate::error::RepositoryError;
use crate::money::Money;
use crate::month::YearMonth;
use crate::normalize::normalize;
use crate::percent::Percent;
use crate::repository::TransactionRepository;
use crate::transaction::Transaction;

/// Raporda bir kategorinin satırı. Tutarlar POZİTİF gider toplamlarıdır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryLine {
    pub category: Category,
    pub total: Money,
    /// Önceki aydaki aynı kategorinin gideri (yoksa sıfır).
    pub previous_total: Money,
    /// Önceki aya göre değişim. Önceki ay sıfırsa tanımsız: `None` ("yeni").
    pub change: Option<Percent>,
}

/// Bir ayın özeti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthlyReport {
    pub month: YearMonth,
    /// O aydaki işlem sayısı (gelir ve gider).
    pub transaction_count: usize,
    pub total_expense: Money,
    pub total_income: Money,
    pub previous_total_expense: Money,
    /// Toplam giderin önceki aya göre değişimi; önceki ay sıfırsa `None`.
    pub expense_change: Option<Percent>,
    /// Aydaki GÜN SAYISINA bölünmüş gider (Şubat 28/29, diğerleri 30/31). Kuruşa yuvarlanır.
    pub average_daily_expense: Money,
    /// Giderli kategoriler: büyük tutar önce, eşitlikte ada göre.
    pub categories: Vec<CategoryLine>,
    /// En büyük harcamalar (en fazla `TOP_EXPENSE_COUNT`), en büyüğü başta.
    pub top_expenses: Vec<Transaction>,
}

/// Raporda gösterilen en büyük harcama sayısı.
pub const TOP_EXPENSE_COUNT: usize = 5;

// [OGREN] `impl Iterator<Item = &Transaction>` DÖNÜŞ TİPİ: "bir yineleyici döndürüyorum, ama
// somut tipini (`Filter<Iter<..>, {closure}>`) söylemeyeceğim". Closure'ların adı yazılamaz, bu
// yüzden başka türlü dönmek mümkün değil (alternatif `Box<dyn Iterator>` ve heap tahsisi).
// Derleyici gerçek tipi bilir, çağrılar statik dağıtımla (satır içi) yapılır. `move` kelimesi
// closure'ın `month`'u (Copy) KENDİNE kopyalamasını sağlar; yoksa closure fonksiyonun yerel
// değişkenini ödünç alırdı ve fonksiyon dönünce o değişken ölürdü (derleyici bunu reddeder).
// Dönen yineleyici `transactions` diliminden ödünç alır (ömür elision kuralı); dilim yaşadığı
// sürece geçerlidir.
/// Verilen aydaki GİDER işlemleri.
fn expenses_in(
    month: YearMonth,
    transactions: &[Transaction],
) -> impl Iterator<Item = &Transaction> {
    transactions
        .iter()
        .filter(move |t| month.contains(t.date) && t.is_expense())
}

// [OGREN] `BTreeMap` ile `HashMap` farkı: `BTreeMap` anahtarları HER ZAMAN sıralı tutar
// (`Ord` ister) ve dolaşma sırası belirlidir; `HashMap` daha hızlıdır ama sırası belirsizdir
// (M03'te bunun için elle ikinci bir sıralama anahtarı eklemek zorunda kalmıştık). Raporda
// çıktının kararlı olması istenir ve kategori sayısı küçüktür; sıralı harita doğru seçimdir.
// Anahtar olarak `&Category` kullanıp sonda bir kez klonluyoruz: işlem başına `String` kopyası yok.
fn expense_totals<'a>(
    expenses: impl Iterator<Item = &'a Transaction>,
) -> BTreeMap<Category, Money> {
    let other = Category::other();
    let mut totals: BTreeMap<&Category, Money> = BTreeMap::new();

    for expense in expenses {
        let category = expense.category.as_ref().unwrap_or(&other);
        let total = totals.entry(category).or_insert(Money::ZERO);
        *total = *total + (-expense.amount);
    }

    totals
        .into_iter()
        .map(|(category, total)| (category.clone(), total))
        .collect()
}

impl MonthlyReport {
    /// `transactions` içinden `month` ve bir önceki ayı süzüp raporu hesaplar. Saf fonksiyon:
    /// dosya, veritabanı ve saat yok; aynı girdi her zaman aynı raporu verir.
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_core::month::YearMonth;
    /// use cuzdan_core::report::MonthlyReport;
    ///
    /// let month: YearMonth = "2026-11".parse().unwrap();
    /// let report = MonthlyReport::build(month, &[]);
    /// assert_eq!(report.transaction_count, 0);
    /// assert!(report.categories.is_empty());
    /// ```
    pub fn build(month: YearMonth, transactions: &[Transaction]) -> MonthlyReport {
        let transaction_count = transactions
            .iter()
            .filter(|t| month.contains(t.date))
            .count();

        let total_income: Money = transactions
            .iter()
            .filter(|t| month.contains(t.date) && t.amount > Money::ZERO)
            .map(|t| t.amount)
            .sum();

        let current_totals = expense_totals(expenses_in(month, transactions));
        let previous_totals = match month.previous() {
            Some(previous) => expense_totals(expenses_in(previous, transactions)),
            None => BTreeMap::new(),
        };

        let total_expense: Money = current_totals.values().sum();
        let previous_total_expense: Money = previous_totals.values().sum();

        let mut categories: Vec<CategoryLine> = current_totals
            .into_iter()
            .map(|(category, total)| {
                let previous_total = previous_totals
                    .get(&category)
                    .copied()
                    .unwrap_or(Money::ZERO);
                CategoryLine {
                    change: Percent::change(previous_total, total),
                    category,
                    total,
                    previous_total,
                }
            })
            .collect();
        // `sort_by_key` KARARLIDIR (stable): eşit tutarlılar `BTreeMap`'ten gelen ad sırasını korur.
        categories.sort_by_key(|line| std::cmp::Reverse(line.total));

        let mut biggest: Vec<&Transaction> = expenses_in(month, transactions).collect();
        biggest.sort_by_key(|t| t.amount); // gider negatif: en negatif = en büyük harcama
        let top_expenses = biggest
            .into_iter()
            .take(TOP_EXPENSE_COUNT)
            .cloned() // rapor, girdi diliminden bağımsız (sahipli) bir değer olsun
            .collect();

        MonthlyReport {
            month,
            transaction_count,
            total_expense,
            total_income,
            previous_total_expense,
            expense_change: Percent::change(previous_total_expense, total_expense),
            // Bir ayda en az 28 gün var; `None` (0'a bölme) pratikte olamaz, `unwrap_or` yalnızca tipi tatmin eder.
            average_daily_expense: total_expense
                .divide_rounded(month.days_in_month())
                .unwrap_or(Money::ZERO),
            categories,
            top_expenses,
        }
    }
}

// [OGREN] `+ use<'a>` "kesin yakalama" (precise capturing): Edition 2024'te `impl Trait` dönüş
// tipi, kapsamdaki TÜM ömürleri yakalar; yani `wanted: &str` parametresinin ömrü de dönen
// yineleyiciye bulaşırdı ve çağıran, `wanted`'ı yineleyiciden uzun yaşatmak zorunda kalırdı.
// Biz `wanted`'ı hemen normalize edip SAHİPLİ bir `String`'e çevirdiğimiz ve closure'a
// taşıdığımız için yineleyici yalnızca `transactions`'a bağlı: `use<'a>` bunu söyler.
/// Kategorisi `wanted` olan işlemler. Eşleştirme harf büyüklüğüne ve Türkçe harflere duyarsızdır
/// (`market` ile `Market`, `eglence` ile `Eğlence` aynıdır). Kategorisiz işlemler hiç eşleşmez.
pub fn with_category<'a>(
    transactions: &'a [Transaction],
    wanted: &str,
) -> impl Iterator<Item = &'a Transaction> + use<'a> {
    let wanted = normalize(wanted.trim());
    transactions.iter().filter(move |t| {
        t.category
            .as_ref()
            .is_some_and(|category| normalize(category.name()) == wanted)
    })
}

/// Depodan ilgili iki ayı okuyup raporu kurar.
pub fn build_report<R: TransactionRepository>(
    repo: &R,
    month: YearMonth,
) -> Result<MonthlyReport, RepositoryError> {
    let mut transactions = repo.find_by_month(month)?;
    if let Some(previous) = month.previous() {
        transactions.extend(repo.find_by_month(previous)?);
    }
    Ok(MonthlyReport::build(month, &transactions))
}

/// Depodaki en son ay (en yeni işlemin ayı). Depo boşsa `None`.
pub fn latest_month<R: TransactionRepository>(
    repo: &R,
) -> Result<Option<YearMonth>, RepositoryError> {
    // `find_all` (tarih, id) sıralı döner; sonuncusu en yenidir.
    Ok(repo
        .find_all()?
        .last()
        .map(|transaction| YearMonth::of(transaction.date)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::InMemoryRepository;
    use chrono::NaiveDate;

    fn month(text: &str) -> YearMonth {
        text.parse().expect("test ayı geçerli")
    }

    fn tx(
        year: i32,
        m: u32,
        day: u32,
        description: &str,
        kurus: i64,
        category: Option<&str>,
    ) -> Transaction {
        let date = NaiveDate::from_ymd_opt(year, m, day).expect("geçerli tarih");
        Transaction::new(
            0,
            date,
            description.to_string(),
            Money::from_kurus(kurus),
            category.map(|name| Category::new(name).expect("geçerli kategori")),
        )
    }

    fn kurus(value: i64) -> Money {
        Money::from_kurus(value)
    }

    #[test]
    fn empty_month_gives_zeroed_report() {
        let report = MonthlyReport::build(month("2026-11"), &[]);

        assert_eq!(report.transaction_count, 0);
        assert_eq!(report.total_expense, Money::ZERO);
        assert_eq!(report.total_income, Money::ZERO);
        assert_eq!(report.average_daily_expense, Money::ZERO);
        assert_eq!(report.expense_change, None);
        assert!(report.categories.is_empty());
        assert!(report.top_expenses.is_empty());
    }

    #[test]
    fn single_transaction_month() {
        let items = [tx(2026, 11, 3, "MİGROS", -30_000, Some("Market"))];
        let report = MonthlyReport::build(month("2026-11"), &items);

        assert_eq!(report.transaction_count, 1);
        assert_eq!(report.total_expense, kurus(30_000));
        assert_eq!(report.total_income, Money::ZERO);
        assert_eq!(report.categories.len(), 1);
        assert_eq!(report.categories[0].category.name(), "Market");
        assert_eq!(report.categories[0].total, kurus(30_000));
        assert_eq!(report.top_expenses.len(), 1);
        // 300,00 ₺ / 30 gün = 10,00 ₺
        assert_eq!(report.average_daily_expense, kurus(1000));
    }

    #[test]
    fn income_is_counted_but_not_in_expenses() {
        let items = [
            tx(2026, 11, 1, "MAAŞ", 1_000_000, None),
            tx(2026, 11, 2, "KAHVE", -5000, Some("Yeme-İçme")),
        ];
        let report = MonthlyReport::build(month("2026-11"), &items);

        assert_eq!(report.transaction_count, 2);
        assert_eq!(report.total_income, kurus(1_000_000));
        assert_eq!(report.total_expense, kurus(5000));
        assert_eq!(report.categories.len(), 1);
    }

    #[test]
    fn month_boundaries_are_inclusive_and_exclusive_correctly() {
        let items = [
            tx(2026, 10, 31, "EKİM SONU", -100, None),
            tx(2026, 11, 1, "KASIM BAŞI", -200, None),
            tx(2026, 11, 30, "KASIM SONU", -400, None),
            tx(2026, 12, 1, "ARALIK BAŞI", -800, None),
        ];
        let report = MonthlyReport::build(month("2026-11"), &items);

        assert_eq!(report.transaction_count, 2);
        assert_eq!(report.total_expense, kurus(600));
        // Önceki ay (Ekim) yalnızca karşılaştırmada kullanılır.
        assert_eq!(report.previous_total_expense, kurus(100));
    }

    #[test]
    fn year_boundary_compares_january_with_december() {
        let items = [
            tx(2025, 12, 31, "ARALIK", -1000, Some("Market")),
            tx(2026, 1, 1, "OCAK", -1500, Some("Market")),
        ];
        let report = MonthlyReport::build(month("2026-01"), &items);

        assert_eq!(report.previous_total_expense, kurus(1000));
        assert_eq!(report.expense_change.map(|p| p.tenths()), Some(500)); // +%50,0
    }

    #[test]
    fn february_average_uses_actual_days() {
        let items = [tx(2026, 2, 10, "X", -28_000, None)];
        // 2026: 28 gün → 10,00 ₺/gün
        assert_eq!(
            MonthlyReport::build(month("2026-02"), &items).average_daily_expense,
            kurus(1000)
        );

        // 2028 artık yıl: 29 gün → 280,00 / 29 = 9,655... ≈ 9,66 ₺
        let leap = [tx(2028, 2, 10, "X", -28_000, None)];
        assert_eq!(
            MonthlyReport::build(month("2028-02"), &leap).average_daily_expense,
            kurus(966)
        );
    }

    #[test]
    fn category_change_percent_and_new_categories() {
        let items = [
            tx(2026, 10, 5, "A", -10_000, Some("Market")),
            tx(2026, 10, 6, "B", -5_000, Some("Ulaşım")),
            tx(2026, 11, 5, "C", -15_000, Some("Market")),
            tx(2026, 11, 6, "D", -2_000, Some("Eğlence")),
        ];
        let report = MonthlyReport::build(month("2026-11"), &items);

        let market = &report.categories[0];
        assert_eq!(market.category.name(), "Market");
        assert_eq!(market.previous_total, kurus(10_000));
        assert_eq!(
            market.change.map(|p| p.to_string()),
            Some("50,0%".to_string())
        );

        // Geçen ay hiç olmayan kategori: yüzde tanımsız.
        let fun = &report.categories[1];
        assert_eq!(fun.category.name(), "Eğlence");
        assert_eq!(fun.previous_total, Money::ZERO);
        assert_eq!(fun.change, None);

        // Geçen ay olup bu ay olmayan kategori (Ulaşım) satır olmaz.
        assert_eq!(report.categories.len(), 2);
        // Toplam: 150,00 + 20,00 = 170,00; önceki 150,00 → +%13,3
        assert_eq!(report.total_expense, kurus(17_000));
        assert_eq!(report.expense_change.map(|p| p.tenths()), Some(133));
    }

    #[test]
    fn uncategorized_expenses_are_grouped_under_diger() {
        let items = [
            tx(2026, 11, 1, "A", -1000, None),
            tx(2026, 11, 2, "B", -500, Some("Diğer")),
        ];
        let report = MonthlyReport::build(month("2026-11"), &items);

        assert_eq!(report.categories.len(), 1);
        assert_eq!(report.categories[0].category.name(), "Diğer");
        assert_eq!(report.categories[0].total, kurus(1500));
    }

    #[test]
    fn categories_sorted_by_total_then_name() {
        let items = [
            tx(2026, 11, 1, "A", -1000, Some("Market")),
            tx(2026, 11, 2, "B", -1000, Some("Eğlence")),
            tx(2026, 11, 3, "C", -3000, Some("Ulaşım")),
        ];
        let report = MonthlyReport::build(month("2026-11"), &items);
        let names: Vec<&str> = report
            .categories
            .iter()
            .map(|l| l.category.name())
            .collect();
        assert_eq!(names, vec!["Ulaşım", "Eğlence", "Market"]);
    }

    #[test]
    fn top_expenses_are_limited_and_ordered() {
        let items: Vec<Transaction> = (1..=8)
            .map(|day| {
                tx(
                    2026,
                    11,
                    day,
                    &format!("G{day}"),
                    -(i64::from(day) * 100),
                    None,
                )
            })
            .collect();
        let report = MonthlyReport::build(month("2026-11"), &items);

        assert_eq!(report.top_expenses.len(), TOP_EXPENSE_COUNT);
        let amounts: Vec<i64> = report
            .top_expenses
            .iter()
            .map(|t| t.amount.kurus())
            .collect();
        assert_eq!(amounts, vec![-800, -700, -600, -500, -400]);
    }

    #[test]
    fn report_from_repository_includes_previous_month() {
        use crate::repository::TransactionRepository;

        let mut repo = InMemoryRepository::new();
        repo.save_many(&[
            tx(2026, 10, 15, "ESKİ", -1000, None),
            tx(2026, 11, 15, "YENİ", -2000, None),
            tx(2026, 12, 15, "GELECEK", -9999, None),
        ])
        .unwrap();

        let report = build_report(&repo, month("2026-11")).unwrap();
        assert_eq!(report.total_expense, kurus(2000));
        assert_eq!(report.previous_total_expense, kurus(1000));
        assert_eq!(report.expense_change.map(|p| p.tenths()), Some(1000));
    }

    #[test]
    fn with_category_ignores_case_and_turkish_letters() {
        let items = [
            tx(2026, 11, 1, "A", -1, Some("Eğlence")),
            tx(2026, 11, 2, "B", -1, Some("Market")),
            tx(2026, 11, 3, "C", -1, None),
        ];

        let found: Vec<&str> = with_category(&items, "eglence")
            .map(|t| t.description.as_str())
            .collect();
        assert_eq!(found, vec!["A"]);
        assert_eq!(with_category(&items, "  MARKET ").count(), 1);
        assert_eq!(with_category(&items, "yok").count(), 0);
        // Kategorisizler hiçbir adla eşleşmez.
        assert_eq!(with_category(&items, "-").count(), 0);
    }

    #[test]
    fn latest_month_finds_newest_or_none() {
        use crate::repository::TransactionRepository;

        let mut repo = InMemoryRepository::new();
        assert_eq!(latest_month(&repo).unwrap(), None);

        repo.save_many(&[
            tx(2026, 3, 1, "A", -1, None),
            tx(2026, 11, 9, "B", -1, None),
            tx(2026, 7, 1, "C", -1, None),
        ])
        .unwrap();
        assert_eq!(latest_month(&repo).unwrap(), Some(month("2026-11")));
    }
}
