//! API anahtarı middleware'i: `x-api-key` başlığını denetler.
//!
//! Middleware, istek handler'a ulaşmadan ÖNCE çalışan ve isteği geçirebilen ya da kısa yoldan
//! reddedebilen bir katmandır (ASP.NET Core `app.Use(...)` ile aynı fikir).

use std::fmt;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;

use crate::error::ApiError;

/// İstemcilerin göndermesi gereken başlık.
pub const API_KEY_HEADER: &str = "x-api-key";

/// Beklenen anahtar. `Arc<str>`: middleware her istekte kopyalanır, anahtar kopyalanmaz.
#[derive(Clone)]
pub struct ApiKey(Arc<str>);

impl ApiKey {
    pub fn new(key: &str) -> ApiKey {
        ApiKey(Arc::from(key))
    }
}

// `Debug`'ı elle yazdık: türetilseydi anahtar hata ayıklama çıktısıyla günlüğe düşebilirdi.
impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(***)")
    }
}

// [DIKKAT] Anahtarı `==` ile karşılaştırmak "zamanlama saldırısına" açıktır: `==` ilk farklı
// bayta varınca durur, yanıt süresi kaç baytın doğru tahmin edildiğini sızdırır. Bu işlev
// uzunluklar eşitse HER ZAMAN bütün baytlara bakar. (Uzunluk sızması kabul edilebilir:
// anahtar uzunluğu gizli değildir.) Üretimde `subtle` crate'i bu iş için kullanılır; tek bir
// işlev için bağımlılık eklememek ve mantığı öğretmek için elle yazdık.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right) {
        difference |= a ^ b;
    }
    difference == 0
}

/// Anahtar yoksa ya da yanlışsa isteği 401 ile keser; doğruysa sıradaki katmana geçirir.
pub async fn require_api_key(
    State(expected): State<ApiKey>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let provided = request
        .headers()
        .get(API_KEY_HEADER)
        .map(|value| value.as_bytes());

    match provided {
        Some(key) if constant_time_eq(key, expected.0.as_bytes()) => Ok(next.run(request).await),
        _ => {
            // Anahtarın kendisini asla günlüğe yazma.
            tracing::warn!("geçersiz ya da eksik API anahtarı");
            Err(ApiError::Unauthorized)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_matches_normal_equality() {
        assert!(constant_time_eq(b"gizli", b"gizli"));
        assert!(!constant_time_eq(b"gizli", b"gizlI"));
        assert!(!constant_time_eq(b"gizli", b"gizl"));
        assert!(!constant_time_eq(b"", b"x"));
        assert!(constant_time_eq(b"", b""));
    }

    #[test]
    fn debug_output_hides_the_key() {
        let key = ApiKey::new("cok-gizli");
        assert!(!format!("{key:?}").contains("cok-gizli"));
    }
}
