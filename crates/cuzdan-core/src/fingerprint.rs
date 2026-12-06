//! İşlem parmak izi (fingerprint): aynı ekstreyi ikinci kez içe aktarırken çift kaydı önler.
//!
//! Zor nokta: aynı gün, aynı yerde, aynı tutarda iki kahve MEŞRU olarak iki ayrı işlemdir.
//! Neden böyle çözdük ve nerede yetersiz kaldığı: docs/kararlar/0009-islem-parmak-izi.md

use std::collections::HashMap;

use crate::transaction::Transaction;

// [TASARIM] Parmak izi = `tarih | açıklama | kuruş | n`. Burada `n`, AYNI ekstre içinde aynı
// (tarih, açıklama, tutar) üçlüsünün kaçıncı tekrarı olduğudur (0'dan başlar). Böylece:
//   - aynı dosyayı iki kez içe aktarmak aynı parmak izlerini üretir → hepsi "zaten var";
//   - iki meşru kahve `...|0` ve `...|1` olur → ikisi de saklanır.
// Alternatif olarak hash (SHA-256) kullanabilirdik; ama düz metin okunabilir, hata ayıklaması
// kolay ve çakışma ihtimali sıfırdır. Bedeli birkaç bayt fazladan depolama.
// [DIKKAT] Parmak izi ekstredeki SIRAYA bağlı değildir (yalnızca aynı üçlünün tekrar sayısına),
// ama KAPSAMA bağlıdır: bir ekstrede kahve iki kez, diğerinde (kesişen dönem) bir kez geçiyorsa
// ikincisindeki `|0` birincisiyle aynıdır ve doğru şekilde "zaten var" sayılır.
/// Her işlem için, girdiyle aynı sırada, kararlı bir parmak izi üretir.
///
/// # Örnek
/// ```
/// use chrono::NaiveDate;
/// use cuzdan_core::fingerprint::fingerprints;
/// use cuzdan_core::money::Money;
/// use cuzdan_core::transaction::Transaction;
///
/// let date = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
/// let coffee = || Transaction::new(1, date, "KAHVE".to_string(), Money::from_kurus(-5000), None);
///
/// let prints = fingerprints(&[coffee(), coffee()]);
/// assert_ne!(prints[0], prints[1]); // iki meşru kahve ayrı kalır
/// ```
pub fn fingerprints(transactions: &[Transaction]) -> Vec<String> {
    // Önce taban anahtarları üret ve bir `Vec`'te sakla; sayaç haritası bunlara ÖDÜNÇ
    // referanslarla (`&str`) bakar, böylece her anahtar için ikinci bir `String` kopyası gerekmez.
    let bases: Vec<String> = transactions.iter().map(base_key).collect();

    let mut occurrences: HashMap<&str, usize> = HashMap::new();

    // [OGREN] Bu closure `occurrences`'ı DEĞİŞTİRİR (`FnMut`). `map` her öğede closure'ı
    // çağırdığı için aynı haritayı çağrıdan çağrıya biriktirir. Closure, haritayı
    // ödünç alıp yakalar; `collect` bitince ödünç de biter (bkz. docs/ogrenme/M03).
    bases
        .iter()
        .map(|base| {
            let counter = occurrences.entry(base.as_str()).or_insert(0);
            let occurrence = *counter;
            *counter += 1;
            format!("{base}|{occurrence}")
        })
        .collect()
}

/// Tekrar sayacı eklenmeden önceki anahtar.
//
// [TASARIM] Yabancı para işlemlerinde parmak izi ORİJİNAL tutardan (`-1200USD`) hesaplanır, TL
// karşılığından değil: TL karşılığı kura bağlıdır ve kur sonradan düzeltilirse aynı ekstre başka
// parmak izi üretip ÇİFT KAYIT yaratırdı. TL işlemlerde biçim eskisiyle aynıdır (`-24580`), yani
// mevcut veritabanlarındaki parmak izleri geçerliliğini korur.
fn base_key(transaction: &Transaction) -> String {
    let amount = match transaction.original {
        Some(original) => format!("{}{}", original.minor(), original.currency()),
        None => transaction.amount.kurus().to_string(),
    };
    format!(
        "{}|{}|{amount}",
        transaction.date,
        collapse_whitespace(&transaction.description),
    )
}

/// Baştaki/sondaki boşlukları atar, içteki boşluk dizilerini tek boşluğa indirir.
/// Harf büyüklüğüne dokunmaz: banka büyük/küçük harfi değiştirirse yeni işlem sayılır.
fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Money;
    use chrono::NaiveDate;

    fn tx(day: u32, description: &str, kurus: i64) -> Transaction {
        let date = NaiveDate::from_ymd_opt(2026, 11, day).expect("geçerli tarih");
        Transaction::new(
            1,
            date,
            description.to_string(),
            Money::from_kurus(kurus),
            None,
        )
    }

    #[test]
    fn same_input_gives_same_fingerprints() {
        let items = vec![tx(3, "MİGROS", -100), tx(4, "NETFLIX", -200)];
        assert_eq!(fingerprints(&items), fingerprints(&items));
    }

    #[test]
    fn different_date_description_or_amount_gives_different_fingerprints() {
        let base = fingerprints(&[tx(3, "MİGROS", -100)]);
        assert_ne!(base, fingerprints(&[tx(4, "MİGROS", -100)]));
        assert_ne!(base, fingerprints(&[tx(3, "BİM", -100)]));
        assert_ne!(base, fingerprints(&[tx(3, "MİGROS", -101)]));
    }

    #[test]
    fn identical_transactions_in_one_statement_stay_distinct() {
        let prints = fingerprints(&[
            tx(3, "KAHVE", -5000),
            tx(3, "KAHVE", -5000),
            tx(3, "KAHVE", -5000),
        ]);
        assert_eq!(prints.len(), 3);
        assert_ne!(prints[0], prints[1]);
        assert_ne!(prints[1], prints[2]);
        assert_ne!(prints[0], prints[2]);
    }

    #[test]
    fn order_of_unrelated_transactions_does_not_matter() {
        let a = fingerprints(&[tx(3, "KAHVE", -5000), tx(4, "BİM", -100)]);
        let b = fingerprints(&[tx(4, "BİM", -100), tx(3, "KAHVE", -5000)]);
        assert_eq!(a[0], b[1]);
        assert_eq!(a[1], b[0]);
    }

    #[test]
    fn whitespace_differences_are_ignored_but_case_is_not() {
        let a = fingerprints(&[tx(3, "  MİGROS   ANKARA ", -100)]);
        let b = fingerprints(&[tx(3, "MİGROS ANKARA", -100)]);
        let c = fingerprints(&[tx(3, "migros ankara", -100)]);
        assert_eq!(a, b);
        assert_ne!(b, c);
    }

    #[test]
    fn transaction_id_and_category_do_not_affect_fingerprint() {
        let mut first = tx(3, "MİGROS", -100);
        let mut second = tx(3, "MİGROS", -100);
        first.id = 1;
        second.id = 99;
        assert_eq!(fingerprints(&[first]), fingerprints(&[second]));
    }

    #[test]
    fn empty_input_gives_empty_output() {
        assert!(fingerprints(&[]).is_empty());
    }
}
