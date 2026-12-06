//! Çoklu para birimi uçtan uca: kur indirme (yerel sahte sunucu), yabancı para ekstresi içe aktarma.
//!
//! Gerçek TCMB'ye ASLA bağlanılmaz: küçük bir `std` TCP sunucusu `tests/fixtures/tcmb_bulletin.xml`
//! dosyasını (sentetik) sunar ve `kur guncelle --adres` oraya yönlendirilir.

#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};
use std::thread;

use tempfile::tempdir;

fn cuzdan_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cuzdan"));
    command.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

/// Sentetik TCMB bültenini sunan geçici bir sunucu başlatır; adresini döndürür.
/// Sunucu iş parçacığı test süreciyle birlikte ölür (ayrıca kapatmaya gerek yok).
fn spawn_fake_tcmb() -> String {
    let body = include_str!("../../../tests/fixtures/tcmb_bulletin.xml");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();

    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            // İsteğin başlıklarını oku (içeriğini umursamıyoruz) ve sabit yanıt ver.
            let mut buffer = [0u8; 2048];
            let _ = stream.read(&mut buffer);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/xml; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });

    format!("http://{address}/kurlar/today.xml")
}

fn run(args: &[&str], db: &Path) -> Output {
    cuzdan_command()
        .args(args)
        .arg("--db")
        .arg(db)
        .output()
        .unwrap()
}

#[test]
fn rates_can_be_downloaded_and_listed() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("kur.db");
    let url = spawn_fake_tcmb();

    let update = run(&["kur", "guncelle", "--adres", &url], &db);
    let out = text(&update.stdout);
    assert!(update.status.success(), "{}", text(&update.stderr));
    assert!(out.contains("3 kur kaydedildi"), "{out}");
    assert!(out.contains("USD") && out.contains("34,1856"), "{out}");

    let show = run(&["kur", "goster"], &db);
    let out = text(&show.stdout);
    assert!(show.status.success());
    assert!(out.contains("USD") && out.contains("34,1856"), "{out}");
    assert!(out.contains("EUR") && out.contains("37,0425"), "{out}");
    assert!(out.contains("03.11.2026"), "{out}");
}

#[test]
fn rates_update_reports_a_clear_error_when_the_server_is_unreachable() {
    let dir = tempdir().unwrap();
    // Hiçbir şeyin dinlemediği port: bağlantı reddedilir; yeniden denemeler hızlı bitmeli.
    let output = cuzdan_command()
        .args([
            "kur",
            "guncelle",
            "--adres",
            "http://127.0.0.1:1/today.xml",
            "--deneme",
            "1",
            "--db",
        ])
        .arg(dir.path().join("x.db"))
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(
        text(&output.stderr).contains("kurlar indirilemedi"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn foreign_currency_statement_needs_rates_first() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("usd.db");

    let output = run(&["ice-aktar", "tests/fixtures/ornek_usd.csv"], &db);
    assert!(!output.status.success());
    let err = text(&output.stderr);
    assert!(
        err.contains("kur") && err.contains("cuzdan kur guncelle"),
        "{err}"
    );

    // Hiçbir işlem yarım yazılmadı.
    let list = run(&["islemler"], &db);
    assert!(
        !text(&list.stdout).contains("AMAZON"),
        "{}",
        text(&list.stdout)
    );
}

#[test]
fn foreign_currency_statement_is_converted_with_the_transaction_day_rate() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("usd.db");
    let url = spawn_fake_tcmb();
    assert!(
        run(&["kur", "guncelle", "--adres", &url], &db)
            .status
            .success()
    );

    // Biçim başlıktan otomatik algılanır (ornek-usd).
    let import = run(&["ice-aktar", "tests/fixtures/ornek_usd.csv"], &db);
    let out = text(&import.stdout);
    assert!(import.status.success(), "{}", text(&import.stderr));
    assert!(out.contains("ornek-usd"), "{out}");
    assert!(out.contains("3 yeni, 0 zaten vardı"), "{out}");

    // 12,50 USD × 34,1856 = 427,32 TL; orijinal tutar parantez içinde görünür.
    let list = text(&run(&["islemler"], &db).stdout);
    assert!(list.contains("-427,32 ₺ (-12,50 USD)"), "{list}");
    assert!(list.contains("-341,51 ₺ (-9,99 USD)"), "{list}");
    assert!(list.contains("8.546,40 ₺ (250,00 USD)"), "{list}");

    // Raporlar TL karşılığı üzerinden çalışır: gider = 427,32 + 341,51 = 768,83.
    let report = text(&run(&["rapor", "--ay", "2026-11"], &db).stdout);
    assert!(report.contains("768,83"), "{report}");

    // Aynı ekstreyi yeniden yüklemek çift kayıt üretmez.
    let again = text(&run(&["ice-aktar", "tests/fixtures/ornek_usd.csv"], &db).stdout);
    assert!(again.contains("0 yeni, 3 zaten vardı"), "{again}");
}

#[test]
fn service_runs_without_telegram_and_can_be_stopped() {
    // `servis` Ctrl+C bekler; testte süreci başlatıp ilk satırları görüp öldürüyoruz.
    let dir = tempdir().unwrap();
    let mut child = cuzdan_command()
        .arg("servis")
        .arg("--db")
        .arg(dir.path().join("servis.db"))
        .env_remove("CUZDAN_TELEGRAM_TOKEN")
        .env_remove("CUZDAN_TELEGRAM_CHAT_ID")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();

    // Başlangıç mesajlarının stderr'e yazılmasını bekle (ilk satırlar).
    let mut stderr = child.stderr.take().unwrap();
    let mut seen = String::new();
    let mut buffer = [0u8; 512];
    while !seen.contains("Servis çalışıyor") {
        let read = stderr.read(&mut buffer).unwrap();
        assert!(read > 0, "servis erken kapandı: {seen}");
        seen.push_str(&String::from_utf8_lossy(&buffer[..read]));
    }
    assert!(seen.contains("Telegram ayarlı değil"), "{seen}");

    child.kill().unwrap();
    child.wait().unwrap();
}
