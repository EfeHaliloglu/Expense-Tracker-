//! Görünüm: durumdan widget ağacı üretir (Elm mimarisinin "View" kısmı).
//!
//! Buradaki fonksiyonlar durumu yalnızca OKUR (`&State`) ve hiçbir yan etki yapmaz; kullanıcı bir
//! şeye tıkladığında ne olacağını bir `Message` değeri olarak bildirir. Ölçüler ve renkler
//! `theme` modülünden gelir; tasarımın kaynağı `docs/tasarim/`.

use std::sync::LazyLock;

// [OGREN] `mod inbox;` bir DOSYA modülünün içinde: Rust 2018'den beri `view.rs`'in alt modülleri
// `view/` klasöründe durabilir (`src/view/inbox.rs`); eski `view/mod.rs` düzenine gerek yok.
mod budget;
mod commands;
mod import;
mod inbox;
mod rules;

pub use commands::COMMAND_PALETTE_ID;
pub use inbox::{NEW_CATEGORY_ID, PATTERN_ID};
pub use rules::PROBE_ID;

use iced::widget::{
    Space, button, canvas, column, container, rich_text, row, scrollable, span, svg, text,
    text_input,
};
use iced::{Alignment, Color, Element, Length, Padding, never};

use cuzdan_core::budget::{BudgetLevel, BudgetStatus};
use cuzdan_core::money::{Money, group_thousands};
use cuzdan_core::percent::Percent;
use cuzdan_core::report::MonthlyReport;
use cuzdan_core::rules::RuleSet;
use cuzdan_core::transaction::Transaction;

use crate::app::{APP_NAME, GuiConfig};
use crate::chart::{self, Fraction};
use crate::data::Snapshot;
use crate::format::{self, AmountText, Sign};
use crate::icon;
use crate::plot::{Bar, Caches, Gauge, SpendingLine};
use crate::rates::RatesJob;
use crate::state::{Data, Message, Notice, Screen, State};
use crate::table::{self, CategoryFilter, Direction, Reason, SortColumn, Viewport};
use crate::theme::{self, Palette, size, space};

// [OGREN] `Element<'a, Message>`: iced'de her widget sonunda bu tipe dönüşür. `'a` ömrü, widget
// ağacının durumdan ÖDÜNÇ aldığı verinin (ör. `text(line.category.name())`) ne kadar yaşayacağını
// söyler: ağaç en fazla durum kadar yaşayabilir. iced her çizimde `view`'ı yeniden çağırıp ağacı
// baştan kurduğu için bu ödünç hiçbir zaman sorun olmaz; derleyici yalnızca ağacın durumdan uzun
// yaşamadığını kontrol eder. Biz çoğu yerde `String` (sahip olunan veri) ürettiğimiz için ödünç
// azdır, ama imza yine de ömrü taşır.
// [KIYAS] React'teki `render()`/fonksiyon bileşenine benzer: durumdan arayüz tarifi döner, gerçek
// çizimi çerçeve yapar. Fark: React'te tarif JS nesneleridir ve çöp toplayıcı ömürlerini yönetir;
// burada derleyici, tarifin dayandığı verinin yaşadığını derleme zamanında kanıtlar.
/// Bütün pencere: kenar çubuğu + üst çubuk + seçili ekran.
pub fn view<'a>(
    state: &'a State,
    config: &'a GuiConfig,
    caches: &'a Caches,
) -> Element<'a, Message> {
    let palette = if state.is_dark() {
        theme::DARK
    } else {
        theme::LIGHT
    };

    let mut main = column![header(state, palette)];
    if let Some(notice) = &state.notice {
        main = main.push(notice_bar(notice, palette));
    }
    let main = main
        .push(body(state, config, caches, palette))
        .width(Length::Fill)
        .height(Length::Fill);

    let window = row![
        sidebar(state, palette, &config.database_label),
        container(main)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::fill(palette.background)),
    ];
    // [DIKKAT] Kök HEP bir `stack`, palet kapalıyken de. iced widget'ların iç durumunu (kaydırma
    // konumu, kutudaki imleç) ağaçtaki YERİNE ve TİPİNE göre eşler. Palet açılınca kök `row`'dan
    // `stack`'e dönseydi alttaki bütün ekranın durumu sıfırlanırdı: tablo başa kayardı. Böyle
    // pencere hep ilk katman; palet yalnızca ikinci katman olarak eklenip çıkarılıyor.
    let mut layers = iced::widget::stack![window];
    if let Some(open) = &state.commands {
        layers = layers.push(commands::overlay(open, palette));
    }
    layers.into()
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

/// Kenar çubuğundaki logo (uygulama ikonu). Ayrıştırma bir kez yapılsın diye `ICONS` gibi saklanır.
// [OGREN] `svg::Handle`'ı `clone` etmek ucuzdur: içinde SVG baytlarını tutan paylaşılan bir
// işaretçi (`Arc`) ve bir kimlik var; kopyalanan yalnızca işaretçi. iced aynı kimliği görünce
// ayrıştırılmış görüntüyü yeniden kullanır.
static LOGO: LazyLock<svg::Handle> = LazyLock::new(icon::handle);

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
        svg(LOGO.clone()).width(20).height(20),
        text(APP_NAME)
            .font(theme::SANS_SEMIBOLD)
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
    .align_y(Alignment::Center)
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
        rates_status(state, palette),
        Space::new().height(space::XS),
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

/// Kenar çubuğundaki kur satırı: son kur tarihi ve "Güncelle", sürerken süre ve "İptal".
fn rates_status<'a>(state: &State, palette: Palette) -> Element<'a, Message> {
    let (label, action, message) = match state.rates {
        RatesJob::Idle => (
            match state.rates_date {
                Some(date) => format!("Kurlar {}", date.format("%d.%m.%Y")),
                None => "Kurlar: kayıt yok".to_string(),
            },
            "Güncelle",
            Message::UpdateRates,
        ),
        RatesJob::Running { seconds } => (
            format!("Kurlar… {seconds} sn"),
            "İptal",
            Message::CancelRates,
        ),
    };
    row![
        text(label)
            .font(theme::MONO)
            .size(size::LABEL)
            .color(palette.secondary)
            .width(Length::Fill),
        button(text(action).size(size::LABEL).color(palette.accent))
            .padding(Padding::from([1.0, 6.0]))
            .on_press(message)
            .style(theme::nav_button(palette, false)),
    ]
    .align_y(Alignment::Center)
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

    bar = bar.push(Space::new().width(Length::Fill));
    // İçe aktar ekranının kendisinde birincil eylem zaten ekranın içinde ("Dosya seç…").
    if state.screen != Screen::Import {
        bar = bar.push(
            button(text("İçe aktar").font(theme::SANS_MEDIUM).size(size::BODY))
                .padding(Padding::from([7.0, 14.0]))
                .on_press(Message::Navigate(Screen::Import))
                .style(theme::primary_button(palette)),
        );
    }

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

fn body<'a>(
    state: &'a State,
    config: &'a GuiConfig,
    caches: &'a Caches,
    palette: Palette,
) -> Element<'a, Message> {
    // İçe aktar ekranı verinin hâlinden BAĞIMSIZ: boş veritabanında (ilk açılış) ya da yükleme
    // sürerken de dosya seçilebilmeli. Bu yüzden aşağıdaki `Data` eşleşmesinden önce gelir.
    if state.screen == Screen::Import {
        let content = import::screen(
            &state.import,
            &config.formats,
            state.rates,
            state.writing,
            palette,
        );
        return scrollable(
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
        .into();
    }

    // İşlemler ekranı kendi kaydırmasını yönetir (araç satırı ve başlık sabit, yalnızca satırlar
    // kayar); bu yüzden dıştaki `scrollable`'a konmaz.
    // Kategorisiz ekranı da öyle: soldaki sıra ve ortadaki alan ayrı ayrı kayar.
    let own_layout: Option<Element<'a, Message>> = match (&state.data, state.screen) {
        (Data::Ready { snapshot, .. }, Screen::Transactions) => {
            Some(transactions(state, snapshot, &state.rules, palette))
        }
        (Data::Ready { snapshot, .. }, Screen::Uncategorized) => Some(inbox::screen(
            &snapshot.inbox,
            &state.inbox,
            &state.rules,
            state.preview.as_ref().map(|cached| &cached.preview),
            state.writing,
            palette,
        )),
        (Data::Ready { snapshot, .. }, Screen::Rules) => Some(rules::screen(
            &state.rules,
            state
                .rule_counts
                .as_ref()
                .map(|cached| cached.counts.as_slice()),
            &state.probe,
            snapshot.month,
            &config.rules_path,
            palette,
        )),
        _ => None,
    };
    if let Some(content) = own_layout {
        return container(content)
            .padding(Padding {
                top: space::XL,
                right: space::PAGE,
                bottom: space::L,
                left: space::PAGE,
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }

    let content: Element<'a, Message> = match (&state.data, state.screen) {
        (Data::Loading, Screen::Summary) => loading_summary(palette),
        (Data::Loading, _) => centered_note("Yükleniyor…", palette),
        (Data::Failed(error), _) => failure(error, palette),
        (Data::Empty, _) => first_run(palette),
        (Data::Ready { snapshot, .. }, Screen::Summary) => {
            summary(state, snapshot, caches, palette)
        }
        (Data::Ready { snapshot, .. }, Screen::Budget) => budget::screen(
            snapshot,
            &state.rules,
            &state.budget_edit,
            &config.budget_path,
            palette,
        ),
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

fn summary<'a>(
    state: &State,
    snapshot: &'a Snapshot,
    caches: &'a Caches,
    palette: Palette,
) -> Element<'a, Message> {
    if snapshot.report.transaction_count == 0 {
        return column![
            figures(snapshot, palette),
            empty_month(state, snapshot, palette)
        ]
        .spacing(space::XXL)
        .into();
    }

    column![
        figures(snapshot, palette),
        spending(snapshot, caches, palette),
        row![
            categories(&snapshot.report, palette),
            budget(snapshot, palette)
        ]
        .spacing(40),
        top_expenses(&snapshot.report, palette),
    ]
    .spacing(space::XXL)
    .into()
}

/// Yükleniyor: silik özet şeridi ve grafiğin yerinde ince bir çizgi (EKRANLAR.md, Özet).
/// Ekranın iskeleti baştan yerinde durur; veri gelince içi dolar, yerleşim zıplamaz.
fn loading_summary<'a>(palette: Palette) -> Element<'a, Message> {
    column![
        column![
            hline(palette.ink),
            empty_strip(palette),
            hline(palette.rule)
        ],
        Space::new().height(space::XXL + 160.0),
        hline(palette.hairline),
    ]
    .into()
}

/// Seçili ayda hiç işlem yok (ör. iki ekstre arasında boş kalmış bir ay).
fn empty_month<'a>(state: &State, snapshot: &Snapshot, palette: Palette) -> Element<'a, Message> {
    // [DIKKAT] "Aralık 2026'da" yazmak cazip ama Türkçede ek, yılın OKUNUŞUNA göre değişir:
    // 2026'da, 2025'te, 2020'de. Bunu kurala dökmek yerine eksiz bir cümle kuruyoruz.
    let title = format!(
        "{}: bu ayda işlem yok.",
        format::month_title(snapshot.month)
    );
    column![
        text(title)
            .font(theme::SANS_SEMIBOLD)
            .size(size::EMPHASIS)
            .color(palette.ink),
        text("Bu ayın ekstresi henüz içe aktarılmamış olabilir.")
            .size(size::BODY)
            .color(palette.secondary),
        row![
            button(
                text("‹ Önceki aya geç")
                    .font(theme::SANS_MEDIUM)
                    .size(size::BODY)
            )
            .padding(Padding::from([7.0, 14.0]))
            .on_press_maybe(state.can_go_previous().then_some(Message::PreviousMonth))
            .style(theme::secondary_button(palette)),
        ],
    ]
    .spacing(space::M)
    .into()
}

/// Özet şeridi: Gider, Gelir, Net, Kategorisiz. Üstte mürekkep, altta ince çizgi.
fn figures<'a>(snapshot: &Snapshot, palette: Palette) -> Element<'a, Message> {
    let report = &snapshot.report;
    let expense_note = expense_comparison(snapshot);

    let net = report.total_income - report.total_expense;
    let net_color = if net.is_negative() {
        palette.ink
    } else {
        palette.income
    };
    // Gelir sıfırken oran tanımsızdır (`None`); bu, "gider geliri aştı" demek DEĞİLDİR
    // (ör. hiç işlem olmayan bir ay). O durum ayrı yazılır.
    let net_note = match Percent::ratio(net, report.total_income) {
        Some(share) if !net.is_negative() => {
            format!("Gelirin {}'i duruyor", format::percent(share))
        }
        None => "Bu ay gelir yok".to_string(),
        Some(_) => "Gider geliri aştı".to_string(),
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

/// Gider kutusunun altındaki kıyas satırı.
///
/// [TASARIM] Ay sürerken "geçen aya göre %" yanıltıcıdır: ayın 15'indeki harcama geçen ayın
/// TAMAMIYLA kıyaslanırsa hep düşüş gibi görünür. Bu yüzden ay sürüyorsa geçen ayın AYNI
/// DÖNEMİYLE ("1–15 Kasım") kıyaslanır; bu tutar grafik modelinden gelir
/// (`SpendingSeries::previous_same_period`). Ay bittiyse çekirdeğin tam ay kıyası kullanılır.
fn expense_comparison(snapshot: &Snapshot) -> String {
    let report = &snapshot.report;
    let series = &snapshot.spending;

    let (label, previous) = match (series.is_partial(), snapshot.month.previous()) {
        (true, Some(previous_month)) => (
            format::period(previous_month, series.elapsed_days()),
            series.previous_same_period().unwrap_or(Money::ZERO),
        ),
        _ => ("Geçen ay".to_string(), report.previous_total_expense),
    };

    if previous == Money::ZERO {
        return format!("{label}: gider yok");
    }
    let amount = format::amount(previous, Sign::None, false);
    match format::change_label(Percent::change(previous, report.total_expense)) {
        Some(change) => format!("{label}: {}{} · {change}", amount.main, amount.cents),
        None => format!("{label}: {}{}", amount.main, amount.cents),
    }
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

fn section_title<'a>(title: &'static str, meta: String, palette: Palette) -> Element<'a, Message> {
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

/// Birikimli harcama: bu ay düz, geçen ay kesikli çizgi.
fn spending<'a>(
    snapshot: &'a Snapshot,
    caches: &'a Caches,
    palette: Palette,
) -> Element<'a, Message> {
    let series = &snapshot.spending;
    // Renk tek başına konuşmaz (ILKELER.md, ilke 3): hangi çizginin hangi ay olduğu çizgi
    // biçimiyle (düz/kesikli) ve uçlarındaki ay adlarıyla da söylenir.
    let title = section_title(
        "Birikimli harcama",
        "düz: bu ay · kesikli: geçen ay".to_string(),
        palette,
    );

    if series.is_empty() {
        return column![
            title,
            container(note(
                "Bu ayda ve geçen ayda gider yok.".to_string(),
                palette
            ))
            .padding(Padding::from([10.0, 0.0])),
        ]
        .into();
    }

    let label = |month, total| {
        let amount = format::amount(total, Sign::None, true);
        format!(
            "{} {}{}",
            format::month_name(month),
            amount.main,
            amount.cents
        )
    };
    let current_label = label(series.month, series.current_total());
    let previous_label = series
        .month
        .previous()
        .map(|previous| label(previous, series.previous_total()))
        .unwrap_or_default();

    // [OGREN] `canvas(program)`: iced'in tuvali, çizimi bizim `canvas::Program` uygulamamıza
    // bırakır. Genişlik `Fill`: pencere büyüyüp küçülünce tuvalin boyutu değişir, önbellek bunu
    // görür ve grafiği yeni boyuta göre yeniden çizer. Oranlar (`Fraction`) boyuttan bağımsız
    // olduğu için ölçekleme bedavadır; hiçbir yerde sabit piksel konumu yok.
    let chart = canvas(SpendingLine {
        series,
        cache: &caches.spending,
        palette,
        current_label,
        previous_label,
    })
    .width(Length::Fill)
    .height(200);

    column![title, Space::new().height(space::M), chart].into()
}

/// Kategori dökümü: yatay çubuklar, en büyükten küçüğe.
fn categories(report: &MonthlyReport, palette: Palette) -> Element<'_, Message> {
    let mut rows = column![section_title(
        "Kategoriler",
        "tutar · pay".to_string(),
        palette
    )];

    let bars = chart::category_bars(report);
    if bars.is_empty() {
        rows = rows.push(
            container(note("Bu ayda gider yok.".to_string(), palette))
                .padding(Padding::from([10.0, 0.0])),
        );
    }

    for bar in bars {
        let amount = format::amount(bar.total, Sign::None, false);
        let share = bar.share.map(format::percent).unwrap_or_default();
        let (name, color) = if bar.uncategorized {
            ("Kategorisiz", palette.uncategorized)
        } else {
            (
                bar.category.name(),
                theme::category_color(palette, bar.category.name()),
            )
        };
        rows = rows.push(
            row![
                text(name).size(size::BODY).color(palette.ink).width(120),
                canvas(Bar {
                    length: bar.length,
                    color,
                    dashed: bar.uncategorized,
                })
                .width(Length::Fill)
                .height(10),
                rich_text([
                    span(amount.main).color(palette.ink),
                    span(amount.cents).color(palette.tertiary),
                ])
                .font(theme::MONO)
                .size(size::BODY)
                .width(96)
                .align_x(Alignment::End)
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
            .height(30),
        );
    }

    container(rows).width(Length::FillPortion(3)).into()
}

/// Bütçe göstergeleri, en riskli üstte.
fn budget(snapshot: &Snapshot, palette: Palette) -> Element<'_, Message> {
    let elapsed = snapshot.spending.elapsed();
    let meta = match elapsed {
        Some(_) => "dikey çizgi: ayın geçen kısmı",
        None => "harcanan / limit",
    };
    let mut rows = column![section_title("Bütçe", meta.to_string(), palette)];

    if snapshot.budget.is_empty() {
        rows = rows.push(
            container(note(
                "Limit yok. Bütçe ekranından (4) limit ekleyebilirsin.".to_string(),
                palette,
            ))
            .padding(Padding::from([10.0, 0.0])),
        );
    }

    for gauge in chart::budget_gauges(&snapshot.budget, elapsed) {
        rows = rows.push(budget_row(gauge.status, gauge.fill, gauge.elapsed, palette));
    }

    container(rows).width(Length::FillPortion(2)).into()
}

fn budget_row<'a>(
    status: &'a BudgetStatus,
    fill: Fraction,
    elapsed: Option<Fraction>,
    palette: Palette,
) -> Element<'a, Message> {
    let ratio = status.usage().map(format::percent).unwrap_or_default();
    // Renk tek başına konuşmaz (ILKELER.md, ilke 3): durum her zaman yazıyla da belirtilir.
    let (label, fg, bg, fill_color) = match status.level {
        BudgetLevel::Exceeded => (
            format!("{ratio} · aşıldı"),
            palette.danger,
            palette.danger_background,
            palette.danger,
        ),
        BudgetLevel::Warning => (
            format!("{ratio} · yakın"),
            palette.warning,
            palette.warning_background,
            palette.warning_fill,
        ),
        BudgetLevel::Ok => (
            format!("{ratio} · yolunda"),
            palette.secondary,
            palette.background,
            palette.secondary,
        ),
    };
    let spent = format::amount(status.spent, Sign::None, false);
    let limit = format::amount(status.limit, Sign::None, true);

    // Sıra: ad ve durum (en önemli bilgi) üstte, gösterge ortada, tutarlar altta. Tutarlar adın
    // yanında dururken dar pencerede iki satıra bölünüyordu (M14 ekran denemesi).
    column![
        row![
            text(status.category.name())
                .font(theme::SANS_MEDIUM)
                .size(size::BODY)
                .color(palette.ink)
                .width(Length::Fill),
            container(text(label).font(theme::SANS_MEDIUM).size(size::SMALL))
                .padding(Padding::from([1.0, 6.0]))
                .style(theme::badge(fg, bg)),
        ]
        .spacing(space::S)
        .align_y(Alignment::Center),
        canvas(Gauge {
            fill,
            elapsed,
            fill_color,
            rail_color: palette.hairline,
            marker_color: palette.ink,
        })
        .width(Length::Fill)
        .height(14),
        text(format!(
            "{}{} / {}{}",
            spent.main, spent.cents, limit.main, limit.cents
        ))
        .font(theme::MONO)
        .size(size::SMALL)
        .color(palette.secondary),
    ]
    .spacing(space::XS)
    .padding(Padding::from([space::S, 0.0]))
    .into()
}

/// En büyük beş harcama ve İşlemler ekranına bağlantı.
fn top_expenses(report: &MonthlyReport, palette: Palette) -> Element<'_, Message> {
    let mut rows = column![section_title(
        "En büyük harcamalar",
        format!("{} işlem", report.top_expenses.len()),
        palette
    )];

    for expense in &report.top_expenses {
        let amount = format::amount(expense.amount, Sign::NegativeOnly, false);
        let category = expense
            .category
            .as_ref()
            .map_or("Kategorisiz", |category| category.name());
        rows = rows.push(
            column![
                row![
                    text(format::short_date(expense.date))
                        .font(theme::MONO)
                        .size(size::SMALL)
                        .color(palette.secondary)
                        .width(64),
                    text(expense.description.as_str())
                        .font(theme::MONO)
                        .size(size::BODY)
                        .color(palette.ink)
                        .wrapping(text::Wrapping::None)
                        .width(Length::Fill),
                    text(category)
                        .size(size::SMALL)
                        .color(palette.secondary)
                        .width(120),
                    rich_text([
                        span(amount.main).color(palette.ink),
                        span(amount.cents).color(palette.tertiary),
                    ])
                    .font(theme::MONO)
                    .size(size::BODY)
                    .width(110)
                    .align_x(Alignment::End)
                    .on_link_click(never),
                ]
                .spacing(space::M)
                .align_y(Alignment::Center)
                .height(32),
                hline(palette.hairline),
            ]
            .clip(true),
        );
    }

    rows = rows.push(
        container(
            button(
                text("Tüm işlemler →")
                    .font(theme::SANS_MEDIUM)
                    .size(size::SMALL)
                    .color(palette.accent),
            )
            .padding(Padding::from([space::S, 0.0]))
            .on_press(Message::Navigate(Screen::Transactions))
            .style(theme::nav_button(palette, false)),
        )
        .width(Length::Fill)
        .align_x(Alignment::End),
    );

    rows.into()
}

// --- İşlemler ----------------------------------------------------------------------------------

/// Arama kutusunun kimliği: `/` tuşu odağı buraya verir (`Effect::FocusSearch`).
pub const SEARCH_ID: &str = "islemler-arama";

/// Bütçe ekranında `index`. satırın limit kutusunun kimliği (odaklanmak için).
pub fn budget_limit_id(index: usize) -> iced::widget::Id {
    iced::widget::Id::from(format!("butce-limit-{index}"))
}
/// Tablonun kaydırma alanının kimliği: `j`/`k` seçimi görünür tutmak için kaydırır.
pub const TABLE_ID: &str = "islemler-tablo";

/// Sütun genişlikleri: başlık ile satırlar aynı değerleri kullanır ki hizalı kalsın.
const DATE_WIDTH: f32 = 72.0;
const CATEGORY_WIDTH: f32 = 150.0;
const AMOUNT_WIDTH: f32 = 120.0;
const DETAIL_WIDTH: f32 = 300.0;
/// Satırların sağında kaydırma çubuğuna bırakılan boşluk. iced'in çubuğu içeriğin ÜSTÜNDE
/// yüzer; boşluk bırakmazsak Tutar sütununun kuruşları çubuğun altında kalır. Başlık da aynı
/// boşluğu bırakır ki sütunlar hizalı kalsın.
const SCROLLBAR_GUTTER: f32 = 14.0;

/// İşlemler ekranı: araç satırı, süzgeç düğmeleri, tablo ve (açıksa) ayrıntı paneli.
fn transactions<'a>(
    state: &'a State,
    snapshot: &'a Snapshot,
    rules: &'a RuleSet,
    palette: Palette,
) -> Element<'a, Message> {
    // [OGREN] `rows` yerel bir `Vec`, ama içindeki referanslar `'a` ömürlü: `state`'in içindeki
    // işlemleri gösterirler. Aşağıdaki widget'lar `rows` VEKTÖRÜNÜ değil, işlemleri ödünç alır
    // (`t.description.as_str()`); bu yüzden vektör fonksiyon sonunda düşse de ağaç geçerli kalır.
    // Vektörün kendisinden ödünç alsaydık (`&rows[..]` bir widget'a verilseydi) derleyici
    // "returns a value referencing data owned by the current function" derdi.
    let rows = state.visible_rows();
    let (count, total) = table::totals(&rows);
    let total_text = format::amount(total, Sign::NegativeOnly, true);

    let toolbar = row![
        text_input("Açıklamada ara   /", &state.table.query.search)
            .id(SEARCH_ID)
            .on_input(Message::SearchChanged)
            .padding(Padding::from([7.0, 10.0]))
            .size(size::BODY)
            .width(280)
            .style(theme::input(palette, false)),
        text_input("En az ₺", &state.table.min_amount_text)
            .on_input(Message::MinAmountChanged)
            .padding(Padding::from([7.0, 10.0]))
            .size(size::BODY)
            .font(theme::MONO)
            .width(120)
            .style(theme::input(palette, state.table.min_amount_invalid())),
        Space::new().width(Length::Fill),
        text(format!(
            "{} işlem",
            group_thousands(u64::try_from(count).unwrap_or(u64::MAX))
        ))
        .size(size::SMALL)
        .color(palette.secondary),
        rich_text([
            span(total_text.main).color(palette.ink),
            span(total_text.cents).color(palette.tertiary),
        ])
        .font(theme::MONO_MEDIUM)
        .size(size::BODY)
        .on_link_click(never),
    ]
    .spacing(space::M)
    .align_y(Alignment::Center);

    let mut content = column![
        toolbar,
        category_chips(snapshot, &state.table.query.category, palette)
    ]
    .spacing(space::M);
    if state.table.min_amount_invalid() {
        content = content.push(
            text("Tutar anlaşılmadı. Örnek: 500 ya da 1.250,50")
                .size(size::SMALL)
                .color(palette.danger),
        );
    }

    let selected = state
        .table
        .selected
        .and_then(|id| snapshot.table.transactions().iter().find(|t| t.id == id));
    let detail_shown = selected.filter(|_| state.table.detail_open);
    // [TASARIM] Panel açıkken Kategori sütunu gizlenir: kategori panelde zaten büyük yazılı ve
    // en küçük pencerede (1024 px) o sütun yerinde kalırsa Açıklama'ya hiç yer kalmıyordu
    // (ekran denemesinde görüldü). Açıklama, tablonun asıl sütunudur.
    let columns = Columns {
        category: detail_shown.is_none(),
    };
    let table_view = transaction_table(state, snapshot, &rows, columns, palette);
    let main: Element<'a, Message> = match detail_shown {
        Some(transaction) => row![
            table_view,
            vline(palette.rule),
            detail(transaction, rules, palette)
        ]
        .spacing(space::L)
        .height(Length::Fill)
        .into(),
        _ => table_view,
    };

    content.push(main).height(Length::Fill).into()
}

/// Kategori süzgeç düğmeleri: Tümü, Kategorisiz ve ayda geçen kategoriler.
fn category_chips<'a>(
    snapshot: &'a Snapshot,
    active: &CategoryFilter,
    palette: Palette,
) -> Element<'a, Message> {
    let chip = |label: &'a str, filter: CategoryFilter| {
        let is_active = *active == filter;
        button(text(label).size(size::SMALL).font(theme::SANS_MEDIUM))
            .padding(Padding::from([4.0, 10.0]))
            .on_press(Message::FilterCategory(filter))
            .style(theme::chip(palette, is_active))
    };

    let mut chips = row![
        chip("Tümü", CategoryFilter::All),
        chip("Kategorisiz", CategoryFilter::Uncategorized),
    ]
    .spacing(space::S);
    for category in table::categories(snapshot.table.transactions()) {
        // [OGREN] `category.clone()` burada gerçekten gerekli: mesaj (`FilterCategory`) düğmenin
        // içinde SAKLANIR ve her tıklamada kopyalanır; ödünç alınmış bir `&Category` taşıyamaz,
        // çünkü mesajlar `'static` olmalı (bkz. M13, `Message` neden `Clone`). Kategori sayısı kadar
        // küçük bir kopya, her çizimde.
        chips = chips.push(chip(
            category.name(),
            CategoryFilter::Only(category.clone()),
        ));
    }
    // `wrap`: sığmayan düğmeler alt satıra geçer (kategori çoksa yatay taşma olmaz).
    chips.wrap().vertical_spacing(space::S).into()
}

/// Hangi isteğe bağlı sütunlar gösteriliyor (başlık ve satırlar aynı değeri kullanır).
#[derive(Debug, Clone, Copy)]
struct Columns {
    category: bool,
}

/// Tablo: sabit başlık + yalnızca görünen satırları üreten kaydırma alanı.
fn transaction_table<'a>(
    state: &'a State,
    snapshot: &Snapshot,
    rows: &[&'a Transaction],
    columns: Columns,
    palette: Palette,
) -> Element<'a, Message> {
    let sort = state.table.query.sort;
    let header_cell = |label: &'static str, column: Option<SortColumn>, width: Length, align| {
        let arrow = match column {
            Some(column) if column == sort.column => match sort.direction {
                Direction::Ascending => " ↑",
                Direction::Descending => " ↓",
            },
            _ => "",
        };
        let label = text(format!("{label}{arrow}"))
            .size(size::SMALL)
            .font(theme::SANS_MEDIUM)
            .color(palette.secondary)
            .width(Length::Fill)
            .align_x(align);
        match column {
            Some(column) => button(label)
                .padding(0)
                .width(width)
                .on_press(Message::SortBy(column))
                .style(theme::nav_button(palette, false))
                .into(),
            None => Element::from(container(label).width(width)),
        }
    };
    let mut header_row = row![
        header_cell(
            "Tarih",
            Some(SortColumn::Date),
            Length::Fixed(DATE_WIDTH),
            Alignment::Start
        ),
        header_cell("Açıklama", None, Length::Fill, Alignment::Start),
    ];
    if columns.category {
        header_row = header_row.push(header_cell(
            "Kategori",
            None,
            Length::Fixed(CATEGORY_WIDTH),
            Alignment::Start,
        ));
    }
    header_row = header_row.push(header_cell(
        "Tutar",
        Some(SortColumn::Amount),
        Length::Fixed(AMOUNT_WIDTH),
        Alignment::End,
    ));
    let header = column![
        header_row.spacing(space::M).padding(Padding {
            top: space::S,
            right: space::S + SCROLLBAR_GUTTER,
            bottom: space::S,
            left: space::S,
        }),
        hline(palette.ink),
    ];

    if rows.is_empty() {
        let (title, hint) = if snapshot.table.transactions().is_empty() {
            (
                "Bu ayda işlem yok.",
                "Ay seçiciyle başka bir aya geçebilirsin.",
            )
        } else {
            (
                "Bu süzgeçle eşleşen işlem yok.",
                "Aramayı temizlemek için Esc'e bas, \"Tümü\" süzgecini seç ya da \"En az\" kutusunu boşalt.",
            )
        };
        return column![
            header,
            container(
                column![
                    text(title)
                        .font(theme::SANS_SEMIBOLD)
                        .size(size::BODY)
                        .color(palette.ink),
                    text(hint).size(size::SMALL).color(palette.secondary),
                ]
                .spacing(space::XS)
            )
            .padding(Padding::from([space::L, space::S])),
        ]
        .width(Length::Fill)
        .into();
    }

    // Satır penceresi: yalnızca görünen satırlar (+ fazlası) kurulur; üstte ve altta kalanların
    // yerini aynı yükseklikte boşluk tutar (bkz. `table::visible_rows`, ADR 0022).
    let window = table::visible_rows(rows.len(), state.table.viewport);
    let above = table::row_top(window.start);
    let below = table::row_top(rows.len()) - table::row_top(window.end);

    let mut body = column![Space::new().height(above)];
    // `get(range)`: aralık dışındaysa panik yerine `None`; `unwrap_or_default` boş dilim verir.
    for transaction in rows.get(window).unwrap_or_default() {
        let is_selected = state.table.selected == Some(transaction.id);
        body = body.push(table_row(transaction, is_selected, columns, palette));
    }
    body = body
        .push(Space::new().height(below))
        .padding(Padding::ZERO.right(SCROLLBAR_GUTTER));

    let scroll = scrollable(body)
        .id(TABLE_ID)
        .on_scroll(|viewport| {
            Message::TableScrolled(Viewport {
                offset: viewport.absolute_offset().y,
                height: viewport.bounds().height,
            })
        })
        .height(Length::Fill);

    column![header, scroll]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Tek bir tablo satırı. Yüksekliği tam `ROW_HEIGHT`: satır penceresi hesabı buna dayanır.
fn table_row<'a>(
    transaction: &'a Transaction,
    selected: bool,
    columns: Columns,
    palette: Palette,
) -> Element<'a, Message> {
    let amount = format::amount(transaction.amount, Sign::NegativeOnly, false);
    let amount_color = if transaction.amount.is_negative() {
        palette.ink
    } else {
        palette.income
    };
    let category: Element<'a, Message> = match &transaction.category {
        Some(category) => text(category.name())
            .size(size::SMALL)
            .color(palette.secondary)
            .into(),
        None => text("Kategorisiz")
            .size(size::SMALL)
            .font(theme::SANS_MEDIUM)
            .color(palette.warning)
            .into(),
    };

    let mut cells = row![
        text(format::short_date(transaction.date))
            .font(theme::MONO)
            .size(size::SMALL)
            .color(palette.secondary)
            .width(DATE_WIDTH),
        text(transaction.description.as_str())
            .font(theme::MONO)
            .size(size::BODY)
            .color(palette.ink)
            .wrapping(text::Wrapping::None)
            .width(Length::Fill),
    ];
    if columns.category {
        cells = cells.push(container(category).width(CATEGORY_WIDTH).clip(true));
    }
    let cells = cells
        .push(
            rich_text([
                span(amount.main).color(amount_color),
                span(amount.cents).color(palette.tertiary),
            ])
            .font(theme::MONO)
            .size(size::BODY)
            .width(AMOUNT_WIDTH)
            .align_x(Alignment::End)
            .on_link_click(never),
        )
        .spacing(space::M)
        .padding(Padding::from([0.0, space::S]))
        .align_y(Alignment::Center)
        .height(table::ROW_HEIGHT - 1.0)
        .clip(true);

    column![
        button(cells)
            .padding(0)
            .width(Length::Fill)
            .on_press(Message::Select(transaction.id))
            .style(theme::table_row(palette, selected)),
        hline(palette.hairline),
    ]
    .into()
}

/// Ayrıntı paneli: seçili işlem ve kategorisinin nedeni.
fn detail<'a>(
    transaction: &'a Transaction,
    rules: &'a RuleSet,
    palette: Palette,
) -> Element<'a, Message> {
    let amount = format::amount(transaction.amount, Sign::NegativeOnly, true);
    let amount_color = if transaction.amount.is_negative() {
        palette.ink
    } else {
        palette.income
    };
    let label = |content: &'static str| text(content).size(size::SMALL).color(palette.secondary);

    let (category, category_color) = match &transaction.category {
        Some(category) => (category.name(), palette.ink),
        None => ("Kategorisiz", palette.warning),
    };

    let mut panel = column![
        row![
            text("Ayrıntı")
                .font(theme::SANS_SEMIBOLD)
                .size(size::BODY)
                .color(palette.ink)
                .width(Length::Fill),
            button(text("Kapat  Enter").size(size::SMALL))
                .padding(Padding::from([2.0, 8.0]))
                .on_press(Message::ToggleDetail)
                .style(theme::secondary_button(palette)),
        ]
        .align_y(Alignment::Center),
        hline(palette.rule),
        text(format::long_date(transaction.date))
            .size(size::SMALL)
            .color(palette.secondary),
        text(transaction.description.as_str())
            .font(theme::MONO)
            .size(size::EMPHASIS)
            .color(palette.ink),
        rich_text([
            span(amount.main).color(amount_color),
            span(amount.cents).color(palette.tertiary),
        ])
        .font(theme::MONO_MEDIUM)
        .size(size::FIGURE_M)
        .on_link_click(never),
        hline(palette.hairline),
        label("Kategori"),
        text(category)
            .font(theme::SANS_MEDIUM)
            .size(size::BODY)
            .color(category_color),
        label("Neden bu kategori?"),
        text(reason_text(transaction, rules))
            .size(size::BODY)
            .color(palette.ink),
    ]
    .spacing(space::S);

    if let Some(original) = &transaction.original {
        panel = panel.push(label("Orijinal tutar")).push(
            text(original.to_string())
                .font(theme::MONO)
                .size(size::BODY)
                .color(palette.ink),
        );
    }

    panel = panel
        .push(hline(palette.hairline))
        .push(
            text(format!("Kayıt no: {}", transaction.id))
                .font(theme::MONO)
                .size(size::SMALL)
                .color(palette.tertiary),
        )
        .push(
            text("j / k: önceki ve sonraki işlem")
                .size(size::LABEL)
                .color(palette.tertiary),
        );

    container(panel).width(DETAIL_WIDTH).into()
}

/// "Neden bu kategori?" sorusunun cevabı (`table::reason`).
fn reason_text(transaction: &Transaction, rules: &RuleSet) -> String {
    match table::reason(transaction, rules) {
        Reason::Rule(found) => format!("Kural: {found}."),
        Reason::Differs(found) => format!(
            "Bugünkü kurallar \"{}\" diyor ({found}). Bu işlem elle ya da eski kurallarla \
             sınıflandırılmış.",
            found.category
        ),
        Reason::Manual => "Hiçbir kural eşleşmiyor; kategori elle atanmış.".to_string(),
        Reason::NowMatches(found) => format!(
            "Kategorisiz kaydedilmiş, ama bugün bir kural eşleşiyor: \"{}\" ({found}).",
            found.category
        ),
        Reason::NoRule => "Hiçbir kural eşleşmedi.".to_string(),
    }
}

/// Üst çubuğun altındaki bildirim şeridi (kayıt, geri alma, hata).
fn notice_bar<'a>(notice: &'a Notice, palette: Palette) -> Element<'a, Message> {
    let mut line = row![
        text(notice.text.as_str())
            .size(size::BODY)
            .width(Length::Fill),
    ]
    .spacing(space::S)
    .align_y(Alignment::Center);
    if notice.undoable {
        line = line.push(
            button(text("Geri al   Ctrl+Z").size(size::SMALL))
                .padding(Padding::from([3.0, 10.0]))
                .on_press(Message::Undo)
                .style(theme::secondary_button(palette)),
        );
    }
    line = line.push(
        button(text("Kapat").size(size::SMALL))
            .padding(Padding::from([3.0, 10.0]))
            .on_press(Message::DismissNotice)
            .style(theme::nav_button(palette, false)),
    );
    container(
        container(line)
            .padding(Padding::from([6.0, 12.0]))
            .width(Length::Fill)
            .style(theme::notice(palette, notice.error)),
    )
    .padding(Padding {
        top: space::M,
        right: space::PAGE,
        bottom: 0.0,
        left: space::PAGE,
    })
    .into()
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
            "Walleteria banka ekstreni okur, harcamaları senin kurallarınla sınıflar ve ay bitmeden \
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
