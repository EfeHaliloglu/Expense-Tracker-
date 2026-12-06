# M10 — Bildirimler, arka plan işleri ve çoklu para birimi

## 1. Bu aşamada ne yaptık?
Uygulama artık dolar/euro/sterlin ekstresi alabiliyor: `cuzdan kur guncelle` TCMB'nin günlük kurlarını indirip veritabanına yazar, yabancı para ekstresi işlem gününün kuruyla TL'ye çevrilerek kaydedilir ve orijinal tutar (`-427,32 ₺ (-12,50 USD)`) yanında gösterilir; kur yoksa hiçbir şey yazılmaz ve ne yapılacağı söylenir. `cuzdan servis` uzun süre çalışır: kurları günlük yeniler, bütçeyi saatlik denetler, uyarı ya da aşımda Telegram'a (ayarlı değilse günlüğe) bildirim yollar; aynı uyarı iki kez gitmez, ağ hatasında geri çekilmeyle yeniden dener, Ctrl+C ile yarım iş bırakmadan kapanır.

## 2. Kodu okuma sırası
1. `cuzdan-core/src/currency.rs`: `Currency`, `CurrencyAmount` (`Add` yok, `checked_add` var), `Rate` (mikro-TL tamsayı), `RateTable::convert`, `convert_statement` (hepsi ya da hiçbiri).
2. `cuzdan-core/src/alerts.rs`: `AlertKey`, `BudgetAlert::message`, `collect_alerts`, `AlertLog` portu (`claim`/`release`). Ardından `transaction.rs` (`original`) ve `fingerprint.rs` (orijinal tutardan parmak izi).
3. `cuzdan-store/src/sqlite.rs`: `MIGRATIONS` (göç 2), `impl RateStore`, `impl AlertLog`; `tests/repository_contract.rs` yeni sözleşme testleri.
4. `cuzdan-import`: `StatementParser::currency()`, `format.rs` `currency` alanı, `config/bicimler.toml` içindeki `ornek-usd`.
5. `cuzdan-worker/src/retry.rs` (geri çekilme ve iptal), `tcmb.rs` (XML ayrıştırma + `RateProvider`), `notify.rs` (`Notifier`, Telegram), `jobs.rs` (işler ve `deliver_alert`), `service.rs` (`run_service`, `JoinSet`, `select!`).
6. `cuzdan-cli/src/main.rs`: `run_rates`, `run_service`, `run_import` içindeki çevirme; testler: `cuzdan-worker/tests/*.rs`, `cuzdan-cli/tests/cli_currency.rs`.

## 3. Tasarım kararları
- Para birimi modeli: TL `Money` tek toplanabilir tip, yabancı tutar etiketli ayrı tip, çeviri içe aktarımda. [ADR 0015](../kararlar/0015-coklu-para-birimi-modeli.md). Dürüst not: ROADMAP "Money'ye para birimi ekle (büyük refactor)" diyordu; bilinçli olarak yapmadık, çünkü `+` hata döndüremez ve ~100 çağrı yerini gereksiz yere etkilerdi. Bedeli: bir hesabın kendi biriminde bakiyesini tutmuyoruz.
- Bildirim teslimi: önce atomik `claim`, sonra gönder, başarısızlıkta `release`. [ADR 0016](../kararlar/0016-bildirim-teslim-garantisi.md).
- Dış dünya port arkasında: çekirdek `tokio`/`reqwest` bilmez (`cargo tree` ile doğrulandı); `RateProvider` ve `Notifier` worker'dadır, testte sahtesi yazılır.
- Yeni crate'ler ve neden: `reqwest` (HTTP istemcisi; alternatif `ureq` senkron, bizim servis zaten async; `hyper` doğrudan fazla düşük seviye), `quick-xml` + serde (TCMB XML'i; `serde-xml-rs` bakımı zayıf, elle ayrıştırma kırılgan), `tokio-util` (`CancellationToken`; alternatif elle `watch` kanalı, daha çok kod), `wiremock` (yalnızca test; gerçek ağa çıkmadan 500/zaman aşımı üretir).

## 4. Derleyici günlüğü
- **E0369 / E0308: `usd + eur`, `Money + CurrencyAmount`**: `cannot add CurrencyAmount to CurrencyAmount`, `expected Money, found CurrencyAmount`. Kasıtlı deney. Neden: `CurrencyAmount` `Add` uygulamıyor; `Money::add` yalnızca `Money` alıyor. Öğrettiği: "yanlış toplamayı imkânsız kıl" bazen bir trait'i **hiç yazmamaktır**; hata çalışma zamanına kalmadan derlemede çıkar.
- **reqwest özellik adı**: `rustls-tls` özelliği 0.13'te yok (`package does not have that feature`). 0.13'te adı `rustls`; dokümanı/`Cargo.toml`'u okumadan eski örnekten kopyalamak sürüm uyumsuzluğuna götürür.
- **`async fn` in trait ve `dyn`**: `trait Notifier { async fn send(..) }` yazılabilir ama `dyn Notifier` olamaz (dönüş tipi her uygulamada farklı bir `Future`). Çözüm: genel tip (`N: Notifier`) ve gerçek çalışma zamanı seçimi gereken tek yerde `AnyNotifier` enum'u. Trait'te `-> impl Future<Output = ..> + Send` yazdık ki `tokio::spawn` işleri kabul etsin; yalın `async fn` `Send` garantisi vermez. M06'daki trait object'e alternatif: **enum dispatch**.
- **Token sızıntısı (derleyici değil, tasarım hatası)**: Telegram token'ı URL yolunda (`/bot<TOKEN>/sendMessage`); `reqwest::Error` `Display`'i URL'yi basar, yani günlüğe token sızardı. Çözüm: `error.without_url()` ve elle yazılmış, token'ı gizleyen `Debug`; wiremock testi hata mesajında token olmadığını doğrular.
- **Sanal saat gerçek soketle çalışmaz**: `#[tokio::test(start_paused = true)]` `retry` testlerinde mükemmel (saniyelerce bekleme anında geçer) ama wiremock testlerinde istek takıldı: sanal saat, gerçek IO beklerken ilerleyip zaman aşımlarını erken tetikliyor. Kural: saf mantık için sanal saat, gerçek ağ/soket için milisaniyelik gerçek bekleme.
- **`unused_workspace_dependencies`**: `[workspace.dependencies]`'e eklenen `cuzdan-worker`, bir üye kullanana kadar uyarı verdi. Bağımlılık ancak kullanıldığında beyan edilir.
- **E0432 `chrono`**: CLI `render_rates` içinde `NaiveDate` kullanınca `unresolved import chrono`. Çalışma alanı bağımlılığı bir crate'e `chrono.workspace = true` ile **ayrıca** eklenmeli; yalnızca `[dev-dependencies]`'te olması yetmez (testler görür, ikili görmez).
- **`MutexGuard` ve `await`** (M09'dan hatırlatma): `jobs.rs`'te kilit hiçbir zaman `await` boyunca tutulmaz; ağ çağrısı kilitsiz, depo yazımı `spawn_blocking` içinde.

## 5. İleri okuma
- Rust Book: bölüm 16 (eşzamanlılık), bölüm 17 (async).
- tokio eğitimi: `select!`, `mpsc`, graceful shutdown; `tokio_util::sync::CancellationToken` dokümanı; `JoinSet`.
- "Async fn in traits" (Rust blog, 1.75) ve `trait_variant` crate'i.
- AWS Architecture Blog: "Exponential Backoff And Jitter" (bizde jitter yok, Fikir Havuzu'nda).
- `quick-xml` serde bölümü (`@attribute` ve `$text` kuralları), wiremock README.
