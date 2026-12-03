//! Cüzdan'ın giriş noktası (entry point).
//!
//! Komut satırı kabuğu: `--version`, `merhaba` ve `demo`.
//! İleride bu dosya ince kalacak; asıl iş mantığı kütüphane modüllerinde olacak.

use clap::{Parser, Subcommand};
use cuzdan::demo::sample_transactions;
use cuzdan::summary::{expense_by_category, top_expenses, total_expense};
use cuzdan::transaction::Transaction;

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
    /// Örnek işlemler üzerinden toplam gider, kategori toplamları ve en büyük harcamaları gösterir.
    Demo,
}

fn main() {
    let cli = Cli::parse();

    // [OGREN] `match` kapsamlı (exhaustive) olmak zorundadır: enum'a yeni bir varyant
    // eklersen ve burada işlemezsen kod derlenmez.
    match cli.command {
        // [OGREN] `println!` fonksiyon değil makrodur; `!` bunu belirtir. Makrolar
        // değişken sayıda argüman alabilir, format dizesini derleme zamanında denetler.
        Command::Merhaba => println!("Merhaba! Cüzdan kurulumu çalışıyor."),
        Command::Demo => run_demo(),
    }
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

    #[test]
    fn parses_demo_subcommand() {
        let cli = Cli::try_parse_from(["cuzdan", "demo"]);
        assert!(matches!(
            cli,
            Ok(Cli {
                command: Command::Demo
            })
        ));
    }
}
