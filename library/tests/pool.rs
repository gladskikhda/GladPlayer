//! io-пул библиотеки: пачки тегов, обход каталога и чтение M3U.
//!
//! Три операции обслуживает один пул и один канал: сообщение пула —
//! `LibraryEvent`. Приложение разбирает канал через `try_iter` в цикле кадра,
//! поэтому разбор не должен блокировать (INV-4).
//!
//! Пул проверяется подделкой читателя: она отвечает без диска и помнит, в
//! каких потоках её звали. Обход каталога и чтение M3U проверяются на
//! настоящих файлах во временном каталоге.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use gladplayer_library::CancelToken;
use gladplayer_library::playlist::{Playlist, TrackId};
use gladplayer_library::pool::{BATCH_SIZE, LibraryEvent, LibraryPool, PoolError};
use gladplayer_library::tags::{TagBatch, TagError, TagInfo, TagReader};

/// Читатель-подделка: отвечает без диска и помнит, в каких потоках звали.
struct FakeReader {
    /// Потоки, в которых звали читателя.
    threads: Mutex<HashSet<ThreadId>>,
    /// Размеры пула, в которых звали читателя.
    pool_sizes: Mutex<Vec<usize>>,
    /// Признак в пути: такой файл читается с ошибкой.
    broken: Option<&'static str>,
    /// Сколько ждать второго потока, прежде чем читать дальше.
    rendezvous: Option<Duration>,
    /// Условная переменная: будит ждущего, когда пришёл второй поток.
    arrived: Condvar,
}

impl FakeReader {
    /// Читатель, отвечающий успехом на любой файл.
    fn new() -> Self {
        Self {
            threads: Mutex::new(HashSet::new()),
            pool_sizes: Mutex::new(Vec::new()),
            broken: None,
            rendezvous: None,
            arrived: Condvar::new(),
        }
    }

    /// Читатель, отвечающий ошибкой на файлы с признаком в пути.
    fn broken(marker: &'static str) -> Self {
        Self {
            broken: Some(marker),
            ..Self::new()
        }
    }

    /// Читатель, ждущий второго потока: так проверка «пул на два потока» не
    /// зависит от того, как разложились задачи.
    fn with_rendezvous(wait: Duration) -> Self {
        Self {
            rendezvous: Some(wait),
            ..Self::new()
        }
    }

    /// Потоки, в которых звали читателя.
    fn threads(&self) -> Vec<ThreadId> {
        let threads = self
            .threads
            .lock()
            .expect("инвариант: счётчик потоков не падал");
        threads.iter().copied().collect()
    }

    /// Размеры пула, в которых звали читателя.
    fn pool_sizes(&self) -> Vec<usize> {
        let sizes = self
            .pool_sizes
            .lock()
            .expect("инвариант: счётчик пула не падал");
        sizes.clone()
    }
}

impl TagReader for FakeReader {
    fn read(&self, path: &Path) -> Result<TagInfo, TagError> {
        {
            let mut threads = self
                .threads
                .lock()
                .expect("инвариант: счётчик потоков не падал");
            threads.insert(std::thread::current().id());
        }
        {
            let mut sizes = self
                .pool_sizes
                .lock()
                .expect("инвариант: счётчик пула не падал");
            sizes.push(rayon::current_num_threads());
        }

        if let Some(wait) = self.rendezvous {
            // Ждём, пока позовут со второго потока: иначе проверка «пул на два
            // потока» зависела бы от того, как разложились задачи.
            let deadline = Instant::now() + wait;
            let mut threads = self
                .threads
                .lock()
                .expect("инвариант: счётчик потоков не падал");
            while threads.len() < 2 {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                let (guard, _timeout) = self
                    .arrived
                    .wait_timeout(threads, left)
                    .expect("инвариант: счётчик потоков не падал");
                threads = guard;
            }
            drop(threads);
            self.arrived.notify_all();
        }

        if let Some(marker) = self.broken
            && path.to_string_lossy().contains(marker)
        {
            return Err(TagError::Io(format!("{}: файл недоступен", path.display())));
        }

        Ok(TagInfo {
            title: path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned()),
            ..TagInfo::default()
        })
    }
}

/// Запросы для пула: пути и идентификаторы треков.
fn make_requests(count: usize, prefix: &str) -> (Vec<(TrackId, PathBuf)>, Vec<TrackId>) {
    let paths: Vec<PathBuf> = (0..count)
        .map(|index| PathBuf::from(format!("{prefix}-{index}.mp3")))
        .collect();
    let mut playlist = Playlist::new();
    let ids = playlist.extend(&paths);
    let requests = ids
        .iter()
        .copied()
        .zip(paths.iter().cloned())
        .collect::<Vec<_>>();
    (requests, ids)
}

/// Собрать пачки тегов, пока не наберётся ожидаемое число записей.
///
/// Ждёт с потолком: висящий тест не должен держать прогон.
fn collect_tags(pool: &LibraryPool, expected: usize, timeout: Duration) -> Vec<TagBatch> {
    let deadline = Instant::now() + timeout;
    let mut batches = Vec::new();
    let mut items = 0;

    while items < expected {
        for event in pool.events() {
            if let LibraryEvent::Tags(batch) = event {
                items += batch.items.len();
                batches.push(batch);
            }
        }
        if items >= expected {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "пачки не собрались за {timeout:?}: получено {items} из {expected}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }

    batches
}

/// Дождаться одного сообщения пула.
///
/// Ждёт с потолком: висящий тест не должен держать прогон.
fn wait_event(pool: &LibraryPool, timeout: Duration) -> LibraryEvent {
    let deadline = Instant::now() + timeout;

    loop {
        if let Some(event) = pool.events().next() {
            return event;
        }
        assert!(
            Instant::now() < deadline,
            "сообщение пула не пришло за {timeout:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Каталог фикстуры: имя уникально на каждый тест.
fn fixture(name: &str) -> PathBuf {
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pool-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("создать каталог фикстуры");
    root
}

#[test]
fn batch_carries_every_result() {
    let (requests, ids) = make_requests(100, "track");
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_tags(requests);
    let batches = collect_tags(&pool, 100, Duration::from_secs(10));

    let mut got: Vec<TrackId> = batches
        .iter()
        .flat_map(|batch| batch.items.iter().map(|(id, _)| *id))
        .collect();
    let mut expected = ids;
    got.sort();
    expected.sort();
    assert_eq!(got, expected, "пачки потеряли результаты");
}

#[test]
fn batch_holds_at_most_64_records() {
    let (requests, _ids) = make_requests(200, "track");
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_tags(requests);
    let batches = collect_tags(&pool, 200, Duration::from_secs(10));

    for batch in &batches {
        assert!(
            batch.items.len() <= BATCH_SIZE,
            "пачка из {} записей больше лимита {BATCH_SIZE}",
            batch.items.len()
        );
    }
    assert!(
        batches.iter().any(|batch| batch.items.len() == BATCH_SIZE),
        "пачки по {BATCH_SIZE} записей не набрались"
    );
    let total: usize = batches.iter().map(|batch| batch.items.len()).sum();
    assert_eq!(total, 200, "пачки потеряли записи");
}

#[test]
fn one_events_call_drains_every_batch() {
    // 200 записей — четыре пачки: три полные по 64 записи и хвост.
    let records: usize = 200;
    let expected_batches = records.div_ceil(BATCH_SIZE);
    let (requests, _ids) = make_requests(records, "track");
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_tags(requests);

    // Ждём, пока пачки накопятся в канале: `len` ничего не забирает, в отличие
    // от `events()`.
    let deadline = Instant::now() + Duration::from_secs(10);
    while pool.receiver().len() < expected_batches {
        assert!(
            Instant::now() < deadline,
            "пачки не накопились за 10 с: в канале {} из {expected_batches}",
            pool.receiver().len()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let queued = pool.receiver().len();
    assert!(
        queued >= expected_batches,
        "накопилось меньше пачек, чем ждали: {queued} из {expected_batches}"
    );

    // Один вызов `events()` забирает всё накопленное (спека §5.4): пачки,
    // лежащие в канале, разбираются за один проход.
    let events: Vec<LibraryEvent> = pool.events().collect();
    assert_eq!(
        events.len(),
        queued,
        "один вызов events() забрал не всё накопленное"
    );

    let total: usize = events
        .iter()
        .filter_map(|event| match event {
            LibraryEvent::Tags(batch) => Some(batch.items.len()),
            _ => None,
        })
        .sum();
    assert_eq!(total, records, "пачки потеряли записи");
}

#[test]
fn failed_file_does_not_lose_the_rest() {
    let (mut requests, ids) = make_requests(10, "track");
    // Один файл ломается: остальные девять должны прийти как есть.
    requests[3].1 = PathBuf::from("broken-track.mp3");
    let pool = LibraryPool::new(Arc::new(FakeReader::broken("broken"))).expect("пул собран");

    pool.submit_tags(requests);
    let batches = collect_tags(&pool, 10, Duration::from_secs(10));

    let mut errors = Vec::new();
    let mut oks = 0;
    for batch in &batches {
        for (id, result) in &batch.items {
            match result {
                Ok(_) => oks += 1,
                Err(error) => errors.push((*id, error.clone())),
            }
        }
    }
    assert_eq!(oks, 9, "ошибка одного файла унесла остальные");
    assert_eq!(errors.len(), 1, "ошибка потерялась или продублировалась");
    assert_eq!(errors[0].0, ids[3], "ошибка пришла не тому треку");
    assert!(
        matches!(errors[0].1, TagError::Io(_)),
        "получено: {}",
        errors[0].1
    );
}

#[test]
fn try_iter_does_not_block() {
    let pool = Arc::new(LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран"));

    // Канал пуст: разбор сообщений возвращается сразу, ждать нечего.
    let (tx, rx) = std::sync::mpsc::channel();
    let started = Instant::now();
    let worker = {
        let pool = Arc::clone(&pool);
        std::thread::spawn(move || {
            let count = pool.events().count();
            let _ = tx.send(count);
        })
    };

    let count = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("разбор сообщений завис на пустом канале");
    let elapsed = started.elapsed();

    assert_eq!(count, 0, "пустой канал отдал сообщения");
    // Замер сделан до запуска потока, граница — заметно меньше таймаута
    // ожидания: разбор пустого канала не ждёт (INV-4).
    assert!(
        elapsed < Duration::from_secs(1),
        "разбор пустого канала занял {elapsed:?}"
    );
    worker.join().expect("поток разбора завершился");
}

#[test]
fn pool_runs_on_two_threads() {
    let reader = Arc::new(FakeReader::with_rendezvous(Duration::from_secs(5)));
    let pool = LibraryPool::new(Arc::clone(&reader) as Arc<dyn TagReader>).expect("пул собран");
    let (requests, _ids) = make_requests(8, "track");

    pool.submit_tags(requests);
    let batches = collect_tags(&pool, 8, Duration::from_secs(20));

    let total: usize = batches.iter().map(|batch| batch.items.len()).sum();
    assert_eq!(total, 8, "часть треков не прочитана");

    let threads = reader.threads();
    assert!(
        threads.len() >= 2,
        "читателя звали только из одного потока: {threads:?}"
    );
    assert!(
        threads.len() <= 2,
        "читателя звали из лишних потоков: {threads:?}"
    );
    for size in reader.pool_sizes() {
        assert_eq!(size, 2, "пул должен быть на два потока");
    }
}

#[test]
fn pool_closes_with_full_channel() {
    let (requests, _ids) = make_requests(2000, "track");
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    // Пачки не разбираем: канал переполняется, читатели застревают в
    // отправке. Закрытие пула не должно ждать их вечно.
    pool.submit_tags(requests);

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        drop(pool);
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(30))
        .expect("закрытие пула зависло на переполненном канале");
}

#[test]
fn scan_from_pool_reports_found_paths() {
    let root = fixture("scan");
    let song = root.join("song.mp3");
    std::fs::write(&song, b"fixture").expect("создать файл фикстуры");
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_scan(vec![root.clone()], CancelToken::new());

    match wait_event(&pool, Duration::from_secs(10)) {
        LibraryEvent::Scan(Ok(scan)) => {
            assert_eq!(scan.paths, vec![song], "обход потерял файл");
            assert!(!scan.truncated, "обход не должен обрезаться");
        }
        other => panic!("ожидался результат обхода: {other:?}"),
    }
}

/// Брошенный файл — тоже путь для обхода: он добавляется как есть.
///
/// Так работают файлы, брошенные в окно плейлиста: путь разбирается в пуле,
/// а не в UI-потоке (INV-4).
#[test]
fn scan_of_a_dropped_file_reports_the_file() {
    let root = fixture("dropped");
    let song = root.join("song.mp3");
    std::fs::write(&song, b"fixture").expect("создать файл фикстуры");
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_scan(vec![song.clone()], CancelToken::new());

    match wait_event(&pool, Duration::from_secs(10)) {
        LibraryEvent::Scan(Ok(scan)) => {
            assert_eq!(scan.paths, vec![song], "брошенный файл потерян");
        }
        other => panic!("ожидался результат обхода брошенного файла: {other:?}"),
    }
}

/// Брошенная папка обходится целиком: файлы из вложенных каталогов тоже.
#[test]
fn scan_of_a_dropped_directory_walks_it_recursively() {
    let root = fixture("dropped-dir");
    let album = root.join("album");
    std::fs::create_dir_all(&album).expect("создать каталог фикстуры");
    let song = album.join("song.mp3");
    std::fs::write(&song, b"fixture").expect("создать файл фикстуры");
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_scan(vec![root.clone()], CancelToken::new());

    match wait_event(&pool, Duration::from_secs(10)) {
        LibraryEvent::Scan(Ok(scan)) => {
            assert_eq!(scan.paths, vec![song], "вложенный файл не найден");
        }
        other => panic!("ожидался результат обхода брошенной папки: {other:?}"),
    }
}

#[test]
fn scan_of_missing_directory_is_an_io_error() {
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_scan(vec![PathBuf::from("каталога-нет")], CancelToken::new());

    match wait_event(&pool, Duration::from_secs(10)) {
        LibraryEvent::Scan(Err(PoolError::Io(_))) => {}
        other => panic!("ожидалась ошибка обхода: {other:?}"),
    }
}

/// Листинг каталога — один уровень: вложенные файлы в список не попадают.
#[test]
fn list_from_pool_reports_the_top_level_only() {
    let root = fixture("list");
    let song = root.join("song.mp3");
    std::fs::write(&song, b"fixture").expect("создать файл фикстуры");
    let album = root.join("album");
    std::fs::create_dir_all(&album).expect("создать каталог фикстуры");
    let nested = album.join("deep.mp3");
    std::fs::write(&nested, b"fixture").expect("создать файл фикстуры");
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_list(root.clone());

    match wait_event(&pool, Duration::from_secs(10)) {
        LibraryEvent::List(Ok(entries)) => {
            let paths: Vec<PathBuf> = entries.iter().map(|entry| entry.path.clone()).collect();
            assert!(paths.contains(&song), "файл верхнего уровня пропущен");
            assert!(paths.contains(&album), "подкаталог пропущен");
            assert!(
                !paths.contains(&nested),
                "вложенный файл попал в листинг: {paths:?}"
            );
            let album_entry = entries
                .iter()
                .find(|entry| entry.path == album)
                .expect("подкаталог в листинге");
            assert!(album_entry.is_dir, "каталог не отмечен");
        }
        other => panic!("ожидался результат листинга: {other:?}"),
    }
}

/// Каталога нет: листинг — ошибка ввода-вывода, а не пустой список.
#[test]
fn list_of_missing_directory_is_an_io_error() {
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_list(PathBuf::from("каталога-нет"));

    match wait_event(&pool, Duration::from_secs(10)) {
        LibraryEvent::List(Err(PoolError::Io(_))) => {}
        other => panic!("ожидалась ошибка листинга: {other:?}"),
    }
}

#[test]
fn m3u_from_pool_reports_entries() {
    let root = fixture("m3u");
    let list = root.join("list.m3u");
    std::fs::write(&list, "#EXTM3U\n#EXTINF:10,Песня\nsong.mp3\n").expect("плейлист записан");
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_m3u(list);

    match wait_event(&pool, Duration::from_secs(10)) {
        LibraryEvent::M3u(Ok(report)) => {
            assert_eq!(report.entries.len(), 1, "плейлист прочитан не полностью");
            assert_eq!(report.entries[0].path, root.join("song.mp3"));
            assert_eq!(report.entries[0].title.as_deref(), Some("Песня"));
            assert_eq!(report.entries[0].duration, Some(Duration::from_secs(10)));
            assert!(report.broken.is_empty(), "битых строк быть не должно");
        }
        other => panic!("ожидался результат чтения плейлиста: {other:?}"),
    }
}

#[test]
fn missing_m3u_is_an_io_error() {
    let pool = LibraryPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit_m3u(PathBuf::from("плейлиста-нет.m3u"));

    match wait_event(&pool, Duration::from_secs(10)) {
        LibraryEvent::M3u(Err(PoolError::Io(_))) => {}
        other => panic!("ожидалась ошибка чтения плейлиста: {other:?}"),
    }
}
