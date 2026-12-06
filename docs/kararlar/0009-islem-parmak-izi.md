# 0009 — İşlem kimliği ve parmak izi

- Durum: Kabul edildi
- Aşama: M04

## Bağlam
Aynı ekstreyi (ya da kesişen iki ekstreyi) ikinci kez içe aktarmak çift kayıt üretmemeli. Ama banka çoğu zaman her işleme benzersiz bir kimlik vermez, ve **aynı gün aynı yerde aynı tutarda iki kahve** meşru olarak iki ayrı işlemdir. İçerikten türeyen bir kimlik bu ikisini tek sayar. Mükemmel bir çözüm yok; ödünleşimleri açıkça seçmek gerekiyor.

## Seçenekler
- **İçerik özeti (tarih + açıklama + tutar) yalnızca**: Basit, idempotent. Ama iki meşru kahveyi tek kayda indirir: **veri kaybı**, ve sessiz. Reddedildi.
- **Bankanın işlem numarası (dekont no)**: Varsa en doğrusu. Ama CSV'lerin çoğunda yok ve alan adı bankaya göre değişir; biçim yapılandırmasına eklenmesi gerekir. İleride isteğe bağlı olarak eklenebilir (Fikir Havuzu).
- **İçerik özeti + ekstre içindeki tekrar sırası (n)** ← seçilen. Aynı üçlünün ekstredeki 0., 1., 2. tekrarı farklı parmak izi alır.
- **Her içe aktarmada rastgele UUID**: Hiçbir şey tekrarlanamaz; idempotency yok. Reddedildi.
- **Dönemi sil, yeniden yaz (replace)**: Ekstrenin kapsadığı tarih aralığındaki kayıtları silip yenisini yazmak. Elle yapılan kategori düzeltmelerini ve sonradan eklenen verileri ezer. Reddedildi.

## Karar
**Parmak izi = `tarih | açıklama (boşlukları sadeleştirilmiş) | kuruş | n`**, düz metin olarak, veritabanında `UNIQUE` sütun.

- `n`, AYNI ekstre (aynı `save_many` çağrısı) içinde aynı üçlünün kaçıncı tekrarı olduğudur. İki meşru kahve `...|0` ve `...|1` olur, ikisi de saklanır. Aynı dosyayı yeniden vermek aynı parmak izlerini üretir: hepsi "zaten var".
- Hash yerine düz metin: okunabilir, hata ayıklaması kolay, çakışma ihtimali sıfır. Bedeli birkaç bayt.
- Açıklamada yalnızca boşluklar sadeleştirilir; **harf büyüklüğü korunur** (banka büyük/küçük harfi değiştirirse yeni işlem sayılır, "akıllı" birleştirme yok).
- Veritabanı da `UNIQUE` kısıtıyla çift kaydı reddeder: uygulama hatası yapsa bile son savunma hattı.
- İşlemin kimliği (`id`) depoya aittir: depo kaydederken kendi `id`'sini atar, girdideki `id` (içe aktarma sırası) yok sayılır.

## Sonuçlar
- Kolaylaştırdı: İki meşru işlem korunur; aynı ya da kesişen ekstreyi tekrar yüklemek güvenlidir (kesişimdeki ortak işlemler atlanır, yeniler eklenir).
- **Bilinen sınırlar (bilerek kabul edildi):**
  1. Banka açıklamayı sonradan değiştirirse (düzeltme, farklı biçim) aynı işlem yeni sayılır ve çift kayıt oluşur.
  2. Hesap kavramı yok: iki farklı hesapta aynı gün aynı tutarda aynı açıklamalı işlem tek kayıt gibi davranır. Çözüm: parmak izine hesap kimliği eklemek (Fikir Havuzu).
  3. Bankanın sildiği/iptal ettiği bir işlem bizde silinmez: depo ekleme odaklıdır.
  4. Bir ekstre günün işlemlerini yarıda keserse (kahve|0 var, kahve|1 sonraki ekstrede), doğru sonuç yine çıkar: sonraki ekstredeki `|0` atlanır, `|1` eklenir.
- Kategoriler yalnızca YENİ eklenen kayıtlara uygulanır; zaten var olan işlemin kategorisi kurallar değişse de güncellenmez. Yeniden kategorileme ayrı bir komut olmalı (`find_uncategorized` bunun için hazır; M08'de elle atama gelecek).
