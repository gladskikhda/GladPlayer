//! Состояние приложения — единственный источник истины для UI (INV-5).
//!
//! Виджеты не хранят собственное состояние: всё, что нужно знать
//! интерфейсу, лежит здесь и передаётся в отрисовку срезом `&AppState`.
//! Три окна делят одно состояние, поэтому оно лежит за `Arc<Mutex<…>>`:
//! колбэки вьюпортов egui требуют `Send + Sync`.

use std::collections::{HashSet, VecDeque};
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use eframe::egui::{Modifiers, Pos2, Vec2};
use gladplayer_audio::spectrum::SMOOTHING;
use gladplayer_audio::{
    BAND_COUNT, BAND_RANGE_DB, EqBands, PREAMP_RANGE_DB, SPECTRUM_BINS, Transport,
};
use gladplayer_library::tags::{CoverImage, TagBatch, TagError};
use gladplayer_library::undo::{UndoStack, VisibleRow};
use gladplayer_library::{PlaybackPolicy, Playlist, RepeatMode, TrackId, TrackState};
use gladplayer_store::Config;
use gladplayer_store::eq_presets::MAX_PRESETS;
use gladplayer_store::session::{EqSession, PlaylistSession, Session, SessionItem};
use gladplayer_ui::Density;
use gladplayer_ui::i18n::{self, Language};
use gladplayer_ui::theme::ThemeMode;
use gladplayer_ui::widgets::about::AboutTab;
use gladplayer_ui::widgets::playlist::PlaylistNav;

use crate::eq_presets::{
    CustomPreset, FLAT_PRESET, PresetNameError, builtin_presets, find_builtin, preset_values,
    remove_custom_preset, upsert_custom_preset, validate_preset_name, values_match,
};
use crate::layout::{WindowGeometry, WindowKind};
use crate::native_dialog::NativeDialog;
use crate::tooltip::TooltipState;

/// Общее состояние трёх окон.
pub type SharedState = Arc<Mutex<AppState>>;

/// Громкость по умолчанию — как в макете (`docs/02-ui-spec.md`, P-15);
/// значение живёт в store рядом с секцией `[playback]` (M5-R9).
pub use gladplayer_store::config::DEFAULT_VOLUME;

/// Интервал кадра спектра, секунды (≈ 30 Гц).
const SPECTRUM_FRAME_SECS: f32 = 0.033;

/// Порог, ниже которого значение спектра считается нулём.
const SPECTRUM_FLOOR: f32 = 0.01;

/// Погасить спектр за время `dt` (пауза, остановка; P-4, D8).
///
/// За каждые 33 мс значение умножается на `SMOOTHING` (0.85) —
/// экспоненциально по `dt`; за секунду спектр гаснет почти до нуля. Значения
/// ниже 0.01 обнуляются, чтобы полоса не застывала в «почти нуле».
pub fn decay_spectrum(spectrum: &mut [f32; SPECTRUM_BINS], dt: Duration) {
    let steps = dt.as_secs_f32() / SPECTRUM_FRAME_SECS;
    let factor = SMOOTHING.powf(steps);
    for value in spectrum.iter_mut() {
        let decayed = *value * factor;
        *value = if decayed < SPECTRUM_FLOOR {
            0.0
        } else {
            decayed
        };
    }
}

/// Задержка применения поиска, мс (`docs/05-playlist.md` §5).
pub const SEARCH_DEBOUNCE: Duration = Duration::from_millis(120);

/// Порог списка, ниже которого поиск применяется мгновенно, треков.
///
/// Большой список пересчитывается на каждое нажатие, поэтому там запрос
/// применяется с задержкой (`docs/05-playlist.md` §5).
pub const SEARCH_INSTANT_LIMIT: usize = 2_000;

/// Прямоугольник окна: позиция и размер.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowBox {
    /// Левый верхний угол окна.
    pub position: Pos2,
    /// Размер окна.
    pub size: Vec2,
}

/// Ошибка для интерфейса: ключ i18n и подробность (D5).
///
/// Перевод выполняется в момент отрисовки: после смены языка уже
/// показанная ошибка сразу меняет текст (INV-9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppError {
    /// Ключ строки ошибки в таблицах i18n.
    pub key: &'static str,
    /// Подробность — путь или техническая причина, если есть.
    pub detail: Option<String>,
}

impl AppError {
    /// Ошибка по ключу без подробности.
    pub fn new(key: &'static str) -> Self {
        Self { key, detail: None }
    }

    /// Ошибка по ключу с подробностью (например, путь к файлу).
    pub fn with_detail(key: &'static str, detail: impl Into<String>) -> Self {
        let detail = detail.into();
        Self {
            key,
            detail: (!detail.is_empty()).then_some(detail),
        }
    }

    /// Переведённый текст ошибки для текущего языка интерфейса.
    pub fn message(&self) -> String {
        let text = i18n::t(self.key);
        match self.detail.as_deref() {
            Some(detail) => format!("{text}: {detail}"),
            None => text,
        }
    }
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

/// Состояние обхода каталога.
///
/// Обход идёт в io-пуле, а кнопка подвала «+ ФАЙЛ/ПАПКА» показывает «Отмена»,
/// пока обход не закончился (`docs/02-ui-spec.md` §4.2). Отмена обхода тоже
/// снимает состояние: результат отменённого обхода приложение отбросит.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScanState {
    /// Обхода нет.
    #[default]
    Idle,
    /// Обход идёт.
    Running,
}

impl ScanState {
    /// Идёт ли обход.
    pub fn is_running(self) -> bool {
        self == Self::Running
    }
}

/// Состояние диалога «Сохранить как…» (D5).
#[derive(Clone, Debug, PartialEq)]
pub struct EqPresetDialog {
    /// Введённое имя пресета.
    pub name: String,
    /// Ошибка валидации имени: `None` — имя можно сохранить.
    pub error: Option<PresetNameError>,
}

/// Контекстное меню строки плейлиста (D2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextMenu {
    /// Трек, на строке которого открыто меню.
    pub track: TrackId,
    /// Индекс строки в видимом списке.
    pub index: u32,
    /// Точка курсора в координатах окна.
    pub pos: Pos2,
}

/// Активное перетаскивание окна за титул.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowDrag {
    /// Какое окно тянут.
    pub kind: WindowKind,
    /// Глобальная позиция курсора на прошлом кадре перетаскивания.
    pub last_cursor: Pos2,
    /// `Alt` — двигать только это окно, без прилипания и группы.
    pub detached: bool,
}

/// Декодированная обложка вместе с ключом кэша текстуры.
///
/// Ключ привязан к конкретному изображению, а не к `playlist.current()` или
/// `cover_track`: пока io-пул читает обложку нового трека, на экране остаётся
/// прежняя картинка (M5-R13), и виджет не должен кэшировать её под ключом
/// нового трека.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumArt {
    /// Уникальный ключ этого изображения (никогда не `u64::MAX` — этот ключ
    /// зарезервирован в виджете за логотипом плеера).
    pub key: u64,
    /// Декодированное изображение.
    pub image: CoverImage,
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
    /// Открыто ли окно «Справка и настройки» (D3, не сохраняется в конфиг).
    pub show_about: bool,
    /// Активная вкладка окна «Справка и настройки» (INV-5, не сохраняется в конфиг).
    pub about_tab: AboutTab,
    /// Одноразовый запрос фокуса в поле поиска плейлиста (`Ctrl/⌘+F`).
    pub focus_search: bool,
    /// Язык интерфейса (D5).
    pub language: Language,
    /// Энергосбережение: отключает визуализацию спектра (M4-5, ADR-0026).
    pub energy_saving: bool,
    /// Геометрия окон: позиции и размер плейлиста.
    pub geometry: WindowGeometry,
    /// Поддерживает ли платформа позиционирование окон (Wayland — нет).
    pub window_positions_supported: bool,
    /// Свёрнуто ли главное окно (вместе с ним скрыты открытые дочерние окна).
    pub player_minimized: bool,
    /// Геометрия плейлиста до разворачивания — нужна, чтобы восстановить.
    pub playlist_restore: Option<WindowBox>,
    /// Признак несохранённой геометрии.
    pub dirty: bool,
    /// Активное перетаскивание окна (INV-5).
    pub drag: Option<WindowDrag>,
    /// Окно, которое последним получило фокус (INV-5).
    ///
    /// По смене фокуса прилипшая группа поднимается на передний план
    /// (`app/src/raise.rs`).
    pub focused_window: Option<WindowKind>,
    /// Состояние транспорта: что делает движок сейчас.
    pub transport: Transport,
    /// Текущая позиция воспроизведения.
    pub position: Duration,
    /// Длительность текущего трека, если известна.
    pub duration: Option<Duration>,
    /// Громкость 0.0..=1.0.
    pub volume: f32,
    /// Флаг mute: громкость сохраняется, выход умножается на ноль
    /// (`docs/04-audio.md`, §6; `docs/02-ui-spec.md`, §2, P-15).
    ///
    /// Флаг ставит клик по иконке динамика и клавиша `M`.
    pub muted: bool,
    /// Быстрый FFT-ресемплер вместо качественного sinc (M5-R9,
    /// `docs/04-audio.md`, §3). Применяется к следующим открываемым трекам.
    pub resampler_fast: bool,
    /// Gapless-обрезка по LAME-заголовку (M5-R9, `docs/04-audio.md`, §2).
    /// Применяется к следующим открываемым трекам.
    pub gapless: bool,
    /// Эквалайзер: включение, preamp и десять полос.
    pub eq: EqBands,
    /// Полоса эквалайзера в фокусе клавиатуры: 0 — preamp, 1..=10 — полосы.
    pub eq_focus: Option<usize>,
    /// Тултип окна: цель, текст и моменты наведения и ухода (D1, INV-5).
    pub tooltip: Option<TooltipState>,
    /// Выбранный пресет: `None` — «Свой» (значения изменены вручную).
    pub eq_preset: Option<String>,
    /// Пользовательские пресеты в порядке файла.
    pub custom_presets: Vec<CustomPreset>,
    /// Открыто ли меню пресетов E-3.
    pub eq_preset_menu: bool,
    /// Открытый диалог «Сохранить как…».
    pub eq_preset_dialog: Option<EqPresetDialog>,
    /// Список пользовательских пресетов изменился и ждёт записи.
    pub presets_dirty: bool,
    /// Не удалось сохранить пользовательские пресеты.
    pub preset_save_failed: bool,
    /// Счётчик прерываний (underrun) с начала воспроизведения.
    pub underruns: u64,
    /// Ошибка для интерфейса: ключ и подробность, перевод при отрисовке.
    pub error: Option<AppError>,
    /// Кодек текущего трека — для строки параметров.
    pub codec: Option<String>,
    /// Частота дискретизации текущего трека, Гц.
    pub sample_rate: Option<u32>,
    /// Число каналов текущего трека.
    pub channels: Option<u8>,
    /// Обложка, показываемая в окне плеера (декодированная, с ключом кэша).
    ///
    /// Пока io-пул читает обложку нового трека, здесь остаётся обложка
    /// прежнего вместе со своим ключом (M5-R13).
    pub album_art: Option<AlbumArt>,
    /// Счётчик ревизий обложки: даёт каждому загруженному изображению
    /// уникальный ключ текстуры.
    pub cover_revision: u64,
    /// Трек, для которого запрошена обложка.
    pub cover_track: Option<TrackId>,
    /// Текущие значения спектра для визуализатора (M4-5): 48 бинов 0..=1.
    pub spectrum: [f32; SPECTRUM_BINS],
    /// Момент последнего обновления спектра от движка.
    pub spectrum_updated: Instant,
    /// Последнее отправленное движку включение анализатора спектра (M4-5).
    pub spectrum_enabled: bool,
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
    /// Смещение прокрутки списка плейлиста, px.
    ///
    /// Прокрутка — часть состояния интерфейса (INV-5): виджет сообщает о
    /// ней действием, а решение принимает приложение.
    pub playlist_scroll: f32,
    /// Играющий трек, к которому список уже прокручен и выделен (INV-5).
    ///
    /// По смене трека список прокручивается к новой строке и выделяет её
    /// (`docs/05-playlist.md` §4); поле не даёт повторной прокрутке
    /// сбросить выделение, когда трек не менялся (`RepeatOne`).
    pub followed_track: Option<TrackId>,
    /// Текст в поле поиска: значение поля — источник истины (INV-5).
    pub search_input: String,
    /// Момент последнего изменения текста поиска: по нему считается
    /// задержка применения (спека вехи §6).
    pub search_changed_at: Option<Instant>,
    /// Применённый поисковый запрос: `None` — фильтр выключен.
    ///
    /// Отличается от `search_input`, пока запрос ждёт задержки: счётчик
    /// показывает состояние применённого фильтра, а не того, что набрано.
    pub search_applied: Option<String>,
    /// Якорь выделения: строка, от которой считается диапазон `Shift+клик`
    /// и навигация с клавиатуры.
    ///
    /// Якорь живёт в состоянии, а не в модели плейлиста: модель знает только
    /// текущую выборку (INV-5, `docs/05-playlist.md` §8).
    pub selection_anchor: Option<TrackId>,
    /// Стек отмены структурных операций плейлиста.
    ///
    /// Отмена — действие интерфейса, а не свойство списка: стек живёт в
    /// приложении (`library::undo::UndoStack`).
    pub undo: UndoStack,
    /// Не удалось сохранить состояние: показать баннер.
    ///
    /// Флаг живёт в состоянии, а не в виджете (INV-5): баннер рисует
    /// приложение, а текст берётся из i18n (INV-9).
    pub session_save_failed: bool,
    /// Позиция, с которой надо начать воспроизведение, и трек, которому она
    /// принадлежит: восстановлена из сессии.
    ///
    /// Поле снимается при первой загрузке трека
    /// (`app/src/audio_client.rs`): продолжение с сохранённой точки
    /// одноразовое. Трек лежит рядом с позицией, чтобы она не досталась
    /// другому треку — пользователь мог выбрать его раньше.
    pub resume_position: Option<(TrackId, Duration)>,
    /// Позиция, с которой загружен текущий трек: её ждёт отчёт движка.
    ///
    /// Поле нужно для продолжения с сохранённой точки: движок сообщает о
    /// загрузке трека (`Event::Loaded`), и позиция оттуда — та, с которой
    /// просили грузить, а не ноль.
    pub pending_load_position: Option<Duration>,
    /// Состояние обхода каталога: идёт, отменён или не начат.
    pub scan: ScanState,
    /// Открытое контекстное меню строки плейлиста (D2, INV-5).
    pub context_menu: Option<ContextMenu>,
    /// Открытая карточка «Свойства» трека (D4, INV-5).
    pub properties: Option<TrackId>,
    /// Открыто подтверждение «Очистить список?» (D4, INV-5).
    pub clear_confirm: bool,
    /// Очередь «играть следующим»: треки, которые играют раньше порядка
    /// списка (D2). Расходуется при переходе к следующему треку.
    pub play_next: VecDeque<TrackId>,
    /// Открыто ли меню импорта в окне плейлиста.
    ///
    /// Меню открывает кнопка «+ ФАЙЛ/ПАПКА» (`docs/02-ui-spec.md`, §7).
    /// Флаг живёт в состоянии, а не в виджете: состояние — единственный
    /// источник истины для интерфейса (INV-5).
    pub import_menu: bool,
    /// Нативное окно ОС: открыто ли и что оно выбрало.
    ///
    /// Окно ОС — единственный источник выбора файлов и папок (ADR-0021):
    /// ответ приходит из отдельного потока, а UI-поток его забирает без
    /// блокировки (INV-4).
    pub dialog: NativeDialog,
    /// Кэш суммарной длительности плейлиста для O(1)-отрисовки счётчика (INV-10).
    pub total_duration_cache: Duration,
    /// Кэш суммарной длительности устарел и требует пересчёта.
    pub total_duration_dirty: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            density: Density::Cozy,
            system_dark: true,
            show_eq: true,
            show_playlist: true,
            show_about: false,
            about_tab: AboutTab::Hotkeys,
            focus_search: false,
            language: Language::Ru,
            energy_saving: false,
            geometry: WindowGeometry::default(),
            window_positions_supported: true,
            player_minimized: false,
            playlist_restore: None,
            dirty: false,
            drag: None,
            focused_window: None,
            transport: Transport::Stopped,
            position: Duration::ZERO,
            duration: None,
            volume: DEFAULT_VOLUME,
            muted: false,
            resampler_fast: false,
            gapless: true,
            eq: EqBands::default(),
            eq_focus: None,
            tooltip: None,
            eq_preset: Some(FLAT_PRESET.to_owned()),
            custom_presets: Vec::new(),
            eq_preset_menu: false,
            eq_preset_dialog: None,
            presets_dirty: false,
            preset_save_failed: false,
            underruns: 0,
            error: None,
            codec: None,
            sample_rate: None,
            channels: None,
            album_art: None,
            cover_revision: 0,
            cover_track: None,
            spectrum: [0.0; SPECTRUM_BINS],
            spectrum_updated: Instant::now(),
            spectrum_enabled: false,
            playlist: Playlist::new(),
            policy: PlaybackPolicy::default(),
            play_requested: false,
            seek_target: None,
            track_switched: false,
            previous_position: Duration::ZERO,
            ended: false,
            playlist_scroll: 0.0,
            followed_track: None,
            search_input: String::new(),
            search_changed_at: None,
            search_applied: None,
            selection_anchor: None,
            undo: UndoStack::new(),
            session_save_failed: false,
            resume_position: None,
            pending_load_position: None,
            dialog: NativeDialog::new(),
            scan: ScanState::Idle,
            import_menu: false,
            context_menu: None,
            properties: None,
            clear_confirm: false,
            play_next: VecDeque::new(),
            total_duration_cache: Duration::ZERO,
            total_duration_dirty: true,
        }
    }
}

/// Режим повтора из кода конфигурации: `off` / `all` / `one`
/// (docs/06-persistence.md, §3).
///
/// Неизвестное значение и пустая строка — выключенный повтор: конфигурация
/// читается, а не отбрасывается.
pub fn repeat_from_code(code: &str) -> RepeatMode {
    match code {
        "all" => RepeatMode::RepeatAll,
        "one" => RepeatMode::RepeatOne,
        _ => RepeatMode::Sequential,
    }
}

/// Код конфигурации для режима повтора.
pub fn repeat_code(mode: RepeatMode) -> &'static str {
    match mode {
        RepeatMode::Sequential => "off",
        RepeatMode::RepeatAll => "all",
        RepeatMode::RepeatOne => "one",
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
        Self::from_config_with_session(config, None)
    }

    /// Состояние из конфигурации и сохранённой сессии.
    ///
    /// Сессия применяется до файлов командной строки: `slate file.mp3`
    /// очищает список, и сохранённый плейлист ему мешать не должен
    /// (`docs/05-playlist.md` §2).
    pub fn from_config_with_session(config: &Config, session: Option<&Session>) -> Self {
        let mut state = Self {
            theme: ThemeMode::from_code(&config.ui.theme).unwrap_or(ThemeMode::System),
            density: Density::from_code(&config.ui.density).unwrap_or(Density::Cozy),
            show_eq: config.ui.show_eq,
            show_playlist: config.ui.show_playlist,
            language: Language::from_code(&config.ui.language),
            energy_saving: config.ui.energy_saving,
            geometry: WindowGeometry::from_config(config),
            // Правила воспроизведения переживают перезапуск (M5-R8, M5-R9,
            // docs/06-persistence.md, §3). Порядок воспроизведения — из
            // сессии: перемешанный порядок сохранён в ней как есть.
            volume: config.playback.volume,
            policy: PlaybackPolicy {
                repeat: repeat_from_code(&config.playback.repeat),
                shuffle: config.playback.shuffle,
            },
            resampler_fast: config.playback.resampler == "fast",
            gapless: config.playback.gapless,
            ..Self::default()
        };
        if let Some(session) = session {
            state.apply_session(session);
        }
        state.apply_startup();
        state
    }

    /// Снимок состояния для файла сессии.
    ///
    /// В файл кладутся плейлист, порядок воспроизведения, играющий трек и
    /// позиция (docs/06-persistence.md, §4). Играющий трек записывается
    /// индексом: при загрузке идентификаторы выдаются заново.
    pub fn to_session(&self) -> Session {
        let items = self
            .playlist
            .items()
            .iter()
            .map(|track| SessionItem {
                path: track.path.clone(),
                title: track.title.clone(),
                duration_ms: track
                    .duration
                    .map_or(0, |duration| duration.as_millis() as u64),
            })
            .collect();
        Session {
            schema_version: gladplayer_store::session::SESSION_SCHEMA_VERSION,
            playlist: PlaylistSession {
                current: self.playlist.current_index().map(|index| index as u32),
                position_ms: self.position.as_millis() as u64,
                order: self.playlist.order().to_vec(),
                items,
            },
            eq: EqSession {
                enabled: self.eq.enabled,
                preamp: self.eq.preamp_db,
                bands: self.eq.bands.to_vec(),
                preset: self.eq_preset.clone(),
            },
        }
    }

    /// Применить сохранённую сессию: плейлист, порядок, трек и позиция.
    ///
    /// Названия и длительности берутся из файла: до чтения тегов список
    /// показывает то, что было в прошлый раз, а не пустые строки. Позиция
    /// запоминается и в состоянии, и в `resume_position` — с неё
    /// воспроизведение продолжится.
    pub fn apply_session(&mut self, session: &Session) {
        self.apply_eq_session(&session.eq);
        let items = &session.playlist.items;
        if items.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = items.iter().map(|item| item.path.clone()).collect();
        let ids = self.playlist.extend(&paths);
        for (id, item) in ids.iter().zip(items) {
            let Some(track) = self.playlist.track_mut(*id) else {
                continue;
            };
            if !item.title.is_empty() {
                track.title = item.title.clone();
            }
            if item.duration_ms > 0 {
                track.duration = Some(Duration::from_millis(item.duration_ms));
            }
            // Название изменилось — слепок поиска пересобирается, иначе
            // фильтр искал бы по прежним полям.
            track.rebuild_search();
        }
        // Порядок воспроизведения — как в файле.
        self.playlist.set_order(&session.playlist.order);
        // Играющий трек и позиция: с них продолжится воспроизведение.
        let Some(current) = session.playlist.current else {
            return;
        };
        let Some(id) = ids.get(current as usize).copied() else {
            return;
        };
        self.playlist.set_current(id);
        let position = Duration::from_millis(session.playlist.position_ms);
        self.position = position;
        self.duration = items
            .get(current as usize)
            .filter(|item| item.duration_ms > 0)
            .map(|item| Duration::from_millis(item.duration_ms));
        self.resume_position = Some((id, position));
    }

    /// Применить сохранённый эквалайзер: значения в допустимом диапазоне.
    ///
    /// Файл мог быть правлен руками: не-конечное значение и выход за
    /// диапазон не должны попасть в DSP (`docs/06-persistence.md`, §4).
    fn apply_eq_session(&mut self, eq: &EqSession) {
        let db = |value: f32, range_db: f32| {
            if value.is_finite() {
                value.clamp(-range_db, range_db)
            } else {
                0.0
            }
        };
        let mut bands = [0.0; BAND_COUNT];
        for (index, band) in bands.iter_mut().enumerate() {
            *band = db(eq.bands.get(index).copied().unwrap_or(0.0), BAND_RANGE_DB);
        }
        self.eq = EqBands {
            enabled: eq.enabled,
            preamp_db: db(eq.preamp, PREAMP_RANGE_DB),
            bands,
        };
        let flat = self.eq.preamp_db == 0.0 && self.eq.bands.iter().all(|band| *band == 0.0);
        self.eq_preset = match &eq.preset {
            Some(name) => Some(name.clone()),
            None if flat => Some(FLAT_PRESET.to_owned()),
            None => None,
        };
    }

    /// Имена пресетов для меню: встроенные, затем пользовательские.
    pub fn preset_names(&self) -> Vec<String> {
        builtin_presets()
            .iter()
            .map(|preset| preset.name.to_owned())
            .chain(self.custom_presets.iter().map(|preset| preset.name.clone()))
            .collect()
    }

    /// Выбрать пресет по имени: применить preamp и полосы целиком.
    ///
    /// Флаг `enabled` не меняется (D2). Неизвестное имя — `false`.
    pub fn select_preset(&mut self, name: &str) -> bool {
        let Some((preamp_db, bands)) = preset_values(name, &self.custom_presets) else {
            return false;
        };
        let canonical = if find_builtin(name).is_some() {
            name.to_owned()
        } else {
            self.custom_presets
                .iter()
                .find(|preset| preset.name == name)
                .map_or_else(|| name.to_owned(), |preset| preset.name.clone())
        };
        self.eq.preamp_db = preamp_db;
        self.eq.bands = bands;
        self.eq_preset = Some(canonical);
        self.eq_preset_menu = false;
        true
    }

    /// Выбрать пресет по номеру в `preset_names`.
    pub fn select_preset_index(&mut self, index: usize) -> bool {
        let Some(name) = self.preset_names().get(index).cloned() else {
            return false;
        };
        self.select_preset(&name)
    }

    /// Сверить выбранное имя с текущими значениями (D7).
    ///
    /// Если имени нет среди пресетов или значения разошлись с его
    /// определением, выбор становится «Свой» (`None`), а значения остаются.
    pub fn resolve_eq_preset(&mut self) {
        let Some(name) = self.eq_preset.clone() else {
            return;
        };
        if !values_match(
            &name,
            self.eq.preamp_db,
            &self.eq.bands,
            &self.custom_presets,
        ) {
            self.eq_preset = None;
        }
    }

    /// Открыть диалог «Сохранить как…» с предложенным именем.
    pub fn open_save_dialog(&mut self, default_name: String) {
        self.eq_preset_dialog = Some(EqPresetDialog {
            name: default_name,
            error: None,
        });
        let error = self.save_dialog_error();
        if let Some(dialog) = &mut self.eq_preset_dialog {
            dialog.error = error;
        }
    }

    /// Изменить имя в диалоге и пересчитать ошибку.
    pub fn set_save_dialog_name(&mut self, name: String) {
        if let Some(dialog) = &mut self.eq_preset_dialog {
            dialog.name = name;
        }
        let error = self.save_dialog_error();
        if let Some(dialog) = &mut self.eq_preset_dialog {
            dialog.error = error;
        }
    }

    /// Ошибка имени в открытом диалоге: `None` — можно сохранять.
    pub fn save_dialog_error(&self) -> Option<PresetNameError> {
        let dialog = self.eq_preset_dialog.as_ref()?;
        match validate_preset_name(&dialog.name) {
            Err(error) => Some(error),
            Ok(name) => {
                let lowered = name.to_lowercase();
                let exists = self
                    .custom_presets
                    .iter()
                    .any(|preset| preset.name.to_lowercase() == lowered);
                if !exists && self.custom_presets.len() >= MAX_PRESETS {
                    Some(PresetNameError::Limit)
                } else {
                    None
                }
            }
        }
    }

    /// Сохранить текущие значения как пользовательский пресет.
    ///
    /// При ошибке диалог остаётся открытым с текстом ошибки. При успехе
    /// сохранённый пресет выбирается, меню и диалог закрываются, список
    /// помечается к фоновой записи.
    pub fn confirm_save_dialog(&mut self) -> bool {
        let Some(dialog) = self.eq_preset_dialog.as_ref() else {
            return false;
        };
        let raw_name = dialog.name.clone();
        if let Some(error) = self.save_dialog_error() {
            if let Some(dialog) = &mut self.eq_preset_dialog {
                dialog.error = Some(error);
            }
            return false;
        }
        let preamp_db = self.eq.preamp_db;
        let bands = self.eq.bands;
        match upsert_custom_preset(&mut self.custom_presets, &raw_name, preamp_db, bands) {
            Ok(name) => {
                self.eq_preset = Some(name);
                self.eq_preset_dialog = None;
                self.eq_preset_menu = false;
                self.presets_dirty = true;
                true
            }
            Err(error) => {
                if let Some(dialog) = &mut self.eq_preset_dialog {
                    dialog.error = Some(error);
                }
                false
            }
        }
    }

    /// Закрыть диалог без сохранения: меню остаётся.
    pub fn cancel_save_dialog(&mut self) {
        self.eq_preset_dialog = None;
    }

    /// Удалить выбранный пользовательский пресет (D6).
    ///
    /// Значения и `enabled` не меняются, выбор становится «Свой».
    pub fn delete_selected_preset(&mut self) -> bool {
        let Some(name) = self.eq_preset.clone() else {
            return false;
        };
        if !self.selected_preset_is_custom() {
            return false;
        }
        if !remove_custom_preset(&mut self.custom_presets, &name) {
            return false;
        }
        self.eq_preset = None;
        self.presets_dirty = true;
        true
    }

    /// Выбран ли пользовательский пресет.
    pub fn selected_preset_is_custom(&self) -> bool {
        let Some(name) = &self.eq_preset else {
            return false;
        };
        self.custom_presets
            .iter()
            .any(|preset| &preset.name == name)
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

    /// Пометить кэш суммарной длительности плейлиста устаревшим (INV-10).
    pub fn invalidate_total_duration(&mut self) {
        self.total_duration_dirty = true;
    }

    /// Суммарная длительность треков плейлиста (O(1) в отрисовке, INV-10).
    pub fn total_duration(&mut self) -> Duration {
        if self.total_duration_dirty {
            self.total_duration_cache = self
                .playlist
                .items()
                .iter()
                .filter_map(|track| track.duration)
                .sum();
            self.total_duration_dirty = false;
        }
        self.total_duration_cache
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
            self.prune_play_next();
            self.position = Duration::ZERO;
            self.duration = None;
            self.codec = None;
            self.sample_rate = None;
            self.channels = None;
            self.resume_position = None;
        }
        let ids = self.playlist.extend(&startup.files);
        self.total_duration_dirty = true;
        if self.playlist.current().is_none() {
            let Some(id) = ids.first() else {
                return;
            };
            self.playlist.set_current(*id);
            self.play_requested = true;
        }
    }

    /// Применить пачку прочитанных тегов к плейлисту.
    ///
    /// Состояние файла — по результату чтения: файл недоступен —
    /// `Missing`, формат не тот — `Unsupported`, теги прочитаны — `Ok`
    /// (спека вехи §5.2, `docs/05-playlist.md` §3). Пока состояние
    /// `Unknown`, у трека имя файла, а вместо длительности — прочерк.
    ///
    /// Название, исполнитель и альбом из тега заменяют прежние: изменилось
    /// название — слепок поиска пересобирается, иначе фильтр искал бы по
    /// старым полям (`library::playlist::Track::rebuild_search`).
    pub fn apply_tag_batch(&mut self, batch: &TagBatch) {
        let mut changed = false;
        let mut duration_changed = false;
        for (id, result) in &batch.items {
            let Some(track) = self.playlist.track_mut(*id) else {
                // Трека уже нет в списке: результат некуда положить.
                continue;
            };
            match result {
                Ok(info) => {
                    if let Some(title) = &info.title {
                        track.title = title.clone();
                        changed = true;
                    }
                    if let Some(artist) = &info.artist {
                        track.artist = Some(artist.clone());
                        changed = true;
                    }
                    if let Some(album) = &info.album {
                        track.album = Some(album.clone());
                        changed = true;
                    }
                    if let Some(duration) = info.duration {
                        track.duration = Some(duration);
                        duration_changed = true;
                    }
                    if info.sample_rate.is_some() {
                        track.sample_rate = info.sample_rate;
                    }
                    if info.channels.is_some() {
                        track.channels = info.channels;
                    }
                    if info.bitrate.is_some() {
                        track.bitrate = info.bitrate;
                    }
                    track.state = TrackState::Ok;
                    track.rebuild_search();
                }
                Err(TagError::Io(_)) => track.state = TrackState::Missing,
                Err(TagError::Unsupported(_)) => track.state = TrackState::Unsupported,
            }
        }
        if duration_changed {
            self.total_duration_dirty = true;
        }
        if changed {
            // Поля трека изменились: видимый срез мог измениться тоже —
            // пересчёт один раз на пачку, а не на каждый трек.
            self.playlist.recompute_visible();
        }
    }

    /// Прокрутить список плейлиста на дельту колеса.
    ///
    /// Знак дельты egui: положительная `y` двигает содержимое вниз, поэтому
    /// смещение уменьшается — как в `egui::ScrollArea`. Дельта не округляется:
    /// смещение меняется плавно, без рывков.
    ///
    /// Смещение ограничено полной высотой содержимого
    /// (`docs/05-playlist.md`, §4): прокрутить дальше последней строки
    /// нельзя.
    pub fn scroll_playlist(&mut self, delta: f32, content_height: f32, list_height: f32) {
        self.playlist_scroll -= delta;
        self.clamp_playlist_scroll(content_height, list_height);
    }

    /// Ждёт ли список перехода к новому играющему треку.
    ///
    /// Корневой проход спрашивает это, чтобы разбудить окно плейлиста: сама
    /// прокрутка считается в кадре плейлиста по фактической высоте списка
    /// (`follow_current_track`).
    pub fn current_track_changed(&self) -> bool {
        self.playlist
            .current()
            .map(|track| track.id)
            .is_some_and(|id| self.followed_track != Some(id))
    }

    /// Проследить за сменой играющего трека: выделить и прокрутить к нему.
    ///
    /// Нужно при окончании трека, переходе «вперёд»/«назад», выборе из
    /// медиа-виджета и двойном клике по строке (`docs/05-playlist.md` §4):
    /// новая строка должна быть видна в окне и выделена. Трек, скрытый
    /// активным фильтром, не выделяется: прокрутить к нему некуда, а
    /// выделение скрытой строки сбило бы операции над видимым списком.
    ///
    /// `row_height` — высота строки, `list_height` — высота области списка,
    /// px. `true` — состояние изменилось и нужен кадр.
    pub fn follow_current_track(&mut self, row_height: f32, list_height: f32) -> bool {
        let Some(id) = self.playlist.current().map(|track| track.id) else {
            return false;
        };
        if self.followed_track == Some(id) {
            return false;
        }
        self.followed_track = Some(id);
        let Some(position) = self.visible_position(id) else {
            return false;
        };
        self.playlist.select(id);
        self.selection_anchor = Some(id);
        if row_height > 0.0 && list_height > 0.0 {
            let top = position as f32 * row_height;
            let bottom = top + row_height;
            let target = if top < self.playlist_scroll {
                top
            } else if bottom > self.playlist_scroll + list_height {
                bottom - list_height
            } else {
                self.playlist_scroll
            };
            let content_height = self.playlist.visible().len() as f32 * row_height;
            let max = (content_height - list_height).max(0.0);
            self.playlist_scroll = target.clamp(0.0, max);
        }
        true
    }

    /// Ограничить смещение прокрутки полной высотой содержимого.
    ///
    /// Нужно не только при прокрутке: список мог сократиться (фильтр,
    /// удаление), а окно — изменить размер, и тогда прежнее смещение
    /// окажется за пределами содержимого.
    pub fn clamp_playlist_scroll(&mut self, content_height: f32, list_height: f32) {
        let max = (content_height - list_height).max(0.0);
        self.playlist_scroll = self.playlist_scroll.clamp(0.0, max);
    }

    /// Изменился текст в поле поиска.
    ///
    /// Запрос запоминается сразу, а применяется с задержкой: пока идёт
    /// ожидание, список остаётся прежним (`docs/05-playlist.md` §5).
    pub fn set_search_input(&mut self, text: String) {
        if text == self.search_input {
            return;
        }
        self.search_input = text;
        self.search_changed_at = Some(Instant::now());
    }

    /// Сколько осталось ждать до применения поиска: `None` — пора применять.
    ///
    /// `None` бывает и когда ждать нечего: запрос уже применён.
    pub fn pending_search_delay(&self) -> Option<Duration> {
        let changed_at = self.search_changed_at?;
        self.search_delay(changed_at)
    }

    /// Применить поисковый запрос, если пришло время.
    ///
    /// Задержка — 120 мс после последнего изменения; в списке меньше
    /// 2 000 треков поиск применяется сразу (`docs/05-playlist.md` §5).
    /// Возвращает `true`, если запрос применён.
    pub fn apply_pending_search(&mut self) -> bool {
        let Some(changed_at) = self.search_changed_at else {
            return false;
        };
        if self.search_delay(changed_at).is_some() {
            return false;
        }
        self.search_changed_at = None;
        self.apply_search();
        true
    }

    /// Задержка до применения поиска: `None` — применять сейчас.
    fn search_delay(&self, changed_at: Instant) -> Option<Duration> {
        if self.playlist.len() < SEARCH_INSTANT_LIMIT {
            return None;
        }
        let elapsed = changed_at.elapsed();
        if elapsed >= SEARCH_DEBOUNCE {
            return None;
        }
        Some(SEARCH_DEBOUNCE - elapsed)
    }

    /// Применить запрос к плейлисту.
    ///
    /// Фильтр активен, если в запросе есть слова: пустой запрос фильтр
    /// выключает, и список становится полным (`library::filter::Filter`).
    ///
    /// Смена фильтра сбрасывает прокрутку в начало, а играющий трек
    /// сохраняется по `TrackId` и не прокручивается в видимую область
    /// (`docs/05-playlist.md` §4).
    fn apply_search(&mut self) {
        let query = self.search_input.clone();
        let active = gladplayer_library::filter::Filter::new(&query).is_some();
        self.playlist.set_filter(Some(&query));
        self.search_applied = active.then_some(query);
        self.playlist_scroll = 0.0;
    }

    /// Выделение по клику: обычный клик — одна строка, `Ctrl` — точечно,
    /// `Shift` — диапазон (`docs/02-ui-spec.md`, §4.1).
    ///
    /// Якорь выделения обновляется на каждом клике: от него считается
    /// следующий диапазон и навигация с клавиатуры.
    pub fn select_row(&mut self, id: TrackId, index: u32, modifiers: Modifiers) {
        if modifiers.shift {
            self.select_range(id, index);
        } else if is_multi_select(modifiers) {
            self.playlist.toggle(id);
            self.selection_anchor = Some(id);
        } else {
            self.playlist.select(id);
            self.selection_anchor = Some(id);
        }
    }

    /// Диапазон выделения: от якоря до строки клика по видимому срезу.
    ///
    /// Срез — видимый, а не весь список: под фильтром иначе выделились бы не
    /// те треки (`docs/02-ui-spec.md`, §4.1).
    fn select_range(&mut self, id: TrackId, index: u32) {
        let Some(anchor) = self.selection_anchor else {
            // Якоря нет — выделяем одну строку.
            self.playlist.select(id);
            self.selection_anchor = Some(id);
            return;
        };
        let Some(anchor_position) = self.visible_position(anchor) else {
            // Якорь вне видимого среза: диапазона нет — выделяем одну строку.
            self.playlist.select(id);
            self.selection_anchor = Some(id);
            return;
        };
        let end = index as usize;
        let start = anchor_position.min(end);
        let stop = anchor_position.max(end);
        let ids = self.visible_ids(start..=stop);
        if !ids.is_empty() {
            // Пакетное выделение за O(K log K) вместо цикла по `toggle`.
            self.playlist.select_many(ids);
        }
        self.selection_anchor = Some(id);
    }

    /// Позиция трека в видимом срезе за `O(log N)` (INV-10).
    pub fn visible_position(&self, id: TrackId) -> Option<usize> {
        let item_index = self.playlist.position_of(id)? as u32;
        self.playlist.visible().binary_search(&item_index).ok()
    }

    /// Идентификаторы видимого среза в диапазоне позиций.
    fn visible_ids(&self, range: RangeInclusive<usize>) -> Vec<TrackId> {
        self.playlist
            .visible()
            .iter()
            .enumerate()
            .filter(|(position, _)| range.contains(position))
            .filter_map(|(_, index)| {
                self.playlist
                    .items()
                    .get(*index as usize)
                    .map(|track| track.id)
            })
            .collect()
    }

    /// Навигация с клавиатуры: переместить выделение.
    ///
    /// Двигаться некуда — выделение остаётся прежним.
    pub fn move_selection(&mut self, id: Option<TrackId>) {
        let Some(id) = id else {
            return;
        };
        self.playlist.select(id);
        self.selection_anchor = Some(id);
    }

    /// Куда перемещать выделение с клавиатуры: цели для `↑`/`↓`,
    /// `PageUp`/`PageDown`, `Home`/`End` (спека вехи, §10.3).
    ///
    /// Цели считаются по видимому срезу: под фильтром навигация идёт по
    /// видимым строкам, как и диапазон `Shift+клик`. `rows_per_page` — число
    /// строк на экране.
    pub fn playlist_nav(&self, rows_per_page: usize) -> PlaylistNav {
        let visible = self.playlist.visible();
        let id_at = |position: usize| -> Option<TrackId> {
            let index = *visible.get(position)? as usize;
            self.playlist.items().get(index).map(|track| track.id)
        };
        let position = self
            .selection_anchor
            .and_then(|anchor| self.visible_position(anchor));
        let (prev, next, page_up, page_down) = match position {
            Some(position) => (
                position.checked_sub(1).and_then(id_at),
                id_at(position + 1),
                // Страница вверх/вниз — с упором в край: с середины списка
                // шаг вверх ведёт к первой строке, а не пропадает.
                id_at(position.saturating_sub(rows_per_page)),
                id_at((position + rows_per_page).min(visible.len().saturating_sub(1))),
            ),
            // Выделения нет: шаг вниз выбирает первую строку.
            None => (None, id_at(0), None, id_at(0)),
        };
        PlaylistNav {
            prev,
            next,
            first: id_at(0),
            last: id_at(visible.len().saturating_sub(1)),
            page_up,
            page_down,
        }
    }

    /// Выделить всё: `Ctrl+A` и кнопка «ВСЕ».
    pub fn select_all(&mut self) {
        self.playlist.select_all();
    }

    /// Открыть контекстное меню строки: ПКМ сначала выделяет строку (D2).
    ///
    /// Если строка уже в выделении, выделение сохраняется — так работают
    /// групповые операции.
    pub fn open_context_menu(&mut self, id: TrackId, index: u32, pos: Pos2) {
        if !self.playlist.is_selected(id) {
            self.playlist.select(id);
            self.selection_anchor = Some(id);
        }
        self.import_menu = false;
        self.context_menu = Some(ContextMenu {
            track: id,
            index,
            pos,
        });
    }

    /// Закрыть контекстное меню строки.
    pub fn close_context_menu(&mut self) {
        self.context_menu = None;
    }

    /// Открыть карточку «Свойства» трека (D4).
    pub fn open_properties(&mut self, id: TrackId) {
        if self.playlist.track(id).is_some() {
            self.properties = Some(id);
        }
        self.context_menu = None;
    }

    /// Закрыть карточку «Свойства».
    pub fn close_properties(&mut self) {
        self.properties = None;
    }

    /// Открыть подтверждение очистки списка (D4).
    pub fn open_clear_confirm(&mut self) {
        if !self.playlist.is_empty() {
            self.clear_confirm = true;
        }
        self.context_menu = None;
    }

    /// Отменить подтверждение очистки списка.
    pub fn cancel_clear_confirm(&mut self) {
        self.clear_confirm = false;
    }

    /// Задать или очистить обложку, выдав новому изображению свежий ключ кэша.
    pub fn set_album_art(&mut self, image: Option<CoverImage>) {
        self.album_art = image.map(|image| {
            self.cover_revision = self.cover_revision.wrapping_add(1);
            // `u64::MAX` в виджете проигрывателя зарезервирован за логотипом.
            if self.cover_revision == u64::MAX {
                self.cover_revision = 0;
            }
            AlbumArt {
                key: self.cover_revision,
                image,
            }
        });
    }

    /// Очистить список с записью в стек отмены (D4).
    ///
    /// Очередь, позиция и состояние перехода сбрасываются; `true` — список
    /// был непуст и очищен. Отмена — `Ctrl+Z` через `undo_last`.
    pub fn clear_playlist(&mut self) -> bool {
        let cleared = !self.playlist.is_empty();
        if cleared {
            let _ = self.undo.clear_playlist(&mut self.playlist);
            self.play_next.clear();
            self.selection_anchor = None;
            self.position = Duration::ZERO;
            self.duration = None;
            self.codec = None;
            self.sample_rate = None;
            self.channels = None;
            self.underruns = 0;
            self.followed_track = None;
            self.album_art = None;
            self.cover_track = None;
            self.pending_load_position = None;
            self.seek_target = None;
            self.track_switched = false;
            self.ended = false;
            self.resume_position = None;
            self.playlist_scroll = 0.0;
            self.transport = Transport::Stopped;
            self.total_duration_cache = Duration::ZERO;
            self.total_duration_dirty = false;
        }
        self.clear_confirm = false;
        self.context_menu = None;
        cleared
    }

    /// Поставить трек следующим в очередь (D2).
    ///
    /// Текущий и отсутствующий трек не добавляются; повторное добавление
    /// не дублирует.
    pub fn enqueue_play_next(&mut self, id: TrackId) {
        if Some(id) == self.playlist.current().map(|track| track.id) {
            return;
        }
        if self.playlist.track(id).is_none() {
            return;
        }
        if self.play_next.contains(&id) {
            return;
        }
        self.play_next.push_back(id);
    }

    /// Убрать из очереди треки, которых нет в списке, и текущий трек.
    pub fn prune_play_next(&mut self) {
        let current = self.playlist.current().map(|track| track.id);
        let mut kept = VecDeque::with_capacity(self.play_next.len());
        while let Some(id) = self.play_next.pop_front() {
            if Some(id) != current && self.playlist.track(id).is_some() && !kept.contains(&id) {
                kept.push_back(id);
            }
        }
        self.play_next = kept;
    }

    /// Убрать выделенное из списка: файлы на диске не трогаются, отмена —
    /// `Ctrl+Z` (`docs/05-playlist.md`, §8).
    pub fn remove_selected(&mut self) {
        let ids = self.playlist.selected_ids();
        if ids.is_empty() {
            return;
        }
        self.undo.remove_tracks(&mut self.playlist, &ids);
        self.total_duration_dirty = true;
        self.drop_lost_anchor();
        self.prune_play_next();
    }

    /// Добавить файлы в плейлист: в конец или на позицию строки видимого списка.
    ///
    /// `index` — номер строки *видимого* среза, под которой файлы встают;
    /// `None` — в конец списка. Файлы, брошенные между строками, встают в
    /// точку дропа, остальные — в конец (`docs/05-playlist.md` §2).
    ///
    /// Возвращает идентификаторы добавленных треков: по ним приложение
    /// запрашивает теги.
    pub fn add_files(&mut self, paths: &[PathBuf], index: Option<u32>) -> Vec<TrackId> {
        if paths.is_empty() {
            return Vec::new();
        }
        let position = match index {
            Some(row) => self
                .playlist
                .visible()
                .get(row as usize)
                .map(|item| *item as usize)
                .unwrap_or(self.playlist.len()),
            None => self.playlist.len(),
        };
        self.total_duration_dirty = true;
        self.playlist.insert_paths_at(position, paths)
    }

    /// Начать обход каталога: кнопка подвала «+ ФАЙЛ/ПАПКА» превращается в «Отмена».
    pub fn start_scan(&mut self) {
        self.scan = ScanState::Running;
        // Меню импорта закрывается: на месте кнопки теперь «Отмена».
        self.close_import_menu();
    }

    /// Обход закончился или отменён: состояние снова пустое.
    pub fn finish_scan(&mut self) {
        self.scan = ScanState::Idle;
    }

    /// Открыть или закрыть меню импорта: его показывает кнопка «+ ФАЙЛ/ПАПКА»
    /// (`docs/02-ui-spec.md`, §7).
    pub fn toggle_import_menu(&mut self) {
        self.import_menu = !self.import_menu;
    }

    /// Закрыть меню импорта: пункт выбран, меню больше не нужно.
    pub fn close_import_menu(&mut self) {
        self.import_menu = false;
    }

    /// Отменить последнее структурное действие: `false` — отменять нечего.
    pub fn undo_last(&mut self) -> bool {
        let undone = self.undo.undo(&mut self.playlist);
        if undone {
            self.total_duration_dirty = true;
            self.drop_lost_anchor();
            self.prune_play_next();
        }
        undone
    }

    /// Переставить строку: перетаскивание (`docs/05-playlist.md`, §8).
    pub fn move_row(&mut self, from: u32, to: u32) {
        self.undo
            .move_row(&mut self.playlist, VisibleRow(from), VisibleRow(to));
    }

    /// Играть выделенное: `Enter` — первый выделенный трек в порядке списка.
    ///
    /// Трек становится играющим: прежний уходит в историю переходов.
    pub fn play_selected(&mut self) -> Option<TrackId> {
        let id = self.first_selected()?;
        self.playlist.set_current(id);
        Some(id)
    }

    /// Играть трек: двойной клик по строке.
    pub fn play_track(&mut self, id: TrackId) {
        self.playlist.set_current(id);
    }

    /// Первый выделенный трек в порядке списка.
    fn first_selected(&self) -> Option<TrackId> {
        let selected: HashSet<TrackId> = self.playlist.selected_ids().into_iter().collect();
        self.playlist
            .items()
            .iter()
            .find(|track| selected.contains(&track.id))
            .map(|track| track.id)
    }

    /// Якорь выделения снимается, если трека больше нет в списке.
    fn drop_lost_anchor(&mut self) {
        let anchor = self.selection_anchor;
        if let Some(anchor) = anchor
            && self.playlist.position_of(anchor).is_none()
        {
            self.selection_anchor = None;
        }
    }
}

/// Клавиша мультивыделения: `Ctrl` (на macOS — `⌘`).
///
/// На macOS `Ctrl` — вторичная кнопка мыши, поэтому там мультивыделение
/// делает `⌘`.
fn is_multi_select(modifiers: Modifiers) -> bool {
    modifiers.ctrl || modifiers.command
}

/// Замок состояния.
///
/// Отравленный замок не должен ронять приложение: берём внутреннее значение
/// и продолжаем работу (docs/08-quality.md, §5 — приложение не падает).
pub fn lock(state: &SharedState) -> MutexGuard<'_, AppState> {
    state.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladplayer_library::TrackId;
    use gladplayer_library::tags::TagInfo;
    use std::path::Path;

    /// Состояние с одним треком: путь `/music/one.mp3`.
    fn state_with_track() -> (AppState, TrackId) {
        let mut state = AppState::default();
        let id = state.playlist.push(Path::new("/music/one.mp3"));
        (state, id)
    }

    /// Пачка с одним успешным результатом чтения.
    fn batch(id: TrackId, info: TagInfo) -> TagBatch {
        TagBatch {
            items: vec![(id, Ok(info))],
        }
    }

    /// Конфигурация переносит энергосбережение в состояние (ADR-0026).
    #[test]
    fn from_config_carries_energy_saving() {
        let mut config = gladplayer_store::Config::default();
        config.ui.energy_saving = true;

        let state = AppState::from_config(&config);

        assert!(state.energy_saving);
        assert!(!AppState::default().energy_saving);
    }

    /// Конфигурация переносит правила воспроизведения в состояние (M5-R8,
    /// M5-R9, docs/06-persistence.md, §3): громкость, shuffle, режим повтора,
    /// ресемплер и gapless переживают перезапуск.
    #[test]
    fn from_config_carries_playback_policy() {
        let mut config = gladplayer_store::Config::default();
        config.playback.volume = 0.35;
        config.playback.shuffle = true;
        config.playback.repeat = "one".to_owned();
        config.playback.resampler = "fast".to_owned();
        config.playback.gapless = false;

        let state = AppState::from_config(&config);

        assert_eq!(state.volume, 0.35);
        assert!(state.policy.shuffle);
        assert_eq!(state.policy.repeat, RepeatMode::RepeatOne);
        assert!(state.resampler_fast);
        assert!(!state.gapless);

        let fresh = AppState::from_config(&gladplayer_store::Config::default());
        assert_eq!(fresh.volume, 0.68, "громкость по умолчанию — как в макете");
        assert!(
            !fresh.policy.shuffle,
            "по умолчанию перемешивание выключено"
        );
        assert_eq!(fresh.policy.repeat, RepeatMode::Sequential);
        assert!(!fresh.resampler_fast, "по умолчанию качественный ресемплер");
        assert!(fresh.gapless, "по умолчанию gapless включён");
    }

    /// Теги прочитаны: трек наполняется и становится `Ok`.
    #[test]
    fn tag_batch_fills_the_track() {
        let (mut state, id) = state_with_track();

        state.apply_tag_batch(&batch(
            id,
            TagInfo {
                title: Some("Название".to_owned()),
                artist: Some("Исполнитель".to_owned()),
                album: Some("Альбом".to_owned()),
                duration: Some(Duration::from_secs(120)),
                ..TagInfo::default()
            },
        ));

        let track = state.playlist.track(id).expect("трек в списке");
        assert_eq!(track.title, "Название");
        assert_eq!(track.artist.as_deref(), Some("Исполнитель"));
        assert_eq!(track.album.as_deref(), Some("Альбом"));
        assert_eq!(track.duration, Some(Duration::from_secs(120)));
        assert_eq!(track.state, TrackState::Ok);
    }

    /// Название из тега попадает в слепок поиска: по нему трек находится.
    #[test]
    fn tag_batch_rebuilds_the_search_snapshot() {
        let (mut state, id) = state_with_track();

        state.apply_tag_batch(&batch(
            id,
            TagInfo {
                title: Some("Ваймар".to_owned()),
                ..TagInfo::default()
            },
        ));
        state.playlist.set_filter(Some("ваймар"));

        assert_eq!(
            state.playlist.visible().len(),
            1,
            "трек найден по названию из тега"
        );
    }

    /// Файл недоступен: трек помечается `Missing`.
    #[test]
    fn io_error_marks_the_track_as_missing() {
        let (mut state, id) = state_with_track();

        state.apply_tag_batch(&TagBatch {
            items: vec![(id, Err(TagError::Io("файла нет".to_owned())))],
        });

        let track = state.playlist.track(id).expect("трек в списке");
        assert_eq!(track.state, TrackState::Missing);
    }

    /// Формат не тот: трек помечается `Unsupported`.
    #[test]
    fn unsupported_error_marks_the_track_as_unsupported() {
        let (mut state, id) = state_with_track();

        state.apply_tag_batch(&TagBatch {
            items: vec![(id, Err(TagError::Unsupported("формат".to_owned())))],
        });

        let track = state.playlist.track(id).expect("трек в списке");
        assert_eq!(track.state, TrackState::Unsupported);
    }

    /// Трека уже нет в списке: результат не ломает состояние.
    #[test]
    fn removed_track_is_ignored() {
        let (mut state, id) = state_with_track();
        state.playlist.remove(&[id]);

        state.apply_tag_batch(&batch(
            id,
            TagInfo {
                title: Some("Название".to_owned()),
                ..TagInfo::default()
            },
        ));

        assert!(state.playlist.is_empty());
    }

    /// Тег без длительности: известная длительность не теряется.
    ///
    /// Длительность из движка дописывается в трек только когда её ещё нет
    /// (спека вехи §5.3).
    #[test]
    fn a_tag_without_duration_keeps_the_known_one() {
        let (mut state, id) = state_with_track();
        state
            .playlist
            .track_mut(id)
            .expect("трек в списке")
            .duration = Some(Duration::from_secs(90));

        state.apply_tag_batch(&batch(
            id,
            TagInfo {
                title: Some("Название".to_owned()),
                ..TagInfo::default()
            },
        ));

        let track = state.playlist.track(id).expect("трек в списке");
        assert_eq!(track.duration, Some(Duration::from_secs(90)));
    }

    /// Колесо вниз: смещение растёт. Знак дельты egui: положительная `y`
    /// двигает содержимое вниз, поэтому смещение уменьшается.
    #[test]
    fn scrolling_down_moves_the_offset_forward() {
        let mut state = AppState::default();

        state.scroll_playlist(-24.0, 1000.0, 200.0);

        assert_eq!(state.playlist_scroll, 24.0, "смещение выросло");
    }

    /// Колесо вверх: смещение уменьшается и не уходит в минус.
    #[test]
    fn scrolling_up_stops_at_the_top() {
        let mut state = AppState {
            playlist_scroll: 10.0,
            ..AppState::default()
        };

        state.scroll_playlist(24.0, 1000.0, 200.0);

        assert_eq!(state.playlist_scroll, 0.0, "выше начала не прокрутить");
    }

    /// Смещение ограничено полной высотой содержимого: ниже последней строки
    /// список не прокручивается (`docs/05-playlist.md`, §4).
    #[test]
    fn scrolling_stops_at_the_content_end() {
        let mut state = AppState::default();

        state.scroll_playlist(-1000.0, 1000.0, 200.0);

        assert_eq!(state.playlist_scroll, 800.0, "смещение у полной высоты");
    }

    /// Список сократился — прежнее смещение больше не годится.
    #[test]
    fn a_shrunken_list_pulls_the_offset_back() {
        let mut state = AppState {
            playlist_scroll: 500.0,
            ..AppState::default()
        };

        state.clamp_playlist_scroll(300.0, 200.0);

        assert_eq!(state.playlist_scroll, 100.0, "смещение в границах списка");
    }

    /// Новый играющий трек ниже окна: список прокручивается к нему и
    /// выделяет его (`docs/05-playlist.md` §4).
    #[test]
    fn a_new_current_track_scrolls_into_view_and_is_selected() {
        let mut state = state_with_tracks(20);
        let target = state.playlist.items()[15].id;
        state.playlist.set_current(target);

        assert!(state.current_track_changed(), "смена трека замечена");
        let changed = state.follow_current_track(28.0, 280.0);

        assert!(changed, "следование изменило состояние");
        assert!(!state.current_track_changed(), "трек уже прослежен");
        // Строка 15: 15*28=420..448, окно 280 — сдвиг 448-280=168.
        assert_eq!(state.playlist_scroll, 168.0, "строка не попала в окно");
        assert!(state.playlist.is_selected(target), "новый трек не выделен");
        assert_eq!(state.selection_anchor, Some(target), "якорь не на треке");
    }

    /// Новый трек выше окна: прокрутка возвращает строку у верха.
    #[test]
    fn a_new_current_track_above_the_viewport_scrolls_up() {
        let mut state = state_with_tracks(20);
        state.playlist_scroll = 300.0;
        let target = state.playlist.items()[2].id;
        state.playlist.set_current(target);

        let changed = state.follow_current_track(28.0, 280.0);

        assert!(changed, "следование изменило состояние");
        assert_eq!(state.playlist_scroll, 56.0, "строка не встала у верха");
    }

    /// Трек уже виден: прокрутка не дёргается, выделение обновляется.
    #[test]
    fn a_visible_current_track_is_selected_without_scrolling() {
        let mut state = state_with_tracks(20);
        let target = state.playlist.items()[2].id;
        state.playlist.set_current(target);

        let changed = state.follow_current_track(28.0, 280.0);

        assert!(changed, "следование изменило состояние");
        assert_eq!(state.playlist_scroll, 0.0, "видимая строка — без прокрутки");
        assert!(state.playlist.is_selected(target), "трек не выделен");
    }

    /// Повтор того же трека (`RepeatOne`) не сбрасывает выделение и
    /// прокрутку пользователя.
    #[test]
    fn repeat_one_does_not_reset_selection() {
        let mut state = state_with_tracks(20);
        let target = state.playlist.items()[10].id;
        let other = state.playlist.items()[0].id;
        state.playlist.set_current(target);
        assert!(state.follow_current_track(28.0, 280.0));
        state.playlist.select(other);
        state.playlist_scroll = 0.0;

        let changed = state.follow_current_track(28.0, 280.0);

        assert!(!changed, "трек не сменился");
        assert!(state.playlist.is_selected(other), "выделение сброшено");
        assert_eq!(state.playlist_scroll, 0.0, "прокрутка сброшена");
    }

    /// Строка скрыта фильтром: прокрутить к ней некуда, выделение не трогаем.
    #[test]
    fn a_filtered_out_current_track_is_not_selected() {
        let mut state = state_with_tracks(20);
        let target = state.playlist.items()[15].id;
        let shown = state.playlist.items()[19].id;
        state.playlist.set_current(target);
        state.playlist.select(shown);
        state.set_search_input(query_for_last_track(20));
        state.apply_pending_search();

        let changed = state.follow_current_track(28.0, 280.0);

        assert!(!changed, "скрытый трек не прокручивается");
        assert!(state.playlist.is_selected(shown), "выделение не тронуто");
    }

    /// Плейлист с заданным числом треков: имена считаются от нуля.
    ///
    /// Имя файла входит в слепок поиска, поэтому запрос по нему находит
    /// нужные треки (`docs/05-playlist.md` §5).
    fn state_with_tracks(count: usize) -> AppState {
        let mut state = AppState::default();
        let paths: Vec<PathBuf> = (0..count)
            .map(|index| PathBuf::from(format!("/music/трек-{index}.mp3")))
            .collect();
        state.playlist.extend(&paths);
        state
    }

    /// Запрос, который находит ровно один трек: имя последнего.
    ///
    /// Имя целиком, а не часть: «трек-1» нашлось бы и в «трек-10».
    fn query_for_last_track(count: usize) -> String {
        format!("трек-{}", count - 1)
    }

    /// Плейлист с заданными именами файлов: имена входят в слепок поиска,
    /// поэтому запросом можно оставить часть списка.
    fn state_with_named_tracks(names: &[&str]) -> (AppState, Vec<TrackId>) {
        let mut state = AppState::default();
        let ids = names
            .iter()
            .map(|name| state.playlist.push(Path::new(name)))
            .collect();
        (state, ids)
    }

    /// Модификаторы клика: обычный, `Ctrl`, `Shift`.
    fn click(multi: bool, range: bool) -> Modifiers {
        Modifiers {
            ctrl: multi,
            shift: range,
            ..Modifiers::default()
        }
    }

    /// Файлы, брошенные в окно без точки дропа, встают в конец списка.
    #[test]
    fn dropped_files_go_to_the_end() {
        let (mut state, _) = state_with_named_tracks(&["/music/one.mp3"]);

        let ids = state.add_files(&[PathBuf::from("/music/dropped.mp3")], None);

        assert_eq!(ids.len(), 1, "добавлен не один трек");
        assert_eq!(state.playlist.len(), 2, "трек не добавлен");
        assert_eq!(
            state.playlist.items()[1].path,
            PathBuf::from("/music/dropped.mp3"),
            "файл не встал в конец"
        );
    }

    /// Файлы, брошенные между строками, встают в точку дропа.
    #[test]
    fn dropped_files_go_to_the_drop_point() {
        let (mut state, _) = state_with_named_tracks(&["/music/one.mp3", "/music/two.mp3"]);

        state.add_files(&[PathBuf::from("/music/dropped.mp3")], Some(1));

        let paths: Vec<PathBuf> = state
            .playlist
            .items()
            .iter()
            .map(|track| track.path.clone())
            .collect();
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/music/one.mp3"),
                PathBuf::from("/music/dropped.mp3"),
                PathBuf::from("/music/two.mp3"),
            ],
            "файл не встал в точку дропа"
        );
    }

    /// Точка дропа — номер строки *видимого* среза: под фильтром вставка идёт
    /// по видимым строкам, а не по всему списку.
    ///
    /// Проверка кусается: первая видимая строка — вторая по счёту в списке, и
    /// файл должен встать перед ней. Без пересчёта «видимый номер → позиция в
    /// списке» файл встал бы по индексу 0 — то есть в начало.
    #[test]
    fn the_drop_point_counts_visible_rows() {
        let (mut state, _) = state_with_named_tracks(&[
            "/music/трек-0.mp3",
            "/music/альбом-1.mp3",
            "/music/альбом-2.mp3",
        ]);
        state.set_search_input("альбом".to_owned());
        state.apply_pending_search();
        assert_eq!(state.playlist.visible().len(), 2, "видны две строки");

        // Первая видимая строка — вторая по счёту в списке.
        state.add_files(&[PathBuf::from("/music/dropped.mp3")], Some(0));

        let paths: Vec<PathBuf> = state
            .playlist
            .items()
            .iter()
            .map(|track| track.path.clone())
            .collect();
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/music/трек-0.mp3"),
                PathBuf::from("/music/dropped.mp3"),
                PathBuf::from("/music/альбом-1.mp3"),
                PathBuf::from("/music/альбом-2.mp3"),
            ],
            "файл не встал под первую видимую строку"
        );
    }

    /// Нативное окно ОС: открыто ли оно — состояние приложения (INV-5).
    #[test]
    fn the_native_dialog_state_lives_in_the_state() {
        let state = AppState::default();

        assert!(!state.dialog.is_open(), "окно ОС не открыто");
    }

    /// Обход каталога: пока он идёт, кнопка «+ ФАЙЛ/ПАПКА» показывает «Отмена»,
    /// а отмена снимает состояние — результат обхода приложение отбросит.
    #[test]
    fn the_scan_can_be_canceled() {
        let mut state = AppState::default();
        assert!(!state.scan.is_running(), "обход не начат");

        state.start_scan();
        assert!(state.scan.is_running(), "обход не идёт");

        state.finish_scan();
        assert!(!state.scan.is_running(), "после отмены обход не идёт");
    }

    /// Обычный клик выделяет одну строку.
    #[test]
    fn a_click_selects_one_row() {
        let (mut state, ids) = state_with_named_tracks(&["/music/a.mp3", "/music/b.mp3"]);

        state.select_row(ids[1], 1, click(false, false));

        assert_eq!(
            state.playlist.selected_ids(),
            vec![ids[1]],
            "выделена одна строка"
        );
        assert_eq!(
            state.selection_anchor,
            Some(ids[1]),
            "якорь на выделенной строке"
        );
    }

    /// `Ctrl+клик` переключает строку: выделение остаётся мультивыделением.
    #[test]
    fn ctrl_click_toggles_the_row() {
        let (mut state, ids) = state_with_named_tracks(&["/music/a.mp3", "/music/b.mp3"]);

        state.select_row(ids[0], 0, click(false, false));
        state.select_row(ids[1], 1, click(true, false));

        let mut selected = state.playlist.selected_ids();
        selected.sort();
        let mut expected = vec![ids[0], ids[1]];
        expected.sort();
        assert_eq!(selected, expected, "выделены обе строки");
    }

    /// `Shift+клик` выделяет диапазон от якоря до строки клика.
    #[test]
    fn shift_click_selects_a_range() {
        let (mut state, ids) =
            state_with_named_tracks(&["/music/a.mp3", "/music/b.mp3", "/music/c.mp3"]);

        state.select_row(ids[0], 0, click(false, false));
        state.select_row(ids[2], 2, click(false, true));

        let mut selected = state.playlist.selected_ids();
        selected.sort();
        let mut expected = vec![ids[0], ids[1], ids[2]];
        expected.sort();
        assert_eq!(selected, expected, "выделен диапазон");
    }

    /// `Shift+клик` под фильтром выделяет диапазон **видимого** среза:
    /// скрытые треки в диапазон не попадают (`docs/02-ui-spec.md` §4.1).
    #[test]
    fn shift_click_under_a_filter_selects_the_visible_range() {
        let (mut state, ids) = state_with_named_tracks(&[
            "/music/альбом-1.mp3",
            "/music/альбом-2.mp3",
            "/music/трек-3.mp3",
            "/music/трек-4.mp3",
        ]);

        // Фильтр оставляет два последних трека.
        state.set_search_input("трек".to_owned());
        state.apply_pending_search();
        assert_eq!(state.playlist.visible().len(), 2, "видны два трека");

        state.select_row(ids[2], 0, click(false, false));
        state.select_row(ids[3], 1, click(false, true));

        let mut selected = state.playlist.selected_ids();
        selected.sort();
        let mut expected = vec![ids[2], ids[3]];
        expected.sort();
        assert_eq!(selected, expected, "выделены только видимые строки");
    }

    /// `Ctrl+A` выделяет всё.
    #[test]
    fn select_all_selects_everything() {
        let (mut state, ids) = state_with_named_tracks(&["/music/a.mp3", "/music/b.mp3"]);

        state.select_all();

        let mut selected = state.playlist.selected_ids();
        selected.sort();
        let mut expected = ids.clone();
        expected.sort();
        assert_eq!(selected, expected, "выделено всё");
    }

    /// Навигация с клавиатуры: цели считаются по видимому срезу.
    #[test]
    fn the_keyboard_targets_the_neighbouring_rows() {
        let (mut state, ids) = state_with_named_tracks(&[
            "/music/a.mp3",
            "/music/b.mp3",
            "/music/c.mp3",
            "/music/d.mp3",
        ]);

        // Без выделения шаг вниз выбирает первую строку.
        let nav = state.playlist_nav(2);
        assert_eq!(nav.next, Some(ids[0]), "шаг вниз — первая строка");

        state.select_row(ids[1], 1, click(false, false));
        let nav = state.playlist_nav(2);

        assert_eq!(nav.prev, Some(ids[0]), "шаг вверх — строка выше");
        assert_eq!(nav.next, Some(ids[2]), "шаг вниз — строка ниже");
        assert_eq!(nav.first, Some(ids[0]), "в начало — первая строка");
        assert_eq!(nav.last, Some(ids[3]), "в конец — последняя строка");
        assert_eq!(
            nav.page_up,
            Some(ids[0]),
            "страница вверх — две строки выше"
        );
        assert_eq!(
            nav.page_down,
            Some(ids[3]),
            "страница вниз — две строки ниже"
        );
    }

    /// Навигация перемещает выделение.
    #[test]
    fn moving_the_selection_changes_the_anchor() {
        let (mut state, ids) = state_with_named_tracks(&["/music/a.mp3", "/music/b.mp3"]);

        state.move_selection(Some(ids[1]));

        assert_eq!(
            state.playlist.selected_ids(),
            vec![ids[1]],
            "выделена новая строка"
        );
        assert_eq!(state.selection_anchor, Some(ids[1]), "якорь переехал");
    }

    /// `Delete` убирает выделенное из списка, `Ctrl+Z` возвращает.
    #[test]
    fn delete_removes_the_selection_and_undo_brings_it_back() {
        let (mut state, ids) = state_with_named_tracks(&["/music/a.mp3", "/music/b.mp3"]);
        state.select_row(ids[0], 0, click(false, false));

        state.remove_selected();
        assert_eq!(state.playlist.len(), 1, "строка убрана из списка");

        assert!(state.undo_last(), "отмена выполнена");
        assert_eq!(state.playlist.len(), 2, "строка вернулась");
    }

    /// Перестановка строки: перетаскивание меняет порядок.
    #[test]
    fn moving_a_row_reorders_the_list() {
        let (mut state, ids) = state_with_named_tracks(&["/music/a.mp3", "/music/b.mp3"]);
        let first = ids[0];
        let second = ids[1];

        state.move_row(0, 1);

        assert_eq!(
            state.playlist.position_of(second),
            Some(0),
            "вторая строка первая"
        );
        assert_eq!(
            state.playlist.position_of(first),
            Some(1),
            "первая строка вторая"
        );
    }

    /// Задержка применения — 120 мс (`docs/05-playlist.md` §5).
    #[test]
    fn the_search_delay_is_120_ms() {
        assert_eq!(SEARCH_DEBOUNCE, Duration::from_millis(120));
    }

    /// Список меньше 2 000 треков: поиск применяется сразу.
    #[test]
    fn a_small_list_applies_the_search_at_once() {
        let mut state = state_with_tracks(10);

        state.set_search_input(query_for_last_track(10));

        assert!(
            state.pending_search_delay().is_none(),
            "малый список ждать не ждёт"
        );
        assert!(state.apply_pending_search(), "поиск применён");
        assert_eq!(
            state.playlist.visible().len(),
            1,
            "остался только найденный трек"
        );
        assert!(state.search_applied.is_some(), "фильтр активен");
    }

    /// Список больше 2 000 треков: поиск ждёт 120 мс после последнего
    /// нажатия, а до этого список прежний.
    #[test]
    fn a_big_list_waits_for_the_delay() {
        let count = SEARCH_INSTANT_LIMIT + 1;
        let mut state = state_with_tracks(count);
        let total = state.playlist.len();

        state.set_search_input(query_for_last_track(count));

        assert!(
            state.pending_search_delay().is_some(),
            "большой список ждёт задержку"
        );
        assert!(
            !state.apply_pending_search(),
            "до задержки поиск не применяется"
        );
        assert_eq!(
            state.playlist.visible().len(),
            total,
            "список прежний: фильтр ещё не применён"
        );
        assert!(state.search_applied.is_none(), "фильтр не активен");

        // Задержка прошла: момент изменения отодвинут в прошлое.
        state.search_changed_at = Some(Instant::now() - SEARCH_DEBOUNCE - Duration::from_millis(1));

        assert!(
            state.apply_pending_search(),
            "после задержки поиск применён"
        );
        assert_eq!(
            state.playlist.visible().len(),
            1,
            "список сократился до найденного трека"
        );
        assert!(state.search_applied.is_some(), "фильтр активен");
    }

    /// Список ровно из 2 000 треков: задержка соблюдается — «меньше
    /// 2 000 — мгновенно», на самой границе уже ждём
    /// (`docs/05-playlist.md` §5).
    #[test]
    fn a_list_at_the_limit_waits_for_the_delay() {
        let count = SEARCH_INSTANT_LIMIT;
        let mut state = state_with_tracks(count);
        let total = state.playlist.len();

        state.set_search_input(query_for_last_track(count));

        assert!(
            state.pending_search_delay().is_some(),
            "на границе список ждёт задержку"
        );
        assert!(
            !state.apply_pending_search(),
            "до задержки поиск не применяется"
        );
        assert_eq!(
            state.playlist.visible().len(),
            total,
            "список прежний: фильтр ещё не применён"
        );
        assert!(state.search_applied.is_none(), "фильтр не активен");

        // Задержка прошла: момент изменения отодвинут в прошлое.
        state.search_changed_at = Some(Instant::now() - SEARCH_DEBOUNCE - Duration::from_millis(1));

        assert!(
            state.apply_pending_search(),
            "после задержки поиск применён"
        );
        assert_eq!(
            state.playlist.visible().len(),
            1,
            "список сократился до найденного трека"
        );
        assert!(state.search_applied.is_some(), "фильтр активен");
    }

    /// Смена фильтра сбрасывает прокрутку в начало (`docs/05-playlist.md` §4).
    #[test]
    fn a_new_filter_resets_the_scroll() {
        let mut state = state_with_tracks(10);
        state.playlist_scroll = 500.0;

        state.set_search_input(query_for_last_track(10));
        state.apply_pending_search();

        assert_eq!(state.playlist_scroll, 0.0, "прокрутка в начало");
    }

    /// Пустой запрос — фильтр выключен: список полный.
    #[test]
    fn an_empty_query_keeps_the_whole_list() {
        let mut state = state_with_tracks(10);

        state.set_search_input(String::new());
        state.apply_pending_search();

        assert!(state.search_applied.is_none(), "фильтр выключен");
        assert_eq!(state.playlist.visible().len(), 10, "список полный");
    }

    /// Пустой запрос снимает уже применённый фильтр: список снова полный
    /// (`docs/05-playlist.md` §5: «`Esc` очищает поле и возвращает полный
    /// список»).
    #[test]
    fn an_empty_query_clears_the_active_filter() {
        let mut state = state_with_tracks(10);
        let total = state.playlist.len();

        state.set_search_input(query_for_last_track(10));
        state.apply_pending_search();
        assert_eq!(
            state.playlist.visible().len(),
            1,
            "остался только найденный трек"
        );
        assert!(state.search_applied.is_some(), "фильтр активен");

        state.set_search_input(String::new());
        state.apply_pending_search();

        assert!(state.search_applied.is_none(), "фильтр снят");
        assert_eq!(state.playlist.visible().len(), total, "список снова полный");
    }

    /// Снимок состояния и обратно: плейлист, играющий трек и позиция
    /// переживают перезапуск (`docs/06-persistence.md`, §4).
    #[test]
    fn the_session_restores_the_playlist_and_the_position() {
        let mut state = AppState::default();
        state.playlist.push(Path::new("/music/one.mp3"));
        state.playlist.push(Path::new("/music/two.mp3"));
        let second = state.playlist.items()[1].id;
        state.playlist.set_current(second);
        state.position = Duration::from_secs(42);

        let session = state.to_session();
        let mut restored = AppState::default();
        restored.apply_session(&session);

        assert_eq!(restored.playlist.len(), 2);
        assert_eq!(
            restored.playlist.current().map(|track| track.path.clone()),
            Some(PathBuf::from("/music/two.mp3")),
            "играющий трек восстановлен"
        );
        assert_eq!(
            restored.position,
            Duration::from_secs(42),
            "позиция восстановлена"
        );
        assert_eq!(
            restored.resume_position,
            Some((
                restored.playlist.current().expect("играющий трек").id,
                Duration::from_secs(42)
            )),
            "воспроизведение продолжится с той же точки"
        );
    }

    /// Порядок воспроизведения переживает перезапуск: перемешанный порядок
    /// из файла возвращается в модель.
    #[test]
    fn the_session_restores_the_playback_order() {
        let mut state = AppState::default();
        state.playlist.push(Path::new("/music/one.mp3"));
        state.playlist.push(Path::new("/music/two.mp3"));
        state.playlist.push(Path::new("/music/three.mp3"));
        state.playlist.set_order(&[2, 0, 1]);

        let session = state.to_session();
        let mut restored = AppState::default();
        restored.apply_session(&session);

        assert_eq!(restored.playlist.order(), &[2, 0, 1]);
    }

    /// Пустая сессия ничего не меняет: список остаётся пустым.
    #[test]
    fn an_empty_session_changes_nothing() {
        let mut state = AppState::default();

        state.apply_session(&Session::default());

        assert!(state.playlist.is_empty());
        assert_eq!(state.position, Duration::ZERO);
        assert_eq!(state.resume_position, None);
    }

    /// Эквалайзер переживает перезапуск: включение, preamp и полосы
    /// возвращаются из сессии, даже если плейлиста в ней нет
    /// (`docs/06-persistence.md`, §4).
    #[test]
    fn the_session_restores_the_equalizer_without_a_playlist() {
        let state = AppState {
            eq: EqBands {
                enabled: true,
                preamp_db: -2.5,
                bands: [-1.0, 3.0, 5.5, 4.0, 1.0, -1.5, 1.5, 4.5, 6.0, 2.5],
            },
            ..AppState::default()
        };

        let session = state.to_session();
        let mut restored = AppState::default();
        restored.apply_session(&session);

        assert_eq!(restored.eq, state.eq);
    }

    /// Файл сессии мог быть правлен руками: значения вне диапазона и
    /// не-конечные обрезаются, короткий список добивается нулями.
    #[test]
    fn a_saved_equalizer_is_clamped_to_the_allowed_range() {
        let session = Session {
            eq: EqSession {
                enabled: true,
                preamp: 100.0,
                bands: vec![-100.0, f32::NAN, 5.0],
                preset: None,
            },
            ..Session::default()
        };
        let mut state = AppState::default();

        state.apply_session(&session);

        assert_eq!(state.eq.preamp_db, PREAMP_RANGE_DB);
        assert_eq!(state.eq.bands[0], -BAND_RANGE_DB);
        assert_eq!(state.eq.bands[1], 0.0);
        assert_eq!(state.eq.bands[2], 5.0);
        assert_eq!(state.eq.bands[3], 0.0);
        assert_eq!(state.eq.bands.len(), BAND_COUNT);
    }

    /// Выбор встроенного пресета применяет preamp и все полосы целиком,
    /// не меняя флаг включения.
    #[test]
    fn selecting_a_builtin_applies_preamp_and_all_bands_without_touching_enabled() {
        let mut state = AppState::default();
        state.eq.enabled = true;

        assert!(state.select_preset("Rock"));

        assert!(state.eq.enabled, "выбор пресета не меняет ON");
        assert_eq!(state.eq_preset.as_deref(), Some("Rock"));
        assert_eq!(state.eq.preamp_db, 0.0);
        assert_eq!(
            state.eq.bands,
            [4.0, 3.0, 2.0, 0.5, -1.0, -1.5, -0.5, 1.0, 1.5, 2.0]
        );

        state.eq.enabled = false;
        assert!(state.select_preset("Bass Boost"));
        assert!(!state.eq.enabled);
        assert_eq!(state.eq.preamp_db, -2.0);
        assert_eq!(
            state.eq.bands,
            [6.0, 5.0, 4.0, 2.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        );
        assert!(!state.select_preset("Нет такого"));
    }

    /// Ручная правка переводит подпись в «Свой», «СБРОС» возвращает `Flat`.
    #[test]
    fn manual_band_change_switches_to_custom_and_reset_returns_to_flat() {
        let mut state = AppState::default();
        let mut client = crate::audio_client::AudioClient::new_null();
        assert_eq!(state.eq_preset.as_deref(), Some(FLAT_PRESET));

        crate::eq_input::set_control_db(&mut state, &mut client, 1, 3.0);

        assert_eq!(state.eq.bands[0], 3.0);
        assert_eq!(state.eq_preset, None, "ручная правка — «Свой»");

        crate::eq_input::reset_all(&mut state, &mut client);

        assert_eq!(state.eq.bands, [0.0; BAND_COUNT]);
        assert_eq!(state.eq_preset.as_deref(), Some(FLAT_PRESET));

        // «СБРОС» при уже плоских значениях тоже выбирает Flat.
        state.eq_preset = None;
        crate::eq_input::reset_all(&mut state, &mut client);
        assert_eq!(state.eq_preset.as_deref(), Some(FLAT_PRESET));
    }

    /// Выбор пользовательского пресета применяет его значения.
    #[test]
    fn selecting_a_custom_preset_uses_its_values() {
        let mut state = AppState::default();
        let bands = [4.0, 3.0, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 1.5, 2.0];
        state.custom_presets.push(CustomPreset {
            name: "My Bass".to_owned(),
            preamp_db: -1.5,
            bands,
        });
        state.eq_preset_menu = true;

        assert!(state.select_preset("My Bass"));

        assert_eq!(state.eq_preset.as_deref(), Some("My Bass"));
        assert_eq!(state.eq.preamp_db, -1.5);
        assert_eq!(state.eq.bands, bands);
        assert!(state.selected_preset_is_custom());
        assert!(!state.eq_preset_menu, "выбор закрывает меню");

        let index = builtin_presets().len();
        assert!(state.select_preset_index(index));
        assert_eq!(state.eq_preset.as_deref(), Some("My Bass"));
        assert!(state.select_preset("Rock"));
        assert!(!state.selected_preset_is_custom());
    }

    /// Диалог сохранения: пустое/занятое/длинное имя — ошибка, перезапись
    /// без учёта регистра и лимит 100 пресетов.
    #[test]
    fn saving_a_dialog_validates_and_overwrites() {
        let mut state = AppState::default();
        state.eq.preamp_db = -1.5;
        state.eq.bands = [4.0, 3.0, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 1.5, 2.0];
        state.eq_preset = None;
        state.eq_preset_menu = true;

        state.open_save_dialog("   ".to_owned());
        assert_eq!(state.save_dialog_error(), Some(PresetNameError::Empty));
        assert!(!state.confirm_save_dialog());
        assert!(state.eq_preset_dialog.is_some());
        assert_eq!(
            state
                .eq_preset_dialog
                .as_ref()
                .and_then(|dialog| dialog.error),
            Some(PresetNameError::Empty)
        );

        state.set_save_dialog_name("rock".to_owned());
        assert_eq!(state.save_dialog_error(), Some(PresetNameError::Builtin));
        state.set_save_dialog_name("я".repeat(gladplayer_store::eq_presets::MAX_NAME_CHARS + 1));
        assert_eq!(state.save_dialog_error(), Some(PresetNameError::TooLong));

        state.set_save_dialog_name("  My Bass  ".to_owned());
        assert_eq!(state.save_dialog_error(), None);
        assert!(state.confirm_save_dialog());
        assert_eq!(state.custom_presets.len(), 1);
        assert_eq!(state.custom_presets[0].name, "My Bass");
        assert_eq!(state.custom_presets[0].preamp_db, -1.5);
        assert_eq!(state.eq_preset.as_deref(), Some("My Bass"));
        assert!(state.eq_preset_dialog.is_none());
        assert!(!state.eq_preset_menu);
        assert!(state.presets_dirty);

        // Перезапись существующего имени без учёта регистра.
        state.eq.preamp_db = 2.0;
        state.eq.bands = [1.0; BAND_COUNT];
        state.open_save_dialog(" MY BASS ".to_owned());
        assert_eq!(state.save_dialog_error(), None);
        assert!(state.confirm_save_dialog());
        assert_eq!(state.custom_presets.len(), 1);
        assert_eq!(state.custom_presets[0].name, "MY BASS");
        assert_eq!(state.custom_presets[0].preamp_db, 2.0);
        assert_eq!(state.eq_preset.as_deref(), Some("MY BASS"));

        // Лимит: новое имя не создаётся, перезапись разрешена.
        state.custom_presets = (0..MAX_PRESETS)
            .map(|index| CustomPreset {
                name: format!("Пресет {index}"),
                preamp_db: 0.0,
                bands: [0.0; BAND_COUNT],
            })
            .collect();
        state.open_save_dialog("Новый".to_owned());
        assert_eq!(state.save_dialog_error(), Some(PresetNameError::Limit));
        assert!(!state.confirm_save_dialog());
        assert!(state.eq_preset_dialog.is_some());
        state.set_save_dialog_name("Пресет 0".to_owned());
        assert_eq!(state.save_dialog_error(), None);
        assert!(state.confirm_save_dialog());
        assert_eq!(state.custom_presets.len(), MAX_PRESETS);
    }

    /// Удаление пользовательского пресета не меняет звук и сбрасывает выбор
    /// в «Свой»; встроенный не удаляется.
    #[test]
    fn deleting_a_custom_preset_keeps_values_and_clears_selection() {
        let mut state = AppState::default();
        let bands = [4.0, 3.0, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 1.5, 2.0];
        state.custom_presets.push(CustomPreset {
            name: "My Bass".to_owned(),
            preamp_db: -1.5,
            bands,
        });
        assert!(state.select_preset("My Bass"));
        let eq_before = state.eq;
        assert!(state.selected_preset_is_custom());

        assert!(state.delete_selected_preset());

        assert!(state.custom_presets.is_empty());
        assert_eq!(state.eq_preset, None);
        assert_eq!(state.eq, eq_before, "значения и ON не меняются");
        assert!(state.presets_dirty);
        assert!(!state.delete_selected_preset());

        assert!(state.select_preset("Rock"));
        let rock_eq = state.eq;
        assert!(!state.delete_selected_preset(), "встроенный не удаляется");
        assert_eq!(state.eq, rock_eq);
    }

    /// Восстановление выбранного пресета из сессии: имя принимается,
    /// только если значения совпадают с определением пресета.
    #[test]
    fn session_restores_preset_only_when_values_match() {
        let rock = *find_builtin("Rock").expect("Rock есть");
        let session_with = |preamp: f32, bands: [f32; BAND_COUNT], preset: Option<&str>| Session {
            eq: EqSession {
                enabled: true,
                preamp,
                bands: bands.to_vec(),
                preset: preset.map(str::to_owned),
            },
            ..Session::default()
        };

        let mut state = AppState::default();
        state.apply_session(&session_with(rock.preamp_db, rock.bands, Some("Rock")));
        state.resolve_eq_preset();
        assert_eq!(state.eq_preset.as_deref(), Some("Rock"));

        let mut bands = rock.bands;
        bands[0] += 1.0;
        let mut state = AppState::default();
        state.apply_session(&session_with(rock.preamp_db, bands, Some("Rock")));
        state.resolve_eq_preset();
        assert_eq!(state.eq_preset, None, "значения разошлись — «Свой»");
        assert_eq!(state.eq.bands[0], bands[0], "значения сохранены");

        let mut state = AppState::default();
        state.apply_session(&session_with(
            rock.preamp_db,
            rock.bands,
            Some("Нет такого"),
        ));
        state.resolve_eq_preset();
        assert_eq!(state.eq_preset, None);

        let mut state = AppState::default();
        state.apply_session(&session_with(0.0, [0.0; BAND_COUNT], None));
        assert_eq!(state.eq_preset.as_deref(), Some(FLAT_PRESET));

        let mut state = AppState::default();
        state.apply_session(&session_with(0.0, rock.bands, None));
        assert_eq!(state.eq_preset, None);

        let custom = CustomPreset {
            name: "Мой".to_owned(),
            preamp_db: -1.0,
            bands: [1.0; BAND_COUNT],
        };
        let mut state = AppState::default();
        state.custom_presets.push(custom.clone());
        state.apply_session(&session_with(custom.preamp_db, custom.bands, Some("Мой")));
        state.resolve_eq_preset();
        assert_eq!(state.eq_preset.as_deref(), Some("Мой"));
    }
}
