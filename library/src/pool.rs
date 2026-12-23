//! io-пул библиотеки: теги, обход каталога, чтение M3U и листинг каталога.
//!
//! Четыре операции обслуживает один пул и один канал: сообщение пула —
//! [`LibraryEvent`]. Аудио-движок о библиотеке не знает: у библиотеки свой
//! канал и свой тип сообщения (`docs/03-architecture.md` §2, решение D4 спеки).
//!
//! Пул — rayon на два потока. Работа всегда уходит в пул и возвращается
//! каналом: ни чтение тегов, ни обход каталога, ни чтение плейлиста, ни
//! листинг каталога не выполняются в потоке вызова. Приложение держит
//! `Arc<LibraryPool>` и разбирает канал через `try_iter` в цикле кадра — UI-поток
//! не ждёт диск и не декодирует (INV-4).

use std::collections::VecDeque;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crossbeam_channel::{Receiver, Sender};
use rayon::{ThreadPool, ThreadPoolBuilder};

use crate::import::{CancelToken, MAX_FILES, Scan, scan_path_with};
use crate::m3u::{ReadReport, read_report};
use crate::playlist::TrackId;
use crate::tags::{CoverImage, TagBatch, TagError, TagInfo, TagReader};

/// Максимум записей в одной пачке.
///
/// Пачка — единица обмена между пулом и приложением: ограничение держит
/// порцию, которую приложение разбирает за кадр (спека §5.4).
pub const BATCH_SIZE: usize = 64;

/// Порция тегов за один заход рабочего потока пула: даёт интерактивным
/// задачам (обложка, скан, M3U) вклиниваться без ожидания всей фонотеки.
const TAG_SLICE: usize = 8;

/// Ёмкость канала: 16 сообщений.
///
/// Канал ограничен намеренно: без ограничения сообщения копились бы без
/// счёта и съедали память на большой библиотеке. Переполнение останавливает
/// читателей (backpressure), а не приложение: UI-поток только разбирает готовое
/// и никогда не ждёт диск (INV-4).
const CHANNEL_CAPACITY: usize = 16;

/// Потоков в io-пуле: два (`docs/03-architecture.md` §2).
const POOL_THREADS: usize = 2;

/// Сообщение канала библиотеки: четыре операции — один канал.
///
/// Пачка тегов, результат обхода каталога, результат чтения M3U и содержимое
/// каталога на один уровень едут в одном канале: приложение разбирает его
/// одним проходом и по виду сообщения понимает, что с ним делать.
#[derive(Clone, Debug)]
pub enum LibraryEvent {
    /// Пачка прочитанных тегов.
    Tags(TagBatch),
    /// Результат обхода: каталога целиком или одного пути.
    Scan(Result<Scan, PoolError>),
    /// Результат чтения M3U.
    M3u(Result<ReadReport, PoolError>),
    /// Декодированная обложка текущего трека.
    Cover {
        /// Какому треку соответствует обложка.
        track: TrackId,
        /// Обложка; `None` — её нет или не удалось декодировать.
        image: Option<CoverImage>,
    },
}

/// Ошибка io-пула.
#[derive(Clone, Debug, thiserror::Error)]
pub enum PoolError {
    /// Пул не собрался: система не дала создать потоки.
    #[error("пул не собрался: {0}")]
    Build(String),
    /// Диск недоступен: файла нет, нет прав, чтение оборвалось.
    #[error("операция пула не удалась: {0}")]
    Io(String),
}

/// Накопитель пачек и очередь чтения тегов.
#[derive(Debug, Default)]
struct Pending {
    /// Очередь треков на чтение тегов.
    queue: VecDeque<(TrackId, PathBuf)>,
    /// Записи, накопленные, но ещё не отправленные.
    items: Vec<(TrackId, Result<TagInfo, TagError>)>,
    /// Сколько задач чтения ещё в работе (в очереди или читаются прямо сейчас).
    tasks: usize,
    /// Сколько воркеров тегов сейчас поставлено в пул rayon.
    workers: usize,
}

/// io-пул библиотеки: rayon на два потока и один канал на четыре операции.
///
/// Пул владеет `Sender<LibraryEvent>` и ограниченным каналом; приложение
/// держит `Arc<LibraryPool>` и разбирает сообщения через `try_iter` в цикле
/// кадра — блокировки в UI-потоке нет (INV-4, решение D4 спеки).
///
/// Сам пул только ставит работу в очередь: чтение файлов, обход каталога и
/// разбор плейлиста идут внутри rayon, в потоке вызова диск не читается.
pub struct LibraryPool {
    /// Приёмник сообщений: приложение разбирает их через `try_iter`.
    ///
    /// Объявлен раньше пула: при закрытии пула приёмник уходит раньше, и
    /// читатель, застрявший в отправке, сразу получает ошибку и освобождает
    /// поток.
    receiver: Receiver<LibraryEvent>,
    /// Отправитель сообщений: копии уходят в задачи пула.
    sender: Sender<LibraryEvent>,
    /// Пул rayon на два потока.
    pool: Arc<ThreadPool>,
    /// Читатель тегов: точка расширения, в тестах — подделка.
    reader: Arc<dyn TagReader>,
    /// Накопитель пачек: общий для задач пула.
    pending: Arc<Mutex<Pending>>,
}

impl LibraryPool {
    /// Собрать пул: rayon на два потока и ограниченный канал сообщений.
    ///
    /// Ошибка — только если система не дала создать потоки; читатель тегов
    /// подставляется снаружи, чтобы пул можно было подменить в тестах.
    pub fn new(reader: Arc<dyn TagReader>) -> Result<Self, PoolError> {
        let (sender, receiver) = crossbeam_channel::bounded(CHANNEL_CAPACITY);
        let pool = ThreadPoolBuilder::new()
            .num_threads(POOL_THREADS)
            .thread_name(|index| format!("gladplayer-io-{index}"))
            // Неперехваченная паника в задаче пула не должна убивать процесс
            // вызовом `abort`: основные задачи дополнительно обёрнуты в
            // `catch_unwind`.
            .panic_handler(|_| {})
            .build()
            .map_err(|error| PoolError::Build(error.to_string()))?;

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
    pub fn submit_tags(&self, requests: Vec<(TrackId, PathBuf)>) {
        if requests.is_empty() {
            return;
        }

        let to_spawn = {
            let mut pending = lock_pending(&self.pending);
            pending.tasks += requests.len();
            pending.queue.extend(requests);
            let want = POOL_THREADS.min(pending.queue.len());
            let spawn = want.saturating_sub(pending.workers);
            pending.workers += spawn;
            spawn
        };

        for _ in 0..to_spawn {
            spawn_tag_worker(
                Arc::clone(&self.pool),
                Arc::clone(&self.reader),
                Arc::clone(&self.pending),
                self.sender.clone(),
            );
        }
    }

    /// Поставить пути на обход.
    ///
    /// Путь — каталог или файл: каталог обходится целиком, файл добавляется
    /// как есть. Так брошенные в окно файлы и папки разбираются одним
    /// запросом, а UI-поток не ждёт диск (INV-4).
    ///
    /// Результат приходит сообщением [`LibraryEvent::Scan`]. Ни один путь не
    /// прочитался — результат с ошибкой [`PoolError::Io`], а не паника;
    /// часть путей прочиталась — результат с найденными файлами.
    ///
    /// `cancel` останавливает обход на ходу: пользователь отменяет импорт
    /// кнопкой «Отмена», и дерево каталогов не досчитывается до конца.
    pub fn submit_scan(&self, paths: Vec<PathBuf>, cancel: CancelToken) {
        if paths.is_empty() {
            return;
        }
        let sender = self.sender.clone();

        self.pool.spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let mut scan = Scan::default();
                let mut failures = Vec::new();
                for path in &paths {
                    if cancel.is_cancelled() {
                        // Обход отменили: остальные пути не читаем.
                        break;
                    }
                    if scan.paths.len() >= MAX_FILES {
                        scan.truncated = true;
                        break;
                    }
                    match scan_path_with(path, &cancel) {
                        Ok(found) => {
                            let remaining = MAX_FILES.saturating_sub(scan.paths.len());
                            if found.paths.len() > remaining {
                                scan.paths.extend(found.paths.into_iter().take(remaining));
                                scan.truncated = true;
                            } else {
                                scan.paths.extend(found.paths);
                                scan.truncated |= found.truncated;
                            }
                            scan.unreadable += found.unreadable;
                        }
                        Err(error) => {
                            scan.unreadable += 1;
                            failures.push(format!("{}: {error}", path.display()));
                        }
                    }
                }
                if failures.len() == paths.len() {
                    // Ни один путь не прочитался: сообщаем об ошибке.
                    Err(PoolError::Io(failures.join("; ")))
                } else {
                    Ok(scan)
                }
            }))
            .unwrap_or_else(|_| {
                Err(PoolError::Io(
                    "внутренняя ошибка обхода каталога".to_owned(),
                ))
            });
            // Приёмника больше нет — доставлять некуда.
            let _ = sender.send(LibraryEvent::Scan(result));
        });
    }

    /// Поставить файл плейлиста на чтение.
    ///
    /// Разбор M3U идёт в пуле и возвращается сообщением [`LibraryEvent::M3u`]:
    /// вызов не ждёт диск (INV-4). Файла нет или он не читается — результат с
    /// ошибкой [`PoolError::Io`], а не паника.
    pub fn submit_m3u(&self, path: PathBuf) {
        let sender = self.sender.clone();

        self.pool.spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| {
                read_report(&path)
                    .map_err(|error| PoolError::Io(format!("{}: {error}", path.display())))
            }))
            .unwrap_or_else(|_| {
                Err(PoolError::Io(format!(
                    "{}: внутренняя ошибка разбора плейлиста",
                    path.display()
                )))
            });
            // Приёмника больше нет — доставлять некуда.
            let _ = sender.send(LibraryEvent::M3u(result));
        });
    }

    /// Поставить чтение обложки трека.
    ///
    /// Чтение файла и декодирование картинки идут в io-пуле: UI-поток
    /// не читает диск и не декодирует (INV-4).
    pub fn submit_cover(&self, track: TrackId, path: PathBuf) {
        let reader = Arc::clone(&self.reader);
        let sender = self.sender.clone();
        self.pool.spawn(move || {
            let image = catch_unwind(AssertUnwindSafe(|| reader.read_cover(&path).ok().flatten()))
                .ok()
                .flatten();
            // Приёмника больше нет — доставлять некуда.
            let _ = sender.send(LibraryEvent::Cover { track, image });
        });
    }

    /// Готовые сообщения: разбор без блокировки.
    ///
    /// То же, что `try_iter` по каналу: забирает всё накопленное и не ждёт.
    /// Вызывается в цикле кадра (INV-4).
    pub fn events(&self) -> impl Iterator<Item = LibraryEvent> + '_ {
        self.receiver().try_iter()
    }

    /// Приёмник сообщений: `try_iter` по нему не блокирует.
    pub fn receiver(&self) -> &Receiver<LibraryEvent> {
        &self.receiver
    }
}

impl fmt::Debug for LibraryPool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LibraryPool")
            .field("threads", &POOL_THREADS)
            .field("capacity", &CHANNEL_CAPACITY)
            .field("batch_size", &BATCH_SIZE)
            .finish_non_exhaustive()
    }
}

/// Заблокировать накопитель, восстановив состояние при отравлении мьютекса.
fn lock_pending(pending: &Mutex<Pending>) -> std::sync::MutexGuard<'_, Pending> {
    pending
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Поставить в пул порцию чтения тегов: обрабатывает до [`TAG_SLICE`] записей
/// и перевыставляет себя в хвост, чтобы интерактивные задачи (обложка, скан,
/// M3U) не стояли в очереди за десятками тысяч тегов.
fn spawn_tag_worker(
    pool: Arc<ThreadPool>,
    reader: Arc<dyn TagReader>,
    pending: Arc<Mutex<Pending>>,
    sender: Sender<LibraryEvent>,
) {
    let pool_next = Arc::clone(&pool);
    pool.spawn(move || {
        let mut channel_closed = false;
        for _ in 0..TAG_SLICE {
            let next = {
                let mut state = lock_pending(&pending);
                state.queue.pop_front()
            };
            let Some((id, path)) = next else {
                break;
            };
            // Чтение — вне блокировки: накопитель не должен ждать диск.
            let result =
                catch_unwind(AssertUnwindSafe(|| reader.read(&path))).unwrap_or_else(|_| {
                    Err(TagError::Unsupported(format!(
                        "{}: внутренняя ошибка чтения тегов",
                        path.display()
                    )))
                });

            let mut ready = Vec::new();
            {
                let mut state = lock_pending(&pending);
                state.items.push((id, result));
                state.tasks = state.tasks.saturating_sub(1);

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
                if sender.send(LibraryEvent::Tags(batch)).is_err() {
                    channel_closed = true;
                    break;
                }
            }
            if channel_closed {
                break;
            }
        }

        let respawn = {
            let mut state = lock_pending(&pending);
            if channel_closed {
                let dropped = state.queue.len();
                state.queue.clear();
                state.items.clear();
                state.tasks = state.tasks.saturating_sub(dropped);
                state.workers = state.workers.saturating_sub(1);
                false
            } else if !state.queue.is_empty() {
                true
            } else {
                state.workers = state.workers.saturating_sub(1);
                false
            }
        };

        if respawn {
            spawn_tag_worker(pool_next, reader, pending, sender);
        }
    });
}
