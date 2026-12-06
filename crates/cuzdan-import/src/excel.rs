//! Excel (`.xlsx` / `.xls`) ekstre okuyucusu: `calamine` ile hücreleri okuyup `Transaction`'a çevirir.
//!
//! `ConfigurableCsvParser` ile aynı sözleşmeyi (`StatementParser`) uygular; registry ikisini
//! aynı listede tutar. Hesaplama mantığı CSV ile ortak: başlık sütunlarını adla bulma, borç
//! gider / alacak gelir, satır hatalarını toplama. Fark yalnızca hücrenin KAYNAĞI: CSV'de her
//! şey metindir, Excel'de hücre sayı, tarih ya da metin olabilir (ADR 0011).

use std::io::Cursor;

use calamine::{Data, Range, Reader, Sheets, open_workbook_auto_from_rs};
use chrono::NaiveDate;

use crate::error::{ImportError, RowError, RowErrorKind};
use crate::format::{AmountLayout, ExcelFormatConfig};
use crate::parser::{Detection, ImportReport, StatementInput, StatementParser, magnitude};
use cuzdan_core::currency::Currency;
use cuzdan_core::error::MoneyParseError;
use cuzdan_core::money::Money;
use cuzdan_core::transaction::Transaction;

/// Zip (`.xlsx`) dosyasının ilk dört baytı.
const ZIP_MAGIC: [u8; 4] = [b'P', b'K', 0x03, 0x04];
/// Eski OLE2 (`.xls`) dosyasının ilk dört baytı.
const OLE_MAGIC: [u8; 4] = [0xD0, 0xCF, 0x11, 0xE0];

// [OGREN] Burada ilk kez bir ÖMÜR PARAMETRESİNİ tipte görüyoruz: `Cursor<&[u8]>`. Cursor,
// bellekteki baytlara "dosya gibi" okuma+konum verir (`Read + Seek`); calamine dosya yerine
// böyle bir şey kabul eder. Bayt dilimini ÖDÜNÇ aldığı için Cursor, baytlardan uzun yaşayamaz.
type Workbook<'a> = Sheets<Cursor<&'a [u8]>>;

/// `ExcelFormatConfig` ile beslenen Excel ekstre okuyucusu.
#[derive(Debug, Clone)]
pub struct ExcelParser {
    config: ExcelFormatConfig,
}

impl ExcelParser {
    pub fn new(config: ExcelFormatConfig) -> ExcelParser {
        ExcelParser { config }
    }

    /// Baytlar bir Excel dosyasına benziyor mu? İçeriğe bakar, uzantıya değil.
    fn looks_like_excel(bytes: &[u8]) -> bool {
        bytes.starts_with(&ZIP_MAGIC) || bytes.starts_with(&OLE_MAGIC)
    }

    fn open(bytes: &[u8]) -> Result<Workbook<'_>, ImportError> {
        open_workbook_auto_from_rs(Cursor::new(bytes))
            .map_err(|error| ImportError::Spreadsheet(error.to_string()))
    }

    /// Yapılandırmadaki sayfayı (ya da ilk sayfayı) okur.
    fn load_range(&self, bytes: &[u8]) -> Result<Range<Data>, ImportError> {
        let mut workbook = Self::open(bytes)?;
        let names = workbook.sheet_names();

        let sheet_name = match &self.config.sheet {
            Some(wanted) if names.contains(wanted) => wanted.clone(),
            Some(wanted) => {
                return Err(ImportError::MissingSheet {
                    wanted: wanted.clone(),
                    available: names.join(", "),
                });
            }
            None => names.first().cloned().ok_or(ImportError::EmptySheet)?,
        };

        workbook
            .worksheet_range(&sheet_name)
            .map_err(|error| ImportError::Spreadsheet(error.to_string()))
    }
}

impl StatementParser for ExcelParser {
    fn name(&self) -> &str {
        &self.config.name
    }

    fn kind(&self) -> &'static str {
        "Excel"
    }

    fn currency(&self) -> Currency {
        self.config.currency
    }

    fn describe(&self) -> String {
        let sheet = self.config.sheet.as_deref().unwrap_or("ilk sayfa");
        let layout = match &self.config.columns.amount {
            AmountLayout::Single { .. } => "tek tutar sütunu",
            AmountLayout::DebitCredit { .. } => "borç/alacak sütunları",
        };
        format!(
            ".xlsx/.xls, sayfa: {sheet}, metin tarih {}, {layout}, para birimi {}",
            self.config.date_format, self.config.currency
        )
    }

    fn detect(&self, input: &StatementInput<'_>) -> Detection {
        if !Self::looks_like_excel(input.bytes) {
            return Detection::none();
        }
        let Ok(range) = self.load_range(input.bytes) else {
            return Detection::none();
        };
        let Some(header_row) = range.rows().next() else {
            return Detection::none();
        };

        let present: Vec<String> = header_row.iter().map(cell_text).collect();
        Detection::from_columns(&self.config.columns.required_columns(), &present)
    }

    fn parse(&self, input: &StatementInput<'_>) -> Result<ImportReport, ImportError> {
        let range = self.load_range(input.bytes)?;
        let mut rows = range.rows();
        let header_row = rows.next().ok_or(ImportError::EmptySheet)?;
        let columns = self.resolve_columns(header_row)?;

        // Calamine yalnızca DOLU alanı döndürür (`start`); fiziksel Excel satır numarasını
        // bulmak için aralığın başlangıç satırını ekleriz. Kullanıcı bunu Excel'de görür.
        let first_row = range.start().map_or(0, |(row, _)| u64::from(row));

        let mut report = ImportReport::default();
        let mut next_id: u32 = 1;

        for (offset, row) in rows.enumerate() {
            if row.iter().all(is_blank) {
                continue;
            }
            // +1: başlık satırı, +1: Excel satırları 1'den başlar.
            let line = first_row + offset as u64 + 2;

            match self.parse_row(row, &columns, next_id) {
                Ok(transaction) => {
                    report.transactions.push(transaction);
                    next_id += 1;
                }
                Err(kind) => report.errors.push(RowError { line, kind }),
            }
        }

        Ok(report)
    }
}

/// Başlık satırından çözülmüş sütun sıraları.
struct Columns {
    date: usize,
    description: usize,
    amount: AmountColumns,
}

enum AmountColumns {
    Single(usize),
    DebitCredit { debit: usize, credit: usize },
}

impl ExcelParser {
    fn resolve_columns(&self, header_row: &[Data]) -> Result<Columns, ImportError> {
        let headers: Vec<String> = header_row.iter().map(cell_text).collect();
        let find = |name: &str| -> Result<usize, ImportError> {
            headers
                .iter()
                .position(|header| header == name)
                .ok_or_else(|| ImportError::MissingColumn(name.to_string()))
        };

        let mapping = &self.config.columns;
        let amount = match &mapping.amount {
            AmountLayout::Single { column } => AmountColumns::Single(find(column)?),
            AmountLayout::DebitCredit { debit, credit } => AmountColumns::DebitCredit {
                debit: find(debit)?,
                credit: find(credit)?,
            },
        };

        Ok(Columns {
            date: find(&mapping.date)?,
            description: find(&mapping.description)?,
            amount,
        })
    }

    fn parse_row(
        &self,
        row: &[Data],
        columns: &Columns,
        id: u32,
    ) -> Result<Transaction, RowErrorKind> {
        let date = self.parse_date(cell(row, columns.date))?;

        let description = cell_text(cell(row, columns.description));
        if description.is_empty() {
            return Err(RowErrorKind::EmptyDescription);
        }

        let amount = match &columns.amount {
            AmountColumns::Single(index) => {
                cell_amount(cell(row, *index))?.ok_or(RowErrorKind::NoAmount)?
            }
            AmountColumns::DebitCredit { debit, credit } => {
                match (
                    cell_amount(cell(row, *debit))?,
                    cell_amount(cell(row, *credit))?,
                ) {
                    (Some(debit), None) => -magnitude(debit),
                    (None, Some(credit)) => magnitude(credit),
                    (Some(_), Some(_)) => return Err(RowErrorKind::BothDebitAndCredit),
                    (None, None) => return Err(RowErrorKind::NoAmount),
                }
            }
        };

        Ok(Transaction::new(id, date, description, amount, None))
    }

    /// Tarih hücresi gerçek tarih, ISO metin ya da `date_format` ile yazılmış metin olabilir.
    fn parse_date(&self, cell: &Data) -> Result<NaiveDate, RowErrorKind> {
        let invalid = |value: String| RowErrorKind::InvalidDate {
            value,
            format: self.config.date_format.clone(),
        };

        match cell {
            Data::DateTime(value) => value
                .as_datetime()
                .map(|date_time| date_time.date())
                .ok_or_else(|| invalid(cell_text(cell))),
            Data::DateTimeIso(text) => text
                .get(..10)
                .and_then(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
                .ok_or_else(|| invalid(text.clone())),
            _ => {
                let text = cell_text(cell);
                NaiveDate::parse_from_str(&text, &self.config.date_format)
                    .map_err(|_| invalid(text))
            }
        }
    }
}

/// Satırda `index` sütunu yoksa (kısa satır) boş hücre gibi davranır.
fn cell(row: &[Data], index: usize) -> &Data {
    // [OGREN] `static` bir değere referans döndürebiliriz: program boyunca yaşar. Böylece
    // "hücre yok" durumu için her çağrıda yeni bir `Data::Empty` üretmek gerekmez.
    static EMPTY: Data = Data::Empty;
    row.get(index).unwrap_or(&EMPTY)
}

fn is_blank(cell: &Data) -> bool {
    match cell {
        Data::Empty => true,
        Data::String(text) => text.trim().is_empty(),
        _ => false,
    }
}

/// Hücreyi karşılaştırılabilir metne çevirir: sayı hücresi `3` (`3.0` değil) olarak yazılır.
fn cell_text(cell: &Data) -> String {
    match cell {
        Data::String(text) => text.trim().to_string(),
        Data::Empty => String::new(),
        Data::Float(value) if value.fract() == 0.0 => format!("{value:.0}"),
        other => other.to_string(),
    }
}

/// Tutar hücresini okur: boşsa `None`, sayı ya da Türkçe metinse `Some(Money)`.
fn cell_amount(cell: &Data) -> Result<Option<Money>, RowErrorKind> {
    match cell {
        _ if is_blank(cell) => Ok(None),
        Data::Int(value) => Ok(Some(integer_to_money(*value)?)),
        Data::Float(value) => Ok(Some(number_to_money(*value)?)),
        Data::String(text) => Ok(Some(text.trim().parse::<Money>()?)),
        other => Err(RowErrorKind::InvalidAmount(MoneyParseError::InvalidFormat(
            other.to_string(),
        ))),
    }
}

fn integer_to_money(value: i64) -> Result<Money, MoneyParseError> {
    value
        .checked_mul(100)
        .map(Money::from_kurus)
        .ok_or_else(|| MoneyParseError::Overflow(value.to_string()))
}

// [DIKKAT] PARA İÇİN `f64` YASAK, ama burada kaçınılmaz bir SINIR var: Excel sayı hücrelerini
// zaten ikili kayan nokta olarak saklar, `245.8` dosyada tam 245.8 DEĞİLDİR. Dosyadaki değeri
// ancak "kuruşa en yakın tutar" olarak yorumlayabiliriz. Bu yüzden `f64`, yalnızca bu sınır
// fonksiyonunda yaşar; ilk satırdan sonra her şey `Money` (tamsayı kuruş). Güvenlik ağı:
// değer kuruşun KATI olmalı (en fazla ~1e-6 sapma); `1.005` gibi 3 haneli değerler sessizce
// yuvarlanmaz, hata verir. Gerekçe: ADR 0011 ("Sınırlar").
fn number_to_money(value: f64) -> Result<Money, MoneyParseError> {
    const MAX_KURUS: f64 = 9.0e15; // i64'ün güvenle temsil ettiği (f64 mantisi: 2^53) aralık

    if !value.is_finite() {
        return Err(MoneyParseError::InvalidFormat(value.to_string()));
    }
    let scaled = value * 100.0;
    let rounded = scaled.round();

    if (scaled - rounded).abs() > 1e-6 {
        return Err(MoneyParseError::TooManyDecimals(value.to_string()));
    }
    if rounded.abs() >= MAX_KURUS {
        return Err(MoneyParseError::Overflow(value.to_string()));
    }
    Ok(Money::from_kurus(rounded as i64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::ColumnMapping;

    const FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/ornek_excel.xlsx");

    fn debit_credit_config() -> ExcelFormatConfig {
        ExcelFormatConfig {
            name: "test-excel".to_string(),
            sheet: None,
            date_format: "%d.%m.%Y".to_string(),
            currency: Currency::Try,
            columns: ColumnMapping {
                date: "Tarih".to_string(),
                description: "Açıklama".to_string(),
                amount: AmountLayout::DebitCredit {
                    debit: "Borç".to_string(),
                    credit: "Alacak".to_string(),
                },
            },
        }
    }

    fn input(bytes: &[u8]) -> StatementInput<'_> {
        StatementInput {
            file_name: "ekstre.xlsx",
            bytes,
        }
    }

    #[test]
    fn number_to_money_handles_binary_floats_exactly() {
        assert_eq!(number_to_money(245.8), Ok(Money::from_kurus(24_580)));
        assert_eq!(number_to_money(149.99), Ok(Money::from_kurus(14_999)));
        assert_eq!(number_to_money(0.1 + 0.2), Ok(Money::from_kurus(30)));
        assert_eq!(number_to_money(-12.5), Ok(Money::from_kurus(-1_250)));
        assert_eq!(number_to_money(0.0), Ok(Money::ZERO));
    }

    #[test]
    fn number_to_money_rejects_sub_kurus_and_non_finite_values() {
        assert!(matches!(
            number_to_money(1.005),
            Err(MoneyParseError::TooManyDecimals(_))
        ));
        assert!(matches!(
            number_to_money(f64::NAN),
            Err(MoneyParseError::InvalidFormat(_))
        ));
        assert!(matches!(
            number_to_money(f64::INFINITY),
            Err(MoneyParseError::InvalidFormat(_))
        ));
        assert!(matches!(
            number_to_money(1.0e20),
            Err(MoneyParseError::Overflow(_))
        ));
    }

    #[test]
    fn integer_cells_become_whole_lira() {
        assert_eq!(integer_to_money(50_000), Ok(Money::from_kurus(5_000_000)));
        assert!(integer_to_money(i64::MAX).is_err());
    }

    #[test]
    fn reads_the_fixture_with_dates_numbers_and_text_cells() {
        let parser = ExcelParser::new(debit_credit_config());
        let report = parser.parse(&input(FIXTURE)).expect("fixture okunur");

        // 4 geçerli satır (tarih/sayı hücreli 3 + metin hücreli 1), 2 hatalı satır.
        assert_eq!(report.transactions.len(), 4);
        assert_eq!(report.errors.len(), 2);

        let first = &report.transactions[0];
        assert_eq!(first.description, "MİGROS ATAŞEHİR");
        assert_eq!(first.date, NaiveDate::from_ymd_opt(2026, 11, 3).unwrap());
        assert_eq!(first.amount, Money::from_kurus(-24_580));

        assert_eq!(report.transactions[1].amount, Money::from_kurus(5_000_000));
        assert_eq!(report.transactions[2].amount, Money::from_kurus(-14_999));

        // Metin tarih ("07.11.2026") ve metin tutar ("312,40") de okunur.
        let text_row = &report.transactions[3];
        assert_eq!(text_row.date, NaiveDate::from_ymd_opt(2026, 11, 7).unwrap());
        assert_eq!(text_row.amount, Money::from_kurus(-31_240));
    }

    #[test]
    fn row_errors_carry_excel_row_numbers() {
        let parser = ExcelParser::new(debit_credit_config());
        let report = parser.parse(&input(FIXTURE)).unwrap();

        // Excel'de 6. satır (hem borç hem alacak) ve 7. satır (tarih "yarın").
        assert_eq!(report.errors[0].line, 6);
        assert_eq!(report.errors[0].kind, RowErrorKind::BothDebitAndCredit);
        assert_eq!(report.errors[1].line, 7);
        assert!(matches!(
            report.errors[1].kind,
            RowErrorKind::InvalidDate { .. }
        ));
    }

    #[test]
    fn detects_the_fixture_with_full_confidence() {
        let parser = ExcelParser::new(debit_credit_config());
        let detection = parser.detect(&input(FIXTURE));

        assert!(detection.confidence.is_full());
        assert!(detection.missing_columns.is_empty());
    }

    #[test]
    fn detection_lists_missing_columns_when_header_differs() {
        let mut config = debit_credit_config();
        config.columns.amount = AmountLayout::DebitCredit {
            debit: "Çıkan".to_string(),
            credit: "Alacak".to_string(),
        };
        let detection = ExcelParser::new(config).detect(&input(FIXTURE));

        assert_eq!(detection.confidence.percent(), 75);
        assert_eq!(detection.missing_columns, vec!["Çıkan".to_string()]);
    }

    #[test]
    fn plain_text_is_not_detected_and_does_not_panic() {
        let parser = ExcelParser::new(debit_credit_config());
        assert_eq!(
            parser
                .detect(&input(b"Tarih;A\xc3\xa7\xc4\xb1klama\n"))
                .confidence
                .percent(),
            0
        );
        assert_eq!(parser.detect(&input(b"")).confidence.percent(), 0);
    }

    #[test]
    fn corrupt_zip_is_a_clear_error_not_a_panic() {
        let parser = ExcelParser::new(debit_credit_config());
        // Zip imzası var ama içerik yok.
        let broken = [b'P', b'K', 0x03, 0x04, 0, 0, 0, 0];

        assert_eq!(parser.detect(&input(&broken)).confidence.percent(), 0);
        assert!(matches!(
            parser.parse(&input(&broken)),
            Err(ImportError::Spreadsheet(_))
        ));
    }

    #[test]
    fn missing_sheet_names_the_available_ones() {
        let mut config = debit_credit_config();
        config.sheet = Some("Yok".to_string());
        let error = ExcelParser::new(config).parse(&input(FIXTURE)).unwrap_err();

        assert!(error.to_string().contains("Ekstre"), "{error}");
    }

    #[test]
    fn missing_header_column_fails_the_whole_import() {
        let mut config = debit_credit_config();
        config.columns.date = "Gün".to_string();
        let error = ExcelParser::new(config).parse(&input(FIXTURE)).unwrap_err();

        assert!(matches!(error, ImportError::MissingColumn(name) if name == "Gün"));
    }
}
