//! Ölçüm: 100.000 sentetik işlemin üçte biri kategorisizken Kategorisiz kutusunun maliyeti ve
//! Kurallar ekranının kural başına sayıları.
//!
//! `view` her çizimde (her tuş, her fare hareketi) sırayı ve kural önizlemesini yeniden hesaplar;
//! bu ölçüm o hesabın bir kare bütçesine (~16 ms) sığıp sığmadığını gösterir. Gerçek veri yok.
//! Çalıştırma: `cargo bench -p cuzdan-gui --bench inbox`. Sonuçlar: docs/kararlar/0023 ve 0024.

#![allow(clippy::unwrap_used)] // ölçüm kodu: panik = ölçüm başarısız

use std::hint::black_box;

use chrono::NaiveDate;
use criterion::{Criterion, criterion_group, criterion_main};
use cuzdan_core::category::Category;
use cuzdan_core::money::Money;
use cuzdan_core::rules::{MatchKind, RuleSet};
use cuzdan_core::transaction::Transaction;
use cuzdan_gui::inbox::{self, Choice, InboxData, InboxState};

const DESCRIPTIONS: [&str; 8] = [
    "MİGROS ATAŞEHİR",
    "KAHVECİ ŞOK",
    "NETFLIX.COM",
    "BİLİNMEYEN POS 8841",
    "A101 İSTANBUL",
    "AKBİL YÜKLEME",
    "İSKİ SU FATURASI",
    "TAKSİ DURAĞI",
];

/// Uydurma kurallar: on kural, üç eşleşme türü de var.
const RULES: &str = r#"
[[kural]]
kategori = "Market"
iceren = ["migros", "a101", "bim", "sok market"]

[[kural]]
kategori = "Yeme-İçme"
iceren = ["kahveci", "cafe", "restoran"]

[[kural]]
kategori = "Abonelikler"
iceren = ["netflix", "spotify"]

[[kural]]
kategori = "Ulaşım"
iceren = ["akbil", "metro", "otobus"]

[[kural]]
kategori = "Faturalar"
regex = "^(iski|igdas|enerjisa) "

[[kural]]
kategori = "Maaş"
oncelik = 10
baslar = ["maas"]

[[kural]]
kategori = "Sağlık"
iceren = ["eczane", "hastane"]

[[kural]]
kategori = "Eğlence"
iceren = ["sinema", "konser"]

[[kural]]
kategori = "Giyim"
iceren = ["lcw", "koton"]

[[kural]]
kategori = "Kira"
baslar = ["kira"]
"#;

/// Üçte biri kategorisiz, en kötü durum için hepsi kurallara takılmayan açıklamalar DEĞİL:
/// önizleme her bekleyen işlemi bütün kurallardan geçirir.
fn synthetic(count: u32) -> Vec<Transaction> {
    let categories = [
        Some(Category::new("Market").unwrap()),
        Some(Category::new("Yeme-İçme").unwrap()),
        None,
    ];
    (0..count)
        .map(|i| {
            Transaction::new(
                i + 1,
                NaiveDate::from_ymd_opt(2026, 12, 1 + i % 28).unwrap(),
                format!("{} {}", DESCRIPTIONS[(i % 8) as usize], i),
                Money::from_kurus(-(1_000 + i64::from(i % 50_000))),
                categories[(i % 3) as usize].clone(),
            )
        })
        .collect()
}

fn benches(c: &mut Criterion) {
    let transactions = synthetic(100_000);
    let rules = RuleSet::from_toml_str(RULES).unwrap();

    // Yüklemede (arka planda) bir kez ödenir.
    c.bench_function("kutu_verisi_kur_100k", |b| {
        b.iter(|| black_box(InboxData::build(black_box(&transactions))))
    });

    let data = InboxData::build(&transactions);
    let state = InboxState::default();
    c.bench_function("kutu_sira_100k", |b| {
        b.iter(|| black_box(inbox::queue(black_box(&data), &state)))
    });

    // Her çizimde: yeni kuralı ekleyip 33.333 bekleyen işlemi bütün kurallardan geçirmek.
    let current = inbox::current(&data, &state).unwrap();
    let choice = Choice {
        category: Category::new("Ulaşım").unwrap(),
        add_rule: true,
        kind: MatchKind::Contains,
        pattern: "taksi".to_string(),
    };
    c.bench_function("kutu_onizleme_100k", |b| {
        b.iter(|| black_box(inbox::preview(&data, &state, &rules, current, &choice)))
    });

    // Kurallar ekranı: en kötü durum, 100.000 işlemin hepsi gösterilen ayda.
    c.bench_function("kural_sayilari_100k", |b| {
        b.iter(|| black_box(rules.win_counts(transactions.iter().map(|t| t.description.as_str()))))
    });
    let one_month = &transactions[..4_000];
    c.bench_function("kural_sayilari_4k", |b| {
        b.iter(|| black_box(rules.win_counts(one_month.iter().map(|t| t.description.as_str()))))
    });
}

criterion_group!(inbox_benches, benches);
criterion_main!(inbox_benches);
