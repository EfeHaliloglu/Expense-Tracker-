//! İşlem listeleri üzerinde saf hesaplamalar: toplam gider, kategori toplamları, en büyük harcamalar.
//!
//! Hiçbiri veriyi değiştirmez ya da sahiplenmez; hepsi `&[Transaction]` (slice) ödünç alır.

use std::cmp::Reverse;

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
/// use cuzdan::money::Money;
/// use cuzdan::summary::total_expense;
/// use cuzdan::transaction::Transaction;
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

/// Kategori başına toplam gideri (pozitif) büyükten küçüğe sıralı döndürür.
///
/// Kategorisiz işlemler `Other` altında sayılır. Gideri olmayan kategoriler listede yer almaz.
pub fn expense_by_category(transactions: &[Transaction]) -> Vec<(Category, Money)> {
    let mut totals = Vec::new();

    for category in Category::ALL {
        let total: Money = transactions
            .iter()
            .filter(|t| t.is_expense())
            // `Category` `Copy` olduğu için `unwrap_or` değeri kopyalar; `.clone()` gerekmez.
            .filter(|t| t.category.unwrap_or(Category::Other) == category)
            .map(|t| -t.amount)
            .sum();

        if total != Money::ZERO {
            totals.push((category, total));
        }
    }

    // `Reverse` sıralamayı tersine çevirir: büyük tutar başa gelir.
    totals.sort_by_key(|(_, total)| Reverse(*total));
    totals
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
            tx(1, -1000, Some(Category::Dining)),
            tx(2, -5000, Some(Category::Groceries)),
            tx(3, -2000, Some(Category::Dining)),
        ];
        assert_eq!(
            expense_by_category(&items),
            vec![
                (Category::Groceries, Money::from_kurus(5000)),
                (Category::Dining, Money::from_kurus(3000)),
            ]
        );
    }

    #[test]
    fn uncategorized_counts_as_other() {
        let items = vec![tx(1, -700, None), tx(2, -300, Some(Category::Other))];
        assert_eq!(
            expense_by_category(&items),
            vec![(Category::Other, Money::from_kurus(1000))]
        );
    }

    #[test]
    fn category_with_only_income_is_omitted() {
        let items = vec![tx(1, 9000, Some(Category::Health))];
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
