//! Masaüstü arayüzünü açmak: `cuzdan gui` alt komutu ve `walleteria` ikilisi aynı yoldan geçer.
//!
//! Burada yalnızca "hangi dosyalar, nasıl yüklenir, hangi depo" kararları var; pencerenin kendisi
//! `cuzdan-gui`'de. Gerekçe (neden iki ikili): ADR 0027.

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use cuzdan_worker::notify::{TELEGRAM_CHAT_VAR, TELEGRAM_TOKEN_VAR};
use cuzdan_worker::tcmb::TCMB_TODAY_URL;

use crate::paths;
use crate::setup::{
    load_budget_or_default, load_registry_or_empty, load_rules_or_default, open_repository,
};

// [OGREN] `#[derive(Args)]`: bir komutun bayraklarını ayrı bir struct'ta toplar. `cuzdan gui`
// bunu alt komutun alanları olarak (`Gui(GuiArgs)`), `walleteria` ise kendi ayrıştırıcısına
// `#[command(flatten)]` ile gömerek kullanır. Bayraklar, varsayılanları ve `--help` metinleri tek
// yerde yazılır; iki ikili birbirinden kopmaz.
// [KIYAS] C#'ta iki komutun paylaştığı bir "options" sınıfı gibi; fark, ayrıştırıcının derleme
// zamanında bu struct'tan üretilmesi (derive makrosu, bkz. M00).
/// Masaüstü arayüzünün okuduğu ve yazdığı dosyalar (veritabanı hariç: o `--db` ile gelir).
#[derive(Debug, Args)]
pub struct GuiArgs {
    /// Bütçe limitleri. Bütçe ekranı limitleri bu dosyaya yazar (yoksa oluşturur, yorumları korur).
    #[arg(long = "butce", default_value_os_t = paths::config_file("butce.toml"))]
    pub budget: PathBuf,
    /// Kategori kuralları. Kategorisiz ekranı yeni kuralları bu dosyaya ekler.
    #[arg(long = "kurallar", default_value_os_t = paths::config_file("kurallar.toml"))]
    pub rules: PathBuf,
    /// İçe aktar ekranının biçim tanımları (dosya yoksa hiçbir biçim tanınmaz).
    #[arg(long = "ayarlar", default_value_os_t = paths::config_file("bicimler.toml"))]
    pub config: PathBuf,
    /// Kurların indirileceği adres (varsayılan: TCMB today.xml).
    #[arg(long = "kur-adresi", default_value = TCMB_TODAY_URL)]
    pub rates_url: String,
    /// Arayüz ayarları (tema). Ayarlar ekranı bu dosyaya yazar (yoksa oluşturur).
    #[arg(long = "arayuz", default_value_os_t = paths::config_file("arayuz.toml"))]
    pub interface: PathBuf,
}

// [TASARIM] Okuma komutları (`rapor`, `tui`) veritabanı dosyasını OLUŞTURMAZ (M05 kuralı): yanlış
// `--db` yolu sessizce boş bir veritabanı yaratmasın. Arayüz ise M17'den beri YAZAN bir uygulama:
// ekstreyi kendisi içe aktarır. `ice-aktar` gibi o da dosyayı ilk açılışta oluşturur; boş
// veritabanında "Defter boş" ekranı görünür. ADR 0025.
/// Dosyaları yükler ve pencereyi açar; pencere kapanınca döner.
pub fn run_gui(database: PathBuf, args: GuiArgs) -> Result<()> {
    let settings = cuzdan_gui::settings::load(&args.interface)?;
    let config = cuzdan_gui::GuiConfig {
        budget: load_budget_or_default(&args.budget)?,
        rules: load_rules_or_default(&args.rules)?,
        formats: load_registry_or_empty(&args.config)?,
        settings,
        rates_url: args.rates_url,
        // Yalnızca dosya adı (`cuzdan.db`); yolun dosya adı yoksa (ör. `..`) tam yol.
        database_label: database.file_name().map_or_else(
            || database.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
        budget_path: args.budget,
        rules_path: args.rules,
        formats_path: args.config,
        settings_path: args.interface,
        // Yalnızca VAR MI diye bakılır (`var_os(..).is_some()`); anahtarın değeri okunmaz.
        telegram_configured: std::env::var_os(TELEGRAM_TOKEN_VAR).is_some()
            && std::env::var_os(TELEGRAM_CHAT_VAR).is_some(),
        database_path: database,
    };
    let repository = open_repository(&config.database_path)?;
    cuzdan_gui::run(repository, config)?;
    Ok(())
}
