//! Декодирование трека. Реальный декодер — в задаче 8, здесь — тишина.

use std::time::Duration;

use crate::event::AudioError;

/// Число каналов у декодера тишины: стерео.
const SILENCE_CHANNELS: usize = 2;

/// Кадров в одном блоке декодера тишины.
const SILENCE_BLOCK_FRAMES: usize = 4096;

/// Источник аудио для декодер-потока.
pub trait TrackDecoder: Send {
    /// Следующий блок сэмплов: перемеженные кадры — на кадр `channels` сэмплов подряд.
    ///
    /// Длина блока кратна числу каналов потока: неполный кадр в кольцо не
    /// пишется (docs/04-audio.md, §5).
    /// `None` — конец файла.
    fn decode_next(&mut self) -> Result<Option<Vec<f32>>, AudioError>;

    /// Оценка длительности, если известна.
    fn duration_hint(&self) -> Option<Duration>;

    /// Частота файла.
    fn sample_rate(&self) -> u32;

    /// Кодек — для бейджа в интерфейсе.
    fn codec(&self) -> &'static str;
}

/// Декодер тишины: тесты движка и самопроверка.
#[derive(Clone, Debug)]
pub struct SilenceDecoder {
    remaining: u64,
    sample_rate: u32,
    frames_per_block: usize,
}

impl SilenceDecoder {
    /// Тишина заданной длительности.
    pub fn new(duration: Duration, sample_rate: u32) -> Self {
        Self {
            remaining: (duration.as_secs_f64() * f64::from(sample_rate)) as u64,
            sample_rate,
            frames_per_block: SILENCE_BLOCK_FRAMES,
        }
    }
}

impl TrackDecoder for SilenceDecoder {
    fn decode_next(&mut self) -> Result<Option<Vec<f32>>, AudioError> {
        if self.remaining == 0 {
            return Ok(None);
        }
        let frames = self.frames_per_block.min(self.remaining as usize);
        self.remaining -= frames as u64;
        Ok(Some(vec![0.0_f32; frames * SILENCE_CHANNELS]))
    }

    fn duration_hint(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(
            self.remaining as f64 / f64::from(self.sample_rate),
        ))
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn codec(&self) -> &'static str {
        "SILENCE"
    }
}
