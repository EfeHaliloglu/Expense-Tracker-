//! Para tutarı değer nesnesi (value object): `Money`.
//!
//! Tutar kuruş cinsinden `i64` olarak tutulur; ondalıklı sayı (`f64`) asla kullanılmaz.
//! Neden: bkz. docs/kararlar/0001-para-icin-tamsayi-kurus.md

use std::fmt;
use std::iter::Sum;
use std::ops::{Add, Neg, Sub};
use std::str::FromStr;

use serde::{Deserialize, Deserializer};

use crate::error::MoneyParseError;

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
/// use cuzdan_core::money::Money;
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

    // [DIKKAT] Kuruşta bölme bilgi kaybeder: 100,00 ₺ / 3 = 33,33 ₺ (0,01 ₺ kaybolur). Tam
    // bölünmediğinde toplam parçaların toplamına eşit olmaz; bu yüzden yuvarlama yönünü
    // BİLEREK seçiyoruz: yarımlar sıfırdan uzağa yuvarlanır (33,335 → 33,34; -33,335 → -33,34).
    /// Tutarı `parts` parçaya böler, kuruşa yuvarlar. `parts == 0` ise `None`.
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_core::money::Money;
    ///
    /// let total = Money::from_kurus(10_000); // 100,00 ₺
    /// assert_eq!(total.divide_rounded(3), Some(Money::from_kurus(3_333)));
    /// assert_eq!(total.divide_rounded(0), None);
    /// ```
    pub fn divide_rounded(self, parts: u32) -> Option<Money> {
        if parts == 0 {
            return None;
        }
        let divisor = i64::from(parts);
        let half = divisor / 2;
        // `i64::MIN`/`MAX` kenarında taşmayı önlemek için `checked_*`; sonuç yoksa `None`.
        let adjusted = if self.0 >= 0 {
            self.0.checked_add(half)?
        } else {
            self.0.checked_sub(half)?
        };
        Some(Money(adjusted / divisor))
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

// [OGREN] `FromStr` trait'i, `"..."` metninden değer üretmenin standart yoludur ve
// `str::parse::<Money>()` çağrısını mümkün kılar. `type Err` ilişkili tipi (associated
// type) hatanın hangi tip olacağını söyler; `parse()` buna göre `Result<Money, MoneyParseError>`
// döner. Dikkat: `from_str` bir `&str` ÖDÜNÇ alır (borrow); metnin sahibi çağıran kalır.
// [KIYAS] C#'taki `decimal.TryParse` + `CultureInfo("tr-TR")` ikilisinin karşılığı.
// Fark: kültür bilgisi gizli bir global değil, bu fonksiyonun kendisidir; `f64`/`decimal`
// üzerinden geçilmez, doğrudan kuruşa çevrilir (yuvarlama hatası ihtimali yok).
//
// [TASARIM] Kabul edilen biçim (Türkçe): isteğe bağlı işaret (`-`/`+`), tam kısım (binlik
// ayırıcı `.` olabilir), isteğe bağlı `,` ile 1-2 haneli kuruş, isteğe bağlı `TL`/`₺` eki.
// Belirsiz girdileri tahmin etmek yerine reddediyoruz: `"1234.56"` (ABD biçimi) hata verir,
// çünkü sessizce 123.456 lira okumak, yani yüz kat hata yapmak, hatalı satırdan çok daha
// pahalıdır. Kuruştan fazla hane de (`"1,234"`) yuvarlanmaz, reddedilir.
impl FromStr for Money {
    type Err = MoneyParseError;

    fn from_str(input: &str) -> Result<Money, MoneyParseError> {
        let without_currency = strip_currency_suffix(input.trim());
        if without_currency.is_empty() {
            return Err(MoneyParseError::Empty);
        }

        let (is_negative, unsigned) = split_sign(without_currency);
        let invalid = || MoneyParseError::InvalidFormat(input.to_string());

        // `split_once` ilk virgülden ikiye böler. `None`: virgül yok, kuruş kısmı yok.
        let (integer_text, fraction_text) = match unsigned.split_once(',') {
            Some((integer, fraction)) => (integer, Some(fraction)),
            None => (unsigned, None),
        };

        if !is_valid_integer_part(integer_text) {
            return Err(invalid());
        }

        let kurus_part = match fraction_text {
            None => 0,
            Some(fraction) => parse_fraction(fraction, input)?,
        };

        // Binlik noktalar atılıp geriye yalnızca rakam kaldığı için `parse` tek bir
        // sebeple başarısız olabilir: sayı `i64`'e sığmıyor.
        let lira_digits: String = integer_text.chars().filter(|c| *c != '.').collect();
        let lira: i64 = lira_digits
            .parse()
            .map_err(|_| MoneyParseError::Overflow(input.to_string()))?;

        let total_kurus = lira
            .checked_mul(100)
            .and_then(|l| l.checked_add(kurus_part))
            .ok_or_else(|| MoneyParseError::Overflow(input.to_string()))?;

        // [DIKKAT] İşareti lira kısmına değil en sonda toplama uyguluyoruz: `"-0,05"` için
        // lira kısmı 0'dır ve `-0 == 0` olduğundan işaret kaybolurdu.
        Ok(Money(if is_negative {
            -total_kurus
        } else {
            total_kurus
        }))
    }
}

// [OGREN] Ömür (lifetime) elision: dönüş tipi `&str` ve girdi tek bir referans olduğundan
// derleyici "çıktı, girdiyle aynı veriyi gösterir" sonucunu kendisi çıkarır; `'a` yazmak
// gerekmedi. Bu fonksiyon yeni bir `String` ÜRETMEZ, aynı metnin daha kısa bir dilimini
// (slice) döner: kopyalama yok.
/// Sondaki `TL` (büyük/küçük harf fark etmez) ya da `₺` ekini ve önündeki boşlukları atar.
fn strip_currency_suffix(text: &str) -> &str {
    if let Some(rest) = text.strip_suffix('₺') {
        return rest.trim_end();
    }

    // [DIKKAT] `&text[text.len() - 2..]` UTF-8'de bir karakterin ortasından kesersen
    // panik atar (örneğin son karakter `ş` ise). Önce `is_char_boundary` ile kontrol ederiz.
    let cut = text.len().saturating_sub(2);
    if text.is_char_boundary(cut) && text[cut..].eq_ignore_ascii_case("tl") {
        return text[..cut].trim_end();
    }
    text
}

/// Başındaki `-` ya da `+` işaretini ayırır. `true`: negatif.
fn split_sign(text: &str) -> (bool, &str) {
    if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix('+') {
        (false, rest)
    } else {
        (false, text)
    }
}

/// Tam kısım ya yalnızca rakamdır (`1234`) ya da doğru gruplanmış binliklerdir (`1.234`):
/// ilk grup 1-3, sonrakiler tam 3 haneli. `"1.23"` ya da `"1234.567"` geçersizdir.
fn is_valid_integer_part(text: &str) -> bool {
    let all_digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());

    if !text.contains('.') {
        return all_digits(text);
    }

    let mut groups = text.split('.');
    let first_ok = groups.next().is_some_and(|g| all_digits(g) && g.len() <= 3);
    first_ok && groups.all(|g| all_digits(g) && g.len() == 3)
}

/// `,` sonrası kuruş kısmını kuruşa çevirir: `"9"` → 90, `"90"` → 90.
fn parse_fraction(fraction: &str, input: &str) -> Result<i64, MoneyParseError> {
    if fraction.is_empty() || !fraction.chars().all(|c| c.is_ascii_digit()) {
        return Err(MoneyParseError::InvalidFormat(input.to_string()));
    }

    // Yalnızca ASCII rakamları doğruladık, dolayısıyla `len()` karakter sayısına eşit.
    // 1-2 rakamlık bir metin `i64`'e her zaman sığar; `parse` pratikte başarısız olamaz.
    let invalid = || MoneyParseError::InvalidFormat(input.to_string());
    match fraction.len() {
        1 => Ok(fraction.parse::<i64>().map_err(|_| invalid())? * 10),
        2 => fraction.parse::<i64>().map_err(|_| invalid()),
        _ => Err(MoneyParseError::TooManyDecimals(input.to_string())),
    }
}

// [OGREN] `Deserialize<'de>` trait'indeki `'de` bir ÖMÜR parametresidir: "okunan veri `'de`
// kadar yaşayan bir girdiden ödünç alınabilir". Biz bir `String` okuyup sahipli bir `Money`
// ürettiğimiz için girdiden hiçbir şey ödünç almıyoruz; `'de`'yi yalnızca imza gereği taşıyoruz.
// [TASARIM] Para TOML'da düz sayı değil METİN yazılır (`"3.000,00"`): hem Türkçe biçimimizi
// hem `FromStr`'daki sıkı doğrulamayı yeniden kullanır, hem de TOML'un ondalıklı sayısı
// (`f64`) tuzağına hiç girmeyiz (ADR 0001).
impl<'de> Deserialize<'de> for Money {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Money, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// Sayıyı Türkçe biçimde binlik noktalarla yazar: `1234567` → `"1.234.567"`.
///
/// `Money`'nin `Display` uygulaması bunu kullanır. Arayüzler tutarı parça parça (lira ve kuruş
/// ayrı stilde) yazmak istediğinde aynı kuralı tekrar yazmasın diye herkese açık (M13).
///
/// # Örnek
/// ```
/// use cuzdan_core::money::group_thousands;
///
/// assert_eq!(group_thousands(1_234_567), "1.234.567");
/// assert_eq!(group_thousands(999), "999");
/// ```
pub fn group_thousands(n: u64) -> String {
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

    fn parse(text: &str) -> Result<Money, MoneyParseError> {
        text.parse::<Money>()
    }

    #[test]
    fn parses_with_thousands_separator() {
        assert_eq!(parse("1.234,56"), Ok(Money::from_kurus(123_456)));
        assert_eq!(parse("1.234.567,89"), Ok(Money::from_kurus(123_456_789)));
    }

    #[test]
    fn parses_without_thousands_separator() {
        assert_eq!(parse("1234,56"), Ok(Money::from_kurus(123_456)));
        assert_eq!(parse("45,90"), Ok(Money::from_kurus(4590)));
        assert_eq!(parse("120"), Ok(Money::from_kurus(12_000)));
    }

    #[test]
    fn parses_negative_and_explicit_plus() {
        assert_eq!(parse("-45,90"), Ok(Money::from_kurus(-4590)));
        assert_eq!(parse("-1.234,56"), Ok(Money::from_kurus(-123_456)));
        assert_eq!(parse("+10,00"), Ok(Money::from_kurus(1000)));
    }

    #[test]
    fn keeps_sign_when_lira_part_is_zero() {
        assert_eq!(parse("-0,05"), Ok(Money::from_kurus(-5)));
    }

    #[test]
    fn parses_single_digit_fraction_as_tens_of_kurus() {
        assert_eq!(parse("45,9"), Ok(Money::from_kurus(4590)));
        assert_eq!(parse("0,5"), Ok(Money::from_kurus(50)));
    }

    #[test]
    fn parses_currency_suffix_and_whitespace() {
        assert_eq!(parse("1.234,56 TL"), Ok(Money::from_kurus(123_456)));
        assert_eq!(parse("1.234,56TL"), Ok(Money::from_kurus(123_456)));
        assert_eq!(parse("  -45,90  tl "), Ok(Money::from_kurus(-4590)));
        assert_eq!(parse("45,90 ₺"), Ok(Money::from_kurus(4590)));
    }

    #[test]
    fn parses_zero() {
        assert_eq!(parse("0"), Ok(Money::ZERO));
        assert_eq!(parse("0,00"), Ok(Money::ZERO));
        assert_eq!(parse("-0,00"), Ok(Money::ZERO));
    }

    #[test]
    fn rejects_empty_input() {
        assert_eq!(parse(""), Err(MoneyParseError::Empty));
        assert_eq!(parse("   "), Err(MoneyParseError::Empty));
        assert_eq!(parse("TL"), Err(MoneyParseError::Empty));
    }

    #[test]
    fn rejects_garbage() {
        for input in [
            "abc",
            "yüz lira",
            "12,3x",
            "--5",
            "1,2,3",
            "45,",
            ",50",
            "-",
        ] {
            assert!(
                matches!(parse(input), Err(MoneyParseError::InvalidFormat(_))),
                "{input:?} reddedilmeliydi"
            );
        }
    }

    #[test]
    fn rejects_ambiguous_us_style_and_bad_grouping() {
        // ABD biçimi sessizce yanlış okunmamalı.
        for input in ["1234.56", "1.23", "1.2345", "12.34.567", ".500"] {
            assert!(
                matches!(parse(input), Err(MoneyParseError::InvalidFormat(_))),
                "{input:?} reddedilmeliydi"
            );
        }
    }

    #[test]
    fn rejects_more_than_two_decimals() {
        assert_eq!(
            parse("1,234"),
            Err(MoneyParseError::TooManyDecimals("1,234".to_string()))
        );
    }

    #[test]
    fn rejects_overflow() {
        assert!(matches!(
            parse("999.999.999.999.999.999,99"),
            Err(MoneyParseError::Overflow(_))
        ));
    }

    #[test]
    fn does_not_panic_on_multibyte_tail() {
        // "1ş2": sondan 2. bayt `ş` karakterinin ortasına denk gelir; panik yerine hata dönmeli.
        assert!(parse("1ş2").is_err());
    }

    #[test]
    fn divide_rounded_rounds_half_away_from_zero() {
        assert_eq!(
            Money::from_kurus(10_000).divide_rounded(3),
            Some(Money::from_kurus(3_333))
        );
        assert_eq!(
            Money::from_kurus(10_001).divide_rounded(3),
            Some(Money::from_kurus(3_334))
        );
        assert_eq!(
            Money::from_kurus(-10_001).divide_rounded(3),
            Some(Money::from_kurus(-3_334))
        );
        assert_eq!(
            Money::from_kurus(5).divide_rounded(2),
            Some(Money::from_kurus(3))
        );
        assert_eq!(
            Money::from_kurus(-5).divide_rounded(2),
            Some(Money::from_kurus(-3))
        );
        assert_eq!(
            Money::from_kurus(100).divide_rounded(1),
            Some(Money::from_kurus(100))
        );
        assert_eq!(Money::ZERO.divide_rounded(7), Some(Money::ZERO));
    }

    #[test]
    fn divide_by_zero_and_overflow_give_none() {
        assert_eq!(Money::from_kurus(100).divide_rounded(0), None);
        assert_eq!(Money::from_kurus(i64::MAX).divide_rounded(2), None);
    }

    #[test]
    fn deserializes_from_turkish_text() {
        #[derive(Deserialize)]
        struct Holder {
            amount: Money,
        }
        let holder: Holder = toml::from_str("amount = \"3.000,50 TL\"").unwrap();
        assert_eq!(holder.amount, Money::from_kurus(300_050));
        // Düz sayı reddedilir: para metin olarak yazılır.
        assert!(toml::from_str::<Holder>("amount = 3000").is_err());
        assert!(toml::from_str::<Holder>("amount = \"abc\"").is_err());
    }

    #[test]
    fn display_then_parse_round_trips() {
        for kurus in [0, 5, -5, 4590, -123_456, 100_000_000] {
            let money = Money::from_kurus(kurus);
            assert_eq!(parse(&money.to_string()), Ok(money));
        }
    }
}
