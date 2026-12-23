//! Конфигурация: чтение, запись, сохранение комментариев.
//!
//! Фикстуры — во временном каталоге: тесты не должны зависеть от реального
//! конфига пользователя.

use std::fs;
use std::path::PathBuf;

use gladplayer_store::config::{Config, StoreError, WindowConfig};
use gladplayer_store::paths;

/// Временный каталог для фикстуры.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("slate-store-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("временный каталог создаётся");
    dir
}

#[test]
fn missing_file_yields_defaults() {
    let dir = temp_dir("missing_file_yields_defaults");
    let path = dir.join("config.toml");

    let config = Config::load(&path).expect("отсутствующий файл — не ошибка");

    assert_eq!(config.schema_version, 2);
    assert_eq!(config.ui.theme, "system");
    assert!(config.ui.show_eq);
    assert!(config.ui.show_playlist);
    assert!(!config.ui.energy_saving);
    assert!(!config.playback.shuffle);
    assert_eq!(config.playback.repeat, "off");
    assert_eq!(config.windows.player.x, None);
}

#[test]
fn round_trip_preserves_values() {
    let dir = temp_dir("round_trip_preserves_values");
    let path = dir.join("config.toml");
    let mut config = Config::default();
    config.ui.theme = "dark".to_owned();
    config.ui.language = "en".to_owned();
    config.ui.show_playlist = false;
    config.windows.player = WindowConfig {
        x: Some(1180.0),
        y: Some(640.0),
        w: None,
        h: None,
    };
    config.windows.playlist = WindowConfig {
        x: Some(1180.0),
        y: Some(1016.0),
        w: Some(420.0),
        h: Some(292.0),
    };

    config.save(&path).expect("конфиг записывается");
    let loaded = Config::load(&path).expect("конфиг читается");

    assert_eq!(loaded.ui.theme, "dark");
    assert_eq!(loaded.ui.language, "en");
    assert!(!loaded.ui.show_playlist);
    assert_eq!(loaded.windows.player.x, Some(1180.0));
    assert_eq!(loaded.windows.player.y, Some(640.0));
    assert_eq!(loaded.windows.playlist.h, Some(292.0));
}

/// Правила воспроизведения переживают round-trip, а ручной комментарий
/// сохраняется (M5-R8, M5-R9, docs/06-persistence.md, §3).
#[test]
fn playback_round_trips() {
    let dir = temp_dir("playback_round_trips");
    let path = dir.join("config.toml");
    fs::write(
        &path,
        "# ручной комментарий
[playback]
volume = 0.35
shuffle = true
repeat = \"one\"
resampler = \"fast\"
gapless = false
",
    )
    .expect("файл записывается");

    let config = Config::load(&path).expect("конфиг читается");
    assert_eq!(config.playback.volume, 0.35);
    assert!(config.playback.shuffle);
    assert_eq!(config.playback.repeat, "one");
    assert_eq!(config.playback.resampler, "fast");
    assert!(!config.playback.gapless);
    config.save(&path).expect("конфиг записывается");

    let text = fs::read_to_string(&path).expect("файл читается");
    assert!(text.contains("# ручной комментарий"));
    assert!(text.contains("repeat = \"one\""));
    assert!(text.contains("resampler = \"fast\""));
    let loaded = Config::load(&path).expect("конфиг читается повторно");
    assert_eq!(loaded.playback.volume, 0.35);
    assert!(loaded.playback.shuffle);
    assert_eq!(loaded.playback.repeat, "one");
    assert_eq!(loaded.playback.resampler, "fast");
    assert!(!loaded.playback.gapless);
}

/// Битые значения секции `[playback]` читаются как defaults, файл не
/// отбрасывается целиком (docs/06-persistence.md, §6).
#[test]
fn broken_playback_values_read_as_defaults() {
    let dir = temp_dir("broken_playback_values_read_as_defaults");
    let path = dir.join("config.toml");
    fs::write(
        &path,
        "[playback]
volume = 5.0
shuffle = true
repeat = \"иногда\"
resampler = \"быстрый\"
",
    )
    .expect("файл записывается");

    let config = Config::load(&path).expect("конфиг читается");

    assert_eq!(config.playback.volume, 1.0, "громкость ограничена 0…1");
    assert!(config.playback.shuffle);
    assert_eq!(config.playback.repeat, "off", "неизвестный режим — off");
    assert_eq!(
        config.playback.resampler, "quality",
        "неизвестный режим — quality"
    );
    assert!(config.playback.gapless, "ключ без значения — true");
}

#[test]
fn comments_and_unknown_keys_are_preserved() {
    let dir = temp_dir("comments_and_unknown_keys_are_preserved");
    let path = dir.join("config.toml");
    fs::write(
        &path,
        "# ручной комментарий\ncustom = 42\n\n[ui]\ntheme = \"light\"\n",
    )
    .expect("файл записывается");

    let mut config = Config::load(&path).expect("конфиг читается");
    config.ui.theme = "dark".to_owned();
    config.save(&path).expect("конфиг записывается");

    let text = fs::read_to_string(&path).expect("файл читается");
    assert!(
        text.contains("# ручной комментарий"),
        "комментарий должен сохраниться"
    );
    assert!(
        text.contains("custom = 42"),
        "неизвестный ключ должен сохраниться"
    );
    assert!(text.contains("dark"), "новое значение должно быть записано");
}

#[test]
fn broken_file_is_reported_and_backed_up() {
    let dir = temp_dir("broken_file_is_reported_and_backed_up");
    let path = dir.join("config.toml");
    fs::write(&path, "это не TOML = = =\n").expect("файл записывается");

    let error = Config::load(&path).expect_err("битый файл — ошибка чтения");

    assert!(matches!(error, StoreError::Parse { .. }));
    assert!(
        path.with_extension("toml.bak").exists(),
        "исходник откладывается в .bak"
    );
}

#[test]
fn save_leaves_no_temp_file() {
    let dir = temp_dir("save_leaves_no_temp_file");
    let path = dir.join("config.toml");

    Config::default().save(&path).expect("конфиг записывается");

    assert!(
        !path.with_extension("toml.tmp").exists(),
        "временный файл не остаётся"
    );
    assert!(path.exists(), "конфиг создан");
}

#[test]
fn ui_defaults_match_the_spec() {
    let config = Config::default();

    assert_eq!(config.ui.theme, "system");
    assert_eq!(config.ui.language, "ru");
    assert_eq!(config.ui.density, "cozy");
    assert!(config.ui.show_eq);
    assert!(config.ui.show_playlist);
}

#[test]
fn sections_are_written_as_tables() {
    let dir = temp_dir("sections_are_written_as_tables");
    let path = dir.join("config.toml");
    let mut config = Config::default();
    config.windows.player.x = Some(100.0);
    config.windows.player.y = Some(200.0);

    config.save(&path).expect("конфиг записывается");

    let text = fs::read_to_string(&path).expect("файл читается");
    assert!(
        text.contains("[ui]"),
        "секция настроек — обычная таблица:\n{text}"
    );
    assert!(
        text.contains("[windows.player]"),
        "секция окна — обычная таблица:\n{text}"
    );
    assert!(
        !text.contains("ui = {"),
        "секция не должна быть внутренней таблицей:\n{text}"
    );
}

#[test]
fn config_dir_matches_the_spec() {
    let dir = paths::config_dir().expect("каталог конфигурации доступен");

    let expected = if cfg!(target_os = "linux") {
        "slate"
    } else {
        "Slate"
    };
    assert_eq!(
        dir.file_name().and_then(|name| name.to_str()),
        Some(expected),
        "каталог конфигурации — docs/06-persistence.md, §1"
    );
}

#[test]
fn config_file_lives_in_config_dir() {
    let file = paths::config_file().expect("файл конфигурации доступен");
    let dir = paths::config_dir().expect("каталог конфигурации доступен");

    assert_eq!(file.parent(), Some(dir.as_path()));
    assert_eq!(
        file.file_name().and_then(|name| name.to_str()),
        Some("config.toml")
    );
}

#[test]
fn energy_saving_defaults_to_false() {
    let dir = temp_dir("energy_saving_defaults_to_false");
    let path = dir.join("config.toml");
    fs::write(
        &path,
        "schema_version = 2

[ui]
theme = \"dark\"
",
    )
    .expect("файл записывается");

    let config = Config::load(&path).expect("конфиг читается");

    assert!(!config.ui.energy_saving, "старый конфиг без ключа — false");
}

#[test]
fn energy_saving_round_trips() {
    let dir = temp_dir("energy_saving_round_trips");
    let path = dir.join("config.toml");
    fs::write(
        &path,
        "# ручной комментарий
[ui]
theme = \"dark\"
energy_saving = true
",
    )
    .expect("файл записывается");

    let config = Config::load(&path).expect("конфиг читается");
    assert!(config.ui.energy_saving);
    config.save(&path).expect("конфиг записывается");

    let text = fs::read_to_string(&path).expect("файл читается");
    assert!(text.contains("energy_saving = true"));
    assert!(text.contains("# ручной комментарий"));
    let loaded = Config::load(&path).expect("конфиг читается повторно");
    assert!(loaded.ui.energy_saving);
}

#[test]
fn save_recovers_when_section_is_not_a_table() {
    let dir = temp_dir("save_recovers_when_section_is_not_a_table");
    let path = dir.join("config.toml");
    fs::write(
        &path,
        "schema_version = 2
ui = \"dark\"
[[playback]]
volume = 0.5
windows = true
",
    )
    .expect("файл записывается");

    let config = Config::load(&path).expect("валидный TOML загружается");
    config
        .save(&path)
        .expect("сохранение не паникует на скалярной/массивной секции");

    let reloaded = Config::load(&path).expect("повторная загрузка работает");
    assert_eq!(reloaded.ui.theme, config.ui.theme);
}

#[test]
fn non_finite_and_negative_window_geometry_are_ignored() {
    let dir = temp_dir("non_finite_and_negative_window_geometry_are_ignored");
    let path = dir.join("config.toml");
    fs::write(
        &path,
        "schema_version = 2

[windows.playlist]
x = nan
y = inf
w = inf
h = -100
",
    )
    .expect("файл записывается");

    let config = Config::load(&path).expect("конфиг читается");
    assert_eq!(config.windows.playlist.x, None);
    assert_eq!(config.windows.playlist.y, None);
    assert_eq!(config.windows.playlist.w, None);
    assert_eq!(config.windows.playlist.h, None);
}
