//! Karakter kodlaması (encoding): dosya baytlarını UTF-8 metne çevirir.
//!
//! Bazı bankalar ekstreyi UTF-8 yerine Windows-1254 (Türkçe) ile verir. Rust'ın `String`
//! ve `&str` tipleri her zaman geçerli UTF-8'dir, bu yüzden eski kodlamalı baytlar parser'a
//! girmeden ÖNCE burada çevrilmelidir. Dosyayı okumak CLI'ın işidir; burada yalnızca bayt var.

use encoding_rs::{UTF_8, WINDOWS_1254};
use serde::Deserialize;

use crate::error::DecodeError;

/// Desteklenen dosya kodlamaları. `config/bicimler.toml` içinde `encoding = "..."` olarak yazılır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub enum Encoding {
    // [OGREN] `#[default]` hangi varyantın `Default::default()` olacağını söyler; derive
    // makrosu `Default` implementasyonunu bundan üretir. Yapılandırmada `encoding` yazılmazsa
    // (`#[serde(default)]`) bu değer kullanılır.
    // `#[serde(rename = ...)]` TOML'daki metni varyanta eşler. Rust varyant adı `Utf8`,
    // dosyadaki ad ise `"utf-8"`; ikisinin ayrı olabilmesi serde'nin güzel yanlarından.
    #[default]
    #[serde(rename = "utf-8")]
    Utf8,
    #[serde(rename = "windows-1254")]
    Windows1254,
}

impl Encoding {
    /// Kodlamanın dosyalarda yazıldığı ad.
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "utf-8",
            Encoding::Windows1254 => "windows-1254",
        }
    }

    // [OGREN] Parametre `&[u8]` (bayt dilimi): fonksiyon baytları ödünç alır, kopyalamaz.
    // Dönüş tipi `String` (sahipli): çevrilmiş metin yeni bir bellek bölgesinde yaşar ve
    // çağıran onun sahibi olur. Girdi zaten UTF-8 ise kopyadan kaçınmak mümkündür;
    // `encoding_rs` bunu `Cow` (kopyala-gerekirse) tipiyle yapar. Burada okunabilirlik için
    // her zaman `String` döndürüyoruz: dosya boyutları için kopya maliyeti önemsizdir.
    // [DIKKAT] "Geçersiz baytı � ile değiştir" davranışı (`decode`) kullanılmadı: bozuk bir
    // dosyayı sessizce kabul edip açıklamaları bozmak yerine açıkça hata vermeyi seçtik.
    /// Baytları metne çevirir; geçersiz bayt dizisi görürse hata döner.
    ///
    /// Baştaki UTF-8 BOM (Excel'in eklediği görünmez işaret) atılır.
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_import::encoding::Encoding;
    ///
    /// // Windows-1254'te `İ` tek bayttır: 0xDD.
    /// let text = Encoding::Windows1254.decode(&[0xDD, b'Y', b'I']).unwrap();
    /// assert_eq!(text, "İYI");
    /// ```
    pub fn decode(self, bytes: &[u8]) -> Result<String, DecodeError> {
        let encoding = match self {
            Encoding::Utf8 => UTF_8,
            Encoding::Windows1254 => WINDOWS_1254,
        };

        // `Option` döner: `None` = geçersiz bayt dizisi.
        let decoded = encoding
            .decode_without_bom_handling_and_without_replacement(bytes)
            .ok_or(DecodeError {
                encoding_name: self.name(),
            })?;

        // BOM `decode_without_bom_handling...` ile atılmaz; metnin başında U+FEFF olarak kalır
        // ve ilk sütun adına yapışıp "Tarih" başlığını bulunamaz hâle getirirdi.
        Ok(decoded.trim_start_matches('\u{feff}').to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8() {
        let text = Encoding::Utf8.decode("MİGROS ŞİŞLİ".as_bytes());
        assert_eq!(text, Ok("MİGROS ŞİŞLİ".to_string()));
    }

    #[test]
    fn decodes_windows_1254_turkish_letters() {
        // İ=DD ı=FD Ş=DE ş=FE Ğ=D0 ğ=F0 Ç=C7 ç=E7 Ö=D6 ö=F6 Ü=DC ü=FC
        let bytes = [
            0xDD, 0xFD, 0xDE, 0xFE, 0xD0, 0xF0, 0xC7, 0xE7, 0xD6, 0xF6, 0xDC, 0xFC,
        ];
        assert_eq!(
            Encoding::Windows1254.decode(&bytes),
            Ok("İıŞşĞğÇçÖöÜü".to_string())
        );
    }

    #[test]
    fn strips_utf8_bom() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("Tarih".as_bytes());
        assert_eq!(Encoding::Utf8.decode(&bytes), Ok("Tarih".to_string()));
    }

    #[test]
    fn rejects_windows_1254_bytes_read_as_utf8() {
        // 0xDD tek başına geçerli bir UTF-8 dizisi değildir.
        let error = Encoding::Utf8.decode(&[b'A', 0xDD, b'B']).unwrap_err();
        assert_eq!(error.encoding_name, "utf-8");
    }

    #[test]
    fn default_is_utf8() {
        assert_eq!(Encoding::default(), Encoding::Utf8);
    }
}
