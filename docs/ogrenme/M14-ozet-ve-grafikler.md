# M14 — Özet ekranı ve grafikler

## 1. Bu aşamada ne yaptık?
Özet ekranı artık ayın durumunu grafikle gösteriyor:
- bu ayın (düz) ve geçen ayın (kesikli) birikimli harcama çizgisi; tutarlar çizgilerin ucunda yazılı,
- en büyükten küçüğe kategori çubukları (kategorisizler gri ve kesikli kenarlı),
- "ayın geçen kısmı"nı dikey bir çizgiyle gösteren bütçe göstergeleri ve yanlarında "aşıldı / yakın / yolunda" yazısı,
- en büyük beş harcamanın tablosu.

Ay sürerken Gider kutusu artık geçen ayın **aynı dönemiyle** ("1–15 Kasım") kıyas yapıyor.
Seçili ayda hiç işlem yoksa bunu söyleyen bir ekran ve "Önceki aya geç" düğmesi çıkıyor.
Grafikler pencere boyutuna göre yeniden ölçekleniyor.

## 2. Kodu okuma sırası
1. `crates/cuzdan-gui/src/chart.rs`, **`Fraction`**: aşamanın çekirdeği. Önce tipin üstündeki
   `[OGREN]` yorumunu oku (`i64 → f32` neden kayıplı, `From` neden yok). Sonra `from_ratio` ve
   `to_f32` fonksiyonlarına geç.
2. `chart.rs`, **`SpendingSeries`**: önce `build`, sonra `cumulative` (`scan` ile birikimli toplam).
   Ardından `previous_same_period`, `axis_days`, `x` ve `y`. Testlerinden
   `same_period_after_a_short_month_uses_its_last_day` ile `axis_fits_the_longer_month`
   kenar durumlarını gösteriyor.
3. `chart.rs`, **`CategoryBar<'a>`**, `category_bars` ve `budget_gauges`: ömür parametreli yapılar.
   Veri kopyalanmıyor, rapordan ödünç alınıyor.
4. `data.rs`: `Snapshot::spending` alanı ve onun üstündeki `[TASARIM]` yorumu. Neyin yüklemede
   hesaplandığını, neyin görünümde hesaplandığını açıklıyor.
5. `plot.rs`: önce `Caches`, sonra `SpendingLine` için `impl canvas::Program` (yetim kuralı ve
   ilişkili tip yorumları), `paint`, `PlotArea::point` (y ekseni neden ters), `paint_label`
   (eş genişlikli yazıyla ölçmeden kutu hesabı). En son `Bar` ve `Gauge`.
6. `app.rs`: `App::caches` alanı ve `update` içindeki `self.caches.clear()`.
7. `view.rs`: `summary` → `expense_comparison` → `spending` → `categories` → `budget`/`budget_row`
   → `top_expenses` → `empty_month`/`loading_summary`.
8. `theme.rs`: `category_color` ve `stable_index` (`wrapping_mul` ile ilgili `[OGREN]` yorumu).

## 3. Tasarım kararları
- **Grafikleri `canvas` ile kendimiz çiziyoruz.** Hazır bir grafik crate'i kullanmadık.
  [ADR 0020](../kararlar/0020-grafikleri-canvas-ile-cizmek.md)
- **Hesap ile çizim ayrı:** `chart` (saf, tamsayı) ile `plot` (iced, `f32`) arasındaki tek köprü
  `Fraction`. M05'teki "rapor hesaplar, sunum yazar" ilkesinin görsel hâli. Bu ayrım sayesinde
  kabul kriterindeki testler (boş ay, tek gün, negatif net) pencere açmadan yazılabildi.
- **Ölçekleme bedava:** Hiçbir yerde sabit piksel konumu yok. Her konum `oran × alanın o anki
  boyutu` ile bulunuyor. Pencere büyüyünce `canvas::Cache` yeni boyutu görüyor ve yeniden çiziyor.
- **Önbellek kabukta duruyor.** `State` saf veri ve `PartialEq` türetiyor. `Cache` ise içinde
  `RefCell` taşıyor ve karşılaştırılamıyor. Bu yüzden `App`'in alanı oldu. Veri değişince
  (`Message::Loaded`) kabuk onu temizliyor.
- **Neyi yüklemede, neyi görünümde hesaplıyoruz?** Birikimli seri iki ayın bütün işlemlerine
  ihtiyaç duyuyor ve işlemler anlık görüntüde tutulmuyor; seri bu yüzden yüklenirken hesaplanıyor.
  Çubuklar ve göstergeler ise raporda zaten bulunan birkaç satırdan türüyor ve her çizimde ucuzca
  yeniden kuruluyor (`CategoryBar<'a>` rapordan ödünç alıyor).
- **Aynı dönem kıyası:** Ayın 15'inde "geçen aya göre %" hesaplanırken geçen ayın 1–15'i alınıyor.
  Geçen ay daha kısaysa (31 Mart ↔ Şubat) geçen ayın son günü kullanılıyor. Ay bittiyse çekirdeğin
  tam ay kıyası geçerli.
- **İleri tarihli satırlar:** Bu ay bugünden sonraki bir güne düşen gider varsa çizgi o güne kadar
  uzuyor. Yoksa çizginin ucu ile Gider toplamı birbirini tutmazdı.
- **Kategori renkleri sabit:** Tanınan adlar TOKENLAR.md'deki renklerini alıyor. Diğer adların
  rengi, adlarından hesaplanan sabit bir sayıyla seçiliyor. Belgedeki "sıradaki renk" kuralı
  rengi aydan aya değiştirirdi (ayrıntı: `theme::category_color`).
- **Renk tek başına anlam taşımıyor:** Çizgiler düz/kesikli ve uçlarında ay adı yazılı.
  Kategorisiz çubuk kesikli kenarlı. Bütçe durumu her zaman yazıyla da belirtiliyor.
- **Çekirdeğe tek ekleme:** `Category::is_other`. Raporda kategorisiz harcamalar "Diğer" adıyla
  toplanıyor. Arayüz onları "Kategorisiz" diye ve gri çizebilmek için ayırt etmeli.

### Yeni crate'ler
Yok. Yalnızca `iced`'in `canvas` özelliği açıldı (yeni bir bağımlılık değil, var olanın bir parçası).

## 4. Derleyici günlüğü
Bu aşamada öğretici bir derleyici hatası **çıkmadı**: canvas kodu ilk derlemede geçti. Bunun
nedeni büyük ölçüde iced 0.14'ün kaynağının önce okunması (`Program` trait'inin imzası,
`Cache::draw`, `Text` alanları). Derleyicinin yakalayamadığı hatalar ise ekran denemesinde çıktı.
Onları aynı biçimde not ediyorum:

- **Etiketin üstünden çizgi geçiyordu.** "Aralık 10.065,11 ₺" yazısının içinden geçen ayın kesikli
  çizgisi geçiyordu. → canvas'ta katman yok; sonra çizilen önce çizileni örter. → Yazıdan önce
  arkasına zemin renginde bir dikdörtgen (`paint_label`). Genişliği ölçmek için iced'in metin
  ölçme API'sine gerek kalmadı: eş genişlikli yazıda her karakter 0,6 em.
  → **Ders:** Yazı tipinin özelliği (monospace) bir hesabı basitleştirebilir. Ama karakter sayısı
  `len()` değil `chars().count()` ile alınmalı: `len()` bayt sayar ve "Kasım"daki `ı` iki bayttır.
- **Bütçe satırı dar pencerede iki satıra bölünüyordu.** Pencere en küçük boyuttayken
  "3.141,87 / 1.500,00 ₺" metni adın yanına sığmıyordu. → Tutarlar göstergenin altına taşındı.
  → **Ders:** Arayüzü en küçük pencere boyutunda da denemek gerekiyor. Varsayılan boyutta her şey
  sığıyordu.
- **Boş ayda Net kutusu "Gider geliri aştı" diyordu** (M13'ten kalma). `Percent::ratio(net, 0)`
  `None` döndürüyor ve eski `match` bu durumu `_` ile "aştı" kolu içinde topluyordu. → `None` kolu
  ayrıldı: "Bu ay gelir yok". → **Ders:** `_` deseni "geri kalan her şey" demek. `Option` gibi
  anlamlı bir `None` taşıyan değerlerde onu ayrı bir kol olarak yazmak, yanlış bir varsayılana
  düşmeyi önler.
- **İlk ekran görüntüsü yanlış şeyi yakaladı.** Pencereyi öne getirip ekranı kopyalamak, Windows'un
  "ön plan kilidi" yüzünden başka pencereleri yakaladı. → Win32 `PrintWindow` ile yalnızca
  uygulamanın penceresi çizdirildi. Görüntüler yalnızca sentetik veritabanıyla alındı; gerçek
  `data/` hiç açılmadı.

### Ek: ad ve ikon (M14 sonrası)
Aşama bittikten sonra uygulamaya **Walleteria** adı ve bir ikon verildi
([ADR 0021](../kararlar/0021-gorunen-ad-ve-kod-adi.md)). Okuma: `icon.rs` (`rasterize` içindeki
önceden çarpılmış alfa yorumu), `app.rs` (`APP_NAME`, `window_icon` başarısız olursa ikonsuz açılış).

- **`` `?` couldn't convert the error to `IconError` `` (E0277).** `IconError`'da
  `Window(#[from] window::icon::Error)` vardı ve derleyici "`From<iced::window::icon::Error>`
  uygulanmış, ama `From<iced_core::window::icon::Error>` yok" dedi. Aynı adla iki tip!
  → `iced::window::icon` modülü çekirdeğin her şeyini glob ile alıyor
  (`pub use iced_core::window::icon::*`) ama kendi `Error` enum'unu da tanımlıyor. Yerel tanım glob'dan
  gelen adı **gölgeliyor**. `from_rgba` ise çekirdekteki `Error`'ü döndürüyor. → `.map_err(window::icon::Error::from)`
  ile önce iced'in sarmalayıcısına çevirdim (o, çekirdekteki hatadan `From` sağlıyor), sonra `?`.
  → **Ders:** Hata mesajı aynı görünen iki adı TAM yollarıyla (`iced_core::...` / `iced::...`)
  yazıyorsa ad çakışmasından şüphelen. Glob içe aktarma ile yerel tanım çakışınca yerel tanım kazanır,
  derleyici uyarmaz.

## 5. İleri okuma
- iced 0.14 `canvas` modülü: `Program`, `Cache`, `Frame`, `Path`, `Stroke`, `LineDash`:
  <https://docs.rs/iced/0.14/iced/widget/canvas/index.html>
- iced örnekleri: `clock`, `game_of_life`, `solar_system` (Cache kullanımı):
  <https://github.com/iced-rs/iced/tree/0.14/examples>
- The Rust Book, 10.2 "Traits" ("Implementing a Trait on a Type": yetim kuralı) ve
  20.2 "Advanced Traits" (ilişkili tipler)
- The Rust Book, 10.3 "Validating References with Lifetimes" ("Lifetime Annotations in Struct Definitions")
- `std::convert::From` belgesi ve "lossless conversion": <https://doc.rust-lang.org/std/convert/trait.From.html>
- `Iterator::scan`: <https://doc.rust-lang.org/std/iter/trait.Iterator.html#method.scan>
- Edward Tufte, *The Visual Display of Quantitative Information*: açıklama kutusu yerine doğrudan
  etiketleme (direct labeling)
