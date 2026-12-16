//! `cuzdan-cli` paketinin kütüphane hedefi: iki ikilinin ortak kodu (M18b).
//!
//! Paketin iki ikilisi var: `cuzdan` (komut satırı, `src/main.rs`) ve `walleteria` (çift tıklamayla
//! açılan masaüstü uygulaması, `src/bin/walleteria.rs`). İkisi de varsayılan dosya yollarını,
//! yapılandırma okumayı ve arayüzü açmayı buradan alır.

// [OGREN] BİR PAKET, BİRDEN ÇOK HEDEF. Cargo bir pakette en fazla bir kütüphane (`src/lib.rs`) ve
// istediğin kadar ikili (`src/main.rs`, `src/bin/*.rs`) derler. İkililer kütüphaneyi PAKETİN
// adıyla (`cuzdan_cli::...`) dış bir crate gibi kullanır; yalnızca `pub` olanları görür. Bu yüzden
// `paths` ve `setup` burada `pub mod`; `render` (yalnızca terminal tablosu) `main.rs`'te kaldı.
// [KIYAS] C#'ta iki `.exe` projesinin ortak bir sınıf kütüphanesine (`.dll`) başvurması gibi;
// Rust'ta üçü tek pakette, ayrı proje dosyası gerekmez.
// [TASARIM] Bu kütüphane `anyhow` kullanıyor; CLAUDE.md'deki "anyhow yalnızca CLI katmanında"
// kuralına aykırı değil: başkasının kullanacağı bir kütüphane değil, iki ikilinin uygulama katmanı.
// Tipli hatalar alt crate'lerde (`cuzdan-core`, `cuzdan-gui`) kalıyor.
pub mod desktop;
pub mod paths;
pub mod setup;
