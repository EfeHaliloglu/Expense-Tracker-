//! TCMB günlük kur servisi istemcisi: XML'i indirir, ayrıştırır, `DailyRate`'e çevirir.
//!
//! Dış servis bir PORT'un (`RateProvider`) arkasında durur: işler `TcmbClient`'ı değil bu
//! sözleşmeyi bilir, böylece testlerde sahte sağlayıcı kullanılır. Ayrıştırma (`parse_bulletin`)
//! ağdan bağımsız, saf bir fonksiyondur ve ayrı test edilir.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use chrono::NaiveDate;
use cuzdan_core::currency::{Currency, DailyRate, Rate};
use serde::Deserialize;
use thiserror::Error;
use tokio_util::sync::CancellationToken;

use crate::retry::{RetryError, RetryPolicy, Transient, retry};

/// TCMB'nin herkese açık günlük kur dosyası.
pub const TCMB_TODAY_URL: &str = "https://www.tcmb.gov.tr/kurlar/today.xml";

/// Kur çekerken oluşabilecek hatalar.
#[derive(Debug, Error)]
pub enum RateError {
    /// Bağlantı kurulamadı, zaman aşımı vb. Bağlantı adresi mesaja KONMAZ (sır içerebilir).
    #[error("ağ hatası: {0}")]
    Network(String),
    #[error("sunucu {0} durum kodu döndü")]
    Status(u16),
    #[error("kur dosyası okunamadı: {0}")]
    Xml(String),
    #[error("kur dosyasında geçersiz tarih: {0:?}")]
    InvalidDate(String),
    #[error("kur dosyasında desteklenen para birimi için kur bulunamadı")]
    NoUsableRates,
    #[error("{0}")]
    Retry(String),
}

impl Transient for RateError {
    fn is_transient(&self) -> bool {
        match self {
            RateError::Network(_) => true,
            // 429 (çok istek) ve 5xx (sunucu sorunu) geçicidir; 404/403 gibi 4xx kalıcıdır.
            RateError::Status(code) => *code == 429 || *code >= 500,
            RateError::Xml(_)
            | RateError::InvalidDate(_)
            | RateError::NoUsableRates
            | RateError::Retry(_) => false,
        }
    }
}

/// Kur sağlayıcı sözleşmesi (port). TCMB gerçekleştirmesi `TcmbClient`'tır.
// [OGREN] Trait'te `async fn`: Rust 1.75'ten beri yazılabilir, ama dönen Future'ın `Send` olup
// olmadığını garanti etmez; `tokio::spawn` Send ister. Bu yüzden dönüşü açıkça
// `impl Future<...> + Send` yazıyoruz. Uygulayanlar yine `async fn` yazabilir.
// [DIKKAT] Böyle bir trait `dyn` UYUMLU DEĞİLDİR (`Box<dyn RateProvider>` olmaz): dönüş tipi her
// uygulamada farklı bir Future. Bu yüzden servis `P: RateProvider` ile GENERİK çalışır
// (derleme zamanında seçim, bkz. ADR 0011 ve M09 notu).
pub trait RateProvider: Send + Sync {
    fn fetch(
        &self,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<Vec<DailyRate>, RateError>> + Send;
}

/// TCMB bülteni (kök eleman). Bilmediğimiz alanlar yok sayılır.
#[derive(Debug, Deserialize)]
struct Bulletin {
    /// `03.11.2026`
    #[serde(rename = "@Tarih")]
    date: String,
    #[serde(rename = "Currency", default)]
    currencies: Vec<CurrencyNode>,
}

#[derive(Debug, Deserialize)]
struct CurrencyNode {
    #[serde(rename = "@Kod")]
    code: String,
    #[serde(rename = "Unit", default)]
    unit: Option<String>,
    #[serde(rename = "ForexSelling", default)]
    forex_selling: Option<String>,
}

// [TASARIM] Gider ödemesi için döviz SATIŞ kuru (`ForexSelling`) kullanıyoruz: bir kişi dövizi
// bankadan o fiyata alır. Alış kuru ya da efektif (banknot) kur da seçilebilirdi; kur bu
// uygulamada yaklaşık bir TL karşılığı gösterir, banka ekstresindeki gerçek kuru yansıtmaz.
// [DIKKAT] Birim (`Unit`) 1 değilse (JPY için 100) o para birimini ATLIYORUZ: bölme/yuvarlama
// gerektirir ve zaten desteklenen birimler (USD, EUR, GBP) hep 1'dir.
/// TCMB bülten XML'ini `DailyRate` listesine çevirir. Yalnızca desteklenen para birimleri alınır.
///
/// # Örnek
/// ```
/// use cuzdan_worker::tcmb::parse_bulletin;
///
/// let xml = r#"<Tarih_Date Tarih="03.11.2026"><Currency Kod="USD">
///   <Unit>1</Unit><ForexSelling>34.1856</ForexSelling></Currency></Tarih_Date>"#;
/// let rates = parse_bulletin(xml).unwrap();
/// assert_eq!(rates[0].rate.micro(), 34_185_600);
/// ```
pub fn parse_bulletin(xml: &str) -> Result<Vec<DailyRate>, RateError> {
    let bulletin: Bulletin =
        quick_xml::de::from_str(xml).map_err(|error| RateError::Xml(error.to_string()))?;
    let date = NaiveDate::parse_from_str(&bulletin.date, "%d.%m.%Y")
        .map_err(|_| RateError::InvalidDate(bulletin.date.clone()))?;

    let mut rates = Vec::new();
    for node in &bulletin.currencies {
        let Ok(currency) = node.code.parse::<Currency>() else {
            continue; // desteklenmeyen para birimi (XDR, JPY ...)
        };
        if currency == Currency::Try {
            continue;
        }
        if node.unit.as_deref().map(str::trim) != Some("1") {
            tracing::debug!(currency = %currency, "birim 1 değil, atlandı");
            continue;
        }
        let Some(text) = node
            .forex_selling
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        else {
            continue;
        };
        match text
            .parse::<Rate>()
            .map(|rate| DailyRate::new(date, currency, rate))
        {
            Ok(Ok(daily)) => rates.push(daily),
            // Bozuk tek bir kuru atla; diğerleri kullanılabilir. Değeri günlüğe yazmıyoruz.
            _ => tracing::warn!(currency = %currency, "kur değeri okunamadı, atlandı"),
        }
    }

    if rates.is_empty() {
        return Err(RateError::NoUsableRates);
    }
    Ok(rates)
}

/// TCMB'den kur çeken istemci.
pub struct TcmbClient {
    http: reqwest::Client,
    url: String,
    policy: RetryPolicy,
}

// Elle `Debug`: `reqwest::Client`'ın ayrıntılı çıktısı gürültü; ihtiyaç duyulan yalnızca adres.
impl fmt::Debug for TcmbClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TcmbClient")
            .field("url", &self.url)
            .finish()
    }
}

impl TcmbClient {
    /// Gerçek TCMB adresi, 10 sn istek zaman aşımı, varsayılan yeniden deneme.
    pub fn new() -> Result<TcmbClient, RateError> {
        TcmbClient::with_url(
            TCMB_TODAY_URL,
            RetryPolicy::default(),
            Duration::from_secs(10),
        )
    }

    /// Adres, yeniden deneme ve zaman aşımı verilebilir (testlerde sahte sunucu için).
    pub fn with_url(
        url: impl Into<String>,
        policy: RetryPolicy,
        timeout: Duration,
    ) -> Result<TcmbClient, RateError> {
        // [DIKKAT] Zaman aşımı OLMAYAN bir HTTP isteği, sunucu yanıtı kesince sonsuza dek bekler
        // ve arka plan işini kilitler. Her dış çağrıya mutlaka bir üst sınır koy.
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|error| RateError::Network(error.without_url().to_string()))?;
        Ok(TcmbClient {
            http,
            url: url.into(),
            policy,
        })
    }

    async fn fetch_once(&self) -> Result<Vec<DailyRate>, RateError> {
        let response = self
            .http
            .get(&self.url)
            .send()
            .await
            .map_err(|error| RateError::Network(error.without_url().to_string()))?;

        let status = response.status();
        if !status.is_success() {
            return Err(RateError::Status(status.as_u16()));
        }
        let body = response
            .text()
            .await
            .map_err(|error| RateError::Network(error.without_url().to_string()))?;
        parse_bulletin(&body)
    }
}

impl RateProvider for TcmbClient {
    async fn fetch(&self, cancel: &CancellationToken) -> Result<Vec<DailyRate>, RateError> {
        retry(&self.policy, cancel, || self.fetch_once())
            .await
            .map_err(|error| match error {
                // Kalıcı hatayı kendi türüyle döndür; diğerlerini mesaja çevir.
                RetryError::Permanent(inner) => inner,
                other => RateError::Retry(other.to_string()),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BULLETIN: &str = include_str!("../../../tests/fixtures/tcmb_bulletin.xml");

    #[test]
    fn parses_supported_currencies_with_the_bulletin_date() {
        let rates = parse_bulletin(BULLETIN).unwrap();

        let codes: Vec<_> = rates.iter().map(|r| r.currency.code()).collect();
        assert_eq!(codes, vec!["USD", "EUR", "GBP"]);
        assert!(
            rates
                .iter()
                .all(|r| r.date == NaiveDate::from_ymd_opt(2026, 11, 3).unwrap())
        );
        // Satış kuru alınır (alış değil): 34.1856, 34.1000 değil.
        assert_eq!(rates[0].rate.micro(), 34_185_600);
        assert_eq!(rates[1].rate.micro(), 37_042_500);
    }

    #[test]
    fn unsupported_and_unitful_currencies_are_skipped() {
        let rates = parse_bulletin(BULLETIN).unwrap();
        // JPY (birim 100) ve XDR (boş satış kuru) yok.
        assert!(
            rates
                .iter()
                .all(|r| !matches!(r.currency.code(), "JPY" | "XDR"))
        );
    }

    #[test]
    fn rejects_bad_documents() {
        assert!(matches!(
            parse_bulletin("bu xml değil"),
            Err(RateError::Xml(_))
        ));
        assert!(matches!(
            parse_bulletin(r#"<Tarih_Date Tarih="31.02.2026"></Tarih_Date>"#),
            Err(RateError::InvalidDate(_))
        ));
        assert!(matches!(
            parse_bulletin(r#"<Tarih_Date Tarih="03.11.2026"></Tarih_Date>"#),
            Err(RateError::NoUsableRates)
        ));
    }

    #[test]
    fn one_bad_rate_does_not_spoil_the_others() {
        let xml = r#"<Tarih_Date Tarih="03.11.2026">
            <Currency Kod="USD"><Unit>1</Unit><ForexSelling>abc</ForexSelling></Currency>
            <Currency Kod="EUR"><Unit>1</Unit><ForexSelling>37.5</ForexSelling></Currency>
        </Tarih_Date>"#;
        let rates = parse_bulletin(xml).unwrap();
        assert_eq!(rates.len(), 1);
        assert_eq!(rates[0].currency, Currency::Eur);
    }

    #[test]
    fn only_server_side_and_network_problems_are_transient() {
        assert!(RateError::Network("x".into()).is_transient());
        assert!(RateError::Status(503).is_transient());
        assert!(RateError::Status(429).is_transient());
        assert!(!RateError::Status(404).is_transient());
        assert!(!RateError::Xml("x".into()).is_transient());
        assert!(!RateError::NoUsableRates.is_transient());
    }
}
