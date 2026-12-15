//! Walleteria kütüphanesi: alan modeli (domain model) ve saf hesaplamalar.
//!
//! IO (dosya, ağ, veritabanı) içermez. `main.rs` bu kütüphaneyi kullanan ince bir kabuktur.
//! Bu ayrım sayesinde buradaki her şey terminal ya da dosya olmadan test edilebilir.

pub mod budget;
pub mod category;
pub mod demo;
pub mod encoding;
pub mod error;
pub mod excel;
pub mod fingerprint;
pub mod format;
pub mod money;
pub mod month;
pub mod normalize;
pub mod parser;
pub mod percent;
pub mod registry;
pub mod render;
pub mod report;
pub mod repository;
pub mod rules;
pub mod sqlite;
pub mod summary;
pub mod transaction;
