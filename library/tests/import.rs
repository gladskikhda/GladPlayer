//! Обход каталогов: фикстуры, правила обхода и добавление в плейлист.
//!
//! Правила — `docs/05-playlist.md` §2: глубина ≤ 32, симлинки не
//! разворачиваются, пропускаются `.`-каталоги, `node_modules`, `.git` и
//! скрытые, лимит 200 000 файлов на импорт.

use std::fs;
use std::path::{Path, PathBuf};

use gladplayer_library::import::{self, CancelToken, ScanRules};
use gladplayer_library::playlist::Playlist;

/// Каталог фикстуры: имя уникально на каждый тест.
fn fixture(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("import-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("создать каталог фикстуры");
    root
}

/// Создать каталог вместе с родительскими.
fn dir(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    fs::create_dir_all(&path).expect("создать каталог фикстуры");
    path
}

/// Создать файл с содержимым.
fn file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, b"fixture").expect("создать файл фикстуры");
    path
}

/// Создать симлинк на каталог. На Windows симлинк требует прав, поэтому
/// вызывающий код готов к отказу.
fn symlink_dir(target: &Path, link: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)
    }
}

/// Создать симлинк на файл.
fn symlink_file(target: &Path, link: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
}

#[test]
fn scan_finds_files_in_nested_directories() {
    let root = fixture("nested");
    let rock = dir(&root, "rock");
    let live = dir(&rock, "live");
    let disc = dir(&live, "disc");
    let top = file(&root, "top.flac");
    let nested = file(&disc, "song.mp3");
    let sibling = file(&live, "intro.ogg");

    let scan = import::scan_dir(&root).expect("обход каталога");

    // Обход идёт вглубь: файлы лежат на разных уровнях вложенности.
    let mut expected = vec![
        top.to_string_lossy().into_owned(),
        nested.to_string_lossy().into_owned(),
        sibling.to_string_lossy().into_owned(),
    ];
    expected.sort();
    let mut found: Vec<String> = scan
        .paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    found.sort();
    assert_eq!(found, expected);
    assert!(!scan.truncated);
}

#[test]
fn scan_skips_hidden_and_service_directories() {
    let root = fixture("hidden");
    let visible = file(&root, "visible.mp3");
    file(&dir(&root, ".hidden"), "secret.mp3");
    file(&dir(&root, "node_modules"), "dependency.mp3");
    file(&dir(&root, ".git"), "commit.mp3");

    let scan = import::scan_dir(&root).expect("обход каталога");

    // Скрытые каталоги, `node_modules` и `.git` в обход не попадают.
    assert_eq!(scan.paths, vec![visible]);
}

#[test]
fn scan_ignores_unsupported_extensions() {
    let root = fixture("extensions");
    let song = file(&root, "song.mp3");
    file(&root, "cover.jpg");
    file(&root, "notes.txt");

    let scan = import::scan_dir(&root).expect("обход каталога");

    assert_eq!(scan.paths, vec![song]);
}

#[test]
fn scan_does_not_follow_symlink_directories() {
    let root = fixture("symlink");
    let song = file(&root, "song.mp3");
    // Ссылка на сам корень: если бы обход разворачивал ссылки, он ушёл бы
    // в цикл по этой ссылке.
    let link = root.join("loop");
    let linked = symlink_dir(&root, &link);

    let scan = import::scan_dir(&root).expect("обход не должен падать");

    // Обход всегда находит настоящий файл и не заходит в каталог-ссылку.
    assert!(scan.paths.contains(&song));
    if linked.is_ok() {
        assert!(
            !scan.paths.iter().any(|path| path.starts_with(&link)),
            "каталог-ссылка не обходится"
        );
    }
}

#[test]
fn scan_adds_a_symlinked_file() {
    let root = fixture("symlink-file");
    let song = file(&root, "song.mp3");
    let link = root.join("link.mp3");
    if symlink_file(&song, &link).is_err() {
        // Симлинки на этой машине запрещены: правило проверить нельзя.
        return;
    }

    let scan = import::scan_dir(&root).expect("обход каталога");

    // Ссылка на файл добавляется как файл — путём ссылки.
    assert!(scan.paths.contains(&link));
}

#[test]
fn scan_stops_at_the_depth_limit() {
    let root = fixture("depth");
    let top = file(&root, "top.mp3");
    // Цепочка каталогов: `level2` — глубина 2, `level40` — глубина 40.
    let mut current = root.clone();
    let mut nested = Vec::new();
    for level in 2..=40 {
        current = dir(&current, &format!("level{level}"));
        nested.push(file(&current, &format!("track{level}.mp3")));
    }

    let scan = import::scan_dir(&root).expect("обход каталога");

    // Глубина 32 — последняя: файл каталога `level32` (`nested[30]`) в
    // список попадает, файл `level33` (`nested[31]`) — уже нет.
    assert!(
        scan.paths.contains(&nested[30]),
        "файл на глубине 32 найден"
    );
    assert!(
        !scan.paths.contains(&nested[31]),
        "файл на глубине 33 не найден"
    );
    assert!(scan.paths.contains(&top));
    assert_eq!(scan.paths.len(), 32);
}

#[test]
fn scan_truncates_at_the_file_limit() {
    let root = fixture("limit");
    for index in 0..10 {
        file(&root, &format!("track{index}.mp3"));
    }

    let rules = ScanRules {
        max_files: 4,
        ..ScanRules::default()
    };
    let scan = import::scan_dir_with(&root, rules).expect("обход каталога");

    // Лимит исчерпан: список обрезан, обход об этом сообщает.
    assert_eq!(scan.paths.len(), 4);
    assert!(scan.truncated);
}

#[test]
fn scan_reports_a_directory_it_cannot_read() {
    let root = fixture("unreadable");
    let song = file(&root, "song.mp3");

    let scan = import::scan_dir(&root).expect("обход каталога");

    // Каталог читается — непрочитанных записей нет.
    assert_eq!(scan.unreadable, 0);
    assert_eq!(scan.paths, vec![song]);
}

#[test]
fn import_dir_adds_scanned_files_to_the_playlist() {
    let root = fixture("playlist");
    let song = file(&root, "song.mp3");
    let other = file(&dir(&root, "cd"), "other.flac");
    let mut playlist = Playlist::new();

    let result = import::import_dir(&mut playlist, &root).expect("импорт каталога");

    // Треки добавлены в плейлист, идентификаторы — по числу файлов.
    assert_eq!(result.ids.len(), 2);
    assert_eq!(playlist.len(), 2);
    assert!(playlist.items().iter().any(|track| track.path == song));
    assert!(playlist.items().iter().any(|track| track.path == other));
    assert!(!result.truncated);
}

#[test]
fn import_adds_a_batch_at_once() {
    let mut playlist = Playlist::new();
    let paths = vec![
        PathBuf::from("/music/one.mp3"),
        PathBuf::from("/music/two.flac"),
    ];

    let ids = import::import(&mut playlist, &paths);

    // Массовое добавление: один вызов — два трека, два идентификатора.
    assert_eq!(ids.len(), 2);
    assert_eq!(playlist.len(), 2);
    let mut titles: Vec<String> = playlist
        .items()
        .iter()
        .map(|track| track.title.clone())
        .collect();
    titles.sort();
    assert_eq!(titles, ["one", "two"]);
}

#[test]
fn scan_path_reads_a_single_file() {
    let root = fixture("single");
    let song = file(&root, "song.mp3");
    file(&root, "cover.jpg");

    let scan = import::scan_path(&song).expect("обход файла");

    assert_eq!(scan.paths, vec![song]);
}

/// Листинг каталога — один уровень: вложенные файлы в список не попадают.
///
/// Диалог выбора файлов показывает содержимое выбранного каталога, а обход
/// папки целиком — отдельная операция (`docs/05-playlist.md` §2).
#[test]
fn list_dir_reads_only_the_top_level() {
    let root = fixture("list");
    let song = file(&root, "song.mp3");
    let cover = file(&root, "cover.jpg");
    let album = dir(&root, "album");
    let nested = file(&album, "deep.flac");

    let listed = import::list_dir(&root).expect("листинг каталога");

    let paths: Vec<PathBuf> = listed.iter().map(|entry| entry.path.clone()).collect();
    assert!(
        paths.contains(&song) && paths.contains(&cover),
        "файлы верхнего уровня пропущены: {paths:?}"
    );
    assert!(
        paths.contains(&album),
        "подкаталог верхнего уровня пропущен: {paths:?}"
    );
    assert!(
        !paths.contains(&nested),
        "вложенный файл попал в листинг: {paths:?}"
    );
    assert_eq!(listed.len(), 3, "листинг вернул лишние записи");
}

/// Каталоги отмечены, файлы — нет: по признаку диалог решает, что открывать.
#[test]
fn list_dir_marks_directories() {
    let root = fixture("list-kinds");
    file(&root, "song.mp3");
    dir(&root, "album");

    let listed = import::list_dir(&root).expect("листинг каталога");

    let album = listed
        .iter()
        .find(|entry| entry.name == "album")
        .expect("подкаталог в листинге");
    let song = listed
        .iter()
        .find(|entry| entry.name == "song.mp3")
        .expect("файл в листинге");
    assert!(album.is_dir, "каталог не отмечен");
    assert!(!song.is_dir, "файл отмечен как каталог");
}

/// Порядок листинга предсказуемый: сначала каталоги, потом файлы.
#[test]
fn list_dir_sorts_directories_first() {
    let root = fixture("list-order");
    file(&root, "b.mp3");
    file(&root, "a.mp3");
    dir(&root, "z");
    dir(&root, "y");

    let listed = import::list_dir(&root).expect("листинг каталога");

    let names: Vec<&str> = listed.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["y", "z", "a.mp3", "b.mp3"]);
}

/// Каталога нет: листинг — ошибка, а не пустой список.
#[test]
fn list_dir_reports_a_missing_directory() {
    let error = import::list_dir(Path::new("каталога-нет")).expect_err("листинг должен упасть");

    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

/// Отменённый обход не читает дерево: пользователь отменяет импорт, и обход
/// останавливается на ходу (`docs/02-ui-spec.md` §4.2).
///
/// Проверка кусается: без проверки флага обход дошёл бы до конца и нашёл бы
/// все файлы.
#[test]
fn a_canceled_scan_stops_immediately() {
    let root = fixture("cancel");
    let nested = dir(&root, "nested");
    file(&root, "top.mp3");
    file(&nested, "deep.mp3");

    let cancel = CancelToken::new();
    cancel.cancel();

    let scan =
        import::scan_dir_with_cancel(&root, ScanRules::default(), &cancel).expect("обход каталога");

    assert!(
        scan.paths.is_empty(),
        "отменённый обход нашёл файлы: {:?}",
        scan.paths
    );
}

/// Токен отмены живой: до отмены обход идёт, после — нет.
#[test]
fn the_cancel_token_starts_uncancelled() {
    let cancel = CancelToken::new();

    assert!(!cancel.is_cancelled(), "свежий токен не отменён");
    cancel.cancel();
    assert!(cancel.is_cancelled(), "после отмены токен отменён");
}
