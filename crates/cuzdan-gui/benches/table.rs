//! Ölçüm: 100.000 sentetik işlemde İşlemler tablosunun süzme ve sıralama süresi.
//!
//! Gerçek veri yok; işlemler döngüyle üretilir. Çalıştırma: `cargo bench -p cuzdan-gui`.
//! Sonuçlar ve verilen karar: docs/kararlar/0022.

#![allow(clippy::unwrap_used)] // ölçüm kodu: panik = ölçüm başarısız

use std::hint::black_box;

use chrono::NaiveDate;
use criterion::{Criterion, criterion_group, criterion_main};
use cuzdan_core::category::Category;
use cuzdan_core::money::Money;
use cuzdan_core::transaction::Transaction;
use cuzdan_gui::table::{CategoryFilter, Sort, SortColumn, TableData, TableQuery, apply};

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

/// Hepsi aynı ayda (en kötü durum: tablo tek ayı gösterir), depo sırasıyla (tarih, id).
fn synthetic(count: u32) -> Vec<Transaction> {
    let categories = [
        Some(Category::new("Market").unwrap()),
        Some(Category::new("Yeme-İçme").unwrap()),
        None,
    ];
    (0..count)
        .map(|i| {
            let day = 1 + (i * 31 / count);
            Transaction::new(
                i + 1,
                NaiveDate::from_ymd_opt(2026, 12, day).unwrap(),
                format!("{} {}", DESCRIPTIONS[(i % 8) as usize], i),
                Money::from_kurus(-(1_000 + i64::from(i % 50_000))),
                categories[(i % 3) as usize].clone(),
            )
        })
        .collect()
}

fn benches(c: &mut Criterion) {
    // Arama anahtarlarını kurmak yüklemede (arka planda) bir kez ödenir; onu da ölçüyoruz.
    c.bench_function("tablo_verisi_kur_100k", |b| {
        b.iter_batched(
            || synthetic(100_000),
            |items| black_box(TableData::new(items)),
            criterion::BatchSize::LargeInput,
        )
    });

    let transactions = TableData::new(synthetic(100_000));

    c.bench_function("tablo_varsayilan_100k", |b| {
        b.iter(|| black_box(apply(black_box(&transactions), &TableQuery::default())))
    });

    let by_amount = TableQuery {
        sort: Sort::default().toggled(SortColumn::Amount),
        ..TableQuery::default()
    };
    c.bench_function("tablo_tutara_gore_100k", |b| {
        b.iter(|| black_box(apply(black_box(&transactions), &by_amount)))
    });

    let search = TableQuery {
        search: "migros".to_string(),
        ..TableQuery::default()
    };
    c.bench_function("tablo_arama_100k", |b| {
        b.iter(|| black_box(apply(black_box(&transactions), &search)))
    });

    let market = TableQuery {
        category: CategoryFilter::Only(Category::new("Market").unwrap()),
        ..TableQuery::default()
    };
    c.bench_function("tablo_kategori_100k", |b| {
        b.iter(|| black_box(apply(black_box(&transactions), &market)))
    });
}

criterion_group!(table, benches);
criterion_main!(table);
