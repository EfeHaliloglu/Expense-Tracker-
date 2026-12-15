# 0021 — Görünen ad (Walleteria) ile kod adı (`cuzdan`) ayrı

- Durum: Kabul edildi
- Aşama: M14 sonrası (M15 öncesi)

## Bağlam
Uygulamaya "Walleteria" adı verildi ve bir ikon tasarlandı. Proje boyunca her şey `cuzdan` adını
taşıyor: sekiz crate (`cuzdan-core` ...), çalıştırılabilir dosya (`cuzdan gui`), ortam değişkenleri
(`CUZDAN_API_KEY`, `CUZDAN_TELEGRAM_*`), varsayılan veritabanı (`data/cuzdan.db`) ve işletim
sistemindeki ayar klasörü (`directories::ProjectDirs`). Ad 107 dosyada 702 kez geçiyor. Soru: yeni ad
ne kadar derine işlesin?

## Seçenekler
1. **Yalnızca görünen ad:** pencere başlığı, kenar çubuğu, TUI başlığı, CLI yardımı ve mesajları,
   belgeler.
   - Artı: Hiçbir şey kırılmaz. Kullanıcının `.env` dosyası, gerçek veritabanı ve ayar klasörü
     olduğu yerde kalır. Değişiklik küçük ve geri alınabilir.
   - Eksi: Kodda iki ad yaşar; yeni okuyan biri "cuzdan" ile "Walleteria"nın aynı şey olduğunu
     öğrenmeli (README ve CLAUDE.md bunu söylüyor).
2. **Görünen ad + komut adı (`walleteria`).**
   - Artı: Kullanıcı terminalde de yeni adı yazar.
   - Eksi: Belgelerdeki, betiklerdeki ve alışkanlıktaki bütün `cuzdan ...` çağrıları değişir; crate
     adları yine eski kalır, iki ad yine yaşar.
3. **Tam yeniden adlandırma** (crate'ler, ortam değişkenleri, dosya yolları).
   - Artı: Tek ad.
   - Eksi: Eski ortam değişkenlerini ve veri yollarını okuyan geçiş kodu gerekir; kullanıcının
     `.env` ve `data/` klasörünü elle güncellemesi gerekir. Git geçmişi ve öğrenme notları
     (`docs/ogrenme/M00`–`M14`) eski adlarla dolu kalır, okurken kafa karıştırır.

## Karar
**Seçenek 1** (kullanıcının seçimi). Görünen ad tek bir sabitte: `cuzdan_gui::app::APP_NAME`. İkon tek
bir SVG dosyası (`crates/cuzdan-gui/assets/icon/walleteria.svg`); kenar çubuğu onu doğrudan gösterir,
pencere ikonu için `resvg` ile piksele çevrilir (`icon::window_icon`). `resvg` iced'in `svg`
özelliğiyle zaten derlendiği için doğrudan bağımlılık olarak eklemek yeni derleme getirmedi.

## Sonuçlar
- `cuzdan` komutu, crate'ler, ortam değişkenleri ve veri yolları değişmedi.
- Windows Gezgini'nde `.exe` dosyası hâlâ varsayılan ikonla görünür (çalışırken pencere ve görev
  çubuğu ikonu doğru). Dosya ikonu için `embed-resource` ve `.ico` gerekir; istenirse ayrı bir iş.
- İleride tam yeniden adlandırma istenirse seçenek 3'ün geçiş adımları bu ADR'nin yerini alan
  yeni bir ADR'de planlanır.
