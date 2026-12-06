//! Ölçüm: 100.000 sentetik işlemde kategorileme ve aylık rapor süresi.
//!
//! Gerçek veri yok; işlemler döngüyle üretilir. Çalıştırma: `cargo bench -p cuzdan-core`.

#![allow(clippy::unwrap_used)] // ölçüm kodu: panik = ölçüm başarısız

use chrono::NaiveDate;
use criterion::{Criterion, criterion_group, criterion_main};
use cuzdan_core::money::Money;
use cuzdan_core::month::YearMonth;
use cuzdan_core::report::MonthlyReport;
use cuzdan_core::rules::RuleSet;
use cuzdan_core::transaction::Transaction;
use std::hint::black_box;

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

fn synthetic(count: u32) -> Vec<Transaction> {
    (0..count)
        .map(|i| {
            let month = 1 + (i / 28) % 12;
            let day = 1 + i % 28;
            Transaction::new(
                i + 1,
                NaiveDate::from_ymd_opt(2026, month, day).unwrap(),
                format!("{} {}", DESCRIPTIONS[(i % 8) as usize], i),
                Money::from_kurus(-(1_000 + i64::from(i % 5_000))),
                None,
            )
        })
        .collect()
}

fn benches(c: &mut Criterion) {
    let rules = RuleSet::from_toml_str(include_str!("../../../config/kurallar.toml")).unwrap();
    let transactions = synthetic(100_000);
    let month = YearMonth::new(2026, 11).unwrap();

    c.bench_function("kategorile_100k", |b| {
        b.iter_batched(
            || transactions.clone(),
            |mut batch| black_box(rules.categorize_all(&mut batch)),
            criterion::BatchSize::LargeInput,
        )
    });

    let mut categorized = transactions.clone();
    rules.categorize_all(&mut categorized);
    c.bench_function("aylik_rapor_100k", |b| {
        b.iter(|| black_box(MonthlyReport::build(month, black_box(&categorized))))
    });
}

criterion_group!(report, benches);
criterion_main!(report);
