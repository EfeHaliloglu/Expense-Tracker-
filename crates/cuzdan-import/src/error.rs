//! İçe aktarma hataları: kodlama, biçim yapılandırması, dosya ve satır hataları.
//!
//! Her hata, dış veriyle temas eden bir sınırı temsil eder: baytları metne çevirme
//! (`DecodeError`), biçim yapılandırması (`ConfigError`), dosya genelindeki sorunlar
//! (`ImportError`) ve tek bir satırdaki sorunlar (`RowError`). Tutar metni hatası
//! (`MoneyParseError`) alan kuralı olduğu için `cuzdan-core` içindedir.
//! Strateji ve gerekçe: docs/kararlar/0004-hata-yonetimi-stratejisi.md

use cuzdan_core::error::MoneyParseError;
use thiserror::Error;

/// Baytlar seçilen karakter kodlamasıyla metne çevrilemediğinde döner.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("dosya {encoding_name} olarak okunamadı: geçersiz bayt dizisi var")]
pub struct DecodeError {
    /// Denenen kodlamanın adı (`utf-8`, `windows-1254`).
    pub encoding_name: &'static str,
}

/// `config/bicimler.toml` okunurken ya da parser kurulurken oluşan hatalar.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    // [OGREN] `#[from]` hem `From<toml::de::Error> for ConfigError` implementasyonunu
    // üretir hem de iç hatayı `source()` olarak bağlar. Böylece `?` operatörü
    // `toml::de::Error`'u otomatik olarak `ConfigError::Toml`'a çevirir.
    #[error("biçim dosyası geçersiz: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("'{name}' adlı biçim yok; tanımlı biçimler: {available}")]
    UnknownFormat { name: String, available: String },
    #[error("ayırıcı tek bir ASCII karakter olmalı (tırnak ve satır sonu olamaz): {0:?}")]
    InvalidDelimiter(char),
    #[error("'{0}' adı birden çok biçimde kullanılmış; biçim adları benzersiz olmalı")]
    DuplicateFormat(String),
}

/// Tüm dosyayı işlenemez kılan hatalar. Tek bir satırın hatası bunun içine girmez;
/// onlar `RowError` olarak toplanır.
#[derive(Debug, Error)]
pub enum ImportError {
    #[error("başlık satırı okunamadı: {0}")]
    Header(#[from] csv::Error),
    #[error("başlık satırında '{0}' sütunu yok")]
    MissingColumn(String),
    #[error("dosya okunamadı: {0}")]
    Decode(#[from] DecodeError),
    // [TASARIM] `calamine::Error` yerine `String`: hata tipimiz bir üçüncü parti crate'in
    // tipine bağlanmasın (`RepositoryError::Storage` ile aynı gerekçe, ADR 0008).
    #[error("Excel dosyası okunamadı: {0}")]
    Spreadsheet(String),
    #[error("Excel dosyasında '{wanted}' sayfası yok; dosyadaki sayfalar: {available}")]
    MissingSheet { wanted: String, available: String },
    #[error("sayfa boş: başlık satırı bulunamadı")]
    EmptySheet,
}

/// Tek bir satırın neden işlenemediği.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RowErrorKind {
    #[error("'{column}' sütunu bu satırda yok")]
    MissingField { column: String },
    #[error("tarih okunamadı: {value:?} (beklenen biçim: {format})")]
    InvalidDate { value: String, format: String },
    #[error("açıklama boş")]
    EmptyDescription,
    #[error("tutar okunamadı: {0}")]
    InvalidAmount(#[from] MoneyParseError),
    #[error("hem borç hem alacak sütunu dolu")]
    BothDebitAndCredit,
    #[error("ne borç ne alacak sütunu dolu")]
    NoAmount,
    #[error("CSV satırı bozuk: {0}")]
    Malformed(String),
}

/// Hatalı bir satır: dosyadaki fiziksel satır numarası (başlık = 1) ve neden.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("satır {line}: {kind}")]
pub struct RowError {
    pub line: u64,
    pub kind: RowErrorKind,
}
