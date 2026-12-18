//! Пользовательские пресеты: загрузка, фильтрация и фоновая запись.
//!
//! Фикстуры — во временном каталоге: тесты не зависят от реальных
//! пресетов пользователя.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::draw::draw_window;
use gladplayer_app::eq_presets::{CustomPreset, PresetWriter, load_custom_presets_from};
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::session::SaveOutcome;
use gladplayer_app::state::{AppState, SharedState};
use gladplayer_app::windows;
use gladplayer_audio::BAND_COUNT;
use gladplayer_store::Config;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::eq;

/// Сколько ждать ответа потока записи: с запасом на медленный CI.
const WAIT_BUDGET: Duration = Duration::from_secs(5);

/// Шаг ожидания результата записи.
const WAIT_STEP: Duration = Duration::from_millis(5);

/// Временный каталог для фикстуры.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("slate-presets-app-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("временный каталог создаётся");
    dir
}

/// Дождаться результата записи: `None` — результата не было.
fn wait_outcome(writer: &PresetWriter) -> Option<SaveOutcome> {
    let deadline = Instant::now() + WAIT_BUDGET;
    while Instant::now() < deadline {
        if let Some(outcome) = writer.poll() {
            return Some(outcome);
        }
        std::thread::sleep(WAIT_STEP);
    }
    None
}

/// Пользовательский пресет-фикстура.
fn custom(name: &str) -> CustomPreset {
    CustomPreset {
        name: name.to_owned(),
        preamp_db: -1.5,
        bands: [4.0, 3.0, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 1.5, 2.0],
    }
}

#[test]
fn load_filters_builtin_names_and_reports_broken_file() {
    let dir = temp_dir("load_filters_builtin_names_and_reports_broken_file");
    let path = dir.join("eq_presets.json");
    fs::write(
        &path,
        r#"{"schema_version":1,"presets":[{"name":"Rock","preamp":0.0,"bands":[0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0]},{"name":"Мой","preamp":-1.5,"bands":[4.0,3.0,2.0,0.5,0.0,0.0,0.0,1.0,1.5,2.0]},{"name":"pop","preamp":0.0,"bands":[]}]}"#,
    )
    .expect("файл записывается");

    let loaded = load_custom_presets_from(&path);

    assert_eq!(loaded, vec![custom("Мой")], "встроенные имена отброшены");

    let broken = dir.join("broken.json");
    fs::write(&broken, "это не JSON = = =").expect("битый файл записывается");

    assert!(load_custom_presets_from(&broken).is_empty());
    assert!(
        broken.with_extension("json.bak").exists(),
        "битый файл отложен в .bak"
    );
}

#[test]
fn the_writer_writes_and_reports_errors() {
    let dir = temp_dir("the_writer_writes_and_reports_errors");
    let path = dir.join("eq_presets.json");
    let writer = PresetWriter::new(Some(path.clone()));

    writer.submit(vec![custom("Мой")]);

    assert_eq!(wait_outcome(&writer), Some(SaveOutcome::Written));
    assert_eq!(load_custom_presets_from(&path), vec![custom("Мой")]);

    // Каталог конфигурации занят обычным файлом: запись провалится.
    let blocker = dir.join("blocker");
    fs::write(&blocker, b"not a directory").expect("файл-заглушка записан");
    let writer = PresetWriter::new(Some(blocker.join("eq_presets.json")));
    writer.submit(vec![custom("Мой")]);
    match wait_outcome(&writer) {
        Some(SaveOutcome::Failed(message)) => {
            assert!(!message.is_empty(), "ошибка должна быть описана");
        }
        other => panic!("ожидалась ошибка записи, получено: {other:?}"),
    }
}

#[test]
fn writer_drop_joins_pending_save() {
    let dir = temp_dir("writer_drop_joins_pending_save");
    let path = dir.join("eq_presets.json");

    {
        let writer = PresetWriter::new(Some(path.clone()));
        writer.submit(vec![custom("Мой")]);
        // Поток дописывает очередь при закрытии канала.
    }

    assert_eq!(load_custom_presets_from(&path), vec![custom("Мой")]);
}

#[test]
fn saving_and_loading_custom_presets_survives_restart() {
    let dir = temp_dir("saving_and_loading_custom_presets_survives_restart");
    let path = dir.join("eq_presets.json");
    let mut state = AppState::default();
    state.eq.enabled = true;
    state.eq.preamp_db = -1.5;
    state.eq.bands = [4.0, 3.0, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 1.5, 2.0];
    state.eq_preset = None;
    state.open_save_dialog("Мой".to_owned());
    state.set_save_dialog_name("  Мой  ".to_owned());
    assert!(state.confirm_save_dialog());
    assert!(state.presets_dirty);

    let writer = PresetWriter::new(Some(path.clone()));
    writer.submit(state.custom_presets.clone());
    assert_eq!(wait_outcome(&writer), Some(SaveOutcome::Written));
    let loaded = load_custom_presets_from(&path);
    assert_eq!(loaded, state.custom_presets);

    let session = state.to_session();
    assert_eq!(session.eq.preset.as_deref(), Some("Мой"));
    let mut restored = AppState::from_config_with_session(&Config::default(), Some(&session));
    restored.custom_presets = loaded;
    restored.resolve_eq_preset();

    assert_eq!(restored.eq_preset.as_deref(), Some("Мой"));
    assert_eq!(restored.eq, state.eq);
}

/// Состояние окна эквалайзера для интеграционных сценариев.
fn eq_state() -> SharedState {
    let mut state = AppState::default();
    state.eq.enabled = true;
    Arc::new(Mutex::new(state))
}

/// Контекст egui с системными шрифтами приложения.
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::system_fonts());
    ctx
}

/// Клиент без устройства вывода.
fn null_client() -> Arc<Mutex<AudioClient>> {
    Arc::new(Mutex::new(AudioClient::new_null()))
}

/// Клиент библиотеки без пула.
fn null_library() -> Arc<Mutex<LibraryClient>> {
    Arc::new(Mutex::new(LibraryClient::new_null()))
}

/// Экран окна эквалайзера: 420×190.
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

/// Кадр окна с событиями ввода.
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

/// Кликнуть точкой окна эквалайзера: нажатие и отпускание в двух кадрах.
fn click_eq(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    point: egui::Pos2,
) {
    draw_eq(ctx, state, client);
    for pressed in [true, false] {
        frame(
            ctx,
            state,
            client,
            vec![egui::Event::PointerMoved(point), button(point, pressed)],
        );
    }
}

/// Начало координат содержимого окна эквалайзера.
fn origin() -> egui::Pos2 {
    egui::Pos2::new(0.0, theme::TITLE_BAR_H)
}

/// Точка селектора пресета.
fn selector_point() -> egui::Pos2 {
    eq::preset_rect(origin()).center()
}

/// Точка строки меню пресетов по номеру.
fn menu_row_point(index: usize) -> egui::Pos2 {
    let menu = eq::preset_menu_rect(origin(), 8);
    egui::pos2(
        menu.left() + 40.0,
        menu.top() + eq::PRESET_MENU_ROW_H * (index as f32 + 0.5),
    )
}

/// Прокрутить меню пресетов до низа и вернуть его прямоугольник.
fn scroll_menu_to_bottom(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
    preset_count: usize,
) -> egui::Rect {
    let menu = eq::preset_menu_rect(origin(), preset_count);
    let point = menu.center();
    draw_eq(ctx, state, client);
    frame(ctx, state, client, vec![egui::Event::PointerMoved(point)]);
    for _ in 0..8 {
        frame(
            ctx,
            state,
            client,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -120.0),
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
    }
    menu
}

/// Нажатие клавиши.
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
fn clicking_the_preset_selector_opens_and_esc_closes_the_menu() {
    let ctx = context();
    let state = eq_state();
    let client = null_client();

    click_eq(&ctx, &state, &client, selector_point());
    assert!(state.lock().expect("замок не отравлен").eq_preset_menu);

    frame(
        &ctx,
        &state,
        &client,
        vec![key(egui::Key::Escape, egui::Modifiers::default())],
    );
    assert!(!state.lock().expect("замок не отравлен").eq_preset_menu);
}

#[test]
fn selecting_a_builtin_preset_applies_all_bands_and_closes_the_menu() {
    let ctx = context();
    let state = eq_state();
    let client = null_client();

    click_eq(&ctx, &state, &client, selector_point());
    assert!(state.lock().expect("замок не отравлен").eq_preset_menu);
    click_eq(&ctx, &state, &client, menu_row_point(1));

    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.eq_preset.as_deref(), Some("Rock"));
    assert_eq!(
        guard.eq.bands,
        [4.0, 3.0, 2.0, 0.5, -1.0, -1.5, -0.5, 1.0, 1.5, 2.0]
    );
    assert_eq!(guard.eq.preamp_db, 0.0);
    assert!(guard.eq.enabled, "выбор пресета не меняет ON");
    assert!(!guard.eq_preset_menu, "выбор закрывает меню");
}

#[test]
fn an_open_menu_blocks_band_pointer_wheel_and_keys() {
    let ctx = context();
    let state = eq_state();
    let client = null_client();
    let before = {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.eq_preset_menu = true;
        guard.eq_focus = Some(0);
        guard.eq
    };

    frame(
        &ctx,
        &state,
        &client,
        vec![
            egui::Event::PointerMoved(band_point(9, 0.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 120.0),
                modifiers: egui::Modifiers::default(),
            },
        ],
    );
    frame(
        &ctx,
        &state,
        &client,
        vec![key(egui::Key::ArrowUp, egui::Modifiers::default())],
    );
    {
        let guard = state.lock().expect("замок не отравлен");
        assert_eq!(guard.eq, before, "колесо и клавиши не меняют полосы");
        assert!(guard.eq_preset_menu, "меню остаётся открытым");
    }

    click_eq(&ctx, &state, &client, band_point(9, 6.0));
    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.eq, before, "клик по полосе под меню не меняет звук");
    assert!(!guard.eq_preset_menu, "клик вне карточки закрывает меню");
}

#[test]
fn clicking_outside_the_menu_closes_it_without_changing_bands() {
    let ctx = context();
    let state = eq_state();
    let client = null_client();
    let before = {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.eq_preset_menu = true;
        guard.eq
    };

    click_eq(&ctx, &state, &client, band_point(9, 6.0));

    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.eq, before);
    assert!(!guard.eq_preset_menu);
}

#[test]
fn save_dialog_creates_a_custom_preset_and_selects_it() {
    let ctx = context();
    let state = eq_state();
    let client = null_client();
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.eq.preamp_db = -1.5;
        guard.eq.bands = [4.0, 3.0, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 1.5, 2.0];
        guard.eq_preset = None;
    }

    click_eq(&ctx, &state, &client, selector_point());
    let menu = scroll_menu_to_bottom(&ctx, &state, &client, 8);
    let save_as = egui::pos2(menu.left() + 40.0, menu.bottom() - 39.0);
    click_eq(&ctx, &state, &client, save_as);
    assert!(
        state
            .lock()
            .expect("замок не отравлен")
            .eq_preset_dialog
            .is_some(),
        "пункт «Сохранить как…» открывает диалог"
    );

    // Кадр диалога: поле получает фокус и выделение.
    draw_eq(&ctx, &state, &client);
    frame(
        &ctx,
        &state,
        &client,
        vec![egui::Event::Text("My Bass".to_owned())],
    );
    frame(
        &ctx,
        &state,
        &client,
        vec![key(egui::Key::Enter, egui::Modifiers::default())],
    );

    let guard = state.lock().expect("замок не отравлен");
    assert_eq!(guard.custom_presets.len(), 1);
    assert_eq!(guard.custom_presets[0].name, "My Bass");
    assert_eq!(guard.eq_preset.as_deref(), Some("My Bass"));
    assert!(guard.eq_preset_dialog.is_none());
    assert!(!guard.eq_preset_menu);
    assert!(guard.presets_dirty);
}

#[test]
fn delete_preset_keeps_values_and_selects_custom() {
    let ctx = context();
    let state = eq_state();
    let client = null_client();
    let before = {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.custom_presets.push(custom("My Bass"));
        assert!(guard.select_preset("My Bass"));
        guard.eq_preset_menu = true;
        guard.eq
    };

    let menu = scroll_menu_to_bottom(&ctx, &state, &client, 9);
    let delete = egui::pos2(menu.left() + 40.0, menu.bottom() - 13.0);
    click_eq(&ctx, &state, &client, delete);

    let guard = state.lock().expect("замок не отравлен");
    assert!(guard.custom_presets.is_empty());
    assert_eq!(guard.eq_preset, None);
    assert_eq!(guard.eq, before, "удаление не меняет звук");
    assert!(guard.presets_dirty);
}

/// Точка полосы `index` (0..10) на уровне `db`.
fn band_point(index: usize, db: f32) -> egui::Pos2 {
    let half = (eq::GRID_BOTTOM - eq::GRID_TOP) / 2.0;
    let y = (eq::GRID_TOP + eq::GRID_BOTTOM) / 2.0 - db / 20.0 * half;
    egui::pos2(eq::BAND_FIRST_X + index as f32 * eq::BAND_STEP, y)
}

#[test]
fn restart_restores_a_saved_custom_preset() {
    let dir = temp_dir("restart_restores_a_saved_custom_preset");
    let path = dir.join("eq_presets.json");
    let mut state = AppState::default();
    state.eq.enabled = true;
    state.eq.preamp_db = -1.5;
    state.eq.bands = [4.0, 3.0, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 1.5, 2.0];
    state.eq_preset = None;
    state.open_save_dialog("My Bass".to_owned());
    assert!(state.confirm_save_dialog());

    let writer = PresetWriter::new(Some(path.clone()));
    writer.submit(state.custom_presets.clone());
    assert_eq!(wait_outcome(&writer), Some(SaveOutcome::Written));

    let session = state.to_session();
    let mut restored = AppState::from_config_with_session(&Config::default(), Some(&session));
    restored.custom_presets = load_custom_presets_from(&path);
    restored.resolve_eq_preset();

    assert_eq!(
        restored.preset_names().last().map(String::as_str),
        Some("My Bass")
    );
    assert_eq!(restored.eq_preset.as_deref(), Some("My Bass"));
    assert_eq!(restored.eq, state.eq);
    assert!(restored.eq.enabled);
}

#[test]
fn a_writer_without_a_path_does_not_fail() {
    let writer = PresetWriter::new(None);
    writer.submit(vec![CustomPreset {
        name: "Мой".to_owned(),
        preamp_db: 0.0,
        bands: [0.0; BAND_COUNT],
    }]);
    assert_eq!(writer.poll(), None);
}
