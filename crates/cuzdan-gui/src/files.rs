//! Kullanıcı dosyalarını güvenle okumak ve yazmak: bütçe (M18a) ve arayüz ayarları (M18b) ortak.
//!
//! Burada yalnızca dosya sistemi var; metnin nasıl değiştirileceğini çağıran bilir
//! (`cuzdan_core::budget_file`, `settings`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Dosyanın metni; dosya yoksa boş metin (ilk kayıtta oluşturulacak).
pub fn read_or_empty(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

// [DIKKAT] Dosyayı YERİNDE yazmak (`fs::write(path, ..)`) önce onu sıfır bayta keser, sonra yazar.
// Arada uygulama çöker ya da disk dolarsa kullanıcının dosyası yarım ya da boş kalır. Bunun yerine
// yeni metni yanına ayrı bir dosyaya yazıp `rename` ile eskisinin YERİNE koyuyoruz: aynı klasörde
// yeniden adlandırma tek adımda olur, dosya ya eski ya yeni hâliyle görülür (ADR 0026).
// [KIYAS] C#'taki `File.Replace` ya da `File.Move(tmp, path, overwrite: true)`. Rust'ın `fs::rename`'i
// Windows'ta da var olan dosyanın üzerine yazar (`MoveFileExW`, `MOVEFILE_REPLACE_EXISTING`).
/// `text`'i `path`'e yazar: önce `<path>.yeni`'ye, sonra yeniden adlandırarak. Klasör yoksa açılır.
pub fn replace_file(path: &Path, text: &str) -> io::Result<()> {
    // Ayar klasörü ilk kez kullanılıyorsa yoktur.
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".yeni");
    let temporary = PathBuf::from(temporary);

    fs::write(&temporary, text)?;
    fs::rename(&temporary, path).inspect_err(|_| {
        // Yeniden adlandırılamadıysa (ör. dosya başka bir programda kilitli) artık dosya kalmasın.
        let _ = fs::remove_file(&temporary);
    })
}

// [OGREN] KOŞULLU DERLEME (`#[cfg(...)]`). Aşağıdaki üç sabitten YALNIZCA BİRİ derlenir: derleyici
// hedef işletim sistemine bakar, koşulu tutmayan öğeyi hiç görmez (ne tip denetimi ne ikili dosyada
// yer). Çalışma zamanında `if cfg!(windows)` yazmak da mümkündü, ama o zaman üç dalın da her
// platformda derlenebilmesi gerekirdi; burada önemli değil, platforma özgü API'lerde önemli olur.
// [KIYAS] C#'taki `#if WINDOWS` önişlemci yönergesine benzer; fark, Rust'ta koşulun bir ÖĞEYE
// (fonksiyon, sabit, `use`, alan) bağlanması ve metin değil sözdizimi ağacı düzeyinde çalışması.
#[cfg(target_os = "windows")]
const FILE_MANAGER: &str = "explorer";
#[cfg(target_os = "macos")]
const FILE_MANAGER: &str = "open";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const FILE_MANAGER: &str = "xdg-open";

/// `path`'in bulunduğu klasörü işletim sisteminin dosya yöneticisinde açar (beklemez).
///
/// Klasör yoksa (dosya hiç oluşturulmadıysa) önce açılır: "Klasörü aç" boş bir hata yerine
/// dosyanın nereye yazılacağını göstersin.
pub fn open_folder(path: &Path) -> io::Result<()> {
    let folder = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    fs::create_dir_all(&folder)?;
    // [DIKKAT] Windows Gezgini başarıda bile çıkış kodu 1 döner; durumuna bakılmaz, `spawn`
    // yeterli (yalnızca programın başlatılabildiğini söyler). `wait` de edilmez: Gezgin penceresi
    // kapanana kadar arayüzü bekletmenin anlamı yok.
    std::process::Command::new(FILE_MANAGER)
        .arg(&folder)
        .spawn()
        .map(|_child| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_reads_as_empty_text() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(read_or_empty(&folder.path().join("yok.toml")).unwrap(), "");
    }

    #[test]
    fn replacing_creates_the_folder_and_leaves_no_temporary_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("ayarlar").join("a.toml");
        replace_file(&path, "x = 1\n").unwrap();
        replace_file(&path, "x = 2\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "x = 2\n");
        let names: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, vec!["a.toml"]);
    }
}
