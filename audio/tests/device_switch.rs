//! Смена устройства вывода: движок остаётся рабочим, позиция переносится.

use std::time::{Duration, Instant};

use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::Event;
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::{Command, TrackSource};

/// Окно ожидания условия: щедрое, чтобы тест не зависел от планировщика ОС.
const WAIT: Duration = Duration::from_secs(3);

/// Шаг опроса при ожидании условия.
const POLL: Duration = Duration::from_millis(5);

/// Порог позиции: она должна пройти начало отсчёта, иначе позиция не идёт.
const POSITION_FLOOR: Duration = Duration::from_millis(50);

/// Длительность трека-тишины: длиннее окна теста, чтобы трек не кончился.
const TRACK: Duration = Duration::from_secs(30);

/// Имя устройства, которого нет: воркер пройдёт три попытки с паузой.
const MISSING_DEVICE: &str = "no-such-device";

/// Порог, за которым смена устройства считается блокировкой UI-потока.
const SWITCH_BUDGET: Duration = Duration::from_millis(100);

/// Дождаться выполнения условия, но не дольше `WAIT`.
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

/// Событие загрузки трека пришло?
fn loaded(engine: &mut Engine) -> bool {
    engine
        .pump_events()
        .iter()
        .any(|event| matches!(event, Event::Loaded { .. }))
}

#[test]
fn switching_device_keeps_position() {
    // Режим `realtime`: в режиме `fast` колбэк вычитывает кольцо мгновенно и
    // позиция не соответствует реальному времени.
    let mut engine =
        Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился");
    engine
        .send(Command::Load {
            source: TrackSource::Silent { duration: TRACK },
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    wait_until(|| loaded(&mut engine), "трек не загрузился");

    // Позиция поехала.
    wait_until(
        || engine.position() >= POSITION_FLOOR,
        "позиция не двигается",
    );
    let before = engine.position();
    // События до смены устройства вычищены: следующая загрузка — это
    // восстановление трека в новом потоке.
    engine.pump_events();

    // Имя `null` включает null-бэкенд независимо от переменной окружения
    // (`SLATE_AUDIO_NULL`): в тесте переменную окружения выставить нельзя —
    // в edition 2024 `std::env::set_var` — `unsafe`, а `unsafe_code = forbid`.
    engine
        .send(Command::SetOutput {
            device: Some("null".to_owned()),
        })
        .expect("команда принята");

    // Трек восстановлен в новом потоке: команда дошла до декодера, канал
    // команд пережил перезапуск потока.
    wait_until(
        || loaded(&mut engine),
        "трек не восстановился после смены устройства",
    );

    // Отчётная позиция перенесена в новый поток: она не откатывается к нулю.
    let reported = engine.position();
    assert!(
        reported >= before,
        "отчётная позиция сбросилась при смене устройства: было {before:?}, стало {reported:?}"
    );
    // Счётчик продолжает идти: после смены устройства позиция не стоит, а
    // растёт дальше — перенос позиции не должен означить остановку звука.
    wait_until(
        || engine.position() > reported,
        "позиция остановилась при смене устройства",
    );
    // Звук продолжается с той же позиции: декодер перемотан на сохранённую
    // точку, поэтому позиция звука (кадры от начала файла) не откатывается
    // к нулю. Проверка идёт после ожидания нового тика позиции: до него
    // счётчик ещё держит значение старого потока.
    let sound = engine.track_position();
    assert!(
        sound >= before,
        "звук переоткрылся с начала: позиция звука {sound:?}, было {before:?}"
    );
}

#[test]
fn second_switch_is_rejected_while_the_first_is_running() {
    let mut engine =
        Engine::start(Box::new(NullBackend::new(NullMode::Fast))).expect("движок запустился");
    engine
        .send(Command::SetOutput {
            device: Some("null".to_owned()),
        })
        .expect("команда принята");
    // Второе переключение отклоняется: иначе потерялся бы результат первого.
    let second = engine.send(Command::SetOutput { device: None });
    assert!(
        second.is_err(),
        "второе переключение принято, хотя первое ещё идёт"
    );
}

#[test]
fn set_output_does_not_block_the_caller() {
    let mut engine =
        Engine::start(Box::new(NullBackend::new(NullMode::Fast))).expect("движок запустился");
    // Устройства с таким именем нет: воркер пройдёт три попытки с паузой
    // 200 мс (`docs/04-audio.md`, §4) — но ждать должна не UI-память.
    let started = Instant::now();
    engine
        .send(Command::SetOutput {
            device: Some(MISSING_DEVICE.to_owned()),
        })
        .expect("команда принята");
    let elapsed = started.elapsed();
    // Порог щедрый: он ловит именно блокировку UI-потока (сотни
    // миллисекунд), а не микросекундные колебания планировщика.
    assert!(
        elapsed < SWITCH_BUDGET,
        "смена устройства заблокировала UI-поток на {elapsed:?}"
    );
}
