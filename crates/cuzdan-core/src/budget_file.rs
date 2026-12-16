//! `butce.toml` metnini YORUMLARI VE DÜZENİ KORUYARAK değiştirmek (M18a).
//!
//! Okuma `budget::Budget::from_toml_str`'da (serde); burada yalnızca yazma var. Metin alınır,
//! değiştirilmiş metin döner: dosyayı açıp yazmak çağıranın işi (çekirdekte IO yok). Masaüstü
//! arayüzünün Bütçe ekranı bunu kullanır. Gerekçe: ADR 0026.

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

use crate::budget::Budget;
use crate::category::Category;
use crate::error::BudgetError;
use crate::money::{Money, group_thousands};

/// Bir kategorinin limitine yapılacak değişiklik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitChange {
    /// Hangi kategori (büyük/küçük harf duyarlı, `Budget` ile aynı).
    pub category: Category,
    /// Yeni aylık limit; `None` limiti kaldırır.
    pub limit: Option<Money>,
}

// [TASARIM] Neden `toml::to_string(&budget)` değil? Serde yalnızca DEĞERLERİ görür: dosyayı
// `Budget`'a okuyup geri yazmak yorumları, boş satırları ve blokların sırasını silerdi. Kullanıcı
// dosyasının başındaki açıklama ("tırnak içinde yaz, düz sayı kabul edilmez") bir sonraki
// düzenlemede yok olurdu. `toml_edit` ise metni bir SÖZDİZİMİ AĞACI olarak tutar: her anahtarın ve
// tablonun çevresindeki boşluk ve yorumlar (`Decor`) ağaçta saklanır, dokunmadığımız her bayt
// olduğu gibi geri yazılır.
// Alternatif: satır satır metin düzenleme (M16a'da `kurallar.toml`'a sona EKLEMEK böyleydi). Sona
// eklemek için yeterli, ama ortadaki bir değeri değiştirmek ya da bir bloğu silmek için TOML'u
// yeniden ayrıştırmak gerekirdi; `toml_edit` tam olarak bu.
/// `text` içindeki limitlere değişiklikleri uygular ve yeni metni döner. Değişmeyen her şey
/// (yorumlar, boş satırlar, blok sırası, satır sonu yorumları) aynen kalır.
///
/// - Var olan bir limitin yalnızca `aylik` DEĞERİ değişir.
/// - Yeni limit dosyanın sonuna yeni bir `[[limit]]` bloğu olarak eklenir.
/// - Kaldırılan limitin bloğu silinir; bloğun ÖNÜNDEKİ yorumlar korunur (bkz. `remove_limit`).
///
/// Sonuç yeniden okunup doğrulanır: geçerli bir bütçe değilse (ör. sıfır limit) hata döner ve
/// hiçbir şey yazılmamalıdır.
///
/// # Örnek
/// ```
/// use cuzdan_core::budget_file::{LimitChange, apply_changes};
/// use cuzdan_core::category::Category;
/// use cuzdan_core::money::Money;
///
/// let text = "# Aylık limitler\n\n[[limit]]\nkategori = \"Market\"\naylik = \"3.000,00\" # zam bekleniyor\n";
/// let change = LimitChange {
///     category: Category::new("Market").unwrap(),
///     limit: Some(Money::from_kurus(325_000)),
/// };
/// let edited = apply_changes(text, &[change]).unwrap();
/// assert_eq!(
///     edited,
///     "# Aylık limitler\n\n[[limit]]\nkategori = \"Market\"\naylik = \"3.250,00\" # zam bekleniyor\n"
/// );
/// ```
pub fn apply_changes(text: &str, changes: &[LimitChange]) -> Result<String, BudgetError> {
    let mut document: DocumentMut = text.parse()?;

    // [OGREN] `entry(..).or_insert(..)`: "anahtar varsa onu, yoksa şunu ekleyip onu ver". Dönen
    // değer `&mut Item`: belgenin İÇİNE işaret eden değiştirilebilir bir ödünç. Aşağıdaki her
    // değişiklik doğrudan belgeye yazılır; kopya yok.
    // [KIYAS] C#'taki `dictionary.TryAdd(key, value)` + indeksleyici ikilisinin tek adımlık hâli
    // (`CollectionsMarshal.GetValueRefOrAddDefault`'a daha yakın: ref döner).
    // [DIKKAT] Hiç `[[limit]]` bloğu olmayan bir dosyada yorumlar belgenin SONUNDA (`trailing`)
    // durur: bağlanabilecekleri bir başlık yok. İlk bloğu eklersek blok yorumun ÖNÜNE yazılırdı
    // ("[[limit]] … # Bütçem"). Yorumu alıp ilk bloğun önüne koymak için şimdiden ayırıyoruz.
    let had_limits = document
        .get("limit")
        .and_then(Item::as_array_of_tables)
        .is_some_and(|limits| !limits.is_empty());
    let header = if had_limits {
        String::new()
    } else {
        let header = trailing_text(&document);
        document.set_trailing("");
        header
    };

    let limits = document
        .entry("limit")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or(BudgetError::UnsupportedLayout)?;

    let mut carried_comment = String::new();
    for change in changes {
        let position = limits
            .iter()
            .position(|table| table_category(table) == Some(change.category.name()));
        match (position, change.limit) {
            (Some(index), Some(limit)) => set_limit(limits, index, limit),
            (None, Some(limit)) => add_limit(limits, &change.category, limit),
            (Some(index), None) => {
                if let Some(orphan) = remove_limit(limits, index) {
                    carried_comment.push_str(&orphan);
                }
            }
            // Zaten limiti olmayan bir kategorinin limitini kaldırmak: yapacak bir şey yok.
            (None, None) => {}
        }
    }

    if !header.is_empty() {
        match limits.get_mut(0) {
            // Yorumla blok arasında bir boş satır.
            Some(first) => first.decor_mut().set_prefix(format!("{header}\n")),
            None => carried_comment.insert_str(0, &header),
        }
    }

    // Hiç limit kalmadıysa `limit` anahtarı belgeden çıkar; yoksa boş bir dizi `limit = []` diye
    // yazılmasa da anahtar ağaçta boşuna dururdu.
    if limits.is_empty() {
        document.remove("limit");
    }
    if !carried_comment.is_empty() {
        let trailing = format!("{carried_comment}{}", trailing_text(&document));
        document.set_trailing(trailing);
    }

    let edited = keep_line_endings(text, document.to_string());
    // Yazmadan önce, okuyanın göreceği gibi doğrula: sıfır ya da negatif limit, aynı kategori
    // iki kez… `from_toml_str` neyi reddediyorsa yazılmamalı.
    Budget::from_toml_str(&edited)?;
    Ok(edited)
}

/// Bir `[[limit]]` bloğunun kategori adı (`kategori` yoksa ya da metin değilse `None`).
fn table_category(table: &Table) -> Option<&str> {
    table.get("kategori").and_then(Item::as_str)
}

// [DIKKAT] Süsleme (`Decor`) iki yerde: ANAHTARIN (`aylik   =` içindeki boşluklar) ve DEĞERİN
// (`"3.000,00" # zam bekleniyor`: satır sonu yorumu değerin SONEKİ'dir). `table.insert(..)`
// anahtar-değer çiftini baştan kurar ve ikisini de kaybeder (ilk denemede testler yakaladı).
// Bu yüzden var olan öğeyi `get_mut` ile YERİNDE değiştiriyoruz (anahtar dokunulmadan kalır) ve
// eski değerin süslemesini yeni değere aktarıyoruz.
fn set_limit(limits: &mut ArrayOfTables, index: usize, limit: Money) {
    let Some(table) = limits.get_mut(index) else {
        return;
    };
    let mut value = Value::from(limit_text(limit));
    match table.get_mut("aylik") {
        Some(item) => {
            if let Some(old) = item.as_value() {
                *value.decor_mut() = old.decor().clone();
            }
            *item = Item::Value(value);
        }
        // Doğrulanmış bir dosyada her blokta `aylik` vardır; yine de eksikse ekleriz.
        None => {
            table.insert("aylik", Item::Value(value));
        }
    }
}

fn add_limit(limits: &mut ArrayOfTables, category: &Category, limit: Money) {
    let mut table = Table::new();
    table.insert("kategori", Item::Value(Value::from(category.name())));
    table.insert("aylik", Item::Value(Value::from(limit_text(limit))));
    // Bloklar arasında bir boş satır: dosyanın geri kalanıyla aynı düzen. Dosya boşsa (ilk blok)
    // başta boş satır olmasın.
    if !limits.is_empty() {
        table.decor_mut().set_prefix("\n");
    }
    limits.push(table);
}

// [DIKKAT] Dosyanın BAŞINDAKİ açıklama yorumu `toml_edit`'te ilk `[[limit]]` tablosunun ÖNEKİ
// (`prefix`) olarak saklanır: kök tablonun başlığı olmadığı için yorum, ardından gelen ilk başlığa
// yapışır. İlk limiti silmek tabloyu önekiyle birlikte siler; dosyanın açıklaması da giderdi.
// Bu yüzden silinen bloğun önekini SONRAKİ bloğun önüne taşıyoruz (sonraki blok yoksa dosya
// sonuna). Bloğun kendine ait bir yorumu varsa o da kalır: kullanıcının yazdığını silmektense
// fazladan bir yorum bırakmak daha az zararlı.
/// Bloğu siler. Önekini sonraki bloğa taşıyamıyorsa (son bloktu) onu döner: dosya sonuna eklenir.
fn remove_limit(limits: &mut ArrayOfTables, index: usize) -> Option<String> {
    let prefix = limits
        .get(index)
        .and_then(|table| table.decor().prefix())
        .and_then(|raw| raw.as_str())
        .map(str::to_string)
        .unwrap_or_default();
    limits.remove(index);

    if prefix.trim().is_empty() {
        return None;
    }
    match limits.get_mut(index) {
        Some(next) => {
            let next_prefix = next
                .decor()
                .prefix()
                .and_then(|raw| raw.as_str())
                .unwrap_or("\n");
            // Silinen bloğun yorumu, sonraki bloğun kendi yorumundan önce gelir (dosyadaki sıra).
            let merged = format!("{prefix}{}", next_prefix.trim_start_matches('\n'));
            next.decor_mut().set_prefix(merged);
            None
        }
        None => Some(prefix),
    }
}

fn trailing_text(document: &DocumentMut) -> String {
    document
        .trailing()
        .as_str()
        .map(str::to_string)
        .unwrap_or_default()
}

// [DIKKAT] Windows'ta Not Defteri dosyayı `\r\n` (CRLF) satır sonlarıyla kaydeder. `toml_edit`
// dokunmadığı satırların `\r\n`'sini korur ama KENDİ eklediklerini (yeni blok, boş satır) `\n`
// ile yazar: dosya iki düzen karışık kalırdı. Girdi CRLF kullanıyorsa çıktının tamamını CRLF yapıyoruz.
/// Girdi `\r\n` kullanıyorsa çıktıdaki bütün satır sonlarını `\r\n` yapar.
fn keep_line_endings(original: &str, edited: String) -> String {
    if original.contains("\r\n") {
        edited.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        edited
    }
}

/// Limit metni: `"3.250,00"`. Dosyadaki diğer değerler gibi `₺` eki yok.
fn limit_text(limit: Money) -> String {
    let kurus = limit.kurus().unsigned_abs();
    let sign = if limit.kurus() < 0 { "-" } else { "" };
    format!("{sign}{},{:02}", group_thousands(kurus / 100), kurus % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(category: &str, limit: Option<i64>) -> LimitChange {
        LimitChange {
            category: Category::new(category).unwrap(),
            limit: limit.map(Money::from_kurus),
        }
    }

    /// Projedeki örnek dosya: başında uzun bir açıklama yorumu var.
    const SAMPLE: &str = include_str!("../../../config/butce.toml");

    #[test]
    fn changing_a_limit_keeps_every_comment_and_blank_line() {
        let edited = apply_changes(SAMPLE, &[change("Ulaşım", Some(95_000))]).unwrap();

        // Yalnızca o satır değişti; diğer bütün satırlar (yorumlar dahil) aynı.
        let before: Vec<&str> = SAMPLE.lines().collect();
        let after: Vec<&str> = edited.lines().collect();
        assert_eq!(before.len(), after.len());
        let differing: Vec<(&str, &str)> = before
            .iter()
            .zip(&after)
            .filter(|(old, new)| old != new)
            .map(|(old, new)| (*old, *new))
            .collect();
        assert_eq!(
            differing,
            vec![("aylik = \"800,00\"", "aylik = \"950,00\"")]
        );

        let budget = Budget::from_toml_str(&edited).unwrap();
        let ulasim = budget
            .limits()
            .iter()
            .find(|limit| limit.category.name() == "Ulaşım")
            .unwrap();
        assert_eq!(ulasim.monthly_limit, Money::from_kurus(95_000));
    }

    #[test]
    fn an_end_of_line_comment_survives_a_new_value() {
        let text = "[[limit]]\nkategori = \"Market\"\naylik   =   \"1,00\"   # eski\n";
        let edited = apply_changes(text, &[change("Market", Some(200))]).unwrap();
        assert_eq!(
            edited,
            "[[limit]]\nkategori = \"Market\"\naylik   =   \"2,00\"   # eski\n"
        );
    }

    #[test]
    fn a_new_limit_is_appended_as_its_own_block() {
        let edited = apply_changes(SAMPLE, &[change("Sağlık", Some(60_000))]).unwrap();
        assert!(edited.starts_with(SAMPLE));
        assert_eq!(
            &edited[SAMPLE.len()..],
            "\n[[limit]]\nkategori = \"Sağlık\"\naylik = \"600,00\"\n"
        );
    }

    #[test]
    fn the_first_limit_of_an_empty_file_has_no_leading_blank_line() {
        let edited = apply_changes("", &[change("Market", Some(100_000))]).unwrap();
        assert_eq!(
            edited,
            "[[limit]]\nkategori = \"Market\"\naylik = \"1.000,00\"\n"
        );

        let commented = apply_changes("# Bütçem\n", &[change("Market", Some(100))]).unwrap();
        assert_eq!(
            Budget::from_toml_str(&commented).unwrap().limits().len(),
            1,
            "yorumlu boş dosyaya da eklenir: {commented}"
        );
        assert_eq!(
            commented,
            "# Bütçem\n\n[[limit]]\nkategori = \"Market\"\naylik = \"1,00\"\n"
        );
    }

    #[test]
    fn removing_the_first_limit_keeps_the_file_header_comment() {
        let edited = apply_changes(SAMPLE, &[change("Market", None)]).unwrap();

        // Başlık yorumu (ilk bloğun öneki) sonraki bloğun önüne taşındı.
        let header_end = SAMPLE.find("[[limit]]").unwrap();
        assert!(edited.starts_with(&SAMPLE[..header_end]), "{edited}");
        // (Başlık yorumunun kendisi de "Market" kelimesini içeriyor: bloğu satırıyla arıyoruz.)
        assert!(!edited.contains("kategori = \"Market\""));
        let names: Vec<String> = Budget::from_toml_str(&edited)
            .unwrap()
            .limits()
            .iter()
            .map(|limit| limit.category.name().to_string())
            .collect();
        assert_eq!(names, ["Yeme-İçme", "Ulaşım", "Eğlence"]);
    }

    #[test]
    fn removing_a_middle_block_keeps_its_own_comment_and_the_layout() {
        let text = "[[limit]]\nkategori = \"A\"\naylik = \"1,00\"\n\n\
                    # B tatil için\n[[limit]]\nkategori = \"B\"\naylik = \"2,00\"\n\n\
                    [[limit]]\nkategori = \"C\"\naylik = \"3,00\"\n";
        let edited = apply_changes(text, &[change("B", None)]).unwrap();
        assert_eq!(
            edited,
            "[[limit]]\nkategori = \"A\"\naylik = \"1,00\"\n\n\
             # B tatil için\n[[limit]]\nkategori = \"C\"\naylik = \"3,00\"\n"
        );
    }

    #[test]
    fn removing_the_last_limit_moves_its_comment_to_the_end() {
        let text = "# Başlık\n[[limit]]\nkategori = \"A\"\naylik = \"1,00\"\n";
        let edited = apply_changes(text, &[change("A", None)]).unwrap();
        assert_eq!(edited, "# Başlık\n");
        assert!(Budget::from_toml_str(&edited).unwrap().limits().is_empty());
    }

    #[test]
    fn several_changes_apply_in_order() {
        let edited = apply_changes(
            SAMPLE,
            &[
                change("Eğlence", None),
                change("Market", Some(310_000)),
                change("Giyim", Some(75_000)),
                change("Yok", None),
            ],
        )
        .unwrap();
        let limits: Vec<(String, i64)> = Budget::from_toml_str(&edited)
            .unwrap()
            .limits()
            .iter()
            .map(|limit| {
                (
                    limit.category.name().to_string(),
                    limit.monthly_limit.kurus(),
                )
            })
            .collect();
        assert_eq!(
            limits,
            [
                ("Market".to_string(), 310_000),
                ("Yeme-İçme".to_string(), 150_000),
                ("Ulaşım".to_string(), 80_000),
                ("Giyim".to_string(), 75_000),
            ]
        );
    }

    #[test]
    fn an_invalid_result_is_refused() {
        // Sıfır limit okuyanın reddedeceği bir dosya üretirdi: hiç metin dönmez.
        assert!(matches!(
            apply_changes(SAMPLE, &[change("Market", Some(0))]),
            Err(BudgetError::NonPositiveLimit { .. })
        ));
        assert!(matches!(
            apply_changes("limit = [", &[]),
            Err(BudgetError::Edit(_))
        ));
        assert!(matches!(
            apply_changes("limit = 5\n", &[change("A", Some(100))]),
            Err(BudgetError::UnsupportedLayout)
        ));
    }

    #[test]
    fn windows_line_endings_stay_windows_line_endings() {
        let text = "# Bütçe\r\n\r\n[[limit]]\r\nkategori = \"A\"\r\naylik = \"1,00\"\r\n";
        let edited =
            apply_changes(text, &[change("A", Some(200)), change("B", Some(300))]).unwrap();
        assert_eq!(
            edited,
            "# Bütçe\r\n\r\n[[limit]]\r\nkategori = \"A\"\r\naylik = \"2,00\"\r\n\
             \r\n[[limit]]\r\nkategori = \"B\"\r\naylik = \"3,00\"\r\n"
        );
    }

    #[test]
    fn limit_text_uses_turkish_grouping_without_currency_sign() {
        assert_eq!(limit_text(Money::from_kurus(123_456_789)), "1.234.567,89");
        assert_eq!(limit_text(Money::from_kurus(5)), "0,05");
    }
}
