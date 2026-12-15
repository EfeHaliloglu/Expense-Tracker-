//! Walleteria terminal arayüzü (TUI): Elm mimarisiyle yazılmış etkileşimli uygulama.
//!
//! Dört modül, tek yönlü veri akışı: `state` (durum + saf `update`) ← `app` (olay döngüsü,
//! yan etkilerin yürütülmesi) → `view` (durumu çizen `render`). Terminale yalnızca `terminal`
//! ve `app` dokunur; `state` ve `view` testte gerçek terminal olmadan çalışır.

pub mod app;
pub mod state;
pub mod terminal;
pub mod view;

pub use app::{TuiConfig, TuiError, run};
