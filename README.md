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

`ice-aktar` komutu bir ekstreyi okuyup işlemleri kategorileyerek tablo olarak gösterir ve `data/cuzdan.db` SQLite dosyasına kaydeder (`--db` ile değişir). Aynı ekstreyi tekrar yüklemek çift kayıt üretmez. Banka biçimleri `config/bicimler.toml`, kategori kuralları `config/kurallar.toml` dosyasında tanımlanır; kendi bankan için yeni bir `[[format]]`, kendi harcamaların için yeni bir `[[kural]]` bloğu ekleyebilirsin.

Gerçek ekstreler `data/` klasöründe durur ve git'e girmez.
