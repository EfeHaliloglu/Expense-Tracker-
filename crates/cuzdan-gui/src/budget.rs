//! Bütçe ekranı (M18a): tablo satırları, özet, limit düzenlemenin durum makinesi ve dosyaya yazma.
//!
//! Satırlar ve özet anlık görüntüden (`Snapshot`) türetilir; burada saklanmaz. Düzenleme saf bir
//! durum makinesi (`BudgetState`, `update`). `save` ise `butce.toml`'u okuyup çekirdeğin
//! `budget_file::apply_changes`'iyle yorumları koruyarak değiştirir ve dosyayı bütünüyle değiştirir.
//! Arka planda `app` çalıştırır. Gerekçe: ADR 0026.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use cuzdan_core::budget::{Budget, BudgetLevel, BudgetStatus, Projection};
use cuzdan_core::budget_file::{LimitChange, apply_changes};
use cuzdan_core::category::Category;
use cuzdan_core::error::BudgetError;
use cuzdan_core::money::Money;
use cuzdan_core::rules::RuleSet;
use thiserror::Error;

use crate::data::Snapshot;
use crate::format::{self, Sign};

/// Bütçe tablosunun bir satırı: limitli ya da (henüz) limitsiz bir kategori.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetRow<'a> {
    /// Kategori.
    pub category: &'a Category,
    /// Limitli kategorinin bu ayki durumu; limit yoksa `None`.
    pub status: Option<&'a BudgetStatus>,
    /// Bu ayki gider.
    pub spent: Money,
    /// Bu hızla ay sonunda (ay sürmüyorsa ya da limit yoksa `None`).
    pub projection: Option<Projection>,
}

// [OGREN] `BudgetRow<'a>` ÖDÜNÇ alan bir görünüm: kategori ve durum anlık görüntüde zaten var,
// satır onlara yalnızca işaret eder. `'a`, satırların ödünç aldıkları şeyden (anlık görüntü ve
// kurallar) uzun yaşayamayacağını söyler. Satırlar her çizimde yeniden kurulur ve hemen atılır;
// kopyalamak (`Category` bir `String` taşır) gereksiz olurdu. M15'teki `visible_rows` aynı fikir.
/// Ekrandaki sıra: önce limitli kategoriler (en riskli üstte, `Snapshot::budget`'ın sırası), sonra
/// limitsizler: önce bu ay harcama yapılanlar (büyükten küçüğe), sonra kurallarda geçen diğerleri.
pub fn rows<'a>(snapshot: &'a Snapshot, rules: &'a RuleSet) -> Vec<BudgetRow<'a>> {
    let elapsed = snapshot.spending.elapsed_days();
    let days = snapshot.month.days_in_month();
    let spent_on = |category: &Category| {
        snapshot
            .report
            .categories
            .iter()
            .find(|line| &line.category == category)
            .map_or(Money::ZERO, |line| line.total)
    };

    let mut rows: Vec<BudgetRow<'a>> = snapshot
        .budget
        .iter()
        .map(|status| BudgetRow {
            category: &status.category,
            status: Some(status),
            spent: status.spent,
            projection: status.projection(elapsed, days),
        })
        .collect();

    let reported = snapshot.report.categories.iter().map(|line| &line.category);
    for category in reported.chain(rules.categories()) {
        // [DIKKAT] Rapor kategorisiz harcamaları `Diğer` adı altında toplar (`Category::other`).
        // Ona limit önermek anlamsız: çaresi limit değil, Kategorisiz kutusu. (Dosyada `Diğer`
        // için elle yazılmış bir limit varsa yukarıda, limitliler arasında yine görünür.)
        if category.is_other() || rows.iter().any(|row| row.category == category) {
            continue;
        }
        rows.push(BudgetRow {
            category,
            status: None,
            spent: spent_on(category),
            projection: None,
        });
    }
    rows
}

/// Özet şeridi: limitli kategorilerin toplamları ve durum sayıları.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BudgetSummary {
    /// Limitli kategorilerdeki toplam gider.
    pub spent: Money,
    /// Limitlerin toplamı.
    pub limit: Money,
    /// Limiti aşılan kategori sayısı.
    pub exceeded: usize,
    /// %80'i geçen (yakın) kategori sayısı.
    pub warning: usize,
    /// Yolunda olan kategori sayısı.
    pub ok: usize,
}

/// Durumlardan özet.
pub fn summary(statuses: &[BudgetStatus]) -> BudgetSummary {
    let mut summary = BudgetSummary::default();
    for status in statuses {
        summary.spent = summary.spent + status.spent;
        summary.limit = summary.limit + status.limit;
        match status.level {
            BudgetLevel::Exceeded => summary.exceeded += 1,
            BudgetLevel::Warning => summary.warning += 1,
            BudgetLevel::Ok => summary.ok += 1,
        }
    }
    summary
}

// --- Düzenleme ---------------------------------------------------------------------------------

/// Düzenlenen bir limit kutusu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitInput {
    /// Kategori.
    pub category: Category,
    /// Düzenleme başladığındaki limit (`None`: limit yoktu).
    pub original: Option<Money>,
    /// Kutudaki metin.
    pub text: String,
}

/// Bir kutunun denetimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputCheck {
    /// Değişmedi (boş kutu ve limit yoktu da "değişmedi" sayılır).
    Unchanged,
    /// Yeni değer (`None`: limit kaldırılacak).
    Changed(Option<Money>),
    /// Geçersiz; ekranda kutunun altında gösterilecek neden.
    Invalid(&'static str),
}

impl LimitInput {
    /// Kutudaki metni denetler. Boş kutu "limit yok" demektir; tutar `Money`'nin Türkçe
    /// kurallarıyla okunur ("1.250,00", "1250", "1.250 TL").
    pub fn check(&self) -> InputCheck {
        let text = self.text.trim();
        let value = if text.is_empty() {
            None
        } else {
            match text.parse::<Money>() {
                Ok(money) if money > Money::ZERO => Some(money),
                Ok(_) => return InputCheck::Invalid("sıfırdan büyük olmalı"),
                // Kısa: kutunun altına, dar sütuna sığmalı. Örnek yazım düğmelerin yanında.
                Err(_) => return InputCheck::Invalid("tutar okunamadı"),
            }
        };
        if value == self.original {
            InputCheck::Unchanged
        } else {
            InputCheck::Changed(value)
        }
    }
}

/// Bütçe ekranının düzenleme durumu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BudgetState {
    /// Düzenleme sürüyorsa kutular (tablonun satır sırasıyla).
    pub inputs: Option<Vec<LimitInput>>,
    /// Kayıt arka planda sürüyor.
    pub saving: bool,
}

impl BudgetState {
    /// Değişiklikler: yalnızca değişen kutular. Bir kutu bile geçersizse `None`.
    pub fn changes(&self) -> Option<Vec<LimitChange>> {
        let inputs = self.inputs.as_ref()?;
        let mut changes = Vec::new();
        for input in inputs {
            match input.check() {
                InputCheck::Unchanged => {}
                InputCheck::Changed(limit) => changes.push(LimitChange {
                    category: input.category.clone(),
                    limit,
                }),
                InputCheck::Invalid(_) => return None,
            }
        }
        Some(changes)
    }

    /// "Kaydet" basılabilir mi? Düzenleme sürüyor, her kutu geçerli ve en az biri değişmiş.
    pub fn can_save(&self) -> bool {
        !self.saving && self.changes().is_some_and(|changes| !changes.is_empty())
    }
}

/// Bütçe ekranının mesajları.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetMessage {
    /// "Limitleri düzenle": düzenlemeyi başlat, ilk kutuya odaklan.
    Edit,
    /// Limitsiz bir satırdaki "Limit ekle": düzenlemeyi başlat, o satırın kutusuna odaklan.
    AddLimit(usize),
    /// Bir kutunun metni değişti (satır sırası, yeni metin).
    Input(usize, String),
    /// "Kaydet" (`Enter`).
    Save,
    /// "Vazgeç" (`Esc`).
    Cancel,
    /// Arka plandaki kayıt bitti: yeni bütçe ya da hata metni.
    Saved(Result<Budget, String>),
}

/// `update`'in sonucu: ekranın dışında yapılması gereken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Bir şey yapma.
    Nothing,
    /// Bu sıradaki kutuya odaklan (klavyeyle hemen yazılabilsin).
    Focus(usize),
    /// Değişiklikleri dosyaya yaz.
    Save(Vec<LimitChange>),
    /// Kayıt bitti: bütçe değişti, veri yeniden yüklenmeli.
    Saved(Budget),
    /// Kayıt başarısız (kutular yerinde kalır).
    SaveFailed(String),
}

/// Bir mesajı işler. `rows`, düzenleme başlarken kutuları kurmak için tablonun o anki satırları.
pub fn update(state: &mut BudgetState, message: BudgetMessage, rows: &[BudgetRow<'_>]) -> Outcome {
    match message {
        BudgetMessage::Edit => start(state, rows, 0),
        BudgetMessage::AddLimit(index) => start(state, rows, index),
        BudgetMessage::Input(index, text) => {
            if let Some(input) = state
                .inputs
                .as_mut()
                .and_then(|inputs| inputs.get_mut(index))
            {
                input.text = text;
            }
            Outcome::Nothing
        }
        BudgetMessage::Save => {
            if !state.can_save() {
                return Outcome::Nothing;
            }
            match state.changes() {
                Some(changes) => {
                    state.saving = true;
                    Outcome::Save(changes)
                }
                None => Outcome::Nothing,
            }
        }
        BudgetMessage::Cancel => {
            // Kayıt sürerken kutular kaybolmasın: kayıt başarısız olursa kullanıcı düzeltip yeniden
            // deneyebilmeli.
            if !state.saving {
                state.inputs = None;
            }
            Outcome::Nothing
        }
        BudgetMessage::Saved(Ok(budget)) => {
            state.saving = false;
            state.inputs = None;
            Outcome::Saved(budget)
        }
        BudgetMessage::Saved(Err(error)) => {
            state.saving = false;
            Outcome::SaveFailed(error)
        }
    }
}

fn start(state: &mut BudgetState, rows: &[BudgetRow<'_>], focus: usize) -> Outcome {
    if state.inputs.is_none() {
        state.inputs = Some(rows.iter().map(input_for).collect());
    }
    if focus < rows.len() {
        Outcome::Focus(focus)
    } else {
        Outcome::Nothing
    }
}

fn input_for(row: &BudgetRow<'_>) -> LimitInput {
    let original = row.status.map(|status| status.limit);
    let text = original.map_or_else(String::new, |limit| {
        let text = format::amount(limit, Sign::None, false);
        format!("{}{}", text.main, text.cents)
    });
    LimitInput {
        category: row.category.clone(),
        original,
        text,
    }
}

// --- Dosyaya yazma -----------------------------------------------------------------------------

/// Bütçe dosyası yazılamadı.
#[derive(Debug, Error)]
pub enum SaveError {
    /// Dosya okunamadı (yoksa hata değil: boş dosya sayılır).
    #[error("{path} okunamadı: {source}")]
    Read {
        /// Dosya.
        path: PathBuf,
        /// Neden.
        source: io::Error,
    },
    /// Dosya yazılamadı.
    #[error("{path} yazılamadı: {source}")]
    Write {
        /// Dosya.
        path: PathBuf,
        /// Neden.
        source: io::Error,
    },
    /// Dosya düzenlenemedi ya da sonuç geçerli bir bütçe değil.
    #[error(transparent)]
    Budget(#[from] BudgetError),
}

// [TASARIM] Değişiklikler dosyanın ŞİMDİKİ metnine uygulanır, açılışta okunan metne değil. Kullanıcı
// pencere açıkken dosyayı elle düzenlediyse (yorum ekledi, başka bir limiti değiştirdi) o
// değişiklikler kaybolmaz; yalnızca ekranda değiştirilen kategorilerin değeri yazılır. Geri alma
// burada yok (M16a'nın modeli satır EKLEMEYİ geri alıyor, değeri değiştirmeyi değil): Fikir Havuzu.
/// `changes`'i `path`'teki bütçe dosyasına uygular ve yeni bütçeyi döner. Dosya yoksa oluşturulur.
pub fn save(path: &Path, changes: &[LimitChange]) -> Result<Budget, SaveError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(SaveError::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let edited = apply_changes(&text, changes)?;
    replace_file(path, &edited).map_err(|source| SaveError::Write {
        path: path.to_path_buf(),
        source,
    })?;
    tracing::info!(path = %path.display(), changes = changes.len(), "bütçe dosyası güncellendi");
    Ok(Budget::from_toml_str(&edited)?)
}

// [DIKKAT] Dosyayı YERİNDE yazmak (`fs::write(path, ..)`) önce onu sıfır bayta keser, sonra yazar.
// Arada uygulama çöker ya da disk dolarsa kullanıcının bütçe dosyası yarım ya da boş kalır. Bunun
// yerine yeni metni yanına ayrı bir dosyaya yazıp `rename` ile eskisinin YERİNE koyuyoruz: aynı
// klasörde yeniden adlandırma tek adımda olur, dosya ya eski ya yeni hâliyle görülür.
// [KIYAS] C#'taki `File.Replace` ya da `File.Move(tmp, path, overwrite: true)`. Rust'ın `fs::rename`'i
// Windows'ta da var olan dosyanın üzerine yazar (`MoveFileExW`, `MOVEFILE_REPLACE_EXISTING`).
fn replace_file(path: &Path, text: &str) -> io::Result<()> {
    // Ayar klasörü ilk kez kullanılıyorsa yoktur.
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".yeni");
    let temporary = PathBuf::from(temporary);

    fs::write(&temporary, text)?;
    fs::rename(&temporary, path).inspect_err(|_| {
        // Yeniden adlandırılamadıysa (ör. dosya başka bir programda kilitli) artık dosya kalmasın.
        let _ = fs::remove_file(&temporary);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use cuzdan_core::repository::{InMemoryRepository, TransactionRepository};
    use cuzdan_core::transaction::Transaction;

    use crate::data::{Loaded, load};

    fn spend(id: u32, day: u32, kurus: i64, category: &str) -> Transaction {
        Transaction::new(
            id,
            NaiveDate::from_ymd_opt(2026, 12, day).unwrap(),
            format!("İŞLEM {id}"),
            Money::from_kurus(-kurus),
            Some(Category::new(category).unwrap()),
        )
    }

    #[test]
    fn rows_put_limits_first_then_spent_then_rule_only_categories() {
        let mut repo = InMemoryRepository::new();
        repo.save_many(&[
            spend(1, 2, 60_000, "Market"),
            spend(2, 3, 5_000, "Ulaşım"),
            spend(3, 4, 20_000, "Giyim"),
            spend(4, 5, 1_000, "Kitap"),
            spend(5, 6, 9_000, "Diğer"),
        ])
        .unwrap();
        let limits = Budget::from_toml_str(
            "[[limit]]\nkategori = \"Ulaşım\"\naylik = \"800,00\"\n\n\
             [[limit]]\nkategori = \"Market\"\naylik = \"1.000,00\"\n",
        )
        .unwrap();
        let rules = RuleSet::from_toml_str(
            "[[kural]]\nkategori = \"Sağlık\"\niceren = [\"eczane\"]\n\n\
             [[kural]]\nkategori = \"Giyim\"\niceren = [\"lcw\"]\n",
        )
        .unwrap();
        // 15 Aralık: ay sürüyor, 15 gün geçti.
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let Loaded::Ready(snapshot) = load(&repo, &limits, None, today).unwrap() else {
            panic!("veri bekleniyordu");
        };

        let rows = rows(&snapshot, &rules);
        let names: Vec<&str> = rows.iter().map(|row| row.category.name()).collect();
        // Limitliler en riskli önce (Market %60, Ulaşım %6,25); sonra bu ay harcananlar
        // büyükten küçüğe; sonra yalnızca kurallarda geçen Sağlık (Giyim ikinci kez yazılmaz).
        // Kategorisizlerin toplandığı `Diğer`e limit önerilmez.
        assert_eq!(names, ["Market", "Ulaşım", "Giyim", "Kitap", "Sağlık"]);

        // Market: 15 günde 600,00 → 31 günde 1.240,00: limiti (1.000,00) aşar.
        let market = rows[0].projection.unwrap();
        assert_eq!(market.amount, Money::from_kurus(124_000));
        assert_eq!(market.level, BudgetLevel::Exceeded);
        // Limitsiz satırın tahmini yok ama harcaması var.
        assert_eq!((rows[2].status, rows[2].projection), (None, None));
        assert_eq!(rows[2].spent, Money::from_kurus(20_000));
        assert_eq!(rows[4].spent, Money::ZERO);

        let summary = summary(&snapshot.budget);
        assert_eq!(summary.spent, Money::from_kurus(65_000));
        assert_eq!(summary.limit, Money::from_kurus(180_000));
        assert_eq!((summary.exceeded, summary.warning, summary.ok), (0, 0, 2));
    }

    #[test]
    fn editing_starts_from_the_rows_in_their_order() {
        let category = Category::new("Market").unwrap();
        let status = BudgetStatus {
            category: category.clone(),
            limit: Money::from_kurus(300_000),
            spent: Money::ZERO,
            level: BudgetLevel::Ok,
        };
        let other = Category::new("Kitap").unwrap();
        let rows = [
            BudgetRow {
                category: &category,
                status: Some(&status),
                spent: Money::ZERO,
                projection: None,
            },
            BudgetRow {
                category: &other,
                status: None,
                spent: Money::ZERO,
                projection: None,
            },
        ];
        let mut state = BudgetState::default();
        assert_eq!(
            update(&mut state, BudgetMessage::AddLimit(1), &rows),
            Outcome::Focus(1)
        );
        let texts: Vec<(&str, &str)> = state
            .inputs
            .as_ref()
            .unwrap()
            .iter()
            .map(|input| (input.category.name(), input.text.as_str()))
            .collect();
        assert_eq!(texts, [("Market", "3.000,00"), ("Kitap", "")]);
    }

    fn input(category: &str, original: Option<i64>, text: &str) -> LimitInput {
        LimitInput {
            category: Category::new(category).unwrap(),
            original: original.map(Money::from_kurus),
            text: text.to_string(),
        }
    }

    #[test]
    fn inputs_are_read_the_turkish_way_and_empty_means_no_limit() {
        assert_eq!(
            input("A", Some(300_000), "3.000,00").check(),
            InputCheck::Unchanged
        );
        assert_eq!(
            input("A", Some(300_000), "3000").check(),
            InputCheck::Unchanged
        );
        assert_eq!(
            input("A", Some(300_000), " 3.250 TL ").check(),
            InputCheck::Changed(Some(Money::from_kurus(325_000)))
        );
        assert_eq!(
            input("A", Some(300_000), "").check(),
            InputCheck::Changed(None)
        );
        assert_eq!(input("A", None, "  ").check(), InputCheck::Unchanged);
        assert!(matches!(
            input("A", None, "0").check(),
            InputCheck::Invalid(_)
        ));
        assert!(matches!(
            input("A", None, "-5").check(),
            InputCheck::Invalid(_)
        ));
        // ABD yazımı yüz kat hata olurdu: reddedilir (bkz. `Money::from_str`).
        assert!(matches!(
            input("A", None, "1250.50").check(),
            InputCheck::Invalid(_)
        ));
    }

    #[test]
    fn save_needs_a_valid_change() {
        let mut state = BudgetState {
            inputs: Some(vec![input("A", Some(100), "1,00"), input("B", None, "")]),
            saving: false,
        };
        assert!(!state.can_save(), "hiçbir şey değişmedi");

        update(&mut state, BudgetMessage::Input(1, "abc".into()), &[]);
        assert!(!state.can_save(), "geçersiz kutu");
        assert_eq!(
            update(&mut state, BudgetMessage::Save, &[]),
            Outcome::Nothing
        );

        update(&mut state, BudgetMessage::Input(1, "50".into()), &[]);
        let outcome = update(&mut state, BudgetMessage::Save, &[]);
        assert_eq!(
            outcome,
            Outcome::Save(vec![LimitChange {
                category: Category::new("B").unwrap(),
                limit: Some(Money::from_kurus(5_000)),
            }])
        );
        assert!(state.saving);
        // Kayıt sürerken ikinci kayıt ve vazgeçmek yok.
        assert_eq!(
            update(&mut state, BudgetMessage::Save, &[]),
            Outcome::Nothing
        );
        update(&mut state, BudgetMessage::Cancel, &[]);
        assert!(state.inputs.is_some());
    }

    #[test]
    fn a_failed_save_keeps_the_inputs_and_success_closes_them() {
        let mut state = BudgetState {
            inputs: Some(vec![input("A", Some(100), "2,00")]),
            saving: true,
        };
        let failed = update(&mut state, BudgetMessage::Saved(Err("kilitli".into())), &[]);
        assert_eq!(failed, Outcome::SaveFailed("kilitli".into()));
        assert!(!state.saving && state.inputs.is_some());

        let saved = update(&mut state, BudgetMessage::Saved(Ok(Budget::default())), &[]);
        assert_eq!(saved, Outcome::Saved(Budget::default()));
        assert_eq!(state, BudgetState::default());
    }

    #[test]
    fn saving_creates_the_file_and_keeps_comments_of_an_existing_one() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("ayarlar").join("butce.toml");
        let change = |name: &str, kurus: Option<i64>| LimitChange {
            category: Category::new(name).unwrap(),
            limit: kurus.map(Money::from_kurus),
        };

        // Dosya (ve klasörü) yok: oluşturulur.
        let budget = save(&path, &[change("Market", Some(300_000))]).unwrap();
        assert_eq!(budget.limits().len(), 1);

        // Kullanıcı bir yorum ekledi; ekrandan yapılan değişiklik yorumu silmez.
        let commented = format!("# benim notum\n{}", fs::read_to_string(&path).unwrap());
        fs::write(&path, &commented).unwrap();
        save(&path, &[change("Market", Some(250_000))]).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(
            text,
            "# benim notum\n[[limit]]\nkategori = \"Market\"\naylik = \"2.500,00\"\n"
        );
        // Geride geçici dosya kalmadı.
        let names: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["butce.toml"]);
    }

    #[test]
    fn an_invalid_result_leaves_the_file_untouched() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("butce.toml");
        let original = "[[limit]]\nkategori = \"A\"\naylik = \"1,00\"\n";
        fs::write(&path, original).unwrap();

        let zero = LimitChange {
            category: Category::new("A").unwrap(),
            limit: Some(Money::ZERO),
        };
        assert!(matches!(
            save(&path, &[zero]),
            Err(SaveError::Budget(BudgetError::NonPositiveLimit { .. }))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}
