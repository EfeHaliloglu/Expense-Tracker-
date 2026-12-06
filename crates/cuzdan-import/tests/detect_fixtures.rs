//! Otomatik biçim algılama: depodaki TÜM fixture'lar için doğru biçim seçilmeli (M06 kabul kriteri).

// Entegrasyon testi dosyasının yardımcı fonksiyonları `#[test]` içinde sayılmaz; clippy.toml'daki
// "testte unwrap serbest" ayarı oraya uzanmaz. Test kodunda panik = test başarısız, sorun yok.
#![allow(clippy::unwrap_used)]

use std::fs;

use cuzdan_import::format::FormatFile;
use cuzdan_import::parser::StatementInput;
use cuzdan_import::registry::{DetectError, FormatRegistry};

/// Depo kökü. Testler `crates/<paket>/` klasöründen çalışır; ortak `config/` ve
/// `tests/fixtures/` ise depo kökünde durur (birden çok crate'in testi aynı veriyi kullanır).
fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn registry() -> FormatRegistry {
    let text =
        fs::read_to_string(root().join("config/bicimler.toml")).expect("yapılandırma okunur");
    FormatRegistry::from_format_file(FormatFile::from_toml_str(&text).unwrap()).unwrap()
}

fn detected_name(file_name: &str) -> String {
    let bytes =
        fs::read(root().join(format!("tests/fixtures/{file_name}"))).expect("fixture okunur");
    let input = StatementInput {
        file_name,
        bytes: &bytes,
    };
    registry()
        .detect(&input)
        .unwrap_or_else(|error| panic!("{file_name} algılanamadı: {error}"))
        .name()
        .to_string()
}

#[test]
fn every_fixture_is_detected_as_its_own_format() {
    let expected = [
        ("ornek_borc_alacak.csv", "ornek-borc-alacak"),
        ("ornek_tek_tutar.csv", "ornek-tek-tutar"),
        ("ornek_windows1254.csv", "ornek-windows1254"),
        ("ornek_usd.csv", "ornek-usd"),
        ("ornek_excel.xlsx", "ornek-excel"),
    ];
    for (file, format) in expected {
        assert_eq!(detected_name(file), format, "{file}");
    }
}

#[test]
fn detection_does_not_trust_the_file_extension() {
    // Excel baytları `.csv` adıyla gelse de Excel olarak algılanır.
    let bytes = fs::read(root().join("tests/fixtures/ornek_excel.xlsx")).unwrap();
    let input = StatementInput {
        file_name: "sahte.csv",
        bytes: &bytes,
    };
    assert_eq!(registry().detect(&input).unwrap().name(), "ornek-excel");
}

#[test]
fn detected_parser_reads_the_file_it_was_chosen_for() {
    let bytes = fs::read(root().join("tests/fixtures/ornek_excel.xlsx")).unwrap();
    let input = StatementInput {
        file_name: "ornek_excel.xlsx",
        bytes: &bytes,
    };
    let registry = registry();
    let report = registry.detect(&input).unwrap().parse(&input).unwrap();
    assert_eq!(report.transactions.len(), 4);
}

#[test]
fn unrecognized_file_gives_an_actionable_error() {
    let bytes = "Tarih,Açıklama,Miktar\n2026-11-03,A,1\n".as_bytes();
    let input = StatementInput {
        file_name: "bilinmeyen.csv",
        bytes,
    };
    let registry = registry();
    let error = registry.detect(&input).err().expect("tanınmamalı");

    assert!(matches!(error, DetectError::NoMatch { .. }));
    let message = error.to_string();
    assert!(message.contains("tanınamadı"), "{message}");
    assert!(message.contains("En yakın biçimler"), "{message}");
}
