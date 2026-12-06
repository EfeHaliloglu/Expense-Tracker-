//! Türkçe harfe duyarlı metin normalizasyonu: kural eşleştirmeden önce kullanılır.
//!
//! Banka açıklamaları `MİGROS`, `Migros`, `MIGROS` gibi farklı yazımlarla gelir. Hepsini aynı
//! biçime (`migros`) indirgemek, kuralların harf ayrıntısından bağımsız yazılmasını sağlar.

// [DIKKAT] Rust'ın `str::to_lowercase()` fonksiyonu Unicode'un genel (dilden bağımsız)
// kurallarını izler, Türkçe'yi bilmez:
//   - `'İ'` (noktalı büyük I) → `"i̇"`: iki karakter! `i` + birleştirici nokta (U+0307).
//     Sonuç `"migros"` ile eşit olmaz, `contains("migros")` sessizce başarısız olur.
//   - `'I'` (noktasız büyük I) → `'i'`; Türkçe'de doğrusu `'ı'`. Yani `"IĞDIR".to_lowercase()`
//     `"iğdir"` verir, `"ığdır"` değil.
// Bu iki tuzak yüzünden Türkçe metinde `to_lowercase()` ile eşleştirme yapmıyoruz.
// [KIYAS] C#'ta `ToLower()` geçerli kültüre (CultureInfo) bağlıdır; "Türkiye I problemi"
// diye bilinir. Rust'ta kültür gizli bir global değildir: bu fonksiyon kuralı AÇIKÇA yazar.
/// Metni eşleştirmeye hazırlar: Türkçe harfleri ASCII karşılıklarına indirger ve küçültür.
///
/// `ç→c`, `ğ→g`, `ı/İ/I→i`, `ö→o`, `ş→s`, `ü→u`. Diğer harfler Unicode kurallarıyla küçülür.
/// Karar gereği `ı` ve `i` aynı harf sayılır: amaç ayırt etmek değil, eşleştirmektir.
///
/// # Örnek
/// ```
/// use cuzdan_core::normalize::normalize;
///
/// assert_eq!(normalize("MİGROS"), "migros");
/// assert_eq!(normalize("IĞDIR"), normalize("ığdır"));
/// ```
pub fn normalize(text: &str) -> String {
    // Çıktı en fazla girdi kadar bayt olur (Türkçe harfler 2 bayttan 1 bayta iner).
    let mut normalized = String::with_capacity(text.len());

    // [OGREN] `chars()` Unicode "skaler değerleri" (karakterleri) dolaşır; `bytes()` ham UTF-8
    // baytlarını. `'ş'` TEK karakterdir ama İKİ bayttır. Harfleri tek tek dönüştürmek için
    // `chars()` gerekir; `bytes()` ile çalışsaydık bir harfin yarısını dönüştürmeye çalışırdık.
    // [KIYAS] C#'ta `string` UTF-16'dır ve `foreach (char c in s)` UTF-16 birimlerini verir;
    // Rust'ta `char` gerçek bir Unicode karakteridir.
    for character in text.chars() {
        match character {
            'ç' | 'Ç' => normalized.push('c'),
            'ğ' | 'Ğ' => normalized.push('g'),
            'ı' | 'İ' | 'I' => normalized.push('i'),
            'ö' | 'Ö' => normalized.push('o'),
            'ş' | 'Ş' => normalized.push('s'),
            'ü' | 'Ü' => normalized.push('u'),
            // `İ` bazı kaynaklarda `I` + U+0307 olarak ayrışık gelir. `I` zaten `i`
            // oldu; geriye kalan birleştirici noktayı atmazsak `i̇` kalırdı.
            '\u{307}' => {}
            // `to_lowercase()` bir karakter yerine birden çok karakter üretebilir (bir
            // yineleyici döner); `extend` hepsini ekler.
            other => normalized.extend(other.to_lowercase()),
        }
    }

    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std_to_lowercase_is_wrong_for_turkish_dotted_i() {
        // Neden normalize'a ihtiyaç duyduğumuzun kanıtı.
        assert_ne!("MİGROS".to_lowercase(), "migros");
        assert_eq!("MİGROS".to_lowercase().chars().count(), 7); // 6 harf + birleştirici nokta
    }

    #[test]
    fn handles_dotted_capital_i() {
        assert_eq!(normalize("MİGROS"), "migros");
        assert_eq!(normalize("İSTANBUL"), "istanbul");
    }

    #[test]
    fn handles_dotless_i_and_plain_capital_i() {
        assert_eq!(normalize("IĞDIR"), "igdir");
        assert_eq!(normalize("ığdır"), "igdir");
        assert_eq!(normalize("IĞDIR"), normalize("ığdır"));
    }

    #[test]
    fn handles_every_turkish_letter_in_both_cases() {
        assert_eq!(normalize("ÇĞİÖŞÜ"), "cgiosu");
        assert_eq!(normalize("çğıöşü"), "cgiosu");
        assert_eq!(normalize("Çğİöşü"), "cgiosu");
    }

    #[test]
    fn handles_real_world_descriptions() {
        assert_eq!(normalize("ŞOK MARKET"), "sok market");
        assert_eq!(normalize("KAHVECİ ŞOK"), "kahveci sok");
        assert_eq!(normalize("Migros Ankara"), "migros ankara");
    }

    #[test]
    fn removes_combining_dot_above() {
        // "İ" ayrışık biçimde: `I` + U+0307.
        assert_eq!(normalize("MI\u{307}GROS"), "migros");
        // Zaten küçültülmüş kaynaktan gelen `i` + U+0307.
        assert_eq!(normalize("mi\u{307}gros"), "migros");
    }

    #[test]
    fn leaves_ascii_digits_and_punctuation_alone() {
        assert_eq!(normalize("A101 MAĞAZA-12/B"), "a101 magaza-12/b");
    }

    #[test]
    fn keeps_non_turkish_letters_lowercased() {
        assert_eq!(normalize("CAFÉ"), "café");
    }

    #[test]
    fn empty_and_whitespace_are_preserved() {
        assert_eq!(normalize(""), "");
        assert_eq!(normalize("  A  "), "  a  ");
    }

    #[test]
    fn is_idempotent() {
        let once = normalize("İSTANBUL ŞİŞLİ ığdır");
        assert_eq!(normalize(&once), once);
    }

    #[test]
    fn chars_and_bytes_differ_for_turkish_letters() {
        // `ş`: 1 karakter, 2 bayt. Normalizasyon karakter düzeyinde çalışır.
        assert_eq!("ş".chars().count(), 1);
        assert_eq!("ş".len(), 2);
        assert_eq!(normalize("ş").len(), 1);
    }
}
