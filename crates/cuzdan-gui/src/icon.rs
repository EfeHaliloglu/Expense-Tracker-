//! Uygulama ikonu: tek bir SVG dosyası, üç kullanım.
//!
//! Kenar çubuğundaki logo SVG'yi doğrudan gösterir (`handle`). İşletim sistemi ise pencere ikonu
//! için hazır pikseller ister; `window_icon` aynı SVG'yi piksele çevirir. Windows'ta `.exe`
//! dosyasının kendi ikonu bir `.ico` dosyasıdır (`ico`, M18b). Tasarım tek yerde durur:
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

/// `.ico` dosyasındaki boyutlar. Windows Gezgini, görev çubuğu ve masaüstü bunlardan en yakınını
/// seçer; 256 yok (yalnızca çok büyük simge görünümünde gerekir, dosyayı üç katına çıkarırdı).
pub const ICO_SIZES: [u16; 6] = [16, 24, 32, 48, 64, 128];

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

// [OGREN] İKİLİ DOSYA BİÇİMİ YAZMAK. `.ico` küçük bir başlık, her boyut için 16 baytlık bir dizin
// girdisi ve ardından her boyutun görüntüsünden oluşur. Sayılar küçük-sonlu (little-endian):
// `u32::to_le_bytes` bir sayıyı en düşük baytı önce gelecek şekilde 4 bayta çevirir. Rust'ta bunun
// için ayrı bir kütüphane gerekmez; `Vec<u8>`'e `extend_from_slice` ile bayt eklemek yeter.
// [KIYAS] C#'taki `BinaryWriter.Write(uint)` (o da küçük-sonlu yazar); burada bayt düzeni tipten
// değil, çağrılan fonksiyonun adından (`to_le_bytes` / `to_be_bytes`) okunur.
/// `ICO_SIZES` boyutlarında, 32 bit BMP görüntülü bir Windows `.ico` dosyası üretir.
///
/// `cargo run -p cuzdan-gui --example ikon` bunu `assets/icon/walleteria.ico`'ya yazar; derleme
/// betiği (`cuzdan-cli/build.rs`) o dosyayı `.exe`'ye gömer.
pub fn ico() -> Result<Vec<u8>, IconError> {
    let mut images = Vec::new();
    for size in ICO_SIZES {
        images.push(bmp_image(size)?);
    }

    let mut file = Vec::new();
    // ICONDIR: ayrılmış (0), tür (1 = ikon), görüntü sayısı.
    file.extend_from_slice(&0u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&(ICO_SIZES.len() as u16).to_le_bytes());

    let mut offset = 6 + 16 * ICO_SIZES.len();
    for (size, image) in ICO_SIZES.iter().zip(&images) {
        // [DIKKAT] Genişlik ve yükseklik TEK bayttır; 256 piksel "0" yazılır. Buradaki boyutlar
        // 128'i geçmediği için `as u8` kayıpsız (`ICO_SIZES` testle sınırlı).
        file.push(*size as u8);
        file.push(*size as u8);
        file.push(0); // renk paleti yok
        file.push(0); // ayrılmış
        file.extend_from_slice(&1u16.to_le_bytes()); // düzlem
        file.extend_from_slice(&32u16.to_le_bytes()); // piksel başına bit
        file.extend_from_slice(&(image.len() as u32).to_le_bytes());
        file.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += image.len();
    }
    for image in images {
        file.extend_from_slice(&image);
    }
    Ok(file)
}

/// Bir boyutun `.ico` içindeki görüntüsü: BMP bilgi başlığı, BGRA pikseller, boş AND maskesi.
fn bmp_image(size: u16) -> Result<Vec<u8>, IconError> {
    let rgba = rasterize(size)?;
    let side = usize::from(size);
    // AND maskesi: piksel başına 1 bit, satırlar 4 bayta yuvarlanır. 32 bitlik görüntüde saydamlığı
    // alfa kanalı verir; maske yine de bulunmalı ve sıfır olabilir.
    let mask_row = side.div_ceil(32) * 4;

    let mut image = Vec::with_capacity(40 + side * side * 4 + mask_row * side);
    // BITMAPINFOHEADER (40 bayt). Yükseklik İKİ katı yazılır: görüntü + maske (biçimin kuralı).
    image.extend_from_slice(&40u32.to_le_bytes());
    image.extend_from_slice(&i32::from(size).to_le_bytes());
    image.extend_from_slice(&(2 * i32::from(size)).to_le_bytes());
    image.extend_from_slice(&1u16.to_le_bytes()); // düzlem
    image.extend_from_slice(&32u16.to_le_bytes()); // piksel başına bit
    image.extend_from_slice(&[0; 24]); // sıkıştırma yok, gerisi sıfır

    // [DIKKAT] BMP satırları AŞAĞIDAN YUKARI saklanır ve renk sırası BGRA'dır (RGBA değil).
    // `rev()` satırları ters sırayla dolaşır; her pikselde kırmızı ile mavi yer değiştirir.
    for row in rgba.chunks_exact(side * 4).rev() {
        // [OGREN] `as_chunks::<4>()`: dilimi SABİT boyutlu dizilere (`&[[u8; 4]]`) böler; boyut
        // derleme zamanında bilindiği için `[r, g, b, a]` desenle açılabilir ve sınır denetimi
        // gerekmez. `chunks_exact(4)` ise her parçayı boyutu çalışma zamanında belli bir dilim verir.
        for [red, green, blue, alpha] in row.as_chunks::<4>().0 {
            image.extend_from_slice(&[*blue, *green, *red, *alpha]);
        }
    }
    image.resize(image.len() + mask_row * side, 0);
    Ok(image)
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

    /// `.ico` dizinindeki (boyut, bayt sayısı) çiftleri.
    fn ico_entries(file: &[u8]) -> Vec<(u8, u32)> {
        let count = usize::from(u16::from_le_bytes([file[4], file[5]]));
        (0..count)
            .map(|index| {
                let entry = &file[6 + 16 * index..6 + 16 * (index + 1)];
                (
                    entry[0],
                    u32::from_le_bytes(entry[8..12].try_into().unwrap()),
                )
            })
            .collect()
    }

    #[test]
    fn ico_has_one_bmp_image_per_size_at_the_right_offsets() {
        let file = ico().unwrap();
        assert_eq!(&file[..4], &[0, 0, 1, 0], "ICONDIR: ayrılmış, tür = ikon");
        let entries = ico_entries(&file);
        let sizes: Vec<u8> = entries.iter().map(|(size, _)| *size).collect();
        assert_eq!(sizes, vec![16, 24, 32, 48, 64, 128]);

        // Görüntüler dizinden hemen sonra, arka arkaya; dosya tam sonlarında biter.
        let mut offset = 6 + 16 * entries.len();
        for (index, (size, length)) in entries.iter().enumerate() {
            let entry = &file[6 + 16 * index..];
            let stored = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            assert_eq!(stored, offset);
            // BITMAPINFOHEADER: 40 bayt, yükseklik iki kat.
            assert_eq!(&file[offset..offset + 4], &40u32.to_le_bytes());
            assert_eq!(
                &file[offset + 8..offset + 12],
                &(2 * i32::from(*size)).to_le_bytes()
            );
            offset += *length as usize;
        }
        assert_eq!(offset, file.len());
    }

    #[test]
    fn bmp_rows_are_bottom_up_and_blue_first() {
        let image = bmp_image(64).unwrap();
        // Üst satırdaki (32, 4) noktası vurgu mavisi #24507A; BMP'de aşağıdan 59. satırda, BGRA.
        let start = 40 + ((63 - 4) * 64 + 32) * 4;
        assert_eq!(&image[start..start + 4], &[0x7A, 0x50, 0x24, 0xFF]);
    }

    #[test]
    fn the_committed_ico_matches_the_generated_layout() {
        // `assets/icon/walleteria.ico` elle üretilir (`--example ikon`). SVG ya da boyutlar
        // değişip dosya yeniden üretilmezse bu test kırmızı yanar. Baytlar değil düzen
        // karşılaştırılır: kenar yumuşatma platformlar arasında bir iki değer farklı çıkabilir.
        let committed = include_bytes!("../assets/icon/walleteria.ico");
        assert_eq!(ico_entries(committed), ico_entries(&ico().unwrap()));
    }

    #[test]
    fn window_icon_is_built() {
        assert!(window_icon().is_ok());
    }
}
