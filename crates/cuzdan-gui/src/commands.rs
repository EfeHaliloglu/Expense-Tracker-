//! Komut paleti (`Ctrl+K`) ve klavye kısayolları listesi (M18b).
//!
//! Komut paleti, uygulamanın her eylemini adıyla aranabilir kılar: fareyle bir düğmeye ulaşamayan
//! (iced 0.14'te düğmeler klavye odağı almaz) biri de her şeyi klavyeden yapabilir. Komutlar
//! yalnızca bir `Message` üretir; ne yapılacağına yine `State::update` karar verir. Buradaki her
//! şey saf; çizim `view::commands`'ta.

use cuzdan_core::normalize::normalize;

use crate::settings::ThemeChoice;
use crate::state::{Message, Screen};

/// Paletteki bir komut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Bir ekrana geç.
    Go(Screen),
    /// Önceki ay.
    PreviousMonth,
    /// Sonraki ay.
    NextMonth,
    /// Dosya seçiciyle ekstre içe aktar.
    ImportFile,
    /// TCMB kurlarını güncelle.
    UpdateRates,
    /// Bütçe ekranına geç ve limitleri düzenlemeye başla.
    EditLimits,
    /// Son adımı geri al.
    Undo,
    /// Temayı değiştir.
    Theme(ThemeChoice),
    /// Ayarlar ekranındaki kısayol listesine git.
    Shortcuts,
}

impl Command {
    /// Bütün komutlar, palette görünme sırasıyla (boş aramada da bu sıra).
    pub const ALL: [Command; 17] = [
        Command::Go(Screen::Summary),
        Command::Go(Screen::Transactions),
        Command::Go(Screen::Uncategorized),
        Command::Go(Screen::Budget),
        Command::Go(Screen::Import),
        Command::Go(Screen::Rules),
        Command::Go(Screen::Settings),
        Command::ImportFile,
        Command::EditLimits,
        Command::UpdateRates,
        Command::PreviousMonth,
        Command::NextMonth,
        Command::Undo,
        Command::Theme(ThemeChoice::Light),
        Command::Theme(ThemeChoice::Dark),
        Command::Theme(ThemeChoice::System),
        Command::Shortcuts,
    ];

    /// Palette görünen ad. Arama bu metinde yapılır.
    pub fn label(self) -> String {
        match self {
            Command::Go(screen) => format!("Ekran: {}", screen.title()),
            Command::PreviousMonth => "Önceki ay".to_string(),
            Command::NextMonth => "Sonraki ay".to_string(),
            Command::ImportFile => "Ekstre içe aktar…".to_string(),
            Command::UpdateRates => "Kurları güncelle".to_string(),
            Command::EditLimits => "Bütçe limitlerini düzenle".to_string(),
            Command::Undo => "Geri al".to_string(),
            Command::Theme(choice) => format!("Tema: {}", choice.label().to_lowercase()),
            Command::Shortcuts => "Klavye kısayolları".to_string(),
        }
    }

    /// Komutun kısayolu varsa (sağda gösterilir).
    pub fn shortcut(self) -> Option<&'static str> {
        match self {
            Command::Go(screen) => Some(match screen {
                Screen::Summary => "1",
                Screen::Transactions => "2",
                Screen::Uncategorized => "3",
                Screen::Budget => "4",
                Screen::Import => "5",
                Screen::Rules => "6",
                Screen::Settings => "7",
            }),
            Command::PreviousMonth => Some("←"),
            Command::NextMonth => Some("→"),
            Command::ImportFile => Some("Ctrl+O"),
            Command::EditLimits => Some("E"),
            Command::Undo => Some("Ctrl+Z"),
            Command::Shortcuts => Some("?"),
            Command::UpdateRates | Command::Theme(_) => None,
        }
    }

    /// Komutun ürettiği mesaj. `EditLimits` iki adımdır (ekran + düzenleme); onu `State` çözer.
    pub fn message(self) -> Message {
        match self {
            Command::Go(screen) => Message::Navigate(screen),
            Command::PreviousMonth => Message::PreviousMonth,
            Command::NextMonth => Message::NextMonth,
            Command::ImportFile => Message::Import(crate::import::ImportMessage::PickFile),
            Command::UpdateRates => Message::UpdateRates,
            Command::EditLimits => Message::StartEditing,
            Command::Undo => Message::Undo,
            Command::Theme(choice) => Message::ChooseTheme(choice),
            Command::Shortcuts => Message::Navigate(Screen::Settings),
        }
    }
}

/// `query`'ye uyan komutlar, `Command::ALL` sırasıyla.
///
/// Sorgudaki HER sözcük adın içinde geçmeli; büyük/küçük harf ve Türkçe harfler fark etmez
/// (`normalize`, M03): "butce" de "BÜTÇE" de "Ekran: Bütçe"yi bulur.
///
/// ```
/// use cuzdan_gui::commands::{Command, search};
/// use cuzdan_gui::state::Screen;
///
/// assert_eq!(search("butce lim"), vec![Command::EditLimits]);
/// assert!(search("").contains(&Command::Go(Screen::Settings)));
/// ```
pub fn search(query: &str) -> Vec<Command> {
    let words: Vec<String> = normalize(query)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    Command::ALL
        .into_iter()
        .filter(|command| {
            let label = normalize(&command.label());
            words.iter().all(|word| label.contains(word.as_str()))
        })
        .collect()
}

/// Açık komut paletinin durumu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandPalette {
    /// Arama kutusundaki metin.
    pub query: String,
    /// Uyan komutlar arasında seçili olanın sırası.
    pub selected: usize,
}

impl CommandPalette {
    /// Şu anki aramaya uyan komutlar.
    pub fn matches(&self) -> Vec<Command> {
        search(&self.query)
    }
}

/// Komut paletinin mesajları.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandMessage {
    /// `Ctrl+K`: aç; açıksa kapat.
    Toggle,
    /// Kapat (`Esc`, dışarı tıklama).
    Close,
    /// Arama kutusu değişti.
    Query(String),
    /// Sonraki komutu seç (`↓`).
    Next,
    /// Önceki komutu seç (`↑`).
    Previous,
    /// Seçili komutu çalıştır (`Enter`).
    Submit,
    /// Bu sıradaki komutu çalıştır (tıklama).
    Run(usize),
}

/// Paletin bir mesajı işlemesinin sonucu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Bir şey yapma.
    Nothing,
    /// Palet yeni açıldı: arama kutusuna odaklan.
    Opened,
    /// Palet kapandı, bu komutu çalıştır.
    Run(Command),
}

/// Paletin durum makinesi. `palette`: `None` kapalı demek.
pub fn update(palette: &mut Option<CommandPalette>, message: CommandMessage) -> Outcome {
    match message {
        CommandMessage::Toggle => {
            if palette.take().is_some() {
                return Outcome::Nothing;
            }
            *palette = Some(CommandPalette::default());
            Outcome::Opened
        }
        CommandMessage::Close => {
            *palette = None;
            Outcome::Nothing
        }
        CommandMessage::Query(query) => {
            if let Some(open) = palette {
                open.query = query;
                // Liste değişti: seçim baştan başlar (eski sıra başka bir komutu gösterebilir).
                open.selected = 0;
            }
            Outcome::Nothing
        }
        CommandMessage::Next | CommandMessage::Previous => {
            if let Some(open) = palette {
                let count = open.matches().len();
                if count > 0 {
                    // Uçlarda karşı uca sarar: listede yukarı/aşağı dolaşmak tek tuşla bitsin.
                    open.selected = if message == CommandMessage::Next {
                        (open.selected + 1) % count
                    } else {
                        (open.selected + count - 1) % count
                    };
                }
            }
            Outcome::Nothing
        }
        CommandMessage::Submit => {
            let selected = palette.as_ref().map_or(0, |open| open.selected);
            run(palette, selected)
        }
        CommandMessage::Run(index) => run(palette, index),
    }
}

fn run(palette: &mut Option<CommandPalette>, index: usize) -> Outcome {
    // [OGREN] `Option::take`: içindekini dışarı alır, yerine `None` bırakır. "Paleti kapat ve
    // içindekiyle çalış" tek adımda; ayrıca `clone` gerekmez.
    let Some(open) = palette.take() else {
        return Outcome::Nothing;
    };
    match open.matches().get(index) {
        Some(&command) => Outcome::Run(command),
        // Hiçbir şey uymuyorsa (Enter boş listede) palet açık kalır: yazılan kaybolmasın.
        None => {
            *palette = Some(open);
            Outcome::Nothing
        }
    }
}

/// Kısayol listesinin bir bölümü (Ayarlar ekranı).
#[derive(Debug, Clone, Copy)]
pub struct ShortcutGroup {
    /// Bölüm başlığı.
    pub title: &'static str,
    /// (tuşlar, ne yapar) çiftleri.
    pub entries: &'static [(&'static str, &'static str)],
}

// [TASARIM] Liste elle yazılıyor, `map_key`'den türetilmiyor: tuş eşlemesi bir `match` ve
// açıklamalar ekrana göre değişiyor (`Enter` her ekranda başka bir iş). Tutarlılığı `app` modülündeki
// `every_listed_shortcut_is_mapped` testi denetler: buradaki tek tuşların hepsi bir mesaja çıkar.
/// Bütün kısayollar, bölüm bölüm.
pub const SHORTCUTS: [ShortcutGroup; 4] = [
    ShortcutGroup {
        title: "Her ekranda",
        entries: &[
            ("Ctrl+K", "Komut paleti: her eylemi adıyla ara"),
            (
                "1 – 7",
                "Ekran seç (Kategorisiz'de kategori seçer; Ctrl+1 – 7 her yerde ekran)",
            ),
            ("← →", "Önceki / sonraki ay"),
            ("Ctrl+O", "Ekstre içe aktar"),
            ("Ctrl+Z", "Son adımı geri al"),
            ("Tab  Shift+Tab", "Giriş kutuları arasında gez"),
            ("Esc", "Kutudan çık; açık paneli ya da düzenlemeyi kapat"),
            ("?", "Bu liste"),
        ],
    },
    ShortcutGroup {
        title: "İşlemler",
        entries: &[
            ("/", "Aramaya odaklan (Kurallar'da: deneme kutusu)"),
            ("j  k  ↓  ↑", "Sonraki / önceki satır"),
            ("Enter", "Ayrıntı panelini aç / kapa"),
        ],
    },
    ShortcutGroup {
        title: "Kategorisiz",
        entries: &[
            ("1 – 8", "Kategori seç"),
            ("9", "Yeni kategori"),
            ("S", "Bu işlemi atla"),
            ("Enter", "Kaydet"),
        ],
    },
    ShortcutGroup {
        title: "Bütçe ve İçe aktar",
        entries: &[
            ("E", "Limitleri düzenle"),
            ("Enter", "Limitleri kaydet / önizlenen ekstreyi kaydet"),
            ("Esc", "Vazgeç"),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_query_lists_every_command_once() {
        let all = search("");
        assert_eq!(all.len(), Command::ALL.len());
        assert_eq!(all[0], Command::Go(Screen::Summary));
    }

    #[test]
    fn every_word_must_match_ignoring_case_and_turkish_letters() {
        assert_eq!(search("TEMA KOYU"), vec![Command::Theme(ThemeChoice::Dark)]);
        assert_eq!(search("kisayol"), vec![Command::Shortcuts]);
        assert_eq!(search("ekran ice"), vec![Command::Go(Screen::Import)]);
        assert!(search("yok böyle").is_empty());
    }

    #[test]
    fn toggling_opens_and_closes_the_palette() {
        let mut palette = None;
        assert_eq!(
            update(&mut palette, CommandMessage::Toggle),
            Outcome::Opened
        );
        assert!(palette.is_some());
        assert_eq!(
            update(&mut palette, CommandMessage::Toggle),
            Outcome::Nothing
        );
        assert!(palette.is_none());
    }

    #[test]
    fn arrows_wrap_around_and_typing_resets_the_selection() {
        let mut palette = None;
        update(&mut palette, CommandMessage::Toggle);
        update(&mut palette, CommandMessage::Query("tema".into()));
        update(&mut palette, CommandMessage::Previous);
        assert_eq!(palette.as_ref().unwrap().selected, 2, "baştan sona sardı");
        update(&mut palette, CommandMessage::Next);
        assert_eq!(palette.as_ref().unwrap().selected, 0, "sondan başa sardı");
        update(&mut palette, CommandMessage::Next);
        update(&mut palette, CommandMessage::Query("tema s".into()));
        assert_eq!(palette.as_ref().unwrap().selected, 0);
    }

    #[test]
    fn submitting_closes_and_runs_the_selected_command() {
        let mut palette = None;
        update(&mut palette, CommandMessage::Toggle);
        update(&mut palette, CommandMessage::Query("ay".into()));
        update(&mut palette, CommandMessage::Next);
        let selected = search("ay")[1];
        assert_eq!(
            update(&mut palette, CommandMessage::Submit),
            Outcome::Run(selected)
        );
        assert!(palette.is_none());
    }

    #[test]
    fn submitting_with_nothing_matching_keeps_the_palette_and_its_text() {
        let mut palette = None;
        update(&mut palette, CommandMessage::Toggle);
        update(&mut palette, CommandMessage::Query("zzz".into()));
        assert_eq!(
            update(&mut palette, CommandMessage::Submit),
            Outcome::Nothing
        );
        assert_eq!(palette.unwrap().query, "zzz");
    }
}
