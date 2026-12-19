//! Активация строки плейлиста двойным кликом.
//!
//! egui считает последний клик тройным, если перед двойным кликом был ещё
//! один быстрый клик (выделение строки, клик после удаления трека). Двойной
//! клик всё равно обязан запускать воспроизведение.

use std::path::Path;
use std::sync::{Arc, Mutex};

use eframe::egui;
use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppState, SharedState};
use gladplayer_app::windows;
use gladplayer_library::TrackId;
use gladplayer_ui::Density;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist_rows;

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

fn playlist_screen() -> egui::Rect {
    egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(theme::size::PLAYLIST_W, theme::size::PLAYLIST_H),
    )
}

/// Кадр окна плейлиста в момент `time` с событиями ввода.
fn frame(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    time: f64,
    events: Vec<egui::Event>,
) {
    let library = null_library();
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(playlist_screen()),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ctx| draw_window(ctx, windows::PLAYLIST, state, client, &library),
    );
}

/// Состояние с тремя треками и их идентификаторами.
fn state_with_tracks() -> (SharedState, Vec<TrackId>) {
    let state = shared_state();
    let ids = {
        let mut guard = state.lock().expect("замок не отравлен");
        ["/music/one.mp3", "/music/two.mp3", "/music/three.mp3"]
            .into_iter()
            .map(|path| guard.playlist.push(Path::new(path)))
            .collect()
    };
    (state, ids)
}

/// Клик по строке `index`.
fn click_row(index: usize) -> Vec<egui::Event> {
    let row_height = theme::size::list_row_height(Density::Cozy);
    let pos = egui::pos2(
        100.0,
        playlist_rows::ROWS_TOP + row_height * (index as f32 + 0.5),
    );
    let mut events = vec![egui::Event::PointerMoved(pos)];
    for pressed in [true, false] {
        events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    events
}

#[test]
fn a_double_click_after_a_recent_click_starts_playback() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();

    // Первый кадр — регистрация шрифтового семейства после `set_fonts`.
    frame(&ctx, &state, &client, 0.0, Vec::new());
    // Одиночный клик, затем двойной через 0.35 с и 0.15 с: последний клик
    // egui считает тройным, но трек всё равно должен заиграть.
    frame(&ctx, &state, &client, 0.1, click_row(1));
    frame(&ctx, &state, &client, 0.45, click_row(1));
    frame(&ctx, &state, &client, 0.60, click_row(1));

    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(
        guard.playlist.current().map(|track| track.id),
        Some(ids[1]),
        "двойной клик после недавнего клика запускает трек"
    );
    assert!(guard.track_switched, "команда загрузки отправлена движку");
    assert_eq!(guard.position, std::time::Duration::ZERO);
}
