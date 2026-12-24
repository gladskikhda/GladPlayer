//! Три окна приложения: проигрыватель, эквалайзер, плейлист.
//!
//! Корневой вьюпорт — проигрыватель; эквалайзер и плейлист — отложенные
//! вьюпорты egui (`Context::show_viewport_deferred`). Общее состояние —
//! `SharedState` (INV-5): колбэки вьюпортов требуют `Send + Sync`, а три
//! окна должны видеть одно состояние.
//!
//! Тема и шрифты применяются один раз при старте: контекст egui общий для
//! всех вьюпортов, стиль в нём тоже один.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Pos2, Vec2, ViewportBuilder, ViewportId};
use eframe::{App, CreationContext, NativeOptions};
use gladplayer_audio::{Command, Transport};

use gladplayer_store::{Config, WindowConfig};
use gladplayer_ui::i18n;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::about;
use raw_window_handle::HasDisplayHandle;

use crate::audio_client::{self, AudioClient};
use crate::brand;
use crate::draw::{self, draw_window};
use crate::eq_presets::{self, PresetWriter};
use crate::fonts;
use crate::icon;
use crate::layout::{self, WindowKind};
use crate::library_client::LibraryClient;
use crate::media::{self, MediaService};
use crate::native_dialog;
use crate::session::{self, SaveOutcome, SaveSchedule, SessionWriter, Signature};
use crate::startup::StartupProbe;
use crate::state::{
    AppError, AppState, SharedState, WindowDrag, decay_spectrum, lock, repeat_code,
};
use crate::windows;

/// Как часто сохраняется геометрия.
const SAVE_INTERVAL: Duration = Duration::from_millis(500);

/// Как часто проверяется ответ открытого окна ОС.
///
/// Ответ приходит из отдельного потока, а egui кадры сам не рисует: пока окно
/// открыто, приложение просыпается не чаще этого интервала.
const DIALOG_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Интервал обновления спектра и таймкода (≈ 30 Гц, D8).
const SPECTRUM_FRAME_INTERVAL: Duration = Duration::from_millis(33);

/// Доплата к интервалу кадров спектра, пока окно плейлиста не проследило
/// новый трек.
///
/// На Windows системный `WM_PAINT` неактивного окна проигрывает `WM_PAINT`
/// активного окна, а пока корень рисует спектр на 30 Гц, его окно держит
/// свой `WM_PAINT` выставленным почти всегда — запрос перерисовки окна
/// плейлиста (`request_playlist_repaint`) до окна не доходит. Пауза длиннее
/// обычного интервала освобождает окно плейлиста от этой конкуренции:
/// в неё его кадр успевает пройти (`docs/05-playlist.md`, §2).
const PLAYLIST_FOLLOW_MARGIN: Duration = Duration::from_millis(50);

/// Сколько корень ждёт кадр плейлиста, прежде чем вернуть спектру обычный темп.
///
/// Свёрнутое окно плейлиста не рисует, а корень не должен замедляться навсегда:
/// по истечении этого времени он снова просит кадры как обычно.
const PLAYLIST_FOLLOW_WAIT: Duration = Duration::from_millis(300);

/// Как часто приложение просыпается, пока io-пул занят.
///
/// Результаты пула приходят между кадрами, а egui без запроса перерисовки окно
/// не рисует. Без этого интервала список ждал бы следующего ввода
/// пользователя: обход папки заканчивался бы, а треки появлялись бы только
/// после движения мыши (`docs/05-playlist.md`, §2).
pub const LIBRARY_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Как часто приложение просыпается, пока аудио-движок запускает трек.
///
/// События `Loaded` и `StateChanged(Playing)` приходят из декодер-потока
/// между кадрами, а `audio` не знает про `egui` (`docs/03-architecture.md`, §1).
/// Пока трек не перешёл в `Playing`, 30 Гц-таймер спектра ещё не работает —
/// без этого опроса главное окно ждало бы таймера сохранения сессии (2 с)
/// или движения мыши.
pub const AUDIO_POLL_INTERVAL: Duration = Duration::from_millis(16);

/// Попросить перерисовку, пока аудио-движок запускает воспроизведение.
///
/// Опрос просит **корневой** вьюпорт: там `PlayerApp::update` забирает
/// события движка через `client.pump`.
pub fn request_audio_wake_up(ctx: &egui::Context, client: &AudioClient, state: &AppState) {
    if client.is_busy(state) {
        ctx.request_repaint_after_for(AUDIO_POLL_INTERVAL, ViewportId::ROOT);
    }
}

/// Попросить перерисовку, пока в io-пуле есть незавершённая работа.
///
/// Перерисовка просит **корневой** вьюпорт: там насос пула, который забирает
/// готовые результаты (`PlayerApp::update`).
pub fn request_wake_up(ctx: &egui::Context, library: &LibraryClient) {
    if library.is_busy() {
        ctx.request_repaint_after_for(LIBRARY_POLL_INTERVAL, ViewportId::ROOT);
    }
}

/// Насос io-пула: применить готовые результаты и не дать приложению уснуть.
///
/// Возвращает `true` — что-то применилось: интерфейс должен перерисоваться,
/// иначе пришедшие теги не появятся на экране.
pub fn pump_library(
    ctx: &egui::Context,
    state: &mut AppState,
    library: &mut LibraryClient,
) -> bool {
    let applied = library.pump(state);
    library.request_cover(state);
    if applied {
        ctx.request_repaint();
        request_playlist_repaint(ctx, state);
    }
    request_wake_up(ctx, library);
    applied
}

/// Попросить перерисовку окна плейлиста.
///
/// Окно плейлиста — отдельное окно ОС, и egui рисует его по запросу
/// перерисовки **своего** вьюпорта: запрос корневого вьюпорта дочернее окно
/// не касается. Поэтому изменившийся список просит перерисовку и окна
/// плейлиста — иначе окно показывало бы старую картинку до первого события
/// мыши в нём (`docs/05-playlist.md` §2).
pub fn request_playlist_repaint(ctx: &egui::Context, state: &AppState) {
    if !state.show_playlist {
        // Окна нет: перерисовывать нечего.
        return;
    }
    ctx.request_repaint_after_for(Duration::ZERO, windows::PLAYLIST.viewport_id());
}

/// Синхронизирует флаг сворачивания главного окна с сигналами ОС.
///
/// Возвращает `Some(true)` при сворачивании, `Some(false)` при разворачивании
/// и `None`, если состояние не изменилось.
///
/// На Windows/Linux отслеживаются переходы `viewport.minimized`. На macOS
/// `egui-winit` не опрашивает `is_minimized()` после старта (egui#3494), поэтому
/// разворачивание по клику на иконку в Dock определяется по фронту фокуса
/// (`false -> true`), когда окно уже отмечено свёрнутым.
pub fn sync_player_minimized(
    state_minimized: &mut bool,
    os_minimized: Option<bool>,
    os_focused: Option<bool>,
    was_minimized: &mut bool,
    was_focused: &mut bool,
) -> Option<bool> {
    let min = os_minimized.unwrap_or(false);
    let foc = os_focused.unwrap_or(false);
    let min_rose = min && !*was_minimized;
    let min_fell = !min && *was_minimized;
    let foc_rose = foc && !*was_focused;
    *was_minimized = min;
    *was_focused = foc;

    if !*state_minimized && min_rose {
        *state_minimized = true;
        Some(true)
    } else if *state_minimized && (min_fell || foc_rose) {
        *state_minimized = false;
        Some(false)
    } else {
        None
    }
}

/// Приложение: корневое окно проигрывателя и дочерние окна.
#[derive(Debug)]
pub struct PlayerApp {
    /// Общее состояние трёх окон.
    state: SharedState,
    /// Обмен с аудио-движком: живёт между кадрами.
    client: Arc<Mutex<AudioClient>>,
    /// Обмен с библиотекой: запросы в io-пул и разбор готовых событий.
    ///
    /// За замком, а не просто так: окна плейлита живут в отдельных
    /// вьюпортах egui, и их колбэки требуют `Send + Sync` — а окну плейлиста
    /// нужно отправить запрос в io-пул (диалог выбора файлов, обход каталога).
    library: Arc<Mutex<LibraryClient>>,
    /// Конфигурация: в неё пишется геометрия.
    config: Config,
    /// Поток записи конфигурации: диск не трогают в UI-потоке (INV-4).
    config_writer: ConfigWriter,
    /// Момент последней записи конфигурации.
    last_save: Instant,
    /// Момент прошлого кадра: по нему считается `dt` затухания спектра.
    last_update: Instant,
    /// Позиция проигрывателя уже проверена на экране.
    position_checked: bool,
    /// Поток записи состояния сессии: диск не трогают в UI-потоке (INV-4).
    session: SessionWriter,
    /// Поток записи пользовательских пресетов эквалайзера (INV-4).
    preset_writer: PresetWriter,
    /// Когда пора записать состояние сессии.
    schedule: SaveSchedule,
    /// Окно эквалайзера уже создано и получило стартовую позицию.
    eq_created: bool,
    /// Окно плейлиста уже создано и получило стартовую позицию.
    playlist_created: bool,
    /// Окно «О программе» уже поставлено по центру проигрывателя.
    about_created: bool,
    /// Проба холодного старта: пишет отчёт и закрывает окно, если задан флаг.
    startup: StartupProbe,
    /// Системное медиауправление: MPRIS/SMTC/MPRemoteCommandCenter (M5-2).
    media: MediaService,
    /// С какого момента корень ждёт кадр плейлиста, который ещё не проследил
    /// текущий трек (`spectrum_interval`).
    follow_wait: Option<Instant>,
    /// Предыдущее состояние `viewport.minimized` корневого окна.
    player_was_minimized: bool,
    /// Предыдущее состояние фокуса корневого окна (нужно на macOS, где
    /// `egui-winit` не обновляет `viewport.minimized` после сворачивания).
    player_was_focused: bool,
}

impl PlayerApp {
    /// Создаёт приложение из конфигурации.
    pub fn new(
        cc: &CreationContext<'_>,
        config: Config,
        config_path: Option<PathBuf>,
        started_at: Instant,
    ) -> Self {
        // Сессия: плейлист и позиция переживают перезапуск
        // (docs/06-persistence.md, §4). Битый файл — не повод не запускаться.
        let saved = session::load();
        let mut state = AppState::from_config_with_session(&config, saved.as_ref());
        state.apply_environment();
        state.system_dark = draw::system_dark(&cc.egui_ctx);
        // Wayland не даёт позиционировать окна (docs/07-platform.md, §6).
        let display = cc.display_handle().ok().map(|handle| handle.as_raw());
        state.window_positions_supported = layout::display_supports_positions(display);
        // Пользовательские пресеты нужны до сверки выбранного имени из сессии.
        state.custom_presets = eq_presets::load_custom_presets();
        state.resolve_eq_preset();
        // Язык из конфигурации применяется до первого кадра (D5).
        apply_startup_language(&state);

        let theme = gladplayer_ui::theme::Theme::resolve(state.theme, state.system_dark);
        draw::apply_theme(&cc.egui_ctx, &theme);
        cc.egui_ctx.set_fonts(fonts::system_fonts());

        // Устройства вывода может не быть: приложение всё равно запускается,
        // команды уходят в никуда (`docs/08-quality.md`, §5).
        let mut client = match AudioClient::new() {
            Ok(client) => client,
            Err(error) => {
                tracing::warn!("аудио недоступно: {error}");
                state.error = startup_error(false);
                AudioClient::new_null()
            }
        };
        send_initial_state(&mut client, &state);

        // io-пул библиотеки может не собраться: приложение всё равно
        // запускается, теги просто не читаются (`docs/08-quality.md`, §5).
        let mut library = match LibraryClient::new() {
            Ok(client) => client,
            Err(error) => {
                tracing::warn!("io-пул библиотеки недоступен: {error}");
                LibraryClient::new_null()
            }
        };
        // Файлы командной строки: теги читаются в фоне, а список появляется
        // сразу с именами файлов (`docs/05-playlist.md`, §3).
        library.submit_unknown_tags(&state);

        Self {
            state: Arc::new(Mutex::new(state)),
            client: Arc::new(Mutex::new(client)),
            library: Arc::new(Mutex::new(library)),
            config,
            config_writer: ConfigWriter::new(config_path),
            last_save: Instant::now(),
            last_update: Instant::now(),
            position_checked: false,
            session: SessionWriter::with_wake(
                gladplayer_store::paths::session_file(),
                Some(cc.egui_ctx.clone()),
            ),
            preset_writer: PresetWriter::with_wake(
                gladplayer_store::paths::presets_file(),
                Some(cc.egui_ctx.clone()),
            ),
            schedule: SaveSchedule::new(Instant::now()),
            eq_created: false,
            playlist_created: false,
            about_created: false,
            startup: StartupProbe::from_env(started_at),
            media: MediaService::new(cc),
            follow_wait: None,
            player_was_minimized: false,
            player_was_focused: true,
        }
    }

    /// Интервал до следующего кадра спектра.
    ///
    /// Пока окно плейлиста видимо и не проследило новый трек
    /// (`state.current_track_changed`), корень отступает: следующий его кадр
    /// назначается с запасом `PLAYLIST_FOLLOW_MARGIN`, чтобы окно плейлиста
    /// получило свой `WM_PAINT` (`docs/05-playlist.md`, §2). Ожидание
    /// ограничено `PLAYLIST_FOLLOW_WAIT`.
    fn spectrum_interval(&mut self, now: Instant) -> Duration {
        let pending_follow = {
            let state = lock(&self.state);
            state.show_playlist && state.current_track_changed()
        };
        spectrum_interval(pending_follow, &mut self.follow_wait, now)
    }

    /// Объявить видимые дочерние окна.
    ///
    /// Скрытое окно не объявляется — egui закрывает его в конце прохода.
    /// Объявлять нужно каждый проход, иначе egui сочтёт вьюпорт неиспользованным.
    fn declare_children(&mut self, ctx: &egui::Context) {
        let (
            show_eq,
            show_playlist,
            show_about,
            player_minimized,
            geometry,
            positions_supported,
            dragging,
        ) = {
            let state = lock(&self.state);
            (
                state.show_eq,
                state.show_playlist,
                state.show_about,
                state.player_minimized,
                state.geometry,
                state.window_positions_supported,
                state.drag.is_some(),
            )
        };
        let area = draw::monitor_area(ctx);
        let pp = ctx.pixels_per_point();
        let positions = layout::positions(&geometry, area, pp);

        for spec in [windows::EQUALIZER, windows::PLAYLIST] {
            let (visible, created) = match spec.kind {
                WindowKind::Equalizer => (show_eq, &mut self.eq_created),
                WindowKind::Playlist => (show_playlist, &mut self.playlist_created),
                WindowKind::Player => continue,
            };
            if !visible {
                *created = false;
                continue;
            }
            let builder = ViewportBuilder::default()
                .with_title(gladplayer_ui::i18n::t(spec.title_key))
                .with_inner_size(layout::window_size(spec.kind, &geometry, pp))
                .with_decorations(false)
                .with_resizable(spec.resizable)
                // В панели задач и предпросмотре — только главное окно
                // проигрывателя; дочерние окна живут как вспомогательные и
                // скрываются вместе с главным при его сворачивании.
                .with_taskbar(false)
                .with_visible(!player_minimized);
            let mut builder = icon::apply(builder);
            // Позицию передаём один раз при создании вьюпорта (как для окна
            // «О программе»): иначе `positions()` отбрасывал бы окно на втором
            // мониторе или у края экрана и телепортировал его обратно.
            if !*created {
                let mut position = positions
                    .iter()
                    .find(|(kind, _)| *kind == spec.kind)
                    .map(|(_, position)| *position)
                    .unwrap_or(Pos2::ZERO);
                let saved = match spec.kind {
                    WindowKind::Player => geometry.player,
                    WindowKind::Equalizer => geometry.equalizer,
                    WindowKind::Playlist => geometry.playlist,
                };
                if dragging && let Some(saved) = saved {
                    position = saved;
                }
                if let Some(position) =
                    layout::apply_window_position(saved, position, positions_supported)
                {
                    builder = builder.with_position(position);
                }
                *created = true;
            }
            if let Some(minimum) = spec.minimum {
                builder = builder.with_min_inner_size(minimum);
            }
            let state = Arc::clone(&self.state);
            let client = Arc::clone(&self.client);
            let library = Arc::clone(&self.library);
            ctx.show_viewport_deferred(spec.viewport_id(), builder, move |ctx, _class| {
                draw_window(ctx, spec, &state, &client, &library);
                track_geometry(ctx, spec.kind, &state);
            });
        }
        if show_about {
            let about_size = egui::Vec2::new(
                layout::round_up_pixels(about::WIDTH, pp),
                layout::round_up_pixels(about::HEIGHT, pp),
            );
            let builder = ViewportBuilder::default()
                .with_title(i18n::t(windows::ABOUT_TITLE_KEY))
                .with_inner_size(about_size)
                .with_decorations(false)
                .with_resizable(false)
                .with_taskbar(false)
                .with_visible(!player_minimized);
            let mut builder = icon::apply(builder);
            if !self.about_created {
                if let Some(position) = about_position(ctx, positions_supported) {
                    builder = builder.with_position(position);
                }
                self.about_created = true;
            }
            let state = Arc::clone(&self.state);
            let client = Arc::clone(&self.client);
            ctx.show_viewport_deferred(
                windows::about_viewport_id(),
                builder,
                move |ctx, _class| {
                    draw::draw_about_window(ctx, &state, &client);
                },
            );
        } else {
            self.about_created = false;
        }
    }

    /// Поставить проигрыватель на место.
    ///
    /// Если сохранённой позиции нет или она осталась на отключённом
    /// мониторе, окно встаёт в дефолтный стек. Проверка одна: дальше окно
    /// живёт так, как пользователь его поставил.
    fn ensure_on_screen(&mut self, ctx: &egui::Context) {
        if self.position_checked {
            return;
        }
        self.position_checked = true;
        if !lock(&self.state).window_positions_supported {
            return;
        }
        // Размер монитора неизвестен — позицию не проверяем и не меняем.
        if ctx.input(|input| input.viewport().monitor_size.is_none()) {
            return;
        }
        let area = draw::monitor_area(ctx);
        let saved = lock(&self.state).geometry.player;
        if saved.is_some() {
            let Some(outer) = ctx.input(|input| input.viewport().outer_rect) else {
                return;
            };
            if area.contains(outer.min) {
                return;
            }
        }
        let pp = ctx.pixels_per_point();
        if let Some((_, position)) = layout::stack_layout(area, pp).first() {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(*position));
        }
    }

    /// Сохранить конфигурацию, если она изменилась и прошло достаточно времени.
    ///
    /// Если время ещё не пришло, планируем перерисовку: без неё приложение
    /// перестанет обновляться и запись не случится.
    fn save_if_needed(&mut self, ctx: &egui::Context) {
        if !is_dirty(&self.state) {
            return;
        }
        let elapsed = self.last_save.elapsed();
        if elapsed < SAVE_INTERVAL {
            ctx.request_repaint_after(SAVE_INTERVAL - elapsed);
            return;
        }
        take_dirty(&self.state);
        self.write_config();
        self.last_save = Instant::now();
    }

    /// Собрать актуальный снимок конфигурации из состояния.
    fn snapshot_config(&mut self) -> Config {
        let geometry = {
            let state = lock(&self.state);
            sync_ui_config(&mut self.config, &state);
            sync_playback_config(&mut self.config, &state);
            state.geometry
        };
        self.config.windows.player = window_config(geometry.player, None, None);
        self.config.windows.equalizer = window_config(geometry.equalizer, None, None);
        self.config.windows.playlist = window_config(
            geometry.playlist,
            geometry.playlist_size.map(|size| size.x),
            geometry.playlist_size.map(|size| size.y),
        );
        self.config.clone()
    }

    /// Перенести состояние в конфигурацию и отправить её в фоновый поток (INV-4).
    fn write_config(&mut self) {
        let config = self.snapshot_config();
        self.config_writer.submit(config);
    }

    /// Сохранить состояние сессии, если пора.
    ///
    /// Снимок уходит в отдельный поток: UI-поток диск не ждёт (INV-4).
    /// Ошибка записи — лог и баннер, приложение продолжает работать.
    fn save_session_if_needed(&mut self, ctx: &egui::Context) {
        self.report_session_outcome();
        let now = Instant::now();
        // Ждём только троттлинг 2 с, а не 30-секундный период: иначе смена
        // трека и правки плейлиста во время воспроизведения не сохранялись бы
        // по 30 с (`docs/06-persistence.md`, §5).
        if let Some(wait) = self.schedule.throttle_wait(now) {
            ctx.request_repaint_after(wait);
            return;
        }
        let playing = lock(&self.state).transport == Transport::Playing;
        let state = lock(&self.state);
        if self.schedule.due_state(now, &state, playing) {
            let session = state.to_session();
            let signature = Signature::of_state(&state);
            drop(state);
            self.session.submit(session);
            self.schedule.mark_saved(now, signature);
            return;
        }
        drop(state);
        if let Some(wait) = self.schedule.wait(now, playing) {
            ctx.request_repaint_after(wait);
        }
    }

    /// Показать или убрать баннер неудачной записи состояния.
    fn report_session_outcome(&mut self) {
        let outcome = self.session.poll();
        let mut state = lock(&self.state);
        match outcome {
            Some(SaveOutcome::Failed(message)) => {
                tracing::warn!("не удалось сохранить состояние: {message}");
                state.session_save_failed = true;
            }
            Some(SaveOutcome::Written) => {
                state.session_save_failed = false;
            }
            None => {}
        }
    }

    /// Записать изменившиеся пользовательские пресеты в фоне.
    ///
    /// Снимок уходит в отдельный поток: UI-поток диск не ждёт (INV-4).
    /// Ошибка записи — лог и баннер, приложение продолжает работать.
    fn save_presets_if_needed(&mut self, ctx: &egui::Context) {
        self.report_preset_outcome();
        let presets = {
            let mut state = lock(&self.state);
            if state.presets_dirty {
                state.presets_dirty = false;
                Some(state.custom_presets.clone())
            } else {
                None
            }
        };
        if let Some(presets) = presets {
            self.preset_writer.submit(presets);
            // Результат придёт из потока: без перерисовки баннер об ошибке
            // появился бы только при следующем действии пользователя.
            ctx.request_repaint();
        }
    }

    /// Показать или убрать баннер неудачной записи пресетов.
    fn report_preset_outcome(&mut self) {
        let outcome = self.preset_writer.poll();
        let mut state = lock(&self.state);
        match outcome {
            Some(SaveOutcome::Failed(message)) => {
                tracing::warn!("не удалось сохранить пресеты: {message}");
                state.preset_save_failed = true;
            }
            Some(SaveOutcome::Written) => {
                state.preset_save_failed = false;
            }
            None => {}
        }
    }
}

impl App for PlayerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.startup.poll(ctx);
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_update);
        self.last_update = now;
        let (os_minimized, os_focused) = ctx.input(|input| {
            let vp = input.viewport();
            (vp.minimized, vp.focused)
        });
        let (transition, children, player_visible) = {
            let mut state = lock(&self.state);
            let transition = sync_player_minimized(
                &mut state.player_minimized,
                os_minimized,
                os_focused,
                &mut self.player_was_minimized,
                &mut self.player_was_focused,
            );
            (
                transition,
                windows::open_child_viewports(&state),
                !state.player_minimized,
            )
        };
        if let Some(minimized) = transition {
            if !minimized {
                // На macOS `egui-winit` не сбрасывает `viewport.minimized` сам:
                // явно возвращаем состояние, чтобы спектр снова ожил.
                ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
            }
            for id in children {
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Visible(!minimized));
            }
        }
        self.declare_children(ctx);
        // События движка — в состояние: состояние остаётся единственным
        // источником истины для интерфейса (INV-5). Насос без блокировки:
        // `try_recv` (INV-4).
        let media_actions = self.media.poll();
        let media_snapshot = {
            let mut state = lock(&self.state);
            let mut client = self
                .client
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            client.pump(&mut state);
            for action in media_actions {
                media::apply_action(&mut client, &mut state, action);
            }
            // Анализатор спектра включён, только пока трек играет, окно
            // проигрывателя видимо и энергосбережение выключено (D8).
            audio_client::sync_spectrum(&mut client, &mut state, player_visible);
            media::snapshot(&state)
        };
        self.media.publish_if_changed(media_snapshot);
        // Пауза/остановка: спектр медленно гаснет (P-4, D8).
        let (playing, decaying) = {
            let mut state = lock(&self.state);
            if state.transport != Transport::Playing {
                decay_spectrum(&mut state.spectrum, dt);
            }
            let decaying = state.spectrum.iter().any(|&value| value > 0.0);
            (state.transport == Transport::Playing, decaying)
        };
        if (playing && player_visible) || decaying {
            // Таймкод и спектр обновляются независимо от ввода
            // (`docs/02-ui-spec.md`, §9).
            ctx.request_repaint_after(self.spectrum_interval(now));
        }
        // События библиотеки — тоже в состояние: теги и результаты обхода
        // приходят из io-пула, разбор без блокировки (INV-4, INV-5). Пока в
        // пуле есть работа, насос просит перерисовку — иначе результаты,
        // пришедшие между кадрами, ждали бы ввода пользователя.
        {
            let mut state = lock(&self.state);
            let mut library = self
                .library
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            pump_library(ctx, &mut state, &mut library);
        }
        // Ответ нативного окна ОС: файлы — в плейлист, каталог — в обход.
        // Окно живёт в отдельном потоке, ответ приходит по каналу, а забирает
        // его UI-поток без блокировки (INV-4).
        let (dialog_applied, dialog_open) = {
            let mut state = lock(&self.state);
            let outcome = state.dialog.poll();
            let open = state.dialog.is_open();
            match outcome {
                Some(outcome) => {
                    let mut library = self
                        .library
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    native_dialog::apply_outcome(outcome, &mut state, &mut library);
                    (true, open)
                }
                None => (false, open),
            }
        };
        if dialog_applied {
            ctx.request_repaint();
            // Выбранные файлы попали в список сразу: окну плейлиста нужна
            // перерисовка, иначе список будет полон, а окно — старое.
            request_playlist_repaint(ctx, &lock(&self.state));
        }
        if dialog_open {
            // Ответ окна придёт из другого потока, а egui сам кадры не рисует:
            // без перерисовки приложение заметило бы выбор только при
            // следующем действии пользователя.
            ctx.request_repaint_after(DIALOG_POLL_INTERVAL);
        }
        // Отслеживаем смену системной темы ОС в runtime (`ThemeMode::System`,
        // `docs/07-platform.md`, §6).
        let system_dark = draw::system_dark(ctx);
        let theme_changed = {
            let mut state = lock(&self.state);
            if state.system_dark != system_dark {
                state.system_dark = system_dark;
                Some((
                    gladplayer_ui::theme::Theme::resolve(state.theme, state.system_dark),
                    state.show_eq,
                    state.show_playlist,
                    state.show_about,
                ))
            } else {
                None
            }
        };
        if let Some((theme, show_eq, show_playlist, show_about)) = theme_changed {
            draw::apply_theme(ctx, &theme);
            if show_eq {
                ctx.request_repaint_of(windows::EQUALIZER.viewport_id());
            }
            if show_playlist {
                ctx.request_repaint_of(windows::PLAYLIST.viewport_id());
            }
            if show_about {
                ctx.request_repaint_of(windows::about_viewport_id());
            }
        }
        draw_window(
            ctx,
            windows::PLAYER,
            &self.state,
            &self.client,
            &self.library,
        );
        // После обработки ввода в окне проигрывателя (клик Play/Next/Prev)
        // или команд из дочернего окна плейлиста движок может готовить трек:
        // просыпаемся, пока не придут `Loaded`/`Playing` (или ошибка).
        {
            let state = lock(&self.state);
            let client = self
                .client
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            request_audio_wake_up(ctx, &client, &state);
        }
        // Смена трека происходит и в корневом проходе (окончание трека,
        // медиа-клавиши, кнопки плеера): окно плейлиста надо разбудить,
        // чтобы оно прокрутилось к новой строке и выделило её
        // (`docs/05-playlist.md` §4). Прокрутку считает кадр плейлиста по
        // фактической высоте списка (`draw::playlist_data`).
        if lock(&self.state).current_track_changed() {
            request_playlist_repaint(ctx, &lock(&self.state));
        }
        self.ensure_on_screen(ctx);
        track_geometry(ctx, WindowKind::Player, &self.state);
        self.save_if_needed(ctx);
        self.save_session_if_needed(ctx);
        self.save_presets_if_needed(ctx);
    }
}

impl Drop for PlayerApp {
    fn drop(&mut self) {
        // Последняя запись геометрии при выходе из приложения (синхронный
        // сброс допустим при закрытии, как у `SessionWriter`).
        if take_dirty(&self.state) {
            let config = self.snapshot_config();
            self.config_writer.flush(config);
        }
        // Последняя запись состояния: плейлист и позиция переживают перезапуск
        // (docs/06-persistence.md, §5). Здесь ожидание-disk допустимо: окно
        // уже закрывается.
        let presets = {
            let mut state = lock(&self.state);
            if state.presets_dirty {
                state.presets_dirty = false;
                Some(state.custom_presets.clone())
            } else {
                None
            }
        };
        if let Some(presets) = presets {
            self.preset_writer.submit(presets);
        }
        let session = lock(&self.state).to_session();
        self.session.flush(session);
    }
}

/// Команда фоновому потоку записи `config.toml`.
enum ConfigCommand {
    Save(Config),
    Flush(Config, std::sync::mpsc::SyncSender<()>),
}

/// Фоновый поток записи `config.toml`: UI-поток никогда не ждёт `fsync` (INV-4).
#[derive(Debug)]
struct ConfigWriter {
    commands: Option<std::sync::mpsc::Sender<ConfigCommand>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl ConfigWriter {
    fn new(path: Option<PathBuf>) -> Self {
        let (commands, receiver) = std::sync::mpsc::channel();
        let handle = path.and_then(|path| {
            std::thread::Builder::new()
                .name("config-writer".to_owned())
                .spawn(move || {
                    while let Ok(command) = receiver.recv() {
                        match command {
                            ConfigCommand::Save(config) => {
                                if let Err(error) = config.save(&path) {
                                    tracing::warn!(%error, "не удалось сохранить конфигурацию");
                                }
                            }
                            ConfigCommand::Flush(config, ack) => {
                                if let Err(error) = config.save(&path) {
                                    tracing::warn!(%error, "не удалось сохранить конфигурацию");
                                }
                                let _ = ack.send(());
                                break;
                            }
                        }
                    }
                })
                .ok()
        });
        Self {
            commands: Some(commands),
            handle,
        }
    }

    fn submit(&self, config: Config) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(ConfigCommand::Save(config));
        }
    }

    fn flush(&self, config: Config) {
        let Some(commands) = &self.commands else {
            return;
        };
        let (ack_tx, ack_rx) = std::sync::mpsc::sync_channel(1);
        if commands.send(ConfigCommand::Flush(config, ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(Duration::from_secs(3));
        }
    }
}

impl Drop for ConfigWriter {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Интервал до следующего кадра спектра с учётом ожидания плейлиста.
///
/// `pending_follow` — окно плейлиста видимо и ещё не проследило новый трек;
/// `wait` — с какого момента корень его ждёт (обновляется здесь). Пока
/// плейлист не ответил, корень отступает на `PLAYLIST_FOLLOW_MARGIN`; когда
/// окно плейлиста проследило трек или ожидание истекло (`PLAYLIST_FOLLOW_WAIT`),
/// спектр возвращается к обычному интервалу.
fn spectrum_interval(pending_follow: bool, wait: &mut Option<Instant>, now: Instant) -> Duration {
    if !pending_follow {
        *wait = None;
        return SPECTRUM_FRAME_INTERVAL;
    }
    let since = *wait.get_or_insert(now);
    if now.saturating_duration_since(since) < PLAYLIST_FOLLOW_WAIT {
        SPECTRUM_FRAME_INTERVAL + PLAYLIST_FOLLOW_MARGIN
    } else {
        SPECTRUM_FRAME_INTERVAL
    }
}

/// Ошибка старта при недоступном устройстве вывода (D7).
///
/// Приложение продолжает работать с пустым клиентом: команды безопасно
/// отбрасываются, а пользователь видит причину на месте подзаголовка.
pub fn startup_error(audio_available: bool) -> Option<AppError> {
    (!audio_available).then(|| AppError::new("player.error.device"))
}

/// Применить язык из конфигурации до первого кадра (D5).
pub fn apply_startup_language(state: &AppState) {
    i18n::set_language(state.language);
}

/// Перенести настройки интерфейса из состояния в конфигурацию (D5).
///
/// Язык пишется кодом (`ru` / `en`), тема — кодом (`system` / `dark` / `light`),
/// энергосбережение — флагом; остальные поля конфигурации (плотность, устройства)
/// не трогаются.
pub fn sync_ui_config(config: &mut Config, state: &AppState) {
    config.ui.show_eq = state.show_eq;
    config.ui.show_playlist = state.show_playlist;
    config.ui.energy_saving = state.energy_saving;
    config.ui.language = state.language.code().to_owned();
    config.ui.theme = state.theme.code().to_owned();
}

/// Перенести правила воспроизведения в конфигурацию
/// (docs/06-persistence.md, §3, M5-R8, M5-R9).
pub fn sync_playback_config(config: &mut Config, state: &AppState) {
    config.playback.volume = state.volume;
    config.playback.shuffle = state.policy.shuffle;
    config.playback.repeat = repeat_code(state.policy.repeat).to_owned();
    config.playback.resampler = if state.resampler_fast {
        "fast".to_owned()
    } else {
        "quality".to_owned()
    };
    config.playback.gapless = state.gapless;
}

/// Позиция окна «О программе»: по центру проигрывателя, в пределах экрана.
fn about_position(ctx: &egui::Context, supported: bool) -> Option<Pos2> {
    if !supported {
        return None;
    }
    let pp = ctx.pixels_per_point();
    let player = ctx.input(|input| input.viewport().outer_rect)?;
    let area = draw::monitor_area(ctx);
    let size = egui::Vec2::new(
        layout::round_up_pixels(about::WIDTH, pp),
        layout::round_up_pixels(about::HEIGHT, pp),
    );
    let centered = Pos2::new(
        player.center().x - size.x / 2.0,
        player.center().y - size.y / 2.0,
    );
    Some(Pos2::new(
        layout::snap_pixels(
            centered
                .x
                .clamp(area.left(), (area.right() - size.x).max(area.left())),
            pp,
        ),
        layout::snap_pixels(
            centered
                .y
                .clamp(area.top(), (area.bottom() - size.y).max(area.top())),
            pp,
        ),
    ))
}

/// Поднять прилипшую группу, когда окно получило фокус.
///
/// Прилипшие окна ведут себя как одно окно (`docs/02-ui-spec.md` §5):
/// нажатие на любое из них поднимает всю группу на передний план. Смена
/// фокуса приходит в каждый вьюпорт отдельно, поэтому предыдущее окно
/// помнит состояние (`AppState::focused_window`).
pub fn handle_group_raise(ctx: &egui::Context, kind: WindowKind, state: &SharedState) {
    let focused = ctx.input(|input| input.viewport().focused.unwrap_or(false));
    let raise = {
        let mut guard = lock(state);
        if focused {
            if guard.focused_window == Some(kind) {
                false
            } else {
                guard.focused_window = Some(kind);
                true
            }
        } else {
            if guard.focused_window == Some(kind) {
                guard.focused_window = None;
            }
            false
        }
    };
    if !raise {
        return;
    }
    let group = {
        let guard = lock(state);
        let pp = ctx.pixels_per_point();
        let area = draw::monitor_area(ctx);
        let visible: Vec<WindowKind> = WindowKind::STACK
            .iter()
            .copied()
            .filter(|candidate| window_visible(&guard, *candidate))
            .collect();
        let rects: Vec<(WindowKind, egui::Rect)> = current_positions(&guard.geometry, area, pp)
            .into_iter()
            .filter(|(candidate, _)| visible.contains(candidate))
            .map(|(kind, position)| {
                (
                    kind,
                    egui::Rect::from_min_size(
                        position,
                        layout::window_size(kind, &guard.geometry, pp),
                    ),
                )
            })
            .collect();
        layout::attached_group(kind, &rects, theme::size::SNAP_DISTANCE)
    };
    crate::raise::raise_group(&group, kind);
}

/// Обработать перетаскивание окна за титул.
///
/// Окно двигаем сами (`OuterPosition`), а не через `StartDrag`: так виден
/// каждый шаг указателя и можно магнитным прилипанием собирать прилипшие
/// окна в одну группу (`docs/02-ui-spec.md` §5, `layout::snap_group`).
pub fn handle_window_drag(
    ctx: &egui::Context,
    kind: WindowKind,
    state: &SharedState,
    drag: &egui::Response,
) {
    let pointer_down = ctx.input(|input| input.pointer.any_down());
    let cursor = pointer_event_global(ctx);
    let mut guard = lock(state);

    if drag.drag_started() && guard.drag.is_none() {
        // Стартуем от точки нажатия, чтобы окно не «догоняло» курсор после
        // порога начала перетаскивания.
        let Some(cursor) = cursor.or_else(|| pointer_press_global(ctx)) else {
            return;
        };
        let start_cursor = pointer_press_global(ctx).unwrap_or(cursor);
        guard.drag = Some(WindowDrag {
            kind,
            last_cursor: start_cursor,
            detached: ctx.input(|input| input.modifiers.alt),
        });
    }

    let Some(session) = guard.drag.clone() else {
        return;
    };
    if session.kind != kind {
        return;
    }

    if let Some(cursor) = cursor {
        let delta = cursor - session.last_cursor;
        if delta != egui::Vec2::ZERO {
            if let Some(session) = guard.drag.as_mut() {
                session.last_cursor = cursor;
            }
            update_window_drag(ctx, &mut guard, delta);
        }
    }

    if drag.drag_stopped() || !pointer_down {
        guard.drag = None;
    }
}

/// Глобальная позиция курсора по движению/нажатию этого кадра.
///
/// Курсор приходит в координатах окна; начало координат окна — на экране из
/// `inner_rect`, поэтому сумма даёт экранную точку. Нужны только события
/// указателя этого кадра: сохранённая позиция от прошлого кадра устаревает,
/// когда окно переехало.
fn pointer_event_global(ctx: &egui::Context) -> Option<Pos2> {
    ctx.input(|input| {
        let local = input
            .raw
            .events
            .iter()
            .rev()
            .find_map(|event| match event {
                egui::Event::PointerMoved(position) => Some(*position),
                egui::Event::PointerButton { pos, .. } => Some(*pos),
                _ => None,
            })?;
        let origin = input.viewport().inner_rect?.min;
        Some(origin + local.to_vec2())
    })
}

/// Экранная позиция точки нажатия кнопкой мыши.
fn pointer_press_global(ctx: &egui::Context) -> Option<Pos2> {
    ctx.input(|input| {
        let local = input.pointer.press_origin()?;
        let origin = input.viewport().inner_rect?.min;
        Some(origin + local.to_vec2())
    })
}

/// Сдвинуть прилипшую группу на дельту указателя.
fn update_window_drag(ctx: &egui::Context, state: &mut AppState, delta: egui::Vec2) {
    let Some(session) = state.drag.clone() else {
        return;
    };
    if !state.window_positions_supported {
        return;
    }
    let pp = ctx.pixels_per_point();
    let area = draw::monitor_area(ctx);
    let geometry = state.geometry;
    let visible: Vec<WindowKind> = WindowKind::STACK
        .iter()
        .copied()
        .filter(|kind| window_visible(state, *kind))
        .collect();
    let positions = drag_positions(
        session.kind,
        delta,
        session.detached,
        &geometry,
        area,
        &visible,
        pp,
    );
    let mut changed = false;
    for (kind, position) in positions {
        if geometry_position(&state.geometry, kind) == Some(position) {
            continue;
        }
        set_geometry_position(state, kind, position);
        changed = true;
        if window_visible(state, kind) {
            ctx.send_viewport_cmd_to(
                window_viewport_id(kind),
                egui::ViewportCommand::OuterPosition(position),
            );
        }
    }
    if changed {
        state.dirty = true;
        ctx.request_repaint();
    }
}

/// Новые позиции видимых окон после сдвига перетаскиваемой группы.
///
/// Группа — связная компонента прилипших окон: прилипшие окна двигаются как
/// одно целое, свободные — независимо. Группа притягивается к другим окнам и
/// краям экрана (`layout::snap_group`). `detached` (`Alt`) двигает только
/// схваченное окно и не прилипает.
fn drag_positions(
    anchor_kind: WindowKind,
    delta: egui::Vec2,
    detached: bool,
    geometry: &layout::WindowGeometry,
    area: egui::Rect,
    visible: &[WindowKind],
    pp: f32,
) -> Vec<(WindowKind, Pos2)> {
    let positions: Vec<(WindowKind, Pos2)> = current_positions(geometry, area, pp)
        .into_iter()
        .filter(|(kind, _)| visible.contains(kind))
        .collect();
    if !positions.iter().any(|(kind, _)| *kind == anchor_kind) {
        return Vec::new();
    }

    let size_of = |kind: WindowKind| layout::window_size(kind, geometry, pp);
    let group = if detached {
        vec![anchor_kind]
    } else {
        let rects: Vec<(WindowKind, egui::Rect)> = positions
            .iter()
            .map(|(kind, position)| (*kind, egui::Rect::from_min_size(*position, size_of(*kind))))
            .collect();
        layout::attached_group(anchor_kind, &rects, theme::size::SNAP_DISTANCE)
    };

    let mut proposed = positions.clone();
    for (kind, position) in &mut proposed {
        if group.contains(kind) {
            *position += delta;
            *position = Pos2::new(
                layout::snap_pixels(position.x, pp),
                layout::snap_pixels(position.y, pp),
            );
        }
    }

    if !detached {
        let members: Vec<(WindowKind, Pos2, Vec2)> = group
            .iter()
            .filter_map(|kind| {
                proposed
                    .iter()
                    .find(|(candidate, _)| candidate == kind)
                    .map(|(_, position)| (*kind, *position, size_of(*kind)))
            })
            .collect();
        let externals: Vec<(WindowKind, Pos2, Vec2)> = proposed
            .iter()
            .filter(|(kind, _)| !group.contains(kind))
            .map(|(kind, position)| (*kind, *position, size_of(*kind)))
            .collect();
        let snap = layout::snap_group(
            &members,
            &externals,
            area,
            layout::snap_pixels(theme::size::WINDOW_GAP, pp),
            layout::snap_pixels(theme::size::SNAP_DISTANCE, pp),
            theme::size::SNAP_DISTANCE,
            pp,
        );
        for (kind, position) in &mut proposed {
            if group.contains(kind) {
                *position = Pos2::new(
                    layout::snap_pixels(position.x + snap.x, pp),
                    layout::snap_pixels(position.y + snap.y, pp),
                );
            }
        }
    }

    proposed
}

/// Текущие позиции всех окон: сохранённые или из дефолтного стека.
///
/// В отличие от `layout::positions`, сохранённая позиция не отбрасывается,
/// если окно вышло за экран: во время перетаскивания это нормальное состояние.
fn current_positions(
    geometry: &layout::WindowGeometry,
    area: egui::Rect,
    pp: f32,
) -> Vec<(WindowKind, Pos2)> {
    let fallback = layout::stack_layout(area, pp);
    WindowKind::STACK
        .iter()
        .map(|kind| {
            let position = geometry_position(geometry, *kind).unwrap_or_else(|| {
                fallback
                    .iter()
                    .find(|(candidate, _)| candidate == kind)
                    .map_or(Pos2::ZERO, |(_, position)| *position)
            });
            (*kind, position)
        })
        .collect()
}

/// Позиция окна в сохранённой геометрии.
fn geometry_position(geometry: &layout::WindowGeometry, kind: WindowKind) -> Option<Pos2> {
    match kind {
        WindowKind::Player => geometry.player,
        WindowKind::Equalizer => geometry.equalizer,
        WindowKind::Playlist => geometry.playlist,
    }
}

/// Записать позицию окна в геометрию; `true`, если она изменилась.
fn set_geometry_position(state: &mut AppState, kind: WindowKind, position: Pos2) -> bool {
    let slot = match kind {
        WindowKind::Player => &mut state.geometry.player,
        WindowKind::Equalizer => &mut state.geometry.equalizer,
        WindowKind::Playlist => &mut state.geometry.playlist,
    };
    if *slot == Some(position) {
        false
    } else {
        *slot = Some(position);
        true
    }
}

/// Видимо ли окно сейчас.
fn window_visible(state: &AppState, kind: WindowKind) -> bool {
    match kind {
        WindowKind::Player => true,
        WindowKind::Equalizer => state.show_eq,
        WindowKind::Playlist => state.show_playlist,
    }
}

/// Идентификатор вьюпорта окна.
fn window_viewport_id(kind: WindowKind) -> ViewportId {
    match kind {
        WindowKind::Player => ViewportId::ROOT,
        WindowKind::Equalizer => windows::EQUALIZER.viewport_id(),
        WindowKind::Playlist => windows::PLAYLIST.viewport_id(),
    }
}

/// Запомнить положение окна, если оно изменилось.
fn track_geometry(ctx: &egui::Context, kind: WindowKind, state: &SharedState) {
    let pp = ctx.pixels_per_point();
    let (position, size) = ctx.input(|input| {
        let viewport = input.viewport();
        (
            viewport.outer_rect.map(|rect| rect.min),
            viewport.inner_rect.map(|rect| rect.size()),
        )
    });
    let Some(position) = position else {
        return;
    };
    let size = size.map(|size| {
        egui::Vec2::new(
            layout::round_up_pixels(size.x, pp),
            layout::round_up_pixels(size.y, pp),
        )
    });
    let changed = {
        let mut guard = lock(state);
        let supported = guard.window_positions_supported;
        if guard.drag.is_some() {
            // Позиции во время перетаскивания ведёт `update_window_drag`: их
            // не должен перезаписать устаревший `outer_rect`, пока команда
            // `OuterPosition` ещё в пути. Размер плейлиста сохраняется отдельно.
            if kind == WindowKind::Playlist
                && let Some(size) = size
                && guard.geometry.playlist_size != Some(size)
            {
                guard.geometry.playlist_size = Some(size);
                guard.dirty = true;
                true
            } else {
                false
            }
        } else {
            let changed =
                track_geometry_update(&mut guard.geometry, kind, position, size, supported, pp);
            if changed {
                guard.dirty = true;
            }
            changed
        }
    };
    if changed {
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}

/// Обновить геометрию по текущему положению и размеру окна.
///
/// Позиция сохраняется только на платформах с позиционированием
/// (`saved_window_position`); размер плейлиста сохраняется всегда.
fn track_geometry_update(
    geometry: &mut layout::WindowGeometry,
    kind: WindowKind,
    position: Pos2,
    size: Option<egui::Vec2>,
    supported: bool,
    pixels_per_point: f32,
) -> bool {
    let position = layout::saved_window_position(position, supported, pixels_per_point);
    match kind {
        WindowKind::Player => match position {
            Some(position) => set_position(&mut geometry.player, position),
            None => false,
        },
        WindowKind::Equalizer => match position {
            Some(position) => set_position(&mut geometry.equalizer, position),
            None => false,
        },
        WindowKind::Playlist => {
            let moved = match position {
                Some(position) => set_position(&mut geometry.playlist, position),
                None => false,
            };
            let resized = match (geometry.playlist_size, size) {
                (Some(current), Some(size)) => current != size,
                (None, Some(_)) => true,
                _ => false,
            };
            if resized {
                geometry.playlist_size = size;
            }
            moved || resized
        }
    }
}

/// Запомнить позицию окна; `true`, если она изменилась.
fn set_position(slot: &mut Option<Pos2>, position: Pos2) -> bool {
    if *slot == Some(position) {
        return false;
    }
    *slot = Some(position);
    true
}

/// Забрать признак несохранённого состояния.
fn take_dirty(state: &SharedState) -> bool {
    let mut state = lock(state);
    let dirty = state.dirty;
    state.dirty = false;
    dirty
}

/// Есть ли несохранённые изменения состояния.
fn is_dirty(state: &SharedState) -> bool {
    lock(state).dirty
}

/// Отправить движку начальное состояние: громкость, эквалайзер и правила
/// воспроизведения.
fn send_initial_state(client: &mut AudioClient, state: &AppState) {
    // Громкость движка и интерфейса должна совпадать сразу (INV-5).
    let _ = client.send(Command::SetVolume(state.volume));
    // Эквалайзер: движок должен знать параметры до первого изменения.
    let _ = client.send(Command::SetEq { bands: state.eq });
    // Правила воспроизведения: применяются к первому же открываемому треку
    // (M5-R9, docs/06-persistence.md, §3).
    let _ = client.send(Command::SetResampler {
        fast: state.resampler_fast,
    });
    let _ = client.send(Command::SetGapless {
        enabled: state.gapless,
    });
}

/// Конфигурация окна из сохранённой геометрии.
fn window_config(position: Option<Pos2>, width: Option<f32>, height: Option<f32>) -> WindowConfig {
    WindowConfig {
        x: position.map(|position| position.x),
        y: position.map(|position| position.y),
        w: width,
        h: height,
    }
}

/// Параметры нативного окна: без декора, фиксированный размер.
///
/// Сохранённая позиция подставляется сразу: конфиг читается до `run_native`.
pub fn native_options(player: WindowConfig) -> NativeOptions {
    let viewport = ViewportBuilder::default()
        .with_title(brand::APP_NAME)
        .with_inner_size([theme::size::PLAYER_W, theme::size::PLAYER_H])
        .with_decorations(false)
        .with_resizable(false);
    let mut viewport = icon::apply(viewport);
    if let (Some(x), Some(y)) = (player.x, player.y) {
        viewport = viewport.with_position(Pos2::new(x, y));
    }
    NativeOptions {
        viewport,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladplayer_audio::EqBands;

    /// Старт приложения отправляет движку текущие параметры эквалайзера.
    #[test]
    fn startup_sends_the_eq_parameters() {
        let mut state = AppState::default();
        state.eq.enabled = true;
        state.eq.preamp_db = 3.0;
        state.eq.bands[4] = 6.0;
        let mut client = AudioClient::new_null();

        send_initial_state(&mut client, &state);

        let sent: Vec<EqBands> = client
            .sent_commands()
            .iter()
            .filter_map(|command| match command {
                Command::SetEq { bands } => Some(*bands),
                _ => None,
            })
            .collect();
        assert_eq!(sent, vec![state.eq]);
    }

    /// Геометрия из дефолтного стека.
    fn stack_geometry() -> layout::WindowGeometry {
        let area = egui::Rect::from_min_size(Pos2::ZERO, layout::FALLBACK_SCREEN);
        let positions = layout::stack_layout(area, 1.0);
        layout::WindowGeometry {
            player: positions
                .iter()
                .find(|(kind, _)| *kind == WindowKind::Player)
                .map(|(_, pos)| *pos),
            equalizer: positions
                .iter()
                .find(|(kind, _)| *kind == WindowKind::Equalizer)
                .map(|(_, pos)| *pos),
            playlist: positions
                .iter()
                .find(|(kind, _)| *kind == WindowKind::Playlist)
                .map(|(_, pos)| *pos),
            playlist_size: None,
        }
    }

    /// Прилипшие окна двигаются вместе.
    #[test]
    fn drag_moves_the_attached_group_as_one() {
        let geometry = stack_geometry();
        let area = egui::Rect::from_min_size(Pos2::ZERO, layout::FALLBACK_SCREEN);
        let visible = [
            WindowKind::Player,
            WindowKind::Equalizer,
            WindowKind::Playlist,
        ];
        let delta = egui::Vec2::new(-40.0, -30.0);

        let moved = drag_positions(
            WindowKind::Player,
            delta,
            false,
            &geometry,
            area,
            &visible,
            1.0,
        );

        for (kind, position) in moved {
            let base = geometry_position(&geometry, kind).expect("позиция окна");
            assert_eq!(position, base + delta, "окно {kind:?} не сдвинулось");
        }
    }

    /// Окно без прилипания (`Alt`) двигается одно.
    #[test]
    fn a_detached_window_moves_alone() {
        let geometry = stack_geometry();
        let area = egui::Rect::from_min_size(Pos2::ZERO, layout::FALLBACK_SCREEN);
        let visible = [
            WindowKind::Player,
            WindowKind::Equalizer,
            WindowKind::Playlist,
        ];
        let delta = egui::Vec2::new(-50.0, -20.0);

        let moved = drag_positions(
            WindowKind::Playlist,
            delta,
            true,
            &geometry,
            area,
            &visible,
            1.0,
        );

        for (kind, position) in moved {
            let base = geometry_position(&geometry, kind).expect("позиция окна");
            let expected = if kind == WindowKind::Playlist {
                base + delta
            } else {
                base
            };
            assert_eq!(position, expected, "окно {kind:?}");
        }
    }

    /// Окно, поднесённое к верхнему, прилипает к нему и выравнивается.
    #[test]
    fn drag_snaps_the_lower_window_to_the_upper() {
        let area = egui::Rect::from_min_size(Pos2::ZERO, layout::FALLBACK_SCREEN);
        let player = Pos2::new(100.0, 100.0);
        let player_bottom = player.y + WindowKind::Player.size().y;
        // Плейлист чуть ниже и правее прилипшего положения, но ещё вне порога.
        let playlist = Pos2::new(
            100.0 + 9.0,
            player_bottom + theme::size::SNAP_DISTANCE + 2.0,
        );
        let geometry = layout::WindowGeometry {
            player: Some(player),
            playlist: Some(playlist),
            ..layout::WindowGeometry::default()
        };
        let visible = [WindowKind::Player, WindowKind::Playlist];

        let moved = drag_positions(
            WindowKind::Playlist,
            egui::Vec2::new(-4.0, -4.0),
            false,
            &geometry,
            area,
            &visible,
            1.0,
        );

        let playlist = moved
            .iter()
            .find(|(kind, _)| *kind == WindowKind::Playlist)
            .map(|(_, position)| *position)
            .expect("плейлист");
        assert_eq!(
            playlist,
            Pos2::new(100.0, player_bottom + theme::size::WINDOW_GAP)
        );
    }

    /// Небольшой сдвиг прилипшей стопки возвращает её к отступу от края экрана.
    #[test]
    fn drag_snaps_an_attached_group_to_the_screen_margin() {
        let geometry = stack_geometry();
        let area = egui::Rect::from_min_size(Pos2::ZERO, layout::FALLBACK_SCREEN);
        let visible = [
            WindowKind::Player,
            WindowKind::Equalizer,
            WindowKind::Playlist,
        ];

        let moved = drag_positions(
            WindowKind::Playlist,
            egui::Vec2::new(0.0, 3.0),
            false,
            &geometry,
            area,
            &visible,
            1.0,
        );

        for (kind, position) in moved {
            let base = geometry_position(&geometry, kind).expect("позиция окна");
            assert_eq!(position, base, "окно {kind:?} должно остаться на месте");
        }
    }

    /// Wayland сохраняет размер плейлиста, но не позицию; X11 — и то, и другое.
    #[test]
    fn wayland_branch_keeps_size_and_skips_position() {
        let mut geometry = layout::WindowGeometry {
            playlist: Some(Pos2::new(100.0, 200.0)),
            playlist_size: Some(egui::Vec2::new(420.0, 292.0)),
            ..layout::WindowGeometry::default()
        };
        let size = Some(egui::Vec2::new(500.0, 400.0));

        let changed = track_geometry_update(
            &mut geometry,
            WindowKind::Playlist,
            Pos2::new(300.0, 400.0),
            size,
            false,
            1.5,
        );
        assert!(changed, "размер плейлиста обновился");
        assert_eq!(
            geometry.playlist,
            Some(Pos2::new(100.0, 200.0)),
            "позиция на Wayland не перезаписывается"
        );
        assert_eq!(geometry.playlist_size, size);

        let changed = track_geometry_update(
            &mut geometry,
            WindowKind::Playlist,
            Pos2::new(300.0, 400.0),
            size,
            true,
            1.5,
        );
        assert!(changed, "позиция обновилась");
        assert_eq!(geometry.playlist, Some(Pos2::new(300.0, 400.0)));
        assert_eq!(geometry.playlist_size, size);
    }

    /// Смена трека: пока окно плейлиста не проследило новый трек, корень
    /// отступает и назначает свой следующий кадр с запасом — иначе на Windows
    /// его `WM_PAINT` не даёт окну плейлиста нарисовать кадр
    /// (`docs/05-playlist.md`, §2).
    #[test]
    fn the_root_gives_way_while_the_playlist_has_not_followed() {
        let now = Instant::now();
        let mut wait = None;

        let interval = spectrum_interval(true, &mut wait, now);

        assert!(
            interval > SPECTRUM_FRAME_INTERVAL,
            "корень отступил, пока плейлист не ответил"
        );
        assert!(wait.is_some(), "момент ожидания запомнен");
    }

    /// Пока плейлист не ответил, запас держится; после ответа плейлиста
    /// (`pending_follow == false`) спектр возвращается к обычному темпу.
    #[test]
    fn the_root_resumes_its_pace_after_the_playlist_follows() {
        let now = Instant::now();
        let mut wait = None;

        let first = spectrum_interval(true, &mut wait, now);
        let later = spectrum_interval(true, &mut wait, now + Duration::from_millis(100));
        assert_eq!(later, first, "запас держится до ответа плейлиста");

        let normal = spectrum_interval(false, &mut wait, now + Duration::from_millis(120));
        assert_eq!(
            normal, SPECTRUM_FRAME_INTERVAL,
            "плейлист ответил — обычный темп"
        );
        assert!(wait.is_none(), "ожидание сброшено");
    }

    /// Если окно плейлиста не рисует (свёрнуто), ожидание не длится вечно:
    /// по истечении `PLAYLIST_FOLLOW_WAIT` спектр снова идёт как обычно.
    #[test]
    fn the_root_does_not_wait_forever_for_the_playlist() {
        let now = Instant::now();
        let mut wait = None;
        let _ = spectrum_interval(true, &mut wait, now);

        let late = spectrum_interval(
            true,
            &mut wait,
            now + PLAYLIST_FOLLOW_WAIT + Duration::from_millis(1),
        );

        assert_eq!(
            late, SPECTRUM_FRAME_INTERVAL,
            "ожидание ограничено по времени"
        );
    }
}
