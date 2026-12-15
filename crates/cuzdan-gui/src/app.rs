//! Kabuk: iced uygulamasını kurar, `Effect`'leri arka plan görevlerine (`Task`) çevirir ve
//! klavyeyi dinler.
//!
//! Mantık `state` modülünde, çizim `view` modülünde. Bu modül ikisini iced'e ve depoya bağlayan
//! ince katmandır: TUI'deki `app::dispatch` ile aynı rolü oynar (ADR 0013, ADR 0019).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use chrono::{Local, NaiveDate};
use cuzdan_core::budget::Budget;
use cuzdan_core::month::YearMonth;
use cuzdan_core::repository::TransactionRepository;
use cuzdan_core::rules::RuleSet;
use iced::keyboard::{self, Key, key::Named};
use iced::widget::operation::{self, AbsoluteOffset};
use iced::{Size, Subscription, Task, Theme, window};
use thiserror::Error;

use crate::data::{self, Loaded};
use crate::edit::{self, Classification, EditError, Step};
use crate::inbox::InboxMessage;
use crate::plot::Caches;
use crate::state::{Effect, FocusTarget, Message, Reverted, Rules, Saved, Screen, State};
use crate::{icon, theme, view};

/// Uygulamanın kullanıcıya görünen adı (pencere başlığı, kenar çubuğu).
///
/// [TASARIM] Görünen ad ile kod adı ayrı: crate'ler, `cuzdan` komutu, ortam değişkenleri ve
/// veritabanı dosyası eski adıyla kalır, yalnızca kullanıcının gördüğü ad "Walleteria"dır.
/// Gerekçe: ADR 0021.
pub const APP_NAME: &str = "Walleteria";

/// Masaüstü uygulamasının yapılandırması (`cuzdan-cli` doldurur).
#[derive(Debug, Clone)]
pub struct GuiConfig {
    /// Özet ekranında değerlendirilecek bütçe (boş olabilir).
    pub budget: Budget,
    /// Kenar çubuğunun altında gösterilen veritabanı adı (ör. `cuzdan.db`). Tam yol değil:
    /// dar sütuna sığmaz ve ekran görüntüsünde kullanıcı adını gösterir.
    pub database_label: String,
    /// Açılıştaki kategori kuralları (boş olabilir). Sonrasında kurallar `State`'te yaşar:
    /// kategorisiz kutusu kural ekleyip geri aldıkça değişirler.
    pub rules: RuleSet,
    /// Kural dosyasının yolu: kategorisiz kutusu yeni kuralları buraya ekler.
    pub rules_path: PathBuf,
}

/// Masaüstü uygulaması çalışırken oluşabilecek hatalar.
#[derive(Debug, Error)]
pub enum GuiError {
    /// Pencere ya da grafik arka ucu açılamadı (ör. sürücü sorunu).
    #[error("pencere açılamadı: {0}")]
    Window(#[from] iced::Error),
}

// [OGREN] `Arc<Mutex<R>>`: depo tek bir nesnedir (SQLite bağlantısı) ama ona hem arayüz iş
// parçacığından (görev başlatırken) hem arka plandaki iş parçacığından (sorgu çalışırken)
// ulaşmamız gerekir. `Arc` paylaşılan SAHİPLİĞİ, `Mutex` aynı anda tek erişimi sağlar.
// Desen M09'daki API ile aynı (ADR 0014); burada neden yine bu seçildiği: ADR 0019.
// [DIKKAT] `rusqlite::Connection` `Send`'dir (başka iş parçacığına taşınabilir) ama `Sync`
// DEĞİLDİR (iki iş parçacığından aynı anda kullanılamaz). `Mutex<T>`, `T: Send` ise `Sync` olur:
// kilit, "aynı anda" durumunu ortadan kaldırdığı için. Derleyici bunu tiplerden çıkarır; kilidi
// unutsaydık `Arc<SqliteRepository>`'yi iş parçacığına göndermek DERLENMEZDİ.
/// iced'in yönettiği uygulama değeri: saf durum + depoya erişim.
struct App<R> {
    state: State,
    repo: Arc<Mutex<R>>,
    config: Arc<GuiConfig>,
    /// Grafik önbellekleri: saf durumun parçası değil, çizim ayrıntısı (bkz. `plot::Caches`).
    caches: Caches,
}

impl<R> App<R>
where
    R: TransactionRepository + Send + 'static,
{
    fn boot(repo: Arc<Mutex<R>>, config: Arc<GuiConfig>) -> (App<R>, Task<Message>) {
        // [OGREN] `config.rules.clone()`: `boot` birden çok kez çağrılabilen bir `Fn` (aşağıda
        // `run`) ve `config` paylaşılan bir `Arc`; kuralları oradan TAŞIYAMAYIZ (move), çünkü
        // başkası da sahip. Durum kendi kopyasına sahip olmalı; kopya, kural sayısı kadar ve
        // açılışta bir kez (derlenmiş `Regex`'ler `Arc` içinde paylaşılır, yeniden derlenmez).
        let rules = Rules::new(config.rules.clone());
        let (state, effect) = State::new(Local::now().date_naive(), rules);
        let app = App {
            state,
            repo,
            config,
            caches: Caches::default(),
        };
        let task = app.perform(effect);
        (app, task)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        // Yeni veri geldi: grafiklerin eski çizimi artık yanlış. Önbellek veriyi tanımadığı için
        // (yalnızca boyuta bakar) onu boşaltmak kabuğun işi.
        if matches!(message, Message::Loaded(_)) {
            self.caches.clear();
        }
        let effect = self.state.update(message);
        self.perform(effect)
    }

    fn view(&self) -> iced::Element<'_, Message> {
        view::view(&self.state, &self.config, &self.caches)
    }

    // [OGREN] `Effect` → `Task`: `update` yalnızca NE yapılacağını söyler (`Effect::Load(ay)`),
    // NASIL yapılacağı burada. `Task::perform(future, f)` gelecekteki (future) bir değeri bekler,
    // bitince `f` ile bir mesaja çevirip `update`'e geri verir: tek yönlü veri akışı.
    fn perform(&self, effect: Effect) -> Task<Message> {
        match effect {
            Effect::None => Task::none(),
            Effect::Load(month) => Task::perform(
                load_in_background(
                    Arc::clone(&self.repo),
                    Arc::clone(&self.config),
                    month,
                    self.state.today,
                ),
                Message::Loaded,
            ),
            // [OGREN] Widget İŞLEMLERİ (operations): odak ve kaydırma, widget'ın kendi iç
            // durumudur; `State`'te değil iced'in widget ağacında yaşar. Onlara bir kimlikle
            // (`Id`) ulaşılır ve istek bir `Task` olarak verilir. Böylece `update` saf kalır:
            // yalnızca "şuraya kaydır" der, kaydırmayı çerçeve yapar.
            Effect::Focus(target) => operation::focus(match target {
                FocusTarget::Search => view::SEARCH_ID,
                FocusTarget::NewCategory => view::NEW_CATEGORY_ID,
                FocusTarget::Pattern => view::PATTERN_ID,
                FocusTarget::Probe => view::PROBE_ID,
            }),
            Effect::ScrollTableTo(y) => operation::scroll_to(
                view::TABLE_ID,
                // `x: None`: yatay konuma dokunma.
                AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ),
            Effect::Classify(classification) => Task::perform(
                save_in_background(
                    Arc::clone(&self.repo),
                    self.config.rules_path.clone(),
                    classification,
                ),
                Message::Saved,
            ),
            Effect::Undo(step) => Task::perform(
                undo_in_background(Arc::clone(&self.repo), self.config.rules_path.clone(), step),
                Message::Undone,
            ),
        }
    }
}

/// Sınıflandırmayı arka planda yazar (`edit::apply`).
async fn save_in_background<R>(
    repo: Arc<Mutex<R>>,
    rules_path: PathBuf,
    classification: Classification,
) -> Result<Saved, String>
where
    R: TransactionRepository + Send + 'static,
{
    // [OGREN] Closure'un dönüş tipi AÇIKÇA yazıldı (`-> Result<Saved, EditError>`). Yazılmadığında
    // E0283 ("type annotations needed ... cannot infer type of the type parameter `E`") çıktı:
    // `?` hatayı `From::from` ile HERHANGİ bir tipe çevirebilir, `with_repo` da yalnızca
    // `E: Display` diyor; derleyicinin elinde `E`'yi tek bir tipe bağlayacak bilgi yok.
    // Bkz. docs/ogrenme/M16a, derleyici günlüğü.
    with_repo(repo, move |repo| -> Result<Saved, EditError> {
        let applied = edit::apply(repo, &rules_path, &classification)?;
        Ok(Saved {
            classification,
            step: applied.step,
            rules: applied.rules.map(Rules::new),
            by_rule: applied.by_rule,
        })
    })
    .await
}

/// Adımı arka planda geri alır (`edit::undo`).
async fn undo_in_background<R>(
    repo: Arc<Mutex<R>>,
    rules_path: PathBuf,
    step: Step,
) -> Result<Reverted, String>
where
    R: TransactionRepository + Send + 'static,
{
    with_repo(repo, move |repo| -> Result<Reverted, EditError> {
        let undone = edit::undo(repo, &rules_path, &step)?;
        Ok(Reverted {
            step,
            rules: undone.rules.map(Rules::new),
        })
    })
    .await
}

// [OGREN] GENERİK ARKA PLAN YARDIMCISI. `work: F` bir closure; `F: FnOnce(&mut R) -> Result<T, E>`
// "depoyu değiştirilebilir ödünç alıp bir kez çalışan iş" demek. `+ Send + 'static`: closure
// başka bir iş parçacığına gidiyor ve bu fonksiyon bittikten sonra da yaşayabilir; içine
// yakaladığı her şey (yol, istek) bu yüzden SAHİPLİ olmalı (`move`). `E: Display` hatayı
// arayüzün göstereceği metne çevirmek için yeterli; hangi hata tipi olduğu umurumuzda değil.
// [KIYAS] C#'ta `Task.Run(() => work(repo))`; fark yine `Send`/`'static` denetiminde.
/// Depoyu kilitleyip `work`'ü engelleyici iş parçacığında çalıştırır; hatayı metne çevirir.
async fn with_repo<R, T, E, F>(repo: Arc<Mutex<R>>, work: F) -> Result<T, String>
where
    R: TransactionRepository + Send + 'static,
    T: Send + 'static,
    E: std::fmt::Display,
    F: FnOnce(&mut R) -> Result<T, E> + Send + 'static,
{
    let joined = tokio::task::spawn_blocking(move || {
        // Kilit zehirlenmesi için bkz. `load_in_background`'daki [DIKKAT].
        let mut repo = repo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        work(&mut repo).map_err(|error| error.to_string())
    })
    .await;

    match joined {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            tracing::warn!(%error, "arka plan işi başarısız");
            Err(error)
        }
        Err(join_error) => {
            tracing::error!(%join_error, "arka plan görevi çöktü");
            Err(format!("görev çöktü: {join_error}"))
        }
    }
}

// [OGREN] `async fn` + `spawn_blocking`: SQLite sorgusu ENGELLEYİCİDİR (blocking), yani bitene kadar
// iş parçacığını meşgul eder. Async çalışma zamanının (tokio) iş parçacıkları buna ayrılmamalı;
// `spawn_blocking` işi engelleyici işler için ayrılmış ayrı bir iş parçacığı havuzuna verir.
// Arayüz iş parçacığı hiç beklemez: pencere çizilmeye ve tıklamalara cevap vermeye devam eder.
//
// Closure'a verilen her şey `'static` ve `Send` olmalı: başka bir iş parçacığında, bu fonksiyon
// bittikten SONRA da çalışabilir. Bu yüzden ödünç (`&R`) değil, `Arc` kopyası taşınır (`move`).
// [KIYAS] C#'taki `await Task.Run(() => repo.Load())` ile aynı fikir. Fark: C# derleyicisi
// `repo`'nun iş parçacıkları arasında güvenle paylaşılıp paylaşılamayacağını kontrol etmez;
// Rust `Send`/`Sync` trait'leriyle bunu derleme zamanında zorunlu kılar.
async fn load_in_background<R>(
    repo: Arc<Mutex<R>>,
    config: Arc<GuiConfig>,
    month: Option<YearMonth>,
    today: NaiveDate,
) -> Result<Loaded, String>
where
    R: TransactionRepository + Send + 'static,
{
    let joined = tokio::task::spawn_blocking(move || {
        // [DIKKAT] Kilit zehirlenmesi (poisoning): kilit tutulurken bir iş parçacığı panik
        // ederse `lock()` sonraki çağrılarda `Err` döner, çünkü korunan veri yarım kalmış
        // olabilir. Depomuz her sorguyu kendi içinde bitirdiği için (yarım yazma yok) veriyi
        // yine de kullanmak güvenli: `into_inner` zehri yok sayar. Paniği gizlemiyoruz; panik
        // zaten `spawn_blocking`'in `JoinError`'ı olarak aşağıda yakalanıp gösterilir.
        let repo = repo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        data::load(&*repo, &config.budget, month, today)
    })
    .await;

    match joined {
        Ok(Ok(loaded)) => Ok(loaded),
        Ok(Err(error)) => {
            tracing::warn!(%error, "veri yüklenemedi");
            Err(error.to_string())
        }
        Err(join_error) => {
            tracing::error!(%join_error, "yükleme görevi çöktü");
            Err(format!("yükleme görevi çöktü: {join_error}"))
        }
    }
}

/// Klavye kısayolları: `1`–`7` ekranlar, `←`/`→` ay.
fn subscription<R>(_app: &App<R>) -> Subscription<Message> {
    // [OGREN] `filter_map`'e verilen fonksiyon HİÇBİR ŞEY YAKALAMAMALI (non-capturing): iced
    // aboneliği fonksiyonun TİPİNE göre tanır ve her çizimde aynı aboneliği yeniden başlatmamak
    // için onu karşılaştırır. Yakalama yapan bir closure verince iced derleme zamanında
    // (`const` bloğundaki sıfır boyut denetimiyle) hata verir. Çözüm: düz bir fonksiyon
    // (`map_key`) vermek; fonksiyon öğeleri sıfır boyutludur (bkz. derleyici günlüğü, M13).
    keyboard::listen().filter_map(map_key)
}

/// iced'in tuş olayını bizim mesajımıza çevirir.
///
/// `Ctrl+Z` geri alır, `Ctrl+1`–`7` her ekranda ekran seçer. Değiştiricisiz rakamlar
/// `Message::Digit` olur: Kategorisiz ekranında kategori, başka ekranlarda ekran seçer.
fn map_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if modifiers.alt() || modifiers.logo() {
        return None;
    }
    if modifiers.control() {
        let Key::Character(character) = key else {
            return None;
        };
        return match character.as_str() {
            "z" | "Z" => Some(Message::Undo),
            other => other
                .parse::<usize>()
                .ok()
                .and_then(Screen::from_number)
                .map(Message::Navigate),
        };
    }
    // [DIKKAT] Buraya yalnızca hiçbir widget'ın YAKALAMADIĞI tuşlar gelir (`keyboard::listen`,
    // `Status::Ignored`). Arama kutusuna yazılan `j` ya da `1` kutuya gider, kısayol olmaz. `Esc`
    // de kutu odaktayken kutunun kendisi tarafından yakalanır (odaktan çıkar); aramayı temizlemek
    // için ikinci bir `Esc` gerekir.
    match key {
        Key::Named(Named::ArrowLeft) => Some(Message::PreviousMonth),
        Key::Named(Named::ArrowRight) => Some(Message::NextMonth),
        Key::Named(Named::Enter) => Some(Message::Enter),
        Key::Named(Named::Escape) => Some(Message::Escape),
        Key::Character(character) => match character.as_str() {
            "j" => Some(Message::SelectNext),
            "k" => Some(Message::SelectPrevious),
            "/" => Some(Message::FocusSearch),
            "s" | "S" => Some(Message::Inbox(InboxMessage::Skip)),
            other => other.parse::<usize>().ok().map(Message::Digit),
        },
        _ => None,
    }
}

/// Masaüstü uygulamasını açar ve pencere kapanana kadar bekler.
///
/// Depo generic'tir: `cuzdan-cli` SQLite deposunu, veritabanı dosyası yoksa boş bir bellek
/// deposunu verir (ilk açılış ekranı). Bu crate hangisi olduğunu bilmez.
pub fn run<R>(repo: R, config: GuiConfig) -> Result<(), GuiError>
where
    R: TransactionRepository + Send + 'static,
{
    let repo = Arc::new(Mutex::new(repo));
    let config = Arc::new(config);

    // [OGREN] iced'in `boot` parametresi `Fn() -> ...` ister: birden çok kez çağrılabilmeli
    // (`FnOnce` yetmez). Closure `repo` ve `config`'i `move` ile sahiplenir ama her çağrıda
    // onları VERMEZ, `Arc::clone` ile birer kopya verir; böylece closure tekrar çağrılabilir.
    let boot = move || App::boot(Arc::clone(&repo), Arc::clone(&config));

    // İkon süs: hazırlanamazsa (bozuk SVG) uygulama ikonsuz açılır, çalışmaya devam eder. Hata
    // günlüğe yazılır; testler (`icon::tests`) bunun gerçekte olmadığını zaten denetliyor.
    let window_icon = match icon::window_icon() {
        Ok(window_icon) => Some(window_icon),
        Err(error) => {
            tracing::warn!(%error, "pencere ikonu hazırlanamadı");
            None
        }
    };

    let mut application = iced::application(boot, App::update, App::view)
        .title(APP_NAME)
        .subscription(subscription)
        .theme(Theme::Light)
        .default_font(theme::SANS)
        .window(window::Settings {
            size: Size::new(1280.0, 800.0),
            min_size: Some(Size::new(1024.0, 700.0)),
            icon: window_icon,
            ..window::Settings::default()
        });
    for font in theme::FONT_FILES {
        application = application.font(font);
    }
    application.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cuzdan_core::repository::InMemoryRepository;
    use iced::keyboard::{Location, Modifiers, key::Physical};

    fn press(key: Key, modifiers: Modifiers) -> keyboard::Event {
        keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }
    }

    #[test]
    fn number_keys_and_arrows() {
        // Değiştiricisiz rakam ekrana göre yorumlanır (state); Ctrl+rakam her yerde ekran seçer.
        let three = press(Key::Character("3".into()), Modifiers::empty());
        assert!(matches!(map_key(three), Some(Message::Digit(3))));
        let ctrl_three = press(Key::Character("3".into()), Modifiers::CTRL);
        assert!(matches!(
            map_key(ctrl_three),
            Some(Message::Navigate(Screen::Uncategorized))
        ));
        let left = press(Key::Named(Named::ArrowLeft), Modifiers::empty());
        assert!(matches!(map_key(left), Some(Message::PreviousMonth)));
    }

    #[test]
    fn modified_and_unknown_keys_are_ignored() {
        let alt_one = press(Key::Character("1".into()), Modifiers::ALT);
        assert!(map_key(alt_one).is_none());
        let ctrl_nine = press(Key::Character("9".into()), Modifiers::CTRL);
        assert!(map_key(ctrl_nine).is_none());
        let letter = press(Key::Character("a".into()), Modifiers::empty());
        assert!(map_key(letter).is_none());
    }

    #[test]
    fn inbox_and_undo_keys() {
        let ctrl_z = press(Key::Character("z".into()), Modifiers::CTRL);
        assert!(matches!(map_key(ctrl_z), Some(Message::Undo)));
        let skip = press(Key::Character("s".into()), Modifiers::empty());
        assert!(matches!(
            map_key(skip),
            Some(Message::Inbox(InboxMessage::Skip))
        ));
    }

    #[test]
    fn table_keys() {
        let key = |text: &str| map_key(press(Key::Character(text.into()), Modifiers::empty()));
        assert!(matches!(key("j"), Some(Message::SelectNext)));
        assert!(matches!(key("k"), Some(Message::SelectPrevious)));
        assert!(matches!(key("/"), Some(Message::FocusSearch)));
        let enter = press(Key::Named(Named::Enter), Modifiers::empty());
        assert!(matches!(map_key(enter), Some(Message::Enter)));
        let escape = press(Key::Named(Named::Escape), Modifiers::empty());
        assert!(matches!(map_key(escape), Some(Message::Escape)));
    }

    #[tokio::test]
    async fn background_load_reads_through_the_port() {
        let repo = Arc::new(Mutex::new(InMemoryRepository::new()));
        let config = Arc::new(GuiConfig {
            budget: Budget::default(),
            database_label: "bellek".to_string(),
            rules: RuleSet::default(),
            rules_path: PathBuf::from("kurallar.toml"),
        });
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let loaded = load_in_background(repo, config, None, today).await;
        assert_eq!(loaded, Ok(Loaded::Empty));
    }
}
