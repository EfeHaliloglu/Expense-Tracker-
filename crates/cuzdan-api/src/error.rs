//! Hata türleri ve HTTP durum koduna eşlemeleri.
//!
//! İki katman: `ServiceError` iş mantığının hatalarıdır (HTTP'yi bilmez, CLI de kullanabilir);
//! `ApiError` bunu sarar, HTTP'ye özgü hataları (anahtar yok, kötü sorgu) ekler ve
//! `IntoResponse` ile durum koduna + JSON gövdeye çevirir.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use cuzdan_core::error::{CurrencyError, RepositoryError};
use cuzdan_core::month::YearMonth;
use cuzdan_import::error::{ConfigError, ImportError};
use cuzdan_import::registry::DetectError;
use serde::Serialize;
use thiserror::Error;

/// Servis katmanının hataları: HTTP kavramı içermez.
#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("geçersiz girdi: {0}")]
    InvalidInput(String),
    #[error("{month} ayı için işlem yok")]
    NoTransactions { month: YearMonth },
    #[error("veritabanında hiç işlem yok; önce bir ekstre yükleyin")]
    EmptyDatabase,
    #[error("yüklenen dosya boş")]
    EmptyUpload,
    #[error("{0}")]
    UnknownFormat(#[from] ConfigError),
    #[error("{0}")]
    Detect(#[from] DetectError),
    #[error("ekstre okunamadı: {0}")]
    Import(#[from] ImportError),
    #[error("depo hatası: {0}")]
    Repository(#[from] RepositoryError),
    #[error("{0}")]
    Currency(#[from] CurrencyError),
    #[error("API anahtarı boş olamaz")]
    EmptyApiKey,
    #[error("depo kilidi zehirlendi (başka bir istek panikledi)")]
    PoisonedLock,
    #[error("arka plan görevi tamamlanamadı")]
    TaskFailed,
}

/// Handler'ların döndürebileceği hata.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("{0}")]
    BadRequest(String),
    #[error("geçersiz ya da eksik API anahtarı")]
    Unauthorized,
    #[error(transparent)]
    Service(#[from] ServiceError),
}

/// Hata yanıtının JSON gövdesi: `{"hata": {"kod": "...", "mesaj": "..."}}`.
#[derive(Debug, Serialize)]
struct ErrorBody {
    #[serde(rename = "hata")]
    error: ErrorDetail,
}

#[derive(Debug, Serialize)]
struct ErrorDetail {
    #[serde(rename = "kod")]
    code: &'static str,
    #[serde(rename = "mesaj")]
    message: String,
}

impl ApiError {
    /// Durum kodu + makinece okunur kod + insanca mesaj.
    fn describe(&self) -> (StatusCode, &'static str, String) {
        match self {
            ApiError::BadRequest(message) => {
                (StatusCode::BAD_REQUEST, "gecersiz_istek", message.clone())
            }
            ApiError::Unauthorized => (StatusCode::UNAUTHORIZED, "yetkisiz", self.to_string()),
            ApiError::Service(error) => describe_service_error(error),
        }
    }
}

// [TASARIM] Eşleme TEK yerde ve `match` ile (joker `_` yok): `ServiceError`'a yeni bir varyant
// eklersen derleyici burayı da güncellemeni ZORLAR; böylece bir hata sessizce 500'e düşmez.
// 4xx = istemci düzeltebilir, 5xx = sunucu tarafı. 5xx'te iç ayrıntı (SQL, dosya yolu) istemciye
// SIZDIRILMAZ; günlüğe yazılır, istemci sabit bir mesaj görür.
fn describe_service_error(error: &ServiceError) -> (StatusCode, &'static str, String) {
    match error {
        ServiceError::InvalidInput(message) => {
            (StatusCode::BAD_REQUEST, "gecersiz_istek", message.clone())
        }
        ServiceError::EmptyUpload => (StatusCode::BAD_REQUEST, "bos_dosya", error.to_string()),
        ServiceError::UnknownFormat(_) => (
            StatusCode::BAD_REQUEST,
            "bilinmeyen_bicim",
            error.to_string(),
        ),
        ServiceError::NoTransactions { .. } | ServiceError::EmptyDatabase => {
            (StatusCode::NOT_FOUND, "bulunamadi", error.to_string())
        }
        // 422: istek biçimce geçerli ama içeriği işlenemiyor (dosya tanınmadı ya da bozuk).
        ServiceError::Detect(_) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "bicim_taninamadi",
            error.to_string(),
        ),
        ServiceError::Import(_) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "ekstre_okunamadi",
            error.to_string(),
        ),
        // Kur eksik: istemci önce kurları güncellemeli (iç hata değil, düzeltilebilir durum).
        ServiceError::Currency(_) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "kur_bulunamadi",
            error.to_string(),
        ),
        ServiceError::Repository(_)
        | ServiceError::EmptyApiKey
        | ServiceError::PoisonedLock
        | ServiceError::TaskFailed => {
            tracing::error!(%error, "iç hata");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "ic_hata",
                "Sunucuda beklenmeyen bir hata oluştu.".to_string(),
            )
        }
    }
}

// [OGREN] `IntoResponse`: handler'ın dönüş tipinin HTTP yanıtına nasıl çevrileceğini söyleyen
// trait. Handler `Result<Json<T>, ApiError>` döndürürse axum `Ok` için `Json<T>`'yi, `Err`
// için BU gerçekleştirmeyi kullanır. Böylece handler içinde `?` yazarsın, hata otomatik
// doğru durum koduna dönüşür.
// [KIYAS] ASP.NET'te `IActionResult` döndürmek ya da bir exception filter yazmak gibi; fark,
// burada hata bir İSTİSNA değil normal bir dönüş değeridir ve eşleme tipe bağlıdır.
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = self.describe();
        let body = ErrorBody {
            error: ErrorDetail { code, message },
        };
        (status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status_of(error: ApiError) -> StatusCode {
        error.into_response().status()
    }

    #[test]
    fn client_errors_map_to_4xx_and_server_errors_to_500() {
        assert_eq!(status_of(ApiError::Unauthorized), StatusCode::UNAUTHORIZED);
        assert_eq!(
            status_of(ApiError::BadRequest("x".into())),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            status_of(ServiceError::EmptyDatabase.into()),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            status_of(ServiceError::EmptyUpload.into()),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            status_of(ServiceError::PoisonedLock.into()),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }

    #[test]
    fn internal_errors_do_not_leak_details() {
        let error = ServiceError::Repository(RepositoryError::Storage(
            "SELECT * FROM transactions: disk I/O error".to_string(),
        ));
        let (_, _, message) = describe_service_error(&error);
        assert!(!message.contains("SELECT"), "{message}");
    }
}
