//! İşlem listeleri üzerinde saf hesaplamalar: toplam gider, kategori toplamları, en büyük harcamalar.
//!
//! Hiçbiri veriyi değiştirmez ya da sahiplenmez; hepsi `&[Transaction]` (slice) ödünç alır.

use std::collections::HashMap;

use crate::category::Category;
use crate::money::Money;
use crate::transaction::Transaction;

// [OGREN] `&[Transaction]` bir "slice"tır: bir dizinin ya da `Vec`'in bir kısmına (ya da
// tamamına) salt okunur bakış. Fonksiyon veriyi ödünç alır (borrowing), sahiplenmez; çağıran
// taraf listeyi çağrıdan sonra kullanmaya devam edebilir. Parametre `&Vec<Transaction>`
// yerine `&[Transaction]` yazılır çünkü hem `Vec` hem dizi hem de dilim kabul eder.
// [KIYAS] C#'taki `IReadOnlyList<T>` parametresine benzer.
/// Toplam gideri **pozitif** bir tutar olarak döndürür. Gelirler dahil edilmez.
///
/// # Örnek
/// ```
/// use chrono::NaiveDate;
/// use cuzdan_core::money::Money;
/// use cuzdan_core::summary::total_expense;
/// use cuzdan_core::transaction::Transaction;
///
/// let date = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
/// let items = vec![
///     Transaction::new(1, date, "KAHVE".to_string(), Money::from_kurus(-5000), None),
///     Transaction::new(2, date, "MAAŞ".to_string(), Money::from_kurus(3_000_000), None),
/// ];
/// assert_eq!(total_expense(&items), Money::from_kurus(5000));
/// ```
pub fn total_expense(transactions: &[Transaction]) -> Money {
    transactions
        .iter()
        .filter(|t| t.is_expense())
        .map(|t| -t.amount)
        .sum()
}

/// Toplam geliri (pozitif) döndürür. Giderler dahil edilmez; sıfır tutarlı işlemler gelir sayılmaz.
pub fn total_income(transactions: &[Transaction]) -> Money {
    transactions
        .iter()
        .filter(|t| t.amount > Money::ZERO)
        .map(|t| t.amount)
        .sum()
}

// [OGREN] `HashMap<K, V>` anahtar → değer sözlüğüdür; `K` için `Hash + Eq` gerekir
// (`Category` ikisini de türetiyor). İki önemli nokta:
//  1. Anahtar olarak `&Category` kullanıyoruz: harita işlemlerden ödünç alınmış referansları
//     tutar, her işlem için `String` kopyalamayız. Harita bu fonksiyondan çıkmadan ölür, bu
//     yüzden ödünç alınan veri yeterince uzun yaşar ve ömür parametresi yazmamıza gerek kalmaz.
//  2. `entry(..).or_insert(..)` "yoksa ekle, varsa mevcut olanı ver" demektir ve değere
//     değiştirilebilir bir referans (`&mut Money`) döner. İki ayrı arama (`get` + `insert`)
//     yerine tek aramayla işi bitirir.
// [KIYAS] C#'taki `Dictionary<K,V>`'dir; `entry` API'si `CollectionsMarshal.GetValueRefOrAddDefault`
// ya da `TryGetValue` + `Add` ikilisinin güvenli karşılığıdır.
// [DIKKAT] `HashMap` dolaşma sırası belirsizdir (her çalıştırmada farklı olabilir). Çıktının
// kararlı olması için sonda açıkça sıralıyoruz; eşit tutarlarda ada göre.
/// Kategori başına toplam gideri (pozitif) büyükten küçüğe sıralı döndürür.
///
/// Kategorisiz işlemler `Diğer` altında sayılır. Gideri olmayan kategoriler listede yer almaz.
pub fn expense_by_category(transactions: &[Transaction]) -> Vec<(Category, Money)> {
    let other = Category::other();
    let mut totals: HashMap<&Category, Money> = HashMap::new();

    for transaction in transactions.iter().filter(|t| t.is_expense()) {
        // [OGREN] `as_ref()`: `&Option<Category>` → `Option<&Category>`. `unwrap_or` içeriği
        // TAŞIMAK ister, ama ödünç alınmış bir işlemden taşıyamayız (derleyici hatası E0507).
        // `as_ref()` içeriği taşımadan ödünç verir. `.clone()` de derlerdi ama gereksiz kopya olurdu.
        let category = transaction.category.as_ref().unwrap_or(&other);
        let total = totals.entry(category).or_insert(Money::ZERO);
        *total = *total + (-transaction.amount);
    }

    // Kopyayı (`clone`) yalnızca sonuçta, kategori başına BİR kez yapıyoruz: dönen liste,
    // `other` ve girdi ödünçlerinden bağımsız, kendi verisine sahip olsun istiyoruz.
    let mut sorted: Vec<(Category, Money)> = totals
        .into_iter()
        .map(|(category, total)| (category.clone(), total))
        .collect();

    // Büyük tutar başa; eşitlikte ada göre, böylece sonuç her zaman aynı sırada olur.
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    sorted
}

// [OGREN] Dönüş tipi `Vec<&Transaction>`: işlemlerin kopyalarını değil, girdideki işlemlere
// referansları döndürüyoruz. Derleyici "bu referanslar girdi dilimi kadar yaşar" kuralını
// ömür eliden (lifetime elision) çıkarır: tek referans parametresi olduğu için ömür yazmak
// gerekmedi. Açık hâli: `fn top_expenses<'a>(t: &'a [Transaction], ..) -> Vec<&'a Transaction>`.
// Sonuç: girdi listesi yaşadığı sürece sonuç kullanılabilir; girdiyi silersen derlenmez.
/// En büyük `count` harcamayı (en büyükten başlayarak) döndürür.
pub fn top_expenses(transactions: &[Transaction], count: usize) -> Vec<&Transaction> {
    let mut expenses: Vec<&Transaction> = transactions.iter().filter(|t| t.is_expense()).collect();

    // Gider negatiftir; en küçük (en negatif) değer en büyük harcamadır.
    expenses.sort_by_key(|t| t.amount);
    expenses.truncate(count);
    expenses
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn cat(name: &str) -> Category {
        Category::new(name).expect("test kategori adları geçerli")
    }

    fn tx(id: u32, amount: i64, category: Option<Category>) -> Transaction {
        let date = NaiveDate::from_ymd_opt(2026, 11, 1).expect("geçerli tarih");
        Transaction::new(
            id,
            date,
            format!("işlem {id}"),
            Money::from_kurus(amount),
            category,
        )
    }

    #[test]
    fn total_expense_of_empty_list_is_zero() {
        assert_eq!(total_expense(&[]), Money::ZERO);
    }

    #[test]
    fn equal_totals_are_ordered_by_name_so_output_is_stable() {
        let items = vec![
            tx(1, -1000, Some(cat("Market"))),
            tx(2, -1000, Some(cat("Faturalar"))),
            tx(3, -1000, Some(cat("Eğlence"))),
        ];
        let names: Vec<String> = expense_by_category(&items)
            .into_iter()
            .map(|(category, _)| category.to_string())
            .collect();
        assert_eq!(names, vec!["Eğlence", "Faturalar", "Market"]);
    }

    #[test]
    fn total_income_ignores_expenses_and_zero() {
        let items = vec![tx(1, -1000, None), tx(2, 50_000, None), tx(3, 0, None)];
        assert_eq!(total_income(&items), Money::from_kurus(50_000));
        assert_eq!(total_income(&[]), Money::ZERO);
    }

    #[test]
    fn total_expense_ignores_income() {
        let items = vec![tx(1, -1000, None), tx(2, 50_000, None), tx(3, -250, None)];
        assert_eq!(total_expense(&items), Money::from_kurus(1250));
    }

    #[test]
    fn groups_by_category_sorted_descending() {
        let items = vec![
            tx(1, -1000, Some(cat("Yeme-İçme"))),
            tx(2, -5000, Some(cat("Market"))),
            tx(3, -2000, Some(cat("Yeme-İçme"))),
        ];
        assert_eq!(
            expense_by_category(&items),
            vec![
                (cat("Market"), Money::from_kurus(5000)),
                (cat("Yeme-İçme"), Money::from_kurus(3000)),
            ]
        );
    }

    #[test]
    fn uncategorized_counts_as_other() {
        let items = vec![tx(1, -700, None), tx(2, -300, Some(cat("Diğer")))];
        assert_eq!(
            expense_by_category(&items),
            vec![(cat("Diğer"), Money::from_kurus(1000))]
        );
    }

    #[test]
    fn category_with_only_income_is_omitted() {
        let items = vec![tx(1, 9000, Some(cat("Sağlık")))];
        assert!(expense_by_category(&items).is_empty());
    }

    #[test]
    fn top_expenses_picks_largest_in_order() {
        let items = vec![
            tx(1, -100, None),
            tx(2, -900, None),
            tx(3, 5000, None),
            tx(4, -500, None),
        ];
        let top = top_expenses(&items, 2);
        let ids: Vec<u32> = top.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![2, 4]);
    }

    #[test]
    fn top_expenses_with_fewer_items_than_requested() {
        let items = vec![tx(1, -100, None)];
        assert_eq!(top_expenses(&items, 5).len(), 1);
        assert!(top_expenses(&[], 5).is_empty());
    }
}
