//! Biçim kayıt defteri (registry): tüm parser'ları tek listede tutar ve dosyaya uygun olanı seçer.
//!
//! `config/bicimler.toml`'daki her `[[format]]` ve `[[excel_format]]` bloğu bir parser olur;
//! hepsi `Box<dyn StatementParser>` olarak saklanır. `--bicim` verilirse ada göre, verilmezse
//! `detect` puanlarına göre seçilir. Karar gerekçesi: docs/kararlar/0011.

use thiserror::Error;

use crate::error::ConfigError;
use crate::excel::ExcelParser;
use crate::format::FormatFile;
use crate::parser::{Confidence, ConfigurableCsvParser, StatementInput, StatementParser};

/// Bir biçimin algılama sonucu (hata mesajında "en yakın biçimler" için).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    pub confidence: Confidence,
    pub missing_columns: Vec<String>,
}

/// Biçim otomatik seçilemediğinde döner.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DetectError {
    #[error("{}", no_match_message(.closest))]
    NoMatch { closest: Vec<Candidate> },
    #[error(
        "biçim belirsiz: {} aynı güvenle eşleşiyor; `--bicim` ile birini seçin",
        .names.join(", ")
    )]
    Ambiguous { names: Vec<String> },
}

/// "En yakın iki biçimi öner" hata metni (M06 alıştırması).
fn no_match_message(closest: &[Candidate]) -> String {
    let mut message =
        String::from("ekstre biçimi tanınamadı: hiçbir biçim tüm sütunları bulamadı.");

    // Puanı 0 olan biçim "yakın" değildir; öneri listesine girmez.
    let hints: Vec<String> = closest
        .iter()
        .filter(|candidate| candidate.confidence != Confidence::NONE)
        .map(|candidate| {
            format!(
                "{} ({}, eksik sütun: {})",
                candidate.name,
                candidate.confidence,
                candidate.missing_columns.join(", ")
            )
        })
        .collect();

    if hints.is_empty() {
        message.push_str(" Hiçbir biçime benzemiyor.");
    } else {
        message.push_str(&format!(" En yakın biçimler: {}.", hints.join("; ")));
    }
    message
        .push_str(" `--bicim` ile elle seçin ya da `cuzdan bicimler` ile tanımlı biçimlere bakın.");
    message
}

/// `cuzdan bicimler` için bir biçimin özeti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatInfo {
    pub name: String,
    pub kind: &'static str,
    pub description: String,
}

// [OGREN] `Vec<Box<dyn StatementParser>>`:
//  - `dyn StatementParser` bir TRAIT NESNESİDİR: gerçek tipi (CSV mi Excel mi) derleme
//    zamanında bilinmez; çağrılar bir vtable (sanal metot tablosu) üzerinden gider.
//  - `Vec` içindeki elemanların BOYUTU eşit olmalı, ama `ConfigurableCsvParser` ile
//    `ExcelParser` farklı büyüklükte. `Box<T>` değeri heap'e koyar ve geriye sabit boyutlu
//    bir işaretçi bırakır: `Box<dyn Trait>` = veri işaretçisi + vtable işaretçisi (şişman
//    işaretçi, fat pointer). Böylece farklı tipler aynı listede yaşayabilir.
// [KIYAS] C#'ta `List<IStatementParser>` zaten böyle çalışır (her sınıf örneği heap'te, çağrı
// sanal). Rust'ta bu bir SEÇİMDİR; generic (`Vec<T>`) tek bir tipi tutar ama çağrılar
// satır içine açılabilir (inline). Karşılaştırma: ADR 0011.
/// Tanımlı tüm biçimlerin listesi.
pub struct FormatRegistry {
    parsers: Vec<Box<dyn StatementParser>>,
}

// [OGREN] `#[derive(Debug)]` burada ÇALIŞMAZ: `dyn StatementParser` `Debug` değildir (trait
// `Debug`'ı üst trait olarak istemiyor). Elle yazılan `Debug` yalnızca biçim adlarını gösterir;
// masaüstü arayüzünün yapılandırması (`GuiConfig`) kayıt defterini taşıdığı ve `Debug` olduğu
// için gerekti (M17).
impl std::fmt::Debug for FormatRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormatRegistry")
            .field("formats", &self.names())
            .finish()
    }
}

impl FormatRegistry {
    /// Biçim dosyasındaki her bloktan bir parser kurar. Ad çakışması ve geçersiz ayırıcı hata verir.
    pub fn from_format_file(file: FormatFile) -> Result<FormatRegistry, ConfigError> {
        let mut parsers: Vec<Box<dyn StatementParser>> = Vec::new();

        for config in file.formats {
            // Doğrulama kurulumda: geçersiz biçim, kullanım anında değil buradan haber verir.
            parsers.push(Box::new(ConfigurableCsvParser::new(config)?));
        }
        for config in file.excel_formats {
            parsers.push(Box::new(ExcelParser::new(config)));
        }

        for (index, parser) in parsers.iter().enumerate() {
            let duplicated = parsers[..index]
                .iter()
                .any(|earlier| earlier.name() == parser.name());
            if duplicated {
                return Err(ConfigError::DuplicateFormat(parser.name().to_string()));
            }
        }

        Ok(FormatRegistry { parsers })
    }

    /// Biçim adları, dosyadaki sırayla (önce CSV'ler, sonra Excel'ler).
    pub fn names(&self) -> Vec<&str> {
        self.parsers.iter().map(|parser| parser.name()).collect()
    }

    pub fn infos(&self) -> Vec<FormatInfo> {
        self.parsers
            .iter()
            .map(|parser| FormatInfo {
                name: parser.name().to_string(),
                kind: parser.kind(),
                description: parser.describe(),
            })
            .collect()
    }

    // [OGREN] Dönüş tipi `&dyn StatementParser`: listenin sahibi registry kalır, çağıran
    // yalnızca ÖDÜNÇ alır. Elided ömür: dönen referans `&self`'e bağlıdır. `Box`'tan referansa
    // geçmek için `.as_ref()` (ya da `&**box`) kullanırız.
    /// `--bicim` ile verilen adı bulur.
    pub fn by_name(&self, name: &str) -> Result<&dyn StatementParser, ConfigError> {
        self.parsers
            .iter()
            .find(|parser| parser.name() == name)
            .map(|parser| parser.as_ref())
            .ok_or_else(|| ConfigError::UnknownFormat {
                name: name.to_string(),
                available: self.names().join(", "),
            })
    }

    /// Dosyaya en uygun biçimi seçer: tüm sütunları bulan (puan 100) TEK biçim olmalı.
    ///
    /// Birden çok biçim tam eşleşirse seçmek yerine hata verilir: yanlış biçimle sessizce
    /// içe aktarmak, kullanıcıya "belirsiz" demekten kötüdür.
    pub fn detect(&self, input: &StatementInput<'_>) -> Result<&dyn StatementParser, DetectError> {
        let mut scored: Vec<(&dyn StatementParser, Candidate)> = self
            .parsers
            .iter()
            .map(|parser| {
                let detection = parser.detect(input);
                tracing::debug!(
                    format = parser.name(),
                    confidence = detection.confidence.percent(),
                    missing = detection.missing_columns.len(),
                    "biçim algılama puanı"
                );
                let candidate = Candidate {
                    name: parser.name().to_string(),
                    confidence: detection.confidence,
                    missing_columns: detection.missing_columns,
                };
                (parser.as_ref(), candidate)
            })
            .collect();

        // Kararlı sıralama: eşit puanda dosyadaki sıra korunur.
        scored.sort_by_key(|(_, candidate)| std::cmp::Reverse(candidate.confidence));

        let full_matches: Vec<&(&dyn StatementParser, Candidate)> = scored
            .iter()
            .filter(|(_, candidate)| candidate.confidence.is_full())
            .collect();

        match full_matches.as_slice() {
            [(parser, _)] => {
                tracing::info!(format = parser.name(), "biçim otomatik seçildi");
                Ok(*parser)
            }
            [] => Err(DetectError::NoMatch {
                closest: scored
                    .into_iter()
                    .take(2)
                    .map(|(_, candidate)| candidate)
                    .collect(),
            }),
            several => Err(DetectError::Ambiguous {
                names: several
                    .iter()
                    .map(|(_, candidate)| candidate.name.clone())
                    .collect(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::FormatFile;

    fn registry() -> FormatRegistry {
        let text = include_str!("../../../config/bicimler.toml");
        FormatRegistry::from_format_file(FormatFile::from_toml_str(text).unwrap()).unwrap()
    }

    fn input(bytes: &[u8]) -> StatementInput<'_> {
        StatementInput {
            file_name: "x",
            bytes,
        }
    }

    #[test]
    fn lists_csv_formats_then_excel_formats() {
        assert_eq!(
            registry().names(),
            vec![
                "ornek-borc-alacak",
                "ornek-tek-tutar",
                "ornek-windows1254",
                "ornek-usd",
                "ornek-excel"
            ]
        );
        let infos = registry().infos();
        assert_eq!(infos[0].kind, "CSV");
        assert_eq!(infos[3].kind, "CSV");
        assert_eq!(infos[4].kind, "Excel");
    }

    #[test]
    fn by_name_finds_or_lists_available_names() {
        let registry = registry();
        assert_eq!(
            registry.by_name("ornek-excel").unwrap().name(),
            "ornek-excel"
        );

        let error = registry.by_name("yok").err().expect("hata beklenir");
        assert!(
            matches!(&error, ConfigError::UnknownFormat { available, .. } if available.contains("ornek-excel"))
        );
    }

    /// Tek bir CSV biçimi; `{name}` ve `{delimiter}` testte değiştirilir.
    const ONE_FORMAT: &str = "[[format]]
name = \"{name}\"
delimiter = \"{delimiter}\"
        date_format = \"%d.%m.%Y\"
[format.columns]
date = \"Tarih\"
description = \"Açıklama\"
        [format.columns.amount]
layout = \"single\"
column = \"Tutar\"
";

    fn one_format(name: &str, delimiter: &str) -> String {
        ONE_FORMAT
            .replace("{name}", name)
            .replace("{delimiter}", delimiter)
    }

    fn build(text: &str) -> Result<FormatRegistry, ConfigError> {
        FormatRegistry::from_format_file(FormatFile::from_toml_str(text).unwrap())
    }

    #[test]
    fn rejects_duplicate_names() {
        let text = format!(
            "{}
{}",
            one_format("a", ";"),
            one_format("a", ",")
        );
        assert!(
            matches!(build(&text).err(), Some(ConfigError::DuplicateFormat(name)) if name == "a")
        );
    }

    #[test]
    fn rejects_bad_delimiters_when_the_registry_is_built() {
        assert!(matches!(
            build(&one_format("a", "é")).err(),
            Some(ConfigError::InvalidDelimiter('é'))
        ));
    }

    #[test]
    fn detects_each_csv_layout() {
        let registry = registry();

        let debit_credit = "Tarih;Açıklama;Borç;Alacak\n03.11.2026;A;1,00;\n".as_bytes();
        assert_eq!(
            registry.detect(&input(debit_credit)).unwrap().name(),
            "ornek-borc-alacak"
        );

        let single = "Tarih,Açıklama,Tutar\n2026-11-03,A,-1.00\n".as_bytes();
        assert_eq!(
            registry.detect(&input(single)).unwrap().name(),
            "ornek-tek-tutar"
        );
    }

    #[test]
    fn windows_1254_bytes_select_the_windows_1254_format() {
        // 0xE7 = `ç` (Windows-1254), 0xFD = `ı`: bu bayt dizisi geçerli UTF-8 DEĞİLDİR.
        let bytes = b"Tarih;A\xe7\xfdklama;Tutar\n03.11.2026;A;-1,00\n";
        assert_eq!(
            registry().detect(&input(bytes)).unwrap().name(),
            "ornek-windows1254"
        );
    }

    #[test]
    fn unknown_file_error_suggests_the_two_closest_formats() {
        // "Tarih" ve "Açıklama" var, tutar sütunu yok: tek-tutar ve windows1254 eksik tek sütunla yakın.
        let bytes = "Tarih,Açıklama,Miktar\n2026-11-03,A,1\n".as_bytes();
        let error = registry().detect(&input(bytes)).err().expect("tanınmamalı");

        let DetectError::NoMatch { closest } = &error else {
            panic!("NoMatch bekleniyordu: {error:?}");
        };
        assert_eq!(closest.len(), 2);
        assert_eq!(closest[0].confidence.percent(), 66);
        assert_eq!(closest[0].missing_columns, vec!["Tutar".to_string()]);

        let message = error.to_string();
        assert!(message.contains("En yakın biçimler"), "{message}");
        assert!(
            message.contains("ornek-tek-tutar (%66, eksik sütun: Tutar)"),
            "{message}"
        );
        assert!(message.contains("--bicim"), "{message}");
    }

    #[test]
    fn unrelated_file_says_it_resembles_nothing() {
        let error = registry().detect(&input(b"merhaba dunya")).err().unwrap();
        assert!(
            error.to_string().contains("Hiçbir biçime benzemiyor"),
            "{error}"
        );
    }

    #[test]
    fn empty_input_and_empty_registry_do_not_panic() {
        assert!(registry().detect(&input(b"")).is_err());

        let empty =
            FormatRegistry::from_format_file(FormatFile::from_toml_str("").unwrap()).unwrap();
        assert!(empty.names().is_empty());
        assert!(empty.detect(&input(b"Tarih;Tutar")).is_err());
    }

    #[test]
    fn two_full_matches_are_reported_as_ambiguous() {
        let text = include_str!("../../../config/bicimler.toml");
        // Aynı sütunlara sahip ikinci bir CSV biçimi ekle.
        let twin = text.replace("name = \"ornek-tek-tutar\"", "name = \"ikiz-tek-tutar\"");
        let both = format!(
            "{text}\n{}",
            &twin[twin.find("# `,` ayırıcılı").unwrap()..twin.find("# Windows-1254").unwrap()]
        );
        let registry =
            FormatRegistry::from_format_file(FormatFile::from_toml_str(&both).unwrap()).unwrap();

        let bytes = "Tarih,Açıklama,Tutar\n2026-11-03,A,-1.00\n".as_bytes();
        let error = registry
            .detect(&input(bytes))
            .err()
            .expect("belirsiz olmalı");
        assert!(
            matches!(&error, DetectError::Ambiguous { names } if names.len() == 2),
            "{error:?}"
        );
    }
}
