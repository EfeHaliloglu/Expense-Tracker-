# Tasarım ilkeleri: "Defter"

Walleteria'nın masaüstü arayüzü (M13–M18) bu belgeye göre yapılır. Renk ve ölçüler `TOKENLAR.md`
dosyasında, ekranların tek tek tarifi `EKRANLAR.md` dosyasında. Onaylı görsel prototip:
<https://claude.ai/artifact/VJvt7DCbJfQKv88NGwBun9> (yalnızca depo sahibine açık).

## Fikir

Bir muhasebe defteri: kâğıt zemin, mürekkep yazı, cetvel çizgileri. Ekranın yıldızı rakamlardır;
süs onlarla yarışmaz. Uygulama her açılışta tek bir soruyu cevaplamalı: **"Bu ay param nereye
gidiyor ve ay sonunda ne olacak?"**

## İlkeler

1. **Rakam önce gelir.** Tutarlar eş genişlikli yazı tipiyle (IBM Plex Mono) ve sağa hizalı yazılır;
   rakam sütunları alt alta hizalanır. Kuruş kısmı soluk yazılır, göz önce lirayı okur.
2. **Renk anlam taşır, süs değildir.** Tek vurgu rengi (mürekkep mavisi) etkileşim içindir:
   seçili öğe, birincil düğme, bağlantı, odak halkası. Kırmızı yalnızca **limit aşımı** içindir;
   gider kırmızıya boyanmaz (her şey gider olunca kırmızı anlamını yitirir).
3. **Renk tek başına konuşmaz.** Her renkli işaretin yanında yazı vardır: kategori adı, "%112 · aşıldı"
   gibi durum metni. Renk körlüğünde ve gri tonlu baskıda da ekran okunur.
4. **Kutu değil cetvel.** Bölümler gölgeli kartlarla değil, başlık + ince çizgiyle ayrılır.
   Önemli bir özet satırının üstünde kalın (mürekkep) çizgi, altında ince çizgi vardır.
5. **Yoğun ama ferah.** Masaüstü uygulaması: gövde 13 px, tablo satırı 32 px. Boşluk ölçeği 4'ün
   katlarıdır (`TOKENLAR.md`); "biraz daha" diye rastgele boşluk eklenmez.
6. **Her şey klavyeyle yapılabilir.** Fare de tam desteklenir ama klavye birinci sınıftır:
   `1`–`7` ekranlar, `←`/`→` ay, `/` arama, `j`/`k` satır, `Ctrl+K` komut paleti, `Ctrl+Z` geri al.
   Kısayol ipuçları arayüzde görünür (kenar çubuğu, düğme içindeki `kbd`).
7. **Önce göster, sonra yaz.** Kalıcı bir değişiklik (ekstre kaydı, kural ekleme, limit değiştirme)
   önce sonucunu gösterir: "25 işlem kaydedilecek, 2 satır hatalı", "bu kural 2 işlemle daha
   eşleşiyor". Onaydan önce hiçbir şey diske yazılmaz.
8. **Geri alınabilirlik.** Hızlı ama geri alınabilir işlem, yavaş ve "Emin misin?" pencereli işlemden
   iyidir. Kategori atama ve kural ekleme `Ctrl+Z` ile geri alınır; onay penceresi yalnızca geri
   alınamayan işler için kullanılır.
9. **Durumlar da tasarımdır.** Her ekranın boş, yükleniyor ve hata hâli çizilir (`EKRANLAR.md`).
   Boş ekran "veri yok" demekle kalmaz, ne yapılacağını söyler.
10. **Arayüz çekirdeği tekrar etmez.** Hesap `cuzdan-core`'da yapılır; arayüz yalnızca gösterir.
    Ekrandaki her sayı core'daki bir fonksiyondan gelir (`MonthlyReport`, `Budget::evaluate`...).

## Kaçınılacaklar

Bunlar "yapay zekâ işi" ya da hazır şablon görünümü veren, bu uygulamada **kullanılmayacak** şeyler:

- Gradyan zeminler, cam efekti (blur), parlama, gölgeli kart ızgarası
- Emoji ikonlar (ikonlar 16 px, 1,5 px çizgili, tek renk)
- Pasta ve halka grafikler (dilim büyüklüklerini göz karşılaştıramaz; yatay çubuk kullan)
- Mor/eflatun vurgu renkleri, neon renkler
- Uydurma "akıllı öneriler", motivasyon cümleleri, gereksiz karşılama metinleri
- Yalnızca renkle verilen durum bilgisi
- Ekranın ortasında devasa tek bir sayı ve etrafında boşluk ("hero metric")
- Sola renkli şerit eklenmiş kartlar

## iced'e uygunluk

Prototip HTML'de çizildi ama hedef iced 0.14 (ADR 0018). Bu yüzden prototipte iced'de karşılığı
olmayan bir şey kullanılmadı. Bilinen farklar ve çözümleri:

| Prototipte | iced'de |
|---|---|
| Kesikli kenar (`dashed`): sürükle-bırak alanı, "Yeni kategori" düğmesi | `Canvas` ile `LineDash` çizilir; olmazsa düz ince çizgi |
| Kuruşun soluk yazıldığı karışık stilli tutar | `rich_text` ve `span` |
| Bildirim balonu (toast), yapışkan tablo başlığı | `stack` ile üst katman; başlık kaydırılan alanın dışında ayrı satır |
| Grafik (çizgi, çubuk, bütçe göstergesi) | `canvas::Program` (M14) |
| Uzun açıklamanın `…` ile kesilmesi | iced 0.14'te metin kısaltma desteği M15'te denenecek; yoksa sütun genişliğine göre core'da kısaltılır |
