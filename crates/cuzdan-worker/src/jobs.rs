//! Tek tek işler: kur yenileme, bütçe denetimi ve uyarı dağıtımı.
//!
//! Her iş bağımsız bir `async fn`'dir ve zamanlama/kapanış mantığından habersizdir
//! (`service` onları zamanlar). Böylece her biri sahte bir depo, sahte bir sağlayıcı ve sahte bir
//! bildirim kanalıyla tek başına test edilir.
//!
//! Teslim garantisi ve çift gönderimi önleme: docs/kararlar/0016-bildirim-teslim-garantisi.md

use std::sync::{Arc, Mutex};

use cuzdan_core::alerts::{AlertLog, BudgetAlert, collect_alerts};
use cuzdan_core::budget::Budget;
use cuzdan_core::error::RepositoryError;
use cuzdan_core::report::{build_report, latest_month};
use cuzdan_core::repository::{RateStore, TransactionRepository};
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::notify::Notifier;
use crate::retry::{RetryError, RetryPolicy, retry};
use crate::tcmb::{RateError, RateProvider};

/// Bir işin başarısızlık nedenleri.
#[derive(Debug, Error)]
pub enum JobError {
    #[error("depo hatası: {0}")]
    Repository(#[from] RepositoryError),
    #[error("kur servisi: {0}")]
    Rates(#[from] RateError),
    #[error("depo kilidi zehirlendi")]
    PoisonedLock,
    #[error("arka plan görevi tamamlanamadı")]
    TaskFailed,
    #[error("uyarı kanalı kapandı")]
    ChannelClosed,
}

/// Servisin paylaştığı depo: tek bağlantı, `Mutex` arkasında (ADR 0014 ile aynı gerekçe).
pub type SharedRepo<R> = Arc<Mutex<R>>;

/// Bloklayan depo işini tokio'nun bloklama havuzunda çalıştırır (bkz. `cuzdan-api::state`).
async fn with_repo<R, T, F>(repo: &SharedRepo<R>, work: F) -> Result<T, JobError>
where
    R: Send + 'static,
    T: Send + 'static,
    F: FnOnce(&mut R) -> Result<T, JobError> + Send + 'static,
{
    let repo = Arc::clone(repo);
    let joined = tokio::task::spawn_blocking(move || {
        let mut guard = repo.lock().map_err(|_| JobError::PoisonedLock)?;
        work(&mut guard)
    })
    .await;

    match joined {
        Ok(result) => result,
        Err(join_error) => {
            tracing::error!(%join_error, "bloklama görevi tamamlanamadı");
            Err(JobError::TaskFailed)
        }
    }
}

/// Sağlayıcıdan güncel kurları çekip depoya yazar. Yazılan kur sayısını döner.
///
/// Ağ çağrısı kilit TUTULMADAN yapılır: depo yalnızca sonuç yazılırken kilitlenir; yavaş bir
/// ağ isteği API'nin ve diğer işlerin depoya erişimini bloke etmez.
pub async fn refresh_rates<R, P>(
    repo: &SharedRepo<R>,
    provider: &P,
    cancel: &CancellationToken,
) -> Result<usize, JobError>
where
    R: RateStore + Send + 'static,
    P: RateProvider,
{
    let rates = provider.fetch(cancel).await?;
    let written = with_repo(repo, move |repo| Ok(repo.save_rates(&rates)?)).await?;
    tracing::info!(written, "kurlar güncellendi");
    Ok(written)
}

/// En son aydaki bütçe durumuna bakar ve uyarı/aşım olanları kanala yazar. Üretilen uyarı sayısı döner.
///
/// Burada "daha önce gönderildi mi" BİLİNMEZ ve sorulmaz: üretici her turda mevcut durumu
/// bildirir, tekrarı eleme tüketicinin (`dispatch_alerts`) işidir. Böylece denetim işi
/// durumsuzdur (stateless) ve yeniden başlatmada bile doğru çalışır.
pub async fn check_budget<R>(
    repo: &SharedRepo<R>,
    budget: &Arc<Budget>,
    alerts: &mpsc::Sender<BudgetAlert>,
) -> Result<usize, JobError>
where
    R: TransactionRepository + Send + 'static,
{
    let budget = Arc::clone(budget);
    let found = with_repo(repo, move |repo| {
        let Some(month) = latest_month(repo)? else {
            return Ok(Vec::new()); // veritabanı boş: uyarılacak bir şey yok
        };
        let report = build_report(repo, month)?;
        Ok(collect_alerts(month, &budget.evaluate(&report)))
    })
    .await?;

    let count = found.len();
    for alert in found {
        // Kanal DOLUYSA `send` bekler (geri basınç, backpressure): üretici tüketiciyi aşamaz.
        alerts
            .send(alert)
            .await
            .map_err(|_| JobError::ChannelClosed)?;
    }
    Ok(count)
}

/// Bir uyarının akıbeti (testler ve günlük için).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Sent,
    /// Zaten gönderilmişti; tekrar gönderilmedi.
    Duplicate,
    /// Gönderilemedi; işaret geri alındı, bir sonraki turda yeniden denenecek.
    Failed,
    /// Kapanış istendi; işaret geri alındı.
    Cancelled,
}

// [TASARIM] SIRA ÖNEMLİ: önce `claim` (kalıcı işaret), sonra gönder. Ters sırada (gönder, sonra
// işaretle) süreç ikisinin ARASINDA çökerse uyarı iki kez gider; bu sırayla ise gönderimden önce
// çökerse uyarı hiç gitmez. İki hata türünden birini seçmek zorundayız: gereksiz bir çift
// bildirim "gürültü", kaçan bir bütçe uyarısı ise uygulamanın amacını boşa çıkarır; ama kabul
// kriterimiz "aynı uyarı iki kez gitmesin". Çözüm: önce işaretle; gönderim kalıcı olarak
// başarısız olursa (ya da iptal edilirse) işareti GERİ AL. Böylece yalnızca "işaret ile gönderim
// arasında çökme" penceresinde bir uyarı kaybolabilir, o da bir sonraki ay/seviyede telafi olur.
// Ayrıntı ve alternatifler: ADR 0016.
/// Tek bir uyarıyı teslim eder: tekrar kontrolü, yeniden denemeli gönderim, başarısızlıkta geri alma.
pub async fn deliver_alert<R, N>(
    repo: &SharedRepo<R>,
    notifier: &N,
    policy: &RetryPolicy,
    alert: &BudgetAlert,
    cancel: &CancellationToken,
) -> Result<Delivery, JobError>
where
    R: AlertLog + Send + 'static,
    N: Notifier,
{
    let key = alert.key();
    let claim_key = key.clone();
    let first_time = with_repo(repo, move |repo| Ok(repo.claim(&claim_key)?)).await?;
    if !first_time {
        return Ok(Delivery::Duplicate);
    }

    let text = alert.message();
    let outcome = retry(policy, cancel, || notifier.send(&text)).await;

    let delivery = match &outcome {
        Ok(()) => return Ok(Delivery::Sent),
        Err(RetryError::Cancelled) => Delivery::Cancelled,
        Err(error) => {
            tracing::error!(%error, "bildirim gönderilemedi; sonraki turda yeniden denenecek");
            Delivery::Failed
        }
    };

    // Gönderilemeyen uyarının işaretini geri al ki kaybolmasın.
    with_repo(repo, move |repo| Ok(repo.release(&key)?)).await?;
    Ok(delivery)
}

/// Kanaldaki uyarıları teslim eder; kanal kapanınca ya da kapanış istenince biter.
///
/// Kapanış istenince SÜREN gönderim yarıda kesilmez (kendi zaman aşımı ve iptal duyarlı yeniden
/// denemesi var); yalnızca SIRADAKİ uyarı alınmaz. Teslim edilmemiş uyarılar işaretlenmediği
/// için bir sonraki çalıştırmada bütçe denetimi onları yeniden üretir: hiçbiri kaybolmaz.
pub async fn dispatch_alerts<R, N>(
    repo: SharedRepo<R>,
    notifier: Arc<N>,
    policy: RetryPolicy,
    mut alerts: mpsc::Receiver<BudgetAlert>,
    cancel: CancellationToken,
) where
    R: AlertLog + Send + 'static,
    N: Notifier,
{
    loop {
        // [OGREN] `select!` ile "yeni uyarı gelsin" ile "kapanış istensin"i yarıştırıyoruz.
        // `recv()` iptal güvenlidir (cancel-safe): `select!` onu bırakırsa mesaj kaybolmaz.
        let alert = tokio::select! {
            () = cancel.cancelled() => break,
            received = alerts.recv() => match received {
                Some(alert) => alert,
                None => break, // bütün göndericiler düştü: iş bitti
            },
        };

        match deliver_alert(&repo, notifier.as_ref(), &policy, &alert, &cancel).await {
            Ok(Delivery::Sent) => {
                tracing::info!(category = alert.category.name(), "bütçe uyarısı gönderildi")
            }
            Ok(Delivery::Duplicate) => tracing::debug!("uyarı daha önce gönderilmişti"),
            Ok(delivery) => tracing::warn!(?delivery, "uyarı teslim edilemedi"),
            Err(error) => tracing::error!(%error, "uyarı işlenemedi"),
        }
    }
    tracing::info!("uyarı dağıtıcısı durdu");
}
