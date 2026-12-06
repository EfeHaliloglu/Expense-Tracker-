//! Entegrasyon testleri: gerçek dosyalar (sentetik fixture'lar) + gerçek yapılandırma.
//!
//! Birim testler tek bir fonksiyonu bellekteki metinle sınar; buradakiler zinciri baştan sona
//! sınar: TOML'dan biçim oku → baytları çöz → ayrıştır. Yalnızca `tests/fixtures/` altındaki
//! uydurma veriler kullanılır, `data/` klasörüne asla dokunulmaz.

use std::fs;

use chrono::NaiveDate;
use cuzdan::error::RowErrorKind;
use cuzdan::format::FormatFile;
use cuzdan::money::Money;
use cuzdan::parser::{ConfigurableCsvParser, ImportReport, StatementParser};

// [OGREN] `tests/` klasöründeki her dosya ayrı bir crate olarak derlenir ve kütüphaneyi
// DIŞARIDAN kullanır: yalnızca `pub` olanları görür, tıpkı gerçek bir kullanıcı gibi.
// Birim testler (`#[cfg(test)] mod tests`) ise özel (private) öğeleri de görebilir.
// [KIYAS] C#'ta ayrı bir test projesinin `InternalsVisibleTo` olmadan yalnızca public API'yi
// görmesine benzer.

/// Depodaki `config/bicimler.toml` ile `format_name` biçimini kurar, fixture'ı okuyup ayrıştırır.
fn import_fixture(file_name: &str, format_name: &str) -> ImportReport {
    let config_text = fs::read_to_string("config/bicimler.toml").expect("yapılandırma okunur");
    let format = FormatFile::from_toml_str(&config_text)
        .expect("yapılandırma geçerli")
        .into_format(format_name)
        .expect("biçim tanımlı");

    let bytes = fs::read(format!("tests/fixtures/{file_name}")).expect("fixture okunur");
    let content = format.encoding.decode(&bytes).expect("kodlama doğru");

    ConfigurableCsvParser::new(format)
        .expect("parser kurulur")
        .parse_statement(&content)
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
    let config_text = fs::read_to_string("config/bicimler.toml").unwrap();
    let wrong = FormatFile::from_toml_str(&config_text)
        .unwrap()
        .into_format("ornek-tek-tutar")
        .unwrap();

    let bytes = fs::read("tests/fixtures/ornek_windows1254.csv").unwrap();
    assert!(wrong.encoding.decode(&bytes).is_err());
}
