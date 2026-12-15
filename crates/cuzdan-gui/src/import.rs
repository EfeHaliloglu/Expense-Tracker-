//! İçe aktarma akışı (M17): dosyayı okuyup önizleme üretmek, onaylanınca kaydetmek ve ekranın
//! durum makinesi.
//!
//! İki yarısı var. Birincisi depoya dokunan ama iced'i bilmeyen işler: `read_statement`,
//! `prepare` ve `commit` (arka planda `app` çalıştırır). İkincisi ekranın saf durumu:
//! `ImportState` ve `update`. Okuma hiçbir şey YAZMAZ; veritabanı yalnızca `commit` ile, kullanıcı
//! "Kaydet" deyince değişir (iki aşamalı onay, ADR 0025).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cuzdan_core::currency::{Currency, convert_statement};
use cuzdan_core::error::{CurrencyError, RepositoryError};
use cuzdan_core::repository::{RateStore, SaveSummary, TransactionRepository};
use cuzdan_core::rules::RuleSet;
use cuzdan_core::transaction::Transaction;
use cuzdan_import::error::RowError;
use cuzdan_import::parser::{Confidence, StatementInput, StatementParser};
use cuzdan_import::registry::{DetectError, FormatRegistry};

/// Okunacak en büyük dosya (10 MiB). Bir yıllık ekstre bile bunun yüzde birini geçmez; sınır,
/// yanlışlıkla bırakılan bir video ya da yedek dosyasının belleğe okunmasını engeller.
pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

/// Kaç işlem kaydı "son içe aktarmalar" listesinde tutulur.
pub const RECENT_LIMIT: usize = 5;

/// Okuma isteği: hangi dosya, hangi biçimle (`None`: içeriğe bakıp otomatik seç).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRequest {
    /// Dosyanın yolu.
    pub path: PathBuf,
    /// Kullanıcının seçtiği biçim adı.
    pub format: Option<String>,
}

impl ImportRequest {
    /// Yeni dosya: biçim otomatik seçilecek.
    pub fn detect(path: PathBuf) -> ImportRequest {
        ImportRequest { path, format: None }
    }

    /// Yalnızca dosya adı (`ekstre.csv`): ekranda tam yol gösterilmez (dar alan, kullanıcı adı).
    pub fn file_name(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }
}

/// Okuma başarısız olunca kullanıcının yapabileceği şey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remedy {
    /// Ekranın sunabileceği bir çözüm yok (dosya okunamadı, çok büyük…).
    None,
    /// Biçimi listeden elle seçmek.
    ChooseFormat,
    /// Kurları güncelleyip yeniden denemek.
    UpdateRates,
}

// [TASARIM] Hata TİPLERİ (`ImportError`, `DetectError`, `CurrencyError`…) burada bir metne ve bir
// "çözüm"e indirgenir. Sebep: sonuç arka plandan bir MESAJ içinde gelir ve mesajlar `Clone`
// olmalı (`ImportError` `csv::Error` taşıdığı için değil). Ekranın hatadan tek ihtiyacı da zaten
// gösterilecek cümle ve hangi düğmenin sunulacağı. Ayrıntı günlüğe yazılır (`tracing`).
/// Kullanıcıya gösterilecek okuma hatası.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// Türkçe açıklama.
    pub message: String,
    /// Önerilen çözüm.
    pub remedy: Remedy,
}

impl Failure {
    fn new(message: impl Into<String>, remedy: Remedy) -> Failure {
        Failure {
            message: message.into(),
            remedy,
        }
    }
}

/// Okunmuş ama henüz kaydedilmemiş bir ekstre.
///
/// `transactions` kayıtta `save_many`'ye OLDUĞU GİBİ gider: önizlemede görülen kategoriler ve
/// "zaten kayıtlı" işaretleri kaydın kendisiyle aynı veriden gelir (M16a'daki "önizleme = kayıt").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPreview {
    /// Hangi istekle okundu (biçim değiştirmek aynı dosyayı yeniden okur).
    pub request: ImportRequest,
    /// Dosya boyutu (bayt).
    pub size: u64,
    /// Kullanılan biçimin adı.
    pub format: String,
    /// Biçimin özeti (kodlama, ayırıcı, tutar düzeni…).
    pub format_detail: String,
    /// Biçim otomatik mi seçildi?
    pub detected: bool,
    /// Ekstrenin para birimi (TL dışıysa tutarlar işlem günü kuruyla çevrildi).
    pub currency: Currency,
    /// Okunan bütün işlemler, kurallar uygulanmış hâlde, dosyadaki sırayla.
    pub transactions: Vec<Transaction>,
    /// `transactions` ile aynı sırada: parmak izi depoda zaten var mı?
    pub already_saved: Vec<bool>,
    /// Okunamayan satırlar.
    pub errors: Vec<RowError>,
}

/// Önizlemenin özet şeridi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PreviewCounts {
    /// Kaydedilecek (yeni) işlem.
    pub new: usize,
    /// Parmak izi aynı olduğu için atlanacak işlem.
    pub already_saved: usize,
    /// Okunamayan satır.
    pub errors: usize,
    /// Yeni işlemlerden kuralların kategori veremedikleri.
    pub uncategorized: usize,
}

impl ImportPreview {
    /// Özet şeridinin sayıları.
    pub fn counts(&self) -> PreviewCounts {
        let mut counts = PreviewCounts {
            errors: self.errors.len(),
            ..PreviewCounts::default()
        };
        for (transaction, saved) in self.rows() {
            if saved {
                counts.already_saved += 1;
            } else {
                counts.new += 1;
                if transaction.category.is_none() {
                    counts.uncategorized += 1;
                }
            }
        }
        counts
    }

    /// İşlemler ve "zaten kayıtlı" işaretleri, dosyadaki sırayla.
    pub fn rows(&self) -> impl Iterator<Item = (&Transaction, bool)> {
        // [OGREN] `zip` iki yineleyiciyi eş adımlı yürütür ve kısa olan bitince durur. İki vektör
        // `prepare`'de aynı listeden üretildiği için boyları eşittir; `copied` `&bool`'u `bool`
        // yapar (bkz. `Copy`, M01).
        self.transactions
            .iter()
            .zip(self.already_saved.iter().copied())
    }
}

/// Dosyayı okur: önce boyutuna bakar, sınırı aşıyorsa içeriği hiç okumaz.
pub fn read_statement(path: &Path) -> Result<Vec<u8>, Failure> {
    let unreadable = |error: std::io::Error| {
        tracing::warn!(%error, "ekstre dosyası okunamadı");
        Failure::new(format!("Dosya okunamadı: {error}"), Remedy::None)
    };
    let metadata = std::fs::metadata(path).map_err(unreadable)?;
    if !metadata.is_file() {
        return Err(Failure::new(
            "Bu bir dosya değil (klasör bırakılmış olabilir).",
            Remedy::None,
        ));
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err(Failure::new(
            format!(
                "Dosya çok büyük ({}). En fazla {} boyutundaki ekstreler okunur.",
                file_size(metadata.len()),
                file_size(MAX_FILE_BYTES)
            ),
            Remedy::None,
        ));
    }
    std::fs::read(path).map_err(unreadable)
}

// [OGREN] Trait sınırı İKİ trait: `R: TransactionRepository + RateStore`. Fonksiyon hem işlemleri
// (`already_saved`) hem kurları (`load_rates`) okur; ikisi ayrı port olduğu için (bkz. core
// `RateStore`'daki [TASARIM]) ikisini birden isteriz. SQLite deposu ve bellek deposu ikisini de
// uygular. `&R`: önizleme depoyu yalnızca OKUR; imza bunu derleyiciye de söyler, yanlışlıkla
// `save_many` çağıramayız (o `&mut self` ister).
/// Okunan baytlardan önizleme üretir: biçimi seçer, ayrıştırır, gerekirse TL'ye çevirir, kuralları
/// uygular ve hangi işlemlerin zaten kayıtlı olduğunu sorar. Depoyu DEĞİŞTİRMEZ.
pub fn prepare<R>(
    repo: &R,
    registry: &FormatRegistry,
    rules: &RuleSet,
    request: &ImportRequest,
    bytes: &[u8],
) -> Result<ImportPreview, Failure>
where
    R: TransactionRepository + RateStore,
{
    let file_name = request.file_name();
    let input = StatementInput {
        file_name: &file_name,
        bytes,
    };
    let (parser, detected): (&dyn StatementParser, bool) = match &request.format {
        Some(name) => {
            let parser = registry
                .by_name(name)
                .map_err(|error| Failure::new(error.to_string(), Remedy::ChooseFormat))?;
            (parser, false)
        }
        None => (registry.detect(&input).map_err(detect_failure)?, true),
    };

    let report = parser.parse(&input).map_err(|error| {
        Failure::new(
            format!("Dosya “{}” biçimiyle okunamadı: {error}.", parser.name()),
            Remedy::ChooseFormat,
        )
    })?;
    let mut transactions = report.transactions;

    let currency = parser.currency();
    if currency != Currency::Try {
        let rates = repo.load_rates().map_err(storage_failure)?;
        transactions =
            convert_statement(transactions, currency, &rates).map_err(currency_failure)?;
    }
    rules.categorize_all(&mut transactions);
    let already_saved = repo.already_saved(&transactions).map_err(storage_failure)?;

    tracing::info!(
        format = parser.name(),
        transactions = transactions.len(),
        row_errors = report.errors.len(),
        "ekstre önizlendi"
    );
    Ok(ImportPreview {
        request: request.clone(),
        size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        format: parser.name().to_string(),
        format_detail: parser.describe(),
        detected,
        currency,
        transactions,
        already_saved,
        errors: report.errors,
    })
}

/// Önizlenen ekstreyi kaydeder.
pub fn commit<R: TransactionRepository>(
    repo: &mut R,
    preview: &ImportPreview,
) -> Result<SaveSummary, RepositoryError> {
    // [DIKKAT] YALNIZCA yeni işlemleri değil, HEPSİNİ veriyoruz. Parmak izi, aynı ekstrede aynı
    // (tarih, açıklama, tutar) üçlüsünün KAÇINCI tekrarı olduğunu da içerir (ADR 0009). İki
    // kahveden birincisi zaten kayıtlıysa ve yalnızca ikincisini verseydik, o tek başına "birinci
    // tekrar" sayılır, birincinin parmak izini alır ve "zaten kayıtlı" diye ATLANIRDI. Kayıtlı
    // olanları atlamak zaten `save_many`'nin işi (`already_saved` testinde bu durum var).
    repo.save_many(&preview.transactions)
}

fn detect_failure(error: DetectError) -> Failure {
    let message = match error {
        DetectError::NoMatch { closest } => {
            let mut message =
                String::from("Biçim tanınamadı: hiçbir biçimin bütün sütunları bu dosyada yok.");
            let hints: Vec<String> = closest
                .iter()
                .filter(|candidate| candidate.confidence != Confidence::NONE)
                .map(|candidate| {
                    format!(
                        "{} (eksik: {})",
                        candidate.name,
                        candidate.missing_columns.join(", ")
                    )
                })
                .collect();
            if !hints.is_empty() {
                message.push_str(&format!(" En yakını: {}.", hints.join("; ")));
            }
            message.push_str(" Biçimi listeden seçebilirsin.");
            message
        }
        DetectError::Ambiguous { names } => format!(
            "Birden çok biçim bu dosyaya uyuyor ({}). Hangisi olduğunu listeden seç.",
            names.join(", ")
        ),
    };
    Failure::new(message, Remedy::ChooseFormat)
}

fn currency_failure(error: CurrencyError) -> Failure {
    match error {
        CurrencyError::NoRate { currency, date } => Failure::new(
            format!(
                "{date} tarihli {currency} işlemi için kur yok (o güne en fazla 10 gün önceki bir \
                 kur gerekir). “Kurları güncelle” TCMB'nin bugünkü kurunu indirir; daha eski \
                 tarihler için kayıtlı kur yoksa ekstre TL'ye çevrilemez."
            ),
            Remedy::UpdateRates,
        ),
        other => Failure::new(
            format!("Tutarlar TL'ye çevrilemedi: {other}."),
            Remedy::None,
        ),
    }
}

fn storage_failure(error: RepositoryError) -> Failure {
    Failure::new(format!("Veritabanı okunamadı: {error}."), Remedy::None)
}

/// Dosya boyutu, Türkçe yazımla: `812 bayt`, `14,1 KiB`, `10,0 MiB`.
pub fn file_size(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * 1024;
    // Tamsayıyla bir ondalık: 14.540 bayt → 141 (onda bir KiB, aşağı yuvarlanır) → "14,1". `f64` gerekmez.
    let tenths = |unit: u64| {
        let value = bytes.saturating_mul(10) / unit;
        format!("{},{}", value / 10, value % 10)
    };
    match bytes {
        0..KIB => format!("{bytes} bayt"),
        KIB..MIB => format!("{} KiB", tenths(KIB)),
        _ => format!("{} MiB", tenths(MIB)),
    }
}

// --- Ekranın durumu ---------------------------------------------------------------------------

/// İçe aktar ekranının adımı.
// [OGREN] Durum makinesi yine bir enum (bkz. `state::Data`): "okunuyor" iken önizleme, "önizleme"
// iken sonuç yoktur. Her hâl yalnızca kendi verisini taşır; `Saving` önizlemeyi taşır ki kayıt
// başarısız olursa kullanıcı aynı önizlemeye geri dönsün.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Stage {
    /// Adım 1: dosya bekleniyor.
    #[default]
    Choose,
    /// Dosya arka planda okunuyor.
    Reading(ImportRequest),
    /// Okuma başarısız: hata ve önerilen çözüm (dosya seçme alanı da görünür).
    Failed {
        /// Başarısız istek (biçim seçilince ya da kur gelince aynı dosya yeniden okunur).
        request: ImportRequest,
        /// Hata.
        failure: Failure,
    },
    /// Adım 2: önizleme, onay bekleniyor.
    Preview(Arc<ImportPreview>),
    /// Onaylandı, arka planda yazılıyor.
    Saving(Arc<ImportPreview>),
    /// Adım 3: bitti.
    Done(Finished),
}

/// Biten bir içe aktarmanın özeti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// Dosya adı.
    pub file_name: String,
    /// Kaç işlem eklendi, kaçı zaten vardı.
    pub saved: SaveSummary,
    /// Okunamayan satır sayısı.
    pub errors: usize,
    /// Eklenenlerden kategorisiz kalanlar (önizlemedeki sayı).
    pub uncategorized: usize,
}

/// İçe aktar ekranının durumu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportState {
    /// Hangi adımdayız.
    pub stage: Stage,
    /// Pencerenin üstünde sürüklenen bir dosya var mı? (Bırakma alanı vurgulanır.)
    pub hovering: bool,
    /// Bu oturumda biten içe aktarmalar, en yenisi başta.
    pub recent: Vec<Finished>,
}

/// İçe aktar ekranının mesajları.
#[derive(Debug, Clone)]
pub enum ImportMessage {
    /// "Dosya seç…" ya da `Ctrl+O`: işletim sisteminin dosya seçicisini aç.
    PickFile,
    /// Dosya seçici kapandı (`None`: vazgeçildi).
    Picked(Option<PathBuf>),
    /// Pencerenin üstüne bir dosya sürüklendi.
    Hovered,
    /// Sürüklenen dosya pencereden çıktı.
    HoverLeft,
    /// Pencereye bir dosya bırakıldı.
    Dropped(PathBuf),
    /// Arka plandaki okuma bitti: hangi istek ve sonucu.
    Prepared(ImportRequest, Result<Arc<ImportPreview>, Failure>),
    /// Biçim listeden elle seçildi.
    ChooseFormat(String),
    /// "N işlemi kaydet" (`Enter`).
    Confirm,
    /// "Vazgeç" (`Esc`): önizleme atılır, veritabanı değişmez.
    Cancel,
    /// Arka plandaki kayıt bitti.
    Saved(Result<SaveSummary, String>),
    /// "Başka dosya": baştan başla.
    Again,
}

/// `update`'in çağırana (`State`) bildirdiği sonuç.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Başka bir şey gerekmiyor.
    Nothing,
    /// Dosya seçiciyi aç.
    PickFile,
    /// Bu dosyayı arka planda oku.
    Prepare(ImportRequest),
    /// Bu önizlemeyi kaydet.
    Save(Arc<ImportPreview>),
    /// Kayıt bitti (veri yeniden yüklenmeli).
    Finished,
    /// Kayıt başarısız (önizlemeye dönüldü).
    SaveFailed(String),
}

/// Bir mesajı işler. Saf fonksiyon: dosya okumaz, depoya dokunmaz.
pub fn update(state: &mut ImportState, message: ImportMessage) -> Outcome {
    match message {
        ImportMessage::PickFile => {
            if matches!(state.stage, Stage::Saving(_)) {
                return Outcome::Nothing;
            }
            Outcome::PickFile
        }
        ImportMessage::Picked(None) => Outcome::Nothing,
        ImportMessage::Picked(Some(path)) | ImportMessage::Dropped(path) => {
            state.hovering = false;
            start(state, ImportRequest::detect(path))
        }
        ImportMessage::Hovered => {
            state.hovering = true;
            Outcome::Nothing
        }
        ImportMessage::HoverLeft => {
            state.hovering = false;
            Outcome::Nothing
        }
        ImportMessage::Prepared(request, result) => {
            // [DIKKAT] YARIŞ DURUMU (race condition). Okuma arka planda sürerken kullanıcı
            // vazgeçip başka bir dosya bırakabilir; eski okumanın sonucu yine de gelir. Sonuç
            // yalnızca ŞU AN beklenen istekle aynıysa kabul edilir, yoksa sessizce atılır.
            let expected = matches!(&state.stage, Stage::Reading(current) if *current == request);
            if !expected {
                return Outcome::Nothing;
            }
            state.stage = match result {
                Ok(preview) => Stage::Preview(preview),
                Err(failure) => Stage::Failed { request, failure },
            };
            Outcome::Nothing
        }
        ImportMessage::ChooseFormat(name) => {
            let path = match &state.stage {
                Stage::Failed { request, .. } => request.path.clone(),
                Stage::Preview(preview) => preview.request.path.clone(),
                _ => return Outcome::Nothing,
            };
            start(
                state,
                ImportRequest {
                    path,
                    format: Some(name),
                },
            )
        }
        ImportMessage::Confirm => {
            let Stage::Preview(preview) = &state.stage else {
                return Outcome::Nothing;
            };
            if preview.counts().new == 0 {
                return Outcome::Nothing;
            }
            // [OGREN] Önce `Arc`'ı kopyala, SONRA `state.stage`'e yaz. `preview` `state.stage`'in
            // içine bakan bir ödünç; `Arc::clone` sayacı artırıp sahipli bir kopya verir ve ödünç
            // orada biter (NLL). Sıra ters olsaydı E0506 ("assign to borrowed") çıkardı.
            let preview = Arc::clone(preview);
            state.stage = Stage::Saving(Arc::clone(&preview));
            Outcome::Save(preview)
        }
        ImportMessage::Cancel => match state.stage {
            Stage::Reading(_) | Stage::Failed { .. } | Stage::Preview(_) => {
                state.stage = Stage::Choose;
                Outcome::Nothing
            }
            Stage::Choose | Stage::Saving(_) | Stage::Done(_) => Outcome::Nothing,
        },
        ImportMessage::Saved(result) => {
            let Stage::Saving(preview) = &state.stage else {
                return Outcome::Nothing;
            };
            match result {
                Ok(saved) => {
                    let counts = preview.counts();
                    let finished = Finished {
                        file_name: preview.request.file_name(),
                        saved,
                        errors: counts.errors,
                        uncategorized: counts.uncategorized,
                    };
                    state.recent.insert(0, finished.clone());
                    state.recent.truncate(RECENT_LIMIT);
                    state.stage = Stage::Done(finished);
                    Outcome::Finished
                }
                Err(error) => {
                    state.stage = Stage::Preview(Arc::clone(preview));
                    Outcome::SaveFailed(error)
                }
            }
        }
        ImportMessage::Again => {
            if matches!(state.stage, Stage::Done(_)) {
                state.stage = Stage::Choose;
            }
            Outcome::Nothing
        }
    }
}

/// Kurlar güncellendi: okuma kur yokluğundan başarısız olduysa aynı dosyayı yeniden okur.
pub fn retry_after_rates(state: &mut ImportState) -> Outcome {
    match &state.stage {
        Stage::Failed { request, failure } if failure.remedy == Remedy::UpdateRates => {
            let request = request.clone();
            start(state, request)
        }
        _ => Outcome::Nothing,
    }
}

/// Bir okuma başlatır (kayıt sürerken başlatmaz: yarım kalan kaydın sonucu kaybolurdu).
fn start(state: &mut ImportState, request: ImportRequest) -> Outcome {
    if matches!(state.stage, Stage::Saving(_)) {
        return Outcome::Nothing;
    }
    state.stage = Stage::Reading(request.clone());
    Outcome::Prepare(request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use cuzdan_core::currency::{DailyRate, Rate};
    use cuzdan_core::money::Money;
    use cuzdan_core::repository::InMemoryRepository;
    use cuzdan_import::format::FormatFile;

    fn registry() -> FormatRegistry {
        let text = include_str!("../../../config/bicimler.toml");
        FormatRegistry::from_format_file(FormatFile::from_toml_str(text).unwrap()).unwrap()
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures")
            .join(name)
    }

    fn rules() -> RuleSet {
        RuleSet::from_toml_str(
            r#"
            [[kural]]
            kategori = "Market"
            iceren = ["bim"]
            "#,
        )
        .unwrap()
    }

    fn preview_of(repo: &InMemoryRepository, request: &ImportRequest) -> ImportPreview {
        let bytes = read_statement(&request.path).unwrap();
        prepare(repo, &registry(), &rules(), request, &bytes).unwrap()
    }

    #[test]
    fn preview_detects_the_format_categorizes_and_keeps_row_errors() {
        let repo = InMemoryRepository::new();
        let preview = preview_of(
            &repo,
            &ImportRequest::detect(fixture("ornek_tek_tutar.csv")),
        );

        assert_eq!(preview.format, "ornek-tek-tutar");
        assert!(preview.detected);
        assert_eq!(preview.request.file_name(), "ornek_tek_tutar.csv");
        // BİM kuralla kategori aldı; bozuk tutarlı satır hatalara düştü.
        assert_eq!(
            preview.transactions[0]
                .category
                .as_ref()
                .map(|c| c.name().to_string()),
            Some("Market".to_string())
        );
        let counts = preview.counts();
        assert_eq!(counts.new, preview.transactions.len());
        assert_eq!(counts.already_saved, 0);
        assert!(counts.errors >= 1);
        assert_eq!(counts.uncategorized, counts.new - 1);
    }

    #[test]
    fn preparing_and_cancelling_leaves_the_repository_unchanged() {
        // Kabul kriteri: önizlemede iptal edilirse veritabanı değişmiyor.
        let repo = InMemoryRepository::new();
        let request = ImportRequest::detect(fixture("ornek_tek_tutar.csv"));
        let preview = preview_of(&repo, &request);

        let mut state = ImportState::default();
        assert_eq!(
            update(&mut state, ImportMessage::Dropped(request.path.clone())),
            Outcome::Prepare(request.clone())
        );
        update(
            &mut state,
            ImportMessage::Prepared(request, Ok(Arc::new(preview))),
        );
        assert!(matches!(state.stage, Stage::Preview(_)));
        assert_eq!(update(&mut state, ImportMessage::Cancel), Outcome::Nothing);

        assert_eq!(state.stage, Stage::Choose);
        assert!(repo.find_all().unwrap().is_empty());
    }

    #[test]
    fn the_previewed_count_is_what_gets_saved_including_repeated_rows() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
        let coffee = || Transaction::new(0, date, "KAHVE".into(), Money::from_kurus(-5000), None);
        let mut repo = InMemoryRepository::new();
        repo.save_many(&[coffee()]).unwrap();

        // Aynı ekstrede iki kahve: biri zaten kayıtlı, ikincisi yeni.
        let transactions = vec![coffee(), coffee()];
        let preview = ImportPreview {
            request: ImportRequest::detect(PathBuf::from("ekstre.csv")),
            size: 0,
            format: String::new(),
            format_detail: String::new(),
            detected: true,
            currency: Currency::Try,
            already_saved: repo.already_saved(&transactions).unwrap(),
            transactions,
            errors: Vec::new(),
        };
        assert_eq!(preview.counts().new, 1);

        let saved = commit(&mut repo, &preview).unwrap();
        assert_eq!((saved.inserted, saved.skipped), (1, 1));
        assert_eq!(repo.find_all().unwrap().len(), 2);
    }

    #[test]
    fn importing_the_same_file_again_previews_everything_as_saved() {
        let mut repo = InMemoryRepository::new();
        let request = ImportRequest::detect(fixture("ornek_tek_tutar.csv"));
        let first = preview_of(&repo, &request);
        let saved = commit(&mut repo, &first).unwrap();
        assert_eq!(saved.inserted, first.counts().new);

        let second = preview_of(&repo, &request);
        assert_eq!(second.counts().new, 0);
        assert_eq!(second.counts().already_saved, saved.inserted);
    }

    #[test]
    fn foreign_currency_without_rates_asks_for_a_rate_update() {
        let mut repo = InMemoryRepository::new();
        let request = ImportRequest::detect(fixture("ornek_usd.csv"));
        let bytes = read_statement(&request.path).unwrap();

        let failure = prepare(&repo, &registry(), &rules(), &request, &bytes).unwrap_err();
        assert_eq!(failure.remedy, Remedy::UpdateRates);
        assert!(failure.message.contains("USD"), "{}", failure.message);

        // Kur gelince aynı istek başarılı olur ve tutarlar TL'dir.
        let day = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        let rate: Rate = "30".parse().unwrap();
        repo.save_rates(&[DailyRate::new(day, Currency::Usd, rate).unwrap()])
            .unwrap();
        let preview = prepare(&repo, &registry(), &rules(), &request, &bytes).unwrap();
        assert_eq!(preview.currency, Currency::Usd);
        assert_eq!(preview.transactions[0].amount.kurus(), -37_500);
    }

    #[test]
    fn unknown_files_ask_for_a_format_and_a_chosen_format_is_used() {
        let repo = InMemoryRepository::new();
        let request = ImportRequest::detect(PathBuf::from("rastgele.csv"));
        let failure =
            prepare(&repo, &registry(), &rules(), &request, b"a,b,c\n1,2,3\n").unwrap_err();
        assert_eq!(failure.remedy, Remedy::ChooseFormat);
        assert!(failure.message.starts_with("Biçim tanınamadı"));

        let chosen = ImportRequest {
            path: fixture("ornek_tek_tutar.csv"),
            format: Some("ornek-tek-tutar".to_string()),
        };
        let preview = preview_of(&repo, &chosen);
        assert!(!preview.detected);
    }

    #[test]
    fn too_large_and_missing_files_are_refused_before_reading() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("buyuk.csv");
        let file = std::fs::File::create(&big).unwrap();
        // `set_len` diske gerçekten 10 MiB yazmadan dosyayı büyütür (seyrek dosya).
        file.set_len(MAX_FILE_BYTES + 1).unwrap();

        let failure = read_statement(&big).unwrap_err();
        assert!(failure.message.starts_with("Dosya çok büyük (10,0 MiB)"));
        assert!(read_statement(&dir.path().join("yok.csv")).is_err());
        assert!(read_statement(dir.path()).is_err());
    }

    #[test]
    fn file_sizes_are_written_the_turkish_way() {
        assert_eq!(file_size(812), "812 bayt");
        assert_eq!(file_size(14_540), "14,1 KiB");
        assert_eq!(file_size(MAX_FILE_BYTES), "10,0 MiB");
    }

    fn previewing(state: &mut ImportState) -> ImportRequest {
        let request = ImportRequest::detect(fixture("ornek_tek_tutar.csv"));
        let preview = preview_of(&InMemoryRepository::new(), &request);
        update(state, ImportMessage::Dropped(request.path.clone()));
        update(
            state,
            ImportMessage::Prepared(request.clone(), Ok(Arc::new(preview))),
        );
        request
    }

    #[test]
    fn a_late_result_of_an_abandoned_read_is_ignored() {
        let mut state = ImportState::default();
        let first = ImportRequest::detect(PathBuf::from("eski.csv"));
        update(&mut state, ImportMessage::Dropped(first.path.clone()));
        update(&mut state, ImportMessage::Cancel);
        let second = ImportRequest::detect(PathBuf::from("yeni.csv"));
        update(&mut state, ImportMessage::Dropped(second.path.clone()));

        let failure = Failure::new("eski", Remedy::None);
        update(&mut state, ImportMessage::Prepared(first, Err(failure)));
        assert_eq!(state.stage, Stage::Reading(second));
    }

    #[test]
    fn confirm_saves_the_shown_preview_and_finishing_records_it() {
        let mut state = ImportState::default();
        previewing(&mut state);
        let Stage::Preview(shown) = state.stage.clone() else {
            panic!("önizleme bekleniyordu");
        };

        assert_eq!(
            update(&mut state, ImportMessage::Confirm),
            Outcome::Save(Arc::clone(&shown))
        );
        // Kayıt sürerken yeni dosya ve vazgeç yok sayılır.
        assert_eq!(
            update(&mut state, ImportMessage::Dropped(PathBuf::from("x.csv"))),
            Outcome::Nothing
        );
        assert_eq!(update(&mut state, ImportMessage::Cancel), Outcome::Nothing);

        let saved = SaveSummary {
            inserted: 3,
            skipped: 0,
        };
        assert_eq!(
            update(&mut state, ImportMessage::Saved(Ok(saved))),
            Outcome::Finished
        );
        let Stage::Done(finished) = &state.stage else {
            panic!("bitti adımı bekleniyordu");
        };
        assert_eq!(finished.saved, saved);
        assert_eq!(state.recent.len(), 1);

        update(&mut state, ImportMessage::Again);
        assert_eq!(state.stage, Stage::Choose);
    }

    #[test]
    fn a_failed_save_returns_to_the_same_preview() {
        let mut state = ImportState::default();
        previewing(&mut state);
        let before = state.stage.clone();
        update(&mut state, ImportMessage::Confirm);

        let outcome = update(&mut state, ImportMessage::Saved(Err("disk dolu".into())));
        assert_eq!(outcome, Outcome::SaveFailed("disk dolu".into()));
        assert_eq!(state.stage, before);
    }

    #[test]
    fn choosing_a_format_rereads_the_same_file() {
        let mut state = ImportState::default();
        let request = previewing(&mut state);
        let outcome = update(&mut state, ImportMessage::ChooseFormat("ornek-usd".into()));
        assert_eq!(
            outcome,
            Outcome::Prepare(ImportRequest {
                path: request.path,
                format: Some("ornek-usd".into()),
            })
        );
    }

    #[test]
    fn rates_arriving_retry_only_a_read_that_waited_for_them() {
        let mut state = ImportState::default();
        let request = ImportRequest::detect(PathBuf::from("usd.csv"));
        update(&mut state, ImportMessage::Dropped(request.path.clone()));
        let failure = Failure::new("kur yok", Remedy::UpdateRates);
        update(
            &mut state,
            ImportMessage::Prepared(request.clone(), Err(failure)),
        );

        assert_eq!(
            retry_after_rates(&mut state),
            Outcome::Prepare(request.clone())
        );
        // Artık okunuyor: ikinci kur sonucu bir şey başlatmaz.
        assert_eq!(retry_after_rates(&mut state), Outcome::Nothing);
    }

    #[test]
    fn a_preview_with_nothing_new_cannot_be_confirmed() {
        let mut repo = InMemoryRepository::new();
        let request = ImportRequest::detect(fixture("ornek_tek_tutar.csv"));
        let first = preview_of(&repo, &request);
        commit(&mut repo, &first).unwrap();
        let again = preview_of(&repo, &request);

        let mut state = ImportState {
            stage: Stage::Preview(Arc::new(again)),
            ..ImportState::default()
        };
        assert_eq!(update(&mut state, ImportMessage::Confirm), Outcome::Nothing);
    }
}
