//! Минимальная очередь воспроизведения (спека M1, §11).
//!
//! Полная модель плейлиста (импорт, теги, поиск) — M2.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Идентификатор записи в очереди.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrackId(pub u32);

/// Запись очереди.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackEntry {
    /// Идентификатор записи.
    pub id: TrackId,
    /// Путь к файлу.
    pub path: PathBuf,
    /// Название для интерфейса: имя файла без расширения.
    pub title: String,
    /// Длительность, если уже известна.
    pub duration: Option<Duration>,
}

/// Режим повтора.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RepeatMode {
    /// Без повтора: после последнего трека playback останавливается.
    #[default]
    Off,
    /// Повтор всей очереди.
    All,
    /// Повтор одного трека.
    One,
}

/// Правила воспроизведения.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PlaybackPolicy {
    /// Режим повтора.
    pub repeat: RepeatMode,
    /// Перемешивание: порядок заранее перетасован, сам трек не меняется.
    pub shuffle: bool,
}

/// Очередь воспроизведения.
#[derive(Clone, Debug, Default)]
pub struct TrackQueue {
    tracks: Vec<TrackEntry>,
    current: usize,
}

impl TrackQueue {
    /// Пустая очередь.
    pub fn new() -> Self {
        Self::default()
    }

    /// Добавить трек; вернуть его идентификатор.
    pub fn push(&mut self, path: &Path) -> TrackId {
        let id = TrackId(self.tracks.len() as u32);
        let title = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        self.tracks.push(TrackEntry {
            id,
            path: path.to_path_buf(),
            title,
            duration: None,
        });
        id
    }

    /// Число треков.
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    /// Пуста ли очередь.
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// Индекс текущего трека.
    pub fn current_index(&self) -> usize {
        self.current
    }

    /// Текущий трек.
    pub fn current(&self) -> Option<&TrackEntry> {
        self.tracks.get(self.current)
    }

    /// Трек по индексу.
    pub fn get(&self, index: usize) -> Option<&TrackEntry> {
        self.tracks.get(index)
    }

    /// Проставить известную длительность.
    pub fn set_duration(&mut self, id: TrackId, duration: Duration) {
        if let Some(entry) = self.tracks.iter_mut().find(|entry| entry.id == id) {
            entry.duration = Some(duration);
        }
    }

    /// Индекс следующего трека по правилам.
    ///
    /// `RepeatMode::One` возвращает текущий трек; `RepeatMode::Off` на конце
    /// очереди — `None`; `RepeatMode::All` — кругом.
    pub fn next_index(&self, policy: &PlaybackPolicy) -> Option<usize> {
        if self.tracks.is_empty() {
            return None;
        }
        if policy.repeat == RepeatMode::One {
            return Some(self.current);
        }
        let next = self.current + 1;
        if next < self.tracks.len() {
            return Some(next);
        }
        match policy.repeat {
            RepeatMode::All => Some(0),
            _ => None,
        }
    }

    /// Индекс предыдущего трека по правилам.
    pub fn prev_index(&self, policy: &PlaybackPolicy) -> Option<usize> {
        if self.tracks.is_empty() {
            return None;
        }
        if policy.repeat == RepeatMode::One {
            return Some(self.current);
        }
        match self.current.checked_sub(1) {
            Some(index) => Some(index),
            None => match policy.repeat {
                RepeatMode::All => Some(self.tracks.len() - 1),
                _ => None,
            },
        }
    }

    /// Переставить текущий трек на индекс.
    pub fn set_current(&mut self, index: usize) {
        if index < self.tracks.len() {
            self.current = index;
        }
    }
}
