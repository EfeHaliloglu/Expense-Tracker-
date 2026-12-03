# 0002 — Gelir/gider ayrımı: işaretli tutar

- Durum: Kabul edildi
- Aşama: M01

## Bağlam
Bir işlemin gelir mi gider mi olduğunu bir yerde tutmalıyız.

## Seçenekler
- **İşaretli tutar**: gider negatif, gelir pozitif. Toplamlar doğrudan `Sum` ile alınır, bakiye değişimi tek toplamadır. Ekstreler zaten çoğunlukla işaretli tutar ya da Borç/Alacak verir, dönüşüm azdır. Eksik yanı: tip sistemi "gider ama pozitif girilmiş" hatasını yakalamaz.
- **`Direction` enum'u + pozitif tutar**: Tutar hep pozitiftir, yön ayrıdır. Niyet daha açıktır. Eksik yanı: her toplamada yönü işlemek gerekir, `Sum` doğrudan kullanılamaz ve tutar-yön tutarsızlığına başka bir kapı açar.

## Karar
İşaretli tutar. `Transaction::is_expense()` yardımcı metodu okunabilirliği sağlar. Gider toplamları raporlarda pozitif gösterilir (`total_expense` pozitif döndürür).

## Sonuçlar
- Borç/Alacak ayrı sütunlu ekstreler (M02) ayrıştırma sırasında tek işaretli tutara çevrilecek.
- Sıfır tutarlı işlem ne gelir ne gider sayılır.
- İleride yön bilgisi gerçekten gerekirse (ör. iade) `Direction` eklemek mümkündür; ama şimdilik gerekmedi.
