//! Состояние приложения — единственный источник истины для UI (INV-5).
//!
//! Виджеты не хранят собственное состояние: всё, что нужно знать
//! интерфейсу, лежит здесь и передаётся в отрисовку срезом `&AppState`.

use gladplayer_ui::Density;
use gladplayer_ui::theme::ThemeMode;

/// Состояние приложения.
#[derive(Clone, Debug)]
// Поля читаются окнами (M0-2 и далее); на шаге M0-1 окна ещё нет,
// поэтому предупреждение о непрочитанных полях ложное.
#[allow(dead_code)]
pub struct AppState {
    /// Тема оформления: `System` / `Dark` / `Light`.
    pub theme: ThemeMode,
    /// Плотность строк списка.
    pub density: Density,
    /// Показывать ли окно эквалайзера.
    pub show_eq: bool,
    /// Показывать ли окно плейлиста.
    pub show_playlist: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            density: Density::Cozy,
            show_eq: true,
            show_playlist: true,
        }
    }
}
