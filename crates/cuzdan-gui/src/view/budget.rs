//! Bütçe ekranının görünümü: özet şeridi, limit tablosu ve düzenleme kutuları.
//!
//! `view` modülünün alt modülü. Mantık `crate::budget`'ta (satırlar, özet, kutuların denetimi);
//! burada yalnızca widget ağacı kurulur. Tasarım: EKRANLAR.md §5.

use std::path::Path;

use super::{hline, vline};

use iced::widget::{
    Space, button, canvas, column, container, rich_text, row, span, text, text_input,
};
use iced::{Alignment, Color, Element, Length, Padding, never};

use cuzdan_core::budget::{BudgetLevel, BudgetStatus, Projection};
use cuzdan_core::money::Money;
use cuzdan_core::rules::RuleSet;

use crate::budget::{self, BudgetMessage, BudgetRow, BudgetState, BudgetSummary, InputCheck};
use crate::chart::Fraction;
use crate::data::Snapshot;
use crate::format::{self, AmountText, Sign};
use crate::plot::Gauge;
use crate::state::Message;
use crate::theme::{self, Palette, size, space};

const LIMIT_WIDTH: f32 = 136.0;
const SPENT_WIDTH: f32 = 112.0;
const PROJECTION_WIDTH: f32 = 168.0;

fn message(message: BudgetMessage) -> Message {
    Message::Budget(message)
}

/// Bütçe ekranı.
pub fn screen<'a>(
    snapshot: &'a Snapshot,
    rules: &'a RuleSet,
    edit: &'a BudgetState,
    budget_path: &'a Path,
    palette: Palette,
) -> Element<'a, Message> {
    let rows = budget::rows(snapshot, rules);
    let summary = budget::summary(&snapshot.budget);
    let elapsed = snapshot.spending.elapsed();

    let mut page = column![strip(summary, palette)].spacing(space::XL);
    page = page.push(actions(edit, budget_path, palette));

    if rows.is_empty() {
        page = page.push(
            text("Henüz kategori yok: işlem içe aktarıp kategorilere ayırınca burada görünür.")
                .size(size::BODY)
                .color(palette.secondary),
        );
        return page.into();
    }

    let mut table = column![header(palette), hline(palette.ink)];
    for (index, row) in rows.iter().enumerate() {
        let input = edit
            .inputs
            .as_ref()
            .and_then(|inputs| inputs.get(index))
            .map(|input| (index, input.text.as_str(), input.check()));
        table = table.push(table_row(index, row, input, edit.saving, elapsed, palette));
    }
    page.push(table).into()
}

// --- Özet şeridi -------------------------------------------------------------------------------

fn strip<'a>(summary: BudgetSummary, palette: Palette) -> Element<'a, Message> {
    // `Sign::None`: aşım, etiketiyle ("Limit aşımı") söylenir; "−345,90" ile birlikte çift
    // olumsuzluk olurdu.
    let money_cell = |label: &'static str, amount: Money, color: Color| -> Element<'a, Message> {
        let text_parts = format::amount(amount, Sign::None, true);
        cell(label, figure(text_parts, color, palette), palette)
    };
    let remaining = summary.limit - summary.spent;
    let remaining_color = if remaining.is_negative() {
        palette.danger
    } else {
        palette.ink
    };
    let remaining_label = if remaining.is_negative() {
        "Limit aşımı"
    } else {
        "Kalan"
    };

    // Renk tek başına konuşmaz (ILKELER.md, ilke 3): sayıların yanında durum adı da yazılı.
    // İki satır: dar pencerede kendiliğinden bölünmesindense bilerek bölünmüş olsun. Dikkat isteyen
    // durumlar (aşıldı, yakın) üstte.
    let count = |value: usize, color: Color| {
        span(value.to_string()).color(if value > 0 { color } else { palette.tertiary })
    };
    let status = column![
        rich_text([
            count(summary.exceeded, palette.danger),
            span(" aşıldı · ").color(palette.secondary),
            count(summary.warning, palette.warning),
            span(" yakın").color(palette.secondary),
        ])
        .font(theme::MONO)
        .size(size::BODY)
        .on_link_click(never),
        rich_text([
            count(summary.ok, palette.ink),
            span(" yolunda").color(palette.secondary),
        ])
        .font(theme::MONO)
        .size(size::SMALL)
        .on_link_click(never),
    ]
    .spacing(2);

    column![
        hline(palette.ink),
        row![
            money_cell("Limitli kategorilerde harcanan", summary.spent, palette.ink),
            vline(palette.hairline),
            money_cell("Toplam limit", summary.limit, palette.ink),
            vline(palette.hairline),
            money_cell(remaining_label, remaining, remaining_color),
            vline(palette.hairline),
            cell("Durum", status.into(), palette),
        ]
        .height(76),
        hline(palette.rule),
    ]
    .into()
}

fn cell<'a>(
    label: &'static str,
    value: Element<'a, Message>,
    palette: Palette,
) -> Element<'a, Message> {
    container(
        column![
            text(label).size(size::SMALL).color(palette.secondary),
            value
        ]
        .spacing(6),
    )
    .padding(Padding::from([space::M, space::L]))
    .width(Length::FillPortion(1))
    .into()
}

/// Büyük tutar: lira koyu, kuruş ve `₺` soluk (TOKENLAR.md, "Tutar yazımı").
fn figure<'a>(amount: AmountText, color: Color, palette: Palette) -> Element<'a, Message> {
    rich_text([
        span(amount.main).color(color),
        span(amount.cents).color(palette.tertiary),
    ])
    .font(theme::MONO)
    .size(size::FIGURE_M)
    .on_link_click(never)
    .into()
}

// --- Eylemler ----------------------------------------------------------------------------------

fn actions<'a>(
    edit: &'a BudgetState,
    budget_path: &'a Path,
    palette: Palette,
) -> Element<'a, Message> {
    let file_name = budget_path.file_name().map_or_else(
        || budget_path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );

    let Some(_) = &edit.inputs else {
        return row![
            button(
                row![
                    text("Limitleri düzenle")
                        .font(theme::SANS_MEDIUM)
                        .size(size::BODY),
                    text("E")
                        .font(theme::MONO)
                        .size(size::LABEL)
                        .color(palette.tertiary),
                ]
                .spacing(space::M)
                .align_y(Alignment::Center)
            )
            .padding(Padding::from([8.0, 16.0]))
            .on_press(message(BudgetMessage::Edit))
            .style(theme::secondary_button(palette)),
            text(format!(
                "Limitler {file_name} dosyasında; ekrandan düzenlenince yorumları korunur."
            ))
            .size(size::SMALL)
            .color(palette.secondary),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center)
        .into();
    };

    let save_label = if edit.saving {
        "Kaydediliyor…"
    } else {
        "Kaydet"
    };
    row![
        button(
            row![
                text(save_label).font(theme::SANS_MEDIUM).size(size::BODY),
                text("Enter")
                    .font(theme::MONO)
                    .size(size::LABEL)
                    .color(palette.on_accent),
            ]
            .spacing(space::M)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([8.0, 16.0]))
        .on_press_maybe(edit.can_save().then_some(message(BudgetMessage::Save)))
        .style(theme::primary_button(palette)),
        button(
            row![
                text("Vazgeç").size(size::BODY),
                text("Esc")
                    .font(theme::MONO)
                    .size(size::LABEL)
                    .color(palette.tertiary),
            ]
            .spacing(space::M)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([8.0, 16.0]))
        .on_press_maybe((!edit.saving).then_some(message(BudgetMessage::Cancel)))
        .style(theme::secondary_button(palette)),
        text("Boş bırakılan limit kaldırılır. Tutar Türkçe yazılır: 1.250,00")
            .size(size::SMALL)
            .color(palette.secondary),
    ]
    .spacing(space::M)
    .align_y(Alignment::Center)
    .into()
}

// --- Tablo -------------------------------------------------------------------------------------

fn header<'a>(palette: Palette) -> Element<'a, Message> {
    let cell = |label: &'static str, width: Length, align: Alignment| {
        text(label)
            .size(size::SMALL)
            .font(theme::SANS_MEDIUM)
            .color(palette.secondary)
            .width(width)
            .align_x(align)
    };
    row![
        cell("Kategori", Length::FillPortion(2), Alignment::Start),
        cell("Aylık limit", Length::Fixed(LIMIT_WIDTH), Alignment::End),
        cell("Harcanan", Length::Fixed(SPENT_WIDTH), Alignment::End),
        cell("Kullanım", Length::FillPortion(3), Alignment::Start),
        cell(
            "Bu hızla ay sonunda",
            Length::Fixed(PROJECTION_WIDTH),
            Alignment::End
        ),
    ]
    .spacing(space::L)
    .padding(Padding::from([space::S, space::S]))
    .into()
}

/// `index`. satır. `input`: düzenleme sürüyorsa (satır sırası, kutudaki metin, denetim).
fn table_row<'a>(
    index: usize,
    row_data: &BudgetRow<'a>,
    input: Option<(usize, &'a str, InputCheck)>,
    saving: bool,
    elapsed: Option<Fraction>,
    palette: Palette,
) -> Element<'a, Message> {
    let limited = row_data.status.is_some();
    let name_color = if limited {
        palette.ink
    } else {
        palette.secondary
    };
    let spent = format::amount(row_data.spent, Sign::None, false);

    column![
        row![
            text(row_data.category.name())
                .font(theme::SANS_MEDIUM)
                .size(size::BODY)
                .color(name_color)
                .width(Length::FillPortion(2)),
            container(limit_cell(index, row_data.status, input, saving, palette))
                .width(LIMIT_WIDTH)
                .align_x(Alignment::End),
            rich_text([
                span(spent.main).color(palette.ink),
                span(spent.cents).color(palette.tertiary),
            ])
            .font(theme::MONO)
            .size(size::BODY)
            .width(SPENT_WIDTH)
            .align_x(Alignment::End)
            .on_link_click(never),
            container(usage_cell(row_data.status, elapsed, palette)).width(Length::FillPortion(3)),
            container(projection_cell(row_data, palette))
                .width(PROJECTION_WIDTH)
                .align_x(Alignment::End),
        ]
        .spacing(space::L)
        .padding(Padding::from([9.0, space::S]))
        .align_y(Alignment::Center),
        hline(palette.hairline),
    ]
    .into()
}

fn limit_cell<'a>(
    row_index: usize,
    status: Option<&BudgetStatus>,
    input: Option<(usize, &'a str, InputCheck)>,
    saving: bool,
    palette: Palette,
) -> Element<'a, Message> {
    if let Some((index, value, check)) = input {
        let problem = match check {
            InputCheck::Invalid(reason) => Some(reason),
            InputCheck::Unchanged | InputCheck::Changed(_) => None,
        };
        let mut field = text_input("limit yok", value)
            .id(super::budget_limit_id(index))
            .font(theme::MONO)
            .size(size::BODY)
            .padding(Padding::from([5.0, 8.0]))
            .align_x(Alignment::End)
            .style(theme::input(palette, problem.is_some()));
        if !saving {
            field = field
                .on_input(move |text| message(BudgetMessage::Input(index, text)))
                .on_submit(message(BudgetMessage::Save));
        }
        let mut cell = column![field].spacing(2).align_x(Alignment::End);
        if let Some(reason) = problem {
            cell = cell.push(text(reason).size(size::LABEL).color(palette.danger));
        }
        return cell.into();
    }

    match status {
        Some(status) => {
            let limit = format::amount(status.limit, Sign::None, false);
            rich_text([
                span(limit.main).color(palette.ink),
                span(limit.cents).color(palette.tertiary),
            ])
            .font(theme::MONO)
            .size(size::BODY)
            .on_link_click(never)
            .into()
        }
        None => button(text("Limit ekle").size(size::SMALL).color(palette.accent))
            .padding(Padding::from([1.0, 6.0]))
            .on_press(message(BudgetMessage::AddLimit(row_index)))
            .style(theme::nav_button(palette, false))
            .into(),
    }
}

/// Gösterge ve "%92,0 · 238,65 kaldı". Limitsiz satırda yalnızca bir çizgi.
fn usage_cell<'a>(
    status: Option<&BudgetStatus>,
    elapsed: Option<Fraction>,
    palette: Palette,
) -> Element<'a, Message> {
    let Some(status) = status else {
        return text("—").size(size::BODY).color(palette.tertiary).into();
    };
    let (word, color, fill_color) = level_style(status.level, palette);
    let ratio = status.usage().map(format::percent).unwrap_or_default();
    let remaining = status.remaining();
    let left = format::amount(remaining, Sign::None, false);
    let rest = if remaining.is_negative() {
        format!("{}{} aştı", left.main, left.cents)
    } else {
        format!("{}{} kaldı", left.main, left.cents)
    };

    column![
        canvas(Gauge {
            fill: Fraction::of(status.spent, status.limit),
            elapsed,
            fill_color,
            rail_color: palette.hairline,
            marker_color: palette.ink,
        })
        .width(Length::Fill)
        .height(12),
        rich_text([
            span(format!("{ratio} · {word}")).color(color),
            span(format!(" · {rest}")).color(palette.secondary),
        ])
        .font(theme::MONO)
        .size(size::SMALL)
        .on_link_click(never),
    ]
    .spacing(space::XS)
    .into()
}

fn projection_cell<'a>(row_data: &BudgetRow<'a>, palette: Palette) -> Element<'a, Message> {
    match (row_data.status, row_data.projection) {
        (Some(_), Some(Projection { amount, level })) => {
            let text_parts = format::amount(amount, Sign::None, false);
            let (word, color) = match level {
                BudgetLevel::Exceeded => ("aşar", palette.danger),
                BudgetLevel::Warning => ("sınırda", palette.warning),
                BudgetLevel::Ok => ("yolunda", palette.secondary),
            };
            rich_text([
                span(text_parts.main).color(palette.ink),
                span(text_parts.cents).color(palette.tertiary),
                span(format!(" · {word}")).color(color),
            ])
            .font(theme::MONO)
            .size(size::BODY)
            .on_link_click(never)
            .into()
        }
        // Ay bitti: tahmine gerek yok, harcanan zaten ayın sonucu.
        (Some(_), None) => text("ay bitti")
            .size(size::SMALL)
            .color(palette.tertiary)
            .into(),
        (None, _) => Space::new().into(),
    }
}

/// Seviyenin adı, yazı rengi ve gösterge dolgusu (Özet'teki göstergelerle aynı).
fn level_style(level: BudgetLevel, palette: Palette) -> (&'static str, Color, Color) {
    match level {
        BudgetLevel::Exceeded => ("aşıldı", palette.danger, palette.danger),
        BudgetLevel::Warning => ("yakın", palette.warning, palette.warning_fill),
        BudgetLevel::Ok => ("yolunda", palette.secondary, palette.secondary),
    }
}
