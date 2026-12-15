//! Depo sözleşmesi testleri: `InMemoryRepository` ve `SqliteRepository` AYNI test setinden geçer.
//!
//! Bir trait'in bir sözleşme olduğunu kanıtlamanın yolu, tüm implementasyonlara aynı testleri
//! uygulamaktır. Sahte (fake) depo ancak gerçeğiyle aynı davranıyorsa güvenilir bir test dublörüdür.

// Entegrasyon testi dosyasının yardımcı fonksiyonları `#[test]` içinde sayılmaz; clippy.toml'daki
// "testte unwrap serbest" ayarı oraya uzanmaz. Test kodunda panik = test başarısız, sorun yok.
#![allow(clippy::unwrap_used)]

use chrono::NaiveDate;
use cuzdan_core::alerts::{AlertKey, AlertLog};
use cuzdan_core::budget::BudgetLevel;
use cuzdan_core::category::Category;
use cuzdan_core::currency::{Currency, CurrencyAmount, DailyRate, Rate};
use cuzdan_core::money::Money;
use cuzdan_core::month::YearMonth;
use cuzdan_core::repository::{
    InMemoryRepository, RateStore, TransactionRepository, import_transactions,
};
use cuzdan_core::rules::RuleSet;
use cuzdan_core::transaction::Transaction;
use cuzdan_store::SqliteRepository;

fn tx(year: i32, month: u32, day: u32, description: &str, kurus: i64) -> Transaction {
    let date = NaiveDate::from_ymd_opt(year, month, day).expect("test tarihi geçerli");
    Transaction::new(
        0,
        date,
        description.to_string(),
        Money::from_kurus(kurus),
        None,
    )
}

fn nov(day: u32, description: &str, kurus: i64) -> Transaction {
    tx(2026, 11, day, description, kurus)
}

fn month(text: &str) -> YearMonth {
    text.parse().expect("test ayı geçerli")
}

fn descriptions(transactions: &[Transaction]) -> Vec<&str> {
    transactions
        .iter()
        .map(|t| t.description.as_str())
        .collect()
}

// ---- Sözleşme: her implementasyon bunları sağlamalı ----------------------------------------
// [OGREN] Her fonksiyon `R: TransactionRepository` için GENERİKTİR: hangi depoyla çağrıldığını
// bilmez, yalnızca trait'in sözünü sınar. Aşağıdaki makro bunları iki depo için üretir.

fn empty_repository_returns_nothing<R: TransactionRepository>(repo: &mut R) {
    assert!(repo.find_all().unwrap().is_empty());
    assert!(repo.find_by_month(month("2026-11")).unwrap().is_empty());
    assert!(repo.find_uncategorized().unwrap().is_empty());
}

fn saves_and_reads_back_with_distinct_ids<R: TransactionRepository>(repo: &mut R) {
    let summary = repo
        .save_many(&[nov(5, "B", -200), nov(3, "A", -100)])
        .unwrap();
    assert_eq!((summary.inserted, summary.skipped), (2, 0));

    let all = repo.find_all().unwrap();
    // Tarih sırasıyla döner, girdi sırasıyla değil.
    assert_eq!(descriptions(&all), vec!["A", "B"]);
    assert_ne!(all[0].id, all[1].id);
    assert!(all.iter().all(|t| t.id > 0));
    assert_eq!(all[0].amount, Money::from_kurus(-100));
    assert_eq!(all[0].date, NaiveDate::from_ymd_opt(2026, 11, 3).unwrap());
}

fn importing_same_statement_twice_adds_nothing<R: TransactionRepository>(repo: &mut R) {
    let statement = vec![nov(3, "MİGROS", -100), nov(4, "NETFLIX", -200)];

    let first = repo.save_many(&statement).unwrap();
    let second = repo.save_many(&statement).unwrap();

    assert_eq!((first.inserted, first.skipped), (2, 0));
    assert_eq!((second.inserted, second.skipped), (0, 2));
    assert_eq!(repo.find_all().unwrap().len(), 2);
}

fn two_identical_legitimate_transactions_are_both_kept<R: TransactionRepository>(repo: &mut R) {
    // Aynı gün, aynı yer, aynı tutar: iki ayrı kahve.
    let statement = vec![nov(3, "KAHVE", -5000), nov(3, "KAHVE", -5000)];

    let first = repo.save_many(&statement).unwrap();
    assert_eq!(first.inserted, 2);

    // Aynı ekstrenin yeniden içe aktarılması yine de çift kayıt üretmemeli.
    let second = repo.save_many(&statement).unwrap();
    assert_eq!((second.inserted, second.skipped), (0, 2));
    assert_eq!(repo.find_all().unwrap().len(), 2);
}

fn already_saved_predicts_what_save_many_skips<R: TransactionRepository>(repo: &mut R) {
    repo.save_many(&[nov(1, "A", -1), nov(3, "KAHVE", -5000)])
        .unwrap();
    // İkinci kahve aynı ekstrede ikinci tekrar (`|1`): kayıtlı değil. Önizleme bunu bilmeli.
    let next = vec![
        nov(1, "A", -1),
        nov(2, "B", -2),
        nov(3, "KAHVE", -5000),
        nov(3, "KAHVE", -5000),
    ];

    let predicted = repo.already_saved(&next).unwrap();
    assert_eq!(predicted, vec![true, false, true, false]);
    // Soru depoyu değiştirmez.
    assert_eq!(repo.find_all().unwrap().len(), 2);

    let summary = repo.save_many(&next).unwrap();
    let skipped = predicted.iter().filter(|saved| **saved).count();
    assert_eq!((summary.inserted, summary.skipped), (4 - skipped, skipped));
}

fn overlapping_statements_only_add_the_new_part<R: TransactionRepository>(repo: &mut R) {
    repo.save_many(&[nov(1, "A", -1), nov(2, "B", -2)]).unwrap();
    let summary = repo.save_many(&[nov(2, "B", -2), nov(3, "C", -3)]).unwrap();

    assert_eq!((summary.inserted, summary.skipped), (1, 1));
    assert_eq!(descriptions(&repo.find_all().unwrap()), vec!["A", "B", "C"]);
}

fn finds_by_month_including_boundaries<R: TransactionRepository>(repo: &mut R) {
    repo.save_many(&[
        tx(2026, 10, 31, "EKIM SONU", -1),
        tx(2026, 11, 1, "KASIM BASI", -2),
        tx(2026, 11, 30, "KASIM SONU", -3),
        tx(2026, 12, 1, "ARALIK BASI", -4),
        tx(2026, 12, 31, "YIL SONU", -5),
        tx(2027, 1, 1, "YENI YIL", -6),
    ])
    .unwrap();

    let november = repo.find_by_month(month("2026-11")).unwrap();
    assert_eq!(descriptions(&november), vec!["KASIM BASI", "KASIM SONU"]);

    let december = repo.find_by_month(month("2026-12")).unwrap();
    assert_eq!(descriptions(&december), vec!["ARALIK BASI", "YIL SONU"]);

    let january = repo.find_by_month(month("2027-01")).unwrap();
    assert_eq!(descriptions(&january), vec!["YENI YIL"]);

    assert!(repo.find_by_month(month("2025-11")).unwrap().is_empty());
}

fn same_day_transactions_keep_insertion_order<R: TransactionRepository>(repo: &mut R) {
    repo.save_many(&[
        nov(3, "ILK", -1),
        nov(3, "IKINCI", -2),
        nov(3, "UCUNCU", -3),
    ])
    .unwrap();
    assert_eq!(
        descriptions(&repo.find_all().unwrap()),
        vec!["ILK", "IKINCI", "UCUNCU"]
    );
}

fn stores_categories_and_finds_uncategorized<R: TransactionRepository>(repo: &mut R) {
    let mut categorized = nov(3, "MİGROS", -100);
    categorized.category = Some(Category::new("Market").unwrap());
    let uncategorized = nov(4, "BİLİNMEYEN", -200);

    repo.save_many(&[categorized, uncategorized]).unwrap();

    let all = repo.find_all().unwrap();
    assert_eq!(all[0].category.as_ref().map(|c| c.name()), Some("Market"));
    assert_eq!(all[1].category, None);

    let missing = repo.find_uncategorized().unwrap();
    assert_eq!(descriptions(&missing), vec!["BİLİNMEYEN"]);
}

fn preserves_turkish_text_and_extreme_amounts<R: TransactionRepository>(repo: &mut R) {
    repo.save_many(&[
        nov(3, "İSTANBUL ŞİŞLİ ığdır ÇÖĞÜ", i64::MAX),
        nov(4, "NEGATİF", i64::MIN + 1),
    ])
    .unwrap();

    let all = repo.find_all().unwrap();
    assert_eq!(all[0].description, "İSTANBUL ŞİŞLİ ığdır ÇÖĞÜ");
    assert_eq!(all[0].amount, Money::from_kurus(i64::MAX));
    assert_eq!(all[1].amount, Money::from_kurus(i64::MIN + 1));
}

fn saving_nothing_is_fine<R: TransactionRepository>(repo: &mut R) {
    let summary = repo.save_many(&[]).unwrap();
    assert_eq!((summary.inserted, summary.skipped), (0, 0));
}

fn import_service_categorizes_before_saving<R: TransactionRepository>(repo: &mut R) {
    let rules = RuleSet::from_toml_str(
        r#"
        [[kural]]
        kategori = "Market"
        iceren = ["migros"]
        "#,
    )
    .unwrap();

    let summary = import_transactions(
        repo,
        &rules,
        vec![nov(3, "MİGROS ANKARA", -100), nov(4, "BİLİNMEYEN", -200)],
    )
    .unwrap();
    assert_eq!(summary.inserted, 2);

    assert_eq!(
        descriptions(&repo.find_uncategorized().unwrap()),
        vec!["BİLİNMEYEN"]
    );
    let market = repo.find_all().unwrap();
    assert_eq!(
        market[0].category.as_ref().map(|c| c.name()),
        Some("Market")
    );

    // İkinci içe aktarma çift kayıt üretmez.
    let again = import_transactions(repo, &rules, vec![nov(3, "MİGROS ANKARA", -100)]).unwrap();
    assert_eq!((again.inserted, again.skipped), (0, 1));
}

fn set_category_updates_only_the_category<R: TransactionRepository>(repo: &mut R) {
    repo.save_many(&[nov(3, "MİGROS", -100), nov(4, "BİLİNMEYEN", -200)])
        .unwrap();
    let unknown_id = repo.find_uncategorized().unwrap()[0].id;
    let market = Category::new("Market").unwrap();

    assert!(repo.set_category(unknown_id, &market).unwrap());

    let all = repo.find_all().unwrap();
    let changed = all.iter().find(|t| t.id == unknown_id).unwrap();
    assert_eq!(changed.category, Some(market.clone()));
    // Başka alanlar aynı kaldı.
    assert_eq!(changed.amount, Money::from_kurus(-100));
    assert_eq!(changed.description, "MİGROS");
    assert_eq!(repo.find_uncategorized().unwrap().len(), 1);

    // Kategori yeniden değiştirilebilir.
    let food = Category::new("Yeme-İçme").unwrap();
    assert!(repo.set_category(unknown_id, &food).unwrap());
    assert_eq!(
        repo.find_all()
            .unwrap()
            .iter()
            .find(|t| t.id == unknown_id)
            .unwrap()
            .category,
        Some(food)
    );
}

fn set_category_on_missing_id_reports_false_and_changes_nothing<R: TransactionRepository>(
    repo: &mut R,
) {
    repo.save_many(&[nov(3, "A", -100)]).unwrap();
    let market = Category::new("Market").unwrap();

    assert!(!repo.set_category(9_999, &market).unwrap());
    assert_eq!(repo.find_uncategorized().unwrap().len(), 1);
}

fn clear_category_makes_the_transaction_uncategorized_again<R: TransactionRepository>(
    repo: &mut R,
) {
    repo.save_many(&[nov(3, "MİGROS", -100)]).unwrap();
    let id = repo.find_all().unwrap()[0].id;
    repo.set_category(id, &Category::new("Market").unwrap())
        .unwrap();
    assert!(repo.find_uncategorized().unwrap().is_empty());

    assert!(repo.clear_category(id).unwrap());
    let uncategorized = repo.find_uncategorized().unwrap();
    assert_eq!(uncategorized.len(), 1);
    assert_eq!(uncategorized[0].description, "MİGROS");
    assert!(
        !repo.clear_category(9_999).unwrap(),
        "olmayan id hata değil"
    );
}

fn recategorized_transaction_is_not_imported_again<R: TransactionRepository>(repo: &mut R) {
    let statement = vec![nov(3, "BİLİNMEYEN", -100)];
    repo.save_many(&statement).unwrap();
    let id = repo.find_all().unwrap()[0].id;
    repo.set_category(id, &Category::new("Market").unwrap())
        .unwrap();

    // Parmak izi kategoriye bağlı değil: aynı ekstre yine "zaten var" sayılır.
    let again = repo.save_many(&statement).unwrap();
    assert_eq!((again.inserted, again.skipped), (0, 1));
    assert_eq!(repo.find_all().unwrap().len(), 1);
}

// ---- M10: yabancı para orijinali, kur önbelleği, gönderilmiş uyarılar ------------------------

fn usd_transaction(day: u32, description: &str, cents: i64, try_kurus: i64) -> Transaction {
    nov(day, description, try_kurus).with_original(CurrencyAmount::new(cents, Currency::Usd))
}

fn original_amount_round_trips<R: TransactionRepository>(repo: &mut R) {
    repo.save_many(&[
        usd_transaction(3, "AMAZON", -1_200, -36_000),
        nov(4, "BAKKAL", -500),
    ])
    .unwrap();

    let stored = repo.find_all().unwrap();
    assert_eq!(
        stored[0].original,
        Some(CurrencyAmount::new(-1_200, Currency::Usd))
    );
    assert_eq!(stored[0].amount.kurus(), -36_000);
    assert_eq!(stored[1].original, None);
}

/// Parmak izi ORİJİNAL tutardan hesaplanır: kur değişse de aynı ekstre tekrar eklenmez.
fn reimport_with_a_different_rate_does_not_duplicate<R: TransactionRepository>(repo: &mut R) {
    repo.save_many(&[usd_transaction(3, "AMAZON", -1_200, -36_000)])
        .unwrap();

    let again = repo
        .save_many(&[usd_transaction(3, "AMAZON", -1_200, -39_999)])
        .unwrap();

    assert_eq!((again.inserted, again.skipped), (0, 1));
    assert_eq!(repo.find_all().unwrap()[0].amount.kurus(), -36_000);
}

/// Aynı sayısal tutar TL ve USD olarak AYRI işlemlerdir.
fn same_number_in_another_currency_is_a_different_transaction<R: TransactionRepository>(
    repo: &mut R,
) {
    let summary = repo
        .save_many(&[
            nov(3, "X", -1_200),
            usd_transaction(3, "X", -1_200, -36_000),
        ])
        .unwrap();
    assert_eq!(summary.inserted, 2);
}

fn daily(day: u32, currency: Currency, text: &str) -> DailyRate {
    let date = NaiveDate::from_ymd_opt(2026, 11, day).unwrap();
    DailyRate::new(date, currency, text.parse::<Rate>().unwrap()).unwrap()
}

fn rates_are_saved_loaded_and_overwritten<R: RateStore>(repo: &mut R) {
    assert!(repo.load_rates().unwrap().is_empty());

    let written = repo
        .save_rates(&[
            daily(3, Currency::Usd, "34.1856"),
            daily(3, Currency::Eur, "36.5"),
        ])
        .unwrap();
    assert_eq!(written, 2);

    // Aynı (para birimi, gün) için düzeltme gelirse üzerine yazılır, çoğalmaz.
    repo.save_rates(&[daily(3, Currency::Usd, "34.2")]).unwrap();

    let table = repo.load_rates().unwrap();
    assert_eq!(table.len(), 2);
    let usd = table
        .rate_on_or_before(Currency::Usd, NaiveDate::from_ymd_opt(2026, 11, 3).unwrap())
        .unwrap();
    assert_eq!(usd.rate.micro(), 34_200_000);
}

fn alert_key(category: &str, level: BudgetLevel) -> AlertKey {
    AlertKey {
        month: month("2026-11"),
        category: Category::new(category).unwrap(),
        level,
    }
}

fn an_alert_can_be_claimed_only_once<R: AlertLog>(repo: &mut R) {
    let key = alert_key("Market", BudgetLevel::Warning);

    assert!(repo.claim(&key).unwrap(), "ilk sahiplenme başarılı olmalı");
    assert!(!repo.claim(&key).unwrap(), "ikinci kez sahiplenilemez");

    // Seviye, kategori ve ay farklıysa bağımsız bir uyarıdır.
    assert!(
        repo.claim(&alert_key("Market", BudgetLevel::Exceeded))
            .unwrap()
    );
    assert!(
        repo.claim(&alert_key("Eğlence", BudgetLevel::Warning))
            .unwrap()
    );
    let other_month = AlertKey {
        month: month("2026-12"),
        ..key.clone()
    };
    assert!(repo.claim(&other_month).unwrap());
}

fn a_released_alert_can_be_claimed_again<R: AlertLog>(repo: &mut R) {
    let key = alert_key("Market", BudgetLevel::Warning);
    assert!(repo.claim(&key).unwrap());

    repo.release(&key).unwrap();
    assert!(repo.claim(&key).unwrap());

    // Olmayan bir kaydı geri bırakmak hata değildir.
    repo.release(&alert_key("Yok", BudgetLevel::Exceeded))
        .unwrap();
}

// [OGREN] `macro_rules!` bildirimsel (declarative) bir makrodur: derleme zamanında kod şablonu
// üretir. Burada her sözleşme fonksiyonu için bir `#[test]` yazmak yerine, depoyu üreten ifadeyi
// (`$make`) alıp hepsini bir kerede üretiyoruz. Test çıktısında `memory::...` ve `sqlite::...`
// adlarıyla ayrı ayrı görünürler. (M00'daki `println!` de bir makrodur.)
macro_rules! repository_contract_tests {
    ($module:ident, $make:expr) => {
        mod $module {
            use super::*;

            #[test]
            fn empty_repository_returns_nothing() {
                super::empty_repository_returns_nothing(&mut $make);
            }
            #[test]
            fn saves_and_reads_back_with_distinct_ids() {
                super::saves_and_reads_back_with_distinct_ids(&mut $make);
            }
            #[test]
            fn importing_same_statement_twice_adds_nothing() {
                super::importing_same_statement_twice_adds_nothing(&mut $make);
            }
            #[test]
            fn two_identical_legitimate_transactions_are_both_kept() {
                super::two_identical_legitimate_transactions_are_both_kept(&mut $make);
            }
            #[test]
            fn already_saved_predicts_what_save_many_skips() {
                super::already_saved_predicts_what_save_many_skips(&mut $make);
            }
            #[test]
            fn overlapping_statements_only_add_the_new_part() {
                super::overlapping_statements_only_add_the_new_part(&mut $make);
            }
            #[test]
            fn finds_by_month_including_boundaries() {
                super::finds_by_month_including_boundaries(&mut $make);
            }
            #[test]
            fn same_day_transactions_keep_insertion_order() {
                super::same_day_transactions_keep_insertion_order(&mut $make);
            }
            #[test]
            fn stores_categories_and_finds_uncategorized() {
                super::stores_categories_and_finds_uncategorized(&mut $make);
            }
            #[test]
            fn preserves_turkish_text_and_extreme_amounts() {
                super::preserves_turkish_text_and_extreme_amounts(&mut $make);
            }
            #[test]
            fn set_category_updates_only_the_category() {
                super::set_category_updates_only_the_category(&mut $make);
            }
            #[test]
            fn set_category_on_missing_id_reports_false_and_changes_nothing() {
                super::set_category_on_missing_id_reports_false_and_changes_nothing(&mut $make);
            }
            #[test]
            fn clear_category_makes_the_transaction_uncategorized_again() {
                super::clear_category_makes_the_transaction_uncategorized_again(&mut $make);
            }
            #[test]
            fn recategorized_transaction_is_not_imported_again() {
                super::recategorized_transaction_is_not_imported_again(&mut $make);
            }
            #[test]
            fn saving_nothing_is_fine() {
                super::saving_nothing_is_fine(&mut $make);
            }
            #[test]
            fn import_service_categorizes_before_saving() {
                super::import_service_categorizes_before_saving(&mut $make);
            }
            #[test]
            fn original_amount_round_trips() {
                super::original_amount_round_trips(&mut $make);
            }
            #[test]
            fn reimport_with_a_different_rate_does_not_duplicate() {
                super::reimport_with_a_different_rate_does_not_duplicate(&mut $make);
            }
            #[test]
            fn same_number_in_another_currency_is_a_different_transaction() {
                super::same_number_in_another_currency_is_a_different_transaction(&mut $make);
            }
            #[test]
            fn rates_are_saved_loaded_and_overwritten() {
                super::rates_are_saved_loaded_and_overwritten(&mut $make);
            }
            #[test]
            fn an_alert_can_be_claimed_only_once() {
                super::an_alert_can_be_claimed_only_once(&mut $make);
            }
            #[test]
            fn a_released_alert_can_be_claimed_again() {
                super::a_released_alert_can_be_claimed_again(&mut $make);
            }
        }
    };
}

repository_contract_tests!(memory, InMemoryRepository::new());
repository_contract_tests!(sqlite, SqliteRepository::open_in_memory().unwrap());
