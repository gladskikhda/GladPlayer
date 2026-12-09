//! Смена устройства вывода: движок остаётся рабочим, позиция переносится.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::{EndReason, Event};
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::output::select_backend;
use gladplayer_audio::{Command, TrackSource};

/// Окно ожидания условия: щедрое, чтобы тест не зависел от планировщика ОС.
const WAIT: Duration = Duration::from_secs(3);

/// Шаг опроса при ожидании условия.
const POLL: Duration = Duration::from_millis(5);

/// Порог позиции: она должна пройти начало отсчёта, иначе позиция не идёт.
const POSITION_FLOOR: Duration = Duration::from_millis(50);

/// Окно ожидания позиции: щедрое, потому что позиция движется со скоростью,
/// с какой устройство вывода забирает кадры. Null-бэкенд в режиме `realtime`
/// держит темп реального времени, но на загруженном CI-раннере этот темп
/// отстаёт от реального времени: секунда выдачи может набираться втрое
/// дольше, и общего окна `WAIT` в три секунды не хватает.
const POSITION_WAIT: Duration = Duration::from_secs(30);

/// Длительность трека-тишины: длиннее окна теста, чтобы трек не кончился.
const TRACK: Duration = Duration::from_secs(30);

/// Сколько трек должен успеть проиграть до смены устройства: остаток тишины
/// после перемотки должен отличаться от полной длительности.
const PLAYED_BEFORE_SWITCH: Duration = Duration::from_secs(1);

/// Имя устройства, которого нет: воркер пройдёт три попытки с паузой.
const MISSING_DEVICE: &str = "no-such-device";

/// Порог, за которым смена устройства считается блокировкой UI-потока.
const SWITCH_BUDGET: Duration = Duration::from_millis(100);

/// Частота фикстуры, Гц.
const RATE: u32 = 44_100;
/// Число каналов фикстуры.
const CHANNELS: u16 = 2;
/// Частота тона фикстуры, Гц.
const TONE_HZ: f64 = 440.0;
/// Длина фикстуры, секунды.
const FIXTURE_SECONDS: f64 = 8.0;
/// Позиция перемотки перед сменой устройства, секунды: до конца трека
/// остаётся `REMAINDER`.
const SEEK_TARGET: f64 = 6.0;
/// Сколько остаётся до конца трека после перемотки.
const REMAINDER: Duration = Duration::from_secs(2);
/// Окно ожидания конца трека: это страховка от зависания, а не мера.
/// Настоящая мера — отношение хвоста к полному треку: темп звука зависит от
/// машины, а отношение — нет.
const END_WAIT: Duration = Duration::from_secs(30);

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

/// Дождаться, пока позиция дойдёт до `target`.
///
/// `Ok` — минимальная позиция, которую видели за время ожидания: перемотка
/// вперёд не должна отматывать позицию назад. `Err` — за [`POSITION_WAIT`]
/// позиция не дошла; в строке — всё, что удалось узнать о движке: позиция,
/// прошедшее время, минимум позиции, признак загрузки трека и ошибка. По
/// одному таймауту не видно, что именно сломалось.
fn wait_for_position(engine: &mut Engine, target: Duration) -> Result<Duration, String> {
    let started = Instant::now();
    let deadline = started + POSITION_WAIT;
    let mut lowest = Duration::MAX;
    let mut loaded = false;
    let mut error = None;
    loop {
        for event in engine.pump_events() {
            match event {
                Event::Loaded { .. } => loaded = true,
                Event::Error(err) => error = Some(err.to_string()),
                _ => {}
            }
        }
        let position = engine.position();
        lowest = lowest.min(position);
        if position >= target {
            return Ok(lowest);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "позиция {position:?} не дошла до {target:?} за {POSITION_WAIT:?}: \
                 прошло {elapsed:?}, минимум позиции {lowest:?}, трек загружен: {loaded}, \
                 ошибка: {error}",
                elapsed = started.elapsed(),
                error = error.as_deref().unwrap_or("нет"),
            ));
        }
        std::thread::sleep(POLL);
    }
}

/// Дождаться загрузки трека и вернуть длительность из события.
///
/// `None` — в событии загрузки нет оценки длительности.
fn wait_for_loaded_duration(engine: &mut Engine) -> Option<Duration> {
    let deadline = Instant::now() + WAIT;
    loop {
        for event in engine.pump_events() {
            if let Event::Loaded { duration, .. } = event {
                return duration;
            }
        }
        assert!(Instant::now() < deadline, "трек не загрузился за {WAIT:?}");
        std::thread::sleep(POLL);
    }
}

/// Путь фикстуры: временный каталог cargo — файл теста не остаётся в
/// репозитории.
fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("device-switch-resume.wav")
}

/// Записать WAV-фикстуру: синус заданной частоты.
///
/// Настоящий файл, а не тишина из `TrackSource`: конец трека должен быть
/// наблюдаем, а тишина кончается по счёту кадров — такой конец ничего не
/// говорит о том, откуда начался звук.
fn write_fixture(path: &Path) {
    let frames = (f64::from(RATE) * FIXTURE_SECONDS) as usize;
    let mut data: Vec<u8> = Vec::with_capacity(frames * usize::from(CHANNELS) * 2);
    for frame in 0..frames {
        let phase = 2.0 * std::f64::consts::PI * TONE_HZ * frame as f64 / f64::from(RATE);
        let sample = (0.2 * phase.sin() * f64::from(i16::MAX)) as i16;
        for _ in 0..CHANNELS {
            data.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let byte_rate = RATE * u32::from(CHANNELS) * 2;
    let mut file = std::fs::File::create(path).expect("фикстура создана");
    use std::io::Write;
    file.write_all(b"RIFF").expect("заголовок записан");
    file.write_all(&(36 + data.len() as u32).to_le_bytes())
        .expect("заголовок записан");
    file.write_all(b"WAVEfmt ").expect("заголовок записан");
    file.write_all(&16_u32.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&1_u16.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&CHANNELS.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&RATE.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&byte_rate.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&(CHANNELS * 2).to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&16_u16.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(b"data").expect("заголовок записан");
    file.write_all(&(data.len() as u32).to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&data).expect("данные записаны");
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
    wait_for_position(&mut engine, POSITION_FLOOR).expect("позиция не двигается");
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
}

/// После смены устройства трек грузится с полной длительностью.
///
/// `Event::Loaded` должен показывать длительность трека, а не то, сколько
/// ещё не отдано: после перемотки или смены устройства остаток меняется, а
/// длительность — нет. Прежний код отдавал остаток: у трека-тишины в 30 с
/// при позиции 13,5 с вместо 30 с приходило 16,4 с.
///
/// Норма `docs/04-audio.md` §4: при смене устройства трек переоткрывается с
/// той же позиции — и загружается он как полноценный трек.
#[test]
fn device_switch_reports_the_full_track_duration() {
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

    // Трек играет: до смены устройства должна пройти заметная часть трека,
    // иначе остаток и полная длительность неразличимы.
    wait_for_position(&mut engine, PLAYED_BEFORE_SWITCH).expect("позиция не двигается");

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
    let duration = wait_for_loaded_duration(&mut engine);
    assert_eq!(
        duration,
        Some(TRACK),
        "после смены устройства трек загрузился с остатком вместо длительности: \
         {duration:?} вместо {TRACK:?}"
    );
}

/// После смены устройства трек продолжается с той же позиции.
///
/// Проверка наблюдает **звук**, а не счётчик: конец трека приходит событием
/// `TrackEnded`, и после смены устройства до конца остаётся ровно остаток
/// трека (`REMAINDER`). Если бы новый поток открыл файл с начала, до конца
/// было бы все `FIXTURE_SECONDS` секунд.
///
/// Время сравнивается не с фиксированным значением, а с измеренным прохождением
/// того же отрезка: смена устройства пересоздаёт бэкенд через
/// `select_backend`, и в тестах это null-бэкенд в режиме переменной окружения
/// `SLATE_AUDIO_NULL` — темп звука зависит от машины, а отношение «хвост против
/// того же отрезка» — нет.
///
/// Норма `docs/04-audio.md` §4: при смене устройства трек переоткрывается с
/// той же позиции.
#[test]
fn switching_device_resumes_the_track_from_the_same_position() {
    let path = fixture_path();
    write_fixture(&path);

    // Режим `realtime`: в режиме `fast` колбэк вычитывает кольцо мгновенно и
    // позиция не соответствует реальному времени.
    let mut engine =
        Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился");
    engine
        .send(Command::Load {
            source: TrackSource::Path(path.clone()),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    wait_until(|| loaded(&mut engine), "трек не загрузился");

    // Трек играет: позиция поехала.
    wait_for_position(&mut engine, POSITION_FLOOR).expect("позиция не двигается");

    // Перематываем трек ближе к концу файла: после смены устройства до конца
    // остаётся `REMAINDER`. Перемотка нужна, чтобы разница между «перемотан»
    // и «не перемотан» была большой: остаток трека против всего трека.
    engine
        .send(Command::Seek {
            position: Duration::from_secs_f64(SEEK_TARGET),
        })
        .expect("команда принята");
    wait_for_position(&mut engine, Duration::from_secs_f64(SEEK_TARGET))
        .expect("перемотка не доехала до цели");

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

    // Конец трека: событие приходит, когда декодер дошёл до конца файла.
    // Прежний поток к этому моменту уже остановлен, поэтому событие — от
    // нового.
    let started = Instant::now();
    let ended = wait_for_end(&mut engine, END_WAIT);
    let tail = started.elapsed();
    assert!(
        ended,
        "трек не закончился за {END_WAIT:?} после смены устройства: \
         до конца оставалось {REMAINDER:?}, значит звук переоткрылся с начала"
    );
    // Эталон: тот же отрезок звука, что остаётся после перемотки, — измерен
    // сразу после хвоста, под той же нагрузкой машины.
    let reference = measure_remainder(&path);

    assert!(
        tail < reference * 2,
        "хвост трека после смены устройства занял {tail:?}, а тот же отрезок \
         без смены устройства — {reference:?}: звук переоткрылся с начала, \
         а не продолжился с сохранённой позиции"
    );
}

/// Сколько занимает последний отрезок трека: эталон для сравнения хвоста.
///
/// Эталон — тот же отрезок звука, что и после смены устройства: трек
/// открывается с `SEEK_TARGET` (декодер перематывается на него), а измеряется
/// время от события загрузки до конца трека — ровно то же, что измеряется у
/// хвоста после смены.
///
/// Раньше эталоном был весь трек, а хвост сравнивался с его половиной:
/// отношение «хвост против целого трека». Такое отношение ломается на
/// загруженной машине: эталон и хвост измеряются в разное время, а скорость
/// машины между ними меняется — на CI-раннере Windows хвост растягивался
/// втрое, эталон оставался прежним, и проверка падала на исправном коде.
/// Теперь эталон и хвост — один и тот же отрезок аудио, измеренный рядом по
/// времени: отношение устойчиво.
///
/// Эталон измеряется тем же путём, что и звук после смены устройства: бэкенд
/// выбирается через `select_backend` с именем `null`, то есть в том же
/// режиме, который задаёт переменная окружения `SLATE_AUDIO_NULL`.
fn measure_remainder(path: &Path) -> Duration {
    let mut engine =
        Engine::start(select_backend(Some("null".to_owned()))).expect("движок запустился");
    engine
        .send(Command::Load {
            source: TrackSource::Path(path.to_path_buf()),
            position: Duration::from_secs_f64(SEEK_TARGET),
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    wait_until(|| loaded(&mut engine), "трек не загрузился");
    let started = Instant::now();
    assert!(
        wait_for_end(&mut engine, END_WAIT),
        "эталон не измерен: отрезок не закончился за {END_WAIT:?}"
    );
    started.elapsed()
}

/// Дождаться конца трека. `true` — трек закончился, `false` — время вышло.
fn wait_for_end(engine: &mut Engine, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if engine.pump_events().iter().any(|event| {
            matches!(
                event,
                Event::TrackEnded {
                    reason: EndReason::Eof
                }
            )
        }) {
            return true;
        }
        std::thread::sleep(POLL);
    }
    false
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
