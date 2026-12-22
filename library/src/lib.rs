//! Модель плейлиста, метаданные, поиск, M3U.
//!
//! Формат данных описан в `docs/05-playlist.md`.

pub mod filter;
pub mod import;
pub mod m3u;
pub mod playlist;
pub mod pool;
pub mod sort;
pub mod tags;
pub mod undo;

// Типы модели плейлиста живут в модуле `playlist`, но приложение работает с
// ними через корень крейта: очередь M1 удалена вместе с переводом
// приложения на модель (`docs/05-playlist.md` §1).
pub use playlist::{PlaybackPolicy, Playlist, RepeatMode, Selection, Track, TrackId, TrackState};
// Признак отмены обхода: пользователь отменяет импорт кнопкой «Отмена»,
// и пул останавливает чтение дерева каталогов.
pub use import::CancelToken;
// Декодированная обложка текущего трека: читается в io-пуле.
pub use tags::CoverImage;
// io-пул библиотеки: теги, обход каталога и чтение M3U — один канал
// (`docs/03-architecture.md` §2, решение D4 спеки).
pub use pool::{LibraryEvent, LibraryPool, PoolError};
