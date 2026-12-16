//! Walleteria çekirdeği (core): alan modeli, saf hesaplamalar ve port'lar.
//!
//! Bu crate'te IO YOKTUR: dosya, ağ, veritabanı, terminal. Para, işlem, kategori, kural,
//! rapor, bütçe ve depo SÖZLEŞMESİ (`repository::TransactionRepository`) burada yaşar;
//! gerçekleştirmeleri (SQLite, CSV, Excel) kenar crate'lerdedir. Bağımlılık oku hep içe
//! doğrudur: kenarlar çekirdeği bilir, çekirdek kenarları bilmez (ADR 0012).

pub mod alerts;
pub mod budget;
pub mod budget_file;
pub mod category;
pub mod currency;
pub mod demo;
pub mod error;
pub mod fingerprint;
pub mod money;
pub mod month;
pub mod normalize;
pub mod percent;
pub mod report;
pub mod repository;
pub mod rules;
pub mod summary;
pub mod transaction;

// [OGREN] `pub use`: bir öğeyi başka bir yoldan da erişilebilir kılar (re-export). Kullanıcı
// `crate::money::Money` yerine `crate::Money` yazabilir; iç modül yapısı
// değişse bile bu kısa yol sabit kalır. En sık kullanılan dört tipi burada öne çıkarıyoruz.
// [KIYAS] C#'ta bir ad alanını (namespace) başka bir ad alanından "yeniden dışa açmak" yoktur;
// en yakını `global using` ya da tipi sarmalayan bir köprü sınıftır. Rust'ta tek satırdır.
pub use category::Category;
pub use money::Money;
pub use month::YearMonth;
pub use transaction::Transaction;
