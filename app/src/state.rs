//! Состояние приложения — единственный источник истины для UI (INV-5).
//!
//! Виджеты не хранят собственное состояние: всё, что нужно знать
//! интерфейсу, лежит здесь и передаётся в отрисовку срезом `&AppState`.
//! Три окна делят одно состояние, поэтому оно лежит за `Arc<Mutex<…>>`:
//! колбэки вьюпортов egui требуют `Send + Sync`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use eframe::egui::{Pos2, Vec2};
use gladplayer_audio::Transport;
use gladplayer_library::{PlaybackPolicy, Playlist};
use gladplayer_store::Config;
use gladplayer_ui::Density;
use gladplayer_ui::theme::ThemeMode;

use crate::layout::WindowGeometry;

/// Общее состояние трёх окон.
pub type SharedState = Arc<Mutex<AppState>>;

/// Громкость по умолчанию — как в макете (`docs/02-ui-spec.md`, P-15).
pub const DEFAULT_VOLUME: f32 = 0.68;

/// Прямоугольник окна: позиция и размер.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowBox {
    /// Левый верхний угол окна.
    pub position: Pos2,
    /// Размер окна.
    pub size: Vec2,
}

/// Файлы, переданные в командной строке (`docs/05-playlist.md`, §2).
///
/// `slate file.mp3` — очистить список и играть; `slate --append file.mp3` —
/// добавить файл к текущему списку и продолжить.
#[derive(Clone, Debug, Default)]
pub struct Startup {
    /// Очистить список перед добавлением: `slate file.mp3`.
    pub replace: bool,
    /// Файлы, переданные в аргументах.
    pub files: Vec<PathBuf>,
}

/// Запрос запуска: файлы из командной строки.
///
/// Аргументы разбирает главная функция (`app/src/main.rs`), а состояние
/// создаёт `PlayerApp::new` — поэтому запрос передаётся через общее состояние
/// процесса. Значение одноразовое: приложение стартует один раз.
static STARTUP: Mutex<Option<Startup>> = Mutex::new(None);

/// Передать файлы командной строки в состояние приложения.
pub fn set_startup(startup: Startup) {
    let mut guard = STARTUP.lock().unwrap_or_else(|poison| poison.into_inner());
    *guard = Some(startup);
}

/// Забрать запрос запуска: значение одноразовое.
fn take_startup() -> Option<Startup> {
    let mut guard = STARTUP.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.take()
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
    /// Состояние транспорта: что делает движок сейчас.
    pub transport: Transport,
    /// Текущая позиция воспроизведения.
    pub position: Duration,
    /// Длительность текущего трека, если известна.
    pub duration: Option<Duration>,
    /// Громкость 0.0..=1.0.
    pub volume: f32,
    /// Флаг mute: громкость сохраняется, выход умножается на ноль
    /// (`docs/04-audio.md`, §6). Команда mute появится вместе с медиа-клавишами
    /// (M5-2), пока флаг всегда снят.
    pub muted: bool,
    /// Счётчик прерываний (underrun) с начала воспроизведения.
    pub underruns: u64,
    /// Ошибка: уже переведённая строка для интерфейса.
    pub error: Option<String>,
    /// Кодек текущего трека — для бейджа в интерфейсе.
    pub codec: Option<String>,
    /// Подзаголовок окна проигрывателя: счётчик прерываний.
    pub subtitle: Option<String>,
    /// Плейлист: треки, видимый срез, выделение, порядок воспроизведения.
    ///
    /// Активный трек — `Playlist::current` (идентификатор), а не индекс в
    /// списке: фильтрация и перестановка не должны его сдвигать
    /// (`docs/05-playlist.md` §1).
    pub playlist: Playlist,
    /// Правила воспроизведения: повтор и шффл.
    pub policy: PlaybackPolicy,
    /// Играть сразу: файлы переданы в командной строке.
    ///
    /// Флаг снимает обмен с движком в первом же кадре (`app/src/audio_client.rs`).
    pub play_requested: bool,
    /// Цель перемотки: до отчёта движка показывается она, а не устаревшие
    /// события, случившиеся до перемотки.
    pub seek_target: Option<Duration>,
    /// Сменился трек: движок начинает отсчёт заново, и первый отчёт о
    /// позиции будет меньше прежнего.
    pub track_switched: bool,
    /// Позиция до смены трека: первый отчёт движка после перехода
    /// сравнивается с ней — отчёт прежнего трека (больший) не должен
    /// сдвинуть позицию нового.
    pub previous_position: Duration,
    /// Трек только что доигран: движок остановился на границе треков и
    /// следующий трек нужно загрузить явно.
    pub ended: bool,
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
            transport: Transport::Stopped,
            position: Duration::ZERO,
            duration: None,
            volume: DEFAULT_VOLUME,
            muted: false,
            underruns: 0,
            error: None,
            codec: None,
            subtitle: None,
            playlist: Playlist::new(),
            policy: PlaybackPolicy::default(),
            play_requested: false,
            seek_target: None,
            track_switched: false,
            previous_position: Duration::ZERO,
            ended: false,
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
        let mut state = Self {
            theme: ThemeMode::from_code(&config.ui.theme).unwrap_or(ThemeMode::System),
            density: Density::from_code(&config.ui.density).unwrap_or(Density::Cozy),
            show_eq: config.ui.show_eq,
            show_playlist: config.ui.show_playlist,
            geometry: WindowGeometry::from_config(config),
            ..Self::default()
        };
        state.apply_startup();
        state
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

    /// Применить файлы командной строки (`docs/05-playlist.md`, §2).
    ///
    /// `slate file.mp3` — очистить список и играть; `slate --append file.mp3` —
    /// добавить к текущему списку и продолжить: если играющего трека нет,
    /// играет первый добавленный, иначе playback не прерывается.
    fn apply_startup(&mut self) {
        let Some(startup) = take_startup() else {
            return;
        };
        if startup.replace {
            self.playlist.clear();
        }
        let ids = self.playlist.extend(&startup.files);
        if self.playlist.current().is_none() {
            let Some(id) = ids.first() else {
                return;
            };
            self.playlist.set_current(*id);
            self.play_requested = true;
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
