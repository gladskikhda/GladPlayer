//! Аудио-движок GladPlayer: декодер, ресемплер, эквалайзер, вывод.
//!
//! Потоки и обмен описаны в `docs/03-architecture.md`, §2 и §5,
//! конвейер — в `docs/04-audio.md`.

pub mod command;
pub mod decode;
pub mod engine;
pub mod eq;
pub mod event;
pub mod mixer;
pub mod output;
pub mod ring;
pub mod spectrum;
pub mod track;

pub use command::Command;
pub use eq::{BAND_COUNT, BAND_RANGE_DB, EqBands, EqShared, EqValues, PREAMP_RANGE_DB};
pub use event::{AudioError, EndReason, Event, Transport};
pub use output::DEFAULT_SAMPLE_RATE;
pub use spectrum::{SPECTRUM_BINS, SpectrumAnalyzer};
pub use track::TrackSource;

/// Глобальный аллокатор юнит-тестов: счётчик аллокаций для профиля INV-3
/// полного RT-пути (модуль `engine::rt_profile`).
///
/// Счётчик ставит `dhat`: свой `GlobalAlloc` потребовал бы `unsafe`, а в
/// workspace стоит `unsafe_code = "forbid"` (AGENTS.md, INV-6).
#[cfg(test)]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;
