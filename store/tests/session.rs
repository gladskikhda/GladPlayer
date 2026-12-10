//! Состояние сессии: чтение, запись, ограничения файла.
//!
//! Фикстуры — во временном каталоге: тесты не должны зависеть от реального
//! файла сессии пользователя.

use std::fs;
use std::path::PathBuf;

use gladplayer_store::config::StoreError;
use gladplayer_store::paths;
use gladplayer_store::session::{
    MAX_FILE_BYTES, MAX_ITEMS, PlaylistSession, Session, SessionItem, load_session, save_session,
};

/// Временный каталог для фикстуры.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("slate-store-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("временный каталог создаётся");
    dir
}

/// Сессия с указанным числом треков.
fn session_with(count: usize) -> Session {
    Session {
        schema_version: 2,
        playlist: PlaylistSession {
            current: Some(0),
            position_ms: 102_940,
            order: (0..count as u32).collect(),
            items: (0..count)
                .map(|index| SessionItem {
                    path: PathBuf::from(format!("/music/track{index}.mp3")),
                    title: format!("Трек {index}"),
                    duration_ms: 406_000,
                })
                .collect(),
        },
    }
}

#[test]
fn round_trip_preserves_the_session() {
    let dir = temp_dir("round_trip_preserves_the_session");
    let path = dir.join("session.json");
    let session = session_with(3);

    save_session(&path, &session).expect("сессия записывается");
    let loaded = load_session(&path).expect("сессия читается");

    assert_eq!(loaded.schema_version, 2);
    assert_eq!(loaded.playlist.current, Some(0));
    assert_eq!(loaded.playlist.position_ms, 102_940);
    assert_eq!(loaded.playlist.order, vec![0, 1, 2]);
    assert_eq!(loaded.playlist.items.len(), 3);
    assert_eq!(
        loaded.playlist.items[1].path,
        PathBuf::from("/music/track1.mp3")
    );
    assert_eq!(loaded.playlist.items[1].title, "Трек 1");
    assert_eq!(loaded.playlist.items[1].duration_ms, 406_000);
}

#[test]
fn the_file_has_the_schema_of_the_spec() {
    let dir = temp_dir("the_file_has_the_schema_of_the_spec");
    let path = dir.join("session.json");

    save_session(&path, &session_with(1)).expect("сессия записывается");
    let text = fs::read_to_string(&path).expect("файл читается");

    // Схема — docs/06-persistence.md, §4.
    assert!(text.contains("\"schema_version\":2"), "схема:\n{text}");
    assert!(text.contains("\"playlist\""), "схема:\n{text}");
    assert!(text.contains("\"current\":0"), "схема:\n{text}");
    assert!(text.contains("\"position_ms\":102940"), "схема:\n{text}");
    assert!(text.contains("\"order\":[0]"), "схема:\n{text}");
    assert!(text.contains("\"path\""), "схема:\n{text}");
    assert!(text.contains("\"title\""), "схема:\n{text}");
    assert!(text.contains("\"duration_ms\":406000"), "схема:\n{text}");
}

#[test]
fn a_file_larger_than_32_mb_is_not_read() {
    let dir = temp_dir("a_file_larger_than_32_mb_is_not_read");
    let path = dir.join("session.json");
    // Файл валидный: без проверки размера он прочитался бы. Содержимое —
    // избыточное название трека, чтобы файл перевалил за 32 МБ.
    let huge = "я".repeat((MAX_FILE_BYTES + 1024) as usize);
    let text = format!(
        r#"{{"schema_version":2,"playlist":{{"current":0,"position_ms":0,"order":[0],"items":[{{"path":"/music/a.mp3","title":"{huge}","duration_ms":1}}]}}}}"#
    );
    fs::write(&path, &text).expect("файл записывается");
    assert!(
        fs::metadata(&path).expect("файл на месте").len() > MAX_FILE_BYTES,
        "фикстура должна быть больше 32 МБ"
    );

    let error = load_session(&path).expect_err("файл больше 32 МБ не читается");

    assert!(matches!(error, StoreError::Parse { .. }));
    assert!(
        path.with_extension("json.bak").exists(),
        "исходник откладывается в .bak"
    );
    assert!(!path.exists(), "повреждённый файл убран с места");
}

#[test]
fn more_than_100_000_items_are_dropped() {
    let dir = temp_dir("more_than_100_000_items_are_dropped");
    let path = dir.join("session.json");
    let mut session = session_with(MAX_ITEMS + 1);
    session.playlist.current = Some(5);

    save_session(&path, &session).expect("сессия записывается");
    let loaded = load_session(&path).expect("сессия читается");

    // Лимит — docs/06-persistence.md, §4: в файле не больше 100 000
    // элементов, лишние отбрасываются.
    assert_eq!(loaded.playlist.items.len(), MAX_ITEMS);
    assert_eq!(loaded.playlist.order.len(), MAX_ITEMS);
    assert_eq!(loaded.playlist.current, Some(5));
}

#[test]
fn a_broken_order_is_repaired() {
    let dir = temp_dir("a_broken_order_is_repaired");
    let path = dir.join("session.json");
    let mut session = session_with(3);
    // Индекс вне списка и повтор: такой порядок модель не принимает.
    session.playlist.order = vec![9, 1, 1, 0];

    save_session(&path, &session).expect("сессия записывается");
    let loaded = load_session(&path).expect("сессия читается");

    assert_eq!(loaded.playlist.order, vec![1, 0]);
}

#[test]
fn a_current_track_outside_the_list_is_dropped() {
    let dir = temp_dir("a_current_track_outside_the_list_is_dropped");
    let path = dir.join("session.json");
    let mut session = session_with(2);
    session.playlist.current = Some(7);

    save_session(&path, &session).expect("сессия записывается");
    let loaded = load_session(&path).expect("сессия читается");

    assert_eq!(loaded.playlist.current, None);
}

#[test]
fn save_leaves_no_temp_file() {
    let dir = temp_dir("save_leaves_no_temp_file");
    let path = dir.join("session.json");

    save_session(&path, &session_with(2)).expect("сессия записывается");

    assert!(
        !path.with_extension("json.tmp").exists(),
        "временный файл не остаётся"
    );
    assert!(path.exists(), "файл сессии создан");
}

#[test]
fn a_broken_file_is_reported_and_backed_up() {
    let dir = temp_dir("a_broken_file_is_reported_and_backed_up");
    let path = dir.join("session.json");
    fs::write(&path, "это не JSON = = =").expect("файл записывается");

    let error = load_session(&path).expect_err("битый файл — ошибка чтения");

    assert!(matches!(error, StoreError::Parse { .. }));
    assert!(
        path.with_extension("json.bak").exists(),
        "исходник откладывается в .bak"
    );
}

#[test]
fn a_missing_file_yields_an_empty_session() {
    let dir = temp_dir("a_missing_file_yields_an_empty_session");
    let path = dir.join("session.json");

    let session = load_session(&path).expect("отсутствующий файл — не ошибка");

    assert_eq!(session.schema_version, 2);
    assert!(session.playlist.items.is_empty());
    assert_eq!(session.playlist.current, None);
    assert_eq!(session.playlist.position_ms, 0);
}

#[test]
fn session_file_lives_in_config_dir() {
    let file = paths::session_file().expect("файл сессии доступен");
    let dir = paths::config_dir().expect("каталог конфигурации доступен");

    assert_eq!(file.parent(), Some(dir.as_path()));
    assert_eq!(
        file.file_name().and_then(|name| name.to_str()),
        Some("session.json")
    );
}
