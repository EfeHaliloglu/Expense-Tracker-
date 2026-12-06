# M07 — Workspace ve hexagonal mimari

## 1. Bu aşamada ne yaptık?
Davranış hiç değişmedi: aynı komutlar, aynı çıktılar, aynı 255 test geçiyor (artı yeni bir günlük testi). Değişen, kodun nerede durduğu: tek crate dört crate'e bölündü ve bölünme derleyiciyle korunuyor. `cuzdan-core` dosya, ağ, veritabanı ya da terminal bilmiyor; bunlara dokunmaya çalışırsan kod derlenmiyor. Ek olarak `RUST_LOG=debug cargo run -- ice-aktar ...` ile ne olup bittiğini (hangi biçim seçildi, kaç işlem kaydedildi) stderr'de görebiliyorsun.

## 2. Kodu okuma sırası
1. Kök `Cargo.toml`: sanal workspace, `[workspace.dependencies]`, `[workspace.lints]`.
2. `crates/cuzdan-core/Cargo.toml` (kısa bağımlılık listesi) ve `src/lib.rs` (`pub mod`'lar ve `pub use` re-export'ları).
3. `crates/cuzdan-core/src/repository.rs`: `TransactionRepository` trait'i = PORT. `InMemoryRepository` çekirdekte; `crates/cuzdan-store/src/lib.rs` + `sqlite.rs` = ADAPTÖR.
4. `crates/cuzdan-import/src/lib.rs`, sonra `error.rs` (hataların bölünmesi: neden `RowError` burada, `MoneyParseError` orada).
5. `crates/cuzdan-cli/src/main.rs`: üç crate'in birleştiği tek yer; `init_logging` fonksiyonu.
6. `crates/cuzdan-store/tests/repository_contract.rs`: aynı sözleşme testi iki adaptöre. `crates/cuzdan-cli/tests/cli_import.rs` sonundaki günlük testi.

**Eski dosya yolları → yeni yollar** (M00-M06 notlarında `src/...` yazıyor):

| Eski | Yeni |
|---|---|
| `src/{money,category,transaction,month,percent,normalize,rules,summary,report,budget,fingerprint,repository,demo}.rs` | `crates/cuzdan-core/src/` |
| `src/error.rs` | bölündü: alan hataları `cuzdan-core/src/error.rs`, dosya hataları `cuzdan-import/src/error.rs` |
| `src/{encoding,format,parser,excel,registry}.rs` | `crates/cuzdan-import/src/` |
| `src/sqlite.rs` | `crates/cuzdan-store/src/sqlite.rs` |
| `src/main.rs`, `src/render.rs` | `crates/cuzdan-cli/src/` |
| `tests/*.rs` | ilgili crate'in `tests/` klasörü; `tests/fixtures/` ve `config/` kökte kaldı |

## 3. Tasarım kararları
- Crate ayrımı ve bağımlılık yönü: [0012](../kararlar/0012-crate-ayrimi-ve-bagimlilik-yonu.md). Kısa kural: oklar içe doğru, `cli → {import, store} → core`.
- **Görünürlük (`pub`, `pub(crate)`, `pub(super)`):** `pub` = herkes (başka crate'ler dahil); `pub(crate)` = yalnızca bu crate; `pub(super)` = yalnızca üst modül; hiçbiri = yalnızca bu modül. Tek crate'teyken `pub(crate)` ile `pub` neredeyse aynıydı; artık gerçek bir sınır: `cuzdan-import` içindeki `parser::magnitude` `pub(crate)` ve `cuzdan-cli` onu GÖREMİYOR. `cuzdan-store`'da `sqlite` modülü hiç `pub` değil; dışarıya yalnızca `pub use sqlite::SqliteRepository` açılıyor.
- **Re-export (`pub use`):** `cuzdan-core` en sık kullanılan dört tipi (`Money`, `Transaction`, `Category`, `YearMonth`) kök yola da açıyor.
- **Feature flag:** `cuzdan-store` içinde `bundled` (varsayılan açık) rusqlite'ın SQLite'ı gömüp gömmeyeceğini seçer; kod değişmez, yalnızca bağımlılığın nasıl derleneceği değişir.
- **Test türleri:** *birim* (aynı dosyada `#[cfg(test)]`, özel öğeleri görür), *entegrasyon* (`crates/*/tests/`, crate'e dışarıdan bakar, yalnızca `pub` olanı görür), *doc test* (`///` içindeki örnek; hem belgedir hem test). Üçü de `cargo test` ile çalışır.
- **tracing:** Kütüphane yalnızca olay üretir (`tracing::info!`), abone `main`'de kurulur. Alanlar yapılandırılmış; ekstre içeriği (açıklama, tutar) logda YOK, yalnızca sayılar. Çıktı stderr'e gider, stdout tablo için temiz kalır.

## 4. Derleyici günlüğü

**E0433, kendi crate adımı bulamıyor (gerçek, taşıma sırasında)**
```text
error[E0433]: cannot find module or crate `cuzdan_core` in this scope
  --> crates\cuzdan-core\src\budget.rs:11:5
11 | use cuzdan_core::error::BudgetError;
   |     ^^^^^^^^^^^ use of unresolved module or unlinked crate `cuzdan_core`
```
Neden: Yolları otomatik olarak yeniden yazarken `crate::error` ifadesini `cuzdan_core::error`'a çevirdim. Bir crate kendi içinde kendine `cuzdan_core::` diye ulaşamaz; kendi köküne `crate::`, başkasına dış ad ile ulaşılır. Çözüm: crate'in kendi dosyalarında `crate::` geri geldi. Öğrettiği: `crate::` "bu paketin kökü", `cuzdan_core::` "bağımlılık olarak eklediğim başka bir paket". Aynı kod, hangi crate'te durduğuna göre farklı yazılır.

**E0432, IO crate'i çekirdekte kullanılamaz (alıştırma, kasıtlı)**
```text
error[E0432]: unresolved import `rusqlite`
  --> crates\cuzdan-core\src\lib.rs:33:5
33 | use rusqlite::Connection;
   |     ^^^^^^^^ use of unresolved module or unlinked crate `rusqlite`
   = help: if you wanted to use a crate named `rusqlite`, use `cargo add rusqlite` to add it to your `Cargo.toml`
```
Neden derlenmedi: `cuzdan-core/Cargo.toml` içinde `rusqlite` YOK. Derleyici yalnızca manifestte bildirilen crate'leri tanır; başka crate'in bağımlılığı (store'daki rusqlite) çekirdeğe sızmaz. Çözüm "yapmamak"; ya da eklemek istiyorsan `Cargo.toml`'a yazmak zorundasın ve bu, kod incelemesinde görünür bir değişiklik olur (hexagonal mimarinin ihlali). Öğrettiği: mimari kural bir yorum değil, derleme hatası.

**E0603, özel modül (gerçek ve kasıtlı, `cuzdan-store`)**
```text
error[E0603]: module `sqlite` is private
 32 | use cuzdan_store::sqlite::SqliteRepository;
    |                   ^^^^^^  ---------------- struct `SqliteRepository` is not publicly re-exported
```
Neden: `cuzdan-store/src/lib.rs` içinde `mod sqlite;` (özel). Dışarıdan `cuzdan_store::SqliteRepository` yazılmalı. Öğrettiği: crate'in iç modül yapısı bir uygulama ayrıntısıdır; `pub use` ile açtığın şey sözleşmendir. Derleyici ipucu veriyor ("not publicly re-exported").

**Clippy `unwrap_used` (gerçek, entegrasyon testleri)**
Çalışma alanı lint'inde `unwrap_used = "deny"` ve `clippy.toml`'da `allow-unwrap-in-tests = true` var; yine de `tests/*.rs` içindeki YARDIMCI fonksiyonlardaki `unwrap()`'lar hata verdi, çünkü yalnızca `#[test]` işaretli fonksiyonlar "test" sayılıyor. Çözüm: o dosyalara `#![allow(clippy::unwrap_used)]` ve nedenini açıklayan yorum.

## 5. İleri okuma
- The Rust Book: 14.3 (Cargo Workspaces), 7 (Paketler, crate'ler, modüller; özellikle 7.3 yollar ve 7.2 `pub` kuralları), 11 (Test organizasyonu), 14.2 (`pub use` ile API'yi düzenlemek)
- Cargo Book: "Workspaces", "Features", "Specifying Dependencies" (`workspace = true`)
- `tracing` dokümanı: "Core Concepts" (span, event, subscriber)
- Alıştırma (yapıldı): çekirdekten `rusqlite` kullanmayı dene ve neden derlenmediğini açıkla (yukarıda E0432). **Yeni alıştırma:** `cargo build -p cuzdan-store --no-default-features` ile `bundled` bayrağını kapat; hata mesajı sana sistemde SQLite'ın aranabilecek yerleri hakkında ne söylüyor?
