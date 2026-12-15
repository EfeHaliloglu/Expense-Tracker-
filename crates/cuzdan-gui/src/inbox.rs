//! Kategorisiz kutusunun saf mantığı: sıra, kategori seçenekleri, kural taslağı ve canlı önizleme.
//!
//! iced yok, depo yok. Kutunun verisi (`InboxData`) yüklemede bir kez kurulur; kullanıcının
//! seçimleri `InboxState`'te durur; önizleme ikisinden türetilir (`preview`) ve `state` onu
//! girdiler değişince bir kez hesaplayıp saklar. Kaydetme, ekranda gösterilen önizlemenin KENDİSİNİ
//! `edit::Classification` olarak arka plana yollar (ADR 0023).

use std::collections::{BTreeMap, HashSet};

use chrono::NaiveDate;

use cuzdan_core::category::Category;
use cuzdan_core::error::RuleError;
use cuzdan_core::normalize::normalize;
use cuzdan_core::rules::{MatchKind, RuleDraft, RuleSet, suggest_pattern};
use cuzdan_core::transaction::Transaction;

use crate::edit::{Assignment, Classification, RuleAddition};

/// Kategori düğmelerinin en fazla sayısı (`1`–`8`); `9` "Yeni kategori"dir.
pub const MAX_OPTIONS: usize = 8;
/// Önizlemede adıyla gösterilen ilk eşleşen sayısı.
pub const PREVIEW_EXAMPLES: usize = 5;

// --- Veri (yüklemede kurulur) ----------------------------------------------------------------------

/// Kategorisi olan, normalize edilmiş bir açıklama ve kaç işlemde geçtiği (çakışma uyarısı için).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownDescription {
    /// Normalize edilmiş açıklama.
    pub normalized: String,
    /// Kayıtlı kategorisi.
    pub category: Category,
    /// Bu (açıklama, kategori) çiftinin işlem sayısı.
    pub count: usize,
}

/// Kategorisiz kutusunun verisi: bütün aylardan.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InboxData {
    /// Kategorisiz işlemler, en yeni üstte.
    pub pending: Vec<Transaction>,
    /// Kategorisi olan açıklamalar, tekrarsız.
    pub known: Vec<KnownDescription>,
    /// Kategoriler ve kullanım sayıları, en çok kullanılan önce.
    pub usage: Vec<(Category, usize)>,
}

impl InboxData {
    // [OGREN] `t.clone()` ve `category.clone()`: kutu, kategorisiz işlemlerin KENDİ kopyasını
    // tutar. `load` bütün işlemleri okur, ayın işlemlerini tabloya TAŞIR (M15); kategorisiz
    // işlemlerin bir kısmı o ayda olduğundan aynı değer iki yere birden taşınamaz. Ödünç almak
    // (`&Transaction`) da olmaz: `Snapshot` kendi verisinin sahibi olmalı, yükleme bitince
    // `find_all`'ın listesi düşer. Kopya, kategorisiz işlem sayısı kadardır (genelde onlarca).
    /// Depodaki bütün işlemlerden kutunun verisini kurar.
    pub fn build(transactions: &[Transaction]) -> InboxData {
        // Depo (tarih, id) sırasıyla verir; ters çevirince en yeni üstte.
        let pending = transactions
            .iter()
            .rev()
            .filter(|t| t.category.is_none())
            .cloned()
            .collect();

        // [OGREN] `BTreeMap::entry(..).or_insert(0)`: "anahtar yoksa 0 ile ekle, sonra değerine
        // değiştirilebilir referans ver". Sayma işini tek aramayla yapar. [KIYAS] C#'ta
        // `dict.TryGetValue` + `dict[key] = ...` ikilisi; Rust'ta Entry API bunu tek adıma indirir.
        let mut known: BTreeMap<(String, &Category), usize> = BTreeMap::new();
        let mut usage: BTreeMap<&Category, usize> = BTreeMap::new();
        for transaction in transactions {
            if let Some(category) = &transaction.category {
                *known
                    .entry((normalize(&transaction.description), category))
                    .or_insert(0) += 1;
                *usage.entry(category).or_insert(0) += 1;
            }
        }

        let known = known
            .into_iter()
            .map(|((normalized, category), count)| KnownDescription {
                normalized,
                category: category.clone(),
                count,
            })
            .collect();
        let mut usage: Vec<(Category, usize)> = usage
            .into_iter()
            .map(|(category, count)| (category.clone(), count))
            .collect();
        // En çok kullanılan önce; eşitlikte ada göre (BTreeMap'ten geldiği için zaten sıralı,
        // kararlı sıralama o sırayı korur).
        usage.sort_by_key(|(_, count)| std::cmp::Reverse(*count));

        InboxData {
            pending,
            known,
            usage,
        }
    }
}

// --- Kullanıcının seçimleri --------------------------------------------------------------------------

/// Şu anki işlem için seçilen kategori ve kural taslağı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Seçilen kategori.
    pub category: Category,
    /// "Benzer işlemler için kural ekle" açık mı?
    pub add_rule: bool,
    /// Eşleşme türü.
    pub kind: MatchKind,
    /// Kalıp metni (önerisi `suggest_pattern`'den, kullanıcı düzenleyebilir).
    pub pattern: String,
}

/// Bu oturumda sınıflandırılan bir işlem (soldaki listede `✓`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    /// İşlem.
    pub id: u32,
    /// Açıklaması. Yeniden yüklemeden sonra işlem artık kategorisiz listede olmadığı için
    /// kopyası burada tutulur.
    pub description: String,
    /// Verilen kategori.
    pub category: Category,
    /// Eklenen kuralın ayrıca kategori verdiği işlem sayısı (kural yoksa `None`).
    pub by_rule: Option<usize>,
}

/// Kategorisiz kutusunun durumu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InboxState {
    /// Seçilen kategori ve kural taslağı (seçilmediyse `None`).
    pub choice: Option<Choice>,
    /// "Yeni kategori" kutusu açıksa içindeki metin.
    pub new_category: Option<String>,
    /// "Şimdilik atla" denenler, atlanma sırasıyla (sıranın sonuna geçerler).
    pub skipped: Vec<u32>,
    /// Kaydedilmiş ama veri henüz yeniden yüklenmemiş işlemler: sırada gösterilmez.
    // [OGREN] `HashSet`, `Vec` değil: sıra ve önizleme her bekleyen işlem için "kaydedildi mi?"
    // diye sorar. Bir kural 30.000 işlem yakaladığında `Vec::contains` (doğrusal arama) bu soruyu
    // 30.000 × 30.000 kez karşılaştırmaya çevirir; `HashSet::contains` ortalama sabit sürelidir.
    // Sıra gerekmediği için küme doğru tip. (`skipped` ise `Vec`: orada SIRA anlamlı ve küçük.)
    // [KIYAS] C#'taki `HashSet<int>`, JS'teki `Set` ile aynı.
    pub settled: HashSet<u32>,
    /// Bu oturumda sınıflandırılanlar, sırasıyla.
    pub done: Vec<Done>,
    /// Düğme sırası, ilk yüklemede sabitlenir (`pin_options`).
    // [TASARIM] Sıra kullanıma göre (en çok kullanılan önce) belirleniyor; her kayıttan sonra
    // yeniden hesaplansaydı numaralar kayardı (ekran denemesinde Ulaşım `6`'dan `4`'e geçti).
    // Kullanıcı `6`'ya basmayı öğrenmişken altındaki kategorinin değişmesi tam da hızlı
    // sınıflandırmayı bozan şey. Sıra oturum başında sabitlenir; yeni kategoriler sona eklenir.
    pub pinned: Vec<Category>,
}

/// Kutuya gelen mesajlar (`state::Message::Inbox` içinde taşınır).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxMessage {
    /// Kategori düğmesi ya da `1`–`8`: listedeki sırası (0'dan başlar).
    ChooseOption(usize),
    /// `9` ya da "Yeni kategori" düğmesi.
    StartNewCategory,
    /// Yeni kategori kutusu değişti.
    NewCategoryChanged(String),
    /// Yeni kategori kutusunda `Enter`.
    SubmitNewCategory,
    /// "Benzer işlemler için kural ekle" düğmesi.
    ToggleRule,
    /// Eşleşme türü düğmesi.
    SetKind(MatchKind),
    /// Kalıp kutusu değişti.
    PatternChanged(String),
    /// `Enter` ya da "Kaydet ve sonraki".
    Save,
    /// `S` ya da "Şimdilik atla".
    Skip,
    /// `Esc`: seçimi ya da yeni kategori kutusunu kapat.
    Cancel,
}

/// `update`'in sonucu; `state` onu bir `Effect`'e çevirir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Yalnızca durum değişti.
    Nothing,
    /// Yeni kategori kutusuna odaklan.
    FocusNewCategory,
    /// Kalıp kutusuna odaklan.
    FocusPattern,
    /// Kaydetme istendi. İsteği `state` kurar, çünkü saklanan önizleme orada (`classification`).
    SaveRequested,
}

// --- Türetilen değerler --------------------------------------------------------------------------------

/// Sıra: önce atlanmamışlar (en yeni üstte), sonra atlananlar (atlanma sırasıyla). Kaydedilmiş
/// ama henüz yeniden yüklenmemiş işlemler yoktur.
pub fn queue<'a>(data: &'a InboxData, state: &InboxState) -> Vec<&'a Transaction> {
    let open = |t: &&Transaction| !state.settled.contains(&t.id);
    let mut queue: Vec<&Transaction> = data
        .pending
        .iter()
        .filter(open)
        .filter(|t| !state.skipped.contains(&t.id))
        .collect();
    for id in &state.skipped {
        if let Some(transaction) = data.pending.iter().filter(open).find(|t| t.id == *id) {
            queue.push(transaction);
        }
    }
    queue
}

/// Şu an sınıflandırılan işlem (sıranın başı).
pub fn current<'a>(data: &'a InboxData, state: &InboxState) -> Option<&'a Transaction> {
    queue(data, state).first().copied()
}

/// Kategori düğmeleri: önce sabitlenmiş sıra, sonra en çok kullanılanlar, sonra kurallarda geçip
/// henüz kullanılmamışlar; en fazla `MAX_OPTIONS`. "Diğer" önerilmez: kategorisizlik onun için var.
pub fn options<'a>(
    data: &'a InboxData,
    rules: &'a RuleSet,
    state: &'a InboxState,
) -> Vec<&'a Category> {
    let mut options: Vec<&Category> = Vec::new();
    let candidates = state
        .pinned
        .iter()
        .chain(data.usage.iter().map(|(category, _)| category))
        .chain(rules.categories());
    for category in candidates {
        if options.len() == MAX_OPTIONS {
            break;
        }
        if !category.is_other() && !options.contains(&category) {
            options.push(category);
        }
    }
    options
}

/// Düğme sırasını sabitler (yalnızca ilk kez; sonraki yüklemelerde sıra korunur).
pub fn pin_options(state: &mut InboxState, data: &InboxData, rules: &RuleSet) {
    if !state.pinned.is_empty() {
        return;
    }
    // Boş bir durumla hesaplanıyor: `options(.., state)` `state`'i ödünç alırken `state.pinned`'e
    // yazamayız. Geçici `InboxState::default()` satır sonunda düşer.
    state.pinned = options(data, rules, &InboxState::default())
        .into_iter()
        .cloned()
        .collect();
}

/// Önizlemede adıyla gösterilen satır (ilk `PREVIEW_EXAMPLES` tanesi).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// İşlemin tarihi.
    pub date: NaiveDate,
    /// İşlemin açıklaması.
    pub description: String,
    /// Kaydedince alacağı kategori.
    pub category: Category,
}

/// Kural panelinin önizlemesi.
// [TASARIM] Önizleme işlemleri ÖDÜNÇ almıyor (`&Transaction` yok), sahip olduğu veriyi tutuyor:
// `state` onu saklıyor (memoization) ve saklanan bir değer, ödünç aldığı anlık görüntüden ayrı
// yaşayamaz. İlk sürümde `RulePreview<'a>` işlem referansları tutuyordu ve her çizimde yeniden
// hesaplanıyordu; 100.000 işlemde bu kare başına ~40 ms demekti (ölçüm: benches/inbox.rs, ADR 0023).
// Bütün eşleşenlerden yalnızca kimlik + kategori (`Assignment`), ilk beşinden de gösterilecek
// metin kopyalanır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulePreview {
    /// Taslak geçersiz: kullanıcıya gösterilecek neden (kaydet düğmesi kapalı).
    Invalid(String),
    /// Taslak geçerli.
    Ready {
        /// Dosyaya eklenecek blok.
        toml: String,
        /// Kaydedince kategori alacak DİĞER kategorisiz işlemlerin TAMAMI. Kayıt bunu gönderir.
        assignments: Vec<Assignment>,
        /// Bunların ilk `PREVIEW_EXAMPLES` tanesi, gösterilmek üzere.
        examples: Vec<Example>,
        /// Kalıba uyan ama başka kategoride olan işlem sayısı (kural onları değiştirmez).
        conflicts: usize,
        /// Kalıp şu anki işlemin kendisine uyuyor mu?
        matches_current: bool,
    },
}

// [TASARIM] Önizleme, kural dosyasına ekleme yapıldıktan sonra yüklenecek kural kümesinin AYNISIYLA
// (`with_rule`) ve kaydetmenin kullanacağı fonksiyonla (`RuleSet::plan`) hesaplanır. Bu yüzden
// listede yalnızca yeni kuralın yakaladıkları değil, eski kuralların ARTIK yakaladığı kategorisizler
// (kural sonradan eklenmişse) de görünür: kaydedince onlar da değişecek, kullanıcı bunu bilmeli.
/// Seçimin kural taslağından önizleme.
pub fn preview(
    data: &InboxData,
    state: &InboxState,
    rules: &RuleSet,
    current: &Transaction,
    choice: &Choice,
) -> RulePreview {
    let draft = RuleDraft {
        category: choice.category.clone(),
        kind: choice.kind,
        pattern: choice.pattern.clone(),
    };
    let new_rule = match draft.build() {
        Ok(new_rule) => new_rule,
        Err(error) => return RulePreview::Invalid(draft_error(&error)),
    };

    let matcher = &new_rule.rule().matcher;
    let matches_current = matcher.matches(&normalize(&current.description));
    let conflicts = data
        .known
        .iter()
        .filter(|known| known.category != choice.category && matcher.matches(&known.normalized))
        .map(|known| known.count)
        .sum();

    let toml = new_rule.toml().to_string();
    let candidate = rules.with_rule(new_rule.into_rule());
    let mut assignments = Vec::new();
    let mut examples = Vec::new();
    for planned in candidate.plan(&data.pending) {
        let transaction = planned.transaction;
        if transaction.id == current.id || state.settled.contains(&transaction.id) {
            continue;
        }
        // [OGREN] `planned.category` bir `&Category`, ama `&'a Category` döndüremeyiz: kategori
        // fonksiyonun içinde kurulan aday kümeden (`candidate`) gelir ve küme fonksiyon bitince
        // düşer. Referans döndürmek E0515 ("returns a value referencing data owned by the current
        // function") verir. Bu yüzden kopyalanır (kısa bir `String`).
        if examples.len() < PREVIEW_EXAMPLES {
            examples.push(Example {
                date: transaction.date,
                description: transaction.description.clone(),
                category: planned.category.clone(),
            });
        }
        assignments.push(Assignment {
            id: transaction.id,
            category: planned.category.clone(),
        });
    }

    RulePreview::Ready {
        toml,
        assignments,
        examples,
        conflicts,
        matches_current,
    }
}

/// Taslak hatasının kullanıcı metni (`RuleError`'ın "kural 1 (..)" önekli metni burada anlamsız).
fn draft_error(error: &RuleError) -> String {
    match error {
        RuleError::EmptyPattern { .. } => "Kalıp boş: boş kalıp her açıklamayla eşleşirdi.".into(),
        RuleError::InvalidRegex { source, .. } => format!("Düzenli ifade geçersiz: {source}"),
        other => other.to_string(),
    }
}

/// Kaydedilebilir mi? Kategori seçilmiş olmalı; kural açıksa önizleme geçerli olmalı.
///
/// Görünümün "Kaydet" düğmesi her çizimde bunu sorar; bu yüzden ucuz olmalı (önizleme hesaplamaz).
pub fn can_save(state: &InboxState, shown: Option<&RulePreview>) -> bool {
    match &state.choice {
        None => false,
        Some(choice) if !choice.add_rule => true,
        Some(_) => matches!(shown, Some(RulePreview::Ready { .. })),
    }
}

/// Seçimden ve EKRANDA GÖSTERİLEN önizlemeden (`shown`) kaydedilecek istek; kaydedilemiyorsa
/// (seçim yok, taslak geçersiz) `None`.
pub fn classification(
    data: &InboxData,
    state: &InboxState,
    shown: Option<&RulePreview>,
) -> Option<Classification> {
    if !can_save(state, shown) {
        return None;
    }
    let current = current(data, state)?;
    let choice = state.choice.as_ref()?;

    let rule = match shown {
        // [OGREN] `toml.clone()` ve `assignments.clone()`: önizleme `state`'te kalmaya devam eder
        // (kayıt sürerken ekranda görünür), istek ise arka plan iş parçacığına TAŞINACAK sahip
        // olunan veri ister. İkisinin de yaşaması gerektiği için kopya doğru çözüm; kayıt başına
        // bir kez olur.
        Some(RulePreview::Ready {
            toml, assignments, ..
        }) if choice.add_rule => Some(RuleAddition {
            toml: toml.clone(),
            assignments: assignments.clone(),
        }),
        _ => None,
    };

    Some(Classification {
        assignment: Assignment {
            id: current.id,
            category: choice.category.clone(),
        },
        previous: current.category.clone(),
        rule,
    })
}

/// Yeni kategori kutusundaki metin geçerli bir kategori mi? Geçersizse nedeni.
pub fn new_category_error(text: &str) -> Option<String> {
    Category::new(text).err().map(|error| error.to_string())
}

// --- Güncelleme ----------------------------------------------------------------------------------------

/// Bir mesajı işler. `data` ve `rules` yalnızca okunur (önizleme ve seçenekler için).
pub fn update(
    state: &mut InboxState,
    message: InboxMessage,
    data: &InboxData,
    rules: &RuleSet,
) -> Outcome {
    match message {
        InboxMessage::ChooseOption(index) => match options(data, rules, state).get(index) {
            // `**category`: `get` → `Option<&&Category>`; `choose` sahip olunan bir kategori ister.
            Some(category) => choose((**category).clone(), state, data),
            None => Outcome::Nothing,
        },
        InboxMessage::StartNewCategory => {
            if current(data, state).is_none() {
                return Outcome::Nothing;
            }
            state.new_category = Some(String::new());
            Outcome::FocusNewCategory
        }
        InboxMessage::NewCategoryChanged(text) => {
            state.new_category = Some(text);
            Outcome::Nothing
        }
        InboxMessage::SubmitNewCategory => {
            let Some(text) = &state.new_category else {
                return Outcome::Nothing;
            };
            match Category::new(text) {
                Ok(category) => {
                    state.new_category = None;
                    choose(category, state, data)
                }
                // Geçersiz ad: kutu açık kalır, görünüm nedeni gösterir (`new_category_error`).
                Err(_) => Outcome::Nothing,
            }
        }
        InboxMessage::ToggleRule => {
            if let Some(choice) = &mut state.choice {
                choice.add_rule = !choice.add_rule;
            }
            Outcome::Nothing
        }
        InboxMessage::SetKind(kind) => {
            if let Some(choice) = &mut state.choice {
                choice.kind = kind;
            }
            Outcome::Nothing
        }
        InboxMessage::PatternChanged(pattern) => {
            if let Some(choice) = &mut state.choice {
                choice.pattern = pattern;
            }
            Outcome::Nothing
        }
        InboxMessage::Save => Outcome::SaveRequested,
        InboxMessage::Skip => {
            if let Some(transaction) = current(data, state) {
                let id = transaction.id;
                // Zaten atlanmışsa yine sona geçer (sıra döner).
                state.skipped.retain(|skipped| *skipped != id);
                state.skipped.push(id);
                state.choice = None;
                state.new_category = None;
            }
            Outcome::Nothing
        }
        InboxMessage::Cancel => {
            if state.new_category.is_some() {
                state.new_category = None;
            } else {
                state.choice = None;
            }
            Outcome::Nothing
        }
    }
}

/// Kategori seçildi: kural taslağı şu anki işlemin açıklamasından önerilir.
fn choose(category: Category, state: &mut InboxState, data: &InboxData) -> Outcome {
    let Some(transaction) = current(data, state) else {
        return Outcome::Nothing;
    };
    let pattern = suggest_pattern(&transaction.description);
    state.choice = Some(Choice {
        category,
        add_rule: true,
        kind: MatchKind::Contains,
        pattern,
    });
    Outcome::Nothing
}

/// Kayıt başarılı: işlem (ve kuralın yakaladıkları) sıradan çıkar, `done`'a eklenir.
pub fn record_saved(
    state: &mut InboxState,
    data: &InboxData,
    classification: &Classification,
    by_rule: Option<usize>,
) {
    let id = classification.assignment.id;
    let description = data
        .pending
        .iter()
        .find(|t| t.id == id)
        .map(|t| t.description.clone())
        .unwrap_or_default();
    state.settled.insert(id);
    if let Some(rule) = &classification.rule {
        state.settled.extend(rule.assignments.iter().map(|a| a.id));
    }
    state.skipped.retain(|skipped| *skipped != id);
    state.done.push(Done {
        id,
        description,
        category: classification.assignment.category.clone(),
        by_rule,
    });
    state.choice = None;
    state.new_category = None;
}

/// Geri alma başarılı: adımdaki işlemler sıraya döner, `done`'dan çıkar.
pub fn record_undone(state: &mut InboxState, ids: &[u32]) {
    state.settled.retain(|id| !ids.contains(id));
    state.done.retain(|done| !ids.contains(&done.id));
    state.choice = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use cuzdan_core::money::Money;

    fn category(name: &str) -> Category {
        Category::new(name).unwrap()
    }

    fn tx(id: u32, day: u32, description: &str, category_name: Option<&str>) -> Transaction {
        Transaction::new(
            id,
            NaiveDate::from_ymd_opt(2026, 12, day).unwrap(),
            description.to_string(),
            Money::from_kurus(-1_000),
            category_name.map(category),
        )
    }

    /// Depo sırasıyla: üç kategorisiz (1, 3, 5), üç kategorili.
    fn data() -> InboxData {
        InboxData::build(&[
            tx(1, 1, "TAKSİ DURAĞI", None),
            tx(2, 2, "MİGROS", Some("Market")),
            tx(3, 3, "KAFE MOLA", None),
            tx(4, 4, "MİGROS", Some("Market")),
            tx(5, 5, "TAKSİ 34", None),
            tx(6, 6, "TAKSİ YOLCULUK FAİZİ", Some("Faturalar")),
        ])
    }

    fn rules() -> RuleSet {
        RuleSet::from_toml_str(
            "[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n\n\
             [[kural]]\nkategori = \"Ulaşım\"\niceren = [\"otobus\"]\n",
        )
        .unwrap()
    }

    fn ids(queue: &[&Transaction]) -> Vec<u32> {
        queue.iter().map(|t| t.id).collect()
    }

    #[test]
    fn build_collects_pending_newest_first_and_counts_known_descriptions() {
        let data = data();
        let pending: Vec<u32> = data.pending.iter().map(|t| t.id).collect();
        assert_eq!(pending, [5, 3, 1]);
        let migros = data
            .known
            .iter()
            .find(|k| k.normalized == "migros")
            .unwrap();
        assert_eq!(migros.count, 2, "aynı açıklama ve kategori tek satır");
        assert_eq!(data.usage[0], (category("Market"), 2));
    }

    #[test]
    fn skipping_moves_a_transaction_to_the_end_of_the_queue() {
        let data = data();
        let mut state = InboxState::default();
        update(&mut state, InboxMessage::Skip, &data, &rules());
        assert_eq!(ids(&queue(&data, &state)), [3, 1, 5]);
        update(&mut state, InboxMessage::Skip, &data, &rules());
        update(&mut state, InboxMessage::Skip, &data, &rules());
        assert_eq!(
            ids(&queue(&data, &state)),
            [5, 3, 1],
            "hepsi atlanınca sıra döner"
        );
    }

    #[test]
    fn options_put_used_categories_first_then_rule_categories_without_other() {
        let data = data();
        let mut set = rules();
        set = set.with_rule(
            RuleDraft {
                category: Category::other(),
                kind: MatchKind::Contains,
                pattern: "x".into(),
            }
            .build()
            .unwrap()
            .into_rule(),
        );
        // [OGREN] Boş durum `let` ile bağlanıyor. `options(.., &InboxState::default())` doğrudan
        // yazıldığında E0716 çıktı ("temporary value dropped while borrowed"): geçici değer
        // ifadenin sonunda (`;`) düşer, ama `names` onun içinden ödünç alınmış `&str`'ler tutuyor.
        // `pin_options`'ta aynı kalıp sorunsuz: orada `.cloned()` ile kopya aynı ifadede alınıyor.
        let empty = InboxState::default();
        let names: Vec<&str> = options(&data, &set, &empty)
            .iter()
            .map(|c| c.name())
            .collect();
        assert_eq!(names, ["Market", "Faturalar", "Ulaşım"]);
    }

    #[test]
    fn pinned_options_keep_their_numbers_when_usage_changes() {
        let mut state = InboxState::default();
        pin_options(&mut state, &data(), &rules());
        // Faturalar artık daha çok kullanılıyor olsun.
        let busier = InboxData::build(&[
            tx(1, 1, "A", Some("Faturalar")),
            tx(2, 2, "B", Some("Faturalar")),
            tx(3, 3, "C", Some("Faturalar")),
            tx(4, 4, "D", Some("Evcil")),
        ]);
        pin_options(&mut state, &busier, &rules());
        let rules = rules();
        let names: Vec<&str> = options(&busier, &rules, &state)
            .iter()
            .map(|c| c.name())
            .collect();
        assert_eq!(
            names,
            ["Market", "Faturalar", "Ulaşım", "Evcil"],
            "yeni kategori sonda"
        );
    }

    #[test]
    fn choosing_suggests_a_pattern_from_the_current_description() {
        let data = data();
        let mut state = InboxState::default();
        // 0: Market. Şu anki işlem 5 (TAKSİ 34).
        update(&mut state, InboxMessage::ChooseOption(0), &data, &rules());
        let choice = state.choice.as_ref().unwrap();
        assert_eq!(choice.category, category("Market"));
        assert_eq!(choice.pattern, "taksi");
        assert!(choice.add_rule);
    }

    /// `state`'in yaptığı gibi: gösterilen önizlemeyi hesaplar ve kayıt isteğini ondan kurar.
    fn save(data: &InboxData, state: &InboxState) -> Option<Classification> {
        let shown = shown_preview(data, state);
        classification(data, state, shown.as_ref())
    }

    fn shown_preview(data: &InboxData, state: &InboxState) -> Option<RulePreview> {
        let current = current(data, state)?;
        let choice = state.choice.as_ref().filter(|choice| choice.add_rule)?;
        Some(preview(data, state, &rules(), current, choice))
    }

    fn choose_ulasim(state: &mut InboxState, data: &InboxData) {
        update(state, InboxMessage::StartNewCategory, data, &rules());
        update(
            state,
            InboxMessage::NewCategoryChanged("Ulaşım".into()),
            data,
            &rules(),
        );
        update(state, InboxMessage::SubmitNewCategory, data, &rules());
    }

    #[test]
    fn preview_lists_other_pending_transactions_and_conflicts() {
        let data = data();
        let mut state = InboxState::default();
        choose_ulasim(&mut state, &data);
        let current = current(&data, &state).unwrap();
        let choice = state.choice.clone().unwrap();

        let RulePreview::Ready {
            assignments,
            examples,
            conflicts,
            matches_current,
            toml,
        } = preview(&data, &state, &rules(), current, &choice)
        else {
            panic!("taslak geçerli olmalı");
        };
        assert_eq!(assignments.len(), 1);
        assert_eq!(assignments[0].id, 1, "TAKSİ DURAĞI; şu anki (5) hariç");
        assert_eq!(examples[0].description, "TAKSİ DURAĞI");
        assert_eq!(conflicts, 1, "TAKSİ YOLCULUK FAİZİ Faturalar'da");
        assert!(matches_current);
        assert!(toml.contains("kategori = \"Ulaşım\""));
    }

    #[test]
    fn an_invalid_regex_makes_the_preview_invalid_and_saving_impossible() {
        let data = data();
        let mut state = InboxState::default();
        choose_ulasim(&mut state, &data);
        update(
            &mut state,
            InboxMessage::SetKind(MatchKind::Regex),
            &data,
            &rules(),
        );
        update(
            &mut state,
            InboxMessage::PatternChanged("(taksi".into()),
            &data,
            &rules(),
        );

        let current = current(&data, &state).unwrap();
        let choice = state.choice.clone().unwrap();
        assert!(matches!(
            preview(&data, &state, &rules(), current, &choice),
            RulePreview::Invalid(reason) if reason.starts_with("Düzenli ifade geçersiz")
        ));
        assert!(!can_save(&state, shown_preview(&data, &state).as_ref()));
        assert!(save(&data, &state).is_none());

        // Kural kapatılınca yalnızca işlemin kendisi kaydedilebilir.
        update(&mut state, InboxMessage::ToggleRule, &data, &rules());
        let Some(classification) = save(&data, &state) else {
            panic!("kural kapalıyken kaydedilebilmeli");
        };
        assert!(classification.rule.is_none());
    }

    #[test]
    fn saving_sends_exactly_what_the_preview_showed() {
        let data = data();
        let mut state = InboxState::default();
        choose_ulasim(&mut state, &data);
        let current = current(&data, &state).unwrap();
        let choice = state.choice.clone().unwrap();
        let RulePreview::Ready { assignments, .. } =
            preview(&data, &state, &rules(), current, &choice)
        else {
            panic!("geçerli");
        };
        let shown: Vec<u32> = assignments.iter().map(|a| a.id).collect();

        let Some(classification) = save(&data, &state) else {
            panic!("kaydedilebilmeli");
        };
        assert_eq!(classification.assignment.id, 5);
        let sent: Vec<u32> = classification
            .rule
            .unwrap()
            .assignments
            .iter()
            .map(|a| a.id)
            .collect();
        assert_eq!(sent, shown);
    }

    #[test]
    fn an_invalid_new_category_keeps_the_box_open() {
        let data = data();
        let mut state = InboxState::default();
        update(&mut state, InboxMessage::StartNewCategory, &data, &rules());
        update(
            &mut state,
            InboxMessage::NewCategoryChanged("   ".into()),
            &data,
            &rules(),
        );
        update(&mut state, InboxMessage::SubmitNewCategory, &data, &rules());
        assert!(state.new_category.is_some());
        assert!(state.choice.is_none());
        assert!(new_category_error("   ").is_some());
        assert!(new_category_error("Evcil hayvan").is_none());
    }

    #[test]
    fn escape_closes_the_new_category_box_first_then_the_choice() {
        let data = data();
        let mut state = InboxState::default();
        update(&mut state, InboxMessage::ChooseOption(0), &data, &rules());
        update(&mut state, InboxMessage::StartNewCategory, &data, &rules());
        update(&mut state, InboxMessage::Cancel, &data, &rules());
        assert!(state.new_category.is_none());
        assert!(state.choice.is_some());
        update(&mut state, InboxMessage::Cancel, &data, &rules());
        assert!(state.choice.is_none());
    }

    #[test]
    fn saved_transactions_leave_the_queue_until_undone() {
        let data = data();
        let mut state = InboxState::default();
        choose_ulasim(&mut state, &data);
        let Some(classification) = save(&data, &state) else {
            panic!("kaydedilebilmeli");
        };
        record_saved(&mut state, &data, &classification, Some(1));
        assert_eq!(
            ids(&queue(&data, &state)),
            [3],
            "5 kaydedildi, 1'i kural yakaladı"
        );
        assert_eq!(state.done.len(), 1);
        assert_eq!(state.done[0].description, "TAKSİ 34");

        record_undone(&mut state, &[5, 1]);
        assert_eq!(ids(&queue(&data, &state)), [5, 3, 1]);
        assert!(state.done.is_empty());
    }
}
