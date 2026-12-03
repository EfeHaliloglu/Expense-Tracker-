# Mimari

## M00: iskelet

Tek crate, tek dosya. `main.rs` komut satırını `clap` ile ayrıştırır ve ilgili alt komutu çalıştırır.

```mermaid
flowchart LR
    Kullanici[Kullanıcı] -->|cuzdan merhaba| Main[main.rs]
    Main --> Clap[clap: Cli ayrıştırıcı]
    Clap --> Merhaba[Command::Merhaba]
```
