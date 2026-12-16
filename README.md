# Walleteria

<img src="crates/cuzdan-gui/assets/icon/walleteria.svg" alt="Walleteria ikonu" width="64">

Banka ekstrelerini içe aktaran, harcamaları kurallarla kategorize eden, aylık rapor ve bütçe uyarısı veren bir Rust uygulaması.

Kod adı `cuzdan`: komut (`cuzdan gui`, `cuzdan rapor` ...), crate'ler, ortam değişkenleri ve veritabanı dosyası bu adı kullanır (ADR 0021).

Asıl amaç Rust'ı ve sistem tasarımını kodu okuyarak öğrenmek. Aşamalar için `ROADMAP.md`, çalışma kuralları için `CLAUDE.md` dosyasına bakın.

## Çalıştırma

```bash
cargo run -- --version
cargo run -- merhaba
cargo run -- demo
cargo run -- ice-aktar tests/fixtures/ornek_borc_alacak.csv --bicim ornek-borc-alacak
cargo run -- ice-aktar tests/fixtures/ornek_excel.xlsx      # biçim otomatik algılanır
cargo run -- bicimler
cargo run -- rapor --ay 2026-11
cargo run -- butce
cargo run -- islemler --kategori market
cargo run -- kur guncelle   # TCMB günlük kurları (yabancı para ekstresi için gerekli)
cargo run -- kur goster
cargo run -- servis          # arka plan: kur yenileme + bütçe uyarısı + bildirim (Ctrl+C ile durur)
cargo run -- tui        # etkileşimli arayüz (gerçek bir terminal gerekir)
cargo run -- gui        # masaüstü arayüzü (veritabanı yoksa ilk açılış ekranı)
cargo run --bin walleteria   # aynı arayüz, ayrı ikili; release derlemesi konsolsuz açılır
CUZDAN_API_KEY=gizli cargo run -- api   # HTTP API, http://127.0.0.1:3000
cargo test
```

`ice-aktar` komutu bir ekstreyi okuyup işlemleri kategorileyerek tablo olarak gösterir ve `data/cuzdan.db` SQLite dosyasına kaydeder (`--db` ile değişir). Aynı ekstreyi tekrar yüklemek çift kayıt üretmez. `rapor` aylık özeti, `butce` `config/butce.toml` limitlerine göre durumu (%80 sarı, %100 kırmızı), `islemler` kayıtlı işlemleri listeler. `--bicim` verilmezse biçim dosyanın başlığından otomatik algılanır; `tui` özet, işlem listesi (arama: `/`) ve kategorisizler için etkileşimli bir arayüz açar; kategorisiz işleme kategori atayıp isteğe bağlı kural ekleyebilirsin. `bicimler` tanımlı CSV ve Excel (`.xlsx`/`.xls`) biçimlerini listeler. Banka biçimleri `config/bicimler.toml`, kategori kuralları `config/kurallar.toml` dosyasında tanımlanır; kendi bankan için yeni bir `[[format]]`, kendi harcamaların için yeni bir `[[kural]]` bloğu ekleyebilirsin.

Ölçüm: `cargo bench -p cuzdan-core` (ve `-p cuzdan-import`, `-p cuzdan-store`). Yolları: depo klasörü dışında çalıştırırsan yapılandırma ve veritabanı işletim sisteminin standart klasörüne bakar (Windows `%APPDATA%\cuzdan`, Linux `~/.config/cuzdan` ve `~/.local/share/cuzdan`); `config/*.toml` dosyalarını oraya kopyala ya da `--ayarlar`/`--kurallar`/`--butce`/`--db` ile yol ver. Sürümler: `CHANGELOG.md`.

Hata ayıklamak için `RUST_LOG=debug cargo run -- ice-aktar ...` (günlük stderr'e yazılır).

Masaüstü uygulaması: `cargo build --release -p cuzdan-cli` sonrası `target/release/walleteria.exe` çift tıklamayla açılır (konsol penceresi yok). Depo dışından açıldığında dosyalarını `%APPDATA%\cuzdan` altında arar; Ayarlar ekranı (`7`) hangi dosyaları kullandığını ve klasörlerini gösterir. `Ctrl+K` her eylemi adıyla bulur, `?` bütün kısayolları listeler.

## Yapı

Cargo workspace, sekiz crate (`crates/`): `cuzdan-core` (alan modeli, kurallar, rapor; IO yok), `cuzdan-import` (CSV/Excel okuyucuları), `cuzdan-store` (SQLite), `cuzdan-tui` (etkileşimli terminal arayüzü), `cuzdan-gui` (iced masaüstü arayüzü), `cuzdan-api` (axum + tokio JSON API), `cuzdan-worker` (kur servisi, bildirimler, zamanlanmış işler) ve `cuzdan-cli` (komutlar ve terminal çıktısı). Ayrıntı: `docs/MIMARI.md`. `config/` ve `tests/fixtures/` depo kökünde durur.

Gerçek ekstreler `data/` klasöründe durur ve git'e girmez.

## Döviz ve bildirimler

`config/bicimler.toml` içindeki `ornek-usd` gibi bir biçim `currency = "USD"` ile yabancı para ekstresi tanımlar. İçe aktarmadan önce `cuzdan kur guncelle` ile TCMB kurlarını indir; tutarlar işlem gününün (en çok 10 gün öncesinin) döviz satış kuruyla TL'ye çevrilir, orijinal tutar parantez içinde görünür. Kur yoksa hiçbir işlem kaydedilmez.

`cuzdan servis` kurları günde, bütçeyi saatte bir yeniler (`--kur-saat`, `--butce-dakika`). Telegram bildirimi için ortam değişkenleri: `CUZDAN_TELEGRAM_TOKEN` ve `CUZDAN_TELEGRAM_CHAT_ID` (yoksa uyarılar yalnızca günlüğe yazılır). Aynı uyarı (ay, kategori, seviye) bir kez gönderilir. Token'ı asla komut satırına yazma ya da commit'leme.

## HTTP API

`cuzdan api` bir JSON API sunar. Anahtar **komut satırından değil** `CUZDAN_API_KEY` ortam değişkeninden okunur ve her istekte `x-api-key` başlığıyla gönderilir (`/saglik` hariç). Varsayılan adres `127.0.0.1:3000` (yalnızca bu makine); HTTP şifresizdir, ağa açacaksan TLS sonlandıran bir ters vekil kullan.

```bash
export CUZDAN_API_KEY=gizli-bir-anahtar
cargo run -- api &

H="x-api-key: $CUZDAN_API_KEY"
curl localhost:3000/saglik                                    # {"durum":"ok"}

# Ekstre yükle (gövde = ham dosya; biçim verilmezse algılanır)
curl -X POST -H "$H" --data-binary @tests/fixtures/ornek_borc_alacak.csv \
     "localhost:3000/ice-aktar?bicim=ornek-borc-alacak"

# Excel için dosya adını da ver
curl -X POST -H "$H" --data-binary @ekstre.xlsx \
     "localhost:3000/ice-aktar?bicim=ornek-excel&dosya_adi=ekstre.xlsx"

curl -H "$H" "localhost:3000/islemler?ay=2026-11&kategori=market&sayfa=1&boyut=20"
curl -H "$H" localhost:3000/rapor/2026-11                     # toplamlar + kategoriler + bütçe
curl -H "$H" "localhost:3000/butce?ay=2026-11"                # ay verilmezse en son ay
```

| Uç nokta | Açıklama | Başarısızlık |
|---|---|---|
| `GET /saglik` | Anahtarsız canlılık denetimi | |
| `GET /islemler` | `ay`, `kategori`, `sayfa` (1'den), `boyut` (1–200, varsayılan 50) | 400 geçersiz parametre |
| `GET /rapor/{ay}` | Aylık rapor ve bütçe durumu | 400 geçersiz ay, 404 o ay işlem yok |
| `GET /butce` | Bütçe durumu (`ay` isteğe bağlı) | 404 veritabanı boş |
| `POST /ice-aktar` | Ekstre yükle (`bicim`, `dosya_adi`; en çok 10 MiB) | 400 boş/bilinmeyen biçim, 413 büyük, 422 tanınmadı |

Para alanları `{"kurus": -24580, "metin": "-245,80 ₺"}` biçimindedir (makine için tam sayı kuruş). Hatalar `{"hata": {"kod": "...", "mesaj": "..."}}`.
