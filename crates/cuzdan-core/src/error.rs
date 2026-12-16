//! Çekirdeğin hata tipleri: tutar, kategori, kural, ay ve bütçe doğrulaması.
//!
//! Burada yalnızca ALAN kuralları ihlal edildiğinde oluşan hatalar var; dosya biçimi (CSV, Excel,
//! kodlama) hataları `cuzdan-import` crate'indedir. Depo hatası (`RepositoryError`) `repository`
//! modülündedir. Strateji ve gerekçe: docs/kararlar/0004-hata-yonetimi-stratejisi.md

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
    /// Düzenlenecek metin TOML olarak okunamadı (M18a, `budget_file`).
    #[error("bütçe dosyası düzenlenemedi: {0}")]
    Edit(#[from] toml_edit::TomlError),
    /// `limit` anahtarı var ama `[[limit]]` blokları değil (ör. `limit = [{ .. }]` satır içi dizi).
    #[error("bütçe dosyasında `limit` [[limit]] blokları biçiminde değil; dosyayı elle düzenleyin")]
    UnsupportedLayout,
}

/// Para birimi ve kur işlemlerinin hataları.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CurrencyError {
    /// Farklı para birimleri toplanmaya çalışıldı (`12,00 USD + 5,00 EUR`).
    #[error("farklı para birimleri toplanamaz: {left} ve {right}")]
    Mismatch { left: String, right: String },
    #[error("tutar taştı (çok büyük)")]
    Overflow,
    /// Bu para birimi için, işlem gününden önceki izin verilen sürede hiç kur yok.
    #[error(
        "{currency} için {date} tarihinde kullanılabilir kur yok; önce `cuzdan kur guncelle` çalıştırın"
    )]
    NoRate { currency: String, date: String },
    #[error("geçersiz kur: {0:?}")]
    InvalidRate(String),
    /// TL'nin kendisi için kur tanımlanamaz (taban para birimi).
    #[error("TRY taban para birimidir, kuru olamaz")]
    BaseCurrencyRate,
}

/// `"USD"` gibi bir metin bilinen bir para birimine çevrilemedi.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("bilinmeyen para birimi: {0:?} (desteklenenler: TRY, USD, EUR, GBP)")]
pub struct CurrencyParseError(pub String);
