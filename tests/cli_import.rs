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
