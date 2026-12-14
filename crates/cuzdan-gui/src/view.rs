//! Görünüm: durumdan widget ağacı üretir (Elm mimarisinin "View" kısmı).
//!
//! Buradaki fonksiyonlar durumu yalnızca OKUR (`&State`) ve hiçbir yan etki yapmaz; kullanıcı bir
//! şeye tıkladığında ne olacağını bir `Message` değeri olarak bildirir. Ölçüler ve renkler
//! `theme` modülünden gelir; tasarımın kaynağı `docs/tasarim/`.

use std::sync::LazyLock;

use iced::widget::{Space, button, column, container, rich_text, row, scrollable, span, svg, text};
use iced::{Alignment, Color, Element, Length, Padding, never};

use cuzdan_core::budget::{BudgetLevel, BudgetStatus};
use cuzdan_core::money::{Money, group_thousands};
use cuzdan_core::percent::Percent;

use crate::data::Snapshot;
use crate::format::{self, AmountText, Sign};
use crate::state::{Data, Message, Screen, State};
use crate::theme::{self, Palette, size, space};

// [OGREN] `Element<'a, Message>`: iced'de her widget sonunda bu tipe dönüşür. `'a` ömrü, widget
// ağacının durumdan ÖDÜNÇ aldığı verinin (ör. `text(&snapshot.month_name)`) ne kadar yaşayacağını
// söyler: ağaç en fazla durum kadar yaşayabilir. iced her çizimde `view`'ı yeniden çağırıp ağacı
// baştan kurduğu için bu ödünç hiçbir zaman sorun olmaz; derleyici yalnızca ağacın durumdan uzun
// yaşamadığını kontrol eder. Biz çoğu yerde `String` (sahip olunan veri) ürettiğimiz için ödünç
// azdır, ama imza yine de ömrü taşır.
// [KIYAS] React'teki `render()`/fonksiyon bileşenine benzer: durumdan arayüz tarifi döner, gerçek
// çizimi çerçeve yapar. Fark: React'te tarif JS nesneleridir ve çöp toplayıcı ömürlerini yönetir;
// burada derleyici, tarifin dayandığı verinin yaşadığını derleme zamanında kanıtlar.
/// Bütün pencere: kenar çubuğu + üst çubuk + seçili ekran.
pub fn view<'a>(state: &'a State, database_label: &'a str) -> Element<'a, Message> {
    let palette = theme::LIGHT;

    let main = column![header(state, palette), body(state, palette)]
        .width(Length::Fill)
        .height(Length::Fill);

    row![
        sidebar(state, palette, database_label),
        container(main)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::fill(palette.background)),
    ]
    .into()
}

// --- Kenar çubuğu -----------------------------------------------------------------------------

// [OGREN] `LazyLock`: ilk erişimde BİR KEZ hesaplanan, sonra hep aynı değeri veren statik değer.
// İkon SVG'lerini her çizimde (saniyede onlarca kez) yeniden ayrıştırmak yerine bir kez kurup
// saklıyoruz. `static` değerler bütün iş parçacıklarından erişilebilir olduğu için içindeki tipin
// `Sync` olması gerekir; `LazyLock` ilk erişimin iki iş parçacığından aynı anda gelmesi durumunu
// da kendisi çözer.
// [KIYAS] C#'taki `static readonly Lazy<T>` ile aynı fikir. JS'te modül düzeyinde bir kez
// hesaplanan bir `const`'a benzer.
static ICONS: LazyLock<[svg::Handle; 7]> = LazyLock::new(|| Screen::ALL.map(icon_handle));

/// Ekranın ikonu: 16×16, 1,5 px çizgili. Yollar prototipteki ikonlarla aynı.
fn icon_handle(screen: Screen) -> svg::Handle {
    let path = match screen {
        Screen::Summary => "M2.5 13.5h11M4.5 11V7.5M8 11V3.5M11.5 11V6",
        Screen::Transactions => "M6 4h7.5M6 8h7.5M6 12h7.5M2.5 4h.5M2.5 8h.5M2.5 12h.5",
        Screen::Uncategorized => "M2.5 9.5h3l1 1.5h3l1-1.5h3M2.5 9.5 4 3.5h8l1.5 6v4h-11z",
        Screen::Budget => "M2.5 12a5.5 5.5 0 0 1 11 0M8 12l2.5-3.5",
        Screen::Import => "M8 2.5v7M5 6.5l3 3 3-3M2.5 10.5v3h11v-3",
        Screen::Rules => "M2.5 4h11M2.5 8h11M2.5 12h11M6 2.5v3M10.5 6.5v3M5 10.5v3",
        Screen::Settings => {
            "M8 5.75a2.25 2.25 0 1 0 0 4.5 2.25 2.25 0 0 0 0-4.5zM8 1.75v2M8 12.25v2M1.75 8h2\
             M12.25 8h2M3.6 3.6l1.4 1.4M11 11l1.4 1.4M3.6 12.4 5 11M11 5l1.4-1.4"
        }
    };
    let source = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#
    );
    svg::Handle::from_memory(source.into_bytes())
}

fn sidebar<'a>(
    state: &'a State,
    palette: Palette,
    database_label: &'a str,
) -> Element<'a, Message> {
    let snapshot = state.snapshot();
    let uncategorized = snapshot.map_or(0, |s| s.all_uncategorized);

    let wordmark = row![
        text("cüzdan")
            .font(theme::MONO_MEDIUM)
            .size(16)
            .color(palette.ink),
        // [OGREN] `env!` derleme zamanında bir ortam değişkenini okur. Cargo her crate için
        // `CARGO_PKG_VERSION`'ı `Cargo.toml`'daki sürümle doldurur; sürüm iki yerde yazılmaz.
        text(env!("CARGO_PKG_VERSION"))
            .font(theme::MONO)
            .size(size::LABEL)
            .color(palette.tertiary),
    ]
    .spacing(space::S)
    .align_y(Alignment::End)
    .padding(Padding::from([0.0, 10.0]));

    let group = |title: &'static str, screens: &[Screen]| {
        // Başlık, öğelerin içindeki metinle aynı hizada başlasın diye düğmelerle aynı iç
        // boşluğu (10 px) alır.
        let mut items = column![
            container(
                text(title)
                    .font(theme::SANS_MEDIUM)
                    .size(size::LABEL)
                    .color(palette.tertiary)
            )
            .padding(Padding {
                top: 0.0,
                right: 10.0,
                bottom: 6.0,
                left: 10.0,
            })
        ]
        .spacing(2);
        for &screen in screens {
            let count =
                (screen == Screen::Uncategorized && uncategorized > 0).then_some(uncategorized);
            items = items.push(nav_item(state, palette, screen, count));
        }
        items
    };

    let status = match snapshot {
        Some(snapshot) => format!(
            "{database_label} · {} işlem",
            // `usize` → `u64` her platformda sığar (usize en fazla 64 bit); yine de `as` yerine
            // kayıpsız dönüşümü (`try_from`) kullanıyoruz, bkz. M01.
            group_thousands(u64::try_from(snapshot.transaction_count).unwrap_or(u64::MAX))
        ),
        None if state.data == Data::Empty => format!("{database_label} · boş"),
        None => database_label.to_string(),
    };

    let content = column![
        wordmark,
        Space::new().height(space::XL),
        group(
            "Görünüm",
            &[
                Screen::Summary,
                Screen::Transactions,
                Screen::Uncategorized,
                Screen::Budget
            ]
        ),
        Space::new().height(space::XL),
        group("Veri", &[Screen::Import, Screen::Rules]),
        Space::new().height(Length::Fill),
        nav_item(state, palette, Screen::Settings, None),
        Space::new().height(space::S),
        hline(palette.rule),
        Space::new().height(space::M),
        text(status)
            .font(theme::MONO)
            .size(size::LABEL)
            .color(palette.secondary),
    ]
    .padding(Padding {
        top: 18.0,
        right: 10.0,
        bottom: 14.0,
        left: 10.0,
    });

    // Sağ kenardaki 1 px çizgi, kenar çubuğunun bir parçası olarak çizilir.
    row![
        container(content)
            .width(space::SIDEBAR_WIDTH - 1.0)
            .height(Length::Fill)
            .style(theme::fill(palette.sidebar)),
        vline(palette.rule),
    ]
    .into()
}

fn nav_item<'a>(
    state: &State,
    palette: Palette,
    screen: Screen,
    count: Option<usize>,
) -> Element<'a, Message> {
    let active = state.screen == screen;
    let icon_color = if active {
        palette.accent
    } else {
        palette.secondary
    };
    let icon = svg(ICONS[screen.number() - 1].clone())
        .width(16)
        .height(16)
        // `svg::Style::color` ikonun bütün çizgilerini tek renge boyar (tek renkli ikon).
        .style(move |_theme, _status| svg::Style {
            color: Some(icon_color),
        });

    let mut content = row![
        icon,
        text(screen.title())
            .size(size::BODY)
            .font(if active {
                theme::SANS_SEMIBOLD
            } else {
                theme::SANS
            })
            .width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if let Some(count) = count {
        content = content.push(
            container(
                text(count.to_string())
                    .font(theme::MONO_MEDIUM)
                    .size(size::LABEL),
            )
            .padding(Padding::from([1.0, 6.0]))
            .style(theme::badge(palette.background, palette.ink)),
        );
    }
    content = content.push(
        text(screen.number().to_string())
            .font(theme::MONO)
            .size(size::LABEL)
            .color(palette.tertiary),
    );

    button(content)
        .width(Length::Fill)
        .height(space::CONTROL_HEIGHT)
        .padding(Padding::from([0.0, 10.0]))
        .on_press(Message::Navigate(screen))
        .style(theme::nav_button(palette, active))
        .into()
}

// --- Üst çubuk ----------------------------------------------------------------------------------

fn header(state: &State, palette: Palette) -> Element<'_, Message> {
    let mut bar = row![
        text(state.screen.title())
            .font(theme::SANS_SEMIBOLD)
            .size(size::SCREEN)
            .color(palette.ink)
    ]
    .spacing(space::L)
    .align_y(Alignment::Center);

    if let Some(snapshot) = state.snapshot() {
        bar = bar.push(month_switcher(state, snapshot, palette));
    }

    bar = bar.push(Space::new().width(Length::Fill)).push(
        button(text("İçe aktar").font(theme::SANS_MEDIUM).size(size::BODY))
            .padding(Padding::from([7.0, 14.0]))
            .on_press(Message::Navigate(Screen::Import))
            .style(theme::primary_button(palette)),
    );

    column![
        container(bar)
            .height(space::HEADER_HEIGHT)
            .padding(Padding::from([0.0, space::PAGE]))
            .align_y(Alignment::Center),
        hline(palette.rule),
    ]
    .into()
}

fn month_switcher<'a>(
    state: &State,
    snapshot: &Snapshot,
    palette: Palette,
) -> Element<'a, Message> {
    // [OGREN] `on_press_maybe(Option<Message>)`: `None` verilirse düğme devre dışı çizilir. Hangi
    // ayların gezilebileceğine `State` karar verir; görünüm yalnızca sonucu yansıtır.
    let arrow = |label: &'static str, message: Message, enabled: bool| {
        button(
            text(label)
                .size(size::SCREEN)
                .align_x(Alignment::Center)
                .width(Length::Fill),
        )
        .width(28)
        .height(28)
        .padding(0)
        .on_press_maybe(enabled.then_some(message))
        .style(theme::secondary_button(palette))
    };

    let title = column![
        text(format::month_title(snapshot.month))
            .font(theme::SANS_MEDIUM)
            .size(14)
            .color(palette.ink),
        text(format::month_progress(snapshot.month, state.today))
            .size(size::LABEL)
            .color(palette.secondary),
    ]
    .align_x(Alignment::Center)
    .width(150);

    row![
        arrow("‹", Message::PreviousMonth, state.can_go_previous()),
        title,
        arrow("›", Message::NextMonth, state.can_go_next()),
    ]
    .spacing(space::XS)
    .align_y(Alignment::Center)
    .into()
}

// --- Gövde --------------------------------------------------------------------------------------

fn body(state: &State, palette: Palette) -> Element<'_, Message> {
    let content: Element<'_, Message> = match (&state.data, state.screen) {
        (Data::Loading, _) => centered_note("Yükleniyor…", palette),
        (Data::Failed(error), _) => failure(error, palette),
        (Data::Empty, _) => first_run(palette),
        (Data::Ready { snapshot, .. }, Screen::Summary) => summary(state, snapshot, palette),
        (Data::Ready { .. }, screen) => placeholder(screen, palette),
    };
    scrollable(
        container(content)
            .padding(Padding {
                top: space::XL,
                right: space::PAGE,
                bottom: space::XXL,
                left: space::PAGE,
            })
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

fn summary<'a>(state: &State, snapshot: &'a Snapshot, palette: Palette) -> Element<'a, Message> {
    column![
        figures(state, snapshot, palette),
        row![
            categories(snapshot, palette),
            budget(&snapshot.budget, palette)
        ]
        .spacing(40),
    ]
    .spacing(space::XXL)
    .into()
}

/// Özet şeridi: Gider, Gelir, Net, Kategorisiz. Üstte mürekkep, altta ince çizgi.
fn figures<'a>(state: &State, snapshot: &Snapshot, palette: Palette) -> Element<'a, Message> {
    let report = &snapshot.report;
    let in_progress = snapshot.month.contains(state.today);

    // [TASARIM] Ay sürerken "geçen aya göre %" yanıltıcıdır: ayın 15'indeki harcama geçen ayın
    // TAMAMIYLA kıyaslanır ve hep düşüş gibi görünür. Doğrusu geçen ayın aynı dönemiyle kıyas;
    // o hesap M14'teki grafik modeliyle gelecek. O zamana kadar ay sürüyorsa yüzde gösterilmez.
    let previous = format::amount(report.previous_total_expense, Sign::None, false);
    let expense_note = if report.previous_total_expense == Money::ZERO {
        "Geçen ay gider yok".to_string()
    } else if in_progress {
        format!("Geçen ayın tamamı {}{}", previous.main, previous.cents)
    } else {
        match format::change_label(report.expense_change) {
            Some(change) => format!("Geçen ay {}{} · {change}", previous.main, previous.cents),
            None => format!("Geçen ay {}{}", previous.main, previous.cents),
        }
    };

    let net = report.total_income - report.total_expense;
    let net_color = if net.is_negative() {
        palette.ink
    } else {
        palette.income
    };
    let net_note = match Percent::ratio(net, report.total_income) {
        Some(share) if !net.is_negative() => {
            format!("Gelirin {}'i duruyor", format::percent(share))
        }
        _ => "Gider geliri aştı".to_string(),
    };

    let uncategorized = snapshot.month_uncategorized;
    let uncategorized_total = format::amount(-uncategorized.total, Sign::None, true);
    let uncategorized_cell = button(figure_cell(
        "Kategorisiz",
        rich_text([
            span(uncategorized.count.to_string()).color(palette.ink),
            span(" işlem")
                .font(theme::SANS)
                .size(size::EMPHASIS)
                .color(palette.secondary),
        ])
        .font(theme::MONO_MEDIUM)
        .size(size::FIGURE_L)
        .on_link_click(never)
        .into(),
        text(if uncategorized.count == 0 {
            "Hepsi sınıflandırılmış".to_string()
        } else {
            format!(
                "{}{} · sınıflandır →",
                uncategorized_total.main, uncategorized_total.cents
            )
        })
        .size(size::SMALL)
        .font(theme::SANS_MEDIUM)
        .color(if uncategorized.count == 0 {
            palette.secondary
        } else {
            palette.accent
        })
        .into(),
        palette,
    ))
    .padding(0)
    .on_press(Message::Navigate(Screen::Uncategorized))
    .style(theme::nav_button(palette, false));

    let strip = row![
        figure_cell(
            "Gider",
            big_amount(
                format::amount(report.total_expense, Sign::None, true),
                palette.ink,
                palette
            ),
            note(expense_note, palette),
            palette,
        ),
        vline(palette.hairline),
        figure_cell(
            "Gelir",
            big_amount(
                format::amount(report.total_income, Sign::None, true),
                palette.ink,
                palette
            ),
            note(format!("Bu ay {} işlem", report.transaction_count), palette),
            palette,
        ),
        vline(palette.hairline),
        figure_cell(
            "Net",
            big_amount(format::amount(net, Sign::Always, true), net_color, palette),
            note(net_note, palette),
            palette,
        ),
        vline(palette.hairline),
        uncategorized_cell,
    ]
    .height(96);

    column![hline(palette.ink), strip, hline(palette.rule)].into()
}

fn figure_cell<'a>(
    label: &'static str,
    value: Element<'a, Message>,
    note: Element<'a, Message>,
    palette: Palette,
) -> Element<'a, Message> {
    container(
        column![
            text(label).size(size::SMALL).color(palette.secondary),
            value,
            note
        ]
        .spacing(6),
    )
    .padding(Padding::from([14.0, 20.0]))
    .width(Length::FillPortion(1))
    .height(Length::Fill)
    .into()
}

/// Büyük tutar: lira koyu, kuruş ve `₺` soluk (TOKENLAR.md, "Tutar yazımı").
fn big_amount<'a>(amount: AmountText, color: Color, palette: Palette) -> Element<'a, Message> {
    let cents_color = if color == palette.ink {
        palette.tertiary
    } else {
        color
    };
    rich_text([
        span(amount.main).color(color),
        span(amount.cents).color(cents_color),
    ])
    .font(theme::MONO_MEDIUM)
    .size(size::FIGURE_L)
    // [OGREN] `rich_text` metnin içinde bağlantı (link) olabileceğini varsayar ve bağlantı
    // tıklanınca hangi mesajın üretileceğini sorar. Bizde bağlantı yok: `never`, "bu fonksiyon
    // asla çağrılmaz" demektir; dönüş tipi boş tip (`Never`, hiç değeri olmayan tip) olduğu için
    // derleyici de bunu bilir.
    .on_link_click(never)
    .into()
}

fn note<'a>(content: String, palette: Palette) -> Element<'a, Message> {
    text(content)
        .size(size::SMALL)
        .color(palette.secondary)
        .into()
}

fn section_title<'a>(
    title: &'static str,
    meta: &'static str,
    palette: Palette,
) -> Element<'a, Message> {
    column![
        row![
            text(title)
                .font(theme::SANS_SEMIBOLD)
                .size(size::BODY)
                .color(palette.ink),
            Space::new().width(Length::Fill),
            text(meta).size(size::SMALL).color(palette.secondary),
        ],
        Space::new().height(space::S),
        hline(palette.rule),
    ]
    .into()
}

/// Kategori dökümü. Çubuklar M14'te; şimdilik ad, tutar ve pay.
fn categories(snapshot: &Snapshot, palette: Palette) -> Element<'_, Message> {
    let report = &snapshot.report;
    let mut rows = column![section_title("Kategoriler", "pay", palette)].spacing(0);

    if report.categories.is_empty() {
        rows = rows.push(
            container(note("Bu ayda gider yok.".to_string(), palette))
                .padding(Padding::from([10.0, 0.0])),
        );
    }

    for line in &report.categories {
        let amount = format::amount(line.total, Sign::None, false);
        let share = Percent::ratio(line.total, report.total_expense)
            .map(format::percent)
            .unwrap_or_default();
        rows = rows.push(
            row![
                text(line.category.name())
                    .size(size::BODY)
                    .color(palette.ink)
                    .width(Length::Fill),
                rich_text([
                    span(amount.main).color(palette.ink),
                    span(amount.cents).color(palette.tertiary),
                ])
                .font(theme::MONO)
                .size(size::BODY)
                .on_link_click(never),
                text(share)
                    .font(theme::MONO)
                    .size(size::SMALL)
                    .color(palette.secondary)
                    .width(56)
                    .align_x(Alignment::End),
            ]
            .spacing(space::M)
            .align_y(Alignment::Center)
            .height(28),
        );
    }

    container(rows).width(Length::FillPortion(3)).into()
}

/// Bütçe durumları, en riskli üstte. Göstergeler M14'te; şimdilik metin ve durum rozeti.
fn budget(statuses: &[BudgetStatus], palette: Palette) -> Element<'_, Message> {
    let mut rows = column![section_title("Bütçe", "harcanan / limit", palette)];

    if statuses.is_empty() {
        rows = rows.push(
            container(note(
                "Limit yok. config/butce.toml dosyasına [[limit]] ekleyebilirsin.".to_string(),
                palette,
            ))
            .padding(Padding::from([10.0, 0.0])),
        );
    }

    for status in statuses {
        let ratio = Percent::ratio(status.spent, status.limit)
            .map(format::percent)
            .unwrap_or_default();
        // Renk tek başına konuşmaz (ILKELER.md, ilke 3): durum her zaman yazıyla da belirtilir.
        let (label, fg, bg) = match status.level {
            BudgetLevel::Exceeded => (
                format!("{ratio} · aşıldı"),
                palette.danger,
                palette.danger_background,
            ),
            BudgetLevel::Warning => (
                format!("{ratio} · yakın"),
                palette.warning,
                palette.warning_background,
            ),
            BudgetLevel::Ok => (ratio, palette.secondary, palette.background),
        };
        let spent = format::amount(status.spent, Sign::None, false);
        let limit = format::amount(status.limit, Sign::None, true);
        rows = rows.push(
            row![
                text(status.category.name())
                    .font(theme::SANS_MEDIUM)
                    .size(size::BODY)
                    .color(palette.ink),
                text(format!(
                    "{}{} / {}{}",
                    spent.main, spent.cents, limit.main, limit.cents
                ))
                .font(theme::MONO)
                .size(size::SMALL)
                .color(palette.secondary)
                .width(Length::Fill),
                container(text(label).font(theme::SANS_MEDIUM).size(size::SMALL))
                    .padding(Padding::from([1.0, 6.0]))
                    .style(theme::badge(fg, bg)),
            ]
            .spacing(space::S)
            .align_y(Alignment::Center)
            .height(34),
        );
    }

    container(rows).width(Length::FillPortion(2)).into()
}

/// Boş veritabanı: "Defter boş" ekranı (EKRANLAR.md, bölüm 8).
fn first_run<'a>(palette: Palette) -> Element<'a, Message> {
    let step = |number: &'static str, title: &'static str, detail: &'static str| {
        column![
            hline(palette.hairline),
            row![
                text(number)
                    .font(theme::MONO)
                    .size(size::BODY)
                    .color(palette.secondary)
                    .width(36),
                column![
                    text(title)
                        .font(theme::SANS_SEMIBOLD)
                        .size(size::BODY)
                        .color(palette.ink),
                    text(detail).size(size::BODY).color(palette.secondary),
                ]
                .spacing(space::XS),
            ]
            .padding(Padding::from([space::L, 0.0])),
        ]
    };

    let intro = column![
        text("Defter boş. İlk ekstreyle başlayalım.")
            .font(theme::SANS_SEMIBOLD)
            .size(size::TITLE_XL)
            .color(palette.ink),
        text(
            "Cüzdan banka ekstreni okur, harcamaları senin kurallarınla sınıflar ve ay bitmeden \
             nereye gittiğini gösterir. Veriler yalnızca bu bilgisayarda durur."
        )
        .size(size::EMPHASIS)
        .color(palette.secondary),
        Space::new().height(space::S),
        row![
            button(text("Ekstre içe aktar").font(theme::SANS_MEDIUM).size(14))
                .padding(Padding::from([10.0, 18.0]))
                .on_press(Message::Navigate(Screen::Import))
                .style(theme::primary_button(palette)),
        ],
        text("Komut satırından da olur: cuzdan ice-aktar <dosya>")
            .font(theme::MONO)
            .size(size::SMALL)
            .color(palette.secondary),
    ]
    .spacing(space::L)
    .width(Length::FillPortion(11));

    let steps = column![
        step(
            "01",
            "Ekstreni içe aktar",
            "CSV ya da Excel. Bankanın biçimi başlık satırından tanınır."
        ),
        step(
            "02",
            "Tanınmayanları sınıflandır",
            "Her seçim bir kurala dönüşebilir; gelecek ay aynı satırları kurallar sınıflar."
        ),
        step(
            "03",
            "Limit koy",
            "Kategori başına aylık limit. %80'de sarı, %100'de kırmızı."
        ),
        hline(palette.hairline),
    ]
    .width(Length::FillPortion(10));

    column![
        column![
            hline(palette.ink),
            empty_strip(palette),
            hline(palette.rule)
        ],
        Space::new().height(48),
        container(row![intro, steps].spacing(56)).max_width(980),
    ]
    .into()
}

/// İlk açılışta silik özet şeridi: ekran dolunca neyin görüneceğini ima eder.
fn empty_strip<'a>(palette: Palette) -> Element<'a, Message> {
    let cell = |label: &'static str| -> Element<'a, Message> {
        container(
            column![
                text(label).size(size::SMALL).color(palette.disabled),
                text("—")
                    .font(theme::MONO)
                    .size(size::FIGURE_L)
                    .color(palette.disabled),
            ]
            .spacing(6),
        )
        .padding(Padding::from([14.0, 20.0]))
        .width(Length::FillPortion(1))
        .into()
    };
    row![
        cell("Gider"),
        vline(palette.hairline),
        cell("Gelir"),
        vline(palette.hairline),
        cell("Net"),
        vline(palette.hairline),
        cell("Kategorisiz"),
    ]
    .height(82)
    .into()
}

/// Henüz yapılmamış ekran: hangi aşamada geleceğini söyler.
fn placeholder<'a>(screen: Screen, palette: Palette) -> Element<'a, Message> {
    let stage = screen.planned_stage().unwrap_or("sonraki aşamalar");
    column![
        text(format!(
            "{} ekranı {stage} aşamasında yapılacak.",
            screen.title()
        ))
        .font(theme::SANS_SEMIBOLD)
        .size(size::EMPHASIS)
        .color(palette.ink),
        text("Tasarımı hazır: docs/tasarim/EKRANLAR.md ve prototip.")
            .size(size::BODY)
            .color(palette.secondary),
    ]
    .spacing(space::S)
    .into()
}

fn failure(error: &str, palette: Palette) -> Element<'_, Message> {
    column![
        text("Veriler yüklenemedi")
            .font(theme::SANS_SEMIBOLD)
            .size(size::EMPHASIS)
            .color(palette.danger),
        text(error)
            .font(theme::MONO)
            .size(size::SMALL)
            .color(palette.ink),
        button(
            text("Yeniden dene")
                .font(theme::SANS_MEDIUM)
                .size(size::BODY)
        )
        .padding(Padding::from([7.0, 14.0]))
        .on_press(Message::Retry)
        .style(theme::secondary_button(palette)),
    ]
    .spacing(space::M)
    .into()
}

fn centered_note<'a>(content: &'static str, palette: Palette) -> Element<'a, Message> {
    container(text(content).size(size::BODY).color(palette.secondary))
        .width(Length::Fill)
        .padding(Padding::from([48.0, 0.0]))
        .align_x(Alignment::Center)
        .into()
}

// --- Çizgiler -----------------------------------------------------------------------------------

/// 1 px yatay çizgi (cetvel).
fn hline<'a>(color: Color) -> Element<'a, Message> {
    container(Space::new())
        .width(Length::Fill)
        .height(1)
        .style(theme::fill(color))
        .into()
}

/// 1 px dikey çizgi; kapsayıcısının yüksekliğini doldurur.
fn vline<'a>(color: Color) -> Element<'a, Message> {
    container(Space::new())
        .width(1)
        .height(Length::Fill)
        .style(theme::fill(color))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_has_an_icon() {
        // `LazyLock`'un ilk erişimi burada; SVG ayrıştırması çizimde yapılır, burada yalnızca
        // her ekran için bir tutamaç (handle) üretildiğini doğruluyoruz.
        assert_eq!(ICONS.len(), Screen::ALL.len());
    }
}
