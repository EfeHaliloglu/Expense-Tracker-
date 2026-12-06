//! Varsayılan dosya yolları: depo klasöründe çalışırken yerel, kurulu programda işletim sistemi klasörleri.
//!
//! `cargo run` ile depo içinde çalışırken `config/` ve `data/` göreli yollarını kullanırız (geliştirici
//! düzeni değişmez). Program başka bir yerden çalıştırılırsa yapılandırma ve veritabanı işletim
//! sisteminin standart klasörüne bakar (Windows: `%APPDATA%`, Linux: `~/.config` ve `~/.local/share`,
//! macOS: `~/Library/Application Support`). Açık `--db`/`--ayarlar` bayrağı her zaman kazanır.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;

fn project_dirs() -> Option<ProjectDirs> {
    // (nitelik, kuruluş, uygulama): yalnızca uygulama adını veriyoruz.
    ProjectDirs::from("", "", "cuzdan")
}

/// Bir yapılandırma dosyasının varsayılan yolu: yerel `config/<ad>` varsa o, yoksa işletim sistemi klasörü.
pub fn config_file(name: &str) -> PathBuf {
    let local = Path::new("config").join(name);
    let os_dir = project_dirs().map(|dirs| dirs.config_dir().to_path_buf());
    pick_config(local, os_dir, name)
}

/// Veritabanının varsayılan yolu: depo klasöründeyse `data/cuzdan.db`, değilse işletim sistemi veri klasörü.
pub fn database_file() -> PathBuf {
    let local = Path::new("data").join("cuzdan.db");
    let in_repo = Path::new("config").is_dir() || Path::new("data").is_dir();
    let os_dir = project_dirs().map(|dirs| dirs.data_dir().to_path_buf());
    pick_database(local, in_repo, os_dir)
}

// [TASARIM] Karar mantığı saf fonksiyonlarda (dosya sistemine bakmaz): ortam değişkeni ya da
// geçici klasörle oynamadan test edilir.
fn pick_config(local: PathBuf, os_dir: Option<PathBuf>, name: &str) -> PathBuf {
    if local.exists() {
        return local;
    }
    match os_dir {
        Some(dir) => dir.join(name),
        None => local,
    }
}

fn pick_database(local: PathBuf, in_repo: bool, os_dir: Option<PathBuf>) -> PathBuf {
    match (in_repo, os_dir) {
        (false, Some(dir)) => dir.join("cuzdan.db"),
        _ => local,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_local_config_wins() {
        let here = PathBuf::from("Cargo.toml"); // testin çalıştığı crate'te var
        let picked = pick_config(here.clone(), Some(PathBuf::from("/os")), "x.toml");
        assert_eq!(picked, here);
    }

    #[test]
    fn missing_local_config_falls_back_to_os_dir() {
        let picked = pick_config(
            PathBuf::from("yok/boyle.toml"),
            Some(PathBuf::from("/os")),
            "boyle.toml",
        );
        assert_eq!(picked, PathBuf::from("/os").join("boyle.toml"));
    }

    #[test]
    fn without_os_dir_the_local_path_is_kept() {
        let local = PathBuf::from("yok/boyle.toml");
        assert_eq!(pick_config(local.clone(), None, "boyle.toml"), local);
        assert_eq!(pick_database(local.clone(), false, None), local);
    }

    #[test]
    fn database_stays_local_in_a_repo_and_moves_out_otherwise() {
        let local = PathBuf::from("data/cuzdan.db");
        assert_eq!(
            pick_database(local.clone(), true, Some(PathBuf::from("/os"))),
            local
        );
        assert_eq!(
            pick_database(local, false, Some(PathBuf::from("/os"))),
            PathBuf::from("/os").join("cuzdan.db")
        );
    }

    #[test]
    fn real_directories_resolve_on_this_machine() {
        assert!(config_file("kurallar.toml").ends_with("kurallar.toml"));
        assert!(database_file().ends_with("cuzdan.db"));
    }
}
