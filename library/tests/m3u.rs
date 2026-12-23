//! Плейлисты M3U: round-trip, относительные пути, вложенные плейлисты и
//! битые строки.
//!
//! Тесты работают на временных файлах: файлы пользователя не трогаются.
//! Каждый тест получает свой каталог, каталог удаляется после теста.

use gladplayer_library::m3u::{M3uEntry, display_title, read, read_report, write};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Счётчик для уникальных имён временных каталогов: тесты идут параллельно.
static COUNTER: AtomicU32 = AtomicU32::new(0);

/// Временный каталог теста: удаляется сам после теста.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// Создать каталог с уникальным именем.
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let serial = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "gladplayer-m3u-{tag}-{}-{nanos}-{serial}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("временный каталог создан");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Запись плейлиста: путь, название и длительность.
fn entry(path: PathBuf, title: Option<&str>, seconds: Option<u64>) -> M3uEntry {
    M3uEntry {
        path,
        title: title.map(str::to_string),
        duration: seconds.map(Duration::from_secs),
    }
}

#[test]
fn round_trip_keeps_paths_and_titles() {
    let dir = TempDir::new("round-trip");
    let nested = dir.path.join("sub");
    fs::create_dir_all(&nested).expect("каталог создан");
    let first = nested.join("first.mp3");
    let second = dir.path.join("second.flac");
    let entries = vec![
        entry(first.clone(), Some("Ваймар - Sultans of Swing"), Some(251)),
        entry(second.clone(), None, None),
    ];

    let playlist = dir.path.join("list.m3u");
    write(&playlist, &entries).expect("плейлист записан");

    let read_back = read(&playlist).expect("плейлист прочитан");
    assert_eq!(read_back.len(), 2);
    assert_eq!(read_back[0].path, first);
    assert_eq!(
        read_back[0].title.as_deref(),
        Some("Ваймар - Sultans of Swing")
    );
    assert_eq!(read_back[0].duration, Some(Duration::from_secs(251)));
    assert_eq!(read_back[1].path, second);
    assert_eq!(read_back[1].title, None);
    assert_eq!(read_back[1].duration, None);
}

#[test]
fn write_uses_expected_format() {
    let dir = TempDir::new("format");
    let playlist_dir = dir.path.join("playlist");
    let outside_dir = dir.path.join("outside");
    fs::create_dir_all(&playlist_dir).expect("каталог создан");
    fs::create_dir_all(&outside_dir).expect("каталог создан");
    let playlist = playlist_dir.join("list.m3u");

    // Путь внутри каталога плейлиста — относительный.
    let entries = vec![entry(
        playlist_dir.join("song.mp3"),
        Some("Артист - Песня"),
        Some(10),
    )];
    write(&playlist, &entries).expect("плейлист записан");

    let bytes = fs::read(&playlist).expect("плейлист прочитан");
    assert!(
        !bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "BOM не пишется: {bytes:?}"
    );
    let text = String::from_utf8(bytes).expect("плейлист в UTF-8");
    assert_eq!(text, "#EXTM3U\n#EXTINF:10,Артист - Песня\nsong.mp3\n");

    // Путь вне каталога плейлиста — абсолютный.
    let outside = outside_dir.join("song.mp3");
    let entries = vec![entry(outside.clone(), Some("Песня"), Some(30))];
    write(&playlist, &entries).expect("плейлист записан");

    let text = fs::read_to_string(&playlist).expect("плейлист прочитан");
    let expected = outside.to_string_lossy().replace('\\', "/");
    assert!(
        text.contains(&expected),
        "путь вне каталога плейлиста — абсолютный: {text}"
    );
    // Запись на месте: путь читается обратно тем же.
    let read_back = read(&playlist).expect("плейлист прочитан");
    assert_eq!(read_back.len(), 1);
    assert_eq!(read_back[0].path, outside);
}

#[test]
fn relative_path_is_read_from_playlist_directory() {
    let dir = TempDir::new("relative");
    let playlist = dir.path.join("list.m3u");
    fs::write(
        &playlist,
        "#EXTM3U\n#EXTINF:120,Артист - Песня\nmusic/track.mp3\n",
    )
    .expect("плейлист записан");

    let entries = read(&playlist).expect("плейлист прочитан");

    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, dir.path.join("music").join("track.mp3"));
    assert_eq!(entries[0].title.as_deref(), Some("Артист - Песня"));
    assert_eq!(entries[0].duration, Some(Duration::from_secs(120)));
}

#[test]
fn broken_lines_are_skipped_and_file_stays_readable() {
    let dir = TempDir::new("broken");
    let playlist = dir.path.join("list.m3u");
    fs::write(
        &playlist,
        "#EXTM3U\n\
         #EXTINF:120,Хороший - Трек\n\
         good.mp3\n\
         #EXTINF:не-число,Битый\n\
         broken.mp3\n\
         bad\u{1}.mp3\n\
         #EXTINF:60,Второй - Трек\n\
         second.mp3\n",
    )
    .expect("плейлист записан");

    // Файл не битый: чтение возвращает записи, а не ошибку.
    let entries = read(&playlist).expect("файл не битый");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].path, dir.path.join("good.mp3"));
    assert_eq!(entries[0].title.as_deref(), Some("Хороший - Трек"));
    assert_eq!(entries[1].path, dir.path.join("broken.mp3"));
    assert_eq!(entries[1].title, None);
    assert_eq!(entries[2].path, dir.path.join("second.mp3"));
    assert_eq!(entries[2].title.as_deref(), Some("Второй - Трек"));

    // Пропущенные строки — в отчёте: приложение напечатает по ним `warn`.
    let report = read_report(&playlist).expect("файл не битый");
    assert_eq!(report.entries.len(), 3);
    assert_eq!(report.broken.len(), 2);
    assert_eq!(report.broken[0].line, 4);
    assert_eq!(report.broken[1].line, 6);
    assert!(report.broken.iter().all(|broken| broken.file == playlist));
}

#[test]
fn nested_playlist_is_expanded_one_level() {
    let dir = TempDir::new("nested");
    let nested = dir.path.join("nested");
    fs::create_dir_all(&nested).expect("каталог создан");
    // Вложенный плейлист: его записи попадают в список верхнего.
    fs::write(
        nested.join("list.m3u"),
        "#EXTM3U\n#EXTINF:200,Песня\nsong.mp3\ndeep.m3u\n",
    )
    .expect("плейлист записан");
    // Плейлист второго уровня: он не разворачивается, но и не теряется.
    fs::write(
        nested.join("deep.m3u"),
        "#EXTM3U\n#EXTINF:50,Глубокая\ndeep-song.mp3\n",
    )
    .expect("плейлист записан");
    let playlist = dir.path.join("list.m3u");
    fs::write(
        &playlist,
        "#EXTM3U\nnested/list.m3u\n#EXTINF:100,Своя\nown.mp3\n",
    )
    .expect("плейлист записан");

    let report = read_report(&playlist).expect("плейлист прочитан");

    assert_eq!(report.entries.len(), 3);
    // Запись из вложенного плейлиста: путь — от его каталога.
    assert_eq!(report.entries[0].path, nested.join("song.mp3"));
    assert_eq!(report.entries[0].title.as_deref(), Some("Песня"));
    // Плейлист второго уровня не разворачивается — один уровень.
    assert_eq!(report.entries[1].path, nested.join("deep.m3u"));
    // Запись верхнего плейлиста — на своём месте.
    assert_eq!(report.entries[2].path, dir.path.join("own.mp3"));
    assert_eq!(report.entries[2].title.as_deref(), Some("Своя"));
}

#[test]
fn display_title_composes_artist_and_title() {
    assert_eq!(
        display_title(Some("Артист"), Some("Песня")).as_deref(),
        Some("Артист - Песня")
    );
    assert_eq!(display_title(None, Some("Песня")).as_deref(), Some("Песня"));
    assert_eq!(
        display_title(Some("Артист"), None).as_deref(),
        Some("Артист")
    );
    assert_eq!(display_title(None, None), None);
}

#[test]
fn write_sanitizes_newlines_and_hash_prefix() {
    let dir = std::env::temp_dir().join(format!("gladplayer-m3u-sanitize-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("list.m3u8");
    let entries = vec![gladplayer_library::m3u::M3uEntry {
        path: dir.join("#01 Intro.mp3"),
        title: Some("Line1\nLine2\r\nLine3".to_owned()),
        duration: Some(std::time::Duration::from_secs(42)),
    }];
    gladplayer_library::m3u::write(&path, &entries).expect("M3U записывается");
    let read_back = gladplayer_library::m3u::read(&path).expect("M3U читается");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(read_back.len(), 1);
    assert_eq!(read_back[0].title.as_deref(), Some("Line1 Line2  Line3"));
    assert_eq!(
        read_back[0].duration,
        Some(std::time::Duration::from_secs(42))
    );
}

#[test]
fn fractional_extinf_and_self_referencing_nested_m3u() {
    let dir = std::env::temp_dir().join(format!("gladplayer-m3u-nested-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("self.m3u");
    std::fs::write(
        &path,
        "#EXTM3U\n#EXTINF:12.5 tvg-id=\"x\",Fractional\ntrack.mp3\nself.m3u\nself.m3u\n",
    )
    .expect("файл пишется");
    let report = gladplayer_library::m3u::read_report(&path).expect("M3U читается");
    let _ = std::fs::remove_dir_all(&dir);

    assert!(report.broken.is_empty());
    assert_eq!(report.entries.len(), 1);
    assert_eq!(report.entries[0].title.as_deref(), Some("Fractional"));
    assert_eq!(
        report.entries[0].duration,
        Some(std::time::Duration::from_millis(12_500))
    );
}
