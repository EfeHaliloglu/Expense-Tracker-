//! Kural motoru: işlem açıklamasına bakıp kategori seçer.
//!
//! Kurallar `config/kurallar.toml` dosyasından gelir (kodda kategori listesi yok). Eşleştirme
//! `normalize` edilmiş metin üzerinde yapılır. Çakışma çözümü: ADR 0007.

use std::fmt;

use regex::Regex;
use serde::Deserialize;

use crate::category::Category;
use crate::error::RuleError;
use crate::normalize::normalize;
use crate::transaction::Transaction;

// [OGREN] Eşleşme türlerini bir enum olarak modellemek, "bir kural şu üç şeyden TAM OLARAK
// birini yapar" bilgisini tipe gömer. Her varyant kendi verisini taşır: `Contains` bir kalıp
// listesi, `Regex` derlenmiş bir düzenli ifade. Davranış (`matches`) tek bir `match` içinde,
// yeni varyant eklendiğinde derleyici eksik kolları göstererek.
// [TASARIM] Kalıplar kural yüklenirken BİR kez normalize edilir (ve regex derlenir); her işlem
// için tekrar yapılmaz. Bu, "dış veriyi sınırda bir kez ayrıştır" ilkesinin devamıdır (ADR 0004).
/// Bir açıklamanın bir kurala uyup uymadığını belirleyen eşleştirici.
#[derive(Debug, Clone)]
pub enum Matcher {
    /// Açıklama kalıplardan herhangi birini içeriyorsa eşleşir. Kalıplar normalize edilmiştir.
    Contains(Vec<String>),
    /// Açıklama kalıplardan biriyle başlıyorsa eşleşir. Kalıplar normalize edilmiştir.
    StartsWith(Vec<String>),
    /// Açıklama düzenli ifadeye uyuyorsa eşleşir. Regex, normalize edilmiş metne uygulanır.
    Regex(Regex),
}

impl Matcher {
    // [OGREN] CLOSURE'LAR. `|pattern| text.contains(pattern.as_str())` bir closure'dır:
    // adsız, çevresindeki değişkenleri (burada `text`) yakalayabilen küçük bir fonksiyon.
    // Yakalama biçimine göre üç trait'ten birini (ya da birkaçını) uygular:
    //   - `Fn`:     yakaladığını yalnızca OKUR; istediği kadar çağrılabilir. Burada `any` ve
    //               `find_map` closure'ları böyle: `text`'i okurlar.
    //   - `FnMut`:  yakaladığını DEĞİŞTİRİR; çağrılabilir ama aynı anda tek kullanıcı. Örnek:
    //               `sort_by_key` her karşılaştırmada çağırır, bir sayaç tutabilirdi.
    //   - `FnOnce`: yakaladığını TÜKETİR (taşır); en çok bir kez çağrılabilir. Örnek: M02'deki
    //               `ok_or_else(|| ConfigError::UnknownFormat { name: ..., available })`;
    //               `available` closure'a taşındı.
    // Her `Fn` aynı zamanda `FnMut` ve `FnOnce`'tır; fonksiyonlar en gevşek olanı ister.
    // [KIYAS] C#'taki lambda ve `Func<>`'a benzer; fark, Rust'ta yakalamanın (referans mı,
    // taşıma mı) derleyici tarafından denetlenmesi ve yukarıdaki üç türe ayrılması.
    /// Normalize edilmiş açıklamanın bu eşleştiriciye uyup uymadığı.
    pub fn matches(&self, normalized_text: &str) -> bool {
        self.find(normalized_text).is_some()
    }

    // [OGREN] Dönen `&str` NEREDEN ödünç alınıyor? İki referans parametre var (`&self` ve
    // `normalized_text`); ömür eleme kuralına göre metodlarda dönüş `&self`'in ömrünü alır.
    // Burada doğru olan da bu: dönen kalıp kuralın içindeki `String`'tir, açıklamadan bir parça
    // değil. Açıklamanın bir parçasını döndürseydik (`&normalized_text[..]`) derleyici hata verir,
    // ömrü açıkça yazmamızı isterdi.
    /// Açıklamaya uyan İLK kalıp ve eşleşme türü; hiçbiri uymazsa `None`.
    pub fn find(&self, normalized_text: &str) -> Option<(MatchKind, &str)> {
        match self {
            // `find`: closure'ın `true` döndüğü ilk öğeyi verir; `any`'nin "hangisi?" sorusuna
            // da cevap veren hâli.
            Matcher::Contains(patterns) => patterns
                .iter()
                .find(|pattern| normalized_text.contains(pattern.as_str()))
                .map(|pattern| (MatchKind::Contains, pattern.as_str())),
            Matcher::StartsWith(patterns) => patterns
                .iter()
                .find(|pattern| normalized_text.starts_with(pattern.as_str()))
                .map(|pattern| (MatchKind::StartsWith, pattern.as_str())),
            Matcher::Regex(regex) => regex
                .is_match(normalized_text)
                .then(|| (MatchKind::Regex, regex.as_str())),
        }
    }
}

/// Eşleşmenin türü (`kurallar.toml`'daki `iceren`, `baslar`, `regex`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    /// `iceren`: açıklama kalıbı içeriyor.
    Contains,
    /// `baslar`: açıklama kalıpla başlıyor.
    StartsWith,
    /// `regex`: açıklama düzenli ifadeye uyuyor.
    Regex,
}

/// Bir açıklamanın NEDEN bir kategoriye düştüğü: hangi kural, hangi kalıp (`RuleSet::explain`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleMatch<'a> {
    /// Kuralın kategorisi.
    pub category: &'a Category,
    /// Eşleşme türü.
    pub kind: MatchKind,
    /// Eşleşen kalıp (normalize edilmiş hâliyle) ya da düzenli ifade.
    pub pattern: &'a str,
}

/// Kullanıcıya gösterilen açıklama: `açıklama "migros" içeriyor`.
impl fmt::Display for RuleMatch<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            MatchKind::Contains => write!(f, "açıklama \"{}\" içeriyor", self.pattern),
            MatchKind::StartsWith => write!(f, "açıklama \"{}\" ile başlıyor", self.pattern),
            MatchKind::Regex => write!(f, "açıklama '{}' düzenli ifadesine uyuyor", self.pattern),
        }
    }
}

/// Tek bir kural: eşleşirse `category` atanır. Büyük `priority` önce denenir.
#[derive(Debug, Clone)]
pub struct Rule {
    pub category: Category,
    pub priority: i32,
    pub matcher: Matcher,
}

// [OGREN] Bu struct neden bir ömür parametresi (`RuleSet<'a>`) taşımıyor? `Rule` içinde
// `&str` yerine SAHİPLİ tipler var (`Category` içinde `String`, `Vec<String>`, `Regex`).
// Referans tutsaydık (`patterns: Vec<&'a str>`), kural kümesi onu üreten TOML metninden uzun
// yaşayamazdı ve `RuleSet<'a>` yapıyı kullanan her yere ömür bulaşırdı. Yükleme sırasında bir
// kez kopyalamak (`to_string`) bu karmaşıklığı tamamen ortadan kaldırır; kopya, kural sayısı
// kadardır ve işlem başına değil, açılışta bir kez ödenir.
/// Öncelik sırasına dizilmiş kurallar. Kural bulmak için `categorize` kullanılır.
#[derive(Debug, Clone, Default)]
pub struct RuleSet {
    rules: Vec<Rule>,
}

impl RuleSet {
    // [TASARIM] Sıralama kurucuda yapılır, böylece `categorize` hep "ilk eşleşen kazanır" diye
    // basit kalır. `sort_by_key` KARARLI (stable) bir sıralamadır: eşit önceliklilerin dosyadaki
    // göreli sırası korunur. Bu, ADR 0007'deki "eşitlikte önce yazılan kazanır" kuralının kendisi.
    // [DIKKAT] `sort_unstable_by_key` daha hızlı ama eşit öğelerin sırasını bozabilir; burada
    // sıra davranışın parçası olduğu için kullanılmaz.
    /// Kuralları önceliğe göre (büyükten küçüğe) dizerek bir küme oluşturur.
    pub fn new(mut rules: Vec<Rule>) -> RuleSet {
        rules.sort_by_key(|rule| std::cmp::Reverse(rule.priority));
        RuleSet { rules }
    }

    /// `kurallar.toml` metnini okuyup doğrular. Dosyayı açmak çağıranın işidir.
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_core::rules::RuleSet;
    ///
    /// let toml = r#"
    /// [[kural]]
    /// kategori = "Market"
    /// iceren = ["migros"]
    /// "#;
    /// let rules = RuleSet::from_toml_str(toml).unwrap();
    /// assert_eq!(rules.categorize("MİGROS ANKARA").unwrap().name(), "Market");
    /// ```
    pub fn from_toml_str(text: &str) -> Result<RuleSet, RuleError> {
        let file: RawRuleFile = toml::from_str(text)?;

        let mut rules = Vec::with_capacity(file.rules.len());
        for (position, raw) in file.rules.into_iter().enumerate() {
            // Kullanıcıya kural sırası 1'den başlayarak gösterilir.
            rules.push(raw.into_rule(position + 1)?);
        }

        Ok(RuleSet::new(rules))
    }

    // [OGREN] Dönüş tipi `Option<&Category>`: kategoriyi KOPYALAMADAN, kural kümesinin içindeki
    // `Category`'ye bir referans veriyoruz. Ömür parametresi yazmadık çünkü `&self` olan
    // metodlarda derleyici "dönen referans `self` kadar yaşar" kuralını kendisi uygular
    // (ömür eleme, bkz. docs/ogrenme/M01). Açık hâli:
    // `fn categorize<'a>(&'a self, description: &str) -> Option<&'a Category>`.
    // `description` için ömür vermedik: sonuç ondan ödünç ALMIYOR (M02'deki `field<'r>` ile
    // aynı mantık, ama burada elision doğru sonucu zaten veriyor).
    // `find_map`: her öğeye closure uygular ve ilk `Some` sonucu döndürür; `find` + `map`'in
    // tek adımda birleşimidir. `bool::then_some` ise `true` ise `Some(değer)`, değilse `None` verir.
    /// Açıklamaya uyan ilk kuralın kategorisini döndürür; hiçbiri uymazsa `None`.
    pub fn categorize(&self, description: &str) -> Option<&Category> {
        self.explain(description).map(|found| found.category)
    }

    // [TASARIM] `categorize` bunun üzerine kurulu: "hangi kategori?" ile "neden?" aynı eşleştirme
    // kodundan cevaplanır. İki ayrı döngü olsaydı biri değişip diğeri unutulduğunda arayüz,
    // kategoriyi gerçekte veren kuraldan BAŞKA bir kuralı "neden" olarak gösterebilirdi.
    /// Açıklamaya uyan ilk kural ve eşleşen kalıp; hiçbiri uymazsa `None`.
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_core::rules::RuleSet;
    ///
    /// let rules = RuleSet::from_toml_str(
    ///     "[[kural]]\nkategori = \"Market\"\niceren = [\"a101\", \"migros\"]\n",
    /// )
    /// .unwrap();
    /// let found = rules.explain("MİGROS ANKARA").unwrap();
    /// assert_eq!(found.category.name(), "Market");
    /// assert_eq!(found.to_string(), "açıklama \"migros\" içeriyor");
    /// ```
    pub fn explain(&self, description: &str) -> Option<RuleMatch<'_>> {
        let normalized = normalize(description);

        self.rules.iter().find_map(|rule| {
            rule.matcher
                .find(&normalized)
                .map(|(kind, pattern)| RuleMatch {
                    category: &rule.category,
                    kind,
                    pattern,
                })
        })
    }

    // [OGREN] `&mut [Transaction]`: dilimi DEĞİŞTİREBİLİR ödünç alırız (mutable borrow). Aynı
    // anda tek bir `&mut` olabilir ve onunla birlikte başka hiçbir referans yaşayamaz; derleyici
    // bu kuralla veri yarışını (data race) ve "dolaşırken listeyi değiştirme" hatalarını
    // derleme zamanında engeller. [KIYAS] C#'ta `foreach` içinde koleksiyonu değiştirmek
    // çalışma zamanında `InvalidOperationException` fırlatır; Rust'ta bu kod hiç derlenmez.
    /// Kategorisi boş olan işlemlere kategori atar; dolu olanlara dokunmaz.
    /// Yeni kategori atanan işlem sayısını döndürür.
    pub fn categorize_all(&self, transactions: &mut [Transaction]) -> usize {
        let mut assigned = 0;

        for transaction in transactions.iter_mut() {
            if transaction.category.is_some() {
                continue;
            }

            if let Some(category) = self.categorize(&transaction.description) {
                // [OGREN] `.cloned()`: `Option<&Category>` → `Option<Category>`. Klonlamak burada
                // doğru çözüm: işlem kendi kategorisinin SAHİBİ olmalı; kural kümesine bağlı bir
                // referans tutsaydı `Transaction` bir ömür parametresi taşımak zorunda kalırdı
                // ve kural kümesi yaşadığı sürece işlem de ona bağlı kalırdı.
                transaction.category = Some(category.clone());
                assigned += 1;
            }
        }

        assigned
    }

    /// Kural sayısı.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Hiç kural yoksa `true`.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

/// Bir açıklamadan, kural kalıbı (`iceren`) olarak önerilecek metni çıkarır: normalize edilmiş
/// açıklamanın ilk anlamlı kelimesi (en az 3 harf), yoksa açıklamanın tamamı. Kullanıcı
/// arayüzde bunu düzenleyebilir; öneri yalnızca iyi bir başlangıçtır.
///
/// # Örnek
/// ```
/// use cuzdan_core::rules::suggest_pattern;
///
/// assert_eq!(suggest_pattern("MİGROS ATAŞEHİR"), "migros");
/// assert_eq!(suggest_pattern("A1 ŞUBE"), "sube");
/// assert_eq!(suggest_pattern("NETFLIX.COM"), "netflix");
/// assert_eq!(suggest_pattern("TL"), "tl");
/// ```
pub fn suggest_pattern(description: &str) -> String {
    let normalized = normalize(description);

    // Kelimeler harf/rakam dışındaki her şeyle ayrılır: "netflix.com" → "netflix", "com".
    normalized
        .split(|c: char| !c.is_alphanumeric())
        .find(|word| word.chars().count() >= 3)
        .map_or_else(|| normalized.trim().to_string(), str::to_string)
}

// [DIKKAT] TOML metnini `format!` ile birleştirirken kullanıcı girdisi (`"` ya da `\` içeren bir
// kalıp) dosyayı BOZABİLİR. Değeri `toml::Value::String(..)` olarak yazdırıyoruz: doğru
// kaçışları (escape) toml crate'i yapar. Sonucun geçerliliği testte `RuleSet::from_toml_str` ile
// geri okunarak doğrulanır.
/// `category` için `pattern` içeren bir `[[kural]]` bloğu üretir (dosyaya eklenmeye hazır).
/// Kalıp (kırpıldıktan ve normalize edildikten sonra) boşsa `None` döner: boş kalıp HER
/// açıklamayla eşleşirdi (`RuleError::EmptyPattern`).
pub fn new_rule_toml(category: &Category, pattern: &str) -> Option<String> {
    let pattern = pattern.trim();
    if normalize(pattern).trim().is_empty() {
        return None;
    }

    let category_toml = toml::Value::String(category.name().to_string());
    let pattern_toml = toml::Value::String(pattern.to_string());
    Some(format!(
        "[[kural]]\nkategori = {category_toml}\niceren = [{pattern_toml}]\n"
    ))
}

// [TASARIM] Ham / doğrulanmış ikili: TOML'dan okunan `RawRule` serde'nin istediği biçimdedir
// (üç alan da isteğe bağlı) ve henüz hiçbir söz vermez. `into_rule` onu doğrular ve
// `Rule`'a çevirir; `Rule` ise yalnızca geçerli durumları ifade eder (tam bir eşleştirici,
// geçerli kategori, derlenmiş regex). Serde'nin enum desteği "tam olarak bir alan" kuralını
// kendi başına ifade edemediği için doğrulamayı elle yapıyoruz.
// [KIYAS] DTO → alan nesnesi dönüşümüne benzer (C#'ta `RuleDto` → `Rule`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRuleFile {
    #[serde(rename = "kural", default)]
    rules: Vec<RawRule>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    #[serde(rename = "kategori")]
    category: String,
    #[serde(rename = "oncelik", default)]
    priority: i32,
    #[serde(rename = "iceren")]
    contains: Option<Vec<String>>,
    #[serde(rename = "baslar")]
    starts_with: Option<Vec<String>>,
    regex: Option<String>,
}

impl RawRule {
    /// Ham kuralı doğrulayıp `Rule`'a çevirir. `index`: dosyadaki sıra (1'den başlar).
    fn into_rule(self, index: usize) -> Result<Rule, RuleError> {
        let category = Category::new(&self.category)
            .map_err(|source| RuleError::InvalidCategory { index, source })?;

        // `Some` olan alanlar kaç tane? Tam olarak 1 olmalı.
        let given = [
            self.contains.is_some(),
            self.starts_with.is_some(),
            self.regex.is_some(),
        ]
        .iter()
        .filter(|is_given| **is_given)
        .count();

        let category_name = category.name().to_string();

        let matcher = match (self.contains, self.starts_with, self.regex) {
            (Some(patterns), None, None) => {
                Matcher::Contains(normalize_patterns(patterns, index, &category_name)?)
            }
            (None, Some(patterns), None) => {
                Matcher::StartsWith(normalize_patterns(patterns, index, &category_name)?)
            }
            (None, None, Some(pattern)) => {
                if pattern.trim().is_empty() {
                    return Err(RuleError::EmptyPattern {
                        index,
                        category: category_name,
                    });
                }
                // [DIKKAT] `regex` crate'i geriye dönük izleme (backtracking) yapmaz; çalışma
                // süresi girdiyle doğrusal artar. Kullanıcının yazdığı bir kalıp programı
                // kilitleyemez (kötü niyetli ya da yanlışlıkla yazılmış `(a+)+` gibi ifadeler).
                let regex = Regex::new(&pattern).map_err(|source| RuleError::InvalidRegex {
                    index,
                    category: category_name,
                    source,
                })?;
                Matcher::Regex(regex)
            }
            _ if given == 0 => {
                return Err(RuleError::NoMatcher {
                    index,
                    category: category_name,
                });
            }
            _ => {
                return Err(RuleError::MultipleMatchers {
                    index,
                    category: category_name,
                });
            }
        };

        Ok(Rule {
            category,
            priority: self.priority,
            matcher,
        })
    }
}

/// Kalıpları normalize eder; boş liste ya da boş kalıp hata verir (her şeyle eşleşirdi).
fn normalize_patterns(
    patterns: Vec<String>,
    index: usize,
    category: &str,
) -> Result<Vec<String>, RuleError> {
    let normalized: Vec<String> = patterns
        .iter()
        .map(|pattern| normalize(pattern.trim()))
        .collect();

    if normalized.is_empty() || normalized.iter().any(|pattern| pattern.is_empty()) {
        return Err(RuleError::EmptyPattern {
            index,
            category: category.to_string(),
        });
    }

    Ok(normalized)
}

#[cfg(test)]
mod tests {
    #[test]
    fn suggest_pattern_picks_first_meaningful_word() {
        assert_eq!(suggest_pattern("MİGROS ATAŞEHİR"), "migros");
        assert_eq!(suggest_pattern("  ŞOK  MARKET "), "sok");
        assert_eq!(suggest_pattern("A1 ŞUBE 12"), "sube");
        assert_eq!(suggest_pattern("NETFLIX.COM"), "netflix");
        assert_eq!(suggest_pattern("TL"), "tl");
        assert_eq!(suggest_pattern(""), "");
    }

    #[test]
    fn new_rule_toml_round_trips_through_the_parser() {
        let category = Category::new("Eğlence").unwrap();
        let block = new_rule_toml(&category, " Sinema ").unwrap();

        let set = RuleSet::from_toml_str(&block).unwrap();
        assert_eq!(set.categorize("CINEMAXIMUM SİNEMA"), Some(&category));
        assert_eq!(set.categorize("MİGROS"), None);
    }

    #[test]
    fn new_rule_toml_escapes_hostile_input() {
        // Ters bölü karakteri (U+005C) kaynakta çift yazılmasın diye dışarıdan üretiliyor.
        let backslash = char::from(92_u8);
        let category_name = format!("A \"B\" {backslash} C");
        let pattern = format!("x\"y{backslash}z");

        let category = Category::new(&category_name).unwrap();
        let block = new_rule_toml(&category, &pattern).unwrap();

        // Bozuk kaçış dosyayı okunamaz yapardı; geri okunabiliyor ve değerler korunuyor.
        let set = RuleSet::from_toml_str(&block).unwrap();
        assert_eq!(set.len(), 1);
        assert_eq!(
            set.categorize(&pattern).map(Category::name),
            Some(category_name.as_str())
        );
    }

    #[test]
    fn new_rule_toml_refuses_empty_patterns() {
        let category = Category::new("A").unwrap();
        assert_eq!(new_rule_toml(&category, ""), None);
        assert_eq!(new_rule_toml(&category, "   "), None);
    }

    #[test]
    fn appended_block_keeps_existing_rules_working() {
        let existing = "[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n";
        let block = new_rule_toml(&Category::new("Eğlence").unwrap(), "sinema").unwrap();
        let combined = format!("{existing}\n{block}");

        let set = RuleSet::from_toml_str(&combined).unwrap();
        assert_eq!(set.len(), 2);
    }

    use super::*;
    use crate::money::Money;
    use chrono::NaiveDate;

    fn rules(toml: &str) -> RuleSet {
        RuleSet::from_toml_str(toml).expect("test kuralları geçerli")
    }

    fn category_of(rule_set: &RuleSet, description: &str) -> Option<String> {
        rule_set
            .categorize(description)
            .map(|c| c.name().to_string())
    }

    #[test]
    fn contains_matches_regardless_of_case_and_turkish_letters() {
        let set = rules(
            r#"
            [[kural]]
            kategori = "Market"
            iceren = ["MIGROS", "Şok"]
            "#,
        );

        // Kalıp `MIGROS` (noktasız), açıklama `MİGROS` (noktalı): normalize ikisini eşitler.
        assert_eq!(category_of(&set, "MİGROS ANKARA"), Some("Market".into()));
        assert_eq!(category_of(&set, "migros"), Some("Market".into()));
        assert_eq!(category_of(&set, "KAHVECİ ŞOK"), Some("Market".into()));
        assert_eq!(category_of(&set, "BAŞKA YER"), None);
    }

    #[test]
    fn starts_with_only_matches_at_the_beginning() {
        let set = rules(
            r#"
            [[kural]]
            kategori = "Maaş"
            baslar = ["MAAŞ"]
            "#,
        );

        assert_eq!(category_of(&set, "MAAŞ KASIM"), Some("Maaş".into()));
        assert_eq!(category_of(&set, "EK MAAŞ ÖDEMESİ"), None);
    }

    #[test]
    fn regex_applies_to_normalized_text_and_supports_word_boundaries() {
        let set = rules(
            r#"
            [[kural]]
            kategori = "Market"
            regex = '\b(bim|sok)\b'
            "#,
        );

        assert_eq!(category_of(&set, "BİM 0412"), Some("Market".into()));
        assert_eq!(category_of(&set, "ŞOK MARKET"), Some("Market".into()));
        // "sokak" içinde "sok" geçer ama kelime sınırı yüzünden eşleşmez.
        assert_eq!(category_of(&set, "ATATÜRK SOKAK 5"), None);
    }

    #[test]
    fn higher_priority_wins_even_if_listed_later() {
        let set = rules(
            r#"
            [[kural]]
            kategori = "Market"
            oncelik = 10
            iceren = ["sok"]

            [[kural]]
            kategori = "Yeme-İçme"
            oncelik = 20
            iceren = ["kahve"]
            "#,
        );

        assert_eq!(category_of(&set, "KAHVECİ ŞOK"), Some("Yeme-İçme".into()));
        assert_eq!(category_of(&set, "ŞOK MARKET"), Some("Market".into()));
    }

    #[test]
    fn equal_priority_first_in_file_wins() {
        let set = rules(
            r#"
            [[kural]]
            kategori = "Birinci"
            iceren = ["ortak"]

            [[kural]]
            kategori = "İkinci"
            iceren = ["ortak"]
            "#,
        );

        assert_eq!(category_of(&set, "ORTAK İŞLEM"), Some("Birinci".into()));
    }

    #[test]
    fn priority_defaults_to_zero_and_negative_is_allowed() {
        let set = rules(
            r#"
            [[kural]]
            kategori = "Genel"
            oncelik = -5
            iceren = ["market"]

            [[kural]]
            kategori = "Varsayılan"
            iceren = ["market"]
            "#,
        );

        assert_eq!(category_of(&set, "MARKET"), Some("Varsayılan".into()));
    }

    #[test]
    fn explain_names_the_rule_and_the_pattern_that_matched() {
        let rule_set = rules(
            r#"
            [[kural]]
            kategori = "Yeme-İçme"
            oncelik = 20
            iceren = ["kahve", "kafe"]

            [[kural]]
            kategori = "Market"
            baslar = ["migros"]

            [[kural]]
            kategori = "Ulaşım"
            regex = '\btaksi\b'
            "#,
        );

        let cafe = rule_set.explain("KAFE MOLA").unwrap();
        assert_eq!(cafe.category.name(), "Yeme-İçme");
        assert_eq!((cafe.kind, cafe.pattern), (MatchKind::Contains, "kafe"));
        assert_eq!(cafe.to_string(), "açıklama \"kafe\" içeriyor");

        let market = rule_set.explain("MİGROS ATAŞEHİR").unwrap();
        assert_eq!(market.to_string(), "açıklama \"migros\" ile başlıyor");

        let taxi = rule_set.explain("TAKSİ DURAĞI").unwrap();
        assert_eq!(taxi.kind, MatchKind::Regex);
        assert_eq!(taxi.pattern, r"\btaksi\b");

        assert_eq!(rule_set.explain("BİLİNMEYEN POS"), None);
    }

    #[test]
    fn explain_agrees_with_categorize() {
        // Öncelik: aynı açıklama iki kurala uyuyor; "neden" kategoriyi VEREN kuralı göstermeli.
        let rule_set = rules(
            r#"
            [[kural]]
            kategori = "Market"
            iceren = ["sok"]

            [[kural]]
            kategori = "Yeme-İçme"
            oncelik = 20
            iceren = ["kahveci"]
            "#,
        );
        let description = "KAHVECİ ŞOK";
        let found = rule_set.explain(description).unwrap();
        assert_eq!(Some(found.category), rule_set.categorize(description));
        assert_eq!(found.pattern, "kahveci");
    }

    #[test]
    fn empty_rule_file_is_valid_and_matches_nothing() {
        let set = rules("");
        assert!(set.is_empty());
        assert_eq!(set.categorize("HERHANGİ"), None);
    }

    #[test]
    fn rejects_rule_without_matcher() {
        let error = RuleSet::from_toml_str("[[kural]]\nkategori = \"Market\"\n").unwrap_err();
        assert!(matches!(error, RuleError::NoMatcher { index: 1, .. }));
    }

    #[test]
    fn rejects_rule_with_two_matchers() {
        let error = RuleSet::from_toml_str(
            "[[kural]]\nkategori = \"Market\"\niceren = [\"a\"]\nregex = \"b\"\n",
        )
        .unwrap_err();
        assert!(matches!(
            error,
            RuleError::MultipleMatchers { index: 1, .. }
        ));
    }

    #[test]
    fn rejects_empty_patterns_that_would_match_everything() {
        for body in [
            "iceren = []",
            "iceren = [\"\"]",
            "baslar = [\"  \"]",
            "regex = \"\"",
        ] {
            let toml = format!("[[kural]]\nkategori = \"Market\"\n{body}\n");
            assert!(
                matches!(
                    RuleSet::from_toml_str(&toml),
                    Err(RuleError::EmptyPattern { .. })
                ),
                "{body} reddedilmeliydi"
            );
        }
    }

    #[test]
    fn rejects_invalid_regex_and_reports_rule_number() {
        let toml = "[[kural]]\nkategori = \"A\"\niceren = [\"x\"]\n\n\
                    [[kural]]\nkategori = \"B\"\nregex = \"(\"\n";
        let error = RuleSet::from_toml_str(toml).unwrap_err();
        assert!(matches!(error, RuleError::InvalidRegex { index: 2, .. }));
    }

    #[test]
    fn rejects_blank_category_and_unknown_fields() {
        let blank = "[[kural]]\nkategori = \"  \"\niceren = [\"x\"]\n";
        assert!(matches!(
            RuleSet::from_toml_str(blank),
            Err(RuleError::InvalidCategory { index: 1, .. })
        ));

        let typo = "[[kural]]\nkategori = \"A\"\nicern = [\"x\"]\n";
        assert!(matches!(
            RuleSet::from_toml_str(typo),
            Err(RuleError::Toml(_))
        ));
    }

    fn transaction(id: u32, description: &str, category: Option<Category>) -> Transaction {
        let date = NaiveDate::from_ymd_opt(2026, 11, 1).expect("geçerli tarih");
        Transaction::new(
            id,
            date,
            description.to_string(),
            Money::from_kurus(-100),
            category,
        )
    }

    #[test]
    fn categorize_all_fills_only_missing_categories() {
        let set = rules(
            r#"
            [[kural]]
            kategori = "Market"
            iceren = ["migros"]
            "#,
        );
        let manual = Category::new("Elle Seçilen").unwrap();
        let mut items = vec![
            transaction(1, "MİGROS", None),
            transaction(2, "MİGROS", Some(manual.clone())),
            transaction(3, "BİLİNMEYEN", None),
        ];

        let assigned = set.categorize_all(&mut items);

        assert_eq!(assigned, 1);
        assert_eq!(items[0].category.as_ref().map(|c| c.name()), Some("Market"));
        // Elle atanmış kategori kurallarla ezilmez.
        assert_eq!(items[1].category, Some(manual));
        assert_eq!(items[2].category, None);
    }

    #[test]
    fn repository_rules_file_is_valid() {
        let text = include_str!("../../../config/kurallar.toml");
        assert!(RuleSet::from_toml_str(text).is_ok());
    }
}
