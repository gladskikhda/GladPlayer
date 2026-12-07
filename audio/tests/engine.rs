//! Движок: загрузка трека, prefill, воспроизведение и остановка.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::{Event, Transport};
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::{Command, TrackSource};

/// Окно ожидания события: щедрое, чтобы тест не зависел от планировщика ОС.
const WAIT: Duration = Duration::from_secs(3);

/// Шаг опроса при ожидании события.
const POLL: Duration = Duration::from_millis(5);

/// Порог позиции: она должна пройти первое заполнение кольца
/// (4096 кадров ≈ 85 мс), иначе блок из кольца выпал.
const POSITION_FLOOR: Duration = Duration::from_millis(200);

/// Длительность трека-тишины в тестах.
const TRACK: Duration = Duration::from_secs(5);

/// Окно наблюдения за позицией: за это время корректная позиция не может
/// обогнать длительность трека.
const WATCH: Duration = Duration::from_secs(1);

/// Движок на null-бэкенде реального времени.
fn engine() -> Engine {
    // Режим `realtime`: в режиме `fast` колбэк вычитывает кольцо мгновенно и
    // позиция не соответствует реальному времени.
    Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился")
}

/// Команда загрузки трека-тишины.
fn load(duration: Duration) -> Command {
    Command::Load {
        source: TrackSource::Silent { duration },
        position: Duration::ZERO,
    }
}

/// Забрать все накопленные события.
fn drain(engine: &Engine) -> Vec<Event> {
    let mut events = Vec::new();
    while let Ok(event) = engine.events().try_recv() {
        events.push(event);
    }
    events
}

/// Дождаться выполнения условия, но не дольше `WAIT`.
///
/// Окно щедрое (3 с): перегруженный раннер может отложить поток, и тест не
/// должен падать из-за планировщика ОС. Шаг опроса короткий, поэтому на
/// нормальной машине ожидание короткое.
fn wait_until(mut condition: impl FnMut() -> bool, what: &str) {
    let deadline = Instant::now() + WAIT;
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "{what} не выполнилось за {WAIT:?}"
        );
        std::thread::sleep(POLL);
    }
}

#[test]
fn load_plays_and_stop_resets_position() {
    let mut engine = engine();
    engine.send(load(TRACK)).expect("команда принята");

    let mut playing = false;
    let mut position = Duration::ZERO;
    wait_until(
        || {
            for event in drain(&engine) {
                match event {
                    Event::StateChanged(Transport::Playing) => playing = true,
                    Event::Position(value) => position = value,
                    _ => {}
                }
            }
            playing && position > POSITION_FLOOR
        },
        "движок должен перейти в Playing и двигать позицию",
    );

    engine.send(Command::Stop).expect("команда принята");
    let mut stopped = false;
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::StateChanged(Transport::Stopped) = event {
                    stopped = true;
                }
            }
            stopped
        },
        "stop не перевёл транспорт в Stopped",
    );

    // После стопа позиция — ноль: счётчик кадров сброшен.
    let mut position = None;
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::Position(value) = event {
                    position = Some(value);
                }
            }
            position.is_some()
        },
        "движок должен прислать позицию после стопа",
    );
    assert_eq!(
        position,
        Some(Duration::ZERO),
        "после стопа позиция должна быть нулевой"
    );
}

#[test]
fn load_waits_for_prefill_before_playing() {
    let mut engine = engine();
    engine.send(load(TRACK)).expect("команда принята");

    let mut states = Vec::new();
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::StateChanged(state) = event {
                    states.push(state);
                }
            }
            states.contains(&Transport::Playing)
        },
        "состояние не перешло в Playing",
    );

    // Первым состоянием транспорта идёт Loading: звук ещё не играет.
    let loading = states.iter().position(|state| *state == Transport::Loading);
    let playing = states.iter().position(|state| *state == Transport::Playing);
    assert!(loading.is_some(), "состояние не прошло через Loading");
    assert!(loading < playing, "Loading должен предшествовать Playing");
}

#[test]
fn position_never_exceeds_track_duration() {
    // Короткий трек: корректная позиция за окно наблюдения его не обгонит.
    let duration = Duration::from_secs(2);
    let mut engine = engine();
    engine.send(load(duration)).expect("команда принята");

    let mut position = Duration::ZERO;
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::Position(value) = event {
                    position = value;
                }
            }
            position > Duration::ZERO
        },
        "позиция не двигается",
    );

    // Счётчик `decoded` растёт только по фактически записанным в кольцо
    // кадрам: неудачная запись не должна двигать позицию (docs/04-audio.md, §2).
    let deadline = Instant::now() + WATCH;
    while Instant::now() < deadline {
        for event in drain(&engine) {
            if let Event::Position(value) = event {
                position = value;
            }
        }
        assert!(
            position <= duration,
            "позиция {position:?} больше длительности трека {duration:?}: \
             счётчик decoded растёт при неудачной записи в кольцо"
        );
        std::thread::sleep(POLL);
    }
}

#[test]
fn load_of_unsupported_path_reports_error() {
    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Path(PathBuf::from("missing.mp3")),
            position: Duration::ZERO,
        })
        .expect("команда принята");

    let mut failed = false;
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::Error(_) = event {
                    failed = true;
                }
            }
            failed
        },
        "движок должен сообщить об ошибке",
    );
}
