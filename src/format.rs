//! Banka ekstre biçimlerinin yapılandırma modeli (`config/bicimler.toml`).
//!
//! Her banka biçimi kodla değil veriyle tanımlanır: ayırıcı, tarih biçimi, kodlama ve
//! sütun eşlemesi. Yeni bir banka eklemek TOML'a bir blok eklemekten ibarettir.
//! Neden: docs/kararlar/0005-bicimler-yapilandirma-ile.md

use serde::Deserialize;

use crate::encoding::Encoding;
use crate::error::ConfigError;

// [OGREN] `Deserialize` derive'ı, bu tip için "TOML'dan (ya da başka bir biçimden) okunabilir"
// kodunu üretir. serde biçimden bağımsızdır: aynı struct JSON'dan da okunur, çünkü
// ayrıştırma (toml crate'i) ile veri modeli (serde) ayrı katmanlardır.
// [KIYAS] C#'ta `JsonSerializer.Deserialize<T>` yansıma (reflection) ile çalışır; serde ise
// derleme zamanında kod üretir, çalışma zamanı maliyeti ve "alan adı yanlış yazıldı"
// sürprizleri derleme/okuma aşamasında yakalanır.
// [TASARIM] `deny_unknown_fields`: TOML'da yazım hatası (`delimeter = ";"`) varsa sessizce
// yok sayılıp varsayılana düşmek yerine okuma hata verir.
/// `bicimler.toml` dosyasının tamamı: `[[format]]` blokları listesi.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormatFile {
    #[serde(rename = "format")]
    pub formats: Vec<FormatConfig>,
}

/// Tek bir banka ekstre biçiminin tanımı.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormatConfig {
    /// `--bicim` ile seçilen ad.
    pub name: String,
    /// Alan ayırıcı: `;` ya da `,`.
    pub delimiter: char,
    /// chrono biçim dizesi, ör. `%d.%m.%Y` (31.12.2026).
    pub date_format: String,
    /// Yazılmazsa UTF-8.
    #[serde(default)]
    pub encoding: Encoding,
    pub columns: ColumnMapping,
}

/// Hangi anlamın hangi başlık adlı sütunda durduğu.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnMapping {
    pub date: String,
    pub description: String,
    pub amount: AmountLayout,
}

// [OGREN] Bu bir "etiketli enum" (tagged enum): TOML'daki `layout = "..."` alanı hangi
// varyantın seçileceğini belirler ve o varyantın alanları aynı tabloda yan yana yazılır.
// Rust enum'ları varyant başına farklı veri taşıyabilir (cebirsel veri tipi); bu,
// "ya tek tutar sütunu YA DA borç/alacak çifti" kuralını tipe gömer.
// [TASARIM] Alternatif: `amount: Option<String>, debit: Option<String>, credit: Option<String>`.
// O hâlde "hepsi dolu" ya da "hiçbiri dolu değil" gibi anlamsız kombinasyonlar temsil
// edilebilir olurdu ve her kullanımda kontrol gerekirdi. Enum ile geçersiz durum yazılamaz.
// [KIYAS] C#'ta bu, ortak bir taban sınıf ve iki alt sınıf (ya da `OneOf<,>` kütüphanesi)
// ile modellenir; Rust'ta dil bunu doğrudan sunar.
/// Tutarın ekstrede nasıl yer aldığı.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "layout", rename_all = "snake_case")]
pub enum AmountLayout {
    /// İşaretli tek sütun: gider negatif, gelir pozitif.
    Single { column: String },
    /// Ayrı sütunlar: borç (hesaptan çıkan) gider, alacak (hesaba giren) gelirdir.
    DebitCredit { debit: String, credit: String },
}

impl FormatFile {
    /// TOML metnini okur. Dosyayı açmak çağıranın işidir (IO'yu mantıktan ayırma).
    ///
    /// # Örnek
    /// ```
    /// use cuzdan::format::FormatFile;
    ///
    /// let toml = r#"
    /// [[format]]
    /// name = "demo"
    /// delimiter = ";"
    /// date_format = "%d.%m.%Y"
    /// [format.columns]
    /// date = "Tarih"
    /// description = "Açıklama"
    /// [format.columns.amount]
    /// layout = "single"
    /// column = "Tutar"
    /// "#;
    ///
    /// let file = FormatFile::from_toml_str(toml).unwrap();
    /// assert_eq!(file.formats[0].name, "demo");
    /// ```
    pub fn from_toml_str(text: &str) -> Result<FormatFile, ConfigError> {
        // `?` hata `toml::de::Error` ise `From` ile `ConfigError::Toml`'a çevirir.
        Ok(toml::from_str(text)?)
    }

    // [OGREN] `self` (referanssız) metodu nesneyi TÜKETİR: çağıran `file.into_format(..)`
    // dedikten sonra `file`'ı artık kullanamaz (taşındı, move). Avantajı: bulunan biçimi
    // listeden kopyalamak (`clone`) yerine doğrudan dışarı taşıyabiliriz. Rust'ta
    // `into_*` adlandırması "tüketir" demektir (bkz. `into_iter`).
    /// Verilen adlı biçimi listeden çıkarıp döndürür.
    pub fn into_format(self, name: &str) -> Result<FormatConfig, ConfigError> {
        // Hata mesajı için adları, listeyi tüketmeden ÖNCE topluyoruz. Sıra ters olsaydı
        // `self.formats` taşınmış olacağı için derleyici bu satırı reddederdi.
        let available = self
            .formats
            .iter()
            .map(|format| format.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");

        self.formats
            .into_iter()
            .find(|format| format.name == name)
            .ok_or_else(|| ConfigError::UnknownFormat {
                name: name.to_string(),
                available,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[[format]]
name = "tek"
delimiter = ","
date_format = "%Y-%m-%d"

[format.columns]
date = "Tarih"
description = "Açıklama"

[format.columns.amount]
layout = "single"
column = "Tutar"

[[format]]
name = "cift"
delimiter = ";"
date_format = "%d.%m.%Y"
encoding = "windows-1254"

[format.columns]
date = "Tarih"
description = "Açıklama"

[format.columns.amount]
layout = "debit_credit"
debit = "Borç"
credit = "Alacak"
"#;

    #[test]
    fn parses_both_amount_layouts() {
        let file = FormatFile::from_toml_str(SAMPLE).unwrap();
        assert_eq!(file.formats.len(), 2);

        assert_eq!(
            file.formats[0].columns.amount,
            AmountLayout::Single {
                column: "Tutar".to_string()
            }
        );
        assert_eq!(
            file.formats[1].columns.amount,
            AmountLayout::DebitCredit {
                debit: "Borç".to_string(),
                credit: "Alacak".to_string()
            }
        );
    }

    #[test]
    fn encoding_defaults_to_utf8_and_can_be_overridden() {
        let file = FormatFile::from_toml_str(SAMPLE).unwrap();
        assert_eq!(file.formats[0].encoding, Encoding::Utf8);
        assert_eq!(file.formats[1].encoding, Encoding::Windows1254);
    }

    #[test]
    fn into_format_finds_by_name() {
        let file = FormatFile::from_toml_str(SAMPLE).unwrap();
        let format = file.into_format("cift").unwrap();
        assert_eq!(format.delimiter, ';');
    }

    #[test]
    fn unknown_format_lists_available_names() {
        let file = FormatFile::from_toml_str(SAMPLE).unwrap();
        let error = file.into_format("yok").unwrap_err();
        assert_eq!(
            error,
            ConfigError::UnknownFormat {
                name: "yok".to_string(),
                available: "tek, cift".to_string()
            }
        );
    }

    #[test]
    fn rejects_unknown_layout() {
        let broken = SAMPLE.replace("single", "ucuncu_tur");
        assert!(FormatFile::from_toml_str(&broken).is_err());
    }

    #[test]
    fn rejects_typo_in_field_name() {
        let broken = SAMPLE.replace("delimiter", "delimeter");
        assert!(FormatFile::from_toml_str(&broken).is_err());
    }

    #[test]
    fn rejects_layout_with_missing_fields() {
        // `debit_credit` düzeninde `credit` yok.
        let broken = SAMPLE.replace("credit = \"Alacak\"\n", "");
        assert!(FormatFile::from_toml_str(&broken).is_err());
    }

    #[test]
    fn repository_config_file_is_valid() {
        // Depodaki gerçek yapılandırma dosyası her zaman okunabilir olmalı.
        let text = include_str!("../config/bicimler.toml");
        assert!(FormatFile::from_toml_str(text).is_ok());
    }
}
