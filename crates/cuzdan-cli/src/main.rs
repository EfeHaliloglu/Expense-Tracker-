//! Walleteria'nın giriş noktası (entry point).
//!
//! Komut satırı kabuğu: `--version`, `merhaba`, `demo` ve `ice-aktar`.
//! Dosya okuma ve ekrana yazma burada yapılır (IO katmanı); asıl iş mantığı kütüphane
//! modüllerindedir ve dosya bilmez.

mod paths;
mod render;

use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

// [OGREN] `anyhow`, uygulama (binary) katmanı için "her hatayı tek tipte topla" aracıdır:
// `anyhow::Result<T>`, `Result<T, anyhow::Error>` demektir ve `std::error::Error` uygulayan
// HER hata `?` ile otomatik olarak ona dönüşür. Kütüphane (`error.rs` dosyaları) ise çağıranın
// hataya göre karar verebilmesi için `thiserror` ile TİPLİ enum'lar sunar. Kural: kütüphane
// "ne olduğunu" söyler, uygulama "kullanıcıya ne gösterileceğine" karar verir.
// [KIYAS] C#'ta kütüphane özel exception tipleri fırlatır, `Main` ise en dışta
// `catch (Exception)` ile hepsini yakalayıp yazdırır; `anyhow` o son katmanın karşılığıdır.
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use cuzdan_core::budget::Budget;
use cuzdan_core::currency::{Currency, convert_statement};
use cuzdan_core::demo::sample_transactions;
use cuzdan_core::month::YearMonth;
use cuzdan_core::report::{build_report, latest_month, with_category};
use cuzdan_core::repository::{RateStore, SaveSummary, TransactionRepository, import_transactions};
use cuzdan_core::rules::RuleSet;
use cuzdan_core::summary::{expense_by_category, top_expenses, total_expense, total_income};
use cuzdan_core::transaction::Transaction;
use cuzdan_import::format::FormatFile;
use cuzdan_import::parser::{ImportReport, StatementInput, StatementParser};
use cuzdan_import::registry::FormatRegistry;
use cuzdan_store::SqliteRepository;
use cuzdan_worker::notify::{TELEGRAM_CHAT_VAR, TELEGRAM_TOKEN_VAR};
use cuzdan_worker::tcmb::TCMB_TODAY_URL;
use cuzdan_worker::{AnyNotifier, LogNotifier, ServiceConfig, TcmbClient, TelegramNotifier};
use render::{
    amount_text, render_budget, render_formats, render_rates, render_report, render_transactions,
};
use std::time::Duration;

// [OGREN] `#[derive(...)]` bir derive makrosudur (macro): derleyici, tip tanımına bakıp
// onun yerine trait implementasyonu kodunu üretir. Burada `Parser` derive'ı, bu struct'tan
// bir komut satırı ayrıştırıcısı üretir. Makrolar derleme zamanında çalışır; çalışma
// zamanında yansıma (reflection) yoktur. Ayrıntı: docs/ogrenme/M00-kurulum.md
// [KIYAS] C#'ta System.CommandLine'daki attribute'lara benzer; fark, Rust'ta bu
// "attribute"ların gerçekten kod üretmesi ve her şeyin derleme zamanında çözülmesi.
/// Walleteria: banka ekstresi takip uygulaması.
#[derive(Parser)]
#[command(
    name = "cuzdan",
    version,
    about = "Walleteria: banka ekstrelerini analiz eden öğrenme projesi"
)]
struct Cli {
    /// SQLite veritabanı dosyası. Yoksa oluşturulur (klasörüyle birlikte).
    #[arg(long, global = true, default_value_os_t = paths::database_file())]
    db: PathBuf,

    #[command(subcommand)]
    command: Command,
}

// [TASARIM] Alt komutlar bir enum'dur: "şu komutlardan tam olarak biri" ifadesi enum'un
// doğal anlamıdır. Yeni komut eklenince `match` derleyici tarafından tüm durumları
// ele almaya zorlanır (bkz. `main`).
/// Kullanılabilir alt komutlar.
#[derive(Subcommand)]
enum Command {
    /// Selam verir; kurulumun çalıştığını doğrular.
    Merhaba,
    /// Örnek işlemler üzerinden toplam gider, kategori toplamları ve en büyük harcamaları gösterir.
    Demo,
    /// Bir ayın harcama raporunu gösterir: kategori toplamları, önceki aya göre değişim, en büyük harcamalar.
    Rapor {
        /// Ay (YYYY-AA, ör. 2026-11). Verilmezse veritabanındaki en son ay.
        #[arg(long = "ay")]
        month: Option<YearMonth>,
    },
    /// Kategori limitlerine göre bütçe durumunu gösterir (%80 sarı, %100 kırmızı).
    Butce {
        /// Ay (YYYY-AA). Verilmezse veritabanındaki en son ay.
        #[arg(long = "ay")]
        month: Option<YearMonth>,
        /// Limitlerin bulunduğu TOML dosyası.
        #[arg(long = "ayarlar", default_value_os_t = paths::config_file("butce.toml"))]
        budget: PathBuf,
    },
    /// Etkileşimli terminal arayüzünü açar: özet, işlem listesi, kategorisizler ve elle kategori atama.
    Tui {
        /// Yeni kuralların ekleneceği kural dosyası.
        #[arg(long = "kurallar", default_value_os_t = paths::config_file("kurallar.toml"))]
        rules: PathBuf,
        /// Özet ekranında gösterilecek bütçe limitleri (dosya yoksa bütçe gösterilmez).
        #[arg(long = "butce", default_value_os_t = paths::config_file("butce.toml"))]
        budget: PathBuf,
    },
    /// Masaüstü arayüzünü açar. Veritabanı yoksa oluşturulur ve ilk açılış ekranı gösterilir.
    Gui {
        /// Bütçe limitleri. Bütçe ekranı limitleri bu dosyaya yazar (yoksa oluşturur, yorumları korur).
        #[arg(long = "butce", default_value_os_t = paths::config_file("butce.toml"))]
        budget: PathBuf,
        /// İşlemler ekranında "kategorinin nedeni" için kural dosyası (yoksa neden gösterilmez).
        #[arg(long = "kurallar", default_value_os_t = paths::config_file("kurallar.toml"))]
        rules: PathBuf,
        /// İçe aktar ekranının biçim tanımları (dosya yoksa hiçbir biçim tanınmaz).
        #[arg(long = "ayarlar", default_value_os_t = paths::config_file("bicimler.toml"))]
        config: PathBuf,
        /// Kurların indirileceği adres (varsayılan: TCMB today.xml).
        #[arg(long = "kur-adresi", default_value = TCMB_TODAY_URL)]
        rates_url: String,
        /// Arayüz ayarları (tema). Ayarlar ekranı bu dosyaya yazar (yoksa oluşturur).
        #[arg(long = "arayuz", default_value_os_t = paths::config_file("arayuz.toml"))]
        interface: PathBuf,
    },
    /// HTTP API sunucusunu başlatır (JSON). Anahtar `CUZDAN_API_KEY` ortam değişkeninden okunur.
    Api {
        /// Dinlenecek adres. Varsayılan yalnızca bu makineden erişilebilir (127.0.0.1).
        #[arg(long = "adres", default_value = "127.0.0.1:3000")]
        address: SocketAddr,
        /// Biçim tanımlarının bulunduğu TOML dosyası.
        #[arg(long = "ayarlar", default_value_os_t = paths::config_file("bicimler.toml"))]
        config: PathBuf,
        /// Kategori kurallarının bulunduğu TOML dosyası.
        #[arg(long = "kurallar", default_value_os_t = paths::config_file("kurallar.toml"))]
        rules: PathBuf,
        /// Bütçe limitleri (dosya yoksa bütçe boş döner).
        #[arg(long = "butce", default_value_os_t = paths::config_file("butce.toml"))]
        budget: PathBuf,
    },
    /// Döviz kurları: TCMB'den günlük kurları indirir ya da kayıtlı kurları gösterir.
    Kur {
        #[command(subcommand)]
        action: RateAction,
    },
    /// Arka plan servisi: kurları günlük yeniler, bütçeyi denetler, aşımda bildirim gönderir.
    /// Telegram için `CUZDAN_TELEGRAM_TOKEN` ve `CUZDAN_TELEGRAM_CHAT_ID` ortam değişkenleri gerekir;
    /// yoksa uyarılar yalnızca günlüğe yazılır. Ctrl+C ile düzgün kapanır.
    Servis {
        /// Bütçe limitleri.
        #[arg(long = "butce", default_value_os_t = paths::config_file("butce.toml"))]
        budget: PathBuf,
        /// Kurların kaç saatte bir yenileneceği.
        #[arg(long = "kur-saat", default_value_t = 24)]
        rates_hours: u64,
        /// Bütçenin kaç dakikada bir denetleneceği.
        #[arg(long = "butce-dakika", default_value_t = 60)]
        budget_minutes: u64,
    },
    /// Tanımlı ekstre biçimlerini (CSV ve Excel) listeler.
    Bicimler {
        /// Biçim tanımlarının bulunduğu TOML dosyası.
        #[arg(long = "ayarlar", default_value_os_t = paths::config_file("bicimler.toml"))]
        config: PathBuf,
    },
    /// Kayıtlı işlemleri listeler; kategoriye ve aya göre süzülebilir.
    Islemler {
        /// Yalnızca bu kategorideki işlemler (harf büyüklüğü önemsiz: `market`, `Market`).
        #[arg(long = "kategori")]
        category: Option<String>,
        /// Yalnızca bu ay (YYYY-AA).
        #[arg(long = "ay")]
        month: Option<YearMonth>,
    },
    /// Bir banka ekstresini okuyup kategorileyerek tablo olarak gösterir. Henüz kayıt yapmaz.
    IceAktar {
        /// Ekstre dosyasının yolu.
        file: PathBuf,
        /// `config/bicimler.toml` içindeki biçim adı (ör. `ornek-borc-alacak`).
        /// Verilmezse dosyanın başlığına bakılarak otomatik algılanır.
        #[arg(long = "bicim")]
        format: Option<String>,
        /// Biçim tanımlarının bulunduğu TOML dosyası.
        #[arg(long = "ayarlar", default_value_os_t = paths::config_file("bicimler.toml"))]
        config: PathBuf,
        /// Kategori kurallarının bulunduğu TOML dosyası.
        #[arg(long = "kurallar", default_value_os_t = paths::config_file("kurallar.toml"))]
        rules: PathBuf,
    },
}

/// `kur` alt komutları.
#[derive(Subcommand)]
enum RateAction {
    /// TCMB'nin günlük kurlarını indirip veritabanına yazar.
    Guncelle {
        /// Kur dosyasının adresi (varsayılan: TCMB today.xml). Test ve yansılar için değiştirilebilir.
        #[arg(long = "adres", default_value = TCMB_TODAY_URL)]
        url: String,
        /// Geçici ağ hatalarında en çok kaç kez denenecek (1 = yeniden deneme yok).
        #[arg(long = "deneme", default_value_t = 4)]
        attempts: u32,
    },
    /// Veritabanındaki en son kurları gösterir.
    Goster,
}

// [OGREN] `main` de `Result` dönebilir. `Err` dönerse program hatayı `Error: ...` olarak
// stderr'e yazar ve sıfırdan farklı bir çıkış koduyla biter; elle `process::exit` gerekmez.
fn main() -> Result<()> {
    init_logging();
    let cli = Cli::parse();

    // [OGREN] `match` kapsamlı (exhaustive) olmak zorundadır: enum'a yeni bir varyant
    // eklersen ve burada işlemezsen kod derlenmez.
    match cli.command {
        // [OGREN] `println!` fonksiyon değil makrodur; `!` bunu belirtir. Makrolar
        // değişken sayıda argüman alabilir, format dizesini derleme zamanında denetler.
        Command::Merhaba => println!("Merhaba! Walleteria kurulumu çalışıyor."),
        Command::Demo => run_demo(),
        Command::IceAktar {
            file,
            format,
            config,
            rules,
        } => run_import(&file, format.as_deref(), &config, &rules, &cli.db)?,
        Command::Bicimler { config } => run_formats(&config)?,
        Command::Tui { rules, budget } => run_tui(&cli.db, &rules, &budget)?,
        Command::Gui {
            budget,
            rules,
            config,
            rates_url,
            interface,
        } => run_gui(
            GuiPaths {
                database: cli.db,
                budget,
                rules,
                formats: config,
                interface,
            },
            rates_url,
        )?,
        Command::Api {
            address,
            config,
            rules,
            budget,
        } => run_api(&cli.db, address, &config, &rules, &budget)?,
        Command::Kur { action } => run_rates(&cli.db, action)?,
        Command::Servis {
            budget,
            rates_hours,
            budget_minutes,
        } => run_service(&cli.db, &budget, rates_hours, budget_minutes)?,
        Command::Rapor { month } => run_report(&cli.db, month)?,
        Command::Butce { month, budget } => run_budget(&cli.db, month, &budget)?,
        Command::Islemler { category, month } => {
            run_transactions(&cli.db, category.as_deref(), month)?
        }
    }

    Ok(())
}

/// Örnek işlemleri özetleyip terminale yazar.
fn run_demo() {
    // [OGREN] `transactions` listesinin sahibi bu fonksiyondur. Aşağıdaki üç hesaplama
    // `&transactions` ile yalnızca ödünç alır, bu yüzden hepsi aynı listeyi arka arkaya
    // kullanabilir. `total_expense(transactions)` yazsaydık liste ilk çağrıda taşınır (move)
    // ve sonraki satırlar derlenmezdi (bkz. docs/ogrenme/M01).
    let transactions: Vec<Transaction> = sample_transactions();

    println!("Örnek işlem sayısı: {}", transactions.len());
    println!("Toplam gider: {}", total_expense(&transactions));

    println!(
        "
Kategori başına gider:"
    );
    for (category, total) in expense_by_category(&transactions) {
        println!("  {category:<14} {total:>14}");
    }

    println!(
        "
En büyük 5 harcama:"
    );
    for t in top_expenses(&transactions, 5) {
        println!("  {}  {:<22} {:>14}", t.date, t.description, t.amount);
    }
}

/// Ekstreyi okur, ayrıştırır, tabloyu ve özeti yazar.
fn run_import(
    file: &Path,
    format_name: Option<&str>,
    config_path: &Path,
    rules_path: &Path,
    db_path: &Path,
) -> Result<()> {
    let registry = load_registry(config_path)?;
    let rules = load_rules(rules_path)?;

    // `fs::read` baytları verir; kodlamayı çözmek ya da Excel'i açmak artık parser'ın işi
    // (CSV'nin kodlaması biçime, Excel'in yapısı dosyaya bağlı).
    let bytes = fs::read(file).with_context(|| format!("ekstre okunamadı: {}", file.display()))?;
    let file_name = file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let input = StatementInput {
        file_name,
        bytes: &bytes,
    };

    // `--bicim` verildiyse ada göre, verilmediyse içeriğe göre seç.
    let parser: &dyn StatementParser = match format_name {
        Some(name) => registry.by_name(name)?,
        None => {
            let detected = registry.detect(&input)?;
            println!("Biçim otomatik algılandı: {}", detected.name());
            detected
        }
    };
    let mut report = parser.parse(&input)?;

    // Veritabanı, yabancı para çevirisi için kurlar gerektiğinden artık BAŞTA açılır.
    let mut repo = open_repository(db_path)?;

    // [TASARIM] Yabancı para birimli ekstre işlem günü kuruyla TL'ye çevrilir; kur yoksa HİÇBİR
    // işlem kaydedilmez (yarım içe aktarma olmaz) ve hata `cuzdan kur guncelle`yi önerir.
    if parser.currency() != Currency::Try {
        let rates = repo.load_rates()?;
        report.transactions = convert_statement(report.transactions, parser.currency(), &rates)?;
    }
    tracing::info!(
        format = parser.name(),
        transactions = report.transactions.len(),
        row_errors = report.errors.len(),
        "ekstre okundu"
    );

    // [OGREN] `&mut report.transactions`: listeyi değiştirilebilir ödünç veriyoruz; çağrı
    // bitince ödünç de biter ve `report`'u yine okuyabiliriz (`print_report(&report)`).
    // `report` değişkeninin `let mut` olması bunun için şart.
    rules.categorize_all(&mut report.transactions);

    print_report(&report);

    // Tabloyu gösterdikten SONRA kaydederiz: kullanıcı neyin kaydedildiğini görsün.
    // Kuralları yeniden uygulamak zararsızdır (`categorize_all` yalnızca boş olanları doldurur).
    let saved = import_transactions(&mut repo, &rules, report.transactions)?;
    print_save_summary(saved, db_path);

    Ok(())
}

/// Var olan bir veritabanını okumak için açar. Dosya yoksa OLUŞTURMAZ: yanlış `--db` yolu
/// sessizce boş bir veritabanı yaratmasın.
fn open_existing_repository(db_path: &Path) -> Result<SqliteRepository> {
    anyhow::ensure!(
        db_path.exists(),
        "veritabanı bulunamadı: {} (önce `cuzdan ice-aktar` ile bir ekstre yükleyin)",
        db_path.display()
    );
    SqliteRepository::open(db_path)
        .with_context(|| format!("veritabanı açılamadı: {}", db_path.display()))
}

/// `--ay` verilmişse onu, verilmemişse veritabanındaki en son ayı seçer.
fn resolve_month<R: TransactionRepository>(
    repo: &R,
    requested: Option<YearMonth>,
) -> Result<YearMonth> {
    match requested {
        Some(month) => Ok(month),
        None => latest_month(repo)?.context(
            "veritabanında hiç işlem yok; önce `cuzdan ice-aktar` ile bir ekstre yükleyin",
        ),
    }
}

fn run_report(db_path: &Path, requested: Option<YearMonth>) -> Result<()> {
    let repo = open_existing_repository(db_path)?;
    let month = resolve_month(&repo, requested)?;
    let report = build_report(&repo, month)?;

    print!("{}", render_report(&report));
    Ok(())
}

fn run_budget(db_path: &Path, requested: Option<YearMonth>, budget_path: &Path) -> Result<()> {
    let text = fs::read_to_string(budget_path)
        .with_context(|| format!("bütçe dosyası okunamadı: {}", budget_path.display()))?;
    let budget = Budget::from_toml_str(&text)?;

    let repo = open_existing_repository(db_path)?;
    let month = resolve_month(&repo, requested)?;
    let report = build_report(&repo, month)?;

    print!("{}", render_budget(month, &budget.evaluate(&report)));
    Ok(())
}

fn run_transactions(
    db_path: &Path,
    category: Option<&str>,
    month: Option<YearMonth>,
) -> Result<()> {
    let repo = open_existing_repository(db_path)?;

    let transactions = match month {
        Some(month) => repo.find_by_month(month)?,
        None => repo.find_all()?,
    };

    // [OGREN] İki farklı yineleyici tipi (`with_category(..)` ve `.iter()`) aynı değişkene
    // atanamaz; ikisini de `Vec<&Transaction>`'a toplayarak ortak bir tipe indiriyoruz.
    // (Alternatif: `Box<dyn Iterator>`, M06'daki `dyn` konusu.)
    let selected: Vec<&Transaction> = match category {
        Some(wanted) => with_category(&transactions, wanted).collect(),
        None => transactions.iter().collect(),
    };

    print!("{}", render_transactions(&selected));
    Ok(())
}

// [OGREN] `tracing`'in iki yarısı: kütüphane crate'leri olayları ÜRETİR (`tracing::info!`),
// ikili crate onları nasıl göstereceğine karar verir (abone, subscriber). Burada abone, `RUST_LOG`
// ortam değişkenindeki süzgece göre stderr'e yazar. Varsayılan `warn`: günlük kullanımda ekran
// sessiz kalır. Dene: `RUST_LOG=debug cargo run -- ice-aktar ekstre.xlsx`
// [DIKKAT] stderr'e yazıyoruz, stdout'a değil: tablolar stdout'ta, günlük stderr'de kalsın ki
// `cuzdan rapor > rapor.txt` günlük satırlarıyla kirlenmesin.
/// `RUST_LOG` ile ayarlanan yapılandırılmış günlüğü başlatır.
fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();
}

/// Veritabanını açar; gerekirse klasörünü oluşturur.
fn open_repository(db_path: &Path) -> Result<SqliteRepository> {
    if let Some(parent) = db_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("klasör oluşturulamadı: {}", parent.display()))?;
    }

    SqliteRepository::open(db_path)
        .with_context(|| format!("veritabanı açılamadı: {}", db_path.display()))
}

fn print_save_summary(saved: SaveSummary, db_path: &Path) {
    println!(
        "
Kaydedildi ({}): {} yeni, {} zaten vardı",
        db_path.display(),
        saved.inserted,
        saved.skipped
    );
}

// [OGREN] `impl AsRef<Path>`: "yola dönüştürülebilen herhangi bir şey" demektir; çağıran
// `&str`, `String`, `&Path` ya da `PathBuf` verebilir. Sahiplik de alınmaz. Standart
// kütüphanedeki `fs::read` aynı kalıbı kullanır, bu yüzden tanıdık gelmeli.
// [KIYAS] C#'ta `string path` ile `FileInfo` arasındaki aşırı yüklemelere (overload) benzer;
// Rust'ta tek bir fonksiyon, trait sınırıyla hepsini kabul eder (genel tipler: M04).
/// Biçim dosyasını okuyup tüm biçimlerden bir kayıt defteri kurar.
fn load_registry(config_path: impl AsRef<Path>) -> Result<FormatRegistry> {
    let config_path = config_path.as_ref();
    let text = fs::read_to_string(config_path)
        .with_context(|| format!("biçim dosyası okunamadı: {}", config_path.display()))?;

    // `?`: `ConfigError`, `std::error::Error` uyguladığı için otomatik `anyhow::Error` olur.
    Ok(FormatRegistry::from_format_file(
        FormatFile::from_toml_str(&text)?,
    )?)
}

fn run_tui(db_path: &Path, rules_path: &Path, budget_path: &Path) -> Result<()> {
    let mut repo = open_existing_repository(db_path)?;

    let config = cuzdan_tui::TuiConfig {
        rules_path: rules_path.to_path_buf(),
        budget: load_budget_or_default(budget_path)?,
    };
    cuzdan_tui::run(&mut repo, &config)?;
    Ok(())
}

// [TASARIM] Okuma komutları (`rapor`, `tui`) veritabanı dosyasını OLUŞTURMAZ (M05 kuralı): yanlış
// `--db` yolu sessizce boş bir veritabanı yaratmasın. Arayüz ise M17'den beri YAZAN bir uygulama:
// ekstreyi kendisi içe aktarır. `ice-aktar` gibi o da dosyayı ilk açılışta oluşturur; boş
// veritabanında "Defter boş" ekranı görünür. M13–M16'da dosya yoksa bellekte boş bir depo
// açılıyordu; içe aktarılan işlemler pencere kapanınca kaybolurdu. ADR 0025.
/// Masaüstü arayüzünün okuduğu ve yazdığı dosyalar.
struct GuiPaths {
    database: PathBuf,
    budget: PathBuf,
    rules: PathBuf,
    formats: PathBuf,
    interface: PathBuf,
}

fn run_gui(paths: GuiPaths, rates_url: String) -> Result<()> {
    let settings = cuzdan_gui::settings::load(&paths.interface)?;
    let config = cuzdan_gui::GuiConfig {
        budget: load_budget_or_default(&paths.budget)?,
        rules: load_rules_or_default(&paths.rules)?,
        formats: load_registry_or_empty(&paths.formats)?,
        settings,
        rates_url,
        // Yalnızca dosya adı (`cuzdan.db`); yolun dosya adı yoksa (ör. `..`) tam yol.
        database_label: paths.database.file_name().map_or_else(
            || paths.database.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
        budget_path: paths.budget,
        rules_path: paths.rules,
        formats_path: paths.formats,
        settings_path: paths.interface,
        // Yalnızca VAR MI diye bakılır (`var_os(..).is_some()`); anahtarın değeri okunmaz.
        telegram_configured: std::env::var_os(TELEGRAM_TOKEN_VAR).is_some()
            && std::env::var_os(TELEGRAM_CHAT_VAR).is_some(),
        database_path: paths.database,
    };
    let repository = open_repository(&config.database_path)?;
    cuzdan_gui::run(repository, config)?;
    Ok(())
}

/// Arayüz için biçim dosyası isteğe bağlıdır: yoksa boş kayıt defteri (İçe aktar ekranı "biçim
/// tanınamadı" der). Dosya VARSA ama hatalıysa hata verilir (kurallardaki gerekçeyle aynı).
fn load_registry_or_empty(formats_path: &Path) -> Result<FormatRegistry> {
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
fn load_rules_or_default(rules_path: &Path) -> Result<RuleSet> {
    if !rules_path.exists() {
        return Ok(RuleSet::default());
    }
    load_rules(rules_path)
}

/// Bütçe dosyası isteğe bağlıdır: yoksa boş bütçe (özet/bütçe bölümü boş kalır).
fn load_budget_or_default(budget_path: &Path) -> Result<Budget> {
    if !budget_path.exists() {
        return Ok(Budget::default());
    }
    let text = fs::read_to_string(budget_path)
        .with_context(|| format!("bütçe dosyası okunamadı: {}", budget_path.display()))?;
    Ok(Budget::from_toml_str(&text)?)
}

/// API anahtarının okunacağı ortam değişkeni.
const API_KEY_VAR: &str = "CUZDAN_API_KEY";

// [DIKKAT] Anahtar komut satırı argümanı OLMAZ: argümanlar `ps` ile başka kullanıcılara görünür
// ve kabuk geçmişine yazılır. Ortam değişkeni (CLAUDE.md gizlilik kuralı) daha güvenli; yine de
// asla günlüğe ya da hata mesajına yazılmaz.
fn run_api(
    db_path: &Path,
    address: SocketAddr,
    config_path: &Path,
    rules_path: &Path,
    budget_path: &Path,
) -> Result<()> {
    let api_key = std::env::var(API_KEY_VAR)
        .ok()
        .filter(|key| !key.trim().is_empty())
        .with_context(|| {
            format!("{API_KEY_VAR} ortam değişkeni tanımlı olmalı (API anahtarı komut satırından verilmez)")
        })?;

    let state = cuzdan_api::ApiState::new(
        open_repository(db_path)?,
        load_registry(config_path)?,
        load_rules(rules_path)?,
        load_budget_or_default(budget_path)?,
        api_key,
    )?;

    eprintln!("API dinleniyor: http://{address} (durdurmak için Ctrl+C)");
    if !address.ip().is_loopback() {
        eprintln!("UYARI: bu adres ağdan erişilebilir ve bağlantı şifreli DEĞİL (HTTP).");
        eprintln!(
            "API anahtarı düz metin gider; genel ağa açmadan önce TLS sonlandıran bir ters vekil kullanın."
        );
    }
    cuzdan_api::serve_blocking(address, cuzdan_api::router(state))
        .context("API sunucusu çalışamadı (adres kullanımda olabilir)")
}

fn run_rates(db_path: &Path, action: RateAction) -> Result<()> {
    match action {
        RateAction::Guncelle { url, attempts } => {
            let policy = cuzdan_worker::retry::RetryPolicy {
                max_attempts: attempts.max(1),
                ..cuzdan_worker::retry::RetryPolicy::default()
            };
            let client = TcmbClient::with_url(url, policy, Duration::from_secs(10))?;
            // Ağ çağrısı async; küçük bir tokio çalışma zamanı yalnızca bu çağrı için kurulur.
            let rates =
                cuzdan_worker::fetch_rates_blocking(&client).context("kurlar indirilemedi")?;

            let mut repo = open_repository(db_path)?;
            let written = repo.save_rates(&rates)?;
            println!("{written} kur kaydedildi:");
            for daily in &rates {
                println!(
                    "  {}  {}  {} ₺",
                    daily.currency,
                    daily.date.format("%d.%m.%Y"),
                    daily.rate
                );
            }
        }
        RateAction::Goster => {
            let repo = open_existing_repository(db_path)?;
            print!("{}", render_rates(&repo.load_rates()?));
        }
    }
    Ok(())
}

fn run_service(
    db_path: &Path,
    budget_path: &Path,
    rates_hours: u64,
    budget_minutes: u64,
) -> Result<()> {
    anyhow::ensure!(
        rates_hours > 0 && budget_minutes > 0,
        "aralıklar sıfırdan büyük olmalı"
    );

    // [TASARIM] Telegram ayarlıysa oraya, değilse yalnızca günlüğe: ayarsız servis çökmez ama
    // kullanıcı uyarıların nereye gittiğini açıkça görür.
    let notifier = match TelegramNotifier::from_env() {
        Some(telegram) => {
            eprintln!("Bildirimler Telegram'a gönderilecek.");
            AnyNotifier::Telegram(telegram?)
        }
        None => {
            eprintln!(
                "Telegram ayarlı değil ({TELEGRAM_TOKEN_VAR}, {TELEGRAM_CHAT_VAR}); uyarılar yalnızca günlüğe yazılacak."
            );
            AnyNotifier::Log(LogNotifier)
        }
    };

    let config = ServiceConfig {
        rates_every: Duration::from_secs(rates_hours * 3_600),
        budget_every: Duration::from_secs(budget_minutes * 60),
        ..ServiceConfig::default()
    };
    let repo = open_repository(db_path)?;
    let budget = load_budget_or_default(budget_path)?;

    eprintln!("Servis çalışıyor (durdurmak için Ctrl+C)...");
    cuzdan_worker::run_service_blocking(repo, TcmbClient::new()?, notifier, budget, config)
        .context("servis çalıştırılamadı")?;
    eprintln!("Servis durdu.");
    Ok(())
}

fn run_formats(config_path: &Path) -> Result<()> {
    let registry = load_registry(config_path)?;
    print!("{}", render_formats(&registry.infos()));
    Ok(())
}

/// Kural dosyasını okuyup doğrular.
fn load_rules(rules_path: impl AsRef<Path>) -> Result<RuleSet> {
    let rules_path = rules_path.as_ref();
    let text = fs::read_to_string(rules_path)
        .with_context(|| format!("kural dosyası okunamadı: {}", rules_path.display()))?;

    Ok(RuleSet::from_toml_str(&text)?)
}

/// İşlem tablosunu, kategorisiz işlemleri, hatalı satırları ve özeti yazar.
fn print_report(report: &ImportReport) {
    let transactions = &report.transactions;

    println!(
        "{:>4}  {:<10}  {:<28} {:<12} {:>16}",
        "No", "Tarih", "Açıklama", "Kategori", "Tutar"
    );
    for t in transactions {
        // [DIKKAT] chrono'nun `format()` sonucu genişlik/hizalama (`{:<10}`) belirteçlerini
        // yok sayar (içeride `f.pad` kullanmaz). Önce `String`'e çevirince hizalama çalışır.
        let date = t.date.format("%d.%m.%Y").to_string();
        // `{:<28.28}`: en az 28 karakter genişlik, en fazla 28 karakter (uzun açıklamayı keser).
        // `as_ref().map_or("-", ..)`: kategori yoksa tire; `as_ref` taşıma olmadan ödünç verir.
        let category = t.category.as_ref().map_or("-", |c| c.name());
        println!(
            "{:>4}  {:<10}  {:<28.28} {:<12.12} {:>16}",
            t.id,
            date,
            t.description,
            category,
            amount_text(t)
        );
    }

    // Kategorisi bulunamayan işlemler ayrıca listelenir: kural eklemek için ipucu.
    let uncategorized: Vec<&Transaction> = transactions
        .iter()
        .filter(|t| t.category.is_none())
        .collect();
    if !uncategorized.is_empty() {
        println!(
            "
Kategorisi bulunamayan işlemler (config/kurallar.toml'a kural eklenebilir):"
        );
        for t in &uncategorized {
            println!("  {:>4}  {}", t.id, t.description);
        }
    }

    if !report.errors.is_empty() {
        println!("\nHatalı satırlar (işlenmedi):");
        for error in &report.errors {
            println!("  {error}");
        }
    }

    println!("\nÖzet");
    println!("  Okunan işlem : {}", transactions.len());
    println!("  Hatalı satır : {}", report.errors.len());
    println!("  Toplam gelir : {}", total_income(transactions));
    println!("  Kategorisiz  : {}", uncategorized.len());
    println!("  Toplam gider : {}", total_expense(transactions));

    println!(
        "
Kategori başına gider:"
    );
    for (category, total) in expense_by_category(transactions) {
        println!("  {category:<14} {total:>14}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // [OGREN] `#[cfg(test)]` bu modülü yalnızca `cargo test` sırasında derler;
    // normal binary'ye girmez. Unit testler, test ettikleri kodla aynı dosyada durur.
    #[test]
    fn parses_merhaba_subcommand() {
        let cli = Cli::try_parse_from(["cuzdan", "merhaba"]);
        assert!(matches!(
            cli,
            Ok(Cli {
                command: Command::Merhaba,
                ..
            })
        ));
    }

    #[test]
    fn rejects_unknown_subcommand() {
        assert!(Cli::try_parse_from(["cuzdan", "yok-boyle-komut"]).is_err());
    }

    #[test]
    fn parses_demo_subcommand() {
        let cli = Cli::try_parse_from(["cuzdan", "demo"]);
        assert!(matches!(
            cli,
            Ok(Cli {
                command: Command::Demo,
                ..
            })
        ));
    }

    #[test]
    fn parses_import_subcommand_with_defaults() {
        let cli = Cli::try_parse_from(["cuzdan", "ice-aktar", "ekstre.csv", "--bicim", "x"]);
        match cli {
            Ok(Cli {
                db,
                command:
                    Command::IceAktar {
                        file,
                        format,
                        config,
                        rules,
                    },
            }) => {
                assert_eq!(file, PathBuf::from("ekstre.csv"));
                assert_eq!(format.as_deref(), Some("x"));
                assert_eq!(config, paths::config_file("bicimler.toml"));
                assert_eq!(rules, paths::config_file("kurallar.toml"));
                assert_eq!(db, paths::database_file());
            }
            _ => panic!("ice-aktar komutu ayrıştırılamadı"),
        }
    }

    #[test]
    fn import_format_is_optional_and_formats_command_parses() {
        let cli = Cli::try_parse_from(["cuzdan", "ice-aktar", "ekstre.csv"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::IceAktar { format: None, .. }
        ));

        let cli = Cli::try_parse_from(["cuzdan", "bicimler"]).unwrap();
        assert!(matches!(cli.command, Command::Bicimler { .. }));
    }

    #[test]
    fn tui_subcommand_has_config_defaults() {
        let cli = Cli::try_parse_from(["cuzdan", "tui"]).unwrap();
        match cli.command {
            Command::Tui { rules, budget } => {
                assert_eq!(rules, paths::config_file("kurallar.toml"));
                assert_eq!(budget, paths::config_file("butce.toml"));
            }
            _ => panic!("tui ayrıştırılamadı"),
        }
    }

    #[test]
    fn gui_subcommand_has_budget_default() {
        let cli = Cli::try_parse_from(["cuzdan", "gui"]).unwrap();
        match cli.command {
            Command::Gui {
                budget,
                rules,
                config,
                rates_url,
                interface,
            } => {
                assert_eq!(budget, paths::config_file("butce.toml"));
                assert_eq!(rules, paths::config_file("kurallar.toml"));
                assert_eq!(config, paths::config_file("bicimler.toml"));
                assert_eq!(rates_url, TCMB_TODAY_URL);
                assert_eq!(interface, paths::config_file("arayuz.toml"));
            }
            _ => panic!("gui ayrıştırılamadı"),
        }
    }

    #[test]
    fn parses_report_budget_and_transactions_subcommands() {
        let report = Cli::try_parse_from(["cuzdan", "rapor", "--ay", "2026-11"]).unwrap();
        match report.command {
            Command::Rapor { month } => {
                assert_eq!(month.map(|m| m.to_string()), Some("2026-11".into()))
            }
            _ => panic!("rapor ayrıştırılamadı"),
        }

        let budget = Cli::try_parse_from(["cuzdan", "butce"]).unwrap();
        assert!(matches!(budget.command, Command::Butce { month: None, .. }));

        let list = Cli::try_parse_from(["cuzdan", "islemler", "--kategori", "Market"]).unwrap();
        assert!(matches!(
            list.command,
            Command::Islemler {
                category: Some(_),
                month: None
            }
        ));
    }

    #[test]
    fn rejects_invalid_month_argument() {
        assert!(Cli::try_parse_from(["cuzdan", "rapor", "--ay", "2026-13"]).is_err());
        assert!(Cli::try_parse_from(["cuzdan", "rapor", "--ay", "kasim"]).is_err());
    }
}
