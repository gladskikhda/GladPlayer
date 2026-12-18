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
