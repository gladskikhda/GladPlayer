//! Пользовательские пресеты эквалайзера: `eq_presets.json`
//! (`docs/06-persistence.md`, §4.1; ADR-0024).
//!
//! Фикстуры — во временном каталоге: тесты не должны зависеть от реального
//! файла пользователя.

use std::fs;
use std::path::PathBuf;

use gladplayer_store::config::StoreError;
use gladplayer_store::eq_presets::{
    MAX_FILE_BYTES, MAX_NAME_CHARS, MAX_PRESETS, PresetEntry, load_presets, save_presets,
};
use gladplayer_store::paths;

/// Временный каталог для фикстуры.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("slate-presets-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("временный каталог создаётся");
    dir
}

/// Два пресета из примера схемы (`docs/06-persistence.md`, §4.1).
fn presets() -> Vec<PresetEntry> {
    vec![
        PresetEntry {
            name: "My Bass".to_owned(),
            preamp: -1.5,
            bands: vec![4.0, 3.0, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 1.5, 2.0],
        },
        PresetEntry {
            name: "Для наушников".to_owned(),
            preamp: 0.0,
            bands: vec![-2.0, -1.0, 0.0, 1.0, 2.0, 2.0, 1.0, 0.0, -1.0, -2.0],
        },
    ]
}

#[test]
fn round_trip_preserves_presets_and_schema() {
    let dir = temp_dir("round_trip_preserves_presets_and_schema");
    let path = dir.join("eq_presets.json");
    let entries = presets();

    save_presets(&path, &entries).expect("пресеты записываются");
    let text = fs::read_to_string(&path).expect("файл читается");

    assert!(text.contains("\"schema_version\":1"), "схема:\n{text}");
    assert!(text.contains("\"name\":\"My Bass\""), "схема:\n{text}");
    assert!(text.contains("\"preamp\":-1.5"), "схема:\n{text}");
    assert!(
        text.contains("\"bands\":[4.0,3.0,2.0,0.5,0.0,0.0,0.0,1.0,1.5,2.0]"),
        "схема:\n{text}"
    );

    let loaded = load_presets(&path).expect("пресеты читаются");
    assert_eq!(loaded, entries);
}

#[test]
fn a_missing_file_is_empty() {
    let dir = temp_dir("a_missing_file_is_empty");
    let path = dir.join("eq_presets.json");

    let loaded = load_presets(&path).expect("отсутствующий файл — не ошибка");

    assert!(loaded.is_empty());
}

#[test]
fn a_broken_or_oversized_file_is_backed_up() {
    let dir = temp_dir("a_broken_or_oversized_file_is_backed_up");
    let broken = dir.join("broken.json");
    fs::write(&broken, "это не JSON = = =").expect("файл записывается");

    let error = load_presets(&broken).expect_err("битый файл — ошибка чтения");

    assert!(matches!(error, StoreError::Parse { .. }));
    assert!(
        broken.with_extension("json.bak").exists(),
        "исходник откладывается в .bak"
    );
    assert!(!broken.exists(), "повреждённый файл убран с места");

    let huge = dir.join("huge.json");
    let text = format!(
        r#"{{"schema_version":1,"presets":[{{"name":"{}","preamp":0.0,"bands":[]}}]}}"#,
        "я".repeat((MAX_FILE_BYTES + 1024) as usize)
    );
    fs::write(&huge, &text).expect("файл записывается");
    assert!(
        fs::metadata(&huge).expect("файл на месте").len() > MAX_FILE_BYTES,
        "фикстура должна быть больше 1 МБ"
    );

    let error = load_presets(&huge).expect_err("файл больше 1 МБ не читается");

    assert!(matches!(error, StoreError::Parse { .. }));
    assert!(
        huge.with_extension("json.bak").exists(),
        "исходник откладывается в .bak"
    );
    assert!(!huge.exists(), "повреждённый файл убран с места");
}

#[test]
fn unknown_schema_version_is_backed_up() {
    let dir = temp_dir("unknown_schema_version_is_backed_up");
    let path = dir.join("eq_presets.json");
    fs::write(&path, r#"{"schema_version":2,"presets":[]}"#).expect("файл записывается");

    let error = load_presets(&path).expect_err("неизвестная схема — ошибка чтения");

    assert!(matches!(error, StoreError::Parse { .. }));
    assert!(
        path.with_extension("json.bak").exists(),
        "исходник откладывается в .bak"
    );
    assert!(!path.exists(), "файл убран с места");
}

#[test]
fn presets_are_limited_and_normalized() {
    let dir = temp_dir("presets_are_limited_and_normalized");
    let path = dir.join("eq_presets.json");
    let long_name = "а".repeat(MAX_NAME_CHARS + 1);
    let mut entries = vec![
        PresetEntry {
            name: "  My Bass  ".to_owned(),
            preamp: 50.0,
            bands: vec![30.0, -30.0, 12.0, -12.0, 1.0],
        },
        PresetEntry {
            name: "   ".to_owned(),
            preamp: 0.0,
            bands: vec![0.0; 10],
        },
        PresetEntry {
            name: long_name,
            preamp: 0.0,
            bands: vec![0.0; 10],
        },
        PresetEntry {
            name: "my bass".to_owned(),
            preamp: 5.0,
            bands: vec![5.0; 10],
        },
        PresetEntry {
            name: "Лишние полосы".to_owned(),
            preamp: -50.0,
            bands: vec![1.0; 15],
        },
    ];
    for index in 0..(MAX_PRESETS + 20) {
        entries.push(PresetEntry {
            name: format!("Пресет {index}"),
            preamp: 0.0,
            bands: vec![0.0; 10],
        });
    }
    let text = serde_json::to_string(&serde_json::json!({
        "schema_version": 1,
        "presets": entries,
    }))
    .expect("фикстура сериализуется");
    fs::write(&path, text).expect("файл записывается");

    let loaded = load_presets(&path).expect("пресеты читаются");

    assert_eq!(loaded.len(), MAX_PRESETS, "лишние пресеты отбрасываются");
    let first = &loaded[0];
    assert_eq!(first.name, "My Bass", "имя обрезается по краям");
    assert_eq!(first.preamp, 20.0, "preamp обрезается до ±20");
    assert_eq!(first.bands.len(), 10);
    assert_eq!(first.bands[0], 20.0);
    assert_eq!(first.bands[1], -20.0);
    assert_eq!(first.bands[2], 12.0);
    assert_eq!(first.bands[4], 1.0);
    assert_eq!(first.bands[5..], [0.0; 5], "полосы дополняются нулями");

    let second = &loaded[1];
    assert_eq!(second.name, "Лишние полосы");
    assert_eq!(second.preamp, -20.0);
    assert_eq!(second.bands.len(), 10, "лишние полосы отрезаются");
    assert!(
        loaded.iter().all(|preset| preset.name != "my bass"),
        "дубликат в другом регистре пропускается"
    );

    // JSON не умеет NaN/бесконечность: проверяем нормализацию на записи.
    let written = temp_dir("presets_are_limited_and_normalized-written");
    let written_path = written.join("eq_presets.json");
    save_presets(
        &written_path,
        &[PresetEntry {
            name: "Не-конечные".to_owned(),
            preamp: f32::NAN,
            bands: vec![
                f32::INFINITY,
                f32::NEG_INFINITY,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            ],
        }],
    )
    .expect("пресет записывается");
    let written_back = load_presets(&written_path).expect("пресет читается");
    assert_eq!(written_back[0].preamp, 0.0, "NaN заменяется нулём");
    assert_eq!(
        written_back[0].bands[0], 0.0,
        "бесконечность заменяется нулём"
    );
    assert_eq!(
        written_back[0].bands[1], 0.0,
        "минус бесконечность заменяется нулём"
    );
}

#[test]
fn saving_more_than_the_limit_is_an_error() {
    let dir = temp_dir("saving_more_than_the_limit_is_an_error");
    let path = dir.join("eq_presets.json");
    let entries: Vec<PresetEntry> = (0..=MAX_PRESETS)
        .map(|index| PresetEntry {
            name: format!("Пресет {index}"),
            preamp: 0.0,
            bands: vec![0.0; 10],
        })
        .collect();

    let error = save_presets(&path, &entries).expect_err("больше 100 не пишется");

    assert!(matches!(error, StoreError::Write { .. }));
    assert!(!path.exists(), "файл не создан");
}

#[test]
fn presets_file_lives_in_config_dir() {
    let file = paths::presets_file().expect("файл пресетов доступен");
    let dir = paths::config_dir().expect("каталог конфигурации доступен");

    assert_eq!(file.parent(), Some(dir.as_path()));
    assert_eq!(
        file.file_name().and_then(|name| name.to_str()),
        Some("eq_presets.json")
    );
}
