# Mimari

> **Dosya yolları (M07):** M00-M06 bölümleri `src/...` yollarıyla yazıldı. M07'de tek crate dört
> crate'e bölündü; eski ve yeni yolların eşlemesi `docs/ogrenme/M07-workspace-ve-hexagonal-mimari.md`
> içinde. Güncel yapı en altta ("M07").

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

## M02: CSV içe aktarma

IO sınırı belirginleşti: dosya okuma ve kodlama çözme `main.rs`'te, ayrıştırma kütüphanede. Parser yalnızca `&str` görür.

```mermaid
flowchart LR
    Dosya[(ekstre.csv)] -->|baytlar| Main[main.rs: run_import]
    Toml[(config/bicimler.toml)] -->|metin| Format[format: FormatFile / FormatConfig]
    Main --> Format
    Format --> Main
    Main -->|"decode(baytlar)"| Encoding[encoding: Encoding]
    Encoding -->|UTF-8 metin| Parser[parser: ConfigurableCsvParser]
    Format -->|FormatConfig| Parser
    Parser --> Money[money: FromStr]
    Parser --> Transaction
    Parser -->|ImportReport| Main
    Main --> Ekran[tablo + özet]
    Error[error: tipli hatalar] -.-> Parser
    Error -.-> Format
    Error -.-> Encoding
    Error -.-> Money
```

- `error`: `thiserror` ile tipli enum'lar. Dosya geneli hatalar `Err` döner, satır hataları `ImportReport::errors` içinde toplanır (ADR 0004).
- `money`: `FromStr` ile Türkçe tutar ayrıştırma (`"1.234,56 TL"`).
- `encoding`: UTF-8 ve Windows-1254 baytlarını metne çevirir.
- `format`: `config/bicimler.toml` modelleri; `AmountLayout` etiketli enum'u (ADR 0005).
- `parser`: `StatementParser` trait'i ve `ConfigurableCsvParser`. Dosya bilmez.
- `main.rs`: `ice-aktar` komutu; `anyhow` yalnızca burada.
- `tests/import_fixtures.rs`: sentetik fixture'larla uçtan uca testler.

## M03: kural tabanlı kategorilendirme

Kategori artık yapılandırmadan gelen bir ad. Kural motoru, ayrıştırıcının ürettiği işlemleri
`main.rs` içinde kategorilendirir; parser kategoriden habersizdir.

```mermaid
flowchart LR
    Kurallar[(config/kurallar.toml)] -->|metin| Main[main.rs: run_import]
    Main -->|from_toml_str| Rules[rules: RuleSet]
    Parser[parser: ImportReport] --> Main
    Main -->|"categorize_all(&mut işlemler)"| Rules
    Rules --> Normalize[normalize]
    Rules --> Matcher["Matcher: Contains / StartsWith / Regex"]
    Rules --> Category[category: Category]
    Main --> Summary[summary: expense_by_category, HashMap]
    Main --> Ekran[tablo + kategorisizler + özet]
```

- `normalize`: Türkçe harfe duyarlı küçültme (`İ`, `ı`, `Ş` ... → ASCII).
- `category`: `Category(String)` newtype (ADR 0006). Boş ad oluşturulamaz.
- `rules`: `Matcher`, `Rule`, `RuleSet`. Kurallar önceliğe göre bir kez sıralanır; ilk eşleşen kazanır (ADR 0007). Ham TOML (`RawRule`) doğrulanıp `Rule`'a çevrilir.
- `summary::expense_by_category`: `HashMap` ile gruplama, çıktı büyükten küçüğe ve eşitlikte ada göre sıralı.
- Bağımlılık yönü hâlâ tek yönlü: `main` → `rules`/`parser` → `transaction` → `money`/`category`.


## M04: kalıcılık

İçe aktarma artık bir "kullanım senaryosu" (`import_transactions`) ile depoya bağlanıyor. Senaryo
yalnızca `TransactionRepository` trait'ini (port) bilir; SQLite ve bellek depoları adaptördür.

```mermaid
flowchart LR
    Main[main.rs] -->|"import_transactions(&mut repo, ...)"| Servis[repository: import_transactions]
    Servis --> Rules[rules: categorize_all]
    Servis -->|save_many| Port{{TransactionRepository}}
    Port -.-> Sqlite[sqlite: SqliteRepository]
    Port -.-> Memory[repository: InMemoryRepository]
    Sqlite --> DB[(data/cuzdan.db)]
    Servis --> Fingerprint[fingerprint]
    Sqlite --> Fingerprint
    Memory --> Fingerprint
    Sqlite --> Migrations["MIGRATIONS (PRAGMA user_version)"]
```

- `month`: `YearMonth`, geçerli takvim ayı (sorgularda ve `--ay` için).
- `fingerprint`: içerik + ekstredeki tekrar sırası (ADR 0009).
- `repository`: port, `SaveSummary`, `import_transactions<R>` (generic, statik dağıtım), `InMemoryRepository`.
- `sqlite`: adaptör. `rusqlite`'a bağımlılık yalnızca bu dosyada; `RepositoryError` rusqlite tipi taşımaz.
- `tests/repository_contract.rs`: iki depo aynı sözleşme testlerinden geçer.

## M05: raporlar ve bütçe

Okuma tarafı eklendi. Hesaplama (saf, değer döndüren) ile sunum (metin üreten) ayrı modüllerde;
`main.rs` yalnızca bağlar.

```mermaid
flowchart LR
    Main[main.rs: rapor / butce / islemler] --> Repo{{TransactionRepository}}
    Main --> Report[report: MonthlyReport::build]
    Main --> Budget[budget: Budget::evaluate]
    Main --> Render[render: comfy-table]
    Repo --> Report
    Report -->|MonthlyReport değeri| Budget
    Report --> Render
    Budget -->|BudgetStatus listesi| Render
    Report --> Percent[percent]
    Report --> Month[month: YearMonth]
    Budget --> Percent
    Butce[(config/butce.toml)] --> Main
```

- `percent`: onda bir yüzde hassasiyetli tamsayı oran (ADR 0010).
- `report`: `MonthlyReport` (saf `build`), `build_report` (depodan iki ay okur), `with_category`.
- `budget`: `Budget`, `BudgetStatus`, bölmesiz eşikler (%80 uyarı, %100 aşım).
- `render`: yalnızca sunum; `String` döndürür, test edilebilir.
- Okuma komutları yazma yapmaz ve eksik veritabanını oluşturmaz (sorgu/komut ayrımı).

## M06: çoklu biçim, Excel ve otomatik algılama

`ice-aktar` artık tek bir CSV parser'ı değil, bir kayıt defteri kullanır. Parser'lar dosya
AÇMAZ; baytları (`StatementInput`) alır.

```mermaid
flowchart LR
    Main[main.rs: ice-aktar / bicimler] --> Reg[registry: FormatRegistry]
    Cfg[(config/bicimler.toml)] --> Reg
    Reg -->|"Vec&lt;Box&lt;dyn StatementParser&gt;&gt;"| Csv[ConfigurableCsvParser]
    Reg --> Xls[ExcelParser / calamine]
    Main -->|"--bicim yok: detect"| Reg
    Csv --> Rep[ImportReport]
    Xls --> Rep
    Rep --> Rules[RuleSet] --> Repo{{TransactionRepository}}
```

- `StatementParser` (dyn uyumlu): `name`, `kind`, `describe`, `detect`, `parse`.
- `detect` tam puan veren tek biçimi seçer; belirsiz ya da tanınmayan dosyada hata ve en yakın iki biçim (ADR 0011).
- Tür çalışma zamanında seçildiği için `dyn`; repository derleme zamanında seçildiği için generic kaldı.

## M07: workspace ve hexagonal mimari (GÜNCEL YAPI)

Davranış aynı; kod dört crate'e bölündü. Oklar "bağımlıdır" demek ve hep ÇEKİRDEĞE doğrudur:
çekirdek kenarları bilmez. Gerekçe: ADR 0012.

```mermaid
flowchart TB
    subgraph Giris["Giriş yüzü (sürücü taraf)"]
        CLI["cuzdan-cli<br/>clap, render, main"]
    end
    subgraph Kenar["Adaptörler (kenar)"]
        IMP["cuzdan-import<br/>CSV, Excel, algılama"]
        STO["cuzdan-store<br/>SQLite"]
    end
    subgraph Cekirdek["cuzdan-core (IO yok)"]
        MODEL["Money, Transaction, Category, YearMonth"]
        LOGIC["rules, report, budget, summary"]
        PORT{{"port: TransactionRepository"}}
    end
    CLI --> IMP
    CLI --> STO
    CLI --> Cekirdek
    IMP --> MODEL
    STO -.->|"trait'i gerçekleştirir"| PORT
    LOGIC --> MODEL
    LOGIC --> PORT
    DOSYA[("ekstre dosyaları")] --> IMP
    DB[("SQLite dosyası")] --> STO
```

| Crate | Sorumluluk | Başlıca bağımlılıklar |
|---|---|---|
| `cuzdan-core` | alan modeli, kurallar, rapor, bütçe, depo sözleşmesi, bellek içi sahte depo | chrono, regex, serde, toml (metin), thiserror, tracing |
| `cuzdan-import` | CSV/Excel okuyucuları, biçim yapılandırması, kodlama, otomatik algılama | core, csv, calamine, encoding_rs |
| `cuzdan-store` | `TransactionRepository`'nin SQLite gerçekleştirmesi | core, rusqlite |
| `cuzdan-cli` | alt komutlar, tablo çıktısı, günlük kurulumu | hepsi, clap, comfy-table, anyhow, tracing-subscriber |

- `cargo tree -p cuzdan-core` çıktısında rusqlite, calamine, csv, clap ya da encoding_rs yoktur.
- Günlük: kütüphaneler `tracing` olayı üretir; `cuzdan-cli` aboneyi kurar (`RUST_LOG`, stderr).

## M08: terminal arayüzü (Elm mimarisi)

Yeni giriş yüzü: `cuzdan-tui`. `cuzdan-cli`, `tui` alt komutuyla onu açar ve gerçek depoyu verir. TUI
yalnızca çekirdeği ve depo PORT'unu bilir; SQLite'ı, CSV'yi, Excel'i bilmez (ADR 0013).

```mermaid
flowchart LR
    CLI["cuzdan-cli: tui komutu"] -->|"run(&mut repo)"| APP
    subgraph TUI["cuzdan-tui"]
        APP["app: olay döngüsü, dispatch, execute"]
        STATE["state: AppState, Event, Effect, update (saf)"]
        VIEW["view: render(&AppState)"]
        TERM["terminal: TerminalGuard, panik kancası"]
        APP -->|"Event"| STATE
        STATE -->|"yeni durum + Effect listesi"| APP
        APP -->|"&AppState"| VIEW
        APP --- TERM
    end
    APP -->|"set_category, find_all"| PORT{{"core: TransactionRepository"}}
    APP -->|"kural bloğu ekle"| KURAL[("config/kurallar.toml")]
    STO["cuzdan-store: SQLite"] -.->|"gerçekleştirir"| PORT
    STATE --> CORE["core: Transaction, MonthlyReport, Budget, rules"]
    VIEW --> CORE
```

Veri akışı tek yönlüdür: tuş → `Event` → `update(state, event) -> state` → (varsa) `Effect` → kabuk yürütür → sonuç yeni
bir `Event` olur → `render(&state)`. Terminale yalnızca `app` ve `terminal` dokunur.

Crate tablosuna ekleme: `cuzdan-tui` (core, ratatui; **depo/IO adaptörü yok**). Bağımlılık yönü: `cli → tui → core`.

## M09: HTTP API (async)

Üçüncü giriş yüzü: `cuzdan-api`. `cuzdan-cli` `api` alt komutuyla gerçek SQLite deposunu verip sunucuyu başlatır. API de
yalnızca çekirdeği ve depo PORT'unu bilir; async dünya `cuzdan-api` içinde kalır (`cuzdan-core`, `cuzdan-tui`
ve CLI'nin diğer komutları `tokio` içermez; `cargo tree` ile doğrulandı).

```mermaid
flowchart LR
    CLI["cuzdan-cli: api komutu"] -->|"serve_blocking(router)"| SRV
    subgraph API["cuzdan-api"]
        SRV["server: tokio runtime, kibar kapanış"]
        AUTH["auth: x-api-key middleware"]
        H["handlers: extractor, JSON"]
        S["service: iş mantığı (senkron)"]
        ST["state: ApiState, run_blocking (spawn_blocking + Mutex)"]
        SRV --> AUTH --> H
        H -->|"doğrulanmış girdi"| ST
        ST -->|"bloklama havuzunda"| S
        H -.->|"hata"| ERR["error: ServiceError -> HTTP durum kodu"]
    end
    S -->|"find_by_month, save_many"| PORT{{"core: TransactionRepository"}}
    S --> CORE["core: MonthlyReport, Budget, RuleSet"]
    S --> IMP["import: FormatRegistry (Send + Sync)"]
    STO["cuzdan-store: SQLite"] -.->|"gerçekleştirir"| PORT
```

İstek yaşam döngüsü: bağlantı → `require_api_key` → handler (girdiyi ayrıştır/doğrula) → `run_blocking` (kilidi al, senkron servis
fonksiyonunu çalıştır) → DTO'ya çevir → JSON. Hata `ApiError` olarak döner ve `IntoResponse` durum koduna çevirir (ADR 0014).

Crate tablosuna ekleme: `cuzdan-api` (core, import, axum, tokio, serde; depo/SQLite'ı bilmez, `R: TransactionRepository` generic).
Bağımlılık yönü: `cli → api → core, import`. Test: `dev-dependencies` içinde `cuzdan-store` (yalnızca gerçek depoyla eşzamanlılık testi için).

---

## M10: çoklu para birimi, kur servisi ve bildirimler

Yeni crate: `cuzdan-worker` (async; core, tokio, reqwest, quick-xml). Çekirdek yine `tokio`/`reqwest` içermez. Yabancı para içe aktarımı CLI ve API'de
aynı yoldan geçer: ayrıştırıcı tutarı yabancı birimde okur, `convert_statement` işlem gününün kuruyla TL'ye çevirir, orijinal `Transaction::original`'da kalır.

```mermaid
flowchart LR
    CLI["cli: kur guncelle | servis"] --> SVC
    subgraph W["cuzdan-worker"]
        SVC["service: interval + select! + JoinSet"]
        RJ["jobs::refresh_rates"]
        BJ["jobs::check_budget (üretici)"]
        DJ["jobs::dispatch_alerts (tüketici)"]
        RT["retry: backoff + CancellationToken"]
        SVC --> RJ
        SVC --> BJ -->|"mpsc kanalı"| DJ
        DJ --> RT
    end
    RJ --> TCMB["tcmb: TcmbClient (RateProvider)"]
    RT --> NOT["notify: Telegram / Log (Notifier)"]
    RJ -->|"save_rates"| RS{{"core: RateStore"}}
    BJ -->|"rapor + bütçe"| TR{{"core: TransactionRepository"}}
    DJ -->|"claim / release"| AL{{"core: AlertLog"}}
    STO["cuzdan-store: SQLite göç 2"] -.->|"gerçekleştirir"| RS
    STO -.-> AL
```

Bağımlılık yönü: `cli -> worker, api -> core, import`. Tek bağlantı `Arc<Mutex<R>>` arkasında, depo işi `spawn_blocking`'te (ADR 0014); ağ çağrısı kilitsiz.
Kararlar: ADR 0015 (para birimi modeli), ADR 0016 (teslim garantisi). Veritabanı: `exchange_rates`, `sent_alerts` tabloları, `transactions.original_*` sütunları.

---

## M11: yayına hazırlık

Mimari değişmedi. Eklenenler: her crate'in `benches/` klasörü (criterion, `harness = false`), `cuzdan-cli/src/paths.rs` (varsayılan yollar: depo içinde
`config/` ve `data/`, dışında `directories` ile işletim sistemi klasörleri), `.github/workflows/ci.yml` (3 işletim sistemi), kökte `[profile.release]` ve
`CHANGELOG.md`. Karar: ADR 0017.

---

## M12: arayüz tasarımı (planlanan `cuzdan-gui`)

Kod değişmedi. Bu aşamada masaüstü arayüzünün tasarımı yapıldı (`docs/tasarim/`) ve teknolojisi
seçildi (ADR 0018: iced). M13'te eklenecek crate'in yeri aşağıda kesikli çizgiyle gösteriliyor:
TUI gibi çekirdeğe yalnızca port'lar üzerinden bağlanacak, gerçek depoyu `cuzdan-cli` verecek.

```mermaid
flowchart LR
    CLI["cuzdan-cli: clap, main"] --> TUI["cuzdan-tui (ratatui)"]
    CLI --> API["cuzdan-api (axum)"]
    CLI --> WRK["cuzdan-worker"]
    CLI -.->|"M13"| GUI["cuzdan-gui (iced)"]
    CLI --> STO["cuzdan-store (SQLite)"]
    CLI --> IMP["cuzdan-import"]
    TUI --> CORE{{"cuzdan-core: port'lar"}}
    API --> CORE
    WRK --> CORE
    GUI -.-> CORE
    GUI -.-> IMP
    STO -.->|"gerçekleştirir"| CORE
```

Tasarımın çekirdekten isteyeceği yeni saf fonksiyonlar (grafik modeli, kural önizlemesi, kuralın
nedeni, ay sonu tahmini, içe aktarma önizlemesi) `docs/tasarim/EKRANLAR.md` içindeki "Veri"
satırlarında, ilgili aşamalarıyla listeli.

## M13: masaüstü iskeleti (`cuzdan-gui`)

Üçüncü arayüz adaptörü eklendi; çekirdek değişmedi (yalnızca `group_thousands` dışa açıldı).
`cuzdan-gui`, `cuzdan-store`'u bilmez: depoyu `cuzdan-cli` verir. Veritabanı dosyası yoksa
`InMemoryRepository` verilir ve ilk açılış ekranı görünür. Gerekçe: ADR 0019.

```mermaid
flowchart LR
    CLI["cuzdan-cli<br/>run_gui"] -->|"R = SqliteRepository<br/>ya da InMemoryRepository"| RUN["cuzdan_gui::run&lt;R&gt;"]
    subgraph GUI["cuzdan-gui"]
        RUN --> APP["app: App&lt;R&gt;<br/>Arc&lt;Mutex&lt;R&gt;&gt;"]
        APP -->|"Message"| STATE["state: State::update<br/>(saf)"]
        STATE -->|"Effect"| APP
        APP -->|"Task::perform +<br/>spawn_blocking"| DATA["data: load<br/>(saf)"]
        DATA -->|"Message::Loaded"| STATE
        STATE --> VIEW["view: &State → Element"]
        VIEW --> THEME["theme, format"]
    end
    DATA --> CORE{{"cuzdan-core:<br/>TransactionRepository,<br/>MonthlyReport, Budget"}}
```

| Modül | Sorumluluk | iced'i bilir mi? |
|---|---|---|
| `theme` | renk paleti, yazı tipleri, boyutlar, stil fonksiyonları | evet (`Color`, `Font`, stiller) |
| `format` | tutar, yüzde, ay adı yazımı | hayır |
| `data` | depodan bir ayın anlık görüntüsü (`Snapshot`) | hayır |
| `state` | ekranlar, mesajlar, saf `update`, `Effect` | hayır |
| `app` | iced uygulaması, `Effect` → `Task`, klavye aboneliği | evet |
| `view` | widget ağacı | evet |

- Arayüz iş parçacığı hiçbir zaman veritabanını beklemez; yükleme sürerken eski ay ekranda kalır.
- `cargo tree -p cuzdan-gui` içinde `rusqlite` yoktur.

## M14: Özet grafikleri

Grafiklerin hesabı ile çizimi iki ayrı modülde. Aralarındaki tek köprü `chart::Fraction`
(0–1 arası tamsayı oran). Para hiçbir zaman `f32` olmuyor, yalnızca oranlar oluyor. Gerekçe: ADR 0020.

```mermaid
flowchart LR
    subgraph GUI["cuzdan-gui"]
        DATA["data: load"] -->|"SpendingSeries::build<br/>(bir kez)"| SNAP["Snapshot<br/>report, budget, spending"]
        SNAP --> VIEW["view: summary"]
        VIEW -->|"category_bars,<br/>budget_gauges (her çizimde)"| CHART["chart (saf)<br/>Fraction, SpendingSeries"]
        VIEW -->|"canvas(...)"| PLOT["plot<br/>SpendingLine, Bar, Gauge<br/>impl canvas::Program"]
        PLOT -->|"oran × piksel"| CHART
        APP["app: App"] -->|"&Caches"| VIEW
        APP -->|"Message::Loaded → clear()"| CACHE["plot::Caches<br/>canvas::Cache"]
        PLOT --> CACHE
    end
```

| Modül | Sorumluluk | iced'i bilir mi? |
|---|---|---|
| `chart` | oranlar (`Fraction`), birikimli seri, çubuk ve gösterge oranları | hayır |
| `plot` | `canvas::Program` uygulamaları, grafik önbelleği | evet |
| `icon` | uygulama ikonu: SVG tutamacı ve pencere ikonu (resvg ile piksele çevirme) | evet |

- `State` hâlâ saf ve karşılaştırılabilir; önbellek `App`'te.
- Çekirdeğe eklenen tek şey `Category::is_other`.

## M15: İşlemler tablosu

Tablonun bütün mantığı iced'siz `table` modülünde. Durumda yalnızca kullanıcının seçtikleri var;
süzülmüş liste her çizimde `table::apply` ile türetiliyor. Arama anahtarları yüklemede bir kez
hesaplanıyor. Gerekçe ve ölçümler: ADR 0022.

```mermaid
flowchart LR
    subgraph GUI["cuzdan-gui"]
        DATA["data: load<br/>(arka planda)"] -->|"TableData::new<br/>(işlemler + arama anahtarları)"| SNAP["Snapshot.table"]
        STATE["state: TableState<br/>query, selected (id),<br/>detail_open, viewport"]
        VIEW["view: transactions"] -->|"apply(&TableData, &TableQuery)"| TABLE["table (saf)<br/>apply, keep_selection, step,<br/>visible_rows, reason"]
        STATE -->|"after_query_change,<br/>step_selection"| TABLE
        SNAP --> VIEW
        STATE --> VIEW
        STATE -->|"Effect::FocusSearch,<br/>ScrollTableTo"| APP["app: perform<br/>operation::focus / scroll_to"]
        VIEW -->|"on_scroll → TableScrolled"| STATE
    end
    TABLE -->|"RuleSet::explain"| CORE{{"cuzdan-core: rules<br/>RuleMatch"}}
    CLI["cuzdan-cli gui<br/>--kurallar"] -->|"GuiConfig.rules"| VIEW
```

| Modül | Sorumluluk | iced'i bilir mi? |
|---|---|---|
| `table` | süzme, kararlı sıralama, kimlikle seçim, satır penceresi, kategorinin nedeni | hayır |

- Çekirdeğe eklenen: `RuleSet::explain`, `RuleMatch`, `MatchKind`, `Matcher::find`.
  `categorize` artık `explain`'in üstüne kurulu.
- `GuiConfig` kuralları taşıyor (`rules`); `cuzdan gui --kurallar` ile verilir, dosya yoksa boş küme.
- `data::load` hâlâ `find_all` okuyor: 100.000 işlemde ~65 ms, arka planda (ADR 0022).

## M16a: Kategorisiz kutusu ve geri alma

İki yeni iced'siz modül: `inbox` (sıra, seçenekler, kural taslağı, önizleme) ve `edit` (yazma ve
geri alma). Kayıt arka planda yürür; sonucu `Message::Saved` ile döner ve geçmişe bir `Step` olarak
girer. Önizleme `State`'te önbellekte durur ve kaydın gönderdiği değerin kendisidir. Gerekçe ve
ölçümler: ADR 0023.

```mermaid
flowchart LR
    subgraph GUI["cuzdan-gui"]
        DATA["data: load"] -->|"InboxData::build<br/>(bütün aylar)"| SNAP["Snapshot.inbox"]
        STATE["state<br/>inbox: InboxState, rules: Rules,<br/>preview: CachedPreview,<br/>history: VecDeque&lt;Step&gt;"]
        STATE -->|"inbox::update,<br/>refresh_preview"| INBOX["inbox (saf)<br/>queue, options, preview,<br/>classification"]
        VIEW["view::inbox::screen"] -->|"yalnızca çizer"| STATE
        STATE -->|"Effect::Classify /<br/>Effect::Undo"| APP["app: perform<br/>spawn_blocking"]
        APP -->|"edit::apply / undo"| EDIT["edit (saf olmayan)<br/>doğrula → depo → dosya<br/>Command, Step, rollback"]
        APP -->|"Saved / Undone"| STATE
    end
    INBOX -->|"with_rule, plan"| CORE{{"cuzdan-core: rules<br/>RuleDraft, Planned"}}
    EDIT -->|"set_category,<br/>clear_category"| REPO{{"depo port'u"}}
    EDIT -->|"ekle / kes (set_len)"| FILE[("kurallar.toml")]
```

| Modül | Sorumluluk | iced'i bilir mi? |
|---|---|---|
| `inbox` | sıra, kategori seçenekleri (sabitlenmiş), kural önizlemesi, kayıt isteği | hayır |
| `edit` | `Classification`'ı yazmak, `Step`'i geri almak, kısmi başarısızlıkta geri sarmak | hayır |
| `view::inbox` | Kategorisiz ekranının widget ağacı | evet |

- Çekirdeğe eklenen: `TransactionRepository::clear_category`, `RuleSet::plan` / `Planned`,
  `with_rule`, `categories`, `RuleDraft` / `NewRule`.
- `GuiConfig.rules_path`: kuralların yazılacağı dosya. `GuiConfig.rules` artık yalnızca başlangıç
  değeri; güncel kurallar `State.rules`'ta.

## M16b: Kurallar ekranı

Salt okunur ekran. Çekirdekteki tek tembel yineleyici (`RuleSet::matching`) üç soruyu cevaplıyor:
kategori ne (`explain`), bu açıklamaya hangi kurallar uyuyor (`trace`), bu ay hangi kural kaç kez
kazandı (`win_counts`). Sayılar `State.rule_counts`'ta önbellekte. Gerekçe ve ölçümler: ADR 0024.

```mermaid
flowchart LR
    subgraph CORE["cuzdan-core: rules"]
        M["matching (tembel)<br/>RankedMatch"] --> E["explain → next()"]
        M --> T["trace → collect()<br/>winner, shadowed"]
        M --> W["win_counts → next()<br/>her açıklama"]
    end
    subgraph GUI["cuzdan-gui"]
        STATE["state<br/>probe, rule_counts: CachedCounts"] -->|"refresh_rule_counts<br/>(Kurallar ekranında)"| W
        VIEW["view::rules::screen"] -->|"her çizimde"| T
        STATE --> VIEW
    end
    TABLE["table::reason (M15)"] --> E
    INBOX["inbox::preview (M16a)<br/>plan → categorize"] --> E
```

| Modül | Sorumluluk | iced'i bilir mi? |
|---|---|---|
| `view::rules` | kural tablosu, kazanan/gölgelenen satırlar, deneme paneli | evet |

- Çekirdeğe eklenen: `RuleSet::trace` / `Trace` / `RankedMatch`, `win_counts`, `rules()`,
  `Matcher::kind` / `patterns`. `explain` artık `matching` üzerine kurulu.

## M17: İçe aktarma akışı ve arka plan görevleri

Arayüz ilk kez dışarıdan gelen bir dosyayı yazıyor. Okuma ve yazma ayrı: `import::prepare` depoyu
yalnızca okur (`&R`), `import::commit` kaydeder. Uzun işler (okuma, kayıt, kur indirme) arka planda
çalışır; ekranın durumu saf bir durum makinesi (`import::update`). Gerekçe: ADR 0025.

```mermaid
flowchart LR
    subgraph IN["Olaylar"]
        DROP["window::events<br/>FileDropped"]
        KEY["Ctrl+O"]
        CLOCK["time::every(1 sn)<br/>yalnızca needs_clock"]
    end
    subgraph GUI["cuzdan-gui"]
        ST["import::update<br/>Choose → Reading → Preview → Saving → Done"]
        APP["app::perform"]
    end
    DROP --> ST
    KEY -->|"rfd::AsyncFileDialog"| ST
    ST -->|"Effect::PrepareImport"| APP
    APP -->|"spawn_blocking"| PREP["import::prepare (&R)<br/>FormatRegistry → parse → convert_statement<br/>→ categorize_all → already_saved"]
    PREP -->|"(istek, Arc&lt;ImportPreview&gt;)"| ST
    ST -->|"Enter: Effect::SaveImport"| COMMIT["import::commit (&mut R)<br/>save_many"]
    APP -->|"Task::abortable"| RATES["TcmbClient::fetch (async)<br/>→ save_rates"]
    CLOCK --> STATE["State: RatesJob, Notice"]
    RATES -->|"RatesUpdated"| STATE
```

| Modül | Sorumluluk | iced'i bilir mi? |
|---|---|---|
| `import` | dosyayı okumak (10 MiB sınırı), önizleme, kayıt; ekranın durum makinesi | hayır |
| `rates` | kur işinin durumu (`RatesJob`), sonuç özeti, hata metni | hayır |
| `view::import` | Dosya / Önizleme / Bitti adımları | evet |

- `app::Store`: `TransactionRepository + RateStore + Send + 'static` için üst trait ve kapsayıcı
  implementasyon; arayüzün bütün arka plan fonksiyonları `R: Store` alır.
- Çekirdeğe eklenen: `TransactionRepository::already_saved`. `cuzdan-import`: `FormatRegistry`
  için elle `Debug`.
- `cuzdan-gui` artık `cuzdan-import` ve `cuzdan-worker`'a bağımlı (aynı okuma ve kur kodu, CLI ile
  ortak). Bağımlılık yönü değişmedi: ikisi de çekirdeğe bağımlı, arayüze değil.
- `cuzdan gui` veritabanını oluşturur, `--ayarlar` (biçimler) ve `--kur-adresi` alır.

## M18a: Bütçe ekranı ve limit düzenleme

Arayüz ilk kez bir yapılandırma dosyasını yazıyor. Düzenleme saf bir metin dönüşümü
(`budget_file::apply_changes`, çekirdekte, `toml_edit` ile); dosyayı okuyup yazmak arayüzde.
Değişiklikler kayıt anındaki metne uygulanır, sonuç okuyucudan geçmeden yazılmaz. Gerekçe:
ADR 0026.

```mermaid
flowchart LR
    subgraph GUI["cuzdan-gui"]
        VIEW["view::budget<br/>şerit, tablo, kutular"]
        ST["budget::update<br/>görüntüle ⇄ düzenle"]
        APP["app::perform"]
        SAVE["budget::save<br/>oku → uygula → .yeni → rename"]
    end
    subgraph CORE["cuzdan-core"]
        BS["BudgetStatus::projection"]
        BF["budget_file::apply_changes<br/>(toml_edit)"]
        BR["Budget::from_toml_str<br/>(doğrulama)"]
    end
    FILE[("butce.toml")]
    BS --> VIEW
    VIEW -->|"E / Enter / Esc / Tab"| ST
    ST -->|"Effect::SaveBudget(değişiklikler)"| APP
    APP -->|"spawn_blocking"| SAVE
    FILE --> SAVE
    SAVE --> BF --> BR
    SAVE --> FILE
    SAVE -->|"Saved(Budget)"| ST
    ST -->|"State.budget değişir → Effect::Load"| APP
```

| Modül | Sorumluluk | iced'i bilir mi? |
|---|---|---|
| `cuzdan-core::budget_file` | `butce.toml` metnini biçimi koruyarak değiştirmek | hayır |
| `cuzdan-gui::budget` | satırlar, özet, düzenleme durumu, kutu denetimi, dosyaya güvenli yazma | hayır |
| `view::budget` | şerit, tablo, gösterge, kutular | evet |

- Bütçe artık `State`'te (`State.budget`); her yükleme o anki bütçeyi arka plana götürür.
- `Effect::Focus` `widget::Id` ile çalışır: sabit kutular `&'static str`, bütçe kutuları
  `butce-limit-N`. `Tab` / `Shift+Tab` her ekranda `focus_next` / `focus_previous`.
- `cuzdan-core` yeni bağımlılık: `toml_edit`. `cuzdan gui --butce` artık yazılan dosyadır.

## M18b: Ayarlar, komut paleti, erişilebilirlik ve paketleme

Masaüstü artık kendi ikilisiyle açılıyor. `cuzdan-cli` paketi bir kütüphane ve iki ikili: komut
satırı (`cuzdan`) ve konsolsuz masaüstü (`walleteria`). Gerekçe: ADR 0027.

```mermaid
flowchart LR
    subgraph CLI["cuzdan-cli paketi"]
        MAIN["cuzdan (main.rs)<br/>konsol"]
        WAL["walleteria (bin/walleteria.rs)<br/>release: windows_subsystem"]
        LIB["lib: paths · setup · desktop<br/>GuiArgs, run_gui"]
        BUILD["build.rs + walleteria.rc<br/>(embed-resource: .exe ikonu)"]
    end
    subgraph GUI["cuzdan-gui"]
        SET["settings<br/>arayuz.toml (toml_edit)"]
        CMD["commands<br/>Command, search, SHORTCUTS"]
        ST["State: theme, system_dark, commands"]
        APP["app: system::theme_changes,<br/>event::listen_with (Esc)"]
        VIEW["view: stack[pencere, palet]<br/>view::settings"]
    end
    MAIN -->|"gui"| LIB
    WAL --> LIB
    LIB -->|"GuiConfig"| APP
    APP --> ST
    ST --> CMD
    ST -->|"Effect::SaveTheme"| SET
    ST --> VIEW
    WAL -.->|"açılış hatası"| DLG["rfd::MessageDialog"]
```

| Modül | Sorumluluk | iced'i bilir mi? |
|---|---|---|
| `cuzdan-gui::settings` | tema seçimi, `arayuz.toml` okuma/yazma, Ayarlar'daki dosya listesi | hayır |
| `cuzdan-gui::files` | güvenli dosya değiştirme (M18a'dan), klasörü dosya yöneticisinde açmak | hayır |
| `cuzdan-gui::commands` | komutlar, arama, paletin durum makinesi, kısayol listesi | hayır |
| `view::commands`, `view::settings` | palet katmanı, Ayarlar ekranı | evet |
| `cuzdan-cli::desktop` / `setup` / `paths` | iki ikilinin ortak açılış kodu | hayır |

- `GuiConfig` yeni alanlar: `database_path`, `formats_path`, `settings`, `settings_path`,
  `telegram_configured` (yalnızca "var mı", değer değil).
- `icon::ico`: SVG'den `.ico` (BMP görüntülü); `--example ikon` dosyaya yazar.
- Yer tutucu ekran (`placeholder`, `Screen::planned_stage`) kalktı: her ekran yapıldı.

### Görünen ad

Kullanıcıya görünen ad **Walleteria** (`app::APP_NAME`); kod adı `cuzdan` (crate'ler, komut, ortam
değişkenleri, veri yolları) değişmedi. Gerekçe: ADR 0021.
