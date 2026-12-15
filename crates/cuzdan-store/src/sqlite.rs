//! SQLite adaptörü: `TransactionRepository`'nin diskte kalıcı implementasyonu.
//!
//! Şema `PRAGMA user_version` ile sürümlenir (bkz. docs/kararlar/0008). Tarihler ISO 8601
//! metin (`2026-11-03`) olarak saklanır: metin sıralaması takvim sıralamasıyla aynıdır.

use std::path::Path;

use chrono::NaiveDate;
use rusqlite::{Connection, Transaction as SqlTransaction, params};

use cuzdan_core::alerts::{AlertKey, AlertLog};
use cuzdan_core::budget::BudgetLevel;
use cuzdan_core::category::Category;
use cuzdan_core::currency::{Currency, CurrencyAmount, DailyRate, Rate, RateTable};
use cuzdan_core::error::RepositoryError;
use cuzdan_core::fingerprint::fingerprints;
use cuzdan_core::money::Money;
use cuzdan_core::month::YearMonth;
use cuzdan_core::repository::{RateStore, SaveSummary, TransactionRepository};
use cuzdan_core::transaction::Transaction;

/// Şema sürümleri. `MIGRATIONS[0]` sürüm 1'i, `MIGRATIONS[1]` sürüm 2'yi kurar...
/// Var olan bir girdiyi ASLA değiştirme; yeni değişiklik için sona yeni bir girdi ekle.
const MIGRATIONS: [&str; 2] = [
    "
    CREATE TABLE transactions (
        id           INTEGER PRIMARY KEY AUTOINCREMENT,
        fingerprint  TEXT    NOT NULL UNIQUE,
        date         TEXT    NOT NULL,
        description  TEXT    NOT NULL,
        amount_kurus INTEGER NOT NULL,
        category     TEXT
    );
    CREATE INDEX idx_transactions_date ON transactions (date);
",
    // Sürüm 2 (M10): yabancı para orijinali, kur önbelleği ve gönderilmiş uyarılar.
    // `ALTER TABLE ... ADD COLUMN` mevcut satırları bozmaz: yeni sütunlar onlarda NULL olur
    // (yani "orijinal yok = TL işlemi"), eski veritabanları veri kaybetmeden yükselir.
    "
    ALTER TABLE transactions ADD COLUMN original_minor INTEGER;
    ALTER TABLE transactions ADD COLUMN original_currency TEXT;
    CREATE TABLE exchange_rates (
        currency   TEXT    NOT NULL,
        date       TEXT    NOT NULL,
        rate_micro INTEGER NOT NULL,
        PRIMARY KEY (currency, date)
    );
    CREATE TABLE sent_alerts (
        month    TEXT NOT NULL,
        category TEXT NOT NULL,
        level    TEXT NOT NULL,
        PRIMARY KEY (month, category, level)
    );
",
];

/// `SELECT` ile okunan işlem sütunları; `RawRow` bu sırayı bekler.
const TRANSACTION_COLUMNS: &str =
    "id, date, description, amount_kurus, category, original_minor, original_currency";

// [OGREN] `Drop`: bir değer kapsam dışına çıkınca Rust onun `drop` metodunu OTOMATİK çağırır.
// `Connection`'ın `Drop` implementasyonu veritabanı bağlantısını kapatır; `close()` çağırmayı
// unutmak diye bir şey yoktur. Aynı mekanizma dosya tutamaçları (`File`), kilitler (`MutexGuard`)
// ve bu dosyadaki işlem (`SqlTransaction`, geri alma) için de çalışır. Buna RAII denir.
// [KIYAS] C#'taki `IDisposable` + `using`'in dil düzeyinde, unutulamayan hâli.
/// Bir SQLite veritabanındaki işlemler.
#[derive(Debug)]
pub struct SqliteRepository {
    connection: Connection,
}

// [OGREN] `rusqlite::Error` dış bir tiptir, `RepositoryError` bizim tipimizdir. İkisinin de
// bu crate'in dışında olduğu durumda `From` yazamazdık (yetim kuralı, orphan rule); burada
// `RepositoryError` bizim ama M07'de `cuzdan-core`'a taşınınca bu dosya başka bir crate'te
// kalacak. Bu yüzden `From` yerine açık bir dönüştürücü fonksiyon kullanıyoruz.
fn storage_error(error: rusqlite::Error) -> RepositoryError {
    RepositoryError::Storage(error.to_string())
}

impl SqliteRepository {
    /// Dosyadaki veritabanını açar (yoksa oluşturur) ve şemayı güncel sürüme getirir.
    pub fn open(path: impl AsRef<Path>) -> Result<SqliteRepository, RepositoryError> {
        let connection = Connection::open(path).map_err(storage_error)?;
        SqliteRepository::from_connection(connection)
    }

    /// Bellekte, geçici bir veritabanı açar (testler için).
    pub fn open_in_memory() -> Result<SqliteRepository, RepositoryError> {
        let connection = Connection::open_in_memory().map_err(storage_error)?;
        SqliteRepository::from_connection(connection)
    }

    fn from_connection(mut connection: Connection) -> Result<SqliteRepository, RepositoryError> {
        migrate(&mut connection)?;
        Ok(SqliteRepository { connection })
    }

    /// Şu anki şema sürümü (`PRAGMA user_version`).
    pub fn schema_version(&self) -> Result<u32, RepositoryError> {
        read_user_version(&self.connection)
    }

    fn query_transactions(
        &self,
        sql: &str,
        parameters: &[&dyn rusqlite::ToSql],
    ) -> Result<Vec<Transaction>, RepositoryError> {
        let mut statement = self.connection.prepare_cached(sql).map_err(storage_error)?;

        // Satırları önce ham değerlere okuyoruz; bozuk veri kontrolü (tarih metni, negatif id)
        // aşağıda, `rusqlite::Error` olmayan kendi hatamızla yapılır.
        let rows = statement
            .query_map(parameters, |row| {
                Ok(RawRow {
                    id: row.get(0)?,
                    date: row.get(1)?,
                    description: row.get(2)?,
                    amount_kurus: row.get(3)?,
                    category: row.get(4)?,
                    original_minor: row.get(5)?,
                    original_currency: row.get(6)?,
                })
            })
            .map_err(storage_error)?;

        let mut transactions = Vec::new();
        for row in rows {
            let raw = row.map_err(storage_error)?;
            transactions.push(raw.into_transaction()?);
        }
        Ok(transactions)
    }
}

/// Veritabanından okunan, henüz doğrulanmamış satır.
struct RawRow {
    id: i64,
    date: String,
    description: String,
    amount_kurus: i64,
    category: Option<String>,
    original_minor: Option<i64>,
    original_currency: Option<String>,
}

impl RawRow {
    fn into_transaction(self) -> Result<Transaction, RepositoryError> {
        let id = u32::try_from(self.id)
            .map_err(|_| RepositoryError::CorruptRecord(format!("geçersiz id: {}", self.id)))?;
        let date = NaiveDate::parse_from_str(&self.date, "%Y-%m-%d").map_err(|_| {
            RepositoryError::CorruptRecord(format!("kayıt {id}: geçersiz tarih {:?}", self.date))
        })?;
        let category = match self.category {
            None => None,
            Some(name) => Some(Category::new(&name).map_err(|_| {
                RepositoryError::CorruptRecord(format!("kayıt {id}: boş kategori adı"))
            })?),
        };

        // İki sütun birlikte dolu ya da birlikte NULL olmalı; yarım kayıt bozuk veridir.
        let original = match (self.original_minor, self.original_currency) {
            (None, None) => None,
            (Some(minor), Some(code)) => {
                let currency: Currency = code.parse().map_err(|_| {
                    RepositoryError::CorruptRecord(format!(
                        "kayıt {id}: bilinmeyen para birimi {code:?}"
                    ))
                })?;
                Some(CurrencyAmount::new(minor, currency))
            }
            _ => {
                return Err(RepositoryError::CorruptRecord(format!(
                    "kayıt {id}: orijinal tutar ve para birimi birlikte olmalı"
                )));
            }
        };

        let mut transaction = Transaction::new(
            id,
            date,
            self.description,
            Money::from_kurus(self.amount_kurus),
            category,
        );
        transaction.original = original;
        Ok(transaction)
    }
}

fn read_user_version(connection: &Connection) -> Result<u32, RepositoryError> {
    connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(storage_error)
}

/// Veritabanını son şema sürümüne getirir. Her adım kendi işleminde (transaction) çalışır:
/// yarım kalan bir geçiş geride yarım şema bırakmaz.
fn migrate(connection: &mut Connection) -> Result<(), RepositoryError> {
    let current = read_user_version(connection)?;
    let supported = MIGRATIONS.len() as u32;
    tracing::debug!(current, supported, "şema sürümü okundu");

    if current > supported {
        return Err(RepositoryError::SchemaTooNew {
            found: current,
            supported,
        });
    }

    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = connection.transaction().map_err(storage_error)?;
        tx.execute_batch(sql).map_err(storage_error)?;
        // [DIKKAT] `PRAGMA user_version = ?` parametre kabul etmez; `pragma_update` değeri
        // güvenli biçimde yazar. Sürüm numarası bizim sabitimizden gelir, kullanıcıdan değil.
        tx.pragma_update(None, "user_version", index as u32 + 1)
            .map_err(storage_error)?;
        tx.commit().map_err(storage_error)?;
        tracing::info!(version = index + 1, "şema göçü uygulandı");
    }

    Ok(())
}

// [DIKKAT] İSİM ÇAKIŞMASI: rusqlite'ın `Transaction`'ı (veritabanı işlemi) ile bizim
// `cuzdan_core::transaction::Transaction`'ımız (banka hareketi) aynı adı taşıyor. İkisini aynı
// dosyada kullanmak için birini `as` ile yeniden adlandırıyoruz; okuyan herkes hangisinin
// hangisi olduğunu anlasın diye veritabanı olanı `SqlTransaction` yaptık.
// [OGREN] Neden ayrı bir fonksiyon? `prepare` ile oluşan `Statement`, `tx`'i ÖDÜNÇ tutar ve
// `Drop` ile kapanırken hâlâ ona bakar. Aynı fonksiyonda `tx.commit()` (tüketir) çağırmak
// "ödünç alınmışken taşıma" hatası verir (E0505, bkz. docs/ogrenme/M04). `insert_all`
// dönünce `Statement` düşer, ödünç biter, çağıran güvenle commit eder.
/// Parmak izi yeni olan işlemleri ekler; çakışanları atlar.
fn insert_all(
    tx: &SqlTransaction<'_>,
    transactions: &[Transaction],
    fingerprints: &[String],
) -> Result<SaveSummary, RepositoryError> {
    let mut insert = tx
        .prepare_cached(
            "INSERT INTO transactions
                 (fingerprint, date, description, amount_kurus, category, original_minor, original_currency)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (fingerprint) DO NOTHING",
        )
        .map_err(storage_error)?;

    let mut summary = SaveSummary::default();
    for (transaction, fingerprint) in transactions.iter().zip(fingerprints) {
        let changed = insert
            .execute(params![
                fingerprint,
                transaction.date.to_string(),
                transaction.description,
                transaction.amount.kurus(),
                transaction.category.as_ref().map(|c| c.name()),
                transaction.original.map(|original| original.minor()),
                transaction
                    .original
                    .map(|original| original.currency().code()),
            ])
            .map_err(storage_error)?;

        // `ON CONFLICT DO NOTHING`: çakışmada 0 satır etkilenir.
        if changed == 1 {
            summary.inserted += 1;
        } else {
            summary.skipped += 1;
        }
    }

    Ok(summary)
}

impl TransactionRepository for SqliteRepository {
    // [OGREN] `tx.commit()` `self` alır: işlemi TÜKETİR. Commit'ten sonra `tx` artık yoktur,
    // yani "commit edilmiş bir işleme sorgu yazmak" derlenmez; yanlış kullanım tip sistemiyle
    // imkânsız kılınmıştır. `tx` commit'lenmeden kapsam dışına çıkarsa `Drop` çalışır ve
    // işlem GERİ ALINIR (rollback): bir satırda hata olursa yarım batch diske yazılmaz.
    // [KIYAS] C#'ta `using var tx = ...; tx.Commit();` yazarsın; Commit'i unutursan da,
    // commit'ten sonra kullanırsan da derleyici sessizdir. Rust bunu derleme zamanında zorlar.
    fn save_many(&mut self, transactions: &[Transaction]) -> Result<SaveSummary, RepositoryError> {
        let prints = fingerprints(transactions);

        let tx = self.connection.transaction().map_err(storage_error)?;
        let summary = insert_all(&tx, transactions, &prints)?;
        tx.commit().map_err(storage_error)?;

        Ok(summary)
    }

    fn find_all(&self) -> Result<Vec<Transaction>, RepositoryError> {
        self.query_transactions(
            &format!("SELECT {TRANSACTION_COLUMNS} FROM transactions ORDER BY date, id"),
            &[],
        )
    }

    fn find_by_month(&self, month: YearMonth) -> Result<Vec<Transaction>, RepositoryError> {
        let start = month.first_day().to_string();

        match month.next() {
            Some(next) => self.query_transactions(
                &format!(
                    "SELECT {TRANSACTION_COLUMNS} FROM transactions
                     WHERE date >= ?1 AND date < ?2 ORDER BY date, id"
                ),
                &[&start, &next.first_day().to_string()],
            ),
            // Desteklenen son ay: üst sınır yok.
            None => self.query_transactions(
                &format!(
                    "SELECT {TRANSACTION_COLUMNS} FROM transactions WHERE date >= ?1 ORDER BY date, id"
                ),
                &[&start],
            ),
        }
    }

    fn set_category(&mut self, id: u32, category: &Category) -> Result<bool, RepositoryError> {
        // `execute` etkilenen satır sayısını döner: 0 = böyle bir id yok.
        let changed = self
            .connection
            .execute(
                "UPDATE transactions SET category = ?1 WHERE id = ?2",
                rusqlite::params![category.name(), id],
            )
            .map_err(storage_error)?;
        Ok(changed > 0)
    }

    fn clear_category(&mut self, id: u32) -> Result<bool, RepositoryError> {
        let changed = self
            .connection
            .execute(
                "UPDATE transactions SET category = NULL WHERE id = ?1",
                rusqlite::params![id],
            )
            .map_err(storage_error)?;
        Ok(changed > 0)
    }

    fn find_uncategorized(&self) -> Result<Vec<Transaction>, RepositoryError> {
        self.query_transactions(
            &format!(
                "SELECT {TRANSACTION_COLUMNS} FROM transactions
                 WHERE category IS NULL ORDER BY date, id"
            ),
            &[],
        )
    }

    // [TASARIM] Parmak izi başına bir sorgu: `fingerprint` sütunu `UNIQUE` olduğu için SQLite onun
    // için kendiliğinden bir indeks tutar ve her sorgu bir indeks aramasıdır. Hazırlanmış ifade
    // (`prepare_cached`) bir kez derlenir. Tek bir `WHERE fingerprint IN (…)` sorgusu da olurdu ama
    // SQLite'ın parametre sınırına (varsayılan 32.766) takılmamak için parçalara bölmek gerekirdi;
    // birkaç yüz satırlık bir ekstrede bu fark ölçülemez.
    fn already_saved(&self, transactions: &[Transaction]) -> Result<Vec<bool>, RepositoryError> {
        let mut exists = self
            .connection
            .prepare_cached("SELECT EXISTS (SELECT 1 FROM transactions WHERE fingerprint = ?1)")
            .map_err(storage_error)?;
        fingerprints(transactions)
            .iter()
            .map(|fingerprint| {
                exists
                    .query_row(params![fingerprint], |row| row.get::<_, bool>(0))
                    .map_err(storage_error)
            })
            .collect()
    }
}

impl RateStore for SqliteRepository {
    fn save_rates(&mut self, rates: &[DailyRate]) -> Result<usize, RepositoryError> {
        let tx = self.connection.transaction().map_err(storage_error)?;
        {
            // `ON CONFLICT DO UPDATE` (upsert): kurum düzeltme yayımlarsa eski kurun üzerine yazılır.
            let mut upsert = tx
                .prepare_cached(
                    "INSERT INTO exchange_rates (currency, date, rate_micro) VALUES (?1, ?2, ?3)
                     ON CONFLICT (currency, date) DO UPDATE SET rate_micro = excluded.rate_micro",
                )
                .map_err(storage_error)?;
            for daily in rates {
                upsert
                    .execute(params![
                        daily.currency.code(),
                        daily.date.to_string(),
                        daily.rate.micro()
                    ])
                    .map_err(storage_error)?;
            }
        }
        tx.commit().map_err(storage_error)?;
        Ok(rates.len())
    }

    fn load_rates(&self) -> Result<RateTable, RepositoryError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT currency, date, rate_micro FROM exchange_rates")
            .map_err(storage_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(storage_error)?;

        let mut table = RateTable::new();
        for row in rows {
            let (code, date, micro) = row.map_err(storage_error)?;
            let corrupt = |what: &str| {
                RepositoryError::CorruptRecord(format!("kur kaydı ({code} {date}): {what}"))
            };
            let currency: Currency = code
                .parse()
                .map_err(|_| corrupt("bilinmeyen para birimi"))?;
            let day = NaiveDate::parse_from_str(&date, "%Y-%m-%d")
                .map_err(|_| corrupt("geçersiz tarih"))?;
            let rate = Rate::from_micro(micro).ok_or_else(|| corrupt("kur pozitif olmalı"))?;
            let daily =
                DailyRate::new(day, currency, rate).map_err(|_| corrupt("TRY için kur olamaz"))?;
            table.insert(daily);
        }
        Ok(table)
    }
}

/// Seviyeyi veritabanında saklanan metne çevirir. `match`'te joker yok: yeni seviye eklenirse
/// burası derlenmez ve saklama biçimini bilerek seçmek zorunda kalırız.
fn level_code(level: BudgetLevel) -> &'static str {
    match level {
        BudgetLevel::Ok => "normal",
        BudgetLevel::Warning => "uyari",
        BudgetLevel::Exceeded => "asildi",
    }
}

impl AlertLog for SqliteRepository {
    fn claim(&mut self, key: &AlertKey) -> Result<bool, RepositoryError> {
        // Tek atomik komut: kayıt varsa 0 satır etkilenir. İki süreç aynı anda denese de
        // birkaçı değil, yalnızca BİRİ `true` alır (veritabanı birincil anahtarı garanti eder).
        let changed = self
            .connection
            .execute(
                "INSERT INTO sent_alerts (month, category, level) VALUES (?1, ?2, ?3)
                 ON CONFLICT DO NOTHING",
                params![
                    key.month.to_string(),
                    key.category.name(),
                    level_code(key.level)
                ],
            )
            .map_err(storage_error)?;
        Ok(changed == 1)
    }

    fn release(&mut self, key: &AlertKey) -> Result<(), RepositoryError> {
        self.connection
            .execute(
                "DELETE FROM sent_alerts WHERE month = ?1 AND category = ?2 AND level = ?3",
                params![
                    key.month.to_string(),
                    key.category.name(),
                    level_code(key.level)
                ],
            )
            .map_err(storage_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn sample(description: &str) -> Transaction {
        let date = NaiveDate::from_ymd_opt(2026, 11, 3).expect("geçerli tarih");
        Transaction::new(
            0,
            date,
            description.to_string(),
            Money::from_kurus(-100),
            None,
        )
    }

    #[test]
    fn new_database_is_migrated_to_latest_version() {
        let repo = SqliteRepository::open_in_memory().unwrap();
        assert_eq!(repo.schema_version().unwrap(), MIGRATIONS.len() as u32);
    }

    #[test]
    fn data_survives_closing_and_reopening_the_file() {
        // [OGREN] `tempdir()` bir klasör oluşturur ve DEĞİŞKEN düşünce (Drop) siler.
        let dir = tempdir().unwrap();
        let path = dir.path().join("test.db");

        {
            let mut repo = SqliteRepository::open(&path).unwrap();
            repo.save_many(&[sample("KALICI")]).unwrap();
        } // `repo` burada düşer: bağlantı kapanır (Drop).

        let reopened = SqliteRepository::open(&path).unwrap();
        assert_eq!(reopened.find_all().unwrap().len(), 1);
        assert_eq!(reopened.schema_version().unwrap(), MIGRATIONS.len() as u32);
    }

    #[test]
    fn reimporting_after_reopen_still_skips_duplicates() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("test.db");

        SqliteRepository::open(&path)
            .unwrap()
            .save_many(&[sample("A")])
            .unwrap();
        let summary = SqliteRepository::open(&path)
            .unwrap()
            .save_many(&[sample("A")])
            .unwrap();

        assert_eq!((summary.inserted, summary.skipped), (0, 1));
    }

    #[test]
    fn migrating_twice_is_a_noop() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection).unwrap();
        migrate(&mut connection).unwrap();
        assert_eq!(
            read_user_version(&connection).unwrap(),
            MIGRATIONS.len() as u32
        );
    }

    #[test]
    fn refuses_database_from_a_newer_program_version() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.pragma_update(None, "user_version", 99).unwrap();

        assert_eq!(
            migrate(&mut connection),
            Err(RepositoryError::SchemaTooNew {
                found: 99,
                supported: MIGRATIONS.len() as u32
            })
        );
    }

    #[test]
    fn reports_corrupt_dates_instead_of_panicking() {
        let repo = SqliteRepository::open_in_memory().unwrap();
        repo.connection
            .execute(
                "INSERT INTO transactions (fingerprint, date, description, amount_kurus)
                 VALUES ('x', 'dün', 'BOZUK', 1)",
                [],
            )
            .unwrap();

        assert!(matches!(
            repo.find_all(),
            Err(RepositoryError::CorruptRecord(_))
        ));
    }

    #[test]
    fn fingerprint_column_is_unique_at_database_level() {
        // Uygulama kodu hata yapsa bile veritabanı çift kaydı reddeder (son savunma hattı).
        let repo = SqliteRepository::open_in_memory().unwrap();
        let insert = "INSERT INTO transactions (fingerprint, date, description, amount_kurus)
                      VALUES ('ayni', '2026-11-03', 'X', 1)";
        repo.connection.execute(insert, []).unwrap();
        assert!(repo.connection.execute(insert, []).is_err());
    }

    // [OGREN] Göç testi: GERÇEK bir eski veritabanı (sürüm 1 şeması ve içinde veri) kurup yeni kodla
    // açıyoruz. "Boş veritabanında migrasyon çalışıyor" testi bunu yakalamaz: asıl risk, kullanıcının
    // elindeki dolu eski dosyanın yükseltilirken verisini kaybetmesidir.
    #[test]
    fn upgrades_a_populated_version_1_database_without_losing_data() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("eski.db");
        {
            let connection = Connection::open(&path).unwrap();
            connection.execute_batch(MIGRATIONS[0]).unwrap();
            connection.pragma_update(None, "user_version", 1).unwrap();
            connection
                .execute(
                    "INSERT INTO transactions (fingerprint, date, description, amount_kurus, category)
                     VALUES ('eski|0', '2026-10-05', 'ESKI KAYIT', -2500, 'Market')",
                    [],
                )
                .unwrap();
        }

        let repo = SqliteRepository::open(&path).unwrap();
        assert_eq!(repo.schema_version().unwrap(), MIGRATIONS.len() as u32);
        let all = repo.find_all().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].description, "ESKI KAYIT");
        assert_eq!(all[0].amount.kurus(), -2_500);
        assert_eq!(all[0].original, None);
    }

    #[test]
    fn half_filled_original_columns_are_reported_as_corrupt() {
        let repo = SqliteRepository::open_in_memory().unwrap();
        repo.connection
            .execute(
                "INSERT INTO transactions (fingerprint, date, description, amount_kurus, original_minor)
                 VALUES ('y', '2026-11-03', 'YARIM', 1, 500)",
                [],
            )
            .unwrap();
        assert!(matches!(
            repo.find_all(),
            Err(RepositoryError::CorruptRecord(_))
        ));
    }
}
