//! Запуск трека из окна плейлиста сразу будит главное окно и не ждёт prefetch.
//!
//! Окно плейлиста — отдельный отложенный вьюпорт egui (`windows::PLAYLIST`),
//! а события аудио-движка забирает корневой проход (`ViewportId::ROOT`).
//! Если двойной клик по строке не будит `ViewportId::ROOT`, главное окно
//! проигрывателя остаётся в прежнем состоянии до таймера сессии (2 с) или
//! следующего события ввода в главном окне.
//!
//! На стороне аудио-движка команда `Prefetch`, пришедшая сразу следом за
//! `Load`, не должна открывать и декодировать следующий трек до того, как
//! текущий перейдёт в `Playing`.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppState, SharedState};
use gladplayer_app::windows;
use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::{Event, Transport};
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::{Command, TrackSource};
use gladplayer_ui::Density;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist_rows;

/// Контекст egui со шрифтами приложения.
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::system_fonts());
    ctx
}

/// Экран окна плейлиста.
fn playlist_screen() -> egui::Rect {
    egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(theme::size::PLAYLIST_W, theme::size::PLAYLIST_H),
    )
}

/// Запросы перерисовки по вьюпортам.
type Repaints = Arc<Mutex<Vec<(egui::ViewportId, Duration)>>>;

fn record_repaints(ctx: &egui::Context) -> Repaints {
    let seen: Repaints = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&seen);
    ctx.set_request_repaint_callback(move |info: egui::RequestRepaintInfo| {
        recorder
            .lock()
            .expect("замок не отравлен")
            .push((info.viewport_id, info.delay));
    });
    seen
}

/// Кадр окна плейлиста с переданными событиями ввода.
fn playlist_frame(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    library: &Arc<Mutex<LibraryClient>>,
    time: f64,
    events: Vec<egui::Event>,
) {
    let viewport_id = windows::PLAYLIST.viewport_id();
    let mut input = egui::RawInput {
        viewport_id,
        screen_rect: Some(playlist_screen()),
        time: Some(time),
        events,
        ..Default::default()
    };
    input.viewports.insert(
        viewport_id,
        egui::ViewportInfo {
            focused: Some(true),
            ..Default::default()
        },
    );
    let _ = ctx.run(input, |ctx| {
        draw_window(ctx, windows::PLAYLIST, state, client, library)
    });
}

/// Клик по строке `index` списка.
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

/// Прогреть контекст плейлиста, чтобы фоновые перерисовки шрифтового атласа
/// завершились до измерения.
fn warmup_playlist(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    library: &Arc<Mutex<LibraryClient>>,
) {
    for step in 0..3 {
        playlist_frame(ctx, state, client, library, step as f64 * 0.5, Vec::new());
    }
}

/// Двойной клик по треку в окне плейлиста обязан немедленно будить корневой
/// вьюпорт, чтобы главное окно забрало события движка (`Loaded`/`Playing`) и
/// обновилось без ожидания таймера сессии.
#[test]
fn double_click_in_playlist_wakes_root_viewport() {
    let ctx = context();
    let mut initial = AppState::default();
    let first = initial.playlist.push(Path::new("/music/one.mp3"));
    let second = initial.playlist.push(Path::new("/music/two.mp3"));
    initial.playlist.set_current(first);
    let state: SharedState = Arc::new(Mutex::new(initial));
    let client = Arc::new(Mutex::new(AudioClient::new_null()));
    let library = Arc::new(Mutex::new(LibraryClient::new_null()));

    warmup_playlist(&ctx, &state, &client, &library);

    let seen = record_repaints(&ctx);
    // Первый клик выделяет вторую строку, второй — активирует трек.
    playlist_frame(&ctx, &state, &client, &library, 2.00, click_row(1));
    seen.lock().expect("замок не отравлен").clear();
    playlist_frame(&ctx, &state, &client, &library, 2.10, click_row(1));

    assert_eq!(
        state
            .lock()
            .expect("замок не отравлен")
            .playlist
            .current()
            .map(|track| track.id),
        Some(second),
        "двойной клик должен сделать второй трек текущим"
    );

    let woke_root = seen
        .lock()
        .expect("замок не отравлен")
        .iter()
        .any(|(viewport, _)| *viewport == egui::ViewportId::ROOT);
    assert!(
        woke_root,
        "двойной клик в окне плейлиста обязан разбудить корневой вьюпорт проигрывателя"
    );
}

/// `Enter` на выделенной строке в окне плейлиста тоже должен будить корневой
/// вьюпорт.
#[test]
fn enter_in_playlist_wakes_root_viewport() {
    let ctx = context();
    let mut initial = AppState::default();
    let first = initial.playlist.push(Path::new("/music/one.mp3"));
    let second = initial.playlist.push(Path::new("/music/two.mp3"));
    initial.playlist.set_current(first);
    initial.playlist.select(second);
    let state: SharedState = Arc::new(Mutex::new(initial));
    let client = Arc::new(Mutex::new(AudioClient::new_null()));
    let library = Arc::new(Mutex::new(LibraryClient::new_null()));

    warmup_playlist(&ctx, &state, &client, &library);
    state
        .lock()
        .expect("замок не отравлен")
        .playlist
        .select(second);

    let seen = record_repaints(&ctx);
    let enter = vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }];
    playlist_frame(&ctx, &state, &client, &library, 2.00, enter);

    assert_eq!(
        state
            .lock()
            .expect("замок не отравлен")
            .playlist
            .current()
            .map(|track| track.id),
        Some(second),
        "Enter должен запустить выделенный трек"
    );

    let woke_root = seen
        .lock()
        .expect("замок не отравлен")
        .iter()
        .any(|(viewport, _)| *viewport == egui::ViewportId::ROOT);
    assert!(
        woke_root,
        "запуск трека по Enter в плейлисте обязан разбудить корневой вьюпорт"
    );
}

/// `Command::Prefetch`, отправленный сразу следом за `Command::Load`, не
/// должен блокировать старт текущего трека: текущий трек переходит в `Playing`
/// раньше, чем движок открывает следующий файл из `Prefetch`.
#[test]
fn load_reaches_playing_before_prefetch_opens_next_track() {
    let mut engine =
        Engine::start(Box::new(NullBackend::new(NullMode::Fast))).expect("движок запустился");

    engine
        .send(Command::Load {
            source: TrackSource::Silent {
                duration: Duration::from_secs(5),
            },
            position: Duration::ZERO,
        })
        .expect("команда Load принята");
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(Path::new("/definitely/missing/prefetch-next.mp3").into()),
        })
        .expect("команда Prefetch принята");

    let mut order: Vec<&'static str> = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && order.len() < 2 {
        for event in engine.pump_events() {
            match event {
                Event::StateChanged(Transport::Playing) => order.push("playing"),
                Event::Error(_) => order.push("prefetch_error"),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    engine.stop();

    assert_eq!(
        order,
        vec!["playing", "prefetch_error"],
        "текущий трек должен перейти в Playing до открытия следующего файла из Prefetch"
    );
}

/// Пока аудио-движок запускает трек (`Load` отправлен, но `Playing` ещё не
/// пришёл), корневой вьюпорт должен регулярно просыпаться на опрос канала
/// событий, а после прихода `Playing` — перестать опрашивать как занятый.
#[test]
fn root_polls_audio_while_load_is_in_flight_and_stops_when_playing() {
    use gladplayer_app::window::{AUDIO_POLL_INTERVAL, request_audio_wake_up};

    let ctx = context();
    let mut state = AppState::default();
    let engine =
        Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился");
    let mut client = AudioClient::with_engine(engine);

    assert!(
        !client.is_busy(&state),
        "в простое аудио-клиент не должен будить приложение"
    );

    client
        .send(Command::Load {
            source: TrackSource::Silent {
                duration: Duration::from_secs(5),
            },
            position: Duration::ZERO,
        })
        .expect("команда Load принята");
    assert!(
        client.is_busy(&state),
        "после отправки Load клиент обязан ждать ответа движка"
    );

    // Прогреть контекст egui до замера запросов перерисовки.
    for _ in 0..3 {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(playlist_screen()),
                ..Default::default()
            },
            |ctx| request_audio_wake_up(ctx, &client, &state),
        );
    }
    let seen = record_repaints(&ctx);
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(playlist_screen()),
            ..Default::default()
        },
        |ctx| request_audio_wake_up(ctx, &client, &state),
    );
    let polled_root = seen
        .lock()
        .expect("замок не отравлен")
        .iter()
        .any(|(viewport, delay)| {
            *viewport == egui::ViewportId::ROOT && *delay <= AUDIO_POLL_INTERVAL
        });
    assert!(
        polled_root,
        "пока трек грузится, корневой вьюпорт должен опрашивать движок без ожидания таймера сессии"
    );

    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && state.transport != Transport::Playing {
        client.pump(&mut state);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(state.transport, Transport::Playing);
    assert!(
        !client.is_busy(&state),
        "после перехода в Playing клиент больше не ждёт старта"
    );
}
