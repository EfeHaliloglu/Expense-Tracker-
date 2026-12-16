//! Walleteria masaüstü arayüzü (iced).
//!
//! Mimarideki yeri: `cuzdan-tui` ile aynı katmanda, çekirdeğe yalnızca port'lar üzerinden bağlanan
//! bir adaptör. Elm mimarisi dört modüle bölünmüştür: `state` (durum + saf `update`), `view`
//! (çizim), `data` (depodan saf yükleme), `app` (iced ve arka plan görevleri). Tasarım:
//! `docs/tasarim/`, teknoloji kararı: ADR 0018, veritabanı erişimi: ADR 0019.

mod app;
pub mod budget;
pub mod chart;
pub mod commands;
pub mod data;
pub mod edit;
pub mod files;
pub mod format;
pub mod icon;
pub mod import;
pub mod inbox;
mod plot;
pub mod rates;
pub mod settings;
pub mod state;
pub mod table;
pub mod theme;
mod view;

pub use app::{GuiConfig, GuiError, Store, run, show_startup_error};
