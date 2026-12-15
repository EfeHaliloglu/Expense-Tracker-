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
    /// Eşleşme türü.
    pub fn kind(&self) -> MatchKind {
        match self {
            Matcher::Contains(_) => MatchKind::Contains,
            Matcher::StartsWith(_) => MatchKind::StartsWith,
            Matcher::Regex(_) => MatchKind::Regex,
        }
    }

    /// Kalıplar (normalize edilmiş hâlleriyle); düzenli ifadede tek öğe, ifadenin kendisi.
    pub fn patterns(&self) -> Vec<&str> {
        match self {
            Matcher::Contains(patterns) | Matcher::StartsWith(patterns) => {
                patterns.iter().map(String::as_str).collect()
            }
            Matcher::Regex(regex) => vec![regex.as_str()],
        }
    }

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

/// Denenme sırasındaki bir kuralın eşleşmesi: kuralın sırası ve nedeni (`RuleSet::trace`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankedMatch<'a> {
    /// Kuralın denenme sırasındaki yeri, 0'dan başlar (`RuleSet::rules` dizisindeki konumu).
    pub index: usize,
    /// Eşleşmenin nedeni.
    pub found: RuleMatch<'a>,
}

/// Bir açıklamanın BÜTÜN kurallara karşı denenmesi: kazanan ve "eşleşirdi, sırası gelmedi" diyenler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trace<'a> {
    /// Kuralların gördüğü metin: açıklamanın normalize edilmiş hâli.
    pub normalized: String,
    /// Eşleşen bütün kurallar, denenme sırasıyla. İlki kazanır.
    pub matches: Vec<RankedMatch<'a>>,
}

impl<'a> Trace<'a> {
    /// Kategoriyi veren kural; hiçbiri eşleşmediyse `None`.
    pub fn winner(&self) -> Option<&RankedMatch<'a>> {
        self.matches.first()
    }

    /// Eşleşen ama sırası gelmediği için kategori veremeyen kurallar.
    pub fn shadowed(&self) -> &[RankedMatch<'a>] {
        // `get(1..)`: boş dizide `&self.matches[1..]` panik ederdi; `get` `None` verir.
        self.matches.get(1..).unwrap_or_default()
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
        self.matching(&normalized).next().map(|ranked| ranked.found)
    }

    // [OGREN] TEMBEL YİNELEYİCİ (lazy iterator) döndürmek: `impl Iterator<Item = ..>` "somut tipini
    // söylemediğim bir yineleyici" demektir (`Enumerate<FilterMap<..>>` gibi uzun bir tip). Hiçbir
    // kural, biri `next()` diyene kadar denenmez. Bu yüzden üç kullanım tek kaynaktan gelir:
    //   - `explain` yalnızca `next()` der: ilk eşleşmeden sonra durur (eski `find_map` kadar ucuz).
    //   - `trace` `collect()` der: bütün eşleşmeleri ister.
    //   - `win_counts` her açıklama için `next()` der.
    // Kazananı bulan kod ile "kim daha eşleşirdi" diyen kod ayrı döngüler olsaydı biri değişip
    // diğeri unutulduğunda Kurallar ekranı yanlış kuralı "kazanan" gösterebilirdi.
    // [OGREN] Dönen yineleyici HEM `self`'ten HEM `normalized`'dan ödünç alır (closure ikisini de
    // kullanıyor). Edition 2024'te `impl Trait` dönüşü imzadaki bütün ömürleri kendiliğinden
    // yakalar (bkz. docs/ogrenme/M05). M05'teki `with_category`'de bu İSTENMİYORDU ve `+ use<'a>`
    // ile daraltılmıştı; burada tam istenen bu: yineleyici `normalized`'dan uzun yaşamamalı. Öğeler
    // (`RankedMatch<'r>`) ise yalnızca kurallardan ödünç alır; `explain` metni yerel bir `String`
    // olarak tutup `next()`'in sonucunu yine de döndürebiliyor.
    // [KIYAS] C#'taki `yield return` ile yazılmış bir `IEnumerable<T>` gibi: sorgu, sonuç
    // istenene kadar çalışmaz. LINQ'teki `.First()` bizim `next()`'imiz.
    /// Açıklamaya (normalize edilmiş) uyan kurallar, denenme sırasıyla; tembel.
    fn matching<'r>(&'r self, normalized: &str) -> impl Iterator<Item = RankedMatch<'r>> {
        self.rules
            .iter()
            .enumerate()
            .filter_map(move |(index, rule)| {
                rule.matcher
                    .find(normalized)
                    .map(|(kind, pattern)| RankedMatch {
                        index,
                        found: RuleMatch {
                            category: &rule.category,
                            kind,
                            pattern,
                        },
                    })
            })
    }

    /// Açıklamayı BÜTÜN kurallara karşı dener: kazanan, sırası gelmeyenler ve normalize edilmiş metin.
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_core::rules::RuleSet;
    ///
    /// let rules = RuleSet::from_toml_str(
    ///     "[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n\
    ///      [[kural]]\nkategori = \"Alışveriş\"\niceren = [\"migros\"]\n",
    /// )
    /// .unwrap();
    /// let trace = rules.trace("MİGROS ANKARA");
    /// assert_eq!(trace.normalized, "migros ankara");
    /// assert_eq!(trace.winner().unwrap().found.category.name(), "Market");
    /// assert_eq!(trace.shadowed()[0].found.category.name(), "Alışveriş");
    /// ```
    pub fn trace(&self, description: &str) -> Trace<'_> {
        let normalized = normalize(description);
        let matches = self.matching(&normalized).collect();
        // `normalized` burada taşınabilir: onu ödünç alan yineleyici `collect` ile tükendi ve düştü.
        Trace {
            normalized,
            matches,
        }
    }

    /// Her kuralın kaç açıklamada KAZANDIĞI (kategoriyi verdiği), `rules()` sırasıyla.
    ///
    /// Sıfır, kuralın bu açıklamalarda hiç işe yaramadığını söyler: ya hiç eşleşmiyor ya da hep
    /// önündeki bir kural kazanıyor.
    pub fn win_counts<'d>(&self, descriptions: impl IntoIterator<Item = &'d str>) -> Vec<usize> {
        let mut counts = vec![0; self.rules.len()];
        for description in descriptions {
            let normalized = normalize(description);
            if let Some(winner) = self.matching(&normalized).next() {
                // `index` `rules` dizisinden geliyor, `counts` da aynı uzunlukta: taşma yok.
                counts[winner.index] += 1;
            }
        }
        counts
    }

    /// Kurallar, denenme sırasıyla (öncelik büyükten küçüğe, eşitse dosyadaki sıra).
    pub fn rules(&self) -> &[Rule] {
        &self.rules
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

    // [OGREN] KURU ÇALIŞTIRMA (dry run): `plan` hiçbir şeyi değiştirmez, yalnızca "uygulasaydık ne
    // olurdu?" listesini döner. Arayüzdeki önizleme bu listeyi GÖSTERİR, kaydetme aynı listeyi
    // UYGULAR. "Önizlemede 14 dedi, kaydedince 15 oldu" gibi bir tutarsızlık bu yüzden imkânsız:
    // iki ayrı hesap yok, tek bir hesap ve iki kullanım var (ROADMAP M16 kabul kriteri).
    // İKİ AYRI ÖMÜR: sonuçtaki `category` kurallardan (`'r`), `transaction` işlemlerden (`'t`) ödünç
    // alınır. İlk sürümde ikisine tek `'a` verilmişti ve "sadelik" diye savunulmuştu; arayüz,
    // GEÇİCİ bir aday kümeyle (`with_rule`) planlayıp işlem referanslarını dışarı döndürmeye
    // çalışınca E0515 verdi: tek ömür, işlem referanslarını da o geçici kümeye bağlıyordu.
    // Ayrı ömürler gerçeği söyler: işlem referansları kurallardan bağımsız yaşar.
    // Bkz. docs/ogrenme/M16a, derleyici günlüğü.
    /// Kategorisiz işlemlerden hangisinin hangi kategoriyi ALACAĞI; hiçbir şeyi değiştirmez.
    /// Kategorisi olan işlemler atlanır (kurallar elle atanmış kategoriyi ezmez, ADR 0007).
    ///
    /// # Örnek
    /// ```
    /// use chrono::NaiveDate;
    /// use cuzdan_core::money::Money;
    /// use cuzdan_core::rules::RuleSet;
    /// use cuzdan_core::transaction::Transaction;
    ///
    /// let rules = RuleSet::from_toml_str("[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n")
    ///     .unwrap();
    /// let day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    /// let items = vec![
    ///     Transaction::new(1, day, "MİGROS".into(), Money::from_kurus(-100), None),
    ///     Transaction::new(2, day, "KAFE".into(), Money::from_kurus(-100), None),
    /// ];
    /// let plan = rules.plan(&items);
    /// assert_eq!(plan.len(), 1);
    /// assert_eq!(plan[0].transaction.id, 1);
    /// ```
    pub fn plan<'r, 't>(&'r self, transactions: &'t [Transaction]) -> Vec<Planned<'r, 't>> {
        transactions
            .iter()
            .filter(|transaction| transaction.category.is_none())
            .filter_map(|transaction| {
                self.categorize(&transaction.description)
                    .map(|category| Planned {
                        transaction,
                        category,
                    })
            })
            .collect()
    }

    // [OGREN] `self.rules.clone()`: burada klon gerçekten gerekli, borrow checker'ı susturmak için
    // değil. Aday küme (`with_rule`) mevcut kümeyi DEĞİŞTİRMEMELİ: kullanıcı kalıbı yazarken her
    // tuşta yeni bir aday kurulur ve vazgeçerse eskisi aynen kalmalı. Maliyet küçük: kural sayısı
    // kadar `Rule`, ve `Regex::clone` derlenmiş ifadeyi kopyalamaz (içi `Arc`, sayaç artar).
    // [TASARIM] Sonuç, aynı kuralı dosyanın SONUNA ekleyip dosyayı yeniden okumakla aynıdır:
    // `new` kararlı sıraladığı için yeni kural, kendi önceliğindeki kuralların en sonuna düşer;
    // dosyada da en sonda olacaktır (bkz. test `with_rule_matches_appending_to_the_file`).
    /// Bu kümeye `rule` eklenmiş yeni bir küme; `self` değişmez.
    pub fn with_rule(&self, rule: Rule) -> RuleSet {
        let mut rules = self.rules.clone();
        rules.push(rule);
        RuleSet::new(rules)
    }

    /// Kurallarda geçen kategoriler, denenme sırasıyla ve tekrarsız.
    pub fn categories(&self) -> Vec<&Category> {
        let mut seen: Vec<&Category> = Vec::new();
        for rule in &self.rules {
            if !seen.contains(&&rule.category) {
                seen.push(&rule.category);
            }
        }
        seen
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

/// `RuleSet::plan` satırı: bu işlem bu kategoriyi alacak. `'r` kuralların, `'t` işlemlerin ömrü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Planned<'r, 't> {
    /// Kategorisiz işlem.
    pub transaction: &'t Transaction,
    /// Alacağı kategori.
    pub category: &'r Category,
}

/// Kullanıcının arayüzde kurmakta olduğu, henüz kaydedilmemiş bir kural.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleDraft {
    /// Kuralın kategorisi.
    pub category: Category,
    /// Eşleşme türü (`iceren` / `baslar` / `regex`).
    pub kind: MatchKind,
    /// Kullanıcının yazdığı kalıp, olduğu gibi (normalize edilmemiş).
    pub pattern: String,
}

/// Doğrulanmış bir taslak: dosyaya eklenecek TOML bloğu ve onun kuralı.
#[derive(Debug, Clone)]
pub struct NewRule {
    toml: String,
    rule: Rule,
}

impl NewRule {
    /// `kurallar.toml`'un sonuna eklenecek `[[kural]]` bloğu (sonunda satır sonu var).
    pub fn toml(&self) -> &str {
        &self.toml
    }

    /// Bloğun kuralı (önizleme için `RuleSet::with_rule`'a verilir).
    pub fn rule(&self) -> &Rule {
        &self.rule
    }

    /// Kuralın sahipliğini verir (`with_rule` sahip olunan bir `Rule` ister).
    pub fn into_rule(self) -> Rule {
        self.rule
    }
}

impl RuleDraft {
    // [TASARIM] Kural, TOML bloğu yazılıp AYNI ayrıştırıcıdan (`from_toml_str`) geri okunarak
    // kurulur; elle bir `Rule` kurmuyoruz. Böylece önizlemedeki kural ile dosyaya yazılıp sonra
    // yüklenecek kural aynı koddan geçer: normalize etme, regex derleme, boş kalıp denetimi tek
    // yerde. İkinci bir yol olsaydı ("önizlemede eşleşti, dosyadan yüklenince eşleşmedi") ayrışma
    // riski doğardı. Bedeli: her tuşta küçük bir TOML ayrıştırması (mikrosaniyeler).
    // [DIKKAT] Düzenli ifade NORMALİZE EDİLMİŞ açıklamaya uygulanır (küçük harf, Türkçe harfsiz):
    // `MİGROS` yazan bir regex hiçbir şeyle eşleşmez, `migros` yazan eşleşir.
    /// Taslağı doğrular; geçerliyse TOML bloğunu ve kuralı döner.
    ///
    /// # Hatalar
    /// Kalıp boşsa `RuleError::EmptyPattern`, düzenli ifade geçersizse `RuleError::InvalidRegex`.
    ///
    /// # Örnek
    /// ```
    /// use cuzdan_core::category::Category;
    /// use cuzdan_core::rules::{MatchKind, RuleDraft, RuleSet};
    ///
    /// let draft = RuleDraft {
    ///     category: Category::new("Ulaşım").unwrap(),
    ///     kind: MatchKind::StartsWith,
    ///     pattern: "Taksi".into(),
    /// };
    /// let new_rule = draft.build().unwrap();
    /// assert_eq!(new_rule.toml(), "[[kural]]\nkategori = \"Ulaşım\"\nbaslar = [\"Taksi\"]\n");
    /// let rules = RuleSet::default().with_rule(new_rule.into_rule());
    /// assert_eq!(rules.categorize("TAKSİ DURAĞI").unwrap().name(), "Ulaşım");
    /// ```
    pub fn build(&self) -> Result<NewRule, RuleError> {
        let category = toml::Value::String(self.category.name().to_string());
        // [DIKKAT] Düzenli ifade KIRPILMAZ: `"^su "` sondaki boşlukla "su ile başlayan kelime"
        // demektir, kırpmak anlamını değiştirir. Düz kalıplar ise ayrıştırıcıda zaten kırpılıyor.
        let text = match self.kind {
            MatchKind::Regex => self.pattern.as_str(),
            MatchKind::Contains | MatchKind::StartsWith => self.pattern.trim(),
        };
        let pattern = toml::Value::String(text.to_string());
        let matcher_line = match self.kind {
            MatchKind::Contains => format!("iceren = [{pattern}]"),
            MatchKind::StartsWith => format!("baslar = [{pattern}]"),
            MatchKind::Regex => format!("regex = {pattern}"),
        };
        let toml = format!("[[kural]]\nkategori = {category}\n{matcher_line}\n");

        let mut parsed = RuleSet::from_toml_str(&toml)?;
        // [DIKKAT] Tek bloklu metinden tam bir kural çıkar; `pop` boş dönemez. Yine de `expect`
        // yerine hata dönüyoruz: imkânsız durum bile panik değil, okunur bir hata olsun.
        let rule = parsed.rules.pop().ok_or_else(|| RuleError::NoMatcher {
            index: 1,
            category: self.category.name().to_string(),
        })?;
        Ok(NewRule { toml, rule })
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
    let draft = RuleDraft {
        category: category.clone(),
        kind: MatchKind::Contains,
        pattern: pattern.to_string(),
    };
    // `ok()`: `Result` → `Option`; hatanın türü burada önemsiz (tek olası hata boş kalıp).
    draft.build().ok().map(|new_rule| new_rule.toml)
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

    fn draft(category: &str, kind: MatchKind, pattern: &str) -> RuleDraft {
        RuleDraft {
            category: Category::new(category).unwrap(),
            kind,
            pattern: pattern.to_string(),
        }
    }

    fn uncategorized(id: u32, description: &str) -> Transaction {
        Transaction::new(
            id,
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            description.to_string(),
            Money::from_kurus(-100),
            None,
        )
    }

    #[test]
    fn drafts_of_every_kind_build_and_match() {
        let contains = draft("Market", MatchKind::Contains, "migros")
            .build()
            .unwrap();
        assert!(contains.toml().contains("iceren = [\"migros\"]"));
        let starts = draft("Ulaşım", MatchKind::StartsWith, "taksi")
            .build()
            .unwrap();
        assert!(starts.toml().contains("baslar = [\"taksi\"]"));
        let regex = draft("Faturalar", MatchKind::Regex, "^(elektrik|su) ")
            .build()
            .unwrap();
        assert!(regex.toml().contains("regex = \"^(elektrik|su) \""));

        let rules = RuleSet::default()
            .with_rule(contains.into_rule())
            .with_rule(starts.into_rule())
            .with_rule(regex.into_rule());
        assert_eq!(rules.categorize("MİGROS JET").unwrap().name(), "Market");
        assert_eq!(rules.categorize("TAKSİ 12").unwrap().name(), "Ulaşım");
        assert_eq!(
            rules.categorize("ELEKTRİK FATURASI").unwrap().name(),
            "Faturalar"
        );
        assert_eq!(rules.categorize("SU FATURASI").unwrap().name(), "Faturalar");
    }

    #[test]
    fn invalid_drafts_are_refused_with_typed_errors() {
        assert!(matches!(
            draft("A", MatchKind::Contains, "   ").build(),
            Err(RuleError::EmptyPattern { .. })
        ));
        assert!(matches!(
            draft("A", MatchKind::Regex, "(acik").build(),
            Err(RuleError::InvalidRegex { .. })
        ));
        assert!(matches!(
            draft("A", MatchKind::Regex, "").build(),
            Err(RuleError::EmptyPattern { .. })
        ));
    }

    #[test]
    fn with_rule_matches_appending_to_the_file() {
        let existing = "[[kural]]\nkategori = \"Genel\"\niceren = [\"pos\"]\n\n\
                        [[kural]]\nkategori = \"Öncelikli\"\noncelik = 5\niceren = [\"pos\"]\n";
        let new_rule = draft("Yeni", MatchKind::Contains, "pos").build().unwrap();

        let from_file =
            RuleSet::from_toml_str(&format!("{existing}\n{}", new_rule.toml())).unwrap();
        let in_memory = RuleSet::from_toml_str(existing)
            .unwrap()
            .with_rule(new_rule.into_rule());

        let names = |set: &RuleSet| -> Vec<String> {
            set.rules
                .iter()
                .map(|r| r.category.name().to_string())
                .collect()
        };
        assert_eq!(names(&in_memory), names(&from_file));
        assert_eq!(names(&in_memory), ["Öncelikli", "Genel", "Yeni"]);
    }

    #[test]
    fn plan_lists_only_uncategorized_transactions_a_rule_catches() {
        let set = rules("[[kural]]\nkategori = \"Market\"\niceren = [\"migros\"]\n");
        let mut categorized = uncategorized(3, "MİGROS");
        categorized.category = Some(Category::new("Ev").unwrap());
        let items = vec![
            uncategorized(1, "MİGROS"),
            uncategorized(2, "KAFE"),
            categorized,
        ];

        let plan = set.plan(&items);
        let ids: Vec<u32> = plan.iter().map(|p| p.transaction.id).collect();
        assert_eq!(ids, [1], "kategorisi olan (3) ezilmez, eşleşmeyen (2) yok");
        assert_eq!(plan[0].category.name(), "Market");
    }

    #[test]
    fn trace_shows_the_winner_and_the_rules_that_would_have_matched() {
        let rules = RuleSet::from_toml_str(
            r#"
[[kural]]
kategori = "Alışveriş"
iceren = ["migros"]

[[kural]]
kategori = "Market"
oncelik = 5
baslar = ["migros"]

[[kural]]
kategori = "Fatura"
iceren = ["iski"]
"#,
        )
        .unwrap();

        let trace = rules.trace("MİGROS ATAŞEHİR");
        assert_eq!(trace.normalized, "migros atasehir");
        let winner = trace.winner().unwrap();
        assert_eq!(winner.index, 0, "öncelik 5 önce denenir");
        assert_eq!(winner.found.category.name(), "Market");
        assert_eq!(winner.found.kind, MatchKind::StartsWith);
        let shadowed: Vec<&str> = trace
            .shadowed()
            .iter()
            .map(|ranked| ranked.found.category.name())
            .collect();
        assert_eq!(shadowed, ["Alışveriş"]);

        // Kazanan, `explain`'in verdiğiyle aynı (tek kaynak).
        assert_eq!(Some(winner.found), rules.explain("MİGROS ATAŞEHİR"));

        let nothing = rules.trace("KAFE");
        assert!(nothing.winner().is_none());
        assert!(nothing.shadowed().is_empty());
    }

    #[test]
    fn win_counts_count_only_the_winning_rule() {
        let rules = RuleSet::from_toml_str(
            r#"
[[kural]]
kategori = "Market"
iceren = ["migros", "a101"]

[[kural]]
kategori = "Alışveriş"
iceren = ["migros"]

[[kural]]
kategori = "Ulaşım"
iceren = ["taksi"]
"#,
        )
        .unwrap();
        let counts = rules.win_counts(["MİGROS", "A101", "MİGROS 2", "KAFE"]);
        assert_eq!(
            counts,
            [3, 0, 0],
            "Alışveriş hep gölgede, Ulaşım hiç eşleşmedi"
        );
    }

    #[test]
    fn matchers_report_their_kind_and_patterns() {
        let rules = RuleSet::from_toml_str(
            "[[kural]]\nkategori = \"Market\"\niceren = [\"MİGROS\", \"a101\"]\n\
             [[kural]]\nkategori = \"Fatura\"\nregex = \"^(iski|igdas) \"\n",
        )
        .unwrap();
        let matchers: Vec<(MatchKind, Vec<&str>)> = rules
            .rules()
            .iter()
            .map(|rule| (rule.matcher.kind(), rule.matcher.patterns()))
            .collect();
        assert_eq!(
            matchers,
            [
                (MatchKind::Contains, vec!["migros", "a101"]),
                (MatchKind::Regex, vec!["^(iski|igdas) "]),
            ]
        );
    }

    #[test]
    fn plan_agrees_with_categorize_all() {
        // Kuru çalıştırma ile gerçek çalıştırma aynı sonucu vermeli.
        let set = rules(
            "[[kural]]\nkategori = \"Market\"\niceren = [\"migros\", \"a101\"]\n\n\
             [[kural]]\nkategori = \"Yeme-İçme\"\niceren = [\"kafe\"]\n",
        );
        let mut items = vec![
            uncategorized(1, "MİGROS"),
            uncategorized(2, "KAFE MOLA"),
            uncategorized(3, "BİLİNMEYEN"),
            uncategorized(4, "A101"),
        ];
        let planned: Vec<(u32, String)> = set
            .plan(&items)
            .iter()
            .map(|p| (p.transaction.id, p.category.name().to_string()))
            .collect();

        let assigned = set.categorize_all(&mut items);
        let actual: Vec<(u32, String)> = items
            .iter()
            .filter_map(|t| t.category.as_ref().map(|c| (t.id, c.name().to_string())))
            .collect();
        assert_eq!(planned.len(), assigned);
        assert_eq!(planned, actual);
    }

    #[test]
    fn categories_are_unique_in_try_order() {
        let set = rules(
            "[[kural]]\nkategori = \"Market\"\niceren = [\"a\"]\n\n\
             [[kural]]\nkategori = \"Ulaşım\"\noncelik = 1\niceren = [\"b\"]\n\n\
             [[kural]]\nkategori = \"Market\"\niceren = [\"c\"]\n",
        );
        let names: Vec<&str> = set.categories().iter().map(|c| c.name()).collect();
        assert_eq!(names, ["Ulaşım", "Market"]);
    }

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
