//! Derleme betiği (build script): Windows'ta `.exe` dosyalarına uygulama ikonunu gömer (M18b).
//!
//! Cargo bu dosyayı paketin kendisinden ÖNCE derleyip çalıştırır. `embed-resource`, `walleteria.rc`
//! kaynak dosyasını Windows kaynak derleyicisiyle (`rc.exe`) derler ve bağlayıcıya (linker) verir.
//! Başka işletim sistemlerinde hiçbir şey yapmaz.

// [OGREN] DERLEME BETİĞİ. `build.rs` sıradan bir Rust programıdır ama derleme sırasında, derlenen
// makinede çalışır. Cargo ile `println!("cargo::...")` satırlarıyla konuşur: `rerun-if-changed`
// betiğin ne zaman yeniden çalışacağını, `warning` derleme çıktısında görünen uyarıyı söyler.
// Bağımlılıkları `[build-dependencies]` altındadır; asıl programa girmezler.
// [KIYAS] C#'ta `.csproj`'daki `<ApplicationIcon>` tek satırdır, çünkü MSBuild ikon gömmeyi bilir.
// Cargo bilmez; bu iş derleme betiğine ve küçük bir crate'e düşer.
fn main() {
    println!("cargo::rerun-if-changed=walleteria.rc");
    println!("cargo::rerun-if-changed=../cuzdan-gui/assets/icon/walleteria.ico");

    // İkon süs: gömülemezse (ör. Windows SDK'sı kurulu değil) derleme durmaz, yalnızca uyarır;
    // program ikonsuz `.exe` olarak yine çalışır. Pencere ikonu zaten çalışma zamanında kurulur.
    if let Err(error) =
        embed_resource::compile("walleteria.rc", embed_resource::NONE).manifest_optional()
    {
        println!("cargo::warning=uygulama ikonu .exe'ye gömülemedi: {error}");
    }
}
