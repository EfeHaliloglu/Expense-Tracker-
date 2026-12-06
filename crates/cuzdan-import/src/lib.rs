//! Ekstre içe aktarma (import): baytları `Transaction` listesine çeviren kenar crate.
//!
//! CSV ve Excel parser'ları, biçim yapılandırması (`config/bicimler.toml`), kodlama çözme ve
//! otomatik biçim algılama burada. Çekirdek (`cuzdan-core`) dosya biçimlerini bilmez; bu crate
//! çekirdeğin alan tiplerini (`Money`, `Transaction`) üretir. Dosyayı AÇMAK yine çağıranın işi.

pub mod encoding;
pub mod error;
pub mod excel;
pub mod format;
pub mod parser;
pub mod registry;
