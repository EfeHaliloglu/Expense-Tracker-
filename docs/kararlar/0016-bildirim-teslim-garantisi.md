# 0016 — Bildirim teslim garantisi ve çift uyarının önlenmesi

- Durum: Kabul edildi
- Aşama: M10

## Bağlam
Servis bütçe aşımını denetleyip Telegram'a bildirim gönderiyor. Kabul kriteri: **aynı uyarı iki kez gitmemeli**; ayrıca ağ hataları ve Ctrl+C anında uyarı **sessizce kaybolmamalı**. Her saat çalışan bir denetim, durum aynı kaldıkça aynı uyarıyı yeniden üretir; servis yeniden başlayabilir; iki servis süreci aynı veritabanına bakabilir. Dağıtık sistemlerdeki bilinen ikilem: "tam olarak bir kez" (exactly-once) teslim ağ üzerinde sağlanamaz; "en az bir kez" (at-least-once, kopya olabilir) ile "en fazla bir kez" (at-most-once, kayıp olabilir) arasında seçim yapılır.

## Seçenekler
1. **Bellekte "gönderildi" kümesi.** Basit, ama yeniden başlatınca unutulur: her açılışta aynı uyarılar yeniden gider.
2. **Önce gönder, sonra işaretle (at-least-once).** Gönderim başarılıysa ve işaretlemeden önce süreç çökerse uyarı tekrar gider. İki süreç aynı anda çalışırsa ikisi de gönderir. Kayıp yok, kopya var.
3. **Önce işaretle (atomik `claim`), sonra gönder; gönderim kalıcı başarısız olursa ya da iptal edilirse işareti geri al (seçilen).** Kopya yok (tek atomik komut); gönderim başarısız olunca işaret geri alındığından kayıp yok; yalnızca "işaretledikten sonra, gönderimden önce SÜREÇ ÇÖKERSE" (güç kesintisi, `kill -9`) uyarı kaybolabilir.
4. **Teslim onaylı mesaj kuyruğu (outbox deseni).** Uyarıyı bir "gönderilecekler" tablosuna yaz, ayrı bir işçi gönderip "gönderildi" işaretlesin, takılanları zaman aşımıyla yeniden denesin. En sağlamı, ama bu uygulamanın ölçeği için fazla tören.

## Karar
**Seçenek 3**, şu parçalarla:
- **Kimlik:** `AlertKey = (ay, kategori, seviye)`. Aynı ay içinde `Warning` (%80) ve sonra `Exceeded` (%100) **iki ayrı** bildirimdir; ama her biri ay başına en fazla bir kez gider. Yeni ayda anahtar değiştiğinden uyarılar yeniden başlar.
- **Atomik `claim`:** `AlertLog::claim` tek bir `INSERT ... ON CONFLICT DO NOTHING`'tir ve "ilk kez eklendiyse `true`" döner. "Önce kontrol et, sonra ekle" yarışı (TOCTOU) yoktur; iki süreç aynı anda denese yalnızca biri `true` alır. `release` işareti siler.
- **Durumsuz üretici:** Bütçe denetimi her turda mevcut uyarıları kanala yazar ve "daha önce gönderildi mi"yi bilmez. Tekrar elemesi tüketicidedir (`deliver_alert`), bu yüzden üretici çökse ya da yeniden başlasa mantık bozulmaz.
- **Dayanıklılık:** Gönderim `retry` ile üstel geri çekilmeli (1 sn, 2 sn, 4 sn; üst sınır 30 sn) ve her istekte 10 sn zaman aşımı vardır. Yalnızca geçici hatalar (ağ, zaman aşımı, 429, 5xx) yeniden denenir; 4xx kalıcıdır. Bekleme `CancellationToken` ile kesilebilir.
- **Kapanış:** Ctrl+C `CancellationToken`'ı iptal eder. Süren gönderim kendi zaman aşımıyla biter, geri çekilme beklemeleri hemen kesilir, iptal edilen uyarının işareti **geri alınır** (bir sonraki çalıştırma yeniden üretir), kanal kapanınca dağıtıcı biter. Görevler `JoinSet` ile toplanır; hiçbiri yarım bırakılıp unutulmaz.
- **Gizlilik:** Mesajda yalnızca kategori adı, ay ve toplam tutarlar var; işlem açıklaması asla. Bot token'ı yalnızca ortam değişkeninden okunur (`CUZDAN_TELEGRAM_TOKEN`), `Debug` çıktısında ve hata mesajlarında gizlidir (`reqwest` hatalarından URL `without_url()` ile çıkarılır, çünkü token URL yolunda).
- **Kanal:** `mpsc::channel(32)`; dolunca üretici bekler (geri basınç). Kapasite sınırlı olduğundan bellek şişmez.

## Sonuçlar
- Kolaylaştırdı: Kabul kriteri testle kanıtlandı: aynı uyarı 3 tur üst üste üretilse ve servis onlarca tik çalışsa da tek bildirim gider; kalıcı hata ve iptal sonrası uyarı kaybolmaz, bir sonraki turda gider. Hiçbir ek altyapı (kuyruk, ikinci süreç) gerekmedi.
- Zorlaştırdı / sınırlar: (1) `claim` ile gönderim arasındaki çökme penceresinde uyarı kaybolur; kabul edilen risk, bedeli bir sonraki ay/seviye telafisidir. Bu istenmezse Seçenek 4'e (outbox) geçilir. (2) Telegram'a mesajın ulaştığına dair son kullanıcı onayı yok; "HTTP 200" teslim edildi demektir. (3) Servis tek sürücülü testle doğrulandı; iki gerçek sürecin aynı SQLite dosyasını yarıştırması elle denenmedi (SQLite kilitleme ve birincil anahtar bunu garanti eder, ama test yok). (4) `Ctrl+C` bağlantısı (`tokio::signal::ctrl_c` → iptal) kodda var ve iptal yolu testli; gerçek bir sinyalle uçtan uca test edilmedi (Windows'ta alt sürece Ctrl+C göndermek zor). (5) Kurlar ve bütçe denetimi aynı kilidi paylaşır; yavaş bir disk ikisini de yavaşlatır.
- İleride: Başka kanallar (e-posta) yalnızca yeni bir `Notifier` yazmaktır; çekirdek ve `AlertLog` değişmez. Birden çok kanal için `claim` anahtarına kanal adı eklenmelidir.
