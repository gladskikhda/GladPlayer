//! Конфигурация и состояние сессии GladPlayer.
//!
//! Форматы файлов и пути описаны в `docs/06-persistence.md`.

pub mod config;
pub mod eq_presets;
mod io;
pub mod paths;
pub mod session;

pub use config::{Config, StoreError, UiConfig, WindowConfig, WindowsConfig};
pub use eq_presets::PresetEntry;
pub use session::{EqSession, PlaylistSession, Session, SessionItem, load_session, save_session};
