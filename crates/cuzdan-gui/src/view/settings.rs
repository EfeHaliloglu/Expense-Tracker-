//! Ayarlar ekranı (M18b): tema, klavye kısayolları, döviz kurları, bildirimler ve dosya yolları.
//!
//! Veriden bağımsızdır: boş veritabanında ve yükleme sürerken de açılır. Ayarların tek yazılan
//! parçası tema (`arayuz.toml`); öteki bölümler bilgi verir ve var olan eylemlere (kur güncelleme,
//! klasör açma) bağlanır.

use std::path::Path;

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

use crate::app::GuiConfig;
use crate::commands::{SHORTCUTS, ShortcutGroup};
use crate::rates::RatesJob;
use crate::settings::{ConfigFile, ThemeChoice};
use crate::state::{Message, State};
use crate::theme::{self, Palette, radius, size, space};

/// Bütün ekran.
pub fn screen<'a>(state: &State, config: &'a GuiConfig, palette: Palette) -> Element<'a, Message> {
    column![
        section("Görünüm", appearance(state, palette), palette),
        section("Klavye kısayolları", shortcuts(palette), palette),
        section("Döviz kurları", rates(state, palette), palette),
        section("Bildirimler", notifications(config, palette), palette),
        section("Dosyalar", files(config, palette), palette),
    ]
    .spacing(space::XXL)
    .max_width(980)
    .into()
}

fn section<'a>(
    title: &'static str,
    content: Element<'a, Message>,
    palette: Palette,
) -> Element<'a, Message> {
    column![
        text(title)
            .font(theme::SANS_SEMIBOLD)
            .size(size::EMPHASIS)
            .color(palette.ink),
        container(Space::new().height(1))
            .width(Length::Fill)
            .style(theme::fill(palette.rule)),
        content,
    ]
    .spacing(space::M)
    .into()
}

fn note<'a>(content: impl text::IntoFragment<'a>, palette: Palette) -> Element<'a, Message> {
    text(content)
        .size(size::SMALL)
        .color(palette.secondary)
        .into()
}

// --- Görünüm ------------------------------------------------------------------------------------

fn appearance<'a>(state: &State, palette: Palette) -> Element<'a, Message> {
    let mut cards = row![].spacing(space::L);
    for choice in ThemeChoice::ALL {
        cards = cards.push(theme_card(choice, state.theme == choice, palette));
    }
    let now = if state.system_dark { "koyu" } else { "açık" };
    column![
        cards,
        note(
            format!(
                "Sistem, işletim sisteminin açık/koyu ayarını izler (şu an {now}). Seçim hemen \
                 uygulanır ve arayüz ayarları dosyasına yazılır."
            ),
            palette,
        ),
    ]
    .spacing(space::M)
    .into()
}

/// Bir tema seçeneği: o temanın renkleriyle küçük bir pencere çizimi ve adı.
fn theme_card<'a>(choice: ThemeChoice, selected: bool, palette: Palette) -> Element<'a, Message> {
    const WIDTH: f32 = 168.0;
    let preview: Element<'a, Message> = match choice {
        ThemeChoice::Light => miniature(theme::LIGHT, WIDTH),
        ThemeChoice::Dark => miniature(theme::DARK, WIDTH),
        // Yarısı açık, yarısı koyu: "hangisi olacağı sisteme bağlı".
        ThemeChoice::System => row![
            miniature(theme::LIGHT, WIDTH / 2.0),
            miniature(theme::DARK, WIDTH / 2.0)
        ]
        .into(),
    };
    let label = row![
        text(choice.label())
            .size(size::BODY)
            .font(if selected {
                theme::SANS_SEMIBOLD
            } else {
                theme::SANS
            })
            .color(palette.ink)
            .width(Length::Fill),
        text(if selected { "seçili" } else { "" })
            .size(size::LABEL)
            .color(palette.accent),
    ];
    button(column![preview, label].spacing(space::S))
        .width(WIDTH + 2.0 * space::S)
        .padding(space::S)
        .on_press(Message::ChooseTheme(choice))
        .style(move |_theme, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            // [DIKKAT] Seçili kart yalnızca renkle değil, kalın kenar ve "seçili" yazısıyla da
            // ayrışır: renk körlüğünde ya da yüksek kontrast modunda da okunmalı.
            let (width, color) = if selected {
                (2.0, palette.accent)
            } else if hovered {
                (1.0, palette.secondary)
            } else {
                (1.0, palette.rule)
            };
            button::Style {
                background: Some(Background::Color(palette.surface)),
                text_color: palette.ink,
                border: Border::default()
                    .rounded(radius::CONTROL)
                    .width(width)
                    .color(color),
                ..button::Style::default()
            }
        })
        .into()
}

/// Bir paletin küçük pencere çizimi: kenar çubuğu, başlık, çizgi, düğme.
fn miniature<'a>(colors: Palette, width: f32) -> Element<'a, Message> {
    let bar = |bar_width: f32, height: f32, color: Color| {
        container(Space::new().width(bar_width).height(height)).style(theme::fill(color))
    };
    let sidebar = container(
        column![
            bar(14.0, 3.0, colors.tertiary),
            bar(18.0, 3.0, colors.accent),
            bar(12.0, 3.0, colors.tertiary),
        ]
        .spacing(5),
    )
    .padding(6)
    .width(width * 0.25)
    .height(Length::Fill)
    .style(theme::fill(colors.sidebar));
    let body = container(
        column![
            bar(width * 0.3, 5.0, colors.ink),
            bar(width * 0.55, 1.0, colors.rule),
            bar(width * 0.4, 3.0, colors.secondary),
            bar(width * 0.2, 8.0, colors.accent),
        ]
        .spacing(6),
    )
    .padding(8)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::fill(colors.background));
    row![sidebar, body].width(width).height(84).into()
}

// --- Kısayollar ---------------------------------------------------------------------------------

fn shortcuts<'a>(palette: Palette) -> Element<'a, Message> {
    // İki sütun: ilk iki bölüm solda, son ikisi sağda. Liste uzun; tek sütunda ekranı doldururdu.
    let column_of = |groups: &[ShortcutGroup]| {
        let mut list = column![].spacing(space::L).width(Length::Fill);
        for group in groups {
            list = list.push(shortcut_group(*group, palette));
        }
        list
    };
    let (left, right) = SHORTCUTS.split_at(2);
    column![
        row![column_of(left), column_of(right)].spacing(space::XXL),
        note(
            "Her eylem Ctrl+K ile açılan komut paletinden de adıyla bulunur.",
            palette
        ),
    ]
    .spacing(space::M)
    .into()
}

fn shortcut_group<'a>(group: ShortcutGroup, palette: Palette) -> Element<'a, Message> {
    let mut list = column![
        text(group.title)
            .font(theme::SANS_MEDIUM)
            .size(size::SMALL)
            .color(palette.secondary)
    ]
    .spacing(6);
    for &(keys, action) in group.entries {
        list = list.push(
            row![
                container(
                    text(keys)
                        .font(theme::MONO)
                        .size(size::LABEL)
                        .color(palette.ink)
                )
                .width(124),
                text(action)
                    .size(size::SMALL)
                    .color(palette.ink)
                    .width(Length::Fill),
            ]
            .align_y(Alignment::Center),
        );
    }
    list.into()
}

// --- Kurlar ve bildirimler ----------------------------------------------------------------------

fn rates<'a>(state: &State, palette: Palette) -> Element<'a, Message> {
    let last = match state.rates_date {
        Some(date) => format!("Son kur tarihi: {}", date.format("%d.%m.%Y")),
        None => "Henüz kayıtlı kur yok.".to_string(),
    };
    let action = match state.rates {
        RatesJob::Idle => row![
            button(text("Şimdi güncelle").size(size::BODY))
                .padding(Padding::from([6.0, 12.0]))
                .on_press(Message::UpdateRates)
                .style(theme::secondary_button(palette))
        ],
        RatesJob::Running { seconds } => row![
            text(format!("Güncelleniyor… {seconds} sn"))
                .size(size::BODY)
                .color(palette.secondary),
            button(text("İptal").size(size::BODY))
                .padding(Padding::from([6.0, 12.0]))
                .on_press(Message::CancelRates)
                .style(theme::secondary_button(palette)),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center),
    };
    column![
        row![
            text(last)
                .font(theme::MONO)
                .size(size::BODY)
                .color(palette.ink)
                .width(Length::Fill),
            action,
        ]
        .align_y(Alignment::Center),
        note(
            "Kaynak: TCMB günlük kurları. Yabancı para ekstreleri içe aktarılırken bu kurlarla \
             TL'ye çevrilir. Güncelleme arka planda çalışır; ilerleme kenar çubuğunda da görünür.",
            palette
        ),
    ]
    .spacing(space::S)
    .into()
}

fn notifications<'a>(config: &GuiConfig, palette: Palette) -> Element<'a, Message> {
    let (status, color) = if config.telegram_configured {
        ("Telegram: ayarlı", palette.income)
    } else {
        ("Telegram: ayarlı değil", palette.secondary)
    };
    column![
        text(status)
            .font(theme::SANS_MEDIUM)
            .size(size::BODY)
            .color(color),
        note(
            "Bütçe uyarılarını cuzdan servis komutu gönderir. Bot anahtarı bu ekranda gösterilmez ve \
             girilmez: CUZDAN_TELEGRAM_TOKEN ve CUZDAN_TELEGRAM_CHAT_ID ortam değişkenlerinden okunur.",
            palette
        ),
    ]
    .spacing(space::S)
    .into()
}

// --- Dosyalar -----------------------------------------------------------------------------------

fn files<'a>(config: &'a GuiConfig, palette: Palette) -> Element<'a, Message> {
    let mut list = column![].spacing(space::S);
    for file in ConfigFile::ALL {
        list = list.push(file_row(file, config.path_of(file), palette));
    }
    column![
        list,
        note(
            "Yollar komut satırı bayraklarıyla değiştirilir (cuzdan gui --help). Dosyalar elle \
             düzenlenebilir; uygulama yeniden açılınca okunur.",
            palette
        ),
    ]
    .spacing(space::M)
    .into()
}

fn file_row<'a>(file: ConfigFile, path: &'a Path, palette: Palette) -> Element<'a, Message> {
    row![
        text(file.label())
            .size(size::BODY)
            .color(palette.ink)
            .width(160),
        // [OGREN] `Path::display`: yol işletim sisteminde UTF-8 olmayabilir (Windows'ta UTF-16);
        // `display` göstermek için kayıplı bir metin verir. Yol DEĞİL, yalnızca görüntüsü.
        text(path.display().to_string())
            .font(theme::MONO)
            .size(size::LABEL)
            .color(palette.secondary)
            .width(Length::Fill),
        button(text("Klasörü aç").size(size::SMALL))
            .padding(Padding::from([4.0, 10.0]))
            .on_press(Message::OpenFolder(file))
            .style(theme::secondary_button(palette)),
    ]
    .spacing(space::M)
    .align_y(Alignment::Center)
    .into()
}
