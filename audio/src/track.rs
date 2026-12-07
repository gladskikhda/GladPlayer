//! Источник трека (docs/04-audio.md, §10).

use std::path::PathBuf;
use std::time::Duration;

/// Что декодировать.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TrackSource {
    /// Локальный файл.
    Path(PathBuf),
    /// Тишина заданной длительности — для тестов движка и самопроверки.
    Silent {
        /// Длительность тишины.
        duration: Duration,
    },
}
