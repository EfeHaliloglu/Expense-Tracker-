# 0003 — Tarih için `chrono::NaiveDate`

- Durum: Kabul edildi
- Aşama: M01

## Bağlam
Banka ekstresindeki işlem tarihi, saat dilimi olmayan bir takvim günüdür.

## Seçenekler
- **`chrono::NaiveDate`**: Saat dilimsiz takvim günü, ayrıştırma ve ay aritmetiği (M05) hazır, ekosistemde yaygın. Eksik yanı: büyük bir crate.
- **`time` crate'i**: Modern ve küçük, benzer işlevler. Ekosistemde chrono kadar yaygın değil, kaynaklar daha az.
- **Kendi `(yıl, ay, gün)` tipimiz**: Bağımlılık yok ama geçerlilik, ay sonları ve artık yıl hesabını kendimiz yazmak gerekir; yanlış yapma riski yüksek.

## Karar
`chrono::NaiveDate`. `default-features` kapalı, yalnızca `std` açık; saat dilimi ve `Local` ihtiyacımız yok.

## Sonuçlar
- Ay başı/sonu ve Şubat hesapları M05'te chrono ile yapılacak.
- Metin tarihlerini ayrıştırmak (`31.12.2026`) M02'de `parse_from_str` ile yapılacak; bunun için `chrono`'nun `format` desteği gerekirse özellik açılacak.
