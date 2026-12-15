# 0020 — Grafikleri kendi `canvas` kodumuzla çizmek

- Durum: Kabul edildi
- Aşama: M14

## Bağlam
Özet ekranı üç tür grafik istiyor (EKRANLAR.md, bölüm 1): bu ay/geçen ay birikimli harcama
çizgisi, kategori başına yatay çubuklar ve "ayın geçen kısmı" çizgili bütçe göstergeleri.
Tasarımın grafiklerden beklentileri sıradan bir grafik kütüphanesinin varsayılanlarından farklı:
açıklama kutusu (legend) yok, değerler çizginin ucunda yazılı; kategorisiz çubuk kesikli kenarlı;
renkler TOKENLAR.md'den; yazılar gömülü IBM Plex Mono. Ayrıca para tamsayı kuruştur (ADR 0001);
`f64`'e erken geçmek istemiyoruz.

## Seçenekler
1. **iced'in `canvas` widget'ı + kendi `canvas::Program` uygulamalarımız.**
   - Artı: Yeni bir crate yok; yalnızca iced'in `canvas` özelliği açılır. Tasarımın her ayrıntısı
     (kesikli çizgi, uçtaki etiket, gösterge çizgisi) doğrudan çizilir. Hesap (`chart` modülü,
     tamsayı) ile çizim (`plot` modülü, `f32`) ayrı tutulabilir; hesap pencere açmadan test edilir.
     Bir dış crate'in trait'ini uygulamak ve `canvas::Cache` öğrenme hedefinin parçası (ROADMAP M14).
   - Eksi: Eksen, ölçek ve etiket yerleşimini kendimiz yazıyoruz. Etkileşim (üzerine gelince değer)
     istersek fare olaylarını da kendimiz işleyeceğiz.
2. **`plotters` + `plotters-iced` köprüsü.**
   - Artı: Eksenler, ızgara, ölçek ve açıklama kutusu hazır; karmaşık grafiklerde hızlı.
   - Eksi: İki yeni bağımlılık; köprü crate'inin iced 0.14'e uyumlu sürümü iced'in yayın takvimine
     bağlı (her iced sürüm yükseltmesinde beklemek gerekebilir). Varsayılan görünümü tasarıma
     uydurmak için yapılandırma yazmak, üç basit grafiği çizmekten uzun. Veriyi `f64` olarak ister.
3. **SVG metni üretip `svg` widget'ıyla göstermek.**
   - Artı: Üretilen SVG bir metin olduğu için test etmesi kolay; tarayıcıda da açılabilir.
   - Eksi: Her veri değişiminde SVG'yi yeniden ayrıştırıp rasterleştirmek gerekir. Pencere boyutu
     değişince ölçekleme ya bozulur (sabit `viewBox`, gerilen yazılar) ya da yeniden üretim ister.
     Yazı tipini SVG'ye ayrıca tanıtmak gerekir.
4. **Widget'larla çizmek** (`container` + `Length::FillPortion` ile çubuk).
   - Artı: Canvas yok. Basit çubuklar için çalışır.
   - Eksi: Çizgi grafiği çizilemez. `FillPortion` `u16` oran ister; kesikli kenar yapılamaz.

## Karar
**Seçenek 1.**
- `chart` modülü saf: `Fraction` (0–1 arası oran, `u16` on binde bir), `SpendingSeries`
  (birikimli seri), `category_bars`, `budget_gauges`. Para hep `Money`; `f32`'ye yalnızca
  `Fraction::to_f32` ile, kayıpsız `From<u16>` üzerinden geçilir.
- `plot` modülü çizer: `SpendingLine` (önbellekli), `Bar` ve `Gauge` (önbelleksiz, ucuz).
- Önbellek (`plot::Caches`) saf `State`'in değil, kabuk `App`'in alanıdır; yeni veri
  (`Message::Loaded`) gelince kabuk onu boşaltır. Boyut değişimini önbellek kendisi algılar.

## Sonuçlar
- Grafiklerin "ne çizileceği" 18 birim testle sınanıyor (boş ay, tek gün, negatif net,
  Şubat/Mart kıyası, `f32`'nin tam tutamadığı büyük tutarlar); "nasıl göründüğü" ise elle,
  sentetik veriyle ekran görüntüsü alınarak denetlendi. Görsel regresyon testi yok.
- Yeni bir grafik türü (ör. yıllık trend) eklemek yine elle çizim demek; sayı artarsa seçenek 2
  yeniden değerlendirilir.
- Etkileşim (üzerine gelince günün tutarı) eklemek `Program::State` ve `update` ister; şimdilik yok
  (Fikir Havuzu).
- Etiketlerin genişliği, eş genişlikli yazı tipinin sabit karakter genişliğinden (0,6 em)
  hesaplanıyor. Yazı tipi değişirse bu sabit (`plot::MONO_ADVANCE`) da değişmeli.
