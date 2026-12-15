//! Arayüzün yazdığı her şey ve geri alınması: işlem kategorisi (depo) ve kural dosyası.
//!
//! Her kullanıcı adımı (`Step`) bir komut listesidir (`Command`); geri alma komutları TERS sırayla
//! çözer. Burada iced yok; fonksiyonlar arka plan iş parçacığında, kilitli depoyla çağrılır
//! (`app`). Geri alma modeli ve sınırları: ADR 0023.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use cuzdan_core::category::Category;
use cuzdan_core::error::{RepositoryError, RuleError};
use cuzdan_core::repository::TransactionRepository;
use cuzdan_core::rules::RuleSet;
use thiserror::Error;

/// Bir işleme verilecek kategori.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// İşlemin kimliği.
    pub id: u32,
    /// Kategori.
    pub category: Category,
}

/// Kategorisiz kutusunda bir işlemi sınıflandırma isteği.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    /// Kullanıcının seçtiği işlem ve kategori.
    pub assignment: Assignment,
    /// İşlemin şimdiki kategorisi (kategorisiz kutusunda hep `None`; geri alma buna döner).
    pub previous: Option<Category>,
    /// İstenirse eklenecek kural ve onun kategori vereceği işlemler (önizlemenin aynısı).
    pub rule: Option<RuleAddition>,
}

/// Kural dosyasına eklenecek blok ve kuru çalıştırmanın (`RuleSet::plan`) sonucu.
// [TASARIM] Atamalar burada HESAPLANMAZ, istekle birlikte GELİR: önizlemede gösterilen liste
// (`inbox::preview`) aynen buraya konur. Böylece "önizlemede N dedi" ile "N işlem değişti" aynı
// listeden çıkar (ROADMAP M16 kabul kriteri). Arka planda yeniden hesaplasaydık, arada başka bir
// süreç (`cuzdan ice-aktar`) işlem eklediğinde sayı sessizce farklı olabilirdi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleAddition {
    /// `kurallar.toml`'un sonuna eklenecek `[[kural]]` bloğu (`NewRule::toml`).
    pub toml: String,
    /// Yeni kural kümesinin kategori vereceği kategorisiz işlemler.
    pub assignments: Vec<Assignment>,
}

// [OGREN] KOMUT NESNESİ (command object) enum ile: her varyant bir değişikliği VE onu geri
// almak için gereken eski değeri taşır (`previous`, `previous_len`). Geri alma "ne yaptıysan
// tersini yap" demektir; ters işlem için bilgi komutun içinde olduğundan başka bir yere sormak
// gerekmez. [KIYAS] Nesne yönelimli dillerde (C#) her komut bir sınıftır ve `ICommand` arayüzünün
// `Execute`/`Undo` metotlarını uygular. Rust'ta komutlar sabit ve azsa enum daha sade: hepsi tek
// yerde, `match` eksik kolu derleme hatası yapar, `Clone`/`PartialEq` türetilir ve mesajla taşınır.
/// Geri alınabilir tek bir değişiklik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Bir işlemin kategorisi değişti.
    Assign {
        /// İşlem.
        id: u32,
        /// Eski kategorisi (`None`: kategorisizdi).
        previous: Option<Category>,
    },
    /// Kural dosyasının sonuna blok eklendi.
    AppendRule {
        /// Dosyanın eklemeden önceki boyu (bayt).
        previous_len: u64,
        /// Eklenen metin (ayırıcı boş satır dahil).
        appended: String,
        /// Dosya bu ekleme ile mi oluştu? (Geri almada boşaltılmaz, silinir.)
        created: bool,
    },
}

/// Kullanıcının tek bir adımı (bir `Ctrl+Z` ile geri alınan birim): komutlar yapıldıkları sırayla.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Step {
    /// Yapılan komutlar; geri alma sondan başa yürür.
    pub commands: Vec<Command>,
}

impl Step {
    /// Bu adım kural dosyasına dokundu mu? (Geri alınca kurallar yeniden okunmalı.)
    pub fn touches_rules(&self) -> bool {
        self.commands
            .iter()
            .any(|command| matches!(command, Command::AppendRule { .. }))
    }

    /// Adımda kategorisi değişen işlemler.
    pub fn assigned_ids(&self) -> impl Iterator<Item = u32> + '_ {
        // [OGREN] `impl Iterator<Item = u32> + '_`: tipi adıyla yazmadan "bir yineleyici
        // döndürüyorum" demek. `'_` ömrü, yineleyicinin `self`'ten ödünç aldığını söyler: adım
        // yaşadıkça kullanılabilir. Vektöre toplayıp (`collect`) döndürmek de olurdu, ama çağıran
        // çoğu zaman yalnızca dolaşacak; gereksiz ayırma (allocation) yapmıyoruz.
        self.commands.iter().filter_map(|command| match command {
            Command::Assign { id, .. } => Some(*id),
            Command::AppendRule { .. } => None,
        })
    }
}

/// `apply` sonucu.
#[derive(Debug, Clone)]
pub struct Applied {
    /// Geri almak için adım.
    pub step: Step,
    /// Kural eklendiyse dosyadan yeniden okunmuş kural kümesi.
    pub rules: Option<RuleSet>,
    /// Kuralın kategori verdiği işlem sayısı (seçilen işlem hariç).
    pub by_rule: usize,
}

/// Yazma ve geri almada oluşabilecek hatalar.
#[derive(Debug, Error)]
pub enum EditError {
    /// Depo hatası.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// Kural dosyası (eklendikten sonraki hâli) geçersiz.
    #[error("kural dosyası geçersiz olurdu: {0}")]
    Rules(#[from] RuleError),
    /// Kural dosyası okunamadı ya da yazılamadı.
    #[error("{path}: {source}")]
    File {
        /// Dosya.
        path: PathBuf,
        /// Neden.
        #[source]
        source: io::Error,
    },
    /// İşlem depoda yok (başka bir süreç silmiş olabilir).
    #[error("işlem bulunamadı (kayıt no {0})")]
    NotFound(u32),
    /// Kural dosyası, eklememizden sonra değişmiş: körü körüne kesmek başkasının değişikliğini silerdi.
    #[error("{path} eklemeden sonra değiştirilmiş; kural geri alınamıyor (dosyayı elle düzeltin)")]
    RulesFileChanged {
        /// Dosya.
        path: PathBuf,
    },
}

// [TASARIM] Sıra: önce DOĞRULA (dosyanın eklemeden sonraki hâli ayrıştırılabiliyor mu?), sonra
// depoya yaz, en SON dosyaya ekle. "Yan etkiyi sona bırakmak": hiçbir şey yazılmadan önce
// reddedilebilecek her şey reddedilir. Depo yazımı yarıda kalırsa o ana kadarki komutlar geri
// alınır (`rollback`). Dosya en sonda, çünkü dosyaya yazmak başarısız olursa geri alınacak tek
// şey depodur ve depoyu geri almak dosyayı kesmekten daha güvenlidir.
/// Sınıflandırmayı uygular: işlemin kategorisi, istenirse kural dosyası ve kuralın işlemleri.
///
/// # Hatalar
/// Doğrulama, depo ya da dosya hatasında `EditError`. Hata dönerse o ana kadar yapılanlar
/// geri alınmıştır (geri alma da başarısız olursa günlüğe yazılır).
pub fn apply<R: TransactionRepository>(
    repo: &mut R,
    rules_path: &Path,
    classification: &Classification,
) -> Result<Applied, EditError> {
    // 1. Doğrula: kural varsa dosyanın eklenmiş hâlini şimdiden ayrıştır.
    let prepared = match &classification.rule {
        Some(addition) => Some(prepare_append(rules_path, &addition.toml)?),
        None => None,
    };

    let mut step = Step::default();
    let result = write_all(
        repo,
        rules_path,
        classification,
        prepared.as_ref(),
        &mut step,
    );
    match result {
        Ok(by_rule) => Ok(Applied {
            step,
            rules: prepared.map(|prepared| prepared.rules),
            by_rule,
        }),
        Err(error) => {
            if let Err(rollback_error) = rollback(repo, rules_path, &step) {
                tracing::error!(%rollback_error, "yarım kalan değişiklik geri alınamadı");
            }
            Err(error)
        }
    }
}

/// Eklemeye hazır dosya: eklenecek metin ve sonuçtaki kural kümesi.
struct PreparedAppend {
    previous_len: u64,
    appended: String,
    created: bool,
    rules: RuleSet,
}

fn prepare_append(rules_path: &Path, block: &str) -> Result<PreparedAppend, EditError> {
    let (existing, created) = match fs::read_to_string(rules_path) {
        Ok(text) => (text, false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (String::new(), true),
        Err(source) => return Err(file_error(rules_path, source)),
    };

    // Önceki kuralla yeni kural arasında boş satır (TUI'deki `append_rule` ile aynı biçim).
    let separator = if existing.is_empty() || existing.ends_with("\n\n") {
        ""
    } else if existing.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let appended = format!("{separator}{block}");
    let rules = RuleSet::from_toml_str(&format!("{existing}{appended}"))?;

    // [OGREN] `usize → u64`: Rust'ın desteklediği her platformda `usize` en fazla 64 bit olduğu
    // için kayıpsız, ama standart kütüphane bunu `From` ile vaat etmez (128 bitlik bir platform
    // gelirse diye). `try_from` + `map_err` dürüst yol; hata pratikte imkânsız.
    let previous_len = u64::try_from(existing.len()).map_err(|_| {
        file_error(
            rules_path,
            io::Error::new(io::ErrorKind::InvalidData, "dosya çok büyük"),
        )
    })?;
    Ok(PreparedAppend {
        previous_len,
        appended,
        created,
        rules,
    })
}

/// Depoya ve dosyaya yazar; yaptığı her şeyi `step`'e kaydeder (hata olursa çağıran geri alır).
fn write_all<R: TransactionRepository>(
    repo: &mut R,
    rules_path: &Path,
    classification: &Classification,
    prepared: Option<&PreparedAppend>,
    step: &mut Step,
) -> Result<usize, EditError> {
    let chosen = &classification.assignment;
    if !repo.set_category(chosen.id, &chosen.category)? {
        return Err(EditError::NotFound(chosen.id));
    }
    step.commands.push(Command::Assign {
        id: chosen.id,
        previous: classification.previous.clone(),
    });

    let (Some(addition), Some(prepared)) = (&classification.rule, prepared) else {
        return Ok(0);
    };

    let mut by_rule = 0;
    for assignment in &addition.assignments {
        // Silinmiş bir işlem (başka süreç) adımı bozmaz; yalnızca sayılmaz.
        if repo.set_category(assignment.id, &assignment.category)? {
            step.commands.push(Command::Assign {
                id: assignment.id,
                previous: None,
            });
            by_rule += 1;
        }
    }

    append_to_file(rules_path, &prepared.appended)?;
    step.commands.push(Command::AppendRule {
        previous_len: prepared.previous_len,
        appended: prepared.appended.clone(),
        created: prepared.created,
    });
    Ok(by_rule)
}

fn append_to_file(rules_path: &Path, text: &str) -> Result<(), EditError> {
    // Ayar klasörü ilk kez kullanılıyorsa yoktur.
    if let Some(parent) = rules_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| file_error(parent, source))?;
    }
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(rules_path)
        .map_err(|source| file_error(rules_path, source))?;
    file.write_all(text.as_bytes())
        .map_err(|source| file_error(rules_path, source))
}

/// `undo` sonucu.
#[derive(Debug, Clone)]
pub struct Undone {
    /// Kural dosyası geri alındıysa yeniden okunmuş kural kümesi.
    pub rules: Option<RuleSet>,
}

// [TASARIM] Önce SADECE DENETLE, sonra geri al: dosya eklememizden sonra (elle ya da başka bir
// araçla) değiştiyse kesmek başkasının yazdığını silerdi. Bu durumda hiçbir şeye dokunmadan
// reddediyoruz; depo da dosya da olduğu gibi kalır.
/// Adımı geri alır: komutları ters sırayla çözer. Kural dosyasına dokunduysa kuralları yeniden okur.
///
/// # Hatalar
/// Kural dosyası eklemeden sonra değiştiyse `EditError::RulesFileChanged` (hiçbir şey değişmez);
/// depo ya da dosya hatasında ilgili hata.
pub fn undo<R: TransactionRepository>(
    repo: &mut R,
    rules_path: &Path,
    step: &Step,
) -> Result<Undone, EditError> {
    for command in &step.commands {
        if let Command::AppendRule {
            previous_len,
            appended,
            ..
        } = command
        {
            check_still_appended(rules_path, *previous_len, appended)?;
        }
    }

    rollback(repo, rules_path, step)?;

    let rules = if step.touches_rules() {
        Some(read_rules(rules_path)?)
    } else {
        None
    };
    Ok(Undone { rules })
}

/// Komutları ters sırayla geri alır (denetim yapmaz; `apply`'ın hata yolu da bunu kullanır).
fn rollback<R: TransactionRepository>(
    repo: &mut R,
    rules_path: &Path,
    step: &Step,
) -> Result<(), EditError> {
    // [OGREN] `.rev()`: yineleyiciyi sondan başa yürütür. Geri almada sıra önemlidir: son
    // yapılan ilk çözülür (yığın, LIFO). Burada sonuç değişmese bile (komutlar birbirinden
    // bağımsız) alışkanlık doğru olsun: bağımlı komutlar eklendiğinde hata kendiliğinden çıkmaz.
    for command in step.commands.iter().rev() {
        match command {
            Command::Assign { id, previous } => {
                match previous {
                    Some(category) => repo.set_category(*id, category)?,
                    None => repo.clear_category(*id)?,
                };
            }
            Command::AppendRule {
                previous_len,
                created,
                ..
            } => {
                if *created {
                    fs::remove_file(rules_path).map_err(|source| file_error(rules_path, source))?;
                } else {
                    let file = OpenOptions::new()
                        .write(true)
                        .open(rules_path)
                        .map_err(|source| file_error(rules_path, source))?;
                    // `set_len`: dosyayı verilen boya keser (truncate). Eklemeden önceki baytlar
                    // dokunulmadan kalır; kullanıcının yorumları ve biçimi korunur.
                    file.set_len(*previous_len)
                        .map_err(|source| file_error(rules_path, source))?;
                }
            }
        }
    }
    Ok(())
}

/// Dosya hâlâ "eski içerik + bizim eklediğimiz" mi?
fn check_still_appended(
    rules_path: &Path,
    previous_len: u64,
    appended: &str,
) -> Result<(), EditError> {
    let bytes = fs::read(rules_path).map_err(|source| file_error(rules_path, source))?;
    let expected_len = usize::try_from(previous_len)
        .ok()
        .and_then(|len| len.checked_add(appended.len()));
    if expected_len == Some(bytes.len()) && bytes.ends_with(appended.as_bytes()) {
        Ok(())
    } else {
        Err(EditError::RulesFileChanged {
            path: rules_path.to_path_buf(),
        })
    }
}

/// Kural dosyasını okur; yoksa boş küme.
fn read_rules(rules_path: &Path) -> Result<RuleSet, EditError> {
    match fs::read_to_string(rules_path) {
        Ok(text) => Ok(RuleSet::from_toml_str(&text)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(RuleSet::default()),
        Err(source) => Err(file_error(rules_path, source)),
    }
}

fn file_error(path: &Path, source: io::Error) -> EditError {
    EditError::File {
        path: path.to_path_buf(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use cuzdan_core::money::Money;
    use cuzdan_core::repository::InMemoryRepository;
    use cuzdan_core::rules::{MatchKind, RuleDraft};
    use cuzdan_core::transaction::Transaction;

    const EXISTING_RULES: &str =
        "# kullanıcının yorumu\n[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n";

    fn category(name: &str) -> Category {
        Category::new(name).unwrap()
    }

    fn tx(day: u32, description: &str) -> Transaction {
        Transaction::new(
            0,
            NaiveDate::from_ymd_opt(2026, 12, day).unwrap(),
            description.to_string(),
            Money::from_kurus(-1_000),
            None,
        )
    }

    /// Dört kategorisiz işlem: iki taksi, bir kafe, bir bilinmeyen.
    fn repo() -> InMemoryRepository {
        let mut repo = InMemoryRepository::new();
        repo.save_many(&[
            tx(1, "TAKSİ DURAĞI"),
            tx(2, "KAFE MOLA"),
            tx(3, "TAKSİ 34"),
            tx(4, "BİLİNMEYEN"),
        ])
        .unwrap();
        repo
    }

    fn id_of(repo: &InMemoryRepository, description: &str) -> u32 {
        repo.find_all()
            .unwrap()
            .into_iter()
            .find(|t| t.description == description)
            .unwrap()
            .id
    }

    fn rules_file(dir: &tempfile::TempDir, text: Option<&str>) -> PathBuf {
        let path = dir.path().join("ayarlar").join("kurallar.toml");
        if let Some(text) = text {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
        }
        path
    }

    /// Arayüzün yaptığını yapar: taslak → aday küme → kuru çalıştırma → istek.
    fn classify_with_rule(
        repo: &InMemoryRepository,
        rules: &RuleSet,
        chosen: u32,
    ) -> Classification {
        let draft = RuleDraft {
            category: category("Ulaşım"),
            kind: MatchKind::Contains,
            pattern: "taksi".to_string(),
        };
        let new_rule = draft.build().unwrap();
        let toml = new_rule.toml().to_string();
        let candidate = rules.with_rule(new_rule.into_rule());
        let uncategorized = repo.find_uncategorized().unwrap();
        let assignments = candidate
            .plan(&uncategorized)
            .iter()
            .filter(|planned| planned.transaction.id != chosen)
            .map(|planned| Assignment {
                id: planned.transaction.id,
                category: planned.category.clone(),
            })
            .collect();
        Classification {
            assignment: Assignment {
                id: chosen,
                category: category("Ulaşım"),
            },
            previous: None,
            rule: Some(RuleAddition { toml, assignments }),
        }
    }

    #[test]
    fn preview_count_equals_what_saving_changes() {
        // ROADMAP M16 kabul kriteri 1.
        let dir = tempfile::tempdir().unwrap();
        let path = rules_file(&dir, Some(EXISTING_RULES));
        let rules = RuleSet::from_toml_str(EXISTING_RULES).unwrap();
        let mut repo = repo();
        let chosen = id_of(&repo, "TAKSİ DURAĞI");

        let classification = classify_with_rule(&repo, &rules, chosen);
        let previewed = classification.rule.as_ref().unwrap().assignments.len();
        let before = repo.find_uncategorized().unwrap().len();

        let applied = apply(&mut repo, &path, &classification).unwrap();
        let after = repo.find_uncategorized().unwrap().len();

        assert_eq!(previewed, 1, "TAKSİ 34");
        assert_eq!(applied.by_rule, previewed);
        assert_eq!(
            before - after,
            previewed + 1,
            "seçilen işlem + önizlenenler"
        );
        let reloaded = applied.rules.unwrap();
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded.categorize("TAKSİ").unwrap().name(), "Ulaşım");
    }

    #[test]
    fn undo_restores_the_repository_and_the_rules_file_byte_for_byte() {
        // ROADMAP M16 kabul kriteri 2.
        let dir = tempfile::tempdir().unwrap();
        // Satır sonu olmayan bir dosya: ayırıcı eklenir, geri almada o da gider.
        let original = EXISTING_RULES.trim_end();
        let path = rules_file(&dir, Some(original));
        let rules = RuleSet::from_toml_str(original).unwrap();
        let mut repo = repo();
        let before = repo.find_all().unwrap();
        let chosen = id_of(&repo, "TAKSİ DURAĞI");

        // [OGREN] İsteği önce ayrı bir `let` ile kuruyoruz. `apply(&mut repo, .., &classify_with_rule(&repo, ..))`
        // derlenmez (E0502): argümanlar soldan sağa değerlendirilir; `&mut repo` alındıktan sonra
        // çağrı bitene kadar yaşar ve aynı çağrının içindeki `&repo` onunla çakışır.
        // Bkz. docs/ogrenme/M16a, derleyici günlüğü.
        let classification = classify_with_rule(&repo, &rules, chosen);
        let applied = apply(&mut repo, &path, &classification).unwrap();
        assert_ne!(fs::read_to_string(&path).unwrap(), original);

        let undone = undo(&mut repo, &path, &applied.step).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert_eq!(repo.find_all().unwrap(), before);
        assert_eq!(undone.rules.unwrap().len(), 1);
    }

    #[test]
    fn undo_removes_a_rules_file_the_step_created() {
        let dir = tempfile::tempdir().unwrap();
        let path = rules_file(&dir, None);
        let mut repo = repo();
        let chosen = id_of(&repo, "TAKSİ DURAĞI");

        let classification = classify_with_rule(&repo, &RuleSet::default(), chosen);
        let applied = apply(&mut repo, &path, &classification).unwrap();
        assert!(path.exists(), "klasörüyle birlikte oluştu");

        undo(&mut repo, &path, &applied.step).unwrap();
        assert!(!path.exists());
        assert_eq!(repo.find_uncategorized().unwrap().len(), 4);
    }

    #[test]
    fn undo_refuses_when_the_rules_file_changed_and_touches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = rules_file(&dir, Some(EXISTING_RULES));
        let rules = RuleSet::from_toml_str(EXISTING_RULES).unwrap();
        let mut repo = repo();
        let chosen = id_of(&repo, "TAKSİ DURAĞI");
        let classification = classify_with_rule(&repo, &rules, chosen);
        let applied = apply(&mut repo, &path, &classification).unwrap();

        // Kullanıcı dosyayı elle düzenledi.
        let mut edited = fs::read_to_string(&path).unwrap();
        edited.push_str("# elle eklendi\n");
        fs::write(&path, &edited).unwrap();
        let repo_before_undo = repo.find_all().unwrap();

        let result = undo(&mut repo, &path, &applied.step);
        assert!(matches!(result, Err(EditError::RulesFileChanged { .. })));
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
        assert_eq!(repo.find_all().unwrap(), repo_before_undo);
    }

    #[test]
    fn plain_assignment_does_not_touch_the_rules_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = rules_file(&dir, Some(EXISTING_RULES));
        let mut repo = repo();
        let chosen = id_of(&repo, "KAFE MOLA");
        let classification = Classification {
            assignment: Assignment {
                id: chosen,
                category: category("Yeme-İçme"),
            },
            previous: None,
            rule: None,
        };

        let applied = apply(&mut repo, &path, &classification).unwrap();
        assert!(!applied.step.touches_rules());
        assert!(applied.rules.is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(), EXISTING_RULES);

        let undone = undo(&mut repo, &path, &applied.step).unwrap();
        assert!(undone.rules.is_none());
        assert_eq!(repo.find_uncategorized().unwrap().len(), 4);
    }

    #[test]
    fn a_broken_rules_file_is_refused_before_anything_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let broken = "[[kural]]\nkategori = \"Market\"\n"; // eşleştirici yok
        let path = rules_file(&dir, Some(broken));
        let mut repo = repo();
        let chosen = id_of(&repo, "TAKSİ DURAĞI");
        let classification = classify_with_rule(&repo, &RuleSet::default(), chosen);

        let result = apply(&mut repo, &path, &classification);
        assert!(matches!(result, Err(EditError::Rules(_))));
        assert_eq!(
            repo.find_uncategorized().unwrap().len(),
            4,
            "depo değişmedi"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    }

    #[test]
    fn a_missing_transaction_fails_without_side_effects() {
        let dir = tempfile::tempdir().unwrap();
        let path = rules_file(&dir, Some(EXISTING_RULES));
        let mut repo = repo();
        let mut classification = classify_with_rule(&repo, &RuleSet::default(), 9_999);
        classification.assignment.id = 9_999;

        let result = apply(&mut repo, &path, &classification);
        assert!(matches!(result, Err(EditError::NotFound(9_999))));
        assert_eq!(repo.find_uncategorized().unwrap().len(), 4);
        assert_eq!(fs::read_to_string(&path).unwrap(), EXISTING_RULES);
    }
}
