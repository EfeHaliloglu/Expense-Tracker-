# 0026 — Bütçe dosyasını biçimi koruyarak yazmak; ay sonu tahmini

- Durum: Kabul edildi
- Aşama: M18a

## Bağlam

Bütçe ekranı limitleri düzenleyip `butce.toml`'a yazıyor. Bu dosya kullanıcının: elle de
düzenleniyor ve başında nasıl yazılacağını anlatan uzun bir yorum var. Kabul kriteri, ekrandan
yapılan düzenlemenin yorumları korumasını istiyor. Ekran ayrıca "bu hızla ay sonunda" diye bir
tahmin gösteriyor.

Dört soru var:

1. Dosya hangi yolla değiştirilir?
2. Dosya diske nasıl yazılır?
3. Hangi değişiklikler yazılır: ekrandaki bütçenin tamamı mı, yalnızca değişenler mi?
4. Ay sonu tahmini nasıl hesaplanır?

## Seçenekler

### 1. Değiştirme yolu

- **serde ile oku, `Budget`'ı geri yaz (`toml::to_string`).** Kısa, ama yorumlar, boş satırlar ve
  blok sırası kaybolur. Kabul kriterini karşılamaz.
- **Satır satır metin düzenleme.** Sona ekleme kolay (M16a `kurallar.toml`'a böyle ekliyor).
  Ortadaki bir değeri değiştirmek ya da bir bloğu silmek için ise blok sınırlarını, çok satırlı
  dizgileri, satır içi tabloları tanımak gerekir: bir TOML ayrıştırıcısını yeniden yazmak.
- **`toml_edit` (seçilen).** Metni bir sözdizimi ağacı olarak tutar; her öğenin çevresindeki boşluk
  ve yorumlar (`Decor`) ağaçta. Dokunulmayan her bayt aynen geri yazılır. Ekosistemde `cargo`'nun
  kendisi `Cargo.toml`'u bununla düzenler (`cargo add`).

`toml_edit` kendi başına yetmedi. Testler üç tuzak gösterdi; çözümleri `budget_file`'da:

- Değeri değiştirirken anahtarın ve değerin süslemesini (satır sonu yorumu) korumak gerekir.
- Dosya başındaki yorum ilk `[[limit]]` tablosunun önekidir. İlk limit silinince yorum sonraki
  bloğa taşınır.
- Hiç limit yokken yorum belgenin sonundadır; ilk blok eklenince onun önüne alınır.

Bunlara Windows'a özgü bir dördüncüsü eklendi: dosya `\r\n` kullanıyorsa çıktının tamamı `\r\n`
olur. `toml_edit` kendi eklediği satırları `\n` ile yazıyor.

### 2. Diske yazma

- **`fs::write(path, ..)`.** Dosyayı önce sıfır bayta keser. Arada çökme ya da dolu disk, dosyayı
  yarım bırakır.
- **Yanına yaz, `rename` ile yerine koy (seçilen).** Aynı klasörde yeniden adlandırma tek adımdır:
  dosya ya eski ya yeni hâliyle görülür. Rust'ın `fs::rename`'i Windows'ta da var olan dosyanın
  üzerine yazar. Yeniden adlandırılamazsa (dosya başka bir programda kilitli) geçici dosya silinir
  ve hata gösterilir; asıl dosya değişmez.

### 3. Hangi değişiklikler

- **Ekrandaki bütçenin tamamını yazmak.** Pencere açıkken dosya elle düzenlendiyse o
  düzenlemeleri ezer.
- **Yalnızca değişen kategorileri, dosyanın ŞİMDİKİ metnine uygulamak (seçilen).** Kayıt anında
  dosya yeniden okunur; ekranda değişmeyen bir kategoriye dokunulmaz. Aynı kategori iki yerde de
  değiştiyse ekrandaki kazanır. Bu, kaydetme anında kullanıcının açık iradesidir.

Sonuç metni yazmadan önce `Budget::from_toml_str` ile doğrulanır. Okuyanın reddedeceği bir dosya
(sıfır limit, aynı kategori iki kez) hiç yazılmaz.

### 4. Ay sonu tahmini

- **Doğrusal (seçilen):** `harcanan × ayın gün sayısı ÷ geçen gün`. Açıklaması tek cümle. Ekran
  tahmini her zaman "bu hızla" diye niteler.
- **Geçmiş ayların aynı gününe göre ya da düzenli ödemeleri ayırarak.** Ayın başında bir kez
  ödenen kira gibi giderler doğrusal tahmini şişirir; bu modeller daha az yanılırdı ama hem
  açıklaması hem sınaması zor. Fikir Havuzu'nda.

Hesap tam sayı kuruşla ve bölme en sonda yapılır. Önce günlük ortalama alınsaydı kuruşun altı
kaybolur ve 31 ile çarpılınca büyürdü. Yarım kuruş sıfırdan uzağa yuvarlanır (`Percent` ile aynı
kural). Ay bittiyse tahmin yoktur, harcanan zaten ayın sonucudur.

## Karar

1. `cuzdan-core::budget_file::apply_changes(metin, değişiklikler) -> metin`, `toml_edit` ile.
   Okuma gibi o da yalnızca metin işler; dosya IO'su arayüzde (`cuzdan-gui::budget::save`).
2. Yazma: `<dosya>.yeni`'ye yaz, `rename` ile değiştir.
3. Yalnızca değişen kategoriler, kayıt anındaki metne uygulanır; sonuç doğrulanmadan yazılmaz.
4. `BudgetStatus::projection(geçen_gün, ay_uzunluğu) -> Option<Projection>`: doğrusal, tam sayı.

## Sonuçlar

- Kabul kriteri testli: `changing_a_limit_keeps_every_comment_and_blank_line` projedeki gerçek
  `config/butce.toml` üzerinde çalışıyor ve yalnızca tek satırın değiştiğini doğruluyor.
- Çekirdek bir bağımlılık daha kazandı (`toml_edit`). Derleme ağacında zaten vardı; ADR 0012'deki
  "TOML'u çekirdekten çıkarmak" fikri artık iki crate'i taşımak demek.
- Geri alma yok. M16a'nın modeli (ADR 0023) dosyaya eklenen satırı kesiyor; değer değiştirmeyi
  geri almak için önceki metni saklamak gerekir. Fikir Havuzu'nda.
- `kurallar.toml` için de aynı altyapı kullanılabilir. M16b'de Fikir Havuzu'na giden "ekrandan
  kural düzenleme, silme, sıralama" artık bir TOML ayrıştırıcısı yazmayı gerektirmiyor.
