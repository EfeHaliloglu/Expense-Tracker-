//! Görünüm (Elm: View): `AppState`'i ekrana çizer. Durumu DEĞİŞTİRMEZ, yalnızca okur.
//!
//! `render` bir `&AppState` ve bir `Frame` alır; hiçbir yan etkisi yoktur. Bu yüzden testlerde
//! gerçek terminal yerine bellekteki `TestBackend`'e çizip çıktıyı metin olarak sınayabiliriz.

use cuzdan_core::budget::BudgetLevel;
use cuzdan_core::percent::Percent;
use cuzdan_core::report::MonthlyReport;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Cell, Paragraph, Row, Table, Tabs};

use crate::state::{AppState, Mode, Screen};

/// Metin imleci yerine kullanılan ince çubuk.
const CURSOR: &str = "▏";

// [OGREN] `Frame`, ratatui'nin o anki çizim yüzeyidir: her karede (frame) sıfırdan çizeriz
// ("anlık mod", immediate mode). Bir widget'ı `frame.render_widget(widget, alan)` ile bir
// dikdörtgene (`Rect`) yerleştiririz; widget'lar tek kullanımlıktır (kendilerini tüketir).
// [KIYAS] WinForms/WPF'te kontrolleri BİR KEZ oluşturup durumlarını güncellersin (retained
// mode). Burada her karede durumdan yeniden çizersin; React'in "render = f(state)" fikrine
// yakındır ve "ekran durumla senkron değil" hatasını imkânsız kılar.
/// Tüm ekranı çizer: sekmeler, gövde, durum satırı, alt bilgi.
pub fn render(frame: &mut Frame, state: &AppState) {
    let [tabs_area, body_area, status_area, footer_area] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    render_tabs(frame, tabs_area, state);
    match state.screen {
        Screen::Summary => render_summary(frame, body_area, state),
        Screen::Transactions | Screen::Uncategorized => render_list(frame, body_area, state),
    }
    render_status(frame, status_area, state);
    render_footer(frame, footer_area, state);
}

fn render_tabs(frame: &mut Frame, area: Rect, state: &AppState) {
    let titles = ["1 Özet", "2 İşlemler", "3 Kategorisiz"];
    let tabs = Tabs::new(titles)
        .select(state.screen.index())
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .block(Block::bordered().title(format!(" Cüzdan · {} ", state.month)));
    frame.render_widget(tabs, area);
}

/// Önceki aya göre değişimi yazıya çevirir (`+12,3%`; önceki ay yoksa `yeni`).
/// [TASARIM] `cuzdan-cli::render` içinde de aynısı var; ortak bir yere taşımak Fikir Havuzu'nda.
fn change_text(change: Option<Percent>) -> String {
    change.map_or_else(|| "yeni".to_string(), |percent| format!("{percent:+}"))
}

fn right(text: impl Into<String>) -> Cell<'static> {
    Cell::new(Line::from(text.into()).alignment(Alignment::Right))
}

fn render_summary(frame: &mut Frame, area: Rect, state: &AppState) {
    // Özet her karede, bellekteki işlemlerden hesaplanır: `MonthlyReport::build` saf ve ucuzdur.
    let report = MonthlyReport::build(state.month, &state.transactions);

    let [left, right_area] =
        Layout::horizontal([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(area);

    let mut rows = Vec::new();
    for line in &report.categories {
        rows.push(Row::new([
            Cell::new(line.category.name().to_string()),
            right(line.total.to_string()),
            right(change_text(line.change)),
        ]));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Min(12),
            Constraint::Length(14),
            Constraint::Length(9),
        ],
    )
    .header(Row::new(["Kategori", "Gider", "Değişim"]).style(Style::new().bold()))
    .block(Block::bordered().title(" Kategori başına gider "));
    frame.render_widget(table, left);

    let mut lines = vec![
        Line::from(format!("İşlem sayısı : {}", report.transaction_count)),
        Line::from(format!("Toplam gelir : {}", report.total_income)),
        Line::from(format!(
            "Toplam gider : {} ({})",
            report.total_expense,
            change_text(report.expense_change)
        )),
        Line::from(format!("Günlük ort.  : {}", report.average_daily_expense)),
    ];

    let statuses = state.budget.evaluate(&report);
    if !statuses.is_empty() {
        lines.push(Line::default());
        lines.push(Line::from("Bütçe").style(Style::new().bold()));
    }
    for status in &statuses {
        let (label, color) = match status.level {
            BudgetLevel::Ok => ("normal", Color::Green),
            BudgetLevel::Warning => ("UYARI", Color::Yellow),
            BudgetLevel::Exceeded => ("AŞILDI", Color::Red),
        };
        let usage = status
            .usage()
            .map_or_else(|| "-".to_string(), |percent| percent.to_string());
        lines.push(Line::from(vec![
            Span::raw(format!("{:<11} {:>7} ", status.category.name(), usage)),
            Span::styled(label, Style::new().fg(color)),
        ]));
    }
    frame.render_widget(
        Paragraph::new(lines).block(Block::bordered().title(" Özet ")),
        right_area,
    );
}

fn render_list(frame: &mut Frame, area: Rect, state: &AppState) {
    let visible = state.visible();

    let mut title = match state.screen {
        Screen::Uncategorized => " Kategorisiz işlemler (tüm aylar) ".to_string(),
        _ => format!(" İşlemler · {} ", state.month),
    };
    if !state.filter.is_empty() {
        title.push_str(&format!("· filtre «{}» ", state.filter));
    }
    if !visible.is_empty() {
        title.push_str(&format!("· {}/{} ", state.selected + 1, visible.len()));
    }

    let rows: Vec<Row> = visible
        .iter()
        .enumerate()
        .skip(state.scroll)
        .take(state.viewport_rows)
        .map(|(index, transaction)| {
            let category = transaction.category.as_ref().map_or("-", |c| c.name());
            let row = Row::new([
                Cell::new(transaction.date.format("%d.%m.%Y").to_string()),
                Cell::new(transaction.description.clone()),
                Cell::new(category.to_string()),
                right(transaction.amount.to_string()),
            ]);
            if index == state.selected {
                row.style(Style::new().add_modifier(Modifier::REVERSED))
            } else {
                row
            }
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(10),
            Constraint::Min(16),
            Constraint::Length(14),
            Constraint::Length(14),
        ],
    )
    .header(Row::new(["Tarih", "Açıklama", "Kategori", "Tutar"]).style(Style::new().bold()))
    .block(Block::bordered().title(title));
    frame.render_widget(table, area);
}

fn render_status(frame: &mut Frame, area: Rect, state: &AppState) {
    let line = match &state.mode {
        Mode::Search => Line::styled(
            format!("/ {}{CURSOR}", state.filter),
            Style::new().fg(Color::Yellow),
        ),
        Mode::Assign { input, .. } => Line::styled(
            format!("Kategori: {input}{CURSOR}"),
            Style::new().fg(Color::Yellow),
        ),
        Mode::ConfirmRule { category, pattern } => Line::styled(
            format!(
                "Kural oluşturayım mı? «{pattern}{CURSOR}» içeren işlemler → {}",
                category.name()
            ),
            Style::new().fg(Color::Cyan),
        ),
        Mode::Normal => match &state.notice {
            Some(notice) => {
                let color = if notice.is_error {
                    Color::Red
                } else {
                    Color::Green
                };
                Line::styled(notice.text.clone(), Style::new().fg(color))
            }
            None => Line::default(),
        },
    };
    frame.render_widget(Paragraph::new(line), area);
}

/// Alt bilgi: o an geçerli kısayollar. Mod değişince değişir, böylece "şimdi ne yapabilirim?"
/// sorusunun cevabı hep ekranda durur.
fn footer_hint(state: &AppState) -> &'static str {
    match (&state.mode, state.screen) {
        (Mode::Search, _) => "yaz: süz · Enter: tamam · Esc: temizle",
        (Mode::Assign { .. }, _) => "yaz: kategori adı · Enter: kaydet · Esc: iptal",
        (Mode::ConfirmRule { .. }, _) => {
            "yaz: kalıbı düzenle · Enter: kural ekle · Esc: kural ekleme"
        }
        (Mode::Normal, Screen::Summary) => "Tab/1-3: ekran · ←/→: ay · q: çıkış",
        (Mode::Normal, Screen::Transactions) => {
            "Tab/1-3: ekran · ↑/↓: gez · ←/→: ay · /: ara · Enter: kategori ata · q: çıkış"
        }
        (Mode::Normal, Screen::Uncategorized) => {
            "Tab/1-3: ekran · ↑/↓: gez · /: ara · Enter: kategori ata · q: çıkış"
        }
    }
}

fn render_footer(frame: &mut Frame, area: Rect, state: &AppState) {
    let footer = Paragraph::new(footer_hint(state)).style(Style::new().fg(Color::DarkGray));
    frame.render_widget(footer, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Event, Key, update};
    use chrono::NaiveDate;
    use cuzdan_core::budget::Budget;
    use cuzdan_core::category::Category;
    use cuzdan_core::money::Money;
    use cuzdan_core::transaction::Transaction;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn tx(id: u32, day: u32, description: &str, kurus: i64, category: Option<&str>) -> Transaction {
        Transaction::new(
            id,
            NaiveDate::from_ymd_opt(2026, 11, day).unwrap(),
            description.to_string(),
            Money::from_kurus(kurus),
            category.map(|name| Category::new(name).unwrap()),
        )
    }

    fn state(budget: &str) -> AppState {
        let transactions = vec![
            tx(1, 1, "MAAŞ", 1_000_000, Some("Gelir")),
            tx(2, 3, "MİGROS ATAŞEHİR", -90_000, Some("Market")),
            tx(3, 4, "NETFLIX.COM", -14_999, None),
        ];
        let budget = Budget::from_toml_str(budget).unwrap();
        AppState::new(transactions, budget, "2026-11".parse().unwrap())
    }

    fn with_keys(state: AppState, keys: &[Key]) -> AppState {
        keys.iter()
            .fold(state, |state, key| update(state, Event::Key(*key)))
    }

    /// Durumu gerçek terminal yerine bellekteki bir yüzeye çizip satır satır metne çevirir.
    fn draw(state: &AppState, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| render(frame, state)).unwrap();

        let buffer = terminal.backend().buffer();
        buffer
            .content()
            .chunks(usize::from(width))
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    const BUDGET: &str = "[[limit]]\nkategori = \"Market\"\naylik = \"1.000,00\"\n";

    #[test]
    fn summary_shows_totals_categories_and_budget_status() {
        let text = draw(&state(BUDGET), 100, 24);

        assert!(text.contains("Cüzdan · 2026-11"), "{text}");
        assert!(text.contains("Toplam gelir : 10.000,00"), "{text}");
        assert!(text.contains("Toplam gider : 1.049,99"), "{text}");
        assert!(text.contains("Market"), "{text}");
        assert!(text.contains("Bütçe"), "{text}");
        assert!(text.contains("90,0%"), "{text}");
        assert!(text.contains("UYARI"), "%90 doluluk uyarı olmalı: {text}");
        assert!(text.contains("q: çıkış"), "{text}");
    }

    #[test]
    fn summary_without_budget_has_no_budget_section() {
        let text = draw(&state(""), 100, 24);
        assert!(!text.contains("Bütçe"), "{text}");
    }

    #[test]
    fn transactions_screen_lists_rows_and_marks_the_count() {
        let text = draw(&with_keys(state(""), &[Key::Char('2')]), 100, 24);

        assert!(text.contains("İşlemler · 2026-11"), "{text}");
        assert!(text.contains("MİGROS ATAŞEHİR"), "{text}");
        assert!(text.contains("03.11.2026"), "{text}");
        assert!(text.contains("1/3"), "{text}");
        assert!(text.contains("Enter: kategori ata"), "{text}");
    }

    #[test]
    fn uncategorized_screen_shows_only_uncategorized_rows() {
        let text = draw(&with_keys(state(""), &[Key::Char('3')]), 100, 24);

        assert!(text.contains("Kategorisiz işlemler"), "{text}");
        assert!(text.contains("NETFLIX.COM"), "{text}");
        assert!(!text.contains("MİGROS"), "{text}");
    }

    #[test]
    fn empty_month_does_not_panic_and_shows_empty_table() {
        let text = draw(
            &with_keys(state(""), &[Key::Char('2'), Key::Right]),
            100,
            24,
        );
        assert!(text.contains("İşlemler · 2026-12"), "{text}");
        assert!(!text.contains("MİGROS"), "{text}");
    }

    #[test]
    fn search_mode_shows_the_prompt_and_filtered_rows() {
        let state = with_keys(
            state(""),
            &[
                Key::Char('2'),
                Key::Char('/'),
                Key::Char('n'),
                Key::Char('e'),
            ],
        );
        let text = draw(&state, 100, 24);

        assert!(text.contains("/ ne▏"), "{text}");
        assert!(text.contains("filtre «ne»"), "{text}");
        assert!(text.contains("NETFLIX.COM"), "{text}");
        assert!(!text.contains("MAAŞ"), "{text}");
        assert!(text.contains("Enter: tamam"), "{text}");
    }

    #[test]
    fn assign_and_rule_prompts_are_visible() {
        let state = with_keys(
            state(""),
            &[Key::Char('3'), Key::Enter, Key::Char('A'), Key::Char('b')],
        );
        let text = draw(&state, 100, 24);
        assert!(text.contains("Kategori: Ab▏"), "{text}");
        assert!(text.contains("Enter: kaydet"), "{text}");

        let state = with_keys(state, &[Key::Enter]);
        let text = draw(&state, 100, 24);
        assert!(text.contains("Kural oluşturayım mı? «netflix▏»"), "{text}");
        assert!(text.contains("→ Ab"), "{text}");
        assert!(text.contains("Enter: kural ekle"), "{text}");
    }

    #[test]
    fn notices_are_shown_in_the_status_line() {
        let state = update(state(""), Event::Failed("depo yazılamadı".to_string()));
        assert!(draw(&state, 100, 24).contains("depo yazılamadı"));
    }

    #[test]
    fn only_the_scroll_window_is_drawn() {
        let many: Vec<Transaction> = (1..=20)
            .map(|i| tx(i, 1 + (i % 28), &format!("ISLEM-{i:02}"), -100, None))
            .collect();
        let state = AppState::new(many, Budget::default(), "2026-11".parse().unwrap());
        let state = update(state, Event::Resized { height: 14 });
        let mut state = with_keys(state, &[Key::Char('2')]);
        for _ in 0..8 {
            state = with_keys(state, &[Key::Down]);
        }
        let text = draw(&state, 100, 14);

        // Pencere 6 satır: seçili satır (9.) görünür, ilk satırlar kaymış olmalı.
        assert!(text.contains("9/20"), "{text}");
        assert!(!text.contains("ISLEM-01"), "{text}");
        assert!(text.contains("ISLEM-09"), "{text}");
    }

    #[test]
    fn tiny_terminals_do_not_panic() {
        let state = state(BUDGET);
        for (width, height) in [(1, 1), (10, 3), (20, 5), (40, 8)] {
            for key in [Key::Char('1'), Key::Char('2'), Key::Char('3')] {
                let state = with_keys(state.clone(), &[key]);
                let _ = draw(&state, width, height);
            }
        }
    }
}
