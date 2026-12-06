//! Sunucuyu ayağa kaldırma: tokio runtime, TCP dinleyici ve kibar kapanış.
//!
//! Programın geri kalanı (CLI, TUI) senkron kalır; async dünya yalnızca `serve_blocking`
//! çağrısının içinde yaşar. Böylece `tokio` bağımlılığı CLI'ya sızmaz.

use std::io;
use std::net::SocketAddr;

use axum::Router;
use tokio::net::TcpListener;

// [OGREN] Async Rust'ta bir `async fn` çağırmak onu ÇALIŞTIRMAZ: yalnızca bir `Future` değeri
// üretir ("yapılacak iş tarifi"). Future'lar TEMBELDİR; biri `.await` edene ya da bir runtime
// onları `poll` edene kadar tek satır kod çalışmaz. Runtime (tokio) bu Future'ları iş
// parçacığı havuzunda sürer. Rust'ın standart kütüphanesinde runtime YOKTUR; tokio gibi bir
// crate seçmek gerekir (bu bilinçli bir tasarım: gömülü sistemden web'e farklı runtime'lar).
// [KIYAS] C#'ta bir `Task` döndüren metot ÇAĞRILDIĞI AN çalışmaya başlar ("sıcak" Task) ve
// runtime hazırdır. Rust'ta Future "soğuktur": `let f = foo();` hiçbir şey yapmaz, `f.await`
// yapar. JS `Promise`'i de sıcaktır; Rust'ta unutulan bir `.await` sessiz bir hata kaynağıdır
// (derleyici `unused_must_use` uyarısı verir).
/// Verilen adreste sunucuyu başlatır ve Ctrl+C gelene kadar bloklar.
pub fn serve_blocking(addr: SocketAddr, app: Router) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    runtime.block_on(async move {
        let listener = TcpListener::bind(addr).await?;
        tracing::info!(%addr, "API dinleniyor");
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown_signal())
            .await
    })
}

/// Ctrl+C gelince tamamlanan Future. `axum::serve`, bu tamamlanınca YENİ bağlantı kabul etmeyi
/// bırakır ve süren istekleri bitirip kapanır (kibar kapanış, graceful shutdown).
pub async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        // Sinyal dinleyicisi kurulamazsa sunucuyu hemen kapatmak yerine sonsuza dek bekle:
        // çökmek yerine çalışmaya devam etmek (Ctrl+C'siz) daha az kötü.
        tracing::error!(%error, "Ctrl+C dinleyicisi kurulamadı");
        std::future::pending::<()>().await;
    }
    tracing::info!("kapanış sinyali alındı");
}
