# 0023 — Geri alma modeli: komut nesneleri, önce doğrula, dosya en sonda

- Durum: Kabul edildi
- Aşama: M16a

## Bağlam

Kategorisiz kutusunda bir "kaydet" iki ayrı yere yazar:

1. **Veritabanı:** seçilen işleme kategori, ayrıca yeni kuralın yakaladığı diğer kategorisiz
   işlemlere de kategori.
2. **`kurallar.toml`:** dosyanın sonuna yeni `[[kural]]` bloğu.

Kabul kriterleri:

- Önizlemede gösterilen sayı, kayıttan sonra gerçekten değişen sayıyla aynı olmalı.
- `Ctrl+Z` hem depoyu hem `kurallar.toml`'u eski hâline döndürmeli.

Bu karar dört soruyu cevaplıyor:

1. Geri alma nasıl modellenir?
2. İki yere yazılırken biri başarısız olursa ne olur?
3. Önizleme ile kaydın aynı sonucu vermesi nasıl garanti edilir?
4. Önizleme ne zaman hesaplanır?

## Seçenekler

### 1. Geri alma

- **Anlık görüntü (snapshot):** her adımdan önce bütün depoyu ve dosyayı kopyalamak, geri almada
  kopyayı yerine koymak.
  - Artı: basit.
  - Eksi: 100.000 işlemde her kayıt bir tam kopya demek, 20 adımlık geçmiş 20 kopya. Geri alma, o
    arada başka bir yoldan yapılmış değişiklikleri de (CLI'dan içe aktarma) sessizce siler.
- **Komut nesneleri (command pattern):** her adım, yaptığı değişiklikleri ve eski değerleri
  `Command` değerleri olarak kaydeder (`Assign { id, previous }`, `AppendRule { previous_len,
  appended, created }`). Geri alma onları ters sırayla tersine çevirir.
  - Artı: yalnızca değişen şey saklanır.
  - Eksi: her komutun tersinin doğru yazılması gerekir. Bunu testlerle bağlıyoruz: geri almadan
    sonra dosya bayt bayt aynı.
- **Ters işlem yerine yeniden oynatma (event sourcing):** fazla. Bu uygulamanın tek bir geri alma
  ihtiyacı için bütün deponun bir olay günlüğüne dönmesi gerekirdi.

### 2. Kısmi başarısızlık

İki yere yazıyoruz ama ikisini birlikte kapsayan bir işlem (transaction) yok: SQLite işlemi dosyayı
kapsamaz.

- **Sıra: önce dosya, sonra veritabanı.** Dosya yazıldıktan sonra veritabanı hata verirse dosya geri
  alınmalı. Dosya, bir insanın da düzenlediği bir yer; ona dokunan adımı en az riskli yere koymak
  daha iyi.
- **Sıra: doğrula, veritabanı, dosya en sonda.**
  - Yazmaya başlamadan önce yeni dosyanın **ayrıştırılabildiği** denetlenir (`prepare_append`:
    eski metin + eklenecek blok `from_toml_str`'den geçer). Kırık bir `kurallar.toml` hiçbir şey
    yazılmadan reddedilir.
  - Sonra veritabanı yazılır. Hata olursa o ana kadar yapılan atamalar tersine çevrilir (`rollback`).
  - En sonda dosyaya eklenir.
  - Seçtiğimiz bu. Dosyaya ekleme son adım olduğu için başarısız olursa geri alınacak dosya
    değişikliği yoktur; yalnızca veritabanı atamaları tersine çevrilir.

Geri almada dosya için bir koruma daha var. Kesmeden (`set_len`) önce dosyanın hâlâ bizim
eklediğimiz blokla bittiği denetlenir (`check_still_appended`). Kullanıcı o arada dosyayı elle
düzenlediyse geri alma **hiçbir şeye dokunmadan** reddedilir (`EditError::RulesFileChanged`). Dosyayı
kayıt yarattıysa geri alma onu siler.

### 3. Önizleme = kayıt

- **İki ayrı hesap.** Önizleme "kural şunları yakalar" diye kendi eşleştirmesini yapar, kayıt da
  kendisininkini. İkisi ayrı ayrı doğru olabilir ama birbirinden ayrılabilir: örneğin önizleme
  yalnızca yeni kuralı dener, kayıt ise bütün kümeyi.
- **Tek fonksiyon, tek değer.** Önizleme, dosyaya ekleme yapıldıktan sonra yüklenecek kural
  kümesinin aynısıyla (`RuleSet::with_rule`) ve kategorilendirmenin kullandığı fonksiyonla
  (`RuleSet::plan`, kuru çalıştırma) hesaplanır. Kayıt, **ekranda gösterilen önizleme değerinin
  kendisini** gönderir (`inbox::classification(.., shown)`). Seçtiğimiz bu. "Aynı sayı" bir test
  sonucu değil, yapının sonucu. Test (`preview_count_equals_what_saving_changes`) yine de var.

### 4. Önizleme ne zaman hesaplanır?

- **Her çizimde (`view` içinde).** Elm mimarisinin varsayılanı: durum saklanmaz, türetilir
  (M15'teki tablo böyle, ADR 0022). Ölçüm (`benches/inbox.rs`, 100.000 işlemin 33.333'ü
  kategorisiz): önizleme **20 ms**. Görünüm onu iki kez çağırıyordu (panel ve "Kaydet" düğmesi),
  yani kare başına ~40 ms. Bu, bütçenin (16,7 ms) iki katından fazla ve her fare hareketinde ödeniyor.
- **Girdiler değişince bir kez (önbellek, memoization).** `State.preview`, önizlemeyi hesaplandığı
  girdilerle birlikte saklar: anlık görüntü (`Arc::ptr_eq`), kurallar (`Rules`, `ptr_eq`), şu anki
  işlem, seçim ve `settled` boyutu. `update`'in sonunda girdiler karşılaştırılır; yalnızca
  değiştiyse yeniden hesaplanır. Seçtiğimiz bu.
  - Kalıba bir harf yazmak 24 ms sürer: bir kare gecikme, ve yalnızca o tuşta.
  - Fare hareketi ve diğer çizimler önizlemeyi hiç hesaplamaz.
  - Önizleme artık işlemleri ödünç almıyor, kimlik + kategori (`Assignment`) ve ilk beşinin metnini
    sahipleniyor: saklanan bir değer ödünç aldığı anlık görüntüden ayrı yaşayamaz.

## Karar

- Geri alma **komut nesneleriyle** modellenir. `Step` komutların listesidir; geri alma onları
  ters sırayla tersine çevirir. Geçmiş `VecDeque` içinde en fazla 20 adımdır (`HISTORY_LIMIT`).
  Başarısız bir geri alma adımı geçmişe dönmez: hata çoğunlukla kalıcıdır (dosya elle değişmiş).
- Yazma sırası: **doğrula → veritabanı → dosya en sonda**. Hata olursa yapılanlar tersine çevrilir.
- Önizleme ve kayıt **aynı fonksiyonla** hesaplanır ve kayıt **gösterilen önizleme değerini** yollar.
- Önizleme **önbellekte** tutulur ve yalnızca girdileri değişince yeniden hesaplanır.

Ölçümler (`cargo bench -p cuzdan-gui --bench inbox`, debug değil `bench` profili):

| Ölçüm | Süre | Ne zaman ödenir |
|---|---|---|
| `kutu_onizleme_100k` | 20–24 ms | kalıp/seçim değişince, bir kez |
| `kutu_sira_100k` | 0,2 ms | her çizimde |
| `kutu_verisi_kur_100k` | 66 ms | yüklemede, arka planda |

## Sonuçlar

- Kolaylaşan: geri alma küçük ve test edilebilir (yedi `edit` testi). Kırık bir kural dosyası ya da
  elle değiştirilmiş bir dosya hiçbir şeyi bozmadan reddedilir.
- Kolaylaşan: kullanıcının gördüğü, kaydedilenin kendisi.
- Zorlaşan: her yeni yazma türü kendi tersini (`Command` kolu) yazmayı gerektirir. `match`'in
  eksiksizlik denetimi `rollback`'te unutmayı engeller.
- Zorlaşan: önbelleğin girdileri doğru seçilmeli. Bir girdi unutulursa ekranda eski önizleme
  kalır. Girdiler tek bir yapıda (`PreviewInputs`) toplanmış, karşılaştırma tek yerde.
- Bedel: `data::load` kutu verisini de kuruyor. 100.000 işlemde yükleme 48 ms (24 ay) ile 110 ms
  (hepsi tek ayda) arasında. M15'te 16 ms'ydi. Arka planda çalıştığı için arayüzü dondurmuyor;
  ama kutu verisi ay değişiminde de yeniden kuruluyor. Fikir Havuzu'nda.
- Sınır: veritabanı ile dosya arasında gerçek bir atomiklik yok. Veritabanı yazıldıktan sonra
  dosyaya ekleme başarısız olursa atamalar geri alınır, ama süreç tam o anda ölürse dosyasız
  atamalar kalır. Bu bir kullanıcının kendi defterinde kabul edilebilir (atamalar elle düzeltilebilir).
