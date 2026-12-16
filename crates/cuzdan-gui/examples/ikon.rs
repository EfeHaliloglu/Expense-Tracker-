//! `assets/icon/walleteria.ico`'yu SVG'den yeniden üretir: `cargo run -p cuzdan-gui --example ikon`.
//!
//! İkon tasarımı değişince (SVG) bir kez çalıştırılır ve çıkan `.ico` commit'lenir. Her derlemede
//! üretmek yerine dosyayı saklamak, derleme betiğinin SVG çizici (resvg) derlemesini önler.

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `CARGO_MANIFEST_DIR`: bu crate'in klasörü (komut nereden çalıştırılırsa çalıştırılsın).
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icon/walleteria.ico");
    let bytes = cuzdan_gui::icon::ico()?;
    std::fs::write(&path, &bytes)?;
    println!("{} yazıldı ({} bayt)", path.display(), bytes.len());
    Ok(())
}
