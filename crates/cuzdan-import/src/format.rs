//! Banka ekstre biçimlerinin yapılandırma modeli (`config/bicimler.toml`).
//!
//! Her banka biçimi kodla değil veriyle tanımlanır: ayırıcı, tarih biçimi, kodlama ve
//! sütun eşlemesi. Yeni bir banka eklemek TOML'a bir blok eklemekten ibarettir.
//! Neden: docs/kararlar/0005-bicimler-yapilandirma-ile.md

use cuzdan_core::currency::Currency;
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
    /// CSV biçimleri (`[[format]]`).
    #[serde(rename = "format", default)]
    pub formats: Vec<FormatConfig>,
    /// Excel biçimleri (`[[excel_format]]`).
    #[serde(rename = "excel_format", default)]
    pub excel_formats: Vec<ExcelFormatConfig>,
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
    /// Ekstredeki tutarların para birimi. Yazılmazsa TL; başka bir birimse içe aktarımda işlem
    /// günü kuruyla TL'ye çevrilir (docs/kararlar/0015).
    #[serde(default)]
    pub currency: Currency,
    pub columns: ColumnMapping,
}

/// Excel (`.xlsx` / `.xls`) ekstre biçiminin tanımı.
///
/// CSV'den farkları: ayırıcı ve kodlama yoktur (Excel kendi kodlamasını taşır); tarih hücresi
/// gerçek tarih olabilir, `date_format` yalnızca tarih METİN olarak yazılmışsa kullanılır.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExcelFormatConfig {
    pub name: String,
    /// Okunacak sayfa adı; yazılmazsa ilk sayfa.
    #[serde(default)]
    pub sheet: Option<String>,
    pub date_format: String,
    /// Ekstredeki tutarların para birimi (varsayılan TL).
    #[serde(default)]
    pub currency: Currency,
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

impl ColumnMapping {
    /// Başlık satırında bulunması gereken tüm sütun adları (otomatik algılama bunları sayar).
    pub fn required_columns(&self) -> Vec<&str> {
        let mut names = vec![self.date.as_str(), self.description.as_str()];
        match &self.amount {
            AmountLayout::Single { column } => names.push(column),
            AmountLayout::DebitCredit { debit, credit } => {
                names.push(debit);
                names.push(credit);
            }
        }
        names
    }
}

impl FormatFile {
    /// TOML metnini okur. Dosyayı açmak çağıranın işidir (IO'yu mantıktan ayırma).
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_import::format::FormatFile;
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
    fn excel_formats_are_read_and_optional() {
        let with_excel = format!(
            "{SAMPLE}
[[excel_format]]
name = \"x\"
date_format = \"%d.%m.%Y\"

             [excel_format.columns]
date = \"Tarih\"
description = \"Açıklama\"

             [excel_format.columns.amount]
layout = \"single\"
column = \"Tutar\"
"
        );
        let file = FormatFile::from_toml_str(&with_excel).unwrap();
        assert_eq!(file.excel_formats.len(), 1);
        assert_eq!(file.excel_formats[0].sheet, None);

        // Excel bloğu olmayan eski dosyalar da geçerlidir.
        assert!(
            FormatFile::from_toml_str(SAMPLE)
                .unwrap()
                .excel_formats
                .is_empty()
        );
    }

    #[test]
    fn required_columns_follow_the_amount_layout() {
        let file = FormatFile::from_toml_str(SAMPLE).unwrap();
        assert_eq!(
            file.formats[0].columns.required_columns(),
            vec!["Tarih", "Açıklama", "Tutar"]
        );
        assert_eq!(
            file.formats[1].columns.required_columns(),
            vec!["Tarih", "Açıklama", "Borç", "Alacak"]
        );
    }

    #[test]
    fn repository_config_file_is_valid() {
        // Depodaki gerçek yapılandırma dosyası her zaman okunabilir olmalı.
        let text = include_str!("../../../config/bicimler.toml");
        assert!(FormatFile::from_toml_str(text).is_ok());
    }
}
