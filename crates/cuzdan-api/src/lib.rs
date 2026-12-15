//! Walleteria HTTP API'si: aynı çekirdeği (`cuzdan-core`) CLI ve TUI'den sonra üçüncü bir yüzle sunar.
//!
//! Katmanlar: `handlers` (HTTP: ayrıştır, yanıtla) → `service` (iş mantığı, senkron, HTTP'den
//! habersiz) → `TransactionRepository` portu. `auth` anahtar denetler, `error` hataları HTTP
//! durum kodlarına eşler, `dto` JSON biçimini tanımlar, `server` runtime'ı ve ağı kurar.

mod auth;
mod dto;
mod error;
mod handlers;
pub mod server;
pub mod service;
mod state;

pub use error::{ApiError, ServiceError};
pub use server::{serve_blocking, shutdown_signal};
pub use state::ApiState;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};
use cuzdan_core::repository::{RateStore, TransactionRepository};

use crate::auth::ApiKey;

/// Yüklenebilecek ekstre dosyasının üst sınırı (bayt). Axum'un varsayılanı 2 MiB'dir; gerçek
/// bir ekstre için küçük kalabilir, sınırsız bırakmak ise bellek şişirme saldırısına kapı açar.
pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;

// [OGREN] `R: TransactionRepository + Send + 'static` üç ayrı şey söyler:
//  - `TransactionRepository`: bu sözleşmeyi uygulayan herhangi bir depo (SQLite, bellek).
//  - `Send`: değer bir İŞ PARÇACIĞINDAN (thread) diğerine TAŞINABİLİR. Axum, handler'ları
//    çok iş parçacıklı bir havuzda çalıştırır; depoyu bir parçacıkta oluşturup başkasında
//    kullanacağız.
//  - `'static`: tip, kısa ömürlü bir ödünç (`&'a ...`) İÇERMEZ. `spawn_blocking`'e verdiğimiz iş
//    handler'dan daha uzun yaşayabilir; içinde geçici bir referans olsaydı, iş çalışırken
//    referansın gösterdiği veri çoktan yok olmuş olabilirdi. (`'static` "sonsuza kadar yaşar"
//    demek DEĞİL, "yaşadığı sürece bir şeye ödünçle bağlı değil" demektir.)
// [KIYAS] C#'ta bunlar yok: her nesne her iş parçacığından erişilebilir ve veri yarışını
// (data race) sen önlersin (`lock`). Rust bunu DERLEME zamanında zorlar: `Send`/`Sync`
// olmayan bir tipi parçacıklar arasında paylaşmaya çalışırsan derlenmez (bkz. M09 notu).
/// Tüm uç noktaları ve API anahtarı korumasını içeren yönlendiriciyi kurar.
///
/// `/saglik` anahtarsız açıktır; diğer her uç nokta `x-api-key` başlığı ister.
pub fn router<R>(state: ApiState<R>) -> Router
where
    R: TransactionRepository + RateStore + Send + 'static,
{
    let api_key = ApiKey::new(state.api_key());
    let shared = Arc::new(state);

    let protected = Router::new()
        .route("/islemler", get(handlers::list_transactions::<R>))
        .route("/rapor/{ay}", get(handlers::monthly_report::<R>))
        .route("/butce", get(handlers::budget::<R>))
        .route("/ice-aktar", post(handlers::import_statement::<R>))
        // `layer` yalnızca kendinden ÖNCE eklenen rotaları sarar: `/saglik` korumasız kalır.
        .layer(middleware::from_fn_with_state(
            api_key,
            auth::require_api_key,
        ))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .with_state(shared);

    Router::new()
        .route("/saglik", get(handlers::health))
        .merge(protected)
}
