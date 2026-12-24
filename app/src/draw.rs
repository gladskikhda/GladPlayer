//! Отрисовка окна: рамка, заголовок, горячие клавиши, ресайз.
//!
//! Здесь живёт всё, что общее у трёх окон. Политика закрытия решается
//! в крейте `app` (INV-5): рамка сообщает действие, `windows::outcome_for`
//! превращает его в решение, `app` его выполняет.

use std::ops::Range;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Pos2, Rect, Vec2, ViewportId};
use gladplayer_audio::{BAND_RANGE_DB, Command, PREAMP_RANGE_DB, Transport};
use gladplayer_library::{Track, TrackState};
use gladplayer_ui::i18n;
use gladplayer_ui::theme::{self, Theme, ThemeMode};
use gladplayer_ui::widgets::about::{self, AboutAction, AboutView};
use gladplayer_ui::widgets::eq::{self, EqAction, EqPresetItem, EqSaveDialog};
use gladplayer_ui::widgets::frame::{self, FrameAction, FrameButton, WindowFrame};
use gladplayer_ui::widgets::player::PlayerView;
use gladplayer_ui::widgets::playlist::{
    ContextAction, ContextMenuView, EmptyState, ImportChoice, PlaylistAction, PlaylistButton,
    PlaylistNav, PlaylistRow, PlaylistScroll, PlaylistView, PropertiesView,
};
use gladplayer_ui::widgets::{player, playlist, playlist_rows, text};

use crate::audio_client::{self, AudioClient};
use crate::brand;
use crate::eq_input;
use crate::eq_presets::{PresetNameError, builtin_presets};
use crate::layout::{self, WindowKind};
use crate::library_client::LibraryClient;
use crate::native_dialog::DialogKind;
use crate::reveal;
use crate::state::{AppError, AppState, SharedState, WindowBox, lock};
use crate::tooltip::{self, FrameTip, Hover, PlayerTip, PlaylistTip, Target};
use crate::windows::{self, WindowOutcome, WindowSpec};

/// Толщина зоны ресайза, px.
const RESIZE_THICKNESS: f32 = 4.0;

/// Шаг seek колесом и глобальными стрелками: ±5 с (`docs/02-ui-spec.md`, §2, §6).
const SEEK_STEP_SECONDS: f64 = 5.0;

/// Шаг seek стрелками в окне плейлиста: ±1 с (`docs/02-ui-spec.md`, §6).
const PLAYLIST_SEEK_STEP_SECONDS: f64 = 1.0;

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
    let (theme, positions_supported) = {
        let guard = lock(state);
        (
            Theme::resolve(guard.theme, guard.system_dark),
            guard.window_positions_supported,
        )
    };

    handle_shortcuts(ctx, state, client, Some(spec.kind));
    handle_close_request(ctx, spec, state);

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let palette = theme.palette;
            // Корпус окна рисует рамка (`ui::widgets::frame`) — так же, как
            // в golden-снимках: один код на оба случая.
            // На Wayland позиции окон не управляются (`positions_supported == false`),
            // поэтому включаем нативное перетаскивание (`ViewportCommand::StartDrag`).
            let outcome = WindowFrame::new(i18n::t(spec.title_key))
                .with_maximize(spec.kind == WindowKind::Playlist)
                .with_native_drag(!positions_supported)
                .show(ui, palette);
            apply_outcome(ctx, spec, outcome.action, state);
            if positions_supported {
                crate::window::handle_window_drag(ctx, spec.kind, state, &outcome.drag);
            }
            crate::window::handle_group_raise(ctx, spec.kind, state);
            let now = Instant::now();
            {
                let mut guard = lock(state);
                let content_hover = draw_content(ui, palette, spec, &mut guard, client, library);
                if tooltip_blocked(&guard, spec.kind) {
                    tooltip::clear(&mut guard, spec.kind);
                } else {
                    let hover = content_hover.or_else(|| frame_hover(ui, spec));
                    tooltip::update(&mut guard, spec.kind, hover, now);
                }
            }
            if spec.resizable {
                resize_handles(ui, ctx, spec);
            }
            // Рамка окна — последней, чтобы её не закрыл контент: без неё
            // окно сливается с фоном рабочего стола
            // (`docs/02-ui-spec.md`, §1).
            frame::draw_border(ui, palette);
            tooltip::draw(ui, palette, &lock(state), spec.kind, now);
        });
}

/// Нарисовать окно «О программе»: рамка, содержимое и действия (D3).
///
/// Окно — отдельный frameless-вьюпорт, позиция и размер не сохраняются.
/// Виджет возвращает действие, политику применяет крейт `app` (INV-5).
pub fn draw_about_window(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
) {
    let theme = {
        let guard = lock(state);
        Theme::resolve(guard.theme, guard.system_dark)
    };
    handle_shortcuts(ctx, state, client, None);
    if ctx.input(|input| input.viewport().close_requested()) {
        apply_about_action(ctx, state, AboutAction::Close);
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let palette = theme.palette;
            let outcome = WindowFrame::new(i18n::t(windows::ABOUT_TITLE_KEY)).show(ui, palette);
            match outcome.action {
                FrameAction::Close => apply_about_action(ctx, state, AboutAction::Close),
                FrameAction::Minimize => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                FrameAction::Maximize | FrameAction::None => {}
            }
            let (tab, language, theme_mode, energy_saving) = {
                let guard = lock(state);
                (
                    guard.about_tab,
                    guard.language,
                    guard.theme,
                    guard.energy_saving,
                )
            };
            let view = AboutView {
                name: brand::APP_NAME,
                version: brand::APP_VERSION,
                tab,
                language,
                theme: theme_mode,
                energy_saving,
            };
            let action = about::draw(ui, palette, &view);
            apply_about_action(ctx, state, action);
            frame::draw_border(ui, palette);
        });
}

/// Применить действие окна «О программе» (D3, D5).
fn apply_about_action(ctx: &egui::Context, state: &SharedState, action: AboutAction) {
    match action {
        AboutAction::None => {}
        AboutAction::SelectTab(tab) => {
            lock(state).about_tab = tab;
            ctx.request_repaint();
        }
        AboutAction::Close => {
            lock(state).show_about = false;
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        AboutAction::SetLanguage(language) => {
            let changed = {
                let mut guard = lock(state);
                if guard.language == language {
                    false
                } else {
                    guard.language = language;
                    guard.dirty = true;
                    true
                }
            };
            if changed {
                i18n::set_language(language);
                let (show_eq, show_playlist, show_about) = {
                    let guard = lock(state);
                    (guard.show_eq, guard.show_playlist, guard.show_about)
                };
                retitle_visible_windows(ctx, show_eq, show_playlist, show_about);
                repaint_visible_windows(ctx, show_eq, show_playlist, show_about);
            }
        }
        AboutAction::SetTheme(mode) => {
            let changed = {
                let mut guard = lock(state);
                if guard.theme == mode {
                    None
                } else {
                    guard.theme = mode;
                    guard.dirty = true;
                    Some((
                        Theme::resolve(guard.theme, guard.system_dark),
                        guard.show_eq,
                        guard.show_playlist,
                        guard.show_about,
                    ))
                }
            };
            if let Some((theme, show_eq, show_playlist, show_about)) = changed {
                apply_theme(ctx, &theme);
                repaint_visible_windows(ctx, show_eq, show_playlist, show_about);
            }
        }
        AboutAction::ToggleEnergySaving => {
            let (show_eq, show_playlist, show_about) = {
                let mut guard = lock(state);
                guard.energy_saving = !guard.energy_saving;
                guard.dirty = true;
                (guard.show_eq, guard.show_playlist, guard.show_about)
            };
            repaint_visible_windows(ctx, show_eq, show_playlist, show_about);
        }
    }
}

/// Обновить заголовки видимых окон после смены языка (D5).
fn retitle_visible_windows(
    ctx: &egui::Context,
    show_eq: bool,
    show_playlist: bool,
    show_about: bool,
) {
    if show_eq {
        ctx.send_viewport_cmd_to(
            windows::EQUALIZER.viewport_id(),
            egui::ViewportCommand::Title(i18n::t(windows::EQUALIZER.title_key)),
        );
    }
    if show_playlist {
        ctx.send_viewport_cmd_to(
            windows::PLAYLIST.viewport_id(),
            egui::ViewportCommand::Title(i18n::t(windows::PLAYLIST.title_key)),
        );
    }
    if show_about {
        ctx.send_viewport_cmd_to(
            windows::about_viewport_id(),
            egui::ViewportCommand::Title(i18n::t(windows::ABOUT_TITLE_KEY)),
        );
    }
}

/// Попросить перерисовку всех видимых окон после смены языка/флага (D5).
fn repaint_visible_windows(
    ctx: &egui::Context,
    show_eq: bool,
    show_playlist: bool,
    show_about: bool,
) {
    ctx.request_repaint_of(ViewportId::ROOT);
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

/// Содержимое окна: плеер, эквалайзер и плейлист берут данные из состояния.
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
) -> Option<Hover> {
    match spec.kind {
        WindowKind::Player => {
            let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
            let content = player_content(state);
            player::draw(ui, palette, &content.view());
            draw_error(ui, palette, &content);
            draw_session_banner(ui, palette, state);
            handle_player_input(ui, state, &mut client);
            player_hover(ui, state)
        }
        WindowKind::Equalizer => {
            let preset = eq_preset_name(state);
            let selected = state.eq_preset.as_deref();
            let mut labels: Vec<String> = builtin_presets()
                .iter()
                .map(|preset| preset_label(preset.name))
                .collect();
            let mut flags: Vec<bool> = builtin_presets()
                .iter()
                .map(|preset| selected == Some(preset.name))
                .collect();
            for custom in &state.custom_presets {
                labels.push(custom.name.clone());
                flags.push(selected == Some(custom.name.as_str()));
            }
            let items: Vec<EqPresetItem> = labels
                .iter()
                .zip(flags)
                .map(|(label, selected)| EqPresetItem {
                    label: label.as_str(),
                    selected,
                })
                .collect();
            let error = state.save_dialog_error();
            let error_text = error.map(|error| i18n::t(preset_error_key(error)));
            let dialog = state.eq_preset_dialog.as_ref().map(|dialog| EqSaveDialog {
                name: &dialog.name,
                error: error_text.as_deref(),
                save_enabled: error.is_none(),
            });
            let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
            let action = {
                let view = eq_content(state, &preset, &items, dialog);
                eq::draw(ui, palette, &view)
            };
            if let Some(action) = action {
                apply_eq_action(ui.ctx(), state, &mut client, action);
                None
            } else {
                eq_input::handle(ui, state, &mut client)
            }
        }
        WindowKind::Playlist => {
            // Фильтр применяется в кадре: задержка считается от последнего
            // изменения текста (спека вехи §6, `docs/05-playlist.md` §5).
            update_search(ui, state);
            // Данные окна плейлиста — из состояния (INV-5).
            let data = playlist_data(state, ui);
            let properties = properties_data(state);
            let context_menu = context_menu_view(state);
            let view = PlaylistView {
                query: &data.query,
                counter: &data.counter,
                rows: &data.rows,
                empty: playlist_empty_state(state),
                density: state.density,
                scroll: data.scroll,
                nav: data.nav,
                scanning: state.scan.is_running(),
                import_menu: state.import_menu,
                context_menu,
                properties: properties.as_ref().map(|data| PropertiesView {
                    title: &data.title,
                    artist: &data.artist,
                    album: &data.album,
                    duration: &data.duration,
                    path: &data.path,
                    state: data.state,
                }),
                clear_confirm: state.clear_confirm,
            };
            // Виджет сообщает о действии, политику решает приложение (INV-5).
            let action = playlist::draw(ui, palette, &view);
            if state.focus_search {
                state.focus_search = false;
                playlist::request_search_focus(ui);
            }
            apply_playlist_action(ui.ctx(), state, action, &data, client, library);
            playlist_hover(ui, state, &data)
        }
    }
}

/// Открытое меню или диалог окна: тултип не рисуется (D1).
fn tooltip_blocked(state: &AppState, kind: WindowKind) -> bool {
    match kind {
        WindowKind::Equalizer => state.eq_preset_menu || state.eq_preset_dialog.is_some(),
        WindowKind::Playlist => {
            state.import_menu
                || state.context_menu.is_some()
                || state.properties.is_some()
                || state.clear_confirm
        }
        WindowKind::Player => false,
    }
}

/// Подсказка кнопок рамки окна: хит-зоны из виджета рамки.
fn frame_hover(ui: &egui::Ui, spec: WindowSpec) -> Option<Hover> {
    let pointer = ui.input(|input| input.pointer.hover_pos())?;
    let window = ui.max_rect();
    let buttons = [
        (FrameButton::Minimize, FrameTip::Minimize, "window.minimize"),
        (FrameButton::Maximize, FrameTip::Maximize, "window.maximize"),
        (FrameButton::Close, FrameTip::Close, "window.close"),
    ];
    for (button, tip, key) in buttons {
        if button == FrameButton::Maximize && spec.kind != WindowKind::Playlist {
            continue;
        }
        if frame::button_rect(window, button).contains(pointer) {
            return Some((Target::Frame(tip), i18n::t(key), pointer));
        }
    }
    None
}

/// Прямоугольник однострочного текста от левого края до предельной ширины.
fn text_rect(center: Pos2, height: f32, max_width: f32) -> Rect {
    Rect::from_min_max(
        Pos2::new(center.x, center.y - height / 2.0),
        Pos2::new(center.x + max_width, center.y + height / 2.0),
    )
}

/// Подсказка окна проигрывателя: иконки транспорта и обрезанный текст.
fn player_hover(ui: &egui::Ui, state: &AppState) -> Option<Hover> {
    let pointer = ui.input(|input| input.pointer.hover_pos())?;
    let origin = player_origin(ui);
    let line_y = origin.y + player::TRANSPORT_Y - theme::TITLE_BAR_H;
    let play_key = if state.transport == Transport::Playing {
        "player.tooltip.pause"
    } else {
        "player.tooltip.play"
    };
    let (volume_tip, volume_key) = if state.muted {
        (PlayerTip::Mute, "player.tooltip.mute")
    } else {
        (PlayerTip::Volume, "player.tooltip.volume")
    };
    let controls = [
        (
            player::SHUFFLE_X,
            player::TRANSPORT_ICON,
            PlayerTip::Shuffle,
            "player.tooltip.shuffle",
        ),
        (
            player::REPEAT_X,
            player::TRANSPORT_ICON,
            PlayerTip::Repeat,
            "player.tooltip.repeat",
        ),
        (
            player::PREV_X,
            player::TRANSPORT_ICON,
            PlayerTip::Prev,
            "player.tooltip.prev",
        ),
        (
            player::PLAY_X,
            player::PLAY_RADIUS * 2.0,
            PlayerTip::PlayPause,
            play_key,
        ),
        (
            player::STOP_X,
            player::TRANSPORT_ICON,
            PlayerTip::Stop,
            "player.tooltip.stop",
        ),
        (
            player::NEXT_X,
            player::TRANSPORT_ICON,
            PlayerTip::Next,
            "player.tooltip.next",
        ),
        (
            player::VOLUME_X,
            player::TRANSPORT_ICON,
            volume_tip,
            volume_key,
        ),
    ];
    for (x, size, target, key) in controls {
        let center = Pos2::new(origin.x + x, line_y);
        if Rect::from_center_size(center, Vec2::splat(size)).contains(pointer) {
            return Some((Target::Player(target), i18n::t(key), pointer));
        }
    }

    let panel_buttons = [
        (player::EQ_BUTTON_Y, PlayerTip::Eq, "player.tooltip.eq"),
        (
            player::PLAYLIST_BUTTON_Y,
            PlayerTip::Playlist,
            "player.tooltip.playlist",
        ),
        (
            player::HELP_BUTTON_Y,
            PlayerTip::About,
            "player.tooltip.about",
        ),
    ];
    for (y, target, key) in panel_buttons {
        let center = Pos2::new(
            origin.x + player::PANEL_BUTTON_X,
            origin.y + y - theme::TITLE_BAR_H,
        );
        if Rect::from_center_size(center, Vec2::splat(theme::icon::INDICATOR)).contains(pointer) {
            return Some((Target::Player(target), i18n::t(key), pointer));
        }
    }

    let content = player_content(state);
    let title_center = origin
        + Vec2::new(
            player::TRACK_TITLE_X,
            player::TRACK_TITLE_Y - theme::TITLE_BAR_H,
        );
    let title_rect = text_rect(
        title_center,
        theme::TypeScale::subheading(),
        player::TRACK_TITLE_MAX_W,
    );
    if !content.title.is_empty()
        && title_rect.contains(pointer)
        && text::is_truncated(
            ui,
            content.title,
            theme::bold_font(theme::TypeScale::subheading()),
            player::TRACK_TITLE_MAX_W,
        )
    {
        return Some((
            Target::Player(PlayerTip::Title),
            content.title.to_owned(),
            pointer,
        ));
    }

    let artist_center = origin + Vec2::new(player::ARTIST_X, player::ARTIST_Y - theme::TITLE_BAR_H);
    let artist_rect = text_rect(
        artist_center,
        theme::TypeScale::body(),
        player::TRACK_TITLE_MAX_W,
    );
    if !content.artist.is_empty()
        && artist_rect.contains(pointer)
        && text::is_truncated(
            ui,
            content.artist,
            theme::body_font(theme::TypeScale::body()),
            player::TRACK_TITLE_MAX_W,
        )
    {
        return Some((
            Target::Player(PlayerTip::Artist),
            content.artist.to_owned(),
            pointer,
        ));
    }

    let album_center = origin + Vec2::new(player::ALBUM_X, player::ALBUM_Y - theme::TITLE_BAR_H);
    let album_rect = text_rect(
        album_center,
        theme::TypeScale::body(),
        player::TRACK_TITLE_MAX_W,
    );
    if !content.album.is_empty()
        && album_rect.contains(pointer)
        && text::is_truncated(
            ui,
            &content.album,
            theme::body_font(theme::TypeScale::body()),
            player::TRACK_TITLE_MAX_W,
        )
    {
        return Some((
            Target::Player(PlayerTip::Album),
            content.album.clone(),
            pointer,
        ));
    }

    let params_center = origin + Vec2::new(player::PARAMS_X, player::PARAMS_Y - theme::TITLE_BAR_H);
    let params_rect = text_rect(
        params_center,
        theme::TypeScale::footnote(),
        player::TRACK_TITLE_MAX_W,
    );
    if !content.params.is_empty()
        && params_rect.contains(pointer)
        && text::is_truncated(
            ui,
            &content.params,
            theme::body_font(theme::TypeScale::footnote()),
            player::TRACK_TITLE_MAX_W,
        )
    {
        return Some((
            Target::Player(PlayerTip::Params),
            content.params.clone(),
            pointer,
        ));
    }

    if let Some(error) = content.error {
        let message = format!("{}: {}", i18n::t("player.error.label"), error.message());
        if album_rect.contains(pointer)
            && text::is_truncated(
                ui,
                &message,
                theme::body_font(theme::TypeScale::footnote()),
                player::TRACK_TITLE_MAX_W,
            )
        {
            return Some((Target::Player(PlayerTip::Error), message, pointer));
        }
    }
    None
}

/// Подсказка окна плейлиста: кнопка play в подвале и обрезанное название строки.
fn playlist_hover(ui: &egui::Ui, state: &AppState, data: &PlaylistData) -> Option<Hover> {
    let pointer = ui.input(|input| input.pointer.hover_pos())?;
    let window = ui.max_rect();
    let origin = Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H);
    let width = window.width();
    let height = window.height();

    // Значки подвала (L-5): подписей нет — назначение показывается
    // тултипом (§8). Во время обхода на месте «добавить» — крестик
    // «Отмена» (§4.2).
    let top = origin.y + height - playlist::FOOTER_TOP_OFFSET - theme::TITLE_BAR_H;
    let bottom = origin.y + height - playlist::FOOTER_BOTTOM_OFFSET - theme::TITLE_BAR_H;
    let add_key = if state.scan.is_running() {
        "window.playlist.cancel"
    } else {
        "window.playlist.add"
    };
    let buttons = [
        (playlist::BUTTON_ADD_RIGHT_OFFSET, add_key, PlaylistTip::Add),
        (
            playlist::BUTTON_REMOVE_RIGHT_OFFSET,
            "window.playlist.remove",
            PlaylistTip::Remove,
        ),
        (
            playlist::BUTTON_ALL_RIGHT_OFFSET,
            "window.playlist.all",
            PlaylistTip::SelectAll,
        ),
    ];
    for (right_offset, key, tip) in buttons {
        let rect = Rect::from_min_max(
            Pos2::new(origin.x + width - right_offset - playlist::BUTTON_SIZE, top),
            Pos2::new(origin.x + width - right_offset, bottom),
        );
        if rect.contains(pointer) {
            return Some((Target::Playlist(tip), i18n::t(key), pointer));
        }
    }

    let list = playlist_rows::list_rect(origin, width, height);
    if !list.contains(pointer) {
        return None;
    }
    let row_height = theme::size::list_row_height(state.density);
    if row_height <= 0.0 {
        return None;
    }
    let absolute = ((pointer.y - list.top() + data.scroll.offset) / row_height).floor();
    let total = data.scroll.total_rows;
    if total == 0 || !absolute.is_finite() || absolute < 0.0 {
        return None;
    }
    let absolute = absolute as usize;
    if absolute >= total {
        return None;
    }
    let local = absolute.checked_sub(data.scroll.first_row)?;
    let row = data.rows.get(local)?;
    if text::is_truncated(
        ui,
        &row.title,
        theme::body_font(theme::TypeScale::body_small()),
        playlist_rows::title_max_width(width),
    ) {
        return Some((Target::RowTitle(row.id), row.title.clone(), pointer));
    }
    // Строка 2 — альбом: полный текст тоже в тултипе (§8).
    if let Some(album) = &row.album
        && text::is_truncated(
            ui,
            album,
            theme::body_font(theme::TypeScale::footnote()),
            playlist_rows::album_max_width(width),
        )
    {
        return Some((Target::RowAlbum(row.id), album.clone(), pointer));
    }
    None
}

/// Ключ i18n канонического имени встроенного пресета.
fn builtin_preset_key(name: &str) -> Option<&'static str> {
    match name {
        "Flat" => Some("window.eq.preset.flat"),
        "Rock" => Some("window.eq.preset.rock"),
        "Pop" => Some("window.eq.preset.pop"),
        "Jazz" => Some("window.eq.preset.jazz"),
        "Classical" => Some("window.eq.preset.classical"),
        "Vocal" => Some("window.eq.preset.vocal"),
        "Bass Boost" => Some("window.eq.preset.bass_boost"),
        "Treble Boost" => Some("window.eq.preset.treble_boost"),
        _ => None,
    }
}

/// Подпись пресета: встроенный — через i18n, пользовательский — как есть.
fn preset_label(name: &str) -> String {
    builtin_preset_key(name).map_or_else(|| name.to_owned(), i18n::t)
}

/// Название пресета для окна эквалайзера.
fn eq_preset_name(state: &AppState) -> String {
    state
        .eq_preset
        .as_deref()
        .map_or_else(|| i18n::t("window.eq.preset.custom"), preset_label)
}

/// Ключ i18n ошибки имени пресета.
fn preset_error_key(error: PresetNameError) -> &'static str {
    match error {
        PresetNameError::Empty => "window.eq.preset.error.empty",
        PresetNameError::TooLong => "window.eq.preset.error.too_long",
        PresetNameError::Builtin => "window.eq.preset.error.builtin",
        PresetNameError::Limit => "window.eq.preset.error.limit",
    }
}

/// Применить действие окна эквалайзера к состоянию (INV-5).
///
/// `SelectPreset` шлёт один `SetEq` с полным набором значений; действия,
/// меняющие список пресетов, будят корневой вьюпорт для фоновой записи.
fn apply_eq_action(
    ctx: &egui::Context,
    state: &mut AppState,
    client: &mut AudioClient,
    action: EqAction,
) {
    let changed = match action {
        EqAction::TogglePresetMenu => {
            state.eq_preset_menu = !state.eq_preset_menu;
            false
        }
        EqAction::ClosePresetMenu => {
            state.eq_preset_menu = false;
            false
        }
        EqAction::SelectPreset(index) => {
            if state.select_preset_index(index) {
                audio_client::apply_eq(client, state);
            }
            false
        }
        EqAction::SaveAs => {
            let default_name = if state.selected_preset_is_custom() {
                state.eq_preset.clone().unwrap_or_default()
            } else {
                i18n::t("window.eq.preset.custom")
            };
            state.open_save_dialog(default_name);
            false
        }
        EqAction::DeletePreset => state.delete_selected_preset(),
        EqAction::DialogNameChanged(name) => {
            state.set_save_dialog_name(name);
            false
        }
        EqAction::DialogSave => state.confirm_save_dialog(),
        EqAction::DialogCancel => {
            state.cancel_save_dialog();
            false
        }
    };
    // Действие меняет состояние после отрисовки кадра: без явного запроса
    // следующего кадра меню/диалог обновились бы только по следующему вводу.
    ctx.request_repaint();
    if changed {
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}

/// Данные окна эквалайзера из состояния (INV-5).
///
/// Значения полос — в долях: виджет ждёт −1..=1, а состояние хранит дБ.
/// Нормализация — делением на диапазон из крейта `audio`, без литералов
/// (INV-2).
fn eq_content<'a>(
    state: &AppState,
    preset: &'a str,
    presets: &'a [EqPresetItem<'a>],
    save_dialog: Option<EqSaveDialog<'a>>,
) -> eq::EqView<'a> {
    eq::EqView {
        enabled: state.eq.enabled,
        auto: false,
        preset,
        preamp: state.eq.preamp_db / PREAMP_RANGE_DB,
        bands: std::array::from_fn(|index| state.eq.bands[index] / BAND_RANGE_DB),
        presets,
        preset_menu: state.eq_preset_menu,
        delete_enabled: state.selected_preset_is_custom(),
        save_dialog,
    }
}

/// Данные окна плейлиста, собранные из состояния (INV-5).
struct PlaylistData {
    /// Текст в поле поиска.
    query: String,
    /// Счётчик над подвалом: «N из M» при активном фильтре, иначе
    /// «M треков · время».
    counter: String,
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

/// Данные карточки «Свойства» трека (D4).
struct PropertiesData {
    /// Название.
    title: String,
    /// Исполнитель или прочерк.
    artist: String,
    /// Альбом или прочерк.
    album: String,
    /// Длительность или прочерк.
    duration: String,
    /// Путь к файлу.
    path: String,
    /// Состояние файла.
    state: TrackState,
}

/// Собрать данные карточки «Свойства» из состояния (INV-5).
fn properties_data(state: &AppState) -> Option<PropertiesData> {
    let track = state.playlist.track(state.properties?)?;
    let dash = i18n::t("window.player.placeholder_dash");
    Some(PropertiesData {
        title: track.title.clone(),
        artist: track
            .artist
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| dash.clone()),
        album: track
            .album
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| dash.clone()),
        duration: track
            .duration
            .map(format_time)
            .unwrap_or_else(|| dash.clone()),
        path: track.path.display().to_string(),
        state: track.state,
    })
}

/// Данные контекстного меню строки для виджета (D2).
fn context_menu_view(state: &AppState) -> Option<ContextMenuView> {
    let menu = state.context_menu?;
    let track = state.playlist.track(menu.track)?;
    let playable = !matches!(track.state, TrackState::Missing | TrackState::Unsupported);
    let current = state.playlist.current().map(|track| track.id) == Some(menu.track);
    Some(ContextMenuView {
        pos: menu.pos,
        can_play: playable,
        can_play_next: playable && !current,
        can_remove: !matches!(
            state.playlist.selection(),
            gladplayer_library::Selection::None
        ),
        can_clear: !state.playlist.is_empty(),
    })
}

/// Собрать данные окна плейлиста из состояния.
fn playlist_data(state: &mut AppState, ui: &egui::Ui) -> PlaylistData {
    // Прокрутка: смещение живёт в состоянии (INV-5), а диапазон строк считает
    // чистая функция `visible_range` (INV-10).
    let row_height = theme::size::list_row_height(state.density);
    let list_height = playlist_rows::list_height(ui.max_rect().height());
    // Смена трека (окончание, «вперёд»/«назад», медиа-виджет): строка
    // нового трека должна быть в окне и выделена (`docs/05-playlist.md` §4).
    state.follow_current_track(row_height, list_height);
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
/// ключе i18n, числа подставляются. Суммарное время берётся из кэша `AppState`
/// за O(1), без обхода всех треков при отрисовке (INV-10).
fn playlist_counter(state: &mut AppState) -> String {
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
        let time = state.total_duration();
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

/// Строка 1 плейлиста: «Исполнитель — Название»; без исполнителя — только
/// название (`docs/02-ui-spec.md` §4.1). Формат — переводимая строка (INV-9):
/// числа и поля подставляются, разделитель лежит в ключе i18n.
fn row_line1(artist: Option<&str>, title: &str) -> String {
    match artist.filter(|value| !value.is_empty()) {
        Some(artist) => i18n::t_with(
            "window.playlist.row_title",
            &[("artist", artist), ("title", title)],
        ),
        None => title.to_owned(),
    }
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
                title: row_line1(track.artist.as_deref(), &track.title),
                album: track.album.clone().filter(|value| !value.is_empty()),
                duration: row_duration(track),
                state: track.state,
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
            play_current(ctx, client, state);
            changed = true;
        }
        PlaylistAction::SelectionMoved { id } => {
            state.move_selection(id);
            changed = true;
        }
        PlaylistAction::Button(button) => {
            changed = apply_playlist_button(ctx, state, button, client, library);
        }
        PlaylistAction::Import(choice) => {
            // Пункт меню импорта: открыть своё нативное окно ОС — выбор файлов
            // или выбор каталога (`docs/02-ui-spec.md`, §7; ADR-0021).
            state.close_import_menu();
            state.dialog.open(match choice {
                ImportChoice::Files => DialogKind::Files,
                ImportChoice::Folder => DialogKind::Folder,
            });
            wake_root_for_dialog(ctx);
            changed = true;
        }
        PlaylistAction::MenuClosed => {
            // `Esc` закрывает меню импорта (`docs/02-ui-spec.md`, §7).
            state.close_import_menu();
            changed = true;
        }
        PlaylistAction::ContextMenuOpened { id, index, pos } => {
            state.open_context_menu(id, index, pos);
            changed = true;
        }
        PlaylistAction::ContextMenuClosed => {
            state.close_context_menu();
            changed = true;
        }
        PlaylistAction::ContextAction(action) => {
            apply_context_action(ctx, state, action, client);
            changed = true;
        }
        PlaylistAction::CloseProperties => {
            state.close_properties();
            changed = true;
        }
        PlaylistAction::ClearConfirmed => {
            let had_current = state.playlist.current().is_some();
            if state.clear_playlist() && had_current {
                let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
                if let Err(error) = client.send(Command::Stop) {
                    tracing::warn!("команда остановки не доставлена: {error}");
                }
                ctx.request_repaint_of(ViewportId::ROOT);
            }
            changed = true;
        }
        PlaylistAction::ClearCancelled => {
            state.cancel_clear_confirm();
            changed = true;
        }
        PlaylistAction::RowMoved { from, to } => {
            state.move_row(from, to);
            if state.transport != Transport::Stopped && state.playlist.current().is_some() {
                let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
                audio_client::prefetch_next(&mut client, state);
            }
            changed = true;
        }
        PlaylistAction::FilesDropped { paths, index } => {
            // Файлы из проводника: пути разбирает io-пул (INV-4) — папка
            // импортируется целиком, файлы встают в точку дропа или в конец
            // (`docs/05-playlist.md` §2).
            let mut client = library.lock().unwrap_or_else(|poison| poison.into_inner());
            if client.submit_scan(paths, index) {
                // Идёт обход: на месте кнопки «+ ФАЙЛ/ПАПКА» — «Отмена» (§4.2).
                state.start_scan();
            }
            // Результат обхода забирает корневой проход (`pump_library`), а
            // дроп пришёл в окно плейлиста — дочерний вьюпорт. Без
            // пробуждения корня список обновился бы только после
            // следующего события главного окна (`docs/05-playlist.md` §2).
            ctx.request_repaint_of(ViewportId::ROOT);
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

/// Применить пункт контекстного меню строки (D2).
///
/// Меню закрывается при выборе любого пункта; политику действий решает
/// приложение (INV-5).
fn apply_context_action(
    ctx: &egui::Context,
    state: &mut AppState,
    action: ContextAction,
    client: &Arc<Mutex<AudioClient>>,
) {
    let Some(menu) = state.context_menu.take() else {
        return;
    };
    match action {
        ContextAction::Play => {
            state.play_track(menu.track);
            play_current(ctx, client, state);
        }
        ContextAction::PlayNext => {
            state.enqueue_play_next(menu.track);
            if state.playlist.current().is_some() {
                let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
                audio_client::prefetch_next(&mut client, state);
            }
        }
        ContextAction::Reveal => {
            if let Some(track) = state.playlist.track(menu.track) {
                reveal::spawn_reveal(&track.path);
            }
        }
        ContextAction::CopyPath => {
            if let Some(track) = state.playlist.track(menu.track) {
                ctx.copy_text(track.path.display().to_string());
            }
        }
        ContextAction::Remove => remove_selected_tracks(ctx, state, client),
        ContextAction::Properties => state.open_properties(menu.track),
        ContextAction::ClearList => state.open_clear_confirm(),
    }
}

/// Применить команду плейлиста: политику решает крейт `app` (INV-5).
///
/// `true` — состояние изменилось, список надо перерисовать.
fn apply_playlist_button(
    ctx: &egui::Context,
    state: &mut AppState,
    button: PlaylistButton,
    client: &Arc<Mutex<AudioClient>>,
    library: &Arc<Mutex<LibraryClient>>,
) -> bool {
    match button {
        // «+ ФАЙЛ/ПАПКА» — меню импорта: «Файлы…» или «Папка…»
        // (`docs/02-ui-spec.md`, §4, L-7). Пока идёт обход, на месте этой
        // кнопки — «Отмена», и она отменяет обход (§4.2).
        PlaylistButton::Add => {
            if state.scan.is_running() {
                // Отмена: обход в пуле останавливается на ходу, а результат
                // клиент отбросит.
                state.finish_scan();
                library
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .cancel_scan();
                true
            } else {
                state.toggle_import_menu();
                true
            }
        }
        // «− ФАЙЛ» и `Delete`: убрать выделенное из списка, без подтверждения.
        PlaylistButton::Remove => {
            remove_selected_tracks(ctx, state, client);
            true
        }
        // «ВСЕ» — выделить все треки: то же, что `Ctrl+A`
        // (`docs/02-ui-spec.md` §4.1).
        PlaylistButton::All => {
            state.select_all();
            true
        }
        // `Ctrl+A`: выделить всё (`docs/02-ui-spec.md` §4.1).
        PlaylistButton::SelectAll => {
            state.select_all();
            true
        }
        // `Enter`: играть выделенное.
        PlaylistButton::Play => {
            if state.play_selected().is_some() {
                play_current(ctx, client, state);
                true
            } else {
                false
            }
        }
        // `Ctrl+Z`: отменить последнее действие, согласуя играющий трек и
        // pre-roll с аудио-движком и пробуждая главное окно.
        PlaylistButton::Undo => {
            let active_track = state.playlist.current().map(|track| track.id);
            let was_active = state.transport != Transport::Stopped;
            if !state.undo_last() {
                return false;
            }
            if was_active {
                let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
                if let Some(id) = active_track
                    && state.playlist.track(id).is_some()
                {
                    state.playlist.set_current(id);
                    audio_client::prefetch_next(&mut client, state);
                } else {
                    audio_client::stop_playback(&mut client, state);
                    clear_track_telemetry(state);
                }
            }
            ctx.request_repaint_of(ViewportId::ROOT);
            true
        }
    }
}

/// Сбросить телеметрию трека (длительность, кодек, параметры потока), когда
/// текущего трека больше нет.
fn clear_track_telemetry(state: &mut AppState) {
    state.duration = None;
    state.codec = None;
    state.sample_rate = None;
    state.channels = None;
    state.underruns = 0;
}

/// Убрать выделенное из списка; удаление играющего трека останавливает
/// воспроизведение (`docs/05-playlist.md`, §8). Удаление прочих треков
/// обновляет или отменяет pre-roll, чтобы движок не сыграл удалённый трек.
fn remove_selected_tracks(
    ctx: &egui::Context,
    state: &mut AppState,
    client: &Arc<Mutex<AudioClient>>,
) {
    let removes_current = state
        .playlist
        .current()
        .is_some_and(|track| state.playlist.is_selected(track.id));
    state.remove_selected();
    if removes_current {
        let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
        audio_client::stop_playback(&mut client, state);
        clear_track_telemetry(state);
        ctx.request_repaint_of(ViewportId::ROOT);
    } else if state.transport != Transport::Stopped && state.playlist.current().is_some() {
        let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
        audio_client::prefetch_next(&mut client, state);
    }
}

/// Загрузить играющий трек и запустить воспроизведение.
///
/// Вызывается из окна плейлиста — дочернего вьюпорта: будим корневой вьюпорт,
/// чтобы `PlayerApp::update` сразу забрал события движка (`Loaded`/`Playing`)
/// и запросил обложку, не дожидаясь таймера сессии или движения мыши.
fn play_current(ctx: &egui::Context, client: &Arc<Mutex<AudioClient>>, state: &mut AppState) {
    let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
    audio_client::load_current(&mut client, state);
    ctx.request_repaint_of(ViewportId::ROOT);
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
/// пусто, и виджет выберет подпись по состоянию (`docs/05-playlist.md` §3).
///
/// `Missing` и `Unsupported` дают `None`: виджет рисует «нет файла» или
/// «не поддерживается» цветом `accentAttention` (D7).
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
    /// Название текущего трека (пусто — ничего не играет).
    title: &'a str,
    /// Исполнитель текущего трека.
    artist: &'a str,
    /// Альбом или счётчик прерываний.
    album: String,
    /// Параметры файла: кодек, частота, битрейт, каналы.
    params: String,
    /// Обложка текущего трека.
    cover: Option<player::CoverArt<'a>>,
    /// Позиция воспроизведения.
    position: Duration,
    /// Длительность текущего трека.
    duration: Duration,
    /// Идёт ли воспроизведение.
    playing: bool,
    /// Идёт ли открытие трека.
    loading: bool,
    /// Громкость 0.0..=1.0.
    volume: f32,
    /// Флаг mute.
    muted: bool,
    /// Спектр текущего трека для полосы визуализатора (M4-5).
    spectrum: [f32; player::SPECTRUM_BARS],
    /// Режим энергосбережения: статичная полоса спектра.
    energy_saving: bool,
    /// Включено ли перемешивание (P-8).
    shuffle: bool,
    /// Режим повтора (P-9).
    repeat: gladplayer_library::RepeatMode,
    /// Открыто ли окно эквалайзера.
    eq_open: bool,
    /// Открыто ли окно плейлиста.
    playlist_open: bool,
    /// Открыто ли окно «Справка и настройки».
    about_open: bool,
    /// Ошибка как ключ и подробность: перевод при отрисовке (D5).
    error: Option<&'a AppError>,
}

impl PlayerContent<'_> {
    /// Данные виджета проигрывателя, собранные из состояния.
    fn view(&self) -> PlayerView<'_> {
        PlayerView {
            title: self.title,
            artist: self.artist,
            album: &self.album,
            params: &self.params,
            cover: self.cover,
            position: self.position,
            duration: self.duration,
            playing: self.playing,
            loading: self.loading,
            volume: self.volume,
            muted: self.muted,
            spectrum: self.spectrum,
            energy_saving: self.energy_saving,
            shuffle: self.shuffle,
            repeat: self.repeat,
            eq_open: self.eq_open,
            playlist_open: self.playlist_open,
            about_open: self.about_open,
        }
    }
}

/// Собрать данные окна проигрывателя из состояния (INV-5).
///
/// Ошибка из состояния занимает место подзаголовка: счётчик прерываний при
/// ошибке не показывается — ошибка важнее. Подзаголовок собирается из
/// `state.underruns` и текущего языка, а не хранится переведённым в
/// состоянии (D5).
fn player_content(state: &AppState) -> PlayerContent<'_> {
    let error = state.error.as_ref();
    let track = state.playlist.current();
    let album = if error.is_some() {
        String::new()
    } else if state.underruns > 0 {
        format!("{}: {}", i18n::t("player.underruns"), state.underruns)
    } else {
        track
            .and_then(|track| track.album.clone())
            .unwrap_or_default()
    };
    let cover = track.and_then(|_| {
        state.album_art.as_ref().map(|art| player::CoverArt {
            key: art.key,
            image: &art.image,
        })
    });
    PlayerContent {
        title: track.map(|track| track.title.as_str()).unwrap_or(""),
        artist: track
            .and_then(|track| track.artist.as_deref())
            .unwrap_or(""),
        album,
        params: format_params(track, state),
        cover,
        position: state.position,
        duration: state.duration.unwrap_or(Duration::ZERO),
        playing: state.transport == Transport::Playing,
        loading: state.transport == Transport::Loading,
        volume: state.volume,
        muted: state.muted,
        spectrum: state.spectrum,
        energy_saving: state.energy_saving,
        shuffle: state.policy.shuffle,
        repeat: state.policy.repeat,
        eq_open: state.show_eq,
        playlist_open: state.show_playlist,
        about_open: state.show_about,
        error,
    }
}

/// Параметры файла одной строкой: `MP3, 44.1 кГц, 320 кбит/с, Стерео`.
fn format_params(track: Option<&Track>, state: &AppState) -> String {
    let Some(track) = track else {
        return String::new();
    };
    let mut parts = Vec::new();
    let codec = state
        .codec
        .clone()
        .filter(|codec| !codec.is_empty())
        .or_else(|| {
            track
                .path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(str::to_ascii_uppercase)
        });
    if let Some(codec) = codec {
        parts.push(codec);
    }
    if let Some(rate) = state.sample_rate.or(track.sample_rate) {
        let value = format_khz(rate);
        parts.push(i18n::t_with("player.format.khz", &[("value", &value)]));
    }
    if let Some(bitrate) = track.bitrate.filter(|value| *value > 0) {
        let value = bitrate.to_string();
        parts.push(i18n::t_with("player.format.kbps", &[("value", &value)]));
    }
    if let Some(channels) = state.channels.or(track.channels) {
        let channels = match channels {
            1 => i18n::t("player.format.mono"),
            2 => i18n::t("player.format.stereo"),
            count => {
                let value = count.to_string();
                i18n::t_with("player.format.channels", &[("value", &value)])
            }
        };
        parts.push(channels);
    }
    parts.join(", ")
}

/// Частота в кГц: целая, если делится на 1000, иначе с одним знаком.
fn format_khz(rate: u32) -> String {
    if rate.is_multiple_of(1000) {
        format!("{}", rate / 1000)
    } else {
        format!("{:.1}", f64::from(rate) / 1000.0)
    }
}

/// Сообщение об ошибке — подписью в окне проигрывателя.
///
/// Место — подзаголовок окна: там же счётчик прерываний, но при ошибке он
/// не нужен. Цвет — `accentAttention` (INV-1, D7), текст переводится в
/// момент отрисовки из ключа и подробности (INV-9, D5).
///
/// Баннера ошибок в макете нет (`docs/02-ui-spec.md`, §2): сообщение показано
/// минимально — одной строкой на месте подзаголовка. Полноценный баннер
/// появится вместе с окном настроек.
fn draw_error(ui: &egui::Ui, palette: &theme::Palette, content: &PlayerContent<'_>) {
    let Some(error) = content.error else {
        return;
    };
    let origin = player_origin(ui);
    let message = format!("{}: {}", i18n::t("player.error.label"), error.message());
    text::draw_truncated(
        ui,
        origin + Vec2::new(player::ALBUM_X, player::ALBUM_Y - theme::TITLE_BAR_H),
        egui::Align2::LEFT_CENTER,
        &message,
        theme::body_font(theme::TypeScale::footnote()),
        theme::to_color32(palette.accent_attention),
        player::TRACK_TITLE_MAX_W,
    );
}

/// Баннер «Не удалось сохранить состояние».
///
/// Место — титульная полоса окна проигрывателя: подзаголовок занят ошибкой
/// аудио, а полоса свободна. Цвет — `accentAttention` (INV-1), текст
/// переведён (INV-9): баннер рисует приложение, а не виджет.
fn draw_session_banner(ui: &egui::Ui, palette: &theme::Palette, state: &AppState) {
    if !state.session_save_failed && !state.preset_save_failed {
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

    // Shuffle: переключает режим перемешивания (P-8).
    let shuffle = Rect::from_center_size(
        origin + Vec2::new(player::SHUFFLE_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(theme::icon::INDICATOR),
    );
    if ui
        .interact(
            shuffle,
            ui.id().with("player.shuffle"),
            egui::Sense::click(),
        )
        .clicked()
    {
        audio_client::toggle_shuffle(client, state);
    }

    // Repeat: цикл выключен → все → один (P-9).
    let repeat = Rect::from_center_size(
        origin + Vec2::new(player::REPEAT_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(theme::icon::INDICATOR),
    );
    if ui
        .interact(repeat, ui.id().with("player.repeat"), egui::Sense::click())
        .clicked()
    {
        audio_client::cycle_repeat(client, state);
    }

    // Кнопка prev: предыдущий трек (P-10).
    let prev = Rect::from_center_size(
        origin + Vec2::new(player::PREV_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(theme::icon::INDICATOR),
    );
    if ui
        .interact(prev, ui.id().with("player.prev"), egui::Sense::click())
        .clicked()
    {
        let _ = audio_client::skip_previous(client, state);
    }

    // Кнопка next: следующий трек (P-14).
    let next = Rect::from_center_size(
        origin + Vec2::new(player::NEXT_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(theme::icon::INDICATOR),
    );
    if ui
        .interact(next, ui.id().with("player.next"), egui::Sense::click())
        .clicked()
    {
        let _ = audio_client::skip_next(client, state);
    }

    // Кнопка play/pause: круг радиуса PLAY_RADIUS в точке (PLAY_X, TRANSPORT_Y).
    let play = Rect::from_center_size(
        origin + Vec2::new(player::PLAY_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(player::PLAY_RADIUS * 2.0),
    );
    if ui
        .interact(play, ui.id().with("player.play"), egui::Sense::click())
        .clicked()
    {
        audio_client::toggle_play(client, state);
    }

    // Кнопка stop: квадрат со стороной иконки транспорта.
    let stop = Rect::from_center_size(
        origin + Vec2::new(player::STOP_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(player::TRANSPORT_ICON),
    );
    if ui
        .interact(stop, ui.id().with("player.stop"), egui::Sense::click())
        .clicked()
    {
        audio_client::stop_playback(client, state);
    }

    // Иконка громкости (P-15): клик — включить или выключить звук.
    let volume_icon = Rect::from_center_size(
        origin + Vec2::new(player::VOLUME_X, player::TRANSPORT_Y - theme::TITLE_BAR_H),
        Vec2::splat(player::TRANSPORT_ICON),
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

    // Кнопки панелей: эквалайзер, плейлист и справка/настройки открывают/закрывают окна.
    for (name, y, kind) in [
        ("player.eq", player::EQ_BUTTON_Y, WindowKind::Equalizer),
        (
            "player.playlist",
            player::PLAYLIST_BUTTON_Y,
            WindowKind::Playlist,
        ),
    ] {
        let button = Rect::from_center_size(
            origin + Vec2::new(player::PANEL_BUTTON_X, y - theme::TITLE_BAR_H),
            Vec2::splat(theme::icon::INDICATOR),
        );
        if ui
            .interact(button, ui.id().with(name), egui::Sense::click())
            .clicked()
        {
            windows::toggle_in_state(state, kind);
            ui.ctx().request_repaint();
        }
    }
    let about_button = Rect::from_center_size(
        origin
            + Vec2::new(
                player::PANEL_BUTTON_X,
                player::HELP_BUTTON_Y - theme::TITLE_BAR_H,
            ),
        Vec2::splat(theme::icon::INDICATOR),
    );
    if ui
        .interact(
            about_button,
            ui.id().with("player.about"),
            egui::Sense::click(),
        )
        .clicked()
    {
        state.show_about = !state.show_about;
        ui.ctx().request_repaint();
        if state.show_about {
            ui.ctx().request_repaint_of(windows::about_viewport_id());
        }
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

    // Дорожка громкости (P-15): клик и перетаскивание задают громкость по
    // точке указателя — доля дорожки от 0 до 1 (`docs/02-ui-spec.md`, §2, P-15).
    let volume_track = volume_rect(origin);
    let volume_response = ui.interact(
        volume_track,
        ui.id().with("player.volume.track"),
        egui::Sense::click_and_drag(),
    );
    if volume_response.clicked() || volume_response.dragged() {
        set_volume_by_pointer(
            state,
            client,
            &volume_track,
            volume_response.interact_pointer_pos,
        );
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

/// Громкость по указателю: доля дорожки — громкость.
///
/// Указатель за пределами дорожки не меняет ничего: доля ограничивается
/// диапазоном 0.0…1.0 (`docs/02-ui-spec.md`, §2, P-15).
fn set_volume_by_pointer(
    state: &mut AppState,
    client: &mut AudioClient,
    track: &Rect,
    pointer: Option<Pos2>,
) {
    let Some(pointer) = pointer else {
        return;
    };
    let fraction = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
    audio_client::set_volume_to(client, state, fraction);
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
    let pp = ctx.pixels_per_point();
    let area = monitor_area(ctx);
    let margin = layout::snap_pixels(theme::size::SNAP_DISTANCE, pp);
    let minimum = windows::PLAYLIST.minimum.unwrap_or(Vec2::ZERO);
    let maximized = Vec2::new(
        layout::round_up_pixels((area.width() - margin * 2.0).max(minimum.x), pp),
        layout::round_up_pixels((area.height() - margin * 2.0).max(minimum.y), pp),
    );

    let (position, size, supported) = {
        let mut state = lock(state);
        let supported = state.window_positions_supported;
        let (position, size) = match state.playlist_restore.take() {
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
                (
                    Pos2::new(
                        layout::snap_pixels(area.min.x + margin, pp),
                        layout::snap_pixels(area.min.y + margin, pp),
                    ),
                    maximized,
                )
            }
        };
        (position, size, supported)
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    if supported {
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(position));
    }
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
/// Обработать глобальные горячие клавиши (`docs/02-ui-spec.md`, §6).
///
/// egui доставляет клавиши только в сфокусированный вьюпорт, поэтому
/// обработчик один и для всех окон. `source` нужен для контекстных
/// исключений: в плейлисте `←/→` перематывают на ±1 с, а `↑/↓` не
/// перехватывают навигацию по строкам и полосам эквалайзера.
///
/// `Ctrl/⌘+O` и `Ctrl/⌘+Shift+O` — нативное окно ОС выбора файлов и каталога:
/// они глобальные (`docs/02-ui-spec.md` §6, ADR-0021).
fn handle_shortcuts(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    source: Option<WindowKind>,
) {
    if ctx.wants_keyboard_input() {
        return;
    }
    let eq_band_focused = source == Some(WindowKind::Equalizer) && lock(state).eq_focus.is_some();
    let allow_volume_arrows = source != Some(WindowKind::Playlist) && !eq_band_focused;

    let mut changed = None;
    let mut open = None;
    let mut mute = false;
    let mut play_pause = false;
    let mut skip = None;
    let mut seek_dir = None;
    let mut volume_dir = None;
    let mut focus_search = false;
    let mut toggle_theme = false;
    let mut dismiss = false;
    let mut toggle_about = false;
    ctx.input(|input| {
        let no_mods = !input.modifiers.command && !input.modifiers.ctrl && !input.modifiers.alt;
        let cmd_only = input.modifiers.command && !input.modifiers.shift && !input.modifiers.alt;

        if no_mods && input.key_pressed(egui::Key::Space) {
            play_pause = true;
        } else if cmd_only && input.key_pressed(egui::Key::ArrowRight) {
            skip = Some(true);
        } else if cmd_only && input.key_pressed(egui::Key::ArrowLeft) {
            skip = Some(false);
        } else if no_mods && input.key_pressed(egui::Key::ArrowRight) {
            seek_dir = Some(true);
        } else if no_mods && input.key_pressed(egui::Key::ArrowLeft) {
            seek_dir = Some(false);
        } else if allow_volume_arrows && no_mods && input.key_pressed(egui::Key::ArrowUp) {
            volume_dir = Some(1.0);
        } else if allow_volume_arrows && no_mods && input.key_pressed(egui::Key::ArrowDown) {
            volume_dir = Some(-1.0);
        } else if no_mods && input.key_pressed(egui::Key::E) {
            changed = Some(WindowKind::Equalizer);
        } else if no_mods && input.key_pressed(egui::Key::L) {
            changed = Some(WindowKind::Playlist);
        } else if input.key_pressed(egui::Key::O) {
            // `Ctrl/⌘+O` — файлы, `Ctrl/⌘+Shift+O` — каталог. Без модификатора
            // клавиша «O» — обычный текст, и диалог не открывается.
            open = open_dialog_mode(input.modifiers);
        } else if cmd_only && input.key_pressed(egui::Key::F) {
            focus_search = true;
        } else if cmd_only && input.key_pressed(egui::Key::T) {
            toggle_theme = true;
        } else if no_mods && input.key_pressed(egui::Key::M) {
            // `M` — звук: то же, что клик по иконке динамика (P-15).
            mute = true;
        }
        if input.key_pressed(egui::Key::F1) {
            toggle_about = true;
        }
        if input.key_pressed(egui::Key::Escape) {
            // `Esc` убирает тултип (D1): возвращается, только когда курсор
            // уйдёт с цели.
            dismiss = true;
        }
    });
    if play_pause {
        let mut guard = lock(state);
        let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
        audio_client::toggle_play(&mut client, &mut guard);
        ctx.request_repaint();
        ctx.request_repaint_of(ViewportId::ROOT);
    }
    if let Some(forward) = skip {
        let mut guard = lock(state);
        let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
        if forward {
            let _ = audio_client::skip_next(&mut client, &mut guard);
        } else {
            let _ = audio_client::skip_previous(&mut client, &mut guard);
        }
        ctx.request_repaint();
        ctx.request_repaint_of(ViewportId::ROOT);
    }
    if let Some(forward) = seek_dir {
        let step_secs = if source == Some(WindowKind::Playlist) {
            PLAYLIST_SEEK_STEP_SECONDS
        } else {
            SEEK_STEP_SECONDS
        };
        let step = Duration::from_secs_f64(step_secs);
        let mut guard = lock(state);
        if let Some(duration) = guard.duration {
            let target = if forward {
                guard.position.saturating_add(step).min(duration)
            } else {
                guard.position.saturating_sub(step)
            };
            let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
            audio_client::seek(&mut client, &mut guard, target);
            ctx.request_repaint();
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    }
    if let Some(sign) = volume_dir {
        let mut guard = lock(state);
        let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
        audio_client::set_volume(&mut client, &mut guard, sign * VOLUME_STEP);
        ctx.request_repaint();
        ctx.request_repaint_of(ViewportId::ROOT);
    }
    if toggle_theme {
        let (theme, show_eq, show_playlist, show_about) = {
            let mut guard = lock(state);
            let current = Theme::resolve(guard.theme, guard.system_dark);
            guard.theme = if current.dark {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            guard.dirty = true;
            (
                Theme::resolve(guard.theme, guard.system_dark),
                guard.show_eq,
                guard.show_playlist,
                guard.show_about,
            )
        };
        apply_theme(ctx, &theme);
        repaint_visible_windows(ctx, show_eq, show_playlist, show_about);
    }
    if focus_search {
        {
            let mut guard = lock(state);
            if !guard.show_playlist {
                guard.show_playlist = true;
                guard.dirty = true;
            }
            guard.focus_search = true;
        }
        ctx.request_repaint_of(ViewportId::ROOT);
        ctx.request_repaint_of(windows::PLAYLIST.viewport_id());
    }
    if toggle_about {
        let shown = {
            let mut guard = lock(state);
            guard.show_about = !guard.show_about;
            guard.show_about
        };
        ctx.request_repaint_of(ViewportId::ROOT);
        if shown {
            ctx.request_repaint_of(windows::about_viewport_id());
        }
    }
    if let Some(kind) = changed {
        windows::toggle(state, kind);
        ctx.request_repaint_of(ViewportId::ROOT);
    }
    if mute {
        let mut guard = lock(state);
        let mut client = client.lock().unwrap_or_else(|poison| poison.into_inner());
        audio_client::toggle_mute(&mut client, &mut guard);
        ctx.request_repaint();
        ctx.request_repaint_of(ViewportId::ROOT);
    }
    if dismiss {
        let was_about = {
            let mut guard = lock(state);
            let was_about = guard.show_about;
            guard.show_about = false;
            tooltip::dismiss(&mut guard, Instant::now());
            was_about
        };
        ctx.request_repaint();
        if was_about {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    }
    if let Some(kind) = open {
        // Диалог живёт в окне плейлиста: если окно скрыто, его надо показать
        // — иначе диалог открылся бы в невидимом окне.
        if !lock(state).show_playlist {
            windows::show(state, WindowKind::Playlist);
        }
        open_file_dialog(ctx, state, kind);
    }
}

/// Режим диалога по клавишам: `Ctrl+O` — файлы, `Ctrl+Shift+O` — каталог.
///
/// `command` — это `Ctrl` на Windows и Linux и `⌘` на macOS. Без него
/// клавиша «O» — обычный текст: диалог не открывается.
fn open_dialog_mode(modifiers: egui::Modifiers) -> Option<DialogKind> {
    if !modifiers.command {
        return None;
    }
    Some(if modifiers.shift {
        DialogKind::Folder
    } else {
        DialogKind::Files
    })
}

/// Открыть нативное окно ОС выбора файлов или каталога.
///
/// Окно открывает отдельный поток: UI-поток не ждёт его закрытия и окно
/// приложения продолжает отвечать (INV-4, ADR-0021). Повторное нажатие
/// открытое окно не сбрасывает: второе окно не открывает сам `NativeDialog`.
fn open_file_dialog(ctx: &egui::Context, state: &SharedState, kind: DialogKind) {
    {
        let guard = lock(state);
        guard.dialog.open(kind);
    }
    ctx.request_repaint();
    wake_root_for_dialog(ctx);
}

/// Разбудить корневой вьюпорт при открытии нативного окна ОС.
///
/// Ответ окна забирает только корневой проход приложения, и он же просит
/// следующий проход, пока окно открыто. Окно ОС открывается из окна
/// плейлиста — дочернего вьюпорта, чей запрос перерисовки корневого
/// вьюпорта не касается. Без пробуждения цепочка опроса не запустится:
/// окно закрыто, а треки появляются в списке только после следующего
/// события ввода в главном окне (`docs/05-playlist.md` §2).
fn wake_root_for_dialog(ctx: &egui::Context) {
    ctx.request_repaint_of(ViewportId::ROOT);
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
        let result = layout::resize(window, edge, pointer, minimum, ctx.pixels_per_point());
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
    use crate::native_dialog::Picker;
    use gladplayer_library::Playlist;
    use std::path::{Path, PathBuf};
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
            error: Some(AppError::new("library.error.scan")),
            ..AppState::default()
        };

        let content = player_content(&state);

        assert_eq!(
            content.error.map(|error| error.key),
            Some("library.error.scan"),
            "ошибка не попала в данные отрисовки"
        );
        assert!(
            content.view().album.is_empty(),
            "альбом уступает место ошибке"
        );
    }

    /// Ошибки нет — счётчик прерываний виден на месте альбома.
    #[test]
    fn a_subtitle_is_kept_without_an_error() {
        let state = AppState {
            underruns: 3,
            ..AppState::default()
        };

        let content = player_content(&state);

        assert_eq!(content.album, format!("{}: 3", i18n::t("player.underruns")));
        assert_eq!(content.view().album, content.album);
        assert!(content.error.is_none(), "ошибки быть не должно");
    }

    /// Спектр и энергосбережение доходят до `PlayerView` (M4-5).
    #[test]
    fn player_content_forwards_spectrum_and_energy_saving() {
        let mut spectrum = [0.0_f32; gladplayer_audio::SPECTRUM_BINS];
        spectrum[0] = 0.25;
        spectrum[47] = 1.0;
        let state = AppState {
            spectrum,
            energy_saving: true,
            ..AppState::default()
        };

        let content = player_content(&state);
        let view = content.view();

        assert_eq!(view.spectrum, spectrum);
        assert!(view.energy_saving);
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
            playlist_counter(&mut state),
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
            playlist_counter(&mut state),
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
            playlist_counter(&mut state),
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
            Some(DialogKind::Files),
            "Ctrl+O — выбор файлов"
        );
        assert_eq!(
            open_dialog_mode(command_shift),
            Some(DialogKind::Folder),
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

    /// Данные окна плейлиста: для проверки действий они пустые.
    fn data() -> PlaylistData {
        PlaylistData {
            query: String::new(),
            counter: String::new(),
            rows: Vec::new(),
            scroll: PlaylistScroll::default(),
            nav: PlaylistNav::default(),
            content_height: 0.0,
            list_height: 0.0,
        }
    }

    /// «+ ФАЙЛ/ПАПКА» открывает меню импорта, а не окно ОС: что выбрать —
    /// решают пункты меню (`docs/02-ui-spec.md`, §7).
    #[test]
    fn the_add_button_opens_the_import_menu() {
        let mut state = AppState::default();
        let (client, library) = clients();

        let changed = apply_playlist_button(
            &egui::Context::default(),
            &mut state,
            PlaylistButton::Add,
            &client,
            &library,
        );

        assert!(changed, "состояние изменилось");
        assert!(state.import_menu, "меню импорта не открыто");
        assert!(!state.dialog.is_open(), "окно ОС не должно открываться");
    }

    /// «+ ФАЙЛ/ПАПКА» во время обхода — это «Отмена»: обход останавливается,
    /// а окно ОС не открывается (`docs/02-ui-spec.md` §4.2).
    #[test]
    fn the_add_button_cancels_a_running_scan() {
        let mut state = AppState::default();
        state.start_scan();
        let (client, library) = clients();

        let changed = apply_playlist_button(
            &egui::Context::default(),
            &mut state,
            PlaylistButton::Add,
            &client,
            &library,
        );

        assert!(changed, "состояние изменилось");
        assert!(!state.scan.is_running(), "обход не остановлен");
        assert!(!state.dialog.is_open(), "окно ОС не должно открываться");
    }

    /// Пункт меню «Папка…» открывает нативное окно ОС выбора каталога, а меню
    /// закрывается (`docs/02-ui-spec.md`, §7).
    #[test]
    fn the_folder_item_opens_the_folder_dialog() {
        let mut state = AppState {
            import_menu: true,
            context_menu: None,
            properties: None,
            clear_confirm: false,
            ..AppState::default()
        };
        let (client, library) = clients();

        apply_playlist_action(
            &egui::Context::default(),
            &mut state,
            PlaylistAction::Import(ImportChoice::Folder),
            &data(),
            &client,
            &library,
        );

        assert_eq!(state.dialog.kind(), Some(DialogKind::Folder), "окно не то");
        assert!(!state.import_menu, "меню не закрыто");
    }

    /// `Esc` закрывает меню импорта (`docs/02-ui-spec.md`, §7).
    #[test]
    fn the_escape_closes_the_import_menu() {
        let mut state = AppState {
            import_menu: true,
            context_menu: None,
            properties: None,
            clear_confirm: false,
            ..AppState::default()
        };
        let (client, library) = clients();

        apply_playlist_action(
            &egui::Context::default(),
            &mut state,
            PlaylistAction::MenuClosed,
            &data(),
            &client,
            &library,
        );

        assert!(!state.import_menu, "меню не закрыто");
    }

    /// «ВСЕ» выделяет все треки: то же, что `Ctrl+A`.
    #[test]
    fn the_all_button_selects_every_track() {
        let mut state = state_with_two_tracks();
        let (client, library) = clients();

        let changed = apply_playlist_button(
            &egui::Context::default(),
            &mut state,
            PlaylistButton::All,
            &client,
            &library,
        );

        assert!(changed, "состояние изменилось");
        assert_eq!(
            state.playlist.selected_ids().len(),
            2,
            "выделены не все треки: {:?}",
            state.playlist.selected_ids()
        );
    }

    /// Сканирование кончилось: счётчик снова показывает состав плейлиста.
    #[test]
    fn the_counter_returns_to_the_playlist_after_a_scan() {
        let mut state = state_with_two_tracks();
        state.start_scan();
        state.finish_scan();

        assert_ne!(
            playlist_counter(&mut state),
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

    /// Окно-подделка: отвечает сразу, но ответ никто не забирает, поэтому окно
    /// остаётся открытым и настоящее окно ОС в тесте не появляется.
    #[derive(Debug)]
    struct SilentPicker;

    impl Picker for SilentPicker {
        fn pick(&self, _kind: DialogKind) -> Option<Vec<PathBuf>> {
            None
        }
    }

    /// Записанные запросы перерисовки: обратный вызов egui — единственный
    /// способ узнать, какой вьюпорт приложение попросило перерисовать.
    fn record_repaints(ctx: &egui::Context) -> Arc<Mutex<Vec<ViewportId>>> {
        let seen: Arc<Mutex<Vec<ViewportId>>> = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&seen);
        ctx.set_request_repaint_callback(move |info: egui::RequestRepaintInfo| {
            recorder
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(info.viewport_id);
        });
        seen
    }

    /// Был ли запрос перерисовки корневого вьюпорта.
    fn woke_root(seen: &Arc<Mutex<Vec<ViewportId>>>) -> bool {
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .contains(&ViewportId::ROOT)
    }

    /// Ввод кадра окна плейлиста: дочерний вьюпорт со своим идентификатором —
    /// так его запускает eframe.
    fn playlist_input() -> egui::RawInput {
        let playlist = windows::PLAYLIST.viewport_id();
        let info = egui::ViewportInfo {
            parent: Some(ViewportId::ROOT),
            ..Default::default()
        };
        egui::RawInput {
            viewport_id: playlist,
            viewports: [
                (playlist, info),
                (ViewportId::ROOT, egui::ViewportInfo::default()),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        }
    }

    /// Пункт меню импорта открывает окно ОС из окна плейлиста — дочернего
    /// вьюпорта. Ответ окна забирает только корневой проход приложения,
    /// поэтому открытие должно будить корневой вьюпорт
    /// (`docs/05-playlist.md` §2).
    #[test]
    fn the_import_item_wakes_the_root_viewport() {
        let ctx = egui::Context::default();
        let seen = record_repaints(&ctx);
        let mut state = AppState {
            import_menu: true,
            context_menu: None,
            properties: None,
            clear_confirm: false,
            ..AppState::default()
        };
        // Окно уже открыто подделкой: второе окно `NativeDialog` не открывает,
        // и настоящее окно ОС в тесте не появляется.
        state
            .dialog
            .open_with(DialogKind::Folder, Arc::new(SilentPicker));
        let (client, library) = clients();

        let _ = ctx.run(playlist_input(), |ctx| {
            apply_playlist_action(
                ctx,
                &mut state,
                PlaylistAction::Import(ImportChoice::Folder),
                &data(),
                &client,
                &library,
            );
        });

        assert!(
            woke_root(&seen),
            "открытие окна ОС из окна плейлиста должно будить корневой вьюпорт"
        );
    }

    /// Файлы, брошенные в окно плейлиста, отправляют обход из дочернего
    /// вьюпорта. Результат обхода забирает корневой проход приложения,
    /// поэтому дроп должен будить корневой вьюпорт — иначе список обновится
    /// только после события главного окна (`docs/05-playlist.md` §2).
    #[test]
    fn dropped_files_wake_the_root_viewport() {
        let ctx = egui::Context::default();
        let seen = record_repaints(&ctx);
        let mut state = AppState::default();
        let (client, library) = clients();

        let _ = ctx.run(playlist_input(), |ctx| {
            apply_playlist_action(
                ctx,
                &mut state,
                PlaylistAction::FilesDropped {
                    paths: vec![PathBuf::from("/music")],
                    index: None,
                },
                &data(),
                &client,
                &library,
            );
        });

        assert!(
            woke_root(&seen),
            "дроп файлов в окне плейлиста должен будить корневой вьюпорт"
        );
    }

    /// Горячая клавиша открывает окно ОС из любого окна приложения — в том
    /// числе из окна плейлиста. Ответ окна забирает только корневой проход,
    /// поэтому открытие должно будить корневой вьюпорт
    /// (`docs/05-playlist.md` §2).
    #[test]
    fn the_shortcut_wakes_the_root_viewport() {
        let ctx = egui::Context::default();
        let seen = record_repaints(&ctx);
        let state: SharedState = Arc::new(Mutex::new(AppState::default()));
        lock(&state)
            .dialog
            .open_with(DialogKind::Files, Arc::new(SilentPicker));

        let _ = ctx.run(playlist_input(), |ctx| {
            open_file_dialog(ctx, &state, DialogKind::Files);
        });

        assert!(
            woke_root(&seen),
            "открытие окна ОС горячей клавишей должно будить корневой вьюпорт"
        );
    }

    /// Окно эквалайзера берёт значения из состояния, а тумблер отправляет SetEq.
    #[test]
    fn the_eq_window_reads_state_and_toggle_sends_set_eq() {
        let mut state = AppState::default();
        assert_eq!(eq_preset_name(&state), i18n::t("window.eq.preset.flat"));
        assert_ne!(i18n::t("window.eq.preset.flat"), "window.eq.preset.flat");
        assert_ne!(
            i18n::t("window.eq.preset.custom"),
            "window.eq.preset.custom"
        );
        state.eq.enabled = true;
        state.eq.preamp_db = PREAMP_RANGE_DB / 2.0;
        state.eq.bands[4] = -BAND_RANGE_DB / 2.0;
        state.eq_preset = None;
        let preset = eq_preset_name(&state);
        assert_eq!(preset, i18n::t("window.eq.preset.custom"));
        state.eq_preset = Some("Rock".to_owned());
        assert_eq!(eq_preset_name(&state), i18n::t("window.eq.preset.rock"));
        state.eq_preset = Some("Мой".to_owned());
        assert_eq!(eq_preset_name(&state), "Мой");
        let view = eq_content(&state, &preset, &[], None);
        assert!(view.enabled);
        assert_eq!(view.preamp, 0.5);
        assert_eq!(view.bands[4], -0.5);

        let mut client = AudioClient::new_null();
        eq_input::toggle_eq(&mut state, &mut client);
        assert!(!state.eq.enabled);
        let sent: Vec<_> = client
            .sent_commands()
            .iter()
            .filter_map(|command| match command {
                Command::SetEq { bands } => Some(*bands),
                _ => None,
            })
            .collect();
        assert_eq!(sent, vec![state.eq]);
    }

    /// Действия меню и диалога просят перерисовку текущего вьюпорта.
    #[test]
    fn eq_actions_request_a_repaint() {
        let ctx = egui::Context::default();
        let seen = record_repaints(&ctx);
        let mut state = AppState::default();
        let mut client = AudioClient::new_null();

        apply_eq_action(&ctx, &mut state, &mut client, EqAction::TogglePresetMenu);

        assert!(
            seen.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .contains(&ctx.viewport_id()),
            "действие меню должно запросить перерисовку"
        );
    }

    /// Выбор пресета шлёт один `SetEq` с полным набором значений (D2, M3-3 AC).
    #[test]
    fn selecting_a_preset_sends_one_set_eq_with_all_values() {
        let mut state = AppState::default();
        let mut client = AudioClient::new_null();
        let ctx = egui::Context::default();

        apply_eq_action(&ctx, &mut state, &mut client, EqAction::SelectPreset(1));

        assert_eq!(state.eq_preset.as_deref(), Some("Rock"));
        assert_eq!(
            state.eq.bands,
            [4.0, 3.0, 2.0, 0.5, -1.0, -1.5, -0.5, 1.0, 1.5, 2.0]
        );
        let sent: Vec<_> = client
            .sent_commands()
            .iter()
            .filter_map(|command| match command {
                Command::SetEq { bands } => Some(*bands),
                _ => None,
            })
            .collect();
        assert_eq!(sent, vec![state.eq], "ровно один SetEq за действие");
    }
}
