//! `cuzdan api` komutunun uçtan uca testleri: gerçek ikili, gerçek TCP bağlantısı.
//!
//! Router'ın kendisi `cuzdan-api/tests/api.rs` içinde `oneshot` ile sınanır; burada yalnızca
//! komutun KENDİSİNİ sınıyoruz: anahtar ortam değişkeni, port açma ve kapanış.

#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tempfile::tempdir;

fn cuzdan_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cuzdan"));
    command.current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    command
}

/// İşletim sisteminden boş bir port ister (0 = "sen seç"), sonra bırakır.
fn free_address() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap()
}

/// Bağımlılık eklememek için elle yazılmış minimal HTTP/1.1 istemcisi. `(durum kodu, gövde)` döner.
fn http_get(address: SocketAddr, path: &str, api_key: Option<&str>) -> Option<(u16, String)> {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(300)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;

    let key_header = api_key
        .map(|key| format!("x-api-key: {key}\r\n"))
        .unwrap_or_default();
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n{key_header}Connection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;

    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;

    let status = response.split_whitespace().nth(1)?.parse().ok()?;
    let body = response.split_once("\r\n\r\n")?.1.to_string();
    Some((status, body))
}

/// Süreç ne olursa olsun (test paniklese bile) öldürülsün diye `Drop` ile korunur.
struct ServerProcess(Child);

impl Drop for ServerProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_until_ready(address: SocketAddr) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if http_get(address, "/saglik", None).is_some() {
            return;
        }
        sleep(Duration::from_millis(100));
    }
    panic!("sunucu 20 saniyede hazır olmadı");
}

#[test]
fn api_refuses_to_start_without_an_api_key() {
    let dir = tempdir().unwrap();
    let output = cuzdan_command()
        .arg("api")
        .arg("--db")
        .arg(dir.path().join("t.db"))
        .env_remove("CUZDAN_API_KEY")
        .output()
        .unwrap();

    assert!(!output.status.success());
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("CUZDAN_API_KEY"), "{err}");
}

#[test]
fn api_refuses_a_blank_api_key() {
    let dir = tempdir().unwrap();
    let output = cuzdan_command()
        .arg("api")
        .arg("--db")
        .arg(dir.path().join("t.db"))
        .env("CUZDAN_API_KEY", "   ")
        .output()
        .unwrap();
    assert!(!output.status.success());
}

#[test]
fn api_serves_real_http_requests() {
    let dir = tempdir().unwrap();
    let address = free_address();

    let child = cuzdan_command()
        .arg("api")
        .arg("--db")
        .arg(dir.path().join("api.db"))
        .arg("--adres")
        .arg(address.to_string())
        .env("CUZDAN_API_KEY", "uctan-uca")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _server = ServerProcess(child);
    wait_until_ready(address);

    // Sağlık denetimi anahtarsız açık.
    let (status, body) = http_get(address, "/saglik", None).unwrap();
    assert_eq!(status, 200);
    assert!(body.contains("\"durum\":\"ok\""), "{body}");

    // Korumalı uç nokta: anahtarsız 401, doğru anahtarla 200.
    assert_eq!(http_get(address, "/islemler", None).unwrap().0, 401);
    assert_eq!(
        http_get(address, "/islemler", Some("yanlis")).unwrap().0,
        401
    );
    let (status, body) = http_get(address, "/islemler", Some("uctan-uca")).unwrap();
    assert_eq!(status, 200);
    assert!(body.contains("\"toplam\":0"), "{body}");
}
