//! TUI'nin durumu ve güncelleme mantığı: Elm mimarisinin "Model" ve "Update" yarıları.
//!
//! Bu dosya terminali, ekranı, diski ve veritabanını BİLMEZ. `update(state, olay) -> state`
//! saf bir fonksiyondur; yan etkiler (kategoriyi kaydet, kural dosyasına yaz) yapılmaz, yalnızca
//! `Effect` olarak not edilir ve dışarıdaki kabuk (`app`) onları yürütür. Bu sayede bütün
//! etkileşim, terminal açmadan testle sınanabilir.

use std::mem;

use cuzdan_core::budget::Budget;
use cuzdan_core::category::Category;
use cuzdan_core::month::YearMonth;
use cuzdan_core::normalize::normalize;
use cuzdan_core::rules::{new_rule_toml, suggest_pattern};
use cuzdan_core::transaction::Transaction;

/// PageUp/PageDown'ın atladığı satır sayısı.
const PAGE_JUMP: usize = 10;

/// Liste dışında kalan sabit satırlar: sekmeler (3) + durum satırı (1) + alt bilgi (1) +
/// gövde çerçevesi (2) + tablo başlığı (1). Görünüm bu sayıyı düzen için, `update` kaydırma
/// penceresini hesaplamak için kullanır; ikisi aynı sabiti paylaşır ki ayrışmasınlar.
pub const CHROME_ROWS: u16 = 8;

/// Hangi ekranın gösterildiği.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    /// Aylık özet: toplamlar, kategori tablosu, bütçe durumu.
    #[default]
    Summary,
    /// Seçili aydaki tüm işlemler.
    Transactions,
    /// Kategorisi olmayan işlemler (tüm aylar).
    Uncategorized,
}

impl Screen {
    const ALL: [Screen; 3] = [Screen::Summary, Screen::Transactions, Screen::Uncategorized];

    /// Sekme sırası (0'dan başlar).
    pub fn index(self) -> usize {
        Screen::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    fn next(self) -> Screen {
        Screen::ALL[(self.index() + 1) % Screen::ALL.len()]
    }

    /// Bu ekranda satır seçilebiliyor mu?
    fn is_list(self) -> bool {
        self != Screen::Summary
    }
}

// [OGREN] ENUM İLE DURUM MAKİNESİ: Bir arayüz "şu an ne yapıyorum" sorusunu cevaplayan
// sonlu bir durum kümesidir. Her varyant yalnızca KENDİ verisini taşır: `Assign` düzenlenen
// metni ve hangi işlem olduğunu, `Search` hiçbir şey (metin `AppState::filter`'da). `bool`
// bayraklarla (`is_searching`, `is_assigning`) yazsaydık "aynı anda ikisi de true" gibi
// anlamsız kombinasyonlar mümkün olurdu; enum'da iki mod aynı anda var olamaz.
// [KIYAS] C#'ta bu genelde `enum Mode` + ayrı alanlar ya da State deseniyle (sınıf hiyerarşisi)
// yazılır; Rust'ta varyantların veri taşıması (cebirsel veri tipi) ikisini tek tipte birleştirir.
/// Giriş modu: tuşların ne anlama geldiğini belirler.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Mode {
    /// Gezinme: tuşlar komuttur.
    #[default]
    Normal,
    /// `/` ile açılan arama: yazılanlar `filter`'a gider.
    Search,
    /// Seçili işleme kategori yazılıyor.
    Assign { id: u32, input: String },
    /// "Bu işlem için kural oluşturayım mı?" sorusu; kalıp düzenlenebilir.
    ConfirmRule { category: Category, pattern: String },
}

/// Terminalden bağımsız tuş. Gerçek tuş olayları `app::map_key` ile bunlara çevrilir; böylece
/// `update` crossterm'u hiç tanımaz ve testte tuş basmak bir enum değeri yazmaktır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Esc,
    Backspace,
    Tab,
    /// Ctrl+C: her modda çıkış.
    Interrupt,
}

/// `update`'e giren her şey bir olaydır: tuşlar da, dış dünyadan dönen sonuçlar da.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Key(Key),
    /// Depodaki tüm işlemler yeniden yüklendi.
    Loaded(Vec<Transaction>),
    /// Terminal boyutu (yükseklik, satır) değişti ya da ilk kez öğrenildi.
    Resized {
        height: u16,
    },
    /// Kabuktan kullanıcıya bilgi.
    Notice(String),
    /// Kabukta bir iş başarısız oldu.
    Failed(String),
}

/// `update`'in kendisinin yapmadığı, yapılmasını İSTEDİĞİ işler. Kabuk bunları yürütür ve
/// sonucu yeni bir `Event` olarak geri verir (tek yönlü veri akışı).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    SetCategory { id: u32, category: Category },
    AppendRule { category: Category, pattern: String },
    Reload,
}

/// Durum satırında gösterilen kısa mesaj.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub is_error: bool,
}

impl Notice {
    fn info(text: impl Into<String>) -> Notice {
        Notice {
            text: text.into(),
            is_error: false,
        }
    }

    fn error(text: impl Into<String>) -> Notice {
        Notice {
            text: text.into(),
            is_error: true,
        }
    }
}

/// Uygulamanın tüm durumu (Elm: Model). Terminal tipi içermez.
#[derive(Debug, Clone)]
pub struct AppState {
    pub screen: Screen,
    pub mode: Mode,
    /// Özet ve işlem listesinin gösterdiği ay.
    pub month: YearMonth,
    pub transactions: Vec<Transaction>,
    pub budget: Budget,
    /// Görünür liste içindeki seçili satırın sırası.
    pub selected: usize,
    /// Görünür listenin ilk gösterilen satırı (kaydırma).
    pub scroll: usize,
    /// Aynı anda gösterilebilen liste satırı sayısı.
    pub viewport_rows: usize,
    pub filter: String,
    pub notice: Option<Notice>,
    /// Kabuğun yürütmesi gereken işler (kutu: "outbox").
    pub effects: Vec<Effect>,
    pub should_quit: bool,
}

impl AppState {
    pub fn new(transactions: Vec<Transaction>, budget: Budget, month: YearMonth) -> AppState {
        AppState {
            screen: Screen::default(),
            mode: Mode::default(),
            month,
            transactions,
            budget,
            selected: 0,
            scroll: 0,
            viewport_rows: 10,
            filter: String::new(),
            notice: None,
            effects: Vec::new(),
            should_quit: false,
        }
    }

    // [DIKKAT] Bu metot `&self` alır, yani durumun TAMAMINI ödünç tutar. Dönen liste yaşadığı
    // sürece `self.selected = ..` gibi tek bir alanı bile değiştiremezsin (derleyici E0506
    // verir, bkz. docs/ogrenme/M08). `update` içinde bu yüzden aşağıdaki serbest fonksiyonu
    // ALANLARLA çağırıyoruz.
    /// Şu ekranda, filtreye uyan satırlar.
    pub fn visible(&self) -> Vec<&Transaction> {
        visible_transactions(&self.transactions, self.screen, self.month, &self.filter)
    }

    /// Seçili satırdaki işlem (listede satır yoksa `None`).
    pub fn selected_transaction(&self) -> Option<&Transaction> {
        self.visible().get(self.selected).copied()
    }
}

// [OGREN] AYRIK ALAN ÖDÜNCÜ (split borrow): Bu fonksiyon `AppState`'i değil, yalnızca ihtiyacı
// olan ALANLARI ayrı ayrı ödünç alır. Dönen liste yalnızca `transactions`'a bağlıdır; çağıran
// `state.selected`'ı rahatça değiştirebilir, çünkü derleyici iki alanın farklı bellek
// bölgeleri olduğunu görür. Ömür etiketi `'a` yalnızca `transactions` ile dönüşü bağlar;
// `filter` ve `month` işlem bitince serbesttir (dönüş onlardan ödünç ALMIYOR).
// [KIYAS] C#'ta bu sorun yok: referanslar serbestçe paylaşılır ve değiştirilir (bedeli, "liste
// dolaşırken değişti" tipi çalışma zamanı hataları). Rust aynı güvenliği derleme zamanında sağlar.
// [TASARIM] `Rc<RefCell<AppState>>` ile her yerden değiştirilebilir paylaşımlı bir durum
// da yazılabilirdi, ama o zaman ödünç kuralları çalışma zamanına (panik) ertelenir ve "kim
// ne zaman değiştirdi" sorusu cevapsız kalır. Elm mimarisinde durumun TEK sahibi döngüdür:
// `update` onu alır (move), değiştirir, geri verir; görünüm yalnızca `&AppState` görür.
/// Verilen ekranda görünecek işlemler: ekranın kapsamı (ay / kategorisiz) ve arama süzgeci.
pub fn visible_transactions<'a>(
    transactions: &'a [Transaction],
    screen: Screen,
    month: YearMonth,
    filter: &str,
) -> Vec<&'a Transaction> {
    let needle = normalize(filter.trim());

    transactions
        .iter()
        .filter(|transaction| match screen {
            Screen::Summary => false,
            Screen::Transactions => month.contains(transaction.date),
            Screen::Uncategorized => transaction.category.is_none(),
        })
        .filter(|transaction| matches_filter(transaction, &needle))
        .collect()
}

/// Açıklama ya da kategori adı (normalize edilmiş) aranan metni içeriyor mu? Boş arama her şeyi eşler.
fn matches_filter(transaction: &Transaction, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let in_description = normalize(&transaction.description).contains(needle);
    let in_category = transaction
        .category
        .as_ref()
        .is_some_and(|category| normalize(category.name()).contains(needle));

    in_description || in_category
}

// [OGREN] `update` durumu DEĞER olarak alır (`state: AppState`, taşıma/move) ve değer olarak
// geri verir. Çağıran `state = update(state, event)` yazar. Eski `state` artık yok (taşındı),
// dolayısıyla "güncellenmemiş eski duruma yanlışlıkla bakmak" mümkün değil. Fonksiyon saf:
// aynı durum + aynı olay = aynı sonuç, ekrana/diske dokunmaz.
// [KIYAS] Redux'taki `reducer(state, action) => newState` ile aynı fikir; Rust'ta "yeni durum
// üret" yerine sahipliği alıp yerinde değiştirmek de güvenlidir, çünkü kimse eski kopyaya
// bakamaz.
/// Bir olayı duruma uygular.
pub fn update(mut state: AppState, event: Event) -> AppState {
    match event {
        Event::Key(key) => handle_key(&mut state, key),
        Event::Loaded(transactions) => {
            state.transactions = transactions;
            clamp_selection(&mut state);
        }
        Event::Resized { height } => {
            state.viewport_rows = usize::from(height.saturating_sub(CHROME_ROWS)).max(1);
            keep_selection_visible(&mut state);
        }
        Event::Notice(text) => state.notice = Some(Notice::info(text)),
        Event::Failed(text) => state.notice = Some(Notice::error(text)),
    }
    state
}

fn handle_key(state: &mut AppState, key: Key) {
    // Her tuş önceki mesajı siler; yeni mesaj gerekirse aşağıda yeniden konur.
    state.notice = None;

    if key == Key::Interrupt {
        state.should_quit = true;
        return;
    }

    match state.mode {
        Mode::Normal => handle_normal(state, key),
        Mode::Search => handle_search(state, key),
        Mode::Assign { .. } => handle_assign(state, key),
        Mode::ConfirmRule { .. } => handle_confirm_rule(state, key),
    }
}

fn handle_normal(state: &mut AppState, key: Key) {
    match key {
        Key::Char('q') => state.should_quit = true,
        Key::Tab => switch_screen(state, state.screen.next()),
        Key::Char('1') => switch_screen(state, Screen::Summary),
        Key::Char('2') => switch_screen(state, Screen::Transactions),
        Key::Char('3') => switch_screen(state, Screen::Uncategorized),
        Key::Left | Key::Char('h') => change_month(state, state.month.previous()),
        Key::Right | Key::Char('l') => change_month(state, state.month.next()),
        Key::Up | Key::Char('k') => select_relative(state, -1),
        Key::Down | Key::Char('j') => select_relative(state, 1),
        Key::PageUp => select_relative(state, -(PAGE_JUMP as isize)),
        Key::PageDown => select_relative(state, PAGE_JUMP as isize),
        Key::Home | Key::Char('g') => select(state, 0),
        Key::End | Key::Char('G') => select(state, usize::MAX),
        Key::Char('/') if state.screen.is_list() => state.mode = Mode::Search,
        Key::Enter | Key::Char('c') => begin_assign(state),
        Key::Esc if !state.filter.is_empty() => {
            state.filter.clear();
            reset_selection(state);
        }
        _ => {}
    }
}

fn handle_search(state: &mut AppState, key: Key) {
    match key {
        Key::Char(c) => {
            state.filter.push(c);
            reset_selection(state);
        }
        Key::Backspace => {
            state.filter.pop();
            reset_selection(state);
        }
        Key::Enter => state.mode = Mode::Normal,
        Key::Esc => {
            state.filter.clear();
            state.mode = Mode::Normal;
            reset_selection(state);
        }
        _ => {}
    }
}

fn handle_assign(state: &mut AppState, key: Key) {
    // `if let ... = &mut state.mode`: moda DEĞİŞTİRİLEBİLİR ödünçle bakar; metni yerinde düzenler.
    match key {
        Key::Char(c) => {
            if let Mode::Assign { input, .. } = &mut state.mode {
                input.push(c);
            }
        }
        Key::Backspace => {
            if let Mode::Assign { input, .. } = &mut state.mode {
                input.pop();
            }
        }
        Key::Esc => state.mode = Mode::Normal,
        Key::Enter => finish_assign(state),
        _ => {}
    }
}

fn handle_confirm_rule(state: &mut AppState, key: Key) {
    match key {
        Key::Char(c) => {
            if let Mode::ConfirmRule { pattern, .. } = &mut state.mode {
                pattern.push(c);
            }
        }
        Key::Backspace => {
            if let Mode::ConfirmRule { pattern, .. } = &mut state.mode {
                pattern.pop();
            }
        }
        Key::Esc => {
            state.mode = Mode::Normal;
            state.notice = Some(Notice::info("Kural eklenmedi."));
        }
        Key::Enter => finish_confirm_rule(state),
        _ => {}
    }
}

fn switch_screen(state: &mut AppState, screen: Screen) {
    state.screen = screen;
    reset_selection(state);
}

fn change_month(state: &mut AppState, month: Option<YearMonth>) {
    // Takvimin uçlarında (`previous`/`next` `None`) ay değişmez.
    if let Some(month) = month
        && state.screen != Screen::Uncategorized
    {
        state.month = month;
        reset_selection(state);
    }
}

fn reset_selection(state: &mut AppState) {
    state.selected = 0;
    state.scroll = 0;
}

/// Seçimi `target`'a taşır (liste sınırlarına kırpılarak) ve kaydırmayı ayarlar.
fn select(state: &mut AppState, target: usize) {
    // Yalnızca uzunluk lazım; alanlar tek tek verildiği için `state.selected`'a yazmak serbest.
    let len = visible_transactions(
        &state.transactions,
        state.screen,
        state.month,
        &state.filter,
    )
    .len();

    state.selected = if len == 0 { 0 } else { target.min(len - 1) };
    keep_selection_visible(state);
}

fn select_relative(state: &mut AppState, delta: isize) {
    let target = state.selected.saturating_add_signed(delta);
    select(state, target);
}

/// Liste değişince (yeni veri, atama) seçimi geçerli aralıkta tutar.
fn clamp_selection(state: &mut AppState) {
    select(state, state.selected);
}

fn keep_selection_visible(state: &mut AppState) {
    if state.selected < state.scroll {
        state.scroll = state.selected;
    } else if state.selected >= state.scroll + state.viewport_rows {
        state.scroll = state.selected + 1 - state.viewport_rows;
    }
}

fn begin_assign(state: &mut AppState) {
    if !state.screen.is_list() {
        return;
    }
    let Some(transaction) = state.selected_transaction() else {
        return;
    };

    // Mevcut kategori varsa düzenlemek için metne konur: yanlış atamayı düzeltmek kolay olsun.
    let input = transaction
        .category
        .as_ref()
        .map_or_else(String::new, |category| category.name().to_string());
    let id = transaction.id;

    state.mode = Mode::Assign { id, input };
}

fn finish_assign(state: &mut AppState) {
    // [OGREN] `mem::take`: `state.mode`'un içindekini ALIR, yerine `Default` (Normal) koyar.
    // Alanları (`String`) taşımak (move) için modu sahiplenmemiz gerekiyor, ama elimizde yalnızca
    // `&mut state` var ve bir `&mut` içinden değer çıkarmak yasak; `take`/`replace` bu boşluğu
    // "çıkar ve yerine bir şey koy" ile kapatır. Hata olursa modu geri koyarız.
    let Mode::Assign { id, input } = mem::take(&mut state.mode) else {
        return;
    };

    let category = match Category::new(&input) {
        Ok(category) => category,
        Err(error) => {
            state.mode = Mode::Assign { id, input };
            state.notice = Some(Notice::error(error.to_string()));
            return;
        }
    };

    let Some(transaction) = state
        .transactions
        .iter_mut()
        .find(|transaction| transaction.id == id)
    else {
        state.notice = Some(Notice::error("İşlem artık listede yok."));
        return;
    };

    let was_uncategorized = transaction.category.is_none();
    let suggestion = suggest_pattern(&transaction.description);

    // [OGREN] `.clone()` burada doğru çözüm: kategori İKİ yere gidiyor, işlemin kendisine
    // (ekran hemen güncellensin) ve kabuğa giden `Effect`'e (depoya yazılsın). İki sahip, iki
    // kopya; `Category` kısa bir `String`, maliyet önemsiz.
    transaction.category = Some(category.clone());
    // `transaction` hâlâ `state.transactions`'ı ödünç tutarken `state.effects`'e yazıyoruz:
    // ikisi `state`'in AYRI alanları, derleyici bunu görür (split borrow).
    state.effects.push(Effect::SetCategory {
        id,
        category: category.clone(),
    });
    state.notice = Some(Notice::info(format!(
        "Kategori atandı: {}",
        category.name()
    )));

    // Kategorisiz bir işleme ilk kez kategori verildiyse kural önerilir.
    if was_uncategorized && !suggestion.is_empty() {
        state.mode = Mode::ConfirmRule {
            category,
            pattern: suggestion,
        };
    }
    clamp_selection(state);
}

fn finish_confirm_rule(state: &mut AppState) {
    let Mode::ConfirmRule { category, pattern } = mem::take(&mut state.mode) else {
        return;
    };

    if new_rule_toml(&category, &pattern).is_none() {
        state.mode = Mode::ConfirmRule { category, pattern };
        state.notice = Some(Notice::error("Kalıp boş olamaz (Esc ile vazgeç)."));
        return;
    }

    state.notice = Some(Notice::info(format!(
        "Kural ekleniyor: '{}' → {}",
        pattern.trim(),
        category.name()
    )));
    state.effects.push(Effect::AppendRule { category, pattern });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use cuzdan_core::money::Money;

    fn category(name: &str) -> Category {
        Category::new(name).unwrap()
    }

    fn tx(
        id: u32,
        month: u32,
        day: u32,
        description: &str,
        category_name: Option<&str>,
    ) -> Transaction {
        Transaction::new(
            id,
            NaiveDate::from_ymd_opt(2026, month, day).unwrap(),
            description.to_string(),
            Money::from_kurus(-1_000),
            category_name.map(category),
        )
    }

    fn sample() -> AppState {
        let transactions = vec![
            tx(1, 11, 1, "MİGROS ATAŞEHİR", Some("Market")),
            tx(2, 11, 2, "NETFLIX.COM", None),
            tx(3, 11, 3, "BİLİNMEYEN YER", None),
            tx(4, 10, 30, "EKİM ALIŞVERİŞ", Some("Market")),
        ];
        AppState::new(transactions, Budget::default(), "2026-11".parse().unwrap())
    }

    fn press(state: AppState, keys: &[Key]) -> AppState {
        keys.iter()
            .fold(state, |state, key| update(state, Event::Key(*key)))
    }

    fn type_text(state: AppState, text: &str) -> AppState {
        text.chars()
            .fold(state, |state, c| update(state, Event::Key(Key::Char(c))))
    }

    #[test]
    fn starts_on_summary_and_tab_cycles_screens() {
        let state = sample();
        assert_eq!(state.screen, Screen::Summary);

        let state = press(state, &[Key::Tab]);
        assert_eq!(state.screen, Screen::Transactions);
        let state = press(state, &[Key::Tab, Key::Tab]);
        assert_eq!(state.screen, Screen::Summary);

        assert_eq!(
            press(sample(), &[Key::Char('3')]).screen,
            Screen::Uncategorized
        );
    }

    #[test]
    fn q_and_ctrl_c_quit_but_q_is_text_in_input_modes() {
        assert!(press(sample(), &[Key::Char('q')]).should_quit);
        assert!(press(sample(), &[Key::Interrupt]).should_quit);

        let searching = press(sample(), &[Key::Char('2'), Key::Char('/'), Key::Char('q')]);
        assert!(!searching.should_quit);
        assert_eq!(searching.filter, "q");
        // Ctrl+C her modda çıkar.
        assert!(press(searching, &[Key::Interrupt]).should_quit);
    }

    #[test]
    fn selection_moves_and_clamps_at_both_ends() {
        let state = press(sample(), &[Key::Char('2')]);
        // Kasım'da 3 işlem var.
        assert_eq!(state.visible().len(), 3);

        let state = press(state, &[Key::Up]);
        assert_eq!(state.selected, 0, "başta yukarı gitmek seçimi taşımaz");

        let state = press(state, &[Key::Down, Key::Down, Key::Down, Key::Down]);
        assert_eq!(state.selected, 2, "sonda aşağı gitmek seçimi taşımaz");

        assert_eq!(press(state.clone(), &[Key::Home]).selected, 0);
        assert_eq!(press(state, &[Key::PageUp, Key::End]).selected, 2);
    }

    #[test]
    fn empty_list_keeps_selection_at_zero() {
        let state = AppState::new(Vec::new(), Budget::default(), "2026-11".parse().unwrap());
        let state = press(state, &[Key::Char('2'), Key::Down, Key::End, Key::Enter]);
        assert_eq!(state.selected, 0);
        assert_eq!(state.mode, Mode::Normal, "boş listede atama başlamaz");
    }

    #[test]
    fn month_navigation_changes_the_visible_list() {
        let state = press(sample(), &[Key::Char('2'), Key::Left]);
        assert_eq!(state.month.to_string(), "2026-10");
        assert_eq!(state.visible().len(), 1);

        let state = press(state, &[Key::Right, Key::Right]);
        assert_eq!(state.month.to_string(), "2026-12");
        assert!(state.visible().is_empty());
    }

    #[test]
    fn uncategorized_screen_shows_all_months_and_ignores_month_keys() {
        let state = press(sample(), &[Key::Char('3')]);
        assert_eq!(state.visible().len(), 2);

        let state = press(state, &[Key::Left]);
        assert_eq!(state.month.to_string(), "2026-11");
    }

    #[test]
    fn search_filters_by_description_or_category_ignoring_turkish_case() {
        let state = press(sample(), &[Key::Char('2'), Key::Char('/')]);
        assert_eq!(state.mode, Mode::Search);

        let state = type_text(state, "ataşehir");
        assert_eq!(state.visible().len(), 1);

        // Kategori adıyla da bulunur.
        let state = press(state, &[Key::Esc, Key::Char('/')]);
        assert!(state.filter.is_empty());
        let state = type_text(state, "market");
        assert_eq!(state.visible().len(), 1);

        // Enter süzgeci korur, modu kapatır; Normal'de Esc süzgeci temizler.
        let state = press(state, &[Key::Enter]);
        assert_eq!(
            (state.mode.clone(), state.filter.as_str()),
            (Mode::Normal, "market")
        );
        let state = press(state, &[Key::Esc]);
        assert!(state.filter.is_empty());
        assert_eq!(state.visible().len(), 3);
    }

    #[test]
    fn typing_in_search_resets_selection_and_backspace_widens_results() {
        let state = press(
            sample(),
            &[Key::Char('2'), Key::Down, Key::Down, Key::Char('/')],
        );
        assert_eq!(state.selected, 2);

        let state = type_text(state, "zz");
        assert_eq!(state.selected, 0);
        assert!(state.visible().is_empty());

        let state = press(state, &[Key::Backspace, Key::Backspace]);
        assert_eq!(state.visible().len(), 3);
    }

    #[test]
    fn search_is_not_available_on_summary() {
        let state = press(sample(), &[Key::Char('/')]);
        assert_eq!(state.mode, Mode::Normal);
    }

    #[test]
    fn assigning_a_category_updates_state_immediately_and_requests_saving() {
        // Kategorisiz ekranında ilk işlem: NETFLIX (id 2).
        let state = press(sample(), &[Key::Char('3'), Key::Enter]);
        assert_eq!(
            state.mode,
            Mode::Assign {
                id: 2,
                input: String::new()
            }
        );

        let state = type_text(state, "Abonelikler");
        let state = press(state, &[Key::Enter]);

        let saved = state.transactions.iter().find(|t| t.id == 2).unwrap();
        assert_eq!(saved.category, Some(category("Abonelikler")));
        assert_eq!(
            state.effects,
            vec![Effect::SetCategory {
                id: 2,
                category: category("Abonelikler")
            }]
        );
        // Kategorisiz listesi bir azaldı.
        assert_eq!(state.visible().len(), 1);
    }

    #[test]
    fn first_assignment_offers_a_rule_with_a_suggested_pattern() {
        let state = press(sample(), &[Key::Char('3'), Key::Enter]);
        let state = type_text(state, "Abonelikler");
        let state = press(state, &[Key::Enter]);

        assert_eq!(
            state.mode,
            Mode::ConfirmRule {
                category: category("Abonelikler"),
                pattern: "netflix".to_string()
            }
        );
    }

    #[test]
    fn confirming_the_rule_requests_appending_it_with_the_edited_pattern() {
        let state = press(sample(), &[Key::Char('3'), Key::Enter]);
        let state = type_text(state, "Abonelikler");
        let mut state = press(state, &[Key::Enter]);
        state.effects.clear();

        // Öneriyi düzenle: "netflix" → "netfl"
        let state = press(state, &[Key::Backspace, Key::Backspace]);
        let state = press(state, &[Key::Enter]);

        assert_eq!(state.mode, Mode::Normal);
        assert_eq!(
            state.effects,
            vec![Effect::AppendRule {
                category: category("Abonelikler"),
                pattern: "netfl".to_string()
            }]
        );
    }

    #[test]
    fn declining_the_rule_keeps_the_category_but_adds_no_rule() {
        let state = press(sample(), &[Key::Char('3'), Key::Enter]);
        let state = type_text(state, "Abonelikler");
        let state = press(state, &[Key::Enter, Key::Esc]);

        assert_eq!(state.mode, Mode::Normal);
        assert!(
            !state
                .effects
                .iter()
                .any(|e| matches!(e, Effect::AppendRule { .. }))
        );
        assert!(
            state
                .transactions
                .iter()
                .any(|t| t.id == 2 && t.category.is_some())
        );
    }

    #[test]
    fn empty_rule_pattern_is_refused_and_prompt_stays_open() {
        let state = press(sample(), &[Key::Char('3'), Key::Enter]);
        let state = type_text(state, "Abonelikler");
        let mut state = press(state, &[Key::Enter]);
        state.effects.clear();

        let state = press(state, &[Key::Backspace; 7]);
        let state = press(state, &[Key::Enter]);

        assert!(matches!(state.mode, Mode::ConfirmRule { .. }));
        assert!(state.effects.is_empty());
        assert!(state.notice.as_ref().is_some_and(|n| n.is_error));
    }

    #[test]
    fn recategorizing_an_already_categorized_transaction_does_not_offer_a_rule() {
        let state = press(sample(), &[Key::Char('2'), Key::Enter]);
        // Mevcut kategori düzenleme metnine gelir.
        assert_eq!(
            state.mode,
            Mode::Assign {
                id: 1,
                input: "Market".to_string()
            }
        );

        let state = press(state, &[Key::Backspace; 6]);
        let state = type_text(state, "Gıda");
        let state = press(state, &[Key::Enter]);

        assert_eq!(state.mode, Mode::Normal);
        assert_eq!(state.effects.len(), 1);
    }

    #[test]
    fn empty_category_name_is_rejected_and_input_is_kept() {
        let state = press(
            sample(),
            &[Key::Char('3'), Key::Enter, Key::Char(' '), Key::Enter],
        );

        assert_eq!(
            state.mode,
            Mode::Assign {
                id: 2,
                input: " ".to_string()
            }
        );
        assert!(state.effects.is_empty());
        assert!(state.notice.as_ref().is_some_and(|n| n.is_error));
    }

    #[test]
    fn escape_cancels_assignment_without_effects() {
        let state = press(sample(), &[Key::Char('3'), Key::Enter]);
        let state = type_text(state, "Abo");
        let state = press(state, &[Key::Esc]);

        assert_eq!(state.mode, Mode::Normal);
        assert!(state.effects.is_empty());
        assert_eq!(
            state
                .transactions
                .iter()
                .filter(|t| t.category.is_none())
                .count(),
            2
        );
    }

    #[test]
    fn assignment_is_not_available_on_summary() {
        let state = press(sample(), &[Key::Enter, Key::Char('c')]);
        assert_eq!(state.mode, Mode::Normal);
    }

    #[test]
    fn loaded_event_replaces_data_and_clamps_selection() {
        let state = press(sample(), &[Key::Char('2'), Key::End]);
        assert_eq!(state.selected, 2);

        let state = update(state, Event::Loaded(vec![tx(9, 11, 1, "TEK", None)]));
        assert_eq!(state.selected, 0);
        assert_eq!(state.transactions.len(), 1);
    }

    #[test]
    fn scrolling_keeps_the_selection_inside_the_viewport() {
        let many: Vec<Transaction> = (1..=30)
            .map(|i| tx(i, 11, 1 + (i % 28), &format!("ISLEM {i}"), None))
            .collect();
        let state = AppState::new(many, Budget::default(), "2026-11".parse().unwrap());
        // Yükseklik 13 → CHROME_ROWS (8) çıkınca 5 satırlık pencere.
        let state = update(state, Event::Resized { height: 13 });
        assert_eq!(state.viewport_rows, 5);

        let mut state = press(state, &[Key::Char('2')]);
        for _ in 0..7 {
            state = press(state, &[Key::Down]);
            assert!(state.selected >= state.scroll);
            assert!(state.selected < state.scroll + state.viewport_rows);
        }
        assert_eq!((state.selected, state.scroll), (7, 3));

        // Yukarı çıkarken pencere seçimi takip eder ama gereksiz kaymaz.
        let state = press(state, &[Key::Up, Key::Up]);
        assert_eq!((state.selected, state.scroll), (5, 3));
        let state = press(state, &[Key::Up, Key::Up, Key::Up]);
        assert_eq!((state.selected, state.scroll), (2, 2));
    }

    #[test]
    fn tiny_terminal_never_gives_zero_viewport() {
        let state = update(sample(), Event::Resized { height: 3 });
        assert_eq!(state.viewport_rows, 1);
    }

    #[test]
    fn notices_show_until_the_next_key() {
        let state = update(sample(), Event::Failed("disk dolu".to_string()));
        assert!(
            state
                .notice
                .as_ref()
                .is_some_and(|n| n.is_error && n.text == "disk dolu")
        );

        let state = press(state, &[Key::Char('2')]);
        assert_eq!(state.notice, None);

        let state = update(state, Event::Notice("tamam".to_string()));
        assert!(state.notice.as_ref().is_some_and(|n| !n.is_error));
    }

    #[test]
    fn update_is_deterministic() {
        let keys = [
            Key::Char('2'),
            Key::Down,
            Key::Char('/'),
            Key::Char('n'),
            Key::Enter,
        ];
        let first = press(sample(), &keys);
        let second = press(sample(), &keys);

        assert_eq!(first.selected, second.selected);
        assert_eq!(first.filter, second.filter);
        assert_eq!(first.mode, second.mode);
        assert_eq!(first.effects, second.effects);
    }
}
