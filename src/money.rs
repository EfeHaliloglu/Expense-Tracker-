//! Para tutarı değer nesnesi (value object): `Money`.
//!
//! Tutar kuruş cinsinden `i64` olarak tutulur; ondalıklı sayı (`f64`) asla kullanılmaz.
//! Neden: bkz. docs/kararlar/0001-para-icin-tamsayi-kurus.md

use std::fmt;
use std::iter::Sum;
use std::ops::{Add, Neg, Sub};

// [OGREN] `Money(i64)` bir "newtype"tır: tek alanlı bir tuple struct. Çalışma zamanında
// düz bir `i64` kadar yer kaplar ama derleyici için ayrı bir tiptir; yani yanlışlıkla
// `Money` yerine "gün sayısı" gibi bir `i64` veremezsin.
// [KIYAS] C#'ta `readonly record struct Money(long Kurus)` en yakın karşılığıdır.
// `Copy` olduğu için fonksiyonlara değer olarak geçilebilir; taşıma (move) sorunu yaşamazsın.
// Bu, `Copy` yapılabilen küçük tiplerin ayrıcalığıdır (bkz. docs/ogrenme/M01).
/// Kuruş cinsinden bir para tutarı. Negatif değer gideri, pozitif değer geliri gösterir.
///
/// # Örnek
/// ```
/// use cuzdan::money::Money;
///
/// let kahve = Money::from_kurus(-4590);
/// assert_eq!(kahve.to_string(), "-45,90 ₺");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Money(i64);

impl Money {
    /// Sıfır tutar.
    pub const ZERO: Money = Money(0);

    /// Kuruş cinsinden bir tutardan `Money` üretir.
    pub fn from_kurus(kurus: i64) -> Self {
        Money(kurus)
    }

    /// Tutarı kuruş olarak döndürür.
    pub fn kurus(self) -> i64 {
        self.0
    }

    /// Tutar sıfırdan küçükse `true` (yani bir gider).
    pub fn is_negative(self) -> bool {
        self.0 < 0
    }
}

// [DIKKAT] Taşma (overflow): `i64` sınırını aşarsan debug derlemede panik, release derlemede
// sessizce sarar. Kuruş cinsinden sınır yaklaşık 92 katrilyon lira olduğu için kişisel
// finans için pratikte ulaşılamaz; bu yüzden `checked_add` karmaşıklığına girmedik.
impl Add for Money {
    type Output = Money;

    fn add(self, other: Money) -> Money {
        Money(self.0 + other.0)
    }
}

impl Sub for Money {
    type Output = Money;

    fn sub(self, other: Money) -> Money {
        Money(self.0 - other.0)
    }
}

impl Neg for Money {
    type Output = Money;

    fn neg(self) -> Money {
        Money(-self.0)
    }
}

// [OGREN] `Sum` trait'i `.sum()` çağrısını mümkün kılar. İki varyantı yazıyoruz:
// değerlerden (`Money`) ve referanslardan (`&Money`). `iter()` referans üretir,
// `into_iter()` değer üretir; ikisiyle de `.sum()` çalışsın istiyoruz.
// `'a` bir ömür parametresidir (lifetime): "bu referans en az `'a` kadar yaşar" der.
// Şimdilik şunu bilmen yeterli: referans tutan her tipte bir ömür vardır. M03'te ayrıntı.
// [KIYAS] C#'ta LINQ'in `Sum()` metodu sayısal tipler için hazırdır; kendi tipin için
// `Aggregate` yazarsın. Rust'ta ise `Sum` trait'ini implemente edersin.
impl Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Money {
        iter.fold(Money::ZERO, |acc, m| acc + m)
    }
}

impl<'a> Sum<&'a Money> for Money {
    fn sum<I: Iterator<Item = &'a Money>>(iter: I) -> Money {
        // `*m`: referansın gösterdiği değeri kopyalar (`Money` `Copy` olduğu için sorun yok).
        iter.fold(Money::ZERO, |acc, m| acc + *m)
    }
}

// [OGREN] `Display` trait'i `{}` ile biçimlendirmeyi sağlar ve bedavaya `.to_string()` verir.
impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // [DIKKAT] `-i64::MIN` taşar, `.abs()` da öyle. `unsigned_abs()` her değerde güvenlidir.
        let kurus = self.0.unsigned_abs();
        let lira = kurus / 100;
        let remainder = kurus % 100;
        let sign = if self.0 < 0 { "-" } else { "" };

        let text = format!("{sign}{},{remainder:02} ₺", group_thousands(lira));
        // `pad` kullanmak `{:>12}` gibi genişlik/hizalama belirteçlerinin çalışmasını sağlar.
        f.pad(&text)
    }
}

/// Sayıyı Türkçe biçimde binlik noktalarla yazar: `1234567` → `"1.234.567"`.
fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        let digits_left = digits.len() - i;
        if i > 0 && digits_left.is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_and_subtracts() {
        let a = Money::from_kurus(1050);
        let b = Money::from_kurus(250);
        assert_eq!(a + b, Money::from_kurus(1300));
        assert_eq!(a - b, Money::from_kurus(800));
    }

    #[test]
    fn negation_flips_sign() {
        assert_eq!(-Money::from_kurus(500), Money::from_kurus(-500));
        assert_eq!(-Money::ZERO, Money::ZERO);
    }

    #[test]
    fn sums_values_and_references() {
        let items = vec![
            Money::from_kurus(100),
            Money::from_kurus(-30),
            Money::from_kurus(5),
        ];
        let by_ref: Money = items.iter().sum();
        let by_value: Money = items.into_iter().sum();
        assert_eq!(by_ref, Money::from_kurus(75));
        assert_eq!(by_value, by_ref);
    }

    #[test]
    fn sum_of_empty_is_zero() {
        let empty: Vec<Money> = Vec::new();
        assert_eq!(empty.into_iter().sum::<Money>(), Money::ZERO);
    }

    #[test]
    fn formats_zero_and_small_amounts() {
        assert_eq!(Money::ZERO.to_string(), "0,00 ₺");
        assert_eq!(Money::from_kurus(5).to_string(), "0,05 ₺");
        assert_eq!(Money::from_kurus(99).to_string(), "0,99 ₺");
    }

    #[test]
    fn formats_thousands_separator() {
        assert_eq!(Money::from_kurus(99_999).to_string(), "999,99 ₺");
        assert_eq!(Money::from_kurus(123_456).to_string(), "1.234,56 ₺");
        assert_eq!(Money::from_kurus(100_000_000).to_string(), "1.000.000,00 ₺");
    }

    #[test]
    fn formats_negative_amounts() {
        assert_eq!(Money::from_kurus(-4590).to_string(), "-45,90 ₺");
        assert_eq!(Money::from_kurus(-123_456).to_string(), "-1.234,56 ₺");
        assert_eq!(Money::from_kurus(-5).to_string(), "-0,05 ₺");
    }

    #[test]
    fn formats_extreme_values_without_panic() {
        assert!(!Money::from_kurus(i64::MIN).to_string().is_empty());
        assert!(!Money::from_kurus(i64::MAX).to_string().is_empty());
    }

    #[test]
    fn width_is_respected() {
        assert_eq!(format!("{:>10}", Money::from_kurus(100)), "    1,00 ₺");
    }
}
