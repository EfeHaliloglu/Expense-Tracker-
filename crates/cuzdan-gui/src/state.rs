//! Uygulama durumu, mesajlar ve saf `update` fonksiyonu (Elm mimarisinin "Model" ve "Update" kısmı).
//!
//! Bu modül iced'in widget'larını, pencereyi, depoyu ya da iş parçacıklarını bilmez. `update`
//! durumu değiştirir ve yapılması gereken yan etkiyi bir `Effect` DEĞERİ olarak döndürür; onu
//! yürütmek `app` modülünün işidir. Bu yüzden bütün etkileşim mantığı pencere açmadan test edilir.

use std::collections::VecDeque;
use std::ops::Deref;
use std::sync::Arc;

use chrono::NaiveDate;
use cuzdan_core::budget::Budget;
use cuzdan_core::budget_file::LimitChange;
use cuzdan_core::money::Money;
use cuzdan_core::month::YearMonth;
use cuzdan_core::rules::RuleSet;
use cuzdan_core::transaction::Transaction;

use crate::budget::{self, BudgetMessage, BudgetState};
use crate::commands::{self, Command, CommandMessage, CommandPalette};
use crate::data::{Loaded, Snapshot};
use crate::edit::{Classification, Step};
use crate::import::{self, ImportMessage, ImportPreview, ImportRequest, ImportState};
use crate::inbox::{self, Choice, InboxMessage, InboxState, Outcome, RulePreview};
use crate::rates::{RatesJob, RatesUpdate};
use crate::settings::{ConfigFile, ThemeChoice};
use crate::table::{self, CategoryFilter, SortColumn, TableQuery, Viewport};

/// Kenar çubuğundaki ekranlar, kısayol sırasıyla (`1`–`7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Aylık özet.
    Summary,
    /// İşlem listesi.
    Transactions,
    /// Kategorisiz işlemleri sınıflandırma.
    Uncategorized,
    /// Bütçe limitleri.
    Budget,
    /// Ekstre içe aktarma.
    Import,
    /// Kategori kuralları.
    Rules,
    /// Ayarlar.
    Settings,
}

impl Screen {
    /// Bütün ekranlar, kısayol sırasıyla. `ALL[0]` `1` tuşudur.
    pub const ALL: [Screen; 7] = [
        Screen::Summary,
        Screen::Transactions,
        Screen::Uncategorized,
        Screen::Budget,
        Screen::Import,
        Screen::Rules,
        Screen::Settings,
    ];

    /// Ekranın başlığı (kenar çubuğu ve üst çubuk).
    pub fn title(self) -> &'static str {
        match self {
            Screen::Summary => "Özet",
            Screen::Transactions => "İşlemler",
            Screen::Uncategorized => "Kategorisiz",
            Screen::Budget => "Bütçe",
            Screen::Import => "İçe aktar",
            Screen::Rules => "Kurallar",
            Screen::Settings => "Ayarlar",
        }
    }

    /// Kısayol numarası (`1`–`7`).
    pub fn number(self) -> usize {
        // `ALL` her varyantı içerdiği için `position` her zaman bulur; bulamazsa 0 yazılır.
        Screen::ALL
            .iter()
            .position(|screen| *screen == self)
            .map_or(0, |index| index + 1)
    }

    /// Kısayol numarasından ekran: `1` → Özet. Aralık dışıysa `None`.
    pub fn from_number(number: usize) -> Option<Screen> {
        Screen::ALL.get(number.checked_sub(1)?).copied()
    }

    /// Ekran henüz yapılmadıysa hangi aşamada yapılacağı (yer tutucu ekranda gösterilir).
    pub fn planned_stage(self) -> Option<&'static str> {
        match self {
            Screen::Summary
            | Screen::Transactions
            | Screen::Uncategorized
            | Screen::Import
            | Screen::Rules
            | Screen::Budget => None,
            Screen::Settings => Some("M18b"),
        }
    }
}

/// Geri alma geçmişinin en fazla adım sayısı.
pub const HISTORY_LIMIT: usize = 20;

// [OGREN] NEWTYPE ile eşitliği kendimiz tanımlamak. `State` testlerde `PartialEq` ile
// karşılaştırılıyor ama `RuleSet` `PartialEq` DEĞİL (içindeki `Regex` karşılaştırılamaz: iki
// farklı yazılmış ifade aynı dili tanıyabilir). `Rules`, `Arc<RuleSet>`'i sarar ve eşitliği
// "aynı kümeyi mi gösteriyorlar?" diye tanımlar (`Arc::ptr_eq`): kurallar ancak dosyadan yeniden
// okununca değişir ve her okuma yeni bir `Arc` üretir. `Deref` sayesinde `rules.categorize(..)`
// doğrudan çağrılır, sarmalayıcı görünmez olur.
// [KIYAS] C#'ta `Equals`'ı override etmek ya da `ReferenceEquals` kullanmak. Rust'ta eşitlik bir
// trait'tir (`PartialEq`); ya türetilir ya da elle yazılır, varsayılan referans eşitliği yoktur.
/// Kural kümesi: ucuz kopyalanır, eşitliği "aynı küme mi?" demektir.
#[derive(Debug, Clone, Default)]
pub struct Rules(Arc<RuleSet>);

impl Rules {
    /// Kümeyi sarar.
    pub fn new(rules: RuleSet) -> Rules {
        Rules(Arc::new(rules))
    }
}

impl PartialEq for Rules {
    fn eq(&self, other: &Rules) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Deref for Rules {
    type Target = RuleSet;

    fn deref(&self) -> &RuleSet {
        &self.0
    }
}

/// Bir kaydın sonucu (arka plandan `Message::Saved` ile gelir).
#[derive(Debug, Clone)]
pub struct Saved {
    /// Kaydedilen istek.
    pub classification: Classification,
    /// Geri almak için adım.
    pub step: Step,
    /// Kural eklendiyse yeni kural kümesi.
    pub rules: Option<Rules>,
    /// Kuralın ayrıca kategori verdiği işlem sayısı.
    pub by_rule: usize,
}

/// Bir geri almanın sonucu (`Message::Undone`).
#[derive(Debug, Clone)]
pub struct Reverted {
    /// Geri alınan adım.
    pub step: Step,
    /// Kural dosyası geri alındıysa yeniden okunmuş kurallar.
    pub rules: Option<Rules>,
}

/// Geri alma geçmişindeki bir adım.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    /// Adım.
    pub step: Step,
    /// Kullanıcıya gösterilen kısa açıklama ("“TAKSİ 34” → Ulaşım").
    pub label: String,
}

/// Ekranın üstünde gösterilen bildirim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Metin.
    pub text: String,
    /// Hata mı?
    pub error: bool,
    /// "Geri al" düğmesi gösterilsin mi?
    pub undoable: bool,
    /// Kaç saniye sonra kendiliğinden kapanacak (`None`: kullanıcı kapatana kadar durur).
    pub seconds_left: Option<u8>,
}

impl Notice {
    /// Bilgi bildirimlerinin ekranda kaldığı süre (EKRANLAR.md, ortak iskelet).
    pub const SECONDS: u8 = 5;

    // [TASARIM] Hatalar kendiliğinden KAPANMAZ: okunmadan kaybolan bir hata, hiç gösterilmemiş bir
    // hatadan farksızdır. Bilgi bildirimleri ise 5 sn sonra gider; "Geri al" düğmesi kaybolsa da
    // `Ctrl+Z` çalışmaya devam eder (geçmiş bildirimde değil `State.history`'de).
    /// Kendiliğinden kapanan bilgi bildirimi.
    pub fn info(text: impl Into<String>) -> Notice {
        Notice {
            text: text.into(),
            error: false,
            undoable: false,
            seconds_left: Some(Notice::SECONDS),
        }
    }

    /// "Geri al" düğmeli bilgi bildirimi.
    pub fn undoable(text: impl Into<String>) -> Notice {
        Notice {
            undoable: true,
            ..Notice::info(text)
        }
    }

    /// Kullanıcı kapatana kadar duran hata bildirimi.
    pub fn error(text: impl Into<String>) -> Notice {
        Notice {
            text: text.into(),
            error: true,
            undoable: false,
            seconds_left: None,
        }
    }
}

/// Odaklanılabilen giriş kutuları (`Effect::Focus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTarget {
    /// İşlemler: arama kutusu.
    Search,
    /// Kategorisiz: yeni kategori kutusu.
    NewCategory,
    /// Kategorisiz: kalıp kutusu.
    Pattern,
    /// Kurallar: "Bir açıklama dene" kutusu.
    Probe,
    /// Bütçe: bu sıradaki satırın limit kutusu.
    BudgetLimit(usize),
    /// Komut paletinin arama kutusu.
    CommandPalette,
}

/// Uygulamanın verisinin o anki hâli.
// [OGREN] Enum ile durum makinesi (bkz. docs/ogrenme/M08): "yükleniyor", "boş", "hazır" ve
// "hata" aynı anda olamaz. Bunları ayrı `bool` alanlarla (`is_loading`, `error: Option<..>`)
// tutsaydık "hem yükleniyor hem hata" gibi anlamsız birleşimler temsil edilebilir olurdu.
// Enum'da her hâl yalnızca kendi verisini taşır: `Snapshot`'a ancak `Ready` içindeyken erişilir.
#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    /// İlk yükleme sürüyor; henüz gösterilecek bir şey yok.
    Loading,
    /// Depoda hiç işlem yok: ilk açılış ekranı.
    Empty,
    /// Veri hazır. Yeni ay yüklenirken eski veri ekranda kalır (`reloading` doğru olur).
    Ready {
        /// Gösterilen veri.
        snapshot: Arc<Snapshot>,
        /// Başka bir ay yükleniyor mu?
        reloading: bool,
    },
    /// Yükleme başarısız; mesaj kullanıcıya gösterilir.
    Failed(String),
}

/// Kullanıcının ya da arka plan işlerinin ürettiği olaylar.
// [OGREN] iced, mesajların `Clone` olmasını ister: bir düğmenin `on_press(mesaj)` değeri her
// tıklamada KOPYALANIR. Büyük veri taşıyan `Loaded` bu yüzden anlık görüntüyü `Arc` içinde
// taşır (bkz. `data::Loaded`). Hata da `String` olarak taşınır, çünkü `RepositoryError` `Clone`
// değildir ve arayüzün hatadan tek ihtiyacı gösterilecek metindir.
// [KIYAS] Redux'taki "action" nesnelerine karşılık gelir: `{ type: 'NAVIGATE', screen }`. Rust'ta
// action tipleri bir enum'dur ve `match` her varyantı ele almaya zorlar; unutulan bir action
// derleme hatasıdır.
#[derive(Debug, Clone)]
pub enum Message {
    /// Kenar çubuğundan ya da `1`–`7` tuşlarıyla ekran değişimi.
    Navigate(Screen),
    /// Önceki ay (`←`).
    PreviousMonth,
    /// Sonraki ay (`→`).
    NextMonth,
    /// Hata ekranındaki "Yeniden dene".
    Retry,
    /// Arka plandaki yükleme bitti.
    Loaded(Result<Loaded, String>),
    /// İşlemler: arama kutusu değişti.
    SearchChanged(String),
    /// İşlemler: "en az" tutar kutusu değişti.
    MinAmountChanged(String),
    /// İşlemler: kategori süzgeç düğmesi.
    FilterCategory(CategoryFilter),
    /// İşlemler: sütun başlığına tıklandı.
    SortBy(SortColumn),
    /// İşlemler: satıra tıklandı (seçer ve ayrıntı panelini açar).
    Select(u32),
    /// `j`: sonraki satır.
    SelectNext,
    /// `k`: önceki satır.
    SelectPrevious,
    /// `Enter`: ayrıntı panelini aç/kapa.
    ToggleDetail,
    /// `Esc`: aramayı temizle, arama boşsa paneli kapat.
    Escape,
    /// `/`: İşlemler ekranına geç ve arama kutusuna odaklan (Kurallar ekranında: deneme kutusu).
    FocusSearch,
    /// İşlemler tablosu kaydırıldı (görünen alan değişti).
    TableScrolled(Viewport),
    /// Değiştiricisiz rakam tuşu: Kategorisiz ekranında kategori, başka ekranlarda ekran seçer.
    Digit(usize),
    /// `Enter`: ekrana göre (İşlemler: ayrıntı paneli, Kategorisiz: kaydet).
    Enter,
    /// `Ctrl+Z`: son adımı geri al.
    Undo,
    /// Kategorisiz kutusunun mesajları.
    Inbox(InboxMessage),
    /// Arka plandaki kayıt bitti.
    Saved(Result<Saved, String>),
    /// Arka plandaki geri alma bitti.
    Undone(Result<Reverted, String>),
    /// Bildirimi kapat.
    DismissNotice,
    /// Kurallar: deneme kutusu değişti.
    ProbeChanged(String),
    /// İçe aktar ekranının mesajları (dosya bırakma ve `Ctrl+O` her ekrandan gelir).
    Import(ImportMessage),
    /// "Kurları güncelle".
    UpdateRates,
    /// Süren kur güncellemesini iptal et.
    CancelRates,
    /// Arka plandaki kur güncellemesi bitti.
    RatesUpdated(Result<RatesUpdate, String>),
    /// Saat: saniyede bir (yalnızca bir şey zamana bağlıyken, bkz. `State::needs_clock`).
    Tick,
    /// Bütçe ekranının mesajları.
    Budget(BudgetMessage),
    /// `E`: Bütçe ekranında limitleri düzenlemeye başla (başka ekranlarda bir şey yapmaz).
    StartEditing,
    /// `Tab`: sonraki giriş kutusuna geç.
    FocusNext,
    /// `Shift+Tab`: önceki giriş kutusuna geç.
    FocusPrevious,
    /// Ayarlar: tema seçildi.
    ChooseTheme(ThemeChoice),
    /// İşletim sisteminin teması öğrenildi ya da değişti (`true`: koyu).
    SystemThemeChanged(bool),
    /// Arka plandaki tema kaydı bitti.
    ThemeSaved(Result<(), String>),
    /// Ayarlar: bu dosyanın klasörünü aç.
    OpenFolder(ConfigFile),
    /// Klasör açılamadı (dosya yöneticisi başlatılamadı).
    FolderFailed(String),
    /// Komut paletinin mesajları (`Ctrl+K`).
    Commands(CommandMessage),
}

/// `update`'in istediği yan etki. Yürüten `app` modülüdür.
// [OGREN] `Eq` artık türetilmiyor, yalnızca `PartialEq`: `ScrollTableTo` bir `f32` taşıyor ve
// `f32` `Eq` DEĞİLDİR, çünkü `NaN != NaN`. `Eq` "her değer kendine eşittir" (yansıma) sözü verir;
// kayan noktalı sayılar bu sözü tutamaz. Testlerdeki `assert_eq!` için `PartialEq` yeterli.
// M16'da `Copy` da gitti: `Classify` ve `Undo` yığında (heap) veri taşıyor (`Vec`, `String`).
// `Copy` yalnızca bit bit kopyalanabilen tiplere verilebilir; artık `Effect` taşınır (move).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Bir şey yapma.
    None,
    /// Bu ayın verisini yükle (`None`: en yeni ay).
    Load(Option<YearMonth>),
    /// Bir giriş kutusuna odaklan.
    Focus(FocusTarget),
    /// İşlemler tablosunu bu dikey konuma kaydır (piksel).
    ScrollTableTo(f32),
    /// Sınıflandırmayı depoya ve kural dosyasına yaz.
    Classify(Classification),
    /// Adımı geri al.
    Undo(Step),
    /// İşletim sisteminin dosya seçicisini aç.
    PickFile,
    /// Dosyayı arka planda oku ve önizle (depoya yazmaz).
    PrepareImport {
        /// Hangi dosya, hangi biçimle.
        request: ImportRequest,
        /// Önizlemede uygulanacak kurallar (o anki küme).
        rules: Rules,
    },
    /// Önizlenen ekstreyi kaydet.
    SaveImport(Arc<ImportPreview>),
    /// Kurları arka planda güncelle (iptal edilebilir görev).
    UpdateRates,
    /// Süren kur güncellemesini durdur.
    CancelRates,
    /// Bütçe limitlerini `butce.toml`'a yaz.
    SaveBudget(Vec<LimitChange>),
    /// Odağı sonraki giriş kutusuna taşı.
    FocusNext,
    /// Odağı önceki giriş kutusuna taşı.
    FocusPrevious,
    /// Temayı `arayuz.toml`'a yaz.
    SaveTheme(ThemeChoice),
    /// Dosyanın klasörünü işletim sisteminin dosya yöneticisinde aç.
    OpenFolder(ConfigFile),
}

/// İşlemler ekranının durumu: kullanıcının SEÇTİKLERİ. Süzülmüş liste burada değil, her seferinde
/// `table::apply` ile türetilir (ADR 0022).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableState {
    /// Arama, süzgeçler ve sıralama.
    pub query: TableQuery,
    /// "En az" kutusunda yazan metin. Ayrıştırılmış değer `query.min_amount`'ta; metin ayrıca
    /// tutulur, çünkü kullanıcı yazarken ("1.2" gibi) metin henüz geçerli bir tutar olmayabilir.
    pub min_amount_text: String,
    /// Seçili işlemin kimliği (satır numarası değil; bkz. `table::keep_selection`).
    pub selected: Option<u32>,
    /// Ayrıntı paneli açık mı?
    pub detail_open: bool,
    /// Tablonun görünen alanı (satır penceresi ve kaydırma için).
    pub viewport: Viewport,
}

impl TableState {
    /// "En az" kutusundaki metin geçerli bir tutar değil mi? (Boş metin geçerlidir: süzgeç yok.)
    pub fn min_amount_invalid(&self) -> bool {
        !self.min_amount_text.trim().is_empty() && self.query.min_amount.is_none()
    }
}

/// Kural önizlemesi ve hangi girdilerden hesaplandığı.
// [OGREN] ÖNBELLEĞE ALMA (memoization): pahalı bir hesabın sonucunu, girdileriyle birlikte saklayıp
// girdiler değişmedikçe yeniden kullanmak. Elm mimarisinde `view` her çizimde çağrılır (her fare
// hareketi bir çizim); önizleme orada hesaplansaydı 100.000 işlemde kare başına ~40 ms giderdi.
// Burada `update`'in sonunda girdiler karşılaştırılır, yalnızca değiştiyse yeniden hesaplanır.
// [KIYAS] React'teki `useMemo(() => preview(...), [snapshot, rules, current, choice])`. Oradaki
// bağımlılık dizisinin karşılığı `PreviewInputs`.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedPreview {
    /// Önizlemenin kendisi: görünüm bunu çizer, kayıt bunu gönderir.
    pub preview: RulePreview,
    inputs: PreviewInputs,
}

/// Önizlemenin bağlı olduğu her şey. Biri değişince önizleme eskir.
#[derive(Debug, Clone, PartialEq)]
struct PreviewInputs {
    snapshot: Arc<Snapshot>,
    rules: Rules,
    current: u32,
    choice: Choice,
    // [DIKKAT] Kümenin kendisi değil BOYUTU: tek bir mesaj `settled`'a ya yalnızca ekler
    // (`record_saved`) ya da yalnızca çıkarır (`record_undone`), ve önizleme her mesajdan sonra
    // karşılaştırılır. Yani içerik değiştiyse boyut da değişmiştir; 30.000 öğelik bir kümeyi her
    // mesajda kopyalayıp karşılaştırmaya gerek yok.
    settled: usize,
}

impl PreviewInputs {
    /// Aynı girdiler mi? Anlık görüntü içeriğiyle değil KİMLİĞİYLE (`Arc::ptr_eq`) karşılaştırılır:
    /// yeni yüklenen her veri yeni bir `Arc`'tır ve 100.000 işlemi tek tek karşılaştırmak, önbelleğin
    /// kurtardığı süreyi geri harcamak olurdu. Kurallar da öyle (`Rules`'un `PartialEq`'i).
    fn same_as(&self, other: &PreviewInputs) -> bool {
        Arc::ptr_eq(&self.snapshot, &other.snapshot)
            && self.rules == other.rules
            && self.current == other.current
            && self.choice == other.choice
            && self.settled == other.settled
    }
}

/// Kurallar ekranındaki "bu ay" sayıları ve hesaplandıkları girdiler (`CachedPreview` ile aynı fikir).
#[derive(Debug, Clone, PartialEq)]
pub struct CachedCounts {
    /// Her kuralın bu ay kaç işlemde kazandığı, `RuleSet::rules` sırasıyla.
    pub counts: Vec<usize>,
    snapshot: Arc<Snapshot>,
    rules: Rules,
}

/// Uygulamanın bütün durumu.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// Seçili ekran.
    pub screen: Screen,
    /// Verinin hâli.
    pub data: Data,
    /// Bugünün tarihi ("ay sürüyor" yazısı için). Dışarıdan verilir ki testler sabit gün kullansın.
    pub today: NaiveDate,
    /// İşlemler ekranının durumu. Ay değişse de korunur: arama ve süzgeçler aynı kalır.
    pub table: TableState,
    /// Kategori kuralları (kural eklenip geri alındıkça değişir).
    pub rules: Rules,
    /// Kategorisiz kutusunun durumu.
    pub inbox: InboxState,
    /// Geri alınabilir adımlar, en yenisi sonda (en fazla `HISTORY_LIMIT`).
    // [OGREN] `VecDeque`: iki ucundan da ucuzca (O(1)) ekleyip çıkarılabilen halka tampon (ring
    // buffer). Geri alma sondan çıkarır (`pop_back`), sınır aşılınca en eski baştan atılır
    // (`pop_front`). `Vec`'te baştan çıkarmak bütün öğeleri kaydırır (O(n)).
    pub history: VecDeque<HistoryEntry>,
    /// Arka planda bir yazma (kayıt ya da geri alma) sürüyor mu? Sürerken yenisi başlamaz.
    pub writing: bool,
    /// Geri alınmakta olan adımın etiketi (sonuç gelince bildirimde gösterilir).
    pub undoing: Option<String>,
    /// Gösterilen bildirim.
    pub notice: Option<Notice>,
    /// Kategorisiz ekranının kural önizlemesi (kural kapalıysa ya da seçim yoksa `None`).
    pub preview: Option<CachedPreview>,
    /// Kurallar ekranındaki deneme kutusunun metni.
    pub probe: String,
    /// Kurallar ekranındaki kural başına sayılar (ekran hiç açılmadıysa `None`).
    pub rule_counts: Option<CachedCounts>,
    /// İçe aktar ekranının durumu.
    pub import: ImportState,
    /// Kur güncellemesinin hâli.
    pub rates: RatesJob,
    /// Depodaki en yeni kurun tarihi (yüklemeden ya da güncellemeden öğrenilir).
    pub rates_date: Option<NaiveDate>,
    /// Bütçe limitleri (Bütçe ekranından düzenlendikçe değişir; her yükleme bunu kullanır).
    pub budget: Budget,
    /// Bütçe ekranının düzenleme durumu.
    pub budget_edit: BudgetState,
    /// Seçilen tema (açılışta `arayuz.toml`'dan).
    pub theme: ThemeChoice,
    /// İşletim sistemi koyu temada mı? (`ThemeChoice::System` için; öğrenilene kadar açık.)
    pub system_dark: bool,
    /// Komut paleti (`None`: kapalı).
    pub commands: Option<CommandPalette>,
}

impl State {
    /// Başlangıç durumu ve ilk yan etki: en yeni ayı yükle.
    pub fn new(today: NaiveDate, rules: Rules, budget: Budget) -> (State, Effect) {
        let state = State {
            screen: Screen::Summary,
            data: Data::Loading,
            today,
            table: TableState::default(),
            rules,
            inbox: InboxState::default(),
            history: VecDeque::new(),
            writing: false,
            undoing: None,
            notice: None,
            preview: None,
            probe: String::new(),
            rule_counts: None,
            import: ImportState::default(),
            rates: RatesJob::Idle,
            rates_date: None,
            budget,
            budget_edit: BudgetState::default(),
            theme: ThemeChoice::default(),
            system_dark: false,
            commands: None,
        };
        (state, Effect::Load(None))
    }

    /// Koyu renkler mi kullanılıyor (seçime ve işletim sistemine göre)?
    pub fn is_dark(&self) -> bool {
        self.theme.is_dark(self.system_dark)
    }

    fn update_commands(&mut self, message: CommandMessage) -> Effect {
        match commands::update(&mut self.commands, message) {
            commands::Outcome::Nothing => Effect::None,
            commands::Outcome::Opened => Effect::Focus(FocusTarget::CommandPalette),
            // Tek mesaja sığmayan komut: önce ekran, sonra düzenleme (`E` yalnızca Bütçe'de çalışır).
            commands::Outcome::Run(Command::EditLimits) => {
                self.screen = Screen::Budget;
                self.update_budget(BudgetMessage::Edit)
            }
            // [OGREN] Komut bir `Message` üretir ve aynı `handle`'a geri verilir (özyineleme,
            // recursion). Böylece "palet ile geri al" ve "Ctrl+Z ile geri al" TEK kod yolundan geçer;
            // paletin kendi eylem kopyaları yok.
            commands::Outcome::Run(command) => self.handle(command.message()),
        }
    }

    /// Hazır veri varsa ona erişim.
    pub fn snapshot(&self) -> Option<&Snapshot> {
        match &self.data {
            // [OGREN] `Arc<Snapshot>`'tan `&Snapshot` almak: `&**snapshot` yerine `as_ref()`.
            // `Arc` bir akıllı işaretçidir (smart pointer); `Deref` sayesinde çoğu yerde
            // `&Snapshot` gibi davranır.
            Data::Ready { snapshot, .. } => Some(snapshot.as_ref()),
            _ => None,
        }
    }

    /// Önceki aya geçilebilir mi? (Depodaki en eski aydan geriye gidilmez.)
    pub fn can_go_previous(&self) -> bool {
        self.snapshot()
            .is_some_and(|s| s.month > s.earliest_month && !self.is_reloading())
    }

    /// Sonraki aya geçilebilir mi? (Depodaki en yeni aydan ileri gidilmez.)
    pub fn can_go_next(&self) -> bool {
        self.snapshot()
            .is_some_and(|s| s.month < s.latest_month && !self.is_reloading())
    }

    /// İşlemler tablosunda görünen satırlar (süzülmüş ve sıralanmış).
    pub fn visible_rows(&self) -> Vec<&Transaction> {
        rows_of(&self.data, &self.table.query)
    }

    // [OGREN] ABONELİĞİ DURUMDAN TÜRETMEK. iced `subscription(&state)`'i her `update`'ten sonra
    // çağırır ve dönen aboneliklerin listesini bir öncekiyle karşılaştırır: yeni gelen başlatılır,
    // listeden çıkan DURDURULUR. Saati yalnızca gerektiğinde istemek, boşta duran uygulamanın
    // saniyede bir uyanıp hiçbir şey yapmamasını engeller (pil, işlemci).
    // [KIYAS] JS'te `setInterval`'ı elle başlatıp `clearInterval` ile durdurmayı unutmamak gerekir;
    // burada "şu an saat gerekli mi?" sorusunun cevabı yeterli, başlatıp durdurmak çerçevenin işi.
    /// Saniyede bir `Tick` gerekiyor mu? (Kur güncellemesi sürüyor ya da süreli bir bildirim var.)
    pub fn needs_clock(&self) -> bool {
        matches!(self.rates, RatesJob::Running { .. })
            || self
                .notice
                .as_ref()
                .is_some_and(|notice| notice.seconds_left.is_some())
    }

    fn is_reloading(&self) -> bool {
        matches!(
            self.data,
            Data::Ready {
                reloading: true,
                ..
            }
        )
    }

    // [OGREN] `&mut self`: durumu yerinde değiştirir. TUI'deki `update(state, event) -> state`
    // durumu değer olarak alıp geri veriyordu (ADR 0013). iced ise `&mut State` verir; ikisi de
    // "tek sahip, tek yazan" kuralını korur: `update` çalışırken durumu başka hiçbir kod
    // okuyamaz ya da yazamaz. Bunu çalışma zamanında bir kilit değil, ödünç alma kuralları
    // (aynı anda tek `&mut`) derleme zamanında garanti eder.
    /// Bir mesajı işler, durumu günceller ve gereken yan etkiyi döndürür.
    pub fn update(&mut self, message: Message) -> Effect {
        let effect = self.handle(message);
        // [TASARIM] Önizleme her mesajdan SONRA, tek bir yerde tazelenir. Hangi mesajların onu
        // eskittiğini (kategori seçimi, kalıp, kayıt, geri alma, yeni veri, atlama…) tek tek
        // listelemek unutulmaya açık bir liste olurdu; girdileri karşılaştırmak ise ucuz.
        self.refresh_preview();
        self.refresh_rule_counts();
        effect
    }

    fn handle(&mut self, message: Message) -> Effect {
        // Komut paleti açıkken ok tuşları, `Enter` ve `Esc` ona gider: alttaki ekran (tablo seçimi,
        // ayrıntı paneli, düzenleme) palet kapanana kadar bunları görmez.
        if self.commands.is_some() {
            let for_palette = match message {
                Message::SelectNext => Some(CommandMessage::Next),
                Message::SelectPrevious => Some(CommandMessage::Previous),
                Message::Enter => Some(CommandMessage::Submit),
                Message::Escape => Some(CommandMessage::Close),
                _ => None,
            };
            if let Some(palette_message) = for_palette {
                return self.update_commands(palette_message);
            }
        }
        match message {
            Message::Navigate(screen) => {
                self.screen = screen;
                Effect::None
            }
            Message::PreviousMonth => {
                self.change_month(YearMonth::previous, self.can_go_previous())
            }
            Message::NextMonth => self.change_month(YearMonth::next, self.can_go_next()),
            Message::Retry => {
                self.data = Data::Loading;
                Effect::Load(None)
            }
            Message::Loaded(Ok(loaded)) => {
                // `match loaded` mesajın sahipliğini alır (move): içindeki `Arc` kopyalanmadan
                // doğrudan duruma taşınır.
                self.data = match loaded {
                    Loaded::Empty => Data::Empty,
                    Loaded::Ready(snapshot) => Data::Ready {
                        snapshot,
                        reloading: false,
                    },
                };
                // Başka bir ay geldi: eski seçim bu ayda yoksa kalkar.
                self.refresh_selection();
                if let Some(snapshot) = snapshot_of(&self.data) {
                    inbox::pin_options(&mut self.inbox, &snapshot.inbox, &self.rules);
                    self.rates_date = self.rates_date.max(snapshot.latest_rate);
                }
                Effect::None
            }
            Message::Loaded(Err(error)) => {
                self.data = Data::Failed(error);
                Effect::None
            }
            Message::SearchChanged(text) => {
                self.table.query.search = text;
                self.after_query_change()
            }
            Message::MinAmountChanged(text) => {
                // Geçersiz metin (yazılırken "1.2" gibi) süzgeci KALDIRIR; kutu kırmızıya döner
                // (`min_amount_invalid`). Eski geçerli değerde takılı kalmak, ekranda yazanla
                // tablonun uyuşmaması demek olurdu.
                self.table.query.min_amount = parse_min_amount(&text);
                self.table.min_amount_text = text;
                self.after_query_change()
            }
            Message::FilterCategory(filter) => {
                self.table.query.category = filter;
                self.after_query_change()
            }
            Message::SortBy(column) => {
                self.table.query.sort = self.table.query.sort.toggled(column);
                self.after_query_change()
            }
            Message::Select(id) => {
                self.table.selected = Some(id);
                self.table.detail_open = true;
                Effect::None
            }
            Message::SelectNext => self.step_selection(true),
            Message::SelectPrevious => self.step_selection(false),
            Message::ToggleDetail => self.toggle_detail(),
            Message::Escape => match self.screen {
                Screen::Uncategorized => self.update_inbox(InboxMessage::Cancel),
                Screen::Import => self.update_import(ImportMessage::Cancel),
                Screen::Budget => self.update_budget(BudgetMessage::Cancel),
                Screen::Rules => {
                    self.probe.clear();
                    Effect::None
                }
                _ => self.escape_table(),
            },
            Message::FocusSearch => {
                if self.screen == Screen::Rules {
                    return Effect::Focus(FocusTarget::Probe);
                }
                self.screen = Screen::Transactions;
                Effect::Focus(FocusTarget::Search)
            }
            Message::TableScrolled(viewport) => {
                self.table.viewport = viewport;
                Effect::None
            }
            Message::Digit(number) => {
                if self.screen == Screen::Uncategorized && self.snapshot().is_some() {
                    // `1`–`8` kategori, `9` yeni kategori.
                    return match number {
                        1..=inbox::MAX_OPTIONS => {
                            self.update_inbox(InboxMessage::ChooseOption(number - 1))
                        }
                        9 => self.update_inbox(InboxMessage::StartNewCategory),
                        _ => Effect::None,
                    };
                }
                match Screen::from_number(number) {
                    Some(screen) => self.update(Message::Navigate(screen)),
                    None => Effect::None,
                }
            }
            Message::Enter => match self.screen {
                Screen::Uncategorized => self.update_inbox(InboxMessage::Save),
                Screen::Import => self.update_import(ImportMessage::Confirm),
                Screen::Budget => self.update_budget(BudgetMessage::Save),
                _ => self.toggle_detail(),
            },
            Message::Inbox(message) => self.update_inbox(message),
            Message::Saved(Ok(saved)) => self.saved(saved),
            Message::Saved(Err(error)) => {
                self.writing = false;
                self.notice = Some(Notice::error(format!("Kaydedilemedi: {error}")));
                Effect::None
            }
            Message::Undo => self.undo(),
            Message::Undone(Ok(reverted)) => {
                self.writing = false;
                if let Some(rules) = reverted.rules {
                    self.rules = rules;
                }
                let ids: Vec<u32> = reverted.step.assigned_ids().collect();
                inbox::record_undone(&mut self.inbox, &ids);
                let label = self.undoing.take().unwrap_or_default();
                let text = format!("Geri alındı: {label}");
                self.notice = Some(if self.history.is_empty() {
                    Notice::info(text)
                } else {
                    Notice::undoable(text)
                });
                self.reload()
            }
            Message::Undone(Err(error)) => {
                self.writing = false;
                self.undoing = None;
                // [TASARIM] Başarısız geri almanın adımı geçmişe DÖNMEZ: hata çoğunlukla kalıcıdır
                // (kural dosyası elle değiştirilmiş) ve tekrar denemek aynı hatayı verir. ADR 0023.
                self.notice = Some(Notice::error(format!("Geri alınamadı: {error}")));
                Effect::None
            }
            Message::DismissNotice => {
                self.notice = None;
                Effect::None
            }
            Message::ProbeChanged(text) => {
                self.probe = text;
                Effect::None
            }
            Message::Import(message) => self.update_import(message),
            Message::UpdateRates => {
                if self.rates != RatesJob::Idle {
                    return Effect::None;
                }
                self.rates = RatesJob::Running { seconds: 0 };
                Effect::UpdateRates
            }
            Message::CancelRates => {
                if self.rates == RatesJob::Idle {
                    return Effect::None;
                }
                self.rates = RatesJob::Idle;
                self.notice = Some(Notice::info("Kur güncellemesi iptal edildi."));
                Effect::CancelRates
            }
            Message::RatesUpdated(result) => self.rates_updated(result),
            Message::Budget(message) => self.update_budget(message),
            Message::StartEditing => match self.screen {
                Screen::Budget => self.update_budget(BudgetMessage::Edit),
                _ => Effect::None,
            },
            Message::ChooseTheme(choice) => {
                // Hemen uygulanır; dosyaya yazmak arka planda. Yazılamazsa seçim yine de bu
                // oturumda geçerli kalır, yalnızca bir sonraki açılışa taşınmaz (bildirim söyler).
                if self.theme == choice {
                    return Effect::None;
                }
                self.theme = choice;
                Effect::SaveTheme(choice)
            }
            Message::SystemThemeChanged(dark) => {
                self.system_dark = dark;
                Effect::None
            }
            Message::ThemeSaved(Ok(())) => Effect::None,
            Message::ThemeSaved(Err(error)) => {
                self.notice = Some(Notice::error(format!("Tema kaydedilemedi: {error}")));
                Effect::None
            }
            Message::OpenFolder(file) => Effect::OpenFolder(file),
            Message::FolderFailed(error) => {
                self.notice = Some(Notice::error(format!("Klasör açılamadı: {error}")));
                Effect::None
            }
            Message::Commands(message) => self.update_commands(message),
            Message::FocusNext => Effect::FocusNext,
            Message::FocusPrevious => Effect::FocusPrevious,
            Message::Tick => {
                self.tick();
                Effect::None
            }
        }
    }

    /// İçe aktar ekranının mesajı. Dosya seçmek ve bırakmak her ekrandan çalışır ve ekranı açar.
    fn update_import(&mut self, message: ImportMessage) -> Effect {
        if matches!(
            message,
            ImportMessage::PickFile | ImportMessage::Dropped(_) | ImportMessage::Picked(Some(_))
        ) {
            self.screen = Screen::Import;
        }
        // Kategorisiz kutusunun kaydı ya da bir geri alma sürerken ikinci bir yazma başlamaz.
        if matches!(message, ImportMessage::Confirm) && self.writing {
            return Effect::None;
        }
        match import::update(&mut self.import, message) {
            import::Outcome::Nothing => Effect::None,
            import::Outcome::PickFile => Effect::PickFile,
            import::Outcome::Prepare(request) => self.prepare_import(request),
            import::Outcome::Save(preview) => {
                self.writing = true;
                self.notice = None;
                Effect::SaveImport(preview)
            }
            import::Outcome::Finished => {
                self.writing = false;
                // Yeni ekstre büyük olasılıkla en yeni ayı getirdi: en yeni ay yüklenir.
                if let Data::Ready { reloading, .. } = &mut self.data {
                    *reloading = true;
                }
                Effect::Load(None)
            }
            import::Outcome::SaveFailed(error) => {
                self.writing = false;
                self.notice = Some(Notice::error(format!("Kaydedilemedi: {error}")));
                Effect::None
            }
        }
    }

    /// Bütçe ekranının mesajı.
    fn update_budget(&mut self, message: BudgetMessage) -> Effect {
        // [OGREN] ALANLARI AYRI AYRI ÖDÜNÇ ALMAK (borrow splitting). `rows` hem `self.data`'dan
        // (anlık görüntü) hem `self.rules`'tan ödünç alır; aynı anda `self.budget_edit`'i
        // DEĞİŞTİRİYORUZ. Derleyici bir struct'ın FARKLI alanlarının ödünçlerini ayrı izler: biri
        // okunurken öbürü yazılabilir. `self.snapshot()` gibi `&self` alan bir METOT çağırsaydık,
        // ödünç bütün `self`'i kapsardı ve `&mut self.budget_edit` E0502 verirdi. Bu yüzden burada
        // serbest fonksiyon `snapshot_of(&self.data)` kullanılıyor.
        let rows = match snapshot_of(&self.data) {
            Some(snapshot) => budget::rows(snapshot, &self.rules),
            None => Vec::new(),
        };
        match budget::update(&mut self.budget_edit, message, &rows) {
            budget::Outcome::Nothing => Effect::None,
            budget::Outcome::Focus(index) => Effect::Focus(FocusTarget::BudgetLimit(index)),
            budget::Outcome::Save(changes) => {
                self.notice = None;
                Effect::SaveBudget(changes)
            }
            budget::Outcome::Saved(new_budget) => {
                self.budget = new_budget;
                self.notice = Some(Notice::info("Limitler kaydedildi."));
                self.reload()
            }
            budget::Outcome::SaveFailed(error) => {
                self.notice = Some(Notice::error(format!("Limitler kaydedilemedi: {error}")));
                Effect::None
            }
        }
    }

    fn prepare_import(&self, request: ImportRequest) -> Effect {
        // [OGREN] `self.rules.clone()` ucuz: `Rules` bir `Arc` sarmalayıcısı, kopyalanan yalnızca
        // sayaç. Etki, işin hangi kural kümesiyle yapılacağını DEĞER olarak taşır; okuma sürerken
        // kurallar değişse bile önizleme tutarlı tek bir kümeyle hesaplanır.
        Effect::PrepareImport {
            request,
            rules: self.rules.clone(),
        }
    }

    fn rates_updated(&mut self, result: Result<RatesUpdate, String>) -> Effect {
        // [DIKKAT] İptal edilen işin sonucu yine de gelebilir: iptal ile sonuç mesajı aynı anda
        // yola çıkmışsa. Kimse beklemiyorsa sonuç atılır (kaydedilmiş kurlar yine de depodadır ve
        // sonraki yüklemede görünür).
        if self.rates == RatesJob::Idle {
            return Effect::None;
        }
        self.rates = RatesJob::Idle;
        match result {
            Ok(update) => {
                self.rates_date = self.rates_date.max(Some(update.date));
                self.notice = Some(Notice::info(update.summary()));
                match import::retry_after_rates(&mut self.import) {
                    import::Outcome::Prepare(request) => self.prepare_import(request),
                    _ => Effect::None,
                }
            }
            Err(error) => {
                self.notice = Some(Notice::error(error));
                Effect::None
            }
        }
    }

    /// Saniyede bir: kur güncellemesinin süresi ilerler, süreli bildirim geri sayar.
    fn tick(&mut self) {
        if let RatesJob::Running { seconds } = &mut self.rates {
            *seconds = seconds.saturating_add(1);
        }
        if let Some(notice) = &mut self.notice
            && let Some(left) = &mut notice.seconds_left
        {
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.notice = None;
            }
        }
    }

    /// Kategorisiz kutusu mesajı: yalnızca o ekrandayken ve veri hazırken.
    fn update_inbox(&mut self, message: InboxMessage) -> Effect {
        if self.screen != Screen::Uncategorized || self.writing {
            return Effect::None;
        }
        // [OGREN] `self.snapshot()` burada KULLANILAMAZ: metot `self`'in tamamını ödünç alır ve
        // aynı anda `&mut self.inbox` istenince E0502 çıkar (M15'teki E0506'nın kardeşi). Alanlara
        // tek tek ulaşınca (`&self.data`, `&mut self.inbox`, `&self.rules`) derleyici onların AYRI
        // olduğunu görür. `snapshot_of` bu yüzden `&Data` alan serbest bir fonksiyon.
        let Some(snapshot) = snapshot_of(&self.data) else {
            return Effect::None;
        };
        match inbox::update(&mut self.inbox, message, &snapshot.inbox, &self.rules) {
            Outcome::Nothing => Effect::None,
            Outcome::FocusNewCategory => Effect::Focus(FocusTarget::NewCategory),
            Outcome::FocusPattern => Effect::Focus(FocusTarget::Pattern),
            // [DIKKAT] Saklanan önizleme burada TAZE: bir önceki mesajdan sonra `refresh_preview`
            // çalıştı ve `Save` mesajı girdilerin hiçbirini değiştirmedi. Kayıt, kullanıcının o an
            // ekranda gördüğü önizlemenin kendisini gönderir.
            Outcome::SaveRequested => {
                let shown = self.preview.as_ref().map(|cached| &cached.preview);
                match inbox::classification(&snapshot.inbox, &self.inbox, shown) {
                    Some(classification) => {
                        self.writing = true;
                        self.notice = None;
                        Effect::Classify(classification)
                    }
                    None => Effect::None,
                }
            }
        }
    }

    /// Kayıt başarılı: kurallar, kutu, geçmiş ve bildirim güncellenir; veri yeniden yüklenir.
    fn saved(&mut self, saved: Saved) -> Effect {
        self.writing = false;
        let has_rule = saved.classification.rule.is_some();
        if let Some(rules) = saved.rules {
            self.rules = rules;
        }

        let assignment = &saved.classification.assignment;
        let description = snapshot_of(&self.data)
            .and_then(|s| s.inbox.pending.iter().find(|t| t.id == assignment.id))
            .map_or_else(String::new, |t| t.description.clone());
        let mut label = format!("“{description}” → {}", assignment.category);
        if has_rule {
            label.push_str(&format!(" · kural eklendi, {} işlem daha", saved.by_rule));
        }

        if let Some(snapshot) = snapshot_of(&self.data) {
            let by_rule = has_rule.then_some(saved.by_rule);
            inbox::record_saved(
                &mut self.inbox,
                &snapshot.inbox,
                &saved.classification,
                by_rule,
            );
        }

        self.notice = Some(Notice::undoable(label.clone()));
        self.history.push_back(HistoryEntry {
            step: saved.step,
            label,
        });
        if self.history.len() > HISTORY_LIMIT {
            self.history.pop_front();
        }
        self.reload()
    }

    /// `Ctrl+Z`: geçmişin son adımını arka planda geri al.
    fn undo(&mut self) -> Effect {
        if self.writing {
            return Effect::None;
        }
        match self.history.pop_back() {
            Some(entry) => {
                self.writing = true;
                self.undoing = Some(entry.label);
                Effect::Undo(entry.step)
            }
            None => {
                self.notice = Some(Notice::info("Geri alınacak bir adım yok."));
                Effect::None
            }
        }
    }

    /// Kategorisiz ekranındaysak ve önizlemenin girdilerinden biri değiştiyse onu yeniden hesaplar.
    fn refresh_preview(&mut self) {
        if self.screen != Screen::Uncategorized {
            // Başka ekrandayken hesaplamaya gerek yok; geri dönüldüğünde girdiler karşılaştırılır.
            return;
        }
        let Data::Ready { snapshot, .. } = &self.data else {
            self.preview = None;
            return;
        };
        let current = inbox::current(&snapshot.inbox, &self.inbox);
        let choice = self.inbox.choice.as_ref().filter(|choice| choice.add_rule);
        let (Some(current), Some(choice)) = (current, choice) else {
            self.preview = None;
            return;
        };

        let inputs = PreviewInputs {
            snapshot: Arc::clone(snapshot),
            rules: self.rules.clone(),
            current: current.id,
            choice: choice.clone(),
            settled: self.inbox.settled.len(),
        };
        if let Some(cached) = &self.preview
            && cached.inputs.same_as(&inputs)
        {
            return;
        }
        let preview = inbox::preview(&snapshot.inbox, &self.inbox, &self.rules, current, choice);
        self.preview = Some(CachedPreview { preview, inputs });
    }

    /// Kurallar ekranındaysak ve veri ya da kurallar değiştiyse kural başına sayıları yeniden hesaplar.
    fn refresh_rule_counts(&mut self) {
        if self.screen != Screen::Rules {
            return;
        }
        let Data::Ready { snapshot, .. } = &self.data else {
            self.rule_counts = None;
            return;
        };
        if let Some(cached) = &self.rule_counts
            && Arc::ptr_eq(&cached.snapshot, snapshot)
            && cached.rules == self.rules
        {
            return;
        }
        let descriptions = snapshot
            .table
            .transactions()
            .iter()
            .map(|transaction| transaction.description.as_str());
        self.rule_counts = Some(CachedCounts {
            counts: self.rules.win_counts(descriptions),
            snapshot: Arc::clone(snapshot),
            rules: self.rules.clone(),
        });
    }

    /// Gösterilen ayı yeniden yükle (yazmadan sonra).
    fn reload(&mut self) -> Effect {
        match &mut self.data {
            Data::Ready {
                snapshot,
                reloading,
            } => {
                *reloading = true;
                Effect::Load(Some(snapshot.month))
            }
            _ => Effect::Load(None),
        }
    }

    fn toggle_detail(&mut self) -> Effect {
        {
            if !self.on_transactions() {
                return Effect::None;
            }
            if self.table.selected.is_some() {
                self.table.detail_open = !self.table.detail_open;
                return Effect::None;
            }
            // Seçim yokken Enter: ilk satırı seç ve aç.
            let effect = self.step_selection(true);
            self.table.detail_open = self.table.selected.is_some();
            effect
        }
    }

    fn escape_table(&mut self) -> Effect {
        if !self.on_transactions() {
            return Effect::None;
        }
        if !self.table.query.search.is_empty() {
            self.table.query.search.clear();
            return self.after_query_change();
        }
        self.table.detail_open = false;
        Effect::None
    }

    fn on_transactions(&self) -> bool {
        self.screen == Screen::Transactions && self.snapshot().is_some()
    }

    /// Sorgu değişti: seçim hâlâ görünüyorsa korunur ve görünür alana getirilir; yoksa kalkar
    /// ve tablo başa döner.
    fn after_query_change(&mut self) -> Effect {
        self.refresh_selection();
        let rows = rows_of(&self.data, &self.table.query);
        match table::position(&rows, self.table.selected) {
            Some(index) => reveal(index, self.table.viewport),
            None => Effect::ScrollTableTo(0.0),
        }
    }

    fn refresh_selection(&mut self) {
        let rows = self.visible_rows();
        self.table.selected = table::keep_selection(&rows, self.table.selected);
        // Seçim kalktıysa panel de kapanır: yoksa sonraki `j` paneli kendiliğinden açardı.
        if self.table.selected.is_none() {
            self.table.detail_open = false;
        }
    }

    /// `j`/`k`: seçimi bir satır kaydırır, gerekirse tabloyu da.
    fn step_selection(&mut self, forward: bool) -> Effect {
        if !self.on_transactions() {
            return Effect::None;
        }
        // [OGREN] AYRIK ALAN ÖDÜNÇLERİ (disjoint field borrows). İlk sürümde burada
        // `let rows = self.visible_rows();` vardı ve derleyici E0506 verdi: "cannot assign to
        // `self.table.selected` because it is borrowed". Sebep: METOT çağrısı (`&self`) `self`'in
        // TAMAMINI ödünç alır; dönen `rows` yaşadıkça `self`'in hiçbir alanı değiştirilemez.
        // Derleyici fonksiyonun içine bakmaz, yalnızca imzaya güvenir. `rows_of(&self.data, ..)`
        // ise yalnızca `data` ve `table.query` alanlarını ödünç alır; `table.selected` ayrı bir
        // alan olduğu için ona yazmak serbesttir. `refresh_selection` aynı kalıpla hata VERMEDİ:
        // orada `rows` atamadan sonra bir daha kullanılmıyor ve ödünç son kullanımda bitiyor
        // (NLL, "non-lexical lifetimes"). Ayrıntı: docs/ogrenme/M15, derleyici günlüğü.
        let rows = rows_of(&self.data, &self.table.query);
        self.table.selected = table::step(&rows, self.table.selected, forward);
        match table::position(&rows, self.table.selected) {
            Some(index) => reveal(index, self.table.viewport),
            None => Effect::None,
        }
    }

    // [OGREN] `step: fn(YearMonth) -> Option<YearMonth>`: bir FONKSİYON İŞARETÇİSİ (function
    // pointer) parametresi. `YearMonth::previous` ve `YearMonth::next` aynı imzaya sahip olduğu
    // için ikisi de verilebilir; böylece "önceki" ve "sonraki" için kod tekrar yazılmaz.
    // [KIYAS] C#'ta `Func<YearMonth, YearMonth?>` parametresi. Fark: `fn` işaretçisi hiçbir şey
    // yakalamaz (closure değildir), bu yüzden boyutu sabittir ve `Copy`'dir.
    fn change_month(&mut self, step: fn(YearMonth) -> Option<YearMonth>, allowed: bool) -> Effect {
        if !allowed {
            return Effect::None;
        }
        let Data::Ready {
            snapshot,
            reloading,
        } = &mut self.data
        else {
            return Effect::None;
        };
        let Some(target) = step(snapshot.month) else {
            return Effect::None;
        };
        // Eski veri ekranda kalır, yalnızca "yükleniyor" işaretlenir: ekran boşalıp
        // titremez ve kullanıcı arka arkaya basarsa ikinci basış yükleme bitene kadar yok sayılır.
        *reloading = true;
        Effect::Load(Some(target))
    }
}

/// Hazır veri varsa ona erişim (`State::snapshot`'ın alan düzeyindeki hâli, bkz. `update_inbox`).
fn snapshot_of(data: &Data) -> Option<&Snapshot> {
    match data {
        Data::Ready { snapshot, .. } => Some(snapshot.as_ref()),
        _ => None,
    }
}

/// Verinin ve sorgunun verdiği satırlar. Alanları ayrı ayrı aldığı için çağıran, aynı anda
/// `State`'in başka alanlarına yazabilir (bkz. `step_selection`).
fn rows_of<'a>(data: &'a Data, query: &TableQuery) -> Vec<&'a Transaction> {
    match data {
        Data::Ready { snapshot, .. } => table::apply(&snapshot.table, query),
        _ => Vec::new(),
    }
}

/// Seçili satır görünür alanın dışındaysa oraya kaydırma isteği.
fn reveal(index: usize, viewport: Viewport) -> Effect {
    table::scroll_to_reveal(index, viewport).map_or(Effect::None, Effect::ScrollTableTo)
}

/// "En az" kutusundaki metin: boşsa süzgeç yok; Türkçe tutar yazımı (`500`, `1.250,50`) kabul
/// edilir, eksi işareti yok sayılır (süzgeç mutlak değere bakar).
fn parse_min_amount(text: &str) -> Option<Money> {
    let trimmed = text.trim().trim_start_matches(['-', '−']);
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<Money>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cuzdan_core::report::MonthlyReport;

    use crate::chart::SpendingSeries;
    use crate::data::Uncategorized;
    use crate::inbox::InboxData;
    use crate::table::{Sort, TableData};
    use cuzdan_core::category::Category;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
    }

    fn month(text: &str) -> YearMonth {
        text.parse().unwrap()
    }

    fn snapshot(shown: &str, earliest: &str, latest: &str) -> Snapshot {
        Snapshot {
            month: month(shown),
            earliest_month: month(earliest),
            latest_month: month(latest),
            report: MonthlyReport::build(month(shown), &[]),
            budget: Vec::new(),
            spending: SpendingSeries::build(month(shown), today(), &[]),
            table: TableData::default(),
            inbox: InboxData::default(),
            month_uncategorized: Uncategorized::default(),
            all_uncategorized: 0,
            transaction_count: 1,
            latest_rate: None,
        }
    }

    fn ready(shown: &str, earliest: &str, latest: &str) -> State {
        let (mut state, _) = State::new(today(), Rules::default(), Budget::default());
        state.update(Message::Loaded(Ok(Loaded::Ready(Arc::new(snapshot(
            shown, earliest, latest,
        ))))));
        state
    }

    #[test]
    fn starts_loading_the_latest_month_on_the_summary() {
        let (state, effect) = State::new(today(), Rules::default(), Budget::default());
        assert_eq!(state.screen, Screen::Summary);
        assert_eq!(state.data, Data::Loading);
        assert_eq!(effect, Effect::Load(None));
    }

    #[test]
    fn empty_database_shows_first_run() {
        let (mut state, _) = State::new(today(), Rules::default(), Budget::default());
        let effect = state.update(Message::Loaded(Ok(Loaded::Empty)));
        assert_eq!(state.data, Data::Empty);
        assert_eq!(effect, Effect::None);
    }

    #[test]
    fn navigation_changes_screen_without_loading() {
        let mut state = ready("2026-12", "2026-10", "2026-12");
        assert_eq!(
            state.update(Message::Navigate(Screen::Budget)),
            Effect::None
        );
        assert_eq!(state.screen, Screen::Budget);
    }

    #[test]
    fn previous_month_loads_and_keeps_old_data_visible() {
        let mut state = ready("2026-12", "2026-10", "2026-12");
        let effect = state.update(Message::PreviousMonth);
        assert_eq!(effect, Effect::Load(Some(month("2026-11"))));
        // Eski ay hâlâ ekranda, yalnızca işaretli.
        assert_eq!(state.snapshot().unwrap().month, month("2026-12"));
        assert!(
            !state.can_go_previous(),
            "yükleme sürerken ikinci basış yok sayılır"
        );
    }

    #[test]
    fn cannot_leave_the_range_of_the_data() {
        let mut at_latest = ready("2026-12", "2026-10", "2026-12");
        assert_eq!(at_latest.update(Message::NextMonth), Effect::None);

        let mut at_earliest = ready("2026-10", "2026-10", "2026-12");
        assert_eq!(at_earliest.update(Message::PreviousMonth), Effect::None);
    }

    #[test]
    fn month_keys_do_nothing_before_data_arrives() {
        let (mut state, _) = State::new(today(), Rules::default(), Budget::default());
        assert_eq!(state.update(Message::NextMonth), Effect::None);
        assert_eq!(state.data, Data::Loading);
    }

    #[test]
    fn failure_is_shown_and_retry_reloads() {
        let (mut state, _) = State::new(today(), Rules::default(), Budget::default());
        state.update(Message::Loaded(Err("veritabanı kilitli".to_string())));
        assert_eq!(state.data, Data::Failed("veritabanı kilitli".to_string()));

        assert_eq!(state.update(Message::Retry), Effect::Load(None));
        assert_eq!(state.data, Data::Loading);
    }

    // --- İşlemler tablosu ---

    fn tx(id: u32, day: u32, description: &str, kurus: i64) -> Transaction {
        Transaction::new(
            id,
            NaiveDate::from_ymd_opt(2026, 12, day).unwrap(),
            description.to_string(),
            Money::from_kurus(kurus),
            Some(Category::new("Market").unwrap()),
        )
    }

    /// İşlemler ekranında, üç işlemli Aralık. Varsayılan sırayla satırlar: [3, 2, 1].
    fn on_transactions() -> State {
        let mut snapshot = snapshot("2026-12", "2026-12", "2026-12");
        snapshot.table = TableData::new(vec![
            tx(1, 1, "MİGROS", -50_000),
            tx(2, 5, "KAFE MOLA", -8_000),
            tx(3, 9, "MİGROS JET", -2_000),
        ]);
        let (mut state, _) = State::new(today(), Rules::default(), Budget::default());
        state.update(Message::Loaded(Ok(Loaded::Ready(Arc::new(snapshot)))));
        state.update(Message::Navigate(Screen::Transactions));
        state
    }

    fn visible_ids(state: &State) -> Vec<u32> {
        state.visible_rows().iter().map(|t| t.id).collect()
    }

    #[test]
    fn j_and_k_move_the_selection_in_visible_order() {
        let mut state = on_transactions();
        state.update(Message::SelectNext);
        assert_eq!(state.table.selected, Some(3), "seçim yokken j: ilk satır");
        state.update(Message::SelectNext);
        assert_eq!(state.table.selected, Some(2));
        state.update(Message::SelectPrevious);
        assert_eq!(state.table.selected, Some(3));
    }

    #[test]
    fn table_keys_do_nothing_on_other_screens() {
        let mut state = on_transactions();
        state.update(Message::Navigate(Screen::Summary));
        assert_eq!(state.update(Message::SelectNext), Effect::None);
        assert_eq!(state.table.selected, None);
        assert_eq!(state.update(Message::ToggleDetail), Effect::None);
    }

    #[test]
    fn selection_is_kept_when_the_filter_still_shows_it() {
        let mut state = on_transactions();
        state.update(Message::Select(1));
        state.update(Message::SearchChanged("migros".into()));
        assert_eq!(visible_ids(&state), [3, 1]);
        assert_eq!(state.table.selected, Some(1), "MİGROS hâlâ görünüyor");

        state.update(Message::SearchChanged("kafe".into()));
        assert_eq!(state.table.selected, None, "süzgeç dışında kaldı");
        assert!(!state.table.detail_open, "seçim kalkınca panel de kapanır");
        state.update(Message::SelectNext);
        assert!(!state.table.detail_open, "j paneli kendiliğinden açmaz");
    }

    #[test]
    fn query_change_without_selection_scrolls_to_the_top() {
        let mut state = on_transactions();
        assert_eq!(
            state.update(Message::SearchChanged("x".into())),
            Effect::ScrollTableTo(0.0)
        );
    }

    #[test]
    fn stepping_below_the_viewport_scrolls_the_table() {
        let mut state = on_transactions();
        // Yalnızca bir satır sığıyor: ikinci satıra inmek kaydırma ister.
        state.update(Message::TableScrolled(Viewport {
            offset: 0.0,
            height: table::ROW_HEIGHT,
        }));
        assert_eq!(state.update(Message::SelectNext), Effect::None);
        assert_eq!(
            state.update(Message::SelectNext),
            Effect::ScrollTableTo(table::ROW_HEIGHT)
        );
    }

    #[test]
    fn clicking_a_row_selects_it_and_opens_the_detail_and_enter_closes_it() {
        let mut state = on_transactions();
        state.update(Message::Select(2));
        assert!(state.table.detail_open);
        state.update(Message::ToggleDetail);
        assert!(!state.table.detail_open);
        assert_eq!(state.table.selected, Some(2), "panel kapanınca seçim kalır");
    }

    #[test]
    fn enter_without_selection_opens_the_first_row() {
        let mut state = on_transactions();
        state.update(Message::ToggleDetail);
        assert_eq!(state.table.selected, Some(3));
        assert!(state.table.detail_open);
    }

    #[test]
    fn escape_clears_the_search_first_then_closes_the_detail() {
        let mut state = on_transactions();
        state.update(Message::Select(1));
        state.update(Message::SearchChanged("migros".into()));
        state.update(Message::Escape);
        assert_eq!(state.table.query.search, "");
        assert!(state.table.detail_open, "ilk Esc yalnızca aramayı temizler");
        state.update(Message::Escape);
        assert!(!state.table.detail_open);
    }

    #[test]
    fn slash_opens_transactions_and_focuses_the_search() {
        let mut state = ready("2026-12", "2026-12", "2026-12");
        assert_eq!(
            state.update(Message::FocusSearch),
            Effect::Focus(FocusTarget::Search)
        );
        assert_eq!(state.screen, Screen::Transactions);
    }

    #[test]
    fn min_amount_accepts_turkish_amounts_and_flags_invalid_text() {
        let mut state = on_transactions();
        state.update(Message::MinAmountChanged("100".into()));
        assert_eq!(
            state.table.query.min_amount,
            Some(Money::from_kurus(10_000))
        );
        assert_eq!(visible_ids(&state), [1], "yalnızca 500 ₺'lik MİGROS");
        assert!(!state.table.min_amount_invalid());

        state.update(Message::MinAmountChanged("-1.250,50".into()));
        assert_eq!(
            state.table.query.min_amount,
            Some(Money::from_kurus(125_050)),
            "Türkçe binlik ve kuruş; eksi işareti yok sayılır"
        );

        state.update(Message::MinAmountChanged("yüz".into()));
        assert_eq!(state.table.query.min_amount, None, "geçersiz metin süzmez");
        assert!(state.table.min_amount_invalid());
        assert_eq!(visible_ids(&state), [3, 2, 1]);

        state.update(Message::MinAmountChanged("  ".into()));
        assert!(!state.table.min_amount_invalid(), "boş kutu geçerlidir");
    }

    #[test]
    fn sorting_by_amount_then_again_reverses() {
        let mut state = on_transactions();
        state.update(Message::SortBy(SortColumn::Amount));
        assert_eq!(visible_ids(&state), [1, 2, 3], "en büyük gider üstte");
        state.update(Message::SortBy(SortColumn::Amount));
        assert_eq!(visible_ids(&state), [3, 2, 1]);
        assert_ne!(state.table.query.sort, Sort::default());
    }

    #[test]
    fn loading_another_month_drops_a_selection_that_is_not_there() {
        let mut state = on_transactions();
        state.update(Message::Select(2));
        let november = snapshot("2026-11", "2026-11", "2026-12");
        state.update(Message::Loaded(Ok(Loaded::Ready(Arc::new(november)))));
        assert_eq!(state.table.selected, None);
    }

    // --- Kategorisiz kutusu ve geri alma ---

    fn uncategorized(id: u32, description: &str) -> Transaction {
        Transaction::new(
            id,
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            description.to_string(),
            Money::from_kurus(-1_000),
            None,
        )
    }

    /// Kategorisiz ekranında; iki kategorisiz (TAKSİ 1 ve 2), kurallarda "Market" var.
    fn on_inbox() -> State {
        let mut snapshot = snapshot("2026-12", "2026-12", "2026-12");
        snapshot.inbox = InboxData::build(&[
            uncategorized(1, "TAKSİ DURAĞI"),
            uncategorized(2, "TAKSİ 34"),
        ]);
        let rules =
            RuleSet::from_toml_str("[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n")
                .unwrap();
        let (mut state, _) = State::new(today(), Rules::new(rules), Budget::default());
        state.update(Message::Loaded(Ok(Loaded::Ready(Arc::new(snapshot)))));
        state.update(Message::Navigate(Screen::Uncategorized));
        state
    }

    fn save(state: &mut State) -> Classification {
        match state.update(Message::Enter) {
            Effect::Classify(classification) => classification,
            other => panic!("kayıt bekleniyordu: {other:?}"),
        }
    }

    fn saved(classification: Classification, step: Step) -> Message {
        Message::Saved(Ok(Saved {
            classification,
            step,
            rules: Some(Rules::default()),
            by_rule: 1,
        }))
    }

    #[test]
    fn digits_pick_categories_on_the_inbox_and_screens_elsewhere() {
        let mut state = on_inbox();
        state.update(Message::Digit(1));
        assert_eq!(state.screen, Screen::Uncategorized, "ekran değişmedi");
        assert_eq!(
            state.inbox.choice.as_ref().unwrap().category.name(),
            "Market"
        );

        state.update(Message::Navigate(Screen::Summary));
        state.update(Message::Digit(2));
        assert_eq!(state.screen, Screen::Transactions);
    }

    #[test]
    fn nine_opens_the_new_category_box_and_focuses_it() {
        let mut state = on_inbox();
        assert_eq!(
            state.update(Message::Digit(9)),
            Effect::Focus(FocusTarget::NewCategory)
        );
        assert_eq!(state.inbox.new_category.as_deref(), Some(""));
    }

    #[test]
    fn inbox_messages_are_ignored_on_other_screens() {
        let mut state = on_inbox();
        state.update(Message::Navigate(Screen::Summary));
        state.update(Message::Inbox(InboxMessage::Skip));
        assert!(state.inbox.skipped.is_empty());
    }

    #[test]
    fn saving_blocks_further_writes_until_the_result_arrives() {
        let mut state = on_inbox();
        state.update(Message::Digit(1));
        let classification = save(&mut state);
        assert_eq!(classification.assignment.id, 2, "en yeni üstte");
        assert!(state.writing);
        assert_eq!(
            state.update(Message::Enter),
            Effect::None,
            "ikinci Enter yok sayılır"
        );
        assert_eq!(state.update(Message::Undo), Effect::None);
    }

    #[test]
    fn a_successful_save_records_history_swaps_rules_and_reloads() {
        let mut state = on_inbox();
        let old_rules = state.rules.clone();
        state.update(Message::Digit(1));
        let classification = save(&mut state);

        let effect = state.update(saved(classification, Step::default()));
        assert_eq!(effect, Effect::Load(Some(month("2026-12"))));
        assert!(!state.writing);
        assert_ne!(state.rules, old_rules, "yeni kural kümesi");
        assert_eq!(state.history.len(), 1);
        assert!(
            state.history[0]
                .label
                .starts_with("“TAKSİ 34” → Market · kural eklendi")
        );
        assert!(state.notice.as_ref().unwrap().undoable);
        assert_eq!(state.inbox.done.len(), 1);
        // Kaydedilen (2) ve kuralın yakaladığı (1) sıradan çıktı: kutu boş.
        assert!(inbox::current(&state.snapshot().unwrap().inbox, &state.inbox).is_none());
    }

    #[test]
    fn undo_sends_the_last_step_and_puts_its_transactions_back() {
        let mut state = on_inbox();
        state.update(Message::Digit(1));
        let classification = save(&mut state);
        let step = Step {
            commands: vec![
                crate::edit::Command::Assign {
                    id: 2,
                    previous: None,
                },
                crate::edit::Command::Assign {
                    id: 1,
                    previous: None,
                },
            ],
        };
        state.update(saved(classification, step.clone()));

        assert_eq!(state.update(Message::Undo), Effect::Undo(step.clone()));
        assert!(state.history.is_empty());
        state.update(Message::Undone(Ok(Reverted { step, rules: None })));
        assert!(!state.writing);
        assert!(state.inbox.done.is_empty());
        let notice = state.notice.as_ref().unwrap();
        assert!(notice.text.starts_with("Geri alındı: “TAKSİ 34” → Market"));
        assert!(!notice.undoable, "geçmiş boş");
        let current = inbox::current(&state.snapshot().unwrap().inbox, &state.inbox);
        assert_eq!(current.map(|t| t.id), Some(2));
    }

    fn shown_assignments(state: &State) -> &[crate::edit::Assignment] {
        match state.preview.as_ref().map(|cached| &cached.preview) {
            Some(RulePreview::Ready { assignments, .. }) => assignments,
            other => panic!("geçerli önizleme bekleniyordu: {other:?}"),
        }
    }

    #[test]
    fn the_preview_is_computed_once_and_reused_until_an_input_changes() {
        let mut state = on_inbox();
        assert!(state.preview.is_none(), "seçim yokken önizleme yok");

        state.update(Message::Digit(1));
        let first = shown_assignments(&state).as_ptr();
        assert_eq!(shown_assignments(&state).len(), 1, "TAKSİ DURAĞI");

        // İlgisiz bir mesaj: aynı önizleme (aynı bellek), yeniden hesaplanmadı.
        state.update(Message::DismissNotice);
        assert_eq!(shown_assignments(&state).as_ptr(), first);

        // Kalıp değişti: yeniden hesaplandı.
        state.update(Message::Inbox(InboxMessage::PatternChanged("durag".into())));
        assert_eq!(shown_assignments(&state).len(), 1);
        state.update(Message::Inbox(InboxMessage::PatternChanged("yok".into())));
        assert!(shown_assignments(&state).is_empty());

        // Kural kapatıldı: önizleme yok.
        state.update(Message::Inbox(InboxMessage::ToggleRule));
        assert!(state.preview.is_none());
    }

    #[test]
    fn saving_sends_the_preview_on_screen() {
        let mut state = on_inbox();
        state.update(Message::Digit(1));
        let shown = shown_assignments(&state).to_vec();
        let classification = save(&mut state);
        assert_eq!(classification.rule.unwrap().assignments, shown);
    }

    #[test]
    fn undo_with_empty_history_only_says_so() {
        let mut state = on_inbox();
        assert_eq!(state.update(Message::Undo), Effect::None);
        assert!(
            state
                .notice
                .as_ref()
                .unwrap()
                .text
                .contains("Geri alınacak")
        );
    }

    #[test]
    fn failed_writes_show_an_error_and_unlock() {
        let mut state = on_inbox();
        state.update(Message::Digit(1));
        save(&mut state);
        state.update(Message::Saved(Err("disk dolu".into())));
        assert!(!state.writing);
        let notice = state.notice.as_ref().unwrap();
        assert!(notice.error && notice.text.contains("disk dolu"));
        assert!(state.history.is_empty());
    }

    #[test]
    fn history_keeps_only_the_last_twenty_steps() {
        let mut state = on_inbox();
        for _ in 0..HISTORY_LIMIT + 5 {
            state.writing = true;
            let classification = Classification {
                assignment: crate::edit::Assignment {
                    id: 1,
                    category: Category::new("Market").unwrap(),
                },
                previous: None,
                rule: None,
            };
            state.update(saved(classification, Step::default()));
        }
        assert_eq!(state.history.len(), HISTORY_LIMIT);
    }

    // --- Kurallar ekranı ---

    fn on_rules() -> State {
        let mut snapshot = snapshot("2026-12", "2026-12", "2026-12");
        snapshot.table = crate::table::TableData::new(vec![
            uncategorized(1, "MİGROS"),
            uncategorized(2, "MİGROS ATAŞEHİR"),
            uncategorized(3, "KAFE"),
        ]);
        let rules = RuleSet::from_toml_str(
            "[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n\
             [[kural]]\nkategori = \"Ulaşım\"\niceren = [\"taksi\"]\n",
        )
        .unwrap();
        let (mut state, _) = State::new(today(), Rules::new(rules), Budget::default());
        state.update(Message::Loaded(Ok(Loaded::Ready(Arc::new(snapshot)))));
        state.update(Message::Navigate(Screen::Rules));
        state
    }

    #[test]
    fn rule_counts_are_computed_on_the_rules_screen_and_follow_the_rules() {
        let mut state = on_rules();
        assert_eq!(state.rule_counts.as_ref().unwrap().counts, [2, 0]);

        // Kurallar değişince (kayıt, geri alma) sayılar yeniden hesaplanır.
        let more = RuleSet::from_toml_str("[[kural]]\nkategori = \"Kafe\"\niceren = [\"kafe\"]\n")
            .unwrap();
        state.rules = Rules::new(more);
        state.update(Message::DismissNotice);
        assert_eq!(state.rule_counts.as_ref().unwrap().counts, [1]);
    }

    #[test]
    fn rule_counts_are_not_computed_on_other_screens() {
        let mut state = on_rules();
        state.rule_counts = None;
        state.update(Message::Navigate(Screen::Summary));
        assert!(state.rule_counts.is_none());
    }

    #[test]
    fn slash_and_escape_work_on_the_probe_box() {
        let mut state = on_rules();
        assert_eq!(
            state.update(Message::FocusSearch),
            Effect::Focus(FocusTarget::Probe)
        );
        assert_eq!(state.screen, Screen::Rules, "İşlemler'e geçmez");
        state.update(Message::ProbeChanged("MİGROS".into()));
        assert_eq!(state.probe, "MİGROS");
        state.update(Message::Escape);
        assert!(state.probe.is_empty());
    }

    #[test]
    fn screen_numbers_round_trip() {
        for screen in Screen::ALL {
            assert_eq!(Screen::from_number(screen.number()), Some(screen));
        }
        assert_eq!(Screen::from_number(0), None);
        assert_eq!(Screen::from_number(8), None);
    }

    // --- İçe aktarma ve kurlar (M17) ---------------------------------------------------------

    fn import(message: ImportMessage) -> Message {
        Message::Import(message)
    }

    fn dropped(state: &mut State, name: &str) -> ImportRequest {
        let request = ImportRequest::detect(std::path::PathBuf::from(name));
        let effect = state.update(import(ImportMessage::Dropped(request.path.clone())));
        assert_eq!(
            effect,
            Effect::PrepareImport {
                request: request.clone(),
                rules: state.rules.clone(),
            }
        );
        request
    }

    fn preview_for(request: &ImportRequest) -> Arc<ImportPreview> {
        let transactions = vec![tx(1, 3, "MİGROS", -100), tx(2, 4, "TAKSİ", -50)];
        Arc::new(ImportPreview {
            request: request.clone(),
            size: 100,
            format: "ornek".into(),
            format_detail: String::new(),
            detected: true,
            currency: cuzdan_core::currency::Currency::Try,
            already_saved: vec![false; transactions.len()],
            transactions,
            errors: Vec::new(),
        })
    }

    fn previewing(state: &mut State) -> Arc<ImportPreview> {
        let request = dropped(state, "ekstre.csv");
        let preview = preview_for(&request);
        state.update(import(ImportMessage::Prepared(
            request,
            Ok(Arc::clone(&preview)),
        )));
        preview
    }

    #[test]
    fn dropping_a_file_on_any_screen_opens_import_and_reads_it() {
        let mut state = ready("2026-11", "2026-01", "2026-11");
        assert_eq!(state.screen, Screen::Summary);
        dropped(&mut state, "ekstre.csv");
        assert_eq!(state.screen, Screen::Import);
        assert!(matches!(state.import.stage, import::Stage::Reading(_)));
    }

    #[test]
    fn the_import_screen_works_on_an_empty_database() {
        let (mut state, _) = State::new(today(), Rules::default(), Budget::default());
        state.update(Message::Loaded(Ok(Loaded::Empty)));
        let effect = state.update(import(ImportMessage::PickFile));
        assert_eq!(effect, Effect::PickFile);
        assert_eq!(state.screen, Screen::Import);
    }

    #[test]
    fn enter_saves_the_shown_preview_and_escape_cancels_without_writing() {
        let mut state = ready("2026-11", "2026-01", "2026-11");
        let preview = previewing(&mut state);

        // Esc: önizleme atılır, hiçbir yazma etkisi yok.
        assert_eq!(state.update(Message::Escape), Effect::None);
        assert_eq!(state.import.stage, import::Stage::Choose);

        let preview_again = previewing(&mut state);
        assert_eq!(preview, preview_again);
        assert_eq!(
            state.update(Message::Enter),
            Effect::SaveImport(Arc::clone(&preview_again))
        );
        assert!(state.writing);
    }

    #[test]
    fn an_import_cannot_be_saved_while_another_write_runs() {
        let mut state = ready("2026-11", "2026-01", "2026-11");
        previewing(&mut state);
        state.writing = true;
        assert_eq!(state.update(Message::Enter), Effect::None);
        assert!(matches!(state.import.stage, import::Stage::Preview(_)));
    }

    #[test]
    fn a_finished_import_unlocks_and_loads_the_latest_month() {
        let mut state = ready("2026-05", "2026-01", "2026-11");
        previewing(&mut state);
        state.update(Message::Enter);
        let saved = cuzdan_core::repository::SaveSummary {
            inserted: 2,
            skipped: 0,
        };

        let effect = state.update(import(ImportMessage::Saved(Ok(saved))));
        assert_eq!(effect, Effect::Load(None));
        assert!(!state.writing);
        assert!(matches!(state.import.stage, import::Stage::Done(_)));
    }

    #[test]
    fn a_rate_update_runs_once_ticks_and_reports_a_clear_error() {
        let mut state = ready("2026-11", "2026-01", "2026-11");
        assert!(!state.needs_clock());
        assert_eq!(state.update(Message::UpdateRates), Effect::UpdateRates);
        assert_eq!(state.update(Message::UpdateRates), Effect::None);
        assert!(state.needs_clock());

        state.update(Message::Tick);
        state.update(Message::Tick);
        assert_eq!(state.rates, RatesJob::Running { seconds: 2 });

        state.update(Message::RatesUpdated(Err("TCMB'ye ulaşılamadı".into())));
        assert_eq!(state.rates, RatesJob::Idle);
        let notice = state.notice.as_ref().unwrap();
        assert!(notice.error && notice.seconds_left.is_none());
    }

    #[test]
    fn a_cancelled_rate_update_ignores_its_late_result() {
        let mut state = ready("2026-11", "2026-01", "2026-11");
        state.update(Message::UpdateRates);
        assert_eq!(state.update(Message::CancelRates), Effect::CancelRates);
        assert_eq!(state.update(Message::CancelRates), Effect::None);

        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let rate = cuzdan_core::currency::DailyRate::new(
            date,
            cuzdan_core::currency::Currency::Usd,
            "34".parse().unwrap(),
        )
        .unwrap();
        let update = RatesUpdate::new(vec![rate]).unwrap();
        state.update(Message::RatesUpdated(Ok(update)));
        assert_eq!(state.rates_date, None, "iptal edilen işin sonucu atıldı");
    }

    #[test]
    fn new_rates_retry_an_import_that_waited_for_them() {
        let mut state = ready("2026-11", "2026-01", "2026-11");
        let request = dropped(&mut state, "usd.csv");
        let failure = import::Failure {
            message: "kur yok".into(),
            remedy: import::Remedy::UpdateRates,
        };
        state.update(import(ImportMessage::Prepared(
            request.clone(),
            Err(failure),
        )));

        state.update(Message::UpdateRates);
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let rate = cuzdan_core::currency::DailyRate::new(
            date,
            cuzdan_core::currency::Currency::Usd,
            "34".parse().unwrap(),
        )
        .unwrap();
        let effect = state.update(Message::RatesUpdated(Ok(
            RatesUpdate::new(vec![rate]).unwrap()
        )));

        assert_eq!(
            effect,
            Effect::PrepareImport {
                request,
                rules: state.rules.clone(),
            }
        );
        assert_eq!(state.rates_date, Some(date));
        assert!(
            state
                .notice
                .as_ref()
                .unwrap()
                .text
                .starts_with("Kurlar güncellendi")
        );
    }

    #[test]
    fn info_notices_close_after_five_ticks_and_errors_stay() {
        let mut state = ready("2026-11", "2026-01", "2026-11");
        state.notice = Some(Notice::info("bilgi"));
        assert!(state.needs_clock());
        for _ in 0..Notice::SECONDS - 1 {
            state.update(Message::Tick);
        }
        assert!(state.notice.is_some());
        state.update(Message::Tick);
        assert!(state.notice.is_none());
        assert!(!state.needs_clock(), "saat artık gerekmiyor");

        state.notice = Some(Notice::error("hata"));
        for _ in 0..10 {
            state.update(Message::Tick);
        }
        assert!(state.notice.is_some());
    }

    // --- Bütçe ekranı ---

    fn with_budget(limits: &str) -> State {
        let budget = Budget::from_toml_str(limits).unwrap();
        let mut shown = snapshot("2026-12", "2026-01", "2026-12");
        shown.budget = budget.evaluate(&shown.report);
        let (mut state, _) = State::new(today(), Rules::default(), budget);
        state.update(Message::Loaded(Ok(Loaded::Ready(Arc::new(shown)))));
        state.update(Message::Navigate(Screen::Budget));
        state
    }

    const MARKET: &str = "[[limit]]\nkategori = \"Market\"\naylik = \"3.000,00\"\n";

    #[test]
    fn budget_limits_are_edited_saved_and_reloaded() {
        let mut state = with_budget(MARKET);
        // Düzenleme başlamadan `Enter` bir şey yapmaz.
        assert_eq!(state.update(Message::Enter), Effect::None);

        // Düzenleme ilk kutuya odaklanır: klavyeyle hemen yazılabilir.
        assert_eq!(
            state.update(Message::Budget(BudgetMessage::Edit)),
            Effect::Focus(FocusTarget::BudgetLimit(0))
        );
        state.update(Message::Budget(BudgetMessage::Input(0, "3.500".into())));
        let Effect::SaveBudget(changes) = state.update(Message::Enter) else {
            panic!("kayıt bekleniyordu");
        };
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].limit, Some(Money::from_kurus(350_000)));

        let saved =
            Budget::from_toml_str("[[limit]]\nkategori = \"Market\"\naylik = \"3.500,00\"\n")
                .unwrap();
        let effect = state.update(Message::Budget(BudgetMessage::Saved(Ok(saved.clone()))));
        // Yeni limitlerle aynı ay yeniden yüklenir (yükleme `state.budget`'ı kullanır).
        assert_eq!(effect, Effect::Load(Some(month("2026-12"))));
        assert_eq!(state.budget, saved);
        assert!(state.budget_edit.inputs.is_none());
        assert!(state.notice.as_ref().is_some_and(|notice| !notice.error));
    }

    #[test]
    fn the_e_key_edits_only_on_the_budget_screen() {
        let mut state = with_budget(MARKET);
        state.update(Message::Navigate(Screen::Summary));
        assert_eq!(state.update(Message::StartEditing), Effect::None);
        assert!(state.budget_edit.inputs.is_none());

        state.update(Message::Navigate(Screen::Budget));
        assert_eq!(
            state.update(Message::StartEditing),
            Effect::Focus(FocusTarget::BudgetLimit(0))
        );
        assert!(state.budget_edit.inputs.is_some());
    }

    #[test]
    fn escape_cancels_budget_editing_and_a_failed_save_keeps_the_inputs() {
        let mut state = with_budget(MARKET);
        state.update(Message::Budget(BudgetMessage::Edit));
        state.update(Message::Budget(BudgetMessage::Input(0, "1".into())));
        assert_eq!(state.update(Message::Escape), Effect::None);
        assert!(state.budget_edit.inputs.is_none());

        state.update(Message::Budget(BudgetMessage::Edit));
        state.update(Message::Budget(BudgetMessage::Input(0, "1".into())));
        state.update(Message::Enter);
        let effect = state.update(Message::Budget(BudgetMessage::Saved(Err(
            "dosya kilitli".into()
        ))));
        assert_eq!(effect, Effect::None);
        assert!(state.notice.as_ref().is_some_and(|notice| notice.error));
        assert_eq!(state.budget_edit.inputs.as_ref().unwrap()[0].text, "1");
        assert_eq!(state.budget, Budget::from_toml_str(MARKET).unwrap());
    }

    // --- Tema ve komut paleti (M18b) ---

    #[test]
    fn choosing_a_theme_applies_it_at_once_and_saves_it_once() {
        let mut state = on_transactions();
        assert!(!state.is_dark(), "sistem, sistem açıkken açık");
        state.update(Message::SystemThemeChanged(true));
        assert!(state.is_dark(), "sistem teması izlenir");

        assert_eq!(
            state.update(Message::ChooseTheme(ThemeChoice::Light)),
            Effect::SaveTheme(ThemeChoice::Light)
        );
        assert!(!state.is_dark());
        assert_eq!(
            state.update(Message::ChooseTheme(ThemeChoice::Light)),
            Effect::None,
            "aynı seçim yeniden yazılmaz"
        );

        state.update(Message::ThemeSaved(Err("salt okunur".into())));
        assert!(state.notice.as_ref().is_some_and(|notice| notice.error));
        assert_eq!(state.theme, ThemeChoice::Light, "seçim bu oturumda kalır");
    }

    #[test]
    fn the_open_palette_takes_arrows_enter_and_escape() {
        let mut state = on_transactions();
        assert_eq!(
            state.update(Message::Commands(CommandMessage::Toggle)),
            Effect::Focus(FocusTarget::CommandPalette)
        );
        state.update(Message::Commands(CommandMessage::Query("tema".into())));
        // `j`/`↓` tabloda satır seçerdi; palet açıkken paletin listesinde gezer.
        state.update(Message::SelectNext);
        assert_eq!(state.table.selected, None, "tablo seçimi değişmedi");
        assert_eq!(state.commands.as_ref().unwrap().selected, 1);

        // `Enter` ayrıntı panelini açmaz, seçili komutu çalıştırır (ikinci tema: koyu).
        assert_eq!(
            commands::search("tema")[1],
            Command::Theme(ThemeChoice::Dark)
        );
        assert_eq!(
            state.update(Message::Enter),
            Effect::SaveTheme(ThemeChoice::Dark)
        );
        assert!(state.commands.is_none());
        assert!(!state.table.detail_open);
        assert!(state.is_dark());

        state.update(Message::Commands(CommandMessage::Toggle));
        state.update(Message::Escape);
        assert!(state.commands.is_none(), "Esc kapatır");
    }

    #[test]
    fn the_edit_limits_command_opens_the_budget_screen_in_edit_mode() {
        let mut state = with_budget(MARKET);
        state.update(Message::Navigate(Screen::Summary));
        state.update(Message::Commands(CommandMessage::Toggle));
        state.update(Message::Commands(CommandMessage::Query("limit".into())));
        assert_eq!(
            state.update(Message::Commands(CommandMessage::Submit)),
            Effect::Focus(FocusTarget::BudgetLimit(0))
        );
        assert_eq!(state.screen, Screen::Budget);
        assert!(state.budget_edit.inputs.is_some());
    }
}
