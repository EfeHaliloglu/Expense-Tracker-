//! Cüzdan'ın giriş noktası (entry point).
//!
//! M00 aşamasında yalnızca komut satırı iskeleti var: `--version` ve `merhaba`.
//! İleride bu dosya ince kalacak; asıl iş mantığı kütüphane modüllerinde olacak.

use clap::{Parser, Subcommand};

// [OGREN] `#[derive(...)]` bir derive makrosudur (macro): derleyici, tip tanımına bakıp
// onun yerine trait implementasyonu kodunu üretir. Burada `Parser` derive'ı, bu struct'tan
// bir komut satırı ayrıştırıcısı üretir. Makrolar derleme zamanında çalışır; çalışma
// zamanında yansıma (reflection) yoktur. Ayrıntı: docs/ogrenme/M00-kurulum.md
// [KIYAS] C#'ta System.CommandLine'daki attribute'lara benzer; fark, Rust'ta bu
// "attribute"ların gerçekten kod üretmesi ve her şeyin derleme zamanında çözülmesi.
/// Cüzdan: banka ekstresi takip uygulaması.
#[derive(Parser)]
#[command(
    name = "cuzdan",
    version,
    about = "Banka ekstrelerini analiz eden öğrenme projesi"
)]
struct Cli {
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
}

fn main() {
    let cli = Cli::parse();

    // [OGREN] `match` kapsamlı (exhaustive) olmak zorundadır: enum'a yeni bir varyant
    // eklersen ve burada işlemezsen kod derlenmez.
    match cli.command {
        // [OGREN] `println!` fonksiyon değil makrodur; `!` bunu belirtir. Makrolar
        // değişken sayıda argüman alabilir, format dizesini derleme zamanında denetler.
        Command::Merhaba => println!("Merhaba! Cüzdan kurulumu çalışıyor."),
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
                command: Command::Merhaba
            })
        ));
    }

    #[test]
    fn rejects_unknown_subcommand() {
        assert!(Cli::try_parse_from(["cuzdan", "yok-boyle-komut"]).is_err());
    }
}
