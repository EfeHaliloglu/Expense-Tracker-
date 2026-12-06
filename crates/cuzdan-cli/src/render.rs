//! Terminal çıktısı: rapor, bütçe ve işlem listesini tablo metnine çevirir.
//!
//! Hesaplama `report` ve `budget` modüllerinde; burada YALNIZCA sunum var. Fonksiyonlar
//! ekrana yazmaz, `String` döndürür: böylece testte çıktıyı karşılaştırabiliriz ve aynı rapor
//! ileride TUI ya da API'de başka bir renderer'la gösterilebilir.

use chrono::NaiveDate;
use comfy_table::{Cell, CellAlignment, Color, Table, presets};

use cuzdan_core::budget::{BudgetLevel, BudgetStatus};
use cuzdan_core::currency::{Currency, RateTable};
use cuzdan_core::month::YearMonth;
use cuzdan_core::percent::Percent;
use cuzdan_core::report::MonthlyReport;
use cuzdan_core::transaction::Transaction;
use cuzdan_import::registry::FormatInfo;

// [OGREN] `comfy-table` renkleri yalnızca çıktı bir TERMİNAL ise uygular (borulara ya da
// dosyaya yönlendirildiğinde ANSI kaçış kodları basmaz); bu yüzden testlerde düz metin elde
// ederiz. Renkli çıktıyı test etmek için `enforce_styling` ile zorlayabiliriz.
fn new_table(header: &[&str]) -> Table {
    let mut table = Table::new();
    table.load_style(presets::UTF8_FULL);
    table.set_header(header.iter().map(|h| Cell::new(*h)));
    table
}

fn right(text: impl ToString) -> Cell {
    Cell::new(text.to_string()).set_alignment(CellAlignment::Right)
}

/// Önceki aya göre değişimi yazıya çevirir: `+12,3%`, `-5,0%` ya da önceki ay yoksa `yeni`.
pub fn change_text(change: Option<Percent>) -> String {
    match change {
        Some(percent) => format!("{percent:+}"),
        None => "yeni".to_string(),
    }
}

/// Aylık raporu (özet, kategori tablosu, en büyük harcamalar) metin olarak üretir.
pub fn render_report(report: &MonthlyReport) -> String {
    let mut out = String::new();

    out.push_str(&format!("Aylık rapor: {}\n", report.month));
    out.push_str(&format!(
        "  İşlem sayısı        : {}\n",
        report.transaction_count
    ));
    out.push_str(&format!(
        "  Toplam gelir        : {}\n",
        report.total_income
    ));
    out.push_str(&format!(
        "  Toplam gider        : {} (önceki ay: {}, değişim: {})\n",
        report.total_expense,
        report.previous_total_expense,
        change_text(report.expense_change)
    ));
    out.push_str(&format!(
        "  Günlük ortalama gider: {}\n",
        report.average_daily_expense
    ));

    if report.categories.is_empty() {
        out.push_str("\nBu ayda gider yok.\n");
        return out;
    }

    let mut categories = new_table(&["Kategori", "Gider", "Önceki ay", "Değişim"]);
    for line in &report.categories {
        categories.add_row(vec![
            Cell::new(line.category.name()),
            right(line.total),
            right(line.previous_total),
            right(change_text(line.change)),
        ]);
    }
    out.push_str(&format!("\nKategori başına gider\n{categories}\n"));

    let mut top = new_table(&["Tarih", "Açıklama", "Tutar"]);
    for transaction in &report.top_expenses {
        top.add_row(vec![
            Cell::new(transaction.date.format("%d.%m.%Y").to_string()),
            Cell::new(&transaction.description),
            right(transaction.amount),
        ]);
    }
    out.push_str(&format!("\nEn büyük harcamalar\n{top}\n"));

    out
}

fn level_label(level: BudgetLevel) -> (&'static str, Color) {
    match level {
        BudgetLevel::Ok => ("Normal", Color::Green),
        BudgetLevel::Warning => ("UYARI (%80+)", Color::Yellow),
        BudgetLevel::Exceeded => ("AŞILDI (%100+)", Color::Red),
    }
}

fn budget_table(statuses: &[BudgetStatus]) -> Table {
    let mut table = new_table(&["Kategori", "Limit", "Harcanan", "Kalan", "Doluluk", "Durum"]);

    // En ciddi olan üstte (`BudgetStatus: Ord`, elle yazılmıştı).
    let mut sorted: Vec<&BudgetStatus> = statuses.iter().collect();
    sorted.sort_by(|a, b| b.cmp(a));

    for status in sorted {
        let (label, color) = level_label(status.level);
        let usage = status
            .usage()
            .map_or_else(|| "-".to_string(), |percent| percent.to_string());

        table.add_row(vec![
            Cell::new(status.category.name()),
            right(status.limit),
            right(status.spent),
            right(status.remaining()),
            right(usage),
            Cell::new(label).fg(color),
        ]);
    }
    table
}

/// Bütçe durumunu tablo olarak üretir. Uyarı sarı, aşım kırmızı (terminalde).
pub fn render_budget(month: YearMonth, statuses: &[BudgetStatus]) -> String {
    if statuses.is_empty() {
        return format!("Bütçe {month}: tanımlı limit yok (config/butce.toml).\n");
    }
    format!("Bütçe durumu: {month}\n{}\n", budget_table(statuses))
}

/// Renkleri (ANSI) terminal olmasa da zorlayan sürüm; yalnızca testler için.
#[cfg(test)]
fn render_budget_forced_colors(month: YearMonth, statuses: &[BudgetStatus]) -> String {
    let mut table = budget_table(statuses);
    table.enforce_styling();
    format!("Bütçe durumu: {month}\n{table}\n")
}

/// Tanımlı ekstre biçimlerini tablo olarak üretir (`cuzdan bicimler`).
pub fn render_formats(formats: &[FormatInfo]) -> String {
    if formats.is_empty() {
        return "Tanımlı biçim yok (config/bicimler.toml).\n".to_string();
    }

    let mut table = new_table(&["Ad", "Tür", "Ayrıntı"]);
    for format in formats {
        table.add_row(vec![
            Cell::new(&format.name),
            Cell::new(format.kind),
            Cell::new(&format.description),
        ]);
    }
    format!(
        "Tanımlı ekstre biçimleri\n{table}\n`ice-aktar` komutunda --bicim verilmezse dosyaya göre otomatik seçilir.\n"
    )
}

/// İşlem listesini tablo olarak üretir.
/// Depodaki kurlardan, para birimi başına EN SON kuru gösteren tablo.
pub fn render_rates(rates: &RateTable) -> String {
    if rates.is_empty() {
        return "Kayıtlı kur yok. `cuzdan kur guncelle` ile TCMB'den indirin.
"
        .to_string();
    }

    let mut table = new_table(&["Para birimi", "Tarih", "Kur (TL)"]);
    for currency in Currency::FOREIGN {
        // `NaiveDate::MAX` üst sınır olduğundan "en son kur" gelir.
        if let Some(latest) = rates.rate_on_or_before(currency, NaiveDate::MAX) {
            table.add_row(vec![
                Cell::new(currency.code()),
                Cell::new(latest.date.format("%d.%m.%Y").to_string()),
                right(latest.rate),
            ]);
        }
    }
    format!(
        "{table}
{} günlük kur kaydı
",
        rates.len()
    )
}

/// Tutar metni: TL karşılığı, yabancı para işlemlerinde orijinal tutar parantez içinde.
/// Örnek: `-360,00 ₺` ya da `-360,00 ₺ (-12,00 USD)`.
pub fn amount_text(transaction: &Transaction) -> String {
    match transaction.original {
        Some(original) => format!("{} ({original})", transaction.amount),
        None => transaction.amount.to_string(),
    }
}

pub fn render_transactions(transactions: &[&Transaction]) -> String {
    if transactions.is_empty() {
        return "Eşleşen işlem yok.\n".to_string();
    }

    let mut table = new_table(&["No", "Tarih", "Açıklama", "Kategori", "Tutar"]);
    for t in transactions {
        table.add_row(vec![
            right(t.id),
            Cell::new(t.date.format("%d.%m.%Y").to_string()),
            Cell::new(&t.description),
            Cell::new(t.category.as_ref().map_or("-", |c| c.name())),
            right(amount_text(t)),
        ]);
    }
    format!("{table}\n{} işlem\n", transactions.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use cuzdan_core::budget::Budget;
    use cuzdan_core::category::Category;
    use cuzdan_core::money::Money;

    fn month() -> YearMonth {
        "2026-11".parse().expect("geçerli ay")
    }

    fn tx(day: u32, description: &str, kurus: i64, category: Option<&str>) -> Transaction {
        let date = NaiveDate::from_ymd_opt(2026, 11, day).expect("geçerli tarih");
        Transaction::new(
            1,
            date,
            description.to_string(),
            Money::from_kurus(kurus),
            category.map(|c| Category::new(c).expect("geçerli kategori")),
        )
    }

    #[test]
    fn change_text_formats_sign_and_missing_previous() {
        assert_eq!(change_text(Some(Percent::from_tenths(123))), "+12,3%");
        assert_eq!(change_text(Some(Percent::from_tenths(-50))), "-5,0%");
        assert_eq!(change_text(None), "yeni");
    }

    #[test]
    fn empty_report_says_there_are_no_expenses() {
        let text = render_report(&MonthlyReport::build(month(), &[]));
        assert!(text.contains("Aylık rapor: 2026-11"));
        assert!(text.contains("Bu ayda gider yok."));
        assert!(!text.contains("Kategori başına gider"));
    }

    #[test]
    fn report_shows_totals_categories_and_top_expenses() {
        let items = [
            tx(1, "MAAŞ", 1_000_000, None),
            tx(3, "MİGROS ATAŞEHİR", -245_080, Some("Market")),
            tx(4, "NETFLIX", -14_999, Some("Abonelikler")),
        ];
        let text = render_report(&MonthlyReport::build(month(), &items));

        assert!(text.contains("Toplam gelir        : 10.000,00 ₺"), "{text}");
        assert!(
            text.contains("2.600,79 ₺") || text.contains("2.600,79"),
            "{text}"
        );
        assert!(text.contains("Market"));
        assert!(text.contains("Abonelikler"));
        assert!(text.contains("MİGROS ATAŞEHİR"));
        assert!(text.contains("03.11.2026"));
        // Önceki ay yok: değişim "yeni".
        assert!(text.contains("yeni"));
    }

    #[test]
    fn no_ansi_escapes_when_not_a_terminal() {
        let items = [tx(3, "A", -100, Some("Market"))];
        let text = render_report(&MonthlyReport::build(month(), &items));
        assert!(!text.contains('\u{1b}'));
    }

    fn budget_statuses() -> Vec<BudgetStatus> {
        let budget = Budget::from_toml_str(
            "[[limit]]\nkategori = \"Market\"\naylik = \"1.000,00\"\n\n\
             [[limit]]\nkategori = \"Eğlence\"\naylik = \"100,00\"\n\n\
             [[limit]]\nkategori = \"Ulaşım\"\naylik = \"100,00\"\n",
        )
        .expect("geçerli bütçe");
        let items = [
            tx(2, "A", -85_000, Some("Market")),  // %85 → uyarı
            tx(3, "B", -12_000, Some("Eğlence")), // %120 → aşıldı
            tx(4, "C", -1_000, Some("Ulaşım")),   // %10 → normal
        ];
        budget.evaluate(&MonthlyReport::build(month(), &items))
    }

    #[test]
    fn budget_table_lists_levels_most_severe_first() {
        let text = render_budget(month(), &budget_statuses());

        let exceeded = text.find("AŞILDI").expect("aşıldı etiketi");
        let warning = text.find("UYARI").expect("uyarı etiketi");
        let normal = text.find("Normal").expect("normal etiketi");
        assert!(exceeded < warning && warning < normal, "{text}");
        assert!(text.contains("120,0%"));
        assert!(text.contains("85,0%"));
        assert!(
            text.contains("-20,00 ₺"),
            "aşımda kalan negatif görünmeli: {text}"
        );
    }

    #[test]
    fn budget_colors_are_applied_when_styling_is_forced() {
        let text = render_budget_forced_colors(month(), &budget_statuses());
        assert!(text.contains('\u{1b}'), "ANSI renk kodu bekleniyordu");
    }

    #[test]
    fn formats_table_lists_names_and_kinds() {
        let formats = [FormatInfo {
            name: "ornek".to_string(),
            kind: "CSV",
            description: "ayırıcı ';'".to_string(),
        }];
        let text = render_formats(&formats);
        assert!(text.contains("ornek") && text.contains("CSV") && text.contains("otomatik"));
        assert!(render_formats(&[]).contains("Tanımlı biçim yok"));
    }

    #[test]
    fn empty_budget_gives_hint() {
        let text = render_budget(month(), &[]);
        assert!(text.contains("tanımlı limit yok"));
    }

    #[test]
    fn transaction_list_shows_dash_for_missing_category_and_count() {
        let items = [
            tx(3, "MİGROS", -100, Some("Market")),
            tx(4, "BİLİNMEYEN", -200, None),
        ];
        let refs: Vec<&Transaction> = items.iter().collect();
        let text = render_transactions(&refs);

        assert!(text.contains("MİGROS"));
        assert!(text.contains("2 işlem"));
        assert!(text.contains(" - "), "kategorisiz için tire: {text}");
        assert_eq!(render_transactions(&[]), "Eşleşen işlem yok.\n");
    }
}
