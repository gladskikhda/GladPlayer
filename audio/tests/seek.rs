//! Точность перемотки: seek попадает в метку, а не «куда-то рядом».
//!
//! Фикстура с метками генерируется кодом: WAV-файл, в котором каждые
//! `MARKER_PERIOD` секунд стоит короткий импульс. Фактическая позиция после
//! перемотки определяется по первому импульсу (`docs/04-audio.md`, §9:
//! «±30 мс от запрошенной позиции»).
//!
//! Допуск теста — 10 мс, а не 30: перемотка попадает в позицию с точностью
//! до кадра (≈ 0,02 мс), а разрыв между пакетами WAV — 1152 кадра
//! (≈ 26 мс). Допуск 10 мс ловит сломанную досылку: без неё звук встал бы на
//! границу пакета, то есть на четверть секунды раньше цели. Норма требует
//! лишь ±30 мс — тест строже её.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gladplayer_audio::decode::resample::Resampler;
use gladplayer_audio::decode::{SymphoniaDecoder, TrackDecoder};
use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::Event;
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::{Command, TrackSource};

/// Частота фикстуры, Гц.
const RATE: u32 = 44_100;
/// Частота устройства вывода в тесте движка, Гц.
const OUTPUT_RATE: u32 = 48_000;
/// Число каналов фикстуры.
const CHANNELS: u16 = 2;
/// Период меток, секунды.
const MARKER_PERIOD: f64 = 0.25;
/// Длина фикстуры, секунды.
const FIXTURE_SECONDS: f64 = 8.0;
/// Длина метки, кадры.
const MARKER_FRAMES: usize = 64;
/// Амплитуда метки.
const MARKER_AMPLITUDE: f32 = 0.9;
/// Порог, по которому метка отличима от тишины.
const MARKER_THRESHOLD: f32 = 0.5;
/// Допуск теста на промах перемотки: 10 мс (норма — ±30 мс, §9).
const TOLERANCE: Duration = Duration::from_millis(10);
/// Куда перематываем: между метками, чтобы по первой найденной метке
/// вычислить промах.
///
/// Цель выбрана так, чтобы контейнер встал на границу пакета как можно
/// дальше от цели: WAV выравнивает перемотку по 1152 кадрам, а 0,47 с — это
/// 20 727 кадров, и до границы пакета (19 584) — 1143 кадра (≈ 26 мс).
/// Промах в 26 мс — это ровно тот случай, который ломает сломанная досылка.
const TARGET: f64 = 0.47;
/// Сколько трек должен успеть проиграть до перемотки, секунды.
const PLAYED: Duration = Duration::from_millis(1000);
/// Цель перемотки за конец трека: час — заведомо больше длительности фикстуры.
const PAST_THE_END: Duration = Duration::from_secs(3600);
/// Предел числа блоков после перемотки за конец: файл — один блок, а пустой
/// блок перед концом потока — второй. Больше — значит перемотка не сработала.
const MAX_BLOCKS_AFTER_SEEK: usize = 8;
/// Окно ожидания позиции: щедрое, потому что позиция движется со скоростью,
/// с какой устройство вывода забирает кадры. Null-бэкенд в режиме `realtime`
/// держит темп реального времени, но на загруженном CI-раннере этот темп
/// отстаёт от реального времени: секунда выдачи может набираться втрое
/// дольше, и общего окна в три секунды не хватает.
const POSITION_WAIT: Duration = Duration::from_secs(30);
/// Допуск на «позиция не обгоняет реальное время»: тик позиции (50 мс) и
/// шаг опроса.
const POSITION_TOLERANCE: Duration = Duration::from_millis(200);
/// Шаг опроса при ожидании условия.
const POLL: Duration = Duration::from_millis(5);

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

/// Путь фикстуры: временный каталог cargo — файлы теста не остаются в
/// репозитории.
///
/// У каждого теста свой файл: тесты одного бинарника идут параллельно, а
/// общий файл перезаписывался бы на ходу.
fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// Записать WAV-фикстуру с метками: тишина, в ней — импульс каждые
/// `MARKER_PERIOD` секунд.
fn write_fixture(path: &Path) {
    let frames = (f64::from(RATE) * FIXTURE_SECONDS) as usize;
    let marker_step = (f64::from(RATE) * MARKER_PERIOD) as usize;
    let mut data: Vec<u8> = Vec::with_capacity(frames * usize::from(CHANNELS) * 2);
    for frame in 0..frames {
        let marker = frame % marker_step < MARKER_FRAMES;
        let sample = if marker {
            (MARKER_AMPLITUDE * f32::from(i16::MAX)) as i16
        } else {
            0
        };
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

/// Время первой метки после перемотки — отсчёт от начала выдачи.
///
/// `output_rate` — частота выхода: при ресемплинге кадры выхода считаются в
/// частоте устройства, а не файла.
fn first_marker(decoder: &mut SymphoniaDecoder, output_rate: u32) -> f64 {
    let mut frames = 0u64;
    loop {
        let block = decoder.decode_next().expect("декодер не ошибся");
        let Some(block) = block else {
            panic!("метка не найдена");
        };
        let block_frames = (block.len() / usize::from(CHANNELS)) as u64;
        for index in 0..block_frames as usize {
            if block[index * usize::from(CHANNELS)].abs() >= MARKER_THRESHOLD {
                return (frames + index as u64) as f64 / f64::from(output_rate);
            }
        }
        frames += block_frames;
    }
}

/// Перемотка попадает в метку: промах — от цели перемотки, а не от найденной
/// метки.
///
/// Промах считается от **цели**: иначе проверка прошла бы тривиально (метка
/// всегда рядом с местом, откуда выдача началась). Сломанная досылка
/// оставляет звук на границе пакета — на 26 мс раньше цели, — и такая
/// проверка это видит.
#[test]
fn seek_lands_on_the_marker_within_ten_milliseconds() {
    let path = fixture_path("seek-marker-accuracy.wav");
    write_fixture(&path);
    let mut decoder = SymphoniaDecoder::open(&path, RATE).expect("файл открыт");

    // Цель — между метками: следующая метка стоит через
    // `MARKER_PERIOD - (TARGET mod MARKER_PERIOD)` секунд после цели.
    decoder
        .seek(Duration::from_secs_f64(TARGET))
        .expect("перемотка");

    let landed = first_marker(&mut decoder, RATE);
    let expected = MARKER_PERIOD - (TARGET % MARKER_PERIOD);
    let error = (landed - expected).abs();
    assert!(
        error <= TOLERANCE.as_secs_f64(),
        "перемотка промахнулась: метка через {landed} с, ожидалось {expected} с, ошибка {error} с"
    );
}

/// Перемотка попадает в метку и при ресемплинге.
///
/// Обрезка досылки считается в кадрах файла, а ресемплер работает в частоте
/// устройства: если бы единицы путались, промах не зависел бы от частоты
/// выхода. Проверяются обе частоты: 48 кГц (частота устройства по умолчанию)
/// и 96 кГц (повышение).
#[test]
fn seek_lands_on_the_marker_within_ten_milliseconds_when_resampling() {
    let path = fixture_path("seek-marker-resample.wav");
    write_fixture(&path);
    for output_rate in [OUTPUT_RATE, 96_000] {
        let mut decoder = SymphoniaDecoder::open(&path, output_rate).expect("файл открыт");
        decoder
            .seek(Duration::from_secs_f64(TARGET))
            .expect("перемотка");

        let landed = first_marker(&mut decoder, output_rate);
        let expected = MARKER_PERIOD - (TARGET % MARKER_PERIOD);
        let error = (landed - expected).abs();
        assert!(
            error <= TOLERANCE.as_secs_f64(),
            "перемотка промахнулась при частоте выхода {output_rate} Гц: \
             метка через {landed} с, ожидалось {expected} с, ошибка {error} с"
        );
    }
}

/// Перемотка за конец файла — это конец файла, а не ошибка.
///
/// Цель зажимается по длительности трека: перемотка за конец приводит к
/// концу потока, и декодер после неё не падает. Без зажима контейнер отвечает
/// ошибкой перемотки, и трек после неё не играется вовсе.
#[test]
fn seek_past_the_end_lands_on_the_end_of_the_track() {
    let path = fixture_path("seek-past-the-end.wav");
    write_fixture(&path);
    let mut decoder = SymphoniaDecoder::open(&path, RATE).expect("файл открыт");

    // Цель далеко за концом фикстуры: её длительность — несколько секунд.
    decoder
        .seek(PAST_THE_END)
        .expect("перемотка за конец должна зажиматься по длительности трека");

    // После такой перемотки декодирование доходит до конца потока, а не
    // возвращает ошибку декодера.
    let mut frames = 0u64;
    let mut blocks = 0usize;
    loop {
        let block = decoder
            .decode_next()
            .expect("после перемотки за конец декодер не должен ошибаться");
        let Some(block) = block else {
            break;
        };
        blocks += 1;
        frames += (block.len() / usize::from(CHANNELS)) as u64;
        assert!(
            blocks <= MAX_BLOCKS_AFTER_SEEK,
            "после перемотки за конец декодер отдал {blocks} блоков: перемотка не сработала"
        );
    }
    // Звук не начинается с начала: после перемотки за конец от файла не
    // осталось ничего, кроме его самого конца.
    assert!(
        frames < u64::from(RATE),
        "после перемотки за конец декодер отдал {frames} кадров: звук пошёл с начала файла"
    );
}

/// Движок после перемотки показывает цель, а не пройденное раньше время.
///
/// Счётчик кадров при перемотке обнуляется, а точка отсчёта становится
/// целью: иначе позиция удвоила бы уже пройденное. И наоборот: перемотка
/// вперёд не должна отматывать позицию назад.
#[test]
fn engine_reports_the_seek_target_as_position() {
    let path = fixture_path("seek-marker-engine.wav");
    write_fixture(&path);
    // Режим `realtime`: в режиме `fast` колбэк вычитывает кольцо мгновенно и
    // позиция не соответствует реальному времени.
    let mut engine =
        Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился");
    engine
        .send(Command::Load {
            source: TrackSource::Path(path),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");

    // Даём треку проиграть: счётчик кадров растёт. Окно ожидания отдельное и
    // щедрое — позиция идёт со скоростью, с какой устройство вывода забирает
    // кадры, а на загруженном раннере этот темп отстаёт от реального времени.
    wait_for_position(&mut engine, PLAYED).expect("трек не играл: позиция не дошла до отметки");
    let before = engine.position();

    let target = Duration::from_secs(2);
    let seek_sent = Instant::now();
    engine
        .send(Command::Seek { position: target })
        .expect("команда принята");
    // Ждём тик позиции (20 Гц) после перемотки.
    let lowest =
        wait_for_position(&mut engine, target).expect("позиция после перемотки меньше цели");
    let after = engine.position();

    // Перемотка вперёд не отматывает позицию назад: сразу после перемотки
    // отчётная позиция не меньше, чем до неё. Без сброса точки отсчёта
    // (`position_base`) позиция прыгала бы к началу трека.
    assert!(
        lowest >= before,
        "позиция после перемотки отмоталась назад: было {before:?}, стало {lowest:?}"
    );

    // Позиция после перемотки — это цель плюс то, что прозвучало после неё.
    // Проверяем физическое ограничение: за время, прошедшее после перемотки,
    // позиция может вырасти не больше, чем на реальное время. Если бы счётчик
    // кадров при перемотке не обнулился, к позиции вернулось бы ещё и время
    // до перемотки — и проверка сработала бы.
    //
    // Допуск — на тик позиции (50 мс) и шаг опроса: на медленном раннере тик
    // приходит позже, и позиция успевает отрасти на столько же.
    let elapsed = seek_sent.elapsed();
    assert!(
        after <= target + elapsed + POSITION_TOLERANCE,
        "позиция после перемотки {after:?} больше цели {target:?} плюс прошедшее время {elapsed:?}: \
         до перемотки было {before:?} — позиция посчитана дважды"
    );
}

/// Сброс ресемплера убирает перекрытие прежней позиции.
///
/// Без сброса в буфере фильтра осталось бы аудио до-сек-а, и на выходе
/// смешались бы кадры до и после перемотки.
#[test]
fn resampler_reset_drops_the_previous_position() {
    let mut resampler = Resampler::new(RATE, OUTPUT_RATE, 2, false)
        .expect("ресемплер создан")
        .expect("частоты различаются, ресемплер нужен");

    // До перемотки — единица: фильтр насыщается единицей. Кадров 300, чтобы
    // в хвосте ресемплера осталось 44 кадра (300 не кратно 256).
    let before = resampler
        .process(&vec![1.0_f32; 300 * usize::from(CHANNELS)])
        .expect("ресемплинг");
    assert!(
        before.iter().any(|value| value.abs() > 0.5),
        "ресемплер не отдал сигнал: пик в нуле"
    );

    // Перемотка: фильтр и хвост — в исходное состояние.
    resampler.reset();

    // После перемотки — тишина: в выходе не должно остаться ничего от прежней
    // позиции.
    let after = resampler
        .process(&vec![0.0_f32; 512 * usize::from(CHANNELS)])
        .expect("ресемплинг");
    let peak = after
        .iter()
        .fold(0.0_f32, |peak, value| peak.max(value.abs()));
    assert!(
        peak < 1e-6,
        "после сброса в выходе остался хвост прежней позиции: пик {peak}"
    );

    // Хвост считается от сброса: счётчики кадров обнулены, иначе `flush`
    // дописал бы кадры прежней позиции, которых никто не декодировал.
    // Эталон — новый ресемплер с тем же входом: после сброса ресемплер
    // считает хвост так же, как новый.
    let tail = resampler.flush().expect("хвост");
    let mut fresh = Resampler::new(RATE, OUTPUT_RATE, 2, false)
        .expect("ресемплер создан")
        .expect("частоты различаются, ресемплер нужен");
    fresh
        .process(&vec![0.0_f32; 512 * usize::from(CHANNELS)])
        .expect("ресемплинг");
    let fresh_tail = fresh.flush().expect("хвост");
    assert_eq!(
        tail.len(),
        fresh_tail.len(),
        "хвост после сброса отличается от хвоста нового ресемплера: {} против {} кадров",
        tail.len() / usize::from(CHANNELS),
        fresh_tail.len() / usize::from(CHANNELS)
    );
}
