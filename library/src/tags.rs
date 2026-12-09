//! Чтение тегов аудиофайлов.
//!
//! Парсер — `lofty` за трейтом `TagReader`: точка расширения из
//! `docs/03-architecture.md` §8. Чтение идёт в io-пуле (задача 9),
//! результаты приходят пачками: аудио-движок о библиотеке не знает.
//!
//! Пока тег не прочитан, у трека `duration = None`, а состояние файла —
//! `Unknown`. Ошибка чтения переводит трек в `Missing` (файл недоступен)
//! или `Unsupported` (формат не поддерживается) — спека §5.2.
//!
//! Пул чтения — [`TagPool`]: rayon на два потока и канал пачек. Приложение
//! разбирает пачки через `try_iter` в цикле кадра: UI-поток не ждёт диск и
//! не декодирует (INV-4, решение D4 спеки).

use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use lofty::file::{AudioFile, TaggedFile, TaggedFileExt};
use lofty::tag::{Accessor, Tag};
use rayon::{ThreadPool, ThreadPoolBuilder};

use crate::playlist::TrackId;

/// Что удалось прочитать из файла.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TagInfo {
    /// Название трека.
    pub title: Option<String>,
    /// Исполнитель.
    pub artist: Option<String>,
    /// Альбом.
    pub album: Option<String>,
    /// Длительность аудио.
    ///
    /// Берётся из свойств файла, а не из тега: тег длительность содержит не
    /// всегда, а поток аудио знает её всегда. Пусто — длительность неизвестна,
    /// приложение восстановит её при первом воспроизведении (спека §5.3).
    pub duration: Option<Duration>,
}

/// Ошибка чтения тегов.
///
/// `Io` — файл недоступен: нет файла, нет прав, каталог вместо файла; в
/// модели трека это `TrackState::Missing`. `Unsupported` — формат файла не
/// поддерживается; в модели трека это `TrackState::Unsupported`.
#[derive(Clone, Debug, thiserror::Error)]
pub enum TagError {
    /// Файл недоступен.
    #[error("файл недоступен: {0}")]
    Io(String),
    /// Формат файла не поддерживается.
    #[error("формат не поддерживается: {0}")]
    Unsupported(String),
}

/// Источник тегов — трейт, чтобы парсер можно было заменить.
pub trait TagReader: Send + Sync {
    /// Прочитать теги файла.
    ///
    /// Файла нет или он недоступен — [`TagError::Io`], формат не тот —
    /// [`TagError::Unsupported`].
    fn read(&self, path: &Path) -> Result<TagInfo, TagError>;
}

/// Реализация на `lofty`.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoftyReader;

impl TagReader for LoftyReader {
    fn read(&self, path: &Path) -> Result<TagInfo, TagError> {
        // Файл недоступен — это отдельное состояние трека (`Missing`), а не
        // «формат не тот»: проверка идёт до `lofty`, у которого свой набор
        // ошибок.
        let metadata = std::fs::metadata(path)
            .map_err(|error| TagError::Io(format!("{}: {error}", path.display())))?;
        if !metadata.is_file() {
            return Err(TagError::Io(format!("{}: это не файл", path.display())));
        }
        // Пустой файл формата не имеет: `lofty` на нём падает с ошибкой
        // чтения, а файл доступен — значит, это `Unsupported`, не `Missing`.
        if metadata.len() == 0 {
            return Err(TagError::Unsupported(format!(
                "{}: пустой файл",
                path.display()
            )));
        }

        let tagged = lofty::read_from_path(path).map_err(|error| map_error(path, error))?;
        let tags = tags_in_order(&tagged);

        Ok(TagInfo {
            title: pick(&tags, Tag::title),
            artist: pick(&tags, Tag::artist),
            album: pick(&tags, Tag::album),
            duration: duration_of(&tagged),
        })
    }
}

/// Теги файла: сначала основной, потом остальные.
///
/// Значение поля берётся из первого тега, где оно есть. Порядок важен: у mp3
/// основной тег — ID3v2, а у wav основной тип — ID3v2, тогда как лежит
/// RIFF INFO.
fn tags_in_order(file: &TaggedFile) -> Vec<&Tag> {
    let mut tags: Vec<&Tag> = file.tags().iter().collect();
    if let Some(primary) = file.primary_tag()
        && let Some(position) = tags.iter().position(|tag| std::ptr::eq(*tag, primary))
    {
        let primary = tags.remove(position);
        tags.insert(0, primary);
    }
    tags
}

/// Первое непустое значение поля среди тегов.
fn pick<'a>(tags: &[&'a Tag], get: fn(&'a Tag) -> Option<Cow<'a, str>>) -> Option<String> {
    tags.iter()
        .copied()
        .find_map(|tag| get(tag).map(|value| value.into_owned()))
}

/// Длительность из свойств файла.
fn duration_of(file: &TaggedFile) -> Option<Duration> {
    let duration = file.properties().duration();
    (duration > Duration::ZERO).then_some(duration)
}

/// Ошибка `lofty` — ошибка библиотеки.
///
/// Файл недоступен — [`TagError::Io`], всё остальное (неизвестный формат,
/// битый файл) — [`TagError::Unsupported`]: в обоих случаях пользователь
/// видит «нет файла», но состояния трека разные (спека §5.2).
fn map_error(path: &Path, error: lofty::error::LoftyError) -> TagError {
    use lofty::error::ErrorKind;

    let text = error.to_string();
    match error.kind() {
        ErrorKind::Io(error) => TagError::Io(format!("{}: {error}", path.display())),
        ErrorKind::UnknownFormat => {
            TagError::Unsupported(format!("{}: неизвестный формат", path.display()))
        }
        _ => TagError::Unsupported(format!("{}: {text}", path.display())),
    }
}

/// Максимум записей в одной пачке.
///
/// Пачка — единица обмена между пулом и приложением: ограничение держит
/// порцию, которую приложение разбирает за кадр (спека §5.4).
pub const BATCH_SIZE: usize = 64;

/// Ёмкость канала пачек: 16 пачек по 64 записи — до 1024 треков в ожидании.
///
/// Канал ограничен намеренно: без ограничения пачки копились бы без счёта и
/// съедали память на большой библиотеке. Переполнение останавливает читателей
/// (backpressure), а не приложение: UI-поток только разбирает готовое и
/// никогда не ждёт диск (INV-4).
const CHANNEL_CAPACITY: usize = 16;

/// Потоков в io-пуле: два (`docs/03-architecture.md` §2).
const POOL_THREADS: usize = 2;

/// Пачка результатов чтения тегов.
///
/// Сообщение канала библиотеки: аудио-движок о библиотеке не знает
/// (`docs/03-architecture.md` §2, решение D4 спеки). Ошибка одного файла едет
/// в пачке рядом с успешными записями — остальные треки не теряются.
#[derive(Clone, Debug)]
pub struct TagBatch {
    /// Результаты чтения тегов: трек и то, что прочитано (или ошибка).
    pub items: Vec<(TrackId, Result<TagInfo, TagError>)>,
}

/// Ошибка сборки пула чтения тегов.
#[derive(Clone, Debug, thiserror::Error)]
pub enum TagPoolError {
    /// Пул не собрался: система не дала создать потоки.
    #[error("пул чтения тегов не собрался: {0}")]
    Build(String),
}

/// Накопитель пачек: готовые записи и число задач в работе.
#[derive(Debug, Default)]
struct Pending {
    /// Записи, накопленные, но ещё не отправленные.
    items: Vec<(TrackId, Result<TagInfo, TagError>)>,
    /// Сколько задач чтения ещё в работе.
    tasks: usize,
}

/// Пул чтения тегов: rayon на два потока и канал пачек.
///
/// Пул владеет `Sender<TagBatch>` и ограниченным каналом; приложение держит
/// `Arc<TagPool>` и разбирает пачки через `try_iter` в цикле кадра —
/// блокировки в UI-потоке нет (INV-4, решение D4 спеки).
///
/// Сам пул только ставит работу в очередь: чтение файлов идёт внутри rayon,
/// в потоке вызова диск не читается.
pub struct TagPool {
    /// Приёмник пачек: приложение разбирает их через `try_iter`.
    ///
    /// Объявлен раньше пула: при закрытии пула приёмник уходит раньше, и
    /// читатель, застрявший в отправке, сразу получает ошибку и освобождает
    /// поток.
    receiver: Receiver<TagBatch>,
    /// Отправитель пачек: копии уходят в задачи пула.
    sender: Sender<TagBatch>,
    /// Пул rayon на два потока.
    pool: Arc<ThreadPool>,
    /// Читатель тегов: точка расширения, в тестах — подделка.
    reader: Arc<dyn TagReader>,
    /// Накопитель пачек: общий для задач пула.
    pending: Arc<Mutex<Pending>>,
}

impl TagPool {
    /// Собрать пул: rayon на два потока и ограниченный канал пачек.
    ///
    /// Ошибка — только если система не дала создать потоки; читатель тегов
    /// подставляется снаружи, чтобы пул можно было подменить в тестах.
    pub fn new(reader: Arc<dyn TagReader>) -> Result<Self, TagPoolError> {
        let (sender, receiver) = crossbeam_channel::bounded(CHANNEL_CAPACITY);
        let pool = ThreadPoolBuilder::new()
            .num_threads(POOL_THREADS)
            .thread_name(|index| format!("gladplayer-io-{index}"))
            .build()
            .map_err(|error| TagPoolError::Build(error.to_string()))?;

        Ok(Self {
            receiver,
            sender,
            pool: Arc::new(pool),
            reader,
            pending: Arc::new(Mutex::new(Pending::default())),
        })
    }

    /// Поставить треки на чтение тегов.
    ///
    /// Принимает пары «трек — файл»: путь читается в пуле, идентификатор
    /// возвращается в пачке. Вызов не ждёт диск и не блокируется — работа
    /// уходит в пул, пачки приходят каналом (INV-4).
    pub fn submit(&self, requests: Vec<(TrackId, PathBuf)>) {
        if requests.is_empty() {
            return;
        }

        {
            let mut pending = self
                .pending
                .lock()
                .expect("инвариант: накопитель пачек не падал");
            pending.tasks += requests.len();
        }

        for (id, path) in requests {
            let reader = Arc::clone(&self.reader);
            let pending = Arc::clone(&self.pending);
            let sender = self.sender.clone();

            self.pool.spawn(move || {
                // Чтение — вне блокировки: накопитель не должен ждать диск.
                let result = reader.read(&path);
                let mut ready = Vec::new();

                {
                    let mut state = pending
                        .lock()
                        .expect("инвариант: накопитель пачек не падал");
                    state.items.push((id, result));
                    state.tasks -= 1;

                    // Пачка уходит, когда набралось [`BATCH_SIZE`] записей…
                    while state.items.len() >= BATCH_SIZE {
                        let rest = state.items.split_off(BATCH_SIZE);
                        ready.push(TagBatch {
                            items: std::mem::replace(&mut state.items, rest),
                        });
                    }
                    // …или когда последняя задача закончила работу.
                    if state.tasks == 0 {
                        let rest = std::mem::take(&mut state.items);
                        if !rest.is_empty() {
                            ready.push(TagBatch { items: rest });
                        }
                    }
                }

                for batch in ready {
                    if sender.send(batch).is_err() {
                        // Приёмника больше нет: пачку доставлять некуда.
                        break;
                    }
                }
            });
        }
    }

    /// Готовые пачки: разбор без блокировки.
    ///
    /// То же, что `try_iter` по каналу: забирает всё накопленное и не ждёт.
    /// Вызывается в цикле кадра (INV-4).
    pub fn batches(&self) -> impl Iterator<Item = TagBatch> + '_ {
        self.receiver().try_iter()
    }

    /// Приёмник пачек: `try_iter` по нему не блокирует.
    pub fn receiver(&self) -> &Receiver<TagBatch> {
        &self.receiver
    }
}

impl fmt::Debug for TagPool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TagPool")
            .field("threads", &POOL_THREADS)
            .field("capacity", &CHANNEL_CAPACITY)
            .field("batch_size", &BATCH_SIZE)
            .finish_non_exhaustive()
    }
}
