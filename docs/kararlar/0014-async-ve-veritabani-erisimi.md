# 0014 — Async web katmanı ve senkron veritabanı erişimi

- Durum: Kabul edildi
- Aşama: M09

## Bağlam
HTTP API'si `axum` + `tokio` ile yazılıyor: yani handler'lar `async fn` ve az sayıda "işçi" iş parçacığında çalışıyor. Ama depomuz (`TransactionRepository`, `SqliteRepository`) **senkron**: `rusqlite` çağrıları iş parçacığını bloklar. Bloklayan bir çağrıyı doğrudan handler'da yaparsak o işçi iş parçacığı disk bitene kadar başka hiçbir isteğe hizmet veremez; birkaç yavaş sorgu bütün sunucuyu dondurur. Soru: senkron depoyu async dünyada nasıl kullanırız ve `TransactionRepository` trait'i senkron mu kalmalı, async mi olmalı?

## Seçenekler
1. **Depoyu senkron bırak, çağrıları `spawn_blocking` ile sar, tek bağlantıyı `std::sync::Mutex` ile koru.**
   - Artı: Core, CLI, TUI ve testler hiç değişmez; trait'in tek bir tanımı var; `rusqlite` bağlantısı zaten tek ve seri. Yeni bağımlılık yok.
   - Eksi: Her istek bloklama havuzundan bir iş parçacığı alır ve aynı kilidi bekler, yani veritabanı erişimi **seri**dir (okumalar da). Çok yüksek eşzamanlı okuma yükünde darboğaz olur.
2. **Bağlantı havuzu** (`r2d2`/`deadpool`) + `spawn_blocking`.
   - Artı: okumalar paralel (SQLite WAL modunda), yazma serisi korunur.
   - Eksi: yeni bağımlılık, havuz yapılandırması; `:memory:` veritabanı bağlantı başına ayrı olduğu için testler zorlaşır. Bu uygulamanın yükü (tek kullanıcı, kişisel finans) için gereksiz.
3. **Async sürücü (`sqlx`)** ve `TransactionRepository`'yi async yapmak.
   - Artı: "doğru" async, iş parçacığı bloklamaz, havuz hazır.
   - Eksi: **trait'i her yerde async yapmak** CLI ve TUI'yi de async'e zorlar (ya da iki trait gerekir); trait'lerde `async fn` ve `dyn` uyumluluğu ek karmaşıklık getirir (async fn'li trait doğrudan `dyn` olamaz); mevcut SQLite sözleşme testleri ve 28 depo testi yeniden yazılır; `sqlx` büyük bir bağımlılıktır. Kazanç, bu ölçekte ölçülebilir değildir.
4. **Her istek için yeni bağlantı açmak** (bağlantıyı paylaşmamak).
   - Artı: kilit yok.
   - Eksi: her istekte dosya açma/şema denetimi; bellek içi test deposu ile uyumsuz.

## Karar
**Seçenek 1.** Depo trait'i **senkron kalır**. API tarafında:
- `ApiState<R>` depoyu `std::sync::Mutex<R>` içinde tutar.
- Bütün depo çalışması tek bir yerden, `state::run_blocking` ile `tokio::task::spawn_blocking` içinde yapılır; kilit yalnızca bu senkron blok boyunca tutulur, **hiçbir `.await` boyunca tutulmaz** (bu yüzden `tokio::sync::Mutex` değil `std::sync::Mutex`).
- İş mantığı (`service` modülü) senkron ve HTTP'den habersizdir; handler yalnızca ayrıştırır ve çağırır. Servis fonksiyonları `InMemoryRepository` ile doğrudan, async olmadan test edilir.
- Girdi doğrulaması (ay, sayfa, boyut) bloklama havuzuna girmeden handler'da yapılır: geçersiz istek ucuza reddedilir.
- Kilit zehirlenmesi (`PoisonError`) ve `JoinError` istemciye sızdırılmaz, 500 + günlük olur.

**Yan karar (dosya yükleme):** `multipart` yerine ham gövde (`--data-binary`) + sorgu parametreleri; ek crate yok, saldırı yüzeyi küçük, üst sınır `MAX_UPLOAD_BYTES` (10 MiB, aşılırsa 413).

**Yan karar (JSON sözleşmesi):** Çekirdek tiplerine `Serialize` eklenmedi; API'nin DTO'ları (`dto.rs`) ayrı. Alan modeli değişince istemciler kırılmasın. Para her zaman `{kurus: i64, metin: String}` (ADR 0001: `f64` yok). JSON anahtarları Türkçe, ASCII.

**Yan karar (kimlik doğrulama):** Tek paylaşılan `x-api-key` başlığı, sabit zamanlı karşılaştırma; anahtar komut satırından değil `CUZDAN_API_KEY` ortam değişkeninden okunur ve günlüğe asla yazılmaz. `/saglik` anahtarsızdır. Varsayılan dinleme adresi `127.0.0.1`.

## Sonuçlar
- Kolaylaştırdı: M01–M08'in tamamı değişmeden yeniden kullanıldı (CLI, TUI ve API aynı çekirdek ve aynı port). Tek bir kilit olduğu için yarış ve kilitlenme akıl yürütmesi basit. Testler gerçek port açmadan (`tower::ServiceExt::oneshot`) çalışıyor.
- Zorlaştırdı / sınırlar: (1) Depo erişimi seridir; ölçülmüş bir ihtiyaç doğarsa Seçenek 2'ye (havuz + WAL) geçilir; `ApiState`'in arkasındaki tek yer değişir. (2) Uzun süren bir içe aktarma (büyük Excel) kilidi tutarken diğer istekler bekler. (3) `StatementParser` trait'ine `Send + Sync` üst-trait sınırı eklemek zorunda kaldık (ADR gerektirmeyecek kadar küçük, ama ileride `Rc` kullanan bir ayrıştırıcı yazılamaz). (4) Anahtar tek ve paylaşımlı; kullanıcı başına kimlik, anahtar döndürme (rotation) ve istek hızı sınırı (rate limiting) yok. (5) TLS yok: yalnızca yerel kullanım ya da TLS sonlandıran bir ters vekil arkasında.
- İleride değişebilir: Birden çok kullanıcı ya da yüksek eşzamanlı okuma gelirse havuz; trait'in async hâli gerekirse (örn. uzak bir veritabanı) `TransactionRepository` ikinci bir `AsyncTransactionRepository` ile birlikte yaşayabilir.
