//! Kabuk: iced uygulamasını kurar, `Effect`'leri arka plan görevlerine (`Task`) çevirir ve
//! klavyeyi dinler.
//!
//! Mantık `state` modülünde, çizim `view` modülünde. Bu modül ikisini iced'e ve depoya bağlayan
//! ince katmandır: TUI'deki `app::dispatch` ile aynı rolü oynar (ADR 0013, ADR 0019).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Local, NaiveDate};
use cuzdan_core::budget::Budget;
use cuzdan_core::budget_file::LimitChange;
use cuzdan_core::error::RepositoryError;
use cuzdan_core::month::YearMonth;
use cuzdan_core::repository::{RateStore, SaveSummary, TransactionRepository};
use cuzdan_core::rules::RuleSet;
use cuzdan_import::registry::FormatRegistry;
use cuzdan_worker::retry::RetryPolicy;
use cuzdan_worker::tcmb::{RateProvider, TcmbClient};
use iced::keyboard::{self, Key, key::Named};
use iced::task;
use iced::widget::Id;
use iced::widget::operation::{self, AbsoluteOffset};
use iced::{Size, Subscription, Task, Theme, window};
use thiserror::Error;
use tokio_util::sync::CancellationToken;

use crate::budget::{self, BudgetMessage};
use crate::commands::CommandMessage;
use crate::data::{self, Loaded};
use crate::edit::{self, Classification, EditError, Step};
use crate::import::{self, Failure, ImportMessage, ImportPreview, ImportRequest};
use crate::inbox::InboxMessage;
use crate::plot::Caches;
use crate::rates::{self, RatesUpdate};
use crate::settings::{self, ConfigFile, ThemeChoice, UiSettings};
use crate::state::{Effect, FocusTarget, Message, Reverted, Rules, Saved, Screen, State};
use crate::{files, icon, theme, view};

/// Uygulamanın kullanıcıya görünen adı (pencere başlığı, kenar çubuğu).
///
/// [TASARIM] Görünen ad ile kod adı ayrı: crate'ler, `cuzdan` komutu, ortam değişkenleri ve
/// veritabanı dosyası eski adıyla kalır, yalnızca kullanıcının gördüğü ad "Walleteria"dır.
/// Gerekçe: ADR 0021.
pub const APP_NAME: &str = "Walleteria";

// [OGREN] TRAIT TAKMA ADI YERİNE ÜST TRAIT + KAPSAYICI İMPLEMENTASYON. Arayüz deposundan hem
// işlemleri hem kurları ister ve onu iş parçacıkları arasında taşır; aynı dört sınırı
// (`TransactionRepository + RateStore + Send + 'static`) her fonksiyona yazmak yerine onları tek
// bir adda topluyoruz. Kararlı Rust'ta `trait Store = A + B;` (trait alias) YOK. Onun yerine:
//  1. `Store` bu trait'leri ÜST TRAIT (supertrait) olarak isteyen boş bir trait;
//  2. `impl<T: ...> Store for T {}` sınırları sağlayan HER tipe `Store`'u kendiliğinden verir
//     (kapsayıcı implementasyon, blanket impl).
// Böylece `R: Store` yazmak dört sınırı yazmakla aynı anlama gelir; kimse `Store`'u elle uygulamaz.
// [KIYAS] C#'ta `interface IStore : ITransactionRepository, IRateStore {}` yazılır ama sınıfın
// onu AÇIKÇA uygulaması gerekir. Rust'ta kapsayıcı implementasyon bunu kendiliğinden yapar.
/// Masaüstü arayüzünün depodan beklediği her şey: işlemler, kurlar ve iş parçacığına taşınabilmek.
pub trait Store: TransactionRepository + RateStore + Send + 'static {}

impl<T: TransactionRepository + RateStore + Send + 'static> Store for T {}

/// Kur isteğinin zaman aşımı. Ağ yokken arayüz donmaz (iş arka planda) ama kullanıcı da sonsuza
/// kadar beklemez.
const RATES_TIMEOUT: Duration = Duration::from_secs(10);

/// Masaüstü uygulamasının yapılandırması (`cuzdan-cli` doldurur).
// [OGREN] `Clone` artık türetilmiyor: `FormatRegistry` parser'ları `Box<dyn ..>` olarak tutar ve
// kopyalanamaz. Yapılandırma zaten bir `Arc` içinde PAYLAŞILIYOR (`run`), kopyasına ihtiyaç yok.
#[derive(Debug)]
pub struct GuiConfig {
    /// Açılıştaki bütçe limitleri (boş olabilir). Sonrasında bütçe `State`'te yaşar: Bütçe
    /// ekranından düzenlendikçe değişir.
    pub budget: Budget,
    /// Bütçe dosyasının yolu: Bütçe ekranı limitleri buraya yazar (yoksa oluşturur).
    pub budget_path: PathBuf,
    /// Kenar çubuğunun altında gösterilen veritabanı adı (ör. `cuzdan.db`). Tam yol değil:
    /// dar sütuna sığmaz ve ekran görüntüsünde kullanıcı adını gösterir.
    pub database_label: String,
    /// Veritabanının tam yolu (Ayarlar ekranı gösterir, "Klasörü aç").
    pub database_path: PathBuf,
    /// Açılıştaki kategori kuralları (boş olabilir). Sonrasında kurallar `State`'te yaşar:
    /// kategorisiz kutusu kural ekleyip geri aldıkça değişirler.
    pub rules: RuleSet,
    /// Kural dosyasının yolu: kategorisiz kutusu yeni kuralları buraya ekler.
    pub rules_path: PathBuf,
    /// Tanımlı ekstre biçimleri (`bicimler.toml`; dosya yoksa boş).
    pub formats: FormatRegistry,
    /// Biçim dosyasının yolu (Ayarlar ekranı gösterir).
    pub formats_path: PathBuf,
    /// Açılıştaki arayüz ayarları (dosya yoksa varsayılanlar).
    pub settings: UiSettings,
    /// Arayüz ayarları dosyası (`arayuz.toml`): tema seçilince buraya yazılır.
    pub settings_path: PathBuf,
    /// Telegram bildirimlerinin ortam değişkenleri tanımlı mı? Değerleri arayüze hiç gelmez;
    /// Ayarlar ekranı yalnızca "ayarlı / değil" der.
    pub telegram_configured: bool,
    /// Kurların indirileceği adres (`cuzdan_worker::tcmb::TCMB_TODAY_URL`).
    pub rates_url: String,
}

impl GuiConfig {
    /// Ayarlar ekranındaki bir dosyanın yolu.
    pub fn path_of(&self, file: ConfigFile) -> &Path {
        match file {
            ConfigFile::Database => &self.database_path,
            ConfigFile::Rules => &self.rules_path,
            ConfigFile::Budget => &self.budget_path,
            ConfigFile::Formats => &self.formats_path,
            ConfigFile::Interface => &self.settings_path,
        }
    }
}

// [TASARIM] Konsolsuz açılan `walleteria` ikilisinde stderr YOK: açılışta bir hata (bozuk kural
// dosyası, açılamayan veritabanı) yazdırılsa kimse görmezdi, uygulama "hiç açılmadı" gibi
// görünürdü. Pencere açılamadan önceki hatalar bu yüzden işletim sisteminin kendi ileti kutusuyla
// gösterilir. `rfd` zaten dosya seçici için var (M17); aynı crate'in ileti kutusu.
/// Açılış hatasını işletim sisteminin ileti kutusunda gösterir ve kutu kapanana kadar bekler.
pub fn show_startup_error(text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(format!("{APP_NAME} açılamadı"))
        .set_description(text)
        .show();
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
    /// Süren kur güncellemesini durdurmak için tutamaç (çalışan iş yoksa `None`).
    // [TASARIM] Tutamaç `State`'te değil burada: bir çalışma zamanı nesnesidir, karşılaştırılamaz
    // ve test edilecek bir mantık taşımaz. `State` yalnızca "sürüyor mu?" bilgisini tutar.
    rates_task: Option<task::Handle>,
}

impl<R: Store> App<R> {
    fn boot(repo: Arc<Mutex<R>>, config: Arc<GuiConfig>) -> (App<R>, Task<Message>) {
        // [OGREN] `config.rules.clone()`: `boot` birden çok kez çağrılabilen bir `Fn` (aşağıda
        // `run`) ve `config` paylaşılan bir `Arc`; kuralları oradan TAŞIYAMAYIZ (move), çünkü
        // başkası da sahip. Durum kendi kopyasına sahip olmalı; kopya, kural sayısı kadar ve
        // açılışta bir kez (derlenmiş `Regex`'ler `Arc` içinde paylaşılır, yeniden derlenmez).
        let rules = Rules::new(config.rules.clone());
        let (mut state, effect) =
            State::new(Local::now().date_naive(), rules, config.budget.clone());
        state.theme = config.settings.theme;
        let mut app = App {
            state,
            repo,
            config,
            caches: Caches::default(),
            rates_task: None,
        };
        let task = app.perform(effect);
        // İşletim sisteminin teması bir kez sorulur; sonraki değişiklikler `subscription`'dan gelir.
        let system_theme = iced::system::theme().map(system_theme_changed);
        (app, Task::batch([task, system_theme]))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        // Yeni veri geldi: grafiklerin eski çizimi artık yanlış. Önbellek veriyi tanımadığı için
        // (yalnızca boyuta bakar) onu boşaltmak kabuğun işi.
        if matches!(message, Message::Loaded(_)) {
            self.caches.clear();
        }
        let was_dark = self.state.is_dark();
        let effect = self.state.update(message);
        // Grafikler eski renklerle çizildi: tema değişince onlar da yeniden çizilmeli.
        if self.state.is_dark() != was_dark {
            self.caches.clear();
        }
        self.perform(effect)
    }

    // [OGREN] `LazyLock<Theme>`'dan `clone`: `Theme::Custom` içi `Arc` olan bir değer, kopyalamak
    // bir sayaç artırmaktır. Temayı her çizimde baştan kurmak (`Theme::custom`) ise renk
    // tablosunun genişletilmiş hâlini (hover, seçili tonlar) her seferinde yeniden hesaplardı.
    /// iced'in kendi widget'larının (kaydırma çubuğu, seçim rengi, varsayılan yazı rengi) teması.
    fn theme(&self) -> Theme {
        if self.state.is_dark() {
            theme::DARK_THEME.clone()
        } else {
            theme::LIGHT_THEME.clone()
        }
    }

    fn view(&self) -> iced::Element<'_, Message> {
        view::view(&self.state, &self.config, &self.caches)
    }

    // [OGREN] `Effect` → `Task`: `update` yalnızca NE yapılacağını söyler (`Effect::Load(ay)`),
    // NASIL yapılacağı burada. `Task::perform(future, f)` gelecekteki (future) bir değeri bekler,
    // bitince `f` ile bir mesaja çevirip `update`'e geri verir: tek yönlü veri akışı.
    fn perform(&mut self, effect: Effect) -> Task<Message> {
        match effect {
            Effect::None => Task::none(),
            // [OGREN] `self.state.budget.clone()`: bütçe birkaç limitten (kategori adı + tutar) ibaret,
            // kopyası ucuz. Arka plan görevi `'static` olmalı; durumdan ödünç (`&Budget`) alamaz,
            // çünkü görev sürerken durum değişebilir (ör. limitler kaydedilir). Kopya, yüklemenin
            // TEK bir bütçeyle tutarlı hesaplanmasını da garanti eder.
            Effect::Load(month) => Task::perform(
                load_in_background(
                    Arc::clone(&self.repo),
                    self.state.budget.clone(),
                    month,
                    self.state.today,
                ),
                Message::Loaded,
            ),
            // [OGREN] Widget İŞLEMLERİ (operations): odak ve kaydırma, widget'ın kendi iç
            // durumudur; `State`'te değil iced'in widget ağacında yaşar. Onlara bir kimlikle
            // (`Id`) ulaşılır ve istek bir `Task` olarak verilir. Böylece `update` saf kalır:
            // yalnızca "şuraya kaydır" der, kaydırmayı çerçeve yapar.
            // [OGREN] `widget::Id`: sabit kutular `&'static str` ile (`Id::new`), tablo satırları gibi
            // SAYISI çalışma zamanında belli olanlar `String`'den (`Id::from(format!(..))`) kurulur.
            // `Cow<'static, str>` sayesinde ikisi aynı tipte: ödünç ya da sahipli metin.
            Effect::Focus(target) => operation::focus(match target {
                FocusTarget::Search => Id::new(view::SEARCH_ID),
                FocusTarget::NewCategory => Id::new(view::NEW_CATEGORY_ID),
                FocusTarget::Pattern => Id::new(view::PATTERN_ID),
                FocusTarget::Probe => Id::new(view::PROBE_ID),
                FocusTarget::BudgetLimit(index) => view::budget_limit_id(index),
                FocusTarget::CommandPalette => Id::new(view::COMMAND_PALETTE_ID),
            }),
            Effect::FocusNext => operation::focus_next(),
            Effect::FocusPrevious => operation::focus_previous(),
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
            Effect::PickFile => Task::perform(pick_file(), |path| {
                Message::Import(ImportMessage::Picked(path))
            }),
            Effect::PrepareImport { request, rules } => Task::perform(
                prepare_in_background(
                    Arc::clone(&self.repo),
                    Arc::clone(&self.config),
                    request,
                    rules,
                ),
                |(request, result)| Message::Import(ImportMessage::Prepared(request, result)),
            ),
            Effect::SaveImport(preview) => Task::perform(
                save_import_in_background(Arc::clone(&self.repo), preview),
                |result| Message::Import(ImportMessage::Saved(result)),
            ),
            Effect::UpdateRates => {
                let policy = RetryPolicy {
                    max_attempts: 3,
                    ..RetryPolicy::default()
                };
                // [OGREN] İPTAL EDİLEBİLİR GÖREV. `abortable` görevi sarar ve bir tutamaç
                // (`Handle`) verir; `handle.abort()` görevin future'ını BIRAKIR (drop). Rust'ta
                // future'lar tembeldir ve yalnızca yoklandıkça (poll) ilerler: bırakılan future bir
                // daha yoklanmaz, içindeki HTTP isteği de kendi `Drop`'uyla bağlantıyı kapatır.
                // İptal için ayrı bir bayrağı kontrol etmeye gerek yoktur.
                // [TASARIM] Worker'daki `CancellationToken` (M10) da bir seçenekti, ama o yalnızca
                // denemeler ARASINDA bakılıyor: süren bir isteği 10 sn'lik zaman aşımına kadar
                // bekletirdi. Bırakmak hemen keser. Bedeli: iptal, kayıt adımının ortasına denk
                // gelirse kayıt yine de biter (`spawn_blocking` işi bırakılamaz); bu zararsız,
                // kurlar depoda kalır. ADR 0025.
                // [KIYAS] C#'ta `CancellationTokenSource.Cancel()` iş birliği ister: kod tokeni
                // kontrol etmezse iptal olmaz. Rust'ta her `.await` noktası kendiliğinden bir iptal
                // noktasıdır.
                let (task, handle) = Task::perform(
                    update_rates_in_background(
                        Arc::clone(&self.repo),
                        self.config.rates_url.clone(),
                        policy,
                    ),
                    Message::RatesUpdated,
                )
                .abortable();
                self.rates_task = Some(handle);
                task
            }
            Effect::CancelRates => {
                if let Some(handle) = self.rates_task.take() {
                    handle.abort();
                }
                Task::none()
            }
            Effect::SaveBudget(changes) => Task::perform(
                save_budget_in_background(self.config.budget_path.clone(), changes),
                |result| Message::Budget(BudgetMessage::Saved(result)),
            ),
            Effect::SaveTheme(choice) => Task::perform(
                save_theme_in_background(self.config.settings_path.clone(), choice),
                Message::ThemeSaved,
            ),
            // Dosya yöneticisini başlatmak anlık (beklenmez); arka plan görevine gerek yok.
            Effect::OpenFolder(file) => match files::open_folder(self.config.path_of(file)) {
                Ok(()) => Task::none(),
                Err(error) => Task::done(Message::FolderFailed(error.to_string())),
            },
        }
    }
}

/// İşletim sisteminin "Aç" penceresi. Vazgeçilirse `None`.
async fn pick_file() -> Option<PathBuf> {
    // [OGREN] `rfd::AsyncFileDialog`: pencere bitene kadar arayüz iş parçacığını BEKLETMEZ; seçim
    // bir future olarak gelir ve `Task::perform` onu mesaja çevirir. Engelleyen `FileDialog`
    // (rfd'nin eşzamanlı sürümü) `update` içinde çağrılsaydı pencere seçici açıkken donardı.
    rfd::AsyncFileDialog::new()
        .set_title("Ekstre seç")
        .add_filter("Ekstre (CSV, Excel)", &["csv", "txt", "xlsx", "xls"])
        .add_filter("Bütün dosyalar", &["*"])
        .pick_file()
        .await
        .map(|handle| handle.path().to_path_buf())
}

/// Dosyayı arka planda okuyup önizler (`import::prepare`). İsteği sonuçla birlikte geri verir ki
/// durum, sonucun HANGİ okumaya ait olduğunu bilsin.
async fn prepare_in_background<R: Store>(
    repo: Arc<Mutex<R>>,
    config: Arc<GuiConfig>,
    request: ImportRequest,
    rules: Rules,
) -> (ImportRequest, Result<Arc<ImportPreview>, Failure>) {
    let job = request.clone();
    let joined = tokio::task::spawn_blocking(move || {
        // Dosya kilit ALINMADAN okunur: diskten okumak depoyu ilgilendirmez, kilidi gereksiz yere
        // uzun tutmak başka işleri (kayıt, yükleme) bekletirdi.
        let bytes = import::read_statement(&job.path)?;
        let repo = repo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        import::prepare(&*repo, &config.formats, &rules, &job, &bytes).map(Arc::new)
    })
    .await;

    let result = joined.unwrap_or_else(|join_error| {
        tracing::error!(%join_error, "okuma görevi çöktü");
        Err(Failure {
            message: format!("Okuma görevi çöktü: {join_error}"),
            remedy: import::Remedy::None,
        })
    });
    (request, result)
}

/// Bütçe dosyasını arka planda yazar (`budget::save`). Depoya dokunmaz, kilit gerekmez.
async fn save_budget_in_background(
    path: PathBuf,
    changes: Vec<LimitChange>,
) -> Result<Budget, String> {
    let joined = tokio::task::spawn_blocking(move || budget::save(&path, &changes)).await;
    match joined {
        Ok(Ok(budget)) => Ok(budget),
        Ok(Err(error)) => {
            tracing::warn!(%error, "bütçe dosyası yazılamadı");
            Err(error.to_string())
        }
        Err(join_error) => {
            tracing::error!(%join_error, "bütçe görevi çöktü");
            Err(format!("görev çöktü: {join_error}"))
        }
    }
}

/// Temayı arka planda `arayuz.toml`'a yazar.
async fn save_theme_in_background(path: PathBuf, choice: ThemeChoice) -> Result<(), String> {
    let joined = tokio::task::spawn_blocking(move || settings::save_theme(&path, choice)).await;
    match joined {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => {
            tracing::warn!(%error, "tema kaydedilemedi");
            Err(error.to_string())
        }
        Err(join_error) => Err(format!("görev çöktü: {join_error}")),
    }
}

/// Önizlenen ekstreyi arka planda kaydeder (`import::commit`).
async fn save_import_in_background<R: Store>(
    repo: Arc<Mutex<R>>,
    preview: Arc<ImportPreview>,
) -> Result<SaveSummary, String> {
    with_repo(repo, move |repo| import::commit(repo, &preview)).await
}

/// Kurları TCMB'den indirip depoya yazar. Ağ beklemesi async (iş parçacığı tutmaz), yazma
/// `spawn_blocking`'de.
async fn update_rates_in_background<R: Store>(
    repo: Arc<Mutex<R>>,
    url: String,
    policy: RetryPolicy,
) -> Result<RatesUpdate, String> {
    let describe = |error: cuzdan_worker::tcmb::RateError| {
        tracing::warn!(%error, "kurlar alınamadı");
        rates::describe_error(&error)
    };
    let client = TcmbClient::with_url(url, policy, RATES_TIMEOUT).map_err(describe)?;
    // İptal `abortable` ile yapılır (bkz. `Effect::UpdateRates`); belirteç yalnızca imza gereği.
    let fetched = client
        .fetch(&CancellationToken::new())
        .await
        .map_err(describe)?;
    let Some(update) = RatesUpdate::new(fetched) else {
        return Err("Kurlar alınamadı: TCMB boş bir liste döndü.".to_string());
    };
    with_repo(repo, move |repo| -> Result<RatesUpdate, RepositoryError> {
        repo.save_rates(&update.rates)?;
        Ok(update)
    })
    .await
}

/// Sınıflandırmayı arka planda yazar (`edit::apply`).
async fn save_in_background<R: Store>(
    repo: Arc<Mutex<R>>,
    rules_path: PathBuf,
    classification: Classification,
) -> Result<Saved, String> {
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
async fn undo_in_background<R: Store>(
    repo: Arc<Mutex<R>>,
    rules_path: PathBuf,
    step: Step,
) -> Result<Reverted, String> {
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
    R: Send + 'static,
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
async fn load_in_background<R: Store>(
    repo: Arc<Mutex<R>>,
    budget: Budget,
    month: Option<YearMonth>,
    today: NaiveDate,
) -> Result<Loaded, String> {
    let joined = tokio::task::spawn_blocking(move || {
        // [DIKKAT] Kilit zehirlenmesi (poisoning): kilit tutulurken bir iş parçacığı panik
        // ederse `lock()` sonraki çağrılarda `Err` döner, çünkü korunan veri yarım kalmış
        // olabilir. Depomuz her sorguyu kendi içinde bitirdiği için (yarım yazma yok) veriyi
        // yine de kullanmak güvenli: `into_inner` zehri yok sayar. Paniği gizlemiyoruz; panik
        // zaten `spawn_blocking`'in `JoinError`'ı olarak aşağıda yakalanıp gösterilir.
        let repo = repo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        data::load(&*repo, &budget, month, today)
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

/// Abonelikler: klavye, pencereye bırakılan dosyalar ve (gerektiğinde) saniyelik saat.
fn subscription<R>(app: &App<R>) -> Subscription<Message> {
    // [OGREN] `filter_map`'e verilen fonksiyon HİÇBİR ŞEY YAKALAMAMALI (non-capturing): iced
    // aboneliği fonksiyonun TİPİNE göre tanır ve her çizimde aynı aboneliği yeniden başlatmamak
    // için onu karşılaştırır. Yakalama yapan bir closure verince iced derleme zamanında
    // (`const` bloğundaki sıfır boyut denetimiyle) hata verir. Çözüm: düz bir fonksiyon
    // (`map_key`) vermek; fonksiyon öğeleri sıfır boyutludur (bkz. derleyici günlüğü, M13).
    let mut subscriptions = vec![
        keyboard::listen().filter_map(map_key),
        window::events().filter_map(map_window),
        iced::system::theme_changes().map(system_theme_changed),
        iced::event::listen_with(captured_escape),
    ];
    // Saat yalnızca durum isterse var (bkz. `State::needs_clock`): liste değişince iced eski
    // aboneliği durdurur, yenisini başlatır.
    if app.state.needs_clock() {
        subscriptions.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick));
    }
    // [OGREN] `Subscription::batch` birden çok aboneliği tek bir değerde birleştirir; her biri
    // kendi kimliğiyle ayrı ayrı izlenir.
    Subscription::batch(subscriptions)
}

// [DIKKAT] `Esc` bir giriş kutusundayken kutunun kendisi tarafından YAKALANIR (odaktan çıkar) ve
// `keyboard::listen`'e hiç gelmez. Komut paletinin kutusu hep odakta olduğu için palet `Esc` ile
// kapanmazdı. `event::listen_with` yakalanan olayları da görür (`Status::Captured`); yalnızca
// yakalanmış `Esc`'i paleti kapatma isteğine çeviriyoruz. Palet kapalıysa durum bunu yok sayar;
// öteki kutulardaki davranış (ilk `Esc` odaktan çıkar) değişmez.
fn captured_escape(
    event: iced::Event,
    status: iced::event::Status,
    _window: window::Id,
) -> Option<Message> {
    match (event, status) {
        (
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }),
            iced::event::Status::Captured,
        ) => Some(Message::Commands(CommandMessage::Close)),
        _ => None,
    }
}

/// İşletim sisteminin teması. `Mode::None` (sistem söylemiyor) açık sayılır.
fn system_theme_changed(mode: iced::theme::Mode) -> Message {
    Message::SystemThemeChanged(mode == iced::theme::Mode::Dark)
}

/// Pencere olayları: sürüklenen ve bırakılan dosyalar. Gerisi yok sayılır.
fn map_window((_id, event): (window::Id, window::Event)) -> Option<Message> {
    let message = match event {
        window::Event::FileHovered(_) => ImportMessage::Hovered,
        window::Event::FilesHoveredLeft => ImportMessage::HoverLeft,
        window::Event::FileDropped(path) => ImportMessage::Dropped(path),
        _ => return None,
    };
    Some(Message::Import(message))
}

/// iced'in tuş olayını bizim mesajımıza çevirir.
///
/// `Ctrl+Z` geri alır, `Ctrl+1`–`7` her ekranda ekran seçer. Değiştiricisiz rakamlar
/// `Message::Digit` olur: Kategorisiz ekranında kategori, başka ekranlarda ekran seçer.
/// `Tab` / `Shift+Tab` giriş kutuları arasında gezer.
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
            "k" | "K" => Some(Message::Commands(CommandMessage::Toggle)),
            "o" | "O" => Some(Message::Import(ImportMessage::PickFile)),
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
        // `Tab` kutuların içinde de buraya gelir: `text_input` onu yakalamaz.
        Key::Named(Named::Tab) if modifiers.shift() => Some(Message::FocusPrevious),
        Key::Named(Named::Tab) => Some(Message::FocusNext),
        Key::Named(Named::ArrowLeft) => Some(Message::PreviousMonth),
        Key::Named(Named::ArrowRight) => Some(Message::NextMonth),
        Key::Named(Named::ArrowDown) => Some(Message::SelectNext),
        Key::Named(Named::ArrowUp) => Some(Message::SelectPrevious),
        Key::Named(Named::Enter) => Some(Message::Enter),
        Key::Named(Named::Escape) => Some(Message::Escape),
        Key::Character(character) => match character.as_str() {
            "j" => Some(Message::SelectNext),
            "k" => Some(Message::SelectPrevious),
            "/" => Some(Message::FocusSearch),
            "s" | "S" => Some(Message::Inbox(InboxMessage::Skip)),
            "e" | "E" => Some(Message::StartEditing),
            "?" => Some(Message::Navigate(Screen::Settings)),
            other => other.parse::<usize>().ok().map(Message::Digit),
        },
        _ => None,
    }
}

/// Masaüstü uygulamasını açar ve pencere kapanana kadar bekler.
///
/// Depo generic'tir: `cuzdan-cli` SQLite deposunu, veritabanı dosyası yoksa boş bir bellek
/// deposunu verir (ilk açılış ekranı). Bu crate hangisi olduğunu bilmez.
pub fn run<R: Store>(repo: R, config: GuiConfig) -> Result<(), GuiError> {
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
        .theme(App::theme)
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
    fn palette_help_and_arrow_keys_are_mapped() {
        let ctrl_k = press(Key::Character("k".into()), Modifiers::CTRL);
        assert!(matches!(
            map_key(ctrl_k),
            Some(Message::Commands(CommandMessage::Toggle))
        ));
        let help = press(Key::Character("?".into()), Modifiers::SHIFT);
        assert!(matches!(
            map_key(help),
            Some(Message::Navigate(Screen::Settings))
        ));
        let down = press(Key::Named(Named::ArrowDown), Modifiers::empty());
        assert!(matches!(map_key(down), Some(Message::SelectNext)));
    }

    #[test]
    fn every_listed_shortcut_is_mapped() {
        // Kısayol listesindeki (Ayarlar ekranı) tek karakterli ve Ctrl'li tuşların her biri
        // `map_key`'de bir mesaja çıkmalı: liste elle yazıldığı için eşlemeden kopabilir.
        for group in crate::commands::SHORTCUTS {
            for (keys, _) in group.entries {
                let event = if let Some(letter) = keys.strip_prefix("Ctrl+") {
                    if letter.contains(' ') {
                        continue; // "Ctrl+1 – 7" gibi aralıklar
                    }
                    press(
                        Key::Character(letter.to_lowercase().into()),
                        Modifiers::CTRL,
                    )
                } else if keys.chars().count() == 1 {
                    press(
                        Key::Character(keys.to_lowercase().into()),
                        Modifiers::empty(),
                    )
                } else {
                    continue; // "← →", "Tab  Shift+Tab", "Enter": adlı tuşlar ayrı testlerde
                };
                assert!(map_key(event).is_some(), "{keys} eşlenmemiş");
            }
        }
    }

    #[test]
    fn only_a_captured_escape_closes_the_palette() {
        let id = window::Id::unique();
        let escape = iced::Event::Keyboard(press(Key::Named(Named::Escape), Modifiers::empty()));
        assert!(matches!(
            captured_escape(escape.clone(), iced::event::Status::Captured, id),
            Some(Message::Commands(CommandMessage::Close))
        ));
        assert!(captured_escape(escape, iced::event::Status::Ignored, id).is_none());
    }

    #[test]
    fn tab_moves_the_focus_both_ways() {
        let tab = press(Key::Named(Named::Tab), Modifiers::empty());
        assert!(matches!(map_key(tab), Some(Message::FocusNext)));
        let shift_tab = press(Key::Named(Named::Tab), Modifiers::SHIFT);
        assert!(matches!(map_key(shift_tab), Some(Message::FocusPrevious)));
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

    #[test]
    fn ctrl_o_opens_the_file_picker() {
        let ctrl_o = press(Key::Character("o".into()), Modifiers::CTRL);
        assert!(matches!(
            map_key(ctrl_o),
            Some(Message::Import(ImportMessage::PickFile))
        ));
    }

    #[test]
    fn dropped_and_hovered_files_become_import_messages() {
        let id = window::Id::unique();
        let dropped = map_window((id, window::Event::FileDropped(PathBuf::from("e.csv"))));
        assert!(matches!(
            dropped,
            Some(Message::Import(ImportMessage::Dropped(path))) if path.as_path() == std::path::Path::new("e.csv")
        ));
        assert!(map_window((id, window::Event::FilesHoveredLeft)).is_some());
        assert!(map_window((id, window::Event::Focused)).is_none());
    }

    fn config() -> Arc<GuiConfig> {
        let formats = cuzdan_import::format::FormatFile::from_toml_str(include_str!(
            "../../../config/bicimler.toml"
        ))
        .unwrap();
        Arc::new(GuiConfig {
            budget: Budget::default(),
            budget_path: PathBuf::from("butce.toml"),
            database_label: "bellek".to_string(),
            database_path: PathBuf::from("bellek"),
            rules: RuleSet::default(),
            rules_path: PathBuf::from("kurallar.toml"),
            formats: FormatRegistry::from_format_file(formats).unwrap(),
            formats_path: PathBuf::from("bicimler.toml"),
            settings: UiSettings::default(),
            settings_path: PathBuf::from("arayuz.toml"),
            telegram_configured: false,
            rates_url: "http://127.0.0.1:9/today.xml".to_string(),
        })
    }

    #[tokio::test]
    async fn background_load_reads_through_the_port() {
        let repo = Arc::new(Mutex::new(InMemoryRepository::new()));
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let loaded = load_in_background(repo, Budget::default(), None, today).await;
        assert_eq!(loaded, Ok(Loaded::Empty));
    }

    #[tokio::test]
    async fn background_import_writes_only_after_the_preview_is_saved() {
        let repo = Arc::new(Mutex::new(InMemoryRepository::new()));
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/ornek_borc_alacak.csv");
        let request = ImportRequest::detect(path);

        let (returned, result) = prepare_in_background(
            Arc::clone(&repo),
            config(),
            request.clone(),
            Rules::default(),
        )
        .await;
        assert_eq!(returned, request);
        let preview = result.unwrap();
        assert!(repo.lock().unwrap().find_all().unwrap().is_empty());

        let saved = save_import_in_background(Arc::clone(&repo), Arc::clone(&preview))
            .await
            .unwrap();
        assert_eq!(saved.inserted, preview.counts().new);
        assert_eq!(
            repo.lock().unwrap().find_all().unwrap().len(),
            saved.inserted
        );
    }

    #[tokio::test]
    async fn rate_update_without_network_fails_quickly_with_a_clear_message() {
        // Kabul kriteri: ağ yokken anlaşılır hata. Bağlanılamayan bir adres "ağ yok"u taklit
        // eder: önce boş bir kapı (port) alıp hemen bırakıyoruz, o kapıyı dinleyen kimse kalmıyor.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);

        let repo = Arc::new(Mutex::new(InMemoryRepository::new()));
        let policy = RetryPolicy {
            max_attempts: 1,
            ..RetryPolicy::default()
        };
        let result = tokio::time::timeout(
            Duration::from_secs(20),
            update_rates_in_background(
                Arc::clone(&repo),
                format!("http://{address}/today.xml"),
                policy,
            ),
        )
        .await
        .expect("ağ hatası zaman aşımından önce dönmeli");

        let message = result.unwrap_err();
        assert!(message.contains("TCMB'ye ulaşılamadı"), "{message}");
        assert!(repo.lock().unwrap().load_rates().unwrap().is_empty());
    }
}
