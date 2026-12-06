//! Bildirim adaptörleri: `Notifier` port'u, Telegram ve günlük (log) gerçekleştirmeleri.
//!
//! Core yalnızca "ne söylenecek"i (`BudgetAlert::message`) bilir; "nereye gideceği" burada.
//! Yeni bir kanal (e-posta, Slack) eklemek core'a dokunmadan yalnızca bir `Notifier` yazmaktır.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use serde::Serialize;
use thiserror::Error;

use crate::retry::Transient;

/// Telegram Bot API adresi.
pub const TELEGRAM_API_URL: &str = "https://api.telegram.org";
/// Token'ı okuyacağımız ortam değişkeni.
pub const TELEGRAM_TOKEN_VAR: &str = "CUZDAN_TELEGRAM_TOKEN";
/// Mesajın gideceği sohbet kimliği.
pub const TELEGRAM_CHAT_VAR: &str = "CUZDAN_TELEGRAM_CHAT_ID";

/// Bildirim gönderirken oluşabilecek hatalar.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NotifyError {
    /// Tekrar denemeye değer (ağ, zaman aşımı, 429/5xx).
    #[error("bildirim geçici olarak gönderilemedi: {0}")]
    Transient(String),
    /// Tekrar denemek işe yaramaz (geçersiz token/sohbet, 4xx).
    #[error("bildirim gönderilemedi: {0}")]
    Permanent(String),
}

impl Transient for NotifyError {
    fn is_transient(&self) -> bool {
        matches!(self, NotifyError::Transient(_))
    }
}

/// Bir metin bildirimi gönderebilen her şey.
pub trait Notifier: Send + Sync {
    fn send(&self, text: &str) -> impl Future<Output = Result<(), NotifyError>> + Send;
}

/// Telegram Bot API adaptörü: `reqwest` ile doğrudan `sendMessage` çağrısı (ağır bot framework'ü yok).
///
/// Token bir SIRDIR: URL'nin içinde taşınır, bu yüzden hata mesajlarına ve `Debug` çıktısına
/// asla girmez (`without_url`, elle yazılmış `Debug`).
pub struct TelegramNotifier {
    http: reqwest::Client,
    base_url: String,
    token: String,
    chat_id: String,
}

#[derive(Serialize)]
struct SendMessage<'a> {
    chat_id: &'a str,
    text: &'a str,
}

impl TelegramNotifier {
    pub fn new(token: String, chat_id: String) -> Result<TelegramNotifier, NotifyError> {
        TelegramNotifier::with_base_url(TELEGRAM_API_URL, token, chat_id, Duration::from_secs(10))
    }

    /// Adres ve zaman aşımı verilebilir (testlerde sahte sunucu için).
    pub fn with_base_url(
        base_url: impl Into<String>,
        token: String,
        chat_id: String,
        timeout: Duration,
    ) -> Result<TelegramNotifier, NotifyError> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|error| NotifyError::Permanent(error.without_url().to_string()))?;
        Ok(TelegramNotifier {
            http,
            base_url: base_url.into(),
            token,
            chat_id,
        })
    }

    /// Ortam değişkenlerinden kurar. İkisi de tanımlı ve boş değilse `Some`.
    pub fn from_env() -> Option<Result<TelegramNotifier, NotifyError>> {
        let read = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let token = read(TELEGRAM_TOKEN_VAR)?;
        let chat_id = read(TELEGRAM_CHAT_VAR)?;
        Some(TelegramNotifier::new(token, chat_id))
    }
}

impl fmt::Debug for TelegramNotifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TelegramNotifier")
            .field("token", &"***")
            .field("chat_id", &"***")
            .finish()
    }
}

impl Notifier for TelegramNotifier {
    async fn send(&self, text: &str) -> Result<(), NotifyError> {
        // [DIKKAT] Token URL'nin yolunda. `reqwest::Error`'ın `Display`'i URL'yi İÇERİR; ham
        // hatayı günlüğe yazsaydık token sızardı. `without_url()` adresi hatadan çıkarır.
        let url = format!("{}/bot{}/sendMessage", self.base_url, self.token);
        let body = SendMessage {
            chat_id: &self.chat_id,
            text,
        };

        let response = self
            .http
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|error| {
                let error = error.without_url();
                if error.is_timeout() || error.is_connect() || error.is_request() {
                    NotifyError::Transient(error.to_string())
                } else {
                    NotifyError::Permanent(error.to_string())
                }
            })?;

        let status = response.status();
        if status.is_success() {
            Ok(())
        } else if status.as_u16() == 429 || status.is_server_error() {
            Err(NotifyError::Transient(format!(
                "Telegram {status} döndürdü"
            )))
        } else {
            // 400/401/403/404: token, sohbet kimliği ya da istek bozuk; tekrar denemek işe yaramaz.
            Err(NotifyError::Permanent(format!(
                "Telegram {status} döndürdü"
            )))
        }
    }
}

/// Mesajı yalnızca günlüğe (stderr) yazan adaptör: Telegram ayarlı değilken ya da denerken kullanılır.
#[derive(Debug, Clone, Copy, Default)]
pub struct LogNotifier;

impl Notifier for LogNotifier {
    async fn send(&self, text: &str) -> Result<(), NotifyError> {
        tracing::warn!(
            bildirim = text,
            "BÜTÇE BİLDİRİMİ (Telegram ayarlı değil, yalnızca günlük)"
        );
        Ok(())
    }
}

// [TASARIM] `async fn`'li trait `dyn` olamadığından "ayara göre Telegram ya da günlük" seçimini
// `Box<dyn Notifier>` ile yapamayız. Çözüm: kapalı bir enum ve elle yönlendirme. Seçenekler az
// ve bilinen olduğu için enum yeterli; dış dünyadan eklenti (plugin) isteseydik `async-trait`
// crate'iyle `dyn` yoluna giderdik (her çağrıda bir heap tahsisi karşılığında).
// [KIYAS] C#'ta `INotifier` arayüzünü DI ile enjekte edersin; Rust'ta ya generic ya da böyle bir enum.
/// Çalışma zamanında seçilen bildirim kanalı.
#[derive(Debug)]
pub enum AnyNotifier {
    Telegram(TelegramNotifier),
    Log(LogNotifier),
}

impl Notifier for AnyNotifier {
    async fn send(&self, text: &str) -> Result<(), NotifyError> {
        match self {
            AnyNotifier::Telegram(notifier) => notifier.send(text).await,
            AnyNotifier::Log(notifier) => notifier.send(text).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const TOKEN: &str = "123456:GIZLI-TOKEN-DEGERI";

    fn notifier(server: &MockServer) -> TelegramNotifier {
        TelegramNotifier::with_base_url(
            server.uri(),
            TOKEN.to_string(),
            "42".to_string(),
            Duration::from_millis(300),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn posts_chat_id_and_text_to_the_bot_endpoint() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(format!("/bot{TOKEN}/sendMessage")))
            .and(body_json(
                serde_json::json!({"chat_id": "42", "text": "Merhaba"}),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
            .expect(1)
            .mount(&server)
            .await;

        assert_eq!(notifier(&server).send("Merhaba").await, Ok(()));
    }

    #[tokio::test]
    async fn classifies_http_failures() {
        let server = MockServer::start().await;
        for (code, transient) in [
            (500, true),
            (503, true),
            (429, true),
            (400, false),
            (401, false),
            (403, false),
        ] {
            server.reset().await;
            Mock::given(method("POST"))
                .respond_with(ResponseTemplate::new(code))
                .mount(&server)
                .await;

            let error = notifier(&server).send("x").await.unwrap_err();
            assert_eq!(error.is_transient(), transient, "{code}: {error}");
        }
    }

    #[tokio::test]
    async fn timeouts_are_transient() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(2)))
            .mount(&server)
            .await;

        let error = notifier(&server).send("x").await.unwrap_err();
        assert!(error.is_transient(), "{error}");
    }

    #[tokio::test]
    async fn the_token_never_appears_in_errors_or_debug_output() {
        // Hiçbir şeyin dinlemediği bir adres: bağlantı hatası, URL'de token var.
        let notifier = TelegramNotifier::with_base_url(
            "http://127.0.0.1:1",
            TOKEN.to_string(),
            "42".to_string(),
            Duration::from_millis(300),
        )
        .unwrap();

        let error = notifier.send("x").await.unwrap_err();
        assert!(!error.to_string().contains("GIZLI"), "{error}");
        assert!(!format!("{error:?}").contains("GIZLI"));
        assert!(!format!("{notifier:?}").contains("GIZLI"));
    }

    #[tokio::test]
    async fn log_notifier_always_succeeds() {
        assert_eq!(LogNotifier.send("x").await, Ok(()));
        assert_eq!(AnyNotifier::Log(LogNotifier).send("x").await, Ok(()));
    }

    #[test]
    fn from_env_needs_both_variables() {
        // Ortam değişkenleri süreç geneli olduğundan test ortamında genelde tanımsızdır.
        // Burada yalnızca "tanımsız = None" davranışı sınanır (değişken yazmak testleri yarıştırır).
        if std::env::var(TELEGRAM_TOKEN_VAR).is_err() {
            assert!(TelegramNotifier::from_env().is_none());
        }
    }
}
