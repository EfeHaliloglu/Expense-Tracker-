//! Ekstre ayrıştırma: dosya baytları → `Transaction` listesi + satır hataları.
//!
//! `StatementParser` trait'i "bayt ver, işlem al" sözleşmesidir; ayrıca dosyanın kendi
//! biçimine ne kadar benzediğini söyler (`detect`), böylece `registry` doğru parser'ı seçer.
//! Parser dosya AÇMAZ: baytları (`StatementInput`) alır. Dosyayı okumak CLI'ın işidir, böylece
//! parser belleğe yazılmış veriyle test edilebilir. `ConfigurableCsvParser` CSV, `excel`
//! modülündeki `ExcelParser` Excel biçimlerini okur. İlke: docs/kararlar/0004, 0005, 0011.

use chrono::NaiveDate;
use csv::{ReaderBuilder, StringRecord, Trim};

use crate::error::{ConfigError, ImportError, RowError, RowErrorKind};
use crate::format::{AmountLayout, FormatConfig};
use cuzdan_core::currency::Currency;
use cuzdan_core::money::Money;
use cuzdan_core::transaction::Transaction;

// [TASARIM] "Hataları toplamak ile ilk hatada durmak": 500 satırlık bir ekstrede 3. satır
// bozuksa kullanıcı 497 geçerli satırı da görmek ister. Bu yüzden satır hataları `Err` olarak
// fırlatılmaz, sonuç nesnesinde birikir; yalnızca TÜM dosyayı anlamsız kılan sorunlar
// (başlıkta beklenen sütun yok) `Err` döner. Ayrıntı: docs/kararlar/0004.
/// Bir ekstre okumasının sonucu: geçerli işlemler ve hatalı satırlar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    pub transactions: Vec<Transaction>,
    pub errors: Vec<RowError>,
}

/// Okunmak üzere verilen dosya: adı ve ham baytları. Hiçbir şey çözülmemiştir; kodlama
/// (CSV) ya da zip yapısı (Excel) parser'ın kendi işidir.
#[derive(Debug, Clone, Copy)]
pub struct StatementInput<'a> {
    /// Yalnızca bilgi ve hata mesajı için; algılama içeriğe bakar, uzantıya GÜVENMEZ
    /// (bir banka `.csv` uzantılı dosyaya Excel koyabilir).
    pub file_name: &'a str,
    pub bytes: &'a [u8],
}

// [TASARIM] Güven puanı 0-100 arası tamsayı: "bu dosya sana ne kadar benziyor?". Kesirli
// sayı (`f64`) kullanmadık: eşitlik ve sıralama kesin olsun, iki parser'ın "aynı puan"ı
// gerçekten aynı anlamına gelsin. 100 = beklenen TÜM sütunlar bulundu.
/// Bir parser'ın bir dosyayı ne kadar tanıdığı (0-100).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Confidence(u8);

impl Confidence {
    pub const NONE: Confidence = Confidence(0);
    pub const FULL: Confidence = Confidence(100);

    /// `found` / `total` oranını 0-100'e çevirir (aşağı yuvarlar: %99,9 "tam" sayılmasın).
    pub fn from_ratio(found: usize, total: usize) -> Confidence {
        if total == 0 {
            return Confidence::NONE;
        }
        // `found > total` olamaz ama yine de 100'ü aşmayı engelleriz.
        let percent = (found.min(total) * 100) / total;
        Confidence(u8::try_from(percent).unwrap_or(100))
    }

    pub fn percent(self) -> u8 {
        self.0
    }

    pub fn is_full(self) -> bool {
        self == Confidence::FULL
    }
}

impl std::fmt::Display for Confidence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "%{}", self.0)
    }
}

/// `detect` sonucu: puan ve dosyada bulunamayan sütunlar (hata mesajında "en yakın biçim,
/// şu sütunlar eksik" demek için).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub confidence: Confidence,
    pub missing_columns: Vec<String>,
}

impl Detection {
    /// Hiç tanınmadı (dosya türü bile uymuyor).
    pub fn none() -> Detection {
        Detection {
            confidence: Confidence::NONE,
            missing_columns: Vec::new(),
        }
    }

    /// Başlık sütunlarına göre puan: bulunanların oranı.
    pub fn from_columns(required: &[&str], present: &[String]) -> Detection {
        let missing_columns: Vec<String> = required
            .iter()
            .filter(|name| !present.iter().any(|header| header == **name))
            .map(|name| (*name).to_string())
            .collect();

        Detection {
            confidence: Confidence::from_ratio(
                required.len() - missing_columns.len(),
                required.len(),
            ),
            missing_columns,
        }
    }
}

// [OGREN] Trait, "bu yetenekleri sağlayan her tip" için bir sözleşmedir. `&self` "nesneyi
// yalnızca ödünç al" demektir. Bu trait bilerek DYN UYUMLU (dyn compatible, eski adıyla
// object safe) yazıldı: hiçbir metodu generic değil, hiçbiri `Self` döndürmüyor ve `Self: Sized`
// gerektirmiyor. Bu yüzden `Box<dyn StatementParser>` olarak tutulabilir (bkz. `registry`).
// Bir metot `fn parse<R: Read>(&self, r: R)` gibi generic olsaydı derleyici `dyn` kullanımını
// reddederdi (E0038): vtable'da her `R` için ayrı bir giriş olamaz.
// [KIYAS] C#'taki `interface IStatementParser`'a çok benzer; farkı, C#'ta arayüz üzerinden
// çağrı HER ZAMAN dinamik, Rust'ta ise sen seçersin: generic (`T: Trait`, derleme zamanı) ya da
// `dyn Trait` (çalışma zamanı).
// [OGREN] `: Send + Sync` bir ÜST-TRAIT (supertrait) sınırıdır: "StatementParser uygulayan her tip
// ayrıca Send ve Sync de olmak zorunda". `Box<dyn StatementParser>` içinde somut tip SİLİNDİĞİ
// için derleyici onun iş parçacığı güvenli olup olmadığını bilemez; sınırı trait'e koyarak
// `dyn StatementParser`'ın kendisinin `Send + Sync` olduğunu söyleriz. Bu olmadan `FormatRegistry`
// (içinde `Vec<Box<dyn StatementParser>>` var) bir web sunucusunda iş parçacıkları arasında
// paylaşılamaz (E0277, bkz. docs/ogrenme/M09). Bedeli: ileride yazılacak her ayrıştırıcı
// iş parçacığı güvenli olmalı (ör. içinde `Rc` ya da `RefCell` tutamaz); mevcutlar yalnızca
// düz veri tuttuğu için otomatik olarak sağlar.
// [KIYAS] C#'ta "thread-safe mi?" bir belgelendirme meselesidir; Rust'ta tipin bir ÖZELLİĞİdir
// ve derleyici denetler (`Send`/`Sync` "işaretçi trait"lerdir: metodu yok, yalnızca söz verir).
/// Ham ekstre dosyasını işlemlere çeviren her şey için sözleşme.
pub trait StatementParser: Send + Sync {
    /// `--bicim` ile seçilen ad.
    fn name(&self) -> &str;

    /// Biçim türü: `"CSV"` ya da `"Excel"` (`cuzdan bicimler` çıktısı için).
    fn kind(&self) -> &'static str;

    /// Tek satırlık insan okur açıklama (`cuzdan bicimler` çıktısı için).
    fn describe(&self) -> String;

    /// Dosyanın başına bakıp bu biçime ne kadar benzediğini söyler. Dosyayı TAMAMEN ayrıştırmaz,
    /// yalnızca başlığı inceler; hata vermez (okunamayan dosya = puan 0).
    fn detect(&self, input: &StatementInput<'_>) -> Detection;

    /// Ekstredeki tutarların para birimi. `parse` tutarları BU birimin enç küçük biriminde (kuruş,
    /// cent) verir; TL'ye çevirmek çağıranın işidir (`cuzdan_core::currency::convert_statement`),
    /// çünkü kurlar ağdan/depodan gelir ve ayrıştırıcı ağı/depoyu bilmemeli.
    // [OGREN] Varsayılan gövdeli trait metodu: uygulayan tip yazmazsa bu çalışır (C#'taki
    // "default interface method"). `dyn` uyumluluğu bozulmaz: `self` alıyor, generic değil.
    fn currency(&self) -> Currency {
        Currency::Try
    }

    /// Dosyayı ayrıştırır. Hatalı satırlar `ImportReport::errors` içinde toplanır;
    /// `Err`, yalnızca dosyanın tamamının okunamaz olduğu durumlarda döner.
    fn parse(&self, input: &StatementInput<'_>) -> Result<ImportReport, ImportError>;
}

/// `FormatConfig` ile beslenen CSV ekstre ayrıştırıcısı.
#[derive(Debug, Clone)]
pub struct ConfigurableCsvParser {
    config: FormatConfig,
    // Ayırıcı bir kez doğrulanıp bayta çevrilir; ayrıştırma sırasında tekrar kontrol gerekmez.
    delimiter: u8,
}

impl ConfigurableCsvParser {
    // [TASARIM] "Parse, don't validate": `new` yapılandırmayı bir kez doğrular. Başarılı
    // dönen bir `ConfigurableCsvParser` her zaman geçerli bir ayırıcıya sahiptir; sonraki
    // metodlar bunu yeniden sorgulamaz. Alan (`delimiter`) özel (private) olduğu için
    // dışarıdan doğrulamayı atlayarak geçersiz bir parser üretmek mümkün değildir.
    /// Yapılandırmayı doğrulayıp parser kurar. Yapılandırmanın sahipliğini alır.
    pub fn new(config: FormatConfig) -> Result<Self, ConfigError> {
        let c = config.delimiter;
        let is_usable = c.is_ascii() && c != '"' && c != '\n' && c != '\r';
        if !is_usable {
            return Err(ConfigError::InvalidDelimiter(c));
        }

        Ok(ConfigurableCsvParser {
            delimiter: c as u8,
            config,
        })
    }
}

// [TASARIM] Sütun adını sıra numarasıyla birlikte saklıyoruz: satır kısaysa hata mesajı
// "hangi sütun eksik" sorusunu yanıtlamalı. Ad yalnızca kurulumda bir kez kopyalanır.
/// Başlık satırında bulunan bir sütun: sıra numarası (0'dan başlar) ve yapılandırmadaki adı.
#[derive(Debug)]
struct Column {
    index: usize,
    name: String,
}

/// Başlık satırına göre çözülmüş sütunlar.
#[derive(Debug)]
struct ResolvedColumns {
    date: Column,
    description: Column,
    amount: ResolvedAmount,
}

/// `AmountLayout`'un çözülmüş hâli: sütun adları yerine `Column`'lar.
#[derive(Debug)]
enum ResolvedAmount {
    Single(Column),
    DebitCredit { debit: Column, credit: Column },
}

impl StatementParser for ConfigurableCsvParser {
    fn name(&self) -> &str {
        &self.config.name
    }

    fn kind(&self) -> &'static str {
        "CSV"
    }

    fn currency(&self) -> Currency {
        self.config.currency
    }

    fn describe(&self) -> String {
        let layout = match &self.config.columns.amount {
            AmountLayout::Single { .. } => "tek tutar sütunu",
            AmountLayout::DebitCredit { .. } => "borç/alacak sütunları",
        };
        format!(
            "ayırıcı '{}', kodlama {}, tarih {}, {}, para birimi {}",
            self.config.delimiter,
            self.config.encoding.name(),
            self.config.date_format,
            layout,
            self.config.currency
        )
    }

    fn detect(&self, input: &StatementInput<'_>) -> Detection {
        // Kodlama çözülemiyorsa bu biçim değildir (UTF-8 beklerken Windows-1254 dosyası gibi).
        let Ok(content) = self.config.encoding.decode(input.bytes) else {
            return Detection::none();
        };
        // İkili dosyalar (Excel/zip) metin gibi okunup yanlışlıkla eşleşmesin.
        if content.contains('\0') {
            return Detection::none();
        }

        let mut reader = ReaderBuilder::new()
            .delimiter(self.delimiter)
            .has_headers(true)
            .flexible(true)
            .trim(Trim::All)
            .from_reader(content.as_bytes());
        let Ok(headers) = reader.headers() else {
            return Detection::none();
        };

        let present: Vec<String> = headers.iter().map(str::to_string).collect();
        Detection::from_columns(&self.config.columns.required_columns(), &present)
    }

    fn parse(&self, input: &StatementInput<'_>) -> Result<ImportReport, ImportError> {
        let content = self.config.encoding.decode(input.bytes)?;
        self.parse_text(&content)
    }
}

impl ConfigurableCsvParser {
    /// Çözülmüş metni ayrıştırır. Trait'in `parse`'ı baytları çözüp bunu çağırır; testler
    /// kodlama adımını atlayıp doğrudan buraya metin verir.
    pub fn parse_text(&self, content: &str) -> Result<ImportReport, ImportError> {
        // [OGREN] `content.as_bytes()` bir `&[u8]` verir ve `&[u8]`, `Read` trait'ini
        // uygular; yani csv okuyucusu bellekteki bir metni dosya gibi okuyabilir.
        // Parser'ın dosya yerine `&str` almasının test kolaylığı bu sayededir.
        let mut reader = ReaderBuilder::new()
            .delimiter(self.delimiter)
            .has_headers(true)
            // Eksik/fazla alanlı satırı csv kütüphanesi yerine biz raporlarız (satır
            // numaralı ve hangi sütunun eksik olduğunu söyleyen bir mesajla).
            .flexible(true)
            .trim(Trim::All)
            .from_reader(content.as_bytes());

        let columns = self.resolve_columns(reader.headers()?)?;

        let mut report = ImportReport::default();
        let mut next_id: u32 = 1;

        for result in reader.records() {
            match result {
                Ok(record) => {
                    // csv, başlık satırını 1 sayar; boş satırlar atlandığı için sıra numarası
                    // değil `position().line()` fiziksel satırı verir.
                    let line = record.position().map_or(0, |position| position.line());

                    match self.parse_row(&record, &columns, next_id) {
                        Ok(transaction) => {
                            report.transactions.push(transaction);
                            next_id += 1;
                        }
                        Err(kind) => report.errors.push(RowError { line, kind }),
                    }
                }
                Err(error) => {
                    let line = error.position().map_or(0, |position| position.line());
                    let kind = RowErrorKind::Malformed(error.to_string());
                    report.errors.push(RowError { line, kind });
                }
            }
        }

        Ok(report)
    }
}

impl ConfigurableCsvParser {
    /// Yapılandırmadaki sütun adlarını başlık satırında arar ve `Column`'a çevirir.
    fn resolve_columns(&self, headers: &StringRecord) -> Result<ResolvedColumns, ImportError> {
        let mapping = &self.config.columns;

        let amount = match &mapping.amount {
            AmountLayout::Single { column } => {
                ResolvedAmount::Single(find_column(headers, column)?)
            }
            AmountLayout::DebitCredit { debit, credit } => ResolvedAmount::DebitCredit {
                debit: find_column(headers, debit)?,
                credit: find_column(headers, credit)?,
            },
        };

        Ok(ResolvedColumns {
            date: find_column(headers, &mapping.date)?,
            description: find_column(headers, &mapping.description)?,
            amount,
        })
    }

    /// Tek bir kaydı `Transaction`'a çevirir. Başarısızlık nedeni `RowErrorKind` olarak döner.
    fn parse_row(
        &self,
        record: &StringRecord,
        columns: &ResolvedColumns,
        id: u32,
    ) -> Result<Transaction, RowErrorKind> {
        let date_text = field(record, &columns.date)?;
        let date =
            NaiveDate::parse_from_str(date_text, &self.config.date_format).map_err(|_| {
                RowErrorKind::InvalidDate {
                    value: date_text.to_string(),
                    // [OGREN] `.clone()` burada doğru çözüm: hata değeri biçim dizesinin KENDİ
                    // kopyasını taşımalı, çünkü hata, parser'dan uzun yaşayabilir. Ödünç alırsak
                    // hata tipine bir ömür parametresi bulaşırdı (bkz. ADR 0004).
                    format: self.config.date_format.clone(),
                }
            })?;

        let description = field(record, &columns.description)?;
        if description.is_empty() {
            return Err(RowErrorKind::EmptyDescription);
        }

        let amount = match &columns.amount {
            // `?` burada `MoneyParseError`'ı `RowErrorKind::InvalidAmount`'a çevirir
            // (`#[from]` sayesinde).
            ResolvedAmount::Single(column) => field(record, column)?.parse::<Money>()?,
            ResolvedAmount::DebitCredit { debit, credit } => {
                parse_debit_credit(field(record, debit)?, field(record, credit)?)?
            }
        };

        Ok(Transaction::new(
            id,
            date,
            description.to_string(),
            amount,
            None,
        ))
    }
}

/// Başlık satırında `name` adlı sütunun sırasını bulur.
///
/// [DIKKAT] Karşılaştırma harfi harfine yapılır. `"AÇIKLAMA"` ile `"Açıklama"` farklıdır;
/// Türkçe büyük/küçük harf dönüşümü (`I`/`ı`, `İ`/`i`) tuzaklı olduğundan, "akıllı"
/// eşleştirme yerine yapılandırmanın başlıkla birebir uymasını istiyoruz.
fn find_column(headers: &StringRecord, name: &str) -> Result<Column, ImportError> {
    headers
        .iter()
        .position(|header| header == name)
        .map(|index| Column {
            index,
            name: name.to_string(),
        })
        .ok_or_else(|| ImportError::MissingColumn(name.to_string()))
}

// [OGREN] İLK ÖMÜR (LIFETIME) ANOTASYONUMUZ. Fonksiyon iki referans alıp bir referans
// döndürüyor; derleyici dönen `&str`'nin hangisinden ödünç alındığını bilemez (E0106).
// `'r` bir etikettir: "dönen metin, `record` ne kadar yaşıyorsa o kadar geçerlidir".
// `column`'a ömür vermedik çünkü sonuç ondan ödünç ALMIYOR; yalnızca adı hata mesajında
// kopyalanıyor. Derleyicinin önerdiği `'a` her ikisini birbirine bağlardı, gereksiz
// kısıt olurdu. Ayrıntı: docs/ogrenme/M02 "Derleyici günlüğü".
// [KIYAS] C#'ta GC her referansı canlı tutar, bu soru hiç sorulmaz. Rust'ta ise "bu
// referans, gösterdiği veriden uzun yaşayabilir mi?" sorusunu derleyici sorar ve
// sonucu derleme zamanında kanıtlar.
/// Kayıttan `column`'daki alanı alır. Satır kısaysa hangi sütunun eksik olduğunu söyler.
fn field<'r>(record: &'r StringRecord, column: &Column) -> Result<&'r str, RowErrorKind> {
    record
        .get(column.index)
        .ok_or_else(|| RowErrorKind::MissingField {
            column: column.name.clone(),
        })
}

/// Borç/Alacak çiftinden işaretli tutar üretir: borç gider (negatif), alacak gelir (pozitif).
fn parse_debit_credit(debit_text: &str, credit_text: &str) -> Result<Money, RowErrorKind> {
    match (debit_text.is_empty(), credit_text.is_empty()) {
        (false, true) => Ok(-magnitude(debit_text.parse::<Money>()?)),
        (true, false) => Ok(magnitude(credit_text.parse::<Money>()?)),
        (false, false) => Err(RowErrorKind::BothDebitAndCredit),
        (true, true) => Err(RowErrorKind::NoAmount),
    }
}

// [DIKKAT] Bazı bankalar borcu `-245,80` biçiminde, bazıları `245,80` biçiminde yazar.
// Sütunun anlamı (borç = gider) işaretten önce gelir, o yüzden önce mutlak değer alınır.
/// Tutarın işaretini atar.
pub(crate) fn magnitude(money: Money) -> Money {
    if money.is_negative() { -money } else { money }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::Encoding;
    use crate::format::ColumnMapping;

    fn single_amount_config(delimiter: char) -> FormatConfig {
        FormatConfig {
            name: "test".to_string(),
            delimiter,
            date_format: "%d.%m.%Y".to_string(),
            encoding: Encoding::Utf8,
            currency: Currency::Try,
            columns: ColumnMapping {
                date: "Tarih".to_string(),
                description: "Açıklama".to_string(),
                amount: AmountLayout::Single {
                    column: "Tutar".to_string(),
                },
            },
        }
    }

    fn debit_credit_config() -> FormatConfig {
        FormatConfig {
            columns: ColumnMapping {
                date: "Tarih".to_string(),
                description: "Açıklama".to_string(),
                amount: AmountLayout::DebitCredit {
                    debit: "Borç".to_string(),
                    credit: "Alacak".to_string(),
                },
            },
            ..single_amount_config(';')
        }
    }

    fn parse_with(config: FormatConfig, content: &str) -> ImportReport {
        let parser = ConfigurableCsvParser::new(config).expect("geçerli yapılandırma");
        parser.parse_text(content).expect("başlıklar geçerli")
    }

    #[test]
    fn parses_single_amount_column() {
        let content = "Tarih;Açıklama;Tutar\n03.11.2026;MİGROS;-245,80\n04.11.2026;MAAŞ;1.000,00\n";
        let report = parse_with(single_amount_config(';'), content);

        assert!(report.errors.is_empty());
        assert_eq!(report.transactions.len(), 2);
        assert_eq!(report.transactions[0].amount, Money::from_kurus(-24_580));
        assert_eq!(report.transactions[0].description, "MİGROS");
        assert_eq!(report.transactions[1].amount, Money::from_kurus(100_000));
        assert!(report.transactions[0].is_expense());
    }

    #[test]
    fn debit_becomes_negative_and_credit_positive() {
        let content = "Tarih;Açıklama;Borç;Alacak\n03.11.2026;A;10,00;\n04.11.2026;B;;25,50\n";
        let report = parse_with(debit_credit_config(), content);

        assert!(report.errors.is_empty());
        assert_eq!(report.transactions[0].amount, Money::from_kurus(-1000));
        assert_eq!(report.transactions[1].amount, Money::from_kurus(2550));
    }

    #[test]
    fn debit_sign_in_file_does_not_flip_meaning() {
        // Bazı bankalar borcu zaten eksi işaretiyle yazar; yine de gider olmalı.
        let content = "Tarih;Açıklama;Borç;Alacak\n03.11.2026;A;-10,00;\n";
        let report = parse_with(debit_credit_config(), content);
        assert_eq!(report.transactions[0].amount, Money::from_kurus(-1000));
    }

    #[test]
    fn handles_quoted_fields_with_commas_and_comma_delimiter() {
        let mut config = single_amount_config(',');
        config.date_format = "%Y-%m-%d".to_string();
        let content = "Tarih,Açıklama,Tutar\n2026-11-03,\"KAFE, TATLI\",\"-85,50 TL\"\n";
        let report = parse_with(config, content);

        assert_eq!(report.transactions[0].description, "KAFE, TATLI");
        assert_eq!(report.transactions[0].amount, Money::from_kurus(-8550));
    }

    #[test]
    fn column_order_follows_header_not_position() {
        let content = "Tutar;Tarih;Açıklama\n-5,00;03.11.2026;X\n";
        let report = parse_with(single_amount_config(';'), content);
        assert_eq!(report.transactions[0].description, "X");
        assert_eq!(report.transactions[0].amount, Money::from_kurus(-500));
    }

    #[test]
    fn assigns_sequential_ids_to_valid_rows_only() {
        let content = "Tarih;Açıklama;Tutar\n\
                       03.11.2026;A;-1,00\n\
                       bozuk;B;-2,00\n\
                       05.11.2026;C;-3,00\n";
        let report = parse_with(single_amount_config(';'), content);
        let ids: Vec<u32> = report.transactions.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![1, 2]);
    }

    #[test]
    fn collects_row_errors_with_physical_line_numbers() {
        let content = "Tarih;Açıklama;Tutar\n\
                       03.11.2026;A;-1,00\n\
                       31.02.2026;B;-2,00\n\
                       05.11.2026;C;abc\n\
                       06.11.2026;;-4,00\n\
                       07.11.2026;E;-5,00\n";
        let report = parse_with(single_amount_config(';'), content);

        assert_eq!(report.transactions.len(), 2);
        assert_eq!(report.errors.len(), 3);

        assert_eq!(report.errors[0].line, 3);
        assert!(matches!(
            report.errors[0].kind,
            RowErrorKind::InvalidDate { .. }
        ));
        assert_eq!(report.errors[1].line, 4);
        assert!(matches!(
            report.errors[1].kind,
            RowErrorKind::InvalidAmount(_)
        ));
        assert_eq!(report.errors[2].line, 5);
        assert_eq!(report.errors[2].kind, RowErrorKind::EmptyDescription);
    }

    #[test]
    fn reports_debit_credit_conflicts() {
        let content = "Tarih;Açıklama;Borç;Alacak\n\
                       03.11.2026;A;1,00;2,00\n\
                       04.11.2026;B;;\n";
        let report = parse_with(debit_credit_config(), content);

        assert!(report.transactions.is_empty());
        assert_eq!(report.errors[0].kind, RowErrorKind::BothDebitAndCredit);
        assert_eq!(report.errors[1].kind, RowErrorKind::NoAmount);
    }

    #[test]
    fn short_row_names_the_missing_column() {
        let content = "Tarih;Açıklama;Tutar\n03.11.2026;A\n";
        let report = parse_with(single_amount_config(';'), content);

        assert_eq!(
            report.errors[0].kind,
            RowErrorKind::MissingField {
                column: "Tutar".to_string()
            }
        );
    }

    #[test]
    fn skips_blank_lines_and_trims_whitespace() {
        let content = "Tarih;Açıklama;Tutar\n\n 03.11.2026 ; MİGROS ; -1,00 \n\n";
        let report = parse_with(single_amount_config(';'), content);

        assert!(report.errors.is_empty());
        assert_eq!(report.transactions[0].description, "MİGROS");
    }

    #[test]
    fn missing_header_column_fails_whole_import() {
        let parser = ConfigurableCsvParser::new(single_amount_config(';')).unwrap();
        let result = parser.parse_text("Tarih;Açıklama;Miktar\n03.11.2026;A;1,00\n");

        assert!(matches!(
            result,
            Err(ImportError::MissingColumn(name)) if name == "Tutar"
        ));
    }

    #[test]
    fn empty_input_reports_missing_column_not_panic() {
        let parser = ConfigurableCsvParser::new(single_amount_config(';')).unwrap();
        assert!(parser.parse_text("").is_err());
    }

    #[test]
    fn header_only_file_gives_empty_report() {
        let report = parse_with(single_amount_config(';'), "Tarih;Açıklama;Tutar\n");
        assert_eq!(report, ImportReport::default());
    }

    #[test]
    fn rejects_unusable_delimiters() {
        for bad in ['"', '\n', 'ş'] {
            assert_eq!(
                ConfigurableCsvParser::new(single_amount_config(bad)).unwrap_err(),
                ConfigError::InvalidDelimiter(bad)
            );
        }
    }
}
