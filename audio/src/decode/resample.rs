//! Ресемплинг (docs/04-audio.md, §3).

use std::fmt;

use rubato::{
    Resampler as RubatoResampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType,
    WindowFunction,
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

/// Ресемплер между частотами файла и устройства.
pub struct Resampler {
    /// Фильтр `rubato`.
    filter: SincFixedIn<f32>,
    /// Число каналов.
    channels: usize,
    /// Частота на входе, Гц.
    input_rate: u32,
    /// Частота на выходе, Гц.
    output_rate: u32,
    /// Хвост прошлого блока по каналам: кадры, не набравшие полного чанка.
    carry: Vec<Vec<f32>>,
    /// Сколько входных кадров принято за всё время.
    input_frames: u64,
    /// Сколько выходных кадров отдано за всё время.
    output_frames: u64,
}

impl fmt::Debug for Resampler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `SincFixedIn` не реализует `Debug`, поэтому фильтр в вывод не идёт.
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
    /// (docs/04-audio.md, §3: частый случай).
    pub fn new(
        input_rate: u32,
        output_rate: u32,
        channels: usize,
    ) -> Result<Option<Self>, AudioError> {
        if channels == 0 {
            return Err(AudioError::Resample("нет каналов".to_owned()));
        }
        // Частота нулевой — битый файл или неверные настройки вывода:
        // соотношение частот не определено.
        if input_rate == 0 || output_rate == 0 {
            return Err(AudioError::Resample("частота равна нулю".to_owned()));
        }
        if input_rate == output_rate {
            return Ok(None);
        }
        let params = SincInterpolationParameters {
            sinc_len: SINC_LEN,
            f_cutoff: CUTOFF,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: OVERSAMPLING,
            window: WindowFunction::BlackmanHarris2,
        };
        // rubato 0.15: отношение частот и допустимый диапазон его изменения.
        let ratio = f64::from(output_rate) / f64::from(input_rate);
        let filter = SincFixedIn::<f32>::new(ratio, MAX_RELATIVE_RATIO, params, CHUNK, channels)
            .map_err(|err| AudioError::Resample(err.to_string()))?;
        Ok(Some(Self {
            filter,
            channels,
            input_rate,
            output_rate,
            carry: vec![Vec::new(); channels],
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
    /// входа произвольная: `SincFixedIn` обрабатывает ровно `CHUNK` кадров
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
            // rubato 0.15 на входе ждёт плоский массив по каналам.
            let input: Vec<Vec<f32>> = channels
                .iter()
                .map(|channel| channel[start..end].to_vec())
                .collect();
            let output = self
                .filter
                .process(&input, None)
                .map_err(|err| AudioError::Resample(err.to_string()))?;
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
        // Счётчики: принято кадров и отдано кадров за всё время.
        self.input_frames += frames as u64;
        self.output_frames += out.first().map_or(0, Vec::len) as u64;
        // Наружу — перемеженные кадры, как в кольце.
        Ok(interleave(&out))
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
    /// Длина выхода обязана совпасть с ожиданием: если и после второго шага
    /// кадров меньше, недостающие дописываются тишиной.
    pub fn flush(&mut self) -> Result<Vec<f32>, AudioError> {
        let ratio = f64::from(self.output_rate) / f64::from(self.input_rate);
        // Сколько кадров должно быть на выходе за всё время.
        let expected = (self.input_frames as f64 * ratio).round() as u64;
        // Сколько ещё не отдано.
        let missing = expected.saturating_sub(self.output_frames);
        let carry = std::mem::take(&mut self.carry);
        if missing == 0 {
            return Ok(Vec::new());
        }
        // `rubato` отклоняет пустой вход: если число кадров файла кратно
        // размеру чанка (256), хвоста не остаётся, и `process_partial` с
        // пустым входом вернул бы `InsufficientInputBufferSize`. Поэтому при
        // пустом хвосте передаём `None` — это «дослать содержимое фильтра
        // без входа» (`rubato-0.15.0/src/lib.rs`: с `None` буфер остаётся
        // заполненным тишиной). С хвостом — `Some`: вход дополняется тишиной
        // до полного чанка, так из фильтра выходит хвост сигнала.
        let tail: Option<&[Vec<f32>]> = if carry[0].is_empty() {
            None
        } else {
            Some(&carry[..])
        };
        let mut planes = self
            .filter
            .process_partial(tail, None)
            .map_err(|err| AudioError::Resample(err.to_string()))?;
        let mut frames = planes.first().map_or(0, Vec::len);
        if (frames as u64) < missing {
            // Второй шаг — «звон» фильтра из его буфера: вход пустой, и
            // фильтр досылает то, что в нём осталось. Без него не хватало
            // кадров на остатках 247..255 по модулю 256, и конец сигнала
            // терялся.
            let ring = self
                .filter
                .process_partial::<Vec<f32>>(None, None)
                .map_err(|err| AudioError::Resample(err.to_string()))?;
            for (plane, extra) in planes.iter_mut().zip(ring.iter()) {
                plane.extend_from_slice(extra);
            }
            frames = planes.first().map_or(0, Vec::len);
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
