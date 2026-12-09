//! Состояние приложения — единственный источник истины для UI (INV-5).
//!
//! Виджеты не хранят собственное состояние: всё, что нужно знать
//! интерфейсу, лежит здесь и передаётся в отрисовку срезом `&AppState`.
//! Три окна делят одно состояние, поэтому оно лежит за `Arc<Mutex<…>>`:
//! колбэки вьюпортов egui требуют `Send + Sync`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use eframe::egui::{Pos2, Vec2};
use gladplayer_audio::Transport;
use gladplayer_library::tags::{TagBatch, TagError};
use gladplayer_library::{PlaybackPolicy, Playlist, TrackState};
use gladplayer_store::Config;
use gladplayer_ui::Density;
use gladplayer_ui::theme::ThemeMode;

use crate::layout::WindowGeometry;

/// Общее состояние трёх окон.
pub type SharedState = Arc<Mutex<AppState>>;

/// Громкость по умолчанию — как в макете (`docs/02-ui-spec.md`, P-15).
pub const DEFAULT_VOLUME: f32 = 0.68;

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
    /// Смещение прокрутки списка плейлиста, px.
    ///
    /// Прокрутка — часть состояния интерфейса (INV-5): виджет сообщает о
    /// ней действием, а решение принимает приложение.
    pub playlist_scroll: f32,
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
            playlist_scroll: 0.0,
            search_input: String::new(),
            search_changed_at: None,
            search_applied: None,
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
                    }
                    track.state = TrackState::Ok;
                    track.rebuild_search();
                }
                Err(TagError::Io(_)) => track.state = TrackState::Missing,
                Err(TagError::Unsupported(_)) => track.state = TrackState::Unsupported,
            }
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
}
