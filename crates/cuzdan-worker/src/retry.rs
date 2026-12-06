//! Üstel geri çekilmeli (exponential backoff) yeniden deneme ve iptal duyarlı bekleme.
//!
//! Geçici hata (ağ kopması, 503) tekrar denemeye değer; kalıcı hata (401, bozuk girdi) değil.
//! Bu ayrımı hata tipi söyler (`Transient`); yeniden deneme mantığı hata türünü bilmez.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

/// Yeniden deneme ayarları. Deneme `n` başarısız olursa bir sonrakinden önce
/// `initial_delay × 2^(n-1)` beklenir ve `max_delay`'i aşmaz.
///
/// # Örnek
/// ```
/// use std::time::Duration;
/// use cuzdan_worker::retry::RetryPolicy;
///
/// let policy = RetryPolicy {
///     max_attempts: 5,
///     initial_delay: Duration::from_secs(1),
///     max_delay: Duration::from_secs(5),
/// };
/// let waits: Vec<u64> = (1..=4).map(|n| policy.delay_before_retry(n).as_secs()).collect();
/// assert_eq!(waits, vec![1, 2, 4, 5]); // son bekleme üst sınıra takıldı
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Toplam deneme sayısı (ilk deneme dahil). En az 1.
    pub max_attempts: u32,
    pub initial_delay: Duration,
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> RetryPolicy {
        RetryPolicy {
            max_attempts: 4,
            initial_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(30),
        }
    }
}

impl RetryPolicy {
    /// `failed_attempts` kadar deneme başarısız olduktan SONRAKİ bekleme süresi.
    pub fn delay_before_retry(&self, failed_attempts: u32) -> Duration {
        // `saturating_*`: çok büyük sayılarda taşma yerine sınırda kal (panik yok).
        let exponent = failed_attempts.saturating_sub(1);
        let factor = 2u32.saturating_pow(exponent);
        self.initial_delay
            .saturating_mul(factor)
            .min(self.max_delay)
    }
}

/// Hatanın tekrar denemeye değip değmediğini söyleyen sözleşme.
pub trait Transient {
    /// `true`: geçici (ağ, zaman aşımı, sunucu yoğun) → tekrar dene. `false`: kalıcı → bırak.
    fn is_transient(&self) -> bool;
}

/// Yeniden deneme sonunda neden vazgeçildi.
#[derive(Debug)]
pub enum RetryError<E> {
    /// Hata kalıcı: tekrar denemenin anlamı yok.
    Permanent(E),
    /// Geçici hata ama deneme hakkı bitti.
    Exhausted { attempts: u32, last: E },
    /// Kapanış istendi; iş yarıda bırakıldı.
    Cancelled,
}

impl<E: fmt::Display> fmt::Display for RetryError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RetryError::Permanent(error) => write!(f, "{error}"),
            RetryError::Exhausted { attempts, last } => {
                write!(f, "{attempts} denemeden sonra vazgeçildi: {last}")
            }
            RetryError::Cancelled => write!(f, "kapanış istendiği için iptal edildi"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for RetryError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RetryError::Permanent(error) | RetryError::Exhausted { last: error, .. } => Some(error),
            RetryError::Cancelled => None,
        }
    }
}

// [OGREN] `FnMut() -> Fut`: her denemede YENİ bir Future üretmemiz gerekir. Bir Future yalnızca
// BİR KEZ `.await` edilebilir (tüketilir); bu yüzden Future'ın kendisini değil, onu üreten
// closure'ı alıyoruz. `FnMut` (Fn değil) çünkü closure çağrılar arasında durum değiştirebilir
// (ör. bir sayaç artırmak).
// [OGREN] `tokio::select!` birden çok Future'dan İLK TAMAMLANANI bekler, kalanları bırakır
// (drop). Burada "bekleme süresi doldu" ile "kapanış istendi"yi yarıştırıyoruz: Ctrl+C
// geldiğinde 30 saniyelik bir geri çekilmeyi beklemeden hemen çıkarız. Bırakılan Future'ın
// yan etkisi yoktur (yalnızca bir zamanlayıcı), bu yüzden iptal güvenlidir.
// [KIYAS] C#'ta `Task.Delay(delay, cancellationToken)` ve `OperationCanceledException` ile aynı
// amaç; Rust'ta iptal bir istisna değil, bir dönüş değeridir (`RetryError::Cancelled`).
/// `operation`'ı geçici hatalarda üstel bekleyerek en fazla `policy.max_attempts` kez dener.
pub async fn retry<T, E, F, Fut>(
    policy: &RetryPolicy,
    cancel: &CancellationToken,
    mut operation: F,
) -> Result<T, RetryError<E>>
where
    E: Transient + fmt::Display,
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let max_attempts = policy.max_attempts.max(1);
    let mut attempt = 1;

    loop {
        if cancel.is_cancelled() {
            return Err(RetryError::Cancelled);
        }

        let error = match operation().await {
            Ok(value) => return Ok(value),
            Err(error) => error,
        };

        if !error.is_transient() {
            return Err(RetryError::Permanent(error));
        }
        if attempt >= max_attempts {
            return Err(RetryError::Exhausted {
                attempts: attempt,
                last: error,
            });
        }

        let delay = policy.delay_before_retry(attempt);
        tracing::warn!(attempt, ?delay, %error, "geçici hata, yeniden denenecek");
        tokio::select! {
            () = cancel.cancelled() => return Err(RetryError::Cancelled),
            () = tokio::time::sleep(delay) => {}
        }
        attempt += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use thiserror::Error;
    use tokio::time::Instant;

    #[derive(Debug, Error, PartialEq, Eq)]
    #[error("{message}")]
    struct TestError {
        message: &'static str,
        transient: bool,
    }

    impl Transient for TestError {
        fn is_transient(&self) -> bool {
            self.transient
        }
    }

    fn transient() -> TestError {
        TestError {
            message: "geçici",
            transient: true,
        }
    }

    fn policy() -> RetryPolicy {
        RetryPolicy {
            max_attempts: 4,
            initial_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(30),
        }
    }

    #[test]
    fn delays_double_and_are_capped() {
        let policy = RetryPolicy {
            max_attempts: 10,
            initial_delay: Duration::from_secs(2),
            max_delay: Duration::from_secs(10),
        };
        let secs = |n| policy.delay_before_retry(n).as_secs();
        assert_eq!(
            (secs(1), secs(2), secs(3), secs(4), secs(40)),
            (2, 4, 8, 10, 10)
        );
        // Sıfır ve devasa deneme sayıları taşmadan çalışır.
        assert_eq!(secs(0), 2);
        assert_eq!(secs(u32::MAX), 10);
    }

    // [OGREN] `start_paused = true`: tokio'nun SANAL saatini durdurur; hiçbir görev ilerleyemeyince
    // saat otomatik ileri sarılır. 1+2+4 saniyelik beklemeler gerçekte milisaniyede geçer ve
    // `Instant` farkı yine de tam olarak beklenen süreyi gösterir. Yalnızca ağ GEREKTİRMEYEN
    // testlerde kullanılır.
    #[tokio::test(start_paused = true)]
    async fn retries_with_exponential_backoff_until_success() {
        let calls = Cell::new(0);
        let started = Instant::now();

        let result: Result<&str, RetryError<TestError>> =
            retry(&policy(), &CancellationToken::new(), || {
                calls.set(calls.get() + 1);
                let outcome = if calls.get() < 4 {
                    Err(transient())
                } else {
                    Ok("tamam")
                };
                async move { outcome }
            })
            .await;

        assert_eq!(result.unwrap(), "tamam");
        assert_eq!(calls.get(), 4);
        // 1 + 2 + 4 saniye beklendi.
        assert_eq!(started.elapsed(), Duration::from_secs(7));
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_after_the_last_attempt() {
        let calls = Cell::new(0);
        let result: Result<(), _> = retry(&policy(), &CancellationToken::new(), || {
            calls.set(calls.get() + 1);
            async { Err(transient()) }
        })
        .await;

        assert_eq!(calls.get(), 4);
        assert!(matches!(
            result,
            Err(RetryError::Exhausted { attempts: 4, .. })
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn permanent_errors_are_not_retried() {
        let calls = Cell::new(0);
        let result: Result<(), _> = retry(&policy(), &CancellationToken::new(), || {
            calls.set(calls.get() + 1);
            async {
                Err(TestError {
                    message: "kalıcı",
                    transient: false,
                })
            }
        })
        .await;

        assert_eq!(calls.get(), 1);
        assert!(matches!(result, Err(RetryError::Permanent(_))));
    }

    #[tokio::test(start_paused = true)]
    async fn cancellation_interrupts_the_backoff_wait() {
        let cancel = CancellationToken::new();
        let canceller = cancel.clone();
        let started = Instant::now();

        // 1,5 saniye sonra iptal et: ilk bekleme (1 sn) bitip ikinci bekleme (2 sn) sırasında.
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1_500)).await;
            canceller.cancel();
        });

        let result: Result<(), _> = retry(&policy(), &cancel, || async { Err(transient()) }).await;

        assert!(matches!(result, Err(RetryError::Cancelled)));
        assert_eq!(started.elapsed(), Duration::from_millis(1_500));
    }

    #[tokio::test]
    async fn an_already_cancelled_token_makes_no_attempt() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let calls = Cell::new(0);

        let result: Result<(), RetryError<TestError>> = retry(&policy(), &cancel, || {
            calls.set(calls.get() + 1);
            async { Ok(()) }
        })
        .await;

        assert_eq!(calls.get(), 0);
        assert!(matches!(result, Err(RetryError::Cancelled)));
    }

    #[test]
    fn display_messages_are_informative() {
        let exhausted = RetryError::Exhausted {
            attempts: 3,
            last: transient(),
        };
        assert_eq!(
            exhausted.to_string(),
            "3 denemeden sonra vazgeçildi: geçici"
        );
        assert!(
            RetryError::<TestError>::Cancelled
                .to_string()
                .contains("iptal")
        );
    }
}
