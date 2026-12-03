//! `cuzdan demo` için elle yazılmış, tamamen uydurma örnek işlemler.
//!
//! Gerçek ekstre verisi içermez (bkz. CLAUDE.md, Gizlilik).

use chrono::NaiveDate;

use crate::category::Category;
use crate::money::Money;
use crate::transaction::Transaction;

/// Kasım 2026 için 15 sentetik işlem döndürür.
pub fn sample_transactions() -> Vec<Transaction> {
    // (gün, açıklama, kuruş, kategori)
    let rows: [(u32, &str, i64, Option<Category>); 15] = [
        (1, "MAAŞ", 4_500_000, None),
        (2, "MİGROS ANKARA", -125_075, Some(Category::Groceries)),
        (3, "KAHVECİ ŞOK", -18_500, Some(Category::Dining)),
        (4, "İSKİ SU FATURASI", -42_030, Some(Category::Utilities)),
        (5, "NETFLIX", -22_990, Some(Category::Subscriptions)),
        (7, "A101 İSTANBUL", -64_320, Some(Category::Groceries)),
        (8, "AKBİL YÜKLEME", -50_000, Some(Category::Transport)),
        (10, "ECZANE ÇINAR", -37_550, Some(Category::Health)),
        (12, "SİNEMA BİLETİ", -45_000, Some(Category::Entertainment)),
        (14, "LOKANTA IĞDIR", -89_900, Some(Category::Dining)),
        (15, "ELEKTRİK FATURASI", -112_480, Some(Category::Utilities)),
        (18, "BIM 0412", -31_790, Some(Category::Groceries)),
        (21, "BİLİNMEYEN POS 8841", -15_000, None),
        (24, "TAKSİ", -28_000, Some(Category::Transport)),
        (27, "SPOTIFY", -5_999, Some(Category::Subscriptions)),
    ];

    rows.iter()
        .zip(1u32..)
        .map(|((day, description, kurus, category), id)| {
            Transaction::new(
                id,
                date(2026, 11, *day),
                description.to_string(),
                Money::from_kurus(*kurus),
                *category,
            )
        })
        .collect()
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    // [DIKKAT] Test dışında `expect` normalde yasak; burada tarihler yukarıda sabit yazılı
    // ve elle doğrulandı, geçersiz tarih mümkün değil. Dış veri gelince (M02) bu `Result` olur.
    NaiveDate::from_ymd_opt(year, month, day).expect("demo tarihleri sabit ve geçerli")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_fifteen_transactions_with_unique_ids() {
        let items = sample_transactions();
        assert_eq!(items.len(), 15);
        let mut ids: Vec<u32> = items.iter().map(|t| t.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), 15);
    }
}
