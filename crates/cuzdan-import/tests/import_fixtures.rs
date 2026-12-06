//! Entegrasyon testleri: gerçek dosyalar (sentetik fixture'lar) + gerçek yapılandırma.
//!
//! Birim testler tek bir fonksiyonu bellekteki metinle sınar; buradakiler zinciri baştan sona
//! sınar: TOML'dan biçim oku → baytları çöz → ayrıştır. Yalnızca `tests/fixtures/` altındaki
//! uydurma veriler kullanılır, `data/` klasörüne asla dokunulmaz.

// Entegrasyon testi dosyasının yardımcı fonksiyonları `#[test]` içinde sayılmaz; clippy.toml'daki
// "testte unwrap serbest" ayarı oraya uzanmaz. Test kodunda panik = test başarısız, sorun yok.
#![allow(clippy::unwrap_used)]

use std::fs;

use chrono::NaiveDate;
use cuzdan_core::money::Money;
use cuzdan_import::error::{ImportError, RowErrorKind};
use cuzdan_import::format::FormatFile;
use cuzdan_import::parser::{ImportReport, StatementInput};
use cuzdan_import::registry::FormatRegistry;

// [OGREN] `tests/` klasöründeki her dosya ayrı bir crate olarak derlenir ve kütüphaneyi
// DIŞARIDAN kullanır: yalnızca `pub` olanları görür, tıpkı gerçek bir kullanıcı gibi.
// Birim testler (`#[cfg(test)] mod tests`) ise özel (private) öğeleri de görebilir.
// [KIYAS] C#'ta ayrı bir test projesinin `InternalsVisibleTo` olmadan yalnızca public API'yi
// görmesine benzer.

/// Depodaki `config/bicimler.toml` ile `format_name` biçimini kurar, fixture'ı okuyup ayrıştırır.
fn import_fixture(file_name: &str, format_name: &str) -> ImportReport {
    let config_text =
        fs::read_to_string(root().join("config/bicimler.toml")).expect("yapılandırma okunur");
    let registry = FormatRegistry::from_format_file(
        FormatFile::from_toml_str(&config_text).expect("yapılandırma geçerli"),
    )
    .expect("biçimler geçerli");
    let parser = registry.by_name(format_name).expect("biçim tanımlı");

    let bytes =
        fs::read(root().join(format!("tests/fixtures/{file_name}"))).expect("fixture okunur");
    parser
        .parse(&StatementInput {
            file_name,
            bytes: &bytes,
        })
        .expect("başlıklar geçerli")
}

#[test]
fn debit_credit_fixture_gives_partial_result_and_error_list() {
    let report = import_fixture("ornek_borc_alacak.csv", "ornek-borc-alacak");

    assert_eq!(report.transactions.len(), 4);
    assert_eq!(report.errors.len(), 2);

    let first = &report.transactions[0];
    assert_eq!(first.description, "MİGROS ATAŞEHİR");
    assert_eq!(first.date, NaiveDate::from_ymd_opt(2026, 11, 3).unwrap());
    assert_eq!(first.amount, Money::from_kurus(-24_580));

    let salary = &report.transactions[1];
    assert_eq!(salary.amount, Money::from_kurus(2_500_000));

    // Hatalar dosyadaki fiziksel satır numaralarını taşır (başlık = 1).
    assert_eq!(report.errors[0].line, 5);
    assert!(matches!(
        report.errors[0].kind,
        RowErrorKind::InvalidDate { .. }
    ));
    assert_eq!(report.errors[1].line, 7);
    assert_eq!(report.errors[1].kind, RowErrorKind::BothDebitAndCredit);
}

#[test]
fn single_amount_fixture_handles_quotes_suffixes_and_bad_amount() {
    let report = import_fixture("ornek_tek_tutar.csv", "ornek-tek-tutar");

    assert_eq!(report.transactions.len(), 5);
    assert_eq!(report.errors.len(), 1);

    // Tırnaklı alan: açıklamanın içindeki virgül sütunu bölmemeli.
    assert_eq!(report.transactions[1].description, "KAFE, TATLI");
    // "-85,50 TL" ve tamsayı "-120" aynı yoldan Money'ye çevrilir.
    assert_eq!(report.transactions[1].amount, Money::from_kurus(-8_550));
    assert_eq!(report.transactions[4].amount, Money::from_kurus(-12_000));

    assert_eq!(report.errors[0].line, 5);
    assert!(matches!(
        report.errors[0].kind,
        RowErrorKind::InvalidAmount(_)
    ));
}

#[test]
fn windows_1254_fixture_decodes_turkish_letters() {
    let report = import_fixture("ornek_windows1254.csv", "ornek-windows1254");

    assert!(report.errors.is_empty());
    let descriptions: Vec<&str> = report
        .transactions
        .iter()
        .map(|t| t.description.as_str())
        .collect();
    assert_eq!(
        descriptions,
        vec![
            "İSTANBUL KART ŞİŞLİ",
            "ÇİĞDEM ÖĞRETMEN ÜCRETİ",
            "ığdır ŞEHİR MARKET"
        ]
    );
}

#[test]
fn windows_1254_fixture_is_rejected_when_read_as_utf8() {
    // Yanlış biçimi seçmek sessizce bozuk metin üretmemeli; açık bir hata vermeli.
    let config_text = fs::read_to_string(root().join("config/bicimler.toml")).unwrap();
    let registry =
        FormatRegistry::from_format_file(FormatFile::from_toml_str(&config_text).unwrap()).unwrap();
    let wrong = registry.by_name("ornek-tek-tutar").unwrap();

    let bytes = fs::read(root().join("tests/fixtures/ornek_windows1254.csv")).unwrap();
    let result = wrong.parse(&StatementInput {
        file_name: "ornek_windows1254.csv",
        bytes: &bytes,
    });
    assert!(matches!(result, Err(ImportError::Decode(_))));
}

// ---- M03: kural motoru + fixture'lar --------------------------------------------------------

use cuzdan_core::demo::sample_transactions;
use cuzdan_core::rules::RuleSet;

/// Depo kökü. Testler `crates/<paket>/` klasöründen çalışır; ortak `config/` ve
/// `tests/fixtures/` ise depo kökünde durur (birden çok crate'in testi aynı veriyi kullanır).
fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Depodaki gerçek `config/kurallar.toml` ile kurulmuş kural kümesi.
fn repository_rules() -> RuleSet {
    let text =
        fs::read_to_string(root().join("config/kurallar.toml")).expect("kural dosyası okunur");
    RuleSet::from_toml_str(&text).expect("kural dosyası geçerli")
}

/// Fixture'ı içe aktarıp kuralları uygular; her işlem için kategori adını (ya da `None`) döndürür.
fn categories_of(file_name: &str, format_name: &str) -> Vec<Option<String>> {
    let mut report = import_fixture(file_name, format_name);
    repository_rules().categorize_all(&mut report.transactions);

    report
        .transactions
        .iter()
        .map(|t| t.category.as_ref().map(|c| c.name().to_string()))
        .collect()
}

fn some(name: &str) -> Option<String> {
    Some(name.to_string())
}

#[test]
fn debit_credit_fixture_gets_expected_categories() {
    assert_eq!(
        categories_of("ornek_borc_alacak.csv", "ornek-borc-alacak"),
        vec![
            some("Market"),
            some("Maaş"),
            some("Abonelikler"),
            some("Market")
        ]
    );
}

#[test]
fn single_amount_fixture_gets_expected_categories() {
    assert_eq!(
        categories_of("ornek_tek_tutar.csv", "ornek-tek-tutar"),
        vec![
            some("Market"),
            some("Yeme-İçme"),
            some("Maaş"),
            some("Sağlık"),
            some("Ulaşım"),
        ]
    );
}

#[test]
fn windows_1254_fixture_leaves_unknown_transaction_uncategorized() {
    // "ÇİĞDEM ÖĞRETMEN ÜCRETİ" hiçbir kurala uymaz; "ığdır ŞEHİR MARKET" noktasız ı'ya rağmen
    // "market" kuralına uyar.
    assert_eq!(
        categories_of("ornek_windows1254.csv", "ornek-windows1254"),
        vec![some("Ulaşım"), None, some("Market")]
    );
}

#[test]
fn rules_reproduce_the_demo_categories() {
    // `demo.rs` kategorileri elle yazılmıştı; gerçek kurallar aynı sonucu üretmeli.
    let rules = repository_rules();

    for transaction in sample_transactions() {
        let by_rules = rules.categorize(&transaction.description);
        match &transaction.category {
            Some(expected) => assert_eq!(
                by_rules,
                Some(expected),
                "{} yanlış kategorilendi",
                transaction.description
            ),
            // Elle kategorisiz bırakılanlardan "BİLİNMEYEN POS" kurallara da uymamalı;
            // "MAAŞ" ise demo'da kategorisizdi ama kural onu "Maaş" yapar.
            None if transaction.description.starts_with("BİLİNMEYEN") => {
                assert_eq!(by_rules, None)
            }
            None => {}
        }
    }
}

#[test]
fn kahveci_sok_goes_to_dining_because_of_priority_not_to_market() {
    // "şok" hem Market'e (`\bsok\b`) hem "kahve" yüzünden Yeme-İçme'ye uyar; öncelik 20 kazanır.
    let rules = repository_rules();
    assert_eq!(
        rules.categorize("KAHVECİ ŞOK").map(|c| c.name()),
        Some("Yeme-İçme")
    );
    assert_eq!(
        rules.categorize("ŞOK MARKET").map(|c| c.name()),
        Some("Market")
    );
}

// ---- M10: yabancı para birimli biçim ---------------------------------------------------------

#[test]
fn usd_format_declares_its_currency_and_reads_cents() {
    let config_text = fs::read_to_string(root().join("config/bicimler.toml")).unwrap();
    let registry =
        FormatRegistry::from_format_file(FormatFile::from_toml_str(&config_text).unwrap()).unwrap();
    // Biçim para birimini bildirir; ayrıştırıcı tutarı HAM (cent) verir, çevirmez.
    assert_eq!(
        registry.by_name("ornek-usd").unwrap().currency(),
        cuzdan_core::currency::Currency::Usd
    );
    assert_eq!(
        registry.by_name("ornek-tek-tutar").unwrap().currency(),
        cuzdan_core::currency::Currency::Try
    );

    let report = import_fixture("ornek_usd.csv", "ornek-usd");
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let cents: Vec<i64> = report
        .transactions
        .iter()
        .map(|t| t.amount.kurus())
        .collect();
    assert_eq!(cents, vec![-1_250, -999, 25_000]);
    // Ayrıştırıcı çevirmez: orijinal tutar henüz yok.
    assert!(report.transactions.iter().all(|t| t.original.is_none()));
}
