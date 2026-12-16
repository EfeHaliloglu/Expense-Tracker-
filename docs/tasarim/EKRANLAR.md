# Ekranlar ve akışlar

Her ekran için amaç, içerik, etkileşim ve durumlar. "Veri" satırı, ekrandaki bilginin çekirdekte
nereden geldiğini (ya da hangi aşamada eklenmesi gerektiğini) söyler. Ekranların görseli prototipte:
<https://claude.ai/artifact/VJvt7DCbJfQKv88NGwBun9>.

## Ortak iskelet

- **Kenar çubuğu** (216 px): Görünüm grubu (Özet `1`, İşlemler `2`, Kategorisiz `3`, Bütçe `4`),
  Veri grubu (İçe aktar `5`, Kurallar `6`), altta Ayarlar `7` ve durum satırları (son kur zamanı,
  veritabanı ve işlem sayısı). Kategorisiz öğesinde bekleyen sayısını gösteren rozet var; sayı 0
  ise rozet gizlenir.
- **Üst çubuk** (56 px): ekran adı, ay seçici (`←`/`→`; gelecek aya geçilemez), arama/komut
  düğmesi (`Ctrl+K`), birincil eylem (çoğu ekranda "İçe aktar").
- **Seçili ay** bütün ekranlarda ortaktır; bir ekranda ay değişince diğerleri de değişir.
- **Bildirim** (toast) üst çubuğun altında bir şerit (M16a); bilgi bildirimleri 5 sn sonra
  kapanır, hatalar kapatılana kadar durur. "Geri al" bağlantısı taşıyabilir.

## 1. Özet (M14)

**Amaç:** "Bu ay param nereye gidiyor, ay sonunda ne olacak?" sorusuna tek bakışta cevap.

- **Özet şeridi:** Gider (geçen ayın *aynı dönemiyle* karşılaştırma, ay sürüyorsa tam ayla
  değil), Gelir, Net (artıysa `gelir` rengi), Kategorisiz (sayı + tutar, tıklanınca Kategorisiz ekranı).
- **Birikimli harcama:** bu ay düz çizgi, geçen ay kesikli çizgi; bugünün noktası ve değeri çizginin
  ucunda yazılı (ayrı bir açıklama kutusu yok).
- **Kategoriler:** yatay çubuklar, en büyükten küçüğe; çubuk boyu en büyük kategoriye göre, yanında
  tutar ve pay yüzdesi. Kategorisiz de listede, gri renkte.
- **En büyük harcamalar:** 5 satırlık tablo; "Tüm işlemler →".
- **Bütçe:** limitli kategoriler, en riskli üstte. Göstergede siyah dikey çizgi = ayın geçen kısmı.
- **Durumlar:** Boş veritabanı → İlk açılış ekranı. Seçili ayda işlem yok → "Aralık 2026'da işlem
  yok" ve önceki aya geçme bağlantısı. Yükleniyor → özet şeridinde `—`, grafik yerinde ince çizgi.
- **Veri:** `MonthlyReport` (M05), `Budget::evaluate`, günlük birikimli toplam için
  `chart::SpendingSeries` (M14).
- **M14'te uygulanırken netleşenler:** Bütçe satırında sıra ad + durum, gösterge, "harcanan / limit"
  (tutarlar adın yanında dar pencerede bölünüyordu). Kategori dökümünde raporun "Diğer" satırı
  "Kategorisiz" adıyla, gri ve kesikli çizilir. Seçili ayda işlem yoksa başlık "Ekim 2026: bu ayda
  işlem yok." (yılın okunuşuna bağlı `'da/'te` ekinden kaçınmak için eksiz).

## 2. İşlemler (M15)

**Amaç:** Bir işlemi bulmak ve nedenini anlamak.

- Araç satırı: açıklamada arama (`/`, Türkçe harf duyarsız), kategori süzgeç düğmeleri
  (Tümü, Kategorisiz, kategoriler), sağda süzülen işlem sayısı ve toplamı.
- Tablo: Tarih, Açıklama, Kategori, Tutar. Tarih ve Tutar başlıkları sıralar (tekrar tıklama yönü
  çevirir). Seçili satır `secili` zeminli.
- Sağ panel: seçili işlemin tarihi, açıklaması, tutarı; **kategorinin nedeni** ("Kural: açıklama
  "migros" içeriyor" ya da "Hiçbir kural eşleşmedi"), kaynak dosya ve satır, biçim, parmak izi;
  "Kategoriyi değiştir".
- Klavye: `j`/`k` gez, `/` ara, `Enter` düzenle, `Esc` aramayı temizle.
- **Durumlar:** Süzgeçle eşleşen yok → "Bu süzgeçle eşleşen işlem yok" + nasıl gevşetileceği.
- **Veri:** `find_by_month`; "nedeni" için kural motorunun hangi kuralın eşleştiğini döndürmesi
  gerekir (Fikir Havuzu'ndaki `--acikla`, M15'te eklenir). Kaynak dosya/satır şu an saklanmıyor:
  M15 planında karar verilecek (saklamak bir şema göçü ister).

**M15'te uygulanan (farklar):**
- Araç satırına "En az ₺" kutusu eklendi (mutlak değer; geçersiz metinde kırmızı kenarlık ve açıklama).
- Panel açıkken Kategori sütunu gizlenir: en küçük pencerede Açıklama'ya yer kalsın diye
  (kategori panelde yazılı). Panel genişliği 300 px.
- "Neden" beş durumdan biri: kural · bugünkü kural başka kategori diyor · elle atanmış ·
  kategorisiz ama artık bir kural eşleşiyor · hiçbir kural eşleşmedi.
- `Enter` paneli açıp kapatır; `Esc` önce aramayı temizler, arama boşsa paneli kapatır. Arama kutusu
  odaktayken ilk `Esc` yalnızca odaktan çıkarır (iced kutusu tuşu yakalar).
- Ertelendi: kaynak dosya/satır ve biçim (şema göçü ister) → M17; "Kategoriyi değiştir" → M16;
  parmak izi yerine şimdilik kayıt numarası gösteriliyor.

## 3. Kategorisiz (M16)

**Amaç:** Tanınmayan işlemleri hızla sınıflandırmak ve bunu kalıcı kurala çevirmek.

- Solda bekleyen işlemler listesi (`○` bekliyor, `●` şu an, `✓` bitti + seçilen kategori).
- Ortada işlemin açıklaması ve tutarı büyük, altında kategori düğmeleri (`1`–`8`, `9` yeni kategori),
  "Şimdilik atla" (`S`). Numaralar oturum boyunca sabit (M16a ekran denemesi: kullanıma göre
  yeniden sıralanınca kayıttan sonra kayıyordu).
- Kategori seçilince **kural paneli**: "Benzer işlemler için kural ekle" (varsayılan açık),
  eşleşme türü (içeriyor / ile başlıyor / düzenli ifade), önerilen kalıp (düzenlenebilir),
  eklenecek TOML bloğunun önizlemesi.
- **Canlı önizleme:** kalıp değiştikçe "Kaydedince N kategorisiz işlem daha kategori alacak" ve ilk
  beşi. Eşleşenlerden başka kategoride olanlar varsa sarı uyarı ("kural onları değiştirmez").
  Kalıp şu anki işleme uymuyorsa ayrı bir uyarı. Kural açıkken eşleşen kategorisizlere uygulama
  ayrı bir seçenek değil, kaydın parçası (M16a: önizleme = kayıt).
- `Enter` kaydet ve sonraki; `Ctrl+Z` son atamayı ve eklenen kuralı geri alır (balonda da "Geri al").
- Geçersiz düzenli ifade → kutu kırmızı kenarlı, kaydet düğmesi devre dışı.
- **Durumlar:** Hepsi bitti → "kategorisiz işlem kalmadı" özeti (kaç işlem, kaç kural).
- **Veri:** `Snapshot.inbox` (yüklemede, bütün aylar), `set_category` / `clear_category`,
  `rules::suggest_pattern` (M08). Önizleme: `RuleSet::with_rule` + `RuleSet::plan` (kuru
  çalıştırma). Geri alma: komut nesneleri (ADR 0023). Bildirim şeridi üst çubuğun altında.

## 4. İçe aktar (M17)

**Amaç:** Ekstreyi güvenle, ne olacağını görerek içeri almak.

- Adım 1 **Dosya:** sürükle-bırak alanı + "Dosya seç…" (`Ctrl+O`, her ekranda çalışır), tanımlı
  biçimlerin listesi; altında bu oturumda içe aktarılanlar. Dosya her ekranda pencereye
  bırakılabilir, ekran kendiliğinden açılır.
- Adım 2 **Önizleme:** dosya adı, boyutu, biçimin ayrıntısı (ayırıcı, kodlama, tarih biçimi);
  algılanan biçim (listeden değiştirilebilir, dosya yeniden okunur). Özet şeridi: kaydedilecek,
  zaten kayıtlı (parmak izi aynı), hatalı satır, kategorisiz kalacak. Okunamayan satırlar satır
  numarası ve Türkçe nedeniyle. İşlem tablosu durum sütunuyla ("Yeni" / "Zaten kayıtlı").
  "N işlemi kaydet" (`Enter`) / "Vazgeç" (`Esc`; vazgeçince veritabanı değişmez). Yeni işlem
  yoksa kaydet düğmesi pasif, yanında "hepsi zaten kayıtlı" cümlesi.
- Adım 3 **Bitti:** sonuç cümlesi; "Kategorisiz işlemleri sınıflandır", "Özete git", "Başka dosya".
- **Durumlar:** Biçim tanınmadı → biçim seçtiren hata; dosya 10 MiB'den büyük → okunmadan
  reddedilir; yabancı para ve kur yok → hatanın yanında "Kurları güncelle" (kurlar gelince dosya
  kendiliğinden yeniden okunur; Ayarlar ekranı M18'de).
- **Kurlar:** kenar çubuğunun altındaki kur satırı: son kur tarihi ve "Güncelle"; sürerken
  "Kurlar… N sn" ve "İptal". Hata bildirimi kapatılana kadar durur; bilgi bildirimleri 5 sn.
- **Veri:** `cuzdan-import` kayıt defteri ve algılama (M06), parmak izi (M04),
  `TransactionRepository::already_saved` (kaydetmeden "zaten kayıtlı", M17). İki aşamalı onay ve
  iptal: ADR 0025.

## 5. Bütçe (M18a)

**Amaç:** Limitleri görmek ve değiştirmek.

- Özet şeridi: limitli kategorilerde harcanan, toplam limit, durum (aşıldı / yakın / yolunda sayısı).
- Tablo: Kategori, Aylık limit, Harcanan, Kullanım (gösterge + "%92,0 · 238,65 kaldı"),
  "Bu hızla ay sonunda" (doğrusal tahmin ve limiti aşıp aşmayacağı). En riskli üstte.
- "Limitleri düzenle" → limit hücreleri giriş kutusuna döner; tutar `Money::from_str` kurallarıyla
  denetlenir, geçersizse kırmızı kenar ve kaydet kapalı. Kaydedince `butce.toml` yorumları korunarak
  güncellenir.
- Limiti olmayan kategoriler ve "Limit ekle".
- **Veri:** `Budget`, `BudgetStatus`; ay sonu tahmini için yeni saf fonksiyon (M18). Tahmin tamsayı
  kuruşla yapılır (`f64` yok).
- **Uygulanan (M18a):**
  - Şerit dört hücre: limitlilerde harcanan, toplam limit, kalan ya da limit aşımı (kırmızı,
    eksi işaretsiz), durum (üstte aşıldı · yakın, altta yolunda).
  - Tablo tek parça. Limitliler `BudgetStatus` sırasıyla (en yüksek kullanım üstte), altında ince
    bir çizgi ve limitsizler: bu ay harcananlar önce, sonra kurallardaki diğer kategoriler.
    `Diğer` (kategorisiz) listede yok; onun yeri Kategorisiz kutusu.
  - Tahmin hücresi "5.063,39 · aşar / sınırda / yolunda". Ay bittiyse "ay bitti", gelecek ayda
    boş.
  - Düzenleme: `E` ya da "Limitleri düzenle" ilk kutuya, "Limit ekle" o satırın kutusuna
    odaklanır; `Tab` / `Shift+Tab` kutular arasında, `Enter` kaydeder, `Esc` vazgeçer. Geçersiz
    kutunun altında kısa neden ("tutar okunamadı", "sıfırdan büyük olmalı"). Boş kutu limiti
    kaldırır. Hiçbir şey değişmediyse Kaydet kapalı.
  - Kaydedince "Limitler kaydedildi." bildirimi ve yeniden yükleme. Yazılamazsa hata bildirimi;
    kutular ve yazılanlar korunur.

## 6. Kurallar (M16)

**Amaç:** Kural setini anlamak ve hata ayıklamak.

- Tablo, **denenme sırasıyla**: #, Kural (kategori + deneme rozeti, altında eşleşme türü ve
  kalıplar), Öncelik, Bu ay kaç işlemde **kazandığı** (0 ise kırmızı: gereksiz ya da gölgede).
  M16b ekran denemesi: altı ayrı sütun en küçük pencerede Eşleşme'ye ~100 px bırakıyordu; kategori,
  eşleşme ve deneme sonucu tek hücrede birleşti (ADR 0024).
- Sağda "Bir açıklama dene": yazılan metin, normalize edilmiş hâli, kazanan kural ve nedeni;
  eşleşip sırası gelmeyen kurallar sarı ("eşleşirdi, sırası gelmedi"). ADR 0007'deki "ilk eşleşen
  kazanır" kuralını görünür kılar.
- **Veri:** `RuleSet::rules` (sıralı kurallar), `RuleSet::trace` (deneme), `RuleSet::win_counts`
  (bu ayın açıklamaları; `State.rule_counts`'ta önbellekte). `/` deneme kutusuna odaklanır, `Esc`
  temizler.

## 7. Ayarlar (M18b)

- Görünüm: tema (açık / koyu / sistem, küçük önizlemelerle).
- Döviz kurları: son güncelleme, "Şimdi güncelle" (arka planda; düğme "Güncelleniyor…" olur,
  sonuç durum satırında), örnek kurlar.
- Bildirimler: Telegram açık/kapalı. Token **arayüzde gösterilmez ve girilmez**; yalnızca ortam
  değişkenleri anlatılır.
- Dosyalar: veritabanı ve yapılandırma yolları, "Klasörü aç" / "Düzenle".
- Klavye kısayolları tablosu.
- **Uygulanan (M18b):**
  - Sıra: Görünüm, Klavye kısayolları (`?` buraya getirir, ilk ekranda görünsün diye ikinci), Döviz
    kurları, Bildirimler, Dosyalar.
  - Tema kartları: her biri o paletle çizilmiş küçük bir pencere; Sistem yarı açık yarı koyu.
    Seçili kart 2 px vurgu kenarı ve "seçili" yazısıyla.
  - Kurlar: son kur tarihi ve "Şimdi güncelle" / süre + "İptal". **Örnek kurlar gösterilmiyor:**
    durumda yalnızca son kur tarihi var; kurları ekrana getirmek yeni bir yükleme ister (Fikir Havuzu).
  - Bildirimler: Telegram ayarlı / değil (ortam değişkenleri var mı); açma-kapama düğmesi yok,
    çünkü bildirimleri arayüz değil `cuzdan servis` gönderiyor.
  - Dosyalar: beş dosya (veritabanı, kurallar, bütçe, biçimler, arayüz) ve "Klasörü aç". "Düzenle"
    yok: dosyayı hangi düzenleyicinin açacağı işletim sistemine bırakıldı (klasörden çift tıklama).
- **Komut paleti (`Ctrl+K`, her ekranda):** pencerenin üstünde, üstten 96 px aşağıda 560 px genişlikte
  bir kart; arama kutusu, uyan komutlar (en fazla 9 satır görünür, sağda kısayolu), altta
  "↑ ↓ seç · Enter çalıştır · Esc kapat". Dışarı tıklamak kapatır.

## 8. İlk açılış

Boş veritabanında Özet'in yerine geçer. Özet şeridi `—` değerleriyle silik görünür (ekranın dolunca
nasıl görüneceğini ima eder). Başlık "Defter boş. İlk ekstreyle başlayalım.", verilerin yalnızca bu
bilgisayarda olduğu bilgisi, birincil eylem "Ekstre içe aktar", ikincil "Örnek verilerle dene"
(`demo` verisi, ayrı geçici veritabanına). Sağda üç adımlık yol: içe aktar → sınıflandır → limit koy.

## Koyu tema

Aynı yerleşim, `TOKENLAR.md`'deki koyu değerler. Prototipte Özet ekranının koyu hâli var. Grafikler
ve kategori renkleri koyu zeminde daha açık tonlarıyla kullanılır.
