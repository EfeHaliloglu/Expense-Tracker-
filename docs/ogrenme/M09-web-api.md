# M09 — Web API (async)

## 1. Bu aşamada ne yaptık?
`cuzdan api` bir HTTP sunucusu başlatıyor. Aynı çekirdek ve aynı veritabanı artık üç yüzle sunuluyor: CLI, TUI ve JSON API. `GET /islemler` (ay, kategori, sayfalama), `GET /rapor/2026-11`, `GET /butce` ve `POST /ice-aktar` (dosya yükleme) çalışıyor; hepsi `x-api-key` başlığı ister (`/saglik` hariç). Hatalar anlamlı HTTP durum kodları ve tek biçimli JSON gövdeyle dönüyor. API anahtarı komut satırında değil `CUZDAN_API_KEY` ortam değişkeninde.

```bash
export CUZDAN_API_KEY=gizli-bir-anahtar
cargo run -- api                       # http://127.0.0.1:3000
curl -H "x-api-key: $CUZDAN_API_KEY" "localhost:3000/islemler?kategori=market&sayfa=1&boyut=20"
```

## 2. Kodu okuma sırası
1. `crates/cuzdan-api/src/service.rs`: HTTP'den habersiz iş mantığı. `PageRequest::new` (doğrulayarak oluşturma), `list_transactions` (süz, say, sayfala), `monthly_report`, `budget_statuses`, `import_statement`. Önce bunu oku: tanıdık kavramlar, sadece yeni bir giriş yüzü.
2. `crates/cuzdan-api/src/state.rs`: `ApiState<R>` ve **`run_blocking`** (bu aşamanın kalbi: `spawn_blocking` + `Mutex` + hata dönüşümü). `[OGREN]` yorumlarındaki `std` ve `tokio` Mutex farkını oku.
3. `crates/cuzdan-api/src/handlers.rs`: extractor'lar (`State`, `Query`, `Path`, `Bytes`), `parse_query`, dört handler. Handler'ların ne kadar ince olduğuna bak.
4. `crates/cuzdan-api/src/error.rs`: `ServiceError` ve `ApiError`, `IntoResponse` ve durum kodu eşlemesi (`describe_service_error`; joker `_` yok).
5. `crates/cuzdan-api/src/dto.rs`: `Serialize` türetme ve `#[serde(rename)]`; çekirdek tiplerinden DTO'ya çeviri (`From`).
6. `crates/cuzdan-api/src/auth.rs`: middleware ve sabit zamanlı karşılaştırma.
7. `crates/cuzdan-api/src/lib.rs`: `router<R>`, rotaların ve katmanların (layer) sırası; `src/server.rs`: runtime, dinleyici, kibar kapanış.
8. `crates/cuzdan-api/tests/api.rs`: `oneshot` ile port açmadan testler; `send` yardımcısı; eşzamanlılık testi.
9. `crates/cuzdan-cli/src/main.rs` içinde `run_api` ve `crates/cuzdan-cli/tests/cli_api.rs`: gerçek süreç + gerçek TCP.
10. Küçük ama önemli: `crates/cuzdan-import/src/parser.rs` içinde `trait StatementParser: Send + Sync`.

**Kavram haritası:**
- `Future` tembeldir, runtime, `async`/`.await`: `server.rs` (`[OGREN]` + `[KIYAS]`)
- `Send`, `Sync`, `'static` neden isteniyor: `lib.rs` (`router` sınırları), `parser.rs` (üst-trait)
- `Arc` ile paylaşım ve `Arc::clone`: `state.rs`
- `std::sync::Mutex` ve `tokio::sync::Mutex`: `state.rs`
- Blocking kodun runtime'ı kilitlemesi: `state.rs` (`[DIKKAT]`)
- Extractor'lar: `handlers.rs`
- `IntoResponse` ve hata eşleme: `error.rs`
- Middleware: `auth.rs` + `lib.rs` (`from_fn_with_state`, `layer` sırası)
- Katmanlı servis: handler → service → repository

## 3. Tasarım kararları
- [0014](../kararlar/0014-async-ve-veritabani-erisimi.md): Depo senkron kalır, `spawn_blocking` + `Mutex`; alternatifler (havuz, `sqlx`, async trait) ve neden seçilmedikleri; ham gövde yükleme; DTO'lar; API anahtarı.
- **Trait'lerde `async fn` ve dyn uyumluluğu (roadmap sorusu):** Rust 1.75'ten beri trait'te `async fn` yazılabilir, ama böyle bir trait **`dyn` uyumlu değildir**: her uygulama farklı bir Future tipi döndürür, boyutu bilinmeyen bir dönüş tipiyle vtable kurulamaz (M06'daki E0038 ile aynı aile). `Box<dyn AsyncTrait>` isteniyorsa `async-trait` crate'i Future'ları `Box<dyn Future>`'a sarar (her çağrıda heap tahsisi). Bizim durumumuzda trait'i async yapmak CLI/TUI'yi de etkilerdi; bu da seçenek 3'ü eledi.
- **Alıştırma yapıldı:** `GET /islemler` sayfalama (`?sayfa=2&boyut=50`; `PageRequest` doğrulayarak oluşturulur, taşma güvenli, aralık dışı sayfa boş liste döner, `toplam_sayfa` hesaplanır). Sonraki alıştırma: `ETag`/`Last-Modified` ile koşullu istek, ya da imleç (cursor) tabanlı sayfalama.
- **Kaynak adlandırma:** URL'ler Türkçe ve çoğul/ad (`/islemler`, `/butce`); fiil yok. `/rapor/{ay}` bir kaynağın kendisi (ay), `/ice-aktar` bir komut (REST'e tam oturmaz; "içe aktarma işi" bir kaynak olarak modellenebilir, Fikir Havuzu).
- **Durum kodları:** 200/201 (201 yalnızca yeni kayıt eklendiyse; aynı dosyayı tekrar yüklemek 200 + `eklenen: 0`, yani istek tekrarlanabilir/idempotent), 400 (kötü girdi), 401 (anahtar), 404 (o ay işlem yok), 413 (dosya çok büyük), 422 (dosya tanınamadı/okunamadı), 500 (iç hata, ayrıntı sızdırılmaz).

## 4. Derleyici günlüğü

**E0277: `dyn StatementParser` iş parçacıkları arasında paylaşılamaz**
```text
error[E0277]: `(dyn StatementParser + 'static)` cannot be shared between threads safely
  --> crates\cuzdan-api\src\state.rs:92:46
   |  let joined = tokio::task::spawn_blocking(move || { ... })
   = help: the trait `Sync` is not implemented for `(dyn StatementParser + 'static)`
error[E0277]: `(dyn StatementParser + 'static)` cannot be sent between threads safely
   = help: the trait `Send` is not implemented for `(dyn StatementParser + 'static)`
```
Neden: `ApiState`, içinde `FormatRegistry` taşıyor; o da `Vec<Box<dyn StatementParser>>` tutuyor. `spawn_blocking`'e verilen iş başka bir iş parçacığında çalışır, yani yakaladığı her şey `Send` (ve `Arc` ile paylaşılıyorsa `Sync`) olmalı. `dyn Trait` somut tipi SİLER; derleyici arkasındaki tipin `Rc` gibi iş parçacığı güvensiz bir şey olup olmadığını bilemez ve temkinli davranıp reddeder. İlk iki satır aynı kökün iki yüzüdür (`Send` taşımak, `Sync` paylaşmak için). Çözüm: `trait StatementParser: Send + Sync` (üst-trait sınırı). Artık her uygulama bu özellikleri sağlamak zorunda; mevcutlar düz veri tuttuğu için otomatik sağlıyor. Öğrettiği: `Send`/`Sync` otomatik (auto) trait'lerdir; tip silince bilgi de kaybolur, bunu trait tanımında geri vermeniz gerekir. `dyn Trait + Send + Sync` yazmak alternatiftir, ama sınırı trait'e koymak her kullanım yerinde tekrarı önler.

**"future cannot be sent between threads safely" (deney, kod geri alındı)**
`std::sync::Mutex` kilidini `.await` boyunca tutan bir görev yazıp `tokio::spawn`'a verdim:
```text
error: future cannot be sent between threads safely
   = help: the trait `Send` is not implemented for `std::sync::MutexGuard<'_, i32>`
note: future is not `Send` as this value is used across an await
 77 |   let guard = shared.lock()...;
    |       ----- has type `std::sync::MutexGuard<'_, i32>` which is not `Send`
 78 |   tokio::task::yield_now().await;
    |                            ^^^^^ await occurs here, with `guard` maybe used later
```
Neden: `.await` noktasında görev durup başka bir iş parçacığında devam edebilir; ama `std::sync::MutexGuard` kilidi alan iş parçacığına bağlıdır, `Send` değildir. Derleyici "kilidi tutarak await etme" hatasını DERLEME zamanında yakalıyor; C#'ta bu, `lock` içinde `await` yazınca "CS1996: Cannot await in the body of a lock statement" ile benzer biçimde yakalanır; ama farklı bir mekanizmayla (Rust'ta tip sistemi, C#'ta özel kural). Çözüm iki yönlüdür: kilidi `await`'ten önce bırak (bizim yaptığımız: kilit hiç async kodda değil, senkron `spawn_blocking` bloğunda) ya da `tokio::sync::Mutex` kullan. Hata mesajındaki "has type ... which is not `Send`" ve "await occurs here" satırları, hatanın nerede doğduğunu çok iyi gösteriyor; async hatalarında bunlara bak.

**`unused_workspace_dependencies` uyarısı (gerçek)**
Yeni crate'i `[workspace.dependencies]`'e ekleyip henüz hiçbir üyenin bağımlılığı yapmayınca Cargo uyardı; `cuzdan-cli` bağımlılık olunca kayboldu (M08'de de aynısı olmuştu).

**Bilinçli not: oneshot ve `Router` klonu**
`oneshot` servisi tüketir; `Router` içi `Arc` olduğu için `clone()` ucuzdur ve gerçekten doğru çözümdür. Testlerdeki `app.clone()` borrow checker'ı susturmak değil, "her istek kendi servis kopyasını alır" semantiğidir (gerçek sunucuda da axum her bağlantı için böyle yapar).

## 5. İleri okuma
- The Rust Book: Bölüm 16 (Fearless Concurrency: `Send`/`Sync`, `Arc`, `Mutex`) ve Bölüm 17 (async/await, Future, `Pin` temelleri)
- Asynchronous Programming in Rust (async book): "Why Async?" ve "Under the Hood: Executing Futures"
- tokio eğitimi (tokio.rs/tokio/tutorial): "Shared state" (std vs tokio Mutex) ve "Bridging with sync code" (`spawn_blocking`)
- axum belgeleri: `extract` modülü, `middleware::from_fn`, "Error handling" ve `IntoResponse`
- `tower::ServiceExt::oneshot` ve `Service` trait'i (axum'un altındaki soyutlama)
- serde: "Attributes" (`rename`, `rename_all`)
