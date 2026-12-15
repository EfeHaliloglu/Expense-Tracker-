//! Grafikleri çizen `canvas::Program` uygulamaları (çizim katmanı).
//!
//! Burada hesap yok: neyin nereye düşeceği `chart` modülünden oran (`Fraction`) olarak gelir,
//! burada yalnızca `oran × piksel` yapılıp şekiller çizilir. `chart` neyin çizileceğini, `plot`
//! nasıl çizileceğini bilir; görünüm (`view`) ikisini birleştirip yerleşime koyar.

use iced::widget::canvas::{self, Cache, Frame, Geometry, LineDash, Path, Stroke, Text};
use iced::widget::text::Alignment as TextAlignment;
use iced::{Alignment, Color, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment, mouse};

use cuzdan_core::money::Money;

use crate::chart::{Fraction, SpendingSeries};
use crate::theme::{self, Palette, size};

/// Yeniden çizimi pahalı olan grafiklerin önbellekleri. Uygulama kabuğunda (`app`) yaşar.
// [OGREN] `canvas::Cache`: çizilen şekilleri (geometri) saklar. iced pencereyi her karede yeniden
// çizer; önbellek doluysa ve alanın boyutu değişmediyse `draw` hesap yapmadan saklı geometriyi
// döndürür. Boyut değişince (pencere büyütüldü) kendiliğinden yeniden çizer; veri değişince ise
// bizim `clear` ile boşaltmamız gerekir, çünkü önbellek verimizi tanımaz (bkz. `App::update`).
//
// Önbellek neden `State`'te değil de burada? `State` saf veridir: `Clone` ve `PartialEq` türetir,
// testlerde karşılaştırılır. Önbellek ise içinde `RefCell` taşıyan bir çizim ayrıntısıdır;
// karşılaştırılamaz ve bir "durum" değildir. Elm mimarisinde böyle şeyler kabukta durur.
#[derive(Debug, Default)]
pub struct Caches {
    /// Birikimli harcama çizgisi.
    pub spending: Cache,
}

impl Caches {
    /// Gösterilen veri değişti: bütün grafikler bir sonraki karede yeniden çizilsin.
    pub fn clear(&self) {
        self.spending.clear();
    }
}

// --- Birikimli harcama çizgisi ---------------------------------------------------------------------

/// Bu ay (düz) ve geçen ay (kesikli) birikimli harcama çizgisi.
pub struct SpendingLine<'a> {
    /// Çizilecek veri.
    pub series: &'a SpendingSeries,
    /// Bu grafiğin önbelleği.
    pub cache: &'a Cache,
    /// Renkler.
    pub palette: Palette,
    /// Bu ayın çizgisinin ucuna yazılacak etiket ("Aralık 8.214,50 ₺").
    pub current_label: String,
    /// Geçen ayın çizgisinin ucuna yazılacak etiket.
    pub previous_label: String,
}

/// Çizgi grafiğinin üstünde etiketlere, altında gün yazılarına ayrılan pay.
const LABEL_SPACE: f32 = 24.0;
const AXIS_SPACE: f32 = 20.0;

// [OGREN] BAŞKA BİR CRATE'İN TRAIT'İNİ KENDİ TİPİMİZE UYGULAMAK: `canvas::Program` iced'indir,
// `SpendingLine` bizim. Rust'ın "yetim kuralı" (orphan rule) der ki: bir `impl Trait for Tip`
// yazabilmek için trait'in YA DA tipin bu crate'te tanımlı olması gerekir. Burada tip bizim,
// izin var. (iced'in trait'ini `Vec<u8>` gibi başkasının tipine uygulayamazdık; iki crate aynı
// şeyi yazarsa hangisinin geçerli olduğu belirsiz kalırdı.)
//
// `type State = ();` İLİŞKİLİ TİP (associated type): trait, uygulayana "kendi durum tipini seç"
// der. Fare ile etkileşim olsaydı (üzerine gelince değer göstermek gibi) buraya bir yapı
// koyardık; iced onu widget ağacında saklayıp `update`'e verirdi. Bizim grafiğimiz yalnızca
// gösterir, durumu yoktur: boş demet `()`.
//
// `impl<Message>`: aynı grafik HER mesaj tipiyle kullanılabilir, çünkü hiç mesaj üretmez.
// [KIYAS] C#'ta bir arayüzü (`interface IProgram<TMessage>`) sınıfına uygulamaya benzer; fark,
// Rust'ta uygulamanın tipin tanımından AYRI bir `impl` bloğunda yazılması ve başka bir crate'in
// trait'ini sonradan, tipi değiştirmeden ekleyebilmendir. C#'ta interface sınıf tanımında
// listelenmek zorundadır.
impl<Message> canvas::Program<Message> for SpendingLine<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        // Önbellek doluysa ve boyut aynıysa closure HİÇ çağrılmaz.
        let geometry = self
            .cache
            .draw(renderer, bounds.size(), |frame| self.paint(frame));
        vec![geometry]
    }
}

impl SpendingLine<'_> {
    fn paint(&self, frame: &mut Frame) {
        let plot = PlotArea {
            left: 0.0,
            top: LABEL_SPACE,
            width: frame.width(),
            height: frame.height() - LABEL_SPACE - AXIS_SPACE,
        };
        // Pencere çok küçültülürse çizecek yer kalmayabilir.
        if plot.width <= 0.0 || plot.height <= 0.0 {
            return;
        }

        self.paint_axis(frame, &plot);

        let series = self.series;
        let has_previous = series.previous_total() > Money::ZERO;
        if has_previous {
            // [OGREN] `LineDash { segments: &[..] }`: `Stroke<'a>` bir ömür taşır, çünkü kesik
            // deseni KOPYALANMAZ, ödünç alınır. `&[4.0, 4.0]` bir sabit dizi olduğu için
            // `'static`'tir (programın içine gömülü); her ömre uyar.
            let dashed = Stroke {
                line_dash: LineDash {
                    segments: &[4.0, 4.0],
                    offset: 0,
                },
                ..Stroke::default()
            }
            .with_color(self.palette.tertiary)
            .with_width(1.5);
            frame.stroke(&plot.line(series, &series.previous), dashed);
        }

        let solid = Stroke::default()
            .with_color(self.palette.accent)
            .with_width(2.0);
        frame.stroke(&plot.line(series, &series.current), solid);

        // Çizginin ucu: bugünün noktası.
        let current_end = plot.end_point(series, &series.current);
        frame.fill(&Path::circle(current_end, 3.5), self.palette.accent);

        // Etiketler çizginin ucunda; ayrı bir açıklama kutusu yok (EKRANLAR.md, Özet).
        let near_right = current_end.x > plot.width - 180.0;
        // [OGREN] `Text::content` bir `String` ister (sahip olunan metin), elimizdeki ise
        // `&self` üzerinden ödünç alınmış bir etiket. Buradaki `clone` ödünç alma hatasını
        // susturmak için değil: iced metni kendi geometrisine TAŞIR ve saklar. Bu kod yalnızca
        // önbellek boşken çalıştığı için kopya her karede değil, veri ya da boyut değişince olur.
        paint_label(
            frame,
            self.palette.background,
            Text {
                content: self.current_label.clone(),
                position: Point::new(
                    if near_right {
                        current_end.x - 8.0
                    } else {
                        current_end.x + 8.0
                    },
                    current_end.y - 6.0,
                ),
                align_x: if near_right {
                    Alignment::End.into()
                } else {
                    Alignment::Start.into()
                },
                align_y: alignment::Vertical::Bottom,
                color: self.palette.ink,
                ..label_text()
            },
        );

        if has_previous {
            let previous_end = plot.end_point(series, &series.previous);
            // İki çizgi aynı yerde bitiyorsa (ay bitti, tutarlar yakın) geçen ayın etiketi
            // çizginin ALTINA yazılır; yoksa iki yazı üst üste biner.
            let collides = near_right && (previous_end.y - current_end.y).abs() < 18.0;
            let (y, align_y) = if collides {
                (previous_end.y + 6.0, alignment::Vertical::Top)
            } else {
                (previous_end.y - 6.0, alignment::Vertical::Bottom)
            };
            paint_label(
                frame,
                self.palette.background,
                Text {
                    content: self.previous_label.clone(),
                    position: Point::new(previous_end.x, y),
                    align_x: Alignment::End.into(),
                    align_y,
                    color: self.palette.tertiary,
                    ..label_text()
                },
            );
        }
    }

    /// Taban çizgisi ve altındaki gün yazıları (1, 8, 15, 22, son gün).
    fn paint_axis(&self, frame: &mut Frame, plot: &PlotArea) {
        let bottom = plot.top + plot.height;
        frame.stroke(
            &Path::line(Point::new(0.0, bottom), Point::new(plot.width, bottom)),
            Stroke::default()
                .with_color(self.palette.rule)
                .with_width(1.0),
        );

        let last_day = self.series.axis_days();
        for day in [1, 8, 15, 22, last_day] {
            let x = plot.left + Fraction::of_days(day, last_day).along(plot.width);
            frame.fill_text(Text {
                content: day.to_string(),
                position: Point::new(x, bottom + 4.0),
                // Son gün sağ kenarda: ortalansa yarısı alanın dışına taşardı.
                align_x: if day == last_day {
                    Alignment::End.into()
                } else {
                    Alignment::Center.into()
                },
                color: self.palette.tertiary,
                ..label_text()
            });
        }
    }
}

/// IBM Plex Mono'da bir karakterin genişliği, yazı boyunun oranı olarak (600/1000 em).
const MONO_ADVANCE: f32 = 0.6;

/// Etiketi arkasına zemin renginde bir dolgu koyarak yazar: altından geçen çizgi yazıyı bölmesin.
fn paint_label(frame: &mut Frame, background: Color, label: Text) {
    // [OGREN] Eş genişlikli (monospace) yazı tipinde her karakter aynı genişliktedir; metni
    // ölçmeden kutusunu hesaplayabiliyoruz: karakter sayısı × karakter genişliği. Karakter
    // sayısı `chars().count()`'tur, `len()` değil: `len()` BAYT sayar ve "Kasım"daki `ı` iki
    // bayttır. Sayıyı `f32`'ye `u16` üzerinden çeviriyoruz (bkz. `chart::Fraction`, kayıpsız
    // dönüşüm); 65.535 karakterden uzun bir etiket zaten olmaz.
    let characters = u16::try_from(label.content.chars().count()).map_or(0.0, f32::from);
    let padding = 4.0;
    let width = characters * MONO_ADVANCE * label.size.0 + 2.0 * padding;
    let height = label.size.0 * 1.4;

    let left = match label.align_x {
        TextAlignment::Center => label.position.x - width / 2.0,
        TextAlignment::Right => label.position.x - width + padding,
        _ => label.position.x - padding,
    };
    let top = match label.align_y {
        alignment::Vertical::Top => label.position.y,
        alignment::Vertical::Center => label.position.y - height / 2.0,
        alignment::Vertical::Bottom => label.position.y - height,
    };
    frame.fill_rectangle(Point::new(left, top), Size::new(width, height), background);
    frame.fill_text(label);
}

/// Grafik yazılarının ortak ayarları; her yazı yalnızca farklı olanı değiştirir.
fn label_text() -> Text {
    Text {
        size: Pixels(size::SMALL),
        font: theme::MONO,
        ..Text::default()
    }
}

/// Çizim alanı: oranları piksele çeviren dikdörtgen.
struct PlotArea {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

impl PlotArea {
    /// Orandan piksele: `x` soldan sağa, `y` ALTTAN üste. Ekran koordinatlarında y aşağı doğru
    /// büyüdüğü için dikey konum alttan çıkarılır.
    fn point(&self, x: Fraction, y: Fraction) -> Point {
        Point::new(
            self.left + x.along(self.width),
            self.top + self.height - y.along(self.height),
        )
    }

    /// Serinin noktalarından geçen kırık çizgi.
    fn line(&self, series: &SpendingSeries, values: &[Money]) -> Path {
        Path::new(|builder| {
            for (day, value) in values.iter().enumerate() {
                let point = self.point(series.x(day), series.y(*value));
                if day == 0 {
                    builder.move_to(point);
                } else {
                    builder.line_to(point);
                }
            }
        })
    }

    /// Serinin son noktası (çizginin ucu).
    fn end_point(&self, series: &SpendingSeries, values: &[Money]) -> Point {
        let last_day = values.len().saturating_sub(1);
        let value = values.last().copied().unwrap_or(Money::ZERO);
        self.point(series.x(last_day), series.y(value))
    }
}

// --- Kategori çubuğu --------------------------------------------------------------------------------

/// Tek bir yatay çubuk (kategoriler grafiğinde bir satır).
#[derive(Debug, Clone, Copy)]
pub struct Bar {
    /// Çubuğun boyu, alanın genişliğine oranla.
    pub length: Fraction,
    /// Dolgu rengi.
    pub color: Color,
    /// Kategorisiz mi? Soluk dolgu ve kesikli kenarla çizilir: renk tek başına konuşmasın.
    pub dashed: bool,
}

// [OGREN] Bu çubuk ÖNBELLEKSİZ çizilir: her karede birkaç dikdörtgen kurmak, önbelleği yönetmekten
// (ne zaman temizlenecek?) daha ucuzdur. Önbellek, çizimi gerçekten pahalı olanlar için.
impl<Message> canvas::Program<Message> for Bar {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        // Çok küçük bir kategori de görünsün: sıfır değilse en az 2 px.
        let width = if self.length == Fraction::ZERO {
            0.0
        } else {
            self.length.along(frame.width()).max(2.0)
        };
        let bar = Path::rounded_rectangle(
            Point::ORIGIN,
            Size::new(width, frame.height()),
            theme::radius::BAR.into(),
        );

        if self.dashed {
            frame.fill(&bar, self.color.scale_alpha(0.25));
            let inset = Path::rounded_rectangle(
                Point::new(0.5, 0.5),
                Size::new((width - 1.0).max(0.0), frame.height() - 1.0),
                theme::radius::BAR.into(),
            );
            frame.stroke(
                &inset,
                Stroke {
                    line_dash: LineDash {
                        segments: &[3.0, 2.0],
                        offset: 0,
                    },
                    ..Stroke::default()
                }
                .with_color(self.color)
                .with_width(1.0),
            );
        } else {
            frame.fill(&bar, self.color);
        }
        vec![frame.into_geometry()]
    }
}

// --- Bütçe göstergesi -------------------------------------------------------------------------------

/// Bütçe göstergesi: ray, doluluk ve ayın geçen kısmını gösteren dikey çizgi.
#[derive(Debug, Clone, Copy)]
pub struct Gauge {
    /// Limitin dolu kısmı.
    pub fill: Fraction,
    /// Ayın geçen kısmı; ay bittiyse `None` (çizgi çizilmez).
    pub elapsed: Option<Fraction>,
    /// Dolgu rengi (bütçe seviyesine göre).
    pub fill_color: Color,
    /// Rayın rengi.
    pub rail_color: Color,
    /// Dikey çizginin rengi.
    pub marker_color: Color,
}

/// Göstergenin rayının kalınlığı; canvas'ın geri kalanı dikey çizgiye kalır.
const RAIL_HEIGHT: f32 = 6.0;

impl<Message> canvas::Program<Message> for Gauge {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let width = frame.width();
        let rail_top = (frame.height() - RAIL_HEIGHT) / 2.0;

        let rail = |length: f32| {
            Path::rounded_rectangle(
                Point::new(0.0, rail_top),
                Size::new(length, RAIL_HEIGHT),
                theme::radius::BAR.into(),
            )
        };
        frame.fill(&rail(width), self.rail_color);
        frame.fill(&rail(self.fill.along(width)), self.fill_color);

        if let Some(elapsed) = self.elapsed {
            let x = elapsed.along(width);
            frame.stroke(
                &Path::line(Point::new(x, 0.0), Point::new(x, frame.height())),
                Stroke::default()
                    .with_color(self.marker_color)
                    .with_width(1.5),
            );
        }
        vec![frame.into_geometry()]
    }
}
