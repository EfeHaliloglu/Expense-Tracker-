//! Tek bir banka işlemini temsil eden `Transaction` tipi.

use chrono::NaiveDate;

use crate::category::Category;
use crate::currency::CurrencyAmount;
use crate::money::Money;

// [TASARIM] Gelir/gider ayrımı tutarın işaretiyle yapılır: gider negatif, gelir pozitif.
// Alternatif `Direction` enum'uydu; ekstre biçimleri zaten işaretli tutar ya da Borç/Alacak
// verdiği için işaretli tutar dönüşümü azaltır. Ayrıntı: docs/kararlar/0002.
// [OGREN] Burada `description` bir `String`: yapı açıklamanın sahibidir (ownership).
// `&str` olsaydı yapı başka birinin verisine bağlı kalır ve ömür parametresi gerekirdi.
/// Bir banka hesabındaki tek bir hareket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub id: u32,
    pub date: NaiveDate,
    pub description: String,
    /// Negatif: gider, pozitif: gelir.
    pub amount: Money,
    /// `None`: henüz kategorilenmemiş.
    pub category: Option<Category>,
    /// Ekstre yabancı para biriminde ise ORİJİNAL tutar (`amount` o günün kuruyla TL karşılığıdır).
    /// TL işlemlerde `None`. Parmak izi (tekrar yüklemeyi önleme) bu tutardan hesaplanır, çünkü
    /// kur değişse de aynı ekstre aynı kalmalıdır. Bkz. docs/kararlar/0015.
    pub original: Option<CurrencyAmount>,
}

impl Transaction {
    /// Yeni bir işlem oluşturur. Açıklamanın sahipliğini (ownership) alır.
    pub fn new(
        id: u32,
        date: NaiveDate,
        description: String,
        amount: Money,
        category: Option<Category>,
    ) -> Self {
        Transaction {
            id,
            date,
            description,
            amount,
            category,
            original: None,
        }
    }

    /// Orijinal (yabancı para) tutarı ekler; `amount` TL karşılığı olarak kalır.
    pub fn with_original(mut self, original: CurrencyAmount) -> Self {
        self.original = Some(original);
        self
    }

    /// İşlem bir gider mi?
    pub fn is_expense(&self) -> bool {
        self.amount.is_negative()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(amount: i64) -> Transaction {
        let date = NaiveDate::from_ymd_opt(2026, 11, 3).expect("geçerli tarih");
        Transaction::new(1, date, "TEST".to_string(), Money::from_kurus(amount), None)
    }

    #[test]
    fn negative_amount_is_expense() {
        assert!(sample(-100).is_expense());
    }

    #[test]
    fn positive_and_zero_are_not_expenses() {
        assert!(!sample(100).is_expense());
        assert!(!sample(0).is_expense());
    }
}
