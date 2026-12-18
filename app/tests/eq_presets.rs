//! Пользовательские пресеты: загрузка, фильтрация и фоновая запись.
//!
//! Фикстуры — во временном каталоге: тесты не зависят от реальных
//! пресетов пользователя.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gladplayer_app::eq_presets::{CustomPreset, PresetWriter, load_custom_presets_from};
use gladplayer_app::session::SaveOutcome;
use gladplayer_app::state::AppState;
use gladplayer_audio::BAND_COUNT;
use gladplayer_store::Config;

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
