//! Bütçe uyarıları: alan olayı (`BudgetAlert`) ve "bu uyarı zaten gönderildi mi?" kaydının port'u.
//!
//! Çekirdek yalnızca "ne oldu"yu ve mesajın metnini bilir; uyarının Telegram'a, e-postaya ya da
//! ekrana nasıl gideceği kenar crate'lerin (`cuzdan-worker`) işidir. Tekrarlayan uyarıyı önleme
//! kararı: docs/kararlar/0016-bildirim-teslim-garantisi.md

use crate::budget::{BudgetLevel, BudgetStatus, alerts};
use crate::category::Category;
use crate::error::RepositoryError;
use crate::money::Money;
use crate::month::YearMonth;

/// Bir uyarının kimliği: aynı ay + kategori + seviye için TEK uyarı gönderilir.
///
/// Seviye kimliğin parçası olduğundan "uyarı (%80)" ve sonradan "aşıldı (%100)" iki ayrı bildirimdir;
/// ama her biri ay içinde en fazla bir kez gider.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AlertKey {
    pub month: YearMonth,
    pub category: Category,
    pub level: BudgetLevel,
}

/// Gönderilmesi gereken bir bütçe uyarısı (alan olayı).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetAlert {
    pub month: YearMonth,
    pub category: Category,
    /// Yalnızca `Warning` ya da `Exceeded` olabilir (`collect_alerts` yalnızca bunları üretir).
    pub level: BudgetLevel,
    pub spent: Money,
    pub limit: Money,
}

impl BudgetAlert {
    pub fn key(&self) -> AlertKey {
        AlertKey {
            month: self.month,
            category: self.category.clone(),
            level: self.level,
        }
    }

    /// Kullanıcıya gidecek Türkçe metin. İşlem açıklamaları ASLA yer almaz; yalnızca kategori
    /// adı ve tutarlar (özel veri dış servise en az düzeyde çıkar).
    pub fn message(&self) -> String {
        let headline = match self.level {
            BudgetLevel::Exceeded => "Bütçe AŞILDI",
            BudgetLevel::Warning => "Bütçe uyarısı",
            BudgetLevel::Ok => "Bütçe",
        };
        format!(
            "{headline}: {} ({}). Harcanan {} / limit {}.",
            self.category.name(),
            self.month,
            self.spent,
            self.limit
        )
    }
}

/// Bir ayın bütçe durumlarından uyarı gerektirenleri olaya çevirir.
pub fn collect_alerts(month: YearMonth, statuses: &[BudgetStatus]) -> Vec<BudgetAlert> {
    alerts(statuses)
        .map(|status| BudgetAlert {
            month,
            category: status.category.clone(),
            level: status.level,
            spent: status.spent,
            limit: status.limit,
        })
        .collect()
}

// [TASARIM] `claim` (sahiplen) tek atomik adımdır: "daha önce yoksa ekle ve `true` dön". İki
// ayrı adım (`contains` + `insert`) iki işçi aynı anda çalışırsa ikisinin de "yok" görmesine ve
// çift gönderime yol açardı (kontrol-sonra-işlem, TOCTOU yarışı). SQLite'ta tek bir
// `INSERT ... ON CONFLICT DO NOTHING` bunu garanti eder.
/// Gönderilmiş uyarıların kalıcı kaydı.
pub trait AlertLog {
    /// Uyarıyı "gönderiliyor" diye işaretler. `true`: ilk kez, gönderme sırası bizde.
    /// `false`: daha önce işaretlenmiş, GÖNDERME.
    fn claim(&mut self, key: &AlertKey) -> Result<bool, RepositoryError>;

    /// İşareti geri alır (gönderim kalıcı olarak başarısız olursa bir sonraki turda tekrar denensin).
    fn release(&mut self, key: &AlertKey) -> Result<(), RepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::Budget;
    use crate::report::MonthlyReport;

    fn month() -> YearMonth {
        "2026-11".parse().unwrap()
    }

    fn statuses(spent: &[(&str, i64)]) -> Vec<BudgetStatus> {
        let budget = Budget::from_toml_str(
            "[[limit]]\nkategori = \"Market\"\naylik = \"1.000,00\"\n\n\
             [[limit]]\nkategori = \"Eğlence\"\naylik = \"500,00\"\n",
        )
        .unwrap();
        let transactions: Vec<_> = spent
            .iter()
            .map(|&(category, kurus)| {
                crate::transaction::Transaction::new(
                    0,
                    chrono::NaiveDate::from_ymd_opt(2026, 11, 5).unwrap(),
                    "X".into(),
                    Money::from_kurus(-kurus),
                    Some(Category::new(category).unwrap()),
                )
            })
            .collect();
        budget.evaluate(&MonthlyReport::build(month(), &transactions))
    }

    #[test]
    fn only_warning_and_exceeded_become_alerts() {
        // Market %85 (uyarı), Eğlence %20 (normal).
        let found = collect_alerts(
            month(),
            &statuses(&[("Market", 85_000), ("Eğlence", 10_000)]),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].category.name(), "Market");
        assert_eq!(found[0].level, BudgetLevel::Warning);
    }

    #[test]
    fn exceeded_and_warning_have_different_keys() {
        let warning = collect_alerts(month(), &statuses(&[("Market", 85_000)]));
        let exceeded = collect_alerts(month(), &statuses(&[("Market", 120_000)]));
        assert_ne!(warning[0].key(), exceeded[0].key());
    }

    #[test]
    fn message_has_amounts_and_no_transaction_details() {
        let alert = &collect_alerts(month(), &statuses(&[("Market", 120_000)]))[0];
        let text = alert.message();
        assert!(text.contains("AŞILDI") && text.contains("Market"), "{text}");
        assert!(
            text.contains("1.200,00 ₺") && text.contains("1.000,00 ₺"),
            "{text}"
        );
        assert!(text.contains("2026-11"), "{text}");
    }

    #[test]
    fn nothing_to_report_when_all_is_normal() {
        assert!(collect_alerts(month(), &statuses(&[])).is_empty());
    }
}
