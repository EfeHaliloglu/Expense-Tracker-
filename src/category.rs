//! Harcama kategorileri: kapalı bir küme (enum).
//!
//! M03'te kategoriler yapılandırmadan gelecek; o zaman bu tipi gözden geçireceğiz.

use std::fmt;

// [OGREN] Enum varyantları arasında veri taşımayan basit bir enum `Copy` olabilir:
// bir sayı kadar ucuzdur, bu yüzden `.clone()` yazmadan serbestçe kopyalanır.
// [KIYAS] C# enum'u gibi görünür ama Rust'ta `match` tüm varyantları ele almak zorundadır;
// yeni bir kategori eklersen eksik yerleri derleyici gösterir.
/// Bir işlemin ait olduğu harcama kategorisi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Groceries,
    Dining,
    Transport,
    Utilities,
    Subscriptions,
    Health,
    Entertainment,
    Other,
}

impl Category {
    /// Tüm kategoriler, ekranda gösterim sırasıyla.
    pub const ALL: [Category; 8] = [
        Category::Groceries,
        Category::Dining,
        Category::Transport,
        Category::Utilities,
        Category::Subscriptions,
        Category::Health,
        Category::Entertainment,
        Category::Other,
    ];
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Category::Groceries => "Market",
            Category::Dining => "Yeme-İçme",
            Category::Transport => "Ulaşım",
            Category::Utilities => "Faturalar",
            Category::Subscriptions => "Abonelikler",
            Category::Health => "Sağlık",
            Category::Entertainment => "Eğlence",
            Category::Other => "Diğer",
        };
        f.pad(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_turkish_names() {
        assert_eq!(Category::Groceries.to_string(), "Market");
        assert_eq!(Category::Other.to_string(), "Diğer");
    }

    #[test]
    fn all_contains_every_category_once() {
        assert_eq!(Category::ALL.len(), 8);
        for (i, a) in Category::ALL.iter().enumerate() {
            for b in &Category::ALL[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }
}
