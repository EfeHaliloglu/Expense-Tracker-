# 0024 — Kurallar ekranı: tek eşleştirme kaynağı, "kazanma" sayısı

- Durum: Kabul edildi
- Aşama: M16b

## Bağlam

Kurallar ekranı kural kümesini anlamak ve hata ayıklamak için var. ADR 0007'deki "ilk eşleşen
kazanır" kuralını görünür kılması gerekiyor. Ekran üç şey gösteriyor:

1. kuralların denenme sırası;
2. her kuralın bu ay kaç işlemde işe yaradığı (sıfırsa kırmızı);
3. yazılan bir açıklama için kazanan kural ve "eşleşirdi, sırası gelmedi" diyen kurallar.

Üç soru var:

1. Bu üç bilgi hangi kodla hesaplanır?
2. "Kaç işlemde işe yaradı" ne demek?
3. Sayılar ne zaman hesaplanır?

## Seçenekler

### 1. Eşleştirme kodu

- **Her ihtiyaç için ayrı döngü.**
  - `explain` (M15) ilk eşleşmeyi bulan bir `find_map`.
  - Deneme için bütün kuralları dolaşan ikinci bir döngü.
  - Sayım için üçüncü bir döngü.

  Eksi: biri değişip diğeri unutulursa ekran, kategoriyi gerçekte vermeyen bir kuralı "kazanan"
  gösterebilir. Hata ayıklama ekranının yanlış söylemesi, hiç olmamasından kötü.
- **Tek tembel yineleyici (`RuleSet::matching`).** Kuralları sırayla dener ve eşleşenleri verir.
  Üç kullanım bunun üzerine kurulu:
  - `explain` `next()` der: ilk eşleşmede durur.
  - `trace` `collect()` der: bütün eşleşmeleri ister.
  - `win_counts` her açıklama için `next()` der.

  Tembellik sayesinde `explain` eski `find_map` kadar ucuz kalıyor. Seçtiğimiz bu.

### 2. "İşe yaramak" ne demek?

- **Eşleşme sayısı:** kuralın kaç açıklamaya uyduğu. Eksi: hep önündeki bir kural tarafından
  gölgelenen bir kural yüksek bir sayı gösterir, ama hiçbir işleme kategori vermez. Ekranın
  yakalamak istediği hata tam olarak bu.
- **Kazanma sayısı:** kuralın kaç açıklamada kategoriyi VERDİĞİ. Sıfır iki şeyden birini söyler:
  kural ya hiç eşleşmiyor ya da hep gölgede. Seçtiğimiz bu.
  - Kayıtlı kategoriye bakılmaz, yalnızca açıklamaya: soru "bu kural şimdi ne yapardı?".
  - Elle kategori verilmiş bir işlem de sayılır.

### 3. Sayıların hesaplanma zamanı

Ölçüm (`benches/inbox.rs`, on kural):

| Ölçüm | Süre |
|---|---|
| `kural_sayilari_4k` (tipik bir ay) | 1,3 ms |
| `kural_sayilari_100k` (100.000 işlemin hepsi aynı ayda) | 30,7 ms |

- **Her çizimde (`view`).** Tipik ayda sorun değil, en kötü durumda kare bütçesinin iki katı.
- **Yüklemede (`data::load`).** Yükleme kuralları bilmiyor. Kurallar M16a'dan beri durumda
  değişiyor (`State.rules`); yüklemeye taşımak her `Effect::Load`'a kural kümesini eklemek
  demekti.
- **Önbellekte, girdiler değişince (`State.rule_counts`).** M16a'daki önizleme önbelleğiyle aynı
  kalıp. Girdiler anlık görüntü (`Arc::ptr_eq`) ve kurallar (`Rules`). Yalnızca Kurallar ekranı
  açıkken hesaplanır. Seçtiğimiz bu.

Deneme (`trace`) tek bir açıklama için yapılıyor (mikrosaniyeler). O yüzden önbelleğe alınmadı,
her çizimde türetiliyor.

## Karar

- `explain`, `trace` ve `win_counts` tek bir tembel yineleyiciyi (`matching`) paylaşır.
  `explain`'in `trace().winner()` ile aynı sonucu verdiği test ediliyor.
- Kurallar ekranındaki sayı **kazanma** sayısıdır. Sıfır kırmızı gösterilir.
- Sayılar `State.rule_counts`'ta önbellekte tutulur; deneme her çizimde türetilir.
- Ekran salt okunurdur. Kural düzenleme Kategorisiz akışından (M16a) ya da dosyadan yapılır.

## Sonuçlar

- Kolaylaşan: "neden bu kategori?" sorusunun cevabı İşlemler panelinde (M15), Kategorisiz
  önizlemesinde (M16a) ve Kurallar ekranında aynı fonksiyondan geliyor.
- Kolaylaşan: gölgelenen kurallar iki yoldan görünüyor: bu ay sıfır kazanma ve denemede sarı satır.
- Zorlaşan: `win_counts` her açıklamayı yeniden normalize ediyor. İşlemler tablosunun arama
  anahtarları (M15) aynı metni zaten tutuyor, ama çekirdeğin "normalize edilmiş metin al"
  diyen bir API'si yok; böyle bir API yanlış kullanıma açık olurdu (normalize etmeyi unutmak).
  Ölçüm gerektirmedi.
- İleride: kuralları ekrandan düzenlemek, silmek ya da sırasını değiştirmek. Hepsi
  `kurallar.toml`'a yazmayı gerektiriyor. M16a'nın ekleme ve kesme (append/truncate) modeli
  bunlara yetmez; dosyanın tamamını yeniden yazan bir model ister. Fikir Havuzu'nda.
