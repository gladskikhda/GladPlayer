//! Каталоги конфигурации (docs/06-persistence.md, §1).
//!
//! Пути — через `directories`; при наличии файла `portable.marker` рядом с
//! исполняемым файлом конфигурация хранится в `./data/`.

use std::path::{Path, PathBuf};

/// Имя каталога приложения в путях конфигурации.
const APP_DIR: &str = "Slate";

/// Имя каталога приложения в путях конфигурации на Linux.
const APP_DIR_LINUX: &str = "slate";

/// Маркер портативного режима рядом с исполняемым файлом.
const PORTABLE_MARKER: &str = "portable.marker";

/// Подкаталог данных в портативном режиме.
const PORTABLE_DATA_DIR: &str = "data";

/// Каталог конфигурации: `./data` при наличии `portable.marker` рядом с
/// бинарником, иначе `%APPDATA%\Slate`, `~/Library/Application Support/Slate`
/// или `$XDG_CONFIG_HOME/slate`.
///
/// `ProjectDirs` на Windows добавляет лишний уровень `config`, а документ
/// требует именно `%APPDATA%\Slate\` — поэтому берём базовый каталог ОС и
/// добавляем имя приложения сами.
pub fn config_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    config_dir_for(exe_dir.as_deref())
}

/// Каталог конфигурации для указанного каталога исполняемого файла.
fn config_dir_for(exe_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = exe_dir
        && dir.join(PORTABLE_MARKER).is_file()
    {
        return Some(dir.join(PORTABLE_DATA_DIR));
    }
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
