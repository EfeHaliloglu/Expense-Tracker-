//! Kabuk: iced uygulamasını kurar, `Effect`'leri arka plan görevlerine (`Task`) çevirir ve
//! klavyeyi dinler.
//!
//! Mantık `state` modülünde, çizim `view` modülünde. Bu modül ikisini iced'e ve depoya bağlayan
//! ince katmandır: TUI'deki `app::dispatch` ile aynı rolü oynar (ADR 0013, ADR 0019).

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
use crate::plot::Caches;
use crate::state::{Effect, Message, Screen, State};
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
    /// Kategori kuralları: İşlemler ekranındaki "kategorinin nedeni" için (boş olabilir).
    pub rules: RuleSet,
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
        let (state, effect) = State::new(Local::now().date_naive());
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
            Effect::FocusSearch => operation::focus(view::SEARCH_ID),
            Effect::ScrollTableTo(y) => operation::scroll_to(
                view::TABLE_ID,
                // `x: None`: yatay konuma dokunma.
                AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ),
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

/// iced'in tuş olayını bizim mesajımıza çevirir. Değiştirici tuşlu (Ctrl/Alt) basışlar yok sayılır:
/// `Ctrl+1` gibi kombinasyonlar ileride başka işler için ayrılabilir.
fn map_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    // [DIKKAT] Buraya yalnızca hiçbir widget'ın YAKALAMADIĞI tuşlar gelir (`keyboard::listen`,
    // `Status::Ignored`). Arama kutusuna yazılan `j` ya da `1` kutuya gider, kısayol olmaz. `Esc`
    // de kutu odaktayken kutunun kendisi tarafından yakalanır (odaktan çıkar); aramayı temizlemek
    // için ikinci bir `Esc` gerekir.
    match key {
        Key::Named(Named::ArrowLeft) => Some(Message::PreviousMonth),
        Key::Named(Named::ArrowRight) => Some(Message::NextMonth),
        Key::Named(Named::Enter) => Some(Message::ToggleDetail),
        Key::Named(Named::Escape) => Some(Message::Escape),
        Key::Character(character) => match character.as_str() {
            "j" => Some(Message::SelectNext),
            "k" => Some(Message::SelectPrevious),
            "/" => Some(Message::FocusSearch),
            other => other
                .parse::<usize>()
                .ok()
                .and_then(Screen::from_number)
                .map(Message::Navigate),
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
    fn number_keys_navigate_and_arrows_change_month() {
        let three = press(Key::Character("3".into()), Modifiers::empty());
        assert!(matches!(
            map_key(three),
            Some(Message::Navigate(Screen::Uncategorized))
        ));
        let left = press(Key::Named(Named::ArrowLeft), Modifiers::empty());
        assert!(matches!(map_key(left), Some(Message::PreviousMonth)));
    }

    #[test]
    fn modified_and_unknown_keys_are_ignored() {
        let ctrl_one = press(Key::Character("1".into()), Modifiers::CTRL);
        assert!(map_key(ctrl_one).is_none());
        let nine = press(Key::Character("9".into()), Modifiers::empty());
        assert!(map_key(nine).is_none());
        let letter = press(Key::Character("a".into()), Modifiers::empty());
        assert!(map_key(letter).is_none());
    }

    #[test]
    fn table_keys() {
        let key = |text: &str| map_key(press(Key::Character(text.into()), Modifiers::empty()));
        assert!(matches!(key("j"), Some(Message::SelectNext)));
        assert!(matches!(key("k"), Some(Message::SelectPrevious)));
        assert!(matches!(key("/"), Some(Message::FocusSearch)));
        let enter = press(Key::Named(Named::Enter), Modifiers::empty());
        assert!(matches!(map_key(enter), Some(Message::ToggleDetail)));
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
        });
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let loaded = load_in_background(repo, config, None, today).await;
        assert_eq!(loaded, Ok(Loaded::Empty));
    }
}
