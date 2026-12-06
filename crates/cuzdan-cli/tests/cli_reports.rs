//! Uçtan uca testler: `rapor`, `butce` ve `islemler` komutları (gerçek ikili + geçici veritabanı).

// Entegrasyon testi dosyasının yardımcı fonksiyonları `#[test]` içinde sayılmaz; clippy.toml'daki
// "testte unwrap serbest" ayarı oraya uzanmaz. Test kodunda panik = test başarısız, sorun yok.
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::{Command, Output};

use tempfile::{TempDir, tempdir};

/// `cuzdan` ikilisini depo kökünde çalıştırır: varsayılan `config/...` yolları ve fixture yolları
/// kökten göreli olduğu için (kullanıcı da `cargo run`'ı kökten çalıştırır).
fn cuzdan_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cuzdan"));
    command.current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    command
}

fn cuzdan(args: &[&str], db: &Path) -> Output {
    cuzdan_command()
        .args(args)
        .arg("--db")
        .arg(db)
        .output()
        .expect("cuzdan çalıştırılabilir")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

/// Üç sentetik fixture'ı aynı veritabanına yükler (hepsi Kasım 2026).
fn database_with_fixtures() -> (TempDir, std::path::PathBuf) {
    let dir = tempdir().unwrap();
    let db = dir.path().join("test.db");

    let imports = [
        ("ornek_borc_alacak.csv", "ornek-borc-alacak"),
        ("ornek_tek_tutar.csv", "ornek-tek-tutar"),
        ("ornek_windows1254.csv", "ornek-windows1254"),
    ];
    for (file, format) in imports {
        let path = format!("tests/fixtures/{file}");
        let output = cuzdan(&["ice-aktar", &path, "--bicim", format], &db);
        assert!(output.status.success(), "{}", text(&output.stderr));
    }

    (dir, db)
}

#[test]
fn report_for_explicit_month_shows_categories_and_totals() {
    let (_dir, db) = database_with_fixtures();

    let output = cuzdan(&["rapor", "--ay", "2026-11"], &db);
    let out = text(&output.stdout);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(out.contains("Aylık rapor: 2026-11"), "{out}");
    // 4 + 5 + 3 = 12 işlem
    assert!(out.contains("İşlem sayısı        : 12"), "{out}");
    assert!(out.contains("Market"), "{out}");
    assert!(out.contains("Sağlık"), "{out}");
    // Önceki ay (Ekim) boş: değişim "yeni".
    assert!(out.contains("yeni"), "{out}");
}

#[test]
fn report_without_month_uses_latest_month_in_database() {
    let (_dir, db) = database_with_fixtures();

    let out = text(&cuzdan(&["rapor"], &db).stdout);
    assert!(out.contains("Aylık rapor: 2026-11"), "{out}");
}

#[test]
fn report_for_empty_month_says_no_expenses() {
    let (_dir, db) = database_with_fixtures();

    let out = text(&cuzdan(&["rapor", "--ay", "2025-01"], &db).stdout);
    assert!(out.contains("Bu ayda gider yok."), "{out}");
}

#[test]
fn budget_shows_status_per_limit() {
    let (_dir, db) = database_with_fixtures();

    let output = cuzdan(&["butce", "--ay", "2026-11"], &db);
    let out = text(&output.stdout);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(out.contains("Bütçe durumu: 2026-11"), "{out}");
    // butce.toml'daki dört kategori de listelenir.
    for name in ["Market", "Yeme-İçme", "Ulaşım", "Eğlence"] {
        assert!(out.contains(name), "{name} yok: {out}");
    }
}

#[test]
fn transactions_can_be_filtered_by_category_ignoring_case() {
    let (_dir, db) = database_with_fixtures();

    let out = text(
        &cuzdan(
            &["islemler", "--kategori", "market", "--ay", "2026-11"],
            &db,
        )
        .stdout,
    );

    assert!(out.contains("MİGROS ATAŞEHİR"), "{out}");
    assert!(out.contains("ŞOK MARKET"), "{out}");
    assert!(!out.contains("NETFLIX"), "{out}");
}

#[test]
fn transactions_without_filters_list_everything() {
    let (_dir, db) = database_with_fixtures();

    let out = text(&cuzdan(&["islemler"], &db).stdout);
    assert!(out.contains("12 işlem"), "{out}");
}

#[test]
fn read_commands_fail_clearly_when_database_is_missing_and_do_not_create_it() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("yok.db");

    for args in [vec!["rapor"], vec!["butce"], vec!["islemler"]] {
        let output = cuzdan(&args, &db);
        assert!(!output.status.success());
        assert!(text(&output.stderr).contains("veritabanı bulunamadı"));
    }
    assert!(!db.exists());
}

#[test]
fn invalid_month_argument_is_rejected_with_a_helpful_message() {
    let dir = tempdir().unwrap();
    let output = cuzdan(&["rapor", "--ay", "2026-13"], &dir.path().join("x.db"));

    assert!(!output.status.success());
    assert!(text(&output.stderr).contains("geçersiz ay"));
}
