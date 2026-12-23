//! Сохранение сессии: снимок состояния, троттлинг и запись в фоне (INV-4).
//!
//! Диск в UI-потоке не трогают: снимок уходит в отдельный поток, там файл
//! пишется атомарно (`docs/06-persistence.md`, §5). Ошибка записи не роняет
//! приложение — поток возвращает её, приложение показывает баннер.
//!
//! Когда состояние пишется (docs/06-persistence.md, §5): при выходе, при
//! смене трека, раз в 30 с при активном воспроизведении и не чаще одного
//! раза в 2 с.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use eframe::egui::Context;
use gladplayer_library::{Playlist, TrackId};
use gladplayer_store::{Session, session as store_session};

use crate::state::AppState;

/// Троттлинг: чаще, чем раз в 2 с, состояние не пишется.
pub const THROTTLE: Duration = Duration::from_secs(2);

/// Периодическая запись при активном воспроизведении.
pub const PERIOD: Duration = Duration::from_secs(30);

/// Сколько ждёт запись при выходе из приложения.
///
/// Приложение закрывается: ждать тут недолго, но состояние успевает
/// записаться — иначе позиция потерялась бы при выходе.
const EXIT_WAIT: Duration = Duration::from_secs(3);

/// Результат записи состояния.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    /// Состояние записано.
    Written,
    /// Записать не вышло: текст ошибки — в лог, пользователю — баннер.
    Failed(String),
}

/// Команда потоку записи.
enum Command {
    /// Записать снимок состояния.
    Save(Session),
    /// Записать снимок и подтвердить запись: приложение закрывается.
    Flush(Session, SyncSender<Result<(), String>>),
}

/// Поток записи состояния сессии.
///
/// Живёт между кадрами: UI-поток только отправляет снимок, диск трогает
/// отдельный поток (INV-4). Ошибка записи возвращается результатом — падать
/// приложению не из-за чего (`docs/08-quality.md`, §5).
#[derive(Debug)]
pub struct SessionWriter {
    /// Очередь команд потоку записи; `None` — поток закрыт.
    commands: Option<Sender<Command>>,
    /// Результаты записи: пока команда не разобрана, результат не придёт.
    results: Receiver<Result<(), String>>,
    /// Поток записи; `None` — поток не запустился, состояние не пишется.
    handle: Option<JoinHandle<()>>,
}

impl SessionWriter {
    /// Запустить поток записи состояния.
    ///
    /// `path` — `None`, если каталог конфигурации недоступен: тогда состояние
    /// не сохраняется, но приложение работает.
    pub fn new(path: Option<PathBuf>) -> Self {
        Self::with_wake(path, None)
    }

    /// Запустить поток записи состояния с пробуждением UI после записи.
    pub fn with_wake(path: Option<PathBuf>, wake: Option<Context>) -> Self {
        let (commands, receiver) = mpsc::channel();
        let (results_sender, results) = mpsc::channel();
        let handle = path.and_then(|path| {
            std::thread::Builder::new()
                .name("session-writer".to_owned())
                .spawn(move || writer(path, receiver, results_sender, wake))
                .ok()
        });
        Self {
            commands: Some(commands),
            results,
            handle,
        }
    }

    /// Отправить снимок на запись.
    ///
    /// Вызов не ждёт диск: снимок уходит в очередь, а файл пишет поток
    /// (INV-4).
    pub fn submit(&self, session: Session) {
        let Some(commands) = &self.commands else {
            return;
        };
        // Ошибка доставки — не повод паниковать: поток мог уже закончиться.
        let _ = commands.send(Command::Save(session));
    }

    /// Забрать результат последней записи: `None` — результата ещё нет.
    pub fn poll(&self) -> Option<SaveOutcome> {
        match self.results.try_recv() {
            Ok(Ok(())) => Some(SaveOutcome::Written),
            Ok(Err(message)) => Some(SaveOutcome::Failed(message)),
            // Результата нет или поток закончился: ждать нечего.
            Err(_) => None,
        }
    }

    /// Записать состояние и дождаться результата: приложение закрывается.
    ///
    /// Здесь ожидание-disk допустимо: окно уже закрывается, а состояние
    /// иначе потерялось бы (INV-4 — про UI-поток, а не про выход).
    pub fn flush(&self, session: Session) {
        let Some(commands) = &self.commands else {
            return;
        };
        let (ack_sender, ack_receiver) = mpsc::sync_channel(1);
        if commands.send(Command::Flush(session, ack_sender)).is_err() {
            return;
        }
        let _ = ack_receiver.recv_timeout(EXIT_WAIT);
    }
}

impl Drop for SessionWriter {
    fn drop(&mut self) {
        // Очередь закрыта — поток записи заканчивает работу. Ждать приходится
        // только за текущей записью файла.
        self.commands = None;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Поток записи: команды из очереди, файлы — на диске.
fn writer(
    path: PathBuf,
    commands: Receiver<Command>,
    results: Sender<Result<(), String>>,
    wake: Option<Context>,
) {
    while let Ok(command) = commands.recv() {
        match command {
            Command::Save(session) => {
                let outcome = write(&path, &session);
                if results.send(outcome).is_err() {
                    // Приложение закрылось: результат никому не нужен.
                    break;
                }
                if let Some(ctx) = &wake {
                    ctx.request_repaint();
                }
            }
            Command::Flush(session, ack) => {
                let outcome = write(&path, &session);
                let _ = ack.send(outcome);
                // Дальше команда не нужна: приложение закрывается.
                break;
            }
        }
    }
}

/// Записать снимок состояния в файл.
fn write(path: &Path, session: &Session) -> Result<(), String> {
    store_session::save_session(path, session).map_err(|error| error.to_string())
}

/// Прочитать сохранённое состояние: `None` — состояния нет или оно битое.
///
/// Битая сессия не должна мешать запуску: приложение стартует с пустым
/// плейлистом (`docs/08-quality.md`, §5).
pub fn load() -> Option<Session> {
    let path = gladplayer_store::paths::session_file()?;
    match store_session::load_session(&path) {
        Ok(session) => Some(session),
        Err(error) => {
            tracing::warn!(%error, "состояние сессии не прочитано — плейлист пуст");
            None
        }
    }
}

/// Признаки состояния эквалайзера для сравнения без копирования полос.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct EqSignature {
    enabled: bool,
    preamp_bits: u32,
    band_bits: [u32; 10],
    preset: Option<String>,
}

impl EqSignature {
    fn of_state(state: &AppState) -> Self {
        Self {
            enabled: state.eq.enabled,
            preamp_bits: state.eq.preamp_db.to_bits(),
            band_bits: state.eq.bands.map(f32::to_bits),
            preset: state.eq_preset.clone(),
        }
    }
}

/// Признаки состояния, по которым видно, что его надо записать.
///
/// Признаки дешёвые: полный снимок плейлиста каждый кадр не сравнивается —
/// список бывает длинным, а сравнение стоило бы дорого. Порядок и состояние EQ
/// в признаках есть: перестановка строк и правки эквалайзера сохраняются
/// даже на паузе.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// Число треков в плейлисте.
    len: usize,
    /// Идентификатор играющего трека.
    current: Option<TrackId>,
    /// Порядок воспроизведения.
    order: Vec<u32>,
    /// Состояние эквалайзера (опционально: при `Signature::of` не сравнивается).
    eq: Option<EqSignature>,
}

impl Signature {
    /// Признаки состояния по плейлисту.
    ///
    /// Копия порядка нужна только для записи: сравнение с текущим состоянием
    /// идёт без копии (см. [`Signature::matches`]).
    pub fn of(playlist: &Playlist) -> Self {
        Self {
            len: playlist.len(),
            current: playlist.current().map(|track| track.id),
            order: playlist.order().to_vec(),
            eq: None,
        }
    }

    /// Признаки полного состояния сессии: плейлист + эквалайзер.
    pub fn of_state(state: &AppState) -> Self {
        Self {
            len: state.playlist.len(),
            current: state.playlist.current().map(|track| track.id),
            order: state.playlist.order().to_vec(),
            eq: Some(EqSignature::of_state(state)),
        }
    }

    /// Совпадают ли признаки с текущим состоянием плейлиста.
    ///
    /// Порядок сравнивается на месте, без копии: список бывает длинным, а
    /// копировать его каждый кадр — значит копировать весь плейлист (INV-4,
    /// бюджет кадра `docs/08-quality.md`, §3).
    pub fn matches(&self, playlist: &Playlist) -> bool {
        self.len == playlist.len()
            && self.current == playlist.current().map(|track| track.id)
            && self.order.as_slice() == playlist.order()
    }

    /// Совпадают ли признаки с полным состоянием приложения (плейлист + EQ).
    pub fn matches_state(&self, state: &AppState) -> bool {
        self.matches(&state.playlist)
            && self
                .eq
                .as_ref()
                .is_none_or(|eq| *eq == EqSignature::of_state(state))
    }
}

/// Когда пора записать состояние сессии.
#[derive(Debug)]
pub struct SaveSchedule {
    /// Момент последней записи; `None` — записи ещё не было.
    last_save: Option<Instant>,
    /// Момент запуска приложения: от него считается первый период.
    started: Instant,
    /// Признаки состояния, сохранённые в прошлый раз.
    saved: Option<Signature>,
}

impl SaveSchedule {
    /// Новое расписание: от момента запуска.
    pub fn new(started: Instant) -> Self {
        Self {
            last_save: None,
            started,
            saved: None,
        }
    }

    /// Прошло ли достаточно времени с прошлой записи.
    ///
    /// Пока не прошло — состояние не трогают вовсе: снимок плейлиста не
    /// собирается на каждый кадр.
    pub fn throttle_passed(&self, now: Instant) -> bool {
        self.since_save(now) >= THROTTLE
    }

    /// Пора ли записывать состояние.
    ///
    /// Записываем, когда состояние изменилось (новый трек, другой состав
    /// плейлиста или порядок) или когда подошёл период при активном
    /// воспроизведении.
    ///
    /// Плейлист передаётся на ссылку: сравнение идёт без копии порядка, иначе
    /// каждый кадр копировал бы весь список.
    pub fn due(&mut self, now: Instant, playlist: &Playlist, playing: bool) -> bool {
        if !self.throttle_passed(now) {
            return false;
        }
        let since = self.since_save(now);
        let periodic = playing && since >= PERIOD;
        let changed = self
            .saved
            .as_ref()
            .is_none_or(|saved| !saved.matches(playlist));
        periodic || changed
    }

    /// Отметить запись: состояние отправлено в поток.
    pub fn mark_saved(&mut self, now: Instant, signature: Signature) {
        self.last_save = Some(now);
        self.saved = Some(signature);
    }

    /// Пора ли записывать состояние приложения (плейлист + EQ).
    pub fn due_state(&mut self, now: Instant, state: &AppState, playing: bool) -> bool {
        if !self.throttle_passed(now) {
            return false;
        }
        let since = self.since_save(now);
        let periodic = playing && since >= PERIOD;
        let changed = self
            .saved
            .as_ref()
            .is_none_or(|saved| !saved.matches_state(state));
        periodic || changed
    }

    /// Сколько осталось ждать до конца троттлинга (2 с); `None`, если
    /// проверять изменения можно уже сейчас.
    pub fn throttle_wait(&self, now: Instant) -> Option<Duration> {
        let since = self.since_save(now);
        (since < THROTTLE).then(|| THROTTLE - since)
    }

    /// Сколько ждать до следующей проверки: `None` — проверять сейчас.
    ///
    /// Ждать приходится до конца троттлинга или до конца периода: без
    /// перерисовки приложение забудет о наступившем сроке.
    pub fn wait(&self, now: Instant, playing: bool) -> Option<Duration> {
        let since = self.since_save(now);
        if since < THROTTLE {
            return Some(THROTTLE - since);
        }
        if playing && since < PERIOD {
            return Some(PERIOD - since);
        }
        None
    }

    /// Сколько прошло с прошлой записи (или с запуска).
    fn since_save(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.last_save.unwrap_or(self.started))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Плейлист из указанного числа треков.
    fn playlist(count: usize) -> Playlist {
        let mut playlist = Playlist::new();
        for index in 0..count {
            playlist.push(Path::new(&format!("/music/track{index}.mp3")));
        }
        playlist
    }

    /// Момент запуска приложения.
    fn start() -> Instant {
        Instant::now()
    }

    #[test]
    fn a_second_save_waits_for_the_throttle() {
        let started = start();
        let mut schedule = SaveSchedule::new(started);
        let list = playlist(2);
        let first = started + THROTTLE;
        assert!(schedule.due(first, &list, false), "первая запись");
        schedule.mark_saved(first, Signature::of(&list));

        // Состояние изменилось, но троттлинг ещё не прошёл: вторая запись
        // подряд не должна случиться раньше, чем через 2 с.
        let mut changed = playlist(2);
        changed.push(Path::new("/music/three.mp3"));
        assert!(
            !schedule.due(first + THROTTLE / 2, &changed, false),
            "троттлинг держит вторую запись"
        );
        assert_eq!(
            schedule.wait(first + THROTTLE / 2, false),
            Some(THROTTLE / 2),
            "ждать осталось до конца троттлинга"
        );

        // Через 2 с — проходит.
        assert!(
            schedule.due(first + THROTTLE, &changed, false),
            "после троттлинга запись проходит"
        );
    }

    #[test]
    fn a_new_track_marks_the_state_as_changed() {
        let started = start();
        let mut schedule = SaveSchedule::new(started);
        let mut list = playlist(2);
        let signature = Signature::of(&list);
        let first = started + THROTTLE;
        schedule.mark_saved(first, signature.clone());

        // Смена трека — состояние изменилось.
        list.set_current(list.items()[1].id);
        let changed = Signature::of(&list);
        assert_ne!(changed, signature);
        assert!(schedule.due(first + THROTTLE, &list, false));
    }

    #[test]
    fn the_period_comes_thirty_seconds_while_playing() {
        let started = start();
        let mut schedule = SaveSchedule::new(started);
        let list = playlist(1);
        let first = started + THROTTLE;
        schedule.mark_saved(first, Signature::of(&list));

        // Ничего не менялось, но играет: состояние пишется раз в 30 с.
        assert!(!schedule.due(first + THROTTLE, &list, true));
        assert!(schedule.due(first + PERIOD, &list, true));
    }

    #[test]
    fn nothing_is_written_while_paused() {
        let started = start();
        let mut schedule = SaveSchedule::new(started);
        let list = playlist(1);
        let first = started + THROTTLE;
        schedule.mark_saved(first, Signature::of(&list));

        // Воспроизведения нет: позиция не меняется, писать нечего.
        assert!(!schedule.due(first + PERIOD, &list, false));
        assert_eq!(schedule.wait(first + PERIOD, false), None);
    }

    /// Смена порядка воспроизведения — тоже изменение состояния: файл должен
    /// уехать в сессию, иначе перемешивание пропало бы после перезапуска.
    #[test]
    fn a_new_order_marks_the_state_as_changed() {
        let started = start();
        let mut schedule = SaveSchedule::new(started);
        let mut list = playlist(3);
        let first = started + THROTTLE;
        schedule.mark_saved(first, Signature::of(&list));

        // Порядок переставлен — состояние изменилось.
        list.set_order(&[2, 0, 1]);
        assert!(schedule.due(first + THROTTLE, &list, false));
    }

    /// Проверка признаков не копирует порядок: сравнение идёт на месте.
    ///
    /// Копия порядка в каждом кадре копировала бы весь плейлист (INV-4,
    /// бюджет кадра `docs/08-quality.md`, §3).
    #[test]
    fn the_signature_matches_the_playlist_without_a_copy() {
        let mut list = playlist(3);
        let signature = Signature::of(&list);
        assert!(signature.matches(&list), "порядок не менялся");

        list.set_order(&[2, 0, 1]);
        assert!(!signature.matches(&list), "порядок поменялся");
    }
}
