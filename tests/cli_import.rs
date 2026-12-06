//! Uçtan uca CLI testleri: derlenmiş `cuzdan` ikilisini gerçekten çalıştırır.
//!
//! Her test kendi geçici veritabanını kullanır (`--db`), gerçek `data/` klasörüne dokunmaz.

use std::path::Path;
use std::process::{Command, Output};

use tempfile::tempdir;

// [OGREN] `env!("CARGO_BIN_EXE_<ad>")` derleme zamanında, cargo'nun bu paket için ürettiği
// ikilinin yolunu verir. Entegrasyon testleri (`tests/`) ikiliyi bu sayede çalıştırabilir.
fn run(args: &[&str], db: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cuzdan"))
        .args(args)
        .arg("--db")
        .arg(db)
        .output()
        .expect("cuzdan çalıştırılabilir")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn import_args() -> [&'static str; 4] {
    [
        "ice-aktar",
        "tests/fixtures/ornek_borc_alacak.csv",
        "--bicim",
        "ornek-borc-alacak",
    ]
}

#[test]
fn first_import_saves_and_second_import_skips_everything() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("test.db");

    let first = run(&import_args(), &db);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(
        stdout(&first).contains("4 yeni, 0 zaten vardı"),
        "{}",
        stdout(&first)
    );

    let second = run(&import_args(), &db);
    assert!(second.status.success());
    assert!(
        stdout(&second).contains("0 yeni, 4 zaten vardı"),
        "{}",
        stdout(&second)
    );
}

#[test]
fn creates_missing_database_directory() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("alt").join("klasor").join("test.db");

    let output = run(&import_args(), &db);
    assert!(output.status.success());
    assert!(db.exists());
}

#[test]
fn unknown_format_fails_with_nonzero_exit_and_readable_message() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("test.db");

    let output = run(
        &[
            "ice-aktar",
            "tests/fixtures/ornek_tek_tutar.csv",
            "--bicim",
            "yok",
        ],
        &db,
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("'yok' adlı biçim yok"));
    // Başarısız içe aktarma veritabanı oluşturmamalı.
    assert!(!db.exists());
}

// ---- M06: otomatik biçim algılama, Excel ve `bicimler` --------------------------------------

#[test]
fn import_without_format_detects_every_fixture() {
    let cases = [
        ("ornek_borc_alacak.csv", "ornek-borc-alacak"),
        ("ornek_tek_tutar.csv", "ornek-tek-tutar"),
        ("ornek_windows1254.csv", "ornek-windows1254"),
        ("ornek_excel.xlsx", "ornek-excel"),
    ];

    for (file, expected) in cases {
        let dir = tempdir().unwrap();
        let db = dir.path().join("t.db");
        let path = format!("tests/fixtures/{file}");

        let output = Command::new(env!("CARGO_BIN_EXE_cuzdan"))
            .args(["ice-aktar", &path, "--db"])
            .arg(&db)
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&output.stdout);

        assert!(
            output.status.success(),
            "{file}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            out.contains(&format!("Biçim otomatik algılandı: {expected}")),
            "{file}: {out}"
        );
        assert!(out.contains("Kaydedildi"), "{file}: {out}");
    }
}

#[test]
fn excel_import_shows_transactions_and_row_errors() {
    let dir = tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_cuzdan"))
        .args([
            "ice-aktar",
            "tests/fixtures/ornek_excel.xlsx",
            "--bicim",
            "ornek-excel",
            "--db",
        ])
        .arg(dir.path().join("t.db"))
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success());
    assert!(out.contains("MİGROS ATAŞEHİR"), "{out}");
    assert!(
        out.contains("satır 6"),
        "Excel satır numarası bekleniyordu: {out}"
    );
}

#[test]
fn unrecognized_file_fails_with_closest_formats() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("bilinmeyen.csv");
    std::fs::write(&file, "Tarih,Açıklama,Miktar\n2026-11-03,A,1\n").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_cuzdan"))
        .arg("ice-aktar")
        .arg(&file)
        .arg("--db")
        .arg(dir.path().join("t.db"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success());
    assert!(err.contains("tanınamadı"), "{err}");
    assert!(err.contains("En yakın biçimler"), "{err}");
    assert!(
        !dir.path().join("t.db").exists(),
        "başarısız içe aktarma veritabanı oluşturmamalı"
    );
}

#[test]
fn formats_command_lists_csv_and_excel_formats() {
    let output = Command::new(env!("CARGO_BIN_EXE_cuzdan"))
        .arg("bicimler")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success());
    for name in [
        "ornek-borc-alacak",
        "ornek-tek-tutar",
        "ornek-windows1254",
        "ornek-excel",
    ] {
        assert!(out.contains(name), "{name}: {out}");
    }
    assert!(out.contains("CSV") && out.contains("Excel"), "{out}");
}
