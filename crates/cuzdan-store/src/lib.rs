//! Depo adaptörü (adapter): çekirdeğin `TransactionRepository` port'unu SQLite ile gerçekleştirir.
//!
//! Çekirdek yalnızca trait'i bilir; SQLite'ı ve SQL'i yalnızca bu crate bilir. Başka bir depo
//! (ör. PostgreSQL) yazmak, çekirdekte hiçbir satırı değiştirmeden bu crate'in kardeşini eklemektir.

mod sqlite;

// `sqlite` modülü özel (private); dışarıya yalnızca bu tip açılır. Modül yolu bir uygulama
// ayrıntısıdır, kullanıcı `cuzdan_store::SqliteRepository` yazar.
pub use sqlite::SqliteRepository;
