//! Ekrana yazılacak metinler: tutar parçaları, değişim etiketi, ay adı.
//!
//! Hepsi saf fonksiyon ve iced'den bağımsız; bu yüzden pencere açmadan test edilir. Hesap yapmaz,
//! yalnızca çekirdeğin (`Money`, `Percent`, `YearMonth`) değerlerini tasarımdaki yazıma çevirir
//! (`docs/tasarim/TOKENLAR.md`, "Tutar yazımı").

use chrono::{Datelike, NaiveDate};
use cuzdan_core::money::{Money, group_thousands};
use cuzdan_core::month::YearMonth;
use cuzdan_core::percent::Percent;

/// Bir tutarın iki parçası: `main` ("−1.124") koyu, `cents` (",80 ₺") soluk yazılır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmountText {
    /// İşaret ve binlik ayırıcılı lira kısmı.
    pub main: String,
    /// Virgül, iki haneli kuruş ve istenirse para birimi.
    pub cents: String,
}

/// Tutarın önüne hangi işaretin yazılacağı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// İşaret yok: "Gider 9.191,62" gibi yönü başlıktan belli olan toplamlar.
    None,
    /// Yalnızca eksiye `−`: tablo satırları.
    NegativeOnly,
    /// Artıya `+`, eksiye `−`: net gibi iki yöne de gidebilen değerler.
    Always,
}

// [DIKKAT] Eksi işareti U+2212 (`−`), klavyedeki kısa çizgi (`-`, U+002D) değil. Tasarım bunu
// istiyor çünkü eş genişlikli yazı tipinde `−` rakam genişliğinde ve artı ile aynı hizada durur.
// `Money`'nin `Display`'i ise kısa çizgi yazar: CLI çıktısı ve API JSON'u kopyala-yapıştır ve
// betiklerde ayrıştırma için ASCII kalmalı. İki farklı yazım bilinçli bir karardır.
const MINUS: char = '\u{2212}';

/// Tutarı tasarımdaki yazıma çevirir: binlik nokta, ondalık virgül, istenirse `₺`.
///
/// # Örnek
/// ```
/// use cuzdan_core::money::Money;
/// use cuzdan_gui::format::{amount, Sign};
///
/// let text = amount(Money::from_kurus(-112_480), Sign::NegativeOnly, false);
/// assert_eq!(text.main, "−1.124");
/// assert_eq!(text.cents, ",80");
/// ```
pub fn amount(money: Money, sign: Sign, with_currency: bool) -> AmountText {
    let kurus = money.kurus();
    // [DIKKAT] `i64::MIN.abs()` taşar; `unsigned_abs()` her değerde güvenlidir (bkz. `Money`'nin
    // `Display` uygulaması, aynı tuzak).
    let magnitude = kurus.unsigned_abs();
    let prefix = match sign {
        Sign::Always if kurus > 0 => "+".to_string(),
        Sign::Always | Sign::NegativeOnly if kurus < 0 => MINUS.to_string(),
        _ => String::new(),
    };
    let currency = if with_currency { " ₺" } else { "" };
    AmountText {
        main: format!("{prefix}{}", group_thousands(magnitude / 100)),
        cents: format!(",{:02}{currency}", magnitude % 100),
    }
}

/// Değişim yüzdesini okla birlikte Türkçe yazımla verir: `↑ %7,6`, `↓ %3,0`, `→ %0,0`.
/// Önceki dönem yoksa (yüzde tanımsız) `None`.
///
/// [TASARIM] Türkçede yüzde işareti sayıdan ÖNCE gelir (%7,6). `Percent`'in `Display`'i "7,6%"
/// yazar; onu değiştirmek CLI çıktısını ve API'yi de değiştirirdi. Arayüz kendi yazımını burada
/// kurar, `Percent`'in yalnızca sayısal değerini (`tenths`) kullanır. Çekirdeğin yazımını da
/// Türkçeleştirmek Fikir Havuzu'nda.
pub fn change_label(change: Option<Percent>) -> Option<String> {
    let change = change?;
    let arrow = match change.tenths() {
        t if t > 0 => '↑',
        t if t < 0 => '↓',
        _ => '→',
    };
    // Ok işareti (↑/↓) yönü zaten söylüyor; yüzde işaretsiz (mutlak değer) yazılır.
    Some(format!(
        "{arrow} {}",
        percent(Percent::from_tenths(change.tenths().abs()))
    ))
}

/// Yüzdeyi Türkçe yazımla verir: `%30,0`, `-%5,0`.
pub fn percent(value: Percent) -> String {
    let tenths = value.tenths();
    let sign = if tenths < 0 { "-" } else { "" };
    let magnitude = tenths.unsigned_abs();
    format!("{sign}%{},{}", magnitude / 10, magnitude % 10)
}

/// Türkçe ay adları; dizin 0 = Ocak.
const MONTH_NAMES: [&str; 12] = [
    "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
    "Kasım", "Aralık",
];

/// `YearMonth`'u başlıkta yazıldığı gibi verir: "Aralık 2026".
pub fn month_title(month: YearMonth) -> String {
    format!("{} {}", month_name(month), month.year())
}

/// Ayın Türkçe adı: "Aralık".
pub fn month_name(month: YearMonth) -> &'static str {
    // `YearMonth` yalnızca geçerli aylarla (1–12) kurulabildiği için dizin her zaman sınırda.
    // Yine de `get` + yedek ad kullanıyoruz: dizinle erişim (`[i]`) sınır dışında panik eder.
    usize::try_from(month.month())
        .ok()
        .and_then(|number| MONTH_NAMES.get(number.wrapping_sub(1)))
        .copied()
        .unwrap_or("?")
}

/// Bir ayın ilk `day` gününü yazar: "1–15 Kasım". Ay daha kısaysa son günde durur
/// (31 Mart'ın karşılığı "1–28 Şubat").
pub fn period(month: YearMonth, day: u32) -> String {
    let last = day.clamp(1, month.days_in_month());
    format!("1–{last} {}", month_name(month))
}

/// Kısa tarih: "12 Ara". Tablo satırlarında yıl ve tam ay adı yer kaplar; ay zaten üstte seçili.
pub fn short_date(date: NaiveDate) -> String {
    // [DIKKAT] `&name[..3]` BAYT dilimidir, karakter değil: "Şubat"ın ilk karakteri `Ş` iki
    // bayttır ve `[..3]` "Şu"nun ortasından keserek panik ederdi (UTF-8 sınırı). Karakter
    // saymak için `chars().take(3)` kullanılır.
    let short: String = month_name(YearMonth::of(date)).chars().take(3).collect();
    format!("{} {short}", date.day())
}

/// Uzun tarih: "12 Aralık 2026" (ayrıntı paneli).
pub fn long_date(date: NaiveDate) -> String {
    format!("{} {}", date.day(), month_title(YearMonth::of(date)))
}

/// Ay seçicinin altındaki küçük satır: ay sürüyorsa "1–15 Aralık · ay sürüyor", bittiyse
/// "31 gün", gelecekteyse (saat yanlış ya da ekstrede ileri tarih) yalnızca gün sayısı.
pub fn month_progress(month: YearMonth, today: NaiveDate) -> String {
    if month.contains(today) {
        // Türkçede tarih içindeki ay adı büyük harfle başlar: "15 Aralık".
        format!("1–{} {} · ay sürüyor", today.day(), month_name(month))
    } else {
        format!("{} gün", month.days_in_month())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month(text: &str) -> YearMonth {
        text.parse().unwrap()
    }

    #[test]
    fn amount_splits_lira_and_cents() {
        let text = amount(Money::from_kurus(919_162), Sign::None, true);
        assert_eq!(text.main, "9.191");
        assert_eq!(text.cents, ",62 ₺");
    }

    #[test]
    fn amount_sign_styles() {
        let expense = Money::from_kurus(-5_000);
        let income = Money::from_kurus(4_500_000);
        assert_eq!(amount(expense, Sign::None, false).main, "50");
        assert_eq!(amount(expense, Sign::NegativeOnly, false).main, "−50");
        assert_eq!(amount(income, Sign::NegativeOnly, false).main, "45.000");
        assert_eq!(amount(income, Sign::Always, false).main, "+45.000");
        assert_eq!(amount(Money::ZERO, Sign::Always, false).main, "0");
    }

    #[test]
    fn amount_survives_the_smallest_i64() {
        let text = amount(Money::from_kurus(i64::MIN), Sign::NegativeOnly, false);
        assert!(text.main.starts_with('−'));
        assert_eq!(text.cents, ",08");
    }

    #[test]
    fn change_label_uses_arrow_and_turkish_percent() {
        assert_eq!(
            change_label(Some(Percent::from_tenths(76))).as_deref(),
            Some("↑ %7,6")
        );
        assert_eq!(
            change_label(Some(Percent::from_tenths(-30))).as_deref(),
            Some("↓ %3,0")
        );
        assert_eq!(
            change_label(Some(Percent::from_tenths(0))).as_deref(),
            Some("→ %0,0")
        );
        assert_eq!(change_label(None), None);
    }

    #[test]
    fn percent_puts_the_sign_first() {
        assert_eq!(percent(Percent::from_tenths(300)), "%30,0");
        assert_eq!(percent(Percent::from_tenths(1123)), "%112,3");
        assert_eq!(percent(Percent::from_tenths(-50)), "-%5,0");
    }

    #[test]
    fn month_title_is_turkish() {
        assert_eq!(month_title(month("2026-12")), "Aralık 2026");
        assert_eq!(month_title(month("2026-02")), "Şubat 2026");
    }

    #[test]
    fn period_stops_at_the_end_of_a_short_month() {
        assert_eq!(period(month("2026-11"), 15), "1–15 Kasım");
        assert_eq!(period(month("2026-02"), 31), "1–28 Şubat");
        assert_eq!(period(month("2026-02"), 0), "1–1 Şubat");
    }

    #[test]
    fn long_date_is_turkish() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 3).unwrap();
        assert_eq!(long_date(date), "3 Şubat 2026");
    }

    #[test]
    fn short_date_counts_characters_not_bytes() {
        let date = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        assert_eq!(short_date(date(12, 12)), "12 Ara");
        assert_eq!(short_date(date(2, 3)), "3 Şub");
        assert_eq!(short_date(date(8, 30)), "30 Ağu");
    }

    #[test]
    fn month_progress_depends_on_today() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        assert_eq!(
            month_progress(month("2026-12"), today),
            "1–15 Aralık · ay sürüyor"
        );
        assert_eq!(month_progress(month("2026-11"), today), "30 gün");
    }
}
