# 0022 — İşlemler tablosu: liste türetilir, seçim kimlikle tutulur, satırlar pencereyle çizilir

- Durum: Kabul edildi
- Aşama: M15

## Bağlam

İşlemler ekranı bir ayın işlemlerini aranabilir, süzülebilir ve sıralanabilir bir tabloda gösterir.
Kabul kriteri: 100.000 işlemde süzme ve sıralama akıcı olmalı. "Akıcı" sözünü bir sayıya bağladık:
bir tuş basışından sonra ekranın 60 fps'lik **bir kare (16,7 ms)** içinde güncellenmesi. Bu karar
dört soruyu cevaplıyor:

1. Süzülmüş ve sıralanmış liste durumda (`State`) mı saklansın, yoksa her seferinde mi türetilsin?
2. Seçili satır nasıl hatırlansın: satır numarasıyla mı, işlemin kimliğiyle mi?
3. Arama metni her satırda her tuşta mı normalize edilsin, yoksa önceden mi?
4. 100.000 satır için 100.000 widget mi kurulsun, yoksa yalnızca görünenler mi?

## Seçenekler

### 1. Liste: saklanan ya da türetilen

- **Saklanan liste (`filtered: Vec<u32>`, her sorgu değişiminde güncellenir).** Artısı: her çizimde
  yeniden hesap yok. Eksisi: liste ile sorgunun uyumu elle korunur. Sorguyu değiştiren her mesaj
  (arama, süzgeç, sıralama, ay değişimi, yükleme) listeyi yenilemeyi unutmamalı. Unutulan tek bir
  yol, ekranda yazan süzgeçle tablonun uyuşmaması demektir.
- **Türetilen liste (`table::apply(&data, &query)`, her ihtiyaçta).** Artısı: tek doğruluk kaynağı
  sorgudur, uyumsuzluk mümkün değil. Eksisi: `view` her çizimde (fare hareketi dahil) yeniden süzer
  ve sıralar. Maliyeti aşağıda ölçüldü.

### 2. Seçim: satır numarası ya da kimlik

- **Satır numarası (`selected: usize`).** Süzgeç ya da sıralama değişince aynı numara başka bir
  işlemi gösterir. Kullanıcı "MİGROS"u seçip arama yazdığında seçim sessizce başka satıra atlar.
- **Kimlik (`selected: Option<u32>`, işlemin `id`'si).** Aynı işlemi gösterir. "Seçim süzgeç
  değişince korunur" kuralı tek satırdır (`keep_selection`: işlem hâlâ listede mi?). Bedeli: konumu
  bulmak için listede doğrusal arama (`position`, 100.000'de mikrosaniyeler).

### 3. Arama anahtarları

- **Her aramada normalize etmek.** Basit ama ölçüldü: 100.000 satırda **16,4 ms**, bütün kareyi
  yiyor.
- **Yüklemede bir kez (`TableData::new`).** 100.000'de 13,8 ms, ama arka plan iş parçacığında ve
  ay başına bir kez. Arama **3,3 ms**'ye iniyor. Bedeli: açıklama başına bir `String` daha bellekte
  tutuluyor (100.000 × ~20 bayt ≈ 2 MB).

### 4. Satırları çizmek

- **Hepsini kurmak.** iced her çizimde widget ağacını baştan kurar. 100.000 satır × (düğme + 4
  yazı) ≈ 500.000 widget demek, her karede.
- **Satır penceresi (sanallaştırma).** Yalnızca görünen satırlar ve üstüne/altına 10'ar fazladan
  satır kurulur. Üstte ve altta kalanların yerini aynı yükseklikte boşluk tutar, böylece kaydırma
  çubuğu doğru boyda kalır. Koşulu: satır yüksekliği sabit olmalı (`ROW_HEIGHT = 32`). Ayrıca
  kaydırma konumu duruma (`Viewport`) yazılmalı, çünkü hangi satırların görüneceğini `view` ondan
  hesaplıyor.

## Ölçümler

`cargo bench -p cuzdan-gui --bench table` ve `cargo bench -p cuzdan-store --bench store`; Windows 11,
release derlemesi. Veri sentetik; en kötü durum olarak 100.000 işlemin **hepsi aynı ayda**.

| Ölçüm | Süre |
|---|---|
| Varsayılan sorgu (süzgeçsiz, tarihe göre) | 1,7 ms |
| Tutara göre sıralama | 1,3 ms |
| Kategori süzgeci | 0,8 ms |
| Arama, her satırda normalize (ilk sürüm) | 16,4 ms |
| Arama, önceden normalize edilmiş anahtarlarla | 3,3 ms |
| Arama anahtarlarını kurmak (yüklemede, arka planda) | 13,8 ms |
| `data::load`, bellek deposu, 24 aya yayılmış 100.000 işlem | 15,9 ms |
| `data::load`, bellek deposu, 100.000 işlemin hepsi bir ayda | 23,4 ms |
| SQLite `find_all`, 100.000 işlem (bellek içi veritabanı) | 48,9 ms |

Elle deneme: 100.000 işlemli sentetik veritabanında (release) `j` ile 60 satır ilerlemek ekranı
geride bırakmadı. Uygulama 32 saniyede toplam 1,4 sn işlemci zamanı kullandı (yükleme dahil).

## Karar

1. **Liste türetilir.** Durumda yalnızca kullanıcının seçtikleri durur: `TableQuery`, "en az"
   kutusunun metni, seçili kimlik, panelin açık olup olmadığı, görünen alan. En kötü durumda
   (arama) çizim başına 3,3 ms, kare bütçesinin beşte biri.
2. **Seçim kimlikle tutulur.** Sorgu ya da ay değişince `keep_selection` çalışır. Seçim listede
   yoksa kalkar ve ayrıntı paneli de kapanır.
3. **Arama anahtarları yüklemede bir kez hesaplanır.** Yeri `TableData`'dır. İşlemler ve anahtarları
   aynı yapıda, özel alanlarda durur ve tek kurucudan geçer, böylece birbirinden kopamaz.
4. **Satır penceresi kullanılır** (`table::visible_rows`). Seçim görünür alanın dışına çıkınca
   tablo kaydırılır (`scroll_to_reveal` → `Effect::ScrollTableTo`).
5. **`data::load` şimdilik `find_all` okumaya devam eder.** 100.000 işlemde toplam ~65 ms sürüyor
   ve arka planda; arayüz donmuyor. Sayım sorgularını depo port'una eklemek gerekmedi. Fikir
   Havuzu'ndaki madde bu sayılarla güncellendi.

## Sonuçlar

- `State` hâlâ saf ve karşılaştırılabilir, ama artık bir `f32` taşıyor (`Viewport`). Bu yüzden
  `Effect` `Eq` türetemiyor, yalnızca `PartialEq`.
- `view` her çizimde süzüp sıralıyor. Tablonun yanına sıralamaya pahalı bir şey eklenirse
  (ör. kategoriye göre çok anahtarlı sıralama) yeniden ölçülmeli. Gerekirse önbellek `App`'e
  konur (M14'teki `canvas::Cache` gibi), `State`'e değil.
- Sabit satır yüksekliği bir kısıt. Çok satırlı açıklama göstermek isteyen bir tasarım, satır
  penceresi hesabını da değiştirmek zorunda.
- Kaydırma konumu iced'den mesajla geliyor (`on_scroll`). İlk çizimde yükseklik bilinmediği için
  `visible_rows` bir ekranlık varsayım yapıyor.
