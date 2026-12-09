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

use std::time::Duration;

use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::{AudioError, EndReason, Event, Transport};
use gladplayer_audio::{Command, TrackSource};
use gladplayer_library::RepeatMode;
use gladplayer_ui::i18n;

use crate::state::AppState;

/// Допуск отчёта о позиции после перемотки.
///
/// Движок считает позицию от цели перемотки (`docs/04-audio.md`, §2), но
/// отчёт приходит следующим тиком, а в очередь к тому времени могли попасть
/// события, случившиеся до перемотки. Допуск отделяет «догнал» от «устарело».
const SEEK_TOLERANCE: Duration = Duration::from_secs(1);

/// Обёртка над движком для приложения.
///
/// Клиент живёт между кадрами: команда уходит в движок, события приходят
/// обратно и применяются к состоянию (INV-5).
pub struct AudioClient {
    /// Движок; `None` — клиент без устройства вывода.
    engine: Option<Engine>,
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
        Ok(Self {
            engine: Some(Engine::start(backend)?),
        })
    }

    /// Клиент без устройства вывода: команды принимаются и отбрасываются.
    ///
    /// Нужен, чтобы приложение запускалось на машине без звуковой карты
    /// (CI, тесты).
    pub fn new_null() -> Self {
        Self { engine: None }
    }

    /// Отправить команду. Ошибка — команда не доставлена.
    pub fn send(&mut self, command: Command) -> Result<(), AudioError> {
        match self.engine.as_mut() {
            Some(engine) => engine.send(command),
            None => Ok(()),
        }
    }

    /// Забрать события и применить их к состоянию.
    ///
    /// Вызывается в цикле кадра; блокировки нет — `try_recv` (INV-4).
    pub fn pump(&mut self, state: &mut AppState) {
        let Some(events) = self.engine.as_mut().map(Engine::pump_events) else {
            return;
        };
        // `pump_events` забирает всю очередь: события не копятся и не теряются
        // (`docs/03-architecture.md`, §3).
        for event in events {
            apply_event(event, state, self);
        }
    }
}

/// Применить событие к состоянию.
fn apply_event(event: Event, state: &mut AppState, client: &mut AudioClient) {
    match event {
        Event::Position(position) => apply_position(position, state),
        Event::StateChanged(transport) => {
            state.transport = transport;
            if transport == Transport::Stopped && state.ended {
                // Движок встал на границе треков: следующего трека в pre-roll
                // не оказалось — грузим его явно (`docs/04-audio.md`, §10).
                state.ended = false;
                load_current(client, state);
            }
        }
        Event::Loaded {
            duration, codec, ..
        } => {
            state.duration = duration;
            state.codec = Some(codec.to_owned());
            // Новый трек — отсчёт с нуля (INV-5).
            state.position = Duration::ZERO;
            state.seek_target = None;
            state.track_switched = false;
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
            state.underruns = count;
            // Счётчик прерываний заменяет подзаголовок окна проигрывателя
            // (`docs/02-ui-spec.md`, P-2). Число — не переводимая строка:
            // подпись переводится, число подставляется (INV-9).
            state.subtitle = if count > 0 {
                Some(format!("{}: {}", i18n::t("player.underruns"), count))
            } else {
                None
            };
        }
        Event::DeviceLost => {
            state.error = Some(i18n::t("player.error.device"));
        }
        Event::Error(error) => {
            // Текст ошибки движка — в лог; в интерфейс — локализованный ключ
            // (INV-9, спека M1, §6).
            tracing::warn!("ошибка аудио-движка: {error}");
            state.error = Some(i18n::t(error_key(&error)));
            // Ошибка означает, что отчёта о новой позиции не будет: ждать
            // бессмысленно.
            state.seek_target = None;
            state.track_switched = false;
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
/// порядке воспроизведения не знает. Шффл — это перетасованный заранее
/// порядок в очереди, поэтому на выбор следующего трека он не влияет.
pub fn next_index(state: &AppState) -> Option<usize> {
    if state.queue.is_empty() {
        return None;
    }
    if state.policy.repeat == RepeatMode::One {
        return Some(state.queue_index);
    }
    let next = state.queue_index + 1;
    if next < state.queue.len() {
        return Some(next);
    }
    match state.policy.repeat {
        RepeatMode::All => Some(0),
        _ => None,
    }
}

/// Загрузить трек из очереди и подготовить следующий.
///
/// `Load` запускает трек с начала: отдельной команды `Play` для этого не
/// нужно — она возобновляет трек с паузы.
pub fn load_current(client: &mut AudioClient, state: &mut AppState) {
    let Some(entry) = state.queue.get(state.queue_index) else {
        return;
    };
    let source = TrackSource::Path(entry.path.clone());
    // Отсчёт прежнего трека больше не действует: движок начнёт счёт заново.
    // Прежняя позиция нужна, чтобы отличить отчёт нового трека от
    // запоздалого отчёта прежнего.
    state.previous_position = state.position;
    state.position = Duration::ZERO;
    state.seek_target = None;
    state.track_switched = true;
    state.ended = false;
    if let Err(error) = client.send(Command::Load {
        source,
        position: Duration::ZERO,
    }) {
        // Команда не доставлена — отчёта о новой позиции не будет.
        tracing::warn!("команда загрузки не доставлена: {error}");
        state.track_switched = false;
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

/// Отправить `Prefetch` для следующего трека: он ляжет в pre-roll-кольцо и
/// даст переход без паузы.
fn prefetch_next(client: &mut AudioClient, state: &mut AppState) {
    let Some(next) = next_index(state) else {
        return;
    };
    let Some(entry) = state.queue.get(next) else {
        return;
    };
    let source = TrackSource::Path(entry.path.clone());
    if let Err(error) = client.send(Command::Prefetch { source }) {
        tracing::warn!("команда prefetch не доставлена: {error}");
    }
}

/// Переход к следующему треку: индекс и pre-roll для следующего за ним.
///
/// Движок перешёл на следующий трек сам (pre-roll успел), поэтому `Load` для
/// него не нужен: команда пришла бы для уже играющего трека и сбросила бы
/// отсчёт заново. Приложение только ведёт модель в порядок: сдвигает индекс,
/// сбрасывает позицию и готовит pre-roll для трека после него.
fn advance(client: &mut AudioClient, state: &mut AppState) {
    let Some(next) = next_index(state) else {
        // Очередь кончилась: воспроизведение останавливается.
        state.transport = Transport::Stopped;
        state.ended = false;
        return;
    };
    state.queue_index = next;
    state.queue.set_current(next);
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
