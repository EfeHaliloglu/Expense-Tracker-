//! Uygulama ikonu: tek bir SVG dosyası, iki kullanım.
//!
//! Kenar çubuğundaki logo SVG'yi doğrudan gösterir (`handle`). İşletim sistemi ise pencere ikonu
//! için hazır pikseller ister; `window_icon` aynı SVG'yi piksele çevirir. Tasarım tek yerde durur:
//! `assets/icon/walleteria.svg` (renkler `docs/tasarim/TOKENLAR.md`).

use iced::widget::svg;
use iced::window;
use resvg::{tiny_skia, usvg};
use thiserror::Error;

/// İkonun SVG kaynağı, derleme zamanında ikili dosyaya gömülü (bkz. M13, `include_bytes!`).
pub const SVG: &[u8] = include_bytes!("../assets/icon/walleteria.svg");

/// Pencere ikonunun kenar uzunluğu (piksel). İşletim sistemi gerektiğinde küçültür; büyük
/// vermek, yüksek DPI'lı ekranlarda ve Alt+Tab'da bulanıklığı önler.
const WINDOW_ICON_SIZE: u16 = 256;

/// İkon hazırlanırken oluşabilecek hatalar.
#[derive(Debug, Error)]
pub enum IconError {
    /// Gömülü SVG ayrıştırılamadı (dosya bozuk).
    #[error("ikon SVG'si okunamadı: {0}")]
    Parse(#[from] usvg::Error),
    /// Piksel tuvali ayrılamadı (boyut sıfır ya da bellek yetersiz).
    #[error("{0}×{0} piksellik ikon tuvali ayrılamadı")]
    Canvas(u16),
    /// Pikseller pencere ikonuna dönüştürülemedi.
    #[error("pencere ikonu kurulamadı: {0}")]
    Window(#[from] window::icon::Error),
}

/// Kenar çubuğundaki logo için SVG tutamacı.
pub fn handle() -> svg::Handle {
    svg::Handle::from_memory(SVG)
}

/// Pencerenin ve görev çubuğunun ikonu.
pub fn window_icon() -> Result<window::Icon, IconError> {
    let rgba = rasterize(WINDOW_ICON_SIZE)?;
    let side = u32::from(WINDOW_ICON_SIZE);
    // [DIKKAT] iced'de `window::icon::Error` adında İKİ tip var. `iced::window::icon` modülü
    // çekirdeğin her şeyini glob ile içeri alır (`pub use iced_core::window::icon::*`) ama aynı
    // adla kendi `Error` enum'unu da tanımlar; yerel tanım glob'dan gelen adı GÖLGELER (shadowing).
    // `from_rgba` ise çekirdeğin `Error`'ünü döndürür. Bu yüzden `?` dönüşüm bulamaz (E0277).
    // iced'in sarmalayıcı tipi çekirdekteki hatadan `From` sağladığı için önce ona çeviriyoruz
    // (bkz. docs/ogrenme/M14, derleyici günlüğü).
    let icon = window::icon::from_rgba(rgba, side, side).map_err(window::icon::Error::from)?;
    Ok(icon)
}

/// SVG'yi `size × size` piksele çizer; sonuç satır satır RGBA baytlarıdır (piksel başına 4 bayt).
fn rasterize(size: u16) -> Result<Vec<u8>, IconError> {
    let tree = usvg::Tree::from_data(SVG, &usvg::Options::default())?;
    let side = u32::from(size);
    let mut pixmap = tiny_skia::Pixmap::new(side, side).ok_or(IconError::Canvas(size))?;

    // SVG 64×64 birimle çizildi; istenen boyuta ölçekliyoruz. `u16 → f32` kayıpsızdır (`From`),
    // bkz. docs/ogrenme/M14 (`Fraction`).
    let scale = f32::from(size) / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    // [OGREN] Önceden çarpılmış alfa (premultiplied alpha): tiny-skia her pikselin rengini
    // saydamlığıyla çarpılmış olarak saklar (yarı saydam beyaz = (128, 128, 128, 128)). Bu,
    // katmanları üst üste koymayı hızlandırır. Pencere ikonu ise düz (straight) RGBA ister:
    // (255, 255, 255, 128). `demultiply` çarpmayı geri alır. Atlasaydık yarı saydam kenarlar
    // (yuvarlatılmış köşelerin kenar yumuşatması) koyu bir hale ile görünürdü.
    // [OGREN] `flat_map`: her piksel 4 baytlık bir dizi üretir, `flat_map` bunları tek bir
    // bayt akışına düzleştirir. Dizi (`[u8; 4]`) kendisi bir yineleyiciye dönüşebildiği için
    // (`IntoIterator`) ara bir `Vec` gerekmez.
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    Ok(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(x, y)` pikselinin RGBA değeri.
    fn pixel(rgba: &[u8], size: u16, x: usize, y: usize) -> [u8; 4] {
        let start = (y * usize::from(size) + x) * 4;
        rgba[start..start + 4].try_into().unwrap()
    }

    #[test]
    fn rasterizes_to_the_requested_size() {
        let rgba = rasterize(64).unwrap();
        assert_eq!(rgba.len(), 64 * 64 * 4);
    }

    #[test]
    fn corners_are_transparent_and_the_background_is_the_accent_color() {
        let rgba = rasterize(64).unwrap();
        // Yuvarlatılmış köşenin dışı saydam.
        assert_eq!(pixel(&rgba, 64, 0, 0)[3], 0);
        // Kenara yakın, köşeden uzak bir nokta: vurgu mavisi #24507A, tam opak.
        assert_eq!(pixel(&rgba, 64, 32, 4), [0x24, 0x50, 0x7A, 0xFF]);
        // Cüzdanın gövdesi: kâğıt #F6F4EF.
        assert_eq!(pixel(&rgba, 64, 14, 48), [0xF6, 0xF4, 0xEF, 0xFF]);
    }

    #[test]
    fn window_icon_is_built() {
        assert!(window_icon().is_ok());
    }
}
