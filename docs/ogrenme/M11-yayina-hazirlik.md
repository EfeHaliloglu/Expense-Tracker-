# M11 — Yayına hazırlık

## 1. Bu aşamada ne yaptık?
Proje başkalarının çalıştırabileceği hâle geldi: üç işletim sisteminde otomatik denetim yapan CI, 100.000 işlemlik ölçümler (`cargo bench`), ölçülerek ayarlanmış release profili, depo dışında çalışırken işletim sisteminin standart klasörlerini kullanan yol mantığı, `CHANGELOG.md` ve sürüm `0.2.0`. En önemli ders kodda değil ölçümde: darboğaz bulamadık ve bu sonucu kaydettik.

## 2. Kodu okuma sırası
1. `docs/kararlar/0017-...md`: ölçüm tablosu ve "neden optimize etmedik".
2. `crates/cuzdan-core/benches/report.rs`, `cuzdan-import/benches/import.rs`, `cuzdan-store/benches/store.rs`: sentetik veri üretimi ve `criterion` kullanımı (`iter`, `iter_batched`).
3. Kök `Cargo.toml` sonundaki `[profile.release]`.
4. `crates/cuzdan-cli/src/paths.rs`: saf karar fonksiyonları (`pick_config`, `pick_database`) ve ince sarmalayıcılar; `main.rs`'te `default_value_os_t`.
5. `.github/workflows/ci.yml`, `CHANGELOG.md`.

## 3. Tasarım kararları
[ADR 0017](../kararlar/0017-olcume-dayali-optimizasyon-ve-yayin.md). Crate'ler: `criterion` (alternatif: yerleşik `#[bench]` kararlı Rust'ta yok; `divan` daha yeni ama `criterion` istatistik ve ekosistemde standart), `directories` (alternatifler: `dirs` benzer ama uygulama klasörü kavramı yok; elle `env::var("APPDATA")` platform farklarını kendimiz taşırdık).

## 4. Derleyici günlüğü
- **Kullanımdan kalkmış `criterion::black_box`**: `use of deprecated function criterion::black_box: use std::hint::black_box() instead` (`-D warnings` altında hata). Standart kütüphane kendi `std::hint::black_box`'ını getirdi; derleyiciye "bu değeri kullanıldı say, optimize edip silme" der. Ölçümde önemli: aksi hâlde sonucu kullanılmayan hesap tamamen silinir ve 0 ns ölçersin.
- **Birim test varsayılan yolu**: CLI testleri `config/...` bekliyordu, `directories` ile varsayılan artık çalışma dizinine bağlı (crate klasöründe `config/` yok) ve test `%APPDATA%\cuzdan\config\...` buldu. Ders: bir varsayılanı ortama bağladıysan testi de aynı fonksiyonu çağırarak yaz (`paths::config_file(..)`), sabit metinle değil.
- **`cargo bench --workspace -- --warm-up-time 1`**: `error: Unrecognized option: 'warm-up-time'`. Bayraklar çalışma alanındaki her crate'in varsayılan test koşucusuna (`harness = true`) da gider. Çözüm: `-p crate --bench ad` ile yalnızca criterion hedefini seç. `[[bench]] harness = false` ayarı bu yüzden gerekli: criterion kendi `main`'ini getirir.

## 5. İleri okuma
- The Rust Performance Book (özellikle "Build Configuration" ve "Benchmarking").
- `criterion` kullanım rehberi; Cargo Book: "Profiles".
- Keep a Changelog, Semantic Versioning.
