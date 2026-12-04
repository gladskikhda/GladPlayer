//! Конфигурация и состояние сессии GladPlayer.
//!
//! Форматы файлов и пути описаны в `docs/06-persistence.md`.

/// Настройки приложения, читаются из `config.toml`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    /// Версия схемы файла настроек.
    pub schema_version: u32,
}
