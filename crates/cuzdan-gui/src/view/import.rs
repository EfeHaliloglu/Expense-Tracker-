//! İçe aktar ekranının görünümü: dosya seçme alanı, önizleme ve sonuç (üç adım).
//!
//! `view` modülünün alt modülü. Mantık `crate::import`'ta; burada yalnızca durumdan widget ağacı
//! kurulur. Veri hazır olmasa da (boş veritabanı, ilk açılış) çalışır. Tasarım: EKRANLAR.md §4.

use super::{ICONS, hline, vline};

use iced::widget::{Space, button, column, container, pick_list, rich_text, row, span, svg, text};
use iced::{Alignment, Element, Length, Padding, never};

use cuzdan_core::currency::Currency;
use cuzdan_import::registry::FormatRegistry;

use crate::format::{self, Sign};
use crate::import::{
    Failure, Finished, ImportMessage, ImportPreview, ImportRequest, ImportState, MAX_FILE_BYTES,
    Remedy, Stage, file_size,
};
use crate::rates::RatesJob;
use crate::state::{Message, Screen};
use crate::theme::{self, Palette, size, space};

/// Önizleme tablosunda gösterilen en fazla satır (gerisi "… ve N işlem daha").
const PREVIEW_ROWS: usize = 50;
/// Adıyla gösterilen en fazla hatalı satır.
const ERROR_ROWS: usize = 20;

const STATUS_WIDTH: f32 = 92.0;
const DATE_WIDTH: f32 = 64.0;
const CATEGORY_WIDTH: f32 = 140.0;
const AMOUNT_WIDTH: f32 = 112.0;

/// İçe aktar ekranı.
pub fn screen<'a>(
    state: &'a ImportState,
    formats: &'a FormatRegistry,
    rates: RatesJob,
    writing: bool,
    palette: Palette,
) -> Element<'a, Message> {
    match &state.stage {
        Stage::Choose => choose(state, None, formats, rates, palette),
        Stage::Failed { request, failure } => {
            choose(state, Some((request, failure)), formats, rates, palette)
        }
        Stage::Reading(request) => reading(request, palette),
        Stage::Preview(preview) => preview_step(preview, formats, false, writing, palette),
        Stage::Saving(preview) => preview_step(preview, formats, true, writing, palette),
        Stage::Done(finished) => done(finished, state, palette),
    }
}

fn import(message: ImportMessage) -> Message {
    Message::Import(message)
}

/// Üstteki adım göstergesi: `1 Dosya — 2 Önizleme — 3 Bitti`.
fn steps<'a>(current: usize, palette: Palette) -> Element<'a, Message> {
    let step = |number: usize, title: &'static str| {
        let color = match number.cmp(&current) {
            std::cmp::Ordering::Less => palette.secondary,
            std::cmp::Ordering::Equal => palette.ink,
            std::cmp::Ordering::Greater => palette.tertiary,
        };
        row![
            text(number.to_string())
                .font(theme::MONO_MEDIUM)
                .size(size::SMALL)
                .color(color),
            text(title)
                .font(if number == current {
                    theme::SANS_SEMIBOLD
                } else {
                    theme::SANS
                })
                .size(size::BODY)
                .color(color),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
    };
    let dash = || text("—").size(size::BODY).color(palette.tertiary);
    row![
        step(1, "Dosya"),
        dash(),
        step(2, "Önizleme"),
        dash(),
        step(3, "Bitti"),
    ]
    .spacing(space::M)
    .align_y(Alignment::Center)
    .into()
}

// --- Adım 1: Dosya --------------------------------------------------------------------------

fn choose<'a>(
    state: &'a ImportState,
    failed: Option<(&'a ImportRequest, &'a Failure)>,
    formats: &'a FormatRegistry,
    rates: RatesJob,
    palette: Palette,
) -> Element<'a, Message> {
    let mut page = column![steps(1, palette)].spacing(space::XL);
    if let Some((request, failure)) = failed {
        page = page.push(failure_box(request, failure, formats, rates, palette));
    }
    page = page.push(drop_zone(state.hovering, palette));
    page = page.push(known_formats(formats, palette));
    if !state.recent.is_empty() {
        page = page.push(recent(&state.recent, palette));
    }
    page.max_width(980).into()
}

/// Sürükle-bırak alanı ve "Dosya seç…" düğmesi. Dosya sürüklenirken vurgulanır.
fn drop_zone<'a>(hovering: bool, palette: Palette) -> Element<'a, Message> {
    let icon_color = if hovering {
        palette.accent
    } else {
        palette.secondary
    };
    let icon = svg(ICONS[Screen::Import.number() - 1].clone())
        .width(28)
        .height(28)
        .style(move |_theme, _status| svg::Style {
            color: Some(icon_color),
        });
    let title = if hovering {
        "Bırak, okuyalım"
    } else {
        "Ekstreyi buraya sürükleyip bırak"
    };
    let content = column![
        icon,
        text(title)
            .font(theme::SANS_SEMIBOLD)
            .size(size::EMPHASIS)
            .color(palette.ink),
        text("ya da").size(size::SMALL).color(palette.secondary),
        button(
            row![
                text("Dosya seç…").font(theme::SANS_MEDIUM).size(size::BODY),
                text("Ctrl+O")
                    .font(theme::MONO)
                    .size(size::LABEL)
                    .color(palette.on_accent),
            ]
            .spacing(space::M)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([8.0, 16.0]))
        .on_press(import(ImportMessage::PickFile))
        .style(theme::primary_button(palette)),
        text(format!(
            "CSV ya da Excel (.xlsx, .xls), en fazla {}. Dosya okunup önizlenir; onaylamadan hiçbir \
             şey kaydedilmez.",
            file_size(MAX_FILE_BYTES)
        ))
        .size(size::SMALL)
        .color(palette.secondary),
    ]
    .spacing(space::M)
    .align_x(Alignment::Center);

    container(content)
        .width(Length::Fill)
        .padding(Padding::from([36.0, space::XL]))
        .align_x(Alignment::Center)
        .style(theme::drop_zone(palette, hovering))
        .into()
}

/// Okuma hatası ve önerilen çözüm (biçim listesi ya da kur güncellemesi).
fn failure_box<'a>(
    request: &'a ImportRequest,
    failure: &'a Failure,
    formats: &'a FormatRegistry,
    rates: RatesJob,
    palette: Palette,
) -> Element<'a, Message> {
    let mut content = column![
        text(format!("“{}” okunamadı", request.file_name()))
            .font(theme::SANS_SEMIBOLD)
            .size(size::BODY),
        text(failure.message.as_str()).size(size::BODY),
    ]
    .spacing(space::S);

    match failure.remedy {
        Remedy::None => {}
        Remedy::ChooseFormat => {
            content = content.push(
                row![
                    text("Biçim").size(size::BODY),
                    format_picker(formats, request.format.as_deref()),
                ]
                .spacing(space::M)
                .align_y(Alignment::Center),
            );
        }
        Remedy::UpdateRates => {
            content = content.push(rates_button(rates, palette));
        }
    }

    container(content)
        .padding(Padding::from([space::M, space::L]))
        .width(Length::Fill)
        .style(theme::notice(palette, true))
        .into()
}

/// Biçim seçme listesi. Seçilince aynı dosya o biçimle yeniden okunur.
fn format_picker<'a>(formats: &'a FormatRegistry, selected: Option<&str>) -> Element<'a, Message> {
    // [OGREN] `pick_list` seçenekleri SAHİPLİ bir `Vec<String>` olarak alabilir (`Borrow<[T]>`):
    // `formats.names()` ödünç `&str`'ler verir, ama seçilen değer mesajın içinde arka plana
    // gidecek ve `'static` olmalı. Kopya birkaç kısa ad; her çizimde yapılması sorun değil.
    let names: Vec<String> = formats.names().into_iter().map(str::to_string).collect();
    pick_list(names, selected.map(str::to_string), |name| {
        import(ImportMessage::ChooseFormat(name))
    })
    .placeholder("Biçim seç…")
    .text_size(size::BODY)
    .padding(Padding::from([5.0, 10.0]))
    .into()
}

/// "Kurları güncelle" düğmesi ya da süren güncellemenin durumu ve "İptal".
fn rates_button<'a>(rates: RatesJob, palette: Palette) -> Element<'a, Message> {
    match rates {
        RatesJob::Idle => button(
            text("Kurları güncelle")
                .font(theme::SANS_MEDIUM)
                .size(size::BODY),
        )
        .padding(Padding::from([6.0, 14.0]))
        .on_press(Message::UpdateRates)
        .style(theme::secondary_button(palette))
        .into(),
        RatesJob::Running { seconds } => row![
            text(format!("Kurlar güncelleniyor… {seconds} sn")).size(size::BODY),
            button(text("İptal").size(size::BODY))
                .padding(Padding::from([6.0, 14.0]))
                .on_press(Message::CancelRates)
                .style(theme::secondary_button(palette)),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center)
        .into(),
    }
}

/// Tanımlı biçimlerin listesi: hangi dosyaların tanınacağını önceden gösterir.
fn known_formats<'a>(formats: &'a FormatRegistry, palette: Palette) -> Element<'a, Message> {
    let infos = formats.infos();
    let mut list = column![section_title("Tanımlı biçimler", palette)].spacing(space::S);
    if infos.is_empty() {
        list = list.push(
            text("Hiç biçim tanımlı değil: config/bicimler.toml bulunamadı.")
                .size(size::BODY)
                .color(palette.secondary),
        );
    }
    for info in infos {
        list = list.push(
            row![
                text(info.name)
                    .font(theme::MONO)
                    .size(size::SMALL)
                    .color(palette.ink)
                    .width(180),
                text(info.description)
                    .size(size::SMALL)
                    .color(palette.secondary)
                    .width(Length::Fill),
            ]
            .spacing(space::M),
        );
    }
    list.into()
}

/// Bu oturumda biten içe aktarmalar.
fn recent<'a>(finished: &'a [Finished], palette: Palette) -> Element<'a, Message> {
    let mut list =
        column![section_title("Bu oturumda içe aktarılanlar", palette)].spacing(space::S);
    for item in finished {
        list = list.push(
            row![
                text(item.file_name.as_str())
                    .font(theme::MONO)
                    .size(size::SMALL)
                    .color(palette.ink)
                    .width(Length::Fill),
                text(format!(
                    "{} yeni · {} zaten kayıtlı",
                    item.saved.inserted, item.saved.skipped
                ))
                .size(size::SMALL)
                .color(palette.secondary),
            ]
            .spacing(space::M),
        );
    }
    list.into()
}

fn section_title<'a>(title: &'static str, palette: Palette) -> Element<'a, Message> {
    column![
        text(title)
            .font(theme::SANS_SEMIBOLD)
            .size(size::BODY)
            .color(palette.ink),
        hline(palette.rule),
    ]
    .spacing(6)
    .into()
}

/// Dosya arka planda okunurken.
fn reading<'a>(request: &'a ImportRequest, palette: Palette) -> Element<'a, Message> {
    column![
        steps(2, palette),
        text(format!("“{}” okunuyor…", request.file_name()))
            .font(theme::SANS_SEMIBOLD)
            .size(size::EMPHASIS)
            .color(palette.ink),
        button(text("Vazgeç").size(size::BODY))
            .padding(Padding::from([6.0, 14.0]))
            .on_press(import(ImportMessage::Cancel))
            .style(theme::secondary_button(palette)),
    ]
    .spacing(space::XL)
    .into()
}

// --- Adım 2: Önizleme -----------------------------------------------------------------------

fn preview_step<'a>(
    preview: &'a ImportPreview,
    formats: &'a FormatRegistry,
    saving: bool,
    writing: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let counts = preview.counts();

    let how = if preview.detected {
        "otomatik algılandı"
    } else {
        "elle seçildi"
    };
    let file = column![
        row![
            text(preview.request.file_name())
                .font(theme::SANS_SEMIBOLD)
                .size(size::EMPHASIS)
                .color(palette.ink),
            text(file_size(preview.size))
                .font(theme::MONO)
                .size(size::SMALL)
                .color(palette.secondary),
            Space::new().width(Length::Fill),
            text(format!("Biçim ({how})"))
                .size(size::SMALL)
                .color(palette.secondary),
            format_picker(formats, Some(preview.format.as_str())),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center),
        text(preview.format_detail.as_str())
            .size(size::SMALL)
            .color(palette.secondary),
    ]
    .spacing(space::XS);

    let mut page = column![steps(2, palette), file, strip(counts, palette)].spacing(space::XL);

    if preview.currency != Currency::Try {
        page = page.push(
            text(format!(
                "Ekstre {} cinsinden: tutarlar her işlemin günündeki kurla TL'ye çevrildi.",
                preview.currency
            ))
            .size(size::SMALL)
            .color(palette.secondary),
        );
    }
    if !preview.errors.is_empty() {
        page = page.push(row_errors(preview, palette));
    }
    page = page.push(rows_table(preview, palette));

    let can_save = counts.new > 0 && !saving && !writing;
    let save_label = if saving {
        "Kaydediliyor…".to_string()
    } else {
        format!("{} işlemi kaydet", counts.new)
    };
    let mut actions = row![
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
        .on_press_maybe(can_save.then_some(import(ImportMessage::Confirm)))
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
        .on_press_maybe((!saving).then_some(import(ImportMessage::Cancel)))
        .style(theme::secondary_button(palette)),
    ]
    .spacing(space::M)
    .align_y(Alignment::Center);
    if counts.new == 0 {
        actions = actions.push(
            text("Bu dosyadaki işlemlerin hepsi zaten kayıtlı.")
                .size(size::BODY)
                .color(palette.secondary),
        );
    } else {
        actions = actions.push(
            text("Vazgeçersen veritabanı değişmez.")
                .size(size::SMALL)
                .color(palette.secondary),
        );
    }
    page.push(actions).into()
}

/// Özet şeridi: kaydedilecek, zaten kayıtlı, hatalı satır, kategorisiz kalacak.
fn strip<'a>(counts: crate::import::PreviewCounts, palette: Palette) -> Element<'a, Message> {
    let cell = |label: &'static str, value: usize, color: iced::Color| -> Element<'a, Message> {
        container(
            column![
                text(label).size(size::SMALL).color(palette.secondary),
                text(value.to_string())
                    .font(theme::MONO)
                    .size(size::FIGURE_M)
                    .color(color),
            ]
            .spacing(6),
        )
        .padding(Padding::from([space::M, space::L]))
        .width(Length::FillPortion(1))
        .into()
    };
    let quiet = |value: usize, color: iced::Color| {
        if value == 0 { palette.tertiary } else { color }
    };
    column![
        hline(palette.ink),
        row![
            cell("Kaydedilecek", counts.new, palette.ink),
            vline(palette.hairline),
            cell(
                "Zaten kayıtlı",
                counts.already_saved,
                quiet(counts.already_saved, palette.secondary)
            ),
            vline(palette.hairline),
            cell(
                "Hatalı satır",
                counts.errors,
                quiet(counts.errors, palette.danger)
            ),
            vline(palette.hairline),
            cell(
                "Kategorisiz kalacak",
                counts.uncategorized,
                quiet(counts.uncategorized, palette.warning)
            ),
        ]
        .height(76),
        hline(palette.rule),
    ]
    .into()
}

/// Okunamayan satırlar: satır numarası ve Türkçe nedeni.
fn row_errors<'a>(preview: &'a ImportPreview, palette: Palette) -> Element<'a, Message> {
    let mut list = column![section_title("Okunamayan satırlar", palette)].spacing(space::S);
    for error in preview.errors.iter().take(ERROR_ROWS) {
        list = list.push(
            row![
                text(format!("Satır {}", error.line))
                    .font(theme::MONO)
                    .size(size::SMALL)
                    .color(palette.danger)
                    .width(84),
                text(error.kind.to_string())
                    .size(size::SMALL)
                    .color(palette.ink)
                    .width(Length::Fill),
            ]
            .spacing(space::M),
        );
    }
    if let Some(rest) = preview
        .errors
        .len()
        .checked_sub(ERROR_ROWS)
        .filter(|rest| *rest > 0)
    {
        list = list.push(
            text(format!("… ve {rest} satır daha"))
                .size(size::SMALL)
                .color(palette.tertiary),
        );
    }
    list.push(
        text("Bu satırlar kaydedilmez; dosyayı düzeltip yeniden içe aktarabilirsin.")
            .size(size::SMALL)
            .color(palette.secondary),
    )
    .into()
}

/// İlk satırlar tablosu, durum sütunuyla.
fn rows_table<'a>(preview: &'a ImportPreview, palette: Palette) -> Element<'a, Message> {
    let header_cell = |label: &'static str, width: Length, align: Alignment| {
        text(label)
            .size(size::SMALL)
            .font(theme::SANS_MEDIUM)
            .color(palette.secondary)
            .width(width)
            .align_x(align)
    };
    let mut table = column![
        row![
            header_cell("Durum", Length::Fixed(STATUS_WIDTH), Alignment::Start),
            header_cell("Tarih", Length::Fixed(DATE_WIDTH), Alignment::Start),
            header_cell("Açıklama", Length::Fill, Alignment::Start),
            header_cell("Kategori", Length::Fixed(CATEGORY_WIDTH), Alignment::Start),
            header_cell("Tutar", Length::Fixed(AMOUNT_WIDTH), Alignment::End),
        ]
        .spacing(space::M)
        .padding(Padding::from([space::S, space::S])),
        hline(palette.ink),
    ];

    for (transaction, saved) in preview.rows().take(PREVIEW_ROWS) {
        let (status, status_color) = if saved {
            ("Zaten kayıtlı", palette.tertiary)
        } else {
            ("Yeni", palette.accent)
        };
        let ink = if saved {
            palette.secondary
        } else {
            palette.ink
        };
        let category: Element<'a, Message> = match &transaction.category {
            Some(category) => text(category.name())
                .size(size::SMALL)
                .color(palette.secondary)
                .into(),
            None => text("Kategorisiz")
                .size(size::SMALL)
                .font(theme::SANS_MEDIUM)
                .color(if saved {
                    palette.tertiary
                } else {
                    palette.warning
                })
                .into(),
        };
        let amount = format::amount(transaction.amount, Sign::NegativeOnly, false);
        let amount_color = if saved {
            palette.secondary
        } else if transaction.amount.is_negative() {
            palette.ink
        } else {
            palette.income
        };
        table = table.push(
            column![
                row![
                    text(status)
                        .size(size::SMALL)
                        .font(theme::SANS_MEDIUM)
                        .color(status_color)
                        .width(STATUS_WIDTH),
                    text(format::short_date(transaction.date))
                        .font(theme::MONO)
                        .size(size::SMALL)
                        .color(palette.secondary)
                        .width(DATE_WIDTH),
                    text(transaction.description.as_str())
                        .font(theme::MONO)
                        .size(size::BODY)
                        .color(ink)
                        .wrapping(text::Wrapping::None)
                        .width(Length::Fill),
                    container(category).width(CATEGORY_WIDTH).clip(true),
                    rich_text([
                        span(amount.main).color(amount_color),
                        span(amount.cents).color(palette.tertiary),
                    ])
                    .font(theme::MONO)
                    .size(size::BODY)
                    .width(AMOUNT_WIDTH)
                    .align_x(Alignment::End)
                    .on_link_click(never),
                ]
                .spacing(space::M)
                .padding(Padding::from([7.0, space::S]))
                .align_y(Alignment::Center)
                .clip(true),
                hline(palette.hairline),
            ]
            .width(Length::Fill),
        );
    }
    if let Some(rest) = preview
        .transactions
        .len()
        .checked_sub(PREVIEW_ROWS)
        .filter(|rest| *rest > 0)
    {
        table = table.push(
            container(
                text(format!("… ve {rest} işlem daha (hepsi kaydedilir)"))
                    .size(size::SMALL)
                    .color(palette.tertiary),
            )
            .padding(Padding::from([space::S, space::S])),
        );
    }
    table.into()
}

// --- Adım 3: Bitti --------------------------------------------------------------------------

fn done<'a>(
    finished: &'a Finished,
    state: &'a ImportState,
    palette: Palette,
) -> Element<'a, Message> {
    let mut details = Vec::new();
    if finished.saved.skipped > 0 {
        details.push(format!("{} işlem zaten kayıtlıydı", finished.saved.skipped));
    }
    if finished.errors > 0 {
        details.push(format!("{} satır okunamadı", finished.errors));
    }
    if finished.uncategorized > 0 {
        details.push(format!(
            "{} işlem kategorisiz kaldı",
            finished.uncategorized
        ));
    }
    let detail = if details.is_empty() {
        "Hepsi kurallarla kategori aldı.".to_string()
    } else {
        format!("{}.", details.join(" · "))
    };

    let secondary = |label: &'static str, message: Message| {
        button(text(label).size(size::BODY))
            .padding(Padding::from([8.0, 16.0]))
            .on_press(message)
            .style(theme::secondary_button(palette))
    };
    let mut actions = row![].spacing(space::M);
    if finished.uncategorized > 0 {
        actions = actions.push(
            button(
                text("Kategorisiz işlemleri sınıflandır")
                    .font(theme::SANS_MEDIUM)
                    .size(size::BODY),
            )
            .padding(Padding::from([8.0, 16.0]))
            .on_press(Message::Navigate(Screen::Uncategorized))
            .style(theme::primary_button(palette)),
        );
    }
    actions = actions
        .push(secondary("Özete git", Message::Navigate(Screen::Summary)))
        .push(secondary("Başka dosya", import(ImportMessage::Again)));

    column![
        steps(3, palette),
        column![
            text(format!(
                "“{}”: {} işlem kaydedildi.",
                finished.file_name, finished.saved.inserted
            ))
            .font(theme::SANS_SEMIBOLD)
            .size(size::SCREEN)
            .color(palette.ink),
            text(detail).size(size::BODY).color(palette.secondary),
        ]
        .spacing(space::S),
        actions,
        recent(&state.recent, palette),
    ]
    .spacing(space::XL)
    .max_width(980)
    .into()
}
