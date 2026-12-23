//! Обмен с аудио-движком: команды наружу, события внутрь (INV-4, INV-5).
//!
//! Порядок воспроизведения решает приложение: движок о нём не знает, а
//! получает уже выбранный следующий трек командой `Prefetch`
//! (`docs/04-audio.md`, §2).
//!
//! Переход на следующий трек движок делает сам, когда pre-roll успел: о
//! конце трека он сообщает событием `TrackEnded`, и следующий трек уже
//! играет (`docs/04-audio.md`, §10). Если следующего трека в pre-roll не
//! оказалось, движок встаёт (`StateChanged(Stopped)`) — тогда следующий трек
//! грузится явно.
//!
//! События движка — отчёт о состоянии, а не источник истины: интерфейс
//! читает состояние (`AppState`) и сам решает, что показывать.

use std::time::{Duration, Instant};

use crate::state::{AppError, AppState};
use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::{AudioError, EndReason, Event, Transport};
use gladplayer_audio::{Command, SPECTRUM_BINS, TrackSource};
use gladplayer_library::{RepeatMode, TrackId};

/// Допуск отчёта о позиции после перемотки.
///
/// Движок считает позицию от цели перемотки (`docs/04-audio.md`, §2), но
/// отчёт приходит следующим тиком, а в очередь к тому времени могли попасть
/// события, случившиеся до перемотки. Допуск отделяет «догнал» от «устарело».
const SEEK_TOLERANCE: Duration = Duration::from_secs(1);

/// Максимальное время ожидания ответа движка на `Load`/`Play` (страховка
/// от вечного 60 Гц опроса, если движок проигнорировал команду в расхождении
/// состояний — G-2).
const AWAITING_TIMEOUT: Duration = Duration::from_secs(3);

/// Обёртка над движком для приложения.
///
/// Клиент живёт между кадрами: команда уходит в движок, события приходят
/// обратно и применяются к состоянию (INV-5).
pub struct AudioClient {
    /// Движок; `None` — клиент без устройства вывода.
    engine: Option<Engine>,
    /// Момент отправки команды запуска (`Load` или `Play`), пока ответ движка
    /// (`Playing`/`Stopped`/`Error`) ещё не получен.
    awaiting_playback: Option<Instant>,
    /// Отправленные команды — для тестов крейта.
    ///
    /// В обычной сборке поля нет: записывать команды в проде незачем.
    #[cfg(test)]
    sent: Vec<Command>,
}

impl std::fmt::Debug for AudioClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Движок в лог целиком не пишем: только признак, что он есть.
        f.debug_struct("AudioClient")
            .field("engine", &self.engine.is_some())
            .finish_non_exhaustive()
    }
}

impl AudioClient {
    /// Запустить движок.
    ///
    /// Ошибка — устройство вывода недоступно: приложение всё равно должно
    /// запуститься (`docs/08-quality.md`, §5).
    pub fn new() -> Result<Self, AudioError> {
        let backend = gladplayer_audio::output::select_backend(None);
        Ok(Self::with_engine(Engine::start(backend)?))
    }

    /// Собрать клиент поверх уже запущенного движка.
    pub fn with_engine(engine: Engine) -> Self {
        Self {
            engine: Some(engine),
            awaiting_playback: None,
            #[cfg(test)]
            sent: Vec::new(),
        }
    }

    /// Клиент без устройства вывода: команды принимаются и отбрасываются.
    ///
    /// Нужен, чтобы приложение запускалось на машине без звуковой карты
    /// (CI, тесты).
    pub fn new_null() -> Self {
        Self {
            engine: None,
            awaiting_playback: None,
            #[cfg(test)]
            sent: Vec::new(),
        }
    }

    /// Ждёт ли клиент ответа от аудио-движка (загрузка трека, старт или
    /// автовосстановление устройства).
    ///
    /// Без опроса события `Loaded`/`Playing`, пришедшие между кадрами,
    /// оставались бы в канале до таймера сохранения сессии или движения мыши.
    pub fn is_busy(&self, state: &AppState) -> bool {
        let awaiting = self
            .awaiting_playback
            .is_some_and(|since| since.elapsed() < AWAITING_TIMEOUT);
        self.engine.is_some()
            && (awaiting
                || state.transport == Transport::Loading
                || state.pending_load_position.is_some())
    }

    /// Отправить команду. Ошибка — команда не доставлена.
    pub fn send(&mut self, command: Command) -> Result<(), AudioError> {
        #[cfg(test)]
        self.sent.push(command.clone());
        let starts = matches!(command, Command::Load { .. } | Command::Play);
        let stops = matches!(command, Command::Stop | Command::Pause);
        let result = match self.engine.as_mut() {
            Some(engine) => engine.send(command),
            None => Ok(()),
        };
        if self.engine.is_some() && result.is_ok() {
            if starts {
                self.awaiting_playback = Some(Instant::now());
            } else if stops {
                self.awaiting_playback = None;
            }
        }
        result
    }

    /// Забрать события и применить их к состоянию.
    ///
    /// Вызывается в цикле кадра; блокировки нет — `try_recv` (INV-4).
    pub fn pump(&mut self, state: &mut AppState) {
        // Файлы командной строки играют сразу: команда загрузки уходит в
        // первом же кадре, пользователь ничего не нажимает
        // (`docs/05-playlist.md`, §2).
        if state.play_requested {
            state.play_requested = false;
            load_current(self, state);
        }
        let Some(events) = self.engine.as_mut().map(Engine::pump_events) else {
            return;
        };
        // `pump_events` забирает всю очередь: события не копятся и не теряются
        // (`docs/03-architecture.md`, §3).
        for event in events {
            apply_event(event, state, self);
        }
    }

    /// Команды, отправленные клиенту, — для тестов крейта.
    #[cfg(test)]
    pub(crate) fn sent_commands(&self) -> &[Command] {
        &self.sent
    }
}

/// Применить событие к состоянию.
fn apply_event(event: Event, state: &mut AppState, client: &mut AudioClient) {
    match event {
        Event::Position(position) => apply_position(position, state),
        Event::StateChanged(transport) => {
            state.transport = transport;
            if transport != Transport::Loading {
                client.awaiting_playback = None;
            }
            if transport == Transport::Stopped && state.ended {
                // Движок встал на границе треков: следующего трека в pre-roll
                // не оказалось — грузим его явно (`docs/04-audio.md`, §10).
                state.ended = false;
                load_current(client, state);
            }
        }
        Event::Loaded {
            duration,
            sample_rate,
            channels,
            codec,
        } => {
            state.duration = duration;
            state.codec = Some(codec.to_owned());
            state.sample_rate = Some(sample_rate);
            state.channels = Some(channels);
            // Длительность из движка — в трек плейлиста: тег её мог не
            // содержать, а в списке время должно быть (`docs/05-playlist.md`
            // §3).
            let current = state.playlist.current().map(|track| track.id);
            if let Some(current) = current
                && let Some(track) = state.playlist.track_mut(current)
                && track.duration.is_none()
                && duration.is_some()
            {
                track.duration = duration;
                state.invalidate_total_duration();
            }
            // Новый трек — отсчёт с позиции, с которой его грузили: при
            // продолжении с сохранённой точки это не ноль (INV-5).
            state.position = state.pending_load_position.take().unwrap_or(Duration::ZERO);
            state.seek_target = None;
            state.track_switched = false;
            // Переход состоялся (явный `Load` или gapless pre-roll): флаг
            // ожидания `Stopped` после `TrackEnded` сбрасывается.
            state.ended = false;
            // Успешная загрузка снимает ошибку предыдущего трека/устройства
            // (D7): она не должна висеть на новом треке.
            state.error = None;
        }
        Event::TrackEnded { reason } => match reason {
            EndReason::Eof => {
                // Трек доигран: движок либо перешёл на следующий сам (pre-roll
                // успел), либо встал и ждёт явного `Load` — тогда придёт
                // `StateChanged(Stopped)` (`docs/04-audio.md`, §10).
                // Следующий трек выбирает приложение: движок о порядке
                // воспроизведения не знает (`docs/04-audio.md`, §2).
                state.ended = true;
                advance(client, state);
            }
            _ => {
                // Трек заменён или прерван ошибкой: продолжаем с текущего.
                state.transport = Transport::Stopped;
                state.ended = false;
            }
        },
        Event::Underrun { count } => {
            // Подзаголовок собирается при отрисовке из счётчика и текущего
            // языка: переведённая строка в состоянии устарела бы после смены
            // языка (D5).
            state.underruns = count;
        }
        Event::Spectrum { bins } => {
            // Значения спектра — для визуализатора (M4-5); время обновления
            // нужно затуханию при паузе (задача 11).
            state.spectrum = bins;
            state.spectrum_updated = Instant::now();
        }
        Event::DeviceLost => {
            state.error = Some(AppError::new("player.error.device"));
        }
        Event::Error(error) => {
            client.awaiting_playback = None;
            state.pending_load_position = None;
            // Текст ошибки движка — в лог; в интерфейс — ключ и подробность
            // (INV-9, спека M1, §6, D5).
            tracing::warn!("ошибка аудио-движка: {error}");
            state.error = Some(match error_detail(&error) {
                Some(detail) => AppError::with_detail(error_key(&error), detail),
                None => AppError::new(error_key(&error)),
            });
            // Ошибка означает, что отчёта о новой позиции не будет: ждать
            // бессмысленно.
            state.seek_target = None;
            state.track_switched = false;
            // Загрузка не вышла: ждать отчёта о ней не от чего.
            state.pending_load_position = None;
            // Движок после ошибки встаёт: следующий трек не грузим сам.
            state.ended = false;
        }
    }
}

/// Принять отчёт движка о позиции.
///
/// Отчёт — состояние движка, а не источник истины для интерфейса: события,
/// случившиеся до перемотки или до смены трека, не должны уводить позицию
/// назад (`docs/02-ui-spec.md`, §2).
fn apply_position(position: Duration, state: &mut AppState) {
    if let Some(target) = state.seek_target {
        // Ждём отчёт рядом с целью перемотки: всё остальное — устаревшие
        // события, случившиеся до перемотки.
        if position.abs_diff(target) > SEEK_TOLERANCE {
            return;
        }
        state.seek_target = None;
        // Перемотка — исключение из правила «позиция не уходит назад»:
        // цель выбрал пользователь.
        state.position = position;
        return;
    }
    if state.track_switched {
        // Смена трека: движок начинает отсчёт заново, поэтому отчёт меньше
        // позиции прежнего трека — это начало нового трека. Отчёты прежнего
        // трека (не меньше прежней позиции) ждём, а не показываем.
        if position < state.previous_position {
            state.position = position;
            state.track_switched = false;
        }
        return;
    }
    if position >= state.position {
        state.position = position;
    }
}

/// Подробность ошибки движка: описание варианта, если оно есть.
fn error_detail(error: &AudioError) -> Option<&str> {
    match error {
        AudioError::DeviceUnavailable => None,
        AudioError::Open(detail)
        | AudioError::UnsupportedFormat(detail)
        | AudioError::Decode(detail)
        | AudioError::Resample(detail)
        | AudioError::Device(detail) => Some(detail),
    }
}

/// Ключ локализации для варианта ошибки.
///
/// Тексты ошибок движка в интерфейс не попадают напрямую: в UI — только
/// перевод (INV-9, спека M1, §6).
fn error_key(error: &AudioError) -> &'static str {
    match error {
        AudioError::DeviceUnavailable => "player.error.device",
        AudioError::Open(_) => "player.error.open",
        AudioError::UnsupportedFormat(_) => "player.error.format",
        AudioError::Decode(_) => "player.error.decode",
        AudioError::Resample(_) => "player.error.resample",
        AudioError::Device(_) => "player.error.output",
    }
}

/// Следующий индекс по правилам воспроизведения.
///
/// Повтор и шффл решает приложение (`docs/04-audio.md`, §2): движок о
/// порядке воспроизведения не знает. Порядок считает модель — она знает
/// перемешанный порядок и историю переходов, — а политику задаёт приложение.
pub fn next_index(state: &AppState) -> Option<usize> {
    state.playlist.next_index(&state.policy)
}

/// Переключить воспроизведение: игра → пауза, пауза → игра, стоп → загрузка.
pub fn toggle_play(client: &mut AudioClient, state: &mut AppState) {
    match state.transport {
        Transport::Playing => {
            let _ = client.send(Command::Pause);
        }
        Transport::Paused => {
            let _ = client.send(Command::Play);
        }
        _ => load_current(client, state),
    }
}

/// Начать или продолжить воспроизведение; при игре ничего не отправляется.
pub fn play(client: &mut AudioClient, state: &mut AppState) {
    match state.transport {
        Transport::Playing => {}
        Transport::Paused => {
            let _ = client.send(Command::Play);
        }
        _ => load_current(client, state),
    }
}

/// Поставить на паузу, только если трек играет.
pub fn pause(client: &mut AudioClient, state: &mut AppState) {
    if state.transport == Transport::Playing {
        let _ = client.send(Command::Pause);
    }
}

/// Остановить воспроизведение и вернуть позицию в ноль.
pub fn stop_playback(client: &mut AudioClient, state: &mut AppState) {
    let _ = client.send(Command::Stop);
    client.awaiting_playback = None;
    state.transport = Transport::Stopped;
    state.position = Duration::ZERO;
    state.pending_load_position = None;
    state.seek_target = None;
    state.track_switched = false;
    state.ended = false;
}

/// Переключить перемешивание.
///
/// Включение перемешивает порядок воспроизведения, выключение возвращает
/// последовательный обход (`docs/05-playlist.md` §6). Prefetch пересчитывается:
/// движок не должен готовить трек по прежнему порядку.
pub fn toggle_shuffle(client: &mut AudioClient, state: &mut AppState) {
    state.policy.shuffle = !state.policy.shuffle;
    // Правила воспроизведения сохраняются в конфигурации (M5-R8,
    // docs/06-persistence.md, §3).
    state.dirty = true;
    if state.policy.shuffle {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos() as u64);
        state.playlist.shuffle_order(seed);
    } else {
        state.playlist.reset_order();
    }
    prefetch_next(client, state);
}

/// Переключить режим повтора: выключен → все → один → выключен.
///
/// Prefetch пересчитывается: при `RepeatOne` движок готовит тот же трек.
pub fn cycle_repeat(client: &mut AudioClient, state: &mut AppState) {
    state.policy.repeat = match state.policy.repeat {
        RepeatMode::Sequential => RepeatMode::RepeatAll,
        RepeatMode::RepeatAll => RepeatMode::RepeatOne,
        RepeatMode::RepeatOne => RepeatMode::Sequential,
    };
    // Правила воспроизведения сохраняются в конфигурации (M5-R8,
    // docs/06-persistence.md, §3).
    state.dirty = true;
    prefetch_next(client, state);
}

/// Перейти к следующему треку: очередь «играть следующим», затем порядок списка.
///
/// Возвращает `false`, если следующего трека нет: состояние не меняется.
pub fn skip_next(client: &mut AudioClient, state: &mut AppState) -> bool {
    state.prune_play_next();
    let next = if let Some(id) = state.play_next.front().copied() {
        Some(id)
    } else {
        next_index(state).and_then(|index| state.playlist.items().get(index).map(|track| track.id))
    };
    let Some(id) = next else {
        return false;
    };
    state.playlist.set_current(id);
    state.prune_play_next();
    load_current(client, state);
    true
}

/// Перейти к предыдущему треку по правилам воспроизведения и истории.
///
/// Возвращает `false`, если предыдущего трека нет: состояние не меняется.
pub fn skip_previous(client: &mut AudioClient, state: &mut AppState) -> bool {
    let previous = state
        .playlist
        .prev_index(&state.policy)
        .and_then(|index| state.playlist.items().get(index).map(|track| track.id));
    let Some(id) = previous else {
        return false;
    };
    state.playlist.set_current(id);
    load_current(client, state);
    true
}

/// Идентификатор следующего трека: сперва очередь «играть следующим» (D2),
/// затем порядок плейлиста по правилам воспроизведения.
fn next_track(state: &mut AppState) -> Option<TrackId> {
    state.prune_play_next();
    if let Some(id) = state.play_next.front().copied() {
        return Some(id);
    }
    let index = next_index(state)?;
    state.playlist.items().get(index).map(|track| track.id)
}

/// Играющий трек: если его нет — первый в списке.
///
/// Активный трек хранится по идентификатору, а не по индексу: фильтрация и
/// перестановка не должны его сдвигать (`docs/05-playlist.md` §1).
fn ensure_current(state: &mut AppState) -> Option<TrackId> {
    if let Some(track) = state.playlist.current() {
        return Some(track.id);
    }
    let id = state.playlist.items().first()?.id;
    state.playlist.set_current(id);
    Some(id)
}

/// Загрузить трек из плейлиста и подготовить следующий.
///
/// `Load` запускает трек с начала: отдельной команды `Play` для этого не
/// нужно — она возобновляет трек с паузы.
pub fn load_current(client: &mut AudioClient, state: &mut AppState) {
    let Some(id) = ensure_current(state) else {
        return;
    };
    let Some((path, known_duration)) = state
        .playlist
        .track(id)
        .map(|track| (track.path.clone(), track.duration))
    else {
        return;
    };
    let source = TrackSource::Path(path);
    // Продолжение с сохранённой точки: позиция из сессии — и только для того
    // трека, которому она принадлежит. Обычная загрузка начинается с нуля.
    let position = match state.resume_position.take() {
        Some((track, saved)) if track == id => saved,
        _ => Duration::ZERO,
    };
    // Сбрасываем параметры прежнего трека заранее: если новый не откроется,
    // интерфейс не покажет кодек/частоту/длительность предыдущей песни.
    state.duration = known_duration;
    state.codec = None;
    state.sample_rate = None;
    state.channels = None;
    state.underruns = 0;
    // Отсчёт прежнего трека больше не действует: движок начнёт счёт заново.
    // Прежняя позиция нужна, чтобы отличить отчёт нового трека от
    // запоздалого отчёта прежнего.
    state.previous_position = state.position;
    state.position = position;
    state.seek_target = None;
    state.track_switched = true;
    state.ended = false;
    // Позиция загрузки: движок сообщит о треке (`Event::Loaded`), и позиция
    // оттуда — та, с которой просили грузить.
    state.pending_load_position = Some(position);
    if let Err(error) = client.send(Command::Load { source, position }) {
        // Команда не доставлена — отчёта о новой позиции не будет.
        tracing::warn!("команда загрузки не доставлена: {error}");
        state.track_switched = false;
        state.pending_load_position = None;
    }
    prefetch_next(client, state);
}

/// Перемотать трек: команда движку и обновление состояния.
///
/// Позиция показывается сразу: отчёт движка придёт следующим тиком, а до
/// него интерфейс не должен показывать старую точку.
pub fn seek(client: &mut AudioClient, state: &mut AppState, position: Duration) {
    let position = clamp_to_duration(position, state.duration);
    state.position = position;
    state.seek_target = Some(position);
    if let Err(error) = client.send(Command::Seek { position }) {
        tracing::warn!("команда перемотки не доставлена: {error}");
        state.seek_target = None;
    }
}

/// Ограничить позицию длительностью трека.
///
/// Движок обрезает цель сам, но интерфейс должен показывать ту же точку,
/// что и движок, иначе отчёт о позиции будет «прыгать» (`docs/04-audio.md`,
/// §2).
fn clamp_to_duration(position: Duration, duration: Option<Duration>) -> Duration {
    match duration {
        Some(duration) if !duration.is_zero() => position.min(duration),
        _ => position,
    }
}

/// Включить или выключить звук.
///
/// Громкость при этом сохраняется: выключенному звуку уходит ноль, включённому
/// — прежняя громкость (`docs/02-ui-spec.md`, §2, P-15).
pub fn toggle_mute(client: &mut AudioClient, state: &mut AppState) {
    state.muted = !state.muted;
    apply_volume(client, state);
}

/// Изменить громкость на шаг.
///
/// Изменение громкости снимает mute: пользователь услышал, что ползунок
/// поехал, — значит, звук нужен (`docs/02-ui-spec.md`, §2, P-15).
pub fn set_volume(client: &mut AudioClient, state: &mut AppState, delta: f32) {
    set_volume_to(client, state, state.volume + delta);
}

/// Задать громкость по значению: 0.0…1.0.
///
/// Клик по дорожке громкости (P-15) — это изменение громкости, поэтому mute
/// снимается, как и при колесе (`docs/02-ui-spec.md`, §2, P-15).
pub fn set_volume_to(client: &mut AudioClient, state: &mut AppState, value: f32) {
    state.volume = value.clamp(0.0, 1.0);
    state.muted = false;
    // Громкость хранится в конфигурации (M5-R9, docs/06-persistence.md, §3).
    state.dirty = true;
    apply_volume(client, state);
}

/// Отправить движку громкость с учётом mute.
fn apply_volume(client: &mut AudioClient, state: &AppState) {
    let volume = if state.muted { 0.0 } else { state.volume };
    if let Err(error) = client.send(Command::SetVolume(volume)) {
        tracing::warn!("команда громкости не доставлена: {error}");
    }
}

/// Отправить движку состояние эквалайзера.
///
/// Команда уходит при каждом изменении: параметры колбэк читает сам
/// (`docs/04-audio.md`, §7).
pub fn apply_eq(client: &mut AudioClient, state: &AppState) {
    if let Err(error) = client.send(Command::SetEq { bands: state.eq }) {
        tracing::warn!("команда эквалайзера не доставлена: {error}");
    }
}

/// Синхронизировать включение анализатора спектра с состоянием (D8).
///
/// Желаемое включение — `!energy_saving && Playing && player_visible`.
/// Команда уходит только при изменении желаемого. При энергосбережении
/// значения сразу гасятся (полоса статична); в паузе/остановке они остаются
/// и плавно гаснут в `PlayerApp::update` через `decay_spectrum` (D8).
pub fn sync_spectrum(client: &mut AudioClient, state: &mut AppState, player_visible: bool) {
    let desired = !state.energy_saving && state.transport == Transport::Playing && player_visible;
    if state.spectrum_enabled == desired {
        return;
    }
    if let Err(error) = client.send(Command::SetSpectrum { enabled: desired }) {
        tracing::warn!("команда спектра не доставлена: {error}");
        return;
    }
    state.spectrum_enabled = desired;
    if !desired && state.energy_saving {
        state.spectrum = [0.0; SPECTRUM_BINS];
        state.spectrum_updated = Instant::now();
    }
}

/// Отправить `Prefetch` для следующего трека или отменить устаревший pre-roll,
/// если следующего трека больше нет.
pub(crate) fn prefetch_next(client: &mut AudioClient, state: &mut AppState) {
    let Some(next) = next_track(state) else {
        if let Err(error) = client.send(Command::CancelPrefetch) {
            tracing::warn!("команда отмены prefetch не доставлена: {error}");
        }
        return;
    };
    let Some(track) = state.playlist.track(next) else {
        return;
    };
    let source = TrackSource::Path(track.path.clone());
    if let Err(error) = client.send(Command::Prefetch { source }) {
        tracing::warn!("команда prefetch не доставлена: {error}");
    }
}

/// Переход к следующему треку: играющий трек и pre-roll для следующего за ним.
///
/// Движок перешёл на следующий трек сам (pre-roll успел), поэтому `Load` для
/// него не нужен: команда пришла бы для уже играющего трека и сбросила бы
/// отсчёт заново. Приложение только ведёт модель в порядок: назначает
/// играющим следующий трек, сбрасывает позицию и готовит pre-roll для трека
/// после него.
fn advance(client: &mut AudioClient, state: &mut AppState) {
    let Some(next) = next_track(state) else {
        // Список кончился: гарантированно останавливаем движок, даже если в
        // pre-roll оставался устаревший трек.
        let _ = client.send(Command::Stop);
        state.transport = Transport::Stopped;
        state.ended = false;
        return;
    };
    state.playlist.set_current(next);
    // Очередной трек из «играть следующим» сыгран: очередь расходуется (D2).
    state.prune_play_next();
    // Отсчёт прежнего трека больше не действует: движок начнёт счёт заново.
    // Прежняя позиция нужна, чтобы отличить отчёт нового трека от
    // запоздалого отчёта прежнего.
    state.previous_position = state.position;
    state.position = Duration::ZERO;
    state.seek_target = None;
    state.track_switched = true;
    // Готовим следующий за ним: он ляжет в pre-roll при следующем переходе.
    prefetch_next(client, state);
}
#[cfg(test)]
mod tests {
    use super::*;
    use gladplayer_audio::EqBands;
    use gladplayer_ui::i18n::{self, Language};
    use std::path::Path;

    /// Состояние с плейлистом из указанных треков.
    ///
    /// Играет первый трек: в очереди M1 текущим был первый элемент, а в
    /// модели играющий трек задаётся явно (`Playlist::current`).
    fn state_with_playlist(paths: &[&str]) -> AppState {
        let mut state = AppState::default();
        for path in paths {
            state.playlist.push(Path::new(path));
        }
        if let Some(first) = state.playlist.items().first() {
            state.playlist.set_current(first.id);
        }
        state
    }

    /// Отправленные команды загрузки с их источниками.
    fn sent_loads(client: &AudioClient) -> Vec<TrackSource> {
        client
            .sent_commands()
            .iter()
            .filter_map(|command| match command {
                Command::Load { source, .. } => Some(source.clone()),
                _ => None,
            })
            .collect()
    }

    /// Отправленные команды `Prefetch` с их источниками.
    fn sent_prefetches(client: &AudioClient) -> Vec<TrackSource> {
        client
            .sent_commands()
            .iter()
            .filter_map(|command| match command {
                Command::Prefetch { source } => Some(source.clone()),
                _ => None,
            })
            .collect()
    }

    /// Отправленные команды `SetSpectrum` с их признаком включения.
    fn sent_spectrum(client: &AudioClient) -> Vec<bool> {
        client
            .sent_commands()
            .iter()
            .filter_map(|command| match command {
                Command::SetSpectrum { enabled } => Some(*enabled),
                _ => None,
            })
            .collect()
    }

    /// Отправленные команды `SetEq` с их полосами.
    fn sent_eq(client: &AudioClient) -> Vec<EqBands> {
        client
            .sent_commands()
            .iter()
            .filter_map(|command| match command {
                Command::SetEq { bands } => Some(*bands),
                _ => None,
            })
            .collect()
    }

    /// После `apply_eq` клиент содержит команду с теми же полосами.
    #[test]
    fn apply_eq_sends_the_bands_to_the_engine() {
        let mut state = AppState::default();
        state.eq.enabled = true;
        state.eq.preamp_db = 3.0;
        state.eq.bands[4] = 6.0;
        let mut client = AudioClient::new_null();

        apply_eq(&mut client, &state);

        assert_eq!(sent_eq(&client), vec![state.eq]);
    }

    /// Желаемое включение спектра: игра + видимое окно + без энергосбережения (D8).
    #[test]
    fn sync_spectrum_follows_play_visibility_and_energy_saving() {
        let mut state = AppState {
            transport: Transport::Playing,
            ..AppState::default()
        };
        let mut client = AudioClient::new_null();

        sync_spectrum(&mut client, &mut state, true);
        assert_eq!(sent_spectrum(&client), vec![true]);
        assert!(state.spectrum_enabled);

        // Желаемое не менялось — повторно команда не уходит.
        sync_spectrum(&mut client, &mut state, true);
        assert_eq!(sent_spectrum(&client), vec![true]);

        // Энергосбережение: выключаем и гасим значения сразу.
        state.spectrum = [0.5; SPECTRUM_BINS];
        state.energy_saving = true;
        sync_spectrum(&mut client, &mut state, true);
        assert_eq!(sent_spectrum(&client), vec![true, false]);
        assert!(!state.spectrum_enabled);
        assert_eq!(state.spectrum, [0.0; SPECTRUM_BINS]);

        sync_spectrum(&mut client, &mut state, true);
        assert_eq!(sent_spectrum(&client), vec![true, false]);

        // Пауза и свёрнутое окно не включают анализатор; пауза не обнуляет
        // значения — их гасит `decay_spectrum` за ~1 с (D8).
        state.energy_saving = false;
        state.spectrum = [0.4; SPECTRUM_BINS];
        state.transport = Transport::Paused;
        sync_spectrum(&mut client, &mut state, true);
        assert_eq!(sent_spectrum(&client), vec![true, false]);
        assert_eq!(state.spectrum, [0.4; SPECTRUM_BINS]);

        state.transport = Transport::Playing;
        sync_spectrum(&mut client, &mut state, false);
        assert_eq!(sent_spectrum(&client), vec![true, false]);

        // Вернулись к игре в видимом окне — включаем.
        sync_spectrum(&mut client, &mut state, true);
        assert_eq!(sent_spectrum(&client), vec![true, false, true]);
        assert!(state.spectrum_enabled);
    }

    /// Позиция не откатывается назад без причины.
    #[test]
    fn stale_position_is_ignored() {
        let mut state = AppState {
            position: Duration::from_secs(30),
            ..AppState::default()
        };

        apply_position(Duration::from_secs(29), &mut state);

        assert_eq!(state.position, Duration::from_secs(30));
    }

    /// После перемотки принимается отчёт рядом с целью, устаревший — нет.
    #[test]
    fn position_after_seek_is_accepted() {
        let mut state = AppState {
            position: Duration::from_secs(60),
            seek_target: Some(Duration::from_secs(10)),
            ..AppState::default()
        };

        // Событие до перемотки: цель ещё не достигнута.
        apply_position(Duration::from_secs(59), &mut state);
        assert_eq!(state.position, Duration::from_secs(60));

        // Отчёт рядом с целью: перемотка состоялась.
        apply_position(Duration::from_millis(10_100), &mut state);
        assert_eq!(state.position, Duration::from_millis(10_100));
    }

    /// Новый трек начинает отсчёт заново.
    #[test]
    fn position_resets_after_track_switch() {
        let mut state = AppState {
            position: Duration::ZERO,
            previous_position: Duration::from_secs(180),
            track_switched: true,
            ..AppState::default()
        };

        apply_position(Duration::from_millis(50), &mut state);

        assert_eq!(state.position, Duration::from_millis(50));
        assert!(!state.track_switched);
    }

    /// После авто-перехода отчёт прежнего трека игнорируется, отчёт нового
    /// принимается как начало нового трека.
    #[test]
    fn position_after_auto_transition_follows_the_new_track() {
        let mut state = state_with_playlist(&["/music/one.mp3", "/music/two.mp3"]);
        state.position = Duration::from_secs(180);
        let mut client = AudioClient::new_null();

        apply_event(
            Event::TrackEnded {
                reason: EndReason::Eof,
            },
            &mut state,
            &mut client,
        );

        // Запоздалый отчёт прежнего трека: позиция нового не сдвигается.
        apply_position(Duration::from_secs(181), &mut state);
        assert_eq!(state.position, Duration::ZERO);
        assert!(state.track_switched);

        // Отчёт нового трека: он и есть начало.
        apply_position(Duration::from_millis(50), &mut state);
        assert_eq!(state.position, Duration::from_millis(50));
        assert!(!state.track_switched);
    }

    /// На конце трека приложение назначает играющим следующий трек и не
    /// грузит его: переход делает движок (`docs/04-audio.md`, §10).
    #[test]
    fn track_ended_advances_the_playlist_without_load() {
        let mut state = state_with_playlist(&["/music/one.mp3", "/music/two.mp3"]);
        let mut client = AudioClient::new_null();

        apply_event(
            Event::TrackEnded {
                reason: EndReason::Eof,
            },
            &mut state,
            &mut client,
        );

        assert_eq!(state.playlist.current_index(), Some(1));
        assert_eq!(state.position, Duration::ZERO);
        assert!(state.track_switched);
        assert!(
            sent_loads(&client).is_empty(),
            "переход делает движок: `Load` приложению не нужен"
        );
    }

    /// На конце трека приложение готовит pre-roll для трека после играющего.
    #[test]
    fn track_ended_prefetches_the_track_after_the_next_one() {
        let mut state =
            state_with_playlist(&["/music/one.mp3", "/music/two.mp3", "/music/three.mp3"]);
        let mut client = AudioClient::new_null();

        apply_event(
            Event::TrackEnded {
                reason: EndReason::Eof,
            },
            &mut state,
            &mut client,
        );

        assert_eq!(state.playlist.current_index(), Some(1));
        assert_eq!(
            sent_prefetches(&client),
            vec![TrackSource::Path("/music/three.mp3".into())]
        );
    }

    /// Движок встал на границе треков: следующий трек грузится явно.
    #[test]
    fn stopped_loads_the_next_track_explicitly() {
        let mut state = state_with_playlist(&["/music/one.mp3", "/music/two.mp3"]);
        let mut client = AudioClient::new_null();

        // Движок сообщил о конце трека и встал: pre-roll не успел.
        apply_event(
            Event::TrackEnded {
                reason: EndReason::Eof,
            },
            &mut state,
            &mut client,
        );
        apply_event(
            Event::StateChanged(Transport::Stopped),
            &mut state,
            &mut client,
        );

        assert_eq!(state.playlist.current_index(), Some(1));
        assert_eq!(
            sent_loads(&client),
            vec![TrackSource::Path("/music/two.mp3".into())]
        );
    }

    /// Список кончился: следующего трека нет — грузить нечего.
    #[test]
    fn stopped_at_the_end_of_the_playlist_loads_nothing() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        let mut client = AudioClient::new_null();

        apply_event(
            Event::TrackEnded {
                reason: EndReason::Eof,
            },
            &mut state,
            &mut client,
        );
        apply_event(
            Event::StateChanged(Transport::Stopped),
            &mut state,
            &mut client,
        );

        assert_eq!(state.transport, Transport::Stopped);
        assert!(sent_loads(&client).is_empty());
    }

    /// Пользовательский стоп: движок встал, но следующий трек не грузится.
    #[test]
    fn user_stop_does_not_load_the_next_track() {
        let mut state = state_with_playlist(&["/music/one.mp3", "/music/two.mp3"]);
        let mut client = AudioClient::new_null();

        apply_event(
            Event::StateChanged(Transport::Stopped),
            &mut state,
            &mut client,
        );

        assert!(sent_loads(&client).is_empty());
    }

    /// Ключи ошибок есть в обеих таблицах строк (INV-9).
    #[test]
    fn error_keys_are_translated() {
        let errors = [
            AudioError::DeviceUnavailable,
            AudioError::Open("файла нет".to_owned()),
            AudioError::UnsupportedFormat("что-то".to_owned()),
            AudioError::Decode("сбой".to_owned()),
            AudioError::Resample("сбой".to_owned()),
            AudioError::Device("сбой".to_owned()),
        ];
        for error in errors {
            let key = error_key(&error);
            for language in [Language::Ru, Language::En] {
                let text = i18n::t_for(language, key);
                assert_ne!(text, key, "ключа {key} нет в таблице {language:?}");
            }
        }
    }

    /// Цель перемотки ограничена длительностью трека.
    #[test]
    fn seek_target_is_clamped_to_duration() {
        let position = clamp_to_duration(Duration::from_secs(100), Some(Duration::from_secs(10)));
        assert_eq!(position, Duration::from_secs(10));
    }

    /// Событие загрузки приносит длительность и кодек трека.
    ///
    /// Движок шлёт `Loaded` на каждый трек — и при явной загрузке, и при
    /// авто-переходе по pre-roll. Пока события не было, в интерфейсе оставались
    /// длительность и кодек прежнего трека, хотя играл уже следующий
    /// (`docs/04-audio.md`, §5; спека M1, §12).
    #[test]
    fn the_loaded_event_updates_the_duration_and_the_codec() {
        let mut state = AppState {
            duration: Some(Duration::from_secs(30)),
            codec: Some("wav".to_owned()),
            ..AppState::default()
        };
        let mut client = AudioClient::new_null();

        apply_event(
            Event::Loaded {
                duration: Some(Duration::from_secs(180)),
                sample_rate: 44_100,
                channels: 2,
                codec: "flac",
            },
            &mut state,
            &mut client,
        );

        assert_eq!(state.duration, Some(Duration::from_secs(180)));
        assert_eq!(state.codec.as_deref(), Some("flac"));
    }

    /// Успешная загрузка сбрасывает ошибку предыдущего трека (D7).
    #[test]
    fn the_loaded_event_clears_a_previous_error() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        state.error = Some(AppError::new("player.error.device"));
        let mut client = AudioClient::new_null();

        apply_event(
            Event::Loaded {
                duration: Some(Duration::from_secs(180)),
                sample_rate: 44_100,
                channels: 2,
                codec: "flac",
            },
            &mut state,
            &mut client,
        );

        assert!(state.error.is_none(), "ошибка должна сброситься загрузкой");
    }

    /// Длительность из движка попадает в трек плейлиста.
    ///
    /// Тег длительности может её не содержать: тогда время восстанавливается
    /// при первом воспроизведении (`docs/05-playlist.md`, §3).
    #[test]
    fn the_loaded_event_writes_the_duration_into_the_track() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        let mut client = AudioClient::new_null();
        let id = state.playlist.current().expect("играющий трек").id;

        apply_event(
            Event::Loaded {
                duration: Some(Duration::from_secs(180)),
                sample_rate: 44_100,
                channels: 2,
                codec: "flac",
            },
            &mut state,
            &mut client,
        );

        let track = state.playlist.track(id).expect("трек в списке");
        assert_eq!(track.duration, Some(Duration::from_secs(180)));
    }

    /// Длительность из движка не затирает ту, что уже известна.
    ///
    /// Длительность из тега точнее: движок дописывает её только тогда,
    /// когда её ещё нет (спека вехи §5.3).
    #[test]
    fn the_loaded_event_keeps_a_known_duration() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        let mut client = AudioClient::new_null();
        let id = state.playlist.current().expect("играющий трек").id;
        state
            .playlist
            .track_mut(id)
            .expect("трек в списке")
            .duration = Some(Duration::from_secs(90));

        apply_event(
            Event::Loaded {
                duration: Some(Duration::from_secs(180)),
                sample_rate: 44_100,
                channels: 2,
                codec: "flac",
            },
            &mut state,
            &mut client,
        );

        let track = state.playlist.track(id).expect("трек в списке");
        assert_eq!(track.duration, Some(Duration::from_secs(90)));
    }

    /// После авто-перехода сведения о треке — от нового трека.
    ///
    /// Порядок событий на стыке: `TrackEnded` прежнего трека, затем `Loaded`
    /// нового (`docs/04-audio.md`, §5). Длительность и кодек в интерфейсе
    /// должны описывать новый трек, а отсчёт — с нуля.
    #[test]
    fn the_loaded_event_after_the_auto_transition_describes_the_new_track() {
        let mut state = state_with_playlist(&["/music/one.mp3", "/music/two.mp3"]);
        state.duration = Some(Duration::from_secs(30));
        state.codec = Some("mp3".to_owned());
        state.position = Duration::from_secs(30);
        let mut client = AudioClient::new_null();

        apply_event(
            Event::TrackEnded {
                reason: EndReason::Eof,
            },
            &mut state,
            &mut client,
        );
        apply_event(
            Event::Loaded {
                duration: Some(Duration::from_secs(212)),
                sample_rate: 48_000,
                channels: 2,
                codec: "flac",
            },
            &mut state,
            &mut client,
        );

        assert_eq!(state.playlist.current_index(), Some(1));
        assert_eq!(state.duration, Some(Duration::from_secs(212)));
        assert_eq!(state.codec.as_deref(), Some("flac"));
        assert_eq!(state.position, Duration::ZERO);
    }

    /// Файлы командной строки играют сразу: первый кадр грузит трек, ждать
    /// кнопки play не нужно (`docs/05-playlist.md`, §2).
    #[test]
    fn the_startup_request_loads_the_track() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        state.play_requested = true;
        let mut client = AudioClient::new_null();

        client.pump(&mut state);

        assert!(!state.play_requested, "запрос запуска одноразовый");
        assert_eq!(
            sent_loads(&client),
            vec![TrackSource::Path("/music/one.mp3".into())]
        );
    }

    /// Воспроизведение продолжается с сохранённой точки: позиция из сессии
    /// уходит в движок вместе с загрузкой трека.
    #[test]
    fn the_resume_position_is_used_for_the_first_load() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        let id = state.playlist.current().expect("играющий трек").id;
        state.resume_position = Some((id, Duration::from_secs(30)));
        let mut client = AudioClient::new_null();

        load_current(&mut client, &mut state);

        let positions: Vec<Duration> = client
            .sent_commands()
            .iter()
            .filter_map(|command| match command {
                Command::Load { position, .. } => Some(*position),
                _ => None,
            })
            .collect();
        assert_eq!(
            positions,
            vec![Duration::from_secs(30)],
            "трек грузится с сохранённой точки"
        );
        assert_eq!(state.position, Duration::from_secs(30));
        assert_eq!(
            state.resume_position, None,
            "позиция продолжения одноразовая"
        );
    }

    /// Позиция из сессии достаётся только своему треку: пользователь мог
    /// выбрать другой до нажатия play.
    #[test]
    fn the_resume_position_belongs_to_its_track_only() {
        let mut state = state_with_playlist(&["/music/one.mp3", "/music/two.mp3"]);
        let first = state.playlist.items()[0].id;
        state.resume_position = Some((first, Duration::from_secs(30)));
        // Пользователь выбрал другой трек.
        let second = state.playlist.items()[1].id;
        state.playlist.set_current(second);
        let mut client = AudioClient::new_null();

        load_current(&mut client, &mut state);

        let positions: Vec<Duration> = client
            .sent_commands()
            .iter()
            .filter_map(|command| match command {
                Command::Load { position, .. } => Some(*position),
                _ => None,
            })
            .collect();
        assert_eq!(
            positions,
            vec![Duration::ZERO],
            "чужой трек грузится с нуля"
        );
    }

    /// Отчёт о загрузке трека не обнуляет позицию: при продолжении с
    /// сохранённой точки отсчёт идёт от неё.
    #[test]
    fn the_loaded_event_keeps_the_load_position() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        state.pending_load_position = Some(Duration::from_secs(30));
        let mut client = AudioClient::new_null();

        apply_event(
            Event::Loaded {
                duration: Some(Duration::from_secs(180)),
                sample_rate: 44_100,
                channels: 2,
                codec: "flac",
            },
            &mut state,
            &mut client,
        );

        assert_eq!(state.position, Duration::from_secs(30));
    }

    /// «Играть следующим»: очередь идёт раньше порядка плейлиста и
    /// расходуется при переходе (D2).
    #[test]
    fn play_next_plays_before_the_playlist_order() {
        let mut state =
            state_with_playlist(&["/music/one.mp3", "/music/two.mp3", "/music/three.mp3"]);
        let third = state.playlist.items()[2].id;
        state.enqueue_play_next(third);
        let mut client = AudioClient::new_null();

        apply_event(
            Event::TrackEnded {
                reason: EndReason::Eof,
            },
            &mut state,
            &mut client,
        );

        assert_eq!(state.playlist.current().map(|track| track.id), Some(third));
        assert!(state.play_next.is_empty(), "очередь израсходована");
        assert!(
            sent_prefetches(&client).is_empty(),
            "третий — последний: pre-roll следующего не нужен"
        );
    }

    /// Событие спектра обновляет бины и время обновления (M4-5).
    #[test]
    fn spectrum_event_updates_the_state() {
        let mut state = AppState {
            spectrum_updated: Instant::now() - Duration::from_secs(10),
            ..AppState::default()
        };
        let before = state.spectrum_updated;
        let mut bins = [0.0_f32; gladplayer_audio::SPECTRUM_BINS];
        bins[7] = 0.75;
        let mut client = AudioClient::new_null();

        apply_event(Event::Spectrum { bins }, &mut state, &mut client);

        assert_eq!(state.spectrum, bins);
        assert!(state.spectrum_updated > before);
    }

    /// Очередь не дублирует трек и не принимает текущий (D2).
    #[test]
    fn play_next_is_not_duplicated_and_skips_the_current_track() {
        let mut state =
            state_with_playlist(&["/music/one.mp3", "/music/two.mp3", "/music/three.mp3"]);
        let first = state.playlist.items()[0].id;
        let second = state.playlist.items()[1].id;

        state.enqueue_play_next(first);
        state.enqueue_play_next(second);
        state.enqueue_play_next(second);

        assert_eq!(
            state.play_next.iter().copied().collect::<Vec<_>>(),
            vec![second]
        );
    }

    /// Изменение очереди перенаправляет `Prefetch` на новый следующий трек.
    #[test]
    fn prefetch_follows_the_play_next_queue() {
        let mut state =
            state_with_playlist(&["/music/one.mp3", "/music/two.mp3", "/music/three.mp3"]);
        let third = state.playlist.items()[2].id;
        state.enqueue_play_next(third);
        let mut client = AudioClient::new_null();

        prefetch_next(&mut client, &mut state);

        assert_eq!(
            sent_prefetches(&client),
            vec![TrackSource::Path("/music/three.mp3".into())]
        );
        assert_eq!(
            state.play_next.iter().copied().collect::<Vec<_>>(),
            vec![third],
            "prefetch не расходует очередь"
        );
    }

    /// Удалённый из плейлиста трек выпадает из очереди (D2).
    #[test]
    fn removed_track_drops_from_the_play_next_queue() {
        let mut state =
            state_with_playlist(&["/music/one.mp3", "/music/two.mp3", "/music/three.mp3"]);
        let second = state.playlist.items()[1].id;
        state.enqueue_play_next(second);
        state.playlist.select(second);

        state.remove_selected();

        assert!(
            state.play_next.is_empty(),
            "удалённый трек выпал из очереди"
        );
    }

    /// `skip_next` выбирает следующий трек, назначает его текущим и грузит.
    #[test]
    fn skip_next_moves_to_the_next_track_and_loads_it() {
        let mut state = state_with_playlist(&["/music/one.mp3", "/music/two.mp3"]);
        let mut client = AudioClient::new_null();

        assert!(skip_next(&mut client, &mut state));

        assert_eq!(state.playlist.current_index(), Some(1));
        assert_eq!(
            sent_loads(&client),
            vec![TrackSource::Path("/music/two.mp3".into())]
        );
    }

    /// Тогглы правил воспроизведения помечают состояние несохранённым:
    /// конфигурация перезаписывается при ближайшей записи (M5-R8,
    /// docs/06-persistence.md, §3).
    #[test]
    fn playback_toggles_mark_the_state_dirty() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        let mut client = AudioClient::new_null();

        assert!(!state.dirty);

        toggle_shuffle(&mut client, &mut state);
        assert!(state.dirty, "toggle_shuffle: состояние помечено");
        state.dirty = false;

        cycle_repeat(&mut client, &mut state);
        assert!(state.dirty, "cycle_repeat: состояние помечено");
        state.dirty = false;

        set_volume_to(&mut client, &mut state, 0.5);
        assert!(state.dirty, "set_volume_to: состояние помечено");
    }

    /// На последнем треке в конце списка `skip_next` ничего не меняет.
    #[test]
    fn skip_next_at_the_end_does_nothing() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        let mut client = AudioClient::new_null();

        assert!(!skip_next(&mut client, &mut state));

        assert_eq!(state.playlist.current_index(), Some(0));
        assert!(sent_loads(&client).is_empty());
    }

    /// В перемешанном порядке `skip_previous` идёт по истории переходов.
    #[test]
    fn skip_previous_uses_history_in_shuffle() {
        let mut state =
            state_with_playlist(&["/music/one.mp3", "/music/two.mp3", "/music/three.mp3"]);
        let two = state.playlist.items()[1].id;
        let three = state.playlist.items()[2].id;
        state.playlist.set_current(two);
        state.playlist.set_current(three);
        state.policy.shuffle = true;
        let mut client = AudioClient::new_null();

        assert!(skip_previous(&mut client, &mut state));

        assert_eq!(state.playlist.current_index(), Some(1));
        assert_eq!(
            sent_loads(&client),
            vec![TrackSource::Path("/music/two.mp3".into())]
        );
    }

    /// `toggle_play`: из остановки грузит трек, из игры — пауза, с паузы — игра.
    #[test]
    fn toggle_play_from_stopped_loads_current() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        let mut client = AudioClient::new_null();
        toggle_play(&mut client, &mut state);
        assert_eq!(
            sent_loads(&client),
            vec![TrackSource::Path("/music/one.mp3".into())]
        );

        state.transport = Transport::Playing;
        let mut client = AudioClient::new_null();
        toggle_play(&mut client, &mut state);
        assert!(
            client
                .sent_commands()
                .iter()
                .any(|command| matches!(command, Command::Pause))
        );

        state.transport = Transport::Paused;
        let mut client = AudioClient::new_null();
        toggle_play(&mut client, &mut state);
        assert!(
            client
                .sent_commands()
                .iter()
                .any(|command| matches!(command, Command::Play))
        );
    }

    /// `play` идемпотентен, `pause` действует только при воспроизведении.
    #[test]
    fn play_is_idempotent_and_pause_only_stops_playing() {
        let mut state = state_with_playlist(&["/music/one.mp3"]);
        state.transport = Transport::Playing;
        let mut client = AudioClient::new_null();
        play(&mut client, &mut state);
        assert!(
            client.sent_commands().is_empty(),
            "play при игре ничего не шлёт"
        );

        state.transport = Transport::Paused;
        let mut client = AudioClient::new_null();
        pause(&mut client, &mut state);
        assert!(
            client.sent_commands().is_empty(),
            "pause при паузе ничего не шлёт"
        );

        state.transport = Transport::Stopped;
        let mut client = AudioClient::new_null();
        pause(&mut client, &mut state);
        assert!(
            client.sent_commands().is_empty(),
            "pause при остановке ничего не шлёт"
        );

        state.transport = Transport::Paused;
        let mut client = AudioClient::new_null();
        play(&mut client, &mut state);
        assert!(
            client
                .sent_commands()
                .iter()
                .any(|command| matches!(command, Command::Play))
        );

        state.transport = Transport::Playing;
        let mut client = AudioClient::new_null();
        pause(&mut client, &mut state);
        assert!(
            client
                .sent_commands()
                .iter()
                .any(|command| matches!(command, Command::Pause))
        );

        let mut state = state_with_playlist(&["/music/one.mp3"]);
        let mut client = AudioClient::new_null();
        play(&mut client, &mut state);
        assert_eq!(
            sent_loads(&client),
            vec![TrackSource::Path("/music/one.mp3".into())]
        );
    }
}
