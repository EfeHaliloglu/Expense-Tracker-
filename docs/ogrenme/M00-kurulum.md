# M00 — Kurulum ve iskelet

## 1. Bu aşamada ne yaptık?
Proje `cargo init` ile ayağa kalktı ve git deposu oluşturuldu. `clap` ile en basit komut satırı arayüzünü yazdık: `cuzdan --version` sürümü basıyor, `cuzdan merhaba` Türkçe selam veriyor. Henüz ekstre, para ya da veritabanı yok. Amaç araç zincirini (cargo, rustfmt, clippy, test) çalışır hâle getirmek.

## 2. Kodu okuma sırası
1. `Cargo.toml`: paket adı, edition 2024 ve tek bağımlılık (`clap`).
2. `src/main.rs`, `Cli` struct'ı ve `Command` enum'u: komut satırının şekli burada tanımlı.
3. `src/main.rs`, `main` fonksiyonu: ayrıştırma ve `match` ile komutun çalıştırılması.
4. `src/main.rs`, `tests` modülü: ilk unit testler.
5. `.gitignore`: neden `data/` ve `.env` dışarıda?

## 3. Tasarım kararları
- Alt komutlar için enum: yeni komut eklemek derleyici denetimli hâle gelir.
- `data/` ve `.env` baştan `.gitignore`'da: gizlilik kuralı koddan önce gelir.
- Henüz ADR gerektiren bir karar yok.

## 4. Derleyici günlüğü
Bu aşamada öğretici bir derleyici hatası almadık. Tek geri bildirim `cargo fmt --check` çıktısıydı: test içindeki uzun `assert!(matches!(...))` satırı rustfmt'ye göre çok genişti. `cargo fmt` ile otomatik düzeldi. Asıl derleyici günlüğü M01'de (ownership) dolmaya başlayacak.

## 5. İleri okuma
- The Rust Book: bölüm 1 (Getting Started), bölüm 14.1 (release profilleri)
- Rust by Example: Hello World, Macros
- clap derive eğitimi: docs.rs/clap
