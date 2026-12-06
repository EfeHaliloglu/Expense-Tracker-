# 0004 — Hata yönetimi stratejisi

- Durum: Kabul edildi
- Aşama: M02

## Bağlam
Dış dünya bozuk veri verir: tutar `"yüz lira"` olabilir, tarih `31.02.2026`, dosya yanlış kodlamada. Üç soru var:
1. Hata hangi tiple temsil edilir?
2. Kütüphane ile uygulama (`main`) hatayı nasıl paylaşır?
3. 500 satırlık ekstrede 3. satır bozuksa ne olur: hepsi mi iptal, yoksa geçerliler mi okunur?

## Seçenekler
**Hata tipi**
- **`unwrap`/`panic!`**: En kısa. Ama kullanıcının dosyası bozuk diye program çöker; CLAUDE.md zaten yasaklıyor.
- **Her yerde `anyhow::Error`**: Rahat, ama çağıran "bu tutar hatası mı, kodlama hatası mı?" diye ayıramaz; testte yalnızca mesaj metnini karşılaştırabilirsin.
- **Sınır başına tipli enum (`thiserror`)**: Her hata sınırı (`MoneyParseError`, `ConfigError`, `ImportError`, `RowErrorKind`) kendi enum'una sahip. Çağıran `match` ile karar verir, test `assert_eq!` ile varyantı kontrol eder. Biraz daha kod.

**Satır hatalarında**
- **İlk hatada dur (`Result<Vec<Transaction>, Error>`)**: Basit; ama tek bozuk satır yüzünden tüm ekstre okunamaz.
- **Hataları topla (`ImportReport { transactions, errors }`)**: Kullanıcı geçerli satırları ve hangi satırın neden bozuk olduğunu görür. Dönüş tipi biraz daha karmaşık.

## Karar
- Kütüphane (`src/`) **`thiserror` ile tipli enum'lar** kullanır; **`anyhow` yalnızca `main.rs`'te** durur. Kütüphane "ne olduğunu" söyler, uygulama "kullanıcıya nasıl gösterileceğine" karar verir.
- Hatalar **iki sınıfa** ayrılır:
  - *Dosya geneli* (`ImportError`, `ConfigError`, `DecodeError`): işlemin devam etmesi anlamsız. `Err` olarak döner. Örnek: başlıkta `Tutar` sütunu yok.
  - *Satır düzeyi* (`RowError` = satır numarası + `RowErrorKind`): `ImportReport::errors` içinde **toplanır**, okuma devam eder.
- Hata değerleri girdinin **sahipli kopyasını** (`String`) taşır, `&str` değil. Hata, girdiyi okuyan fonksiyondan uzun yaşar (listeye eklenir, ekrana basılır); ödünç alsaydık hata tiplerine ömür parametresi bulaşırdı.
- Bozuk bayt dizisi `U+FFFD` ile **sessizce değiştirilmez** (`DecodeError`). Yanlış kodlama seçimi fark edilmeden açıklamaları bozmasın.

## Sonuçlar
- Kolaylaştırdı: Testler varyantı doğrudan sınar (`assert_eq!(kind, RowErrorKind::NoAmount)`); `?` ile `#[from]` dönüşümleri sayesinde hata taşıma kodu kısa.
- Zorlaştırdı: Yeni bir hata türü eklemek enum + `#[error]` mesajı demek. Kısmi sonuç yüzünden çağıranın `errors.is_empty()` kontrolünü unutmaması gerekir; CLI bunu özet satırında gösteriyor.
- Gelecek: M04'te kayıt sırasında "kısmi sonuçla ne yapılacak" (hatalıları atla, hepsini reddet) tekrar tartışılacak. M09'da bu enum'lar HTTP durum kodlarına eşlenecek.
