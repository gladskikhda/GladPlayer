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
pub mod track;

pub use command::Command;
pub use eq::EqBands;
pub use event::{AudioError, EndReason, Event, Transport};
pub use output::DEFAULT_SAMPLE_RATE;
pub use track::TrackSource;
