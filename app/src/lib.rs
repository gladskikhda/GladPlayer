//! GladPlayer: окна, состояние и раскладка.
//!
//! Крейт собирается и как библиотека, и как бинарь: `main.rs` — тонкая
//! обёртка над запуском eframe, а логика доступна интеграционным тестам
//! в `app/tests`.

pub mod audio_client;
pub mod brand;
pub mod demo;
pub mod draw;
pub mod eq_input;
pub mod eq_presets;
pub mod fonts;
pub mod icon;
pub mod layout;
pub mod library_client;
pub mod media;
pub mod native_dialog;
pub mod raise;
pub mod reveal;
pub mod session;
pub mod startup;
pub mod state;
pub mod tooltip;
pub mod window;
pub mod windows;
