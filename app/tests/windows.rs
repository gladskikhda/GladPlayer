//! Политика окон: переключение видимости и реакция на кнопки рамки.
//!
//! Функции чистые — GUI не нужен, тест работает в CI на всех трёх ОС.

use std::sync::{Arc, Mutex};

use gladplayer_app::layout::WindowKind;
use gladplayer_app::state::AppState;
use gladplayer_app::window::sync_player_minimized;
use gladplayer_app::windows::{
    EQUALIZER, PLAYLIST, WindowOutcome, about_viewport_id, open_child_viewports, outcome_for,
    toggle,
};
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
fn only_player_minimizes_and_nothing_maximizes() {
    assert_eq!(
        outcome_for(WindowKind::Player, FrameAction::Minimize),
        WindowOutcome::Minimize
    );
    assert_eq!(
        outcome_for(WindowKind::Equalizer, FrameAction::Minimize),
        WindowOutcome::None
    );
    assert_eq!(
        outcome_for(WindowKind::Playlist, FrameAction::Minimize),
        WindowOutcome::None
    );
    assert_eq!(
        outcome_for(WindowKind::Player, FrameAction::Maximize),
        WindowOutcome::None
    );
    assert_eq!(
        outcome_for(WindowKind::Equalizer, FrameAction::Maximize),
        WindowOutcome::None
    );
    assert_eq!(
        outcome_for(WindowKind::Playlist, FrameAction::Maximize),
        WindowOutcome::None
    );
}

#[test]
fn open_child_viewports_lists_only_visible_children() {
    let state = AppState {
        show_eq: true,
        show_playlist: false,
        show_about: true,
        ..AppState::default()
    };

    let ids = open_child_viewports(&state);

    assert_eq!(ids, vec![EQUALIZER.viewport_id(), about_viewport_id()]);
    assert!(!ids.contains(&PLAYLIST.viewport_id()));
}

#[test]
fn sync_player_minimized_handles_macos_stale_minimized_and_animation_lag() {
    // 1. Кнопка «свернуть» на Player выставила state_min=true; на следующем кадре
    //    во время анимации macOS фокус ещё не снят, а os_minimized может запаздывать.
    let mut state_min = true;
    let mut was_min = false;
    let mut was_foc = true;
    assert_eq!(
        sync_player_minimized(
            &mut state_min,
            Some(false),
            Some(true),
            &mut was_min,
            &mut was_foc
        ),
        None
    );
    assert!(state_min);

    // 2. macOS обновила minimized=true и сняла фокус.
    assert_eq!(
        sync_player_minimized(
            &mut state_min,
            Some(true),
            Some(false),
            &mut was_min,
            &mut was_foc
        ),
        None
    );
    assert!(state_min);

    // 3. Клик по иконке в Dock: на macOS `os_minimized` остаётся Some(true),
    //    но фокус возвращается (false -> true) — разворачиваем всю группу.
    assert_eq!(
        sync_player_minimized(
            &mut state_min,
            Some(true),
            Some(true),
            &mut was_min,
            &mut was_foc
        ),
        Some(false)
    );
    assert!(!state_min);
}

#[test]
fn sync_player_minimized_handles_windows_taskbar_and_normal_refocus() {
    let mut state_min = false;
    let mut was_min = false;
    let mut was_foc = true;

    // Обычное переключение на другое окно и обратно не трогает дочерние окна.
    assert_eq!(
        sync_player_minimized(
            &mut state_min,
            Some(false),
            Some(false),
            &mut was_min,
            &mut was_foc
        ),
        None
    );
    assert_eq!(
        sync_player_minimized(
            &mut state_min,
            Some(false),
            Some(true),
            &mut was_min,
            &mut was_foc
        ),
        None
    );

    // Сворачивание через панель задач (Windows/Linux): os_minimized false -> true.
    assert_eq!(
        sync_player_minimized(
            &mut state_min,
            Some(true),
            Some(false),
            &mut was_min,
            &mut was_foc
        ),
        Some(true)
    );
    assert!(state_min);

    // Разворачивание через панель задач: os_minimized true -> false.
    assert_eq!(
        sync_player_minimized(
            &mut state_min,
            Some(false),
            Some(false),
            &mut was_min,
            &mut was_foc
        ),
        Some(false)
    );
    assert!(!state_min);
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
