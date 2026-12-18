//! Ввод в окне эквалайзера: тумблер `ON` включает и выключает эквалайзер.
//!
//! Правило — `docs/02-ui-spec.md` §3 (E-1): тумблер включает эквалайзер,
//! значения полос при этом сохраняются.

use std::sync::{Arc, Mutex};

use eframe::egui;
use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppState, SharedState};
use gladplayer_app::windows;
use gladplayer_audio::BAND_RANGE_DB;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::eq;

/// Состояние для тестов окна.
fn shared_state() -> SharedState {
    Arc::new(Mutex::new(AppState::default()))
}

/// Контекст egui с системными шрифтами приложения.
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

/// Экран окна эквалайзера: 420×190 (`docs/02-ui-spec.md`, §3).
fn eq_screen() -> egui::Rect {
    egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(theme::size::EQ_W, theme::size::EQ_H),
    )
}

/// Нарисовать окно эквалайзера.
fn draw_eq(ctx: &egui::Context, state: &SharedState, client: &Arc<Mutex<AudioClient>>) {
    let library = null_library();
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(eq_screen()),
            ..Default::default()
        },
        |ctx| draw_window(ctx, windows::EQUALIZER, state, client, &library),
    );
}

/// Кликнуть точкой окна эквалайзера: нажатие и отпускание в двух кадрах.
fn click_eq(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    point: egui::Pos2,
) {
    // Первый кадр — пустой: egui считает взаимодействие по прямоугольникам
    // предыдущего кадра, поэтому нажатие на ещё не нарисованный виджет не
    // засчитывается.
    draw_eq(ctx, state, client);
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
                screen_rect: Some(eq_screen()),
                events,
                ..Default::default()
            },
            |ctx| draw_window(ctx, windows::EQUALIZER, state, client, &library),
        );
    }
}

/// Точка тумблера `ON`: центр прямоугольника E-1.
///
/// Координаты окна — из констант виджета, как в тестах проигрывателя.
fn on_toggle() -> egui::Pos2 {
    egui::pos2(
        (eq::ON_LEFT + eq::ON_RIGHT) / 2.0,
        (eq::TOGGLE_TOP + eq::TOGGLE_BOTTOM) / 2.0,
    )
}

#[test]
fn the_equalizer_starts_disabled_and_flat() {
    let state = AppState::default();
    assert!(!state.eq.enabled, "эквалайзер включён по умолчанию");
    assert_eq!(state.eq.preamp_db, 0.0);
    assert_eq!(state.eq.bands, [0.0; 10]);
}

#[test]
fn clicking_the_on_toggle_enables_the_equalizer() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();

    click_eq(&ctx, &state, &client, on_toggle());

    let guard = state.lock().expect("замок не отравлен");
    assert!(guard.eq.enabled, "тумблер не включил эквалайзер");
}

#[test]
fn clicking_the_on_toggle_again_disables_the_equalizer() {
    let ctx = context();
    let state = shared_state();
    let client = null_client();

    click_eq(&ctx, &state, &client, on_toggle());
    click_eq(&ctx, &state, &client, on_toggle());

    let guard = state.lock().expect("замок не отравлен");
    assert!(!guard.eq.enabled, "тумблер не выключил эквалайзер");
}

/// Кадр окна эквалайзера с событиями ввода.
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
    let input = egui::RawInput {
        screen_rect: Some(eq_screen()),
        modifiers,
        events,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        draw_window(ctx, windows::EQUALIZER, state, client, &library)
    });
}

/// Нажатие или отпускание левой кнопки мыши.
fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    }
}

/// Точка полосы `index` (0..10) на уровне `db`.
fn band_point(index: usize, db: f32) -> egui::Pos2 {
    let half = (eq::GRID_BOTTOM - eq::GRID_TOP) / 2.0;
    let y = (eq::GRID_TOP + eq::GRID_BOTTOM) / 2.0 - db / BAND_RANGE_DB * half;
    egui::pos2(eq::BAND_FIRST_X + index as f32 * eq::BAND_STEP, y)
}

/// Включённый эквалайзер и контекст: полосы принимают ввод только включёнными.
fn enabled() -> (egui::Context, SharedState, Arc<Mutex<AudioClient>>) {
    let state = shared_state();
    state.lock().expect("замок не отравлен").eq.enabled = true;
    (context(), state, null_client())
}

#[test]
fn bands_respond_to_pointer_and_reset() {
    let (ctx, state, client) = enabled();
    let f = |events| frame(&ctx, &state, &client, events);
    let click = |point| click_eq(&ctx, &state, &client, point);
    click(band_point(4, 6.0));
    assert!((state.lock().expect("замок не отравлен").eq.bands[4] - 6.0).abs() < 1e-3);

    let from = band_point(4, 0.0);
    let to = band_point(4, -9.3);
    f(vec![egui::Event::PointerMoved(from), button(from, true)]);
    f(vec![egui::Event::PointerMoved(to)]);
    f(vec![egui::Event::PointerMoved(to), button(to, false)]);
    assert!((state.lock().expect("замок не отравлен").eq.bands[4] + 9.3).abs() < 1e-3);

    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 120.0),
        modifiers: egui::Modifiers::default(),
    };
    f(vec![egui::Event::PointerMoved(to), wheel]);
    assert!((state.lock().expect("замок не отравлен").eq.bands[4] + 8.8).abs() < 1e-3);

    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.eq.preamp_db = 3.0;
        guard.eq.bands[2] = -4.0;
    }
    click(egui::pos2(eq::RESET_X - 20.0, eq::RESET_Y));
    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.eq.preamp_db, 0.0);
    assert_eq!(guard.eq.bands, [0.0; 10]);
    assert!(guard.eq.enabled);
    drop(guard);

    let state = shared_state();
    click_eq(&context(), &state, &null_client(), band_point(4, 6.0));
    assert_eq!(state.lock().expect("замок не отравлен").eq.bands[4], 0.0);

    let (ctx, state, client) = enabled();
    let f = |events| frame(&ctx, &state, &client, events);
    state.lock().expect("замок не отравлен").eq.bands[4] = 6.0;
    draw_eq(&ctx, &state, &client);
    let point = band_point(4, 6.0);
    for _ in 0..2 {
        f(vec![egui::Event::PointerMoved(point), button(point, true)]);
        f(vec![egui::Event::PointerMoved(point), button(point, false)]);
    }
    assert_eq!(state.lock().expect("замок не отравлен").eq.bands[4], 0.0);
}

/// Нажатие клавиши с модификаторами.
fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn keyboard_adjusts_focused_band_and_resets_all() {
    let (ctx, state, client) = enabled();
    let f = |events| frame(&ctx, &state, &client, events);
    f(vec![key(egui::Key::Tab, egui::Modifiers::default())]);
    assert_eq!(state.lock().expect("замок не отравлен").eq_focus, Some(0));
    f(vec![key(egui::Key::ArrowUp, egui::Modifiers::default())]);
    assert!((state.lock().expect("замок не отравлен").eq.preamp_db - 0.5).abs() < 1e-3);
    f(vec![key(egui::Key::Tab, egui::Modifiers::default())]);
    f(vec![key(egui::Key::ArrowUp, egui::Modifiers::default())]);
    assert!((state.lock().expect("замок не отравлен").eq.bands[0] - 0.5).abs() < 1e-3);
    f(vec![key(egui::Key::Num0, egui::Modifiers::default())]);
    assert_eq!(state.lock().expect("замок не отравлен").eq.bands[0], 0.0);

    state.lock().expect("замок не отравлен").eq.bands[3] = 2.0;
    state.lock().expect("замок не отравлен").eq.preamp_db = 1.0;
    f(vec![key(
        egui::Key::Num0,
        egui::Modifiers {
            shift: true,
            ..Default::default()
        },
    )]);
    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.eq.preamp_db, 0.0);
    assert_eq!(guard.eq.bands, [0.0; 10]);
}
