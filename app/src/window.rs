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

use eframe::egui::{self, Pos2, ViewportBuilder, ViewportId};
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
use crate::state::{AppError, AppState, SharedState, decay_spectrum, lock};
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

/// Как часто приложение просыпается, пока io-пул занят.
///
/// Результаты пула приходят между кадрами, а egui без запроса перерисовки окно
/// не рисует. Без этого интервала список ждал бы следующего ввода
/// пользователя: обход папки заканчивался бы, а треки появлялись бы только
/// после движения мыши (`docs/05-playlist.md`, §2).
pub const LIBRARY_POLL_INTERVAL: Duration = Duration::from_millis(100);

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
    /// Путь к файлу конфигурации.
    config_path: Option<PathBuf>,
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
    /// Окно «О программе» уже поставлено по центру проигрывателя.
    about_created: bool,
    /// Проба холодного старта: пишет отчёт и закрывает окно, если задан флаг.
    startup: StartupProbe,
    /// Системное медиауправление: MPRIS/SMTC/MPRemoteCommandCenter (M5-2).
    media: MediaService,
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
            config_path,
            last_save: Instant::now(),
            last_update: Instant::now(),
            position_checked: false,
            session: SessionWriter::new(gladplayer_store::paths::session_file()),
            preset_writer: PresetWriter::new(gladplayer_store::paths::presets_file()),
            schedule: SaveSchedule::new(Instant::now()),
            about_created: false,
            startup: StartupProbe::from_env(started_at),
            media: MediaService::new(cc),
        }
    }

    /// Объявить видимые дочерние окна.
    ///
    /// Скрытое окно не объявляется — egui закрывает его в конце прохода.
    /// Объявлять нужно каждый проход, иначе egui сочтёт вьюпорт неиспользованным.
    fn declare_children(&mut self, ctx: &egui::Context) {
        let (show_eq, show_playlist, show_about, geometry, positions_supported) = {
            let state = lock(&self.state);
            (
                state.show_eq,
                state.show_playlist,
                state.show_about,
                state.geometry,
                state.window_positions_supported,
            )
        };
        let area = draw::monitor_area(ctx);
        let pp = ctx.pixels_per_point();
        let positions = layout::positions(&geometry, area, pp);

        for spec in [windows::EQUALIZER, windows::PLAYLIST] {
            let visible = match spec.kind {
                WindowKind::Equalizer => show_eq,
                WindowKind::Playlist => show_playlist,
                WindowKind::Player => true,
            };
            if !visible {
                continue;
            }
            let position = positions
                .iter()
                .find(|(kind, _)| *kind == spec.kind)
                .map(|(_, position)| *position)
                .unwrap_or(Pos2::ZERO);
            let saved = match spec.kind {
                WindowKind::Player => geometry.player,
                WindowKind::Equalizer => geometry.equalizer,
                WindowKind::Playlist => geometry.playlist,
            };
            let mut builder = ViewportBuilder::default()
                .with_title(gladplayer_ui::i18n::t(spec.title_key))
                .with_inner_size(layout::window_size(spec.kind, &geometry, pp))
                .with_decorations(false)
                .with_resizable(spec.resizable)
                // В панели задач и предпросмотре — только главное окно
                // проигрывателя; дочерние окна живут как вспомогательные.
                .with_taskbar(false)
                .with_icon(icon::window_icon());
            if let Some(position) =
                layout::apply_window_position(saved, position, positions_supported)
            {
                builder = builder.with_position(position);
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
            let mut builder = ViewportBuilder::default()
                .with_title(i18n::t(windows::ABOUT_TITLE_KEY))
                .with_inner_size(about_size)
                .with_decorations(false)
                .with_resizable(false)
                .with_taskbar(false)
                .with_icon(icon::window_icon());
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

    /// Перенести состояние в конфигурацию и записать её на диск.
    fn write_config(&mut self) {
        let Some(path) = self.config_path.clone() else {
            return;
        };
        let geometry = {
            let state = lock(&self.state);
            sync_ui_config(&mut self.config, &state);
            state.geometry
        };
        self.config.windows.player = window_config(geometry.player, None, None);
        self.config.windows.equalizer = window_config(geometry.equalizer, None, None);
        self.config.windows.playlist = window_config(
            geometry.playlist,
            geometry.playlist_size.map(|size| size.x),
            geometry.playlist_size.map(|size| size.y),
        );
        if let Err(error) = self.config.save(&path) {
            tracing::warn!(%error, "не удалось сохранить конфигурацию");
        }
    }

    /// Сохранить состояние сессии, если пора.
    ///
    /// Снимок уходит в отдельный поток: UI-поток диск не ждёт (INV-4).
    /// Ошибка записи — лог и баннер, приложение продолжает работать.
    fn save_session_if_needed(&mut self, ctx: &egui::Context) {
        self.report_session_outcome();
        let now = Instant::now();
        let playing = lock(&self.state).transport == Transport::Playing;
        // Пока троттлинг или период не вышли, состояние не трогают: снимок
        // плейлиста на каждый кадр собирать дорого.
        let Some(wait) = self.schedule.wait(now, playing) else {
            let state = lock(&self.state);
            if self.schedule.due(now, &state.playlist, playing) {
                let session = state.to_session();
                let signature = Signature::of(&state.playlist);
                self.session.submit(session);
                self.schedule.mark_saved(now, signature);
                // Результат записи придёт из потока: без перерисовки баннер об
                // ошибке появился бы только при следующем действии пользователя.
                ctx.request_repaint();
            }
            return;
        };
        // Ждать до следующей проверки, но не забыть о ней: без перерисовки
        // приложение перестанет обновляться и запись не случится.
        ctx.request_repaint_after(wait);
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
        self.declare_children(ctx);
        let player_visible = ctx.input(|input| !input.viewport().minimized.unwrap_or(false));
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
            ctx.request_repaint_after(SPECTRUM_FRAME_INTERVAL);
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
        draw_window(
            ctx,
            windows::PLAYER,
            &self.state,
            &self.client,
            &self.library,
        );
        self.ensure_on_screen(ctx);
        track_geometry(ctx, WindowKind::Player, &self.state);
        self.save_if_needed(ctx);
        self.save_session_if_needed(ctx);
        self.save_presets_if_needed(ctx);
    }
}

impl Drop for PlayerApp {
    fn drop(&mut self) {
        // Последняя запись геометрии при выходе из приложения.
        if take_dirty(&self.state) {
            self.write_config();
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
/// Язык пишется кодом (`ru` / `en`), энергосбережение — флагом; остальные
/// поля конфигурации (тема, плотность, устройства) не трогаются.
pub fn sync_ui_config(config: &mut Config, state: &AppState) {
    config.ui.show_eq = state.show_eq;
    config.ui.show_playlist = state.show_playlist;
    config.ui.energy_saving = state.energy_saving;
    config.ui.language = state.language.code().to_owned();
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

/// Обработать начало и конец перетаскивания окна за титул.
///
/// Во время перетаскивания плеера его дочерние окна двигаются следом
/// (`track_geometry`), а после отпускания окно прилипает к краям других окон
/// и экрана (`layout::snap_position`).
pub fn handle_window_drag(
    ctx: &egui::Context,
    kind: WindowKind,
    state: &SharedState,
    drag: &egui::Response,
) {
    let pointer_down = ctx.input(|input| input.pointer.any_down());
    let mut guard = lock(state);
    if drag.drag_started() {
        guard.drag = Some(kind);
    }
    if guard.drag != Some(kind) {
        return;
    }
    if drag.drag_stopped() || !pointer_down {
        finish_window_drag(ctx, &mut guard);
    }
}

/// Закончить перетаскивание: притянуть окно к сетке прилипания и сдвинуть
/// дочерние окна, если тянули плеер.
fn finish_window_drag(ctx: &egui::Context, state: &mut AppState) {
    let Some(kind) = state.drag.take() else {
        return;
    };
    if !state.window_positions_supported {
        return;
    }
    let pp = ctx.pixels_per_point();
    let area = draw::monitor_area(ctx);
    // ОС могла переставить окно за один проход (перетаскивание на Windows
    // иногда целиком идёт без кадров приложения): синхронизируем позицию
    // и сдвигаем дочерние окна на ту же дельту до прилипания.
    let actual = ctx.input(|input| input.viewport().outer_rect.map(|rect| rect.min));
    if let Some(actual) = actual {
        let actual = Pos2::new(
            layout::snap_pixels(actual.x, pp),
            layout::snap_pixels(actual.y, pp),
        );
        if let Some(old) = geometry_position(&state.geometry, kind) {
            let delta = actual - old;
            if delta != egui::Vec2::ZERO {
                if kind == WindowKind::Player {
                    let positions = current_positions(&state.geometry, area, pp);
                    for (candidate, position) in positions {
                        if candidate != WindowKind::Player {
                            set_geometry_position(state, candidate, position + delta);
                        }
                    }
                }
                set_geometry_position(state, kind, actual);
                state.dirty = true;
            }
        }
    }
    let geometry = state.geometry;
    let positions = current_positions(&geometry, area, pp);
    let Some(current) = positions
        .iter()
        .find(|(candidate, _)| *candidate == kind)
        .map(|(_, position)| *position)
    else {
        return;
    };
    let size = layout::window_size(kind, &geometry, pp);
    // Плеер тянет за собой всю группу — к самому себе группа не прилипает.
    let others: Vec<egui::Rect> = if kind == WindowKind::Player {
        Vec::new()
    } else {
        positions
            .iter()
            .filter(|(candidate, _)| *candidate != kind)
            .map(|(candidate, position)| {
                egui::Rect::from_min_size(*position, layout::window_size(*candidate, &geometry, pp))
            })
            .collect()
    };
    // `Alt` — свободное перетаскивание без прилипания.
    let snapped = if ctx.input(|input| input.modifiers.alt) {
        current
    } else {
        layout::snap_position(current, size, &others, area, theme::size::SNAP_DISTANCE, pp)
    };
    let delta = snapped - current;
    let mut changed = false;
    for (candidate, position) in positions {
        let moved = if candidate == kind || kind == WindowKind::Player {
            position + delta
        } else {
            position
        };
        if candidate == kind || kind == WindowKind::Player {
            changed |= set_geometry_position(state, candidate, moved);
            // Команда уходит даже без изменения сохранённой геометрии: выше
            // позиция могла быть обновлена до конца кадра, а окно ещё нет.
            if window_visible(state, candidate) {
                ctx.send_viewport_cmd_to(
                    window_viewport_id(candidate),
                    egui::ViewportCommand::OuterPosition(moved),
                );
            }
        }
    }
    if changed {
        state.dirty = true;
    }
}

/// Сдвинуть дочерние окна вместе с перетаскиваемым плеером.
fn shift_children(ctx: &egui::Context, state: &mut AppState, delta: egui::Vec2, pp: f32) {
    let area = draw::monitor_area(ctx);
    let positions = current_positions(&state.geometry, area, pp);
    for (kind, position) in positions {
        if kind == WindowKind::Player {
            continue;
        }
        let moved = position + delta;
        if set_geometry_position(state, kind, moved) && window_visible(state, kind) {
            ctx.send_viewport_cmd_to(
                window_viewport_id(kind),
                egui::ViewportCommand::OuterPosition(moved),
            );
        }
    }
    state.dirty = true;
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
        let dragging_player = supported && guard.drag == Some(WindowKind::Player);
        if dragging_player && kind != WindowKind::Player {
            // Позицию дочерних окон ведёт перетаскивание плеера: их
            // устаревший outer_rect не должен перезаписать сдвиг, пока
            // команда `OuterPosition` ещё в пути. Размер плейлиста
            // сохраняется отдельно.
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
            let old_position = geometry_position(&guard.geometry, kind);
            let changed =
                track_geometry_update(&mut guard.geometry, kind, position, size, supported, pp);
            if changed {
                guard.dirty = true;
                if kind == WindowKind::Player
                    && dragging_player
                    && let (Some(old), Some(new)) = (old_position, guard.geometry.player)
                {
                    let delta = new - old;
                    if delta != egui::Vec2::ZERO {
                        shift_children(ctx, &mut guard, delta, pp);
                    }
                }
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

/// Отправить движку начальное состояние: громкость и параметры эквалайзера.
fn send_initial_state(client: &mut AudioClient, state: &AppState) {
    // Громкость движка и интерфейса должна совпадать сразу (INV-5).
    let _ = client.send(Command::SetVolume(state.volume));
    // Эквалайзер: движок должен знать параметры до первого изменения.
    let _ = client.send(Command::SetEq { bands: state.eq });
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
    let mut viewport = ViewportBuilder::default()
        .with_title(brand::APP_NAME)
        .with_inner_size([theme::size::PLAYER_W, theme::size::PLAYER_H])
        .with_decorations(false)
        .with_resizable(false)
        .with_icon(icon::window_icon());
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
}
