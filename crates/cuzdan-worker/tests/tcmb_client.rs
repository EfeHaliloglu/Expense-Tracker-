//! TCMB istemcisinin testleri: gerçek ağ YOK, `wiremock` ile yerel sahte HTTP sunucusu.
//!
//! Sunucu rastgele boş bir portta açılır; istemci `with_url` ile oraya yönlendirilir. Böylece
//! 500/404/yavaş yanıt gibi gerçek hayatta nadir görülen durumlar kontrollü biçimde üretilir.
//! Gerçek ağ çağrısında sanal saat (`start_paused`) kullanılmaz: gerçek soket IO'su ile uyumsuzdur,
//! bu yüzden bekleme süreleri milisaniyelik tutulur.

#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use chrono::NaiveDate;
use cuzdan_core::currency::Currency;
use cuzdan_worker::retry::RetryPolicy;
use cuzdan_worker::tcmb::{RateError, RateProvider, TcmbClient};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const BULLETIN: &str = include_str!("../../../tests/fixtures/tcmb_bulletin.xml");

fn fast_policy() -> RetryPolicy {
    RetryPolicy {
        max_attempts: 3,
        initial_delay: Duration::from_millis(10),
        max_delay: Duration::from_millis(20),
    }
}

fn client(server: &MockServer, policy: RetryPolicy) -> TcmbClient {
    TcmbClient::with_url(
        format!("{}/kurlar/today.xml", server.uri()),
        policy,
        Duration::from_millis(500),
    )
    .unwrap()
}

fn ok_bulletin() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_string(BULLETIN)
}

#[tokio::test]
async fn fetches_and_parses_the_bulletin() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/kurlar/today.xml"))
        .respond_with(ok_bulletin())
        .expect(1)
        .mount(&server)
        .await;

    let rates = client(&server, fast_policy())
        .fetch(&CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(rates.len(), 3);
    let usd = rates.iter().find(|r| r.currency == Currency::Usd).unwrap();
    assert_eq!(usd.date, NaiveDate::from_ymd_opt(2026, 11, 3).unwrap());
    assert_eq!(usd.rate.micro(), 34_185_600);
}

#[tokio::test]
async fn transient_server_errors_are_retried_until_success() {
    let server = MockServer::start().await;
    // İlk iki istek 503, sonrası 200 (wiremock mock'ları ekleme sırasına göre eşler;
    // `up_to_n_times` ilk mock'u iki kullanımdan sonra devre dışı bırakır).
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(2)
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ok_bulletin())
        .expect(1)
        .mount(&server)
        .await;

    let rates = client(&server, fast_policy())
        .fetch(&CancellationToken::new())
        .await;
    assert_eq!(rates.unwrap().len(), 3);
}

#[tokio::test]
async fn client_errors_are_not_retried() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1) // tam BİR istek: yeniden denenmedi
        .mount(&server)
        .await;

    let error = client(&server, fast_policy())
        .fetch(&CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(error, RateError::Status(404)), "{error}");
}

#[tokio::test]
async fn gives_up_after_the_configured_number_of_attempts() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500))
        .expect(3)
        .mount(&server)
        .await;

    let error = client(&server, fast_policy())
        .fetch(&CancellationToken::new())
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("3 denemeden sonra vazgeçildi"),
        "{error}"
    );
}

#[tokio::test]
async fn slow_servers_hit_the_timeout_and_are_retried() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ok_bulletin().set_delay(Duration::from_secs(5)))
        .expect(2)
        .mount(&server)
        .await;
    let policy = RetryPolicy {
        max_attempts: 2,
        ..fast_policy()
    };
    let client = TcmbClient::with_url(
        format!("{}/kurlar/today.xml", server.uri()),
        policy,
        Duration::from_millis(100),
    )
    .unwrap();

    let started = Instant::now();
    let error = client.fetch(&CancellationToken::new()).await.unwrap_err();

    assert!(error.to_string().contains("2 denemeden sonra"), "{error}");
    // Her istek ~100 ms'de zaman aşımına uğradı; 5 sn beklenmedi.
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[tokio::test]
async fn garbage_responses_are_permanent_errors() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>bakım var</html>"))
        .expect(1)
        .mount(&server)
        .await;

    let error = client(&server, fast_policy())
        .fetch(&CancellationToken::new())
        .await
        .unwrap_err();
    assert!(
        matches!(error, RateError::NoUsableRates | RateError::Xml(_)),
        "{error}"
    );
}

#[tokio::test]
async fn cancellation_stops_the_retry_wait_promptly() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    // Bekleme 30 sn: iptal olmasa test saniyelerce sürerdi.
    let slow = RetryPolicy {
        max_attempts: 5,
        initial_delay: Duration::from_secs(30),
        max_delay: Duration::from_secs(30),
    };
    let client = client(&server, slow);
    let cancel = CancellationToken::new();
    let canceller = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(150)).await;
        canceller.cancel();
    });

    let started = Instant::now();
    let error = client.fetch(&cancel).await.unwrap_err();

    assert!(error.to_string().contains("iptal"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(5));
}
