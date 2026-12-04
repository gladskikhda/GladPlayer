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

impl Density {
    /// Разбор кода плотности из конфигурации:
    /// `dense` / `cozy` / `comfortable`.
    ///
    /// Неизвестный код — `None`: вызывающий берёт значение по умолчанию.
    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "dense" => Some(Self::Dense),
            "cozy" => Some(Self::Cozy),
            "comfortable" => Some(Self::Comfortable),
            _ => None,
        }
    }

    /// Код плотности для записи в конфигурацию.
    pub fn code(self) -> &'static str {
        match self {
            Self::Dense => "dense",
            Self::Cozy => "cozy",
            Self::Comfortable => "comfortable",
        }
    }
}
