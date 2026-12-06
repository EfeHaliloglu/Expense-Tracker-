# M04 — SQLite ile kalıcılık

## 1. Bu aşamada ne yaptık?
`cuzdan ice-aktar` artık işlemleri `data/cuzdan.db` dosyasına kaydediyor (`--db` ile değiştirilebilir) ve sonucu bildiriyor: "4 yeni, 0 zaten vardı". Aynı ekstreyi ikinci kez yüklemek çift kayıt üretmiyor; ama aynı gün aynı yerde aynı tutardaki iki meşru işlem (iki kahve) de kaybolmuyor. Kayıt işi bir `TransactionRepository` trait'i arkasında: biri SQLite, biri testler için bellekte çalışan iki implementasyon var ve ikisi de aynı sözleşme testlerinden geçiyor.

## 2. Kodu okuma sırası
1. `src/month.rs`: `YearMonth`. `2026-11` gibi geçerli bir takvim ayı; ayın ilk gününü saklayarak geçersiz ay temsil edilemez kılınır.
2. `src/fingerprint.rs`: Parmak izi üretimi. Dosyanın başındaki `[TASARIM]` yorumu ve `fingerprints` içindeki `FnMut` closure.
3. `src/repository.rs`: `TransactionRepository` trait'i, `SaveSummary`, generic `import_transactions<R>`, `InMemoryRepository`.
4. `src/sqlite.rs`: `MIGRATIONS` ve `migrate`, `SqliteRepository`, `insert_all` (isim çakışması ve `E0505`), `query_transactions` ve `RawRow`.
5. `src/error.rs`: `RepositoryError`, `YearMonthError`. `RepositoryError` içinde `rusqlite` tipi YOK (neden: M07).
6. `tests/repository_contract.rs`: Önce makroya bak, sonra sözleşme fonksiyonlarına: bunlar depoların ne sözü verdiğini anlatır.
7. `src/main.rs`: `open_repository`, `run_import`'un sonu. `tests/cli_import.rs`: uçtan uca test.

**Kavram haritası** (asıl açıklamalar kodda `[OGREN]` yorumlarında):
- Trait tanımı ve implementasyonu: `repository.rs`.
- Generic fonksiyon, trait bound (`R: TransactionRepository`) ve `impl Trait` argüman sözdizimi: `import_transactions` üstündeki yorum.
- `&self` ile `&mut self` farkı: trait metodları (okuma `&self`, yazma `&mut self`).
- `Drop` ve RAII: `SqliteRepository` üstündeki yorum, `tempdir` kullanan testler.
- `tx.commit()` neden `self` alır: `save_many` üstündeki yorum.
- İsim çakışması (`Transaction as SqlTransaction`): `sqlite.rs`, `[DIKKAT]`.
- `macro_rules!`: `tests/repository_contract.rs`.

## 3. Tasarım kararları
- Migration: [0008](../kararlar/0008-migration-yaklasimi.md), `PRAGMA user_version` + elle SQL listesi.
- Parmak izi: [0009](../kararlar/0009-islem-parmak-izi.md). **Bilerek zor problem**: iki meşru kahve. Çözüm "içerik + ekstredeki tekrar sırası"; sınırları ADR'de açıkça yazılı (açıklama değişirse çift kayıt, hesap kavramı yok).
- **Port & adapter'a giriş:** Uygulama mantığı (`import_transactions`) yalnızca trait'i bilir; SQLite bir "adaptör". `RepositoryError` bilerek `rusqlite`'tan bağımsız: M07'de çekirdeği IO crate'lerinden ayırırken bu karar kendi karşılığını verecek.
- **Test dublörü:** `InMemoryRepository` bir *fake* (gerçekten çalışan basit alternatif). Fake'in değeri, gerçeğiyle AYNI sözleşme testlerinden geçmesine bağlı; bu yüzden testler tek yerde yazılıp iki depoya makroyla uygulanıyor.
- **Tarih metni:** SQLite'ta tarih ISO 8601 metin (`2026-11-03`). Metin sıralaması takvim sıralamasıyla aynı olduğu için `date >= ? AND date < ?` aralık sorguları ve indeks doğal çalışır.
- **`Transaction.id`:** İçe aktarmada `1..n` sıra numarasıydı; artık depo kaydederken kendi `id`'sini atıyor ve girdideki yok sayılıyor. Kalan çirkinlik: parser'ın ürettiği `id` geçici bir yer tutucu. İleride "kaydedilmemiş işlem" (`NewTransaction`) ayrı bir tip olabilir (Fikir Havuzu).
- **Crate'ler:** `rusqlite` (`bundled`: SQLite'ı derleyip gömer, sistemde kurulu olması gerekmez; alternatifler: `sqlx` async ve derleme zamanı sorgu denetimi sunar ama M09'a kadar async yok; `diesel` ORM, bu boyutta ağır; `redb`/`sled` SQL yok, raporlama sorguları zorlaşır). `tempfile` (yalnızca test): sızıntısız geçici klasör.

## 4. Derleyici günlüğü

**E0505, ödünç alınmışken taşıma (gerçek, `sqlite.rs`)**
```text
error[E0505]: cannot move out of `tx` because it is borrowed
169 |  let tx = self.connection.transaction()?;
170 |  let mut insert = tx.prepare(...)?;      // borrow of `tx` occurs here
198 |  tx.commit()?;                           // move out of `tx` occurs here
    = borrow might be used here, when `insert` is dropped and runs the `Drop` code for type `Statement`
```
Neden: `insert` (`Statement`), `tx`'i ÖDÜNÇ tutuyor ve düşerken (`Drop`) hâlâ ona bakıyor. `tx.commit()` ise `self` alır, yani `tx`'i taşır. Ödünç alınmış bir değer taşınamaz. Çözüm: ekleme döngüsünü `insert_all(tx: &SqlTransaction, ..)` fonksiyonuna taşıdım; fonksiyon dönünce `Statement` düşer, ödünç biter, çağıran `tx.commit()` diyebilir. (Alternatif: `insert`'i `{ }` bloğuna almak.) Öğrettiği: bir değerin `Drop`'u da onu kullanmaktır; ödünç, son kullanım noktasına kadar sürer ve `Drop` bir kullanım sayılır.

**E0027, desende alan eksik (gerçek, `main.rs` testleri)**
```text
error[E0027]: pattern does not mention field `db`
 Ok(Cli { command: Command::Merhaba })   // missing field `db`
```
Neden: `Cli`'ya global `db` alanını ekleyince `Cli { command: .. }` biçimindeki TAM desenler bozuldu. Çözüm: desene `..` ekledim ("kalan alanlar umurumda değil") ya da `db`'yi adıyla bağladım. Öğrettiği: struct deseni kapsamlıdır; alan eklemek, onu tam eşleyen her deseni derleyici hatası yapar. Bu bir engel değil, "unutulan yer"i gösteren bir yardım.

**Hiç hata almadığım ama dikkat edilmesi gereken yerler**
- `fingerprints` içinde `HashMap<&str, usize>` anahtarları `Vec<String>`'den ödünç alıyor; `bases` vektörü haritadan ÖNCE tanımlanmalı. Sıra tersi olsaydı "borrowed value does not live long enough" alırdım (değişkenler tanımlanma sırasının tersiyle düşer).
- `rusqlite::Transaction` ile `cuzdan::transaction::Transaction` aynı dosyada çakışır. Çözüm: rusqlite'ınkini `use rusqlite::Transaction as SqlTransaction;` ile yeniden adlandırmak; bizim domain tipimiz adını korur (domain tipi her yerde kullanıldığı için ona dokunmak daha pahalı olurdu).
- `PRAGMA user_version = ?` parametre kabul etmez; `pragma_update` kullanıldı.

## 5. İleri okuma
- The Rust Book: 10.1-10.2 (Generics, Traits ve trait bound), 15.3 (`Drop`), 19.5 (Macros, `macro_rules!`), 4.2 (`&mut`)
- Rust by Example: Traits, Generics (Bounds), `Drop`
- `rusqlite` dokümanı: `Connection::transaction`, `Transaction::commit`, `Statement`
- SQLite: `PRAGMA user_version`; "ON CONFLICT clause (UPSERT)"
- **Önerilen alıştırma (ayrı dalda):** Trait'e `delete_by_month(&mut self, month: YearMonth) -> Result<usize, RepositoryError>` ekle. Derleyici iki implementasyonu da güncellemeni isteyecek; önce hangisini yazmanın daha kolay olduğunu, sonra sözleşme testlerine eklemen gereken senaryoları düşün.
