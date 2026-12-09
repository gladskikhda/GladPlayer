//! Авто-переход: конец трека → следующий трек играет сам.
//!
//! Сценарий настоящий: трек загружен один раз, следующий присылается через
//! `Prefetch`, а переход делает движок — без `Load` руками
//! (`docs/09-roadmap.md`, M1-4; `docs/04-audio.md`, §5).
//!
//! Второй сценарий — переход на файл: следующий трек — настоящий WAV, его
//! блок (1152 кадра) в кольцо pre-roll (4096 кадров) целиком не помещается,
//! и часть кадров ждёт в `prefill_pending`. Переход должен состояться, и
//! второй трек должен звучать целиком (`docs/04-audio.md`, §5).
//!
//! Третий сценарий — поток приложения из спеки M1, §8.5: по `TrackEnded`
//! приложение шлёт `Prefetch` для трека после следующего. Три трека подряд,
//! каждый должен доиграть целиком.
//!
//! Четвёртый сценарий — сведения о треке: событие `Loaded` приходит на
//! каждый трек, и при явной загрузке, и при авто-переходе. У каждого трека
//! своя длительность и свой кодек: без события в интерфейсе остались бы
//! сведения прежнего трека (`docs/04-audio.md`, §5).
//!
//! Пятый сценарий — десять треков подряд: столько требует AC M1-4, и на
//! третьей смене ролей колец переход может сорваться там, где цепочка из
//! трёх треков ещё проходит (`docs/09-roadmap.md`, M1-4).
//!
//! **Режим `realtime`:** null-бэкенд зовёт колбэк с темпом реального
//! времени, поэтому позиция и голодания кольца видны честно. Окна
//! ожидания щедрые: перегруженный раннер отдаёт темп ниже реального
//! времени, и тест не должен падать из-за планировщика ОС.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::Event;
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::{Command, TrackSource};

mod common;

use common::{TRACK_FRAMES, Watch, capture_engine, fixture_path, write_fixture};

/// Длительность тестового трека.
///
/// Трек длиннее секунды: движок шлёт счётчик underrun раз в секунду, и
/// прогон должен пережить хотя бы один такой тик — иначе голодание в
/// конце окна осталось бы незамеченным (`docs/08-quality.md`, §4).
const TRACK: Duration = Duration::from_millis(700);

/// Длинный трек: он переживает перемотку и доигрывается после неё.
const LONG_TRACK: Duration = Duration::from_secs(2);

/// Короткий трек: он короче кольца pre-roll (4096 кадров ≈ 85 мс) и уходит
/// в него целиком.
const SHORT_TRACK: Duration = Duration::from_millis(50);

/// Ожидание перед перемоткой: за это время кольцо pre-roll наполняется.
const PREFILL_WAIT: Duration = Duration::from_millis(300);

/// Минимум позиции после конца второго трека.
///
/// Второй трек длиной 700 мс; после перехода позиция считается заново, и к
/// моменту конца трека накоплено почти вся его длина. Порог ловит случай,
/// когда второй трек не начался: тогда позиция остаётся нулевой.
const MIN_POSITION: Duration = Duration::from_millis(300);

/// Окно ожидания концов треков: щедрое, тест не зависит от темпа раннера.
const DEADLINE: Duration = Duration::from_secs(30);

/// Шаг опроса событий.
const POLL: Duration = Duration::from_millis(20);

/// Пауза после концов треков: движок шлёт счётчик underrun раз в секунду,
/// поэтому ждём дольше секунды, чтобы последний тик попал в события.
const SETTLE: Duration = Duration::from_millis(1500);

/// Длительность WAV-фикстуры: столько же, сколько `common::FIXTURE_SECONDS`.
const WAV_TRACK: Duration = Duration::from_millis(700);

/// Длительность тишины второго трека: она длиннее первого и кодек другой.
const SECOND_TRACK: Duration = Duration::from_millis(1200);

/// Длительность эталонного FLAC: одна секунда (`audio/tests/fixtures/README.md`).
const FLAC_TRACK: Duration = Duration::from_millis(1000);

/// Допуск на длительность трека: как в `docs/04-audio.md`, §9.
const DURATION_TOLERANCE: Duration = Duration::from_millis(20);

/// Сколько треков в цепочке: столько же, сколько требует AC M1-4.
const CHAIN_LEN: usize = 10;

/// Величина сэмпла каждого трека цепочки: своя у каждого, чтобы по ней
/// отличить треки в выходе.
const CHAIN_VALUES: [f32; CHAIN_LEN] = [0.05, 0.10, 0.15, 0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50];

/// Окно ожидания цепочки из десяти треков: семь секунд звука плюс запас на
/// медленный раннер.
const CHAIN_DEADLINE: Duration = Duration::from_secs(60);

/// Журнал важных событий: конец трека и загрузка.
#[derive(Default)]
struct Journal {
    /// События в том порядке, в каком их прислал движок.
    events: Vec<Event>,
}

impl Journal {
    /// Забрать события движка и оставить важные.
    fn pump(&mut self, engine: &mut Engine) {
        for event in engine.pump_events() {
            match event {
                Event::TrackEnded { .. } | Event::Loaded { .. } => self.events.push(event),
                _ => {}
            }
        }
    }

    /// Сколько треков доиграло.
    fn ended(&self) -> usize {
        self.events
            .iter()
            .filter(|event| matches!(event, Event::TrackEnded { .. }))
            .count()
    }

    /// События загрузки в порядке следования.
    fn loaded(&self) -> Vec<&Event> {
        self.events
            .iter()
            .filter(|event| matches!(event, Event::Loaded { .. }))
            .collect()
    }

    /// Отчёт для сообщения об ошибке: видно, что именно произошло.
    fn report(&self) -> String {
        format!("{:?}", self.events)
    }
}

/// Проверить сведения о треке: длительность с допуском, частоту, каналы, кодек.
fn assert_track(event: &Event, duration: Duration, codec: &str, report: &str) {
    let Event::Loaded {
        duration: actual,
        sample_rate,
        channels,
        codec: actual_codec,
    } = event
    else {
        panic!("событие не о загрузке: {report}");
    };
    let actual = actual.expect("длительность трека известна");
    assert!(
        actual.abs_diff(duration) <= DURATION_TOLERANCE,
        "длительность {actual:?}, ожидалось {duration:?}: сведения от прежнего трека: {report}"
    );
    assert_eq!(
        *sample_rate, 48_000,
        "частота {sample_rate} Гц, ожидалось 48000: сведения от прежнего трека: {report}"
    );
    assert_eq!(
        *channels, 2,
        "каналов {channels}, ожидалось два: сведения от прежнего трека: {report}"
    );
    assert_eq!(
        *actual_codec, codec,
        "кодек {actual_codec:?}, ожидалось {codec:?}: сведения от прежнего трека: {report}"
    );
}

/// Дождаться концов двух треков и дренировать события.
///
/// `ended` — сколько треков должно доиграть.
fn wait_ended(engine: &mut Engine, watch: &mut Watch, ended: usize) -> Duration {
    let started = Instant::now();
    let deadline = started + DEADLINE;
    while watch.ended < ended && Instant::now() < deadline {
        std::thread::sleep(POLL);
        watch.pump(engine);
    }
    // Дренирование: ждём ещё один тик движка и забираем события после него —
    // так «слепое окно» в конце измерения закрывается.
    let settle_deadline = Instant::now() + SETTLE;
    while Instant::now() < settle_deadline {
        std::thread::sleep(POLL);
        watch.pump(engine);
    }
    started.elapsed()
}

/// Движок на null-бэкенде реального времени.
fn engine() -> Engine {
    Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился")
}

/// Переход на следующий трек происходит сам: без `Load` руками.
///
/// Ловит дефекты: переход не состоялся (второй трек не начался), переход
/// перезагрузил трек вместо pre-roll, на стыке было голодание кольца
/// (щелчок) или второй трек не доиграл.
#[test]
fn next_track_plays_itself_after_the_current_one_ends() {
    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Silent { duration: TRACK },
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    // Следующий трек готовится заранее — перехода без паузы.
    engine
        .send(Command::Prefetch {
            source: TrackSource::Silent { duration: TRACK },
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    let elapsed = wait_ended(&mut engine, &mut watch, 2);

    assert_eq!(
        watch.ended,
        2,
        "второй трек не начался сам: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        watch.loaded,
        2,
        "загрузка пришла не на каждый трек: сведения прежнего трека остались бы \
         в интерфейсе: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        watch.underruns,
        0,
        "были голодания кольца — на стыке щелчок: {}",
        watch.report(elapsed)
    );
    assert!(
        watch.position >= MIN_POSITION,
        "второй трек не доиграл: {}",
        watch.report(elapsed)
    );
}

/// Перемотка не ломает подготовленный следующий трек.
///
/// Перемотка очищает кольца, и кольцо pre-roll в том числе: следующий трек
/// должен быть подготовлен заново, с начала. Иначе он продолжился бы с
/// середины, а переход начался бы не там. Трек-преемник здесь короче кольца
/// (4096 кадров): он целиком уходит в pre-roll, и без перемотки декодера
/// готовить его больше нечего — переход начался бы с тишины.
#[test]
fn seek_keeps_the_prefetched_track_playable() {
    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Silent {
                duration: LONG_TRACK,
            },
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    engine
        .send(Command::Prefetch {
            source: TrackSource::Silent {
                duration: SHORT_TRACK,
            },
        })
        .expect("команда принята");

    // Даём pre-roll наполниться: следующий трек короче кольца и уходит в
    // него целиком.
    std::thread::sleep(PREFILL_WAIT);
    engine
        .send(Command::Seek {
            position: Duration::from_millis(500),
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    let elapsed = wait_ended(&mut engine, &mut watch, 2);

    assert_eq!(
        watch.ended,
        2,
        "после перемотки второй трек не начался сам: {}",
        watch.report(elapsed)
    );
    assert!(
        watch.position > Duration::ZERO,
        "после перемотки второй трек не звучал: {}",
        watch.report(elapsed)
    );
}

/// Переход на следующий файл: начало второго трека не теряется на стыке.
///
/// Файл отдаётся пакетами по 1152 кадра, и в кольцо pre-roll (4096 кадров)
/// пакет целиком не помещается: часть кадров ждёт в `prefill_pending` и
/// дописывается в кольцо после перехода. Если остаток потеряется, на стыке
/// получится тишина.
#[test]
fn next_file_track_plays_after_the_current_one_ends() {
    let first = fixture_path("autoplay-first.wav");
    let second = fixture_path("autoplay-second.wav");
    write_fixture(&first, common::FIRST);
    write_fixture(&second, common::SECOND);

    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Path(first),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    // Следующий трек готовится заранее — перехода без паузы.
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(second),
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    let elapsed = wait_ended(&mut engine, &mut watch, 2);

    assert_eq!(
        watch.ended,
        2,
        "второй трек не начался сам: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        watch.loaded,
        2,
        "загрузка пришла не на каждый трек: сведения прежнего трека остались бы \
         в интерфейсе: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        watch.underruns,
        0,
        "были голодания кольца — на стыке щелчок: {}",
        watch.report(elapsed)
    );
    assert!(
        watch.position >= MIN_POSITION,
        "начало второго трека потеряно на стыке: {}",
        watch.report(elapsed)
    );
}

/// Транспорт доигрывает трек и останавливается: `Playing` приходит раньше.
#[test]
fn the_transport_reaches_playing_before_the_track_ends() {
    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Silent { duration: TRACK },
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");

    let mut watch = Watch::default();
    let started = Instant::now();
    let deadline = started + DEADLINE;
    while !watch.playing && Instant::now() < deadline {
        std::thread::sleep(POLL);
        watch.pump(&mut engine);
    }
    assert!(
        watch.playing,
        "транспорт не перешёл в Playing: {}",
        watch.report(started.elapsed())
    );
}

/// Документированный поток приложения: `Prefetch` по `Event::TrackEnded`.
///
/// Спека M1, §8.5: по `TrackEnded` приложение шлёт `Prefetch` для трека после
/// следующего — движок к этому моменту уже переключился сам. Три трека
/// подряд: A играет, B готовится в кольце pre-roll, а по концу A приложение
/// просит C.
///
/// Ловит дефект: сброс кольца pre-roll и его флаги адресовались физическим
/// индексом кольца, а не ролью (текущее / pre-roll). После первой смены
/// ролей индексы расходятся, и сброс попадает в кольцо, из которого читает
/// колбэк: второй трек терял начало, а на стыке было голодание кольца.
#[test]
fn the_app_prefetch_after_track_ended_keeps_the_chain() {
    let first = fixture_path("chain-first.wav");
    let second = fixture_path("chain-second.wav");
    let third = fixture_path("chain-third.wav");
    write_fixture(&first, common::FIRST);
    write_fixture(&second, common::SECOND);
    write_fixture(&third, common::THIRD);

    let (mut engine, backend) = capture_engine(vec![common::FIRST, common::SECOND, common::THIRD]);
    engine
        .send(Command::Load {
            source: TrackSource::Path(first),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(second),
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    let mut requested_third = false;
    let started = Instant::now();
    let deadline = started + DEADLINE;
    while watch.ended < 3 && Instant::now() < deadline {
        std::thread::sleep(POLL);
        watch.pump(&mut engine);
        // Приложение по концу трека просит следующий за следующим.
        if !requested_third && watch.ended >= 1 {
            engine
                .send(Command::Prefetch {
                    source: TrackSource::Path(third.clone()),
                })
                .expect("команда принята");
            requested_third = true;
        }
    }
    // Дренирование: последние кадры и счётчик голоданий приходят позже.
    let settle_deadline = Instant::now() + SETTLE;
    while Instant::now() < settle_deadline {
        std::thread::sleep(POLL);
        watch.pump(&mut engine);
    }

    let report = format!(
        "кадры: {} / {} / {} (ожидалось {TRACK_FRAMES} на трек), {}",
        backend.frames(0),
        backend.frames(1),
        backend.frames(2),
        watch.report(started.elapsed())
    );
    assert_eq!(
        backend.frames(0),
        TRACK_FRAMES as u64,
        "первый трек доиграл не полностью: {report}"
    );
    assert_eq!(
        backend.frames(1),
        TRACK_FRAMES as u64,
        "второй трек потерял кадры на стыке: {report}"
    );
    assert_eq!(
        backend.frames(2),
        TRACK_FRAMES as u64,
        "третий трек не доиграл: {report}"
    );
    assert_eq!(
        watch.ended, 3,
        "переход состоялся не для всех треков: {report}"
    );
    assert_eq!(
        watch.loaded, 3,
        "загрузка пришла не на каждый трек: сведения прежнего трека остались бы \
         в интерфейсе: {report}"
    );
    assert_eq!(
        watch.underruns, 0,
        "были голодания кольца — на стыке щелчок: {report}"
    );
}

/// Десять треков подряд: переходы без пауз и щелчков.
///
/// Сценарий настоящий: первый трек загружен один раз, дальше приложение
/// просит следующий по концу текущего, а переход делает движок — без `Load`
/// руками (AC M1-4: «10 треков подряд без пауз и щелчков»).
///
/// Ловит дефект: на третьей и дальней смене ролей колец переход срывается —
/// второй кольцевой разрыв, которого не видно на цепочке из трёх треков.
/// Третий трек подряд не доигрывает, и на стыке было голодание кольца.
#[test]
fn ten_tracks_play_in_a_row_without_underrun() {
    let mut paths = Vec::new();
    for (index, value) in CHAIN_VALUES.iter().enumerate() {
        let path = fixture_path(&format!("chain-ten-{index:02}.wav"));
        write_fixture(&path, *value);
        paths.push(path);
    }

    let (mut engine, backend) = capture_engine(CHAIN_VALUES.to_vec());
    engine
        .send(Command::Load {
            source: TrackSource::Path(paths[0].clone()),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(paths[1].clone()),
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    // Последний запрошенный трек — тот, что движок припас для перехода.
    let mut requested = 1usize;
    let started = Instant::now();
    let deadline = started + CHAIN_DEADLINE;
    while watch.ended < CHAIN_LEN && Instant::now() < deadline {
        std::thread::sleep(POLL);
        watch.pump(&mut engine);
        // Приложение по концу трека просит следующий за следующим.
        if requested + 1 < CHAIN_LEN && watch.ended >= requested {
            requested += 1;
            engine
                .send(Command::Prefetch {
                    source: TrackSource::Path(paths[requested].clone()),
                })
                .expect("команда принята");
        }
    }
    // Дренирование: последние кадры и счётчик голоданий приходят позже.
    let settle_deadline = Instant::now() + SETTLE;
    while Instant::now() < settle_deadline {
        std::thread::sleep(POLL);
        watch.pump(&mut engine);
    }

    let mut frames = Vec::new();
    for index in 0..CHAIN_LEN {
        frames.push(backend.frames(index));
    }
    let report = format!(
        "концов треков: {}, загрузок: {}, underrun: {}, кадры: {frames:?} \
         (ожидалось {TRACK_FRAMES} на трек), прошло {:?}",
        watch.ended,
        watch.loaded,
        watch.underruns,
        started.elapsed()
    );
    for index in 0..CHAIN_LEN {
        assert_eq!(
            backend.frames(index),
            TRACK_FRAMES as u64,
            "трек {index} доиграл не полностью: {report}"
        );
    }
    assert_eq!(
        watch.ended, CHAIN_LEN,
        "переход состоялся не для всех треков: {report}"
    );
    assert_eq!(
        watch.loaded, CHAIN_LEN,
        "загрузка пришла не на каждый трек: сведения прежнего трека остались бы \
         в интерфейсе: {report}"
    );
    assert_eq!(
        watch.underruns, 0,
        "были голодания кольца — на стыке щелчок: {report}"
    );
}

/// Сведения о треке приходят на каждый трек: и при загрузке, и при переходе.
///
/// Три трека подряд, у каждого своя длительность и свой кодек: WAV-файл,
/// тишина и FLAC. Событие `Loaded` должно прийти трижды — при явной загрузке
/// первого трека и при двух авто-переходах, — и каждый раз сведениями своего
/// трека (`docs/04-audio.md`, §5).
///
/// Порядок тоже важен: конец прежнего трека приходит раньше загрузки
/// следующего, иначе приложение откатит интерфейс к уже доигравшему треку.
///
/// Ловит дефект: без события на авто-переходе длительность и кодек в
/// интерфейсе остались бы от прежнего трека — а играет уже следующий.
#[test]
fn every_track_reports_its_own_loaded_event() {
    let first = fixture_path("loaded-first.wav");
    write_fixture(&first, common::FIRST);
    // Третий трек — эталонный FLAC из репозитория: у него свой кодек и своя
    // длительность (`audio/tests/fixtures/README.md`).
    let third = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/binaries/tone_48000_mono.flac");

    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Path(first),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    // Второй трек — тишина: у него другой кодек и другая длительность.
    engine
        .send(Command::Prefetch {
            source: TrackSource::Silent {
                duration: SECOND_TRACK,
            },
        })
        .expect("команда принята");

    let mut journal = Journal::default();
    let mut requested_third = false;
    let started = Instant::now();
    let deadline = started + DEADLINE;
    while journal.ended() < 3 && Instant::now() < deadline {
        std::thread::sleep(POLL);
        journal.pump(&mut engine);
        // Приложение по концу трека просит следующий за следующим.
        if !requested_third && journal.ended() >= 1 {
            engine
                .send(Command::Prefetch {
                    source: TrackSource::Path(third.clone()),
                })
                .expect("команда принята");
            requested_third = true;
        }
    }
    // Дренирование: последние кадры и события приходят позже.
    let settle_deadline = Instant::now() + SETTLE;
    while Instant::now() < settle_deadline {
        std::thread::sleep(POLL);
        journal.pump(&mut engine);
    }

    let report = journal.report();
    assert_eq!(
        journal.ended(),
        3,
        "переход состоялся не для всех треков: {report}"
    );

    // Порядок: загрузка трека идёт после конца прежнего.
    let kinds: Vec<&str> = journal
        .events
        .iter()
        .map(|event| match event {
            Event::TrackEnded { .. } => "конец",
            _ => "загрузка",
        })
        .collect();
    assert_eq!(
        kinds,
        vec![
            "загрузка",
            "конец",
            "загрузка",
            "конец",
            "загрузка",
            "конец"
        ],
        "нарушен порядок событий: загрузка нового трека должна идти после \
         конца прежнего: {report}"
    );

    // Сведения: у каждого трека свои.
    let loaded = journal.loaded();
    assert_eq!(
        loaded.len(),
        3,
        "загрузка пришла не на каждый трек: {report}"
    );
    assert_track(loaded[0], WAV_TRACK, "WAV", &report);
    assert_track(loaded[1], SECOND_TRACK, "SILENCE", &report);
    assert_track(loaded[2], FLAC_TRACK, "FLAC", &report);
}
