//! Ekranların ihtiyaç duyduğu veriyi depodan tek seferde toplayan saf yükleme fonksiyonu.
//!
//! Burada iced yok, iş parçacığı yok: depo port'u (`TransactionRepository`) alınır, değer döner.
//! Arka planda çalıştırma işi `app` modülünde. Bu ayrım sayesinde yükleme mantığı bellekteki
//! depoyla (`InMemoryRepository`) sıradan bir birim testiyle sınanır.

use std::sync::Arc;

use chrono::NaiveDate;
use cuzdan_core::budget::{Budget, BudgetStatus};
use cuzdan_core::error::RepositoryError;
use cuzdan_core::money::Money;
use cuzdan_core::month::YearMonth;
use cuzdan_core::report::MonthlyReport;
use cuzdan_core::repository::{RateStore, TransactionRepository};
use cuzdan_core::transaction::Transaction;

use crate::chart::SpendingSeries;
use crate::inbox::InboxData;
use crate::rates;
use crate::table::TableData;

/// Bir ay için ekranda gösterilecek her şey. Yüklendikten sonra değişmez (yalnızca okunur).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// Gösterilen ay.
    pub month: YearMonth,
    /// Depodaki en eski işlemin ayı: ay seçici bundan geriye gitmez.
    pub earliest_month: YearMonth,
    /// Depodaki en yeni işlemin ayı: ay seçici bundan ileri gitmez.
    pub latest_month: YearMonth,
    /// Ayın raporu (önceki ayla karşılaştırma dahil).
    pub report: MonthlyReport,
    /// Bütçe durumları, en riskliden en az riskliye.
    pub budget: Vec<BudgetStatus>,
    /// Birikimli harcama grafiğinin verisi (bu ay ve geçen ay).
    // [TASARIM] Kategori çubukları ve bütçe göstergeleri burada SAKLANMAZ: onlar yalnızca
    // `report` ve `budget` alanlarından türer ve görünüm onları her çizimde ucuzca (birkaç satır)
    // yeniden kurar (`chart::category_bars`). Birikimli seri ise iki ayın BÜTÜN işlemlerine
    // ihtiyaç duyar; işlemler anlık görüntüde tutulmadığı için seri yüklenirken bir kez hesaplanır.
    pub spending: SpendingSeries,
    /// İşlemler tablosunun verisi: bu ayın işlemleri ve arama anahtarları (arka planda kurulur).
    pub table: TableData,
    /// Kategorisiz kutusunun verisi: BÜTÜN aylardaki kategorisizler ve kategori kullanımı.
    pub inbox: InboxData,
    /// Bu aydaki kategorisiz işlem sayısı ve toplamı.
    pub month_uncategorized: Uncategorized,
    /// Bütün aylardaki kategorisiz işlem sayısı (kenar çubuğundaki rozet).
    pub all_uncategorized: usize,
    /// Depodaki toplam işlem sayısı (kenar çubuğundaki durum satırı).
    pub transaction_count: usize,
    /// Depodaki en yeni kurun tarihi (kenar çubuğundaki "Kurlar" satırı; hiç kur yoksa `None`).
    pub latest_rate: Option<NaiveDate>,
}

/// Kategorisiz işlemlerin özeti.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Uncategorized {
    /// İşlem sayısı.
    pub count: usize,
    /// Tutarların toplamı (giderler negatif).
    pub total: Money,
}

/// Yüklemenin sonucu: depo boşsa gösterilecek ay da yoktur.
// [OGREN] `Arc<Snapshot>`: bu değer arayüze bir MESAJ içinde gider ve iced mesajları kopyalar
// (`Clone`). `Arc` (atomik sayaçlı paylaşımlı işaretçi) kopyalanınca veri değil yalnızca sayaç
// kopyalanır; anlık görüntü ne kadar büyük olursa olsun mesaj ucuz kalır. "Atomik", sayacın
// iş parçacıkları arasında güvenle artırılabildiği anlamına gelir: yükleme arka planda,
// gösterim arayüz iş parçacığında yapılır (bkz. M09, `Arc`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    /// Depoda hiç işlem yok: ilk açılış ekranı.
    Empty,
    /// En az bir işlem var.
    Ready(Arc<Snapshot>),
}

/// Depodan bir ayın verisini toplar. `month` verilmezse en yeni işlemin ayı seçilir. `today`,
/// sürmekte olan ayın grafiğinin nerede kesileceğini belirler.
///
/// Verilen ay depodaki aralığın dışındaysa en yakın sınıra çekilir: ekran hiçbir zaman veri
/// olmayan bir yöne "kayamaz".
///
/// # Örnek
/// ```
/// use cuzdan_core::budget::Budget;
/// use cuzdan_core::repository::InMemoryRepository;
/// use cuzdan_gui::data::{load, Loaded};
///
/// let repo = InMemoryRepository::new();
/// let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
/// assert_eq!(load(&repo, &Budget::default(), None, today).unwrap(), Loaded::Empty);
/// ```
pub fn load<R: TransactionRepository + RateStore>(
    repo: &R,
    budget: &Budget,
    month: Option<YearMonth>,
    today: NaiveDate,
) -> Result<Loaded, RepositoryError> {
    // [TASARIM] Tek bir `find_all` ile her şeyi (aralık, sayılar, rapor) aynı veriden hesaplıyoruz.
    // Ayrı sorgular (ay için `find_by_month`, sayılar için ayrı sayımlar) daha az satır okurdu ama
    // aralarında başka bir süreç (ör. `cuzdan ice-aktar`) yazarsa ekrandaki sayılar birbirini
    // tutmazdı. 100.000 işlemde bunun maliyeti M15'te ölçülecek; gerekirse depo port'una sayım
    // sorguları eklenir.
    let transactions = repo.find_all()?;

    // `find_all` (tarih, id) sıralı döner: ilk eleman en eski, son eleman en yeni işlemdir.
    let (Some(first), Some(last)) = (transactions.first(), transactions.last()) else {
        return Ok(Loaded::Empty);
    };
    let earliest_month = YearMonth::of(first.date);
    let latest_month = YearMonth::of(last.date);

    // [OGREN] `clamp(min, max)`: değeri aralığa sıkıştırır. `YearMonth` `Ord` türettiği için
    // (yıl, ay) sırasıyla karşılaştırılabilir ve `clamp` bedavaya gelir (`Ord` trait'inin
    // varsayılan metodu). Bkz. docs/ogrenme/M05 (`Ord`).
    let month = month
        .unwrap_or(latest_month)
        .clamp(earliest_month, latest_month);

    let report = MonthlyReport::build(month, &transactions);
    let mut budget_statuses = budget.evaluate(&report);
    // `BudgetStatus`'un `Ord`'u "en ciddi olan en büyük" der (bkz. core `budget`). Ekranda en
    // riskli üstte olsun diye TERS sıralıyoruz: `b.cmp(a)` karşılaştırmanın yönünü çevirir.
    // `sort_by_key(|s| Reverse(s))` de olurdu ama anahtar bir referans olduğu için ömür
    // sorununa girer; iki elemanı alan karşılaştırma closure'u daha sade.
    budget_statuses.sort_by(|a, b| b.cmp(a));

    let month_uncategorized = transactions
        .iter()
        .filter(|t| month.contains(t.date) && t.category.is_none())
        .fold(Uncategorized::default(), |acc, t| Uncategorized {
            count: acc.count + 1,
            total: acc.total + t.amount,
        });
    let all_uncategorized = transactions.iter().filter(|t| t.category.is_none()).count();
    let spending = SpendingSeries::build(month, today, &transactions);
    let inbox = InboxData::build(&transactions);
    let transaction_count = transactions.len();
    // Kurlar ayrı bir tablo ve günde birkaç satır: yıllarca birikse bile birkaç bin satır.
    let latest_rate = rates::latest_date(&repo.load_rates()?);

    // [OGREN] SON KULLANIMDAN SONRA TAŞIMA (move): yukarıdaki her hesap `transactions`'ı ödünç
    // aldı (`&transactions`, `.iter()`). Artık ona başka ihtiyaç yok; `into_iter` vektörün
    // SAHİPLİĞİNİ alır ve ayın işlemlerini kopyalamadan yeni vektöre taşır, kalanları bırakır
    // (düşürür, drop). `.iter().filter(..).cloned()` aynı sonucu verirdi ama her işlemin
    // açıklamasını ve kategorisini kopyalardı. Bu satırdan sonra `transactions` kullanılamaz:
    // derleyici "value used after move" der.
    let month_transactions: Vec<Transaction> = transactions
        .into_iter()
        .filter(|t| month.contains(t.date))
        .collect();

    Ok(Loaded::Ready(Arc::new(Snapshot {
        month,
        earliest_month,
        latest_month,
        report,
        budget: budget_statuses,
        spending,
        table: TableData::new(month_transactions),
        inbox,
        month_uncategorized,
        all_uncategorized,
        transaction_count,
        latest_rate,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cuzdan_core::category::Category;
    use cuzdan_core::repository::InMemoryRepository;
    use cuzdan_core::transaction::Transaction;

    fn tx(id: u32, date: (i32, u32, u32), kurus: i64, category: Option<&str>) -> Transaction {
        Transaction::new(
            id,
            NaiveDate::from_ymd_opt(date.0, date.1, date.2).unwrap(),
            format!("İŞLEM {id}"),
            Money::from_kurus(kurus),
            category.map(|name| Category::new(name).unwrap()),
        )
    }

    fn repo_with(transactions: &[Transaction]) -> InMemoryRepository {
        let mut repo = InMemoryRepository::new();
        repo.save_many(transactions).unwrap();
        repo
    }

    fn month(text: &str) -> YearMonth {
        text.parse().unwrap()
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
    }

    fn ready(loaded: Loaded) -> Arc<Snapshot> {
        match loaded {
            Loaded::Ready(snapshot) => snapshot,
            Loaded::Empty => panic!("veri bekleniyordu"),
        }
    }

    #[test]
    fn defaults_to_latest_month_and_reports_the_range() {
        let repo = repo_with(&[
            tx(1, (2026, 10, 3), -1_000, Some("Market")),
            tx(2, (2026, 12, 9), -2_000, Some("Market")),
        ]);
        let snapshot = ready(load(&repo, &Budget::default(), None, today()).unwrap());
        assert_eq!(snapshot.month, month("2026-12"));
        assert_eq!(snapshot.earliest_month, month("2026-10"));
        assert_eq!(snapshot.latest_month, month("2026-12"));
        assert_eq!(snapshot.transaction_count, 2);
    }

    #[test]
    fn requested_month_outside_the_data_is_clamped() {
        let repo = repo_with(&[tx(1, (2026, 11, 3), -1_000, None)]);
        let budget = Budget::default();
        let later = ready(load(&repo, &budget, Some(month("2027-03")), today()).unwrap());
        let earlier = ready(load(&repo, &budget, Some(month("2025-01")), today()).unwrap());
        assert_eq!(later.month, month("2026-11"));
        assert_eq!(earlier.month, month("2026-11"));
    }

    #[test]
    fn counts_uncategorized_for_the_month_and_overall() {
        let repo = repo_with(&[
            tx(1, (2026, 11, 3), -1_000, None),
            tx(2, (2026, 12, 9), -2_500, None),
            tx(3, (2026, 12, 10), -7_500, None),
            tx(4, (2026, 12, 11), -9_000, Some("Market")),
        ]);
        let snapshot =
            ready(load(&repo, &Budget::default(), Some(month("2026-12")), today()).unwrap());
        assert_eq!(
            snapshot.month_uncategorized,
            Uncategorized {
                count: 2,
                total: Money::from_kurus(-10_000)
            }
        );
        assert_eq!(snapshot.all_uncategorized, 3);
    }

    #[test]
    fn spending_series_covers_the_shown_and_previous_month() {
        let repo = repo_with(&[
            tx(1, (2026, 10, 20), -4_000, Some("Market")),
            tx(2, (2026, 11, 3), -1_000, Some("Market")),
            tx(3, (2026, 12, 9), -2_000, Some("Market")),
        ]);
        let snapshot =
            ready(load(&repo, &Budget::default(), Some(month("2026-11")), today()).unwrap());
        assert_eq!(snapshot.spending.month, month("2026-11"));
        assert_eq!(snapshot.spending.current_total(), Money::from_kurus(1_000));
        assert_eq!(snapshot.spending.previous_total(), Money::from_kurus(4_000));
        assert!(!snapshot.spending.is_partial(), "Kasım bitti: ayın tamamı");
        let table_ids: Vec<u32> = snapshot.table.transactions().iter().map(|t| t.id).collect();
        assert_eq!(
            table_ids.len(),
            1,
            "tablo yalnızca seçili ayın işlemlerini taşır"
        );
    }

    #[test]
    fn budget_is_evaluated_for_the_shown_month_riskiest_first() {
        let repo = repo_with(&[
            tx(1, (2026, 12, 3), -90_000, Some("Market")),
            tx(2, (2026, 12, 4), -10_000, Some("Ulaşım")),
        ]);
        let budget = Budget::from_toml_str(
            "[[limit]]\nkategori = \"Ulaşım\"\naylik = \"800,00\"\n\n\
             [[limit]]\nkategori = \"Market\"\naylik = \"1.000,00\"\n",
        )
        .unwrap();
        let snapshot = ready(load(&repo, &budget, None, today()).unwrap());
        let names: Vec<&str> = snapshot
            .budget
            .iter()
            .map(|status| status.category.name())
            .collect();
        // Market %90 (uyarı), Ulaşım %12,5 (yolunda): riskli olan önce.
        assert_eq!(names, ["Market", "Ulaşım"]);
    }
}
