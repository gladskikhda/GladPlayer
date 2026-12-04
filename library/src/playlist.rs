//! Модель плейлиста, метаданные, поиск, M3U.
//!
//! Формат данных описан в `docs/05-playlist.md`.

/// Плейлист: упорядоченный набор треков.
#[derive(Clone, Debug, Default)]
pub struct Playlist {
    /// Треки в порядке отображения.
    pub items: Vec<Track>,
}

/// Запись плейлиста: путь к файлу и метаданные.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// Уникальный в пределах сессии идентификатор трека.
    pub id: u64,
    /// Путь к файлу на диске.
    pub path: std::path::PathBuf,
    /// Название: из тега, иначе — имя файла без расширения.
    pub title: String,
}
