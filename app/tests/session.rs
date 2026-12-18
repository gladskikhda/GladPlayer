//! Сохранение сессии: запись в фоне и сообщение об ошибке.
//!
//! Файл пишет отдельный поток: тест ждёт результата записи, а не ковыряет
//! диск сам.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gladplayer_app::session::{SaveOutcome, SessionWriter};
use gladplayer_app::state::AppState;
use gladplayer_audio::EqBands;
use gladplayer_store::Config;
use gladplayer_store::session::{EqSession, PlaylistSession, Session, SessionItem, load_session};

/// Сколько ждать ответа потока записи: с запасом на медленный CI.
const WAIT_BUDGET: Duration = Duration::from_secs(5);

/// Шаг ожидания: как часто проверять результат.
const WAIT_STEP: Duration = Duration::from_millis(5);

/// Временный каталог для фикстуры.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("slate-app-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("временный каталог создаётся");
    dir
}

/// Сессия с двумя треками.
fn session() -> Session {
    Session {
        schema_version: 2,
        playlist: PlaylistSession {
            current: Some(1),
            position_ms: 42_000,
            order: vec![0, 1],
            items: vec![
                SessionItem {
                    path: PathBuf::from("/music/one.mp3"),
                    title: "Первый".to_owned(),
                    duration_ms: 180_000,
                },
                SessionItem {
                    path: PathBuf::from("/music/two.mp3"),
                    title: "Второй".to_owned(),
                    duration_ms: 240_000,
                },
            ],
        },
        eq: EqSession {
            enabled: true,
            preamp: -2.5,
            bands: vec![-1.0, 3.0, 5.5, 4.0, 1.0, -1.5, 1.5, 4.5, 6.0, 2.5],
            preset: None,
        },
    }
}

/// Дождаться результата записи: `None` — результата не было.
fn wait_outcome(writer: &SessionWriter) -> Option<SaveOutcome> {
    let deadline = Instant::now() + WAIT_BUDGET;
    while Instant::now() < deadline {
        if let Some(outcome) = writer.poll() {
            return Some(outcome);
        }
        std::thread::sleep(WAIT_STEP);
    }
    None
}

#[test]
fn the_state_is_written_in_the_background() {
    let dir = temp_dir("the_state_is_written_in_the_background");
    let path = dir.join("session.json");
    let writer = SessionWriter::new(Some(path.clone()));

    writer.submit(session());

    assert_eq!(wait_outcome(&writer), Some(SaveOutcome::Written));
    assert!(path.exists(), "файл сессии создан");
    let loaded = load_session(&path).expect("сессия читается");
    assert_eq!(loaded.playlist.items.len(), 2);
    assert_eq!(loaded.playlist.current, Some(1));
    assert_eq!(loaded.playlist.position_ms, 42_000);
    assert_eq!(loaded.eq, session().eq);
}

#[test]
fn a_failed_write_is_reported_and_does_not_crash() {
    let dir = temp_dir("a_failed_write_is_reported_and_does_not_crash");
    // Каталог конфигурации занят обычным файлом: создать каталог для записи
    // не выйдет, и запись провалится.
    let blocker = dir.join("blocker");
    fs::write(&blocker, b"not a directory").expect("файл-заглушка записан");
    let writer = SessionWriter::new(Some(blocker.join("session.json")));

    writer.submit(session());

    match wait_outcome(&writer) {
        Some(SaveOutcome::Failed(message)) => {
            assert!(!message.is_empty(), "ошибка должна быть описана");
        }
        other => panic!("ожидалась ошибка записи, получено: {other:?}"),
    }
}

#[test]
fn the_state_is_written_before_the_app_closes() {
    let dir = temp_dir("the_state_is_written_before_the_app_closes");
    let path = dir.join("session.json");
    let writer = SessionWriter::new(Some(path.clone()));

    writer.flush(session());

    // Выход из приложения ждёт записи: иначе позиция потерялась бы.
    assert!(path.exists(), "состояние записано до выхода");
    let loaded = load_session(&path).expect("сессия читается");
    assert_eq!(loaded.playlist.items.len(), 2);
    assert_eq!(loaded.eq, session().eq);
}

/// Настройки эквалайзера переживают выход и новый запуск: снимок при выходе
/// пишется целиком, а при старте применяется из сессии.
#[test]
fn the_equalizer_survives_a_restart() {
    let dir = temp_dir("the_equalizer_survives_a_restart");
    let path = dir.join("session.json");
    let state = AppState {
        eq: EqBands {
            enabled: true,
            preamp_db: 1.5,
            bands: [0.0, 0.0, 0.0, 0.0, 6.0, 0.0, -4.0, 0.0, 0.0, 0.0],
        },
        ..AppState::default()
    };

    let writer = SessionWriter::new(Some(path.clone()));
    writer.flush(state.to_session());

    let loaded = load_session(&path).expect("сессия читается");
    let restored = AppState::from_config_with_session(&Config::default(), Some(&loaded));
    assert_eq!(restored.eq, state.eq);
}

#[test]
fn a_writer_without_a_path_does_not_fail() {
    let writer = SessionWriter::new(None);

    writer.submit(session());

    // Каталог конфигурации недоступен: писать некуда, но и падать не на что.
    assert_eq!(writer.poll(), None);
}
