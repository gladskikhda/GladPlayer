//! Модель плейлиста, метаданные, поиск, M3U.
//!
//! Формат данных описан в `docs/05-playlist.md`.

pub mod playlist;
pub mod queue;

pub use queue::{PlaybackPolicy, RepeatMode, TrackEntry, TrackId, TrackQueue};
