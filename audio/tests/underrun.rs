//! Прогон AC M1-1 «60 с без underrun» (спека M1, §9; `docs/09-roadmap.md`, M1-1).
//!
//! Отдельный прогон от профиля INV-3 (`audio/tests/no_alloc.rs`): здесь
//! проверяется счётчик голоданий кольца, там — аллокации в кольце и микшере.
//!
//! **Окно измерения — минута реального времени плюс дренирование:** движок
//! шлёт событие `Underrun` раз в секунду, поэтому голодание, возникшее в
//! последнюю секунду окна, попадёт в событие только на следующем тике. Тест
//! после паузы забирает события ещё раз — «слепое окно» закрыто
//! (`docs/08-quality.md`, §4).
//!
//! Прогон ручной:
//! `cargo test -p gladplayer-audio --test underrun -- --ignored --nocapture`.
//!
//! **Результат прогона пишется в файл** рядом с временными файлами теста:
//! прогон ручной, его читает человек, а не CI. В файле — время прогона,
//! позиция (сколько аудио реально проиграно), темп null-бэкенда на этой
//! машине и счётчик голоданий. Темп важен: на загруженном раннере
//! null-бэкенд отдаёт темп ниже реального времени, и прогон покрывает
//! меньше аудио, чем минута.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::Event;
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::{Command, TrackSource};

/// Длительность окна измерения, секунды.
const RUN_SECONDS: u64 = 60;

/// Шаг опроса событий, миллисекунды.
const STEP: Duration = Duration::from_millis(100);

/// Пауза дренирования: движок шлёт счётчик underrun раз в секунду, поэтому
/// ждём дольше секунды, чтобы последний тик попал в события.
const DRAIN: Duration = Duration::from_millis(1500);

/// Запас трека: окно измерения — минута, трек должен пережить его конец.
const TRACK_SECONDS: u64 = RUN_SECONDS + 30;

/// Файл результата прогона: временный каталог cargo — в репозитории файла
/// не остаётся.
fn report_path() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("underrun-measurement.txt")
}

/// Отчёт прогона одной строкой.
fn report(elapsed: Duration, position: Duration, underruns: u64) -> String {
    let tempo = if elapsed.is_zero() {
        0.0
    } else {
        position.as_secs_f64() / elapsed.as_secs_f64()
    };
    format!(
        "прогон: {:.2} с реального времени; проиграно: {:.2} с аудио; темп: {tempo:.2}×; \
         underrun: {underruns}",
        elapsed.as_secs_f64(),
        position.as_secs_f64(),
    )
}

/// Прогон AC M1-1: минута реального времени без голоданий кольца.
///
/// Помечен `#[ignore]`: минута реального времени на каждой ОС и профиле даёт
/// шесть лишних минут CI (спека M1, §9). Запускается вручную — см.
/// `docs/08-quality.md`, §4.
#[test]
#[ignore = "AC M1-1: 60 с реального времени, прогон вручную"]
fn sixty_seconds_without_underrun() {
    // Режим `realtime`: колбэк вызывается с темпом реального времени.
    let mut engine =
        Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился");
    engine
        .send(Command::Load {
            source: TrackSource::Silent {
                duration: Duration::from_secs(TRACK_SECONDS),
            },
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");

    // Минута реального времени. События забираем часто: канал событий
    // ограничен (256 записей), при переполнении вытесняется самое старое.
    let mut underruns = 0u64;
    let mut positions = 0u32;
    let mut position = Duration::ZERO;
    let mut elapsed = Duration::ZERO;
    let started = Instant::now();
    while elapsed < Duration::from_secs(RUN_SECONDS) {
        std::thread::sleep(STEP);
        elapsed += STEP;
        for event in engine.pump_events() {
            match event {
                // Счётчик накопленный: в событии — значение на текущий момент.
                Event::Underrun { count } => underruns = count,
                Event::Position(value) => {
                    positions += 1;
                    position = value;
                }
                _ => {}
            }
        }
    }

    // Дренирование: ждём ещё один тик движка и забираем события после него —
    // так «слепое окно» в конце измерения закрывается.
    std::thread::sleep(DRAIN);
    for event in engine.pump_events() {
        match event {
            Event::Underrun { count } => underruns = count,
            Event::Position(value) => {
                positions += 1;
                position = value;
            }
            _ => {}
        }
    }

    let elapsed = started.elapsed();
    let line = report(elapsed, position, underruns);
    // Файл отчёта — артефакт ручного прогона: ошибка записи не должна
    // ломать сам прогон, числа есть и в сообщении об ошибке.
    let _ = std::fs::write(report_path(), format!("{line}\n"));

    assert!(positions > 0, "движок не играл: {line}");
    assert_eq!(underruns, 0, "были голодания кольца: {line}");
}
