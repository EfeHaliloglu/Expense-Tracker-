//! Kurallar ekranının görünümü: kurallar denenme sırasıyla bir tabloda, sağda "Bir açıklama dene".
//!
//! `view`'ın alt modülü. Ekran salt okunur: ADR 0007'deki "ilk eşleşen kazanır" kuralını görünür
//! kılar. Kazananı ve sırası gelmeyenleri çekirdekteki `RuleSet::trace` söyler. Tasarım:
//! docs/tasarim/EKRANLAR.md §6.

use std::path::Path;

use super::{hline, vline};

use iced::widget::{Space, column, container, rich_text, row, scrollable, span, text, text_input};
use iced::{Alignment, Color, Element, Length, Padding, never};

use cuzdan_core::month::YearMonth;
use cuzdan_core::rules::{MatchKind, RankedMatch, Rule, RuleSet, Trace};

use crate::format;
use crate::state::Message;
use crate::theme::{self, Palette, size, space};

/// Deneme kutusunun kimliği (`/` odağı buraya verir).
pub const PROBE_ID: &str = "kurallar-deneme";

/// Sağdaki deneme panelinin genişliği.
const PANEL_WIDTH: f32 = 300.0;

// Sütun genişlikleri. "Kural" sütunu (kategori + eşleşme + deneme sonucu) kalan yeri alır.
// [TASARIM] EKRANLAR §6 altı sütun sayıyordu (#, Kategori, Öncelik, Eşleşme, Bu ay, Deneme).
// Ekran denemesinde en küçük pencerede Eşleşme sütununa ~100 px kaldı ve kalıplar her virgülde
// alt satıra kaydı. Kategori, eşleşme ve deneme sonucu tek hücrede iki satır oldu; sabit genişlikli
// sütunlar yalnızca sayılar.
const INDEX_WIDTH: f32 = 28.0;
const PRIORITY_WIDTH: f32 = 56.0;
const COUNT_WIDTH: f32 = 56.0;

/// Bir kuralın denemedeki sonucu (tablonun son sütunu ve satır rengi).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// Deneme yok ya da bu kural eşleşmedi.
    None,
    /// Kategoriyi bu kural veriyor.
    Wins,
    /// Eşleşiyor ama önündeki bir kural kazandı.
    Shadowed,
}

/// Kurallar ekranı.
pub fn screen<'a>(
    rules: &'a RuleSet,
    counts: Option<&'a [usize]>,
    probe: &'a str,
    month: YearMonth,
    rules_path: &'a Path,
    palette: Palette,
) -> Element<'a, Message> {
    // [OGREN] `then(|| ..)`: koşul doğruysa closure'u çalıştırıp `Some` döner. Boş deneme için
    // `trace` hiç çağrılmaz. `Trace<'a>` kurallardan ödünç alır (`'a`); deneme metni ise yalnızca
    // normalize edilip kopyalanır, bu yüzden `probe`'un ömrü sonuca bulaşmaz.
    let trace = (!probe.trim().is_empty()).then(|| rules.trace(probe));

    row![
        container(rule_table(
            rules,
            counts,
            trace.as_ref(),
            month,
            rules_path,
            palette
        ))
        .width(Length::Fill)
        .height(Length::Fill),
        vline(palette.rule),
        container(probe_panel(probe, trace, palette))
            .width(PANEL_WIDTH)
            .height(Length::Fill),
    ]
    .spacing(space::XL)
    .height(Length::Fill)
    .into()
}

/// Soldaki tablo: üstte özet satırı, sabit başlık, altında kayan kural satırları.
fn rule_table<'a>(
    rules: &'a RuleSet,
    counts: Option<&'a [usize]>,
    trace: Option<&Trace<'a>>,
    month: YearMonth,
    rules_path: &'a Path,
    palette: Palette,
) -> Element<'a, Message> {
    // Yalnızca dosya adı: tam yol en küçük pencerede satırı bölüyordu. Yol `cuzdan gui --kurallar`
    // ile verilir; kullanıcı onu zaten biliyor.
    let name = rules_path.file_name().map_or_else(
        || rules_path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let file = text(format!("{name} · {} kural", rules.len()))
        .font(theme::MONO)
        .size(size::SMALL)
        .color(palette.secondary);

    if rules.is_empty() {
        return column![
            file,
            text("Kural yok: dosya bulunamadı ya da boş. Kategorisiz ekranında kaydedilen ilk kural bu dosyayı oluşturur.")
                .size(size::BODY)
                .color(palette.ink),
        ]
        .spacing(space::M)
        .into();
    }

    let mut summary = column![file].spacing(space::XS);
    if let Some(counts) = counts {
        let caught: usize = counts.iter().sum();
        let idle = counts.iter().filter(|count| **count == 0).count();
        summary = summary.push(
            text(format!(
                "{}: {caught} işlem bir kurala takıldı; {idle} kural hiç kazanmadı.",
                format::month_title(month)
            ))
            .size(size::BODY)
            .color(palette.ink),
        );
    }

    let mut rows = column![];
    for (index, rule) in rules.rules().iter().enumerate() {
        let verdict = verdict_of(index, trace);
        // `get`: sayılar başka bir kural kümesinden kalmışsa (olmamalı) satır yine çizilir.
        let count = counts.and_then(|counts| counts.get(index).copied());
        rows = rows.push(rule_row(index, rule, count, verdict, palette));
        rows = rows.push(hline(palette.hairline));
    }

    column![
        summary,
        Space::new().height(space::S),
        header(palette),
        hline(palette.rule),
        scrollable(rows.padding(Padding::ZERO.right(space::M))).height(Length::Fill),
    ]
    .spacing(space::XS)
    .into()
}

fn verdict_of(index: usize, trace: Option<&Trace<'_>>) -> Verdict {
    let Some(trace) = trace else {
        return Verdict::None;
    };
    if trace.winner().is_some_and(|winner| winner.index == index) {
        Verdict::Wins
    } else if trace.shadowed().iter().any(|ranked| ranked.index == index) {
        Verdict::Shadowed
    } else {
        Verdict::None
    }
}

fn header<'a>(palette: Palette) -> Element<'a, Message> {
    let label = |content: &'static str| {
        text(content)
            .font(theme::SANS_MEDIUM)
            .size(size::LABEL)
            .color(palette.secondary)
    };
    container(
        row![
            label("#").width(INDEX_WIDTH),
            label("Kural").width(Length::Fill),
            label("Öncelik")
                .width(PRIORITY_WIDTH)
                .align_x(Alignment::End),
            label("Bu ay").width(COUNT_WIDTH).align_x(Alignment::End),
        ]
        .spacing(space::M),
    )
    .padding(Padding::from([4.0, 8.0]).right(8.0 + space::M))
    .into()
}

fn rule_row<'a>(
    index: usize,
    rule: &'a Rule,
    count: Option<usize>,
    verdict: Verdict,
    palette: Palette,
) -> Element<'a, Message> {
    // [TASARIM] Sıfır kırmızı: bu ay hiç kazanmayan kural ya gereksiz ya da önündeki bir kural
    // onu hep gölgeliyor. İkisi de kullanıcının bakması gereken bir şey (EKRANLAR §6).
    let (count_text, count_color) = match count {
        Some(0) => ("0".to_string(), palette.danger),
        Some(count) => (count.to_string(), palette.ink),
        None => ("–".to_string(), palette.tertiary),
    };

    let mut title = row![
        text(rule.category.name())
            .font(theme::SANS_MEDIUM)
            .size(size::BODY)
            .color(palette.ink),
    ]
    .spacing(space::S)
    .align_y(Alignment::Center);
    let background = match verdict {
        Verdict::None => palette.background,
        Verdict::Wins => {
            title = title.push(verdict_badge("kazanır", palette.background, palette.ink));
            palette.selected
        }
        Verdict::Shadowed => {
            title = title.push(verdict_badge(
                "eşleşirdi, sırası gelmedi",
                palette.warning,
                palette.background,
            ));
            palette.warning_background
        }
    };

    let line = row![
        text(format!("{}", index + 1))
            .font(theme::MONO)
            .size(size::SMALL)
            .color(palette.tertiary)
            .width(INDEX_WIDTH),
        column![title, matcher_text(rule, palette)]
            .spacing(2)
            .width(Length::Fill),
        text(rule.priority.to_string())
            .font(theme::MONO)
            .size(size::SMALL)
            .color(palette.secondary)
            .width(PRIORITY_WIDTH)
            .align_x(Alignment::End),
        text(count_text)
            .font(theme::MONO)
            .size(size::SMALL)
            .color(count_color)
            .width(COUNT_WIDTH)
            .align_x(Alignment::End),
    ]
    .spacing(space::M)
    .align_y(Alignment::Center);

    container(line)
        .padding(Padding::from([7.0, 8.0]))
        .width(Length::Fill)
        .style(theme::fill(background))
        .into()
}

fn verdict_badge<'a>(label: &'static str, color: Color, background: Color) -> Element<'a, Message> {
    container(text(label).size(size::LABEL).font(theme::SANS_MEDIUM))
        .padding(Padding::from([1.0, 6.0]))
        .style(theme::badge(color, background))
        .into()
}

/// "içeriyor  migros, a101": tür gri, kalıplar eş aralıklı yazıyla.
fn matcher_text<'a>(rule: &'a Rule, palette: Palette) -> Element<'a, Message> {
    rich_text([
        span(kind_label(rule.matcher.kind())).color(palette.secondary),
        span("  "),
        span(rule.matcher.patterns().join(", "))
            .font(theme::MONO)
            .color(palette.ink),
    ])
    .size(size::SMALL)
    .width(Length::Fill)
    .on_link_click(never)
    .into()
}

fn kind_label(kind: MatchKind) -> &'static str {
    match kind {
        MatchKind::Contains => "içeriyor",
        MatchKind::StartsWith => "ile başlıyor",
        MatchKind::Regex => "düzenli ifade",
    }
}

/// Sağdaki panel: deneme kutusu ve sonucu.
fn probe_panel<'a>(
    probe: &'a str,
    trace: Option<Trace<'a>>,
    palette: Palette,
) -> Element<'a, Message> {
    let mut panel = column![
        text("Bir açıklama dene")
            .font(theme::SANS_SEMIBOLD)
            .size(size::BODY)
            .color(palette.ink),
        text_input("ör. MİGROS ATAŞEHİR", probe)
            .id(PROBE_ID)
            .on_input(Message::ProbeChanged)
            .padding(Padding::from([7.0, 10.0]))
            .size(size::BODY)
            .font(theme::MONO)
            .style(theme::input(palette, false)),
    ]
    .spacing(space::S);

    let Some(trace) = trace else {
        panel = panel.push(
            text(
                "Kurallar tablodaki sırayla denenir ve ilk eşleşen kazanır: önce büyük öncelik, \
                 eşitse dosyada önce yazılan. Bir açıklama yazınca hangi kuralın kazandığını ve \
                 hangilerinin eşleşip sırası gelmediğini burada görürsün.",
            )
            .size(size::SMALL)
            .color(palette.secondary),
        );
        panel = panel.push(
            text("Kısayol: /   ·   Esc: temizle")
                .size(size::LABEL)
                .color(palette.tertiary),
        );
        return panel.into();
    };

    panel = panel.push(
        column![
            text("Kuralların gördüğü metin (normalize edilmiş)")
                .size(size::LABEL)
                .color(palette.tertiary),
            // [OGREN] `clone`: `trace` bu fonksiyonun YEREL değeri, widget ağacı ise `'a` boyunca
            // yaşayacak veri ister. Kısa bir metnin kopyası, yerel değere referans tutmaya
            // çalışmaktan (E0515) doğru çözüm.
            container(
                text(trace.normalized.clone())
                    .font(theme::MONO)
                    .size(size::SMALL)
                    .color(palette.ink),
            )
            .padding(space::S)
            .width(Length::Fill)
            .style(theme::panel(palette)),
        ]
        .spacing(space::XS),
    );

    panel = match trace.winner() {
        Some(winner) => panel.push(outcome_box(
            "Kazanan",
            winner,
            palette.ink,
            palette.selected,
        )),
        None => panel.push(
            text("Hiçbir kural eşleşmedi: işlem kategorisiz kalır.")
                .size(size::BODY)
                .color(palette.ink),
        ),
    };
    for shadowed in trace.shadowed() {
        panel = panel.push(outcome_box(
            "Eşleşirdi, sırası gelmedi",
            shadowed,
            palette.warning,
            palette.warning_background,
        ));
    }
    panel.into()
}

/// "Kazanan · #3 Market" ve altında nedeni.
fn outcome_box<'a>(
    title: &'static str,
    ranked: &RankedMatch<'a>,
    color: Color,
    background: Color,
) -> Element<'a, Message> {
    container(
        column![
            text(format!(
                "{title} · #{} {}",
                ranked.index + 1,
                ranked.found.category
            ))
            .font(theme::SANS_MEDIUM)
            .size(size::BODY)
            .color(color),
            text(ranked.found.to_string())
                .size(size::SMALL)
                .color(color),
        ]
        .spacing(2),
    )
    .padding(Padding::from([6.0, 10.0]))
    .width(Length::Fill)
    .style(theme::fill(background))
    .into()
}
