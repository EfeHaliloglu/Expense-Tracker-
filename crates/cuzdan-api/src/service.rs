//! Servis katmanı: API'nin iş mantığı. HTTP, JSON ve async hakkında HİÇBİR şey bilmez.
//!
//! Handler'lar girdiyi ayrıştırıp bu fonksiyonları çağırır; fonksiyonlar `TransactionRepository`
//! portu üzerinden çalışır. Senkron oldukları için `spawn_blocking` içinde ve `InMemoryRepository`
//! ile testte doğrudan çağrılabilirler.

use cuzdan_core::budget::{Budget, BudgetStatus};
use cuzdan_core::currency::{Currency, convert_statement};
use cuzdan_core::month::YearMonth;
use cuzdan_core::report::{MonthlyReport, build_report, latest_month, with_category};
use cuzdan_core::repository::{RateStore, SaveSummary, TransactionRepository, import_transactions};
use cuzdan_core::rules::RuleSet;
use cuzdan_core::transaction::Transaction;
use cuzdan_import::error::RowError;
use cuzdan_import::parser::{StatementInput, StatementParser};
use cuzdan_import::registry::FormatRegistry;

use crate::error::ServiceError;

/// Sayfa başına varsayılan kayıt sayısı.
pub const DEFAULT_PAGE_SIZE: usize = 50;
/// Sayfa başına izin verilen en çok kayıt.
pub const MAX_PAGE_SIZE: usize = 200;

/// Doğrulanmış sayfalama isteği. Geçersiz değerle OLUŞTURULAMAZ (`new` doğrular).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    number: usize,
    size: usize,
}

impl PageRequest {
    /// `number` 1'den başlar. Verilmezse 1. sayfa ve 50 kayıt kullanılır.
    ///
    /// ```
    /// use cuzdan_api::service::PageRequest;
    ///
    /// let page = PageRequest::new(Some(2), Some(10)).unwrap();
    /// assert_eq!((page.number(), page.size()), (2, 10));
    /// assert!(PageRequest::new(Some(0), None).is_err());
    /// assert!(PageRequest::new(None, Some(10_000)).is_err());
    /// ```
    pub fn new(number: Option<usize>, size: Option<usize>) -> Result<PageRequest, ServiceError> {
        let number = number.unwrap_or(1);
        let size = size.unwrap_or(DEFAULT_PAGE_SIZE);
        if number == 0 {
            return Err(ServiceError::InvalidInput(
                "sayfa 1'den başlar (sayfa=0 geçersiz)".to_string(),
            ));
        }
        if size == 0 || size > MAX_PAGE_SIZE {
            return Err(ServiceError::InvalidInput(format!(
                "boyut 1 ile {MAX_PAGE_SIZE} arasında olmalı"
            )));
        }
        Ok(PageRequest { number, size })
    }

    pub fn number(&self) -> usize {
        self.number
    }

    pub fn size(&self) -> usize {
        self.size
    }
}

/// `GET /islemler` süzgeçleri.
#[derive(Debug, Clone, Default)]
pub struct TransactionFilter {
    pub month: Option<YearMonth>,
    pub category: Option<String>,
}

/// Bir sayfa işlem ve süzgece uyan toplam sayı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionPage {
    pub transactions: Vec<Transaction>,
    pub total: usize,
    pub page: PageRequest,
}

impl TransactionPage {
    /// Toplam sayfa sayısı (hiç kayıt yoksa 0).
    pub fn total_pages(&self) -> usize {
        self.total.div_ceil(self.page.size())
    }
}

/// Ay ve kategoriye göre süzülmüş işlemlerin istenen sayfasını verir.
pub fn list_transactions<R: TransactionRepository>(
    repo: &R,
    filter: &TransactionFilter,
    page: PageRequest,
) -> Result<TransactionPage, ServiceError> {
    let all = match filter.month {
        Some(month) => repo.find_by_month(month)?,
        None => repo.find_all()?,
    };

    // Süzgeç verilmezse hepsi, verilirse Türkçe harf duyarsız eşleşenler.
    let matching: Vec<&Transaction> = match filter.category.as_deref() {
        Some(wanted) => with_category(&all, wanted).collect(),
        None => all.iter().collect(),
    };
    let total = matching.len();

    // [OGREN] `skip` sayfa öncesini atlar, `take` sayfa boyutunu keser; yineleyiciler tembeldir,
    // atlanan elemanlar için iş yapılmaz. `saturating_mul`: `sayfa=18446744073709551615` gibi
    // bir değer taşma yapıp paniğe (debug) ya da yanlış sonuca (release) yol açmasın; çok büyük
    // sayfa numarası sadece boş sayfa döndürür.
    let start = (page.number() - 1).saturating_mul(page.size());
    // [OGREN] Burada `.cloned()` doğru çözüm: `all` bu fonksiyona ait yerel bir liste ve
    // dönüşte yok olacak; sayfadaki en çok 200 kaydı sahipli kopyalayıp döndürüyoruz. Tüm
    // listeyi kopyalamıyoruz, yalnızca sayfayı.
    let transactions = matching
        .into_iter()
        .skip(start)
        .take(page.size())
        .cloned()
        .collect();

    Ok(TransactionPage {
        transactions,
        total,
        page,
    })
}

/// Aylık rapor ve o ayın bütçe durumları.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportWithBudget {
    pub report: MonthlyReport,
    pub budget: Vec<BudgetStatus>,
}

/// Bir ayın raporunu kurar. O ayda hiç işlem yoksa `NoTransactions` (404): boş bir rapor,
/// yanlış yazılmış bir ayı "gider yok" diye gizlerdi.
pub fn monthly_report<R: TransactionRepository>(
    repo: &R,
    budget: &Budget,
    month: YearMonth,
) -> Result<ReportWithBudget, ServiceError> {
    let report = build_report(repo, month)?;
    if report.transaction_count == 0 {
        return Err(ServiceError::NoTransactions { month });
    }
    let statuses = budget.evaluate(&report);
    Ok(ReportWithBudget {
        report,
        budget: statuses,
    })
}

/// `GET /butce`: ay verilmezse depodaki en son ay.
pub fn budget_statuses<R: TransactionRepository>(
    repo: &R,
    budget: &Budget,
    requested: Option<YearMonth>,
) -> Result<(YearMonth, Vec<BudgetStatus>), ServiceError> {
    let month = match requested {
        Some(month) => month,
        None => latest_month(repo)?.ok_or(ServiceError::EmptyDatabase)?,
    };
    let report = build_report(repo, month)?;
    Ok((month, budget.evaluate(&report)))
}

/// Yüklenen ekstre dosyası.
#[derive(Debug, Clone, Copy)]
pub struct Upload<'a> {
    /// Dosya adı (uzantıdan Excel/CSV ayrımına yardım eder; boş olabilir).
    pub file_name: &'a str,
    pub bytes: &'a [u8],
    /// `None`: biçim içerikten otomatik algılanır.
    pub format: Option<&'a str>,
}

/// İçe aktarmanın sonucu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutcome {
    pub format: String,
    /// Ekstreden başarıyla okunan işlem sayısı.
    pub parsed: usize,
    pub saved: SaveSummary,
    pub row_errors: Vec<RowError>,
}

/// Ekstreyi okur, kuralları uygular ve depoya kaydeder (CLI'daki `ice-aktar` ile aynı akış).
pub fn import_statement<R: TransactionRepository + RateStore>(
    repo: &mut R,
    registry: &FormatRegistry,
    rules: &RuleSet,
    upload: Upload<'_>,
) -> Result<ImportOutcome, ServiceError> {
    if upload.bytes.is_empty() {
        return Err(ServiceError::EmptyUpload);
    }
    let input = StatementInput {
        file_name: upload.file_name,
        bytes: upload.bytes,
    };

    let parser: &dyn StatementParser = match upload.format {
        Some(name) => registry.by_name(name)?,
        None => registry.detect(&input)?,
    };
    let mut report = parser.parse(&input)?;
    let parsed = report.transactions.len();

    // Yabancı para birimli ekstre: işlem günü kuruyla TL'ye çevir (kur yoksa hiçbir şey kaydedilmez).
    if parser.currency() != Currency::Try {
        let rates = repo.load_rates()?;
        report.transactions = convert_statement(report.transactions, parser.currency(), &rates)?;
    }
    // [DIKKAT] Ekstre İÇERİĞİ (açıklama, tutar) günlüğe yazılmaz; yalnızca sayılar.
    tracing::info!(
        format = parser.name(),
        parsed,
        row_errors = report.errors.len(),
        "ekstre API ile yüklendi"
    );

    let saved = import_transactions(repo, rules, report.transactions)?;
    Ok(ImportOutcome {
        format: parser.name().to_string(),
        parsed,
        saved,
        row_errors: report.errors,
    })
}

/// Metinden ay okur: hatayı kullanıcıya anlaşılır `InvalidInput` yapar.
pub fn parse_month(text: &str) -> Result<YearMonth, ServiceError> {
    text.parse().map_err(|_| {
        ServiceError::InvalidInput(format!("'{text}' geçerli bir ay değil (örnek: 2026-11)"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use cuzdan_core::category::Category;
    use cuzdan_core::money::Money;
    use cuzdan_core::repository::InMemoryRepository;

    fn tx(
        date: (i32, u32, u32),
        description: &str,
        kurus: i64,
        category: Option<&str>,
    ) -> Transaction {
        Transaction::new(
            0,
            NaiveDate::from_ymd_opt(date.0, date.1, date.2).unwrap(),
            description.to_string(),
            Money::from_kurus(kurus),
            category.map(|name| Category::new(name).unwrap()),
        )
    }

    /// Kasım'da 7, Ekim'de 1 işlem.
    fn repo() -> InMemoryRepository {
        let mut repo = InMemoryRepository::new();
        let items: Vec<Transaction> = (1..=7)
            .map(|day| {
                tx(
                    (2026, 11, day),
                    &format!("ISLEM {day}"),
                    -1_000,
                    Some("Market"),
                )
            })
            .chain([tx((2026, 10, 15), "ESKI", -500, Some("Eğlence"))])
            .collect();
        repo.save_many(&items).unwrap();
        repo
    }

    fn page(number: usize, size: usize) -> PageRequest {
        PageRequest::new(Some(number), Some(size)).unwrap()
    }

    #[test]
    fn page_request_validates_bounds() {
        assert!(PageRequest::new(None, None).is_ok());
        assert!(PageRequest::new(Some(0), None).is_err());
        assert!(PageRequest::new(None, Some(0)).is_err());
        assert!(PageRequest::new(None, Some(MAX_PAGE_SIZE)).is_ok());
        assert!(PageRequest::new(None, Some(MAX_PAGE_SIZE + 1)).is_err());
    }

    #[test]
    fn pagination_slices_and_counts() {
        let repo = repo();
        let filter = TransactionFilter::default();

        let first = list_transactions(&repo, &filter, page(1, 3)).unwrap();
        assert_eq!(first.transactions.len(), 3);
        assert_eq!((first.total, first.total_pages()), (8, 3));

        let last = list_transactions(&repo, &filter, page(3, 3)).unwrap();
        assert_eq!(last.transactions.len(), 2);

        let beyond = list_transactions(&repo, &filter, page(99, 3)).unwrap();
        assert!(beyond.transactions.is_empty());
        assert_eq!(beyond.total, 8);
    }

    #[test]
    fn huge_page_number_does_not_overflow() {
        let repo = repo();
        let result =
            list_transactions(&repo, &TransactionFilter::default(), page(usize::MAX, 200)).unwrap();
        assert!(result.transactions.is_empty());
    }

    #[test]
    fn filters_by_month_and_category_ignoring_turkish_case() {
        let repo = repo();

        let november = TransactionFilter {
            month: Some("2026-11".parse().unwrap()),
            category: None,
        };
        assert_eq!(
            list_transactions(&repo, &november, page(1, 50))
                .unwrap()
                .total,
            7
        );

        let entertainment = TransactionFilter {
            month: None,
            category: Some("eglence".to_string()),
        };
        let result = list_transactions(&repo, &entertainment, page(1, 50)).unwrap();
        assert_eq!(result.total, 1);
        assert_eq!(result.transactions[0].description, "ESKI");
    }

    #[test]
    fn report_for_empty_month_is_not_found() {
        let month: YearMonth = "2020-01".parse().unwrap();
        let error = monthly_report(&repo(), &Budget::default(), month).unwrap_err();
        assert!(matches!(error, ServiceError::NoTransactions { .. }));
    }

    #[test]
    fn budget_defaults_to_latest_month_and_fails_on_empty_database() {
        let budget =
            Budget::from_toml_str("[[limit]]\nkategori = \"Market\"\naylik = \"100,00\"\n")
                .unwrap();

        let (month, statuses) = budget_statuses(&repo(), &budget, None).unwrap();
        assert_eq!(month.to_string(), "2026-11");
        assert_eq!(statuses.len(), 1);

        let empty = InMemoryRepository::new();
        assert!(matches!(
            budget_statuses(&empty, &budget, None),
            Err(ServiceError::EmptyDatabase)
        ));
    }

    #[test]
    fn parse_month_gives_a_friendly_error() {
        assert!(parse_month("2026-11").is_ok());
        let error = parse_month("kasim").unwrap_err();
        assert!(error.to_string().contains("2026-11"));
    }
}
