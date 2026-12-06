//! API'nin uçtan uca testleri: gerçek ağ portu AÇILMAZ.
//!
//! `Router` aslında bir `tower::Service`'tir: `oneshot(istek)` ile isteği doğrudan verip yanıtı
//! alırız. Böylece port çakışması, ağ gecikmesi ve yavaşlık olmadan, ama gerçek yönlendirme,
//! middleware, extractor ve hata eşlemesiyle test ederiz. Yalnızca `tests/fixtures/` altındaki
//! sentetik ekstreler kullanılır.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use cuzdan_api::{ApiState, router};
use cuzdan_core::budget::Budget;
use cuzdan_core::repository::{InMemoryRepository, RateStore, TransactionRepository};
use cuzdan_core::rules::RuleSet;
use cuzdan_import::format::FormatFile;
use cuzdan_import::registry::FormatRegistry;
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

const API_KEY: &str = "test-anahtari";

fn registry() -> FormatRegistry {
    let file = FormatFile::from_toml_str(include_str!("../../../config/bicimler.toml")).unwrap();
    FormatRegistry::from_format_file(file).unwrap()
}

fn rules() -> RuleSet {
    RuleSet::from_toml_str(include_str!("../../../config/kurallar.toml")).unwrap()
}

fn budget() -> Budget {
    Budget::from_toml_str(include_str!("../../../config/butce.toml")).unwrap()
}

fn app_with<R: TransactionRepository + RateStore + Send + 'static>(repo: R) -> Router {
    let state = ApiState::new(repo, registry(), rules(), budget(), API_KEY.to_string()).unwrap();
    router(state)
}

fn app() -> Router {
    app_with(InMemoryRepository::new())
}

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name);
    std::fs::read(path).unwrap()
}

/// Anahtarlı GET isteği.
fn get(uri: &str) -> Request<Body> {
    Request::get(uri)
        .header("x-api-key", API_KEY)
        .body(Body::empty())
        .unwrap()
}

/// Anahtarlı POST isteği (gövde = ham dosya baytları).
fn post(uri: &str, body: Vec<u8>) -> Request<Body> {
    Request::post(uri)
        .header("x-api-key", API_KEY)
        .body(Body::from(body))
        .unwrap()
}

/// İsteği yönlendiriciye verir; durum kodunu ve JSON gövdeyi döndürür.
async fn send(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
    // `Router` ucuzca klonlanır (içi `Arc`); `oneshot` yönlendiriciyi tükettiği için klon veririz.
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

/// Ana test ekstresini yükleyip uygulamayı hazırlar.
async fn app_with_statement() -> Router {
    let app = app();
    let (status, _) = send(
        &app,
        post(
            "/ice-aktar?bicim=ornek-borc-alacak",
            fixture("ornek_borc_alacak.csv"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    app
}

// ---- Kimlik doğrulama --------------------------------------------------------------------

#[tokio::test]
async fn health_check_needs_no_key() {
    let (status, body) = send(&app(), Request::get("/saglik").body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["durum"], "ok");
}

#[tokio::test]
async fn protected_routes_reject_missing_and_wrong_keys() {
    let app = app();

    let missing = Request::get("/islemler").body(Body::empty()).unwrap();
    let (status, body) = send(&app, missing).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["hata"]["kod"], "yetkisiz");

    let wrong = Request::get("/butce")
        .header("x-api-key", "yanlis")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, wrong).await.0, StatusCode::UNAUTHORIZED);

    // Yanlış anahtarla YAZMA da engellenir ve hiçbir şey kaydedilmez.
    let upload = Request::post("/ice-aktar?bicim=ornek-borc-alacak")
        .header("x-api-key", "yanlis")
        .body(Body::from(fixture("ornek_borc_alacak.csv")))
        .unwrap();
    assert_eq!(send(&app, upload).await.0, StatusCode::UNAUTHORIZED);
    let (_, list) = send(&app, get("/islemler")).await;
    assert_eq!(list["toplam"], 0);
}

#[tokio::test]
async fn empty_api_key_is_refused_at_startup() {
    let result = ApiState::new(
        InMemoryRepository::new(),
        registry(),
        rules(),
        budget(),
        "   ".to_string(),
    );
    assert!(result.is_err());
}

// ---- POST /ice-aktar ---------------------------------------------------------------------

#[tokio::test]
async fn import_reports_counts_and_row_errors_and_is_idempotent() {
    let app = app();
    let uri = "/ice-aktar?bicim=ornek-borc-alacak";

    let (status, first) = send(&app, post(uri, fixture("ornek_borc_alacak.csv"))).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(first["bicim"], "ornek-borc-alacak");
    assert_eq!(first["okunan"], 4);
    assert_eq!(first["eklenen"], 4);
    assert_eq!(first["atlanan"], 0);
    assert_eq!(first["hatali_satirlar"].as_array().unwrap().len(), 2);

    // Aynı dosya ikinci kez: parmak izi sayesinde hiçbir şey eklenmez, 200 döner.
    let (status, second) = send(&app, post(uri, fixture("ornek_borc_alacak.csv"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (second["eklenen"].as_u64(), second["atlanan"].as_u64()),
        (Some(0), Some(4))
    );
}

#[tokio::test]
async fn import_detects_the_format_when_none_is_given() {
    let app = app();
    let (status, body) = send(&app, post("/ice-aktar", fixture("ornek_borc_alacak.csv"))).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["bicim"], "ornek-borc-alacak");
}

#[tokio::test]
async fn import_accepts_excel_uploads() {
    let app = app();
    let (status, body) = send(
        &app,
        post(
            "/ice-aktar?bicim=ornek-excel&dosya_adi=ekstre.xlsx",
            fixture("ornek_excel.xlsx"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(body["eklenen"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn import_errors_map_to_meaningful_status_codes() {
    let app = app();

    let (status, body) = send(&app, post("/ice-aktar", Vec::new())).await;
    assert_eq!(
        (status, &body["hata"]["kod"]),
        (StatusCode::BAD_REQUEST, &Value::from("bos_dosya"))
    );

    let (status, body) = send(
        &app,
        post(
            "/ice-aktar?bicim=yok-boyle-bicim",
            fixture("ornek_borc_alacak.csv"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["hata"]["kod"], "bilinmeyen_bicim");

    let (status, body) = send(&app, post("/ice-aktar", b"merhaba;dunya\n1;2\n".to_vec())).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["hata"]["kod"], "bicim_taninamadi");
}

#[tokio::test]
async fn oversized_uploads_are_rejected() {
    let too_big = vec![b'a'; cuzdan_api::MAX_UPLOAD_BYTES + 1];
    let (status, _) = send(&app(), post("/ice-aktar", too_big)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

// ---- GET /islemler -----------------------------------------------------------------------

#[tokio::test]
async fn transactions_are_listed_with_categories_and_money_in_kurus() {
    let app = app_with_statement().await;
    let (status, body) = send(&app, get("/islemler")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["toplam"], 4);
    let items = body["islemler"].as_array().unwrap();
    let migros = items
        .iter()
        .find(|item| item["aciklama"] == "MİGROS ATAŞEHİR")
        .unwrap();
    assert_eq!(migros["tarih"], "2026-11-03");
    assert_eq!(migros["tutar"]["kurus"], -24_580);
    assert_eq!(migros["kategori"], "Market");
}

#[tokio::test]
async fn transactions_can_be_filtered_by_month_and_category() {
    let app = app_with_statement().await;

    // Türkçe harf ve büyük/küçük harf duyarsız.
    let (_, markets) = send(&app, get("/islemler?kategori=market")).await;
    assert_eq!(markets["toplam"], 2);

    let (_, none) = send(&app, get("/islemler?ay=2020-01")).await;
    assert_eq!(none["toplam"], 0);
    assert_eq!(none["toplam_sayfa"], 0);

    let (_, november) = send(&app, get("/islemler?ay=2026-11&kategori=Maaş")).await;
    assert_eq!(november["toplam"], 1);
}

#[tokio::test]
async fn pagination_splits_results_and_reports_totals() {
    let app = app_with_statement().await;

    let (_, first) = send(&app, get("/islemler?sayfa=1&boyut=3")).await;
    assert_eq!(first["islemler"].as_array().unwrap().len(), 3);
    assert_eq!(
        (first["toplam"].as_u64(), first["toplam_sayfa"].as_u64()),
        (Some(4), Some(2))
    );

    let (_, second) = send(&app, get("/islemler?sayfa=2&boyut=3")).await;
    assert_eq!(second["islemler"].as_array().unwrap().len(), 1);

    // Sayfalar çakışmaz.
    let first_ids: Vec<&Value> = first["islemler"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["id"])
        .collect();
    assert!(!first_ids.contains(&&second["islemler"][0]["id"]));

    let (status, beyond) = send(&app, get("/islemler?sayfa=99&boyut=3")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(beyond["islemler"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn invalid_query_parameters_give_json_400s() {
    let app = app();
    for uri in [
        "/islemler?ay=kasim",
        "/islemler?ay=2026-13",
        "/islemler?sayfa=0",
        "/islemler?boyut=0",
        "/islemler?boyut=201",
        "/islemler?sayfa=abc",
        "/islemler?sayfa=-1",
        "/butce?ay=bozuk",
    ] {
        let (status, body) = send(&app, get(uri)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        assert_eq!(body["hata"]["kod"], "gecersiz_istek", "{uri}");
        assert!(body["hata"]["mesaj"].as_str().unwrap().len() > 5, "{uri}");
    }
}

// ---- GET /rapor/{ay} ---------------------------------------------------------------------

#[tokio::test]
async fn monthly_report_has_totals_categories_and_budget() {
    let app = app_with_statement().await;
    let (status, report) = send(&app, get("/rapor/2026-11")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["ay"], "2026-11");
    assert_eq!(report["islem_sayisi"], 4);
    assert_eq!(report["toplam_gider"]["kurus"], 163_035); // 245,80 + 149,99 + 1.234,56
    assert_eq!(report["toplam_gelir"]["kurus"], 2_500_000);
    // Önceki ay verisi yok: değişim null (sıfıra bölme yok).
    assert!(report["gider_degisimi"].is_null());

    let categories = report["kategoriler"].as_array().unwrap();
    let market = categories
        .iter()
        .find(|c| c["kategori"] == "Market")
        .unwrap();
    assert_eq!(market["toplam"]["kurus"], 148_036);

    // Bütçe: Market limiti 3.000,00; harcanan 1.480,36 → %49,3, normal.
    let market_budget = report["butce"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["kategori"] == "Market")
        .unwrap();
    assert_eq!(market_budget["seviye"], "normal");
    assert_eq!(market_budget["kullanim"]["metin"], "49,3%");
    assert_eq!(market_budget["kalan"]["kurus"], 300_000 - 148_036);
}

#[tokio::test]
async fn report_errors_are_400_for_bad_month_and_404_for_empty_month() {
    let app = app_with_statement().await;

    let (status, body) = send(&app, get("/rapor/kasim")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["hata"]["kod"], "gecersiz_istek");

    let (status, body) = send(&app, get("/rapor/2020-01")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["hata"]["kod"], "bulunamadi");
}

// ---- GET /butce --------------------------------------------------------------------------

#[tokio::test]
async fn budget_defaults_to_the_latest_month() {
    let app = app_with_statement().await;
    let (status, body) = send(&app, get("/butce")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ay"], "2026-11");
    assert_eq!(body["durumlar"].as_array().unwrap().len(), 4);

    let (_, explicit) = send(&app, get("/butce?ay=2026-11")).await;
    assert_eq!(explicit["durumlar"], body["durumlar"]);
}

#[tokio::test]
async fn budget_on_empty_database_is_404_but_explicit_month_works() {
    let app = app();
    let (status, body) = send(&app, get("/butce")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["hata"]["kod"], "bulunamadi");

    // Ay açıkça verilirse "harcama yok" geçerli bir cevaptır.
    let (status, body) = send(&app, get("/butce?ay=2026-11")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["durumlar"][0]["harcanan"]["kurus"], 0);
}

// ---- Eşzamanlılık ve gerçek depo ---------------------------------------------------------

/// Gerçek SQLite deposuyla, aynı anda çok sayıda istek: kilit ve `spawn_blocking` doğru çalışmalı.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_requests_against_sqlite_all_succeed() {
    let dir = tempfile::tempdir().unwrap();
    let repo = cuzdan_store::SqliteRepository::open(dir.path().join("api.db")).unwrap();
    let app = app_with(repo);

    let (status, _) = send(
        &app,
        post(
            "/ice-aktar?bicim=ornek-borc-alacak",
            fixture("ornek_borc_alacak.csv"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // [OGREN] `tokio::spawn` her isteği ayrı bir görev yapar; `JoinHandle`'ı `.await` edince
    // görevin sonucunu alırız. Görevin içine `app` KLONU taşınır (`move`): görev `'static`
    // olmak zorunda olduğundan `&app` ödünç veremeyiz.
    let mut handles = Vec::new();
    for i in 0..24 {
        let app = app.clone();
        handles.push(tokio::spawn(async move {
            let uri = if i % 2 == 0 {
                "/islemler"
            } else {
                "/rapor/2026-11"
            };
            send(&app, get(uri)).await.0
        }));
    }
    for handle in handles {
        assert_eq!(handle.await.unwrap(), StatusCode::OK);
    }
}

#[tokio::test]
async fn data_survives_across_requests_on_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    let repo = cuzdan_store::SqliteRepository::open(dir.path().join("api.db")).unwrap();
    let app = app_with(repo);

    send(&app, post("/ice-aktar", fixture("ornek_borc_alacak.csv"))).await;
    let (_, body) = send(&app, get("/islemler")).await;
    assert_eq!(body["toplam"], 4);
}

// ---- M10: yabancı para birimli ekstre ----------------------------------------------------

fn repo_with_usd_rate() -> InMemoryRepository {
    let mut repo = InMemoryRepository::new();
    let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
    let rate = cuzdan_core::currency::DailyRate::new(
        day,
        cuzdan_core::currency::Currency::Usd,
        "34.1856".parse().unwrap(),
    )
    .unwrap();
    repo.save_rates(&[rate]).unwrap();
    repo
}

#[tokio::test]
async fn usd_statement_without_rates_is_a_clear_422_and_stores_nothing() {
    let app = app();
    let (status, body) = send(&app, post("/ice-aktar", fixture("ornek_usd.csv"))).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["hata"]["kod"], "kur_bulunamadi");
    assert!(
        body["hata"]["mesaj"]
            .as_str()
            .unwrap()
            .contains("cuzdan kur guncelle")
    );

    let (_, list) = send(&app, get("/islemler")).await;
    assert_eq!(list["toplam"], 0);
}

#[tokio::test]
async fn usd_statement_is_converted_and_the_original_amount_is_exposed() {
    let app = app_with(repo_with_usd_rate());
    let (status, imported) = send(&app, post("/ice-aktar", fixture("ornek_usd.csv"))).await;
    assert_eq!(status, StatusCode::CREATED, "{imported}");
    assert_eq!(imported["bicim"], "ornek-usd");

    let (_, list) = send(&app, get("/islemler")).await;
    let amazon = list["islemler"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["aciklama"] == "AMAZON MARKETPLACE")
        .unwrap();
    assert_eq!(amazon["tutar"]["kurus"], -42_732); // -12,50 USD × 34,1856
    assert_eq!(amazon["orijinal"]["para_birimi"], "USD");
    assert_eq!(amazon["orijinal"]["kurus"], -1_250);
    assert_eq!(amazon["orijinal"]["metin"], "-12,50 USD");

    // TL işlemlerinde `orijinal` null.
    send(
        &app,
        post(
            "/ice-aktar?bicim=ornek-borc-alacak",
            fixture("ornek_borc_alacak.csv"),
        ),
    )
    .await;
    let (_, list) = send(&app, get("/islemler?kategori=Maaş")).await;
    assert!(list["islemler"][0]["orijinal"].is_null());

    // Rapor TL karşılıklarıyla çalışır.
    let (status, report) = send(&app, get("/rapor/2026-11")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(report["toplam_gider"]["kurus"].as_i64().unwrap() > 0);
}
