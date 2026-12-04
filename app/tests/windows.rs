//! Политика окон: переключение видимости и реакция на кнопки рамки.
//!
//! Функции чистые — GUI не нужен, тест работает в CI на всех трёх ОС.

use std::sync::{Arc, Mutex};

use gladplayer_app::layout::WindowKind;
use gladplayer_app::state::AppState;
use gladplayer_app::windows::{WindowOutcome, outcome_for, toggle};
use gladplayer_store::Config;
use gladplayer_ui::Density;
use gladplayer_ui::theme::ThemeMode;
use gladplayer_ui::widgets::frame::FrameAction;

fn state() -> Arc<Mutex<AppState>> {
    Arc::new(Mutex::new(AppState::default()))
}

#[test]
fn toggle_flips_visibility() {
    let state = state();

    toggle(&state, WindowKind::Equalizer);
    assert!(!state.lock().expect("замок не отравлен").show_eq);

    toggle(&state, WindowKind::Equalizer);
    assert!(state.lock().expect("замок не отравлен").show_eq);
}

#[test]
fn toggle_marks_state_dirty() {
    let state = state();

    toggle(&state, WindowKind::Playlist);

    assert!(state.lock().expect("замок не отравлен").dirty);
}

#[test]
fn player_close_exits_the_application() {
    assert_eq!(
        outcome_for(WindowKind::Player, FrameAction::Close),
        WindowOutcome::Exit
    );
}

#[test]
fn other_windows_close_hides_them() {
    assert_eq!(
        outcome_for(WindowKind::Equalizer, FrameAction::Close),
        WindowOutcome::Hide(WindowKind::Equalizer)
    );
    assert_eq!(
        outcome_for(WindowKind::Playlist, FrameAction::Close),
        WindowOutcome::Hide(WindowKind::Playlist)
    );
}

#[test]
fn minimize_only_minimizes() {
    assert_eq!(
        outcome_for(WindowKind::Player, FrameAction::Minimize),
        WindowOutcome::Minimize
    );
    assert_eq!(
        outcome_for(WindowKind::Playlist, FrameAction::Minimize),
        WindowOutcome::Minimize
    );
}

#[test]
fn maximize_only_for_playlist() {
    assert_eq!(
        outcome_for(WindowKind::Playlist, FrameAction::Maximize),
        WindowOutcome::Maximize
    );
    assert_eq!(
        outcome_for(WindowKind::Player, FrameAction::Maximize),
        WindowOutcome::None
    );
}

#[test]
fn nothing_happens_without_action() {
    assert_eq!(
        outcome_for(WindowKind::Player, FrameAction::None),
        WindowOutcome::None
    );
}

#[test]
fn config_populates_state() {
    let mut config = Config::default();
    config.ui.theme = "dark".to_owned();
    config.ui.density = "dense".to_owned();
    config.ui.show_playlist = false;

    let state = AppState::from_config(&config);

    assert_eq!(state.theme, ThemeMode::Dark);
    assert_eq!(state.density, Density::Dense);
    assert!(state.show_eq);
    assert!(!state.show_playlist);
}

#[test]
fn unknown_codes_fall_back_to_defaults() {
    let mut config = Config::default();
    config.ui.theme = "sepia".to_owned();
    config.ui.density = "huge".to_owned();

    let state = AppState::from_config(&config);

    assert_eq!(state.theme, ThemeMode::System);
    assert_eq!(state.density, Density::Cozy);
}

#[test]
fn config_geometry_is_read() {
    let mut config = Config::default();
    config.windows.player.x = Some(100.0);
    config.windows.player.y = Some(200.0);
    config.windows.playlist.w = Some(500.0);
    config.windows.playlist.h = Some(400.0);

    let state = AppState::from_config(&config);

    assert_eq!(state.geometry.player, Some(egui::pos2(100.0, 200.0)));
    assert_eq!(
        state.geometry.playlist_size,
        Some(egui::Vec2::new(500.0, 400.0))
    );
}

#[test]
fn playlist_size_is_not_below_minimum() {
    let mut config = Config::default();
    config.windows.playlist.w = Some(100.0);
    config.windows.playlist.h = Some(50.0);

    let state = AppState::from_config(&config);

    let size = state.geometry.playlist_size.expect("размер прочитан");
    assert!(size.x >= 320.0, "ширина не меньше минимума");
    assert!(size.y >= 200.0, "высота не меньше минимума");
}
