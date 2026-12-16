# M18a — Bütçe ekranı ve limit düzenleme

## 1. Bu aşamada ne yaptık?
Masaüstündeki Bütçe ekranı (`4`) artık çalışıyor. Üstte bir özet şeridi var: limitli
kategorilerdeki harcama, toplam limit, kalan (ya da aşım) ve kaç kategorinin aşıldığı, yakın ya
da yolunda olduğu. Altta her kategori için bir satır:

- aylık limit ve bu ayki harcama
- kullanım göstergesi ("%98,0 · yakın · 59,97 kaldı")
- **bu hızla ay sonunda** ne kadar harcanmış olacağı ve limiti aşıp aşmayacağı

Limiti olmayan kategoriler de listede, yanlarında "Limit ekle" var. "Limitleri düzenle" (`E`)
limit hücrelerini giriş kutusuna çeviriyor. `Tab` ile kutular arasında geziliyor, `Enter`
kaydediyor, `Esc` vazgeçiyor. Geçersiz tutar kırmızı kenarla işaretleniyor ve kaydı engelliyor;
boş bırakılan kutu limiti kaldırıyor. Kaydedince `butce.toml` **yorumları, boş satırları ve satır
sonları korunarak** güncelleniyor (kabul kriteri).

## 2. Kodu okuma sırası
1. `crates/cuzdan-core/src/budget.rs`: `BudgetStatus::projection` ve `Projection`. Neden bölme
   en sonda ve `i128`, neden ay bitince `None` (`[TASARIM]`, `[OGREN]`).
2. `crates/cuzdan-core/src/budget_file.rs`, aşamanın çekirdeği:
   - `apply_changes`: neden serde değil de `toml_edit` (`[TASARIM]`), `entry().or_insert()`
     (`[OGREN]`), hiç limit yokken yorumun nerede durduğu (`[DIKKAT]`).
   - `set_limit` (iki süsleme: anahtarın ve değerin), `remove_limit` (dosya başı yorumu ilk
     bloğun önekidir), `keep_line_endings` (Windows CRLF). Üçünde de `[DIKKAT]` var.
   - Testler: `changing_a_limit_keeps_every_comment_and_blank_line` (kabul kriteri),
     `removing_the_first_limit_keeps_the_file_header_comment`,
     `windows_line_endings_stay_windows_line_endings`.
3. `crates/cuzdan-gui/src/budget.rs`:
   - `rows` (`BudgetRow<'a>` ödünç alan görünüm, `Diğer`in neden atlandığı), `summary`.
   - `LimitInput::check`, `BudgetState`, `update`.
   - `save` ve `replace_file`: yanına yazıp yeniden adlandırarak güvenli yazma (`[DIKKAT]`,
     `[KIYAS]`).
4. `crates/cuzdan-gui/src/state.rs`: `update_budget` (alanları ayrı ayrı ödünç almak, `[OGREN]`),
   `Message::StartEditing`, `FocusNext` / `FocusPrevious`. Testler `// --- Bütçe ekranı ---`
   başlığının altında.
5. `crates/cuzdan-gui/src/app.rs`: `Effect::Load` artık `state.budget`'ı taşıyor (`[OGREN]`),
   `Effect::Focus` ve dinamik `widget::Id` (`[OGREN]`), `save_budget_in_background`, `map_key`'de
   `Tab` ve `E`.
6. `crates/cuzdan-gui/src/view/budget.rs`: `screen` → `strip` → `actions` → `table_row` →
   `limit_cell` / `usage_cell` / `projection_cell`.

## 3. Tasarım kararları
- **Biçimi koruyarak yazma, güvenli dosya değiştirme, doğrusal tahmin.** Ayrıntı:
  [ADR 0026](../kararlar/0026-butce-dosyasini-bicimi-koruyarak-yazmak.md).
- **Bütçe artık `State`'te.** Açılışta `GuiConfig.budget`'tan gelir, kaydedince yenisiyle
  değişir. Her yükleme (`Effect::Load`) o anki bütçenin bir kopyasını arka plana götürür.
- **Değişiklikler dosyanın şimdiki metnine uygulanır.** Pencere açıkken dosya elle
  düzenlendiyse o düzenlemeler kaybolmaz; yalnızca ekranda değiştirilen kategoriler yazılır.
- **Tek tablo.** Limitsiz kategoriler ayrı bir bölümde değil, aynı tablonun altında. Düzenleme
  kipine geçince satırlar yer değiştirmiyor, yalnızca limit hücreleri kutuya dönüyor.
- **`Diğer`e limit önerilmez.** Çekirdek kategorisiz harcamaları `Diğer` adı altında toplar;
  onun çaresi limit değil, Kategorisiz kutusu.
- **Klavye.** `E` düzenlemeyi başlatıp ilk kutuya odaklanır, "Limit ekle" o satırın kutusuna.
  `Tab` / `Shift+Tab` bütün ekranlarda giriş kutuları arasında gezer: iced'in `text_input`'u
  `Tab`'ı yakalamaz, bu yüzden genel tuş işleyicisine gelir.
- **Geri alma yok.** M16a'nın geri alma modeli dosyaya satır EKLEMEYİ geri alıyor, değer
  değiştirmeyi değil. Bütçe için önceki metni saklayan bir adım Fikir Havuzu'nda.

### Yeni crate
- **`toml_edit`**: TOML'u bir sözdizimi ağacı olarak tutar; her anahtarın ve tablonun çevresindeki
  boşluk ve yorumlar (`Decor`) ağaçta saklanır, dokunulmayan her bayt aynen geri yazılır.
  Alternatifler:
  - `toml` (serde) ile okuyup geri yazmak: yorumlar ve düzen kaybolur. Kabul kriterini karşılamaz.
  - Satır satır metin düzenleme: ekleme kolay, ama ortadaki bir değeri değiştirmek ya da bir
    bloğu silmek için yine TOML'u ayrıştırmak gerekir.

  `toml_edit` zaten derleme ağacındaydı (`proc-macro-crate` üzerinden, aynı sürüm). Çekirdeğe
  eklendi çünkü okuma da orada; ikisi de yalnızca metin işler, IO yok.

### Ekran denemesi (sentetik veritabanı ve `butce.toml` kopyası)
- Açılışta dört limit: Yeme-İçme aşıldı, Market yakın; ikisi de "bu hızla ay sonunda … aşar".
  Limitsizler (Faturalar, Sağlık, …) altta "Limit ekle" ile.
- `E` → ilk kutu odakta. Yeme-İçme `1750`, Eğlence önce `abc` (kırmızı kenar, "tutar okunamadı",
  Kaydet kapalı) sonra boş, Sağlık `600`. `Enter`:
  - Dosyanın başındaki açıklama yorumu aynen kaldı.
  - Yeme-İçme `"1.750,00"` oldu, Eğlence bloğu silindi, Sağlık sona eklendi.
  - Ekran yeni limitlerle yeniden yüklendi (2 aşıldı, 1 yakın, 1 yolunda).
- Asgari pencere boyutunda (1024×700) tablo sığıyor. Kullanım metni iki satıra bölünüyor; şerit
  etiketi bu yüzden kısaltıldı.
- Not: denemede `SendKeys` ve gerçek fare tıklaması bir kez başka pencereye gitti ("600"
  yazılınca rakamlar ekran kısayolu oldu, İçe aktar açıldı). Sonraki adımlar yalnızca pencereye
  gönderilen tuş mesajlarıyla yapıldı. `E` kısayolu ve otomatik odak bunu mümkün kıldı.

## 4. Derleyici günlüğü

**E0004: non-exhaustive patterns: `Effect::SaveBudget(_)` not covered**
```text
    match effect {
          ^^^^^^ pattern `Effect::SaveBudget(_)` not covered
```
- **Neden:** `state.rs`'te `Effect`'e yeni bir varyant eklendi; `app.rs`'teki `perform` her
  varyantı ele alan bir `match` ve henüz `SaveBudget` kolu yoktu.
- **Çözüm:** `perform`'a `Effect::SaveBudget(changes) => Task::perform(..)` kolu.
- **Ne öğretiyor:** `_ => ..` kolu yazmamanın ödülü bu. Yeni bir yan etki eklendiğinde
  derleyici, onu yürütmesi gereken TEK yeri gösterir. C#'taki `switch`'te bu bir uyarıdır
  (CS8509) ve çoğu zaman `default:` ile susturulur; Rust'ta hatadır.

**E0061: this function takes 3 arguments but 2 arguments were supplied**
```text
    let (state, effect) = State::new(Local::now().date_naive(), rules);
                          ^^^^^^^^^^ argument #3 of type `Budget` is missing
```
- **Neden:** `State::new` artık bütçeyi de alıyor.
- **Çözüm:** `config.budget.clone()`. Dokuz test çağrısı `Budget::default()` ile güncellendi.
- **Ne öğretiyor:** Rust'ta varsayılan argüman ya da aşırı yükleme (overload) yok. Bunun yerine
  bütün çağıranlar güncellenir ya da bir kurucu (builder) yazılır. Bilerek açık parametre
  seçildi: durumun bütçesiz kurulabileceği izlenimi vermesin.

**(Yazılsaydı) E0502: cannot borrow `self.budget_edit` as mutable because `*self` is also borrowed as immutable**
```text
let rows = budget::rows(self.snapshot()?, &self.rules);   // &self: BÜTÜN struct ödünçte
budget::update(&mut self.budget_edit, message, &rows);   // aynı anda &mut bir alanı
```
- **Neden:** `self.snapshot()` bir `&self` metodu. Döndürdüğü referans bütün `self`'ten ödünç
  sayılır; derleyici metodun yalnızca `self.data`'ya baktığını imzadan bilemez.
- **Çözüm (kullanılan):** serbest fonksiyon `snapshot_of(&self.data)`. Ödünç yalnızca `data`
  alanında; `budget_edit` ayrı bir alan, değiştirilebilir.
- **Ne öğretiyor:** derleyici bir fonksiyonun İÇİNDE alanların ödünçlerini ayrı izler
  (borrow splitting), metot sınırının ötesini görmez.

### Testlerin yakaladıkları (derleyici değil, ama aynı derecede öğretici)
`budget_file` ilk yazıldığında üç test kırmızı yandı:
1. `aylik   =   "1,00"   # eski` satırı `aylik =   "2,00"   # eski` oldu. `table.insert` anahtarı
   da yeniden kurdu ve anahtarın süslemesini kaybetti. Çözüm: öğeyi `get_mut` ile yerinde
   değiştirmek.
2. Limitsiz bir dosyaya ilk blok eklenince yorumun ÖNÜNE yazıldı. Hiç tablo yokken yorum belgenin
   `trailing` kısmındadır. Çözüm: yorumu alıp ilk bloğun önüne koymak.
3. Biri testin kendi hatasıydı: dosya başlığının içinde de "Market" kelimesi geçiyor.

## 5. İleri okuma
- `toml_edit` dokümanı: `DocumentMut`, `Decor`, `ArrayOfTables`, "Preserving formatting".
- The Rust Book 6.2 "The match Control Flow Construct" ("Matches Are Exhaustive").
- The Rustonomicon, "Splitting Borrows".
- `std::fs::rename` dokümanı (platform davranışı) ve "atomic file replace" deseni.
- iced 0.14: `widget::Id`, `operation::focus` / `focus_next`, `text_input::on_submit`.
