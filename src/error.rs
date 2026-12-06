//! Kütüphanenin tipli hata enum'ları.
//!
//! Her hata, dış veriyle temas eden bir sınırı temsil eder: tutar metni (`MoneyParseError`),
//! baytları metne çevirme (`DecodeError`), biçim yapılandırması (`ConfigError`),
//! dosya genelindeki sorunlar (`ImportError`) ve tek bir satırdaki sorunlar (`RowError`).
//! Strateji ve gerekçe: docs/kararlar/0004-hata-yonetimi-stratejisi.md

use thiserror::Error;

// [OGREN] `thiserror` bir derive makrosudur: `#[error("...")]` satırından `Display`,
// ayrıca `std::error::Error` implementasyonunu üretir. Elle yazsaydık her enum için
// ~15 satır tekrar eden kod gerekirdi.
// [KIYAS] C#'ta `class MoneyParseException : Exception` yazıp mesajı kurucuda verirsin ve
// `catch` ile yakalarsın. Rust'ta hata bir değerdir: fonksiyon imzası `Result<T, E>` ile
// hatayı AÇIKÇA bildirir, `match` ile ele almak zorunda kalırsın; gizli fırlatma yoktur.
// [OGREN] Hata değerleri girdinin bir kopyasını (`String`) taşır, `&str` değil. Hata,
// girdiyi okuyan fonksiyondan çok daha uzun yaşayabilir (ekrana basılır, listede
// biriktirilir); `&str` tutsaydık girdiye bağlı kalır ve ömür (lifetime) parametresi gerekirdi.
/// `"1.234,56 TL"` gibi bir metin `Money`'ye çevrilemediğinde döner.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MoneyParseError {
    #[error("tutar boş")]
    Empty,
    #[error("geçersiz tutar biçimi: {0:?}")]
    InvalidFormat(String),
    #[error("kuruş kısmı en fazla 2 haneli olabilir: {0:?}")]
    TooManyDecimals(String),
    #[error("tutar çok büyük: {0:?}")]
    Overflow(String),
}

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

/// Geçersiz bir kategori adı verildiğinde döner.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CategoryError {
    #[error("kategori adı boş olamaz")]
    Empty,
}

/// `config/kurallar.toml` okunurken oluşan hatalar. `index`, dosyadaki kuralın 1'den başlayan sırasıdır.
// `Eq` türetilemez: `regex::Error` yalnızca `PartialEq` uygular (bkz. docs/ogrenme/M03, derleyici günlüğü).
#[derive(Debug, Clone, PartialEq, Error)]
pub enum RuleError {
    #[error("kural dosyası geçersiz: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("kural {index}: {source}")]
    InvalidCategory {
        index: usize,
        #[source]
        source: CategoryError,
    },
    #[error("kural {index} ('{category}'): iceren, baslar ya da regex alanlarından biri gerekli")]
    NoMatcher { index: usize, category: String },
    #[error(
        "kural {index} ('{category}'): iceren, baslar ve regex birlikte yazılamaz, yalnızca biri"
    )]
    MultipleMatchers { index: usize, category: String },
    #[error(
        "kural {index} ('{category}'): kalıp listesi boş ya da boş kalıp içeriyor (her şeyle eşleşirdi)"
    )]
    EmptyPattern { index: usize, category: String },
    #[error("kural {index} ('{category}'): regex geçersiz: {source}")]
    InvalidRegex {
        index: usize,
        category: String,
        #[source]
        source: regex::Error,
    },
}

/// `"2026-11"` biçiminde bir ay yazılamadığında döner.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("geçersiz ay: {0:?} (beklenen biçim: YYYY-AA, ör. 2026-11)")]
pub struct YearMonthError(pub String);

// [TASARIM] Depo hatası, belirli bir veritabanı kütüphanesinin hata tipini İÇERMEZ. Trait'i
// (port) tanımlayan kod `rusqlite`'ı bilmemeli: M07'de çekirdek crate'i IO bağımlılığından
// arındırırken bu karar bedavaya fayda sağlayacak. Adaptör kendi hatasını `Storage`'a metne
// çevirerek bağlar. Ayrıntı: docs/ogrenme/M04.
/// Bir `TransactionRepository` işleminin başarısızlık nedenleri.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RepositoryError {
    #[error("depolama hatası: {0}")]
    Storage(String),
    #[error("kayıtlı veri bozuk: {0}")]
    CorruptRecord(String),
    #[error(
        "veritabanı şeması ({found}) bu program sürümünün bildiğinden ({supported}) yeni; programı güncelleyin"
    )]
    SchemaTooNew { found: u32, supported: u32 },
}

/// `config/butce.toml` okunurken oluşan hatalar. `index`, dosyadaki limitin 1'den başlayan sırasıdır.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BudgetError {
    #[error("bütçe dosyası geçersiz: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("limit {index}: {source}")]
    InvalidCategory {
        index: usize,
        #[source]
        source: CategoryError,
    },
    #[error("limit {index} ('{category}'): aylık limit sıfırdan büyük olmalı")]
    NonPositiveLimit { index: usize, category: String },
    #[error("'{category}' kategorisi için birden çok limit tanımlı")]
    DuplicateCategory { category: String },
}
