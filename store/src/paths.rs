//! Каталоги конфигурации (docs/06-persistence.md, §1).
//!
//! Пути — через `directories`: никаких «путей рядом с бинарником».

use std::path::PathBuf;

/// Имя каталога приложения в путях конфигурации.
const APP_DIR: &str = "Slate";

/// Имя каталога приложения в путях конфигурации на Linux.
const APP_DIR_LINUX: &str = "slate";

/// Каталог конфигурации: `%APPDATA%\Slate`, `~/Library/Application Support/Slate`,
/// `$XDG_CONFIG_HOME/slate`.
///
/// `ProjectDirs` на Windows добавляет лишний уровень `config`, а документ
/// требует именно `%APPDATA%\Slate\` — поэтому берём базовый каталог ОС и
/// добавляем имя приложения сами.
pub fn config_dir() -> Option<PathBuf> {
    let base = directories::BaseDirs::new()?;
    let name = if cfg!(target_os = "linux") {
        APP_DIR_LINUX
    } else {
        APP_DIR
    };
    Some(base.config_dir().join(name))
}

/// Путь к файлу настроек `config.toml`.
pub fn config_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("config.toml"))
}

/// Путь к файлу состояния сессии `session.json`.
///
/// Файл лежит рядом с настройками: оба живут в каталоге конфигурации
/// (docs/06-persistence.md, §1–2).
pub fn session_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("session.json"))
}

/// Путь к файлу пользовательских пресетов эквалайзера `eq_presets.json`.
///
/// Лежит рядом с настройками и сессией (`docs/06-persistence.md`, §1,
/// §4.1).
pub fn presets_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("eq_presets.json"))
}
