//! Интеграционные тесты DSP эквалайзера: каскад, сглаживание, кроссфейд,
//! сброс и АЧХ.
//!
//! Тесты работают через публичный API `EqProcessor`: приватный доступ к
//! состоянию процессора нужен только юнит-тестам модуля процессора.
//!
//! АЧХ меряется методом Гёрцеля: синус на частоте полосы, амплитуда отклика
//! — `2·√P/N`, где `P` — мощность по формуле Гёрцеля. Допуск — ±0.5 дБ
//! (`docs/09-roadmap.md`, M3-1).

use gladplayer_audio::eq::processor::EqProcessor;
use gladplayer_audio::eq::{BAND_COUNT, BAND_FREQUENCIES, EqBands};

/// Частота теста, Гц.
const RATE: f32 = 48_000.0;

/// Частота тестового сигнала, Гц: наклон сигнала в формулах задаёт она, а не
/// частота полосы.
const SIGNAL_HZ: f32 = 1000.0;

/// Разогрев: 100 мс — хватает на рампу сглаживания (50 мс) и переходный
/// процесс фильтра.
const WARMUP: usize = 4_800;

/// Длина измерения: 250 мс.
const MEASURE: usize = 12_000;

/// Допуск отклонения АЧХ, дБ.
const TOLERANCE_DB: f32 = 0.5;

/// Допуск спада АЧХ на полумощностных точках, дБ.
///
/// Окно ±0.05 дБ фиксирует добротность полосы с точностью около ±0.03:
/// при Q = 1.39 спад на 708 Гц — 2.940 дБ, при Q = 1.45 — 3.062 дБ, оба
/// вне окна. Расчётная величина (cookbook RBJ, Q = √2) — 2.995 дБ; при
/// штатном значении измерение отличается от расчёта на 0.005 дБ (метод
/// измерения), до края окна — 0.045 дБ.
const DROP_TOLERANCE_DB: f32 = 0.05;

/// Спад от пика на 708 Гц по расчёту cookbook RBJ, дБ.
const DROP_AT_708_DB: f32 = 2.995;

/// Спад от пика на 1412 Гц по расчёту cookbook RBJ, дБ.
const DROP_AT_1412_DB: f32 = 2.999;

/// Длина рампы сглаживания, сэмплов: 50 мс при 48 кГц.
///
/// Тишина этой длины доводит рампу коэффициентов до цели, а от тишины
/// состояние фильтров не растёт. Тест сброса привязан к этой длине: при
/// другой длине сглаживания рампа не успеет завершиться и сравнение будет
/// неверным.
const SMOOTHING_SAMPLES: usize = 2_400;

/// Усиление одной полосы, дБ.
const BOOST_DB: f32 = 6.0;

/// Нижняя граница измерения, Гц: ниже любой полосы.
const LOW_EDGE_HZ: f32 = 20.0;

/// Верхняя граница измерения, Гц: выше любой полосы.
const HIGH_EDGE_HZ: f32 = 20_000.0;

/// Синус на частоте `f0` длиной `frames`.
fn sine(f0: f32, frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|index| (2.0 * std::f32::consts::PI * f0 * index as f32 / RATE).sin())
        .collect()
}

/// Обработать сигнал процессором.
fn run(processor: &mut EqProcessor, signal: &[f32]) -> Vec<f32> {
    let mut samples = signal.to_vec();
    let frames = samples.len();
    processor.process(&mut samples, frames, 1);
    samples
}

/// Амплитуда сигнала по второй половине отрезка.
fn amplitude_tail(samples: &[f32]) -> f32 {
    samples[samples.len() / 2..]
        .iter()
        .fold(0.0f32, |peak, value| peak.max(value.abs()))
}

/// Мощность сигнала по формуле Гёрцеля для частоты `f0`.
fn goertzel_power(samples: &[f32], f0: f32) -> f32 {
    let omega = 2.0 * std::f32::consts::PI * f0 / RATE;
    let cosine = omega.cos();
    let mut previous = 0.0f32;
    let mut before_previous = 0.0f32;
    for sample in samples {
        let value = sample + 2.0 * cosine * previous - before_previous;
        before_previous = previous;
        previous = value;
    }
    previous * previous + before_previous * before_previous
        - 2.0 * previous * before_previous * cosine
}

/// Амплитуда сигнала на частоте `f0`: `2·√P/N`.
fn amplitude_at(samples: &[f32], f0: f32) -> f32 {
    2.0 * goertzel_power(samples, f0).sqrt() / samples.len() as f32
}

/// Процессор с одной усиленной полосой `index`.
fn processor_with_band(index: usize) -> EqProcessor {
    let mut processor = EqProcessor::new(RATE);
    let mut bands = [0.0f32; BAND_COUNT];
    bands[index] = BOOST_DB;
    processor.set_bands(&EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands,
    });
    processor
}

/// Усиление отклика на частоте `f0`, дБ: процессор с одной усиленной полосой
/// `index`, на входе — синус на `f0`.
fn gain_db_at(index: usize, f0: f32) -> f32 {
    let mut processor = processor_with_band(index);
    // Разогрев: рампа сглаживания должна закончиться, иначе меряется
    // промежуточное состояние, а не установившееся.
    run(&mut processor, &sine(f0, WARMUP));
    let samples = run(&mut processor, &sine(f0, MEASURE));
    20.0 * amplitude_at(&samples, f0).log10()
}

/// Проверить отклонение АЧХ.
fn assert_gain(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= TOLERANCE_DB,
        "усиление {actual} дБ, ожидалось {expected} дБ (допуск ±{TOLERANCE_DB} дБ)"
    );
}

/// Спад отклика от пика своей полосы на частоте `f0`, дБ.
///
/// Пик меряется на частоте самой полосы — это и есть верхняя точка, от
/// которой считается спад.
fn drop_db_at(index: usize, f0: f32) -> f32 {
    let peak = gain_db_at(index, BAND_FREQUENCIES[index]);
    peak - gain_db_at(index, f0)
}

#[test]
fn the_cascade_raises_the_boosted_band() {
    let mut processor = processor_with_band(4);
    let samples = run(&mut processor, &sine(1000.0, RATE as usize));
    let amplitude = amplitude_tail(&samples);
    let expected = 10f32.powf(BOOST_DB / 20.0);
    assert!(
        (amplitude - expected).abs() / expected < 0.02,
        "усиление своей полосы: {amplitude}, ожидалось {expected}"
    );
}

#[test]
fn the_disabled_processor_leaves_the_signal_untouched() {
    let mut processor = EqProcessor::new(RATE);
    processor.set_bands(&EqBands {
        enabled: false,
        preamp_db: 0.0,
        bands: [BOOST_DB; BAND_COUNT],
    });
    let signal = sine(1000.0, 1024);
    let samples = run(&mut processor, &signal);
    // Проверяется сигнал, а не обход цепочки: при выключенном эквалайзере
    // вес wet нулевой, и выход равен сухому сигналу. Обход (цепочка не
    // считается вовсе) проверяет соседний тест про плоскую кривую.
    assert_eq!(samples, signal, "выключенный эквалайзер меняет сигнал");
}

#[test]
fn the_flat_processor_leaves_the_signal_untouched() {
    let mut processor = EqProcessor::new(RATE);
    processor.set_bands(&EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands: [0.0; BAND_COUNT],
    });
    let signal = sine(1000.0, 12_000);
    let samples = run(&mut processor, &signal);
    // Вторая половина — после рампы wet/dry (50 мс).
    assert_eq!(
        &samples[6_000..],
        &signal[6_000..],
        "плоская кривая меняет сигнал"
    );
}

/// Кроссфейд wet/dry: включение и выключение не рвут сигнал, а вес wet
/// доходит до нуля за 50 мс.
#[test]
fn the_crossfade_reaches_the_dry_signal_within_fifty_milliseconds() {
    let mut bands = [0.0f32; BAND_COUNT];
    bands[4] = BOOST_DB;
    let frames = RATE as usize;
    let signal = sine(SIGNAL_HZ, frames);
    let mut samples = signal.clone();

    let mut processor = EqProcessor::new(RATE);
    // Включение: рампа wet 0 → 1 и рампа коэффициентов, обе по 50 мс.
    processor.set_bands(&EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands,
    });
    // Выключение — в пике синуса: там разрыв кроссфейда виден целиком.
    let switch = 30012;
    processor.process(&mut samples[..switch], switch, 1);
    processor.set_bands(&EqBands {
        enabled: false,
        preamp_db: 0.0,
        bands,
    });
    processor.process(&mut samples[switch..], frames - switch, 1);

    // Непрерывность: выход меняется не быстрее наклона сигнала. Во время
    // кроссфейда выход — смесь сухого сигнала и усиленного (+6 дБ), то есть
    // амплитуда до 2, и наклон до 2·2π·f0/fs = 0.262. Граница — три наклона
    // сухого сигнала (0.393): запас на переход амплитуды. Сломанный
    // кроссфейд (переход за один сэмпл) прыгает на ≈1.0 — такой разрыв
    // тест ловит.
    let bound = 3.0 * 2.0 * std::f32::consts::PI * SIGNAL_HZ / RATE;
    let mut steepest = 0.0f32;
    for index in 0..frames - 1 {
        steepest = steepest.max((samples[index + 1] - samples[index]).abs());
    }
    assert!(
        steepest < bound,
        "разрыв в кроссфейде wet/dry: {steepest}, граница {bound}"
    );

    // Вес wet доходит до нуля за 50 мс (2400 сэмплов): после кроссфейда
    // выход — сухой сигнал, побайтово.
    let crossfade = SMOOTHING_SAMPLES;
    assert_eq!(
        &samples[switch + crossfade..],
        &signal[switch + crossfade..],
        "после выключения выход не вернулся к сухому сигналу"
    );
    // И не раньше: за сэмпл до конца кроссфейда выход ещё не сухой.
    assert_ne!(
        samples[switch + crossfade - 1],
        signal[switch + crossfade - 1],
        "кроссфейд закончился раньше 50 мс"
    );
}

#[test]
fn the_reset_clears_the_filter_state() {
    let bands = EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands: [BOOST_DB; BAND_COUNT],
    };
    let signal = sine(1000.0, 512);
    let warmup = sine(1000.0, 4_800);

    // Процессор с историей: прогрев возбудил состояние фильтров.
    let mut processor = EqProcessor::new(RATE);
    processor.set_bands(&bands);
    let mut samples = warmup.clone();
    let frames = samples.len();
    processor.process(&mut samples, frames, 1);
    processor.reset();
    let after_reset = run(&mut processor, &signal);

    // Процессор без истории: та же кривая, но состояние фильтров не
    // возбуждалось. Тишина доводит рампу коэффициентов (50 мс), а от тишины
    // состояние не растёт — оно остаётся нулевым, как у нового процессора.
    let mut virgin = EqProcessor::new(RATE);
    virgin.set_bands(&bands);
    let mut silence = vec![0.0f32; SMOOTHING_SAMPLES];
    let frames = silence.len();
    virgin.process(&mut silence, frames, 1);
    let untouched = run(&mut virgin, &signal);

    assert_eq!(
        after_reset, untouched,
        "после сброса состояние фильтра пустое, как у процессора без истории"
    );
}

#[test]
fn the_smoothing_removes_the_jump() {
    let mut processor = EqProcessor::new(RATE);
    processor.set_bands(&EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands: [0.0; BAND_COUNT],
    });
    let frames = RATE as usize;
    // Смена полосы — в пике синуса: sin(2π·1000·30012/48000) = 1. В нуле
    // синуса (n = 24000) шаг сигнала максимален (0.1305), и разрыв не виден:
    // мгновенная смена даёт скачок 0.1641 — в 1.26 раза больше естественного.
    // В пике шаг сигнала минимален (0.0085), и разрыв проявляется: мгновенная
    // смена коэффициентов даёт скачок 0.1716 — в 20 раз больше естественного.
    let switch = 30012;
    let signal = sine(SIGNAL_HZ, frames);
    let mut samples = signal.clone();
    // До смены — плоско: полосы нулевые, сигнал не меняется.
    processor.process(&mut samples[..switch], switch, 1);

    let mut bands = [0.0f32; BAND_COUNT];
    bands[4] = 20.0;
    processor.set_bands(&EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands,
    });
    processor.process(&mut samples[switch..], frames - switch, 1);

    // Разрыв в самой точке смены: в пике сигнал почти не меняется, значит и
    // выход не должен прыгать. Граница — четыре естественных шага синуса
    // (0.0341): рампа амплитуды добавляет не больше (10 − 1) / 2400 ≈ 0.004 на
    // сэмпл, остальное — запас. Со сглаживанием скачок 0.0085, при мгновенной
    // смене коэффициентов — 0.1716, и тест падает.
    let natural = (signal[switch] - signal[switch - 1]).abs();
    let jump = (samples[switch] - samples[switch - 1]).abs();
    assert!(
        jump <= natural * 4.0,
        "разрыв в точке смены полосы: {jump}, естественный шаг сигнала {natural}"
    );

    // После смены выход меняется не быстрее наклона усиленного сигнала:
    // амплитуда выхода — до 10 (вход 1, усиление ×10), берём 11 с запасом на
    // переходный процесс; наклон синуса амплитуды A — A·2π·f0/fs. В формуле
    // частота сигнала, а не полосы: сейчас они совпадают, но наклон задаёт
    // именно сигнал. Граница — 1.4399, фактический максимум по симуляции
    // каскада — 1.3058.
    let bound = 11.0 * 2.0 * std::f32::consts::PI * SIGNAL_HZ / RATE;
    let mut steepest = 0.0f32;
    for index in switch..frames - 1 {
        steepest = steepest.max((samples[index + 1] - samples[index]).abs());
    }
    assert!(
        steepest < bound,
        "скачок при смене полосы: {steepest}, граница {bound}"
    );
}

#[test]
fn the_response_at_a_peak_band_matches_the_calculated_gain() {
    // Восемь средних полос — пики: на своей частоте усиление полное.
    for (index, &f0) in BAND_FREQUENCIES.iter().enumerate() {
        // Крайние полосы — полки: их усиление считает другой тест.
        if index == 0 || index + 1 == BAND_COUNT {
            continue;
        }
        assert_gain(gain_db_at(index, f0), BOOST_DB);
    }
}

/// Добротность полосы — √2: спад от пика на полумощностных точках.
///
/// Истинные полумощностные точки пика 1000 Гц при Q = √2 — 706.8 и
/// 1413.9 Гц (cookbook RBJ). Меряем на ближайших корзинах ДПФ: при длине
/// измерения 12 000 сэмплов шаг сетки 4 Гц, поэтому 708 и 1412 Гц — корзины
/// 177 и 353, и утечки Гёрцеля нет.
#[test]
fn the_response_drops_three_decibels_at_the_half_power_points() {
    let low = drop_db_at(4, 708.0);
    assert!(
        (low - DROP_AT_708_DB).abs() <= DROP_TOLERANCE_DB,
        "спад на 708 Гц: {low} дБ, ожидалось {DROP_AT_708_DB} дБ \
         (допуск ±{DROP_TOLERANCE_DB} дБ)"
    );
    let high = drop_db_at(4, 1412.0);
    assert!(
        (high - DROP_AT_1412_DB).abs() <= DROP_TOLERANCE_DB,
        "спад на 1412 Гц: {high} дБ, ожидалось {DROP_AT_1412_DB} дБ \
         (допуск ±{DROP_TOLERANCE_DB} дБ)"
    );
}

#[test]
fn the_response_at_a_shelf_cutoff_is_half_the_gain() {
    // Крайние полосы — полки: на частоте среза усиление вдвое меньше.
    assert_gain(gain_db_at(0, BAND_FREQUENCIES[0]), BOOST_DB / 2.0);
    assert_gain(
        gain_db_at(BAND_COUNT - 1, BAND_FREQUENCIES[BAND_COUNT - 1]),
        BOOST_DB / 2.0,
    );
}

#[test]
fn the_response_at_the_opposite_edge_is_unchanged() {
    // Нижняя полка не трогает верхний край, верхняя — нижний.
    assert_gain(gain_db_at(0, HIGH_EDGE_HZ), 0.0);
    assert_gain(gain_db_at(BAND_COUNT - 1, LOW_EDGE_HZ), 0.0);
}
