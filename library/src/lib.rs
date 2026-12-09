//! Модель плейлиста, метаданные, поиск, M3U.
//!
//! Формат данных описан в `docs/05-playlist.md`.

pub mod filter;
pub mod import;
pub mod m3u;
pub mod playlist;
pub mod pool;
pub mod queue;
pub mod sort;
pub mod tags;
pub mod undo;

pub use playlist::{Playlist, Selection, Track, TrackState};
// io-пул библиотеки: теги, обход каталога и чтение M3U — один канал
// (`docs/03-architecture.md` §2, решение D4 спеки).
pub use pool::{LibraryEvent, LibraryPool, PoolError};
// Идентификатор трека пока не переехал в корень: `queue::TrackId` ещё живёт
// в очереди M1, и задача 10 переведёт приложение на `playlist` и удалит
// очередь. До того момента тип плейлиста доступен как
// `gladplayer_library::playlist::TrackId`.
pub use queue::{PlaybackPolicy, RepeatMode, TrackEntry, TrackId, TrackQueue};
