//! Yüzde: tamsayı hesapla, onda bir (0,1) hassasiyetle.
//!
//! Neden `f64` değil, neden tamsayı bölme değil: docs/kararlar/0010-yuzde-tamsayi-hesabi.md

use std::fmt;

use crate::money::Money;

// [DIKKAT] YÜZDE HESABINDA TAMSAYI BÖLME TUZAĞI: `(yeni - eski) * 100 / eski` tamsayıyla
// hesaplanırsa küsurat atılır. Eski 1000, yeni 1001 ise artış %0,1'dir ama
// `(1 * 100) / 1000 == 0` çıkar: artış "yok" görünür. Eski 300, yeni 400 ise `100 * 100 / 300`
// = 33 çıkar (gerçek 33,3). Çözümümüz: yüzdeyi ONDA BİR yüzde olarak (bin üzerinden) saklamak,
// önce çarpıp sonra bölmek ve en yakın değere yuvarlamak. Ara çarpım `i64`'e sığmayabileceği
// için `i128` kullanıyoruz.
// [KIYAS] C#'ta `decimal` ile çözerdin; Rust standart kütüphanesinde `decimal` yok. Tamsayı
// kuruş yaklaşımımızla (ADR 0001) tutarlı olarak yüzdeyi de tamsayı tutuyoruz.
/// Onda bir yüzde hassasiyetinde bir oran. İçeride "bin üzerinden" tutulur: `Percent(123)` = %12,3.
///
/// # Örnek
/// ```
/// use cuzdan_core::money::Money;
/// use cuzdan_core::percent::Percent;
///
/// let before = Money::from_kurus(30_000);
/// let after = Money::from_kurus(40_000);
/// let change = Percent::change(before, after).unwrap();
///
/// assert_eq!(change.to_string(), "33,3%");
/// assert_eq!(format!("{change:+}"), "+33,3%");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Percent(i64);

impl Percent {
    /// Bin üzerinden değerden oluşturur: `from_tenths(123)` = %12,3.
    pub fn from_tenths(tenths: i64) -> Percent {
        Percent(tenths)
    }

    /// Onda bir yüzde cinsinden değer: %12,3 → 123.
    pub fn tenths(self) -> i64 {
        self.0
    }

    /// `part`, `whole`'ün yüzde kaçıdır? `whole` sıfırsa tanımsız: `None`.
    pub fn ratio(part: Money, whole: Money) -> Option<Percent> {
        scaled_ratio(i128::from(part.kurus()), i128::from(whole.kurus()))
    }

    /// `from` değerinden `to` değerine değişim yüzdesi. `from` sıfırsa tanımsız: `None`.
    /// Her ikisi de pozitif (gider toplamı gibi) olduğunda anlamlıdır.
    pub fn change(from: Money, to: Money) -> Option<Percent> {
        let difference = i128::from(to.kurus()) - i128::from(from.kurus());
        scaled_ratio(difference, i128::from(from.kurus()))
    }
}

/// `numerator / denominator` oranını bin üzerinden, yarımlar sıfırdan uzağa yuvarlayarak hesaplar.
fn scaled_ratio(numerator: i128, denominator: i128) -> Option<Percent> {
    if denominator == 0 {
        return None;
    }

    // Önce ÇARP (1000 = yüzde × onda bir), sonra böl: sırayı tersine çevirmek küsuratı atar.
    let scaled = numerator.checked_mul(1000)?;
    // Paydanın işaretini paya taşıyıp paydayı pozitif yapınca yuvarlama tek kurala iner.
    let (scaled, denominator) = if denominator < 0 {
        (-scaled, -denominator)
    } else {
        (scaled, denominator)
    };

    let half = denominator / 2;
    let rounded = if scaled >= 0 {
        (scaled + half) / denominator
    } else {
        (scaled - half) / denominator
    };

    i64::try_from(rounded).ok().map(Percent)
}

// [OGREN] `Formatter` bayrakları (`{:+}` gibi) `Display` içinde okunabilir: `f.sign_plus()`
// `+` bayrağı verildi mi diye sorar. Böylece aynı tip hem "%33,3" (oran) hem "+%33,3" (değişim)
// olarak yazılabilir; çağıran biçimi seçer.
impl fmt::Display for Percent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 {
            "-"
        } else if f.sign_plus() {
            "+"
        } else {
            ""
        };
        let magnitude = self.0.unsigned_abs();
        let text = format!("{sign}{},{}%", magnitude / 10, magnitude % 10);
        f.pad(&text)
    }
}

/// Önceki döneme göre değişimi yazıya çevirir: `+12,3%`, `-5,0%`; önceki dönem yoksa `yeni`.
///
/// Rapordaki `expense_change` gibi `Option<Percent>` alanları için. CLI ve TUI bu fonksiyonu
/// ortak kullanır (M13'e kadar ikisinde ayrı kopyası vardı).
///
/// # Örnek
/// ```
/// use cuzdan_core::percent::{change_text, Percent};
///
/// assert_eq!(change_text(Some(Percent::from_tenths(123))), "+12,3%");
/// assert_eq!(change_text(None), "yeni");
/// ```
pub fn change_text(change: Option<Percent>) -> String {
    // [OGREN] `map_or_else(varsayılan, dönüşüm)`: `None` ise ilk closure, `Some(x)` ise ikincisi
    // çalışır. `match` ile aynı işi görür; tek satırlık dönüşümlerde daha kısadır.
    change.map_or_else(|| "yeni".to_string(), |percent| format!("{percent:+}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kurus(value: i64) -> Money {
        Money::from_kurus(value)
    }

    #[test]
    fn small_increase_is_not_lost_to_integer_division() {
        // Naif `(1 * 100) / 1000` sıfır verirdi.
        let change = Percent::change(kurus(1000), kurus(1001)).unwrap();
        assert_eq!(change.tenths(), 1);
        assert_eq!(change.to_string(), "0,1%");
    }

    #[test]
    fn keeps_one_decimal_instead_of_truncating() {
        // Naif tamsayı bölme: 100 * 100 / 300 == 33.
        assert_eq!(
            Percent::change(kurus(300), kurus(400)).unwrap().tenths(),
            333
        );
    }

    #[test]
    fn rounds_half_away_from_zero() {
        // %0,05 → 0,1'e, -%0,05 → -0,1'e yuvarlanır.
        assert_eq!(Percent::ratio(kurus(1), kurus(2000)).unwrap().tenths(), 1);
        assert_eq!(Percent::ratio(kurus(-1), kurus(2000)).unwrap().tenths(), -1);
        // %0,04 → 0,0
        assert_eq!(Percent::ratio(kurus(2), kurus(5000)).unwrap().tenths(), 0);
    }

    #[test]
    fn decrease_is_negative() {
        let change = Percent::change(kurus(20_000), kurus(15_000)).unwrap();
        assert_eq!(change.tenths(), -250);
        assert_eq!(change.to_string(), "-25,0%");
        assert_eq!(format!("{change:+}"), "-25,0%");
    }

    #[test]
    fn no_change_is_zero_and_plus_flag_shows_sign() {
        let change = Percent::change(kurus(500), kurus(500)).unwrap();
        assert_eq!(change.to_string(), "0,0%");
        assert_eq!(format!("{change:+}"), "+0,0%");
    }

    #[test]
    fn ratio_over_hundred_percent_is_allowed() {
        assert_eq!(
            Percent::ratio(kurus(1500), kurus(1000))
                .unwrap()
                .to_string(),
            "150,0%"
        );
    }

    #[test]
    fn division_by_zero_gives_none() {
        assert_eq!(Percent::change(Money::ZERO, kurus(100)), None);
        assert_eq!(Percent::ratio(kurus(100), Money::ZERO), None);
    }

    #[test]
    fn huge_amounts_do_not_overflow() {
        let change = Percent::change(kurus(i64::MAX / 2), kurus(i64::MAX)).unwrap();
        assert_eq!(change.tenths(), 1000); // +%100,0
    }

    #[test]
    fn change_text_formats_sign_and_missing_previous() {
        assert_eq!(change_text(Some(Percent::from_tenths(123))), "+12,3%");
        assert_eq!(change_text(Some(Percent::from_tenths(-50))), "-5,0%");
        assert_eq!(change_text(None), "yeni");
    }

    #[test]
    fn width_is_respected() {
        assert_eq!(format!("{:>8}", Percent::from_tenths(123)), "   12,3%");
    }
}
