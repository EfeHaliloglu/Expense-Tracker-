//! Walleteria arka plan işleri: kur çekme, bütçe uyarısı denetimi ve bildirim gönderme.
//!
//! Uzun süre çalışan bir servis: zamanlanmış görevler (`service`), tek tek işler (`jobs`), aralarında
//! `mpsc` kanalı, bildirim adaptörleri (`notify`), dış kur servisi (`tcmb`) ve yeniden deneme
//! (`retry`). Çekirdeği (core) bilir, çekirdek bunu bilmez; dış servisler port'ların arkasında durur.

pub mod jobs;
pub mod notify;
pub mod retry;
pub mod service;
pub mod tcmb;

pub use notify::{AnyNotifier, LogNotifier, Notifier, TelegramNotifier};
pub use service::{ServiceConfig, fetch_rates_blocking, run_service, run_service_blocking};
pub use tcmb::{RateProvider, TcmbClient};
