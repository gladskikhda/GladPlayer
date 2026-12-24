//! Окно «О программе» (D3) и переключение языка (D5).
//!
//! Проверяется состояние в `AppState` (INV-5), действия окна и текст на
//! экране после смены языка; окно рисуется отдельным frameless-вьюпортом.

use std::sync::{Arc, Mutex, MutexGuard};

use eframe::egui;
use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::draw::{draw_about_window, draw_window};
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppError, AppState, SharedState};
use gladplayer_app::window::{self, apply_startup_language, sync_ui_config};
use gladplayer_app::windows;
use gladplayer_store::Config;
use gladplayer_ui::i18n::{self, Language};
use gladplayer_ui::theme;
use gladplayer_ui::widgets::about::{self, AboutTab};

static LANGUAGE_LOCK: Mutex<()> = Mutex::new(());

/// Замок тестов, меняющих глобальный язык; после теста язык возвращается к ru.
struct LanguageReset<'a> {
    _guard: MutexGuard<'a, ()>,
}

impl Drop for LanguageReset<'_> {
    fn drop(&mut self) {
        i18n::set_language(Language::Ru);
    }
}

fn language_lock() -> LanguageReset<'static> {
    let guard = LANGUAGE_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    i18n::set_language(Language::Ru);
    LanguageReset { _guard: guard }
}

fn shared_state(state: AppState) -> SharedState {
    Arc::new(Mutex::new(state))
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

fn player_screen() -> egui::Rect {
    egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(theme::size::PLAYER_W, theme::size::PLAYER_H),
    )
}

fn about_screen() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(about::WIDTH, about::HEIGHT))
}

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

fn draw_player(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let library = null_library();
    ctx.run(
        egui::RawInput {
            screen_rect: Some(player_screen()),
            events,
            ..Default::default()
        },
        |ctx| draw_window(ctx, windows::PLAYER, state, client, &library),
    )
}

fn draw_about(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(about_screen()),
            events,
            ..Default::default()
        },
        |ctx| draw_about_window(ctx, state, client),
    )
}

fn click_about(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    pos: egui::Pos2,
) {
    draw_about(ctx, state, client, Vec::new());
    for pressed in [true, false] {
        let events = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            },
        ];
        draw_about(ctx, state, client, events);
    }
}

fn texts(output: &egui::FullOutput) -> Vec<String> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

fn has_text(output: &egui::FullOutput, expected: &str) -> bool {
    texts(output).iter().any(|text| text == expected)
}

#[test]
fn f1_opens_and_closes_the_about_window() {
    let _lang = language_lock();
    let ctx = context();
    let state = shared_state(AppState::default());
    let client = null_client();

    draw_player(&ctx, &state, &client, Vec::new());
    draw_player(&ctx, &state, &client, vec![key(egui::Key::F1)]);
    assert!(state.lock().expect("замок не отравлен").show_about);
    assert!(
        !state.lock().expect("замок не отравлен").dirty,
        "окно не пишется в конфиг"
    );

    draw_player(&ctx, &state, &client, vec![key(egui::Key::F1)]);
    assert!(!state.lock().expect("замок не отравлен").show_about);
}

#[test]
fn escape_and_the_close_button_hide_the_about_window() {
    let _lang = language_lock();
    let ctx = context();
    let client = null_client();

    let state = shared_state(AppState {
        show_about: true,
        ..AppState::default()
    });
    draw_about(&ctx, &state, &client, Vec::new());
    draw_about(&ctx, &state, &client, vec![key(egui::Key::Escape)]);
    assert!(!state.lock().expect("замок не отравлен").show_about);

    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.show_about = true;
    }
    let window = about_screen();
    click_about(&ctx, &state, &client, about::close_rect(window).center());
    assert!(!state.lock().expect("замок не отравлен").show_about);
}

#[test]
fn switching_tabs_updates_state_without_marking_config_dirty() {
    let _lang = language_lock();
    let ctx = context();
    let state = shared_state(AppState {
        show_about: true,
        ..AppState::default()
    });
    let client = null_client();
    let tabs = about::tab_rects(about_screen());

    assert_eq!(
        state.lock().expect("замок не отравлен").about_tab,
        AboutTab::Hotkeys
    );
    click_about(&ctx, &state, &client, tabs[1].1.center());
    {
        let guard = state.lock().expect("замок не отравлен");
        assert_eq!(guard.about_tab, AboutTab::Settings);
        assert!(!guard.dirty, "переключение вкладки не пишется в конфиг");
    }

    click_about(&ctx, &state, &client, tabs[0].1.center());
    assert_eq!(
        state.lock().expect("замок не отравлен").about_tab,
        AboutTab::Hotkeys
    );
}

#[test]
fn language_switch_updates_state_global_language_and_ui() {
    let _lang = language_lock();
    let ctx = context();
    let state = shared_state(AppState {
        show_about: true,
        about_tab: AboutTab::Settings,
        ..AppState::default()
    });
    let client = null_client();
    let window = about_screen();
    let en = about::language_rects(window)[1].1.center();

    draw_about(&ctx, &state, &client, Vec::new());
    click_about(&ctx, &state, &client, en);

    {
        let guard = state.lock().expect("замок не отравлен");
        assert_eq!(guard.language, Language::En);
        assert!(guard.dirty, "смена языка должна записываться в конфиг");
    }
    assert_eq!(i18n::language(), Language::En, "язык применён глобально");

    let output = draw_about(&ctx, &state, &client, Vec::new());
    assert!(
        has_text(&output, &i18n::t_for(Language::En, "about.energy_saving")),
        "текст окна должен стать английским после перерисовки"
    );
    assert!(has_text(
        &output,
        &i18n::t_for(Language::En, "about.language.label")
    ));
}

#[test]
fn energy_saving_toggle_changes_state_and_marks_config_dirty() {
    let _lang = language_lock();
    let ctx = context();
    let state = shared_state(AppState {
        show_about: true,
        about_tab: AboutTab::Settings,
        ..AppState::default()
    });
    let client = null_client();
    let energy = about::energy_rect(about_screen()).center();

    click_about(&ctx, &state, &client, energy);
    {
        let guard = state.lock().expect("замок не отравлен");
        assert!(guard.energy_saving);
        assert!(guard.dirty);
    }
}

#[test]
fn config_language_is_applied_at_startup_and_saved_back() {
    let _lang = language_lock();
    let mut config = Config::default();
    config.ui.language = "en".to_owned();
    config.ui.energy_saving = true;

    let state = AppState::from_config(&config);
    assert_eq!(state.language, Language::En);
    assert!(state.energy_saving);
    assert!(!state.show_about, "окно не открывается при старте");

    apply_startup_language(&state);
    assert_eq!(i18n::language(), Language::En);

    let mut saved = Config::default();
    let changed = AppState {
        language: Language::En,
        energy_saving: true,
        show_eq: false,
        ..AppState::default()
    };
    sync_ui_config(&mut saved, &changed);
    assert_eq!(saved.ui.language, "en");
    assert!(saved.ui.energy_saving);
    assert!(!saved.ui.show_eq);
    let _ = window::apply_startup_language;
}

#[test]
fn language_switch_retranslates_a_shown_error_and_underrun_subtitle() {
    let _lang = language_lock();
    let ctx = context();
    let client = null_client();
    let state = shared_state(AppState {
        error: Some(AppError::new("player.error.device")),
        ..AppState::default()
    });

    let output = draw_player(&ctx, &state, &client, Vec::new());
    assert!(
        has_text(&output, "Ошибка: Устройство вывода недоступно"),
        "ошибка показывается по-русски"
    );

    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.error = None;
        guard.underruns = 3;
    }
    let output = draw_player(&ctx, &state, &client, Vec::new());
    assert!(
        has_text(&output, "прерывания: 3"),
        "счётчик прерываний показывается по-русски"
    );

    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.show_about = true;
        guard.about_tab = AboutTab::Settings;
    }
    let en = about::language_rects(about_screen())[1].1.center();
    click_about(&ctx, &state, &client, en);

    let output = draw_player(&ctx, &state, &client, Vec::new());
    assert!(
        has_text(&output, "dropouts: 3"),
        "счётчик прерываний переведён после смены языка"
    );

    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.error = Some(AppError::new("player.error.device"));
    }
    let output = draw_player(&ctx, &state, &client, Vec::new());
    assert!(
        has_text(&output, "Error: Output device is unavailable"),
        "ошибка переведена после смены языка"
    );
}
