//! Walleteria masaüstü uygulaması: çift tıklamayla açılan, Windows'ta konsol penceresi olmayan
//! ikili (M18b). `cuzdan gui` ile aynı bayrakları alır; bayraksız açılınca varsayılan dosyaları
//! kullanır (kurulu programda işletim sisteminin klasörleri, bkz. `paths`).

// [OGREN] `windows_subsystem` ÖZNİTELİĞİ (crate düzeyi, `#![...]`): Windows'ta her `.exe` başlığında
// bir "alt sistem" yazar. `console` (varsayılan) çift tıklanınca yanına siyah bir konsol penceresi
// açar; `windows` açmaz. Komut satırı programı `cuzdan` konsol programı KALMALI (çıktısı oraya
// gider); bu yüzden masaüstü için ayrı bir ikili var (ADR 0027).
// [OGREN] `cfg_attr(koşul, öznitelik)`: öznitelik yalnızca koşul tutarsa uygulanır. İki koşul:
//  - `windows`: öznitelik başka işletim sistemlerinde anlamsız (yok sayılırdı, ama niyet açık olsun);
//  - `not(debug_assertions)`: yalnızca release derlemesinde. Geliştirirken (`cargo run --bin
//    walleteria`) konsol kalsın ki günlük (`RUST_LOG`) ve paniğin mesajı görülsün.
// [KIYAS] C#'ta `.csproj`'daki `<OutputType>WinExe</OutputType>` ile `Exe` farkı. Rust'ta bu bir
// proje ayarı değil, kaynak kodda bir öznitelik.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

use clap::Parser;
use cuzdan_cli::desktop::{GuiArgs, run_gui};
use cuzdan_cli::paths;

/// Walleteria masaüstü uygulaması.
#[derive(Parser)]
#[command(name = "walleteria", version, about = "Walleteria masaüstü uygulaması")]
struct Cli {
    /// SQLite veritabanı dosyası. Yoksa oluşturulur (klasörüyle birlikte).
    #[arg(long, default_value_os_t = paths::database_file())]
    db: PathBuf,

    #[command(flatten)]
    gui: GuiArgs,
}

fn main() {
    // [DIKKAT] `Cli::parse()` hata ya da `--help` metnini stdout/stderr'e yazıp çıkar. Konsolsuz
    // ikilide ikisi de görünmez; `try_parse` ile metni alıp ileti kutusunda gösteriyoruz.
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            // `--help` ve `--version` da `Err` olarak gelir ama hata değildir (çıkış kodu 0).
            let code = error.exit_code();
            cuzdan_gui::show_startup_error(&error.render().to_string());
            std::process::exit(code);
        }
    };
    if let Err(error) = run_gui(cli.db, cli.gui) {
        cuzdan_gui::show_startup_error(&describe(&error));
        std::process::exit(1);
    }
}

// [DIKKAT] `format!("{error:#}")` hatayı nedenleriyle birlikte yazar, ama bazı hata tiplerimiz
// nedenin metnini zaten kendi mesajına katıyor (`#[error("kural dosyası geçersiz: {0}")]`). Sonuç
// aynı ayrıştırma hatasının iki kez yazılması olurdu. Zinciri (`chain`) dolaşıp daha önce yazılmış
// bir metni tekrar eklemiyoruz.
/// Hata zincirini ileti kutusuna uygun, tekrarsız bir metne çevirir.
fn describe(error: &anyhow::Error) -> String {
    let mut text = String::new();
    for cause in error.chain() {
        let message = cause.to_string();
        if text.contains(&message) {
            continue;
        }
        if !text.is_empty() {
            text.push_str("\n\nNeden: ");
        }
        text.push_str(&message);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_skips_causes_already_in_the_message() {
        let cause = std::io::Error::other("erişim engellendi");
        let wrapped = anyhow::Error::new(cause).context("kurallar.toml okunamadı");
        assert_eq!(
            describe(&wrapped),
            "kurallar.toml okunamadı\n\nNeden: erişim engellendi"
        );

        let repeated = anyhow::anyhow!("geçersiz: satır 2").context("dosya geçersiz: satır 2");
        assert_eq!(describe(&repeated), "dosya geçersiz: satır 2");
    }

    #[test]
    fn walleteria_accepts_the_same_flags_as_cuzdan_gui() {
        let cli =
            Cli::try_parse_from(["walleteria", "--db", "a.db", "--arayuz", "b.toml"]).unwrap();
        assert_eq!(cli.db, PathBuf::from("a.db"));
        assert_eq!(cli.gui.interface, PathBuf::from("b.toml"));
        assert_eq!(cli.gui.budget, paths::config_file("butce.toml"));
    }
}
