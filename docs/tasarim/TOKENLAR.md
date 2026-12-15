# Tasarım token'ları

Tasarım token'ı (design token): renk, yazı boyutu, boşluk gibi bir tasarım değerinin **adlandırılmış**
hâli. Kod `#24507A` yazmaz, `vurgu` der; tema değişince yalnızca token tablosu değişir. M13'te bu
tablo `cuzdan-gui` içindeki `theme` modülüne birebir taşınır. İki yer ayrışırsa doğru olan bu belgedir.

## Renk

Kontrast oranı WCAG 2 formülüyle hesaplandı; token kendi temasının `zemin` rengine karşıdır
(`uyari` ve `asim`, kendi rozet zeminlerine karşı). Metin için alt sınır **4,5:1** (WCAG AA),
grafik işaretleri ve kenarlar için **3:1**.

| Token | Açık | Koyu | Kontrast (açık · koyu) | Kullanım |
|---|---|---|---|---|
| `zemin` | `#F6F4EF` | `#171614` | — | Pencere zemini ("kâğıt") |
| `yuzey` | `#FBFAF7` | `#1F1E1B` | — | Giriş kutuları, arama |
| `kenar` | `#EFECE5` | `#121110` | — | Kenar çubuğu, kod/TOML kutusu |
| `secili` | `#E4E0D6` | `#2B2926` | — | Seçili satır, etkin menü öğesi, üzerine gelme |
| `cizgi` | `#DDD8CE` | `#36332F` | süs | Bölüm çizgisi, kenarlık |
| `ince` | `#E8E4DC` | `#2A2825` | süs | Tablo satır çizgisi, gösterge rayı |
| `murekkep` | `#1D1C1A` | `#EDE9E2` | 15,5 · 14,9 | Ana metin, özet şeridinin üst çizgisi |
| `ikincil` | `#5E5A52` | `#B3AEA4` | 6,2 · 8,2 | Etiketler, açıklamalar |
| `ucuncul` | `#6E6960` | `#9C978D` | 5,0 · 6,2 | Kuruş, kısayol ipucu, eksen yazısı, geçen ay çizgisi |
| `pasif` | `#A8A39A` | `#6F6A62` | 2,3 · 3,4 | **Yalnızca** devre dışı düğme (WCAG muafiyeti) |
| `vurgu` | `#24507A` | `#8DB4DD` | 7,6 · 8,4 | Birincil düğme, bağlantı, odak halkası, etkin ikon |
| `vurgu_ustu` | `#FFFFFF` | `#10202F` | 8,4 · 7,6 | Birincil düğme yazısı (vurguya karşı) |
| `gelir` | `#2E6B4F` | `#86C4A4` | 5,7 · 9,0 | Gelir tutarı, net artı, başarı işareti |
| `uyari` / `uyari_zemin` | `#7A4F00` / `#F7EBD2` | `#E8BC6A` / `#3A2E17` | 6,0 · 7,5 | %80 eşiği ("yakın") |
| `uyari_dolgu` | `#B07A12` | `#D9A441` | grafik | Gösterge çubuğu, %80–100 |
| `asim` / `asim_zemin` | `#9E2A1F` / `#F6E1DC` | `#F29A8E` / `#3D1F1B` | 6,0 · 6,9 | %100 eşiği ("aşıldı"), hatalı satır |

### Koddaki adlar

Token adları Türkçe; koddaki karşılıkları İngilizce (CLAUDE.md, dil kuralı). Renkler
`crates/cuzdan-gui/src/theme.rs` içindeki `Palette` yapısının alanlarıdır (`LIGHT`, `DARK`).

| Token | `Palette` alanı | Token | `Palette` alanı |
|---|---|---|---|
| `zemin` | `background` | `pasif` | `disabled` |
| `yuzey` | `surface` | `vurgu` | `accent` |
| `kenar` | `sidebar` | `vurgu_ustu` | `on_accent` |
| `secili` | `selected` | `gelir` | `income` |
| `cizgi` | `rule` | `uyari` / `uyari_zemin` | `warning` / `warning_background` |
| `ince` | `hairline` | `asim` / `asim_zemin` | `danger` / `danger_background` |
| `murekkep` | `ink` | `ikincil` | `secondary` |
| `ucuncul` | `tertiary` | `uyari_dolgu` | `warning_fill` |

Yazı boyutları `theme::size` (`baslik_xl` → `TITLE_XL`, `rakam_l` → `FIGURE_L`, `ekran` →
`SCREEN`, `vurgulu` → `EMPHASIS`, `govde` → `BODY`, `ikincil` → `SMALL`, `etiket` → `LABEL`),
boşluklar `theme::space`, köşeler `theme::radius` modülünde. Kategori paleti `Palette::categories`
ve `Palette::uncategorized` alanlarında; bir kategorinin rengini `theme::category_color` verir.

### Kategori paleti

Sekiz renk, zemine karşı en az 3:1. Yan yana gelen renkler açıklıkta da ayrışır, yalnızca tonda
değil; mavi/turuncu çifti kırmızı/yeşilden önce gelir (renk körlüğü). Tabloda olmayan bir kategori,
adından hesaplanan sabit bir sırayla paletten renk alır (M14): aynı ad her ay aynı rengi alır. Renk her zaman kategori adıyla birlikte görünür.

| Kategori | Açık | Koyu | Açıkta kontrast |
|---|---|---|---|
| Market | `#2F6690` | `#6FA0C8` | 5,6 |
| Faturalar | `#8E4A1F` | `#D48A55` | 6,1 |
| Yeme-İçme | `#3A7D44` | `#6DB27A` | 4,6 |
| Eğlence | `#8E5572` | `#C08BA5` | 5,2 |
| Ulaşım | `#4F8A8B` | `#7DB8B8` | 3,6 |
| Sağlık | `#A3741F` | `#D9AE5C` | 3,8 |
| Abonelikler | `#5D6B7A` | `#93A1B0` | 5,0 |
| Kategorisiz | `#857F75` + kesikli kenar | `#6E6A63` | 3,6 |

## Yazı

IBM Plex Sans ve IBM Plex Mono, SIL Open Font License 1.1. İkisi de Türkçe harflerin hepsini
(`İ ı Ş ş Ğ ğ`) içerir ve uygulamaya gömülür; kullanıcının bilgisayarında kurulu olması gerekmez.

| Token | Boyut / kalınlık | Yazı tipi | Örnek kullanım |
|---|---|---|---|
| `baslik_xl` | 28 / 600 | Sans | İlk açılış başlığı |
| `rakam_l` | 26 / 500 | Mono | Özet şeridindeki tutarlar |
| `rakam_m` | 22 / 500 | Mono | Seçili işlem tutarı, içe aktarma özeti |
| `baslik` | 20 / 600 | Sans | Tamamlandı ekranları |
| `ekran` | 18 / 600 | Sans | Ekran başlığı (üst çubuk) |
| `vurgulu` | 15 / 600 | Sans | Önizleme sonucu, ayrıntı başlığı |
| `govde` | 13 / 400 | Sans | Varsayılan metin, tablo hücresi |
| `tutar` | 13 / 400 | Mono | Tablodaki tutarlar, açıklamalar (banka metni) |
| `ikincil` | 12 / 400 | Sans | Açıklama, alt bilgi |
| `etiket` | 11 / 500 | Sans / Mono | Menü grup adı, kısayol ipucu, eksen |

Banka açıklamaları (`MİGROS ATAŞEHİR`) Mono ile yazılır: makine metnidir ve sütunda hizalı durur.

## Tutar yazımı

- Biçim: `1.124,80` (binlik nokta, ondalık virgül), para birimi gerekiyorsa sonda `₺`.
- Eksi işareti U+2212 (`−`), kısa çizgi (`-`) değil; artı yalnızca gelirde ve nette yazılır.
- Kuruş kısmı `ucuncul` renkte; tutar sağa hizalı.
- Değer her zaman core'daki `Money` (tamsayı kuruş) değerinden üretilir, arayüz hesap yapmaz.

## Boşluk, köşe, çizgi

- Boşluk ölçeği: `4 8 12 16 24 32 48`. Ekran kenar boşluğu 28 (üst çubukla hizalı), bölümler arası 32.
- Köşe yarıçapı: çubuk 2, rozet 4, düğme ve giriş 6, büyük alan (sürükle-bırak) 8.
- Çizgi: 1 px. Özet şeridinin üst çizgisi `murekkep`, diğerleri `cizgi`/`ince`.
- Hedef boyutlar: düğme yüksekliği 32–40, tablo satırı 32, menü öğesi 32.
- Odak halkası: 2 px `vurgu`, 2 px dışarıda.

## Yerleşim

- Pencere en az 1024 × 700, tasarım boyutu 1280 × 800.
- Kenar çubuğu 216 px sabit; içerik geri kalanı doldurur.
- Üst çubuk 56 px: ekran adı, ay seçici, arama/komut, birincil eylem.

## Uygulama ikonu

Dosya: `crates/cuzdan-gui/assets/icon/walleteria.svg` (64×64 birim). Vurgu mavisi (`vurgu`) yuvarlatılmış
kare zemin (köşe 14) üstünde kâğıt rengi (`zemin`) bir cüzdan. Gövdede üç defter cetveli ("muhasebe
defteri" dili, ILKELER.md), sağda mürekkep (`murekkep`) renkli kopça. Arkadan yarı saydam bir kart görünür.
Küçük boyutta (16 px) cetveller ve kopça okunur kalır; kart yalnızca büyük boyutta fark edilir.
Kenar çubuğunda 20 px, pencere ikonu olarak 256 px'e çevrilerek kullanılır (`icon` modülü).
