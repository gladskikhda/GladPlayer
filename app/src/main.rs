//! Точка входа GladPlayer.
//!
//! Здесь живут окна, цикл событий и диспетчеризация команд
//! (см. `docs/03-architecture.md`, §2 и §6).

mod brand;
mod fonts;
mod state;
mod window;

use anyhow::Result;
use tracing_subscriber::EnvFilter;

use crate::window::PlayerApp;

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
