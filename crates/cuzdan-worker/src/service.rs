//! Servis: işleri zamanlar, birbirine bağlar ve Ctrl+C ile düzgün kapatır.
//!
//! Üç görev yaşar: kur yenileme döngüsü, bütçe denetim döngüsü ve uyarı dağıtıcısı. Denetim
//! döngüsü ile dağıtıcı bir `mpsc` kanalıyla konuşur (üretici/tüketici); hepsi tek bir
//! `CancellationToken`'a bağlıdır.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cuzdan_core::alerts::{AlertLog, BudgetAlert};
use cuzdan_core::budget::Budget;
use cuzdan_core::repository::{RateStore, TransactionRepository};
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio::time::{MissedTickBehavior, interval};
use tokio_util::sync::CancellationToken;

use crate::jobs::{SharedRepo, check_budget, dispatch_alerts, refresh_rates};
use crate::notify::Notifier;
use crate::retry::RetryPolicy;
use crate::tcmb::RateProvider;

/// Servis ayarları.
#[derive(Debug, Clone, Copy)]
pub struct ServiceConfig {
    /// Kurların ne sıklıkla yenileneceği (TCMB günde bir yayımlar).
    pub rates_every: Duration,
    /// Bütçenin ne sıklıkla denetleneceği.
    pub budget_every: Duration,
    /// Bildirim gönderirken yeniden deneme.
    pub retry: RetryPolicy,
    /// Uyarı kanalının kapasitesi (dolunca üretici bekler).
    pub channel_capacity: usize,
}

impl Default for ServiceConfig {
    fn default() -> ServiceConfig {
        ServiceConfig {
            rates_every: Duration::from_secs(24 * 60 * 60),
            budget_every: Duration::from_secs(60 * 60),
            retry: RetryPolicy::default(),
            channel_capacity: 32,
        }
    }
}

// [OGREN] `interval(süre)` her `süre`de bir "tik" üretir; İLK tik HEMEN gelir, yani iş servis
// açılır açılmaz bir kez çalışır, sonra periyodik olur. `MissedTickBehavior::Delay`: bir iş
// beklenenden uzun sürerse kaçan tikleri art arda yetiştirmeye çalışma, sonrakini bir periyot
// sonraya kaydır (varsayılan `Burst` olsaydı uzun bir ağ kesintisinden sonra istekler arka
// arkaya patlardı).
// [OGREN] `JoinSet`, yaşatılan görevlerin (`tokio::spawn`) toplu yönetimidir: `join_next()`
// biri bitince sonucunu verir. Görevleri kendi başımıza `spawn` edip `JoinHandle`'ları bırakırsak
// panik eden bir görev sessizce kaybolur; `JoinSet` ile her sonucu görür ve günlüğe yazarız.
/// Servisi `cancel` istenene kadar çalıştırır; kapanırken görevlerin bitmesini bekler.
pub async fn run_service<R, P, N>(
    repo: R,
    provider: P,
    notifier: N,
    budget: Budget,
    config: ServiceConfig,
    cancel: CancellationToken,
) where
    R: TransactionRepository + RateStore + AlertLog + Send + 'static,
    P: RateProvider + 'static,
    N: Notifier + 'static,
{
    let repo: SharedRepo<R> = Arc::new(Mutex::new(repo));
    let provider = Arc::new(provider);
    let notifier = Arc::new(notifier);
    let budget = Arc::new(budget);
    let (alert_tx, alert_rx) = mpsc::channel::<BudgetAlert>(config.channel_capacity.max(1));

    let mut tasks = JoinSet::new();

    tasks.spawn(dispatch_alerts(
        Arc::clone(&repo),
        notifier,
        config.retry,
        alert_rx,
        cancel.clone(),
    ));

    {
        let (repo, cancel) = (Arc::clone(&repo), cancel.clone());
        tasks.spawn(async move {
            let mut ticker = interval(config.rates_every);
            ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    () = cancel.cancelled() => break,
                    _ = ticker.tick() => {}
                }
                if let Err(error) = refresh_rates(&repo, provider.as_ref(), &cancel).await {
                    // Kur çekilemezse servis çökmez; bir sonraki tikte yeniden denenir.
                    tracing::warn!(%error, "kurlar güncellenemedi");
                }
            }
            tracing::info!("kur döngüsü durdu");
        });
    }

    {
        let cancel = cancel.clone();
        // `alert_tx` bu göreve TAŞINIR (move): görev bitince düşer, kanal kapanır ve dağıtıcı
        // da kendiliğinden sona erer.
        tasks.spawn(async move {
            let mut ticker = interval(config.budget_every);
            ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    () = cancel.cancelled() => break,
                    _ = ticker.tick() => {}
                }
                match check_budget(&repo, &budget, &alert_tx).await {
                    Ok(count) => tracing::debug!(count, "bütçe denetlendi"),
                    Err(error) => tracing::warn!(%error, "bütçe denetlenemedi"),
                }
            }
            tracing::info!("bütçe döngüsü durdu");
        });
    }

    while let Some(result) = tasks.join_next().await {
        if let Err(join_error) = result {
            tracing::error!(%join_error, "bir arka plan görevi çöktü");
        }
    }
    tracing::info!("servis durdu");
}

/// Tokio çalışma zamanını kurar, Ctrl+C'yi dinler ve `run_service`'i bitene kadar çalıştırır.
/// Program senkron kaldığı için CLI doğrudan bunu çağırır (bkz. `cuzdan-api::serve_blocking`).
pub fn run_service_blocking<R, P, N>(
    repo: R,
    provider: P,
    notifier: N,
    budget: Budget,
    config: ServiceConfig,
) -> io::Result<()>
where
    R: TransactionRepository + RateStore + AlertLog + Send + 'static,
    P: RateProvider + 'static,
    N: Notifier + 'static,
{
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    runtime.block_on(async move {
        let cancel = CancellationToken::new();

        let on_signal = cancel.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                tracing::info!("Ctrl+C alındı, servis kapanıyor");
                on_signal.cancel();
            }
        });

        run_service(repo, provider, notifier, budget, config, cancel).await;
    });
    Ok(())
}

/// Tek seferlik kur çekme (CLI `kur guncelle`): küçük bir çalışma zamanı kurar, bitirir, kapatır.
pub fn fetch_rates_blocking<P: RateProvider>(
    provider: &P,
) -> Result<Vec<cuzdan_core::currency::DailyRate>, crate::tcmb::RateError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| crate::tcmb::RateError::Network(error.to_string()))?;
    runtime.block_on(provider.fetch(&CancellationToken::new()))
}
