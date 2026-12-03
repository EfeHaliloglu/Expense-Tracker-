# Mimari

## M00: iskelet

Tek crate, tek dosya. `main.rs` komut satırını `clap` ile ayrıştırır ve ilgili alt komutu çalıştırır.

```mermaid
flowchart LR
    Kullanici[Kullanıcı] -->|cuzdan merhaba| Main[main.rs]
    Main --> Clap[clap: Cli ayrıştırıcı]
    Clap --> Merhaba[Command::Merhaba]
```

## M01: alan modeli

Proje artık bir kütüphane (`src/lib.rs`) ve ince bir ikili kabuktan (`src/main.rs`) oluşuyor. Kütüphanede IO yok.

```mermaid
flowchart LR
    Main[main.rs: clap, çıktı] --> Demo[demo: örnek işlemler]
    Main --> Summary[summary: saf hesaplamalar]
    Demo --> Transaction
    Summary --> Transaction
    Transaction --> Money
    Transaction --> Category
```

- `money`: `Money(i64)` kuruş, `Display`, `Add`/`Sub`/`Neg`/`Sum`.
- `category`: kapalı `Category` enum'u.
- `transaction`: `Transaction` ve `is_expense`.
- `summary`: `total_expense`, `expense_by_category`, `top_expenses`.
- `demo`: 15 sentetik işlem.
