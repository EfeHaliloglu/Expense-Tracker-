//! Harcama kategorisi: yapılandırmadan gelen, kullanıcının tanımladığı bir ad.
//!
//! M01'de kategoriler kapalı bir `enum`'du. Kategoriler `config/kurallar.toml` dosyasından
//! gelmeye başlayınca açık bir kümeye (`Category(String)` newtype) geçtik.
//! Neden: docs/kararlar/0006-kategori-icin-newtype.md

use std::fmt;

use crate::error::CategoryError;

// [TASARIM] Enum ya da newtype? Enum: yeni kategori = kod değişikliği + derleme; ama derleyici
// her `match`'te eksik kategoriyi gösterir. Newtype: kullanıcı TOML'a yeni kategori yazar,
// kod değişmez ("açık/kapalı ilkesi": genişlemeye açık, değişikliğe kapalı); bedeli, yazım
// hatalarını (`"Markt"`) derleyicinin yakalayamaması. Ayrıntı: ADR 0006.
// [OGREN] Bu kez `Copy` YOK: `String` heap'te yaşar, bit bit kopyalanamaz. Bu yüzden
// `Category` artık değer olarak geçirildiğinde TAŞINIR (move) ve kopya için `.clone()` gerekir.
// `Hash` türetmek, `Category`'yi `HashMap` anahtarı yapabilmemizi sağlar; `Hash` ve `Eq`
// birbiriyle tutarlı olmak zorundadır (eşit değerlerin özeti eşittir), derive bunu garanti eder.
/// Bir işlemin ait olduğu harcama kategorisi, örneğin `"Market"`.
///
/// Ad boş olamaz; baştaki ve sondaki boşluklar atılır. Büyük/küçük harf ayrımı vardır:
/// `"Market"` ile `"market"` farklı kategorilerdir.
///
/// # Örnek
/// ```
/// use cuzdan_core::category::Category;
///
/// let market = Category::new("  Market ").unwrap();
/// assert_eq!(market.name(), "Market");
/// assert!(Category::new("   ").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Category(String);

impl Category {
    /// Kategorisi bulunamayan harcamaların toplandığı ad.
    const OTHER_NAME: &'static str = "Diğer";

    // [TASARIM] "Parse, don't validate": boş bir kategori adı oluşturulamaz. Alan özel
    // (private) olduğu için `Category("")` yazılamaz; her `Category` değeri geçerlidir.
    /// Adı doğrulayıp bir kategori oluşturur.
    pub fn new(name: &str) -> Result<Category, CategoryError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(CategoryError::Empty);
        }
        Ok(Category(trimmed.to_string()))
    }

    /// `"Diğer"` kategorisi: kategorisiz harcamaların özetlerdeki karşılığı.
    pub fn other() -> Category {
        Category(Category::OTHER_NAME.to_string())
    }

    /// Bu, kategorisiz harcamaların toplandığı `"Diğer"` kategorisi mi?
    ///
    /// Karşılaştırma için `== Category::other()` de yazılabilirdi ama her çağrıda yeni bir
    /// `String` ayırırdı; ada bakmak yeterli.
    pub fn is_other(&self) -> bool {
        self.0 == Category::OTHER_NAME
    }

    /// Kategorinin adı.
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_trims_whitespace() {
        assert_eq!(Category::new("  Market ").unwrap().name(), "Market");
    }

    #[test]
    fn new_rejects_empty_and_blank_names() {
        assert_eq!(Category::new(""), Err(CategoryError::Empty));
        assert_eq!(Category::new(" \t "), Err(CategoryError::Empty));
    }

    #[test]
    fn names_are_case_sensitive() {
        assert_ne!(Category::new("Market"), Category::new("market"));
    }

    #[test]
    fn displays_its_name_and_respects_width() {
        let category = Category::new("Ulaşım").unwrap();
        assert_eq!(category.to_string(), "Ulaşım");
        assert_eq!(format!("{category:<8}|"), "Ulaşım  |");
    }

    #[test]
    fn other_is_diger() {
        assert_eq!(Category::other().name(), "Diğer");
        assert!(Category::other().is_other());
        assert!(!Category::new("Market").unwrap().is_other());
    }
}
