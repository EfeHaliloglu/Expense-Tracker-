# M16a — Kategorisiz kutusu, kural önizlemesi ve geri alma

## 1. Bu aşamada ne yaptık?
Masaüstündeki Kategorisiz ekranı (`3`) artık çalışıyor:

- **Sıra.** Solda bütün aylardaki kategorisiz işlemler var (en yeni üstte; `○` bekliyor, `●` şu an,
  `✓` bu oturumda bitti).
- **Kategori seçimi.** `1`–`8` en çok kullanılan kategorileri seçer, `9` yeni bir kategori adı
  yazdırır, `S` işlemi sıranın sonuna atar. Düğmelerin numaraları oturum boyunca değişmez.
- **Kural paneli.** Kategori seçilince açılır. Açıklamadan bir kalıp önerilir ("taksi"); eşleşme türü
  (içeriyor / ile başlıyor / düzenli ifade) ve kalıp değiştirilebilir. Panel canlı olarak şunları
  gösterir:
  - "Kaydedince N kategorisiz işlem daha kategori alacak" ve ilk beşi
  - başka kategorideki eşleşenler için sarı uyarı
  - dosyaya eklenecek TOML bloğu
- **Kaydetme.** `Enter` kaydeder ve sonrakine geçer.
- **Geri alma.** `Ctrl+Z` (ya da bildirimdeki "Geri al") son adımı geri alır: hem veritabanındaki
  kategorileri hem `kurallar.toml`'u bayt bayt eski hâline döndürür.

## 2. Kodu okuma sırası
1. `crates/cuzdan-core/src/repository.rs`: `TransactionRepository::clear_category` ve üstündeki
   `[TASARIM]`. Geri almanın "kategorisiz yap" ihtiyacı neden ayrı bir metot?
2. `crates/cuzdan-core/src/rules.rs`:
   - `RuleSet::plan` ve `Planned<'r, 't>`: iki ayrı ömür; derleyici günlüğündeki E0515'in hikâyesi.
   - `with_rule`: dosyaya eklemenin bellekteki karşılığı.
   - `categories`.
   - `RuleDraft::build` ve `NewRule`: taslak, dosyaya yazılacak TOML'a çevrilir ve AYNI
     ayrıştırıcıdan geri okunur. Doğrulama tek yerde.
3. `crates/cuzdan-gui/src/edit.rs`: aşamanın çekirdeği, iced'siz.
   - Tipler: `Classification`, `Command`, `Step`.
   - `apply` (doğrula → veritabanı → dosya), `prepare_append`, `write_all`, `rollback`.
   - `undo` ve `check_still_appended`.
   - Testlerdeki ilk iki test kabul kriterlerinin kendisi.
4. `crates/cuzdan-gui/src/inbox.rs`: kutunun saf mantığı.
   - `InboxData::build` (BTreeMap `entry` API'si), `queue` / `current`, `options` / `pin_options`.
   - `preview` ve `RulePreview`: ödünç değil sahip olunan veri; `[TASARIM]` yorumunu oku.
   - `can_save`, `classification` (gösterilen önizlemeden kayıt isteği), `update`,
     `record_saved`, `record_undone`.
5. `crates/cuzdan-gui/src/state.rs`:
   - `Rules` newtype'ı (`Arc::ptr_eq` ile eşitlik).
   - `CachedPreview` / `PreviewInputs` (önbellek, memoization).
   - `update` → `handle` + `refresh_preview`; `update_inbox` (E0502'den kaçınan `snapshot_of`).
   - `saved`, `undo`, `Undone` kolları ve `history` (`VecDeque`).
   - Testler `// --- Kategorisiz kutusu ve geri alma ---` başlığının altında.
6. `crates/cuzdan-gui/src/app.rs`:
   - `perform`: `Effect::Classify` / `Effect::Undo` → `save_in_background` / `undo_in_background`.
   - Generic `with_repo` (E0283'ün çözümü burada).
   - `map_key`: `Ctrl+Z`, rakamlar, `S`.
7. `crates/cuzdan-gui/src/view/inbox.rs` (alt modül): `screen` → `queue_list` → `classify` →
   `category_buttons` → `rule_panel`. Önizleme burada hesaplanmıyor, yalnızca çiziliyor.
   `view.rs`'de `notice_bar`.
8. `crates/cuzdan-gui/benches/inbox.rs`: önbelleğe neden geçildiğinin ölçümü.

## 3. Tasarım kararları
- **Geri alma komut nesneleriyle; yazma sırası doğrula → veritabanı → dosya.** Ayrıntı ve
  alternatifler: [ADR 0023](../kararlar/0023-geri-alma-modeli.md).
- **Önizleme = kayıt, yapı gereği.** Önizleme, kaydın kullanacağı kural kümesiyle (`with_rule`) ve
  aynı fonksiyonla (`plan`) hesaplanır. Kayıt, ekranda gösterilen önizleme değerini yollar.
- **Önce ölç.** İlk sürüm önizlemeyi `view`'da, her çizimde hesaplıyordu (M15'teki "türet,
  saklama" kuralı). Ölçüm, 100.000 işlemde kare başına ~40 ms gösterdi. Önizleme önbelleğe alındı;
  artık yalnızca girdileri değişince hesaplanıyor. M15'te tablo türetilmiş kaldı, çünkü orada
  maliyet 3 ms'ydi. Kural aynı: ölç, sonra karar ver.
- **Kategori numaraları sabit.** Ekran denemesinde bir kayıttan sonra Ulaşım `6`'dan `4`'e kaydı:
  sıra kullanıma göreydi ve her yüklemede yeniden hesaplanıyordu. Sıra artık oturum başında
  sabitleniyor (`pin_options`); yeni kategoriler sona ekleniyor.
- **Rakamlar ekrana göre.** Kategorisiz ekranında `1`–`9` kategori seçer; ekranlar arası geçiş her
  yerde `Ctrl+1`…`Ctrl+7` ile de yapılabilir. Diğer ekranlarda rakamlar eskisi gibi ekran değiştirir.
- **Kurallar artık durumda.** `GuiConfig.rules` yalnızca başlangıç değeri. Kural eklenip geri
  alındıkça `State.rules` değişiyor. `Rules(Arc<RuleSet>)` newtype'ı eşitliği kimlikle (`ptr_eq`)
  tanımlıyor: kurallar ancak yeniden okununca değişir, içeriği karşılaştırmaya gerek yok.
- **`settled` bir `HashSet`.** Bir kural on binlerce işlem yakaladığında `Vec::contains` sırayı ve
  önizlemeyi ikinci dereceden (O(n²)) yavaşlatırdı.
- **Düzenli ifade kırpılmaz.** `"^(elektrik|su) "`'daki sondaki boşluk anlamlı. Testte yakalandı;
  içeriyor/ile başlıyor kalıpları ise kırpılıyor.

## 4. Derleyici günlüğü

**E0502: cannot borrow `repo` as immutable because it is also borrowed as mutable**
```text
apply(&mut repo, &path, &classify_with_rule(&repo, &rules, 5))
----- ---------          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ immutable borrow occurs here
|     mutable borrow occurs here
```
- **Neden:** argümanlar soldan sağa değerlendirilir. `&mut repo` önce alınır ve çağrı bitene kadar
  yaşar. Üçüncü argüman `repo`'yu okumak isteyince aynı anda hem `&mut` hem `&` olur.
- **Çözüm:** isteği ayrı bir `let classification = …;` ile önce kurmak. `&repo` ödüncü o satırda
  biter.
- **Ne öğretiyor:** C#'ta `Apply(repo, path, Classify(repo))` sorunsuzdur. Rust'ta argümanların
  ödünçleri **aynı anda** yaşar. İç içe çağrıyı ayrı satırlara açmak en sık çözüm.

**E0515: cannot return value referencing local variable `candidate`**
```text
let candidate = rules.with_rule(new_rule.into_rule());
let upcoming = candidate.plan(&data.pending) ...
               --------- `candidate` is borrowed here
RulePreview::Ready { upcoming, .. }
^^^^^^^^^^^^^^^^^ returns a value referencing data owned by the current function
```
- **Neden:** `plan<'a>(&'a self, transactions: &'a [Transaction]) -> Vec<Planned<'a>>` TEK bir ömür
  kullanıyordu. Derleyici "dönen işlem referansları kural kümesi kadar yaşar" diye anladı. Küme
  (`candidate`) ise fonksiyonun içinde kuruluyor ve fonksiyon bitince düşüyor. İşlemler aslında
  `data`'dan geliyordu ve daha uzun yaşıyordu, ama imza bunu söylemiyordu.
- **Çözüm:** iki ömür: `plan<'r, 't>(&'r self, transactions: &'t [Transaction]) ->
  Vec<Planned<'r, 't>>`. İşlem referansı artık yalnızca `'t`'ye bağlı. Kategori referansı ise hâlâ
  `'r`'ye bağlı, bu yüzden önizlemede kopyalanıyor.
- **Ne öğretiyor:** tek ömür "hepsi en kısası kadar yaşar" demektir. Ömür parametreleri bir veri
  akışı belgesidir: her referansın NEREDEN geldiğini ayrı ayrı söylemek, çağıranın elini açar.
  (Önizleme sonradan önbelleğe alınınca işlem referansı da kalktı; ama `plan`'ın iki ömrü kaldı.)

**E0283: type annotations needed — cannot infer type of the type parameter `E`**
```text
with_repo(repo, move |repo| {
    let applied = edit::apply(repo, &rules_path, &classification)?;
    Ok(Saved { .. })
    ^^ cannot infer type of the type parameter `E` declared on the enum `Result`
```
- **Neden:** `with_repo<R, T, E, F>` yalnızca `E: Display` istiyor. Closure'daki `?` hatayı
  `From::from` ile herhangi bir tipe çevirebilir. Derleyicinin elinde `E`'yi tek bir tipe bağlayacak
  bilgi yok: `EditError` de olabilir, `Box<dyn Error>` de.
- **Çözüm:** closure'un dönüş tipini yazmak: `move |repo| -> Result<Saved, EditError> { … }`.
- **Ne öğretiyor:** `?` dönüştüren bir operatördür, tip çıkarımına bilgi vermez, tersine seçenek
  açar. Generic bir yardımcıya closure verirken dönüş tipi bazen elle yazılmalı. C#'ta lambda'nın
  dönüş tipi gövdeden çıkarılır; Rust da çıkarır, ama `?` gibi bir dönüşüm araya girince çıkaramaz.

**E0716: temporary value dropped while borrowed**
```text
let names: Vec<&str> = options(&data, &set, &InboxState::default())
                                             ^^^^^^^^^^^^^^^^^^^^^ creates a temporary value
    .iter().map(|c| c.name()).collect();       which is freed while still in use
assert_eq!(names, [...]);
```
- **Neden:** `InboxState::default()` bir geçici değer; ifadenin sonunda (`;`) düşer. `options` ise
  `state`'ten de ödünç alan `&Category`'ler döndürüyor (`pinned` listesinden). `names` bu
  referansları satırdan sonra da tutuyor.
- **Çözüm:** geçici değeri `let empty = InboxState::default();` ile bir değişkene bağlamak.
- **Ne öğretiyor:** geçici değerin ömrü ifadeyle sınırlıdır. `pin_options`'taki aynı kalıp hata
  vermiyor, çünkü orada `.cloned()` kopyayı aynı ifadenin içinde alıyor ve referans dışarı çıkmıyor.

**Kaçınılan E0502: `self.snapshot()` ile `&mut self.inbox` aynı anda**
- `update_inbox`, `snapshot_of(&self.data)` adlı serbest bir fonksiyon kullanıyor. `self.snapshot()`
  metodu `self`'in tamamını ödünç alırdı ve `inbox::update(&mut self.inbox, ..)` E0502 verirdi.
  M15'teki E0506 ile aynı ders: metot sınırı ayrık alan ödünçlerini göremez. Bu kez hatayı
  almadan, önceden kaçındık; `[OGREN]` yorumu orada.

## 5. İleri okuma
- *Design Patterns* (GoF), "Command" kalıbı; Rust'ta enum ile: *Rust Design Patterns*, "Command".
- The Rust Book 10.3 "Validating References with Lifetimes" (birden çok ömür parametresi).
- Rust Reference, "Temporary lifetimes" ve "Operator expressions → `?`".
- `std` dokümanı: `VecDeque`, `HashSet`, `Arc::ptr_eq`, `std::fs::File::set_len`.
- `std::collections::btree_map::Entry` (`or_insert`).
- iced 0.14: `widget::checkbox`, `button::on_press_maybe`, `text_input::on_submit`.
