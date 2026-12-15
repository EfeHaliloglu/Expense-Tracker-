//! Kur güncellemesi (M17): arka plandaki işin durumu ve sonucunun kullanıcıya anlatılması.
//!
//! Ağ çağrısının kendisi `cuzdan-worker`'da (`TcmbClient`, CLI'daki `kur guncelle` ile aynı kod);
//! onu arka planda çalıştırmak ve iptal etmek `app`'in işi. Bu modül saf: işin hâli, sonucun
//! özeti ve hatanın kullanıcının anlayacağı cümleye çevrilmesi.

use chrono::NaiveDate;
use cuzdan_core::currency::{DailyRate, RateTable};
use cuzdan_worker::tcmb::RateError;

/// Kur güncellemesinin hâli.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RatesJob {
    /// Çalışan bir güncelleme yok.
    #[default]
    Idle,
    /// Güncelleme sürüyor; kaç saniyedir (saat aboneliğiyle artar, ilerleme göstergesi).
    Running {
        /// Geçen saniye.
        seconds: u32,
    },
}

/// Başarılı bir güncellemenin sonucu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatesUpdate {
    /// Bültenin tarihi.
    pub date: NaiveDate,
    /// Kaydedilen kurlar.
    pub rates: Vec<DailyRate>,
}

impl RatesUpdate {
    /// İndirilen kurlardan sonuç (boş liste gelmez: `parse_bulletin` boşsa hata verir).
    pub fn new(rates: Vec<DailyRate>) -> Option<RatesUpdate> {
        let date = rates.iter().map(|daily| daily.date).max()?;
        Some(RatesUpdate { date, rates })
    }

    /// Bildirimde gösterilen cümle: `Kurlar güncellendi (15.12.2026): USD 34,1856 · EUR 37,0425`.
    pub fn summary(&self) -> String {
        let rates: Vec<String> = self
            .rates
            .iter()
            .map(|daily| format!("{} {}", daily.currency, daily.rate))
            .collect();
        format!(
            "Kurlar güncellendi ({}): {}",
            self.date.format("%d.%m.%Y"),
            rates.join(" · ")
        )
    }
}

/// Tablodaki en yeni kurun tarihi (kenar çubuğundaki "Kurlar" satırı).
pub fn latest_date(table: &RateTable) -> Option<NaiveDate> {
    table.iter().map(|daily| daily.date).max()
}

// [TASARIM] Hata metni teknik ayrıntıyı değil, kullanıcının yapabileceğini söyler. Ağ hatası en
// sık durum (internet yok, TCMB yanıt vermiyor): "bağlantını denetle" ve "uygulama çalışmaya devam
// ediyor" der. `RateError::Retry` da buraya düşer: yeniden deneme yalnızca GEÇİCİ hatalarda yapılır
// (ağ, 429, 5xx) ve hakkı bitince ayrıntı bu sarmalayıcıda kalır. Teknik ayrıntı günlüğe gider.
/// Kur hatasını kullanıcıya gösterilecek cümleye çevirir.
pub fn describe_error(error: &RateError) -> String {
    match error {
        RateError::Network(_) | RateError::Retry(_) => "Kurlar alınamadı: TCMB'ye ulaşılamadı. \
             İnternet bağlantını denetleyip yeniden dene; bu sırada uygulamayı kullanmaya devam \
             edebilirsin."
            .to_string(),
        RateError::Status(code) => {
            format!(
                "Kurlar alınamadı: TCMB sunucusu {code} yanıtı verdi. Biraz sonra yeniden dene."
            )
        }
        RateError::Xml(_) | RateError::InvalidDate(_) | RateError::NoUsableRates => {
            "Kurlar alınamadı: TCMB'nin kur dosyası beklenen biçimde değil.".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cuzdan_core::currency::Currency;

    fn daily(day: u32, currency: Currency, text: &str) -> DailyRate {
        let date = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        DailyRate::new(date, currency, text.parse().unwrap()).unwrap()
    }

    #[test]
    fn the_summary_lists_each_rate_with_the_bulletin_date() {
        let update = RatesUpdate::new(vec![
            daily(15, Currency::Usd, "34.1856"),
            daily(15, Currency::Eur, "37.0425"),
        ])
        .unwrap();
        assert_eq!(
            update.summary(),
            "Kurlar güncellendi (15.12.2026): USD 34,1856 · EUR 37,0425"
        );
        assert!(RatesUpdate::new(Vec::new()).is_none());
    }

    #[test]
    fn latest_date_is_the_newest_rate() {
        let mut table = RateTable::new();
        assert_eq!(latest_date(&table), None);
        table.insert(daily(3, Currency::Usd, "34"));
        table.insert(daily(9, Currency::Eur, "37"));
        assert_eq!(latest_date(&table), NaiveDate::from_ymd_opt(2026, 12, 9));
    }

    #[test]
    fn network_errors_say_what_to_do() {
        let message = describe_error(&RateError::Network("dns".into()));
        assert!(message.contains("İnternet bağlantını denetle"));
        assert!(
            !message.contains("dns"),
            "teknik ayrıntı kullanıcıya gösterilmez"
        );
        assert!(describe_error(&RateError::Status(503)).contains("503"));
    }
}
