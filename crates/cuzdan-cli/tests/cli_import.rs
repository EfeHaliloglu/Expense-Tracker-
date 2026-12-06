//! Uçtan uca CLI testleri: derlenmiş `cuzdan` ikilisini gerçekten çalıştırır.
//!
//! Her test kendi geçici veritabanını kullanır (`--db`), gerçek `data/` klasörüne dokunmaz.

// Entegrasyon testi dosyasının yardımcı fonksiyonları `#[test]` içinde sayılmaz; clippy.toml'daki
// "testte unwrap serbest" ayarı oraya uzanmaz. Test kodunda panik = test başarısız, sorun yok.
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::{Command, Output};

use tempfile::tempdir;

/// `cuzdan` ikilisini depo kökünde çalıştırır: varsayılan `config/...` yolları ve fixture yolları
/// kökten göreli olduğu için (kullanıcı da `cargo run`'ı kökten çalıştırır).
fn cuzdan_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cuzdan"));
    command.current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    command
}

// [OGREN] `env!("CARGO_BIN_EXE_<ad>")` derleme zamanında, cargo'nun bu paket için ürettiği
// ikilinin yolunu verir. Entegrasyon testleri (`tests/`) ikiliyi bu sayede çalıştırabilir.
fn run(args: &[&str], db: &Path) -> Output {
    cuzdan_command()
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

        let output = cuzdan_command()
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
    let output = cuzdan_command()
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

    let output = cuzdan_command()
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
    let output = cuzdan_command().arg("bicimler").output().unwrap();
    let out = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success());
    for name in [
        "ornek-borc-alacak",
        "ornek-tek-tutar",
        "ornek-windows1254",
        "ornek-usd",
        "ornek-excel",
    ] {
        assert!(out.contains(name), "{name}: {out}");
    }
    assert!(out.contains("CSV") && out.contains("Excel"), "{out}");
}

// ---- M07: yapılandırılmış günlük ------------------------------------------------------------

#[test]
fn logs_go_to_stderr_only_when_rust_log_is_set() {
    let dir = tempdir().unwrap();
    let run = |rust_log: Option<&str>| {
        let mut command = cuzdan_command();
        command
            .args(["ice-aktar", "tests/fixtures/ornek_excel.xlsx", "--db"])
            .arg(
                dir.path()
                    .join(format!("{}.db", rust_log.unwrap_or("sessiz"))),
            );
        match rust_log {
            Some(level) => command.env("RUST_LOG", level),
            None => command.env_remove("RUST_LOG"),
        };
        command.output().unwrap()
    };

    let quiet = run(None);
    assert!(quiet.stderr.is_empty(), "varsayılanda günlük sessiz olmalı");

    let verbose = run(Some("info"));
    let stderr = String::from_utf8_lossy(&verbose.stderr);
    assert!(stderr.contains("işlemler kaydedildi"), "{stderr}");
    // Tablo stdout'ta kalır; günlük satırı stdout'u kirletmez.
    assert!(!String::from_utf8_lossy(&verbose.stdout).contains("INFO"));
    // Gizlilik: açıklama gibi ekstre içeriği günlüğe girmez.
    assert!(!stderr.contains("MİGROS"), "{stderr}");
}

// ---- M08: TUI --------------------------------------------------------------------------------

#[test]
fn tui_refuses_to_start_without_an_interactive_terminal() {
    // Test çalıştırıcısı çıktıyı boruya yönlendirir: terminal DEĞİL. TUI ham moda geçmeye
    // çalışıp terminali bozmak yerine anlaşılır bir hata vermeli.
    let dir = tempdir().unwrap();
    let db = dir.path().join("t.db");
    let import = cuzdan_command()
        .args([
            "ice-aktar",
            "tests/fixtures/ornek_borc_alacak.csv",
            "--bicim",
            "ornek-borc-alacak",
            "--db",
        ])
        .arg(&db)
        .output()
        .unwrap();
    assert!(import.status.success());

    let output = cuzdan_command()
        .arg("tui")
        .arg("--db")
        .arg(&db)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success());
    assert!(err.contains("etkileşimli bir terminal gerekir"), "{err}");
    // Terminal kaçış dizisi (alternatif ekran açma) basılmamış olmalı.
    assert!(!String::from_utf8_lossy(&output.stdout).contains('\u{1b}'));
}

#[test]
fn tui_fails_clearly_when_database_is_missing() {
    let dir = tempdir().unwrap();
    let output = cuzdan_command()
        .arg("tui")
        .arg("--db")
        .arg(dir.path().join("yok.db"))
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("veritabanı bulunamadı"));
}
