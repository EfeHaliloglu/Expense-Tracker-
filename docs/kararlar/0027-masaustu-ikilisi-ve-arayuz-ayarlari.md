# 0027 — Konsolsuz masaüstü ikilisi ve arayüz ayarları dosyası

- Durum: Kabul edildi
- Aşama: M18b

## Bağlam

Kabul kriteri: "Release derlemesi çift tıklamayla konsolsuz açılıyor." Masaüstü arayüzü bugüne kadar
`cuzdan gui` alt komutuyla açılıyordu. `cuzdan.exe` bir konsol programı; Windows'ta çift tıklanınca
yanına siyah bir konsol penceresi açılır. Aynı aşamada tema seçimi geldi; seçimin bir yerde saklanması
gerekiyor.

İki soru:

1. Konsolsuz açılış nasıl sağlanır?
2. Tema (ve ileride başka arayüz ayarları) nerede saklanır?

## Seçenekler

### 1. Konsolsuz açılış

- **`cuzdan.exe`'yi `windows_subsystem = "windows"` yapmak.** Konsol açılmaz, ama komut satırı da
  biter: `cuzdan rapor` terminalden çalıştırılınca çıktı hiçbir yere gitmez (GUI alt sistemli bir
  programın stdout'u terminale bağlı değildir).
- **Açılışta konsolu kapatmak (`FreeConsole`).** Tek ikili kalır, ama konsol bir an görünüp kaybolur.
  Ayrıca `unsafe` Windows API çağrısı gerekir; proje `unsafe` kullanmıyor.
- **Ayrı bir ikili: `walleteria.exe` (seçilen).** Aynı pakette ikinci bir `[[bin]]`. Yalnızca o,
  release derlemesinde `windows_subsystem = "windows"` alır. Debug derlemesinde konsol kalır:
  günlük ve panik mesajı görünsün. `cuzdan gui` aynen çalışmaya devam eder.

Ayrı ikili, ortak kodu bir yere koymayı gerektiriyor. `cuzdan-cli` paketine bir kütüphane hedefi
(`src/lib.rs`) eklendi. `paths` (varsayılan yollar), `setup` (dosya okuma, veritabanı açma) ve
`desktop` (`GuiArgs`, `run_gui`) orada; iki ikili de onları kullanır. Bayraklar `#[derive(Args)]`
ile tek bir struct'ta: `walleteria --db x --arayuz y` ile `cuzdan --db x gui --arayuz y` aynı şeyi
yapar.

Konsolsuz programda stderr yok. Açılış hataları (bozuk TOML, açılamayan veritabanı) yazdırılsa
kimse görmezdi, program "hiç açılmadı" gibi görünürdü. Bu hatalar `rfd::MessageDialog` ile
işletim sisteminin ileti kutusunda gösteriliyor. `rfd` dosya seçici için zaten var (M17).

`.exe`'nin kendi ikonu için `build.rs` + `embed-resource` + `walleteria.rc`. `.ico` dosyası SVG'den
bir örnek programla (`--example ikon`) üretilip commit'leniyor. Bir test, dosyanın düzeni SVG'den
üretilenle uyuşmazsa kırmızı yanar.

### 2. Arayüz ayarları

- **Veritabanında bir ayarlar tablosu.** Şema göçü (migration) gerekir. Ayar, verinin yanında
  taşınır, ama elle düzenlenemez. Başka bir veritabanı açılınca tema da değişirdi; bu beklenmez.
- **İşletim sisteminin kayıt defteri / tercih sistemi.** Platforma özgü üç ayrı kod.
- **`arayuz.toml` (seçilen).** Öteki yapılandırma dosyalarının (`kurallar.toml`, `butce.toml`,
  `bicimler.toml`) yanında, aynı yol kuralıyla (`paths::config_file`), aynı `--arayuz` bayrağı
  düzeniyle. Yazma `toml_edit` ile: kullanıcının yorumları korunur (ADR 0026). Değerler ASCII
  (`acik`, `koyu`, `sistem`): elle yazılabilsin, `İ`/`ı` tuzağı olmasın.

Bozuk bir `arayuz.toml` öteki dosyalar gibi açılışı durdurur ve nedenini söyler. Sessizce
varsayılana dönmek, kullanıcının neden temasının "kendiliğinden" değiştiğini anlamasını zorlaştırırdı.

## Karar

1. `walleteria` adında ikinci bir ikili: release'te konsolsuz, `cuzdan gui` ile aynı bayraklar, açılış
   hataları ileti kutusunda. Ortak kod `cuzdan-cli`'nin kütüphane hedefinde.
2. Tema `arayuz.toml`'da, `toml_edit` ile yorumları koruyarak; seçilince hemen uygulanır, dosyaya arka
   planda yazılır. Yazılamazsa seçim bu oturumda geçerli kalır, hata bildirilir.

## Sonuçlar

- Komut satırı ve masaüstü birbirini bozmuyor: biri terminal, öteki çift tıklama için.
- `cuzdan-cli` artık hem kütüphane hem iki ikili. Kütüphane `anyhow` kullanıyor. CLAUDE.md'deki
  "anyhow yalnızca CLI katmanında" kuralına uygun: bu kütüphane başkasının kullanacağı bir API değil,
  iki ikilinin uygulama katmanı.
- Kurulum paketi (MSI, başlat menüsü kısayolu) yok. `walleteria.exe` herhangi bir yere kopyalanıp
  çalıştırılabilir; ayarlar ve veritabanı `%APPDATA%\cuzdan` altında. Bir kurulum aracı Fikir
  Havuzu'nda.
- Konsolsuz ikilide günlük (`RUST_LOG`) görünmüyor; dosyaya günlük yazmak Fikir Havuzu'nda.
- İkon gömme Windows SDK'sının kaynak derleyicisini (`rc.exe`) ister. Bulunamazsa derleme durmaz,
  yalnızca uyarır.
