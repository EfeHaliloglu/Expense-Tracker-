//! Uygulama durumu, mesajlar ve saf `update` fonksiyonu (Elm mimarisinin "Model" ve "Update" kısmı).
//!
//! Bu modül iced'in widget'larını, pencereyi, depoyu ya da iş parçacıklarını bilmez. `update`
//! durumu değiştirir ve yapılması gereken yan etkiyi bir `Effect` DEĞERİ olarak döndürür; onu
//! yürütmek `app` modülünün işidir. Bu yüzden bütün etkileşim mantığı pencere açmadan test edilir.

use std::sync::Arc;

use chrono::NaiveDate;
use cuzdan_core::month::YearMonth;

use crate::data::{Loaded, Snapshot};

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
            Screen::Summary => None,
            Screen::Transactions => Some("M15"),
            Screen::Uncategorized | Screen::Rules => Some("M16"),
            Screen::Import => Some("M17"),
            Screen::Budget | Screen::Settings => Some("M18"),
        }
    }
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
}

/// `update`'in istediği yan etki. Yürüten `app` modülüdür.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Bir şey yapma.
    None,
    /// Bu ayın verisini yükle (`None`: en yeni ay).
    Load(Option<YearMonth>),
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
}

impl State {
    /// Başlangıç durumu ve ilk yan etki: en yeni ayı yükle.
    pub fn new(today: NaiveDate) -> (State, Effect) {
        let state = State {
            screen: Screen::Summary,
            data: Data::Loading,
            today,
        };
        (state, Effect::Load(None))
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
                Effect::None
            }
            Message::Loaded(Err(error)) => {
                self.data = Data::Failed(error);
                Effect::None
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use cuzdan_core::report::MonthlyReport;

    use crate::chart::SpendingSeries;
    use crate::data::Uncategorized;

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
            month_uncategorized: Uncategorized::default(),
            all_uncategorized: 0,
            transaction_count: 1,
        }
    }

    fn ready(shown: &str, earliest: &str, latest: &str) -> State {
        let (mut state, _) = State::new(today());
        state.update(Message::Loaded(Ok(Loaded::Ready(Arc::new(snapshot(
            shown, earliest, latest,
        ))))));
        state
    }

    #[test]
    fn starts_loading_the_latest_month_on_the_summary() {
        let (state, effect) = State::new(today());
        assert_eq!(state.screen, Screen::Summary);
        assert_eq!(state.data, Data::Loading);
        assert_eq!(effect, Effect::Load(None));
    }

    #[test]
    fn empty_database_shows_first_run() {
        let (mut state, _) = State::new(today());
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
        let (mut state, _) = State::new(today());
        assert_eq!(state.update(Message::NextMonth), Effect::None);
        assert_eq!(state.data, Data::Loading);
    }

    #[test]
    fn failure_is_shown_and_retry_reloads() {
        let (mut state, _) = State::new(today());
        state.update(Message::Loaded(Err("veritabanı kilitli".to_string())));
        assert_eq!(state.data, Data::Failed("veritabanı kilitli".to_string()));

        assert_eq!(state.update(Message::Retry), Effect::Load(None));
        assert_eq!(state.data, Data::Loading);
    }

    #[test]
    fn screen_numbers_round_trip() {
        for screen in Screen::ALL {
            assert_eq!(Screen::from_number(screen.number()), Some(screen));
        }
        assert_eq!(Screen::from_number(0), None);
        assert_eq!(Screen::from_number(8), None);
    }
}
