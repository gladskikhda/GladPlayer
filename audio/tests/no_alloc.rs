//! INV-3: кольцо и микшер не аллоцируют.
//!
//! Счётчик ставит `dhat`: свой `GlobalAlloc` потребовал бы `unsafe`, а в
//! workspace стоит `unsafe_code = "forbid"` (AGENTS.md, INV-6).
//!
//! Измеряется ровно то, что есть в задаче 3: чтение из кольца
//! (`RingConsumer::read_frames`) и сведение (`Mixer::mix`). Это ядро
//! RT-пути.
//!
//! Полный RT-путь — колбэк движка, который отдаётся драйверу, — меряется
//! отдельно: `audio/src/engine.rs`, модуль `rt_profile`. Внутренние
//! аллокации самого `cpal` (буфер, который выделяет драйвер) профилем не
//! покрываются: они вне нашего кода и в колбэк не входят.
//!
//! **Измерение идёт в отдельном процессе.** Счётчик `dhat` считает аллокации
//! всего процесса, а не только текущего потока. Пока идёт измерение, поток
//! тест-харнесса печатает отчёты о других тестах бинарника (в этом файле их
//! два: короткий и расширенный) — их аллокации попали бы в окно измерения,
//! и профиль падал бы, хотя ни кольцо, ни микшер не аллоцируют. Поэтому тест
//! запускает сам себя с переменной окружения, а измеряет уже дочерний
//! процесс, в котором запущен ровно один тест: там харнессу нечего
//! печатать, пока идёт измерение. Тот же приём — в модуле `rt_profile`
//! (`audio/src/engine.rs`), правило зафиксировано в `docs/08-quality.md`, §4.
//!
//! **Харнесс измеряющего процесса — однопоточный:** дочерний процесс запускает
//! тест с `--test-threads=1`. При нескольких потоках `libtest` после запуска
//! потока теста аллоцирует свои учётные записи, и эти аллокации приходятся на
//! окно измерения. Подробнее — в `measure_in_child`.

use std::process::Command;

use gladplayer_audio::mixer::Mixer;
use gladplayer_audio::ring::RingProducer;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Переменная окружения: процесс запущен как «ребёнок» профиля.
const PROFILE_CHILD: &str = "GLADPLAYER_PROFILE_CHILD";

/// Сколько кадров в одном блоке.
const FRAMES: usize = 512;

/// Сколько секунд аудио играет расширенный ручной прогон
/// (docs/04-audio.md, §9).
const LONG_RUN_SECONDS: usize = 10;

/// Тест запущен как «ребёнок» профиля: пора измерять.
fn is_profile_child() -> bool {
    std::env::var_os(PROFILE_CHILD).is_some()
}

/// Измерить в отдельном процессе: запустить тот же тест с переменной
/// окружения и дождаться его результата.
///
/// Одного кода возврата мало: `libtest` при имени, не совпадающем ни с одним
/// тестом, печатает «running 0 tests» и выходит с кодом 0. Поэтому
/// проверяем, что дочерний процесс выполнил **ровно один** нужный тест.
///
/// `--test-threads=1` обязателен. При нескольких потоках `libtest` после
/// запуска потока теста аллоцирует свои учётные записи — таблицу
/// running-тестов (`HashMap`) и очередь таймаутов (`VecDeque`). Эти две
/// аллокации идут уже после старта потока теста, поэтому приходятся на окно
/// измерения: профиль падал, хотя кольцо и микшер не аллоцируют. С одним
/// потоком харнесс идёт по последовательной ветке и ждёт результат теста в
/// `recv()` — не аллоцируя ничего.
fn measure_in_child(test_name: &str, ignored: bool) {
    let exe = std::env::current_exe().expect("путь к тестовому бинарнику");
    let mut command = Command::new(exe);
    command.args(["--exact", test_name, "--nocapture", "--test-threads=1"]);
    if ignored {
        command.arg("--ignored");
    }
    let output = command
        .env(PROFILE_CHILD, "1")
        .output()
        .expect("профиль запускается в отдельном процессе");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "профиль INV-3 не прошёл:\n{stdout}\n{stderr}"
    );
    assert!(
        ran_single_test(test_name, &stdout),
        "профиль INV-3 не измерен: дочерний процесс не выполнил ровно один \
         тест `{test_name}`\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}

/// Проверить, что в выводе дочернего процесса — ровно один пройденный тест
/// с нужным именем.
///
/// `libtest` печатает «test <имя> ... ok» и итог «test result: ok. 1 passed;
/// 0 failed; …». Нужны оба признака: первый — что тест был, второй — что
/// он прошёл и он единственный.
fn ran_single_test(test_name: &str, stdout: &str) -> bool {
    let ran = stdout.lines().any(|line| {
        let line = line.trim();
        line.starts_with("test ") && line.contains(test_name) && line.ends_with(" ok")
    });
    let single = stdout.lines().any(|line| {
        line.starts_with("test result:")
            && line.contains("1 passed")
            && line.contains("0 failed")
            && line.contains("0 ignored")
    });
    ran && single
}

/// Короткий прогон в CI: кольцо и микшер не аллоцируют.
#[test]
fn ring_and_mixer_do_not_allocate() {
    if is_profile_child() {
        measure_ring_and_mixer();
        return;
    }
    measure_in_child("ring_and_mixer_do_not_allocate", false);
}

/// Расширенный ручной прогон — профиль INV-3: 10 секунд аудио.
///
/// Это профиль аллокаций кольца и микшера, а не прогон AC M1-1
/// «60 с без underrun».
///
/// Обычный тест в CI короткий; этот помечен `#[ignore]` и запускается
/// вручную:
/// `cargo test -p gladplayer-audio --test no_alloc -- --ignored --nocapture`.
#[test]
#[ignore]
fn ring_and_mixer_do_not_allocate_long_run() {
    if is_profile_child() {
        measure_ring_and_mixer_long_run();
        return;
    }
    measure_in_child("ring_and_mixer_do_not_allocate_long_run", true);
}

/// Измерение: кольцо и микшер не аллоцируют.
fn measure_ring_and_mixer() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let (mut producer, mut consumer) = RingProducer::new(2);
    let frames = FRAMES;
    let mut interleaved = vec![0.25_f32; frames * 2];
    producer.push_frames(&interleaved).expect("кольцо пусто");

    let mixer = Mixer::new(2);
    let mut out = vec![0.0_f32; frames * 2];

    let before = dhat::HeapStats::get().total_blocks;

    for _ in 0..64 {
        let read = consumer.read_frames(&mut interleaved);
        mixer.mix(&interleaved[..read * 2], read, &mut out);
    }

    let after = dhat::HeapStats::get().total_blocks;
    assert_eq!(after - before, 0, "кольцо или микшер аллоцировали");
}

/// Измерение: кольцо и микшер не аллоцируют на длинном прогоне.
fn measure_ring_and_mixer_long_run() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let (mut producer, mut consumer) = RingProducer::new(2);
    let frames = FRAMES;
    let mut interleaved = vec![0.25_f32; frames * 2];

    let mixer = Mixer::new(2);
    let mut out = vec![0.0_f32; frames * 2];

    let before = dhat::HeapStats::get().total_blocks;

    // 10 секунд при 44,1 кГц: 441 000 кадров по 512 — 861 итерация.
    let iterations = LONG_RUN_SECONDS * 44_100 / FRAMES;
    for _ in 0..iterations {
        producer.push_frames(&interleaved).expect("кольцо пусто");
        let read = consumer.read_frames(&mut interleaved);
        mixer.mix(&interleaved[..read * 2], read, &mut out);
    }

    let after = dhat::HeapStats::get().total_blocks;
    assert_eq!(after - before, 0, "кольцо или микшер аллоцировали");
}
