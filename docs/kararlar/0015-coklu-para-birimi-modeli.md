# 0015 — Çoklu para birimi modeli

- Durum: Kabul edildi
- Aşama: M10

## Bağlam
Ekstreler yalnızca TL olmayabilir (yurt dışı kart harcaması, dolar hesabı). `Money` şimdiye kadar TL kuruşuydu ve `+`, `Sum`, raporlar, bütçe, parmak izi, SQLite şeması buna dayanıyor (yaklaşık 100 `Money::from_kurus` çağrısı). İstenen: (1) farklı para birimlerini toplamak **hata vermeli**, (2) raporlar TL karşılığını göstermeli, (3) kurlar önbelleklenmeli. Tasarım sorusu: para birimi kontrolü **derleme zamanında mı, çalışma zamanında mı** yapılmalı ve bunu `Money`'nin içine mi koymalıyız?

## Seçenekler
1. **`Money { minor, currency }`: her tutar kendi para birimini taşır, `Add` çalışma zamanında denetler.**
   - Artı: tek tip, "her tutar etiketli" modeli en sezgisel olan.
   - Eksi: `+` operatörü hata döndüremez; ya panik eder (yasak) ya da `Add`'i kaldırıp bütün toplama yerlerini `Result`'a çevirmek gerekir. Rapor, bütçe, TUI, API ve CLI'daki ~100 çağrı yerinde "farklı para birimi" hatası ele alınır; hatanın gerçekte asla oluşmaması gereken yerlerde (TL raporu) bile. Her `Money` +1 bayt etiket + dolgu taşır.
2. **Phantom type (`Money<Try>`, `Money<Usd>`): derleme zamanı denetimi.**
   - Artı: `Money<Usd> + Money<Eur>` derlenmez; çalışma zamanı maliyeti sıfır.
   - Eksi: Para birimi **veriden** (CSV başlığı, veritabanı sütunu) çalışma zamanında okunur; `Vec<Transaction>` içinde farklı birimler yaşayacağından `enum`'a sarmak gerekir ve fayda kaybolur. Sabit bilinen birimler için güzel, bizim durumumuzda değil.
3. **Taban para birimi + etiketli orijinal (seçilen):** `Money` yalnızca TL kalır ve toplanabilen **tek** tiptir; yabancı tutar ayrı bir tip olan `CurrencyAmount { minor, currency }` ile etiketlenir ve `Add`'i **yoktur** (yalnızca `checked_add -> Result`). İçe aktarımda tutar işlem gününün kuruyla TL'ye çevrilir (`Transaction::amount`), orijinal `Transaction::original`'da saklanır.

## Karar
**Seçenek 3.**
- **Derleme zamanı:** `Money + CurrencyAmount` ve `CurrencyAmount + CurrencyAmount` derlenmez (E0308 / E0369, bkz. M10 notu): TL ile döviz karışımı tipten imkânsız. Raporlar yalnızca `Money` (TL) gördüğünden hiçbir yerde "para birimi uyuşmazlığı" ele alınmaz; aritmetik değişmeden kalır.
- **Çalışma zamanı:** Yalnızca aynı tipin içinde (iki `CurrencyAmount`) birim uyuşmazlığı çalışma zamanında `CurrencyError::Mismatch` olur. Para birimi veriden geldiği için bu kaçınılmazdır.
- **Kur zamanı:** TL karşılığı **içe aktarım anında** işlem gününün (ya da öncesindeki en yakın günün) kuruyla hesaplanıp saklanır. Raporlar kurdan bağımsız, deterministik ve sonradan değişmez kalır. Bir yabancı para işlemi için `MAX_RATE_AGE_DAYS = 10` günden eski kur kullanılmaz; kur yoksa **hiçbir işlem kaydedilmez** ve hata `cuzdan kur guncelle`yi önerir.
- **Yuvarlama ve hassasiyet:** Kur `Rate(i64)` = mikro-TL (6 hane); TCMB 4 hane verir. Çarpma `i128` ile, yarım değerler sıfırdan uzağa yuvarlanır (`Money::divide_rounded` ile aynı kural). `f64` yok (ADR 0001).
- **Desteklenen birimler:** TRY, USD, EUR, GBP; hepsi 2 ondalıklıdır. JPY gibi 0 ondalıklı ya da TCMB'de 100 birim için verilen paralar bilerek dışarıda (`Unit != 1` atlanır).
- **Parmak izi:** Yabancı para işlemlerinde **orijinal tutardan** (`-1250USD`) hesaplanır, TL karşılığından değil. Kur sonradan düzeltilse de aynı ekstre tekrar yüklenince çift kayıt oluşmaz. TL işlemlerin parmak izi biçimi değişmedi (mevcut veritabanları geçerli kalır).
- **Depolama:** Göç 2 (`user_version` 2): `transactions.original_minor/original_currency` (NULL = TL), `exchange_rates(currency, date, rate_micro)` ve `sent_alerts` (ADR 0016). `ALTER TABLE ADD COLUMN` eski satırları bozmaz; dolu bir v1 veritabanının yükseltilmesi testle doğrulandı.
- **Kur kaynağı:** TCMB `ForexSelling` (döviz satış). Gerekçe ve sınırı kodda (`tcmb.rs`).
- **Para birimi biçim tanımında:** `config/bicimler.toml` içinde `currency = "USD"`; ayrıştırıcı tutarı o birimin enç küçük biriminde okur ve `StatementParser::currency()` ile bildirir, çevirmez (kurlar ağdan/depodan gelir; ayrıştırıcı ağı/depoyu bilmemeli).

## Sonuçlar
- Kolaylaştırdı: Çekirdekte aritmetik, rapor, bütçe, TUI değişmedi; hepsi TL ile çalışmaya devam ediyor. Refactor yüzeyi küçük kaldı: `Transaction`'a bir alan, fingerprint'te bir `match`, depoda iki sütun.
- Zorlaştırdı / sınırlar: (1) Kur işlem günü kuruyla sabitlenir; bankanın gerçekte uyguladığı kur (marj dahil) ile fark olabilir. Banka TL karşılığını da veriyorsa onu kullanmak daha doğrudur (Fikir Havuzu: `reference`/TL sütunu). (2) Bir ekstre tek para birimli olmak zorunda (satır başına değil). (3) Kur sonradan düzeltilirse mevcut işlemlerin TL karşılığı **yeniden hesaplanmaz**. (4) Hesap bazında birim yok; "dolar hesabı" kavramı Hesap (account) fikriyle (ADR 0009 sınır 2) birlikte ele alınmalı. (5) TUI yabancı para orijinalini göstermiyor (CLI ve API gösteriyor).
- Seçenek 1/2'nin daha iyi olacağı durum: bir hesabın bakiyesini kendi biriminde tutan bir muhasebe uygulaması; orada TL karşılığı değil orijinal birimdeki toplam asıl veridir.
