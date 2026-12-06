//! Ölçüm: 100.000 satırlık sentetik CSV ekstreyi ayrıştırma süresi.
//!
//! Çalıştırma: `cargo bench -p cuzdan-import`.

#![allow(clippy::unwrap_used)] // ölçüm kodu: panik = ölçüm başarısız

use criterion::{Criterion, criterion_group, criterion_main};
use cuzdan_import::format::FormatFile;
use cuzdan_import::parser::StatementInput;
use cuzdan_import::registry::FormatRegistry;
use std::hint::black_box;

fn synthetic_csv(rows: u32) -> String {
    let mut text = String::from("Tarih;Açıklama;Borç;Alacak;Bakiye\n");
    for i in 0..rows {
        let (day, month) = (1 + i % 28, 1 + (i / 28) % 12);
        text.push_str(&format!(
            "{day:02}.{month:02}.2026;MİGROS ATAŞEHİR {i};{},{:02};;1.000,00\n",
            10 + i % 900,
            i % 100
        ));
    }
    text
}

fn benches(c: &mut Criterion) {
    let registry = FormatRegistry::from_format_file(
        FormatFile::from_toml_str(include_str!("../../../config/bicimler.toml")).unwrap(),
    )
    .unwrap();
    let parser = registry.by_name("ornek-borc-alacak").unwrap();
    let csv = synthetic_csv(100_000);
    let input = StatementInput {
        file_name: "buyuk.csv",
        bytes: csv.as_bytes(),
    };

    c.bench_function("csv_ayrıştır_100k", |b| {
        b.iter(|| black_box(parser.parse(black_box(&input)).unwrap()))
    });
    c.bench_function("biçim_algıla", |b| {
        b.iter(|| black_box(registry.detect(black_box(&input)).unwrap().describe()))
    });
}

criterion_group!(import, benches);
criterion_main!(import);
