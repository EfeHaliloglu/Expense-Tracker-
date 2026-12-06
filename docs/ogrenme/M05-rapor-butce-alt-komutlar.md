# M05 — Raporlar, bütçe ve alt komutlar

## 1. Bu aşamada ne yaptık?
Üç yeni komut var: `cuzdan rapor --ay 2026-11` (kategori toplamları, önceki aya göre değişim, günlük ortalama, en büyük 5 harcama), `cuzdan butce` (`config/butce.toml` limitlerine göre durum; %80'de sarı, %100'de kırmızı) ve `cuzdan islemler --kategori market --ay 2026-11` (süzülmüş liste). `--ay` verilmezse veritabanındaki en son ay kullanılır. Hesaplama (`report`, `budget`) ile terminal çıktısı (`render`) ayrı modüllerde: rapor bir DEĞER olarak hesaplanıyor, TUI ve API (M08, M09) aynı değeri kendi biçiminde gösterecek.

## 2. Kodu okuma sırası
1. `src/percent.rs`: `Percent`. Dosyanın başındaki `[DIKKAT]` yorumu tamsayı bölme tuzağını anlatıyor; önce testlere bak.
2. `src/month.rs`: `last_day`, `days_in_month` (Şubat ve artık yıl testleri). `src/money.rs`: `divide_rounded`, `impl Deserialize for Money`.
3. `src/report.rs`: `MonthlyReport::build` (saf fonksiyon), `expenses_in` (`impl Iterator` dönüşü), `expense_totals` (`BTreeMap`), `with_category`, `build_report`, `latest_month`.
4. `src/budget.rs`: `BudgetLevel` (derive `Ord`), `BudgetStatus` (ELLE `Ord`), `level_for` (bölmesiz eşikler), `Budget::from_toml_str` / `evaluate`.
5. `src/render.rs`: `comfy-table` kullanımı. Fonksiyonlar `String` döndürür, ekrana yazmaz.
6. `src/main.rs`: `Command` enum'unun yeni varyantları, `run_report`, `run_budget`, `run_transactions`, `resolve_month`.
7. `tests/cli_reports.rs`: uçtan uca testler.

**Kavram haritası** (asıl açıklamalar kodda `[OGREN]` yorumlarında):
- clap derive alt komutları = enum: `main.rs`, `Command`.
- `BTreeMap` ile `HashMap`: `report.rs`, `expense_totals`; M03'teki `summary.rs` ile karşılaştır.
- `Ord`/`PartialOrd`: `BudgetLevel` (derive, varyant sırası) ve `BudgetStatus` (elle, Eq ile tutarlılık).
- `impl Iterator<Item = ..>` döndürmek, `move` closure ve `use<'a>` kesin yakalama: `report.rs`.
- `sort_by_key` kararlılığı, `fold`/`sum`, gruplama: `report.rs`.
- Tamsayı bölme tuzağı: `percent.rs`.
- Tarih aritmetiği: `month.rs`.

## 3. Tasarım kararları
- Yüzde ve eşik hesabı tamsayıyla: [0010](../kararlar/0010-yuzde-tamsayi-hesabi.md). Özet: görüntü için `Percent` (onda bir yüzde), KARAR için bölmesiz çarpım karşılaştırması.
- **Hesaplamayı sunumdan ayırmak:** `MonthlyReport` düz veri (`pub` alanlar, sahipli `Transaction` kopyaları). Renderer ona bakar, ama rapor hiçbir biçimlendirme bilmez. Aynı rapor JSON'a (M09) ya da TUI'ye (M08) hiç değişmeden girecek.
- **Sorgu/komut ayrımına hafif giriş (CQRS):** `rapor`, `butce` ve `islemler` yalnızca OKUR (`open_existing_repository`: dosya yoksa oluşturmaz); `ice-aktar` yazar. Okuma komutları yanlış `--db` yolunu sessizce boş veritabanına çevirmez.
- **`--ay` varsayılanı:** Saat bilgisi (`Local::now`) çekirdeğe sokulmadı; "en son ay" = depodaki en yeni işlemin ayı. Çekirdek deterministik kalır ve test için saat taklit etmek gerekmez.
- **Para TOML'da metin:** `aylik = "3.000,00"`. Düz sayı kabul edilmez: TOML'un ondalık sayısı `f64`'tür ve ADR 0001'i ihlal ederdi. Türkçe biçim ve `FromStr`'daki sıkı doğrulama böylece yeniden kullanılır.
- **Raporda önceki ayda olup bu ay hiç gideri olmayan kategori satır olmaz:** bilerek sade bırakıldı; toplam değişim yine önceki ayın tamamını içerir.
- **`comfy-table`:** Hücre hizalama, UTF-8 çerçeve ve terminalde otomatik renk (boruya yönlendirilince düz metin) sunuyor; elle `format!("{:<12}")` hizalaması Türkçe karakter ve geniş tablo için kırılgan. Alternatif `tabled` derive tabanlı ve benzer; ikisi de bu iş için yeterli. `insta` (snapshot) kullanılmadı: çıktıyı `contains` kontrolleriyle ve renk için `enforce_styling` ile sınadık, ek bağımlılık gerekmedi.

## 4. Derleyici günlüğü

**E0373, closure fonksiyondan uzun yaşayabilir (deney, `report.rs`)**
Bu hatayı geliştirirken almadım; `expenses_in` içindeki `move`'u bilerek silip çıktıyı kaydettim, sonra geri aldım.
```text
error[E0373]: closure may outlive the current function, but it borrows `month`,
              which is owned by the current function
65 |   .filter(|t| month.contains(t.date) && t.is_expense())
   |           ^^^ ----- `month` is borrowed here
help: to force the closure to take ownership of `month`, use the `move` keyword
   |   .filter(move |t| month.contains(t.date) && t.is_expense())
```
Neden: Fonksiyon bir `impl Iterator` DÖNDÜRÜYOR; closure o yineleyicinin içinde yaşıyor ve fonksiyon döndükten sonra da kullanılacak. `month`'u ÖDÜNÇ alırsa, fonksiyon bitince `month` ölür ve closure ölü bir değişkene bakar. Çözüm: `move` closure'a `month`'u (Copy olduğu için ucuzca) KENDİNE kopyalatır. Öğrettiği: bir closure'ı fonksiyonun ötesine taşıyorsan yakaladıklarını ona devretmelisin. Önerilen `move` doğru çözümdü.

**E0599, metod bulunamadı (gerçek, `render.rs`)**
```text
error[E0599]: no method named `load_preset` found for struct `comfy_table::Table`
20 |     table.load_preset(presets::UTF8_FULL);
```
Neden: `load_preset`'i eski bir sürümden hatırlıyordum; `comfy-table` 8'de adı `load_style`. Çözüm: crate'in kaynağına (`~/.cargo/registry/src/.../comfy-table-8.0.1/src/table.rs`) bakıp doğru adı buldum. Öğrettiği: bir crate'i hatırlayarak değil SÜRÜMÜNÜN dokümanından/kaynağından kullan; Rust'ta tüm kaynak yerelde ve okunabilir (`cargo doc --open` de aynı bilgiyi verir).

**Clippy `useless_vec` (gerçek, `budget.rs` testleri)**
`let mut statuses = vec![...]; statuses.sort_by(...)` için "Vec gerekmiyor" dedi; dizi (`[..]`) üzerinde de `sort_by` çalışır. Öğrettiği: gereksiz heap tahsisinden kaçınma; dilim metodları diziler üzerinde de kullanılabilir.

**Hiç hata almadığım ama dikkat edilmesi gereken yerler**
- `impl Ord for BudgetStatus` yazarken `Eq` ile tutarlılık kuralı: `cmp`'nin `Equal` döndüğü iki değer `==` olmalı. Bu yüzden son adımlarda limit, harcama ve kategori de karşılaştırılıyor (testi: `ord_is_consistent_with_eq`).
- `impl<'de> Deserialize<'de> for Money`: `'de` bir ömür parametresi; biz girdiden ödünç almadığımız (sahipli `String` okuyup `Money` ürettiğimiz) için kullanmıyoruz, yalnızca imza gerektiriyor.
- Edition 2024'te `impl Trait` dönüşü kapsamdaki tüm ömürleri yakalar; `with_category` içinde `wanted: &str`'in ömrünün yineleyiciye bulaşmaması için `+ use<'a>` yazdık.

## 5. İleri okuma
- The Rust Book: 13.1 (Closures, `move`), 13.2 (Iterators), 8.3 (HashMap), 10.3 (Lifetimes), 19.1 (Advanced Traits)
- Rust by Example: Closures as output parameters, `impl Trait`, `Ord`/`PartialOrd`
- `std::cmp::Ord` dokümanı: "Corollaries" ve `Eq` ile tutarlılık kuralları
- `chrono::Months`, `NaiveDate::checked_add_months`
- `comfy-table` dokümanı: `Table`, `Cell`, `presets`
- **Önerilen alıştırma (ayrı dalda):** Rapora "hafta içi / hafta sonu harcama karşılaştırması" ekle. `chrono::Datelike::weekday()` ve `Weekday::Sat | Sun` ile `MonthlyReport`'a iki toplam ekle; `build` saf kaldığı için testini saat taklit etmeden yazabilirsin.
