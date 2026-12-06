//! Veri aktarım nesneleri (DTO): JSON'a çıkan tipler.
//!
//! Çekirdek tiplerine (`Money`, `Transaction`) `Serialize` EKLEMİYORUZ: API'nin JSON sözleşmesi
//! ile alan modeli ayrı şeyler; modeli değiştirmek istemcileri kırmasın. Bu dosya ikisi arasındaki
//! çeviridir. JSON anahtarları Türkçe (URL'ler gibi), Rust alan adları İngilizce.

use cuzdan_core::budget::{BudgetLevel, BudgetStatus};
use cuzdan_core::currency::CurrencyAmount;
use cuzdan_core::money::Money;
use cuzdan_core::percent::Percent;
use cuzdan_core::report::CategoryLine;
use cuzdan_core::transaction::Transaction;
use cuzdan_import::error::RowError;
use serde::Serialize;

use crate::service::{ImportOutcome, ReportWithBudget, TransactionPage};

// [OGREN] `#[derive(Serialize)]` serde'nin makrosudur: derleme zamanında her alanı JSON'a
// yazan kodu ÜRETİR (yansıma/reflection yok, çalışma zamanı maliyeti yok). `#[serde(rename)]`
// JSON anahtarını Rust alan adından ayırır.
// [KIYAS] C#'ta `System.Text.Json` çalışma zamanında yansımayla (ya da source generator ile)
// aynısını yapar; `[JsonPropertyName("tutar")]` tam olarak `#[serde(rename = "tutar")]`'dır.
/// Para: makine için tam sayı kuruş, insan için biçimli metin. `f64` YOK (ADR 0001).
#[derive(Debug, Serialize)]
pub struct MoneyDto {
    pub kurus: i64,
    #[serde(rename = "metin")]
    pub text: String,
}

impl From<Money> for MoneyDto {
    fn from(money: Money) -> MoneyDto {
        MoneyDto {
            kurus: money.kurus(),
            text: money.to_string(),
        }
    }
}

/// Yüzde: binde cinsinden tam sayı (123 = %12,3) ve biçimli metin.
#[derive(Debug, Serialize)]
pub struct PercentDto {
    #[serde(rename = "binde")]
    pub tenths: i64,
    #[serde(rename = "metin")]
    pub text: String,
}

impl PercentDto {
    /// Değişim yüzdesi: işaretli (`+12,3%`).
    fn signed(percent: Percent) -> PercentDto {
        PercentDto {
            tenths: percent.tenths(),
            text: format!("{percent:+}"),
        }
    }

    /// Doluluk yüzdesi: işaretsiz (`90,0%`).
    fn plain(percent: Percent) -> PercentDto {
        PercentDto {
            tenths: percent.tenths(),
            text: percent.to_string(),
        }
    }
}

/// Yabancı para işleminin orijinal tutarı.
#[derive(Debug, Serialize)]
pub struct OriginalAmountDto {
    #[serde(rename = "kurus")]
    pub minor: i64,
    #[serde(rename = "para_birimi")]
    pub currency: &'static str,
    #[serde(rename = "metin")]
    pub text: String,
}

impl From<CurrencyAmount> for OriginalAmountDto {
    fn from(amount: CurrencyAmount) -> OriginalAmountDto {
        OriginalAmountDto {
            minor: amount.minor(),
            currency: amount.currency().code(),
            text: amount.to_string(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TransactionDto {
    pub id: u32,
    #[serde(rename = "tarih")]
    pub date: String,
    #[serde(rename = "aciklama")]
    pub description: String,
    #[serde(rename = "tutar")]
    pub amount: MoneyDto,
    #[serde(rename = "kategori")]
    pub category: Option<String>,
    /// TL işlemlerde `null`; yabancı para işlemlerinde orijinal tutar (`amount` TL karşılığıdır).
    #[serde(rename = "orijinal")]
    pub original: Option<OriginalAmountDto>,
}

impl From<&Transaction> for TransactionDto {
    fn from(transaction: &Transaction) -> TransactionDto {
        TransactionDto {
            id: transaction.id,
            date: transaction.date.format("%Y-%m-%d").to_string(),
            description: transaction.description.clone(),
            amount: transaction.amount.into(),
            category: transaction
                .category
                .as_ref()
                .map(|category| category.name().to_string()),
            original: transaction.original.map(OriginalAmountDto::from),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TransactionPageDto {
    #[serde(rename = "sayfa")]
    pub page: usize,
    #[serde(rename = "boyut")]
    pub size: usize,
    #[serde(rename = "toplam")]
    pub total: usize,
    #[serde(rename = "toplam_sayfa")]
    pub total_pages: usize,
    #[serde(rename = "islemler")]
    pub transactions: Vec<TransactionDto>,
}

impl From<&TransactionPage> for TransactionPageDto {
    fn from(page: &TransactionPage) -> TransactionPageDto {
        TransactionPageDto {
            page: page.page.number(),
            size: page.page.size(),
            total: page.total,
            total_pages: page.total_pages(),
            transactions: page.transactions.iter().map(TransactionDto::from).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CategoryLineDto {
    #[serde(rename = "kategori")]
    pub category: String,
    #[serde(rename = "toplam")]
    pub total: MoneyDto,
    #[serde(rename = "onceki_toplam")]
    pub previous_total: MoneyDto,
    #[serde(rename = "degisim")]
    pub change: Option<PercentDto>,
}

impl From<&CategoryLine> for CategoryLineDto {
    fn from(line: &CategoryLine) -> CategoryLineDto {
        CategoryLineDto {
            category: line.category.name().to_string(),
            total: line.total.into(),
            previous_total: line.previous_total.into(),
            change: line.change.map(PercentDto::signed),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BudgetStatusDto {
    #[serde(rename = "kategori")]
    pub category: String,
    pub limit: MoneyDto,
    #[serde(rename = "harcanan")]
    pub spent: MoneyDto,
    #[serde(rename = "kalan")]
    pub remaining: MoneyDto,
    #[serde(rename = "kullanim")]
    pub usage: Option<PercentDto>,
    /// `"normal"`, `"uyari"` ya da `"asildi"`.
    #[serde(rename = "seviye")]
    pub level: &'static str,
}

impl From<&BudgetStatus> for BudgetStatusDto {
    fn from(status: &BudgetStatus) -> BudgetStatusDto {
        // `match` joker içermez: `BudgetLevel`'a yeni varyant eklenirse burası derlenmez.
        let level = match status.level {
            BudgetLevel::Ok => "normal",
            BudgetLevel::Warning => "uyari",
            BudgetLevel::Exceeded => "asildi",
        };
        BudgetStatusDto {
            category: status.category.name().to_string(),
            limit: status.limit.into(),
            spent: status.spent.into(),
            remaining: status.remaining().into(),
            usage: status.usage().map(PercentDto::plain),
            level,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ReportDto {
    #[serde(rename = "ay")]
    pub month: String,
    #[serde(rename = "islem_sayisi")]
    pub transaction_count: usize,
    #[serde(rename = "toplam_gider")]
    pub total_expense: MoneyDto,
    #[serde(rename = "toplam_gelir")]
    pub total_income: MoneyDto,
    #[serde(rename = "onceki_ay_gider")]
    pub previous_total_expense: MoneyDto,
    #[serde(rename = "gider_degisimi")]
    pub expense_change: Option<PercentDto>,
    #[serde(rename = "gunluk_ortalama_gider")]
    pub average_daily_expense: MoneyDto,
    #[serde(rename = "kategoriler")]
    pub categories: Vec<CategoryLineDto>,
    #[serde(rename = "en_buyuk_giderler")]
    pub top_expenses: Vec<TransactionDto>,
    #[serde(rename = "butce")]
    pub budget: Vec<BudgetStatusDto>,
}

impl From<&ReportWithBudget> for ReportDto {
    fn from(value: &ReportWithBudget) -> ReportDto {
        let report = &value.report;
        ReportDto {
            month: report.month.to_string(),
            transaction_count: report.transaction_count,
            total_expense: report.total_expense.into(),
            total_income: report.total_income.into(),
            previous_total_expense: report.previous_total_expense.into(),
            expense_change: report.expense_change.map(PercentDto::signed),
            average_daily_expense: report.average_daily_expense.into(),
            categories: report
                .categories
                .iter()
                .map(CategoryLineDto::from)
                .collect(),
            top_expenses: report
                .top_expenses
                .iter()
                .map(TransactionDto::from)
                .collect(),
            budget: value.budget.iter().map(BudgetStatusDto::from).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BudgetDto {
    #[serde(rename = "ay")]
    pub month: String,
    #[serde(rename = "durumlar")]
    pub statuses: Vec<BudgetStatusDto>,
}

#[derive(Debug, Serialize)]
pub struct RowErrorDto {
    #[serde(rename = "satir")]
    pub line: u64,
    #[serde(rename = "mesaj")]
    pub message: String,
}

impl From<&RowError> for RowErrorDto {
    fn from(error: &RowError) -> RowErrorDto {
        RowErrorDto {
            line: error.line,
            message: error.kind.to_string(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ImportDto {
    #[serde(rename = "bicim")]
    pub format: String,
    #[serde(rename = "okunan")]
    pub parsed: usize,
    #[serde(rename = "eklenen")]
    pub inserted: usize,
    #[serde(rename = "atlanan")]
    pub skipped: usize,
    #[serde(rename = "hatali_satirlar")]
    pub row_errors: Vec<RowErrorDto>,
}

impl From<&ImportOutcome> for ImportDto {
    fn from(outcome: &ImportOutcome) -> ImportDto {
        ImportDto {
            format: outcome.format.clone(),
            parsed: outcome.parsed,
            inserted: outcome.saved.inserted,
            skipped: outcome.saved.skipped,
            row_errors: outcome.row_errors.iter().map(RowErrorDto::from).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HealthDto {
    #[serde(rename = "durum")]
    pub status: &'static str,
}
