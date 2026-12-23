//! Общая модель системного медиауправления (M5-2, D4).
//!
//! Платформенные бэкенды (MPRIS, SMTC, MPRemoteCommandCenter) получают
//! снимки состояния и присылают действия системного виджета. Модель не
//! владеет состоянием: источник истины — `AppState` (INV-5), колбэки
//! бэкендов не блокируют UI — действия забираются опросом (INV-4).

use std::time::Duration;

use eframe::CreationContext;
use gladplayer_audio::Transport;

use crate::audio_client::{self, AudioClient};
use crate::state::AppState;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

/// Действие системного медиа-виджета.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaAction {
    /// Переключить воспроизведение и паузу.
    PlayPause,
    /// Начать или продолжить воспроизведение (идемпотентно).
    Play,
    /// Поставить на паузу (идемпотентно).
    Pause,
    /// Остановить воспроизведение.
    Stop,
    /// Перейти к следующему треку.
    Next,
    /// Перейти к предыдущему треку.
    Previous,
}

/// Снимок состояния для системного медиа-виджета.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaSnapshot {
    /// Название текущего трека.
    pub title: String,
    /// Исполнитель из тега.
    pub artist: Option<String>,
    /// Альбом из тега.
    pub album: Option<String>,
    /// Длительность текущего трека.
    pub duration: Option<Duration>,
    /// Позиция воспроизведения.
    pub position: Duration,
    /// Идёт ли воспроизведение.
    pub playing: bool,
    /// Доступен ли переход к следующему треку.
    pub can_next: bool,
    /// Доступен ли переход к предыдущему треку.
    pub can_previous: bool,
}

/// Платформенный бэкенд медиауправления.
///
/// `publish` вызывается из UI-потока только при изменении снимка;
/// `actions` возвращает накопленные действия системного виджета без
/// блокировки (INV-4).
pub trait MediaBackend: Send {
    /// Опубликовать снимок в системном медиа-виджете.
    fn publish(&mut self, snapshot: &MediaSnapshot);
    /// Забрать накопленные действия системного виджета.
    fn actions(&mut self) -> Vec<MediaAction>;
}

/// Сервис медиауправления: бэкенд платформы и последний опубликованный снимок.
pub struct MediaService {
    /// Бэкенд платформы; `None` — платформа без медиа-API или ошибка старта.
    backend: Option<Box<dyn MediaBackend>>,
    /// Последний опубликованный снимок для фильтрации дублей.
    last: Option<MediaSnapshot>,
}

impl std::fmt::Debug for MediaService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaService")
            .field("backend", &self.backend.is_some())
            .field("last", &self.last)
            .finish_non_exhaustive()
    }
}

impl MediaService {
    /// Создать сервис с платформенным бэкендом.
    ///
    /// Ошибка инициализации не мешает приложению запуститься: сервис
    /// становится пустышкой и пишет предупреждение в лог.
    pub fn new(cc: &CreationContext<'_>) -> Self {
        match platform::start(cc) {
            Ok(backend) => Self::with_backend(backend),
            Err(error) => {
                tracing::warn!(%error, "системный медиа-сервис недоступен");
                Self::without_backend()
            }
        }
    }

    /// Сервис с заданным бэкендом (для тестов и платформенных обёрток).
    pub fn with_backend(backend: Box<dyn MediaBackend>) -> Self {
        Self {
            backend: Some(backend),
            last: None,
        }
    }

    /// Сервис без бэкенда: опрос пуст, публикация ничего не делает.
    pub fn without_backend() -> Self {
        Self {
            backend: None,
            last: None,
        }
    }

    /// Забрать действия системного виджета, накопленные бэкендом.
    pub fn poll(&mut self) -> Vec<MediaAction> {
        match self.backend.as_mut() {
            Some(backend) => backend.actions(),
            None => Vec::new(),
        }
    }

    /// Опубликовать снимок, если он изменился по сравнению с прошлым.
    ///
    /// Позиция сравнивается с точностью до секунды: иначе бэкенд получал бы
    /// обновление каждый кадр (D4).
    pub fn publish_if_changed(&mut self, snapshot: MediaSnapshot) {
        if self
            .last
            .as_ref()
            .is_some_and(|previous| same_snapshot(previous, &snapshot))
        {
            return;
        }
        if let Some(backend) = self.backend.as_mut() {
            backend.publish(&snapshot);
        }
        self.last = Some(snapshot);
    }
}

/// Одинаков ли снимок для публикации: позиция — с точностью до секунды.
fn same_snapshot(first: &MediaSnapshot, second: &MediaSnapshot) -> bool {
    first.title == second.title
        && first.artist == second.artist
        && first.album == second.album
        && first.duration == second.duration
        && first.position.as_secs() == second.position.as_secs()
        && first.playing == second.playing
        && first.can_next == second.can_next
        && first.can_previous == second.can_previous
}

/// Собрать снимок состояния приложения для системного виджета.
pub fn snapshot(state: &AppState) -> MediaSnapshot {
    let current = state.playlist.current();
    let duration = match current {
        Some(track) => track.duration.or(state.duration),
        None => None,
    };
    MediaSnapshot {
        title: current.map(|track| track.title.clone()).unwrap_or_default(),
        artist: current.and_then(|track| track.artist.clone()),
        album: current.and_then(|track| track.album.clone()),
        duration,
        position: state.position,
        playing: state.transport == Transport::Playing,
        can_next: !state.play_next.is_empty() || audio_client::next_index(state).is_some(),
        can_previous: state.playlist.prev_index(&state.policy).is_some(),
    }
}

/// Применить действие системного виджета к транспорту.
pub fn apply_action(client: &mut AudioClient, state: &mut AppState, action: MediaAction) {
    match action {
        MediaAction::PlayPause => audio_client::toggle_play(client, state),
        MediaAction::Play => audio_client::play(client, state),
        MediaAction::Pause => audio_client::pause(client, state),
        MediaAction::Stop => audio_client::stop_playback(client, state),
        MediaAction::Next => {
            let _ = audio_client::skip_next(client, state);
        }
        MediaAction::Previous => {
            let _ = audio_client::skip_previous(client, state);
        }
    }
}

/// Платформенный слой без нативного бэкенда (прочие ОС).
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod platform {
    use eframe::CreationContext;

    use super::{MediaAction, MediaBackend, MediaSnapshot};

    /// Запустить платформенный бэкенд.
    pub(super) fn start(_cc: &CreationContext<'_>) -> Result<Box<dyn MediaBackend>, String> {
        Ok(Box::new(NullBackend))
    }

    /// Заглушка бэкенда: публикация и действия ничего не делают.
    pub(super) struct NullBackend;

    impl MediaBackend for NullBackend {
        fn publish(&mut self, _snapshot: &MediaSnapshot) {}

        fn actions(&mut self) -> Vec<MediaAction> {
            Vec::new()
        }
    }
}

/// Платформенный слой Windows: SMTC (ADR-0027).
#[cfg(target_os = "windows")]
mod platform {
    use eframe::CreationContext;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::MediaBackend;
    use super::windows;

    /// Запустить SMTC-бэкенд для окна приложения.
    pub(super) fn start(cc: &CreationContext<'_>) -> Result<Box<dyn MediaBackend>, String> {
        let handle = cc
            .window_handle()
            .map_err(|error| format!("окно не предоставило дескриптор: {error}"))?;
        let raw = handle.as_raw();
        match raw {
            RawWindowHandle::Win32(_) => windows::start(&cc.egui_ctx, raw),
            _ => Err("окно без дескриптора Win32: SMTC недоступен".to_owned()),
        }
    }
}

/// Платформенный слой macOS: MPRemoteCommandCenter (ADR-0027).
#[cfg(target_os = "macos")]
mod platform {
    use eframe::CreationContext;

    use super::MediaBackend;
    use super::macos;

    /// Запустить macOS-бэкенд медиауправления.
    pub(super) fn start(cc: &CreationContext<'_>) -> Result<Box<dyn MediaBackend>, String> {
        macos::start(&cc.egui_ctx)
    }
}

/// Платформенный слой Linux: MPRIS (ADR-0027).
#[cfg(target_os = "linux")]
mod platform {
    use eframe::CreationContext;

    use super::MediaBackend;
    use super::linux;

    /// Запустить MPRIS-бэкенд.
    pub(super) fn start(cc: &CreationContext<'_>) -> Result<Box<dyn MediaBackend>, String> {
        linux::start(&cc.egui_ctx)
    }
}

#[cfg(all(
    test,
    not(any(target_os = "linux", target_os = "macos", target_os = "windows"))
))]
mod tests {
    use super::*;

    /// Заглушка платформы не делает ничего: публикация и опрос безопасны.
    #[test]
    fn null_backend_is_a_noop() {
        let mut backend = platform::NullBackend;
        let snapshot = MediaSnapshot {
            title: String::new(),
            artist: None,
            album: None,
            duration: None,
            position: Duration::ZERO,
            playing: false,
            can_next: false,
            can_previous: false,
        };

        backend.publish(&snapshot);

        assert!(backend.actions().is_empty());
    }
}
