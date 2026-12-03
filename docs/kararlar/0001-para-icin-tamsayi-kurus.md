# 0001 — Para için tamsayı kuruş (`i64`)

- Durum: Kabul edildi
- Aşama: M01

## Bağlam
Uygulama para tutarlarını toplayıp karşılaştırıyor. Tutarın tipi, toplamların doğruluğunu ve ileride çoklu para birimine geçişi etkiliyor.

## Seçenekler
- **`f64`**: Kolay yazılır ama ikili kayan nokta 0,1 gibi değerleri tam gösteremez. `0.1 + 0.2 != 0.3`. Binlerce işlem toplanınca kuruş hataları birikir. Para için kabul edilemez.
- **`i64` kuruş**: Tam doğru, hızlı, `Eq`/`Ord`/`Hash` bedava. Eksik yanı: kuruştan küçük birimler (kur çevirisi, yüzde) için ek dikkat gerekir ve biçimlendirmeyi kendimiz yazarız.
- **`rust_decimal`**: Ondalık aritmetik, yüzde ve kur hesabı kolay. Eksik yanı: ek bağımlılık ve bu aşamada ihtiyacımız olmayan bir karmaşıklık.

## Karar
`Money(i64)` newtype'ı, değer kuruş cinsinden. TL'de kuruş yeterli hassasiyettir ve M01–M09 arasında kesirli kuruşa ihtiyaç yok.

## Sonuçlar
- Toplama/çıkarma kesin. Bölme (ör. ortalama günlük harcama) ve yüzde kuruş keser; bu M05'te bilinçli ele alınacak.
- M10'da çoklu para birimi gelince `Money`'ye para birimi eklenecek; newtype olduğu için tek yerde değişir.
- Çok büyük tutarlarda `i64` taşar (~92 katrilyon TL). Kişisel finansta pratikte imkânsız; kabul ettik.
