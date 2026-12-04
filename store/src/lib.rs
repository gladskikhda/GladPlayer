//! Конфигурация и состояние сессии GladPlayer.
//!
//! Форматы файлов и пути описаны в `docs/06-persistence.md`.

pub mod config;
pub mod paths;

pub use config::{Config, StoreError, UiConfig, WindowConfig, WindowsConfig};
