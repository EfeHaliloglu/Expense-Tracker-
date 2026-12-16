//! Bütçe: kategori başına aylık limitler ve harcamanın limite göre durumu.
//!
//! Limitler `config/butce.toml` dosyasından gelir. %80'de uyarı, %100'de aşıldı sınırı
//! TAM sayı çarpımıyla hesaplanır (bölme ve yuvarlama yok), bu yüzden eşikler kesindir.

use std::cmp::Ordering;

use serde::Deserialize;

use crate::category::Category;
use crate::error::BudgetError;
use crate::money::Money;
use crate::percent::Percent;
use crate::report::MonthlyReport;

/// Uyarı eşiği: limitin yüzde kaçında uyarı verilir.
pub const WARNING_PERCENT: i128 = 80;

// [OGREN] `derive(PartialOrd, Ord)` bir enum için VARYANT SIRASINA göre karşılaştırır:
// tanımda önce yazılan küçüktür. Burada `Ok < Warning < Exceeded`; "en ciddi olan en büyük"
// anlamına gelir. Sıra anlamlı olduğu için varyantları yeniden dizmek davranışı değiştirir.
// [KIYAS] C#'ta enum sayısal değerine göre karşılaştırılır, ama sıra tanımdan değil, açıkça
// verilen sayıdan gelir ve kolayca bozulur. Rust'ta sıra yalnızca tanım sırasıdır.
/// Bir kategorinin bütçe durumu, en iyiden en kötüye.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BudgetLevel {
    /// Limitin %80'inin altında.
    Ok,
    /// Limitin %80'i ya da üstü, ama henüz aşılmadı.
    Warning,
    /// Limit doldu ya da aşıldı (%100 ve üstü).
    Exceeded,
}

/// Bir kategori için aylık limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetLimit {
    pub category: Category,
    pub monthly_limit: Money,
}

/// Bir kategorinin bir aydaki bütçe durumu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetStatus {
    pub category: Category,
    pub limit: Money,
    /// O aydaki toplam gider (pozitif).
    pub spent: Money,
    pub level: BudgetLevel,
}

impl BudgetStatus {
    /// Harcamanın limite oranı (%). Limit sıfır olamayacağı için pratikte hep `Some`.
    pub fn usage(&self) -> Option<Percent> {
        Percent::ratio(self.spent, self.limit)
    }

    /// Kalan tutar; limit aşıldıysa negatif.
    pub fn remaining(&self) -> Money {
        self.limit - self.spent
    }

    // [TASARIM] Doğrusal tahmin: "ayın geri kalanında da bugüne kadarki günlük ortalamayla
    // harcanırsa". Kira ya da fatura gibi ayın başında bir kez ödenenler bu tahmini şişirir; daha
    // akıllı bir model (geçen ayların aynı günü, kategoriye göre düzenli ödemeler) daha az şaşırtırdı
    // ama açıklanması zor olurdu. Ekran tahmini her zaman "bu hızla" diye niteler.
    // [OGREN] Bölme EN SONDA ve tam sayıyla: `harcanan × ayın günü ÷ geçen gün`. Önce bölseydik
    // (günlük ortalama) kuruşun altı kaybolur ve 31 ile çarpılınca büyürdü. `i128`'e genişletmek
    // çarpımın taşmasını imkânsız kılar; sonuç `i64`'e sığmazsa `None` (bkz. `Percent::ratio`).
    /// Ay sonu tahmini: bugüne kadarki günlük ortalamayla ayın sonunda ne kadar harcanmış olur?
    ///
    /// `elapsed_days` ayın geçen gün sayısı (bugün dahil), `days_in_month` ayın uzunluğu. Ay
    /// bittiyse (`elapsed_days >= days_in_month`) tahmine gerek yoktur, gün sayısı sıfırsa
    /// hesaplanamaz: ikisinde de `None`.
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_core::budget::{BudgetLevel, BudgetStatus};
    /// use cuzdan_core::category::Category;
    /// use cuzdan_core::money::Money;
    ///
    /// // Limit 3.000,00 ₺; ayın ilk 10 gününde 1.200,00 ₺ harcanmış, ay 30 gün.
    /// let status = BudgetStatus {
    ///     category: Category::new("Market").unwrap(),
    ///     limit: Money::from_kurus(300_000),
    ///     spent: Money::from_kurus(120_000),
    ///     level: BudgetLevel::Ok,
    /// };
    /// let projection = status.projection(10, 30).unwrap();
    /// assert_eq!(projection.amount, Money::from_kurus(360_000)); // 3.600,00 ₺
    /// assert_eq!(projection.level, BudgetLevel::Exceeded);       // limit 3.000,00 ₺
    /// ```
    pub fn projection(&self, elapsed_days: u32, days_in_month: u32) -> Option<Projection> {
        if elapsed_days == 0 || elapsed_days >= days_in_month {
            return None;
        }
        let numerator = i128::from(self.spent.kurus()) * i128::from(days_in_month);
        let denominator = i128::from(elapsed_days);
        // Yarımı sıfırdan uzağa yuvarlama (kuruşun yarısı yukarı): `Percent` ile aynı kural.
        let half = denominator / 2;
        let rounded = if numerator >= 0 {
            (numerator + half) / denominator
        } else {
            (numerator - half) / denominator
        };
        let amount = Money::from_kurus(i64::try_from(rounded).ok()?);
        Some(Projection {
            amount,
            level: level_for(amount, self.limit),
        })
    }
}

/// Ay sonu tahmini (`BudgetStatus::projection`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Projection {
    /// Bu hızla ay sonunda harcanmış olacak tutar.
    pub amount: Money,
    /// O tutarın limite göre seviyesi: `Exceeded` "bu hızla limiti aşar" demek.
    pub level: BudgetLevel,
}

// [OGREN] ELLE `Ord` IMPLEMENTASYONU. `derive` alanları tanım sırasıyla karşılaştırırdı;
// biz "önce ciddiyet, sonra doluluk oranı" istiyoruz ve oran bir alan değil, hesaplanan bir
// değer. Kurallar: (1) `Ord`, `Eq` ile TUTARLI olmalı: `cmp == Equal` ancak ve ancak `==`
// iken. Bu yüzden son adımlarda limit, harcama ve kategoriyi de karşılaştırıp hiçbir alanı
// dışarıda bırakmıyoruz. (2) `PartialOrd`, `Ord`'a yönlendirir (`Some(self.cmp(other))`);
// ikisi farklı sonuç verirse `sort` ve `BTreeMap` tuhaflaşır.
// Oran karşılaştırması bölmesiz, çapraz çarpımla: a.spent/a.limit ? b.spent/b.limit
// ⇔ a.spent*b.limit ? b.spent*a.limit (limitler pozitif).
impl Ord for BudgetStatus {
    fn cmp(&self, other: &Self) -> Ordering {
        let left = i128::from(self.spent.kurus()) * i128::from(other.limit.kurus());
        let right = i128::from(other.spent.kurus()) * i128::from(self.limit.kurus());

        self.level
            .cmp(&other.level)
            .then_with(|| left.cmp(&right))
            .then_with(|| self.limit.cmp(&other.limit))
            .then_with(|| self.spent.cmp(&other.spent))
            .then_with(|| self.category.cmp(&other.category))
    }
}

impl PartialOrd for BudgetStatus {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Harcama ve limite göre seviye. Bölme yok: `spent >= limit` ve `spent * 100 >= limit * 80`.
/// Yuvarlama kullanılsaydı %79,96 "%80" görünüp uyarı verebilirdi; çarpımla eşik KESİN'dir.
fn level_for(spent: Money, limit: Money) -> BudgetLevel {
    let spent = i128::from(spent.kurus());
    let limit = i128::from(limit.kurus());

    if spent >= limit {
        BudgetLevel::Exceeded
    } else if spent * 100 >= limit * WARNING_PERCENT {
        BudgetLevel::Warning
    } else {
        BudgetLevel::Ok
    }
}

/// Doğrulanmış bütçe: her kategori için tam olarak bir pozitif limit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Budget {
    limits: Vec<BudgetLimit>,
}

impl Budget {
    pub fn limits(&self) -> &[BudgetLimit] {
        &self.limits
    }

    /// `butce.toml` metnini okuyup doğrular. Dosyayı açmak çağıranın işidir.
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_core::budget::Budget;
    ///
    /// let toml = r#"
    /// [[limit]]
    /// kategori = "Market"
    /// aylik = "3.000,00"
    /// "#;
    /// let budget = Budget::from_toml_str(toml).unwrap();
    /// assert_eq!(budget.limits().len(), 1);
    /// ```
    pub fn from_toml_str(text: &str) -> Result<Budget, BudgetError> {
        let file: RawBudgetFile = toml::from_str(text)?;

        let mut limits: Vec<BudgetLimit> = Vec::with_capacity(file.limits.len());
        for (position, raw) in file.limits.into_iter().enumerate() {
            let index = position + 1;
            let category = Category::new(&raw.category)
                .map_err(|source| BudgetError::InvalidCategory { index, source })?;

            if raw.monthly_limit <= Money::ZERO {
                return Err(BudgetError::NonPositiveLimit {
                    index,
                    category: category.name().to_string(),
                });
            }
            if limits.iter().any(|limit| limit.category == category) {
                return Err(BudgetError::DuplicateCategory {
                    category: category.name().to_string(),
                });
            }

            limits.push(BudgetLimit {
                category,
                monthly_limit: raw.monthly_limit,
            });
        }

        Ok(Budget { limits })
    }

    /// Her limit için raporun ayındaki durumu hesaplar. Sıra: dosyadaki sıra.
    ///
    /// Raporda hiç gideri olmayan kategorinin harcaması sıfırdır. Kategori adı BÜYÜK/KÜÇÜK
    /// HARF DUYARLI eşleşir (`Market` ile `market` farklıdır, ADR 0006).
    pub fn evaluate(&self, report: &MonthlyReport) -> Vec<BudgetStatus> {
        self.limits
            .iter()
            .map(|limit| {
                let spent = report
                    .categories
                    .iter()
                    .find(|line| line.category == limit.category)
                    .map_or(Money::ZERO, |line| line.total);

                BudgetStatus {
                    category: limit.category.clone(),
                    limit: limit.monthly_limit,
                    spent,
                    level: level_for(spent, limit.monthly_limit),
                }
            })
            .collect()
    }
}

/// Yalnızca uyarı ya da aşım durumundakiler (bildirim gerektirenler).
pub fn alerts(statuses: &[BudgetStatus]) -> impl Iterator<Item = &BudgetStatus> {
    statuses.iter().filter(|s| s.level != BudgetLevel::Ok)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBudgetFile {
    #[serde(rename = "limit", default)]
    limits: Vec<RawLimit>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLimit {
    #[serde(rename = "kategori")]
    category: String,
    #[serde(rename = "aylik")]
    monthly_limit: Money,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::month::YearMonth;
    use crate::transaction::Transaction;
    use chrono::NaiveDate;

    fn kurus(value: i64) -> Money {
        Money::from_kurus(value)
    }

    fn category(name: &str) -> Category {
        Category::new(name).expect("geçerli kategori")
    }

    fn status(name: &str, limit: i64, spent: i64) -> BudgetStatus {
        BudgetStatus {
            category: category(name),
            limit: kurus(limit),
            spent: kurus(spent),
            level: level_for(kurus(spent), kurus(limit)),
        }
    }

    #[test]
    fn thresholds_are_exact_at_eighty_and_hundred_percent() {
        // Limit 1000,00 ₺ = 100_000 kuruş.
        let limit = kurus(100_000);

        assert_eq!(level_for(Money::ZERO, limit), BudgetLevel::Ok);
        assert_eq!(level_for(kurus(79_999), limit), BudgetLevel::Ok); // %79,999
        assert_eq!(level_for(kurus(80_000), limit), BudgetLevel::Warning); // tam %80
        assert_eq!(level_for(kurus(99_999), limit), BudgetLevel::Warning);
        assert_eq!(level_for(kurus(100_000), limit), BudgetLevel::Exceeded); // tam %100
        assert_eq!(level_for(kurus(250_000), limit), BudgetLevel::Exceeded);
    }

    #[test]
    fn eighty_percent_threshold_works_with_awkward_limits() {
        // Limit 333 kuruş: %80 = 266,4 → 266 hâlâ Ok, 267 Warning (bölmeyle yuvarlansaydı kayardı).
        let limit = kurus(333);
        assert_eq!(level_for(kurus(266), limit), BudgetLevel::Ok);
        assert_eq!(level_for(kurus(267), limit), BudgetLevel::Warning);
    }

    #[test]
    fn levels_order_from_ok_to_exceeded() {
        assert!(BudgetLevel::Ok < BudgetLevel::Warning);
        assert!(BudgetLevel::Warning < BudgetLevel::Exceeded);
    }

    #[test]
    fn statuses_sort_most_severe_first_then_by_usage() {
        let mut statuses = [
            status("Düşük", 1000, 100),   // %10 Ok
            status("Aşıldı", 1000, 1500), // %150 Exceeded
            status("Uyarı", 1000, 900),   // %90 Warning
            status("Orta", 1000, 500),    // %50 Ok
            status("Uyarı2", 1000, 850),  // %85 Warning
        ];
        statuses.sort_by(|a, b| b.cmp(a));

        let names: Vec<&str> = statuses.iter().map(|s| s.category.name()).collect();
        assert_eq!(names, vec!["Aşıldı", "Uyarı", "Uyarı2", "Orta", "Düşük"]);
    }

    #[test]
    fn ord_is_consistent_with_eq() {
        let a = status("A", 1000, 500);
        let same_usage_other_scale = status("A", 2000, 1000); // aynı %50, farklı limit
        assert_ne!(a, same_usage_other_scale);
        assert_ne!(a.cmp(&same_usage_other_scale), Ordering::Equal);
        assert_eq!(a.cmp(&a.clone()), Ordering::Equal);
    }

    #[test]
    fn usage_and_remaining() {
        let over = status("A", 1000, 1250);
        assert_eq!(
            over.usage().map(|p| p.to_string()),
            Some("125,0%".to_string())
        );
        assert_eq!(over.remaining(), kurus(-250));
        assert_eq!(status("A", 1000, 0).remaining(), kurus(1000));
    }

    #[test]
    fn projection_extends_the_daily_average_to_the_month_end() {
        // 15 günde 450,00 → 31 günde 930,00 (limit 1000,00: yakın).
        let projection = status("A", 100_000, 45_000).projection(15, 31).unwrap();
        assert_eq!(projection.amount, kurus(93_000));
        assert_eq!(projection.level, BudgetLevel::Warning);

        // 1 günde 400,00 → 30 günde 12.000,00: daha ilk gün "aşar" der.
        let early = status("A", 100_000, 40_000).projection(1, 30).unwrap();
        assert_eq!(early.amount, kurus(1_200_000));
        assert_eq!(early.level, BudgetLevel::Exceeded);
    }

    #[test]
    fn projection_divides_last_and_rounds_half_kurus_up() {
        // 100 kuruş × 31 ÷ 3 = 1033,33… → 1033; 101 × 31 ÷ 2 = 1565,5 → 1566.
        assert_eq!(
            status("A", 10_000, 100).projection(3, 31).unwrap().amount,
            kurus(1_033)
        );
        assert_eq!(
            status("A", 10_000, 101).projection(2, 31).unwrap().amount,
            kurus(1_566)
        );
    }

    #[test]
    fn no_projection_for_a_finished_month_or_day_zero() {
        let finished = status("A", 1000, 500);
        assert_eq!(finished.projection(30, 30), None);
        assert_eq!(finished.projection(31, 30), None);
        assert_eq!(finished.projection(0, 30), None);
        // Harcama yoksa tahmin de sıfır (yolunda).
        let idle = status("A", 1000, 0).projection(10, 30).unwrap();
        assert_eq!((idle.amount, idle.level), (Money::ZERO, BudgetLevel::Ok));
    }

    #[test]
    fn huge_spending_does_not_overflow_the_projection() {
        let huge = status("A", 1000, i64::MAX);
        // i64::MAX × 31 ÷ 2 `i64`'e sığmaz: tahmin yok, panik de yok.
        assert_eq!(huge.projection(2, 31), None);
    }

    const SAMPLE: &str = r#"
        [[limit]]
        kategori = "Market"
        aylik = "3.000,00"

        [[limit]]
        kategori = "Eğlence"
        aylik = "500,00 TL"
    "#;

    #[test]
    fn parses_limits_with_turkish_money_text() {
        let budget = Budget::from_toml_str(SAMPLE).unwrap();
        assert_eq!(budget.limits().len(), 2);
        assert_eq!(budget.limits()[0].monthly_limit, kurus(300_000));
        assert_eq!(budget.limits()[1].category.name(), "Eğlence");
    }

    #[test]
    fn empty_file_is_an_empty_budget() {
        assert!(Budget::from_toml_str("").unwrap().limits().is_empty());
    }

    #[test]
    fn rejects_invalid_files() {
        let cases = [
            ("[[limit]]\nkategori = \"A\"\naylik = \"0,00\"\n", "sıfır"),
            (
                "[[limit]]\nkategori = \"A\"\naylik = \"-5,00\"\n",
                "negatif",
            ),
            (
                "[[limit]]\nkategori = \" \"\naylik = \"5,00\"\n",
                "boş kategori",
            ),
            ("[[limit]]\nkategori = \"A\"\naylik = 500\n", "sayı"),
            ("[[limit]]\nkategori = \"A\"\naylik = \"abc\"\n", "metin"),
            ("[[limit]]\nkategori = \"A\"\n", "limitsiz"),
            (
                "[[limit]]\nkategori = \"A\"\naylik = \"5,00\"\nfazla = 1\n",
                "bilinmeyen alan",
            ),
        ];
        for (toml, name) in cases {
            assert!(
                Budget::from_toml_str(toml).is_err(),
                "{name} reddedilmeliydi"
            );
        }
    }

    #[test]
    fn rejects_duplicate_categories() {
        let toml = "[[limit]]\nkategori = \"A\"\naylik = \"1,00\"\n\n\
                    [[limit]]\nkategori = \"A\"\naylik = \"2,00\"\n";
        assert_eq!(
            Budget::from_toml_str(toml),
            Err(BudgetError::DuplicateCategory {
                category: "A".to_string()
            })
        );
    }

    fn report_with(expenses: &[(&str, i64)]) -> MonthlyReport {
        let date = NaiveDate::from_ymd_opt(2026, 11, 10).unwrap();
        let transactions: Vec<Transaction> = expenses
            .iter()
            .map(|(name, amount)| {
                Transaction::new(
                    0,
                    date,
                    "X".to_string(),
                    kurus(-amount),
                    Some(category(name)),
                )
            })
            .collect();
        let month: YearMonth = "2026-11".parse().unwrap();
        MonthlyReport::build(month, &transactions)
    }

    #[test]
    fn evaluate_reads_spending_from_the_report() {
        let budget = Budget::from_toml_str(SAMPLE).unwrap();
        // Market 3.000,00 limitinin %90'ı; Eğlence'ye hiç harcama yok.
        let report = report_with(&[("Market", 270_000)]);

        let statuses = budget.evaluate(&report);
        assert_eq!(statuses.len(), 2);
        assert_eq!(statuses[0].level, BudgetLevel::Warning);
        assert_eq!(statuses[0].spent, kurus(270_000));
        assert_eq!(statuses[1].level, BudgetLevel::Ok);
        assert_eq!(statuses[1].spent, Money::ZERO);
    }

    #[test]
    fn evaluate_sums_all_expenses_of_a_category() {
        let budget = Budget::from_toml_str(SAMPLE).unwrap();
        let report = report_with(&[("Eğlence", 20_000), ("Eğlence", 30_000)]);
        let statuses = budget.evaluate(&report);
        // 200 + 300 = 500,00 ₺ = limitin tamamı
        assert_eq!(statuses[1].level, BudgetLevel::Exceeded);
    }

    #[test]
    fn alerts_skip_ok_statuses() {
        let statuses = vec![
            status("A", 1000, 100),
            status("B", 1000, 900),
            status("C", 1000, 2000),
        ];
        let alert_names: Vec<&str> = alerts(&statuses).map(|s| s.category.name()).collect();
        assert_eq!(alert_names, vec!["B", "C"]);
    }

    #[test]
    fn repository_budget_file_is_valid() {
        let text = include_str!("../../../config/butce.toml");
        assert!(Budget::from_toml_str(text).is_ok());
    }
}
