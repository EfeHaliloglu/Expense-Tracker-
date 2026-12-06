//! Para birimleri, döviz tutarları ve kurlar.
//!
//! `Money` her zaman TL'dir (taban para birimi) ve toplanabilen TEK tutar tipidir. Başka bir para
//! biriminde gelen tutar `CurrencyAmount` olarak etiketlenir; TL karşılığı, işlem gününe ait
//! kurla İÇE AKTARIM ANINDA hesaplanıp `Transaction::amount`'a yazılır, orijinal tutar
//! `Transaction::original`'da saklanır. Gerekçe ve alternatifler: docs/kararlar/0015.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use chrono::{Days, NaiveDate};
use serde::{Deserialize, Deserializer};

use crate::error::{CurrencyError, CurrencyParseError};
use crate::money::{Money, group_thousands};
use crate::transaction::Transaction;

/// TCMB'nin bayram tatillerinde kur yayımlamadığı en uzun ardışık gün sayısına yakın bir pay
/// (Kurban Bayramı 9 güne çıkabilir). Bundan eski kur sessizce KULLANILMAZ.
pub const MAX_RATE_AGE_DAYS: u64 = 10;

// [OGREN] Alanı olmayan (fieldless) bir `enum` bir "kapalı küme"dir: değer bu dört addan biridir,
// başka olamaz. `match` ile ele alırken derleyici dört durumun da işlendiğini denetler; beşinci
// bir para birimi eklersen BÜTÜN `match`'ler derlenmeyi bırakır ve seni gerekli her yere götürür.
// [KIYAS] C#'ta `enum Currency { Try, Usd }` herhangi bir int'e dönüştürülebilir (`(Currency)42`
// geçerli bir değerdir); Rust enum'unda geçersiz değer imkânsızdır.
/// Desteklenen para birimleri. Hepsinin ondalık hane sayısı 2'dir (kuruş/cent/penny).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Currency {
    #[default]
    Try,
    Usd,
    Eur,
    Gbp,
}

impl Currency {
    /// Taban dışındaki, kuru olan para birimleri.
    pub const FOREIGN: [Currency; 3] = [Currency::Usd, Currency::Eur, Currency::Gbp];

    /// ISO 4217 kodu.
    pub fn code(self) -> &'static str {
        match self {
            Currency::Try => "TRY",
            Currency::Usd => "USD",
            Currency::Eur => "EUR",
            Currency::Gbp => "GBP",
        }
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.code())
    }
}

impl FromStr for Currency {
    type Err = CurrencyParseError;

    fn from_str(text: &str) -> Result<Currency, CurrencyParseError> {
        match text.trim().to_ascii_uppercase().as_str() {
            "TRY" | "TL" => Ok(Currency::Try),
            "USD" => Ok(Currency::Usd),
            "EUR" => Ok(Currency::Eur),
            "GBP" => Ok(Currency::Gbp),
            _ => Err(CurrencyParseError(text.to_string())),
        }
    }
}

// TOML'da `currency = "USD"` yazılabilsin diye. `Money` için de aynı kalıbı kullanmıştık.
impl<'de> Deserialize<'de> for Currency {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Currency, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// Belirli bir para biriminde, ENÇ KÜÇÜK birimle (kuruş, cent) tutar. Toplamak için
/// `checked_add` gerekir: farklı birimler toplanırsa hata döner.
///
/// # Örnek
/// ```
/// use cuzdan_core::currency::{Currency, CurrencyAmount};
///
/// let a = CurrencyAmount::new(1_200, Currency::Usd);
/// let b = CurrencyAmount::new(300, Currency::Usd);
/// assert_eq!(a.checked_add(b).unwrap().to_string(), "15,00 USD");
///
/// // Farklı para birimleri toplanamaz.
/// assert!(a.checked_add(CurrencyAmount::new(300, Currency::Eur)).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrencyAmount {
    minor: i64,
    currency: Currency,
}

impl CurrencyAmount {
    pub fn new(minor: i64, currency: Currency) -> CurrencyAmount {
        CurrencyAmount { minor, currency }
    }

    /// Enç küçük birim (kuruş, cent).
    pub fn minor(self) -> i64 {
        self.minor
    }

    pub fn currency(self) -> Currency {
        self.currency
    }

    // [TASARIM] `Add` operatörünü (`+`) BİLEREK uygulamadık: operatör hata döndüremez ve `+`
    // yazmak kolay olduğundan farklı birimleri sessizce toplama hatasına davetiye çıkarırdı.
    // `checked_add` hatayı tipin içine koyar: çağıran `Result`'u ele almak zorunda.
    /// Aynı para biriminde iki tutarı toplar; birimler farklıysa ya da taşarsa hata.
    pub fn checked_add(self, other: CurrencyAmount) -> Result<CurrencyAmount, CurrencyError> {
        if self.currency != other.currency {
            return Err(CurrencyError::Mismatch {
                left: self.currency.to_string(),
                right: other.currency.to_string(),
            });
        }
        let minor = self
            .minor
            .checked_add(other.minor)
            .ok_or(CurrencyError::Overflow)?;
        Ok(CurrencyAmount::new(minor, self.currency))
    }
}

impl fmt::Display for CurrencyAmount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let minor = self.minor.unsigned_abs();
        let sign = if self.minor < 0 { "-" } else { "" };
        let text = format!(
            "{sign}{},{:02} {}",
            group_thousands(minor / 100),
            minor % 100,
            self.currency
        );
        f.pad(&text)
    }
}

/// 1 birim yabancı paranın TL karşılığı, MİLYONDA BİR TL (mikro) hassasiyetle tam sayı olarak.
/// `34,1856 TL` → `34_185_600`. `f64` yok (ADR 0001): TCMB 4 hane verir, 6 hane payımız var.
///
/// # Örnek
/// ```
/// use cuzdan_core::currency::{Currency, CurrencyAmount, Rate};
///
/// let rate: Rate = "34.1856".parse().unwrap();
/// let try_amount = rate.convert(CurrencyAmount::new(1_000, Currency::Usd)).unwrap();
/// assert_eq!(try_amount.kurus(), 34_186); // 10,00 USD ≈ 341,86 TL (yarım kuruş yukarı)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rate(i64);

const MICRO: i128 = 1_000_000;

impl Rate {
    /// Mikro TL cinsinden kur; sıfır ve negatif reddedilir.
    pub fn from_micro(micro: i64) -> Option<Rate> {
        (micro > 0).then_some(Rate(micro))
    }

    pub fn micro(self) -> i64 {
        self.0
    }

    // [DIKKAT] `f64` ile çarpıp yuvarlamak kuruş hatası yapabilir (0.1 + 0.2 sorunu). Burada
    // `i128` ile tam sayı çarpımı yapıyoruz: `i64 × i64` en fazla ~2^126 tutar, taşma imkânsız.
    // Yarım değerler sıfırdan UZAĞA yuvarlanır (Money::divide_rounded ile aynı kural).
    /// Yabancı tutarı TL'ye çevirir (yalnızca çarpma; taban birim kontrolü `RateTable`'dadır).
    pub fn convert(self, amount: CurrencyAmount) -> Result<Money, CurrencyError> {
        let product = i128::from(amount.minor) * i128::from(self.0);
        let magnitude = (product.unsigned_abs() + (MICRO as u128) / 2) / (MICRO as u128);
        let magnitude = i64::try_from(magnitude).map_err(|_| CurrencyError::Overflow)?;
        let signed = if product < 0 { -magnitude } else { magnitude };
        Ok(Money::from_kurus(signed))
    }
}

/// Kur metni (TCMB biçimi): nokta ondalık ayırıcı, en çok 6 hane, pozitif. `"34.1856"`.
impl FromStr for Rate {
    type Err = CurrencyError;

    fn from_str(text: &str) -> Result<Rate, CurrencyError> {
        let invalid = || CurrencyError::InvalidRate(text.to_string());
        let trimmed = text.trim();
        let (whole, fraction) = trimmed.split_once('.').unwrap_or((trimmed, ""));

        let all_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if whole.is_empty() || !all_digits(whole) || !all_digits(fraction) || fraction.len() > 6 {
            return Err(invalid());
        }

        // Kesir kısmını 6 haneye tamamla: "34.18" -> 180000 mikro.
        let padded = format!("{fraction:0<6}");
        let whole: i64 = whole.parse().map_err(|_| invalid())?;
        let fraction: i64 = padded.parse().map_err(|_| invalid())?;
        let micro = whole
            .checked_mul(1_000_000)
            .and_then(|value| value.checked_add(fraction))
            .ok_or_else(invalid)?;

        Rate::from_micro(micro).ok_or_else(invalid)
    }
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let whole = self.0 / 1_000_000;
        let fraction = format!("{:06}", self.0 % 1_000_000);
        // Sondaki sıfırları at ama en az 2 hane bırak: 34,1856 ve 34,50.
        let trimmed = fraction.trim_end_matches('0');
        let fraction = if trimmed.len() < 2 {
            &fraction[..2]
        } else {
            trimmed
        };
        f.pad(&format!(
            "{},{fraction}",
            group_thousands(whole.unsigned_abs())
        ))
    }
}

/// Bir günün kuru: `date` günü, `currency`'nin TL karşılığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyRate {
    pub date: NaiveDate,
    pub currency: Currency,
    pub rate: Rate,
}

impl DailyRate {
    /// TL için kur tanımlanamaz (`BaseCurrencyRate`).
    pub fn new(
        date: NaiveDate,
        currency: Currency,
        rate: Rate,
    ) -> Result<DailyRate, CurrencyError> {
        if currency == Currency::Try {
            return Err(CurrencyError::BaseCurrencyRate);
        }
        Ok(DailyRate {
            date,
            currency,
            rate,
        })
    }
}

/// Geçmişe dönük kurlar. `BTreeMap` anahtarı `(para birimi, tarih)` olduğundan "bu tarihte ya da
/// öncesindeki en yakın kur" sorgusu aralık aramasıyla (range) hızlı ve basit çözülür.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RateTable {
    rates: BTreeMap<(Currency, NaiveDate), Rate>,
}

impl RateTable {
    pub fn new() -> RateTable {
        RateTable::default()
    }

    /// Aynı (para birimi, gün) için varsa ÜZERİNE yazar (kurum düzeltme yayımlayabilir).
    pub fn insert(&mut self, daily: DailyRate) {
        self.rates.insert((daily.currency, daily.date), daily.rate);
    }

    pub fn len(&self) -> usize {
        self.rates.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rates.is_empty()
    }

    /// Tablodaki bütün kurlar, (para birimi, tarih) sırasıyla.
    pub fn iter(&self) -> impl Iterator<Item = DailyRate> + '_ {
        self.rates
            .iter()
            .map(|(&(currency, date), &rate)| DailyRate {
                date,
                currency,
                rate,
            })
    }

    /// `date` günü ya da ÖNCESİNDEKİ en yakın kur (hafta sonu ve tatiller için).
    pub fn rate_on_or_before(&self, currency: Currency, date: NaiveDate) -> Option<DailyRate> {
        self.rates
            .range((currency, NaiveDate::MIN)..=(currency, date))
            .next_back()
            .map(|(&(currency, date), &rate)| DailyRate {
                date,
                currency,
                rate,
            })
    }

    /// Tutarı işlem gününün kuruyla TL'ye çevirir. TL ise olduğu gibi döner; kur yoksa ya da
    /// `MAX_RATE_AGE_DAYS`'ten eskiyse hata (eski kuru sessizce kullanmak yanlış rapor demektir).
    pub fn convert(&self, amount: CurrencyAmount, date: NaiveDate) -> Result<Money, CurrencyError> {
        if amount.currency == Currency::Try {
            return Ok(Money::from_kurus(amount.minor));
        }
        let no_rate = || CurrencyError::NoRate {
            currency: amount.currency.to_string(),
            date: date.to_string(),
        };

        let daily = self
            .rate_on_or_before(amount.currency, date)
            .ok_or_else(no_rate)?;
        let oldest_allowed = date
            .checked_sub_days(Days::new(MAX_RATE_AGE_DAYS))
            .unwrap_or(NaiveDate::MIN);
        if daily.date < oldest_allowed {
            return Err(no_rate());
        }
        daily.rate.convert(amount)
    }
}

/// Yabancı para biriminde okunmuş bir ekstrenin işlemlerini TL'ye çevirir ve orijinal tutarı
/// saklar. `currency == Try` ise işlemler değişmeden döner. Tek bir kur bile eksikse HİÇBİR işlem
/// dönmez (yarım içe aktarma olmaz).
///
/// # Örnek
/// ```
/// use chrono::NaiveDate;
/// use cuzdan_core::currency::{convert_statement, Currency, DailyRate, Rate, RateTable};
/// use cuzdan_core::money::Money;
/// use cuzdan_core::transaction::Transaction;
///
/// let day = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
/// let mut rates = RateTable::new();
/// rates.insert(DailyRate::new(day, Currency::Usd, "30".parse().unwrap()).unwrap());
///
/// // Ekstredeki "tutar" 12,00 USD'dir (1200 cent).
/// let raw = vec![Transaction::new(1, day, "AMAZON".into(), Money::from_kurus(-1_200), None)];
/// let converted = convert_statement(raw, Currency::Usd, &rates).unwrap();
///
/// assert_eq!(converted[0].amount.kurus(), -36_000); // -360,00 TL
/// assert_eq!(converted[0].original.unwrap().to_string(), "-12,00 USD");
/// ```
pub fn convert_statement(
    transactions: Vec<Transaction>,
    currency: Currency,
    rates: &RateTable,
) -> Result<Vec<Transaction>, CurrencyError> {
    if currency == Currency::Try {
        return Ok(transactions);
    }
    transactions
        .into_iter()
        .map(|transaction| {
            let original = CurrencyAmount::new(transaction.amount.kurus(), currency);
            let amount = rates.convert(original, transaction.date)?;
            Ok(Transaction {
                amount,
                original: Some(original),
                ..transaction
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
    }

    fn rate(text: &str) -> Rate {
        text.parse().unwrap()
    }

    fn table(entries: &[(u32, Currency, &str)]) -> RateTable {
        let mut table = RateTable::new();
        for &(d, currency, text) in entries {
            table.insert(DailyRate::new(day(d), currency, rate(text)).unwrap());
        }
        table
    }

    #[test]
    fn currency_parses_codes_case_insensitively() {
        assert_eq!("usd".parse::<Currency>(), Ok(Currency::Usd));
        assert_eq!(" TL ".parse::<Currency>(), Ok(Currency::Try));
        assert!("JPY".parse::<Currency>().is_err());
        assert!("".parse::<Currency>().is_err());
        assert_eq!(Currency::default(), Currency::Try);
    }

    #[test]
    fn rate_parses_tcmb_decimals_exactly() {
        assert_eq!(rate("34.1856").micro(), 34_185_600);
        assert_eq!(rate("34").micro(), 34_000_000);
        assert_eq!(rate("0.000001").micro(), 1);
        assert_eq!(rate("  1.5 ").micro(), 1_500_000);
    }

    #[test]
    fn rate_rejects_malformed_input() {
        for bad in [
            "",
            ".5",
            "34,18",
            "-1.0",
            "0",
            "0.0",
            "1.2345678",
            "abc",
            "1.2.3",
            "9999999999999999999",
        ] {
            assert!(bad.parse::<Rate>().is_err(), "{bad:?} reddedilmeliydi");
        }
    }

    #[test]
    fn rate_displays_turkish_style() {
        assert_eq!(rate("34.1856").to_string(), "34,1856");
        assert_eq!(rate("34.5").to_string(), "34,50");
        assert_eq!(rate("1234.000001").to_string(), "1.234,000001");
    }

    #[test]
    fn conversion_rounds_half_away_from_zero_and_keeps_sign() {
        // 0,01 USD × 50 TL = 0,50 TL; 0,01 × 0,5 = 0,005 TL -> 1 kuruş (yarım yukarı).
        assert_eq!(
            rate("50")
                .convert(CurrencyAmount::new(1, Currency::Usd))
                .unwrap()
                .kurus(),
            50
        );
        assert_eq!(
            rate("0.5")
                .convert(CurrencyAmount::new(1, Currency::Usd))
                .unwrap()
                .kurus(),
            1
        );
        assert_eq!(
            rate("0.5")
                .convert(CurrencyAmount::new(-1, Currency::Usd))
                .unwrap()
                .kurus(),
            -1
        );
        assert_eq!(
            rate("0.4")
                .convert(CurrencyAmount::new(1, Currency::Usd))
                .unwrap()
                .kurus(),
            0
        );
    }

    #[test]
    fn conversion_detects_overflow() {
        let huge = Rate::from_micro(i64::MAX).unwrap();
        let result = huge.convert(CurrencyAmount::new(i64::MAX, Currency::Usd));
        assert_eq!(result, Err(CurrencyError::Overflow));
    }

    #[test]
    fn amounts_of_different_currencies_cannot_be_added() {
        let usd = CurrencyAmount::new(100, Currency::Usd);
        let eur = CurrencyAmount::new(100, Currency::Eur);

        assert!(matches!(
            usd.checked_add(eur),
            Err(CurrencyError::Mismatch { .. })
        ));
        assert_eq!(usd.checked_add(usd).unwrap().minor(), 200);
        let max = CurrencyAmount::new(i64::MAX, Currency::Usd);
        assert_eq!(max.checked_add(usd), Err(CurrencyError::Overflow));
    }

    #[test]
    fn amount_display_groups_thousands_and_shows_sign() {
        assert_eq!(
            CurrencyAmount::new(-123_456_789, Currency::Eur).to_string(),
            "-1.234.567,89 EUR"
        );
        assert_eq!(
            CurrencyAmount::new(5, Currency::Usd).to_string(),
            "0,05 USD"
        );
    }

    #[test]
    fn daily_rate_for_the_base_currency_is_refused() {
        assert_eq!(
            DailyRate::new(day(3), Currency::Try, rate("1")),
            Err(CurrencyError::BaseCurrencyRate)
        );
    }

    #[test]
    fn table_uses_the_closest_earlier_rate() {
        let table = table(&[
            (2, Currency::Usd, "30"),
            (4, Currency::Usd, "31"),
            (4, Currency::Eur, "40"),
        ]);

        let on = |currency, d| {
            table
                .rate_on_or_before(currency, day(d))
                .map(|r| r.rate.micro())
        };
        assert_eq!(on(Currency::Usd, 4), Some(31_000_000));
        // 5'inde kur yok: 4'ündeki kullanılır (hafta sonu).
        assert_eq!(on(Currency::Usd, 5), Some(31_000_000));
        assert_eq!(on(Currency::Usd, 3), Some(30_000_000));
        // İlk kurdan ÖNCE kur yok; başka para biriminin kuru karışmaz.
        assert_eq!(on(Currency::Usd, 1), None);
        assert_eq!(on(Currency::Gbp, 4), None);
    }

    #[test]
    fn inserting_the_same_day_overwrites() {
        let mut table = table(&[(2, Currency::Usd, "30")]);
        table.insert(DailyRate::new(day(2), Currency::Usd, rate("31")).unwrap());
        assert_eq!(table.len(), 1);
        assert_eq!(table.iter().next().unwrap().rate.micro(), 31_000_000);
    }

    #[test]
    fn table_refuses_stale_rates() {
        let table = table(&[(1, Currency::Usd, "30")]);
        let amount = CurrencyAmount::new(100, Currency::Usd);

        assert!(
            table
                .convert(amount, day(1 + MAX_RATE_AGE_DAYS as u32))
                .is_ok()
        );
        let stale = table.convert(amount, day(2 + MAX_RATE_AGE_DAYS as u32));
        assert!(matches!(stale, Err(CurrencyError::NoRate { .. })));
    }

    #[test]
    fn try_amounts_need_no_rate() {
        let empty = RateTable::new();
        let converted = empty
            .convert(CurrencyAmount::new(-500, Currency::Try), day(3))
            .unwrap();
        assert_eq!(converted.kurus(), -500);
        assert!(
            empty
                .convert(CurrencyAmount::new(1, Currency::Usd), day(3))
                .is_err()
        );
    }

    fn statement() -> Vec<Transaction> {
        vec![
            Transaction::new(1, day(3), "A".into(), Money::from_kurus(-1_000), None),
            Transaction::new(2, day(5), "B".into(), Money::from_kurus(2_500), None),
        ]
    }

    #[test]
    fn statement_conversion_keeps_originals_and_uses_each_days_rate() {
        let rates = table(&[(3, Currency::Usd, "30"), (4, Currency::Usd, "32")]);
        let converted = convert_statement(statement(), Currency::Usd, &rates).unwrap();

        assert_eq!(converted[0].amount.kurus(), -30_000);
        assert_eq!(
            converted[0].original,
            Some(CurrencyAmount::new(-1_000, Currency::Usd))
        );
        // 5'inde kur yok: 4'ündeki (32) kullanılır.
        assert_eq!(converted[1].amount.kurus(), 80_000);
    }

    #[test]
    fn statement_conversion_is_all_or_nothing() {
        let rates = table(&[(3, Currency::Usd, "30")]);
        // İkinci işlem 5'inde ve kur 3'ünde: yaş sınırı içinde, tamam. Eur için hiç kur yok:
        let result = convert_statement(statement(), Currency::Eur, &rates);
        assert!(matches!(result, Err(CurrencyError::NoRate { .. })));
    }

    #[test]
    fn try_statements_pass_through_untouched() {
        let before = statement();
        let after = convert_statement(before.clone(), Currency::Try, &RateTable::new()).unwrap();
        assert_eq!(before, after);
        assert!(after.iter().all(|t| t.original.is_none()));
    }
}
