//! Отрисовка окна: рамка, заголовок, горячие клавиши, ресайз.
//!
//! Здесь живёт всё, что общее у трёх окон. Политика закрытия решается
//! в крейте `app` (INV-5): рамка сообщает действие, `windows::outcome_for`
//! превращает его в решение, `app` его выполняет.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{self, Pos2, Rect, Vec2, ViewportId};
use gladplayer_audio::{Command, Transport};
use gladplayer_library::{Track, TrackState};
use gladplayer_ui::i18n;
use gladplayer_ui::theme::{self, Theme};
use gladplayer_ui::widgets::file_dialog::{self, FileDialogAction, FileDialogMode, FileDialogView};
use gladplayer_ui::widgets::frame::{self, FrameAction, WindowFrame};
use gladplayer_ui::widgets::player::PlayerView;
use gladplayer_ui::widgets::playlist::{
    EmptyState, PlaylistAction, PlaylistButton, PlaylistNav, PlaylistRow, PlaylistScroll,
    PlaylistView,
};
use gladplayer_ui::widgets::{eq, player, playlist, playlist_rows, text};

use crate::audio_client::{self, AudioClient};
use crate::demo;
use crate::layout::{self, WindowKind};
use crate::library_client::LibraryClient;
use crate::state::{AppState, SharedState, WindowBox, lock};
use crate::windows::{self, WindowOutcome, WindowSpec};

/// Толщина зоны ресайза, px.
const RESIZE_THICKNESS: f32 = 4.0;

/// Шаг seek колесом: ±5 с (`docs/02-ui-spec.md`, §2).
const SEEK_STEP_SECONDS: f64 = 5.0;

/// Шаг громкости колесом: ±2 % (`docs/02-ui-spec.md`, §2).
const VOLUME_STEP: f32 = 0.02;

/// Порог щелчка колеса: прокрутка меньше него — не шаг.
///
/// Берётся всплеск `raw_scroll_delta`: на один щелчок он приходит целиком
/// (на Windows — 120 точек, на macOS — единица), а сглаженная дельта
/// размазана по нескольким кадрам.
const SCROLL_CLICK: f32 = 1.0;

/// Отрисовать окно: рамка, заголовок, горячие клавиши.
pub fn draw_window(
    ctx: &egui::Context,
    spec: WindowSpec,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    library: &Arc<Mutex<LibraryClient>>,
) {
    let theme = {
        let guard = lock(state);
        Theme::resolve(guard.theme, guard.system_dark)
    };

    handle_shortcuts(ctx, state, client, library);
    handle_close_request(ctx, spec, state);

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let palette = theme.palette;
            // Корпус окна рисует рамка (`ui::widgets::frame`) — так же, как
            // в golden-снимках: один код на оба случая.
            let outcome = WindowFrame::new(i18n::t(spec.title_key))
                .with_maximize(spec.kind == WindowKind::Playlist)
                .show(ui, palette);
            apply_outcome(ctx, spec, outcome.action, state);
            {
                let mut guard = lock(state);
                draw_content(ui, palette, spec, &mut guard, client, library);
            }
            if spec.resizable {
                resize_handles(ui, ctx, spec);
            }
            // Рамка окна — последней, чтобы её не закрыл контент: без неё
            // окно сливается с фоном рабочего стола
            // (`docs/02-ui-spec.md`, §1).
            frame::draw_border(ui, palette);
        });
}

/// Содержимое окна: плеер берёт данные из состояния, остальные окна пока
/// фиктивные (`crate::demo`).
///
/// Что показывать, решает вызывающий (INV-5): виджет содержимого только
/// рисует переданные данные.
fn draw_content(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    spec: WindowSpec,
    state: &mut AppState,
    client: &Arc<Mutex<AudioClient>>,
    library: &Arc<Mutex<LibraryClient>>,
) {
    match spec.kind {
        WindowKind::Player => {
            let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
            let content = player_content(state);
            player::draw(ui, palette, &content.view);
            draw_error(ui, palette, &content);
            draw_session_banner(ui, palette, state);
            handle_player_input(ui, state, &mut client);
        }
        WindowKind::Equalizer => eq::draw(ui, palette, &demo::equalizer()),
        WindowKind::Playlist => {
            // Фильтр применяется в кадре: задержка считается от последнего
            // изменения текста (спека вехи §6, `docs/05-playlist.md` §5).
            update_search(ui, state);
            // Данные окна плейлиста — из состояния (INV-5).
            let data = playlist_data(state, ui);
            let view = PlaylistView {
                query: &data.query,
                counter: &data.counter,
                rows: &data.rows,
                empty: playlist_empty_state(state),
                density: state.density,
                footer_time: &data.footer_time,
                scroll: data.scroll,
                nav: data.nav,
                scanning: state.scan.is_running(),
            };
            // Виджет сообщает о действии, политику решает приложение (INV-5).
            let action = playlist::draw(ui, palette, &view);
            apply_playlist_action(ui.ctx(), state, action, &data, client, library);
            // Диалог выбора файлов — модальное окно поверх плейлиста
            // (`docs/02-ui-spec.md` §7, решение D5 спеки).
            draw_file_dialog(ui, palette, state, library);
        }
    }
}

/// Данные окна плейлиста, собранные из состояния (INV-5).
struct PlaylistData {
    /// Текст в поле поиска.
    query: String,
    /// Счётчик: «N из M» при активном фильтре, иначе «M треков · время».
    counter: String,
    /// Таймкод подвала: позиция и длительность играющего трека.
    footer_time: String,
    /// Строки списка: только видимые (INV-10).
    rows: Vec<PlaylistRow>,
    /// Прокрутка: смещение и границы содержимого.
    scroll: PlaylistScroll,
    /// Цели навигации с клавиатуры.
    nav: PlaylistNav,
    /// Полная высота содержимого, px.
    content_height: f32,
    /// Высота области списка, px.
    list_height: f32,
}

/// Собрать данные окна плейлиста из состояния.
fn playlist_data(state: &mut AppState, ui: &egui::Ui) -> PlaylistData {
    let footer_time = format!(
        "{} / {}",
        format_time(state.position),
        state
            .duration
            .map(format_time)
            .unwrap_or_else(|| i18n::t("window.player.placeholder_dash"))
    );

    // Прокрутка: смещение живёт в состоянии (INV-5), а диапазон строк считает
    // чистая функция `visible_range` (INV-10).
    let row_height = theme::size::list_row_height(state.density);
    let list_height = playlist_rows::list_height(ui.max_rect().height());
    let total_rows = state.playlist.visible().len();
    let content_height = total_rows as f32 * row_height;
    // Смещение держим в границах содержимого: список мог сократиться (фильтр,
    // удаление), а окно — изменить размер.
    state.clamp_playlist_scroll(content_height, list_height);
    let range =
        playlist_rows::visible_range(total_rows, row_height, list_height, state.playlist_scroll);
    let rows = build_rows(state, &range);
    // Цели навигации: число строк на экране считается по высоте области.
    let rows_per_page = ((list_height / row_height).floor() as usize).max(1);
    let nav = state.playlist_nav(rows_per_page);
    PlaylistData {
        query: state.search_input.clone(),
        counter: playlist_counter(state),
        footer_time,
        rows,
        scroll: PlaylistScroll {
            offset: state.playlist_scroll,
            total_rows,
            first_row: range.start,
        },
        nav,
        content_height,
        list_height,
    }
}

/// Счётчик окна плейлиста: «N из M», если фильтр активен, иначе
/// «M треков · суммарное время» (`docs/02-ui-spec.md` §4.2, L-2).
///
/// Числа — данные, формат — переводимая строка (INV-9): формат лежит в
/// ключе i18n, числа подставляются.
fn playlist_counter(state: &AppState) -> String {
    if state.scan.is_running() {
        // Идёт сканирование: счётчик показывает ход работы
        // (`docs/02-ui-spec.md` §4.2, L-2).
        let total = state.playlist.len().to_string();
        return i18n::t_with(
            "window.playlist.counter_scanning",
            &[("total", total.as_str())],
        );
    }
    if state.search_applied.is_some() {
        let visible = state.playlist.visible().len().to_string();
        let total = state.playlist.len().to_string();
        i18n::t_with(
            "window.playlist.counter_filtered",
            &[("visible", visible.as_str()), ("total", total.as_str())],
        )
    } else {
        // Суммарное время плейлиста — сумма длительностей треков.
        let time: Duration = state
            .playlist
            .items()
            .iter()
            .filter_map(|track| track.duration)
            .sum();
        let total = state.playlist.len().to_string();
        let tracks = i18n::t("window.playlist.tracks");
        let time = format_time(time);
        i18n::t_with(
            "window.playlist.counter_total",
            &[
                ("total", total.as_str()),
                ("tracks", tracks.as_str()),
                ("time", time.as_str()),
            ],
        )
    }
}

/// Состояние списка для виджета: плейлист пуст или фильтр ничего не нашёл.
///
/// Это разные состояния: пустой плейлист ждёт файлов, а пустой результат
/// фильтра — запроса, который ничего не нашёл (`docs/02-ui-spec.md` §4.2).
fn playlist_empty_state(state: &AppState) -> EmptyState {
    if state.playlist.is_empty() {
        return EmptyState::Empty;
    }
    if state.search_applied.is_some() && state.playlist.visible().is_empty() {
        return EmptyState::NoResults;
    }
    EmptyState::None
}

/// Строки окна плейлиста: только видимые.
///
/// Срез берётся по диапазону `visible_range`: цикл «по всем трекам» в
/// отрисовке запрещён (INV-10), поэтому в кадр попадают только строки
/// области списка плюс запас.
fn build_rows(state: &AppState, range: &Range<usize>) -> Vec<PlaylistRow> {
    let current = state.playlist.current().map(|track| track.id);
    let first = range.start;
    state
        .playlist
        .visible()
        .get(range.clone())
        .unwrap_or_default()
        .iter()
        .enumerate()
        .filter_map(|(row, index)| {
            let track = state.playlist.items().get(*index as usize)?;
            Some(PlaylistRow {
                id: track.id,
                number: first as u32 + row as u32 + 1,
                title: track.title.clone(),
                duration: row_duration(track),
                playing: Some(track.id) == current,
                selected: state.playlist.is_selected(track.id),
            })
        })
        .collect()
}

/// Применить действие плейлиста: политику решает крейт `app` (INV-5).
///
/// Виджет сообщает, что произошло; что с этим делать — решает приложение:
/// правила выделения, воспроизведение, удаление и отмена живут в состоянии
/// (`AppState`).
fn apply_playlist_action(
    ctx: &egui::Context,
    state: &mut AppState,
    action: PlaylistAction,
    data: &PlaylistData,
    client: &Arc<Mutex<AudioClient>>,
    library: &Arc<Mutex<LibraryClient>>,
) {
    let mut changed = false;
    match action {
        PlaylistAction::Scrolled { delta } => {
            state.scroll_playlist(delta, data.content_height, data.list_height);
            changed = true;
        }
        PlaylistAction::SearchChanged { text } => {
            state.set_search_input(text);
            changed = true;
        }
        PlaylistAction::RowClicked {
            id,
            index,
            modifiers,
        } => {
            state.select_row(id, index, modifiers);
            changed = true;
        }
        PlaylistAction::RowActivated { id } => {
            state.play_track(id);
            play_current(client, state);
            changed = true;
        }
        PlaylistAction::SelectionMoved { id } => {
            state.move_selection(id);
            changed = true;
        }
        PlaylistAction::Button(button) => {
            changed = apply_playlist_button(state, button, client, library);
        }
        PlaylistAction::RowMoved { from, to } => {
            state.move_row(from, to);
            changed = true;
        }
        PlaylistAction::FilesDropped { paths, index } => {
            // Файлы из проводника: пути разбирает io-пул (INV-4) — папка
            // импортируется целиком, файлы встают в точку дропа или в конец
            // (`docs/05-playlist.md` §2).
            let mut client = library.lock().unwrap_or_else(|poison| poison.into_inner());
            if client.submit_scan(paths, index) {
                // Идёт обход: на месте кнопки «ВСЕ» — «Отмена» (§4.2).
                state.start_scan();
            }
            changed = true;
        }
        PlaylistAction::None => {}
    }
    if changed {
        // Состояние изменилось: без перерисовки список остался бы прежним.
        // Перерисовка нужна и для автоскролла: он идёт, пока строку тянут.
        ctx.request_repaint();
    }
}

/// Применить команду плейлиста: политику решает крейт `app` (INV-5).
///
/// `true` — состояние изменилось, список надо перерисовать.
fn apply_playlist_button(
    state: &mut AppState,
    button: PlaylistButton,
    client: &Arc<Mutex<AudioClient>>,
    library: &Arc<Mutex<LibraryClient>>,
) -> bool {
    match button {
        // «+ ФАЙЛ» — диалог выбора файлов (`docs/02-ui-spec.md` §4, L-7).
        PlaylistButton::Add => {
            if state.file_dialog.open {
                // Диалог уже открыт: повторное нажатие его не сбрасывает.
                return true;
            }
            let dir = start_dir();
            state.open_file_dialog(FileDialogMode::Files, dir.clone());
            library
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .submit_list(dir);
            true
        }
        // «− ФАЙЛ» и `Delete`: убрать выделенное из списка, без подтверждения.
        PlaylistButton::Remove => {
            state.remove_selected();
            true
        }
        // «ВСЕ»: обойти каталог целиком (`docs/02-ui-spec.md` §4.2). Пока обход
        // идёт, на этом месте стоит «Отмена» — и она отменяет обход.
        //
        // Корня библиотеки у приложения нет, поэтому каталог выбирает
        // пользователь: обход домашнего каталога целиком приложение не
        // начинает никогда.
        PlaylistButton::All => {
            if state.scan.is_running() {
                // Отмена: обход в пуле останавливается на ходу, а результат
                // клиент отбросит.
                state.finish_scan();
                library
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .cancel_scan();
                true
            } else if state.file_dialog.open {
                // Диалог уже открыт: повторное нажатие его не сбрасывает.
                true
            } else {
                let dir = start_dir();
                state.open_file_dialog(FileDialogMode::Folder, dir.clone());
                library
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .submit_list(dir);
                true
            }
        }
        // `Ctrl+A`: выделить всё (`docs/02-ui-spec.md` §4.1).
        PlaylistButton::SelectAll => {
            state.select_all();
            true
        }
        // `Enter`: играть выделенное.
        PlaylistButton::Play => {
            if state.play_selected().is_some() {
                play_current(client, state);
                true
            } else {
                false
            }
        }
        // `Ctrl+Z`: отменить последнее действие.
        PlaylistButton::Undo => state.undo_last(),
    }
}

/// Диалог выбора файлов: модальное окно поверх плейлиста.
///
/// Содержимое каталога приходит из io-пула: UI-поток только отправляет
/// запрос и рисует готовый список (INV-4).
fn draw_file_dialog(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    state: &mut AppState,
    library: &Arc<Mutex<LibraryClient>>,
) {
    if !state.file_dialog.open {
        return;
    }
    let view = FileDialogView {
        mode: state.file_dialog.mode,
        dir: &state.file_dialog.dir,
        entries: &state.file_dialog.entries,
        selected: &state.file_dialog.selected,
        filter: &state.file_dialog.filter,
        loading: state.file_dialog.loading,
        error: state.file_dialog.error.as_deref(),
    };
    let action = file_dialog::draw(ui, palette, &view);
    match action {
        FileDialogAction::None => {}
        FileDialogAction::Open { dir } => {
            // Другой каталог: содержимое читает io-пул.
            state.set_file_dialog_dir(dir.clone());
            library
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .submit_list(dir);
        }
        FileDialogAction::Selection { selected } => {
            state.set_file_dialog_selection(selected);
        }
        FileDialogAction::Filter { text } => {
            state.set_file_dialog_filter(text);
        }
        FileDialogAction::Accept { paths } => {
            let mode = state.file_dialog.mode;
            state.close_file_dialog();
            let mut library = library.lock().unwrap_or_else(|poison| poison.into_inner());
            match mode {
                // Выбранные файлы: сразу в плейлист, в конец.
                FileDialogMode::Files => library.add_tracks(state, &paths, None),
                // Выбранный каталог: рекурсивный обход (`docs/05-playlist.md` §2).
                FileDialogMode::Folder => {
                    if library.submit_scan(paths, None) {
                        // Идёт обход: на месте кнопки «ВСЕ» — «Отмена» (§4.2).
                        state.start_scan();
                    }
                }
            }
        }
        FileDialogAction::Cancel => {
            state.close_file_dialog();
        }
    }
}

/// Каталог, с которого начинается диалог: домашний каталог пользователя.
///
/// Настройки корня библиотеки у приложения нет (`store::Config`), а
/// домашний каталог — единственное место, о котором пользователь знает.
/// Каталог показывается, но не обходится: обход запускает только то, что
/// пользователь выбрал сам.
fn start_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Загрузить играющий трек и запустить воспроизведение.
fn play_current(client: &Arc<Mutex<AudioClient>>, state: &mut AppState) {
    let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
    audio_client::load_current(&mut client, state);
}

/// Применить поисковый запрос, если пришло время.
///
/// Пока запрос ждёт задержку, планируем перерисовку: egui сам кадры не
/// рисует, а без перерисовки фильтр остался бы неприменённым (спека вехи §6).
fn update_search(ui: &egui::Ui, state: &mut AppState) {
    if let Some(delay) = state.pending_search_delay() {
        ui.ctx().request_repaint_after(delay);
        return;
    }
    if state.apply_pending_search() {
        // Фильтр применён: список изменился — нужен кадр.
        ui.ctx().request_repaint();
    }
}

/// Длительность строки: пока тег не прочитан — прочерк, недоступный файл —
/// пусто, и виджет покажет «нет файла» (`docs/05-playlist.md` §3).
///
/// Формат не поддерживается — тоже «нет файла»: в обоих случаях виджет
/// рисует подпись цветом `accentAttention` (спека вехи §5.2).
fn row_duration(track: &Track) -> Option<String> {
    if matches!(track.state, TrackState::Missing | TrackState::Unsupported) {
        return None;
    }
    Some(
        track
            .duration
            .map(format_time)
            .unwrap_or_else(|| i18n::t("window.player.placeholder_dash")),
    )
}

/// Время в виде `м:сс` или `ч:мм:сс`.
fn format_time(duration: Duration) -> String {
    let total = duration.as_secs();
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Данные окна проигрывателя из состояния (INV-5).
struct PlayerContent<'a> {
    /// Данные виджета.
    view: PlayerView<'a>,
    /// Сообщение об ошибке — если есть.
    error: Option<&'a str>,
}

/// Собрать данные окна проигрывателя из состояния (INV-5).
///
/// Ошибка из состояния занимает место подзаголовка: счётчик прерываний при
/// ошибке не показывается — ошибка важнее.
fn player_content(state: &AppState) -> PlayerContent<'_> {
    let error = state.error.as_deref();
    PlayerContent {
        view: PlayerView {
            title: state
                .playlist
                .current()
                .map(|track| track.title.as_str())
                .unwrap_or(""),
            subtitle: match error {
                Some(_) => "",
                None => state.subtitle.as_deref().unwrap_or(""),
            },
            codec: state.codec.as_deref().unwrap_or(""),
            position: state.position,
            duration: state.duration.unwrap_or(Duration::ZERO),
            playing: state.transport == Transport::Playing,
            loading: state.transport == Transport::Loading,
            volume: state.volume,
            muted: state.muted,
            // Спектр придёт вместе с анализатором (M3): пока полоса пуста.
            spectrum: [0.0; player::SPECTRUM_BARS],
        },
        error,
    }
}

/// Сообщение об ошибке — подписью в окне проигрывателя.
///
/// Место — подзаголовок окна: там же счётчик прерываний, но при ошибке он
/// не нужен. Цвет — `palette.error` (INV-1), текст уже переведён (INV-9):
/// приложение само собирает его из ключа и пути (`app/src/library_client.rs`).
///
/// Баннера ошибок в макете нет (`docs/02-ui-spec.md`, §2): сообщение показано
/// минимально — одной строкой на месте подзаголовка. Полноценный баннер
/// появится вместе с окном настроек.
fn draw_error(ui: &egui::Ui, palette: &theme::Palette, content: &PlayerContent<'_>) {
    let Some(error) = content.error else {
        return;
    };
    let origin = player_origin(ui);
    let message = format!("{}: {}", i18n::t("player.error.label"), error);
    text::draw_truncated(
        ui,
        origin + Vec2::new(player::SUBTITLE_X, player::SUBTITLE_Y - theme::TITLE_BAR_H),
        egui::Align2::LEFT_CENTER,
        &message,
        theme::body_font(theme::TypeScale::footnote()),
        theme::to_color32(palette.error),
        player::TRACK_TITLE_MAX_W,
    );
}

/// Баннер «Не удалось сохранить состояние».
///
/// Место — титульная полоса окна проигрывателя: подзаголовок занят ошибкой
/// аудио, а полоса свободна. Цвет — `accentAttention` (INV-1), текст
/// переведён (INV-9): баннер рисует приложение, а не виджет.
fn draw_session_banner(ui: &egui::Ui, palette: &theme::Palette, state: &AppState) {
    if !state.session_save_failed {
        return;
    }
    let window = ui.max_rect();
    // Правый край баннера — перед кнопками окна, левый — после заголовка.
    let right = window.max.x
        - frame::MINIMIZE_RIGHT
        - frame::MINIMIZE_WIDTH / 2.0
        - frame::BUTTON_HIT
        - theme::space::BASE;
    let left = window.min.x + frame::TITLE_LEFT;
    if right <= left {
        // Окно слишком узкое для баннера: текст не влез бы.
        return;
    }
    text::draw_truncated(
        ui,
        Pos2::new(right, window.min.y + theme::TITLE_BAR_H / 2.0),
        egui::Align2::RIGHT_CENTER,
        &i18n::t("session.error.save"),
        theme::body_font(theme::TypeScale::caption()),
        theme::to_color32(palette.accent_attention),
        right - left,
    );
}

/// Обработать клики и колесо в окне проигрывателя.
fn handle_player_input(ui: &egui::Ui, state: &mut AppState, client: &mut AudioClient) {
    let origin = player_origin(ui);

    // Кнопка play/pause: круг радиуса 14 в точке (PLAY_X, TRANSPORT_Y).
    let play = Rect::from_center_size(
        origin + Vec2::new(player::PLAY_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(player::PLAY_RADIUS * 2.0),
    );
    if ui
        .interact(play, ui.id().with("player.play"), egui::Sense::click())
        .clicked()
    {
        toggle_play(state, client);
    }

    // Кнопка stop: квадрат со стороной иконки транспорта.
    let stop = Rect::from_center_size(
        origin + Vec2::new(player::STOP_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(theme::icon::MEDIUM),
    );
    if ui
        .interact(stop, ui.id().with("player.stop"), egui::Sense::click())
        .clicked()
    {
        stop_playback(state, client);
    }

    // Иконка громкости (P-15): клик — включить или выключить звук.
    let volume_icon = Rect::from_center_size(
        origin + Vec2::new(player::VOLUME_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(theme::icon::MEDIUM),
    );
    if ui
        .interact(
            volume_icon,
            ui.id().with("player.volume"),
            egui::Sense::click(),
        )
        .clicked()
    {
        audio_client::toggle_mute(client, state);
    }

    // Seek: клик и перетаскивание по дорожке P-5.
    let track = seek_rect(origin);
    let response = ui.interact(
        track,
        ui.id().with("player.seek"),
        egui::Sense::click_and_drag(),
    );
    let pointer = response.interact_pointer_pos;
    if response.drag_stopped() {
        // Конец перетаскивания: позиция округляется до секунды.
        seek_by_pointer(state, client, &track, pointer, true);
    } else if response.dragged() {
        // Перетаскивание ведёт указатель с собой (захват), поэтому за
        // пределами дорожки доля просто ограничивается.
        seek_by_pointer(state, client, &track, pointer, false);
    } else if response.clicked() && track.contains(pointer.unwrap_or(Pos2::ZERO)) {
        seek_by_pointer(state, client, &track, pointer, false);
    }

    // Колесо: над дорожкой — seek ±5 с, над громкостью — ±2 %.
    let scroll = ui.input(|input| input.raw_scroll_delta.y);
    if scroll.abs() >= SCROLL_CLICK {
        let up = scroll > 0.0;
        if response.hovered() {
            let target = if up {
                state.position + Duration::from_secs_f64(SEEK_STEP_SECONDS)
            } else {
                state
                    .position
                    .saturating_sub(Duration::from_secs_f64(SEEK_STEP_SECONDS))
            };
            audio_client::seek(client, state, target);
        } else if volume_rect(origin).contains(
            ui.input(|input| input.pointer.hover_pos())
                .unwrap_or(Pos2::ZERO),
        ) {
            let delta = if up { VOLUME_STEP } else { -VOLUME_STEP };
            audio_client::set_volume(client, state, delta);
        }
    }
}

/// Кнопка play/pause: начать, возобновить или остановить воспроизведение.
fn toggle_play(state: &mut AppState, client: &mut AudioClient) {
    match state.transport {
        Transport::Playing => {
            let _ = client.send(Command::Pause);
        }
        Transport::Paused => {
            let _ = client.send(Command::Play);
        }
        _ => {
            // Трек не загружен: `Load` запускает его с начала.
            audio_client::load_current(client, state);
        }
    }
}

/// Кнопка stop: остановить воспроизведение и вернуть позицию в ноль.
fn stop_playback(state: &mut AppState, client: &mut AudioClient) {
    let _ = client.send(Command::Stop);
    state.transport = Transport::Stopped;
    state.position = Duration::ZERO;
    state.seek_target = None;
    state.track_switched = false;
    state.ended = false;
}

/// Начало координат содержимого окна проигрывателя.
///
/// Виджет (`ui::widgets::player`) считает координаты от этой точки: формула
/// повторяет его, иначе клики попадут не туда.
fn player_origin(ui: &egui::Ui) -> Pos2 {
    let window = ui.max_rect();
    Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H)
}

/// Прямоугольник дорожки seek (P-5).
///
/// Высота — из токенов темы: у P-5 высота дорожки 3 px, а для клика нужен
/// пояс вокруг неё (`docs/02-ui-spec.md`, §2).
fn seek_rect(origin: Pos2) -> Rect {
    Rect::from_center_size(
        origin
            + Vec2::new(
                (player::SEEK_LEFT + player::SEEK_RIGHT) / 2.0,
                player::SEEK_Y - theme::TITLE_BAR_H,
            ),
        Vec2::new(player::SEEK_RIGHT - player::SEEK_LEFT, theme::space::MEDIUM),
    )
}

/// Прямоугольник дорожки громкости (P-15).
fn volume_rect(origin: Pos2) -> Rect {
    Rect::from_center_size(
        origin
            + Vec2::new(
                (player::VOLUME_TRACK_LEFT + player::VOLUME_TRACK_RIGHT) / 2.0,
                player::TRANSPORT_Y - theme::TITLE_BAR_H,
            ),
        Vec2::new(
            player::VOLUME_TRACK_RIGHT - player::VOLUME_TRACK_LEFT,
            theme::space::MEDIUM,
        ),
    )
}

/// Seek по указателю: доля дорожки — время трека.
fn seek_by_pointer(
    state: &mut AppState,
    client: &mut AudioClient,
    track: &Rect,
    pointer: Option<Pos2>,
    round: bool,
) {
    let Some(pointer) = pointer else {
        return;
    };
    let Some(duration) = state.duration.filter(|value| !value.is_zero()) else {
        return;
    };
    let fraction = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
    let mut position = Duration::from_secs_f64(duration.as_secs_f64() * f64::from(fraction));
    if round {
        position = Duration::from_secs(position.as_secs_f64().round() as u64);
    }
    audio_client::seek(client, state, position);
}

/// Применить действие кнопок окна: политику решает крейт `app` (INV-5).
fn apply_outcome(ctx: &egui::Context, spec: WindowSpec, action: FrameAction, state: &SharedState) {
    match windows::outcome_for(spec.kind, action) {
        WindowOutcome::None => {}
        WindowOutcome::Minimize => {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        WindowOutcome::Maximize => {
            toggle_maximize(ctx, state);
        }
        WindowOutcome::Exit => {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Close);
        }
        WindowOutcome::Hide(kind) => {
            windows::hide(state, kind);
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    }
}

/// Развернуть плейлист на весь экран или вернуть прежний размер.
fn toggle_maximize(ctx: &egui::Context, state: &SharedState) {
    let area = monitor_area(ctx);
    let margin = theme::size::SNAP_DISTANCE;
    let minimum = windows::PLAYLIST.minimum.unwrap_or(Vec2::ZERO);
    let maximized = Vec2::new(
        (area.width() - margin * 2.0).max(minimum.x),
        (area.height() - margin * 2.0).max(minimum.y),
    );

    let (position, size) = {
        let mut state = lock(state);
        match state.playlist_restore.take() {
            Some(saved) => (saved.position, saved.size),
            None => {
                let current = ctx.input(|input| {
                    (
                        input.viewport().outer_rect.map(|rect| rect.min),
                        input.viewport().inner_rect.map(|rect| rect.size()),
                    )
                });
                let (Some(position), Some(size)) = current else {
                    return;
                };
                state.playlist_restore = Some(WindowBox { position, size });
                (area.min + Vec2::splat(margin), maximized)
            }
        }
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(position));
}

/// Закрытие окна средствами ОС (Alt+F4) — то же, что крестик.
fn handle_close_request(ctx: &egui::Context, spec: WindowSpec, state: &SharedState) {
    if spec.kind == WindowKind::Player {
        return;
    }
    if !ctx.input(|input| input.viewport().close_requested()) {
        return;
    }
    windows::hide(state, spec.kind);
    ctx.request_repaint_of(ViewportId::ROOT);
}

/// Горячие клавиши: `E` — эквалайзер, `L` — плейлист, `M` — звук.
///
/// egui доставляет клавиши только в сфокусированный вьюпорт, поэтому
/// обработчик один и для всех трёх окон.
///
/// `Ctrl+O` и `Ctrl+Shift+O` — диалог выбора файлов и каталога: они
/// глобальные (`docs/02-ui-spec.md` §6), а сам диалог живёт в окне плейлиста
/// (`docs/05-playlist.md` §2). В виджете списка их нет: там нет политики.
fn handle_shortcuts(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    library: &Arc<Mutex<LibraryClient>>,
) {
    if ctx.wants_keyboard_input() {
        return;
    }
    let mut changed = None;
    let mut open = None;
    let mut mute = false;
    ctx.input(|input| {
        if input.key_pressed(egui::Key::E) {
            changed = Some(WindowKind::Equalizer);
        } else if input.key_pressed(egui::Key::L) {
            changed = Some(WindowKind::Playlist);
        } else if input.key_pressed(egui::Key::O) {
            // `Ctrl+O` — файлы, `Ctrl+Shift+O` — каталог. Без `Ctrl` клавиша
            // «O» — обычный текст, и диалог не открывается.
            open = open_dialog_mode(input.modifiers);
        } else if input.key_pressed(egui::Key::M) {
            // `M` — звук: то же, что клик по иконке динамика (P-15).
            mute = true;
        }
    });
    if let Some(kind) = changed {
        windows::toggle(state, kind);
        ctx.request_repaint_of(ViewportId::ROOT);
    }
    if mute {
        let mut guard = lock(state);
        let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
        audio_client::toggle_mute(&mut client, &mut guard);
        ctx.request_repaint();
    }
    if let Some(mode) = open {
        // Диалог живёт в окне плейлиста: если окно скрыто, его надо показать
        // — иначе диалог открылся бы в невидимом окне.
        if !lock(state).show_playlist {
            windows::show(state, WindowKind::Playlist);
        }
        open_file_dialog(ctx, state, mode, library);
    }
}

/// Режим диалога по клавишам: `Ctrl+O` — файлы, `Ctrl+Shift+O` — каталог.
///
/// `command` — это `Ctrl` на Windows и Linux и `⌘` на macOS. Без него
/// клавиша «O» — обычный текст: диалог не открывается.
fn open_dialog_mode(modifiers: egui::Modifiers) -> Option<FileDialogMode> {
    if !modifiers.command {
        return None;
    }
    Some(if modifiers.shift {
        FileDialogMode::Folder
    } else {
        FileDialogMode::Files
    })
}

/// Открыть диалог выбора файлов: содержимое каталога читает io-пул.
fn open_file_dialog(
    ctx: &egui::Context,
    state: &SharedState,
    mode: FileDialogMode,
    library: &Arc<Mutex<LibraryClient>>,
) {
    let dir = start_dir();
    {
        let mut guard = lock(state);
        if guard.file_dialog.open {
            // Диалог уже открыт: повторное нажатие его не сбрасывает.
            return;
        }
        guard.open_file_dialog(mode, dir.clone());
    }
    library
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .submit_list(dir);
    ctx.request_repaint();
}

/// Зоны ресайза у краёв окна: лево, право, низ.
///
/// Полосы краёв не перекрываются с титульной полосой, поэтому захват края
/// не отнимает перетаскивание окна.
fn resize_handles(ui: &mut egui::Ui, ctx: &egui::Context, spec: WindowSpec) {
    let Some(minimum) = spec.minimum else {
        return;
    };
    let window = ui.max_rect();
    let pointer = ctx.input(|input| input.pointer.hover_pos());
    for (edge, strip) in layout::edge_strips(window, RESIZE_THICKNESS) {
        let response = ui.interact(strip, ui.id().with(("resize", edge)), egui::Sense::drag());
        if response.hovered() {
            ui.ctx().set_cursor_icon(cursor_for(edge));
        }
        if !response.dragged() {
            continue;
        }
        let Some(pointer) = pointer else {
            continue;
        };
        let result = layout::resize(window, edge, pointer, minimum);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(result.size));
        if let Some(position) = result.position {
            // `resize` считает в координатах окна — экранные добавляем сами.
            let origin = ctx.input(|input| input.viewport().outer_rect.map(|rect| rect.min));
            if let Some(origin) = origin {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                    origin + position.to_vec2(),
                ));
            }
        }
    }
}

/// Курсор изменения размера для края окна.
fn cursor_for(edge: layout::ResizeEdge) -> egui::CursorIcon {
    match edge {
        layout::ResizeEdge::Left | layout::ResizeEdge::Right => egui::CursorIcon::ResizeHorizontal,
        layout::ResizeEdge::Bottom => egui::CursorIcon::ResizeVertical,
    }
}

/// Прямоугольник монитора: egui отдаёт только полный размер экрана.
///
/// Рабочей области (без панели задач) API не даёт, а FFI запрещён
/// (INV-6) — поэтому окна привязываются к полному размеру экрана.
pub fn monitor_area(ctx: &egui::Context) -> Rect {
    let size = ctx.input(|input| input.viewport().monitor_size);
    match size {
        Some(size) => Rect::from_min_size(Pos2::ZERO, size),
        None => Rect::from_min_size(Pos2::ZERO, layout::FALLBACK_SCREEN),
    }
}

/// Тёмная ли системная тема.
pub fn system_dark(ctx: &egui::Context) -> bool {
    ctx.system_theme()
        .is_some_and(|theme| theme == egui::Theme::Dark)
}

/// Применить тему к контексту: egui разделяет стили по светлой и тёмной.
pub fn apply_theme(ctx: &egui::Context, theme: &Theme) {
    ctx.set_theme(if theme.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    theme::apply(ctx, theme);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladplayer_library::Playlist;
    use std::path::Path;
    use std::time::Duration;

    /// Трек с заданным состоянием файла.
    fn track_with_state(state: TrackState) -> Track {
        let mut playlist = Playlist::new();
        let id = playlist.push(Path::new("/music/one.mp3"));
        let track = playlist.track_mut(id).expect("трек в списке");
        track.state = state;
        playlist.items()[0].clone()
    }

    /// Файла нет или формат не тот: виджет покажет «нет файла» цветом
    /// `accentAttention` (спека вехи §5.2).
    #[test]
    fn unavailable_file_has_no_duration_in_the_row() {
        for state in [TrackState::Missing, TrackState::Unsupported] {
            let track = track_with_state(state);
            assert!(
                row_duration(&track).is_none(),
                "у трека в состоянии {state:?} длительности нет"
            );
        }
    }

    /// Теги ещё не прочитаны: вместо длительности — прочерк.
    #[test]
    fn unread_track_shows_a_placeholder() {
        let track = track_with_state(TrackState::Unknown);
        let placeholder = i18n::t("window.player.placeholder_dash");

        assert_eq!(row_duration(&track).as_deref(), Some(placeholder.as_str()));
    }

    /// Теги прочитаны, длительность известна: в строке видно время.
    #[test]
    fn read_track_shows_its_duration() {
        let mut playlist = Playlist::new();
        let id = playlist.push(Path::new("/music/one.mp3"));
        let track = playlist.track_mut(id).expect("трек в списке");
        track.state = TrackState::Ok;
        track.duration = Some(Duration::from_secs(125));
        let track = playlist.items()[0].clone();

        assert_eq!(row_duration(&track).as_deref(), Some("2:05"));
    }

    /// Теги прочитаны, но длительности в них нет: время придёт из движка,
    /// а пока — прочерк.
    #[test]
    fn read_track_without_duration_shows_a_placeholder() {
        let track = track_with_state(TrackState::Ok);
        let placeholder = i18n::t("window.player.placeholder_dash");

        assert_eq!(row_duration(&track).as_deref(), Some(placeholder.as_str()));
    }

    /// Ошибка из состояния доходит до отрисовки: она занимает подзаголовок
    /// окна проигрывателя.
    #[test]
    fn an_error_reaches_the_drawing_data() {
        let state = AppState {
            error: Some("Не удалось прочитать каталог".to_owned()),
            ..AppState::default()
        };

        let content = player_content(&state);

        assert_eq!(
            content.error,
            Some("Не удалось прочитать каталог"),
            "ошибка не попала в данные отрисовки"
        );
        assert!(
            content.view.subtitle.is_empty(),
            "подзаголовок уступает место ошибке"
        );
    }

    /// Ошибки нет — подзаголовок на месте: счётчик прерываний виден.
    #[test]
    fn a_subtitle_is_kept_without_an_error() {
        let state = AppState {
            subtitle: Some("прерывания: 3".to_owned()),
            ..AppState::default()
        };

        let content = player_content(&state);

        assert_eq!(content.view.subtitle, "прерывания: 3");
        assert!(content.error.is_none(), "ошибки быть не должно");
    }

    /// Плейлист из двух треков: один найден поиском.
    fn state_with_two_tracks() -> AppState {
        let mut state = AppState::default();
        state.playlist.push(Path::new("/music/one.mp3"));
        state.playlist.push(Path::new("/music/two.mp3"));
        state
    }

    /// Активный фильтр: счётчик показывает «N из M» (спека вехи §6).
    ///
    /// Формат берётся из i18n, поэтому проверка не зависит от языка.
    #[test]
    fn the_counter_shows_the_visible_and_the_total_counts() {
        let mut state = state_with_two_tracks();
        state.set_search_input("one".to_owned());
        state.apply_pending_search();

        let expected = i18n::t_with(
            "window.playlist.counter_filtered",
            &[("visible", "1"), ("total", "2")],
        );
        assert_eq!(
            playlist_counter(&state),
            expected,
            "счётчик показывает «N из M»"
        );
    }

    /// Без фильтра счётчик — «M треков · суммарное время»
    /// (`docs/02-ui-spec.md` §4.2, L-2).
    ///
    /// Формат берётся из i18n, поэтому проверка не зависит от языка.
    #[test]
    fn the_counter_shows_the_total_and_the_time_without_a_filter() {
        let mut state = AppState::default();
        let id = state.playlist.push(Path::new("/music/one.mp3"));
        state.playlist.push(Path::new("/music/two.mp3"));
        // Длительность одного трека: суммарное время плейлиста — 2:05.
        state
            .playlist
            .track_mut(id)
            .expect("трек в списке")
            .duration = Some(Duration::from_secs(125));

        let tracks = i18n::t("window.playlist.tracks");
        let expected = i18n::t_with(
            "window.playlist.counter_total",
            &[
                ("total", "2"),
                ("tracks", tracks.as_str()),
                ("time", "2:05"),
            ],
        );
        assert_eq!(
            playlist_counter(&state),
            expected,
            "счётчик показывает «M треков · время»"
        );
    }

    /// Идёт сканирование: счётчик показывает ход работы, а не состав
    /// плейлиста (`docs/02-ui-spec.md` §4.2, L-2).
    #[test]
    fn the_counter_shows_the_scan_progress() {
        let mut state = state_with_two_tracks();
        state.start_scan();

        let expected = i18n::t_with("window.playlist.counter_scanning", &[("total", "2")]);
        assert_eq!(
            playlist_counter(&state),
            expected,
            "счётчик показывает ход сканирования"
        );
    }

    /// `Ctrl+O` открывает диалог выбора файлов, `Ctrl+Shift+O` — каталог.
    #[test]
    fn ctrl_o_opens_the_dialog_and_ctrl_shift_o_opens_the_folder() {
        let command = egui::Modifiers {
            command: true,
            ..egui::Modifiers::default()
        };
        let command_shift = egui::Modifiers {
            command: true,
            shift: true,
            ..egui::Modifiers::default()
        };

        assert_eq!(
            open_dialog_mode(command),
            Some(FileDialogMode::Files),
            "Ctrl+O — выбор файлов"
        );
        assert_eq!(
            open_dialog_mode(command_shift),
            Some(FileDialogMode::Folder),
            "Ctrl+Shift+O — выбор каталога"
        );
    }

    /// Без `Ctrl` клавиша «O» ничего не открывает: это обычный текст.
    #[test]
    fn a_plain_o_does_not_open_the_dialog() {
        assert_eq!(
            open_dialog_mode(egui::Modifiers::default()),
            None,
            "клавиша «O» без Ctrl не открывает диалог"
        );
        assert_eq!(
            open_dialog_mode(egui::Modifiers {
                shift: true,
                ..egui::Modifiers::default()
            }),
            None,
            "Shift+O без Ctrl не открывает диалог"
        );
    }

    /// Клиент без пула и без аудио: кнопки проверяются без диска и звука.
    fn clients() -> (Arc<Mutex<AudioClient>>, Arc<Mutex<LibraryClient>>) {
        (
            Arc::new(Mutex::new(AudioClient::new_null())),
            Arc::new(Mutex::new(LibraryClient::new_null())),
        )
    }

    /// «ВСЕ» открывает диалог выбора каталога: обход всего запускает то,
    /// что пользователь выбрал сам (`docs/02-ui-spec.md` §4.2).
    #[test]
    fn the_all_button_opens_the_folder_dialog() {
        let mut state = AppState::default();
        let (client, library) = clients();

        let changed = apply_playlist_button(&mut state, PlaylistButton::All, &client, &library);

        assert!(changed, "состояние изменилось");
        assert!(state.file_dialog.open, "диалог не открыт");
        assert_eq!(
            state.file_dialog.mode,
            FileDialogMode::Folder,
            "режим диалога — каталог"
        );
    }

    /// «ВСЕ» во время сканирования — это «Отмена»: обход останавливается, а
    /// диалог не открывается (`docs/02-ui-spec.md` §4.2).
    #[test]
    fn the_all_button_cancels_a_running_scan() {
        let mut state = AppState::default();
        state.start_scan();
        let (client, library) = clients();

        let changed = apply_playlist_button(&mut state, PlaylistButton::All, &client, &library);

        assert!(changed, "состояние изменилось");
        assert!(!state.scan.is_running(), "обход не остановлен");
        assert!(!state.file_dialog.open, "диалог не должен открываться");
    }

    /// Сканирование кончилось: счётчик снова показывает состав плейлиста.
    #[test]
    fn the_counter_returns_to_the_playlist_after_a_scan() {
        let mut state = state_with_two_tracks();
        state.start_scan();
        state.finish_scan();

        assert_ne!(
            playlist_counter(&state),
            i18n::t_with("window.playlist.counter_scanning", &[("total", "2")]),
            "после сканирования счётчик обычный"
        );
    }

    /// Пустой плейлист: виджет рисует состояние «плейлист пуст».
    #[test]
    fn an_empty_playlist_is_empty() {
        let state = AppState::default();

        assert_eq!(
            playlist_empty_state(&state),
            EmptyState::Empty,
            "пустой плейлист — состояние «пусто»"
        );
    }

    /// Фильтр ничего не нашёл: список не пуст, но показать нечего —
    /// состояние «ничего не найдено» (`docs/02-ui-spec.md` §4.2).
    #[test]
    fn a_filter_without_matches_is_not_an_empty_playlist() {
        let mut state = state_with_two_tracks();
        state.set_search_input("нет-такого".to_owned());
        state.apply_pending_search();

        assert!(state.search_applied.is_some(), "фильтр активен");
        assert_eq!(
            playlist_empty_state(&state),
            EmptyState::NoResults,
            "фильтр без совпадений — состояние «ничего не найдено»"
        );
    }

    /// Фильтр нашёл треки: список обычный.
    #[test]
    fn a_filter_with_matches_is_an_ordinary_list() {
        let mut state = state_with_two_tracks();
        state.set_search_input("one".to_owned());
        state.apply_pending_search();

        assert_eq!(
            playlist_empty_state(&state),
            EmptyState::None,
            "есть строки — обычное состояние"
        );
    }
}
