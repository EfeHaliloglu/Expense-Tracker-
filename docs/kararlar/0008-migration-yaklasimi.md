# 0008 — Migration yaklaşımı: `PRAGMA user_version`

- Durum: Kabul edildi
- Aşama: M04

## Bağlam
Veritabanı şeması zamanla değişecek (M05'te bütçe, M10'da kur tablosu). Kullanıcının mevcut `data/cuzdan.db` dosyası, programı güncelleyince bozulmadan yeni şemaya taşınmalı.

## Seçenekler
- **`PRAGMA user_version` + elle yazılmış SQL listesi**: SQLite'ın kendi sürüm sayacı (veritabanı dosyasının başlığında, 4 baytlık tamsayı). Ek crate ve ek tablo yok; ~30 satır kod. Bedeli: geri alma (down migration), checksum doğrulaması ve "hangi gün uygulandı" bilgisi yok.
- **`rusqlite_migration` crate'i**: Aynı `user_version` mekanizmasını sarar, `Migrations` tipi ve doğrulama sunar. Küçük, uyumlu ama bu boyutta kazancı az; her şeyin içini görmek öğrenme hedefine ters.
- **`refinery` / `sqlx migrate`**: Ayrı bir `migrations` tablosu, dosya tabanlı `.sql`, checksum, çoklu veritabanı. Bu proje için ağır; `sqlx` ayrıca async ister (M09'da konuşulacak).
- **Her açılışta `CREATE TABLE IF NOT EXISTS`**: En basit ama şema DEĞİŞİNCE çalışmaz (`ALTER TABLE` gerekir).

## Karar
**`PRAGMA user_version` + sabit bir SQL dizisi** (`MIGRATIONS`). Açılışta mevcut sürüm okunur, eksik adımlar sırayla çalıştırılır. Her adım kendi veritabanı işleminde (transaction) çalışır ve sürüm numarası AYNI işlemde güncellenir: yarım kalan bir geçiş geride yarım şema bırakmaz.

- **Kural:** Var olan bir `MIGRATIONS` girdisi asla değiştirilmez; değişiklik sona yeni bir girdi olarak eklenir. Aksi hâlde eski sürümdeki bir veritabanı yeni sürümdekinden farklı şemayla kalır.
- Veritabanı program sürümünden **daha yeni** bir şemaya sahipse (`user_version > MIGRATIONS.len()`) program `SchemaTooNew` ile durur; yeni veriyi eski kodla sessizce bozmaktan iyidir.
- `user_version` parametreli sorguyla yazılamaz; `pragma_update` kullanılır ve değer bizim sabitimizden gelir.

## Sonuçlar
- Kolaylaştırdı: Bağımlılık yok, davranış tamamen testte görünür (`migrating_twice_is_a_noop`, `refuses_database_from_a_newer_program_version`).
- Zorlaştırdı: Geri alma ve checksum yok. Veri dönüştüren karmaşık geçişler ihtiyaç doğarsa Rust koduyla (SQL dizisi yerine fonksiyon listesi) genişletilir.
- Gelecek: Şema çok büyürse `rusqlite_migration`'a geçmek kolaydır: aynı `user_version` mekanizmasını kullanır, mevcut veritabanları etkilenmez.
