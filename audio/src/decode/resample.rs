//! Ресемплинг (docs/04-audio.md, §3).
//!
//! Два режима (docs/06-persistence.md, §3, переключатель «быстрый
//! ресемплер»): качественный — `SincFixedIn` (ADR-0017), быстрый —
//! `FftFixedIn` (запасной, на случай если качественный не уложится в
//! бюджет `resample_44_48`). Контракт обёртки для обоих один: вход —
//! произвольные порции, выход — точное число кадров `round(вход ×
//! соотношение)` после [`Resampler::flush`].

use std::fmt;

use rubato::{
    FftFixedIn, Resampler as RubatoResampler, SincFixedIn, SincInterpolationParameters,
    SincInterpolationType, WindowFunction,
};

use crate::event::AudioError;

/// Размер чанка ресемплера (кадров на канал).
const CHUNK: usize = 256;

/// Число тапов sinc-фильтра (docs/04-audio.md, §3).
const SINC_LEN: usize = 16;

/// Относительная частота среза sinc-фильтра.
const CUTOFF: f32 = 0.95;

/// Передискретизация sinc-фильтра.
const OVERSAMPLING: usize = 256;

/// Допустимое изменение соотношения частот за сессию.
///
/// Соотношение фиксировано: при смене устройства ресемплер пересоздаётся
/// (docs/04-audio.md, §3).
const MAX_RELATIVE_RATIO: f64 = 1.0;

/// Предельные частоты дискретизации для ресемплера, Гц.
///
/// Ограничивают экстремальные соотношения на битых файлах (например, 1 Гц →
/// 48 000 Гц), которые потребовали бы сотни мегабайт на буферы фильтра.
const MIN_SAMPLE_RATE: u32 = 4_000;
const MAX_SAMPLE_RATE: u32 = 768_000;

/// Предельное число шагов досылания хвоста фильтра в [`Resampler::flush`].
const MAX_FLUSH_STEPS: usize = 16;

/// Фильтр `rubato`: качественный sinc или быстрый FFT.
///
/// Оба фильтра едят ровно [`CHUNK`] кадров на вызов; `process_partial` —
/// общий дефолт-метод трейта `Resampler`: неполный вход дополняется нулями
/// до полного чанка, `None` досылает содержимое фильтра без входа.
enum Filter {
    /// Качественный ресемплер (ADR-0017): 16 тапов, Blackman-Harris 2.
    Sinc(SincFixedIn<f32>),
    /// Быстрый ресемплер: FFT-блоки, хуже на верхних частотах
    /// (docs/04-audio.md, §3).
    Fft(FftFixedIn<f32>),
}

impl Filter {
    /// Обработать полный чанк: плоский буфер по каналам.
    fn process(&mut self, input: &[Vec<f32>]) -> Result<Vec<Vec<f32>>, AudioError> {
        match self {
            Self::Sinc(filter) => filter
                .process(input, None)
                .map_err(|err| AudioError::Resample(err.to_string())),
            Self::Fft(filter) => filter
                .process(input, None)
                .map_err(|err| AudioError::Resample(err.to_string())),
        }
    }

    /// Дописать хвост: неполный вход дополняется нулями, `None` — дослать
    /// содержимое фильтра без входа.
    fn process_partial(&mut self, tail: Option<&[Vec<f32>]>) -> Result<Vec<Vec<f32>>, AudioError> {
        match self {
            Self::Sinc(filter) => filter
                .process_partial(tail, None)
                .map_err(|err| AudioError::Resample(err.to_string())),
            Self::Fft(filter) => filter
                .process_partial(tail, None)
                .map_err(|err| AudioError::Resample(err.to_string())),
        }
    }

    /// Задержка фильтра в выходных кадрах (`rubato::Resampler::output_delay`).
    fn output_delay(&self) -> usize {
        match self {
            Self::Sinc(filter) => filter.output_delay(),
            Self::Fft(filter) => filter.output_delay(),
        }
    }

    /// Сбросить фильтр в исходное состояние.
    fn reset(&mut self) {
        match self {
            Self::Sinc(filter) => filter.reset(),
            Self::Fft(filter) => filter.reset(),
        }
    }
}

/// Ресемплер между частотами файла и устройства.
pub struct Resampler {
    /// Фильтр `rubato`.
    filter: Filter,
    /// Число каналов.
    channels: usize,
    /// Частота на входе, Гц.
    input_rate: u32,
    /// Частота на выходе, Гц.
    output_rate: u32,
    /// Хвост прошлого блока по каналам: кадры, не набравшие полного чанка.
    carry: Vec<Vec<f32>>,
    /// Сколько ведущих кадров задержки фильтра осталось отбросить.
    pending_delay: usize,
    /// Сколько входных кадров принято за всё время.
    input_frames: u64,
    /// Сколько выходных кадров отдано за всё время.
    output_frames: u64,
}

impl fmt::Debug for Resampler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Фильтры `rubato` не реализуют `Debug`, поэтому фильтр в вывод не идёт.
        f.debug_struct("Resampler")
            .field("channels", &self.channels)
            .field("input_rate", &self.input_rate)
            .field("output_rate", &self.output_rate)
            .field("input_frames", &self.input_frames)
            .field("output_frames", &self.output_frames)
            .finish_non_exhaustive()
    }
}

impl Resampler {
    /// Новый ресемплер.
    ///
    /// При совпадении частот ресемплер не нужен — возвращается `None`
    /// (docs/04-audio.md, §3: частый случай). `fast` выбирает быстрый
    /// FFT-фильтр вместо качественного sinc (docs/06-persistence.md, §3,
    /// M5-R9).
    pub fn new(
        input_rate: u32,
        output_rate: u32,
        channels: usize,
        fast: bool,
    ) -> Result<Option<Self>, AudioError> {
        if channels == 0 {
            return Err(AudioError::Resample("нет каналов".to_owned()));
        }
        // Частота нулевой — битый файл или неверные настройки вывода:
        // соотношение частот не определено.
        if input_rate == 0 || output_rate == 0 {
            return Err(AudioError::Resample("частота равна нулю".to_owned()));
        }
        if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&input_rate)
            || !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&output_rate)
        {
            return Err(AudioError::Resample(format!(
                "частота вне допустимого диапазона: {input_rate} → {output_rate} Гц"
            )));
        }
        if input_rate == output_rate {
            return Ok(None);
        }
        let filter = if fast {
            // rubato 0.15: вход — ровно `CHUNK` кадров за вызов; выход за
            // вызов зависит от выравнивания по fft-блокам и меняется.
            Filter::Fft(
                FftFixedIn::<f32>::new(
                    input_rate as usize,
                    output_rate as usize,
                    CHUNK,
                    1,
                    channels,
                )
                .map_err(|err| AudioError::Resample(err.to_string()))?,
            )
        } else {
            let params = SincInterpolationParameters {
                sinc_len: SINC_LEN,
                f_cutoff: CUTOFF,
                interpolation: SincInterpolationType::Linear,
                oversampling_factor: OVERSAMPLING,
                window: WindowFunction::BlackmanHarris2,
            };
            // rubato 0.15: отношение частот и допустимый диапазон его изменения.
            let ratio = f64::from(output_rate) / f64::from(input_rate);
            Filter::Sinc(
                SincFixedIn::<f32>::new(ratio, MAX_RELATIVE_RATIO, params, CHUNK, channels)
                    .map_err(|err| AudioError::Resample(err.to_string()))?,
            )
        };
        let pending_delay = filter.output_delay();
        Ok(Some(Self {
            filter,
            channels,
            input_rate,
            output_rate,
            carry: vec![Vec::new(); channels],
            pending_delay,
            input_frames: 0,
            output_frames: 0,
        }))
    }

    /// Частота на входе.
    pub fn input_rate(&self) -> u32 {
        self.input_rate
    }

    /// Частота на выходе.
    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    /// Пересчитать перемеженные кадры. На входе и выходе — `f32`.
    ///
    /// `interleaved` — на кадр `channels` сэмплов подряд (левый, затем
    /// правый): та же раскладка, что в кольце (docs/04-audio.md, §1). Длина
    /// входа произвольная: фильтр обрабатывает ровно `CHUNK` кадров
    /// на канал за вызов, поэтому неполный чанк переносится в следующий вызов.
    pub fn process(&mut self, interleaved: &[f32]) -> Result<Vec<f32>, AudioError> {
        let frames = interleaved.len() / self.channels;
        if frames == 0 {
            return Ok(Vec::new());
        }
        // Разделение на каналы: в кольце кадры перемежены.
        let mut channels: Vec<Vec<f32>> = vec![Vec::with_capacity(frames); self.channels];
        for frame in 0..frames {
            for (channel, values) in channels.iter_mut().enumerate() {
                values.push(interleaved[frame * self.channels + channel]);
            }
        }
        // Хвост прошлого блока — вперёд.
        for (channel, tail) in channels.iter_mut().zip(self.carry.iter_mut()) {
            let mut merged = std::mem::take(tail);
            merged.append(channel);
            *channel = merged;
        }
        let total = channels[0].len();
        let chunks = total / CHUNK;
        let mut out: Vec<Vec<f32>> = vec![Vec::new(); self.channels];
        for chunk in 0..chunks {
            let start = chunk * CHUNK;
            let end = start + CHUNK;
            // rubato на входе ждёт плоский массив по каналам.
            let input: Vec<Vec<f32>> = channels
                .iter()
                .map(|channel| channel[start..end].to_vec())
                .collect();
            let output = self.filter.process(&input)?;
            for (index, channel) in output.into_iter().enumerate() {
                out[index].extend_from_slice(&channel);
            }
        }
        // Хвост короче чанка — в следующий блок.
        let consumed = chunks * CHUNK;
        self.carry = vec![Vec::new(); self.channels];
        if consumed < total {
            for (index, channel) in channels.iter().enumerate() {
                self.carry[index] = channel[consumed..].to_vec();
            }
        }
        // Отбрасываем ведущую задержку фильтра (особенно заметна в `FftFixedIn`,
        // где `output_delay()` составляет сотни кадров — >3 мс тишины).
        self.trim_delay(&mut out);
        // Счётчики: принято кадров и отдано кадров за всё время.
        self.input_frames += frames as u64;
        self.output_frames += out.first().map_or(0, Vec::len) as u64;
        // Наружу — перемеженные кадры, как в кольце.
        Ok(interleave(&out))
    }

    /// Отбросить ведущие нули задержки фильтра из плоского буфера по каналам.
    fn trim_delay(&mut self, planes: &mut [Vec<f32>]) {
        if self.pending_delay == 0 {
            return;
        }
        let frames = planes.first().map_or(0, Vec::len);
        let skip = self.pending_delay.min(frames);
        if skip == 0 {
            return;
        }
        for plane in planes {
            plane.drain(..skip);
        }
        self.pending_delay -= skip;
    }

    /// Сбросить ресемплер: фильтр и хвост — в исходное состояние.
    ///
    /// После перемотки в буфере фильтра остаётся перекрытие аудио до-сек-а:
    /// без сброса на выходе смешались бы кадры до и после перемотки
    /// (`rubato` хранит перекрытие внутри фильтра, `rubato-0.15.0/src/lib.rs`:
    /// трейт-метод `Resampler::reset`).
    ///
    /// Счётчики кадров обнуляются вместе с фильтром: хвост считается от
    /// числа принятых кадров, и без сброса `flush()` дописал бы в конец
    /// трека кадры, которых никто не декодировал.
    pub fn reset(&mut self) {
        self.filter.reset();
        self.carry = vec![Vec::new(); self.channels];
        self.pending_delay = self.filter.output_delay();
        self.input_frames = 0;
        self.output_frames = 0;
    }

    /// Дописать хвост трека: кадры, не набравшие полного чанка.
    ///
    /// Ресемплер — фильтр, поэтому в конце трека в нём остаётся хвост фильтра.
    /// Число кадров на выходе за всё время должно совпасть с
    /// `round(вход × соотношение)`: иначе трек теряет кадры или получает
    /// лишние (docs/04-audio.md, §9: не более 1 мс тишины на стыке).
    ///
    /// Обрезка по остатку хвоста, а не по «невыбранному» числу кадров: иначе
    /// на каждом треке теряется около десяти кадров.
    ///
    /// Хвост добирается в два шага. Первый `process_partial` отдаёт конец
    /// сигнала: вход неполного чанка дополняется тишиной до полного чанка,
    /// и из фильтра выходит хвост сигнала. Второй вызов — «звон» фильтра из
    /// его буфера (вход пустой): без него на остатках 247..255 кадров по
    /// модулю 256 не хватало до десяти кадров, и конец сигнала терялся.
    ///
    /// У FFT-фильтра выход за вызов зависит от выравнивания по fft-блокам
    /// и может быть меньше ожидаемого: недостающие кадры дописываются
    /// тишиной, контракт длины сохраняется.
    ///
    /// Длина выхода обязана совпасть с ожиданием: если и после второго шага
    /// кадров меньше, недостающие дописываются тишиной.
    pub fn flush(&mut self) -> Result<Vec<f32>, AudioError> {
        let ratio = f64::from(self.output_rate) / f64::from(self.input_rate);
        // Сколько кадров должно быть на выходе за всё время.
        let expected = (self.input_frames as f64 * ratio).round() as u64;
        // Сколько ещё не отдано.
        let missing = expected.saturating_sub(self.output_frames);
        let carry = std::mem::replace(&mut self.carry, vec![Vec::new(); self.channels]);
        if missing == 0 {
            return Ok(Vec::new());
        }
        // `rubato` отклоняет пустой вход: если число кадров файла кратно
        // размеру чанка (256), хвоста не остаётся, и `process_partial` с
        // пустым входом вернул бы `InsufficientInputBufferSize`. Поэтому при
        // пустом хвосте передаём `None` — это «дослать содержимое фильтра
        // без входа». С хвостом — `Some`: вход дополняется тишиной до полного
        // чанка, так из фильтра выходит хвост сигнала.
        let tail: Option<&[Vec<f32>]> = if carry.first().is_none_or(Vec::is_empty) {
            None
        } else {
            Some(&carry[..])
        };
        let mut planes = self.filter.process_partial(tail)?;
        self.trim_delay(&mut planes);
        let mut frames = planes.first().map_or(0, Vec::len);
        // Добираем хвост из буфера фильтра (в `FftFixedIn` при крупном окне
        // FFT может понадобиться больше двух вызовов `process_partial(None)`).
        for _ in 0..MAX_FLUSH_STEPS {
            if (frames as u64) >= missing {
                break;
            }
            let mut ring = self.filter.process_partial(None)?;
            let raw_frames = ring.first().map_or(0, Vec::len);
            self.trim_delay(&mut ring);
            for (plane, extra) in planes.iter_mut().zip(ring.iter()) {
                plane.extend_from_slice(extra);
            }
            frames = planes.first().map_or(0, Vec::len);
            if raw_frames == 0 {
                break;
            }
        }
        // Наружу — ровно недостающее число кадров: «звон» фильтра за пределами
        // сигнала в трек не попадает. Если фильтр не дал столько, недостающие
        // кадры — тишина: длина выхода обязана совпасть с ожиданием.
        let take = (missing as usize).min(frames);
        let out: Vec<Vec<f32>> = planes
            .iter()
            .map(|plane| {
                let mut taken = plane[..take].to_vec();
                taken.resize(missing as usize, 0.0);
                taken
            })
            .collect();
        self.output_frames += out.first().map_or(0, Vec::len) as u64;
        Ok(interleave(&out))
    }
}

/// Перемешать каналы: на кадр — `channels` сэмплов подряд.
fn interleave(planes: &[Vec<f32>]) -> Vec<f32> {
    let frames = planes.first().map_or(0, Vec::len);
    let mut result = Vec::with_capacity(frames * planes.len());
    for frame in 0..frames {
        for plane in planes {
            result.push(plane[frame]);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Синус 440 Гц, нормированная амплитуда.
    fn sine(rate: u32, frames: usize) -> Vec<f32> {
        let mut samples = Vec::with_capacity(frames * 2);
        for frame in 0..frames {
            let value = (frame as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.5;
            samples.push(value);
            samples.push(value);
        }
        samples
    }

    /// Энергия сигнала: среднее квадратов сэмплов.
    fn energy(samples: &[f32]) -> f32 {
        samples.iter().map(|value| value * value).sum::<f32>() / samples.len() as f32
    }

    /// Полный прогон: вход порциями произвольной длины, затем flush.
    ///
    /// Контракт (docs/04-audio.md, §9): выход за всё время — ровно
    /// `round(вход × соотношение)` кадров, сигнал не тишина.
    fn run(mode: &str, fast: bool) {
        const INPUT_RATE: u32 = 44_100;
        const OUTPUT_RATE: u32 = 48_000;
        const FRAMES: usize = 44_100;
        let mut resampler = Resampler::new(INPUT_RATE, OUTPUT_RATE, 2, fast)
            .expect("ресемплер создаётся")
            .expect("частоты разные — фильтр есть");
        let input = sine(INPUT_RATE, FRAMES);
        let mut fed = 0;
        let mut out = Vec::new();
        // Порции произвольной длины: обёртка обязана переживать любые
        // размеры, как реальные пакеты декодера. Порции — целые кадры,
        // как из декодера: нечётная длина рвала кадр и теряла сэмпл.
        for size in [732, 1024, 254, 256, 2, 4096, 334] {
            while fed + size <= input.len() {
                out.extend_from_slice(
                    &resampler
                        .process(&input[fed..fed + size])
                        .expect("обработано"),
                );
                fed += size;
            }
        }
        out.extend_from_slice(&resampler.process(&input[fed..]).expect("остаток обработан"));
        out.extend_from_slice(&resampler.flush().expect("хвост дописан"));

        let expected = ((FRAMES as f64) * f64::from(OUTPUT_RATE) / f64::from(INPUT_RATE)).round();
        assert_eq!(
            out.len() as f64 / 2.0,
            expected,
            "{mode}: число кадров на выходе обязано совпасть с ожиданием"
        );
        assert!(
            energy(&out) > 0.01,
            "{mode}: на выходе тишина — сигнал потерян"
        );
    }

    #[test]
    fn quality_resampler_keeps_the_frame_contract() {
        run("quality", false);
    }

    /// Быстрый FFT-ресемплер держит тот же контракт длины и выдает сигнал
    /// (docs/04-audio.md, §3: запасной режим).
    #[test]
    fn fast_resampler_keeps_the_frame_contract() {
        run("fast", true);
    }

    /// Совпадающие частоты: ресемплера нет, режим ни при чём.
    #[test]
    fn equal_rates_need_no_resampler() {
        assert!(
            Resampler::new(48_000, 48_000, 2, true)
                .expect("ok")
                .is_none()
        );
    }

    /// Сброс после перемотки: счётчики обнуляются, flush после сброса
    /// ничего не дописывает.
    #[test]
    fn reset_clears_the_counters() {
        let mut resampler = Resampler::new(44_100, 48_000, 2, true)
            .expect("ресемплер создаётся")
            .expect("частоты разные — фильтр есть");
        let _ = resampler.process(&sine(44_100, 1_000)).expect("обработано");
        resampler.reset();
        let tail = resampler.flush().expect("хвост пуст");
        assert!(tail.is_empty(), "после сброса хвоста быть не должно");
    }

    #[test]
    fn repeated_flush_does_not_panic_and_extreme_rates_are_rejected() {
        let mut resampler = Resampler::new(44_100, 48_000, 2, true)
            .expect("ресемплер создаётся")
            .expect("частоты разные");
        let _ = resampler.process(&sine(44_100, 100)).expect("обработано");
        let _ = resampler.flush().expect("первый flush");
        let second = resampler.flush().expect("повторный flush не паникует");
        assert!(second.is_empty());

        assert!(Resampler::new(1, 48_000, 2, false).is_err());
        assert!(Resampler::new(48_000, 1_000_000, 2, true).is_err());
    }
}
