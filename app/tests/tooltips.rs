//! Тултипы: наведение, задержка, Esc, меню и диалоги (D1, M4-2).
//!
//! Проверяется состояние в `AppState` (INV-5): виджеты только рисуют,
//! машина состояний живёт в `app::tooltip`.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::layout::WindowKind;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppError, AppState, SharedState};
use gladplayer_app::tooltip::{self, FrameTip, PlayerTip, PlaylistTip, Target, TooltipState};
use gladplayer_app::windows;
use gladplayer_ui::i18n;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::{frame as ui_frame, player, playlist, playlist_rows};

fn shared_state() -> SharedState {
    Arc::new(Mutex::new(AppState::default()))
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::system_fonts());
    ctx
}

fn null_client() -> Arc<Mutex<AudioClient>> {
    Arc::new(Mutex::new(AudioClient::new_null()))
}

fn null_library() -> Arc<Mutex<LibraryClient>> {
    Arc::new(Mutex::new(LibraryClient::new_null()))
}

fn screen(width: f32, height: f32) -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))
}

fn player_screen() -> egui::Rect {
    screen(theme::size::PLAYER_W, theme::size::PLAYER_H)
}

fn eq_screen() -> egui::Rect {
    screen(theme::size::EQ_W, theme::size::EQ_H)
}

fn playlist_screen() -> egui::Rect {
    screen(theme::size::PLAYLIST_W, theme::size::PLAYLIST_H)
}

/// Кадр окна с событиями ввода.
fn draw_frame(
    ctx: &egui::Context,
    spec: gladplayer_app::windows::WindowSpec,
    screen_rect: egui::Rect,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    events: Vec<egui::Event>,
) {
    let library = null_library();
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(screen_rect),
            events,
            ..Default::default()
        },
        |ctx| draw_window(ctx, spec, state, client, &library),
    );
}

/// Событие наведения указателя.
fn moved(pos: egui::Pos2) -> egui::Event {
    egui::Event::PointerMoved(pos)
}

/// Нажатие клавиши.
fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

/// Центр иконки «Стоп» в окне проигрывателя.
fn stop_point() -> egui::Pos2 {
    egui::pos2(player::STOP_X, player::TRANSPORT_Y)
}

#[test]
fn hovering_the_stop_icon_starts_the_tooltip_delay() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();

    draw_frame(
        &ctx,
        windows::PLAYER,
        player_screen(),
        &state,
        &client,
        vec![moved(stop_point())],
    );

    let guard = state.lock().expect("замок не отравлен");
    let tip = guard.tooltip.as_ref().expect("наведение не записано");
    assert_eq!(tip.window, WindowKind::Player);
    assert_eq!(tip.target, Target::Player(PlayerTip::Stop));
    assert_eq!(tip.text, i18n::t("player.tooltip.stop"));
    assert!(
        !tooltip::visible(tip, Instant::now()),
        "тултип не должен появляться раньше 400 мс"
    );
}

#[test]
fn escape_hides_the_tooltip_until_the_pointer_leaves() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    let point = stop_point();

    draw_frame(
        &ctx,
        windows::PLAYER,
        player_screen(),
        &state,
        &client,
        vec![moved(point)],
    );
    {
        let mut guard = state.lock().expect("замок не отравлен");
        let tip = guard.tooltip.as_mut().expect("наведение не записано");
        tip.since = Instant::now() - Duration::from_millis(500);
    }

    draw_frame(
        &ctx,
        windows::PLAYER,
        player_screen(),
        &state,
        &client,
        vec![moved(point), key(egui::Key::Escape)],
    );
    {
        let guard = state.lock().expect("замок не отравлен");
        if let Some(tip) = guard.tooltip.as_ref() {
            assert!(
                !tooltip::visible(tip, Instant::now()),
                "Esc должен скрыть тултип"
            );
        }
    }

    draw_frame(
        &ctx,
        windows::PLAYER,
        player_screen(),
        &state,
        &client,
        vec![moved(egui::pos2(1.0, 1.0))],
    );
    assert!(
        state.lock().expect("замок не отравлен").tooltip.is_none(),
        "после ухода указателя тултип сбрасывается"
    );
}

/// Тултип эквалайзера с уже прошедшей задержкой.
fn visible_eq_tooltip(state: &SharedState) {
    state.lock().expect("замок не отравлен").tooltip = Some(TooltipState {
        window: WindowKind::Equalizer,
        target: Target::EqBand(1),
        text: "60 Гц · 0.0 дБ".to_owned(),
        anchor: egui::pos2(60.0, 100.0),
        since: Instant::now() - Duration::from_millis(500),
        left_at: None,
        dismissed: false,
    });
}

#[test]
fn an_open_preset_menu_removes_the_tooltip() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.eq.enabled = true;
        guard.eq_preset_menu = true;
    }
    visible_eq_tooltip(&state);

    draw_frame(
        &ctx,
        windows::EQUALIZER,
        eq_screen(),
        &state,
        &client,
        vec![],
    );

    assert!(
        state.lock().expect("замок не отравлен").tooltip.is_none(),
        "при открытом меню пресетов тултип не рисуется"
    );
}

#[test]
fn an_open_save_dialog_removes_the_tooltip() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.eq.enabled = true;
        guard.open_save_dialog("Test".to_owned());
    }
    visible_eq_tooltip(&state);

    draw_frame(
        &ctx,
        windows::EQUALIZER,
        eq_screen(),
        &state,
        &client,
        vec![],
    );

    assert!(
        state.lock().expect("замок не отравлен").tooltip.is_none(),
        "при открытом диалоге тултип не рисуется"
    );
}

#[test]
fn frame_buttons_and_playlist_add_have_tooltips() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    let window = player_screen();
    let close = ui_frame::button_rect(window, ui_frame::FrameButton::Close).center();

    draw_frame(
        &ctx,
        windows::PLAYER,
        window,
        &state,
        &client,
        vec![moved(close)],
    );
    {
        let guard = state.lock().expect("замок не отравлен");
        let tip = guard.tooltip.as_ref().expect("кнопка рамки без тултипа");
        assert_eq!(tip.target, Target::Frame(FrameTip::Close));
        assert_eq!(tip.text, i18n::t("window.close"));
    }

    let state = shared_state();
    let window = playlist_screen();
    let add = egui::pos2(
        window.right() - playlist::BUTTON_ADD_RIGHT_OFFSET - playlist::BUTTON_SIZE / 2.0,
        window.bottom() - (playlist::FOOTER_TOP_OFFSET + playlist::FOOTER_BOTTOM_OFFSET) / 2.0,
    );
    draw_frame(
        &ctx,
        windows::PLAYLIST,
        window,
        &state,
        &client,
        vec![moved(add)],
    );
    let guard = state.lock().expect("замок не отравлен");
    let tip = guard
        .tooltip
        .as_ref()
        .expect("значок «добавить» без тултипа");
    assert_eq!(tip.target, Target::Playlist(PlaylistTip::Add));
    assert_eq!(tip.text, i18n::t("window.playlist.add"));
}

/// Длинное название: заведомо шире отведённой колонки.
const LONG_TITLE: &str =
    "Очень длинное название трека, которое не помещается в строку целиком и обрезается многоточием";

#[test]
fn a_truncated_player_title_shows_the_full_text() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        let id = guard.playlist.push(Path::new("/music/long.mp3"));
        if let Some(track) = guard.playlist.track_mut(id) {
            track.title = LONG_TITLE.to_owned();
        }
        guard.playlist.set_current(id);
    }
    let point = egui::pos2(player::TRACK_TITLE_X + 20.0, player::TRACK_TITLE_Y);

    draw_frame(
        &ctx,
        windows::PLAYER,
        player_screen(),
        &state,
        &client,
        vec![moved(point)],
    );

    let guard = state.lock().expect("замок не отравлен");
    let tip = guard
        .tooltip
        .as_ref()
        .expect("обрезанный текст без тултипа");
    assert_eq!(tip.target, Target::Player(PlayerTip::Title));
    assert_eq!(tip.text, LONG_TITLE);
}

#[test]
fn a_truncated_playlist_row_title_shows_the_full_text() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    let id = {
        let mut guard = state.lock().expect("замок не отравлен");
        let id = guard.playlist.push(Path::new("/music/long.mp3"));
        if let Some(track) = guard.playlist.track_mut(id) {
            track.title = LONG_TITLE.to_owned();
        }
        id
    };
    let row_height = theme::size::list_row_height(state.lock().expect("замок не отравлен").density);
    let point = egui::pos2(
        playlist_rows::ROW_TITLE_X + 20.0,
        playlist_rows::ROWS_TOP + row_height / 2.0,
    );

    draw_frame(
        &ctx,
        windows::PLAYLIST,
        playlist_screen(),
        &state,
        &client,
        vec![moved(point)],
    );

    let guard = state.lock().expect("замок не отравлен");
    let tip = guard.tooltip.as_ref().expect("строка без тултипа");
    assert_eq!(tip.target, Target::RowTitle(id));
    assert_eq!(tip.text, LONG_TITLE);
}

#[test]
fn a_truncated_error_shows_the_full_message() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    state.lock().expect("замок не отравлен").error =
        Some(AppError::with_detail("player.error.device", LONG_TITLE));
    let point = egui::pos2(player::ALBUM_X + 20.0, player::ALBUM_Y);

    draw_frame(
        &ctx,
        windows::PLAYER,
        player_screen(),
        &state,
        &client,
        vec![moved(point)],
    );

    let guard = state.lock().expect("замок не отравлен");
    let tip = guard.tooltip.as_ref().expect("ошибка без тултипа");
    assert_eq!(tip.target, Target::Player(PlayerTip::Error));
    assert_eq!(
        tip.text,
        format!(
            "{}: {}: {LONG_TITLE}",
            i18n::t("player.error.label"),
            i18n::t("player.error.device")
        )
    );
}
