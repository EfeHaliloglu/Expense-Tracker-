//! Ortak açılış işleri: veritabanını açmak ve yapılandırma dosyalarını (kurallar, biçimler, bütçe)
//! okumak. Hem `cuzdan` komutu hem `walleteria` masaüstü ikilisi kullanır (M18b).
//!
//! Dosyaları okuyup hatayı bağlamıyla (`with_context`) zenginleştirmek burada; dosyaların ANLAMI
//! (TOML'dan kural kümesine) çekirdekte ve `cuzdan-import`'ta.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use cuzdan_core::budget::Budget;
use cuzdan_core::rules::RuleSet;
use cuzdan_import::format::FormatFile;
use cuzdan_import::registry::FormatRegistry;
use cuzdan_store::SqliteRepository;

/// Veritabanını açar; gerekirse klasörünü oluşturur.
pub fn open_repository(db_path: &Path) -> Result<SqliteRepository> {
    if let Some(parent) = db_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("klasör oluşturulamadı: {}", parent.display()))?;
    }

    SqliteRepository::open(db_path)
        .with_context(|| format!("veritabanı açılamadı: {}", db_path.display()))
}

// [OGREN] `impl AsRef<Path>`: "yola dönüştürülebilen herhangi bir şey" demektir; çağıran
// `&str`, `String`, `&Path` ya da `PathBuf` verebilir. Sahiplik de alınmaz. Standart
// kütüphanedeki `fs::read` aynı kalıbı kullanır, bu yüzden tanıdık gelmeli.
// [KIYAS] C#'ta `string path` ile `FileInfo` arasındaki aşırı yüklemelere (overload) benzer;
// Rust'ta tek bir fonksiyon, trait sınırıyla hepsini kabul eder (genel tipler: M04).
/// Biçim dosyasını okuyup tüm biçimlerden bir kayıt defteri kurar.
pub fn load_registry(config_path: impl AsRef<Path>) -> Result<FormatRegistry> {
    let config_path = config_path.as_ref();
    let text = fs::read_to_string(config_path)
        .with_context(|| format!("biçim dosyası okunamadı: {}", config_path.display()))?;

    // `?`: `ConfigError`, `std::error::Error` uyguladığı için otomatik `anyhow::Error` olur.
    Ok(FormatRegistry::from_format_file(
        FormatFile::from_toml_str(&text)?,
    )?)
}

/// Kural dosyasını okuyup doğrular.
pub fn load_rules(rules_path: impl AsRef<Path>) -> Result<RuleSet> {
    let rules_path = rules_path.as_ref();
    let text = fs::read_to_string(rules_path)
        .with_context(|| format!("kural dosyası okunamadı: {}", rules_path.display()))?;

    Ok(RuleSet::from_toml_str(&text)?)
}

/// Arayüz için biçim dosyası isteğe bağlıdır: yoksa boş kayıt defteri (İçe aktar ekranı "biçim
/// tanınamadı" der). Dosya VARSA ama hatalıysa hata verilir (kurallardaki gerekçeyle aynı).
pub fn load_registry_or_empty(formats_path: &Path) -> Result<FormatRegistry> {
    if !formats_path.exists() {
        tracing::info!(path = %formats_path.display(), "biçim dosyası yok, biçimsiz açılıyor");
        return Ok(FormatRegistry::from_format_file(FormatFile {
            formats: Vec::new(),
            excel_formats: Vec::new(),
        })?);
    }
    load_registry(formats_path)
}

/// Arayüz için kural dosyası isteğe bağlıdır: yoksa boş küme (neden "hiçbir kural eşleşmedi" olur).
/// Dosya VARSA ama hatalıysa hata verilir: sessizce boş kümeyle açılmak, kullanıcıya bütün
/// işlemleri "elle atanmış" gibi gösterirdi.
pub fn load_rules_or_default(rules_path: &Path) -> Result<RuleSet> {
    if !rules_path.exists() {
        return Ok(RuleSet::default());
    }
    load_rules(rules_path)
}

/// Bütçe dosyası isteğe bağlıdır: yoksa boş bütçe (özet/bütçe bölümü boş kalır).
pub fn load_budget_or_default(budget_path: &Path) -> Result<Budget> {
    if !budget_path.exists() {
        return Ok(Budget::default());
    }
    let text = fs::read_to_string(budget_path)
        .with_context(|| format!("bütçe dosyası okunamadı: {}", budget_path.display()))?;
    Ok(Budget::from_toml_str(&text)?)
}
