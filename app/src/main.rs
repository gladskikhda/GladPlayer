//! Точка входа GladPlayer.
//!
//! Здесь запускается цикл событий и поднимаются окна
//! (см. `docs/03-architecture.md`, §2 и §6).

use anyhow::Result;
use tracing_subscriber::EnvFilter;

use gladplayer_app::brand;
use gladplayer_app::window::{self, PlayerApp};

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!(
        app = brand::APP_NAME,
        version = brand::APP_VERSION,
        "старт приложения"
    );

    eframe::run_native(
        brand::APP_NAME,
        window::native_options(),
        Box::new(|cc| Ok(Box::new(PlayerApp::new(cc)))),
    )
    .map_err(Into::into)
}
