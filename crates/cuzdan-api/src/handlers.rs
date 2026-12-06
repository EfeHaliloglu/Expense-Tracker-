//! HTTP handler'ları: isteği ayrıştırır, servis katmanını `spawn_blocking` ile çağırır, JSON döner.
//!
//! Handler ince tutulur: iş mantığı `service`'te, hata→durum kodu eşlemesi `error`'da.

use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use cuzdan_core::repository::{RateStore, TransactionRepository};
use serde::Deserialize;

use crate::dto::{BudgetDto, BudgetStatusDto, HealthDto, ImportDto, ReportDto, TransactionPageDto};
use crate::error::ApiError;
use crate::service::{self, PageRequest, TransactionFilter, Upload};
use crate::state::{ApiState, run_blocking};

// [OGREN] Extractor'lar: handler'ın PARAMETRELERİ isteğin hangi parçasını istediğini söyler ve
// axum her birini istekten çıkarıp doldurur: `State` (paylaşılan durum), `Path` (URL parçası),
// `Query` (?a=b), `Bytes` (gövde), `Json` (gövdeyi JSON olarak ayrıştır). Çıkarma başarısız
// olursa handler hiç çağrılmaz. Sıra önemli: gövdeyi tüketen extractor SONUNCU olmalı.
// [KIYAS] ASP.NET Core'daki model binding (`[FromQuery]`, `[FromRoute]`, `[FromBody]`) ile aynı
// fikir; fark, burada hepsi tipin kendisidir (nitelik/yansıma yok) ve derleme zamanında çözülür.
type Shared<R> = State<Arc<ApiState<R>>>;

/// Sağlık denetimi: anahtarsız, depoya dokunmaz.
pub async fn health() -> Json<HealthDto> {
    Json(HealthDto { status: "ok" })
}

/// `GET /islemler` sorgu parametreleri. Hepsi isteğe bağlıdır.
#[derive(Debug, Deserialize)]
pub struct TransactionParams {
    /// `2026-11`
    ay: Option<String>,
    kategori: Option<String>,
    sayfa: Option<usize>,
    boyut: Option<usize>,
}

// [TASARIM] `Query<T>` doğrudan alınırsa hatalı parametrede axum KENDİ düz metin 400 yanıtını
// döner; bizim JSON hata biçimimizden farklı olur. `Result<Query<T>, QueryRejection>` alıp
// kendimiz `ApiError`'a çeviriyoruz: tüm hatalar aynı biçimde.
fn parse_query<T>(query: Result<Query<T>, QueryRejection>) -> Result<T, ApiError> {
    match query {
        Ok(Query(params)) => Ok(params),
        Err(rejection) => {
            tracing::debug!(%rejection, "sorgu parametreleri ayrıştırılamadı");
            Err(ApiError::BadRequest(
                "sorgu parametreleri geçersiz (sayfa ve boyut pozitif tam sayı olmalı)".to_string(),
            ))
        }
    }
}

/// `GET /islemler?ay=2026-11&kategori=Market&sayfa=1&boyut=50`
pub async fn list_transactions<R>(
    State(state): Shared<R>,
    query: Result<Query<TransactionParams>, QueryRejection>,
) -> Result<Json<TransactionPageDto>, ApiError>
where
    R: TransactionRepository + Send + 'static,
{
    let params = parse_query(query)?;

    // Girdi doğrulaması bloklayıcı havuza girmeden, handler'da yapılır: hatalı istek ucuza reddedilir.
    let filter = TransactionFilter {
        month: params.ay.as_deref().map(service::parse_month).transpose()?,
        category: params.kategori,
    };
    let page = PageRequest::new(params.sayfa, params.boyut)?;

    let result = run_blocking(&state, move |_, repo| {
        service::list_transactions(repo, &filter, page)
    })
    .await?;
    Ok(Json(TransactionPageDto::from(&result)))
}

/// `GET /rapor/2026-11`
pub async fn monthly_report<R>(
    State(state): Shared<R>,
    Path(month_text): Path<String>,
) -> Result<Json<ReportDto>, ApiError>
where
    R: TransactionRepository + Send + 'static,
{
    let month = service::parse_month(&month_text)?;

    let report = run_blocking(&state, move |state, repo| {
        service::monthly_report(repo, state.budget(), month)
    })
    .await?;
    Ok(Json(ReportDto::from(&report)))
}

/// `GET /butce?ay=2026-11` sorgu parametreleri (ay verilmezse en son ay).
#[derive(Debug, Deserialize)]
pub struct BudgetParams {
    ay: Option<String>,
}

/// `GET /butce`
pub async fn budget<R>(
    State(state): Shared<R>,
    query: Result<Query<BudgetParams>, QueryRejection>,
) -> Result<Json<BudgetDto>, ApiError>
where
    R: TransactionRepository + Send + 'static,
{
    let params = parse_query(query)?;
    let requested = params.ay.as_deref().map(service::parse_month).transpose()?;

    let (month, statuses) = run_blocking(&state, move |state, repo| {
        service::budget_statuses(repo, state.budget(), requested)
    })
    .await?;

    Ok(Json(BudgetDto {
        month: month.to_string(),
        statuses: statuses.iter().map(BudgetStatusDto::from).collect(),
    }))
}

/// `POST /ice-aktar` sorgu parametreleri.
#[derive(Debug, Deserialize)]
pub struct ImportParams {
    /// Biçim adı; verilmezse içerikten algılanır.
    bicim: Option<String>,
    /// Yüklenen dosyanın adı (isteğe bağlı).
    dosya_adi: Option<String>,
}

// [TASARIM] Dosya yükleme için `multipart/form-data` yerine HAM GÖVDE seçildi: istemci
// `curl --data-binary @ekstre.csv` ile dosyayı doğrudan gönderir; ek crate (multer) ve
// ayrıştırma yüzeyi gerekmez. Dosya adı ve biçim sorguda taşınır. Tarayıcı formundan yükleme
// gerekirse multipart sonradan eklenir (Fikir Havuzu).
/// `POST /ice-aktar?bicim=ornek-borc-alacak` (gövde = ekstre dosyasının baytları)
pub async fn import_statement<R>(
    State(state): Shared<R>,
    query: Result<Query<ImportParams>, QueryRejection>,
    body: Bytes,
) -> Result<(StatusCode, Json<ImportDto>), ApiError>
where
    R: TransactionRepository + RateStore + Send + 'static,
{
    let params = parse_query(query)?;

    // [OGREN] `Bytes` ucuzca kopyalanabilen, sayaçlı bir bayt tamponudur; `spawn_blocking`'e
    // `move` ile taşırız (`'static` olmak zorunda, bu yüzden ödünç `&[u8]` veremeyiz).
    let outcome = run_blocking(&state, move |state, repo| {
        let upload = Upload {
            file_name: params.dosya_adi.as_deref().unwrap_or(""),
            bytes: &body,
            format: params.bicim.as_deref(),
        };
        service::import_statement(repo, state.registry(), state.rules(), upload)
    })
    .await?;

    // 201: en az bir kaynak oluşturuldu. Hepsi zaten kayıtlıysa (tekrar yükleme) 200: işlem
    // başarılı ama yeni bir şey yaratılmadı. Böylece aynı isteği tekrarlamak zararsızdır.
    let status = if outcome.saved.inserted > 0 {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(ImportDto::from(&outcome))))
}
