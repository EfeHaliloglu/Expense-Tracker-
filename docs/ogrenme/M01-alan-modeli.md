# M01 — Alan modeli

## 1. Bu aşamada ne yaptık?
Uygulamanın kalbindeki tipleri yazdık: `Money` (kuruş cinsinden para), `Category`, `Transaction`. `cuzdan demo` komutu 15 uydurma işlem üzerinden toplam gideri, kategori başına toplamları ve en büyük 5 harcamayı gösteriyor. Hiç dosya ya da ağ yok; her şey saf fonksiyon, bu yüzden test etmesi kolay. Proje bu aşamada kütüphane (`lib.rs`) ve ince bir kabuğa (`main.rs`) ayrıldı.

## 2. Kodu okuma sırası
1. `src/money.rs`: `Money` newtype'ı, `Add`/`Sub`/`Neg`, `Sum` (iki varyant), `Display`, `group_thousands`. Önce testlere bak, sonra uygulamaya.
2. `src/category.rs`: `Category` enum'u, `ALL` sabiti, Türkçe `Display`.
3. `src/transaction.rs`: `Transaction` struct'ı; `description: String` alanının sahipliği.
4. `src/summary.rs`: `total_expense`, `expense_by_category`, `top_expenses`. Ownership için en önemli dosya: parametreler `&[Transaction]`, `top_expenses` referans döndürüyor.
5. `src/demo.rs`: sentetik veri ve `sample_transactions`.
6. `src/main.rs`, `run_demo`: `&transactions` ile aynı listenin üç kez ödünç alınması.
7. `src/lib.rs`: modül listesi.

## 3. Tasarım kararları
- Para `f64` değil, tamsayı kuruş: [0001](../kararlar/0001-para-icin-tamsayi-kurus.md)
- Gelir/gider işaretli tutarla: [0002](../kararlar/0002-gelir-gider-isaretli-tutar.md)
- Tarih için `chrono::NaiveDate`: [0003](../kararlar/0003-tarih-icin-chrono-naivedate.md)
- IO'suz kütüphane + ince `main.rs`: hesaplamalar terminal olmadan test edilir. Kütüphane yapısı ayrıca doc testlerinin çalışmasını sağlıyor.

## 4. Derleyici günlüğü

Bu hataları bilerek tetikleyip gerçek çıktılarını aldım; geliştirirken kaçındığımız tuzaklar bunlar.

**E0382, taşınmış değerin kullanımı**
```text
error[E0382]: use of moved value: `items`
4 |     let a = total(items);
  |                   ----- value moved here
5 |     let b = total(items);
  |                   ^^^^^ value used here after move
note: consider changing this parameter type ... to borrow instead
```
Neden: `total(items: Vec<i64>)` listeyi sahiplendi. Çözüm: parametreyi `&[i64]` yap ve `total(&items)` ile çağır. Derleyicinin önerdiği `.clone()` çalışır ama gereksiz kopyalar; CLAUDE.md'ye göre son çare. Öğrettiği: fonksiyon imzası sahiplik niyetini söyler. `run_demo` içindeki `&transactions` tam bu yüzden.

**E0106, eksik ömür belirteci**
```text
error[E0106]: missing lifetime specifier
fn largest(items: &[i64], other: &[i64]) -> &i64
  = help: ... does not say whether it is borrowed from `items` or `other`
```
Neden: iki girdi referansı var, derleyici hangisinden döndüğünü bilemiyor. Çözüm: `<'a>` ile ilişkiyi yaz. `top_expenses` tek referans aldığı için bu hatayı almıyoruz. Öğrettiği: ömür, referansların birbiriyle ilişkisinin bildirimidir.

**Clippy `manual_is_multiple_of`:** `digits_left % 3 == 0` yerine `.is_multiple_of(3)` öneriyor (`money.rs`).

**Clippy `unnecessary_sort_by`:** `sort_by(|a, b| b.1.cmp(&a.1))` yerine `sort_by_key(.. Reverse(..))` (`summary.rs`). Öğrettiği: `std::cmp::Reverse` ile ters sıralama.

## 5. İleri okuma
- The Rust Book: 4. bölüm (Ownership), 5 (Structs), 6 (Enums), 10.3 (Lifetimes), 13.2 (Iterators)
- Rust by Example: Operator Overloading, Traits: `Display`
- `std::iter::Sum`, `std::cmp::Reverse` dokümanları
