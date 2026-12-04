//! Состояние приложения — единственный источник истины для UI (INV-5).
//!
//! Виджеты не хранят собственное состояние: всё, что нужно знать
//! интерфейсу, лежит здесь и передаётся в отрисовку срезом `&AppState`.
//! Три окна делят одно состояние, поэтому оно лежит за `Arc<Mutex<…>>`:
//! колбэки вьюпортов egui требуют `Send + Sync`.

use std::sync::{Arc, Mutex, MutexGuard};

use eframe::egui::{Pos2, Vec2};
use gladplayer_store::Config;
use gladplayer_ui::Density;
use gladplayer_ui::theme::ThemeMode;

use crate::layout::WindowGeometry;

/// Общее состояние трёх окон.
pub type SharedState = Arc<Mutex<AppState>>;

/// Прямоугольник окна: позиция и размер.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowBox {
    /// Левый верхний угол окна.
    pub position: Pos2,
    /// Размер окна.
    pub size: Vec2,
}

/// Состояние приложения.
#[derive(Clone, Debug)]
pub struct AppState {
    /// Тема оформления: `System` / `Dark` / `Light`.
    pub theme: ThemeMode,
    /// Плотность строк списка.
    pub density: Density,
    /// Тёмная ли системная тема — нужно всем окнам.
    pub system_dark: bool,
    /// Показывать ли окно эквалайзера.
    pub show_eq: bool,
    /// Показывать ли окно плейлиста.
    pub show_playlist: bool,
    /// Геометрия окон: позиции и размер плейлиста.
    pub geometry: WindowGeometry,
    /// Геометрия плейлиста до разворачивания — нужна, чтобы восстановить.
    pub playlist_restore: Option<WindowBox>,
    /// Признак несохранённой геометрии.
    pub dirty: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            density: Density::Cozy,
            system_dark: true,
            show_eq: true,
            show_playlist: true,
            geometry: WindowGeometry::default(),
            playlist_restore: None,
            dirty: false,
        }
    }
}

impl AppState {
    /// Состояние по умолчанию с темой из окружения.
    pub fn from_environment() -> Self {
        let mut state = Self::default();
        state.apply_environment();
        state
    }

    /// Состояние из конфигурации: тема, плотность, видимость окон, геометрия.
    pub fn from_config(config: &Config) -> Self {
        Self {
            theme: ThemeMode::from_code(&config.ui.theme).unwrap_or(ThemeMode::System),
            density: Density::from_code(&config.ui.density).unwrap_or(Density::Cozy),
            show_eq: config.ui.show_eq,
            show_playlist: config.ui.show_playlist,
            geometry: WindowGeometry::from_config(config),
            ..Self::default()
        }
    }

    /// Переменные окружения важнее конфига.
    ///
    /// `SLATE_THEME=dark|light` — принудительная тема: нужна для ручной
    /// проверки обеих тем перед PR, затрагивающим UI
    /// (`docs/01-design-system.md`, §8; список флагов — `docs/08-quality.md`, §7).
    pub fn apply_environment(&mut self) {
        if let Ok(mode) = std::env::var("SLATE_THEME")
            && let Some(theme) = ThemeMode::from_code(&mode)
        {
            self.theme = theme;
        }
    }
}

/// Замок состояния.
///
/// Отравленный замок не должен ронять приложение: берём внутреннее значение
/// и продолжаем работу (docs/08-quality.md, §5 — приложение не падает).
pub fn lock(state: &SharedState) -> MutexGuard<'_, AppState> {
    state.lock().unwrap_or_else(|poison| poison.into_inner())
}
