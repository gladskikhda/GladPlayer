//! Слой отрисовки GladPlayer: тема, токены, виджеты, иконки.
//!
//! Крейт — единственный, кто знает про `egui`: остальные слои работают
//! с абстракциями отсюда (см. `docs/03-architecture.md`, §1).

pub mod i18n;
pub mod theme;
pub mod widgets;

/// Плотность строк списка: `dense` / `cozy` / `comfortable`.
///
/// Значение выбирается в настройках (`config.toml`, `[ui] density`)
/// и определяет высоту строки плейлиста.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Density {
    /// Плотный список: 24 px на строку.
    Dense,
    /// Обычный список: 28 px на строку.
    #[default]
    Cozy,
    /// Свободный список: 32 px на строку.
    Comfortable,
}
