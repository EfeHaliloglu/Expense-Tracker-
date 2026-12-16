//! Tasarım token'ları ve widget stilleri: `docs/tasarim/TOKENLAR.md` belgesinin Rust karşılığı.
//!
//! Görünüm kodu hiçbir yerde ham renk ya da boyut yazmaz, buradaki adları kullanır. Böylece
//! tasarım belgesi ile kod arasında tek bir eşleme noktası kalır ve koyu tema (M18) yalnızca
//! başka bir `Palette` değeri seçmek demektir.

use std::sync::LazyLock;

use iced::font::{Family, Weight};
use iced::widget::{button, checkbox, container, text_input};
use iced::{Background, Border, Color, Font, Theme};

// [OGREN] `const fn`: derleme zamanında çalıştırılabilen fonksiyon. Aşağıdaki `LIGHT` ve `DARK`
// sabitleri bu fonksiyonla kurulur; yani renkler programın içine hazır değer olarak gömülür,
// çalışma zamanında hiçbir hesap yapılmaz. `const fn` içinde yalnızca derleyicinin önceden
// hesaplayabildiği işlemler (aritmetik, `as` dönüşümü, başka `const fn` çağrısı) olabilir.
// [KIYAS] C#'taki `const` yalnızca ilkel tipler için çalışır (`const Color` yazamazsın, `static
// readonly` gerekir). Rust'ta `const fn` sayesinde kendi tipin de derleme zamanı sabiti olabilir.
/// `0xRRGGBB` biçimindeki onaltılık değeri renge çevirir (belgedeki `#24507A` yazımıyla birebir).
const fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Bir temanın renkleri. Alan adları `TOKENLAR.md`'deki Türkçe token adlarının İngilizcesidir
/// (`zemin` → `background`, `murekkep` → `ink`, `vurgu` → `accent` ...).
// [OGREN] `Copy` türetmek: `Palette` yalnızca renklerden (dört `f32`) oluşur, bit bit
// kopyalamak ucuzdur. Böylece stil closure'larına `move` ile değer olarak verilebilir ve
// ödünç alma (borrowing) ömürleriyle uğraşmayız (bkz. `primary_button`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// `zemin`: pencere zemini ("kâğıt").
    pub background: Color,
    /// `yuzey`: giriş kutuları, arama.
    pub surface: Color,
    /// `kenar`: kenar çubuğu zemini.
    pub sidebar: Color,
    /// `secili`: seçili satır, etkin menü öğesi, üzerine gelme.
    pub selected: Color,
    /// `cizgi`: bölüm çizgisi, kenarlık.
    pub rule: Color,
    /// `ince`: tablo satır çizgisi, gösterge rayı.
    pub hairline: Color,
    /// `murekkep`: ana metin.
    pub ink: Color,
    /// `ikincil`: etiket, açıklama.
    pub secondary: Color,
    /// `ucuncul`: kuruş, kısayol ipucu, eksen yazısı.
    pub tertiary: Color,
    /// `pasif`: YALNIZCA devre dışı öğeler (kontrastı metin eşiğinin altında).
    pub disabled: Color,
    /// `vurgu`: birincil düğme, bağlantı, odak.
    pub accent: Color,
    /// `vurgu_ustu`: vurgu zeminindeki yazı.
    pub on_accent: Color,
    /// `gelir`: gelir ve artı net.
    pub income: Color,
    /// `uyari`: %80 eşiği yazısı.
    pub warning: Color,
    /// `uyari_zemin`: %80 eşiği rozet zemini.
    pub warning_background: Color,
    /// `asim`: %100 eşiği yazısı.
    pub danger: Color,
    /// `asim_zemin`: %100 eşiği rozet zemini.
    pub danger_background: Color,
    /// `uyari_dolgu`: bütçe göstergesinin %80–100 arasındaki dolgusu (grafik işareti, yazı değil).
    pub warning_fill: Color,
    /// Kategori paleti; sıra `CATEGORY_NAMES` ile aynı.
    pub categories: [Color; 7],
    /// Kategorisiz harcamaların grafik rengi (kesikli kenarla birlikte kullanılır).
    pub uncategorized: Color,
}

/// Açık tema ("kâğıt ve mürekkep").
pub const LIGHT: Palette = Palette {
    background: rgb(0xF6F4EF),
    surface: rgb(0xFBFAF7),
    sidebar: rgb(0xEFECE5),
    selected: rgb(0xE4E0D6),
    rule: rgb(0xDDD8CE),
    hairline: rgb(0xE8E4DC),
    ink: rgb(0x1D1C1A),
    secondary: rgb(0x5E5A52),
    tertiary: rgb(0x6E6960),
    disabled: rgb(0xA8A39A),
    accent: rgb(0x24507A),
    on_accent: rgb(0xFFFFFF),
    income: rgb(0x2E6B4F),
    warning: rgb(0x7A4F00),
    warning_background: rgb(0xF7EBD2),
    danger: rgb(0x9E2A1F),
    danger_background: rgb(0xF6E1DC),
    warning_fill: rgb(0xB07A12),
    categories: [
        rgb(0x2F6690),
        rgb(0x8E4A1F),
        rgb(0x3A7D44),
        rgb(0x8E5572),
        rgb(0x4F8A8B),
        rgb(0xA3741F),
        rgb(0x5D6B7A),
    ],
    uncategorized: rgb(0x857F75),
};

/// Koyu tema. M18'de Ayarlar ekranından seçilecek; değerler şimdiden belgeyle eşleşsin diye burada.
pub const DARK: Palette = Palette {
    background: rgb(0x171614),
    surface: rgb(0x1F1E1B),
    sidebar: rgb(0x121110),
    selected: rgb(0x2B2926),
    rule: rgb(0x36332F),
    hairline: rgb(0x2A2825),
    ink: rgb(0xEDE9E2),
    secondary: rgb(0xB3AEA4),
    tertiary: rgb(0x9C978D),
    disabled: rgb(0x6F6A62),
    accent: rgb(0x8DB4DD),
    on_accent: rgb(0x10202F),
    income: rgb(0x86C4A4),
    warning: rgb(0xE8BC6A),
    warning_background: rgb(0x3A2E17),
    danger: rgb(0xF29A8E),
    danger_background: rgb(0x3D1F1B),
    warning_fill: rgb(0xD9A441),
    categories: [
        rgb(0x6FA0C8),
        rgb(0xD48A55),
        rgb(0x6DB27A),
        rgb(0xC08BA5),
        rgb(0x7DB8B8),
        rgb(0xD9AE5C),
        rgb(0x93A1B0),
    ],
    uncategorized: rgb(0x6E6A63),
};

/// iced'in kendi temasına çevrilmiş açık palet (kaydırma çubuğu, metin seçimi, varsayılan yazı).
pub static LIGHT_THEME: LazyLock<Theme> = LazyLock::new(|| iced_theme("Walleteria açık", LIGHT));

/// iced'in kendi temasına çevrilmiş koyu palet.
pub static DARK_THEME: LazyLock<Theme> = LazyLock::new(|| iced_theme("Walleteria koyu", DARK));

// [TASARIM] Kendi widget stillerimiz renkleri `Palette`'ten alır; ama rengi açıkça verilmeyen her
// şey (düz `text`, kaydırma çubuğu, `text_input` seçimi) iced'in temasından gelir. Koyu temada
// bunlar açık kalmasın diye iced'e de aynı renklerden bir tema kuruyoruz: tek kaynak `Palette`.
fn iced_theme(name: &'static str, palette: Palette) -> Theme {
    Theme::custom(
        name,
        iced::theme::Palette {
            background: palette.background,
            text: palette.ink,
            primary: palette.accent,
            success: palette.income,
            warning: palette.warning,
            danger: palette.danger,
        },
    )
}

// --- Kategori renkleri --------------------------------------------------------------------

/// Paletteki renklerin ait olduğu kategoriler (TOKENLAR.md, "Kategori paleti").
pub const CATEGORY_NAMES: [&str; 7] = [
    "Market",
    "Faturalar",
    "Yeme-İçme",
    "Eğlence",
    "Ulaşım",
    "Sağlık",
    "Abonelikler",
];

/// Bir kategorinin grafik rengi. Tanınan adlar tablodaki rengi alır; diğerleri adlarından
/// türetilen sabit bir rengi.
///
/// [TASARIM] Belge "yeni bir kategori sıradaki rengi alır" diyor. "Sıra" ekrandaki sıra olsaydı
/// renk aydan aya değişirdi (bu ay 3. olan Kira geçen ay 5.'ydi); kullanıcı rengi kategoriyle
/// eşleştirmeyi öğrenemezdi. Bu yüzden sıra, adın baytlarından hesaplanan sabit bir sayıdır:
/// aynı ad her ay, her ekranda aynı rengi alır. Renk hiçbir zaman tek başına anlam taşımaz,
/// yanında hep kategori adı yazılıdır; iki kategorinin aynı rengi alması bu yüzden sorun değildir.
/// Kullanıcının rengi kendisinin seçmesi Fikir Havuzu'nda.
pub fn category_color(palette: Palette, name: &str) -> Color {
    let index = CATEGORY_NAMES
        .iter()
        .position(|known| *known == name)
        .unwrap_or_else(|| stable_index(name, palette.categories.len()));
    palette
        .categories
        .get(index)
        .copied()
        .unwrap_or(palette.secondary)
}

// [OGREN] `wrapping_mul`/`wrapping_add`: taşma olunca başa sarar. Rust'ta `+` ve `*` hata
// ayıklama (debug) derlemesinde taşınca PANİK eder; sürüm (release) derlemesinde sessizce sarar.
// Burada sarmak istenen davranış (bir özet/hash hesabı) olduğu için bunu açıkça yazıyoruz;
// böylece iki derleme de aynı sonucu verir.
/// Adın baytlarından `0..count` aralığında sabit bir sayı (basit bir polinom hash).
fn stable_index(name: &str, count: usize) -> usize {
    let hash = name.bytes().fold(0_usize, |acc, byte| {
        acc.wrapping_mul(31).wrapping_add(usize::from(byte))
    });
    hash.checked_rem(count).unwrap_or(0)
}

// --- Yazı tipleri -------------------------------------------------------------------------

// [OGREN] `include_bytes!` dosyayı DERLEME ZAMANINDA okuyup programın içine `&'static [u8]`
// olarak gömer. Yol, bu kaynak dosyanın bulunduğu klasöre göredir. Sonuç: çalıştırılabilir dosya
// yazı tiplerini kendi içinde taşır, kullanıcının bilgisayarında kurulu olmaları gerekmez.
// `'static` ömrü "program çalıştığı sürece geçerli" demektir; gömülü veri hiç silinmez.
// [DIKKAT] Gömülü her dosya ikili boyutunu büyütür (beş dosya ≈ 1 MB). Ağırlık eklemeden önce
// gerçekten kullanıldığından emin ol.
/// Uygulamaya gömülen yazı tipi dosyaları (lisans: `assets/fonts/OFL.txt`).
pub const FONT_FILES: [&[u8]; 5] = [
    include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf"),
];

// [OGREN] `..SANS` yapı güncelleme sözdizimi (struct update syntax): "kalan alanları SANS'tan al".
// JavaScript'teki `{ ...sans, weight: 'medium' }` yayma (spread) yazımına benzer.
/// Arayüz yazı tipi, normal kalınlık (`govde`).
pub const SANS: Font = Font {
    family: Family::Name("IBM Plex Sans"),
    ..Font::DEFAULT
};
/// Arayüz yazı tipi, orta kalınlık (etiketler, menüde etkin öğe değil).
pub const SANS_MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..SANS
};
/// Arayüz yazı tipi, yarı kalın (başlıklar).
pub const SANS_SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..SANS
};
/// Eş genişlikli yazı tipi: tutarlar ve banka açıklamaları.
pub const MONO: Font = Font {
    family: Family::Name("IBM Plex Mono"),
    ..Font::DEFAULT
};
/// Eş genişlikli, orta kalınlık: özet şeridindeki büyük tutarlar.
pub const MONO_MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..MONO
};

/// Yazı boyutları (piksel). Adlar `TOKENLAR.md` "Yazı" tablosundan.
pub mod size {
    /// `baslik_xl`: ilk açılış başlığı.
    pub const TITLE_XL: f32 = 28.0;
    /// `rakam_l`: özet şeridindeki tutarlar.
    pub const FIGURE_L: f32 = 26.0;
    /// `rakam_m`: seçili işlem tutarı.
    pub const FIGURE_M: f32 = 22.0;
    /// `ekran`: üst çubuktaki ekran adı.
    pub const SCREEN: f32 = 18.0;
    /// `vurgulu`: önemli tek satır.
    pub const EMPHASIS: f32 = 15.0;
    /// `govde` ve `tutar`: varsayılan metin.
    pub const BODY: f32 = 13.0;
    /// `ikincil`: açıklamalar.
    pub const SMALL: f32 = 12.0;
    /// `etiket`: menü grup adı, kısayol ipucu.
    pub const LABEL: f32 = 11.0;
}

/// Boşluk ölçeği (`4 8 12 16 24 32 48`) ve sabit ölçüler.
pub mod space {
    /// 4 px.
    pub const XS: f32 = 4.0;
    /// 8 px.
    pub const S: f32 = 8.0;
    /// 12 px.
    pub const M: f32 = 12.0;
    /// 16 px.
    pub const L: f32 = 16.0;
    /// 24 px.
    pub const XL: f32 = 24.0;
    /// 32 px.
    pub const XXL: f32 = 32.0;
    /// Ekranın yatay kenar boşluğu (üst çubukla hizalı).
    pub const PAGE: f32 = 28.0;
    /// Kenar çubuğu genişliği.
    pub const SIDEBAR_WIDTH: f32 = 216.0;
    /// Üst çubuk yüksekliği.
    pub const HEADER_HEIGHT: f32 = 56.0;
    /// Düğme ve menü öğesi yüksekliği.
    pub const CONTROL_HEIGHT: f32 = 32.0;
}

/// Köşe yarıçapları: çubuk 2, rozet 4, düğme 6, büyük alan 8.
pub mod radius {
    /// Grafik çubuğu ve gösterge.
    pub const BAR: f32 = 2.0;
    /// Rozet.
    pub const BADGE: f32 = 4.0;
    /// Düğme ve giriş.
    pub const CONTROL: f32 = 6.0;
}

// --- Stil fonksiyonları ---------------------------------------------------------------------

// [OGREN] iced'de bir widget'ın görünümü bir FONKSİYONLA verilir: `button(...).style(f)` ve `f`,
// `Fn(&Theme, Status) -> Style` imzalı olmalıdır. `Status` (Active, Hovered, Pressed, Disabled)
// widget'ın o anki hâlidir; aynı fonksiyon her hâl için doğru stili döndürür.
//
// Aşağıdaki fonksiyonlar stil fonksiyonu ÜRETEN fonksiyonlardır: `impl Fn(...)` döndürürler.
// Dönen closure `palette`'i `move` ile içine alır (kopyalar; `Palette` `Copy`). Böylece closure
// hiçbir şeyi ödünç almaz, ömrü `'static` olur ve widget ağacında istediği kadar yaşayabilir.
// [KIYAS] JavaScript'te `const primaryButton = (palette) => (theme, status) => ({...})` yazmaya
// benzer: dıştaki fonksiyon yapılandırmayı alır, içteki her çizimde çağrılır. C#'ta bir
// `Func<Theme, Status, Style>` döndüren metot. Rust farkı: closure'un neyi yakaladığı (ödünç mü,
// sahiplik mi) tipin parçasıdır; `move` yazmasaydık `palette`'i ödünç alır ve fonksiyon bittiğinde
// yok olacak bir yerel değişkene referans tutmaya çalıştığı için derleme hatası alırdık.

/// Birincil düğme: vurgu zemini, vurgu üstü yazı (ekranda en fazla bir tane).
pub fn primary_button(palette: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let background = match status {
            button::Status::Disabled => palette.disabled,
            button::Status::Hovered | button::Status::Pressed => palette.ink,
            button::Status::Active => palette.accent,
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color: palette.on_accent,
            border: Border::default().rounded(radius::CONTROL),
            ..button::Style::default()
        }
    }
}

/// İkincil düğme: şeffaf zemin, ince kenarlık.
pub fn secondary_button(palette: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (background, text_color, border_color) = match status {
            button::Status::Disabled => (None, palette.disabled, palette.hairline),
            button::Status::Hovered | button::Status::Pressed => {
                (Some(palette.selected), palette.ink, palette.rule)
            }
            button::Status::Active => (None, palette.ink, palette.rule),
        };
        button::Style {
            background: background.map(Background::Color),
            text_color,
            border: Border::default()
                .rounded(radius::CONTROL)
                .width(1)
                .color(border_color),
            ..button::Style::default()
        }
    }
}

/// Kenar çubuğundaki menü öğesi. `active` seçili ekranı gösterir.
pub fn nav_button(
    palette: Palette,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = (active || hovered).then_some(Background::Color(palette.selected));
        button::Style {
            background,
            text_color: palette.ink,
            border: Border::default().rounded(radius::CONTROL),
            ..button::Style::default()
        }
    }
}

/// Giriş kutusu (arama, "en az" tutar). `invalid` ise kenarlık `asim` rengindedir.
pub fn input(
    palette: Palette,
    invalid: bool,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let border_color = match status {
            _ if invalid => palette.danger,
            text_input::Status::Focused { .. } => palette.accent,
            text_input::Status::Hovered => palette.secondary,
            text_input::Status::Active | text_input::Status::Disabled => palette.rule,
        };
        // [TASARIM] Odak göstergesi (M18b, erişilebilirlik): odaktaki kutunun kenarı vurgu
        // renginde VE 2 px. Yalnızca renk değişimi (1 px gri → 1 px mavi) renk körlüğünde ya da
        // düşük parlaklıkta kaçırılabilir; kalınlık ikinci bir ipucu (WCAG 2.4.11/2.4.13).
        let width = if matches!(status, text_input::Status::Focused { .. }) {
            2.0
        } else {
            1.0
        };
        text_input::Style {
            background: Background::Color(palette.surface),
            border: Border::default()
                .rounded(radius::CONTROL)
                .width(width)
                .color(border_color),
            icon: palette.tertiary,
            placeholder: palette.tertiary,
            value: palette.ink,
            selection: palette.selected,
        }
    }
}

/// Süzgeç düğmesi ("çip"): seçiliyse mürekkep zemin, değilse ince kenarlık.
pub fn chip(palette: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (background, text_color, border_color) = if active {
            (Some(palette.ink), palette.background, palette.ink)
        } else if hovered {
            (Some(palette.selected), palette.ink, palette.rule)
        } else {
            (None, palette.ink, palette.rule)
        };
        button::Style {
            background: background.map(Background::Color),
            text_color,
            border: Border::default()
                .rounded(radius::CONTROL)
                .width(1)
                .color(border_color),
            ..button::Style::default()
        }
    }
}

/// Tablo satırı: seçiliyse `secili` zemin, üzerine gelince hafif zemin.
pub fn table_row(
    palette: Palette,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = if selected {
            Some(palette.selected)
        } else if hovered {
            Some(palette.sidebar)
        } else {
            None
        };
        button::Style {
            background: background.map(Background::Color),
            text_color: palette.ink,
            ..button::Style::default()
        }
    }
}

/// Onay kutusu: işaretliyse mürekkep zemin ve zemin renginde tik.
pub fn check(palette: Palette) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style {
    move |_theme, status| {
        let (checked, hovered) = match status {
            checkbox::Status::Active { is_checked } | checkbox::Status::Disabled { is_checked } => {
                (is_checked, false)
            }
            checkbox::Status::Hovered { is_checked } => (is_checked, true),
        };
        let background = if checked {
            palette.ink
        } else {
            palette.surface
        };
        let border_color = if checked || hovered {
            palette.ink
        } else {
            palette.rule
        };
        checkbox::Style {
            background: Background::Color(background),
            icon_color: palette.background,
            border: Border::default()
                .rounded(radius::BADGE)
                .width(1)
                .color(border_color),
            text_color: Some(palette.ink),
        }
    }
}

/// Bildirim şeridi: bilgi için yüzey zemini ve ince kenarlık, hata için `asim` tonları.
pub fn notice(palette: Palette, error: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let (background, text, border) = if error {
            (palette.danger_background, palette.danger, palette.danger)
        } else {
            (palette.surface, palette.ink, palette.rule)
        };
        container::Style {
            background: Some(Background::Color(background)),
            text_color: Some(text),
            border: Border::default()
                .rounded(radius::CONTROL)
                .width(1)
                .color(border),
            ..container::Style::default()
        }
    }
}

/// İçe aktar ekranının bırakma alanı: dosya sürüklenirken vurgu rengiyle kalın kenarlık.
pub fn drop_zone(palette: Palette, hovering: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let (background, border_color, width) = if hovering {
            (palette.selected, palette.accent, 2.0)
        } else {
            (palette.surface, palette.rule, 1.0)
        };
        container::Style {
            background: Some(Background::Color(background)),
            border: Border::default()
                .rounded(radius::CONTROL)
                .width(width)
                .color(border_color),
            ..container::Style::default()
        }
    }
}

/// Kod bloğu ve kural paneli gibi çerçeveli yüzeyler.
pub fn panel(palette: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(palette.surface)),
        border: Border::default()
            .rounded(radius::CONTROL)
            .width(1)
            .color(palette.hairline),
        ..container::Style::default()
    }
}

/// Düz renkli bir alan (pencere zemini, kenar çubuğu, çizgi).
pub fn fill(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

/// Renkli rozet: yazı rengi ve zemin (ör. kategorisiz sayısı, bütçe durumu).
pub fn badge(text: Color, background: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        text_color: Some(text),
        background: Some(Background::Color(background)),
        border: Border::default().rounded(radius::BADGE),
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // [OGREN] Burada `f32` kullanmak doğru: kontrast oranı bir ÖLÇÜM, para değil; yuvarlama hatası
    // 4,5 eşiğinin yanında önemsiz. "Para için asla f64" kuralı tam sayı kuruşu korumak içindir.
    /// WCAG 2 bağıl parlaklığı (relative luminance): sRGB kanalları doğrusal ışığa çevrilip
    /// gözün duyarlılığıyla (yeşil en çok) ağırlıklandırılır.
    fn luminance(color: Color) -> f32 {
        let linear = |channel: f32| {
            if channel <= 0.039_28 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    /// İki rengin kontrast oranı: 1 (aynı) ile 21 (siyah-beyaz) arası.
    fn contrast(a: Color, b: Color) -> f32 {
        let (light, dark) = {
            let (x, y) = (luminance(a), luminance(b));
            if x > y { (x, y) } else { (y, x) }
        };
        (light + 0.05) / (dark + 0.05)
    }

    fn both_themes() -> [(&'static str, Palette); 2] {
        [("açık", LIGHT), ("koyu", DARK)]
    }

    #[test]
    fn contrast_formula_matches_the_known_extremes() {
        assert!((contrast(Color::BLACK, Color::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(LIGHT.ink, LIGHT.ink) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn text_colors_reach_wcag_aa_on_every_background_they_are_used_on() {
        // Metin için 4,5:1 (WCAG AA). Zeminler: pencere, giriş kutusu, kenar çubuğu, seçili satır.
        for (name, palette) in both_themes() {
            let texts = [
                ("murekkep", palette.ink),
                ("ikincil", palette.secondary),
                ("ucuncul", palette.tertiary),
                ("vurgu", palette.accent),
                ("gelir", palette.income),
                ("uyari", palette.warning),
                ("asim", palette.danger),
            ];
            let grounds = [
                ("zemin", palette.background),
                ("yuzey", palette.surface),
                ("kenar", palette.sidebar),
            ];
            for (text_name, text) in texts {
                for (ground_name, ground) in grounds {
                    let ratio = contrast(text, ground);
                    assert!(
                        ratio >= 4.5,
                        "{name}: {text_name} / {ground_name} = {ratio:.2}"
                    );
                }
            }
            for (pair, text, ground) in [
                ("vurgu_ustu / vurgu", palette.on_accent, palette.accent),
                (
                    "uyari / uyari_zemin",
                    palette.warning,
                    palette.warning_background,
                ),
                (
                    "asim / asim_zemin",
                    palette.danger,
                    palette.danger_background,
                ),
                ("murekkep / secili", palette.ink, palette.selected),
            ] {
                let ratio = contrast(text, ground);
                assert!(ratio >= 4.5, "{name}: {pair} = {ratio:.2}");
            }
        }
    }

    #[test]
    fn chart_marks_and_the_focus_ring_reach_three_to_one() {
        // Grafik işaretleri ve odak halkası için 3:1 (WCAG 1.4.11, metin dışı kontrast).
        for (name, palette) in both_themes() {
            for (index, color) in palette.categories.iter().enumerate() {
                let ratio = contrast(*color, palette.background);
                assert!(ratio >= 3.0, "{name}: kategori {index} = {ratio:.2}");
            }
            for (mark, color, ground) in [
                ("uyari_dolgu", palette.warning_fill, palette.background),
                ("odak (vurgu) / yuzey", palette.accent, palette.surface),
                ("asim kenarı / yuzey", palette.danger, palette.surface),
            ] {
                let ratio = contrast(color, ground);
                assert!(ratio >= 3.0, "{name}: {mark} = {ratio:.2}");
            }
        }
    }

    #[test]
    fn hex_colors_match_the_design_document() {
        // TOKENLAR.md: vurgu #24507A.
        assert_eq!(LIGHT.accent, Color::from_rgb8(0x24, 0x50, 0x7A));
        assert_eq!(DARK.background, Color::from_rgb8(0x17, 0x16, 0x14));
    }

    #[test]
    fn known_categories_use_the_table_colors() {
        assert_eq!(
            category_color(LIGHT, "Market"),
            Color::from_rgb8(0x2F, 0x66, 0x90)
        );
        assert_eq!(
            category_color(DARK, "Abonelikler"),
            Color::from_rgb8(0x93, 0xA1, 0xB0)
        );
    }

    #[test]
    fn unknown_categories_get_a_stable_palette_color() {
        let first = category_color(LIGHT, "Kira");
        assert_eq!(
            first,
            category_color(LIGHT, "Kira"),
            "her çağrıda aynı renk"
        );
        assert!(LIGHT.categories.contains(&first));
        assert!(stable_index("Bağış", 7) < 7);
        assert_eq!(
            stable_index("herhangi", 0),
            0,
            "boş palette sıfıra bölme yok"
        );
    }

    #[test]
    fn every_font_file_is_a_truetype_font() {
        // TrueType dosyaları 0x00010000 ile başlar. Yanlış dosya (ör. indirme hatasında bir HTML
        // sayfası) gömülürse iced sessizce varsayılan yazı tipine düşerdi; bu test onu yakalar.
        for bytes in FONT_FILES {
            assert_eq!(&bytes[..4], &[0x00, 0x01, 0x00, 0x00]);
        }
    }
}
