//! Ölçüm: 100.000 işlemi SQLite'a yazma, aylık okuma ve hepsini okuma süresi.
//!
//! Çalıştırma: `cargo bench -p cuzdan-store`.

#![allow(clippy::unwrap_used)] // ölçüm kodu: panik = ölçüm başarısız

use chrono::NaiveDate;
use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use cuzdan_core::money::Money;
use cuzdan_core::month::YearMonth;
use cuzdan_core::repository::TransactionRepository;
use cuzdan_core::transaction::Transaction;
use cuzdan_store::SqliteRepository;
use std::hint::black_box;

fn synthetic(count: u32) -> Vec<Transaction> {
    (0..count)
        .map(|i| {
            Transaction::new(
                0,
                NaiveDate::from_ymd_opt(2026, 1 + (i / 28) % 12, 1 + i % 28).unwrap(),
                format!("MARKET {i}"),
                Money::from_kurus(-(1_000 + i64::from(i))),
                None,
            )
        })
        .collect()
}

fn benches(c: &mut Criterion) {
    let transactions = synthetic(100_000);
    let mut group = c.benchmark_group("sqlite");
    group.sample_size(10);

    group.bench_function("yaz_100k", |b| {
        b.iter_batched(
            || SqliteRepository::open_in_memory().unwrap(),
            |mut repo| black_box(repo.save_many(&transactions).unwrap()),
            BatchSize::PerIteration,
        )
    });

    let mut repo = SqliteRepository::open_in_memory().unwrap();
    repo.save_many(&transactions).unwrap();
    let month = YearMonth::new(2026, 6).unwrap();
    group.bench_function("oku_ay", |b| {
        b.iter(|| black_box(repo.find_by_month(month).unwrap()))
    });
    // Masaüstü arayüzü her yüklemede `find_all` okuyor (gui `data::load`); M15'te ölçüldü.
    group.bench_function("oku_hepsi_100k", |b| {
        b.iter(|| black_box(repo.find_all().unwrap()))
    });
    group.finish();
}

criterion_group!(store, benches);
criterion_main!(store);
