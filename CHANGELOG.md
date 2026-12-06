# Değişiklik günlüğü

Biçim: [Keep a Changelog](https://keepachangelog.com/tr/1.1.0/), sürümleme: [Semantic Versioning](https://semver.org/lang/tr/).
Proje bir öğrenme projesidir; her aşama bir `mXX` git etiketidir. Sürüm numarası aşamalarla değil, kullanıcıya
görünen davranışla artar.

## [0.2.0] — M11

### Eklendi
- GitHub Actions CI: Linux/Windows/macOS üzerinde `fmt`, `clippy`, `test` ve benchmark derleme denetimi.
- `criterion` benchmark'ları (core, import, store) ve 100.000 işlemlik sentetik ölçümler.
- Varsayılan yapılandırma ve veritabanı yolları işletim sistemi klasörlerinden (`directories`); depo içinde eskisi gibi `config/` ve `data/`.
- Ölçülerek ayarlanmış `release` profili (`lto = "thin"`, `codegen-units = 1`, `strip`).

## [0.1.0] — M00–M10

### Eklendi
- CSV/Excel ekstre içe aktarma, kural tabanlı kategorileme, SQLite kalıcılığı, aylık rapor ve bütçe uyarısı.
- Etkileşimli terminal arayüzü (`tui`), HTTP API (`api`).
- Yabancı para ekstreleri ve TCMB kurları (`kur guncelle|goster`), arka plan servisi ve Telegram bildirimleri (`servis`).
