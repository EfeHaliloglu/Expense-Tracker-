//! Terminalin güvenli açılıp kapanması: ham mod, alternatif ekran ve panik kancası.
//!
//! TUI terminali "ham moda" alır (tuşlar satır beklemeden gelir, ekrana yansımaz) ve ayrı bir
//! "alternatif ekran"a geçer. Program nasıl biterse bitsin (normal çıkış, hata, PANİK) terminal
//! eski hâline dönmelidir; aksi hâlde kullanıcının kabuğu yazdıkları görünmez, imleç kayıp,
//! satırlar bozuk kalır. İki savunma var: `Drop` (normal ve hata çıkışları) ve panik kancası.

use std::io::{self, Stdout};
use std::panic;

use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

/// Gerçek terminale çizen ratatui terminali.
pub type Tui = Terminal<CrosstermBackend<Stdout>>;

/// Terminali eski hâline döndürür. Birden çok kez çağrılması zararsızdır (idempotent).
///
/// İki adım da denenir: biri başarısız olsa bile diğeri atlanmaz (ham modu kapatamasak da
/// alternatif ekrandan çıkmayı deneriz).
pub fn restore_terminal() -> io::Result<()> {
    let raw_mode = disable_raw_mode();
    let screen = execute!(io::stdout(), LeaveAlternateScreen, Show);
    raw_mode.and(screen)
}

// [OGREN] RAII (kaynak edinimi başlatmadır) ve `Drop`: `TerminalGuard` değeri yaşadığı sürece
// terminal "TUI modunda"dır; değer kapsam dışına çıkınca Rust `drop`'u OTOMATİK çağırır ve
// terminal geri yüklenir. Hata ile erken `return` ya da `?` olsa da, panik açılımı (unwinding)
// sırasında da çalışır. Elle `restore()` çağırmayı unutma ihtimali yoktur.
// [KIYAS] C#'ta `using (var tui = new TuiSession()) { ... }` ve `IDisposable` aynı işi görür; fark,
// Rust'ta `using`'i unutamazsın: değer bir değişkene bağlıysa `drop` zorunlu olarak çalışır.
/// Yaşadığı sürece terminali TUI modunda tutan nöbetçi; düşünce terminali geri yükler.
#[derive(Debug)]
pub struct TerminalGuard {
    // Dışarıdan `TerminalGuard {}` yazılamasın: nöbetçi yalnızca `enter` ile doğar.
    _private: (),
}

impl TerminalGuard {
    /// Ham modu ve alternatif ekranı açar. Dönen çift: çizim yüzeyi ve nöbetçi. Nöbetçiyi
    /// bir değişkende tut (`let (terminal, _guard) = ...`); `_` ile atarsan hemen düşer.
    pub fn enter() -> io::Result<(Tui, TerminalGuard)> {
        enable_raw_mode()?;
        // Nöbetçiyi bir sonraki hataya açık adımdan ÖNCE kuruyoruz: `execute!` başarısız olursa
        // `?` erken döner, nöbetçi düşer ve ham mod geri kapatılır.
        let guard = TerminalGuard { _private: () };
        execute!(io::stdout(), EnterAlternateScreen)?;

        let terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        Ok((terminal, guard))
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        // `drop` içinde `?` yok ve panik de atılmamalı; başarısızlığı yalnızca günlüğe yazarız.
        if let Err(error) = restore_terminal() {
            tracing::warn!(%error, "terminal geri yüklenemedi");
        }
    }
}

// [DIKKAT] Neden `Drop` yetmiyor? Panik olduğunda Rust mesajı ÖNCE basar, sonra açılıma
// (unwinding) başlayıp `Drop`'ları çalıştırır. Terminal hâlâ alternatif ekrandaysa mesaj
// görünmeden kaybolur. Kanca, mesaj basılmadan ÖNCE terminali geri yükler; böylece hem terminal
// sağlam kalır hem hata mesajı okunur. (`panic = "abort"` ile derlenirse `Drop` hiç çalışmaz,
// kanca yine çalışır: ikisi birbirinin yedeğidir.)
/// Panik olunca terminali geri yükleyip sonra asıl (varsayılan) panik mesajını basan kancayı kurar.
pub fn install_panic_hook() {
    install_panic_hook_with(|| {
        let _ = restore_terminal();
    });
}

/// `install_panic_hook`'un test edilebilir hâli: geri yükleme işlemini dışarıdan alır.
pub fn install_panic_hook_with(restore: impl Fn() + Send + Sync + 'static) {
    // `take_hook` mevcut kancayı alır ve yerine varsayılanı koyar; biz onu `move` ile yeni
    // kancanın içine taşıyıp geri yükleme sonrası çağırırız (zincirleme).
    let original = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        restore();
        original(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn panic_hook_restores_the_terminal_before_the_message() {
        let restored = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&restored);

        install_panic_hook_with(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let result = panic::catch_unwind(|| {
            panic!("kasıtlı test paniği");
        });
        // Kancayı varsayılana döndür: diğer testleri etkilemesin.
        drop(panic::take_hook());

        assert!(result.is_err());
        assert_eq!(restored.load(Ordering::SeqCst), 1);
    }
}
