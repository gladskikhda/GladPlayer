//! Модальные диалоги плейлиста (D4, M4-2): «Свойства» и «Очистить список?».
//!
//! Пункты открываются из контекстного меню строки; состояние живёт в
//! `AppState` (INV-5). Подтверждение очистки пишет в стек отмены и
//! останавливает воспроизведение.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppState, SharedState};
use gladplayer_app::windows;
use gladplayer_audio::Transport;
use gladplayer_library::TrackId;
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

fn click(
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

fn row_point(index: usize) -> egui::Pos2 {
    let row_height = theme::size::list_row_height(Density::Cozy);
    egui::pos2(
        100.0,
        playlist_rows::ROWS_TOP + row_height * (index as f32 + 0.5),
    )
}

/// Центр пункта контекстного меню по смещению от верха карточки.
fn menu_item_point(menu_pos: egui::Pos2, offset: f32) -> egui::Pos2 {
    let card = playlist::context_menu_rect(playlist_screen(), menu_pos);
    egui::pos2(
        card.left() + playlist::CONTEXT_MENU_W / 2.0,
        card.top() + offset,
    )
}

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

/// Смещение центра пункта «Свойства» (индекс 4 в D2/§7).
fn properties_item_offset() -> f32 {
    3.0 * playlist::CONTEXT_MENU_ITEM_H
        + playlist::CONTEXT_MENU_SEPARATOR_H
        + playlist::CONTEXT_MENU_ITEM_H / 2.0
}

/// Смещение центра пункта «Очистить список» (индекс 8 в D2/§7).
fn clear_list_item_offset() -> f32 {
    6.0 * playlist::CONTEXT_MENU_ITEM_H
        + 2.0 * playlist::CONTEXT_MENU_SEPARATOR_H
        + playlist::CONTEXT_MENU_ITEM_H / 2.0
}

#[test]
fn properties_opens_from_the_context_menu_and_closes_by_button_or_escape() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        let track = guard.playlist.track_mut(ids[0]).expect("трек в списке");
        track.title = "Private Investigations".to_owned();
        track.artist = Some("Dire Straits".to_owned());
        track.duration = Some(Duration::from_secs(406));
    }
    let menu_pos = row_point(0);

    frame(&ctx, &state, &client, vec![]);
    click(
        &ctx,
        &state,
        &client,
        menu_pos,
        egui::PointerButton::Secondary,
    );
    frame(&ctx, &state, &client, vec![]);
    click(
        &ctx,
        &state,
        &client,
        menu_item_point(menu_pos, properties_item_offset()),
        egui::PointerButton::Primary,
    );

    {
        let guard = state.lock().expect("замок не отравлен");
        assert_eq!(
            guard.properties,
            Some(ids[0]),
            "карточка свойств не открылась"
        );
        assert!(guard.context_menu.is_none(), "меню закрылось");
    }

    frame(&ctx, &state, &client, vec![]);
    let card = playlist::properties_rect(playlist_screen());
    let close = playlist::dialog_button_rect(card, 0);
    click(
        &ctx,
        &state,
        &client,
        close.center(),
        egui::PointerButton::Primary,
    );
    assert_eq!(
        state.lock().expect("замок не отравлен").properties,
        None,
        "кнопка «Закрыть» закрывает карточку"
    );

    state
        .lock()
        .expect("замок не отравлен")
        .open_properties(ids[0]);
    frame(&ctx, &state, &client, vec![]);
    frame(
        &ctx,
        &state,
        &client,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }],
    );
    assert_eq!(
        state.lock().expect("замок не отравлен").properties,
        None,
        "Esc закрывает карточку"
    );
}

#[test]
fn clear_list_confirmation_cancels_then_confirms_with_undo_and_stop() {
    let ctx = context();
    let (state, ids) = state_with_tracks();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.playlist.set_current(ids[0]);
        guard.transport = Transport::Playing;
        guard.position = Duration::from_secs(42);
        guard.enqueue_play_next(ids[1]);
    }
    let menu_pos = row_point(0);

    // Открыть меню и выбрать «Очистить список»: список пока не тронут.
    frame(&ctx, &state, &client, vec![]);
    click(
        &ctx,
        &state,
        &client,
        menu_pos,
        egui::PointerButton::Secondary,
    );
    frame(&ctx, &state, &client, vec![]);
    click(
        &ctx,
        &state,
        &client,
        menu_item_point(menu_pos, clear_list_item_offset()),
        egui::PointerButton::Primary,
    );
    {
        let guard = state.lock().expect("замок не отравлен");
        assert!(guard.clear_confirm, "подтверждение не открылось");
        assert_eq!(guard.playlist.len(), 3, "до подтверждения список цел");
    }

    // «Отмена» ничего не меняет.
    frame(&ctx, &state, &client, vec![]);
    let card = playlist::clear_confirm_rect(playlist_screen());
    let cancel = playlist::dialog_button_rect(card, 1);
    click(
        &ctx,
        &state,
        &client,
        cancel.center(),
        egui::PointerButton::Primary,
    );
    {
        let guard = state.lock().expect("замок не отравлен");
        assert!(!guard.clear_confirm);
        assert_eq!(guard.playlist.len(), 3);
        assert_eq!(guard.transport, Transport::Playing);
    }

    // Повторно открыть и подтвердить очистку.
    frame(&ctx, &state, &client, vec![]);
    click(
        &ctx,
        &state,
        &client,
        menu_pos,
        egui::PointerButton::Secondary,
    );
    frame(&ctx, &state, &client, vec![]);
    click(
        &ctx,
        &state,
        &client,
        menu_item_point(menu_pos, clear_list_item_offset()),
        egui::PointerButton::Primary,
    );
    frame(&ctx, &state, &client, vec![]);
    let confirm = playlist::dialog_button_rect(card, 0);
    click(
        &ctx,
        &state,
        &client,
        confirm.center(),
        egui::PointerButton::Primary,
    );
    {
        let guard = state.lock().expect("замок не отравлен");
        assert!(guard.playlist.is_empty(), "список очищен");
        assert!(!guard.clear_confirm);
        assert_eq!(guard.transport, Transport::Stopped, "звук остановлен");
        assert_eq!(guard.position, Duration::ZERO);
        assert!(guard.play_next.is_empty(), "очередь очищена");
    }

    // Ctrl+Z возвращает список.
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
        "Ctrl+Z возвращает список"
    );
}

#[test]
fn clear_list_is_not_opened_on_an_empty_playlist() {
    let mut state = AppState::default();
    state.open_clear_confirm();
    assert!(!state.clear_confirm, "пустой список нечего очищать");
}
