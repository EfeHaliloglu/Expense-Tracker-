# 0010 — Yüzde ve eşik hesabı tamsayıyla

- Durum: Kabul edildi
- Aşama: M05

## Bağlam
Raporda "önceki aya göre %12,3 artış", bütçede "limitin %80'inde uyarı, %100'ünde aşıldı" gösteriyoruz. Para tamsayı kuruş (ADR 0001); yüzdeyi nasıl hesaplayıp saklayacağız? Eşikler (%80 ve %100) kesin olmalı: kuruşluk bir fark yanlış uyarı ya da sessiz kaçırma demek.

## Seçenekler
- **`f64` yüzde**: `(yeni - eski) as f64 / eski as f64 * 100.0`. Kolay ama ADR 0001'in sebepleri burada da geçerli: `79.99999` ile `80.0` kıyaslaması kırılgan, sonuç platformdan ve işlem sırasından etkilenir.
- **Tamsayı bölme (`(yeni - eski) * 100 / eski`)**: Küsuratı atar. 1000 → 1001 artışı `0` çıkar; 300 → 400 artışı `33` çıkar. Sessiz hata: **bu aşamanın bilerek vurgulanan tuzağı**.
- **Onda bir yüzde hassasiyetinde tamsayı (`Percent(i64)`, bin üzerinden)** ← seçilen: önce çarp (×1000), sonra böl, yarımları sıfırdan uzağa yuvarla; ara çarpımlar `i128`.
- **`rust_decimal`**: Doğru ama yeni bir bağımlılık; ihtiyacımız tek ondalık basamak.

## Karar
1. **Gösterim için** yüzde `Percent` newtype'ında bin üzerinden tutulur ve onda bir yüzde hassasiyetinde yazılır (`+12,3%`). Önce çarpma, sonra bölme; yarımlar sıfırdan uzağa yuvarlanır; ara çarpım `i128`. Sıfıra bölme `None` döner ("tanımsız"): önceki ay sıfır olan kategori için rapor "yeni" yazar, uydurma bir yüzde göstermez.
2. **Eşik kararları için bölme hiç yapılmaz.** "%80'e ulaştı mı" sorusu `harcanan × 100 >= limit × 80` çarpım karşılaştırmasıyla, "doldu mu" sorusu `harcanan >= limit` ile cevaplanır. Böylece yuvarlama yüzünden %79,96'nın "%80" görünüp uyarı vermesi imkânsızdır; eşikler kuruşu kuruşuna kesindir. Yüzde yalnızca GÖSTERİM içindir, karar için kullanılmaz.
3. **Günlük ortalama gider** `Money::divide_rounded` ile, yarımlar sıfırdan uzağa yuvarlanarak hesaplanır ve ayın GERÇEK gün sayısına (28, 29, 30, 31) bölünür; chrono'nun takvimi kullanılır, artık yıl formülü elle yazılmaz.

## Sonuçlar
- Kolaylaştırdı: Davranış tamamen tamsayı olduğu için deterministik ve testte aynı sonucu verir; kenar durumlar (79.999 / 80.000, 1 kuruşluk artış) tek tek test edilebiliyor.
- Zorlaştırdı: Kod `f64`'e göre biraz daha ayrıntılı (`i128`, elle yuvarlama). Yüzde ve kuruş farklı birimlerdir; karıştırılmamaları için ayrı tipler (`Percent`, `Money`).
- Sınır: Ayın günlük ortalaması "bugüne kadarki gün"e değil ayın tamamına bölünür; ay devam ederken bu ortalama düşük çıkar. Gerçek zaman bilgisi (saat) çekirdeğe sokulmadığı için bilerek böyle bırakıldı.
- Gelecek: M10'da çoklu para birimi gelince `Percent` değişmez, ama oran hesapları aynı para biriminin tutarlarına izin verecek şekilde daralır.
