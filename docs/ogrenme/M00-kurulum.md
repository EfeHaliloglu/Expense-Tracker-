# M00 — Kurulum ve iskelet

## 1. Bu aşamada ne yaptık?
Proje `cargo init` ile ayağa kalktı ve git deposu oluşturuldu. `clap` ile en basit komut satırı arayüzünü yazdık: `cuzdan --version` sürümü basıyor, `cuzdan merhaba` Türkçe selam veriyor. Henüz ekstre, para ya da veritabanı yok. Amaç araç zincirini (cargo, rustfmt, clippy, test) çalışır hâle getirmek.

## 2. Kodu okuma sırası
1. `Cargo.toml`: paket adı, edition 2024 ve tek bağımlılık (`clap`).
2. `src/main.rs`, `Cli` struct'ı ve `Command` enum'u: komut satırının şekli burada tanımlı.
3. `src/main.rs`, `main` fonksiyonu: ayrıştırma ve `match` ile komutun çalıştırılması.
4. `src/main.rs`, `tests` modülü: ilk unit testler.
5. `.gitignore`: neden `data/` ve `.env` dışarıda?

## 3. Yeni Rust kavramları

### cargo ve `Cargo.toml` / `Cargo.lock`
- Ne? Rust'ın derleme, bağımlılık ve test aracı. `Cargo.toml` senin yazdığın istek ("clap 4.x olsun"), `Cargo.lock` çözümlenmiş kesin sürümlerdir.
- Koddaki yeri: `Cargo.toml`, `Cargo.lock`. Uygulamalarda `Cargo.lock` commit'lenir, böylece herkes aynı sürümleri alır.
- Komutlar: `cargo build / run / check / test`. `check` üretmeden yalnızca tip denetimi yapar, daha hızlıdır.
- [KIYAS] `Cargo.toml` ≈ `.csproj` / `package.json`; `Cargo.lock` ≈ `package-lock.json`.

### paket, crate, modül
- Paket (package): `Cargo.toml` olan birim. Crate: derleme birimi (burada tek bir binary crate). Modül: crate içindeki ad alanı (`mod`).
- [KIYAS] Crate ≈ C#'ta assembly (`.dll`/`.exe`); modül ≈ namespace, ama görünürlüğü de belirler.

### makrolar (`println!`)
- Ne? Derleme zamanında kod üreten yapılar. `!` ile biter, çünkü sıradan fonksiyondan farklı çalışırlar: değişken sayıda argüman alabilir, format dizesini derleme zamanında denetlerler.
- Koddaki yeri: `main` içinde `println!`.
```rust
let ad = "Efe";
println!("Merhaba {ad}!"); // format dizesi derleme zamanında kontrol edilir
// println!("Merhaba {yok}"); // derlenmez: `yok` diye bir değişken yok
```
- [KIYAS] C#'taki `$"Merhaba {ad}"` interpolation'ına benzer; fark, hatanın çalışma zamanında değil derleme zamanında çıkması.

### derive makroları
- Ne? `#[derive(Parser)]` derleyiciye "bu tip için şu trait'in kodunu benim yerime üret" der. Koddaki yeri: `Cli` ve `Command`.
```rust
#[derive(Debug, Clone, PartialEq)]
struct Nokta { x: i32, y: i32 }
// Debug, Clone, == karşılaştırması artık hazır
```
- [KIYAS] C#'ta `record` tipinin eşitlik ve `ToString` üretmesine benzer; Rust'ta bunu istediğin trait için kendin seçersin.

### enum ve `match`
- Alt komutlar bir enum'dur (`Command`). `match` tüm varyantları ele almak zorundadır, yeni komut eklersen derleyici eksik kolu gösterir.
- [KIYAS] C#'taki `switch` ifadesine benzer ama Rust'ta kapsamlılık denetimi bir hata, uyarı değil. C# enum'ları sadece sayıdır; Rust enum'ları veri taşıyabilir (M01'de göreceğiz).

### `#[cfg(test)]`
- Test modülü yalnızca `cargo test` ile derlenir. Unit testler, test ettikleri kodla aynı dosyada durur.

### debug ve release
- `cargo build` hızlı derler, yavaş çalışan, hata ayıklama bilgili binary üretir (`target/debug`). `cargo build --release` yavaş derler, optimize edilmiş binary üretir (`target/release`). `target/` klasörü üretilmiş çıktıdır ve git'e girmez.

## 4. Tasarım kararları
- Alt komutlar için enum: yeni komut eklemek derleyici denetimli hâle gelir.
- `data/` ve `.env` baştan `.gitignore`'da: gizlilik kuralı koddan önce gelir.
- Henüz ADR gerektiren bir karar yok.

## 5. Derleyici günlüğü
Bu aşamada öğretici bir derleyici hatası almadık. Tek geri bildirim `cargo fmt --check` çıktısıydı: test içindeki uzun `assert!(matches!(...))` satırı rustfmt'ye göre çok genişti. `cargo fmt` ile otomatik düzeldi. Asıl derleyici günlüğü M01'de (ownership) dolmaya başlayacak.

## 6. Alıştırmalar
1. `merhaba` komutuna `--isim` parametresi ekle (ROADMAP'teki önerilen alıştırma).
2. `cargo run -- --help` ve `cargo run -- merhaba --help` çıktılarını oku. Bu metinler koddaki hangi satırlardan geliyor?
3. `Command` enum'una yeni bir varyant ekle ama `match`'e ekleme. Derleyici ne diyor?
4. `cargo build --release` çalıştır. `target/debug` ve `target/release` içindeki binary boyutlarını karşılaştır.

<details>
<summary>İpucu ve çözüm</summary>

1. `Merhaba { #[arg(long)] isim: Option<String> }` yaz. `match` kolunda `Command::Merhaba { isim }` ile yakala, `match isim { Some(..) => .., None => .. }` ile dallan.
2. `///` doc yorumları `--help` metnine dönüşür (`about` ve alt komut açıklamaları).
3. `error[E0004]: non-exhaustive patterns`. Açıklaması: `rustc --explain E0004`.
4. Release binary genellikle daha küçük ve çok daha hızlıdır.
</details>

## 7. Kendini test et
1. `Cargo.lock` neden commit'lenir?
2. `println!` neden `!` ile biter?
3. Crate ile paket arasındaki fark nedir?
4. `#[cfg(test)]` ne işe yarar?
5. `cargo check` ile `cargo build` farkı nedir?

<details>
<summary>Cevaplar</summary>

1. Uygulamanın herkes için aynı bağımlılık sürümleriyle derlenmesi için.
2. Fonksiyon değil makrodur; derleme zamanında genişler.
3. Paket `Cargo.toml` ile tanımlanan birimdir, bir veya birkaç crate içerir. Crate derleme birimidir.
4. İşaretlenen kodu yalnızca test derlemesine dahil eder.
5. `check` yalnızca tip ve borrow denetimi yapar, binary üretmez; bu yüzden daha hızlıdır.
</details>

## 8. İleri okuma
- The Rust Book: bölüm 1 (Getting Started), bölüm 14.1 (release profilleri)
- Rust by Example: Hello World, Macros
- clap derive eğitimi: docs.rs/clap
