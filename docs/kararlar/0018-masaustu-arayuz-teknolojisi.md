# 0018 — Masaüstü arayüz teknolojisi: iced

- Durum: Kabul edildi
- Aşama: M12

## Bağlam
Walleteria'ya TUI (M08) ve HTTP API'den (M09) sonra üçüncü bir arayüz, bir masaüstü uygulaması
ekliyoruz. Seçeceğimiz teknoloji üç şeyi aynı anda karşılamalı:

1. **Öğrenme hedefi:** Proje Rust öğrenmek için var. Arayüz kodunun büyük kısmı başka bir dilde
   yazılırsa M13–M18 Rust öğretmez.
2. **Tasarım:** M12'de onaylanan "Defter" tasarımı (`docs/tasarim/`) özgün renk ve yazı tipi,
   karışık stilli metin, kendi çizdiğimiz grafikler, üst katman (toast) ve klavyeyle tam kontrol ister.
3. **Mimari:** Arayüz, TUI gibi yalnızca port'lar üzerinden çekirdeğe bağlanan bir adaptör olmalı
   (ADR 0012); çekirdeğe arayüz bağımlılığı girmemeli.

## Seçenekler
- **iced 0.14** ← seçilen. Saf Rust, Elm mimarisi (`Message` enum'u, `update`, `view`), GPU ya da
  yazılımla çizim. Artıları: M08'de TUI için seçtiğimiz modelin aynısı (ADR 0013), bu yüzden
  öğrenilen bilgi birikir. `update` pencere açmadan test edilir. Özel tema ve stil fonksiyonları,
  `canvas` ile serbest çizim, `rich_text`, `stack` (üst katman), font gömme, pencere olayları
  (dosya bırakma) var. Eksileri: 1.0 olmadı, sürümler arasında API kırılıyor; belgeleri ve örnekleri
  Tauri kadar zengin değil; bazı ayrıntılar (kesikli kenar, metin kısaltma) elle yapılmalı.
- **Tauri 2.** Arka uç Rust, arayüz HTML/CSS/JS (web görünümü). Artıları: tasarımda en geniş
  özgürlük, olgun ekosistem, prototipteki HTML'e en yakın sonuç. Eksileri: arayüz kodu JS/TS olur;
  Rust tarafı birkaç "komut" fonksiyonundan ibaret kalır, öğrenme hedefini karşılamaz. İki dil, iki
  derleme zinciri, aradaki serileştirme sınırı.
- **Slint.** Bildirimsel arayüz dili (`.slint`) + Rust mantığı. Artıları: güzel varsayılanlar,
  canlı önizleme, düşük kaynak kullanımı. Eksileri: arayüzün büyük kısmı ayrı bir DSL'de yazılır;
  lisansı (GPL / telifsiz-atıflı / ticari) ek bir karar gerektirir.
- **egui (eframe).** Anlık mod (immediate mode): her karede arayüz baştan kurulur. Artıları: en hızlı
  başlangıç, çok iyi belgeler. Eksileri: varsayılan görünümü "geliştirici aracı"; Defter gibi özgün
  bir tasarıma yaklaştırmak çok emek ister. Anlık mod, TUI'deki Elm modeliyle bilgi birikimi sağlamaz.
- **Dioxus (masaüstü).** React benzeri bileşenler, Rust'ta `rsx!` makrosu, web görünümüyle çizim.
  Artıları: CSS ile tasarım özgürlüğü, JS bilgisine yakın. Eksileri: kanca (hook) ve sinyal modeli
  "React'i Rust'ta yazmak" gibi; Rust'a özgü sahiplik ve enum ile durum modelini daha az öğretir.

## Karar
**iced, sürüm `0.14` aralığında sabit** (`iced = "0.14"`; Cargo bunu `>=0.14.0, <0.15.0` okur,
yani kırıcı bir 0.15 kendiliğinden gelmez). Gerekçe:

- Öğrenme hedefini en iyi karşılayan seçenek: arayüz baştan sona Rust, ve TUI'deki Elm mimarisinin
  devamı. "Aynı fikir, iki farklı çizim katmanı" karşılaştırması tek başına değerli bir ders.
- Tasarımın gerektirdiği yapı taşları var. İçermediklerine (kesikli kenar, metin kısaltma) çözüm
  `docs/tasarim/ILKELER.md` sonundaki tabloda yazılı.
- `cuzdan-gui` yeni bir adaptör crate'i olur: `cuzdan-core`'a port'lar üzerinden bağlanır,
  SQLite'ı bilmez (TUI ile aynı kural). Çekirdeğe iced bağımlılığı girmez.

Prototip, iced'de yapılamayacak bir şey içermesin diye bilinçli olarak sınırlandı (bulanıklık,
CSS animasyonu, karmaşık seçiciler yok).

## Sonuçlar
- Kolaylaştırdı: M13–M18'de her şey Rust; `update` fonksiyonları TUI'deki gibi pencere açmadan test
  edilir. Tema token'ları tek bir Rust modülünde (`theme`) toplanır.
- Zorlaştırdı: HTML prototipindeki bazı küçük şeyler (kesikli kenar, yapışkan tablo başlığı, metin
  kısaltma) iced'de elle kurulur. iced'in belgeleri seyrek; örnek kodlar ve kaynak kodu okumak gerekecek.
- Riskler ve izleme: (1) iced 0.15 çıkınca yükseltme ayrı bir iş olarak planlanır, kendiliğinden
  yapılmaz. (2) Tablo, sanal kaydırma (100.000 satır) ve metin kısaltma M15'te ölçülerek doğrulanır;
  yetmezse yalnızca görünen satırlar üretilir. (3) Windows'ta GPU sürücüsü sorunu olursa iced'in
  yazılımla çizim arka ucuna düşülebilir.
- İleride: Bu karar tasarımı bağlamaz. Teknoloji değişirse (ör. Tauri) `docs/tasarim/` aynen geçerli
  kalır; yeni bir ADR bu kararın yerini alır.
