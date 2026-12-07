//! Lock-free кольцо между декодером и RT-колбэком (INV-3).
//!
//! Элемент кольца — один сэмпл `f32`. Кадр занимает `channels` сэмплов подряд
//! в перемеженном порядке: на кадр — каналы подряд (канал 0, затем канал 1).
//!
//! Ёмкость задана в кадрах (`RING_FRAMES`), а `rtrb` считает сэмплы, поэтому
//! буфер создаётся на `RING_FRAMES * channels` сэмплов.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rtrb::{Consumer, Producer};

/// Ёмкость кольца в кадрах (~93 мс при 44.1 кГц).
pub const RING_FRAMES: usize = 4096;

/// Сколько кадров заливается в кольцо до старта воспроизведения.
pub const PREFILL_FRAMES: usize = 2048;

/// Сколько кадров записывается в кольцо одной операцией.
///
/// Меньше ёмкости кольца: запись идёт «всё или ничего», поэтому блок
/// декодера (4096 кадров) ложится в кольцо четырьмя частями.
pub const RING_WRITE_FRAMES: usize = 1024;

/// Максимум каналов, которые умеет кольцо.
pub const MAX_CHANNELS: usize = 2;

/// Счётчик голоданий кольца.
#[derive(Clone, Debug, Default)]
pub struct UnderrunCounter {
    counter: Arc<AtomicU64>,
}

impl UnderrunCounter {
    /// Новый счётчик.
    pub fn new() -> Self {
        Self {
            counter: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Добавить число голодних кадров.
    pub fn add(&self, frames: u64) {
        self.counter.fetch_add(frames, Ordering::Relaxed);
    }

    /// Текущее значение.
    pub fn get(&self) -> u64 {
        self.counter.load(Ordering::Relaxed)
    }
}

/// Сторона декодера: пишет кадры в кольцо.
#[derive(Debug)]
pub struct RingProducer {
    producer: Producer<f32>,
    channels: usize,
}

/// Сторона колбэка: читает кадры из кольца.
#[derive(Debug)]
pub struct RingConsumer {
    consumer: Consumer<f32>,
    channels: usize,
    underruns: UnderrunCounter,
    /// Остаток прошлого чтения: меньше `channels` сэмплов.
    carry: [f32; MAX_CHANNELS],
    /// Сколько сэмплов в остатке.
    carry_len: usize,
}

/// Кольцо переполнено: записанный блок не поместился целиком.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RingFull;

impl RingProducer {
    /// Создать пару «производитель — потребитель».
    ///
    /// `channels` — число каналов потока (1 или 2).
    pub fn new(channels: usize) -> (Self, RingConsumer) {
        assert!(
            (1..=MAX_CHANNELS).contains(&channels),
            "кольцо умеет от 1 до {MAX_CHANNELS} каналов"
        );
        let (producer, consumer) = rtrb::RingBuffer::new(RING_FRAMES * channels);
        (
            Self { producer, channels },
            RingConsumer {
                consumer,
                channels,
                underruns: UnderrunCounter::new(),
                carry: [0.0; MAX_CHANNELS],
                carry_len: 0,
            },
        )
    }

    /// Записать кадры. `frames` — перемеженные сэмплы, длина кратна `channels`.
    ///
    /// Запись «всё или ничего»: если в кольце не хватает места, не записывается
    /// ничего и возвращается [`RingFull`] — вызывающий код обязан сохранить
    /// блок и записать его позже.
    pub fn push_frames(&mut self, frames: &[f32]) -> Result<usize, RingFull> {
        debug_assert_eq!(frames.len() % self.channels, 0);
        let count = frames.len() / self.channels;
        self.producer
            .push_entire_slice(frames)
            .map_err(|_| RingFull)?;
        Ok(count)
    }

    /// Сколько кадров ещё поместится в кольцо.
    pub fn slots_free(&self) -> usize {
        self.producer.slots() / self.channels
    }

    /// Сколько кадров сейчас лежит в кольце.
    pub fn frames_used(&self) -> usize {
        RING_FRAMES - self.slots_free()
    }
}

impl RingConsumer {
    /// Прочитать кадры в перемеженный буфер. Возвращает число прочитанных кадров.
    ///
    /// Кольцо хранит поток сэмплов, а кадр — это `channels` сэмплов подряд.
    /// Если чтение обрывается на середине кадра, остаток уходит в `carry` и
    /// отдаётся в следующий раз: иначе каналы разъедутся.
    pub fn read_frames(&mut self, interleaved: &mut [f32]) -> usize {
        let wanted = (interleaved.len() / self.channels) * self.channels;
        let mut written = 0usize;

        // 1. Остаток с прошлого чтения — в начало буфера.
        if self.carry_len > 0 {
            let take = self.carry_len.min(wanted);
            interleaved[..take].copy_from_slice(&self.carry[..take]);
            written += take;
            self.carry.copy_within(take..self.carry_len, 0);
            self.carry_len -= take;
        }

        // 2. Читаем из кольца. `pop_partial_slice` возвращает незаполненный
        //    остаток буфера, значит прочитано `popped.len()` сэмплов.
        if written < wanted {
            let (popped, _rest) = self
                .consumer
                .pop_partial_slice(&mut interleaved[written..wanted]);
            written += popped.len();
        }

        // 3. Хвост, не образующий целого кадра, — в остаток.
        let full_frames = (written / self.channels) * self.channels;
        let rest = written - full_frames;
        if rest > 0 {
            self.carry[..rest].copy_from_slice(&interleaved[full_frames..written]);
            self.carry_len = rest;
        }

        full_frames / self.channels
    }

    /// Опустошить кольцо и сбросить остаток кадра.
    ///
    /// Нужен при смене трека: иначе хвост прошлого трека попадёт в новый.
    pub fn flush(&mut self) {
        while self.consumer.pop().is_ok() {}
        self.carry_len = 0;
    }

    /// Счётчик голоданий.
    pub fn underruns(&self) -> &UnderrunCounter {
        &self.underruns
    }
}

#[cfg(test)]
mod tests {
    use super::RingProducer;

    /// Положить в кольцо произвольные сэмплы — мимо `push_frames`.
    ///
    /// `push_frames` требует кратности `channels` (в debug — жёсткой
    /// проверкой), а неполный кадр в кольце — ровно тот случай, который
    /// закрывает перенос хвоста кадра.
    fn push_raw(producer: &mut RingProducer, samples: &[f32]) {
        assert!(
            producer.producer.push_entire_slice(samples).is_ok(),
            "в кольце есть место"
        );
    }

    #[test]
    fn partial_frame_is_carried_into_next_read() {
        let (mut producer, mut consumer) = RingProducer::new(2);
        // Кадр (1.0, 2.0) и половина следующего кадра (3.0).
        push_raw(&mut producer, &[1.0, 2.0, 3.0]);

        let mut interleaved = vec![0.0_f32; 4];
        // Первые два сэмпла — целый кадр, третий уходит в остаток.
        assert_eq!(consumer.read_frames(&mut interleaved), 1);
        assert_eq!(interleaved[..2], [1.0, 2.0]);
        assert_eq!(consumer.carry_len, 1);
        assert_eq!(consumer.carry[0], 3.0);

        // Кольцо пусто: остаток кадра ждёт следующего сэмпла и не теряется.
        assert_eq!(consumer.read_frames(&mut interleaved), 0);
        assert_eq!(consumer.carry_len, 1);
        assert_eq!(consumer.carry[0], 3.0);

        // Докладываем правый канал: хвост собирает кадр, каналы не
        // разъезжаются. Кадр — это `channels` сэмплов подряд
        // (docs/04-audio.md, §1), а хвост неполного кадра переносится в
        // следующее чтение (docs/04-audio.md, §5).
        push_raw(&mut producer, &[4.0]);
        assert_eq!(consumer.read_frames(&mut interleaved), 1);
        assert_eq!(interleaved[..2], [3.0, 4.0]);
        assert_eq!(consumer.carry_len, 0);
    }
}
