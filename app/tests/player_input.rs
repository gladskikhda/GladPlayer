//! Привязка состояния и правила воспроизведения (INV-5).
//!
//! Правила повтора и шффла решает приложение (`docs/04-audio.md`, §2): движок
//! о порядке воспроизведения не знает. Поэтому `RepeatOne` проверяется здесь,
//! на стороне приложения: следующим треком выбирается тот же самый.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use gladplayer_app::audio_client::{AudioClient, next_index};
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppState, DEFAULT_VOLUME, SharedState};
use gladplayer_app::windows;
use gladplayer_audio::Transport;
use gladplayer_library::{PlaybackPolicy, RepeatMode};
use gladplayer_ui::theme;
use gladplayer_ui::widgets::player;

#[test]
fn state_starts_stopped_and_empty() {
    let state = AppState::default();
    assert_eq!(state.transport, Transport::Stopped);
    assert_eq!(state.position, Duration::ZERO);
    assert!(state.playlist.is_empty());
    assert_eq!(state.policy, PlaybackPolicy::default());
}

#[test]
fn playlist_push_updates_state() {
    let mut state = AppState::default();
    state.playlist.push(Path::new("/music/track.mp3"));
    assert_eq!(state.playlist.len(), 1);
}

/// Состояние с двумя треками: играет второй.
fn state_with_two_tracks() -> AppState {
    let mut state = AppState::default();
    state.playlist.push(Path::new("/music/one.mp3"));
    let second = state.playlist.push(Path::new("/music/two.mp3"));
    state.playlist.set_current(second);
    state
}

#[test]
fn repeat_one_repeats_the_same_track() {
    let mut state = state_with_two_tracks();
    state.policy.repeat = RepeatMode::RepeatOne;

    assert_eq!(next_index(&state), Some(1));
}

#[test]
fn sequential_stops_at_the_end_of_the_playlist() {
    let state = state_with_two_tracks();

    assert_eq!(next_index(&state), None);
}

#[test]
fn repeat_all_wraps_around() {
    let mut state = state_with_two_tracks();
    state.policy.repeat = RepeatMode::RepeatAll;

    assert_eq!(next_index(&state), Some(0));
}

#[test]
fn empty_playlist_has_no_next_track() {
    let state = AppState::default();
    assert_eq!(next_index(&state), None);
}

#[test]
fn volume_default_matches_the_mockup() {
    let state = AppState::default();
    assert_eq!(state.volume, DEFAULT_VOLUME);
    assert_eq!(
        state.volume, 0.68,
        "громкость по умолчанию — как в макете (P-15)"
    );
}

/// Состояние для тестов окна.
fn shared_state() -> SharedState {
    Arc::new(Mutex::new(AppState::default()))
}

/// Контекст egui с системными шрифтами приложения.
///
/// Шрифты обязательны: egui паникует на семействе, которому не привязан ни
/// один шрифт, а виджеты рисуют полужирным (`docs/01-design-system.md`, §3).
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::system_fonts());
    ctx
}

/// Клиент без устройства вывода: команды принимаются и отбрасываются.
fn null_client() -> Arc<Mutex<AudioClient>> {
    Arc::new(Mutex::new(AudioClient::new_null()))
}

/// Клиент библиотеки без пула: запросы не уходят.
fn null_library() -> Arc<Mutex<LibraryClient>> {
    Arc::new(Mutex::new(LibraryClient::new_null()))
}

/// Экран окна проигрывателя: 420×280 (`docs/02-ui-spec.md`, §2).
fn player_screen() -> egui::Rect {
    egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(theme::size::PLAYER_W, theme::size::PLAYER_H),
    )
}

/// Нарисовать окно проигрывателя.
fn draw_player(ctx: &egui::Context, state: &SharedState, client: &Arc<Mutex<AudioClient>>) {
    let library = null_library();
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(player_screen()),
            ..Default::default()
        },
        |ctx| draw_window(ctx, windows::PLAYER, state, client, &library),
    );
}

/// Кликнуть точкой окна проигрывателя: нажатие и отпускание в двух кадрах.
fn click_player(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    point: egui::Pos2,
) {
    // Первый кадр — пустой: egui считает взаимодействие по прямоугольникам
    // предыдущего кадра, поэтому нажатие на ещё не нарисованный виджет не
    // засчитывается.
    draw_player(ctx, state, client);
    let library = null_library();
    for pressed in [true, false] {
        let events = vec![
            egui::Event::PointerMoved(point),
            egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            },
        ];
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(player_screen()),
                events,
                ..Default::default()
            },
            |ctx| draw_window(ctx, windows::PLAYER, state, client, &library),
        );
    }
}

/// Кнопка shuffle в окне проигрывателя (P-8).
fn shuffle_button() -> egui::Pos2 {
    egui::pos2(player::SHUFFLE_X, player::TRANSPORT_Y)
}

/// Кнопка repeat в окне проигрывателя (P-9).
fn repeat_button() -> egui::Pos2 {
    egui::pos2(player::REPEAT_X, player::TRANSPORT_Y)
}

/// Кнопка next в окне проигрывателя (P-14).
fn next_button() -> egui::Pos2 {
    egui::pos2(player::NEXT_X, player::TRANSPORT_Y)
}

/// Кнопка prev в окне проигрывателя (P-10).
fn prev_button() -> egui::Pos2 {
    egui::pos2(player::PREV_X, player::TRANSPORT_Y)
}

/// Кнопка stop в окне проигрывателя (P-13).
fn stop_button() -> egui::Pos2 {
    egui::pos2(player::STOP_X, player::TRANSPORT_Y)
}

/// Кнопка play/pause в окне проигрывателя (P-11).
fn play_button() -> egui::Pos2 {
    egui::pos2(player::PLAY_X, player::TRANSPORT_Y)
}

/// Иконка громкости в окне проигрывателя (P-15).
fn volume_icon() -> egui::Pos2 {
    egui::pos2(player::VOLUME_X, player::TRANSPORT_Y)
}

/// Кнопка эквалайзера в правой части окна (P-21).
fn eq_button() -> egui::Pos2 {
    egui::pos2(player::PANEL_BUTTON_X, player::EQ_BUTTON_Y)
}

/// Кнопка плейлиста в правой части окна (P-22).
fn playlist_button() -> egui::Pos2 {
    egui::pos2(player::PANEL_BUTTON_X, player::PLAYLIST_BUTTON_Y)
}

/// Точка дорожки громкости (P-15) по доле дорожки: 0 — левый край, 1 — правый.
fn volume_track_point(fraction: f32) -> egui::Pos2 {
    egui::pos2(
        player::VOLUME_TRACK_LEFT
            + fraction * (player::VOLUME_TRACK_RIGHT - player::VOLUME_TRACK_LEFT),
        player::TRANSPORT_Y,
    )
}

/// Перетащить указатель в окне проигрывателя: нажатие, движение, отпускание.
fn drag_player(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    from: egui::Pos2,
    to: egui::Pos2,
) {
    // Первый кадр — пустой: egui считает взаимодействие по прямоугольникам
    // предыдущего кадра, поэтому нажатие на ещё не нарисованный виджет не
    // засчитывается.
    draw_player(ctx, state, client);
    let library = null_library();
    let frames = [
        vec![
            egui::Event::PointerMoved(from),
            egui::Event::PointerButton {
                pos: from,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ],
        vec![egui::Event::PointerMoved(to)],
        vec![egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }],
    ];
    for events in frames {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(player_screen()),
                events,
                ..Default::default()
            },
            |ctx| draw_window(ctx, windows::PLAYER, state, client, &library),
        );
    }
}

/// Нажать клавишу в окне проигрывателя: нажатие и отпускание в двух кадрах.
fn press_key(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    key: egui::Key,
) {
    let library = null_library();
    for pressed in [true, false] {
        let events = vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }];
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(player_screen()),
                events,
                ..Default::default()
            },
            |ctx| draw_window(ctx, windows::PLAYER, state, client, &library),
        );
    }
}

#[test]
fn player_window_draws_from_state() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        let id = guard.playlist.push(Path::new("/music/one.mp3"));
        guard.playlist.set_current(id);
        guard.transport = Transport::Playing;
        guard.position = Duration::from_secs(30);
        guard.duration = Some(Duration::from_secs(120));
        guard.codec = Some("FLAC".to_owned());
    }

    draw_player(&ctx, &state, &client);

    // Отрисовка состояние не меняет: источник истины — AppState (INV-5).
    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.position, Duration::from_secs(30));
    assert_eq!(guard.transport, Transport::Playing);
}

#[test]
fn stop_button_stops_playback() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.transport = Transport::Playing;
        guard.position = Duration::from_secs(30);
    }

    click_player(&ctx, &state, &client, stop_button());

    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.transport, Transport::Stopped);
    assert_eq!(guard.position, Duration::ZERO);
}

#[test]
fn play_button_loads_the_current_track() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        let id = guard.playlist.push(Path::new("/music/one.mp3"));
        guard.playlist.set_current(id);
    }

    click_player(&ctx, &state, &client, play_button());

    // Трек загружен: приложение сбросило отсчёт и ждёт новой позиции.
    let guard = state.lock().expect("замок не отравлен");
    assert!(guard.track_switched, "трек не загружен");
    assert_eq!(guard.position, Duration::ZERO);
}

/// Клик по иконке динамика включает и выключает звук (P-15).
///
/// Громкость при этом сохраняется: снятие mute возвращает её
/// (`docs/02-ui-spec.md`, §2, P-15).
#[test]
fn clicking_the_volume_icon_toggles_mute() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();

    click_player(&ctx, &state, &client, volume_icon());

    {
        let guard = state.lock().expect("замок не отравлен");
        assert!(guard.muted, "звук не выключен");
        assert_eq!(guard.volume, DEFAULT_VOLUME, "громкость сохранилась");
    }

    click_player(&ctx, &state, &client, volume_icon());

    let guard = state.lock().expect("замок не отравлен");
    assert!(!guard.muted, "звук не включён обратно");
    assert_eq!(guard.volume, DEFAULT_VOLUME, "громкость сохранилась");
}

/// Клик по дорожке громкости задаёт громкость по точке клика (P-15).
///
/// Доля дорожки от 0 до 1 — это и есть громкость (`docs/02-ui-spec.md`, §2, P-15).
#[test]
fn clicking_the_volume_track_sets_the_volume() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();

    click_player(&ctx, &state, &client, volume_track_point(0.25));

    let guard = state.lock().expect("замок не отравлен");
    assert!(
        (guard.volume - 0.25).abs() < 0.001,
        "громкость по точке клика: {}",
        guard.volume
    );
}

/// Перетаскивание по дорожке громкости ведёт громкость за указателем (P-15).
#[test]
fn dragging_the_volume_track_moves_the_volume() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();

    drag_player(
        &ctx,
        &state,
        &client,
        volume_track_point(0.25),
        volume_track_point(0.75),
    );

    let guard = state.lock().expect("замок не отравлен");
    assert!(
        (guard.volume - 0.75).abs() < 0.001,
        "громкость за указателем: {}",
        guard.volume
    );
}

/// Клик по дорожке громкости снимает mute — как и колесо (P-15).
#[test]
fn clicking_the_volume_track_clears_mute() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.muted = true;
    }

    click_player(&ctx, &state, &client, volume_track_point(0.5));

    let guard = state.lock().expect("замок не отравлен");
    assert!(!guard.muted, "mute не снят");
    assert!(
        (guard.volume - 0.5).abs() < 0.001,
        "громкость по точке клика: {}",
        guard.volume
    );
}

/// Клавиша `M` делает то же, что клик по иконке динамика (§6).
#[test]
fn the_m_key_toggles_mute() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();

    press_key(&ctx, &state, &client, egui::Key::M);

    {
        let guard = state.lock().expect("замок не отравлен");
        assert!(guard.muted, "звук не выключен");
    }

    press_key(&ctx, &state, &client, egui::Key::M);

    let guard = state.lock().expect("замок не отравлен");
    assert!(!guard.muted, "звук не включён обратно");
}

/// Клик по shuffle включает перемешивание и перестраивает порядок (P-8).
#[test]
fn clicking_shuffle_toggles_shuffle_and_restores_order() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    let current = {
        let mut guard = state.lock().expect("замок не отравлен");
        for index in 0..10 {
            guard
                .playlist
                .push(Path::new(&format!("/music/{index}.mp3")));
        }
        let current = guard.playlist.items()[0].id;
        guard.playlist.set_current(current);
        current
    };

    click_player(&ctx, &state, &client, shuffle_button());
    {
        let guard = state.lock().expect("замок не отравлен");
        assert!(guard.policy.shuffle, "перемешивание не включено");
        assert_eq!(guard.playlist.order().len(), 10);
        let position = guard.playlist.position_of(current).expect("трек в списке");
        assert_ne!(
            guard.playlist.order()[0],
            position as u32,
            "текущий трек не первый в перемешанном порядке"
        );
    }

    click_player(&ctx, &state, &client, shuffle_button());
    {
        let guard = state.lock().expect("замок не отравлен");
        assert!(!guard.policy.shuffle, "перемешивание не выключено");
        assert_eq!(guard.playlist.order(), &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }
}

/// Клик по repeat проходит выключен → все → один → выключен (P-9).
#[test]
fn clicking_repeat_cycles_the_repeat_mode() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();

    click_player(&ctx, &state, &client, repeat_button());
    assert_eq!(
        state.lock().expect("замок не отравлен").policy.repeat,
        RepeatMode::RepeatAll
    );

    click_player(&ctx, &state, &client, repeat_button());
    assert_eq!(
        state.lock().expect("замок не отравлен").policy.repeat,
        RepeatMode::RepeatOne
    );

    click_player(&ctx, &state, &client, repeat_button());
    assert_eq!(
        state.lock().expect("замок не отравлен").policy.repeat,
        RepeatMode::Sequential
    );
}

/// Кнопки эквалайзера и плейлиста переключают окна (P-21, P-22).
#[test]
fn clicking_panel_buttons_toggles_eq_and_playlist() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();

    click_player(&ctx, &state, &client, eq_button());
    {
        let guard = state.lock().expect("замок не отравлен");
        assert!(!guard.show_eq, "эквалайзер не скрыт");
        assert!(guard.dirty, "изменение видимости сохраняется в конфиг");
    }

    click_player(&ctx, &state, &client, eq_button());
    assert!(
        state.lock().expect("замок не отравлен").show_eq,
        "эквалайзер не показан снова"
    );

    click_player(&ctx, &state, &client, playlist_button());
    assert!(
        !state.lock().expect("замок не отравлен").show_playlist,
        "плейлист не скрыт"
    );
}

/// Клик по next и prev переключает треки (P-10, P-14).
#[test]
fn clicking_next_and_prev_moves_between_tracks() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        for index in 0..3 {
            guard
                .playlist
                .push(Path::new(&format!("/music/{index}.mp3")));
        }
        let first = guard.playlist.items()[0].id;
        guard.playlist.set_current(first);
    }

    click_player(&ctx, &state, &client, next_button());
    {
        let guard = state.lock().expect("замок не отравлен");
        assert_eq!(
            guard.playlist.current().map(|track| track.path.clone()),
            Some(Path::new("/music/1.mp3").to_path_buf())
        );
    }

    click_player(&ctx, &state, &client, prev_button());
    {
        let guard = state.lock().expect("замок не отравлен");
        assert_eq!(
            guard.playlist.current().map(|track| track.path.clone()),
            Some(Path::new("/music/0.mp3").to_path_buf())
        );
    }
}
