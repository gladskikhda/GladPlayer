//! Описание трёх окон и политика поведения (docs/02-ui-spec.md, §1, §5).
//!
//! Политика закрытия живёт здесь, а не в виджете рамки: рамка сообщает
//! действие, решает крейт `app` (INV-5).

use eframe::egui::{Vec2, ViewportId};
use gladplayer_ui::theme;
use gladplayer_ui::widgets::frame::FrameAction;

use crate::layout::WindowKind;
use crate::state::{SharedState, lock};

/// Описание окна приложения.
#[derive(Clone, Copy, Debug)]
pub struct WindowSpec {
    /// Какое это окно.
    pub kind: WindowKind,
    /// Ключ заголовка в таблицах i18n.
    pub title_key: &'static str,
    /// Ресайзится ли окно своими краями.
    pub resizable: bool,
    /// Минимальный размер — только для ресайзного окна.
    pub minimum: Option<Vec2>,
}

/// Проигрыватель — корневое окно приложения.
pub const PLAYER: WindowSpec = WindowSpec {
    kind: WindowKind::Player,
    title_key: "window.player.title",
    resizable: false,
    minimum: None,
};

/// Эквалайзер.
pub const EQUALIZER: WindowSpec = WindowSpec {
    kind: WindowKind::Equalizer,
    title_key: "window.eq.title",
    resizable: false,
    minimum: None,
};

/// Ключ заголовка окна «О программе» (D3).
pub const ABOUT_TITLE_KEY: &str = "about.title";

/// Устойчивый идентификатор вьюпорта окна «О программе».
///
/// Окно не входит в `WindowKind` и в сохраняемую геометрию: оно живёт
/// только пока открыто (D3).
pub fn about_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("gladplayer/about")
}

/// Плейлист — единственное ресайзное окно.
pub const PLAYLIST: WindowSpec = WindowSpec {
    kind: WindowKind::Playlist,
    title_key: "window.playlist.title",
    resizable: true,
    minimum: Some(Vec2::new(
        theme::size::PLAYLIST_MIN_W,
        theme::size::PLAYLIST_MIN_H,
    )),
};

impl WindowSpec {
    /// Устойчивый идентификатор вьюпорта.
    pub fn viewport_id(&self) -> ViewportId {
        match self.kind {
            WindowKind::Player => ViewportId::ROOT,
            WindowKind::Equalizer => ViewportId::from_hash_of("gladplayer/eq"),
            WindowKind::Playlist => ViewportId::from_hash_of("gladplayer/playlist"),
        }
    }
}

/// Что делать с окном по действию рамки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowOutcome {
    /// Ничего не делать.
    None,
    /// Свернуть главное окно вместе со всеми открытыми дочерними.
    Minimize,
    /// Закрыть приложение.
    Exit,
    /// Скрыть окно.
    Hide(WindowKind),
}

/// Политика: проигрыватель закрывает приложение и сворачивает всю группу;
/// у остальных окон есть только закрытие (скрытие).
pub fn outcome_for(kind: WindowKind, action: FrameAction) -> WindowOutcome {
    match action {
        FrameAction::Close => match kind {
            WindowKind::Player => WindowOutcome::Exit,
            other => WindowOutcome::Hide(other),
        },
        FrameAction::Minimize => match kind {
            WindowKind::Player => WindowOutcome::Minimize,
            _ => WindowOutcome::None,
        },
        FrameAction::Maximize | FrameAction::None => WindowOutcome::None,
    }
}

/// Открытые дочерние вьюпорты, которые нужно скрывать/показывать вместе с
/// главным окном.
pub fn open_child_viewports(state: &crate::state::AppState) -> Vec<ViewportId> {
    let mut ids = Vec::new();
    if state.show_eq {
        ids.push(EQUALIZER.viewport_id());
    }
    if state.show_playlist {
        ids.push(PLAYLIST.viewport_id());
    }
    if state.show_about {
        ids.push(about_viewport_id());
    }
    ids
}

/// Переключить видимость окна по уже взятому состоянию.
pub fn toggle_in_state(state: &mut crate::state::AppState, kind: WindowKind) {
    match kind {
        WindowKind::Equalizer => state.show_eq = !state.show_eq,
        WindowKind::Playlist => state.show_playlist = !state.show_playlist,
        WindowKind::Player => {}
    }
    state.dirty = true;
}

/// Переключить видимость окна.
pub fn toggle(state: &SharedState, kind: WindowKind) {
    toggle_in_state(&mut lock(state), kind);
}

/// Скрыть окно.
pub fn hide(state: &SharedState, kind: WindowKind) {
    let mut state = lock(state);
    match kind {
        WindowKind::Equalizer => state.show_eq = false,
        WindowKind::Playlist => state.show_playlist = false,
        WindowKind::Player => {}
    }
    state.dirty = true;
}

/// Показать окно, если оно скрыто.
///
/// Нужно там, где действие требует видимого окна: диалог выбора файлов живёт
/// в окне плейлиста, и без показа окна он открылся бы в невидимом вьюпорте.
pub fn show(state: &SharedState, kind: WindowKind) {
    let mut state = lock(state);
    match kind {
        WindowKind::Equalizer => state.show_eq = true,
        WindowKind::Playlist => state.show_playlist = true,
        WindowKind::Player => {}
    }
    state.dirty = true;
}
