//! Kategorisiz ekranının görünümü: solda sıra, ortada işlem, kategori düğmeleri ve kural paneli.
//!
//! `view` modülünün alt modülüdür (`view.rs` içinde `mod inbox;`). Mantık `crate::inbox`'ta; burada
//! yalnızca durumdan widget ağacı kurulur. Tasarım: docs/tasarim/EKRANLAR.md §3.

// [OGREN] ALT MODÜLDEN ÜST MODÜLÜN ÖZEL ÖĞELERİNE ERİŞİM. `hline`, `vline` ve `never` `view.rs`'de
// `pub` DEĞİL, yine de `super::hline` ile çağrılabiliyor: Rust'ta özel (private) bir öğe, tanımlandığı
// modülde VE onun bütün alt modüllerinde görünür. Görünürlük yukarı doğru değil aşağı doğru akar.
// [KIYAS] C#'taki `private` yalnızca aynı sınıfı kapsar; buradaki kural daha çok iç içe sınıfların
// dış sınıfın özel üyelerini görmesine benzer.
use super::{hline, vline};

use iced::widget::{
    Space, button, checkbox, column, container, rich_text, row, scrollable, span, text, text_input,
};
use iced::{Alignment, Element, Length, Padding, never};

use cuzdan_core::rules::{MatchKind, RuleSet};
use cuzdan_core::transaction::Transaction;

use crate::format::{self, Sign};
use crate::inbox::{self, Choice, InboxData, InboxMessage, InboxState, RulePreview};
use crate::state::{Message, Screen};
use crate::theme::{self, Palette, size, space};

/// Yeni kategori kutusunun kimliği (`9` tuşu odağı buraya verir).
pub const NEW_CATEGORY_ID: &str = "kategorisiz-yeni-kategori";
/// Kalıp kutusunun kimliği.
pub const PATTERN_ID: &str = "kategorisiz-kalip";

/// Soldaki listenin genişliği.
const QUEUE_WIDTH: f32 = 280.0;
/// Soldaki listede adıyla gösterilen en fazla bekleyen işlem (gerisi "… ve N işlem daha").
const QUEUE_LIMIT: usize = 60;

/// Kategorisiz ekranı. `shown`, `state`'in sakladığı önizleme: burada HESAPLANMAZ, yalnızca çizilir.
pub fn screen<'a>(
    data: &'a InboxData,
    state: &'a InboxState,
    rules: &'a RuleSet,
    shown: Option<&'a RulePreview>,
    writing: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let queue = inbox::queue(data, state);
    let center: Element<'a, Message> = match queue.first() {
        Some(current) => classify(data, state, rules, shown, current, writing, palette),
        None => all_done(state, palette),
    };

    row![
        container(queue_list(&queue, state, palette))
            .width(QUEUE_WIDTH)
            .height(Length::Fill),
        vline(palette.rule),
        scrollable(container(center).padding(Padding {
            top: 0.0,
            right: space::L,
            bottom: space::L,
            left: 0.0,
        }))
        .height(Length::Fill)
        .width(Length::Fill),
    ]
    .spacing(space::XL)
    .height(Length::Fill)
    .into()
}

/// Soldaki liste: bu oturumda bitenler (`✓`), şu anki (`●`) ve bekleyenler (`○`).
fn queue_list<'a>(
    queue: &[&'a Transaction],
    state: &'a InboxState,
    palette: Palette,
) -> Element<'a, Message> {
    let mut list = column![
        text(format!("Sırada {} işlem", queue.len()))
            .font(theme::SANS_SEMIBOLD)
            .size(size::BODY)
            .color(palette.ink),
    ]
    .spacing(space::XS);

    for done in &state.done {
        list = list.push(queue_row(
            "✓",
            done.description.as_str(),
            Some(done.category.name()),
            palette.secondary,
            false,
            palette,
        ));
    }
    for (index, transaction) in queue.iter().take(QUEUE_LIMIT).enumerate() {
        let is_current = index == 0;
        let marker = if is_current { "●" } else { "○" };
        let color = if is_current {
            palette.ink
        } else {
            palette.secondary
        };
        list = list.push(queue_row(
            marker,
            transaction.description.as_str(),
            None,
            color,
            is_current,
            palette,
        ));
    }
    if let Some(rest) = queue
        .len()
        .checked_sub(QUEUE_LIMIT)
        .filter(|rest| *rest > 0)
    {
        list = list.push(
            text(format!("… ve {rest} işlem daha"))
                .size(size::SMALL)
                .color(palette.tertiary),
        );
    }

    scrollable(list.padding(Padding::ZERO.right(space::M)))
        .height(Length::Fill)
        .into()
}

fn queue_row<'a>(
    marker: &'static str,
    description: &'a str,
    category: Option<&'a str>,
    color: iced::Color,
    current: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let mut line = row![
        text(marker).size(size::SMALL).color(color).width(14),
        text(description)
            .font(theme::MONO)
            .size(size::SMALL)
            .color(color)
            .wrapping(text::Wrapping::None)
            .width(Length::Fill),
    ]
    .spacing(space::XS)
    .align_y(Alignment::Center);
    if let Some(category) = category {
        line = line.push(text(category).size(size::LABEL).color(palette.tertiary));
    }
    let background = if current {
        palette.selected
    } else {
        palette.background
    };
    container(line.clip(true))
        .padding(Padding::from([4.0, 6.0]))
        .width(Length::Fill)
        .style(theme::fill(background))
        .into()
}

/// Ortadaki alan: işlem, kategori düğmeleri, kural paneli ve düğmeler.
fn classify<'a>(
    data: &'a InboxData,
    state: &'a InboxState,
    rules: &'a RuleSet,
    shown: Option<&'a RulePreview>,
    current: &'a Transaction,
    writing: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let amount = format::amount(current.amount, Sign::NegativeOnly, true);
    let mut content = column![
        text(format!("Kategorisiz · {}", format::long_date(current.date)))
            .size(size::SMALL)
            .color(palette.secondary),
        text(current.description.as_str())
            .font(theme::MONO)
            .size(size::SCREEN)
            .color(palette.ink),
        rich_text([
            span(amount.main).color(palette.ink),
            span(amount.cents).color(palette.tertiary),
        ])
        .font(theme::MONO_MEDIUM)
        .size(size::FIGURE_M)
        .on_link_click(never),
        hline(palette.hairline),
        text("Kategori seç")
            .font(theme::SANS_MEDIUM)
            .size(size::SMALL)
            .color(palette.secondary),
        category_buttons(data, state, rules, palette),
    ]
    .spacing(space::S);

    if let Some(text_value) = &state.new_category {
        content = content.push(new_category_box(text_value, palette));
    }
    if let Some(choice) = &state.choice {
        content = content.push(rule_panel(choice, shown, palette));
    }

    let can_save = !writing && inbox::can_save(state, shown);
    let save_label = if writing {
        "Kaydediliyor…"
    } else {
        "Kaydet ve sonraki   Enter"
    };
    content = content.push(
        row![
            button(text(save_label).size(size::BODY).font(theme::SANS_MEDIUM))
                .padding(Padding::from([8.0, 14.0]))
                .on_press_maybe(can_save.then_some(Message::Inbox(InboxMessage::Save)))
                .style(theme::primary_button(palette)),
            button(text("Şimdilik atla   S").size(size::BODY))
                .padding(Padding::from([8.0, 14.0]))
                .on_press_maybe((!writing).then_some(Message::Inbox(InboxMessage::Skip)))
                .style(theme::secondary_button(palette)),
            Space::new().width(Length::Fill),
            text("Ctrl+Z: geri al · Esc: vazgeç")
                .size(size::LABEL)
                .color(palette.tertiary),
        ]
        .spacing(space::S)
        .align_y(Alignment::Center),
    );

    content.max_width(760).into()
}

/// `1`–`8` kategori düğmeleri ve `9` "Yeni kategori…".
fn category_buttons<'a>(
    data: &'a InboxData,
    state: &'a InboxState,
    rules: &'a RuleSet,
    palette: Palette,
) -> Element<'a, Message> {
    let chosen = state.choice.as_ref().map(|choice| &choice.category);
    let mut buttons = row![].spacing(space::S);
    let options = inbox::options(data, rules, state);
    for (index, category) in options.iter().enumerate() {
        let active = chosen == Some(*category);
        buttons = buttons.push(
            button(
                row![
                    text(format!("{}", index + 1))
                        .font(theme::MONO)
                        .size(size::SMALL)
                        .color(if active {
                            palette.background
                        } else {
                            palette.tertiary
                        }),
                    text(category.name()).size(size::BODY),
                ]
                .spacing(space::S),
            )
            .padding(Padding::from([6.0, 10.0]))
            .on_press(Message::Inbox(InboxMessage::ChooseOption(index)))
            .style(theme::chip(palette, active)),
        );
    }
    // Seçilen kategori listede yoksa (yeni kategori) o da etkin olarak gösterilir.
    if let Some(category) = chosen
        && !options.contains(&category)
    {
        buttons = buttons.push(
            button(text(category.name()).size(size::BODY))
                .padding(Padding::from([6.0, 10.0]))
                .style(theme::chip(palette, true)),
        );
    }
    buttons = buttons.push(
        button(
            row![
                text("9")
                    .font(theme::MONO)
                    .size(size::SMALL)
                    .color(palette.tertiary),
                text("Yeni kategori…").size(size::BODY),
            ]
            .spacing(space::S),
        )
        .padding(Padding::from([6.0, 10.0]))
        .on_press(Message::Inbox(InboxMessage::StartNewCategory))
        .style(theme::chip(palette, state.new_category.is_some())),
    );
    buttons.wrap().vertical_spacing(space::S).into()
}

fn new_category_box<'a>(value: &'a str, palette: Palette) -> Element<'a, Message> {
    let error = inbox::new_category_error(value).filter(|_| !value.is_empty());
    let mut column = column![
        text_input("Kategori adı, ör. Evcil hayvan", value)
            .id(NEW_CATEGORY_ID)
            .on_input(|text| Message::Inbox(InboxMessage::NewCategoryChanged(text)))
            .on_submit(Message::Inbox(InboxMessage::SubmitNewCategory))
            .padding(Padding::from([7.0, 10.0]))
            .size(size::BODY)
            .width(320)
            .style(theme::input(palette, error.is_some())),
    ]
    .spacing(space::XS);
    column = match error {
        Some(error) => column.push(text(error).size(size::SMALL).color(palette.danger)),
        None => column.push(
            text("Enter: seç · Esc: vazgeç")
                .size(size::LABEL)
                .color(palette.tertiary),
        ),
    };
    column.into()
}

/// Kural paneli: kural ekle düğmesi, eşleşme türü, kalıp, canlı önizleme ve TOML bloğu.
fn rule_panel<'a>(
    choice: &'a Choice,
    shown: Option<&'a RulePreview>,
    palette: Palette,
) -> Element<'a, Message> {
    let toggle = checkbox(choice.add_rule)
        .label("Benzer işlemler için kural ekle")
        .on_toggle(|_| Message::Inbox(InboxMessage::ToggleRule))
        .size(16)
        .text_size(size::BODY)
        .style(theme::check(palette));

    let mut panel = column![toggle].spacing(space::M);
    if !choice.add_rule {
        panel = panel.push(
            text(format!(
                "Yalnızca bu işlem “{}” olarak kaydedilir; kural dosyasına dokunulmaz.",
                choice.category
            ))
            .size(size::SMALL)
            .color(palette.secondary),
        );
        return framed(panel, palette);
    }

    let invalid = matches!(shown, Some(RulePreview::Invalid(_)));

    let kind_chip = |label: &'static str, kind: MatchKind| {
        button(text(label).size(size::SMALL).font(theme::SANS_MEDIUM))
            .padding(Padding::from([4.0, 10.0]))
            .on_press(Message::Inbox(InboxMessage::SetKind(kind)))
            .style(theme::chip(palette, choice.kind == kind))
    };
    panel = panel.push(
        row![
            kind_chip("İçeriyor", MatchKind::Contains),
            kind_chip("İle başlıyor", MatchKind::StartsWith),
            kind_chip("Düzenli ifade", MatchKind::Regex),
            text_input("kalıp", &choice.pattern)
                .id(PATTERN_ID)
                .on_input(|text| Message::Inbox(InboxMessage::PatternChanged(text)))
                .on_submit(Message::Inbox(InboxMessage::Save))
                .padding(Padding::from([6.0, 10.0]))
                .size(size::BODY)
                .font(theme::MONO)
                .width(Length::Fill)
                .style(theme::input(palette, invalid)),
        ]
        .spacing(space::S)
        .align_y(Alignment::Center),
    );
    if choice.kind == MatchKind::Regex {
        panel = panel.push(
            text("Düzenli ifade, küçük harfe çevrilmiş ve Türkçe harfleri sadeleştirilmiş açıklamaya uygulanır (MİGROS → migros).")
                .size(size::LABEL)
                .color(palette.tertiary),
        );
    }

    match shown {
        // Kural açıkken `state` önizlemeyi her zaman hesaplar; `None` yalnızca veri yokken olur.
        None => {}
        Some(RulePreview::Invalid(reason)) => {
            panel = panel.push(
                text(reason.as_str())
                    .size(size::SMALL)
                    .color(palette.danger),
            );
        }
        Some(RulePreview::Ready {
            toml,
            assignments,
            examples,
            conflicts,
            matches_current,
        }) => {
            if !matches_current {
                panel = panel.push(warning(
                    "Bu kalıp şu anki işlemin kendisine uymuyor. İşlem yine de seçtiğin kategoriye kaydedilir.".to_string(),
                    palette,
                ));
            }
            let headline = if assignments.is_empty() {
                "Bu kural başka kategorisiz işlem yakalamıyor.".to_string()
            } else {
                format!(
                    "Kaydedince {} kategorisiz işlem daha kategori alacak:",
                    assignments.len()
                )
            };
            panel = panel.push(
                text(headline)
                    .font(theme::SANS_MEDIUM)
                    .size(size::BODY)
                    .color(palette.ink),
            );
            let mut lines = column![].spacing(2);
            for example in examples {
                lines = lines.push(
                    row![
                        text(format::short_date(example.date))
                            .font(theme::MONO)
                            .size(size::SMALL)
                            .color(palette.tertiary)
                            .width(56),
                        text(example.description.as_str())
                            .font(theme::MONO)
                            .size(size::SMALL)
                            .color(palette.ink)
                            .width(Length::Fill),
                        text(format!("→ {}", example.category))
                            .size(size::SMALL)
                            .color(palette.secondary),
                    ]
                    .spacing(space::S),
                );
            }
            let rest = assignments.len().saturating_sub(examples.len());
            if rest > 0 {
                lines = lines.push(
                    text(format!("… ve {rest} işlem daha"))
                        .size(size::SMALL)
                        .color(palette.tertiary),
                );
            }
            panel = panel.push(lines);
            if *conflicts > 0 {
                panel = panel.push(warning(
                    format!(
                        "{conflicts} işlem bu kalıba uyuyor ama başka bir kategoride; kural onları değiştirmez (elle atanmış kategori korunur)."
                    ),
                    palette,
                ));
            }
            panel = panel.push(
                column![
                    text("kurallar.toml dosyasının sonuna eklenecek")
                        .size(size::LABEL)
                        .color(palette.tertiary),
                    container(
                        text(toml.as_str())
                            .font(theme::MONO)
                            .size(size::SMALL)
                            .color(palette.ink)
                    )
                    .padding(space::S)
                    .width(Length::Fill)
                    .style(theme::fill(palette.background)),
                ]
                .spacing(space::XS),
            );
        }
    }
    framed(panel, palette)
}

fn warning<'a>(content: String, palette: Palette) -> Element<'a, Message> {
    container(text(content).size(size::SMALL).color(palette.warning))
        .padding(Padding::from([6.0, 10.0]))
        .width(Length::Fill)
        .style(theme::fill(palette.warning_background))
        .into()
}

fn framed<'a>(
    content: iced::widget::Column<'a, Message>,
    palette: Palette,
) -> Element<'a, Message> {
    container(content)
        .padding(space::L)
        .width(Length::Fill)
        .style(theme::panel(palette))
        .into()
}

/// Sıra boş: "kategorisiz işlem kalmadı" ve oturum özeti.
fn all_done<'a>(state: &'a InboxState, palette: Palette) -> Element<'a, Message> {
    let rules_added = state
        .done
        .iter()
        .filter(|done| done.by_rule.is_some())
        .count();
    let by_rule: usize = state.done.iter().filter_map(|done| done.by_rule).sum();
    let summary = if state.done.is_empty() {
        "Bütün işlemlerin bir kategorisi var.".to_string()
    } else {
        format!(
            "Bu oturumda {} işlemi sen sınıflandırdın; eklenen {} kural {} işlemi daha yakaladı.",
            state.done.len(),
            rules_added,
            by_rule
        )
    };
    column![
        text("Kategorisiz işlem kalmadı.")
            .font(theme::SANS_SEMIBOLD)
            .size(size::SCREEN)
            .color(palette.ink),
        text(summary).size(size::BODY).color(palette.secondary),
        button(text("Özete dön").size(size::BODY))
            .padding(Padding::from([8.0, 14.0]))
            .on_press(Message::Navigate(Screen::Summary))
            .style(theme::secondary_button(palette)),
    ]
    .spacing(space::M)
    .into()
}
