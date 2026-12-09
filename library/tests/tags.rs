//! Чтение тегов: файл с тегами, недоступный файл, неподдерживаемый формат.
//!
//! Тестовый файл собирается на месте: во временный каталог пишется чистый
//! тон в WAV, теги в него записывает `lofty`. Фикстуры крейта `audio` — тон
//! без тегов, читать из них нечего.
//!
//! Пул и пачки проверяются подделкой читателя: она отвечает без диска и
//! помнит, в каких потоках её звали.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use gladplayer_library::playlist::{Playlist, TrackId};
use gladplayer_library::tags::{BATCH_SIZE, LoftyReader, TagBatch, TagError, TagPool, TagReader};

/// Название в теге.
const TITLE: &str = "Заголовок тега";
/// Исполнитель в теге.
const ARTIST: &str = "Исполнитель тега";
/// Альбом в теге.
const ALBUM: &str = "Альбом тега";
/// Частота тона, Гц.
const SAMPLE_RATE: u32 = 8_000;
/// Длительность тона, секунды.
const TONE_SECONDS: u32 = 1;

/// Путь во временном каталоге: тест не оставляет мусора в репозитории.
fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("gladplayer-tags-{}-{name}", std::process::id()))
}

/// Чистый тон в WAV: моно, 16 бит, [`TONE_SECONDS`] секунд.
fn write_tone(path: &Path) {
    let samples = SAMPLE_RATE * TONE_SECONDS;
    let data_len = samples * 2;

    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    bytes.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    // Тишина: тон нужен только ради длительности.
    bytes.resize(bytes.len() + data_len as usize, 0);

    std::fs::write(path, bytes).expect("тон записан");
}

/// Записать теги в файл средствами `lofty`.
fn write_tags(path: &Path) {
    use lofty::config::WriteOptions;
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::{ItemKey, ItemValue, Tag, TagItem, TagType};

    let mut file = lofty::read_from_path(path).expect("файл читается");
    let mut tag = Tag::new(TagType::RiffInfo);
    tag.insert(TagItem::new(
        ItemKey::TrackTitle,
        ItemValue::Text(TITLE.to_string()),
    ));
    tag.insert(TagItem::new(
        ItemKey::TrackArtist,
        ItemValue::Text(ARTIST.to_string()),
    ));
    tag.insert(TagItem::new(
        ItemKey::AlbumTitle,
        ItemValue::Text(ALBUM.to_string()),
    ));
    file.insert_tag(tag);
    file.save_to_path(path, WriteOptions::default())
        .expect("теги записаны");
}

#[test]
fn reads_tags_from_file() {
    let path = temp_path("with-tags.wav");
    write_tone(&path);
    write_tags(&path);

    let info = LoftyReader.read(&path).expect("теги прочитаны");

    assert_eq!(info.title.as_deref(), Some(TITLE));
    assert_eq!(info.artist.as_deref(), Some(ARTIST));
    assert_eq!(info.album.as_deref(), Some(ALBUM));
    assert_eq!(
        info.duration,
        Some(Duration::from_secs(u64::from(TONE_SECONDS)))
    );

    std::fs::remove_file(&path).expect("временный файл удалён");
}

#[test]
fn missing_file_is_an_io_error() {
    let path = temp_path("missing.wav");

    let error = LoftyReader.read(&path).expect_err("файла нет");

    // Файл недоступен — в модели трека это `TrackState::Missing`.
    assert!(matches!(error, TagError::Io(_)), "получено: {error}");
}

#[test]
fn foreign_format_is_unsupported() {
    let path = temp_path("not-audio.txt");
    std::fs::write(&path, "это не аудиофайл".as_bytes()).expect("файл записан");

    let error = LoftyReader.read(&path).expect_err("формат не тот");

    // Формат не поддерживается — в модели трека это `TrackState::Unsupported`.
    assert!(
        matches!(error, TagError::Unsupported(_)),
        "получено: {error}"
    );

    std::fs::remove_file(&path).expect("временный файл удалён");
}

#[test]
fn empty_file_is_unsupported() {
    let path = temp_path("empty.wav");
    std::fs::write(&path, b"").expect("файл записан");

    let error = LoftyReader.read(&path).expect_err("файл пустой");

    assert!(
        matches!(error, TagError::Unsupported(_)),
        "получено: {error}"
    );

    std::fs::remove_file(&path).expect("временный файл удалён");
}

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
    fn read(&self, path: &Path) -> Result<gladplayer_library::tags::TagInfo, TagError> {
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

        Ok(gladplayer_library::tags::TagInfo {
            title: path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned()),
            ..gladplayer_library::tags::TagInfo::default()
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

/// Собрать пачки, пока не наберётся ожидаемое число записей.
///
/// Ждёт с потолком: висящий тест не должен держать прогон.
fn collect_batches(pool: &TagPool, expected: usize, timeout: Duration) -> Vec<TagBatch> {
    let deadline = Instant::now() + timeout;
    let mut batches = Vec::new();
    let mut items = 0;

    while items < expected {
        for batch in pool.batches() {
            items += batch.items.len();
            batches.push(batch);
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

#[test]
fn batch_carries_every_result() {
    let (requests, ids) = make_requests(100, "track");
    let pool = TagPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit(requests);
    let batches = collect_batches(&pool, 100, Duration::from_secs(10));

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
    let pool = TagPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    pool.submit(requests);
    let batches = collect_batches(&pool, 200, Duration::from_secs(10));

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
fn failed_file_does_not_lose_the_rest() {
    let (mut requests, ids) = make_requests(10, "track");
    // Один файл ломается: остальные девять должны прийти как есть.
    requests[3].1 = PathBuf::from("broken-track.mp3");
    let pool = TagPool::new(Arc::new(FakeReader::broken("broken"))).expect("пул собран");

    pool.submit(requests);
    let batches = collect_batches(&pool, 10, Duration::from_secs(10));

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
    let pool = Arc::new(TagPool::new(Arc::new(FakeReader::new())).expect("пул собран"));

    // Канал пуст: разбор пачек возвращается сразу, ждать нечего.
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = {
        let pool = Arc::clone(&pool);
        std::thread::spawn(move || {
            let count = pool.batches().count();
            let _ = tx.send(count);
        })
    };

    let started = Instant::now();
    let count = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("разбор пачек завис на пустом канале");
    assert_eq!(count, 0, "пустой канал отдал пачки");
    assert!(started.elapsed() < Duration::from_secs(5));
    worker.join().expect("поток разбора завершился");
}

#[test]
fn pool_runs_on_two_threads() {
    let reader = Arc::new(FakeReader::with_rendezvous(Duration::from_secs(5)));
    let pool = TagPool::new(Arc::clone(&reader) as Arc<dyn TagReader>).expect("пул собран");
    let (requests, _ids) = make_requests(8, "track");

    pool.submit(requests);
    let batches = collect_batches(&pool, 8, Duration::from_secs(20));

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
    let pool = TagPool::new(Arc::new(FakeReader::new())).expect("пул собран");

    // Пачки не разбираем: канал переполняется, читатели застревают в
    // отправке. Закрытие пула не должно ждать их вечно.
    pool.submit(requests);

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        drop(pool);
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(30))
        .expect("закрытие пула зависло на переполненном канале");
}
