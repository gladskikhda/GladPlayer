//! Точка входа GladPlayer.
//!
//! Здесь запускается цикл событий и поднимаются окна
//! (см. `docs/03-architecture.md`, §2 и §6).

use std::path::PathBuf;

use anyhow::Result;
use tracing_subscriber::EnvFilter;

use gladplayer_app::brand;
use gladplayer_app::window::{self, PlayerApp};
use gladplayer_store::Config;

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

    let (config, config_path) = load_config();

    eframe::run_native(
        brand::APP_NAME,
        window::native_options(config.windows.player),
        Box::new(|cc| Ok(Box::new(PlayerApp::new(cc, config, config_path)))),
    )
    .map_err(Into::into)
}

/// Прочитать конфигурацию.
///
/// Отсутствующий файл — значения по умолчанию, битый — тоже значения по
/// умолчанию и предупреждение в лог: приложение обязано запуститься
/// (docs/08-quality.md, §5).
fn load_config() -> (Config, Option<PathBuf>) {
    let Some(path) = gladplayer_store::paths::config_file() else {
        tracing::warn!("каталог конфигурации недоступен — настройки не сохраняются");
        return (Config::default(), None);
    };
    match Config::load(&path) {
        Ok(config) => (config, Some(path)),
        Err(error) => {
            tracing::warn!(%error, "конфигурация не прочитана — берём значения по умолчанию");
            (Config::default(), Some(path))
        }
    }
}
