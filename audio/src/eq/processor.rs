//! Каскад эквалайзера: preamp, десять полос, сглаживание (docs/04-audio.md, §7).
//!
//! Процессор живёт в замыкании RT-колбэка: состояние фильтров переживает
//! вызовы, аллокаций и блокировок внутри нет (INV-3).

use crate::eq::biquad::{BiquadState, Coefficients};
use crate::eq::{BAND_COUNT, BAND_FREQUENCIES, EqBands};
use crate::ring::MAX_CHANNELS;

/// Длительность сглаживания, мс.
pub const SMOOTHING_MS: u32 = 50;

/// Доля частоты, выше которой полоса обходится: предохранитель Найквиста.
///
/// Полоса 16 кГц при 48 кГц — это 0.33·fs, всё в порядке. При частоте
/// устройства 32 кГц — 0.5·fs, и формулы RBJ на таком шаге вырождаются.
pub const NYQUIST_GUARD: f32 = 0.45;

/// Добротность полосы: √2 (`docs/04-audio.md`, §7).
const BAND_Q: f32 = std::f32::consts::SQRT_2;

/// Полоса каскада: текущие и целевые коэффициенты, состояние фильтра.
#[derive(Clone, Copy, Debug)]
struct Band {
    /// Коэффициенты, которые применяются сейчас.
    current: Coefficients,
    /// Коэффициенты, с которых началась рампа.
    start: Coefficients,
    /// Коэффициенты, к которым идёт рампа.
    target: Coefficients,
    /// Состояние фильтра на канал.
    state: [BiquadState; MAX_CHANNELS],
    /// Полоса изменилась — её коэффициенты интерполируются.
    dirty: bool,
}

/// Процессор эквалайзера: каскад, сглаживание, кроссфейд wet/dry.
#[derive(Clone, Debug)]
pub struct EqProcessor {
    /// Частота потока вывода, Гц.
    sample_rate: f32,
    /// Полосы каскада.
    bands: [Band; BAND_COUNT],
    /// Текущее усиление preamp.
    preamp: f32,
    /// Усиление preamp, с которого началась рампа.
    preamp_start: f32,
    /// Целевое усиление preamp.
    preamp_target: f32,
    /// Остаток рампы коэффициентов, сэмплов.
    ramp_left: u32,
    /// Длина рампы коэффициентов, сэмплов.
    ramp_len: u32,
    /// Вес wet-сигнала: откуда идём.
    wet_start: f32,
    /// Вес wet-сигнала: текущий.
    wet: f32,
    /// Целевой вес wet-сигнала.
    wet_target: f32,
    /// Остаток рампы wet/dry, сэмплов.
    wet_left: u32,
    /// Длина рампы wet/dry, сэмплов.
    wet_len: u32,
    /// Эквалайзер включён.
    enabled: bool,
    /// Все полосы нулевые: цепочка — ровно единичный фильтр.
    flat: bool,
}

impl EqProcessor {
    /// Новый процессор для потока с частотой `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            bands: [Band {
                current: Coefficients::IDENTITY,
                start: Coefficients::IDENTITY,
                target: Coefficients::IDENTITY,
                state: [BiquadState::default(); MAX_CHANNELS],
                dirty: false,
            }; BAND_COUNT],
            preamp: 1.0,
            preamp_start: 1.0,
            preamp_target: 1.0,
            ramp_left: 0,
            ramp_len: 0,
            wet_start: 0.0,
            wet: 0.0,
            wet_target: 0.0,
            wet_left: 0,
            wet_len: 0,
            enabled: false,
            flat: true,
        }
    }

    /// Применить параметры: пересчитать цели и начать рампу.
    pub fn set_bands(&mut self, bands: &EqBands) {
        let mut changed = false;
        for (index, band) in self.bands.iter_mut().enumerate() {
            let target = band_coefficients(index, bands.bands[index], self.sample_rate);
            if target != band.target {
                band.target = target;
                band.dirty = true;
                changed = true;
            }
        }
        let preamp = 10f32.powf(bands.preamp_db / 20.0);
        if preamp != self.preamp_target {
            self.preamp_target = preamp;
            changed = true;
        }
        self.flat = bands.bands.iter().all(|gain| *gain == 0.0) && bands.preamp_db == 0.0;
        if bands.enabled != self.enabled {
            self.enabled = bands.enabled;
            if bands.enabled && self.wet == 0.0 {
                // Включение из сухого состояния: фильтры обнулены, чтобы в
                // кроссфейд не попал «хвост» прежней кривой. Если кроссфейд
                // ещё идёт, wet уже звучит — обнуление его бы сломало.
                self.reset();
            }
            self.start_wet_ramp();
            changed = true;
        }
        if changed {
            // Перезапуск рампы: всё, что в ней интерполируется, стартует от
            // своего живого значения. Иначе полоса, идущая в переходе,
            // откатилась бы к своему началу (`docs/04-audio.md`, §7).
            for band in &mut self.bands {
                if band.dirty {
                    band.start = band.current;
                }
            }
            self.preamp_start = self.preamp;
            self.ramp_len = self.smoothing_samples();
            self.ramp_left = self.ramp_len;
        }
    }

    /// Обнулить состояние фильтров: после seek или смены трека.
    pub fn reset(&mut self) {
        for band in &mut self.bands {
            for state in &mut band.state {
                state.reset();
            }
        }
    }

    /// Обработать перемеженные кадры на месте.
    ///
    /// `samples` — перемеженные кадры: на кадр `channels` сэмплов подряд
    /// (левый, затем правый) — как в кольце (`docs/04-audio.md`, §1).
    ///
    /// Размеры буферов не проверяются паникой: ошибка вызывающего не должна
    /// ронять RT-поток — паника в колбэке невозможна по построению
    /// (`docs/03-architecture.md` §7). Если буфер короче заявленного числа
    /// кадров, обрабатывается ровно `samples.len() / channels` целых кадров,
    /// а хвост буфера (сэмплы неполного кадра) остаётся нетронутым. Если
    /// каналов больше `MAX_CHANNELS`, состояний фильтров на них не хватает:
    /// кадры считаются с шагом `MAX_CHANNELS`, то есть буфер читается как
    /// поток с двумя каналами.
    pub fn process(&mut self, samples: &mut [f32], frames: usize, channels: usize) {
        if channels == 0 || frames == 0 {
            return;
        }
        // Каналов больше, чем состояние фильтров: лишние остаются как есть.
        let channels = channels.min(MAX_CHANNELS);
        // Кадров больше, чем помещается в буфер: берём столько, сколько есть.
        let frames = frames.min(samples.len() / channels);
        let ramp_total = self.ramp_len.max(1) as f32;
        let wet_total = self.wet_len.max(1) as f32;
        for frame in 0..frames {
            let interpolating = self.ramp_left > 0;
            let t = 1.0 - self.ramp_left as f32 / ramp_total;
            let progress = 1.0 - self.wet_left as f32 / wet_total;
            let wet = self.wet_start + (self.wet_target - self.wet_start) * progress;
            // Живой вес wet: повторное переключение во время кроссфейда
            // продолжает его от текущего значения, а не от зафиксированного.
            self.wet = wet;
            let preamp = self.preamp_start + (self.preamp_target - self.preamp_start) * t;
            self.preamp = preamp;
            // Обход: выключенный эквалайзер и плоская кривая не меняют сигнал.
            let bypass = !interpolating && self.wet_left == 0 && (!self.enabled || self.flat);
            if !bypass {
                for channel in 0..channels {
                    let index = frame * channels + channel;
                    let dry = samples[index];
                    let mut value = dry * preamp;
                    for band in &mut self.bands {
                        let coefficients = if interpolating && band.dirty {
                            let interpolated = Coefficients::lerp(&band.start, &band.target, t);
                            // Живое значение: смена полосы во время перехода
                            // начинается с него, а не с последнего settled.
                            band.current = interpolated;
                            interpolated
                        } else {
                            band.current
                        };
                        value = band.state[channel].process(value, &coefficients);
                    }
                    samples[index] = dry * (1.0 - wet) + value * wet;
                }
            }
            if self.ramp_left > 0 {
                self.ramp_left -= 1;
                if self.ramp_left == 0 {
                    for band in &mut self.bands {
                        band.current = band.target;
                        band.dirty = false;
                    }
                    self.preamp = self.preamp_target;
                    self.preamp_start = self.preamp_target;
                }
            }
            if self.wet_left > 0 {
                self.wet_left -= 1;
                if self.wet_left == 0 {
                    self.wet = self.wet_target;
                }
            }
        }
    }

    /// Начать рампу wet/dry: включение или выключение.
    fn start_wet_ramp(&mut self) {
        self.wet_start = self.wet;
        self.wet_target = if self.enabled { 1.0 } else { 0.0 };
        self.wet_len = self.smoothing_samples();
        self.wet_left = self.wet_len;
    }

    /// Длина рампы в сэмплах: 50 мс при частоте потока.
    fn smoothing_samples(&self) -> u32 {
        (SMOOTHING_MS as f32 * self.sample_rate / 1000.0).round() as u32
    }
}

/// Коэффициенты полосы: тип по частоте, предохранитель Найквиста.
fn band_coefficients(index: usize, gain_db: f32, sample_rate: f32) -> Coefficients {
    let f0 = BAND_FREQUENCIES[index];
    if f0 >= NYQUIST_GUARD * sample_rate {
        // Полоса выше предохранителя: обходим.
        return Coefficients::IDENTITY;
    }
    if index == 0 {
        Coefficients::low_shelf(f0, gain_db, sample_rate)
    } else if index + 1 == BAND_COUNT {
        Coefficients::high_shelf(f0, gain_db, sample_rate)
    } else {
        Coefficients::peaking(f0, gain_db, BAND_Q, sample_rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Частота теста, Гц.
    const RATE: f32 = 48_000.0;

    /// Метка хвоста буфера: значение вне диапазона сигнала, им помечается
    /// сэмпл, который обработка трогать не должна.
    const TAIL_MARK: f32 = -7.5;

    /// Набор полос: заданный preamp и усиления полос по списку.
    fn bands_with(preamp_db: f32, gains: &[(usize, f32)]) -> EqBands {
        let mut bands = [0.0f32; BAND_COUNT];
        for (index, gain) in gains {
            bands[*index] = *gain;
        }
        EqBands {
            enabled: true,
            preamp_db,
            bands,
        }
    }

    #[test]
    fn the_coefficients_reach_the_target_after_fifty_milliseconds() {
        let mut processor = EqProcessor::new(RATE);
        processor.set_bands(&bands_with(0.0, &[]));
        processor.set_bands(&bands_with(0.0, &[(4, 20.0)]));
        assert!(processor.ramp_left > 0, "рампа не началась");
        assert!(
            processor.bands[4].current != processor.bands[4].target,
            "прыгнули к цели"
        );

        let frames = RATE as usize / 10;
        let mut samples = vec![0.0f32; frames];
        processor.process(&mut samples, frames, 1);
        assert_eq!(processor.ramp_left, 0, "рампа не закончилась за 100 мс");
        assert_eq!(
            processor.bands[4].current, processor.bands[4].target,
            "не дошли до цели"
        );
    }

    #[test]
    fn the_band_above_the_nyquist_guard_is_bypassed() {
        // 16 кГц при 32 кГц — выше предохранителя (0.45·fs = 14.4 кГц).
        let coefficients = band_coefficients(9, 20.0, 32_000.0);
        assert_eq!(coefficients, Coefficients::IDENTITY);
    }

    /// Полоса, идущая в переходе, не откатывается при смене другой полосы.
    #[test]
    fn the_band_in_transition_is_not_rolled_back_by_another_change() {
        let mut processor = EqProcessor::new(RATE);
        processor.set_bands(&bands_with(0.0, &[]));
        processor.set_bands(&bands_with(0.0, &[(4, 20.0)]));
        let mut samples = vec![0.0f32; 1200];
        processor.process(&mut samples, 1200, 1);
        let live = processor.bands[4].current;
        assert_ne!(
            live,
            Coefficients::IDENTITY,
            "не дошли до середины перехода"
        );

        // Смена другой полосы перезапускает рампу: полоса 4 продолжает
        // переход от своего живого значения, а не откатывается к началу.
        processor.set_bands(&bands_with(0.0, &[(4, 20.0), (6, 20.0)]));
        assert_eq!(
            processor.bands[4].start, live,
            "рампа началась не от живого"
        );
        processor.process(&mut samples, 1, 1);
        let next = processor.bands[4].current;
        assert!((next.b0 - live.b0).abs() < 1e-3, "коэффициенты откатились");
        assert_ne!(
            processor.bands[4].current, processor.bands[4].target,
            "переход закончился"
        );
    }

    /// Preamp, идущий в переходе, не откатывается при смене полосы.
    #[test]
    fn the_preamp_in_transition_is_not_rolled_back_by_another_change() {
        let mut processor = EqProcessor::new(RATE);
        processor.set_bands(&bands_with(6.0, &[]));
        let mut samples = vec![0.0f32; 1200];
        processor.process(&mut samples, 1200, 1);
        let live = processor.preamp;
        assert!(
            live > 1.0 && live < 10f32.powf(6.0 / 20.0),
            "preamp не в переходе"
        );

        processor.set_bands(&bands_with(6.0, &[(4, 20.0)]));
        assert_eq!(processor.preamp_start, live, "рампа preamp не от живого");
        processor.process(&mut samples, 1, 1);
        assert!((processor.preamp - live).abs() < 1e-3, "preamp откатился");
    }

    /// Вес wet/dry при повторном переключении продолжается от живого.
    #[test]
    fn the_wet_weight_continues_from_the_live_value() {
        let mut processor = EqProcessor::new(RATE);
        processor.set_bands(&bands_with(0.0, &[(4, 6.0)]));
        let mut samples = vec![0.0f32; 1200];
        processor.process(&mut samples, 1200, 1);
        let live = processor.wet;
        assert!(live > 0.0 && live < 1.0, "вес wet не в переходе");

        // Выключение на середине кроссфейда: вес продолжается от живого.
        processor.set_bands(&EqBands {
            enabled: false,
            ..bands_with(0.0, &[(4, 6.0)])
        });
        assert_eq!(processor.wet_start, live, "кроссфейд не от живого веса");
        assert_eq!(processor.wet_target, 0.0, "вес wet должен идти к нулю");
    }

    /// Ошибка вызывающего не роняет процессор: короткий буфер и лишние
    /// каналы обрабатываются без паники.
    #[test]
    fn the_wrong_buffer_size_does_not_panic() {
        let mut processor = EqProcessor::new(RATE);
        processor.set_bands(&bands_with(0.0, &[(4, 6.0)]));

        // Буфер короче заявленного числа кадров.
        let mut short = vec![0.5f32; 10];
        processor.process(&mut short, 100, 2);
        assert!(
            short.iter().all(|value| value.is_finite()),
            "короткий буфер: не-число"
        );

        // Каналов больше, чем состояние фильтров.
        let mut wide = vec![0.5f32; 12];
        processor.process(&mut wide, 4, 3);
        assert!(
            wide.iter().all(|value| value.is_finite()),
            "лишние каналы: не-число"
        );
    }

    /// Контракт усечения: обработано ровно `samples.len() / channels` кадров,
    /// хвост буфера не тронут, паники нет.
    ///
    /// Число обработанных кадров видно по рампе: каждый кадр уменьшает её
    /// остаток на один сэмпл.
    #[test]
    fn the_short_buffer_is_truncated_to_the_whole_frames() {
        let mut processor = EqProcessor::new(RATE);
        processor.set_bands(&bands_with(0.0, &[(4, 6.0)]));

        // Буфер на 11 сэмплов при двух каналах: целых кадров — пять, а
        // одиннадцатый сэмпл — хвост неполного кадра.
        let mut samples = vec![0.5_f32; 11];
        samples[10] = TAIL_MARK;
        let ramp_before = processor.ramp_left;
        processor.process(&mut samples, 100, 2);

        assert_eq!(
            processor.ramp_left,
            ramp_before - 5,
            "обработано не пять кадров: буфер короче заявленного"
        );
        assert_eq!(samples[10], TAIL_MARK, "хвост буфера тронут");
        assert!(
            samples[..10].iter().all(|value| value.is_finite()),
            "короткий буфер: не-число"
        );
    }

    /// Каналов больше, чем состояний фильтров: кадры считаются с шагом
    /// `MAX_CHANNELS` — буфер читается как поток с двумя каналами.
    #[test]
    fn the_wide_buffer_is_read_with_the_two_channel_step() {
        let mut processor = EqProcessor::new(RATE);
        processor.set_bands(&bands_with(0.0, &[(4, 6.0)]));

        // Буфер на 13 сэмплов при трёх каналах: кадры считаются с шагом 2,
        // целых кадров — шесть, а тринадцатый сэмпл — хвост.
        let mut samples = vec![0.5_f32; 13];
        samples[12] = TAIL_MARK;
        let ramp_before = processor.ramp_left;
        processor.process(&mut samples, 100, 3);

        assert_eq!(
            processor.ramp_left,
            ramp_before - 6,
            "обработано не шесть кадров: шаг кадра — MAX_CHANNELS"
        );
        assert_eq!(samples[12], TAIL_MARK, "хвост буфера тронут");
        assert!(
            samples[..12].iter().all(|value| value.is_finite()),
            "лишние каналы: не-число"
        );
    }
}
