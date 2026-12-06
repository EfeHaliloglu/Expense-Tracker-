//! İşlerin ve servisin testleri: sahte bildirici, sahte kur sağlayıcı, bellek deposu.
//!
//! Ağ yok. Zamanlama gerçek ama milisaniyelik (birkaç yüz ms); sanal saat kullanılmıyor çünkü
//! depo erişimi `spawn_blocking` ile gerçek iş parçacıklarında çalışıyor.

#![allow(clippy::unwrap_used)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use cuzdan_core::alerts::BudgetAlert;
use cuzdan_core::budget::{Budget, BudgetLevel};
use cuzdan_core::category::Category;
use cuzdan_core::currency::{Currency, DailyRate};
use cuzdan_core::money::Money;
use cuzdan_core::repository::{InMemoryRepository, RateStore, TransactionRepository};
use cuzdan_core::transaction::Transaction;
use cuzdan_worker::jobs::{
    Delivery, SharedRepo, check_budget, deliver_alert, dispatch_alerts, refresh_rates,
};
use cuzdan_worker::notify::{Notifier, NotifyError};
use cuzdan_worker::retry::RetryPolicy;
use cuzdan_worker::tcmb::{RateError, RateProvider};
use cuzdan_worker::{ServiceConfig, run_service};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

// ---- Sahte (fake) bağımlılıklar ----------------------------------------------------------

/// Gönderilen mesajları kaydeder; istenirse ilk N çağrıda hata verir.
#[derive(Clone, Default)]
struct RecordingNotifier {
    sent: Arc<Mutex<Vec<String>>>,
    failures: Arc<Mutex<VecDeque<NotifyError>>>,
}

impl RecordingNotifier {
    fn failing(failures: Vec<NotifyError>) -> RecordingNotifier {
        RecordingNotifier {
            sent: Arc::default(),
            failures: Arc::new(Mutex::new(failures.into())),
        }
    }

    fn sent(&self) -> Vec<String> {
        self.sent.lock().unwrap().clone()
    }
}

impl Notifier for RecordingNotifier {
    async fn send(&self, text: &str) -> Result<(), NotifyError> {
        // Kilit `await` boyunca tutulmuyor: bu fonksiyonda hiç `await` yok.
        if let Some(error) = self.failures.lock().unwrap().pop_front() {
            return Err(error);
        }
        self.sent.lock().unwrap().push(text.to_string());
        Ok(())
    }
}

/// Sabit kurlar döndürür ve kaç kez çağrıldığını sayar.
#[derive(Clone)]
struct FakeProvider {
    result: Arc<Mutex<Result<Vec<DailyRate>, String>>>,
    calls: Arc<Mutex<u32>>,
}

impl FakeProvider {
    fn with_rates() -> FakeProvider {
        let day = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
        let rate = DailyRate::new(day, Currency::Usd, "34.1856".parse().unwrap()).unwrap();
        FakeProvider {
            result: Arc::new(Mutex::new(Ok(vec![rate]))),
            calls: Arc::default(),
        }
    }

    fn failing() -> FakeProvider {
        FakeProvider {
            result: Arc::new(Mutex::new(Err("kur servisi kapalı".to_string()))),
            calls: Arc::default(),
        }
    }

    fn calls(&self) -> u32 {
        *self.calls.lock().unwrap()
    }
}

impl RateProvider for FakeProvider {
    async fn fetch(&self, _cancel: &CancellationToken) -> Result<Vec<DailyRate>, RateError> {
        *self.calls.lock().unwrap() += 1;
        self.result
            .lock()
            .unwrap()
            .clone()
            .map_err(RateError::Network)
    }
}

// ---- Yardımcılar -------------------------------------------------------------------------

fn fast_policy() -> RetryPolicy {
    RetryPolicy {
        max_attempts: 3,
        initial_delay: Duration::from_millis(1),
        max_delay: Duration::from_millis(2),
    }
}

fn budget() -> Budget {
    Budget::from_toml_str("[[limit]]\nkategori = \"Market\"\naylik = \"1.000,00\"\n").unwrap()
}

/// Kasım 2026'da `kurus` kuruş Market gideri olan bir depo (limit 1.000,00: 85.000 = %85 → uyarı).
fn repo_with_market_spending(kurus: i64) -> InMemoryRepository {
    let mut repo = InMemoryRepository::new();
    repo.save_many(&[Transaction::new(
        0,
        NaiveDate::from_ymd_opt(2026, 11, 5).unwrap(),
        "MARKET ALISVERISI".to_string(),
        Money::from_kurus(-kurus),
        Some(Category::new("Market").unwrap()),
    )])
    .unwrap();
    repo
}

fn shared<R>(repo: R) -> SharedRepo<R> {
    Arc::new(Mutex::new(repo))
}

/// Mevcut bütçe durumundan üretilen uyarılar (kanal üzerinden).
async fn current_alerts(repo: &SharedRepo<InMemoryRepository>) -> Vec<BudgetAlert> {
    let (tx, mut rx) = mpsc::channel(16);
    check_budget(repo, &Arc::new(budget()), &tx).await.unwrap();
    drop(tx);
    let mut found = Vec::new();
    while let Some(alert) = rx.recv().await {
        found.push(alert);
    }
    found
}

// ---- Bütçe denetimi ----------------------------------------------------------------------

#[tokio::test]
async fn budget_check_emits_alerts_only_for_warning_or_worse() {
    let normal = shared(repo_with_market_spending(10_000)); // %10
    assert!(current_alerts(&normal).await.is_empty());

    let warning = shared(repo_with_market_spending(85_000)); // %85
    let alerts = current_alerts(&warning).await;
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].level, BudgetLevel::Warning);

    let exceeded = shared(repo_with_market_spending(120_000)); // %120
    assert_eq!(
        current_alerts(&exceeded).await[0].level,
        BudgetLevel::Exceeded
    );
}

#[tokio::test]
async fn budget_check_on_an_empty_database_is_quiet() {
    let empty = shared(InMemoryRepository::new());
    assert!(current_alerts(&empty).await.is_empty());
}

#[tokio::test]
async fn a_full_channel_applies_backpressure_instead_of_dropping() {
    let repo = shared(repo_with_market_spending(85_000));
    let (tx, mut rx) = mpsc::channel(1);
    // Kapasite 1: iki turdaki iki uyarıdan ikincisi, biri okunana kadar BEKLER.
    check_budget(&repo, &Arc::new(budget()), &tx).await.unwrap();
    let second = tokio::spawn({
        let (repo, tx) = (Arc::clone(&repo), tx.clone());
        async move { check_budget(&repo, &Arc::new(budget()), &tx).await }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!second.is_finished(), "kanal doluyken üretici beklemeli");

    rx.recv().await.unwrap();
    assert_eq!(second.await.unwrap().unwrap(), 1);
}

// ---- Teslim: çift gönderim, yeniden deneme, geri alma ------------------------------------

#[tokio::test]
async fn the_same_alert_is_delivered_only_once() {
    let repo = shared(repo_with_market_spending(85_000));
    let notifier = RecordingNotifier::default();
    let alert = current_alerts(&repo).await.remove(0);
    let cancel = CancellationToken::new();

    let first = deliver_alert(&repo, &notifier, &fast_policy(), &alert, &cancel)
        .await
        .unwrap();
    let second = deliver_alert(&repo, &notifier, &fast_policy(), &alert, &cancel)
        .await
        .unwrap();

    assert_eq!((first, second), (Delivery::Sent, Delivery::Duplicate));
    assert_eq!(notifier.sent().len(), 1);
    assert!(notifier.sent()[0].contains("Market"));
}

#[tokio::test]
async fn warning_and_later_exceeded_are_two_separate_notifications() {
    let repo = shared(repo_with_market_spending(85_000));
    let notifier = RecordingNotifier::default();
    let cancel = CancellationToken::new();

    let warning = current_alerts(&repo).await.remove(0);
    deliver_alert(&repo, &notifier, &fast_policy(), &warning, &cancel)
        .await
        .unwrap();

    // Harcama artıp limit aşılıyor.
    repo.lock()
        .unwrap()
        .save_many(&[Transaction::new(
            0,
            NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
            "BUYUK ALISVERIS".to_string(),
            Money::from_kurus(-40_000),
            Some(Category::new("Market").unwrap()),
        )])
        .unwrap();
    let exceeded = current_alerts(&repo).await.remove(0);
    assert_eq!(exceeded.level, BudgetLevel::Exceeded);
    deliver_alert(&repo, &notifier, &fast_policy(), &exceeded, &cancel)
        .await
        .unwrap();

    let sent = notifier.sent();
    assert_eq!(sent.len(), 2);
    assert!(
        sent[0].contains("uyarısı") && sent[1].contains("AŞILDI"),
        "{sent:?}"
    );

    // Her ikisi de bir daha gitmez.
    for alert in [&warning, &exceeded] {
        let again = deliver_alert(&repo, &notifier, &fast_policy(), alert, &cancel)
            .await
            .unwrap();
        assert_eq!(again, Delivery::Duplicate);
    }
}

#[tokio::test]
async fn transient_failures_are_retried_and_sent_exactly_once() {
    let repo = shared(repo_with_market_spending(85_000));
    let notifier = RecordingNotifier::failing(vec![
        NotifyError::Transient("503".into()),
        NotifyError::Transient("503".into()),
    ]);
    let alert = current_alerts(&repo).await.remove(0);

    let delivery = deliver_alert(
        &repo,
        &notifier,
        &fast_policy(),
        &alert,
        &CancellationToken::new(),
    )
    .await
    .unwrap();

    assert_eq!(delivery, Delivery::Sent);
    assert_eq!(notifier.sent().len(), 1);
}

#[tokio::test]
async fn a_failed_delivery_releases_the_claim_so_it_is_retried_later() {
    let repo = shared(repo_with_market_spending(85_000));
    let alert = current_alerts(&repo).await.remove(0);
    let cancel = CancellationToken::new();

    // Kalıcı hata: gönderilemedi, işaret geri alınmalı.
    let broken = RecordingNotifier::failing(vec![NotifyError::Permanent("401".into())]);
    let first = deliver_alert(&repo, &broken, &fast_policy(), &alert, &cancel)
        .await
        .unwrap();
    assert_eq!(first, Delivery::Failed);
    assert!(broken.sent().is_empty());

    // Sonraki tur (sorun giderildi): uyarı KAYBOLMADI, şimdi gider.
    let healthy = RecordingNotifier::default();
    let second = deliver_alert(&repo, &healthy, &fast_policy(), &alert, &cancel)
        .await
        .unwrap();
    assert_eq!(second, Delivery::Sent);
    assert_eq!(healthy.sent().len(), 1);
}

#[tokio::test]
async fn exhausted_retries_also_release_the_claim() {
    let repo = shared(repo_with_market_spending(85_000));
    let alert = current_alerts(&repo).await.remove(0);
    let always_failing = RecordingNotifier::failing(
        (0..10)
            .map(|_| NotifyError::Transient("ağ".into()))
            .collect(),
    );

    let delivery = deliver_alert(
        &repo,
        &always_failing,
        &fast_policy(),
        &alert,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(delivery, Delivery::Failed);

    let healthy = RecordingNotifier::default();
    let again = deliver_alert(
        &repo,
        &healthy,
        &fast_policy(),
        &alert,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(again, Delivery::Sent);
}

#[tokio::test]
async fn cancellation_during_backoff_releases_the_claim() {
    let repo = shared(repo_with_market_spending(85_000));
    let alert = current_alerts(&repo).await.remove(0);
    let slow = RetryPolicy {
        max_attempts: 5,
        initial_delay: Duration::from_secs(30),
        max_delay: Duration::from_secs(30),
    };
    let failing = RecordingNotifier::failing(
        (0..5)
            .map(|_| NotifyError::Transient("ağ".into()))
            .collect(),
    );
    let cancel = CancellationToken::new();
    let canceller = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        canceller.cancel();
    });

    let started = Instant::now();
    let delivery = deliver_alert(&repo, &failing, &slow, &alert, &cancel)
        .await
        .unwrap();

    assert_eq!(delivery, Delivery::Cancelled);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "iptal beklemeyi kesmeli"
    );

    // Yarıda kalan uyarı işaretli KALMADI: bir sonraki çalıştırmada gider.
    let healthy = RecordingNotifier::default();
    let next = deliver_alert(
        &repo,
        &healthy,
        &fast_policy(),
        &alert,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(next, Delivery::Sent);
}

#[tokio::test]
async fn the_dispatcher_drains_the_channel_and_dedupes_repeated_alerts() {
    let repo = shared(repo_with_market_spending(85_000));
    let notifier = Arc::new(RecordingNotifier::default());
    let (tx, rx) = mpsc::channel(16);

    // Bütçe denetimi 3 tur çalışıyor: aynı uyarı 3 kez kanala düşüyor.
    for _ in 0..3 {
        check_budget(&repo, &Arc::new(budget()), &tx).await.unwrap();
    }
    drop(tx); // gönderici bitti: dağıtıcı kuyruğu boşaltıp kendiliğinden durmalı
    dispatch_alerts(
        Arc::clone(&repo),
        Arc::clone(&notifier),
        fast_policy(),
        rx,
        CancellationToken::new(),
    )
    .await;

    assert_eq!(notifier.sent().len(), 1, "3 tur, tek bildirim");
}

// ---- Kur yenileme ------------------------------------------------------------------------

#[tokio::test]
async fn refresh_stores_the_provider_rates() {
    let repo = shared(InMemoryRepository::new());
    let provider = FakeProvider::with_rates();

    let written = refresh_rates(&repo, &provider, &CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(written, 1);
    assert_eq!(repo.lock().unwrap().load_rates().unwrap().len(), 1);
}

#[tokio::test]
async fn a_failing_provider_leaves_stored_rates_untouched() {
    let repo = shared(InMemoryRepository::new());
    refresh_rates(
        &repo,
        &FakeProvider::with_rates(),
        &CancellationToken::new(),
    )
    .await
    .unwrap();

    let result = refresh_rates(&repo, &FakeProvider::failing(), &CancellationToken::new()).await;

    assert!(result.is_err());
    assert_eq!(
        repo.lock().unwrap().load_rates().unwrap().len(),
        1,
        "eski kurlar korunur"
    );
}

// ---- Servis: zamanlama, tekrarsız bildirim, düzgün kapanış -------------------------------

fn quick_config() -> ServiceConfig {
    ServiceConfig {
        rates_every: Duration::from_millis(30),
        budget_every: Duration::from_millis(20),
        retry: fast_policy(),
        channel_capacity: 4,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn service_notifies_once_across_many_ticks_and_shuts_down_cleanly() {
    let notifier = RecordingNotifier::default();
    let provider = FakeProvider::with_rates();
    let cancel = CancellationToken::new();

    let service = tokio::spawn(run_service(
        repo_with_market_spending(85_000),
        provider.clone(),
        notifier.clone(),
        budget(),
        quick_config(),
        cancel.clone(),
    ));

    // İlk uyarı geliyor...
    let deadline = Instant::now() + Duration::from_secs(5);
    while notifier.sent().is_empty() {
        assert!(Instant::now() < deadline, "uyarı 5 sn içinde gelmedi");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // ...ve onlarca bütçe turu geçse de İKİNCİ bildirim gelmiyor.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(notifier.sent().len(), 1);
    // Kur döngüsü de periyodik çalıştı.
    assert!(
        provider.calls() >= 2,
        "kur döngüsü çalışmadı: {}",
        provider.calls()
    );

    // Ctrl+C eşdeğeri: servis hızla ve tamamen durmalı.
    let started = Instant::now();
    cancel.cancel();
    tokio::time::timeout(Duration::from_secs(5), service)
        .await
        .expect("servis 5 sn içinde kapanmalı")
        .expect("servis görevi çökmemeli");
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn service_survives_a_failing_rate_provider_and_a_failing_notifier() {
    let notifier = RecordingNotifier::failing(vec![NotifyError::Permanent("401".into())]);
    let provider = FakeProvider::failing();
    let cancel = CancellationToken::new();

    let service = tokio::spawn(run_service(
        repo_with_market_spending(85_000),
        provider.clone(),
        notifier.clone(),
        budget(),
        quick_config(),
        cancel.clone(),
    ));

    // İlk gönderim kalıcı hatayla başarısız oldu, işaret geri alındı; sonraki turda uyarı gider.
    let deadline = Instant::now() + Duration::from_secs(5);
    while notifier.sent().is_empty() {
        assert!(Instant::now() < deadline, "uyarı sonunda gönderilmeliydi");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(provider.calls() >= 1);

    cancel.cancel();
    tokio::time::timeout(Duration::from_secs(5), service)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(notifier.sent().len(), 1);
}
