//! Состояние эквалайзера: параметры полос и их публикация для RT-пути.
//!
//! Параметры — в дБ: это и есть параметр фильтра. Нормализация в долю —
//! забота интерфейса (`docs/02-ui-spec.md`, §3).
//!
//! DSP — в M3-1: биквады в `biquad`, каскад и сглаживание — в `processor`.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub mod biquad;
pub mod processor;

/// Число полос эквалайзера.
pub const BAND_COUNT: usize = 10;

/// Диапазон полосы, дБ.
pub const BAND_RANGE_DB: f32 = 20.0;

/// Диапазон preamp, дБ.
pub const PREAMP_RANGE_DB: f32 = 20.0;

/// Частоты полос, Гц (сетка исходного Winamp).
pub const BAND_FREQUENCIES: [f32; BAND_COUNT] = [
    60.0, 170.0, 310.0, 600.0, 1000.0, 3000.0, 6000.0, 12000.0, 14000.0, 16000.0,
];

/// Состояние эквалайзера.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqBands {
    /// Включён ли эквалайзер.
    pub enabled: bool,
    /// Preamp, дБ, диапазон ±20.
    pub preamp_db: f32,
    /// Усиление полос, дБ, диапазон ±20. Частоты фиксированы:
    /// 60, 170, 310, 600, 1000, 3000, 6000, 12000, 14000, 16000 Гц.
    pub bands: [f32; BAND_COUNT],
}

impl Default for EqBands {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            bands: [0.0; BAND_COUNT],
        }
    }
}

/// Значения эквалайзера, как их видит читатель.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EqValues {
    /// Включён ли эквалайзер.
    pub enabled: bool,
    /// Preamp, дБ.
    pub preamp_db: f32,
    /// Усиление полос, дБ.
    pub bands: [f32; BAND_COUNT],
}

/// Число публикуемых значений: флаг, preamp, десять полос.
const VALUE_COUNT: usize = 2 + BAND_COUNT;

/// Значение для публикации: не-конечное — в ноль, остальное — в диапазон.
///
/// Интерфейс может прислать что угодно, а `clamp` для NaN возвращает NaN:
/// без такой проверки NaN дошёл бы до коэффициентов биквадов и в RT-путь.
fn publishable_db(value: f32, range_db: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-range_db, range_db)
    } else {
        0.0
    }
}

/// Разделяемое состояние параметров эквалайзера.
///
/// Писатель — поток движка, читатель — RT-колбэк. Ни блокировок, ни
/// аллокаций (INV-3): значения лежат в атомиках, а целостность набора
/// гарантирует seqlock — счётчик записи.
#[derive(Debug)]
pub struct EqShared {
    /// Значения: флаг включения, preamp, десять полос (биты f32).
    values: [AtomicU32; VALUE_COUNT],
    /// Счётчик seqlock: нечётное значение — набор пишется.
    seq: AtomicU64,
    /// Поколение запроса сброса состояния фильтров.
    reset_gen: AtomicU64,
}

impl EqShared {
    /// Новое разделяемое состояние: плоский и выключенный.
    pub fn new() -> Self {
        Self {
            values: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            seq: AtomicU64::new(0),
            reset_gen: AtomicU64::new(0),
        }
    }

    /// Опубликовать параметры (писатель — поток движка).
    ///
    /// Значения вне диапазона ±20 дБ обрезаются, не-конечные значения
    /// отбрасываются в ноль: фильтр вне диапазона не строим, а лишних
    /// сравнений в RT-пути не нужно.
    pub fn set(&self, bands: &EqBands) {
        self.seq.fetch_add(1, Ordering::AcqRel);
        // Барьер «маркер → данные»: без него читатель может увидеть новые
        // значения, не увидев нечётный счётчик, и принять смесь за целый
        // набор (в ядре Linux — `smp_wmb()` в той же точке).
        std::sync::atomic::fence(Ordering::Release);
        self.values[0].store(
            f32::from(u8::from(bands.enabled)).to_bits(),
            Ordering::Relaxed,
        );
        self.values[1].store(
            publishable_db(bands.preamp_db, PREAMP_RANGE_DB).to_bits(),
            Ordering::Relaxed,
        );
        for (index, gain) in bands.bands.iter().enumerate() {
            self.values[index + 2].store(
                publishable_db(*gain, BAND_RANGE_DB).to_bits(),
                Ordering::Relaxed,
            );
        }
        self.seq.fetch_add(1, Ordering::Release);
    }

    /// Прочитать параметры (читатель — RT-колбэк).
    ///
    /// `false` — набор прочитан рвано: `out` остаётся прежним, повтор
    /// будет в следующем блоке. Ждать в RT-пути нельзя (INV-3).
    pub fn read(&self, out: &mut EqValues) -> bool {
        let first = self.seq.load(Ordering::Acquire);
        if (first & 1) == 1 {
            return false;
        }
        // Набор читаем в локальную копию: `out` трогаем, только когда
        // целостность набора подтверждена, иначе читатель увидел бы смесь
        // прежних и новых значений.
        let mut values = EqValues {
            enabled: self.values[0].load(Ordering::Relaxed) != 0,
            preamp_db: f32::from_bits(self.values[1].load(Ordering::Relaxed)),
            bands: [0.0; BAND_COUNT],
        };
        for (index, band) in values.bands.iter_mut().enumerate() {
            *band = f32::from_bits(self.values[index + 2].load(Ordering::Relaxed));
        }
        // Барьер перед повторным чтением счётчика: без него чтение значений
        // может переехать за него, и «рваный» набор пройдёт как целый.
        std::sync::atomic::fence(Ordering::Acquire);
        if first != self.seq.load(Ordering::Acquire) {
            return false;
        }
        *out = values;
        true
    }

    /// Запросить сброс состояния фильтров (движок — на seek и смену трека).
    pub fn request_reset(&self) {
        self.reset_gen.fetch_add(1, Ordering::Release);
    }

    /// Поколение запроса сброса.
    pub fn reset_gen(&self) -> u64 {
        self.reset_gen.load(Ordering::Acquire)
    }
}

impl Default for EqShared {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Набор полос с заданным усилением всех полос.
    fn bands_with(gain: f32) -> EqBands {
        EqBands {
            enabled: true,
            preamp_db: 3.0,
            bands: [gain; BAND_COUNT],
        }
    }

    /// Набор публикуется и читается целиком.
    #[test]
    fn the_shared_values_round_trip() {
        let shared = EqShared::new();
        shared.set(&bands_with(6.0));

        let mut values = EqValues::default();
        assert!(shared.read(&mut values));
        assert!(values.enabled);
        assert_eq!(values.preamp_db, 3.0);
        assert_eq!(values.bands, [6.0; BAND_COUNT]);
    }

    /// Значения вне диапазона обрезаются на стороне писателя.
    #[test]
    fn the_values_out_of_range_are_clamped() {
        let shared = EqShared::new();
        let mut bands = bands_with(0.0);
        bands.preamp_db = 100.0;
        bands.bands[0] = -100.0;
        shared.set(&bands);

        let mut values = EqValues::default();
        assert!(shared.read(&mut values));
        assert_eq!(values.preamp_db, PREAMP_RANGE_DB);
        assert_eq!(values.bands[0], -BAND_RANGE_DB);
    }

    /// Не-конечные значения отбрасываются писателем: в ноль.
    #[test]
    fn the_non_finite_values_are_rejected() {
        let shared = EqShared::new();
        let mut bands = bands_with(0.0);
        bands.preamp_db = f32::NAN;
        bands.bands[0] = f32::INFINITY;
        bands.bands[1] = f32::NEG_INFINITY;
        shared.set(&bands);

        let mut values = EqValues::default();
        assert!(shared.read(&mut values));
        assert_eq!(values.preamp_db, 0.0);
        assert_eq!(values.bands[0], 0.0);
        assert_eq!(values.bands[1], 0.0);
    }

    /// «Рваный» набор не читается: прежние значения остаются.
    ///
    /// Проверка детерминированная: потоков и таймеров нет, состояние
    /// «зависшего» писателя задано прямо в тесте, поэтому результат не
    /// зависит от планировщика.
    #[test]
    fn a_torn_set_is_not_read() {
        let shared = EqShared::new();
        shared.set(&bands_with(6.0));

        let mut values = EqValues::default();
        assert!(shared.read(&mut values));
        let before = values;

        // Писатель начал набор и не закончил: счётчик нечётный.
        shared.seq.fetch_add(1, Ordering::AcqRel);

        assert!(!shared.read(&mut values));
        // `out` не тронут: прежние значения на месте.
        assert_eq!(values, before);
    }

    /// Поколение сброса растёт по запросу.
    #[test]
    fn the_reset_generation_grows_on_request() {
        let shared = EqShared::new();
        assert_eq!(shared.reset_gen(), 0);
        shared.request_reset();
        assert_eq!(shared.reset_gen(), 1);
        shared.request_reset();
        assert_eq!(shared.reset_gen(), 2);
    }
}
