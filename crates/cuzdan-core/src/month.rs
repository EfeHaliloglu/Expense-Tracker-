//! Takvim ayı: `2026-11` gibi bir (yıl, ay) çifti.
//!
//! Sorgularda ("bu ayın işlemleri"), raporlarda ve komut satırında (`--ay 2026-11`) kullanılır.

use std::fmt;
use std::str::FromStr;

use chrono::{Datelike, Months, NaiveDate};

use crate::error::YearMonthError;

// [TASARIM] Ayın ilk gününü (`NaiveDate`) saklıyoruz; yıl ve ay ondan türetilir. Böylece
// "13. ay" ya da takvimde olmayan bir yıl temsil edilemez: `YearMonth` varsa geçerlidir
// ("geçersiz durumu temsil edilemez kıl", M01). `Ord` türetmesi alan sırasına göre
// karşılaştırır, tek alan olduğu için kronolojik sıra tam doğru çıkar.
/// Geçerli bir takvim ayı. Metin biçimi: `YYYY-AA`.
///
/// # Örnek
/// ```
/// use cuzdan_core::month::YearMonth;
///
/// let ay: YearMonth = "2026-11".parse().unwrap();
/// assert_eq!(ay.to_string(), "2026-11");
/// assert_eq!(ay.next().unwrap().to_string(), "2026-12");
/// assert!("2026-13".parse::<YearMonth>().is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct YearMonth {
    first_day: NaiveDate,
}

impl YearMonth {
    /// Yıl ve aydan (1-12) bir ay oluşturur; geçersizse `None`.
    pub fn new(year: i32, month: u32) -> Option<YearMonth> {
        NaiveDate::from_ymd_opt(year, month, 1).map(|first_day| YearMonth { first_day })
    }

    /// Verilen tarihin ait olduğu ay.
    pub fn of(date: NaiveDate) -> YearMonth {
        // Ayın 1'ine gitmek her tarih için mümkündür; `with_day(1)` yalnızca gün
        // geçersizse `None` verir, 1 her ay geçerlidir. `unwrap_or` yalnızca tipi
        // tatmin eder: pratikte `date` kendisidir.
        YearMonth {
            first_day: date.with_day(1).unwrap_or(date),
        }
    }

    pub fn year(self) -> i32 {
        self.first_day.year()
    }

    pub fn month(self) -> u32 {
        self.first_day.month()
    }

    /// Ayın ilk günü.
    pub fn first_day(self) -> NaiveDate {
        self.first_day
    }

    // [DIKKAT] `None`, chrono'nun desteklediği son yıla gelindiğinde döner; gerçek veride
    // olmaz ama `unwrap` yerine tipin gerçeği dürüstçe söylemesini seçtik.
    /// Sonraki ay.
    pub fn next(self) -> Option<YearMonth> {
        self.first_day
            .checked_add_months(Months::new(1))
            .map(|first_day| YearMonth { first_day })
    }

    /// Önceki ay.
    pub fn previous(self) -> Option<YearMonth> {
        self.first_day
            .checked_sub_months(Months::new(1))
            .map(|first_day| YearMonth { first_day })
    }

    // [OGREN] Ayın son günü = "sonraki ayın ilk günü - 1 gün". Şubat'ın 28 mi 29 mu çektiğini,
    // artık yıl kurallarını biz hesaplamıyoruz; takvim bilgisi chrono'da. Kendi artık yıl
    // formülümüzü yazmak (`yıl % 4 == 0 && ...`) hata kaynağıdır; kütüphaneye güveniriz.
    /// Ayın son günü.
    pub fn last_day(self) -> NaiveDate {
        match self.next() {
            // Sonraki ayın ilk gününden bir gün geri: `pred_opt` yalnızca en küçük tarihte `None`.
            Some(next) => next.first_day.pred_opt().unwrap_or(self.first_day),
            // chrono'nun son desteklenen ayı: ayın son günü için yedek yol.
            None => NaiveDate::MAX,
        }
    }

    /// Aydaki gün sayısı (28, 29, 30 ya da 31).
    pub fn days_in_month(self) -> u32 {
        self.last_day().day()
    }

    /// Tarih bu ayın içinde mi?
    pub fn contains(self, date: NaiveDate) -> bool {
        date.year() == self.year() && date.month() == self.month()
    }
}

impl fmt::Display for YearMonth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year(), self.month())
    }
}

impl FromStr for YearMonth {
    type Err = YearMonthError;

    fn from_str(text: &str) -> Result<YearMonth, YearMonthError> {
        let invalid = || YearMonthError(text.to_string());

        let (year_text, month_text) = text.trim().split_once('-').ok_or_else(invalid)?;
        let year: i32 = year_text.parse().map_err(|_| invalid())?;
        let month: u32 = month_text.parse().map_err(|_| invalid())?;

        YearMonth::new(year, month).ok_or_else(invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ym(text: &str) -> YearMonth {
        text.parse().expect("test ayı geçerli")
    }

    #[test]
    fn parses_and_displays_round_trip() {
        assert_eq!(ym("2026-11").to_string(), "2026-11");
        assert_eq!(ym("2026-1").to_string(), "2026-01");
        assert_eq!(ym(" 2026-03 ").year(), 2026);
    }

    #[test]
    fn rejects_invalid_months() {
        for text in [
            "", "2026", "2026-00", "2026-13", "abc-11", "2026-xx", "2026/11",
        ] {
            assert!(
                text.parse::<YearMonth>().is_err(),
                "{text:?} reddedilmeliydi"
            );
        }
    }

    #[test]
    fn next_and_previous_cross_year_boundaries() {
        assert_eq!(ym("2026-12").next(), Some(ym("2027-01")));
        assert_eq!(ym("2026-01").previous(), Some(ym("2025-12")));
        assert_eq!(ym("2026-11").next(), Some(ym("2026-12")));
    }

    #[test]
    fn contains_checks_year_and_month() {
        let nov = ym("2026-11");
        assert!(nov.contains(NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()));
        assert!(nov.contains(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()));
        assert!(!nov.contains(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()));
        assert!(!nov.contains(NaiveDate::from_ymd_opt(2025, 11, 15).unwrap()));
    }

    #[test]
    fn last_day_and_length_handle_february_and_leap_years() {
        assert_eq!(ym("2026-02").days_in_month(), 28);
        assert_eq!(ym("2028-02").days_in_month(), 29);
        // Yüzyıl kuralı: 1900 artık yıl değil, 2000 artık yıl.
        assert_eq!(ym("1900-02").days_in_month(), 28);
        assert_eq!(ym("2000-02").days_in_month(), 29);
        assert_eq!(ym("2026-11").days_in_month(), 30);
        assert_eq!(ym("2026-12").days_in_month(), 31);
        assert_eq!(
            ym("2026-12").last_day(),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        );
    }

    #[test]
    fn of_truncates_to_month() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 17).unwrap();
        assert_eq!(YearMonth::of(date), ym("2026-02"));
    }

    #[test]
    fn orders_chronologically() {
        assert!(ym("2025-12") < ym("2026-01"));
        assert!(ym("2026-02") < ym("2026-11"));
    }

    #[test]
    fn handles_february_in_leap_and_common_years() {
        // Şubat'tan sonraki ay, artık yıl fark etmeksizin Mart'tır.
        assert_eq!(ym("2028-02").next(), Some(ym("2028-03")));
        assert_eq!(ym("2027-02").next(), Some(ym("2027-03")));
    }
}
