//! Paylaşılan uygulama durumu: depo ve (değişmeyen) yapılandırma.
//!
//! Axum her istek için handler'ı ayrı bir görevde çalıştırır; bu yüzden durum `Arc` içinde
//! paylaşılır ve `Send + Sync` olmak zorundadır. Depo tek bağlantılı olduğundan `Mutex` arkasında.

use std::sync::{Arc, Mutex};

use cuzdan_core::budget::Budget;
use cuzdan_core::repository::TransactionRepository;
use cuzdan_core::rules::RuleSet;
use cuzdan_import::registry::FormatRegistry;

use crate::error::{ApiError, ServiceError};

// [OGREN] `std::sync::Mutex` ile `tokio::sync::Mutex` farkı:
//  - `std::sync::Mutex`: kilidi alan iş parçacığını BEKLETİR (bloklar). Kilidi tutarken
//    `.await` ETMEMELİSİN: görev başka iş parçacığına kayabilir ve guard `Send` değildir.
//  - `tokio::sync::Mutex`: kilidi `.await` ile bekler (iş parçacığını bloklamaz) ve guard'ı
//    `.await` noktaları boyunca tutabilirsin; ama daha yavaştır.
// Bizim kilidimiz YALNIZCA `spawn_blocking` içinde, senkron kodun etrafında tutulur (hiç
// `.await` yok), bu yüzden hızlı olan `std` sürümü doğru seçimdir. Tokio belgeleri de kısa
// süreli, `.await` içermeyen kritik bölümler için bunu önerir.
// [KIYAS] C#'taki `lock (obj) { ... }` bloğuna benzer, ama Rust'ta kilit VERİYİ sarar:
// `Mutex<R>` içindeki `R`'ye kilitlemeden ulaşmanın yolu yoktur (unutma ihtimali yok).
/// API'nin paylaştığı durum. `R`, depo tipidir (SQLite ya da bellek).
pub struct ApiState<R> {
    repo: Mutex<R>,
    registry: FormatRegistry,
    rules: RuleSet,
    budget: Budget,
    api_key: String,
}

impl<R> ApiState<R> {
    /// Durumu kurar. `api_key` boş olamaz (boş anahtar herkese kapı açardı).
    pub fn new(
        repo: R,
        registry: FormatRegistry,
        rules: RuleSet,
        budget: Budget,
        api_key: String,
    ) -> Result<ApiState<R>, ServiceError> {
        if api_key.trim().is_empty() {
            return Err(ServiceError::EmptyApiKey);
        }
        Ok(ApiState {
            repo: Mutex::new(repo),
            registry,
            rules,
            budget,
            api_key,
        })
    }

    pub(crate) fn api_key(&self) -> &str {
        &self.api_key
    }

    pub(crate) fn registry(&self) -> &FormatRegistry {
        &self.registry
    }

    pub(crate) fn rules(&self) -> &RuleSet {
        &self.rules
    }

    pub(crate) fn budget(&self) -> &Budget {
        &self.budget
    }
}

// [DIKKAT] Neden doğrudan handler içinde `repo.lock()` + SQLite çağrısı değil? Handler bir
// `async fn`dir ve tokio'nun az sayıda "işçi" iş parçacığı üzerinde çalışır. Orada 50 ms süren
// bir disk okuması, o işçiyi 50 ms boyunca KİLİTLER; diğer isteklerin görevleri o sürede
// çalışamaz. Bloklayan işi `spawn_blocking` ile ayrı (bloklamaya ayrılmış) bir havuza atarız.
/// Senkron depo işini tokio'nun bloklama havuzunda çalıştırır; `async` dünyayı bloklamaz.
///
/// `work`, durumu (yapılandırma için) ve kilitlenmiş depoyu alır. Hata dönüşümleri tek yerde
/// yapılır: kilit zehirlenmesi ve görev çökmesi de bir `ApiError` olur.
pub(crate) async fn run_blocking<R, T, F>(state: &Arc<ApiState<R>>, work: F) -> Result<T, ApiError>
where
    R: TransactionRepository + Send + 'static,
    T: Send + 'static,
    F: FnOnce(&ApiState<R>, &mut R) -> Result<T, ServiceError> + Send + 'static,
{
    // [OGREN] `Arc::clone` yalnızca sayacı artırır, veriyi kopyalamaz; "aynı verinin bir sahibi
    // daha" demektir. Görev `'static` olmak zorunda olduğundan `&state` ödünç veremeyiz; görevin
    // KENDİ sahiplik payı (`Arc`) olmalı. Bu, `.clone()` ile borrow checker'ı susturmak değil,
    // paylaşımlı sahipliğin (shared ownership) olağan kullanımıdır.
    let state = Arc::clone(state);

    let joined = tokio::task::spawn_blocking(move || {
        let mut repo = state.repo.lock().map_err(|_| ServiceError::PoisonedLock)?;
        work(&state, &mut repo)
    })
    .await;

    match joined {
        Ok(result) => Ok(result?),
        // `JoinError`: iş paniklemiş ya da iptal edilmiş. Ayrıntıyı günlüğe yazarız, istemciye
        // dahili bilgi sızdırmayız.
        Err(join_error) => {
            tracing::error!(%join_error, "bloklama görevi tamamlanamadı");
            Err(ServiceError::TaskFailed.into())
        }
    }
}
