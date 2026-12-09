//! Стек отмены структурных операций плейлиста.
//!
//! Операция отмены хранит сами записи (`Vec<Track>`), а не только
//! идентификаторы: иначе восстановить удалённый трек нельзя. Стек живёт в
//! приложении (`AppState`), а не в модели: отмена — действие интерфейса, а не
//! свойство списка (`docs/05-playlist.md` §8,
//! `docs/superpowers/specs/2026-12-09-m2-playlist-design.md` §3).
//!
//! Стек помнит 50 операций: при переполнении самая старая вытесняется.
//! Файлы на диске не трогаются — отмена меняет только список.

use crate::playlist::{Playlist, Track, TrackId};
use std::collections::HashSet;

/// Сколько операций помнит стек отмены (`docs/05-playlist.md` §8).
pub const UNDO_LIMIT: usize = 50;

/// Структурная операция плейлиста: её можно отменить.
///
/// Операция хранит записи целиком: отмена возвращает в список те же треки, с
/// теми же путями и тегами, — иначе восстановить удалённый трек нельзя.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaylistOp {
    /// Удаление записей: отмена возвращает их на прежние места.
    Remove {
        /// Удалённые записи — целиком, в порядке списка.
        tracks: Vec<Track>,
        /// Места удалённых записей: по возрастанию, в порядке `tracks`.
        positions: Vec<usize>,
    },
    /// Вставка записи: отмена убирает её из списка.
    Insert {
        /// Вставленная запись — целиком.
        track: Track,
    },
    /// Перестановка записи: отмена возвращает её на прежнее место.
    Move {
        /// Перенесённая запись — целиком.
        track: Track,
        /// Позиция видимого списка, на которой запись стояла до перестановки.
        from: u32,
    },
    /// Очистка списка: отмена возвращает очищенные записи.
    Clear {
        /// Очищенные записи — целиком, в порядке списка.
        tracks: Vec<Track>,
    },
}

impl PlaylistOp {
    /// Отменить операцию: вернуть плейлист к состоянию до неё.
    fn apply(self, playlist: &mut Playlist) {
        match self {
            Self::Remove { tracks, positions } => {
                // Записи возвращаются на прежние места по возрастанию: так
                // список собирается ровно тот, что был до удаления.
                for (track, position) in tracks.into_iter().zip(positions) {
                    playlist.insert_at(position, track);
                }
            }
            Self::Insert { track } => {
                // Вставленную запись убирают: отмена отменяет вставку.
                playlist.remove(&[track.id]);
            }
            Self::Move { track, from } => {
                // Перенесённая запись вернётся на прежнее место. Позицию ищем
                // по идентификатору, а не по номеру: видимые индексы сдвинулись,
                // а запись — та же самая.
                let Some(current) = visible_position(playlist, track.id) else {
                    // Запись скрыта фильтром: вернуть её в видимый срез нечем.
                    return;
                };
                playlist.move_track(current, from);
            }
            Self::Clear { tracks } => {
                // Очищенные записи возвращаются на свои места по порядку.
                for (position, track) in tracks.into_iter().enumerate() {
                    playlist.insert_at(position, track);
                }
            }
        }
    }
}

/// Стек отмены: последние 50 структурных операций плейлиста.
///
/// Стек живёт в приложении (`AppState`), а не в `Playlist`: отмена — действие
/// интерфейса, а не свойство списка (`docs/05-playlist.md` §8).
#[derive(Clone, Debug, Default)]
pub struct UndoStack {
    /// Запомненные операции: последняя — на вершине.
    ops: Vec<PlaylistOp>,
}

impl UndoStack {
    /// Пустой стек.
    pub fn new() -> Self {
        Self::default()
    }

    /// Запомнить операцию.
    ///
    /// Стек ограничен: когда он переполнен, самая старая операция
    /// вытесняется — так же, как история переходов в модели.
    pub fn push(&mut self, op: PlaylistOp) {
        self.ops.push(op);
        if self.ops.len() > UNDO_LIMIT {
            self.ops.remove(0);
        }
    }

    /// Число запомненных операций.
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Пуст ли стек.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Отменить последнюю операцию; `false` — стек пуст.
    pub fn undo(&mut self, playlist: &mut Playlist) -> bool {
        let Some(op) = self.ops.pop() else {
            return false;
        };
        op.apply(playlist);
        true
    }

    /// Убрать записи из списка и запомнить операцию.
    ///
    /// Возвращает удалённые записи — как `Playlist::remove`.
    pub fn remove_tracks(&mut self, playlist: &mut Playlist, ids: &[TrackId]) -> Vec<Track> {
        // Места записей запоминаются до удаления: после него их индексов нет.
        let wanted: HashSet<TrackId> = ids.iter().copied().collect();
        let positions: Vec<usize> = playlist
            .items()
            .iter()
            .enumerate()
            .filter(|(_, track)| wanted.contains(&track.id))
            .map(|(index, _)| index)
            .collect();
        let tracks = playlist.remove(ids);
        // Удалённые записи и их места идут в одном порядке — в порядке списка.
        // Пустое удаление в стек не попадает: иначе `Ctrl+Z` тратил бы шаг
        // впустую.
        if !tracks.is_empty() {
            self.push(PlaylistOp::Remove {
                tracks: tracks.clone(),
                positions,
            });
        }
        tracks
    }

    /// Вставить запись на место и запомнить операцию.
    ///
    /// Возвращает `false`, если запись с таким идентификатором уже есть в
    /// списке, — как `Playlist::insert_at`.
    pub fn insert_track(&mut self, playlist: &mut Playlist, position: usize, track: Track) -> bool {
        // Место вставки ограничено длиной списка — так же, как в модели.
        let position = position.min(playlist.len());
        let inserted = playlist.insert_at(position, track.clone());
        if inserted {
            self.push(PlaylistOp::Insert { track });
        }
        inserted
    }

    /// Переставить строку и запомнить операцию.
    ///
    /// `from` и `to` — позиции видимого списка, как в `Playlist::move_track`.
    pub fn move_row(&mut self, playlist: &mut Playlist, from: u32, to: u32) {
        // Переносить нечего: позиция за пределами видимого среза или та же
        // самая строка — модель ничего не меняет, и запоминать нечего.
        let Some(&from_item) = playlist.visible().get(from as usize) else {
            return;
        };
        let Some(&to_item) = playlist.visible().get(to as usize) else {
            return;
        };
        if from_item == to_item {
            return;
        }
        let Some(track) = playlist.get(from_item as usize).cloned() else {
            return;
        };
        playlist.move_track(from, to);
        self.push(PlaylistOp::Move { track, from });
    }

    /// Очистить список и запомнить операцию.
    ///
    /// Возвращает очищенные записи — как `Playlist::clear`.
    pub fn clear_playlist(&mut self, playlist: &mut Playlist) -> Vec<Track> {
        let tracks = playlist.clear();
        // Очистка пустого списка в стек не попадает: иначе `Ctrl+Z` тратил бы
        // шаг впустую.
        if !tracks.is_empty() {
            self.push(PlaylistOp::Clear {
                tracks: tracks.clone(),
            });
        }
        tracks
    }
}

/// Позиция записи в видимом срезе.
fn visible_position(playlist: &Playlist, id: TrackId) -> Option<u32> {
    let item = playlist.position_of(id)?;
    playlist
        .visible()
        .iter()
        .position(|index| *index as usize == item)
        .map(|position| position as u32)
}

#[cfg(test)]
mod tests {
    use super::{PlaylistOp, UNDO_LIMIT, UndoStack};
    use crate::playlist::{Playlist, TrackState};
    use std::path::Path;
    use std::time::Duration;

    fn playlist(count: usize) -> Playlist {
        let mut playlist = Playlist::new();
        for index in 0..count {
            playlist.push(Path::new(&format!("/music/track{index}.mp3")));
        }
        playlist
    }

    fn titles(playlist: &Playlist) -> Vec<String> {
        playlist
            .items()
            .iter()
            .map(|track| track.title.clone())
            .collect()
    }

    #[test]
    fn removed_track_comes_back_with_its_metadata() {
        let mut playlist = playlist(3);
        let second = playlist.items()[1].id;
        {
            let track = playlist.track_mut(second).expect("трек есть в списке");
            track.artist = Some("Ваймар".to_string());
            track.album = Some("Take It Easy".to_string());
            track.duration = Some(Duration::from_secs(271));
            track.state = TrackState::Ok;
        }

        let mut stack = UndoStack::new();
        let removed = stack.remove_tracks(&mut playlist, &[second]);
        assert_eq!(removed.len(), 1);
        assert_eq!(playlist.len(), 2);

        assert!(stack.undo(&mut playlist));

        // Запись вернулась целиком: не только идентификатор, но и путь,
        // название и теги.
        assert_eq!(playlist.len(), 3);
        assert_eq!(playlist.items()[1].id, second);
        let restored = playlist.track(second).expect("трек вернулся");
        assert_eq!(restored.artist.as_deref(), Some("Ваймар"));
        assert_eq!(restored.album.as_deref(), Some("Take It Easy"));
        assert_eq!(restored.duration, Some(Duration::from_secs(271)));
        assert_eq!(restored.state, TrackState::Ok);
    }

    #[test]
    fn removed_tracks_come_back_to_their_places() {
        let mut playlist = playlist(5);
        let second = playlist.items()[1].id;
        let fourth = playlist.items()[3].id;

        let mut stack = UndoStack::new();
        stack.remove_tracks(&mut playlist, &[second, fourth]);
        assert_eq!(titles(&playlist), ["track0", "track2", "track4"]);

        assert!(stack.undo(&mut playlist));

        // Записи вернулись на прежние места, а не в конец списка.
        assert_eq!(
            titles(&playlist),
            ["track0", "track1", "track2", "track3", "track4"]
        );
        assert_eq!(playlist.visible(), &[0, 1, 2, 3, 4]);
    }

    #[test]
    fn inserted_track_is_removed_on_undo() {
        let mut playlist = playlist(2);
        let second = playlist.items()[1].id;

        let mut stack = UndoStack::new();
        // Запись вынимают из списка и вставляют на другое место: отмена
        // вставки убирает её совсем.
        let removed = stack.remove_tracks(&mut playlist, &[second]);
        assert!(stack.insert_track(&mut playlist, 1, removed[0].clone()));
        assert_eq!(playlist.len(), 2);
        assert_eq!(playlist.items()[1].id, second);

        assert!(stack.undo(&mut playlist));

        assert_eq!(playlist.len(), 1);
        assert!(playlist.track(second).is_none());
        assert_eq!(playlist.visible(), &[0]);
    }

    #[test]
    fn moved_row_returns_to_its_place() {
        let mut playlist = playlist(4);

        let mut stack = UndoStack::new();
        stack.move_row(&mut playlist, 0, 2);
        assert_eq!(titles(&playlist), ["track1", "track2", "track0", "track3"]);

        assert!(stack.undo(&mut playlist));

        assert_eq!(titles(&playlist), ["track0", "track1", "track2", "track3"]);
    }

    #[test]
    fn cleared_playlist_comes_back() {
        let mut playlist = playlist(3);

        let mut stack = UndoStack::new();
        let cleared = stack.clear_playlist(&mut playlist);
        assert_eq!(cleared.len(), 3);
        assert!(playlist.is_empty());

        assert!(stack.undo(&mut playlist));

        assert_eq!(playlist.len(), 3);
        assert_eq!(titles(&playlist), ["track0", "track1", "track2"]);
        assert_eq!(playlist.visible(), &[0, 1, 2]);
    }

    #[test]
    fn undo_is_a_stack() {
        let mut playlist = playlist(3);
        let second = playlist.items()[1].id;

        let mut stack = UndoStack::new();
        stack.remove_tracks(&mut playlist, &[second]);
        stack.clear_playlist(&mut playlist);

        // Отмена идёт с вершины: сначала отменяется очистка, потом удаление.
        assert!(stack.undo(&mut playlist));
        assert_eq!(playlist.len(), 2);
        assert!(playlist.track(second).is_none());
        assert!(stack.undo(&mut playlist));
        assert_eq!(playlist.len(), 3);
        assert!(playlist.track(second).is_some());
        assert!(!stack.undo(&mut playlist));
    }

    #[test]
    fn the_stack_forgets_the_oldest_operation() {
        let playlist = playlist(1);
        let mut stack = UndoStack::new();

        for _ in 0..(UNDO_LIMIT + 10) {
            stack.push(PlaylistOp::Clear {
                tracks: playlist.items().to_vec(),
            });
        }

        // Стек не растёт без границ: самая старая операция вытесняется.
        assert_eq!(stack.len(), UNDO_LIMIT);
    }

    #[test]
    fn undo_of_an_empty_stack_changes_nothing() {
        let mut playlist = playlist(2);
        let mut stack = UndoStack::new();

        assert!(!stack.undo(&mut playlist));
        assert_eq!(playlist.len(), 2);
        assert_eq!(stack.len(), 0);
    }

    #[test]
    fn an_empty_operation_does_not_enter_the_stack() {
        let mut playlist = playlist(2);
        let mut stack = UndoStack::new();

        // Удалять нечего: стек остаётся пустым, иначе `Ctrl+Z` тратил бы
        // шаг впустую.
        stack.remove_tracks(&mut playlist, &[]);
        assert_eq!(stack.len(), 0);
        assert_eq!(playlist.len(), 2);

        // То же самое с очисткой пустого списка.
        let mut empty = Playlist::new();
        stack.clear_playlist(&mut empty);
        assert_eq!(stack.len(), 0);
    }
}
