//! Depo (repository) arayüzü: işlemlerin nasıl saklandığını gizleyen port.
//!
//! `TransactionRepository` bir trait'tir; iki implementasyonu var: bellekte (`InMemoryRepository`,
//! testler için) ve SQLite'ta (`sqlite::SqliteRepository`). Uygulama mantığı yalnızca trait'i
//! bilir. İlke: bağımlılık yönü çekirdeğe doğrudur, ayrıntı kenardadır (M07'de crate sınırı olacak).

use std::collections::HashSet;

use crate::alerts::{AlertKey, AlertLog};
use crate::category::Category;
use crate::currency::{DailyRate, RateTable};
use crate::error::RepositoryError;
use crate::fingerprint::fingerprints;
use crate::month::YearMonth;
use crate::rules::RuleSet;
use crate::transaction::Transaction;

/// `save_many` çağrısının sonucu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SaveSummary {
    /// Yeni kaydedilen işlem sayısı.
    pub inserted: usize,
    /// Parmak izi zaten kayıtlı olduğu için atlanan işlem sayısı.
    pub skipped: usize,
}

// [OGREN] Trait, "bir depo ne yapabilmeli" sözleşmesidir; nasıl yaptığı implementasyona aittir.
// Metodların `&self` / `&mut self` farkı sözleşmenin parçasıdır: okuma `&self` (aynı anda
// birçok okuyucu olabilir), yazma `&mut self` (aynı anda yalnızca BİR yazıcı; derleyici
// bunu denetler, bkz. "aynı anda tek değiştirici" kuralı).
// [KIYAS] C#'taki `interface ITransactionRepository` ile aynı rol. Fark: C#'ta çoğunlukla
// bağımlılık enjeksiyonu (DI) konteyneri somut tipi çalışma zamanında seçer; Rust'ta ise
// çoğunlukla derleme zamanında GENERİK parametreyle seçilir (aşağıda `import_transactions`).
// Çalışma zamanında seçim (`dyn`) M06'da gelecek.
/// İşlemleri kalıcı ya da geçici olarak saklayan bir depo.
pub trait TransactionRepository {
    /// İşlemleri kaydeder. Parmak izi (`fingerprint::fingerprints`) zaten kayıtlıysa o işlem
    /// atlanır. Depo her yeni kayda kendi `id`'sini verir; girdideki `id` yok sayılır.
    fn save_many(&mut self, transactions: &[Transaction]) -> Result<SaveSummary, RepositoryError>;

    /// Tüm işlemler, (tarih, id) sırasıyla.
    fn find_all(&self) -> Result<Vec<Transaction>, RepositoryError>;

    /// Verilen aydaki işlemler, (tarih, id) sırasıyla.
    fn find_by_month(&self, month: YearMonth) -> Result<Vec<Transaction>, RepositoryError>;

    /// Kategorisi olmayan işlemler, (tarih, id) sırasıyla.
    fn find_uncategorized(&self) -> Result<Vec<Transaction>, RepositoryError>;

    /// `id`'li işlemin kategorisini değiştirir (elle kategori atama, M08). İşlem bulunduysa
    /// `true`, böyle bir `id` yoksa `false` döner; yokluk hata değildir.
    ///
    /// Yalnızca kategori değişir: parmak izi (tarih, açıklama, tutar) aynı kalır, bu yüzden
    /// aynı ekstreyi yeniden içe aktarmak işlemi YENİDEN eklemez.
    fn set_category(&mut self, id: u32, category: &Category) -> Result<bool, RepositoryError>;

    // [TASARIM] Ayrı bir metot, `set_category(id, Option<&Category>)` değil: atamak ve kaldırmak
    // iki ayrı niyet. Mevcut çağıranların (CLI, TUI) hepsi atama yapıyor; `Option`'lı imza onları
    // `Some(..)` yazmaya zorlardı ve "yanlışlıkla `None` geçip kategoriyi silmek" mümkün olurdu.
    // Tek çağıran geri almadır (M16, ADR 0023).
    /// `id`'li işlemin kategorisini kaldırır (işlem yeniden "kategorisiz" olur). İşlem bulunduysa
    /// `true`, böyle bir `id` yoksa `false` döner.
    fn clear_category(&mut self, id: u32) -> Result<bool, RepositoryError>;

    // [TASARIM] Parmak izleri değil İŞLEMLER alınır: parmak izi deponun iç ayrıntısıdır ve
    // `save_many` de işlem alıp parmak izini kendisi hesaplar. Böylece "kaydetsem ne olurdu?"
    // sorusu, kaydın kendisiyle AYNI hesaptan cevaplanır (aynı ekstredeki tekrar sayacı dahil).
    // Tek çağıran içe aktarma önizlemesidir (M17): "zaten kayıtlı" sayısı kaydetmeden bilinir.
    /// Her işlem için, girdiyle aynı sırada: `save_many` bu işlemi ATLAR mıydı (parmak izi zaten
    /// kayıtlı mı)? Depoyu değiştirmez.
    fn already_saved(&self, transactions: &[Transaction]) -> Result<Vec<bool>, RepositoryError>;
}

// [OGREN] GENERİK FONKSİYON ve TRAIT SINIRI (trait bound): `R: TransactionRepository`
// "R, bu trait'i uygulayan herhangi bir tip olabilir" demektir. Derleyici bu fonksiyonu her
// somut `R` için AYRI AYRI derler (monomorphization, "statik dağıtım"): çağrılar doğrudan
// yapılır, çalışma zamanı maliyeti yoktur, satır içi (inline) olabilir. Bedeli: kod derlenmiş
// ikilide kopyalanır. M06'da `dyn Trait` (dinamik dağıtım) ile karşılaştıracağız.
// Aynı şeyin kısa yazımı: `repo: &mut impl TransactionRepository` ("impl Trait" argüman
// sözdizimi); fark, `R`'ye ismen başvurmanın (ör. `Vec<R>`) mümkün olmamasıdır.
// [KIYAS] C#'taki `void Import<R>(R repo) where R : ITransactionRepository` ile birebir.
/// Kuralları uygulayıp işlemleri depoya kaydeder: "içe aktarma" kullanım senaryosu.
///
/// Kategorisi boş işlemlere `rules` ile kategori atanır, sonra `repo.save_many` çağrılır.
/// Aynı işlemleri ikinci kez vermek çift kayıt üretmez (`SaveSummary::skipped` artar).
///
/// # Örnek
/// ```
/// use chrono::NaiveDate;
/// use cuzdan_core::money::Money;
/// use cuzdan_core::repository::{import_transactions, InMemoryRepository};
/// use cuzdan_core::rules::RuleSet;
/// use cuzdan_core::transaction::Transaction;
///
/// let date = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
/// let items = vec![Transaction::new(1, date, "MİGROS".to_string(), Money::from_kurus(-500), None)];
///
/// let mut repo = InMemoryRepository::new();
/// let rules = RuleSet::default();
///
/// let first = import_transactions(&mut repo, &rules, items.clone()).unwrap();
/// let second = import_transactions(&mut repo, &rules, items).unwrap();
/// assert_eq!((first.inserted, second.inserted, second.skipped), (1, 0, 1));
/// ```
pub fn import_transactions<R: TransactionRepository>(
    repo: &mut R,
    rules: &RuleSet,
    mut transactions: Vec<Transaction>,
) -> Result<SaveSummary, RepositoryError> {
    let categorized = rules.categorize_all(&mut transactions);
    // [OGREN] `tracing` kütüphane kodunda YALNIZCA olayı bildirir ("şu oldu"); nereye, hangi
    // biçimde yazılacağı (terminal, dosya, hiç) `main`'deki abonenin (subscriber) kararıdır.
    // `RUST_LOG=debug cargo run -- ...` ile açılır. Alanlar (`inserted = ..`) yapılandırılmıştır:
    // metne gömülmez, ayrı ayrı süzülebilir. Ekstre İÇERİĞİ (açıklama, tutar) asla loglanmaz
    // (CLAUDE.md gizlilik kuralı); yalnızca sayılar.
    tracing::debug!(
        total = transactions.len(),
        newly_categorized = categorized,
        "kurallar uygulandı"
    );

    let summary = repo.save_many(&transactions)?;
    tracing::info!(
        inserted = summary.inserted,
        skipped = summary.skipped,
        "işlemler kaydedildi"
    );
    Ok(summary)
}

// [TASARIM] Kurlar işlemlerden AYRI bir port: kur servisi (ağ) yalnızca `RateStore`'u, içe
// aktarım ve rapor ise `TransactionRepository`'yi bilir. Aynı SQLite nesnesi ikisini de uygular,
// ama bir bileşenin ihtiyacı olandan fazlasını görmemesi (arayüz ayrımı, ISP) testi de kolaylaştırır.
/// Günlük döviz kurlarının kalıcı önbelleği.
pub trait RateStore {
    /// Kurları kaydeder; aynı (para birimi, gün) varsa üzerine yazar. Yazılan kur sayısını döner.
    fn save_rates(&mut self, rates: &[DailyRate]) -> Result<usize, RepositoryError>;

    /// Bütün kurları okur.
    fn load_rates(&self) -> Result<RateTable, RepositoryError>;
}

/// Bellekte çalışan depo: testler için sahte (fake) bir implementasyon, diske hiç dokunmaz.
///
// [TASARIM] "Test dublörü" türleri: *stub* sabit cevap verir, *mock* çağrıları doğrular,
/// *fake* ise gerçekten çalışan basit bir alternatiftir. Bu bir fake: SQLite ile AYNI
/// sözleşmeyi (aynı test setiyle, `crates/cuzdan-store/tests/repository_contract.rs`) yerine getirir.
#[derive(Debug, Clone, Default)]
pub struct InMemoryRepository {
    stored: Vec<Transaction>,
    known_fingerprints: HashSet<String>,
    next_id: u32,
    rates: RateTable,
    claimed_alerts: HashSet<AlertKey>,
}

impl InMemoryRepository {
    pub fn new() -> InMemoryRepository {
        InMemoryRepository::default()
    }
}

/// (tarih, id) sırası: aynı gün içinde kaydedilme sırası korunur.
fn sorted_by_date_and_id(mut transactions: Vec<Transaction>) -> Vec<Transaction> {
    transactions.sort_by_key(|t| (t.date, t.id));
    transactions
}

impl TransactionRepository for InMemoryRepository {
    fn save_many(&mut self, transactions: &[Transaction]) -> Result<SaveSummary, RepositoryError> {
        let prints = fingerprints(transactions);
        let mut summary = SaveSummary::default();

        for (transaction, fingerprint) in transactions.iter().zip(prints) {
            // `HashSet::insert` yeni eklendiyse `true`, zaten varsa `false` döner:
            // "var mı diye bak, yoksa ekle" tek adımda (atomik) yapılır.
            if !self.known_fingerprints.insert(fingerprint) {
                summary.skipped += 1;
                continue;
            }

            self.next_id += 1;
            let mut stored = transaction.clone();
            stored.id = self.next_id;
            self.stored.push(stored);
            summary.inserted += 1;
        }

        Ok(summary)
    }

    fn find_all(&self) -> Result<Vec<Transaction>, RepositoryError> {
        Ok(sorted_by_date_and_id(self.stored.clone()))
    }

    fn set_category(&mut self, id: u32, category: &Category) -> Result<bool, RepositoryError> {
        // `iter_mut().find(..)`: değiştirilebilir ödünç; bulunan elemanın alanını yerinde değiştiririz.
        match self.stored.iter_mut().find(|t| t.id == id) {
            Some(transaction) => {
                // [OGREN] `Some(category.clone())`: depo kategorinin KENDİ kopyasını saklar.
                // Parametre ödünç (`&Category`) geldiği için sahipliği alamayız; saklamak için
                // kopya şart (ucuz: kısa bir `String`).
                transaction.category = Some(category.clone());
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn clear_category(&mut self, id: u32) -> Result<bool, RepositoryError> {
        match self.stored.iter_mut().find(|t| t.id == id) {
            Some(transaction) => {
                transaction.category = None;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn find_by_month(&self, month: YearMonth) -> Result<Vec<Transaction>, RepositoryError> {
        let matching = self
            .stored
            .iter()
            .filter(|t| month.contains(t.date))
            .cloned()
            .collect();
        Ok(sorted_by_date_and_id(matching))
    }

    fn find_uncategorized(&self) -> Result<Vec<Transaction>, RepositoryError> {
        let matching = self
            .stored
            .iter()
            .filter(|t| t.category.is_none())
            .cloned()
            .collect();
        Ok(sorted_by_date_and_id(matching))
    }

    fn already_saved(&self, transactions: &[Transaction]) -> Result<Vec<bool>, RepositoryError> {
        Ok(fingerprints(transactions)
            .iter()
            .map(|fingerprint| self.known_fingerprints.contains(fingerprint))
            .collect())
    }
}

impl RateStore for InMemoryRepository {
    fn save_rates(&mut self, rates: &[DailyRate]) -> Result<usize, RepositoryError> {
        for daily in rates {
            self.rates.insert(*daily);
        }
        Ok(rates.len())
    }

    fn load_rates(&self) -> Result<RateTable, RepositoryError> {
        Ok(self.rates.clone())
    }
}

impl AlertLog for InMemoryRepository {
    fn claim(&mut self, key: &AlertKey) -> Result<bool, RepositoryError> {
        // `HashSet::insert` yeni eklendiyse `true` döner: "yoksa ekle" tek adımda.
        Ok(self.claimed_alerts.insert(key.clone()))
    }

    fn release(&mut self, key: &AlertKey) -> Result<(), RepositoryError> {
        self.claimed_alerts.remove(key);
        Ok(())
    }
}
