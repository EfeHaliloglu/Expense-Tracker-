# 0005 — Banka biçimleri kodla değil yapılandırmayla tanımlanır

- Durum: Kabul edildi
- Aşama: M02

## Bağlam
Her banka ekstreyi farklı verir: ayırıcı (`;` / `,`), tarih biçimi, sütun adları, tutar düzeni (tek işaretli sütun ya da ayrı Borç/Alacak), kodlama (UTF-8 / Windows-1254). Yeni bir bankayı desteklemek ne kadar zor olmalı?

## Seçenekler
- **Banka başına bir Rust tipi** (`GarantiParser`, `IsbankParser` ... hepsi `StatementParser` uygular): Her banka için tam esneklik (garip başlıklar, çok satırlı kayıtlar). Ama her yeni banka derleme ve kod demek; çoğu fark zaten "hangi sütun hangi anlamda" gibi veri.
- **Tek genel parser + TOML yapılandırması**: Yeni banka = `config/bicimler.toml`'a bir blok. Kod değişmez, test edilen mantık tek. Sınırı: yapılandırmanın ifade edemediği ekstreler (başlıktan önce açıklama satırları, birleşik sütunlar) için yetersiz kalır.
- **Gömülü betik dili** (Lua, Rhai): Sınırsız esneklik. Bu proje için aşırı karmaşık ve öğrenme hedefinin dışında.

## Karar
**Tek `ConfigurableCsvParser` + `config/bicimler.toml`.** Tutar düzeni `AmountLayout` enum'u (serde etiketli enum, `layout = "single" | "debit_credit"`) olarak modellendi; böylece "tek sütun ve borç/alacak aynı anda dolu" gibi anlamsız kombinasyonlar yazılamaz. `StatementParser` **trait'i** yine de var: M06'da Excel parser'ı aynı sözleşmeyi uygulayacak, kod yazmayı gerektiren bankalar da aynı yolu kullanabilir.

Ek kararlar:
- TOML'da `[[format]]` listesi ve `name` alanı kullanıldı (ad → biçim `HashMap`'i yerine), çünkü sıra korunur ve harita tipi gerekmez.
- `deny_unknown_fields`: yapılandırmadaki yazım hataları sessizce yok sayılmaz.
- Sütun başlıkları **harfi harfine** eşleşir (büyük/küçük harf duyarlı). Türkçe `I`/`ı`, `İ`/`i` dönüşümü tuzaklı olduğundan "akıllı" eşleştirme yapılmadı.
- Borç sütunu işaretli de gelse `abs` alınır: sütunun anlamı (borç = gider) işaretten önce gelir.
- Gerçek bankaların adları depoya yazılmadı; `ornek-*` adlı sentetik biçimler var. Kişinin kendi bankası için tanımı `config/bicimler.toml`'a eklemesi önerilen alıştırma.

## Sonuçlar
- Kolaylaştırdı: Yeni banka eklemek TOML düzenlemek; biçim dosyası bir test (`repository_config_file_is_valid`) ile her zaman geçerli tutuluyor.
- Zorlaştırdı: Yapılandırmaya sığmayan ekstreler için ya yapılandırma modeli genişler (ör. `skip_lines`) ya da ikinci bir `StatementParser` implementasyonu yazılır. İlk ihtiyaç doğunca karar verilecek (Fikir Havuzu'na eklenebilir).
- Gelecek: M06'da Excel biçimi ve parser seçimi (registry) bu yapılandırmaya `kind = "csv" | "xlsx"` gibi bir alan eklenerek genişleyecek.
