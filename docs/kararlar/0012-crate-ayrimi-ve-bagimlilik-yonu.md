# 0012 — Crate ayrımı ve bağımlılık yönü

- Durum: Kabul edildi
- Aşama: M07

## Bağlam
Tek crate'te 20+ modül vardı ve her şey birbirini görebiliyordu: `report` modülü kağıt üzerinde `rusqlite`'ı çağırabilirdi, `rules` `calamine`'e dokunabilirdi. Bağımlılık yönünü yalnızca disiplinle korumak, kod büyüdükçe bozulur. Yöntemi derleyiciye zorlatmak istiyoruz. M08 (TUI) ve M09 (API) yeni "giriş yüzleri" ekleyecek; ikisi de aynı çekirdeği kullanmalı.

## Seçenekler
- **Tek crate, modüllerle ayrım**: Basit; ama `pub`/`pub(crate)` aynı crate içinde her yere izin verir. Bir modül yanlışlıkla başka bir kenara bağlanırsa derleyici itiraz etmez.
- **Workspace, dört crate** ← seçilen: `cuzdan-core`, `cuzdan-import`, `cuzdan-store`, `cuzdan-cli`. Bir crate yalnızca `Cargo.toml`'unda yazdığı bağımlılıkları görebilir; yazılmayanı `use` etmek DERLENMEZ (E0432).
- **Daha ince ayrım (örn. rapor, bütçe ayrı crate)**: Gereksiz; tek bir değişim nedeni olan parçaları ayırmak karmaşıklıktan başka bir şey kazandırmaz.
- **Feature flag'lerle tek crate**: Bağımlılığı koşullu yapar ama kodun hangi parçasının hangi bağımlılığı kullandığını göstermez; sınır yine gevşek.

## Karar
Hexagonal mimari (port & adapter):
- **`cuzdan-core` (iç altıgen):** alan modeli, kurallar, rapor, bütçe ve **port**lar (`TransactionRepository` trait'i). Bağımlılıkları: `chrono` (yalnızca takvim, saat okuma yok), `regex`, `serde`, `toml` (yalnızca METİN ayrıştırır), `thiserror`, `tracing` (olay bildirir, yazmaz). Dosya, ağ, veritabanı, terminal crate'i YOK; `cargo tree -p cuzdan-core` bunu kanıtlar.
- **`cuzdan-import` (adaptör):** CSV ve Excel okuyucuları, biçim yapılandırması, kodlama, algılama. Çekirdeğe bağlıdır (`Money`, `Transaction` üretir); çekirdek bunu bilmez.
- **`cuzdan-store` (adaptör):** `TransactionRepository`'nin SQLite gerçekleştirmesi. Modül özel, yalnızca `SqliteRepository` re-export edilir.
- **`cuzdan-cli` (giriş yüzü):** clap, tablo çıktısı, `main`. Üç crate'i birbirine bağlayan tek yer; hatayı `anyhow` ile sunar.

**Bağımlılık yönü:** `cli → {import, store} → core`. `import` ile `store` birbirini görmez. Port (trait) çekirdekte, gerçekleştirme kenarda durur: bağımlılığın tersine çevrilmesi (DIP) budur; `store` çekirdeğe bağlıdır, çekirdek `store`'a değil.

**Hataların bölünmesi:** `MoneyParseError`, `CategoryError`, `RuleError`, `YearMonthError`, `BudgetError`, `RepositoryError` alan kuralları olduğu için çekirdekte; `DecodeError`, `ConfigError`, `ImportError`, `RowError` dosya biçimi hataları olduğu için `cuzdan-import`'ta. `RepositoryError` zaten `rusqlite`'ı bilmiyordu (ADR 0008), taşıma bu yüzden temiz geçti.

**Ortak ayarlar:** Sürümler `[workspace.dependencies]`, lint kuralları `[workspace.lints]` altında; her crate `workspace = true` ile alır. Lint: `unsafe_code = "forbid"`, `unwrap_used`/`dbg_macro`/`todo` = deny (CLAUDE.md kuralının derleyiciye zorlatılması; testlerde `clippy.toml` ile serbest).

**Veri ve testler:** `config/` ve `tests/fixtures/` depo kökünde kalır (birden çok crate'in testi kullanır). Entegrasyon testleri ait olduğu crate'te (`crates/*/tests/`): sözleşme testi `store`'da, fixture/algılama testleri `import`'ta, uçtan uca CLI testleri `cli`'da. Testler köke `CARGO_MANIFEST_DIR/../..` ile ulaşır.

## Sonuçlar
- Kolaylaştırdı: Sınırlar derleyiciyle korunuyor; M08/M09 yalnızca `cuzdan-core` (+ gerekirse adaptörler) üzerine kurulacak. Yeni bir depo ya da yeni bir dosya biçimi, çekirdeğe dokunmadan yeni bir crate ya da modüldür.
- Zorlaştırdı: Her yeni bağımlılık için doğru crate'i seçmek gerekiyor; modüller arası `pub` yüzeyi daha dikkatli tasarlanmalı (crate sınırı `pub(crate)` ile `pub` arasındaki farkı gerçek kılar). Derleme birkaç saniye uzar (daha çok crate).
- Sınırlar: `cuzdan-core`'daki `rules`/`budget` TOML metnini ayrıştırdığı için `toml`'a bağlı; bunu "IO" saymadık (dosya açmıyor). Daha katı bir yorum bu iki ayrıştırmayı bir kenar crate'e taşırdı. `ImportReport` ve `RowError` import crate'inde; M09'da API aynı tipleri kullanacaksa `cuzdan-import`'a bağımlı olması gerekecek (kabul edilebilir: API zaten bir giriş yüzü).
- İleride: M09'da `cuzdan-api` yeni bir giriş yüzü olarak eklenir; `cuzdan-cli` ile aynı üç crate'i kullanır.
