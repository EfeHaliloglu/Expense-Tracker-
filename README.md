# Cüzdan

Banka ekstrelerini içe aktaran, harcamaları kurallarla kategorize eden, aylık rapor ve bütçe uyarısı veren bir Rust uygulaması.

Asıl amaç Rust'ı ve sistem tasarımını kodu okuyarak öğrenmek. Aşamalar için `ROADMAP.md`, çalışma kuralları için `CLAUDE.md` dosyasına bakın.

## Çalıştırma

```bash
cargo run -- --version
cargo run -- merhaba
cargo run -- demo
cargo run -- ice-aktar tests/fixtures/ornek_borc_alacak.csv --bicim ornek-borc-alacak
cargo test
```

`ice-aktar` komutu bir ekstreyi okuyup işlemleri tablo olarak gösterir (henüz kaydetmez). Banka biçimleri `config/bicimler.toml` dosyasında tanımlanır; kendi bankan için yeni bir `[[format]]` bloğu ekleyebilirsin.

Gerçek ekstreler `data/` klasöründe durur ve git'e girmez.
