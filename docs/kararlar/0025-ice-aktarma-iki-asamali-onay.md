# 0025 — İçe aktarma: iki aşamalı onay, bırakarak iptal, arayüzün veritabanını oluşturması

- Durum: Kabul edildi
- Aşama: M17

## Bağlam

Masaüstü uygulaması M17'de ilk kez kullanıcının dışarıdan getirdiği bir dosyayı veritabanına
yazıyor. Kabul kriterleri iki şey istiyor:

- Önizlemede vazgeçilirse veritabanı değişmemeli.
- Ağ yokken kur güncellemesi anlaşılır bir hata göstermeli ve arayüz donmamalı.

Üç soru var:

1. Okuma ile yazma nasıl ayrılır, önizlemedeki sayılar kayıttan sonra da doğru kalır mı?
2. Süren bir kur güncellemesi nasıl iptal edilir?
3. Veritabanı dosyası yoksa arayüz ne yapar?

## Seçenekler

### 1. Okuma ve yazma

- **Tek adım: oku ve kaydet, sonra "geri al" sun (M16a'daki gibi).**
  - Artı: bir tıklama az.
  - Eksi: yanlış biçimle okunmuş bir ekstre (tarih/tutar sütunları karışık) önce veritabanına
    girer. Geri alma ancak fark edilirse işe yarar. Hatalı satırlar da kayıttan SONRA görünür.
- **Bir işlemde (transaction) kaydet, kullanıcı onaylayınca `COMMIT` et.**
  - Artı: önizleme gerçek kaydın kendisi.
  - Eksi: kullanıcı düşünürken veritabanında açık bir yazma işlemi durur. Başka her yazma
    (sınıflandırma, kurlar) bekler; SQLite tek yazar kabul eder. Depo portu da işlem kavramını
    bilmiyor.
- **İki aşama: önce salt okunur önizleme, onaylanınca kaydet (seçilen).**
  - Artı: önizleme depoyu `&R` ile alır, yani derleyici yazmayı imkânsız kılar. Vazgeçmek için
    hiçbir şeyi geri almak gerekmez.
  - Eksi: "zaten kayıtlı" sayısını kaydetmeden bilmek için yeni bir sorgu gerekir. Bir de
    önizleme ile kayıt arasında veritabanı değişebilir.

Kayıt sırasında `save_many` yine parmak izine bakıp kayıtlı olanları atlar. O araya başka bir kayıt
girse bile bir işlem iki kez yazılmaz; yalnızca sonuç cümlesindeki sayı önizlemedekinden farklı
olabilir. Arayüz zaten aynı anda tek yazmaya izin veriyor (`writing` kilidi).

### 2. Kur güncellemesini iptal

- **M10'daki `CancellationToken`.** Worker'ın yeniden deneme döngüsü belirteci denemeler ARASINDA
  kontrol ediyor. Süren bir HTTP isteği zaman aşımına (10 sn) kadar sürerdi; "İptal"e basan
  kullanıcı on saniye bekleyebilirdi.
- **Future'ı bırakmak: `Task::abortable` (seçilen).** iced görevi sarar ve bir `Handle` verir;
  `abort()` future'ı bırakır (drop). Rust'ta future'lar yalnızca yoklandıkça (poll) ilerler:
  bırakılan future bir daha çalışmaz. İçindeki `reqwest` isteği de kendi `Drop`'uyla bağlantıyı
  kapatır. Her `.await` kendiliğinden bir iptal noktası olur.

Bırakmanın bir sınırı var: `spawn_blocking`'e verilmiş kayıt adımı bırakılamaz. İptal o ana denk
gelirse kurlar yine de yazılır. Bu zararsız: kurlar doğru kurlardır ve geç gelen sonuç mesajı
durum tarafından yok sayılır (`RatesJob::Idle` iken gelen `RatesUpdated` bildirim üretmez).

### 3. Veritabanı dosyası yoksa

M13–M16'da `cuzdan gui` dosya yoksa bellekte boş bir depo açıyordu (okuma komutları dosya
oluşturmaz, M05). Arayüz artık yazan bir uygulama; bu davranışla içe aktarılan işlemler pencere
kapanınca kaybolurdu.

- **Bellekte açmaya devam etmek, içe aktarmada uyarmak.** İlk kullanıcı için anlaşılmaz bir hata.
- **`ice-aktar` gibi dosyayı oluşturmak (seçilen).** Boş veritabanında "Defter boş" ilk açılış
  ekranı görünür; ilk içe aktarma kalıcıdır.

## Karar

1. İçe aktarma iki aşamalı: `import::prepare` depoyu yalnızca okur (`&R`), `import::commit`
   kaydeder. Önizleme ile kayıt AYNI işlem listesini kullanır (`Arc<ImportPreview>`); "zaten
   kayıtlı" bilgisi `TransactionRepository::already_saved`'den gelir. Bu fonksiyon `save_many` ile
   aynı parmak izi hesabını kullanır.
2. Kur güncellemesi `Task::abortable` ile iptal edilir. Ağ beklemesi async, depoya yazma
   `spawn_blocking`'de. İlerleme bir saat aboneliğiyle (`time::every`) gösterilir. Abonelik yalnızca
   bir şey zamana bağlıyken vardır (`State::needs_clock`).
3. `cuzdan gui` veritabanı dosyasını oluşturur. Biçim ve kural dosyaları isteğe bağlı: yoksa boş
   açılır, varsa ama hatalıysa hata verir.

Hata bildirimleri kendiliğinden kapanmaz, bilgi bildirimleri 5 sn sonra kapanır: okunmadan kaybolan
bir hata hiç gösterilmemiş bir hatadır.

## Sonuçlar

- Kabul kriterleri testli: `preparing_and_cancelling_leaves_the_repository_unchanged`,
  `the_previewed_count_is_what_gets_saved_including_repeated_rows`,
  `enter_saves_the_shown_preview_and_escape_cancels_without_writing`,
  `a_rate_update_runs_once_ticks_and_reports_a_clear_error`. Ekran denemesi M17 notunda.
- Bir arka plan sonucu geç gelebilir. İki yerde sonucu, beklenen işle eşleşiyorsa kabul ediyoruz:
  okuma sonucu istekle (`ImportRequest`) birlikte döner, kur sonucu `RatesJob::Running` iken
  işlenir. Yeni arka plan işleri aynı kalıbı izlemeli.
- `prepare` iki port istiyor (`TransactionRepository + RateStore`). Arayüz bunları `Store` üst
  trait'inde topluyor.
- Açık kalanlar (Fikir Havuzu):
  - içe aktarmayı geri almak (bir içe aktarmanın işlemlerini topluca silmek)
  - kalıcı "son içe aktarmalar" listesi
  - geçmiş tarihli kur arşivi: "Güncelle" yalnızca bugünün kurlarını indiriyor. İşlem tarihine
    yakın bir kur olmadığı için eski bir yabancı para ekstresi önizlenemiyor.
- Yeni bir dosya seçici bağımlılığı (`rfd`) geldi; gerekçe M17 notunda.
