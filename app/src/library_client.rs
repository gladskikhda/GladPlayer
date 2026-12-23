//! Клиент библиотеки: запросы в io-пул, разбор готовых событий (INV-4).
//!
//! Клиент — фасад над [`LibraryPool`]: он отправляет запросы и забирает
//! готовые результаты через `try_iter`. В UI-потоке не читаются файлы и не
//! обходятся каталоги — работа уходит в пул, а результаты приходят
//! сообщениями канала (`docs/03-architecture.md` §2).
//!
//! Сообщения пула не несут идентификатора запроса, поэтому клиент помнит,
//! что просил: обходы каталогов, списки содержимого и файлы плейлиста M3U
//! сопоставляются с пришедшими результатами по порядку запросов. Разные виды
//! запросов лежат в разных очередях — вид сообщения и сам говорит, что
//! пришло.
//!
//! Состояние плейлиста клиент не хранит: пачки применяются к [`AppState`] —
//! единственному источнику истины для интерфейса (INV-5).

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use crate::state::{AppError, AppState};
use gladplayer_library::import::Scan;
use gladplayer_library::m3u::ReadReport;
use gladplayer_library::tags::{LoftyReader, TagBatch, TagReader};
use gladplayer_library::{CancelToken, LibraryEvent, LibraryPool, PoolError, TrackId, TrackState};

/// Запрос обхода: пути и место, куда встать найденные файлы.
///
/// Место — номер строки видимого среза, под которой файлы встают; `None` —
/// в конец списка (`docs/05-playlist.md` §2).
#[derive(Clone, Debug)]
struct ScanRequest {
    /// Пути: файлы или каталоги.
    paths: Vec<PathBuf>,
    /// Позиция вставки в видимом списке; `None` — в конец.
    index: Option<u32>,
    /// Признак отмены: пользователь может остановить обход кнопкой
    /// «Отмена» (`docs/02-ui-spec.md` §4.2).
    cancel: CancelToken,
}

/// Клиент библиотеки: фасад над io-пулом.
///
/// Клиент живёт между кадрами: запрос уходит в пул, результат приходит
/// каналом и применяется к состоянию (INV-5).
///
/// Обходы и листинги идут по одному: пул читает в два потока, и ответы
/// приходят не в том порядке, в котором их заказывали. Один запрос за раз —
/// сопоставление ответа с запросом по порядку остаётся верным.
#[derive(Debug)]
pub struct LibraryClient {
    /// Пул библиотеки; `None` — клиент без пула.
    pool: Option<Arc<LibraryPool>>,
    /// Обходы, которые ждут очереди.
    scans: VecDeque<ScanRequest>,
    /// Обход, который идёт сейчас.
    scan_current: Option<ScanRequest>,
    /// Ожидающие файлы плейлиста M3U — по порядку запросов.
    m3u: VecDeque<PathBuf>,
    /// Треки, чьи теги запрошены, но ещё не пришли.
    requested: HashSet<TrackId>,
    /// Трек, для которого обложка в пути.
    cover_pending: Option<TrackId>,
}

impl LibraryClient {
    /// Создать клиента с пулом и настоящим читателем тегов.
    ///
    /// Ошибка — пул не собрался: системе не дали создать потоки.
    pub fn new() -> Result<Self, PoolError> {
        Self::with_reader(Arc::new(LoftyReader))
    }

    /// Создать клиента с пулом и заданным читателем тегов.
    ///
    /// Читатель — точка расширения: тесты подставляют подделку, а
    /// приложение — `lofty` (`docs/03-architecture.md` §8).
    pub fn with_reader(reader: Arc<dyn TagReader>) -> Result<Self, PoolError> {
        let pool = LibraryPool::new(reader)?;
        Ok(Self {
            pool: Some(Arc::new(pool)),
            scans: VecDeque::new(),
            scan_current: None,
            m3u: VecDeque::new(),
            requested: HashSet::new(),
            cover_pending: None,
        })
    }

    /// Клиент без пула: запросы не уходят, результаты не приходят.
    ///
    /// Нужен, чтобы приложение всё равно запустилось, если потоки не
    /// создались (`docs/08-quality.md` §5).
    pub fn new_null() -> Self {
        Self {
            pool: None,
            scans: VecDeque::new(),
            scan_current: None,
            m3u: VecDeque::new(),
            requested: HashSet::new(),
            cover_pending: None,
        }
    }

    /// Поставить треки на чтение тегов.
    ///
    /// Вызов не ждёт диск: работа уходит в пул, пачки приходят каналом
    /// (INV-4).
    pub fn submit_tags(&mut self, requests: Vec<(TrackId, PathBuf)>) {
        let Some(pool) = &self.pool else {
            // Пула нет: читать теги нечем.
            return;
        };
        if requests.is_empty() {
            return;
        }
        for (id, _) in &requests {
            self.requested.insert(*id);
        }
        pool.submit_tags(requests);
    }

    /// Поставить пути на обход.
    ///
    /// Путь — каталог (обходится целиком) или файл (добавляется как есть).
    /// Обход идёт в пуле, результат приходит сообщением канала: вызов не
    /// ждёт диск (INV-4).
    ///
    /// `index` — место, куда встать найденные файлы: номер строки видимого
    /// среза или `None` — в конец списка. Так файлы, брошенные в окно,
    /// попадают в точку дропа, а импорт папки — в конец.
    ///
    /// `true` — обход принят и пойдёт; `false` — пула нет, читать нечем.
    pub fn submit_scan(&mut self, paths: Vec<PathBuf>, index: Option<u32>) -> bool {
        if paths.is_empty() {
            return false;
        }
        if self.pool.is_none() {
            // Пула нет: обходить нечем, и ждать результата не придётся.
            return false;
        }
        self.scans.push_back(ScanRequest {
            paths,
            index,
            cancel: CancelToken::new(),
        });
        self.start_next_scan();
        true
    }

    /// Отменить идущий обход.
    ///
    /// Обход останавливается на ходу: пул читает дерево каталогов, пока флаг
    /// не поднят (`docs/02-ui-spec.md` §4.2).
    pub fn cancel_scan(&mut self) {
        if let Some(request) = &self.scan_current {
            request.cancel.cancel();
        }
    }

    /// Пустить следующий обход из очереди, если пул свободен.
    ///
    /// Обходы идут по одному: пул читает в два потока, и ответы приходят не
    /// в том порядке, в котором их заказывали. Сопоставление ответа с
    /// запросом по порядку тогда остаётся верным.
    fn start_next_scan(&mut self) {
        if self.scan_current.is_some() {
            // Обход уже идёт: следующий ждёт очереди.
            return;
        }
        let Some(pool) = self.pool.clone() else {
            return;
        };
        let Some(request) = self.scans.pop_front() else {
            return;
        };
        pool.submit_scan(request.paths.clone(), request.cancel.clone());
        self.scan_current = Some(request);
    }

    /// Поставить файл плейлиста M3U на чтение.
    ///
    /// Разбор идёт в пуле, результат приходит сообщением канала: вызов не
    /// ждёт диск (INV-4).
    pub fn submit_m3u(&mut self, path: PathBuf) {
        let Some(pool) = &self.pool else {
            return;
        };
        self.m3u.push_back(path.clone());
        pool.submit_m3u(path);
    }

    /// Поставить на чтение теги треков, у которых их ещё нет.
    ///
    /// Трек, которому запрос уже уходил, повторно не запрашивается: пачка
    /// придёт один раз.
    pub fn submit_unknown_tags(&mut self, state: &AppState) {
        let requests: Vec<(TrackId, PathBuf)> = state
            .playlist
            .items()
            .iter()
            .filter(|track| {
                track.state == TrackState::Unknown && !self.requested.contains(&track.id)
            })
            .map(|track| (track.id, track.path.clone()))
            .collect();
        self.submit_tags(requests);
    }

    /// Запросить обложку для текущего трека, если она ещё не запрошена.
    ///
    /// Чтение и декодирование идут в io-пуле (INV-4). Пока запрос в пути,
    /// интерфейс показывает **прежнюю** обложку: смена трека не мигает
    /// логотипом (M5-R13). Логотип возвращается, когда у нового трека
    /// обложки нет (пул ответил `None`), список очищен или пула нет.
    pub fn request_cover(&mut self, state: &mut AppState) {
        let current = state
            .playlist
            .current()
            .map(|track| (track.id, track.path.clone()));
        let Some((id, path)) = current else {
            state.cover_track = None;
            state.set_album_art(None);
            return;
        };
        if state.cover_track == Some(id) {
            return;
        }
        state.cover_track = Some(id);
        let Some(pool) = &self.pool else {
            // Пула нет: обложка не придёт никогда, а прежняя относится
            // к другому треку — показывать её нельзя.
            state.set_album_art(None);
            return;
        };
        // Прежняя обложка остаётся до прихода новой: `pump` применит ответ
        // пула, только если трек к тому моменту всё ещё текущий, — устаревший
        // ответ чужой обложки состояние не испортит.
        self.cover_pending = Some(id);
        pool.submit_cover(id, path);
    }

    /// Есть ли в пуле незавершённая работа: обход каталога, чтение тегов,
    /// разбор плейлиста M3U или чтение обложки.
    ///
    /// Пока работа идёт, результаты приходят **между** кадрами: egui без
    /// запроса перерисовки окно не рисует, и список ждал бы следующего ввода
    /// пользователя. Поэтому приложение спрашивает клиента, есть ли работа, и
    /// просыпается, пока ответ «да» (`docs/05-playlist.md`, §2).
    pub fn is_busy(&self) -> bool {
        self.scan_current.is_some()
            || !self.scans.is_empty()
            || !self.requested.is_empty()
            || !self.m3u.is_empty()
            || self.cover_pending.is_some()
    }

    /// Забрать готовые события пула и применить их к состоянию.
    ///
    /// Вызывается в цикле кадра; блокировки нет — `try_iter` (INV-4).
    /// `true` — что-то применилось: интерфейс должен перерисоваться, иначе
    /// пришедшие теги не появятся на экране.
    pub fn pump(&mut self, state: &mut AppState) -> bool {
        // Пул копируется: разбор идёт по `&LibraryPool`, а применение пачек
        // — по `&mut self`, и без копии компилятор не даёт занять клиента
        // на время разбора.
        let Some(pool) = self.pool.clone() else {
            return false;
        };
        let mut applied = false;
        for event in pool.events() {
            applied = true;
            match event {
                LibraryEvent::Tags(batch) => self.apply_tags(batch, state),
                LibraryEvent::Scan(result) => self.apply_scan(result, state),
                LibraryEvent::M3u(result) => self.apply_m3u(result, state),
                LibraryEvent::Cover { track, image } => {
                    if self.cover_pending == Some(track) {
                        self.cover_pending = None;
                    }
                    if state.cover_track == Some(track) {
                        state.set_album_art(image);
                    }
                }
            }
        }
        applied
    }

    /// Применить пачку прочитанных тегов.
    fn apply_tags(&mut self, batch: TagBatch, state: &mut AppState) {
        for (id, _) in &batch.items {
            // Ответ получен — трек можно запрашивать снова, если понадобится.
            self.requested.remove(id);
        }
        state.apply_tag_batch(&batch);
    }

    /// Разобрать результат обхода каталога.
    fn apply_scan(&mut self, result: Result<Scan, PoolError>, state: &mut AppState) {
        let Some(request) = self.scan_current.take() else {
            // Результат без запроса: сопоставлять не с чем.
            return;
        };
        // Следующий обход из очереди уходит в пул: обходы идут по одному.
        self.start_next_scan();
        match result {
            Ok(scan) => {
                if scan.unreadable > 0 {
                    // Крейт `library` логов не ведёт (спека D8): пропущенные
                    // при обходе записи считает приложение.
                    tracing::warn!("при обходе каталога пропущено записей: {}", scan.unreadable);
                }
                if request.cancel.is_cancelled() {
                    // Обход отменили: найденные файлы в список не попадают.
                    tracing::info!("обход отменён — найденные файлы не добавлены");
                    self.finish_scan(state);
                    return;
                }
                let paths = scan.paths;
                self.add_tracks(state, &paths, request.index);
                if scan.truncated {
                    // Список обрезан по лимиту файлов — пользователь должен
                    // знать, что список неполный (`docs/05-playlist.md` §2).
                    state.error = Some(AppError::new("library.error.truncated"));
                }
                self.finish_scan(state);
            }
            Err(error) => {
                // Технический текст — в лог; пользователю — что просили и
                // что не вышло (INV-9).
                tracing::warn!("обход каталога не удался: {error}");
                let detail = request
                    .paths
                    .first()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default();
                state.error = Some(AppError::with_detail("library.error.scan", detail));
                self.finish_scan(state);
            }
        }
    }

    /// Обход закончился: состояние снова пустое.
    ///
    /// Пока в очереди есть ещё обходы, состояние не трогают: кнопка
    /// «+ ФАЙЛ/ПАПКА» остаётся «Отмена».
    fn finish_scan(&self, state: &mut AppState) {
        if self.scans.is_empty() && self.scan_current.is_none() {
            state.finish_scan();
        }
    }

    /// Разобрать результат чтения плейлиста M3U.
    fn apply_m3u(&mut self, result: Result<ReadReport, PoolError>, state: &mut AppState) {
        let Some(path) = self.m3u.pop_front() else {
            // Результат без запроса: сопоставлять не с чем.
            return;
        };
        match result {
            Ok(report) => {
                // Пропущенные строки — в лог: крейт `library` логов не
                // ведёт (спека D8).
                for broken in &report.broken {
                    tracing::warn!(
                        "строка плейлиста пропущена: {}:{}",
                        broken.file.display(),
                        broken.line
                    );
                }
                let paths: Vec<PathBuf> = report
                    .entries
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect();
                self.add_tracks(state, &paths, None);
            }
            Err(error) => {
                tracing::warn!("чтение плейлиста не удалось: {error}");
                state.error = Some(AppError::with_detail(
                    "library.error.m3u",
                    path.display().to_string(),
                ));
            }
        }
    }

    /// Добавить файлы в плейлист и поставить их теги на чтение.
    ///
    /// `index` — место вставки: номер строки видимого среза или `None` — в
    /// конец списка.
    pub fn add_tracks(&mut self, state: &mut AppState, paths: &[PathBuf], index: Option<u32>) {
        if paths.is_empty() {
            return;
        }
        let ids = state.add_files(paths, index);
        let requests: Vec<(TrackId, PathBuf)> = ids
            .into_iter()
            .zip(paths.iter())
            .map(|(id, path)| (id, path.clone()))
            .collect();
        self.submit_tags(requests);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladplayer_library::tags::{CoverImage, TagError, TagInfo};
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// Сколько ждать ответа пула: с запасом на медленный CI.
    ///
    /// Пул работает в фоне, а на Windows первый запуск платит за создание
    /// потоков и за сканеры антивируса: ждать приходится дольше, чем обычно.
    /// Бюджет нужен только при падении — при успехе тест возвращается сразу.
    const WAIT_BUDGET: Duration = Duration::from_secs(5);

    /// Шаг ожидания: как часто проверять состояние.
    const WAIT_STEP: Duration = Duration::from_millis(2);

    /// Читатель-подделка: отдаёт заранее заданный результат и считает
    /// прочитанные файлы.
    struct FakeReader {
        /// Ответ на чтение: теги или ошибка.
        result: Mutex<Result<TagInfo, TagError>>,
        /// Сколько файлов прочитано.
        reads: Mutex<usize>,
        /// Обложки по путям: ответ на чтение обложки; пути без записи — `None`.
        covers: Mutex<HashMap<PathBuf, Option<CoverImage>>>,
    }

    impl FakeReader {
        /// Читатель отдаёт теги.
        fn ok(info: TagInfo) -> Arc<FakeReader> {
            Arc::new(Self {
                result: Mutex::new(Ok(info)),
                reads: Mutex::new(0),
                covers: Mutex::new(HashMap::new()),
            })
        }

        /// Читатель отдаёт ошибку.
        fn err(error: TagError) -> Arc<FakeReader> {
            Arc::new(Self {
                result: Mutex::new(Err(error)),
                reads: Mutex::new(0),
                covers: Mutex::new(HashMap::new()),
            })
        }

        /// Задать обложку файла: шириной отличаем обложки разных треков.
        fn with_cover(self: &Arc<Self>, path: &Path, width: u32) -> Arc<Self> {
            self.covers
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .insert(
                    path.to_path_buf(),
                    Some(CoverImage {
                        width,
                        height: 2,
                        rgba: vec![0; (width as usize) * 2 * 4],
                    }),
                );
            Arc::clone(self)
        }

        /// Сколько файлов прочитано.
        fn reads(&self) -> usize {
            *self
                .reads
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
        }
    }

    impl TagReader for FakeReader {
        fn read(&self, _path: &Path) -> Result<TagInfo, TagError> {
            *self
                .reads
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()) += 1;
            self.result
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone()
        }

        fn read_cover(&self, path: &Path) -> Result<Option<CoverImage>, TagError> {
            Ok(self
                .covers
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .get(path)
                .cloned()
                .flatten())
        }
    }

    /// Клиент с подделкой вместо настоящего читателя.
    fn client(reader: Arc<dyn TagReader>) -> LibraryClient {
        LibraryClient::with_reader(reader).expect("пул собран")
    }

    /// Прокрутить насос клиента, пока условие не выполнится.
    ///
    /// Пул работает в фоне: результат приходит не сразу, поэтому тест ждёт
    /// его с ограничением по времени.
    fn pump_until(
        client: &mut LibraryClient,
        state: &mut AppState,
        done: impl Fn(&AppState) -> bool,
    ) -> bool {
        let deadline = Instant::now() + WAIT_BUDGET;
        while Instant::now() < deadline {
            client.pump(state);
            if done(state) {
                return true;
            }
            std::thread::sleep(WAIT_STEP);
        }
        false
    }

    /// Прокрутить насос клиента, пока что-то не применится.
    ///
    /// `true` — насос сообщил, что событие применено.
    fn pump_applied(client: &mut LibraryClient, state: &mut AppState) -> bool {
        let deadline = Instant::now() + WAIT_BUDGET;
        while Instant::now() < deadline {
            if client.pump(state) {
                return true;
            }
            std::thread::sleep(WAIT_STEP);
        }
        false
    }

    /// Каталог фикстуры с одним аудиофайлом: имя уникально на каждый тест.
    ///
    /// Каталог убирается сам, даже если тест упал: иначе в `%TEMP%` остаются
    /// хвосты от каждого красного прогона.
    struct Fixture {
        /// Путь к каталогу фикстуры.
        path: PathBuf,
    }

    impl Fixture {
        /// Создать каталог с одним аудиофайлом.
        fn new(name: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |value| value.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "gladplayer-app-{name}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("каталог фикстуры создан");
            std::fs::write(path.join("one.mp3"), b"fixture").expect("файл фикстуры записан");
            Self { path }
        }

        /// Путь к каталогу фикстуры.
        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            // Уборка не должна ронять тест: каталог могли убрать заранее.
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    /// Теги читаются в фоне и применяются к плейлисту.
    #[test]
    fn tags_are_applied_to_the_playlist() {
        let mut state = AppState::default();
        let id = state.playlist.push(Path::new("/music/one.mp3"));
        let mut client = client(FakeReader::ok(TagInfo {
            title: Some("Название".to_owned()),
            duration: Some(Duration::from_secs(90)),
            ..TagInfo::default()
        }));

        client.submit_tags(vec![(id, PathBuf::from("/music/one.mp3"))]);

        assert!(
            pump_until(&mut client, &mut state, |state| {
                state
                    .playlist
                    .track(id)
                    .is_some_and(|track| track.state == TrackState::Ok)
            }),
            "теги не пришли"
        );
        let track = state.playlist.track(id).expect("трек в списке");
        assert_eq!(track.title, "Название");
        assert_eq!(track.duration, Some(Duration::from_secs(90)));
    }

    /// Файла нет: трек помечается `Missing`.
    #[test]
    fn unavailable_file_is_marked_as_missing() {
        let mut state = AppState::default();
        let id = state.playlist.push(Path::new("/music/one.mp3"));
        let mut client = client(FakeReader::err(TagError::Io("файла нет".to_owned())));

        client.submit_tags(vec![(id, PathBuf::from("/music/one.mp3"))]);

        assert!(
            pump_until(&mut client, &mut state, |state| {
                state
                    .playlist
                    .track(id)
                    .is_some_and(|track| track.state == TrackState::Missing)
            }),
            "состояние не проставлено"
        );
    }

    /// Формат не тот: трек помечается `Unsupported`.
    #[test]
    fn unsupported_format_is_marked_as_unsupported() {
        let mut state = AppState::default();
        let id = state.playlist.push(Path::new("/music/one.mp3"));
        let mut client = client(FakeReader::err(TagError::Unsupported("формат".to_owned())));

        client.submit_tags(vec![(id, PathBuf::from("/music/one.mp3"))]);

        assert!(
            pump_until(&mut client, &mut state, |state| {
                state
                    .playlist
                    .track(id)
                    .is_some_and(|track| track.state == TrackState::Unsupported)
            }),
            "состояние не проставлено"
        );
    }

    /// Обход каталога: найденные файлы попадают в плейлист.
    #[test]
    fn scan_result_adds_tracks_to_the_playlist() {
        let dir = Fixture::new("scan");
        let mut state = AppState::default();
        let mut client = client(FakeReader::ok(TagInfo::default()));

        client.submit_scan(vec![dir.path().to_path_buf()], None);

        assert!(
            pump_until(&mut client, &mut state, |state| !state.playlist.is_empty()),
            "треки не добавились"
        );
        assert_eq!(state.playlist.len(), 1);
    }

    /// Брошенные файлы: путь разбирает пул, а найденные файлы встают в точку
    /// дропа — между строками (`docs/05-playlist.md` §2).
    #[test]
    fn dropped_files_land_at_the_drop_point() {
        let dir = Fixture::new("drop");
        let mut state = AppState::default();
        state.playlist.push(Path::new("/music/one.mp3"));
        state.playlist.push(Path::new("/music/two.mp3"));
        let mut client = client(FakeReader::ok(TagInfo::default()));

        client.submit_scan(vec![dir.path().join("one.mp3")], Some(1));

        assert!(
            pump_until(&mut client, &mut state, |state| state.playlist.len() == 3),
            "файл не добавился"
        );
        let paths: Vec<PathBuf> = state
            .playlist
            .items()
            .iter()
            .map(|track| track.path.clone())
            .collect();
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/music/one.mp3"),
                dir.path().join("one.mp3"),
                PathBuf::from("/music/two.mp3"),
            ],
            "файл не встал в точку дропа"
        );
    }

    /// Брошенные файлы без точки дропа встают в конец списка.
    #[test]
    fn dropped_files_land_at_the_end() {
        let dir = Fixture::new("drop-end");
        let mut state = AppState::default();
        state.playlist.push(Path::new("/music/one.mp3"));
        let mut client = client(FakeReader::ok(TagInfo::default()));

        client.submit_scan(vec![dir.path().join("one.mp3")], None);

        assert!(
            pump_until(&mut client, &mut state, |state| state.playlist.len() == 2),
            "файл не добавился"
        );
        assert_eq!(
            state.playlist.items()[1].path,
            dir.path().join("one.mp3"),
            "файл не встал в конец"
        );
    }

    /// Отменённый обход: найденные файлы в плейлист не попадают.
    ///
    /// Отмена останавливает обход на ходу: пул читает дерево каталогов, пока
    /// флаг не поднят (`docs/02-ui-spec.md` §4.2).
    #[test]
    fn a_canceled_scan_adds_nothing() {
        let dir = Fixture::new("cancel");
        let mut state = AppState::default();
        let mut client = client(FakeReader::ok(TagInfo::default()));

        assert!(client.submit_scan(vec![dir.path().to_path_buf()], None));
        client.cancel_scan();

        assert!(
            pump_applied(&mut client, &mut state),
            "результат обхода не пришёл"
        );
        assert!(
            state.playlist.is_empty(),
            "отменённый обход добавил файлы: {:?}",
            state.playlist.items()
        );
    }

    /// Недоступный каталог: пользователь видит, что именно не прочиталось.
    #[test]
    fn scan_error_is_reported_to_the_user() {
        let mut state = AppState::default();
        let mut client = client(FakeReader::ok(TagInfo::default()));
        let dir = PathBuf::from("/нет/такого/каталога");

        client.submit_scan(vec![dir.clone()], None);

        assert!(
            pump_until(&mut client, &mut state, |state| state.error.is_some()),
            "ошибка не сообщена"
        );
        let error = state.error.expect("ошибка есть");
        assert_eq!(error.key, "library.error.scan");
        assert_eq!(
            error.detail.as_deref(),
            Some(dir.display().to_string().as_str())
        );
    }

    /// Недоступный файл плейлиста: пользователь видит, что не прочиталось.
    #[test]
    fn m3u_error_is_reported_to_the_user() {
        let mut state = AppState::default();
        let mut client = client(FakeReader::ok(TagInfo::default()));
        let path = PathBuf::from("/нет/такого/плейлист.m3u");

        client.submit_m3u(path.clone());

        assert!(
            pump_until(&mut client, &mut state, |state| state.error.is_some()),
            "ошибка не сообщена"
        );
        let error = state.error.expect("ошибка есть");
        assert_eq!(error.key, "library.error.m3u");
        assert_eq!(
            error.detail.as_deref(),
            Some(path.display().to_string().as_str())
        );
    }

    /// Чтение плейлиста: записи попадают в плейлист.
    #[test]
    fn m3u_result_adds_tracks_to_the_playlist() {
        let dir = Fixture::new("m3u");
        let playlist = dir.path().join("list.m3u");
        std::fs::write(&playlist, "#EXTM3U\ntrack.mp3\n").expect("плейлист записан");
        let mut state = AppState::default();
        let mut client = client(FakeReader::ok(TagInfo::default()));

        client.submit_m3u(playlist);

        assert!(
            pump_until(&mut client, &mut state, |state| !state.playlist.is_empty()),
            "треки не добавились"
        );
        assert_eq!(state.playlist.len(), 1);
    }

    /// Насос сообщает, что событие применено: без этого интерфейс не
    /// перерисуется и теги не появятся на экране.
    #[test]
    fn pump_reports_applied_events() {
        let mut state = AppState::default();
        let id = state.playlist.push(Path::new("/music/one.mp3"));
        let mut client = client(FakeReader::ok(TagInfo::default()));

        assert!(!client.pump(&mut state), "событий ещё нет");

        client.submit_tags(vec![(id, PathBuf::from("/music/one.mp3"))]);

        assert!(
            pump_applied(&mut client, &mut state),
            "насос не сообщил о применении"
        );
    }

    /// Теги читаются только у треков, у которых их ещё нет: прочитанный
    /// трек повторно не запрашивается.
    #[test]
    fn tags_are_requested_only_for_tracks_without_them() {
        let mut state = AppState::default();
        let first = state.playlist.push(Path::new("/music/one.mp3"));
        let second = state.playlist.push(Path::new("/music/two.mp3"));
        state
            .playlist
            .track_mut(second)
            .expect("трек в списке")
            .state = TrackState::Ok;
        let reader = FakeReader::ok(TagInfo::default());
        let mut client = client(reader.clone());

        client.submit_unknown_tags(&state);

        assert!(
            pump_until(&mut client, &mut state, |state| {
                state
                    .playlist
                    .track(first)
                    .is_some_and(|track| track.state == TrackState::Ok)
            }),
            "теги не пришли"
        );
        assert_eq!(reader.reads(), 1, "прочитан только трек без тегов");
    }

    /// Клиент без пула: запросы уходят в никуда, но приложение не падает.
    #[test]
    fn a_client_without_a_pool_survives_requests() {
        let mut state = AppState::default();
        let id = state.playlist.push(Path::new("/music/one.mp3"));
        let mut client = LibraryClient::new_null();

        client.submit_tags(vec![(id, PathBuf::from("/music/one.mp3"))]);
        client.submit_scan(vec![PathBuf::from("/music")], None);
        client.submit_m3u(PathBuf::from("/music/list.m3u"));

        assert!(!client.pump(&mut state), "без пула событий не бывает");
        assert_eq!(
            state.playlist.track(id).map(|track| track.state),
            Some(TrackState::Unknown),
            "состояние трека не изменилось"
        );
        assert!(state.error.is_none(), "ошибки быть не должно");
    }

    /// Смена трека не мигает логотипом: прежняя обложка держится на экране,
    /// пока io-пул читает новую (M5-R13, `docs/02-ui-spec.md` §2, P-16).
    #[test]
    fn the_previous_cover_stays_while_the_new_one_decodes() {
        let mut state = AppState::default();
        let first = state.playlist.push(Path::new("/music/first.mp3"));
        let second = state.playlist.push(Path::new("/music/second.mp3"));
        let reader = FakeReader::ok(TagInfo::default())
            .with_cover(Path::new("/music/first.mp3"), 10)
            .with_cover(Path::new("/music/second.mp3"), 20);
        let mut client = client(reader);

        state.playlist.set_current(first);
        client.request_cover(&mut state);
        assert!(
            pump_until(&mut client, &mut state, |state| {
                state
                    .album_art
                    .as_ref()
                    .is_some_and(|art| art.image.width == 10)
            }),
            "обложка первого трека не пришла"
        );
        let first_key = state.album_art.as_ref().expect("обложка загружена").key;

        // Запрос обложки второго трека не зануляет первую и сохраняет её ключ:
        // виджет не должен кэшировать старую картинку под ключом нового трека.
        state.playlist.set_current(second);
        client.request_cover(&mut state);
        assert_eq!(
            state.album_art.as_ref().map(|art| art.image.width),
            Some(10),
            "прежняя обложка исчезла до прихода новой"
        );
        assert_eq!(
            state.album_art.as_ref().map(|art| art.key),
            Some(first_key),
            "ключ прежней обложки не должен меняться до прихода новой"
        );
        assert_eq!(
            state.cover_track,
            Some(second),
            "запрос стоит за новым треком"
        );

        assert!(
            pump_until(&mut client, &mut state, |state| {
                state
                    .album_art
                    .as_ref()
                    .is_some_and(|art| art.image.width == 20)
            }),
            "обложка второго трека не пришла"
        );
        assert_ne!(
            state.album_art.as_ref().map(|art| art.key),
            Some(first_key),
            "новая обложка должна получить новый ключ кэша текстуры"
        );
    }

    /// У нового трека обложки нет: логотип возвращается после ответа пула,
    /// а во время чтения на экране — прежняя обложка.
    #[test]
    fn a_coverless_track_clears_the_stale_cover_when_the_pool_answers() {
        let mut state = AppState::default();
        let first = state.playlist.push(Path::new("/music/first.mp3"));
        let second = state.playlist.push(Path::new("/music/second.mp3"));
        let reader =
            FakeReader::ok(TagInfo::default()).with_cover(Path::new("/music/first.mp3"), 10);
        let mut client = client(reader);

        state.playlist.set_current(first);
        client.request_cover(&mut state);
        assert!(
            pump_until(&mut client, &mut state, |state| {
                state
                    .album_art
                    .as_ref()
                    .is_some_and(|art| art.image.width == 10)
            }),
            "обложка первого трека не пришла"
        );

        state.playlist.set_current(second);
        client.request_cover(&mut state);
        assert!(
            state.album_art.is_some(),
            "прежняя обложка должна оставаться, пока пул читает"
        );

        assert!(
            pump_until(&mut client, &mut state, |state| state.album_art.is_none()),
            "ответ пула «обложки нет» не вернул логотип"
        );
    }

    /// Клиент без пула не оставляет на экране обложку прежнего трека:
    /// новая никогда не придёт.
    #[test]
    fn a_client_without_a_pool_does_not_keep_a_stale_cover() {
        let mut state = AppState::default();
        let first = state.playlist.push(Path::new("/music/first.mp3"));
        let second = state.playlist.push(Path::new("/music/second.mp3"));
        state.set_album_art(Some(CoverImage {
            width: 10,
            height: 2,
            rgba: vec![0; 80],
        }));
        state.cover_track = Some(first);
        let mut client = LibraryClient::new_null();

        state.playlist.set_current(second);
        client.request_cover(&mut state);

        assert!(
            state.album_art.is_none(),
            "без пула прежняя обложка должна уступить место логотипу"
        );
        assert_eq!(state.cover_track, Some(second));
    }
}
