//! Uygulama kabuğu (Elm: çalışma zamanı): terminal olayı oku → `update` → yan etkileri yürüt → çiz.
//!
//! `state::update` saf olduğu için burası, yapılması İSTENEN işleri (`Effect`) gerçekten
//! yapan ve sonucunu yeni bir `Event` olarak geri besleyen tek yerdir. Depo `TransactionRepository`
//! trait'i üzerinden kullanılır; hangi depo olduğunu (SQLite, bellek) bilmeyiz.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

use cuzdan_core::budget::Budget;
use cuzdan_core::category::Category;
use cuzdan_core::error::{RepositoryError, RuleError};
use cuzdan_core::report::latest_month;
use cuzdan_core::repository::TransactionRepository;
use cuzdan_core::rules::{RuleSet, new_rule_toml};
use ratatui::crossterm::event::{
    self, Event as TerminalEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};
use thiserror::Error;

use crate::state::{AppState, Effect, Event, Key, update};
use crate::terminal::{TerminalGuard, install_panic_hook};
use crate::view;

/// TUI'nin dışarıdan aldığı ayarlar.
#[derive(Debug, Clone)]
pub struct TuiConfig {
    /// Yeni kuralların ekleneceği `kurallar.toml`.
    pub rules_path: PathBuf,
    /// Özet ekranında gösterilecek bütçe (boş olabilir).
    pub budget: Budget,
}

/// TUI çalışırken oluşabilecek hatalar.
#[derive(Debug, Error)]
pub enum TuiError {
    #[error(
        "TUI için etkileşimli bir terminal gerekir (girdi ya da çıktı bir dosyaya/boruya yönlendirilmiş)"
    )]
    NotATerminal,
    #[error("veritabanında hiç işlem yok; önce `cuzdan ice-aktar` ile bir ekstre yükleyin")]
    EmptyDatabase,
    #[error("terminal hatası: {0}")]
    Terminal(#[from] io::Error),
    #[error("depo hatası: {0}")]
    Repository(#[from] RepositoryError),
    #[error("kural geçersiz: {0}")]
    Rules(#[from] RuleError),
    #[error("kural dosyası okunamadı ya da yazılamadı ({path}): {source}")]
    RulesFile { path: String, source: io::Error },
    #[error("kural kalıbı boş olamaz")]
    EmptyPattern,
}

/// TUI'yi açar ve kullanıcı çıkana kadar çalıştırır.
pub fn run<R: TransactionRepository>(repo: &mut R, config: &TuiConfig) -> Result<(), TuiError> {
    if !(io::stdin().is_terminal() && io::stdout().is_terminal()) {
        return Err(TuiError::NotATerminal);
    }

    let transactions = repo.find_all()?;
    let month = latest_month(repo)?.ok_or(TuiError::EmptyDatabase)?;

    install_panic_hook();
    // `_guard` adı bilerek `_` değil: yalnızca `_` olsaydı değer HEMEN düşer, terminal anında
    // geri yüklenirdi. `_guard` ise fonksiyonun sonuna kadar yaşar.
    let (mut terminal, _guard) = TerminalGuard::enter()?;

    let mut state = AppState::new(transactions, config.budget.clone(), month);
    let height = terminal.size()?.height;
    state = dispatch(state, Event::Resized { height }, repo, &config.rules_path);

    while !state.should_quit {
        terminal.draw(|frame| view::render(frame, &state))?;

        if let Some(event) = read_event()? {
            state = dispatch(state, event, repo, &config.rules_path);
        }
    }
    Ok(())
}

/// Bir olayı uygular, doğan yan etkileri yürütür ve onların sonuç olaylarını da sırayla uygular.
///
/// Terminalden bağımsızdır: testler olayları elle verir, depo yerine `InMemoryRepository` kullanır.
pub fn dispatch<R: TransactionRepository>(
    mut state: AppState,
    event: Event,
    repo: &mut R,
    rules_path: &Path,
) -> AppState {
    let mut queue = VecDeque::from([event]);

    while let Some(event) = queue.pop_front() {
        state = update(state, event);

        // `mem::take`: kutudaki işleri alır, yerine boş liste bırakır; yürütürken `state`'e
        // yeniden ödünç vermemiz gerekmez.
        for effect in std::mem::take(&mut state.effects) {
            queue.extend(execute(effect, repo, rules_path));
        }
    }
    state
}

/// Bir yan etkiyi yürütür; sonucu olaylar olarak döndürür (başarılıysa çoğunlukla hiçbiri).
fn execute<R: TransactionRepository>(
    effect: Effect,
    repo: &mut R,
    rules_path: &Path,
) -> Vec<Event> {
    match effect {
        Effect::Reload => vec![reload(repo)],
        Effect::SetCategory { id, category } => match repo.set_category(id, &category) {
            Ok(true) => Vec::new(),
            // Ekran iyimser güncellenmişti; veritabanıyla uyuşmazlık varsa gerçeği geri yükle.
            Ok(false) => vec![
                reload(repo),
                Event::Failed("İşlem veritabanında bulunamadı.".to_string()),
            ],
            Err(error) => vec![
                reload(repo),
                Event::Failed(format!("Kategori kaydedilemedi: {error}")),
            ],
        },
        Effect::AppendRule { category, pattern } => {
            match append_rule(repo, rules_path, &category, &pattern) {
                Ok(count) => vec![
                    reload(repo),
                    Event::Notice(format!(
                        "Kural eklendi: '{}' → {}. {count} işlem daha kategorilendi.",
                        pattern.trim(),
                        category.name()
                    )),
                ],
                Err(error) => vec![Event::Failed(format!("Kural eklenemedi: {error}"))],
            }
        }
    }
}

fn reload<R: TransactionRepository>(repo: &R) -> Event {
    match repo.find_all() {
        Ok(transactions) => Event::Loaded(transactions),
        Err(error) => Event::Failed(format!("Veriler yüklenemedi: {error}")),
    }
}

// [TASARIM] Kural dosyasına EKLEME yapıyoruz, dosyayı baştan yazmıyoruz: kullanıcının yorumları
// ve biçimi aynen kalır, yazma sırasında çökme dosyayı yarım bırakıp mevcut kuralları silemez.
// Ama eklemeden ÖNCE "mevcut dosya + yeni blok" birleşimini kural ayrıştırıcısından geçiriyoruz:
// yazdığımız dosyanın sonradan yüklenemez hâle gelmesi imkânsız olsun.
// [DIKKAT] Dosya yazıldıktan sonra kategorisiz işlemlere kural uygulanırken depo hatası olursa
// kural dosyada kalır ama işlemler kısmen güncellenmiş olur; hata gösterilir ve kural bir
// sonraki içe aktarmada zaten uygulanır.
/// Yeni kuralı dosyaya ekler, sonra kategorisiz işlemlere uygular. Yeni kategorilenen sayıyı döner.
fn append_rule<R: TransactionRepository>(
    repo: &mut R,
    rules_path: &Path,
    category: &Category,
    pattern: &str,
) -> Result<usize, TuiError> {
    let block = new_rule_toml(category, pattern).ok_or(TuiError::EmptyPattern)?;
    let file_error = |source| TuiError::RulesFile {
        path: rules_path.display().to_string(),
        source,
    };

    let existing = match fs::read_to_string(rules_path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(file_error(error)),
    };

    // Önceki kuralla yeni kural arasında boş satır bırak.
    let separator = if existing.is_empty() || existing.ends_with("\n\n") {
        ""
    } else if existing.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let addition = format!("{separator}{block}");

    // Yazmadan önce doğrula (kötü bir dosya yazma).
    let rules = RuleSet::from_toml_str(&format!("{existing}{addition}"))?;

    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(rules_path)
        .map_err(file_error)?;
    file.write_all(addition.as_bytes()).map_err(file_error)?;

    let mut categorized = 0;
    for transaction in repo.find_uncategorized()? {
        if let Some(category) = rules.categorize(&transaction.description)
            && repo.set_category(transaction.id, category)?
        {
            categorized += 1;
        }
    }
    tracing::info!(categorized, "yeni kural uygulandı");
    Ok(categorized)
}

/// Bir terminal olayı bekler ve bizim `Event`'imize çevirir (ilgilenmediğimiz olaylar `None`).
fn read_event() -> io::Result<Option<Event>> {
    Ok(match event::read()? {
        TerminalEvent::Key(key) => map_key(key).map(Event::Key),
        TerminalEvent::Resize(_, height) => Some(Event::Resized { height }),
        _ => None,
    })
}

// [DIKKAT] Windows'ta crossterm her tuş için HEM basma (Press) HEM bırakma (Release) olayı
// gönderir; yalnızca Press'i işlemezsek her tuş iki kez çalışır. Ayrıca Türkçe klavyede AltGr
// (Ctrl+Alt olarak bildirilir) ile yazılan karakterler (`@`, `€`, `{`) Ctrl komutu DEĞİL, düz
// karakterdir.
/// crossterm tuş olayını terminalden bağımsız `Key`'e çevirir.
pub fn map_key(event: KeyEvent) -> Option<Key> {
    if event.kind != KeyEventKind::Press {
        return None;
    }
    let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
    let alt = event.modifiers.contains(KeyModifiers::ALT);

    match event.code {
        KeyCode::Char('c') if ctrl && !alt => Some(Key::Interrupt),
        KeyCode::Char(c) if !ctrl || alt => Some(Key::Char(c)),
        KeyCode::Up => Some(Key::Up),
        KeyCode::Down => Some(Key::Down),
        KeyCode::Left => Some(Key::Left),
        KeyCode::Right => Some(Key::Right),
        KeyCode::PageUp => Some(Key::PageUp),
        KeyCode::PageDown => Some(Key::PageDown),
        KeyCode::Home => Some(Key::Home),
        KeyCode::End => Some(Key::End),
        KeyCode::Enter => Some(Key::Enter),
        KeyCode::Esc => Some(Key::Esc),
        KeyCode::Backspace => Some(Key::Backspace),
        KeyCode::Tab => Some(Key::Tab),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Screen;
    use chrono::NaiveDate;
    use cuzdan_core::money::Money;
    use cuzdan_core::repository::InMemoryRepository;
    use cuzdan_core::transaction::Transaction;
    use ratatui::crossterm::event::KeyEventState;
    use tempfile::tempdir;

    fn tx(day: u32, description: &str) -> Transaction {
        Transaction::new(
            0,
            NaiveDate::from_ymd_opt(2026, 11, day).unwrap(),
            description.to_string(),
            Money::from_kurus(-1_000),
            None,
        )
    }

    fn category(name: &str) -> Category {
        Category::new(name).unwrap()
    }

    /// Depoda üç kategorisiz işlem var: ikisi NETFLIX, biri BİLİNMEYEN.
    fn repo_with_data() -> InMemoryRepository {
        let mut repo = InMemoryRepository::new();
        repo.save_many(&[
            tx(1, "NETFLIX.COM"),
            tx(2, "BİLİNMEYEN YER"),
            tx(3, "NETFLIX ABONELİK"),
        ])
        .unwrap();
        repo
    }

    fn start(repo: &InMemoryRepository) -> AppState {
        let month = latest_month(repo).unwrap().unwrap();
        AppState::new(repo.find_all().unwrap(), Budget::default(), month)
    }

    fn keys(
        state: AppState,
        repo: &mut InMemoryRepository,
        rules: &Path,
        input: &[Key],
    ) -> AppState {
        input.iter().fold(state, |state, key| {
            dispatch(state, Event::Key(*key), repo, rules)
        })
    }

    fn text(value: &str) -> Vec<Key> {
        value.chars().map(Key::Char).collect()
    }

    #[test]
    fn assigning_a_category_is_persisted_through_the_port() {
        let dir = tempdir().unwrap();
        let rules = dir.path().join("kurallar.toml");
        let mut repo = repo_with_data();

        let state = keys(
            start(&repo),
            &mut repo,
            &rules,
            &[Key::Char('3'), Key::Enter],
        );
        let state = keys(state, &mut repo, &rules, &text("Abonelikler"));
        let state = keys(state, &mut repo, &rules, &[Key::Enter, Key::Esc]);

        assert_eq!(state.screen, Screen::Uncategorized);
        let stored = repo.find_all().unwrap();
        assert_eq!(stored[0].category, Some(category("Abonelikler")));
        // Kural reddedildi: dosya hiç oluşmadı, diğer NETFLIX satırı kategorisiz kaldı.
        assert!(!rules.exists());
        assert_eq!(repo.find_uncategorized().unwrap().len(), 2);
    }

    #[test]
    fn accepting_the_rule_writes_the_file_and_categorizes_matching_transactions() {
        let dir = tempdir().unwrap();
        let rules = dir.path().join("kurallar.toml");
        fs::write(
            &rules,
            "# Benim kurallarım\n[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n",
        )
        .unwrap();
        let mut repo = repo_with_data();

        let state = keys(
            start(&repo),
            &mut repo,
            &rules,
            &[Key::Char('3'), Key::Enter],
        );
        let state = keys(state, &mut repo, &rules, &text("Abonelikler"));
        // İlk Enter kategoriyi kaydeder ve kural önerir; öneri "netflix", ikinci Enter kuralı ekler.
        let state = keys(state, &mut repo, &rules, &[Key::Enter, Key::Enter]);

        // Dosya: eski içerik (yorum dahil) korunmuş, yeni blok eklenmiş, dosya hâlâ geçerli.
        let written = fs::read_to_string(&rules).unwrap();
        assert!(
            written.starts_with("# Benim kurallarım\n[[kural]]"),
            "{written}"
        );
        assert!(written.contains("kategori = \"Abonelikler\""), "{written}");
        assert_eq!(RuleSet::from_toml_str(&written).unwrap().len(), 2);

        // İki NETFLIX işlemi de kategorilendi; BİLİNMEYEN kaldı. Ekran depodan yenilendi.
        assert_eq!(repo.find_uncategorized().unwrap().len(), 1);
        assert_eq!(state.visible().len(), 1);
        let notice = state.notice.expect("bilgi mesajı");
        assert!(!notice.is_error);
        assert!(
            notice.text.contains("1 işlem daha kategorilendi"),
            "{}",
            notice.text
        );
    }

    #[test]
    fn rule_file_is_created_when_missing() {
        let dir = tempdir().unwrap();
        let rules = dir.path().join("yeni").join("kurallar.toml");
        fs::create_dir_all(rules.parent().unwrap()).unwrap();
        let mut repo = repo_with_data();

        let count = append_rule(&mut repo, &rules, &category("Abonelikler"), "netflix").unwrap();

        assert_eq!(count, 2);
        let written = fs::read_to_string(&rules).unwrap();
        assert!(
            written.starts_with("[[kural]]"),
            "boş dosyada ayraç olmamalı: {written}"
        );
    }

    #[test]
    fn broken_rule_file_is_left_untouched_and_reported() {
        let dir = tempdir().unwrap();
        let rules = dir.path().join("kurallar.toml");
        let broken = "bu = geçerli [ toml değil";
        fs::write(&rules, broken).unwrap();
        let mut repo = repo_with_data();

        let state = keys(
            start(&repo),
            &mut repo,
            &rules,
            &[Key::Char('3'), Key::Enter],
        );
        let state = keys(state, &mut repo, &rules, &text("Abonelikler"));
        let state = keys(state, &mut repo, &rules, &[Key::Enter, Key::Enter]);

        assert_eq!(
            fs::read_to_string(&rules).unwrap(),
            broken,
            "dosya değişmemeli"
        );
        let notice = state.notice.expect("hata mesajı");
        assert!(
            notice.is_error && notice.text.contains("Kural eklenemedi"),
            "{}",
            notice.text
        );
        // Kategori ataması kural olmadan da geçerli.
        assert_eq!(
            repo.find_all().unwrap()[0].category,
            Some(category("Abonelikler"))
        );
    }

    #[test]
    fn missing_transaction_in_store_reloads_and_reports() {
        let dir = tempdir().unwrap();
        let rules = dir.path().join("kurallar.toml");
        let mut repo = repo_with_data();

        let events = execute(
            Effect::SetCategory {
                id: 9_999,
                category: category("X"),
            },
            &mut repo,
            &rules,
        );

        assert!(matches!(events[0], Event::Loaded(_)));
        assert!(matches!(&events[1], Event::Failed(text) if text.contains("bulunamadı")));
    }

    #[test]
    fn empty_pattern_is_an_error_not_a_file_write() {
        let dir = tempdir().unwrap();
        let rules = dir.path().join("kurallar.toml");
        let mut repo = repo_with_data();

        let result = append_rule(&mut repo, &rules, &category("A"), "  ");
        assert!(matches!(result, Err(TuiError::EmptyPattern)));
        assert!(!rules.exists());
    }

    fn key_event(code: KeyCode, modifiers: KeyModifiers, kind: KeyEventKind) -> KeyEvent {
        KeyEvent {
            code,
            modifiers,
            kind,
            state: KeyEventState::NONE,
        }
    }

    #[test]
    fn map_key_handles_presses_ctrl_c_and_altgr() {
        let press = KeyEventKind::Press;
        let none = KeyModifiers::NONE;

        assert_eq!(
            map_key(key_event(KeyCode::Char('a'), none, press)),
            Some(Key::Char('a'))
        );
        assert_eq!(
            map_key(key_event(KeyCode::Char('Ç'), KeyModifiers::SHIFT, press)),
            Some(Key::Char('Ç'))
        );
        assert_eq!(
            map_key(key_event(KeyCode::Enter, none, press)),
            Some(Key::Enter)
        );
        assert_eq!(
            map_key(key_event(KeyCode::Down, none, press)),
            Some(Key::Down)
        );
        assert_eq!(
            map_key(key_event(KeyCode::Char('c'), KeyModifiers::CONTROL, press)),
            Some(Key::Interrupt)
        );
        // Diğer Ctrl kombinasyonları yazı sayılmaz.
        assert_eq!(
            map_key(key_event(KeyCode::Char('x'), KeyModifiers::CONTROL, press)),
            None
        );
        // AltGr = Ctrl+Alt: Türkçe klavyede `@` yazmak için.
        let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
        assert_eq!(
            map_key(key_event(KeyCode::Char('@'), altgr, press)),
            Some(Key::Char('@'))
        );
    }

    #[test]
    fn map_key_ignores_release_and_repeat_events() {
        let none = KeyModifiers::NONE;
        assert_eq!(
            map_key(key_event(KeyCode::Char('a'), none, KeyEventKind::Release)),
            None
        );
        assert_eq!(
            map_key(key_event(KeyCode::Enter, none, KeyEventKind::Release)),
            None
        );
    }

    #[test]
    fn unsupported_keys_are_ignored() {
        let press = KeyEventKind::Press;
        assert_eq!(
            map_key(key_event(KeyCode::F(5), KeyModifiers::NONE, press)),
            None
        );
    }
}
