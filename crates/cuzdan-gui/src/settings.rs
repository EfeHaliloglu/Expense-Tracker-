//! Arayüz ayarları (`arayuz.toml`): şimdilik yalnızca tema. Ayarlar ekranı yazar, elle de düzenlenir.
//!
//! Okuma ve yazma metin üzerinde saf fonksiyonlardır (`parse`, `with_theme`); dosya sistemi yalnızca
//! `load` ve `save_theme`'de. Yazma `toml_edit` ile yorumları korur (bütçe dosyasıyla aynı yol,
//! ADR 0026); ayarların neden bu dosyada durduğu: ADR 0027.

use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;
use toml_edit::{DocumentMut, value};

use crate::files;

/// Arayüzün renk teması.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    /// Açık tema ("kâğıt ve mürekkep").
    Light,
    /// Koyu tema.
    Dark,
    /// İşletim sisteminin açık/koyu ayarını izle.
    #[default]
    System,
}

impl ThemeChoice {
    /// Ayarlar ekranındaki sırayla bütün seçenekler.
    pub const ALL: [ThemeChoice; 3] = [ThemeChoice::Light, ThemeChoice::Dark, ThemeChoice::System];

    /// Ekranda görünen ad.
    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::Light => "Açık",
            ThemeChoice::Dark => "Koyu",
            ThemeChoice::System => "Sistem",
        }
    }

    // [TASARIM] Dosyadaki değerler ASCII ve küçük harf ("acik"): elle yazan biri Türkçe klavyesi
    // olmadan da yazabilsin, `İ`/`ı` büyük-küçük harf tuzağına (M03) düşülmesin.
    fn key(self) -> &'static str {
        match self {
            ThemeChoice::Light => "acik",
            ThemeChoice::Dark => "koyu",
            ThemeChoice::System => "sistem",
        }
    }

    fn from_key(key: &str) -> Option<ThemeChoice> {
        ThemeChoice::ALL
            .into_iter()
            .find(|choice| choice.key() == key)
    }

    /// Koyu renkler mi kullanılacak? `system_dark`: işletim sistemi koyu temada mı.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            ThemeChoice::Light => false,
            ThemeChoice::Dark => true,
            ThemeChoice::System => system_dark,
        }
    }
}

/// Ayarlar ekranının "Dosyalar" bölümündeki dosyalar ("Klasörü aç" hangisi için).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFile {
    /// SQLite veritabanı.
    Database,
    /// Kategori kuralları (`kurallar.toml`).
    Rules,
    /// Bütçe limitleri (`butce.toml`).
    Budget,
    /// Ekstre biçimleri (`bicimler.toml`).
    Formats,
    /// Bu dosya (`arayuz.toml`).
    Interface,
}

impl ConfigFile {
    /// Ekrandaki sırayla bütün dosyalar.
    pub const ALL: [ConfigFile; 5] = [
        ConfigFile::Database,
        ConfigFile::Rules,
        ConfigFile::Budget,
        ConfigFile::Formats,
        ConfigFile::Interface,
    ];

    /// Ekranda görünen ad.
    pub fn label(self) -> &'static str {
        match self {
            ConfigFile::Database => "Veritabanı",
            ConfigFile::Rules => "Kategori kuralları",
            ConfigFile::Budget => "Bütçe limitleri",
            ConfigFile::Formats => "Ekstre biçimleri",
            ConfigFile::Interface => "Arayüz ayarları",
        }
    }
}

/// `arayuz.toml`'un içeriği.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UiSettings {
    /// Tema (anahtar yoksa `System`).
    pub theme: ThemeChoice,
}

/// Ayarlar dosyası okunamadı ya da yazılamadı.
#[derive(Debug, Error)]
pub enum SettingsError {
    /// Dosya TOML değil.
    #[error("ayar dosyası okunamadı: {0}")]
    Toml(#[from] toml_edit::TomlError),
    /// `tema` bilinen bir değer değil.
    #[error("bilinmeyen tema {0:?}: \"acik\", \"koyu\" ya da \"sistem\" olmalı")]
    UnknownTheme(String),
    /// Dosya okunamadı.
    #[error("{path} okunamadı: {source}")]
    Read {
        /// Dosya.
        path: PathBuf,
        /// Neden.
        source: io::Error,
    },
    /// Dosya yazılamadı.
    #[error("{path} yazılamadı: {source}")]
    Write {
        /// Dosya.
        path: PathBuf,
        /// Neden.
        source: io::Error,
    },
}

/// Dosya ilk kez oluşturulurken başına yazılan açıklama.
const HEADER: &str = "\
# Walleteria arayüz ayarları. Ayarlar ekranı bu dosyayı yazar; elle de düzenlenebilir.
#
#   tema  \"acik\", \"koyu\" ya da \"sistem\" (işletim sisteminin açık/koyu ayarını izler).
";

const THEME_KEY: &str = "tema";

/// Ayarlar metnini okur. Boş metin ya da eksik anahtar varsayılan değerdir.
///
/// ```
/// use cuzdan_gui::settings::{ThemeChoice, parse};
///
/// assert_eq!(parse("tema = \"koyu\"").unwrap().theme, ThemeChoice::Dark);
/// assert_eq!(parse("").unwrap().theme, ThemeChoice::System);
/// ```
pub fn parse(text: &str) -> Result<UiSettings, SettingsError> {
    let document: DocumentMut = text.parse()?;
    let theme = match document.get(THEME_KEY) {
        None => ThemeChoice::default(),
        // [OGREN] `Item::as_str`: değer bir dizgiyse `Some(&str)`, değilse (sayı, tablo) `None`.
        // İkisini aynı hata ile karşılıyoruz: `tema = 1` de `tema = "mor"` de bilinmeyen tema.
        Some(item) => {
            let key = item.as_str().unwrap_or_default();
            ThemeChoice::from_key(key)
                .ok_or_else(|| SettingsError::UnknownTheme(item.to_string().trim().to_string()))?
        }
    };
    Ok(UiSettings { theme })
}

/// `text`'teki temayı `choice` yapar; yorumlar, boş satırlar ve öteki anahtarlar olduğu gibi kalır.
/// Metin boşsa açıklama başlığıyla yeni bir dosya metni üretir.
pub fn with_theme(text: &str, choice: ThemeChoice) -> Result<String, SettingsError> {
    let source = if text.trim().is_empty() {
        format!("{HEADER}\n")
    } else {
        text.to_string()
    };
    let mut document: DocumentMut = source.parse()?;
    // [DIKKAT] `document[THEME_KEY] = value(..)` anahtar varsa yalnızca DEĞERİ değiştirir ama
    // değerin satır sonu yorumunu (`tema = "koyu"  # gece`) siler: yeni değer yeni süslemeyle gelir.
    // Varsa eski değerin süslemesini (decor) yeni değere taşıyoruz (M18a'daki `set_limit` gibi).
    let mut new_value = value(choice.key());
    if let Some(old) = document.get(THEME_KEY).and_then(|item| item.as_value())
        && let Some(fresh) = new_value.as_value_mut()
    {
        *fresh.decor_mut() = old.decor().clone();
    }
    // [DIKKAT] Hiç anahtarı olmayan bir dosyada (yalnızca yorum) yorumlar belgenin SONUNDADIR
    // (`trailing`); yeni anahtar onların ÖNÜNE yazılırdı. Yorumu anahtarın önekine taşıyoruz
    // (`budget_file`'daki ilk blokla aynı durum, M18a).
    let carried = if document.as_table().is_empty() {
        let comment = document.trailing().as_str().unwrap_or_default().to_string();
        document.set_trailing("");
        Some(comment)
    } else {
        None
    };
    document[THEME_KEY] = new_value;
    if let Some(comment) = carried
        && let Some(mut key) = document.as_table_mut().key_mut(THEME_KEY)
    {
        key.leaf_decor_mut().set_prefix(comment);
    }
    Ok(document.to_string())
}

/// `path`'teki ayarları okur; dosya yoksa varsayılanlar.
pub fn load(path: &Path) -> Result<UiSettings, SettingsError> {
    let text = files::read_or_empty(path).map_err(|source| SettingsError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    parse(&text)
}

/// Temayı `path`'e yazar (dosya yoksa oluşturur), dosyanın şimdiki metnini koruyarak.
pub fn save_theme(path: &Path, choice: ThemeChoice) -> Result<(), SettingsError> {
    let text = files::read_or_empty(path).map_err(|source| SettingsError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let edited = with_theme(&text, choice)?;
    files::replace_file(path, &edited).map_err(|source| SettingsError::Write {
        path: path.to_path_buf(),
        source,
    })?;
    tracing::info!(path = %path.display(), theme = choice.key(), "tema kaydedildi");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_round_trips_through_the_file() {
        for choice in ThemeChoice::ALL {
            let text = with_theme("", choice).unwrap();
            assert_eq!(parse(&text).unwrap().theme, choice, "{text}");
        }
    }

    #[test]
    fn a_new_file_starts_with_the_explanation() {
        let text = with_theme("", ThemeChoice::Dark).unwrap();
        assert!(text.starts_with("# Walleteria arayüz ayarları."), "{text}");
        assert!(text.ends_with("tema = \"koyu\"\n"), "{text}");
    }

    #[test]
    fn a_comment_only_file_keeps_its_comment_above_the_new_key() {
        let edited = with_theme("# yalnızca not\n", ThemeChoice::Light).unwrap();
        assert_eq!(edited, "# yalnızca not\ntema = \"acik\"\n");
    }

    #[test]
    fn changing_the_theme_keeps_comments_and_other_keys() {
        let text = "# benim notum\n\ntema = \"acik\"  # gündüz\nbaska = 1\n";
        let edited = with_theme(text, ThemeChoice::Dark).unwrap();
        assert_eq!(
            edited,
            "# benim notum\n\ntema = \"koyu\"  # gündüz\nbaska = 1\n"
        );
    }

    #[test]
    fn unknown_or_non_text_themes_are_refused() {
        assert!(matches!(
            parse("tema = \"mor\""),
            Err(SettingsError::UnknownTheme(name)) if name == "\"mor\""
        ));
        assert!(matches!(
            parse("tema = 1"),
            Err(SettingsError::UnknownTheme(_))
        ));
        assert!(matches!(parse("tema = "), Err(SettingsError::Toml(_))));
    }

    #[test]
    fn system_follows_the_operating_system() {
        assert!(!ThemeChoice::Light.is_dark(true));
        assert!(ThemeChoice::Dark.is_dark(false));
        assert!(ThemeChoice::System.is_dark(true));
        assert!(!ThemeChoice::System.is_dark(false));
    }

    #[test]
    fn saving_creates_the_file_and_loading_reads_it_back() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("arayuz.toml");
        assert_eq!(load(&path).unwrap(), UiSettings::default());
        save_theme(&path, ThemeChoice::Light).unwrap();
        assert_eq!(load(&path).unwrap().theme, ThemeChoice::Light);
    }
}
