//! Контекстное меню строки плейлиста (D2, M4-2).
//!
//! ПКМ выделяет строку и открывает меню; пункты меняют состояние через
//! `AppState` (INV-5): очередь «играть следующим», удаление, отмена.
//! Под открытым меню клики по списку не срабатывают.

use std::path::Path;
use std::sync::{Arc, Mutex};

use eframe::egui;
use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppState, SharedState};
use gladplayer_app::windows;
use gladplayer_library::{TrackId, TrackState};
use gladplayer_ui::Density;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::{playlist, playlist_rows};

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

/// Кадр окна плейлиста с событиями ввода.
fn frame(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    events: Vec<egui::Event>,
) {
    let library = null_library();
    let modifiers = events
        .iter()
        .find_map(|event| match event {
            egui::Event::Key { modifiers, .. } => Some(*modifiers),
            _ => None,
        })
        .unwrap_or_default();
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(playlist_screen()),
            modifiers,
            events,
            ..Default::default()
        },
        |ctx| draw_window(ctx, windows::PLAYLIST, state, client, &library),
    );
}

/// Клик указателем: нажатие и отпускание в двух кадрах.
fn click_button(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    pos: egui::Pos2,
    button: egui::PointerButton,
) {
    frame(ctx, state, client, vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            ctx,
            state,
            client,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
    }
}

/// Центр строки `index` видимого списка.
fn row_point(index: usize) -> egui::Pos2 {
    let row_height = theme::size::list_row_height(Density::Cozy);
    egui::pos2(
        100.0,
        playlist_rows::ROWS_TOP + row_height * (index as f32 + 0.5),
    )
}

/// Центр пункта контекстного меню у точки `pos`.
fn menu_item_point(pos: egui::Pos2, item_top: f32) -> egui::Pos2 {
    let card = playlist::context_menu_rect(playlist_screen(), pos);
    egui::pos2(
        card.left() + playlist::CONTEXT_MENU_W / 2.0,
        card.top() + item_top + playlist::CONTEXT_MENU_ITEM_H / 2.0,
    )
}

/// Состояние с тремя треками.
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

#[test]
fn right_click_opens_the_menu_and_selects_the_row() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    let point = row_point(1);

    frame(&ctx, &state, &client, vec![]);
    click_button(&ctx, &state, &client, point, egui::PointerButton::Secondary);

    let guard = state.lock().expect("замок не отравлен");
    let menu = guard.context_menu.expect("меню не открылось");
    assert_eq!(menu.track, ids[1]);
    assert_eq!(menu.index, 1);
    assert!(guard.playlist.is_selected(ids[1]), "строка не выделена");
    assert_eq!(menu.pos, point);
}

#[test]
fn right_click_keeps_an_existing_group_selection() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.playlist.select(ids[0]);
        guard.playlist.toggle(ids[1]);
    }
    let point = row_point(0);

    frame(&ctx, &state, &client, vec![]);
    click_button(&ctx, &state, &client, point, egui::PointerButton::Secondary);

    let guard = state.lock().expect("замок не отравлен");
    assert!(guard.playlist.is_selected(ids[0]));
    assert!(guard.playlist.is_selected(ids[1]));
}

#[test]
fn play_next_adds_to_the_queue_without_duplicates() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    let point = row_point(2);
    let menu_pos = point;
    let item = menu_item_point(menu_pos, playlist::CONTEXT_MENU_ITEM_H);

    frame(&ctx, &state, &client, vec![]);
    click_button(
        &ctx,
        &state,
        &client,
        menu_pos,
        egui::PointerButton::Secondary,
    );
    frame(&ctx, &state, &client, vec![]);
    click_button(&ctx, &state, &client, item, egui::PointerButton::Primary);
    {
        let guard = state.lock().expect("замок не отравлен");
        assert_eq!(
            guard.play_next.iter().copied().collect::<Vec<_>>(),
            vec![ids[2]]
        );
        assert!(guard.context_menu.is_none(), "выбор пункта закрывает меню");
    }

    // Повторное добавление того же трека не дублирует очередь.
    click_button(
        &ctx,
        &state,
        &client,
        menu_pos,
        egui::PointerButton::Secondary,
    );
    frame(&ctx, &state, &client, vec![]);
    click_button(&ctx, &state, &client, item, egui::PointerButton::Primary);
    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.play_next.len(), 1);
}

#[test]
fn remove_deletes_the_selection_and_ctrl_z_restores_it() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.playlist.select(ids[0]);
        guard.playlist.toggle(ids[1]);
    }
    let menu_pos = row_point(0);
    let remove_point = menu_item_point(
        menu_pos,
        5.0 * playlist::CONTEXT_MENU_ITEM_H
            + 2.0 * playlist::CONTEXT_MENU_SEPARATOR_H
            + playlist::CONTEXT_MENU_ITEM_H / 2.0,
    );

    frame(&ctx, &state, &client, vec![]);
    click_button(
        &ctx,
        &state,
        &client,
        menu_pos,
        egui::PointerButton::Secondary,
    );
    frame(&ctx, &state, &client, vec![]);
    click_button(
        &ctx,
        &state,
        &client,
        remove_point,
        egui::PointerButton::Primary,
    );
    assert_eq!(
        state.lock().expect("замок не отравлен").playlist.len(),
        1,
        "пункт «Убрать» удаляет выделение"
    );

    let modifiers = egui::Modifiers {
        command: true,
        ..egui::Modifiers::default()
    };
    frame(
        &ctx,
        &state,
        &client,
        vec![egui::Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
    );
    assert_eq!(
        state.lock().expect("замок не отравлен").playlist.len(),
        3,
        "Ctrl+Z возвращает удалённые треки"
    );
}

#[test]
fn removing_the_playing_track_stops_playback() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.playlist.set_current(ids[1]);
        guard.playlist.select(ids[1]);
        guard.transport = gladplayer_audio::Transport::Playing;
        guard.position = std::time::Duration::from_secs(10);
        guard.duration = Some(std::time::Duration::from_secs(60));
    }
    let menu_pos = row_point(1);
    let remove_point = menu_item_point(
        menu_pos,
        5.0 * playlist::CONTEXT_MENU_ITEM_H
            + 2.0 * playlist::CONTEXT_MENU_SEPARATOR_H
            + playlist::CONTEXT_MENU_ITEM_H / 2.0,
    );

    frame(&ctx, &state, &client, vec![]);
    click_button(
        &ctx,
        &state,
        &client,
        menu_pos,
        egui::PointerButton::Secondary,
    );
    frame(&ctx, &state, &client, vec![]);
    click_button(
        &ctx,
        &state,
        &client,
        remove_point,
        egui::PointerButton::Primary,
    );

    let guard = state.lock().expect("замок не отравлен");
    assert!(guard.playlist.current().is_none(), "играющий трек убран");
    assert_eq!(guard.transport, gladplayer_audio::Transport::Stopped);
    assert_eq!(guard.position, std::time::Duration::ZERO);
    assert!(!guard.ended);
}

#[test]
fn removing_a_playing_track_from_a_group_stops_playback() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.playlist.set_current(ids[0]);
        guard.playlist.select(ids[0]);
        guard.playlist.toggle(ids[1]);
        guard.transport = gladplayer_audio::Transport::Paused;
        guard.position = std::time::Duration::from_secs(5);
    }

    frame(&ctx, &state, &client, vec![]);
    frame(
        &ctx,
        &state,
        &client,
        vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }],
    );

    let guard = state.lock().expect("замок не отравлен");
    assert!(guard.playlist.current().is_none());
    assert_eq!(guard.transport, gladplayer_audio::Transport::Stopped);
    assert_eq!(guard.position, std::time::Duration::ZERO);
}

#[test]
fn removing_another_track_keeps_playback_running() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.playlist.set_current(ids[0]);
        guard.playlist.select(ids[1]);
        guard.transport = gladplayer_audio::Transport::Playing;
        guard.position = std::time::Duration::from_secs(10);
    }

    frame(&ctx, &state, &client, vec![]);
    click_button(
        &ctx,
        &state,
        &client,
        row_point(1),
        egui::PointerButton::Secondary,
    );
    frame(&ctx, &state, &client, vec![]);
    let remove_point = menu_item_point(
        row_point(1),
        5.0 * playlist::CONTEXT_MENU_ITEM_H
            + 2.0 * playlist::CONTEXT_MENU_SEPARATOR_H
            + playlist::CONTEXT_MENU_ITEM_H / 2.0,
    );
    click_button(
        &ctx,
        &state,
        &client,
        remove_point,
        egui::PointerButton::Primary,
    );

    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.playlist.current().map(|track| track.id), Some(ids[0]));
    assert_eq!(guard.transport, gladplayer_audio::Transport::Playing);
    assert_eq!(guard.position, std::time::Duration::from_secs(10));
}

#[test]
fn an_open_menu_blocks_clicks_on_the_list() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    let menu_pos = egui::pos2(350.0, 100.0);
    state
        .lock()
        .expect("замок не отравлен")
        .open_context_menu(ids[0], 0, menu_pos);

    frame(&ctx, &state, &client, vec![]);
    click_button(
        &ctx,
        &state,
        &client,
        row_point(1),
        egui::PointerButton::Primary,
    );

    let guard = state.lock().expect("замок не отравлен");
    assert!(
        guard.context_menu.is_none(),
        "клик вне карточки закрыл меню"
    );
    assert!(guard.playlist.is_selected(ids[0]));
    assert!(
        !guard.playlist.is_selected(ids[1]),
        "клик под меню не выделил строку"
    );
}

#[test]
fn play_is_disabled_for_a_missing_file() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    let menu_pos = egui::pos2(10.0, 100.0);
    {
        let mut guard = state.lock().expect("замок не отравлен");
        if let Some(track) = guard.playlist.track_mut(ids[0]) {
            track.state = TrackState::Missing;
        }
        guard.open_context_menu(ids[0], 0, menu_pos);
    }
    let play_point = menu_item_point(menu_pos, 0.0);

    frame(&ctx, &state, &client, vec![]);
    click_button(
        &ctx,
        &state,
        &client,
        play_point,
        egui::PointerButton::Primary,
    );

    let guard = state.lock().expect("замок не отравлен");
    assert!(
        guard.playlist.current().is_none(),
        "недоступный трек не играет"
    );
    assert!(
        guard.context_menu.is_some(),
        "неактивный пункт не закрывает меню"
    );
}

#[test]
fn an_open_context_menu_clears_the_tooltip() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.tooltip = Some(gladplayer_app::tooltip::TooltipState {
            window: gladplayer_app::layout::WindowKind::Playlist,
            target: gladplayer_app::tooltip::Target::RowTitle(ids[0]),
            text: "трек".to_owned(),
            anchor: egui::pos2(10.0, 100.0),
            since: std::time::Instant::now() - std::time::Duration::from_millis(500),
            left_at: None,
            dismissed: false,
        });
        guard.open_context_menu(ids[0], 0, egui::pos2(10.0, 100.0));
    }

    frame(&ctx, &state, &client, vec![]);

    assert!(
        state.lock().expect("замок не отравлен").tooltip.is_none(),
        "под открытым меню тултип не рисуется"
    );
}
