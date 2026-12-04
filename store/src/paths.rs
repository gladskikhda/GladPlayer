//! Каталоги конфигурации (docs/06-persistence.md, §1).
//!
//! Пути — через `directories`: никаких «путей рядом с бинарником».

use std::path::PathBuf;

/// Имя каталога приложения в путях конфигурации.
const APP_DIR: &str = "Slate";

/// Каталог конфигурации: `%APPDATA%\Slate`, `~/Library/Application Support/Slate`,
/// `$XDG_CONFIG_HOME/slate`.
pub fn config_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", APP_DIR).map(|dirs| dirs.config_dir().to_path_buf())
}

/// Путь к файлу настроек `config.toml`.
pub fn config_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("config.toml"))
}
