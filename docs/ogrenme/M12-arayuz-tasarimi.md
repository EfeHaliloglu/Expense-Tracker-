# M12 — Arayüz tasarımı ve prototip

## 1. Bu aşamada ne yaptık?
Masaüstü uygulamasına tek satır Rust yazmadan önce nasıl görüneceğine ve davranacağına karar
verdik. "Defter" adını verdiğimiz görsel dil yazıya döküldü: ilkeler, renk ve yazı token'ları,
yedi ekranın tarifi. Aynı tasarım, sentetik verilerle çalışan tıklanabilir bir prototipe dönüştü:
ekranlar arasında gezilebiliyor, arama ve sıralama çalışıyor, kategori atanıp kural önizlenebiliyor.
Arayüz teknolojisi olarak iced seçildi (ADR 0018). Bu aşamada uygulamanın davranışı değişmedi.

## 2. Kodu okuma sırası
Bu aşamada Rust kodu yok; okuma sırası belgeler ve prototip:

1. `docs/tasarim/ILKELER.md`: fikir, on ilke, kaçınılacaklar, iced'e uygunluk tablosu.
2. Prototip (<https://claude.ai/artifact/VJvt7DCbJfQKv88NGwBun9>): önce **Özet**, sonra **Kategorisiz**
   (kalıbı değiştirip önizlemenin nasıl değiştiğine bak), **Kurallar** ("KAHVECİ ŞOK" örneği),
   **İçe aktar**, **Bütçe** ("Limitleri düzenle" ile geçersiz bir tutar yaz), **İlk açılış**,
   **Özet · koyu tema**, **Token'lar**.
3. `docs/tasarim/TOKENLAR.md`: prototipteki her rengin ve boyutun adı ve gerekçesi.
4. `docs/tasarim/EKRANLAR.md`: her ekranın durumları ve verinin çekirdekte nereden geleceği.
   "Veri" satırları M13–M18'de çekirdeğe ne ekleneceğinin listesi.
5. `docs/kararlar/0018-masaustu-arayuz-teknolojisi.md`.

## 3. Tasarım kararları
- **Önce tasarım, sonra kod.** Arayüzde en pahalı hata yanlış şeyi güzelce kodlamaktır. HTML
  prototipi bir saatte değişir; aynı değişiklik iced'de bir aşama sürebilir.
- **Tasarım token'ları (design tokens).** Kod hiçbir yerde ham renk yazmaz; `vurgu`, `ikincil` gibi
  adlar kullanır. M13'te bu tablo bir Rust modülüne dönüşecek. C#'taki `ResourceDictionary` ya da
  CSS değişkenleri (`--vurgu`) ile aynı fikir.
- **Renk anlam taşır, süs değildir.** Kırmızı yalnızca limit aşımı için. Gider kırmızıya
  boyanmaz, yoksa her şey kırmızı olur ve renk anlamını yitirir.
- **Önce göster, sonra yaz.** İçe aktarma, kural ekleme ve limit değiştirme önce sonucunu gösterir.
  Bu ilke M16 ve M17'de çekirdeğe "kuru çalıştırma (dry-run)" fonksiyonları eklememizi gerektirecek.
- **Teknoloji:** iced, çünkü arayüz baştan sona Rust kalıyor ve TUI'deki Elm mimarisinin devamı
  (ADR 0018). Tauri tasarımda daha özgür olurdu ama arayüzü JavaScript'e taşırdı.

## 4. Tasarım günlüğü
Bu aşamada derleyici yok; onun yerine tasarımı denetlerken bulunan ve düzeltilen hatalar:

- **Kontrast hesabı üç rengi reddetti.** Kategori renkleri gözle seçildi, sonra WCAG formülüyle
  hesaplandı. Sağlık (`#C08A2E`, 2,76:1), Kategorisiz (`#9A958C`, 2,71:1) ve geçen ay çizgisi
  (`#A8A39A`, 2,28:1) grafik işaretleri için gereken 3:1'in altında kaldı. Koyulaştırıldılar
  (`#A3741F` 3,8; `#857F75` 3,6; geçen ay çizgisi `ucuncul` 5,0). **Ders:** "gözüme okunaklı
  geliyor" bir ölçüm değildir, tıpkı M11'deki "ölçmeden optimizasyon yok" kuralı gibi.
- **Turuncu ile yeşil aynı açıklıktaydı.** Faturalar (`#A45A2A`) ve Yeme-İçme (`#3A7D44`) farklı
  tonlardı ama açıklıkları neredeyse eşitti (0,154 ile 0,160). Kırmızı-yeşil renk körlüğünde ikisi
  aynı görünür. Faturalar koyulaştırıldı (`#8E4A1F`, 0,107). **Ders:** ayırt edilmesi gereken renkler
  açıklıkta da ayrışmalı.
- **Prototip verisi gerçek yapılandırmayla çelişiyordu.** İlk sürümde Özet'teki bütçede Eğlence
  yoktu ama `config/butce.toml`'da Eğlence için 500,00 TL limit var (640,00 harcamayla %128,
  aşılmış). İşlem ayrıntısındaki "kural nedeni" metinleri de `config/kurallar.toml`'daki gerçek
  kalıplarla uyuşmuyordu ("fatura" yerine "elektrik"). Prototipteki bütün sayılar ve kurallar
  depodaki gerçek yapılandırmaya göre yeniden hesaplandı: Özet'teki toplam, kategori toplamları ve
  grafik, İşlemler'deki 25 işlemin toplamıyla kuruşu kuruşuna aynı. **Ders:** inandırıcı olmayan
  sahte veri tasarım hatalarını gizler; veri tutarlıysa tasarım gerçek soruları ortaya çıkarır
  ("Kategorisiz kutusu yalnızca bu ayı mı, bütün ayları mı göstermeli?").
- **"Zaten kayıtlı" sayısı toplamı bozuyordu.** İçe aktarma önizlemesinde Aralık'ın kendi
  işlemleri "zaten kayıtlı" gösterilmişti; o zaman kaydedilecek 25 değil 23 olurdu. Doğru senaryo:
  ekstre önceki ayın son günleriyle çakışır, çakışan satırlar parmak izi (ADR 0009) sayesinde atlanır.

## 5. İleri okuma
- iced kitabı ve örnekleri: <https://book.iced.rs>, <https://github.com/iced-rs/iced/tree/master/examples>
- Elm mimarisi: <https://guide.elm-lang.org/architecture/>
- WCAG 2.2, 1.4.3 Kontrast (en az) ve 1.4.11 Metin dışı kontrast: <https://www.w3.org/TR/WCAG22/>
- IBM Plex yazı tipleri: <https://github.com/IBM/plex>
