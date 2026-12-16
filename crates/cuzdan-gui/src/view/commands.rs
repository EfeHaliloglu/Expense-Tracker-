//! Komut paletinin görünümü: pencerenin üstünde, yarı saydam bir zemin üzerinde arama kutusu ve
//! uyan komutların listesi. Durum ve arama `commands` modülünde.

use iced::widget::{
    Space, button, column, container, mouse_area, opaque, row, scrollable, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

use crate::commands::{CommandMessage, CommandPalette};
use crate::state::Message;
use crate::theme::{self, Palette, radius, size, space};

/// Paletin arama kutusunun kimliği (açılınca odaklanılır).
pub const COMMAND_PALETTE_ID: &str = "komut-paleti";

/// Bir seferde gösterilen en fazla satır; fazlası kaydırılır.
const VISIBLE_ROWS: f32 = 9.0;
const ROW_HEIGHT: f32 = 34.0;

fn message(message: CommandMessage) -> Message {
    Message::Commands(message)
}

// [OGREN] KATMANLAR: `stack!` çocuklarını ÜST ÜSTE çizer (sonraki üstte). Palet, ekranın kendisinin
// üstüne konan ikinci bir katman. `opaque` içindeki alana gelen fare olaylarını tüketir: palete
// tıklamak alttaki tabloya ulaşmaz. Dışarıdaki zemin bir `mouse_area`: oraya tıklamak paleti kapatır.
// [KIYAS] Web'deki `position: fixed` bir kaplama (overlay) + `event.stopPropagation()` ikilisi. iced'de
// "z-index" yok; sıra, `stack`'teki sıradır.
/// Paletin katmanı (`view::view` bunu ekranın üstüne koyar).
pub fn overlay<'a>(palette_state: &'a CommandPalette, palette: Palette) -> Element<'a, Message> {
    let matches = palette_state.matches();

    let input = text_input("Komut ara: ekran, tema, içe aktar…", &palette_state.query)
        .id(COMMAND_PALETTE_ID)
        .on_input(|query| message(CommandMessage::Query(query)))
        .on_submit(message(CommandMessage::Submit))
        .size(size::EMPHASIS)
        .padding(Padding::from([10.0, 14.0]))
        .style(theme::input(palette, false));

    let mut list = column![].spacing(2);
    for (index, command) in matches.iter().enumerate() {
        let selected = index == palette_state.selected;
        let mut line = row![
            text(command.label())
                .size(size::BODY)
                .color(palette.ink)
                .width(Length::Fill)
        ]
        // Satır düğmenin bütün yüksekliğini alsın ki metin dikeyde ortalansın.
        .height(Length::Fill)
        .align_y(Alignment::Center);
        if let Some(keys) = command.shortcut() {
            line = line.push(
                text(keys)
                    .font(theme::MONO)
                    .size(size::LABEL)
                    .color(palette.tertiary),
            );
        }
        list = list.push(
            button(line)
                .width(Length::Fill)
                .height(ROW_HEIGHT)
                .padding(Padding::from([0.0, 12.0]))
                .on_press(message(CommandMessage::Run(index)))
                .style(theme::nav_button(palette, selected)),
        );
    }
    let list: Element<'a, Message> = if matches.is_empty() {
        container(
            text("Uyan komut yok.")
                .size(size::BODY)
                .color(palette.secondary),
        )
        .padding(Padding::from([8.0, 12.0]))
        .into()
    } else {
        // Kaç satır varsa o kadar yer; en fazla `VISIBLE_ROWS`, gerisi kayar.
        let shown = (matches.len() as f32).min(VISIBLE_ROWS);
        scrollable(list).height(shown * (ROW_HEIGHT + 2.0)).into()
    };

    let footer = text("↑ ↓ seç · Enter çalıştır · Esc kapat")
        .font(theme::MONO)
        .size(size::LABEL)
        .color(palette.tertiary);

    let card = container(
        column![input, list, footer]
            .spacing(space::M)
            .padding(space::M),
    )
    .width(560)
    .style(move |_theme| container::Style {
        background: Some(Background::Color(palette.background)),
        border: Border::default()
            .rounded(radius::CONTROL)
            .width(1)
            .color(palette.rule),
        ..container::Style::default()
    });

    let backdrop = container(column![Space::new().height(96), opaque(card)])
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(dim(palette))),
            ..container::Style::default()
        });

    opaque(mouse_area(backdrop).on_press(message(CommandMessage::Close)))
}

/// Arkadaki ekranı karartan renk: mürekkep renginin yarı saydamı (koyu temada açık mürekkep
/// karartmaz, bu yüzden siyah).
fn dim(palette: Palette) -> Color {
    let base = if palette.background.r < 0.5 {
        Color::BLACK
    } else {
        palette.ink
    };
    Color { a: 0.35, ..base }
}
