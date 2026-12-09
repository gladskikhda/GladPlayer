//! Сценарии спеки на стыке приложения и io-пула: теги доливаются в
//! плейлист, недоступный файл помечается, обход каталога возвращает файлы.
//!
//! Сценарии взяты из `docs/05-playlist.md` §3 и спеки вехи M2
//! (`docs/superpowers/specs/2026-12-09-m2-playlist-design.md` §4.2, §5.2).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::AppState;
use gladplayer_library::TrackState;
use gladplayer_library::tags::{TagError, TagInfo, TagReader};

/// Читатель-подделка: «один» читается как есть, «два» — как недоступный.
struct FakeReader;

impl TagReader for FakeReader {
    fn read(&self, path: &Path) -> Result<TagInfo, TagError> {
        if path.file_name().is_some_and(|name| name == "two.mp3") {
            return Err(TagError::Io(format!("{}: файла нет", path.display())));
        }
        Ok(TagInfo {
            title: Some("Название".to_owned()),
            duration: Some(Duration::from_secs(90)),
            ..TagInfo::default()
        })
    }
}

/// Прокрутить насос клиента, пока условие не выполнится.
///
/// Пул работает в фоне: результат приходит не сразу, поэтому тест ждёт его
/// с ограничением по времени.
fn pump_until(
    client: &mut LibraryClient,
    state: &mut AppState,
    done: impl Fn(&AppState) -> bool,
) -> bool {
    for _ in 0..500 {
        client.pump(state);
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

/// Каталог фикстуры с одним аудиофайлом: имя уникально на каждый тест.
fn fixture(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |value| value.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "gladplayer-app-it-{name}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("каталог фикстуры создан");
    std::fs::write(root.join("one.mp3"), b"fixture").expect("файл фикстуры записан");
    root
}

/// Теги из пула доливаются в плейлист, недоступный файл помечается
/// `Missing` (спека вехи §5.2).
#[test]
fn tags_from_the_pool_fill_the_playlist_and_mark_a_missing_file() {
    let mut state = AppState::default();
    let good = state.playlist.push(Path::new("/music/one.mp3"));
    let bad = state.playlist.push(Path::new("/music/two.mp3"));
    let mut client = LibraryClient::with_reader(Arc::new(FakeReader)).expect("пул собран");

    client.submit_tags(vec![
        (good, PathBuf::from("/music/one.mp3")),
        (bad, PathBuf::from("/music/two.mp3")),
    ]);

    assert!(
        pump_until(&mut client, &mut state, |state| {
            state
                .playlist
                .track(good)
                .is_some_and(|track| track.state == TrackState::Ok)
                && state
                    .playlist
                    .track(bad)
                    .is_some_and(|track| track.state == TrackState::Missing)
        }),
        "теги не пришли"
    );

    let track = state.playlist.track(good).expect("трек в списке");
    assert_eq!(track.title, "Название");
    assert_eq!(track.duration, Some(Duration::from_secs(90)));
}

/// Обход каталога идёт в пуле, а найденные файлы попадают в плейлист
/// (спека вехи §4.2: «сам обход каталога — тоже работа io-пула»).
#[test]
fn a_scan_from_the_pool_fills_the_playlist() {
    let dir = fixture("scan");
    let mut state = AppState::default();
    let mut client = LibraryClient::with_reader(Arc::new(FakeReader)).expect("пул собран");

    client.submit_scan(dir.clone());

    assert!(
        pump_until(&mut client, &mut state, |state| !state.playlist.is_empty()),
        "обход не пришёл"
    );
    assert_eq!(state.playlist.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
