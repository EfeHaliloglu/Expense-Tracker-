# Değişiklik günlüğü

Biçim: [Keep a Changelog](https://keepachangelog.com/tr/1.1.0/), sürümleme: [Semantic Versioning](https://semver.org/lang/tr/).
Proje bir öğrenme projesidir; her aşama bir `mXX` git etiketidir. Sürüm numarası aşamalarla değil, kullanıcıya
görünen davranışla artar.

## [Yayımlanmadı] — M18b

### Eklendi
- `walleteria` masaüstü uygulaması: çift tıklamayla konsol penceresi olmadan açılır, Gezgin'de kendi
  ikonuyla görünür. `cuzdan gui` ile aynı bayrakları alır. Açılamazsa nedeni bir ileti kutusunda
  yazar.
- Ayarlar ekranı (`7`): tema (açık / koyu / sistem), klavye kısayolları listesi, kur güncelleme,
  Telegram bildirimlerinin durumu, uygulamanın kullandığı dosyaların yolları ve "Klasörü aç".
- Koyu tema. "Sistem" seçiliyse işletim sisteminin açık/koyu ayarı değişince uygulama da değişir.
  Seçim `arayuz.toml`'a yazılır (`cuzdan gui --arayuz`).
- Komut paleti (`Ctrl+K`): her eylem adıyla aranır; `↑` `↓` seçer, `Enter` çalıştırır, `Esc` kapatır.
- `?` kısayol listesini açar; `↑` `↓` İşlemler tablosunda da satır seçer.

### Değişti
- Odaktaki giriş kutusunun kenarı 2 px (önceden yalnızca renk değişiyordu).
- `cuzdan gui` veritabanının ve bütün yapılandırma dosyalarının yolunu Ayarlar ekranında gösterir.

## [Yayımlanmadı] — M18a

### Eklendi
- Masaüstü Bütçe ekranı (`4`): limitli kategorilerin harcaması, kullanım göstergesi, kalan ya da
  aşım, "bu hızla ay sonunda" tahmini (doğrusal) ve limiti aşıp aşmayacağı. Limiti olmayan
  kategoriler "Limit ekle" ile aynı tabloda.
- Limitleri ekrandan düzenlemek: `E`, `Tab` / `Shift+Tab`, `Enter` kaydeder, `Esc` vazgeçer. Boş
  bırakılan limit kaldırılır, geçersiz tutar kaydı engeller.
- `butce.toml` yorumları, boş satırları ve satır sonları (CRLF dahil) korunarak yazılır; dosya
  yoksa oluşturulur. Yazma yarıda kalırsa eski dosya bozulmaz.
- `Tab` / `Shift+Tab` bütün ekranlarda giriş kutuları arasında gezer.

### Değişti
- Özet ekranındaki "Limit yok" notu Bütçe ekranını gösteriyor.

## [Yayımlanmadı] — M17

### Eklendi
- Masaüstü İçe aktar ekranı: ekstreyi pencereye sürükleyip bırakmak ya da "Dosya seç…"
  (`Ctrl+O`, her ekranda). Önizleme: algılanan biçim (değiştirilebilir), kaydedilecek / zaten
  kayıtlı / hatalı satır / kategorisiz kalacak sayıları, okunamayan satırlar ve nedenleri, işlem
  tablosu. `Enter` kaydeder, `Esc` vazgeçer; vazgeçince veritabanı değişmez.
- Kenar çubuğunda kur satırı: son kur tarihi, "Güncelle" ile TCMB kurlarını arka planda indirmek,
  süreyi görmek ve "İptal". Ağ yoksa ne yapılacağını söyleyen bir hata gösterilir.
- Yabancı para ekstresinde kur yoksa önizleme "Kurları güncelle" sunar; kurlar gelince dosya
  yeniden okunur.
- `cuzdan gui --ayarlar <bicimler.toml>` ve `--kur-adresi <url>`.

### Değişti
- `cuzdan gui` veritabanı dosyası yoksa onu oluşturur (önceden bellekte boş bir depo açıyordu;
  içe aktarılanlar kaybolurdu).
- Bilgi bildirimleri 5 sn sonra kendiliğinden kapanır; hata bildirimleri kapatılana kadar durur.

## [Yayımlanmadı] — M16b

### Eklendi
- Masaüstü Kurallar ekranı: kurallar denenme sırasıyla (öncelik, sonra dosyadaki sıra); her
  kuralın eşleşme türü, kalıpları ve bu ay kaç işleme kategori verdiği. Hiç kazanmayan kurallar
  kırmızı `0` ile işaretli.
- "Bir açıklama dene" (`/`): normalize edilmiş metin, kazanan kural ve nedeni, eşleşip sırası
  gelmeyen kurallar ("eşleşirdi, sırası gelmedi").

## [Yayımlanmadı] — M16a

### Eklendi
- Masaüstü Kategorisiz ekranı: bütün aylardaki kategorisiz işlemler tek sırada; `1`–`8` kategori,
  `9` yeni kategori, `S` şimdilik atla, `Enter` kaydet ve sonraki.
- Kategori seçilince kural paneli: önerilen kalıp, eşleşme türü (içeriyor / ile başlıyor / düzenli
  ifade), canlı önizleme ("Kaydedince N kategorisiz işlem daha kategori alacak"), başka kategorideki
  eşleşenler için uyarı ve `kurallar.toml`'a eklenecek blok.
- `Ctrl+Z` ve bildirimdeki "Geri al": son kaydı geri alır; veritabanındaki kategoriler ve
  `kurallar.toml` eski hâline döner. Son 20 adım geri alınabilir. Dosya o arada elle
  değiştirildiyse geri alma hiçbir şeye dokunmadan reddedilir.
- Ekranlar arası geçiş her ekranda `Ctrl+1`…`Ctrl+7` ile de yapılabilir.

## [Yayımlanmadı] — M15

### Eklendi
- Masaüstü İşlemler ekranı: açıklamada arama (`/`, Türkçe harf duyarsız), kategori ve "en az" tutar
  süzgeçleri, Tarih/Tutar sıralaması, süzülen işlem sayısı ve toplamı.
- Klavye: `j`/`k` satırlar arasında gezer, `Enter` ayrıntı panelini açar/kapatır, `Esc` aramayı
  temizler. Süzgeç değişince seçili işlem hâlâ listedeyse seçili kalır.
- Ayrıntı panelinde kategorinin nedeni: hangi kural, hangi kalıp ("açıklama "migros" içeriyor"),
  ya da elle atanmış / hiçbir kural eşleşmedi.
- `cuzdan gui --kurallar <dosya>` (varsayılan: ayar klasöründeki `kurallar.toml`).
- 100.000 işlemde akıcı tablo: yalnızca görünen satırlar çiziliyor; ölçümler `cargo bench -p cuzdan-gui`.

## [Yayımlanmadı] — M14

### Eklendi
- Özet ekranında grafikler: bu ay / geçen ay birikimli harcama çizgisi, kategori çubukları, "ayın
  geçen kısmı" çizgili bütçe göstergeleri ve en büyük beş harcama tablosu.
- Ay sürerken Gider kutusu geçen ayın aynı dönemiyle kıyaslanıyor ("1–15 Kasım: … · ↑ %12,0").
- İşlemsiz ay için ayrı ekran ve "Önceki aya geç" düğmesi; ilk yükleme sırasında ekran iskeleti.

- Uygulamanın adı artık **Walleteria** (pencere, kenar çubuğu, TUI başlığı, CLI yardımı); komut
  adı `cuzdan` değişmedi. Yeni uygulama ikonu: pencere, görev çubuğu ve kenar çubuğu.

### Düzeltildi
- Gelirsiz ayda Net kutusu "Gider geliri aştı" yerine "Bu ay gelir yok" yazıyor.

## [Yayımlanmadı] — M13

### Eklendi
- `cuzdan gui`: iced ile masaüstü arayüzü. Özet ekranı (gider, gelir, net, kategorisiz, kategori
  dökümü, bütçe durumu), ay seçici (`←`/`→`), `1`–`7` kısayolları ve boş veritabanında ilk açılış ekranı.
  İşlemler, Kategorisiz, Bütçe, İçe aktar, Kurallar ve Ayarlar ekranları M15–M18'de gelecek.
- IBM Plex Sans/Mono yazı tipleri uygulamaya gömülü (SIL Open Font License 1.1).

### Değişti
- `change_text` çekirdeğe taşındı; CLI ve TUI aynı yüzde değişimi yazımını kullanıyor.

## [0.2.0] — M11

### Eklendi
- GitHub Actions CI: Linux/Windows/macOS üzerinde `fmt`, `clippy`, `test` ve benchmark derleme denetimi.
- `criterion` benchmark'ları (core, import, store) ve 100.000 işlemlik sentetik ölçümler.
- Varsayılan yapılandırma ve veritabanı yolları işletim sistemi klasörlerinden (`directories`); depo içinde eskisi gibi `config/` ve `data/`.
- Ölçülerek ayarlanmış `release` profili (`lto = "thin"`, `codegen-units = 1`, `strip`).

## [0.1.0] — M00–M10

### Eklendi
- CSV/Excel ekstre içe aktarma, kural tabanlı kategorileme, SQLite kalıcılığı, aylık rapor ve bütçe uyarısı.
- Etkileşimli terminal arayüzü (`tui`), HTTP API (`api`).
- Yabancı para ekstreleri ve TCMB kurları (`kur guncelle|goster`), arka plan servisi ve Telegram bildirimleri (`servis`).
