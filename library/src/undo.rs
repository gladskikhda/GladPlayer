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
//!
//! Отмена возвращает список точно: записи, их места в истинном списке,
//! порядок воспроизведения, видимый срез, выделение, играющий трек и историю
//! переходов. Если отменить нельзя (запись, которую надо вернуть, убрали мимо
//! стека), отмена сообщает об этом и ничего не меняет.

use crate::playlist::{Playlist, Selection, Track, TrackId};
use std::collections::HashSet;

/// Сколько операций помнит стек отмены (`docs/05-playlist.md` §8).
pub const UNDO_LIMIT: usize = 50;

/// Индекс записи в истинном списке `items`.
///
/// Отдельный тип: индекс истинного списка и позиция видимого среза — разные
/// координаты. Под активным фильтром видимая строка `2` — это вовсе не третий
/// трек списка, и путать их нельзя.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ItemIndex(pub usize);

/// Позиция строки в видимом срезе.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct VisibleRow(pub u32);

/// Место записи в порядке воспроизведения: номер элемента в векторе `order`.
///
/// Это не индекс в списке: при перестановках места в `order` не меняются,
/// меняются только сами индексы. Поэтому место в `order` — отдельный тип, а
/// не [`ItemIndex`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OrderSlot(pub usize);

/// Состояние списка до операции: играющий трек, выделение и история.
///
/// Удаление и очистка сбивают эти состояния, поэтому отмена возвращает их
/// прямой записью в поля, а не через `Playlist::set_current`: у того есть
/// побочный эффект — прежний играющий уходит в историю, а история обрезается.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaybackState {
    /// Играющий трек.
    pub current: Option<TrackId>,
    /// Выделение.
    pub selection: Selection,
    /// История переходов назад.
    pub history: Vec<TrackId>,
}

impl PlaybackState {
    /// Снять состояние списка: играющий трек, выделение и историю.
    ///
    /// Состояние снимают ДО операции: `Playlist::remove` обнуляет играющий
    /// трек и чистит выделение с историей.
    pub fn capture(playlist: &Playlist) -> Self {
        Self {
            current: playlist.current,
            selection: playlist.selection.clone(),
            history: playlist.history.clone(),
        }
    }

    /// Вернуть состояние в список, отсеяв идентификаторы, которых в списке нет.
    fn restore(&self, playlist: &mut Playlist) {
        playlist.current = self
            .current
            .filter(|id| playlist.position_of(*id).is_some());
        playlist.selection = match &self.selection {
            Selection::None => Selection::None,
            Selection::One(id) => {
                if playlist.position_of(*id).is_some() {
                    Selection::One(*id)
                } else {
                    Selection::None
                }
            }
            Selection::Many(ids) => {
                let mut valid: Vec<TrackId> = ids
                    .iter()
                    .copied()
                    .filter(|id| playlist.position_of(*id).is_some())
                    .collect();
                valid.sort_unstable();
                valid.dedup();
                match valid.len() {
                    0 => Selection::None,
                    1 => Selection::One(valid[0]),
                    _ => Selection::Many(valid),
                }
            }
        };
        playlist.history = self
            .history
            .iter()
            .copied()
            .filter(|id| playlist.position_of(*id).is_some())
            .collect();
    }
}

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
        /// Места удалённых записей в истинном списке: по возрастанию, в
        /// порядке `tracks`.
        positions: Vec<ItemIndex>,
        /// Места удалённых записей в порядке воспроизведения: в порядке
        /// `tracks`.
        order_slots: Vec<OrderSlot>,
        /// Состояние списка до операции.
        state: PlaybackState,
    },
    /// Вставка записи: отмена убирает её из списка.
    Insert {
        /// Вставленная запись — целиком.
        track: Track,
        /// Состояние списка до операции.
        state: PlaybackState,
    },
    /// Перестановка записи: отмена возвращает её на прежнее место.
    Move {
        /// Перенесённая запись — целиком.
        track: Track,
        /// Запись, стоявшая непосредственно перед перенесённой, — якорь
        /// отката. Перенесённая запись встаёт сразу после неё.
        predecessor: Option<TrackId>,
        /// Запись, стоявшая непосредственно после перенесённой, — второй
        /// якорь отката: по нему видно, что место возврата прежнее.
        successor: Option<TrackId>,
        /// Место перенесённой записи в истинном списке до перестановки.
        position: ItemIndex,
        /// Место перенесённой записи в порядке воспроизведения.
        order_slot: OrderSlot,
        /// Состояние списка до операции.
        state: PlaybackState,
    },
    /// Очистка списка: отмена возвращает очищенные записи.
    Clear {
        /// Очищенные записи — целиком, в порядке списка.
        tracks: Vec<Track>,
        /// Порядок воспроизведения до очистки — целиком.
        order: Vec<u32>,
        /// Состояние списка до операции.
        state: PlaybackState,
    },
}

impl PlaylistOp {
    /// Операция удаления записей.
    ///
    /// Длины `tracks`, `positions` и `order_slots` должны совпадать: иначе
    /// отмена вернула бы записи не на те места.
    pub fn remove(
        tracks: Vec<Track>,
        positions: Vec<ItemIndex>,
        order_slots: Vec<OrderSlot>,
        state: PlaybackState,
    ) -> Self {
        debug_assert_eq!(
            tracks.len(),
            positions.len(),
            "записей и мест в списке — разного числа"
        );
        debug_assert_eq!(
            tracks.len(),
            order_slots.len(),
            "записей и мест в порядке воспроизведения — разного числа"
        );
        Self::Remove {
            tracks,
            positions,
            order_slots,
            state,
        }
    }

    /// Операция вставки записи.
    pub fn insert(track: Track, state: PlaybackState) -> Self {
        Self::Insert { track, state }
    }

    /// Операция перестановки записи.
    pub fn moved(
        track: Track,
        predecessor: Option<TrackId>,
        successor: Option<TrackId>,
        position: ItemIndex,
        order_slot: OrderSlot,
        state: PlaybackState,
    ) -> Self {
        Self::Move {
            track,
            predecessor,
            successor,
            position,
            order_slot,
            state,
        }
    }

    /// Операция очистки списка.
    pub fn clear(tracks: Vec<Track>, order: Vec<u32>, state: PlaybackState) -> Self {
        Self::Clear {
            tracks,
            order,
            state,
        }
    }

    /// Отменить операцию: вернуть плейлист к состоянию до неё.
    ///
    /// `false` — отменить нельзя: запись, которую надо вернуть, в списке
    /// отсутствует (её убрали мимо стека). Плейлист при этом не меняется.
    fn apply(self, playlist: &mut Playlist) -> bool {
        match self {
            Self::Remove {
                tracks,
                positions,
                order_slots,
                state,
            } => {
                // Инвариант: записей и их мест — поровну. Иначе «zip» молча
                // обрезал бы списки, и записи вернулись бы не туда.
                if tracks.len() != positions.len() || tracks.len() != order_slots.len() {
                    return false;
                }
                // Записи, которые надо вернуть, не должны дублироваться между
                // собой или уже быть в списке.
                let mut unique = HashSet::with_capacity(tracks.len());
                if tracks.iter().any(|track| {
                    !unique.insert(track.id) || playlist.position_of(track.id).is_some()
                }) {
                    return false;
                }
                if positions.windows(2).all(|pair| pair[0].0 < pair[1].0) {
                    // Пакетное слияние за O(N): один `reindex`, один проход по
                    // `order` и один `recompute_visible` вместо квадратичного
                    // цикла по `insert_at`.
                    let old_items = std::mem::take(&mut playlist.items);
                    let old_len = old_items.len();
                    let mut merged = Vec::with_capacity(old_len + tracks.len());
                    let mut mapping = vec![0u32; old_len];
                    let mut restored_final = Vec::with_capacity(tracks.len());
                    let mut old_iter = old_items.into_iter().enumerate().peekable();

                    for (step, (track, position)) in tracks
                        .into_iter()
                        .zip(positions.iter().copied())
                        .enumerate()
                    {
                        playlist.next_id = playlist.next_id.max(track.id.0.saturating_add(1));
                        let target = position.0.min(old_len + step);
                        while merged.len() < target {
                            let Some((old_idx, old_track)) = old_iter.next() else {
                                break;
                            };
                            mapping[old_idx] = merged.len() as u32;
                            merged.push(old_track);
                        }
                        restored_final.push(merged.len() as u32);
                        merged.push(track);
                    }
                    for (old_idx, old_track) in old_iter {
                        mapping[old_idx] = merged.len() as u32;
                        merged.push(old_track);
                    }
                    playlist.items = merged;
                    playlist.reindex();

                    // Переводим индексы оставшихся записей в `order` и сливаем
                    // восстановленные на их слоты за один проход O(N).
                    let old_order: Vec<u32> = playlist
                        .order
                        .iter()
                        .filter_map(|index| mapping.get(*index as usize).copied())
                        .collect();
                    let restored: Vec<(OrderSlot, u32)> =
                        order_slots.into_iter().zip(restored_final).collect();
                    playlist.order = merge_order(old_order, restored);
                    playlist.recompute_visible();
                } else {
                    for (track, position) in tracks.iter().cloned().zip(positions.iter().copied()) {
                        if !playlist.insert_at(position.0, track) {
                            return false;
                        }
                    }
                    let restored: Vec<(OrderSlot, u32)> = order_slots
                        .iter()
                        .copied()
                        .zip(order_tail(playlist, tracks.len()))
                        .collect();
                    restore_order(playlist, restored);
                }
                state.restore(playlist);
                true
            }
            Self::Insert { track, state } => {
                // Вставленную запись убрали мимо стека: отменять нечего.
                if playlist.position_of(track.id).is_none() {
                    return false;
                }
                // Вставленную запись убирают: отмена отменяет вставку. Порядок
                // воспроизведения при этом возвращается сам: `remove` убирает
                // запись из `order` и пересчитывает остальные индексы.
                playlist.remove(&[track.id]);
                state.restore(playlist);
                true
            }
            Self::Move {
                track,
                predecessor,
                // Последователь — второй якорь: он сдвигается сам, когда
                // запись встаёт после предшественника. В откате он не нужен.
                successor: _,
                position,
                order_slot,
                state,
            } => {
                // Перенесённую запись убрали мимо стека: отменять нечего.
                if playlist.position_of(track.id).is_none() {
                    return false;
                }
                // Забираем актуальную запись из списка (в ней могли обновиться
                // теги или длительность уже после перетаскивания).
                let live = playlist
                    .remove(&[track.id])
                    .into_iter()
                    .next()
                    .unwrap_or(track);
                let target = match predecessor.and_then(|id| playlist.position_of(id)) {
                    Some(index) => index + 1,
                    // Предшественника нет: вернуть запись на записанное место.
                    None => position.0.min(playlist.len()),
                };
                if !playlist.insert_at(target, live) {
                    return false;
                }
                // Порядок воспроизведения: запись возвращается на записанное
                // место.
                restore_order(playlist, vec![(order_slot, target as u32)]);
                state.restore(playlist);
                true
            }
            Self::Clear {
                tracks,
                order,
                state,
            } => {
                // Очищенные записи не должны быть в списке: очистка их
                // убрала.
                let mut unique = HashSet::with_capacity(tracks.len());
                if tracks.iter().any(|track| {
                    !unique.insert(track.id) || playlist.position_of(track.id).is_some()
                }) {
                    return false;
                }
                // Пакетное восстановление за O(N): очищенные записи встают в
                // начало, добавленные после очистки — вслед за ними.
                for track in &tracks {
                    playlist.next_id = playlist.next_id.max(track.id.0.saturating_add(1));
                }
                let added_after = std::mem::take(&mut playlist.items);
                let mut merged = Vec::with_capacity(tracks.len() + added_after.len());
                merged.extend(tracks);
                merged.extend(added_after);
                playlist.items = merged;
                playlist.reindex();
                // Порядок воспроизведения возвращается дословно: очистка сама
                // по себе O(n), и это точнее, чем сборка порядка по местам.
                playlist.order = order;
                // Записи, добавленные после очистки, в сохранённом порядке не
                // знались: их места дописываются в конец.
                append_missing_order(playlist);
                playlist.recompute_visible();
                state.restore(playlist);
                true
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

    /// Отменить последнюю операцию.
    ///
    /// `false` — стек пуст или отменить нельзя: запись, которую надо вернуть,
    /// в списке отсутствует (её убрали мимо стека). Во втором случае плейлист
    /// не меняется, а операция снимается со стека: отменить её уже никогда не
    /// получится, и держать её на вершине значило бы заблокировать все
    /// операции под ней.
    pub fn undo(&mut self, playlist: &mut Playlist) -> bool {
        let Some(op) = self.ops.pop() else {
            return false;
        };
        op.apply(playlist)
    }

    /// Убрать записи из списка и запомнить операцию.
    ///
    /// Возвращает удалённые записи — как `Playlist::remove`.
    pub fn remove_tracks(&mut self, playlist: &mut Playlist, ids: &[TrackId]) -> Vec<Track> {
        let wanted: HashSet<TrackId> = ids.iter().copied().collect();
        // Обратная таблица «индекс в items → слот в order» за один проход O(N),
        // чтобы массовое удаление не становилось квадратичным.
        let mut slot_of = vec![playlist.order.len(); playlist.items.len()];
        for (slot, &item_index) in playlist.order.iter().enumerate() {
            if let Some(cell) = slot_of.get_mut(item_index as usize) {
                *cell = slot;
            }
        }
        // Места записей и их места в порядке воспроизведения — до удаления:
        // после него их индексов нет.
        let mut positions = Vec::new();
        let mut order_slots = Vec::new();
        for (index, track) in playlist.items.iter().enumerate() {
            if wanted.contains(&track.id) {
                positions.push(ItemIndex(index));
                order_slots.push(OrderSlot(slot_of[index]));
            }
        }
        // Состояние снимается до удаления: `Playlist::remove` обнуляет
        // играющий трек и чистит выделение с историей.
        let state = PlaybackState::capture(playlist);
        let tracks = playlist.remove(ids);
        // Удалённые записи и их места идут в одном порядке — в порядке списка.
        // Пустое удаление в стек не попадает: иначе `Ctrl+Z` тратил бы шаг
        // впустую.
        if !tracks.is_empty() {
            self.push(PlaylistOp::remove(
                tracks.clone(),
                positions,
                order_slots,
                state,
            ));
        }
        tracks
    }

    /// Вставить запись на место и запомнить операцию.
    ///
    /// Возвращает `false`, если запись с таким идентификатором уже есть в
    /// списке, — как `Playlist::insert_at`.
    pub fn insert_track(
        &mut self,
        playlist: &mut Playlist,
        position: ItemIndex,
        track: Track,
    ) -> bool {
        let state = PlaybackState::capture(playlist);
        let inserted = playlist.insert_at(position.0, track.clone());
        if inserted {
            self.push(PlaylistOp::insert(track, state));
        }
        inserted
    }

    /// Переставить строку и запомнить операцию.
    ///
    /// `from` и `to` — позиции видимого среза, как в `Playlist::move_track`.
    pub fn move_row(&mut self, playlist: &mut Playlist, from: VisibleRow, to: VisibleRow) {
        // Переносить нечего: позиция за пределами видимого среза или та же
        // самая строка — модель ничего не меняет, и запоминать нечего.
        let Some(&from_item) = playlist.visible().get(from.0 as usize) else {
            return;
        };
        let Some(&to_item) = playlist.visible().get(to.0 as usize) else {
            return;
        };
        if from_item == to_item {
            return;
        }
        let Some(track) = playlist.get(from_item as usize).cloned() else {
            return;
        };
        // Якоря отката: соседи перенесённой записи в истинном списке. Под
        // активным фильтром видимый индекс ничего не значит — откат встаёт по
        // соседям, а не по номеру строки.
        let predecessor = from_item
            .checked_sub(1)
            .and_then(|index| playlist.get(index as usize))
            .map(|track| track.id);
        let successor = playlist.get(from_item as usize + 1).map(|track| track.id);
        let position = ItemIndex(from_item as usize);
        let order_slot = order_slot(playlist, from_item as usize);
        let state = PlaybackState::capture(playlist);
        playlist.move_track(from.0, to.0);
        self.push(PlaylistOp::moved(
            track,
            predecessor,
            successor,
            position,
            order_slot,
            state,
        ));
    }

    /// Очистить список и запомнить операцию.
    ///
    /// Возвращает очищенные записи — как `Playlist::clear`.
    pub fn clear_playlist(&mut self, playlist: &mut Playlist) -> Vec<Track> {
        let state = PlaybackState::capture(playlist);
        let order = playlist.order.clone();
        let tracks = playlist.clear();
        // Очистка пустого списка в стек не попадает: иначе `Ctrl+Z` тратил бы
        // шаг впустую.
        if !tracks.is_empty() {
            self.push(PlaylistOp::clear(tracks.clone(), order, state));
        }
        tracks
    }
}

/// Место записи в порядке воспроизведения: номер элемента в `order`.
fn order_slot(playlist: &Playlist, item_index: usize) -> OrderSlot {
    let slot = playlist
        .order
        .iter()
        .position(|index| *index as usize == item_index)
        .unwrap_or(playlist.order.len());
    OrderSlot(slot)
}

/// Последние записи порядка воспроизведения.
///
/// Вставка дописывает запись в хвост `order`, поэтому там лежат как раз
/// восстановленные записи — в порядке вставки.
fn order_tail(playlist: &Playlist, count: usize) -> Vec<u32> {
    let len = playlist.order.len();
    playlist.order[len.saturating_sub(count)..].to_vec()
}

/// Вернуть порядок воспроизведения: записи встают на записанные места.
///
/// Места вставляются по возрастанию: тогда префиксы совпадают с исходным
/// порядком (после возврата всех записей с местами меньше `p` префикс длины
/// `p` совпадает с исходным), а значит — и весь порядок.
fn restore_order(playlist: &mut Playlist, restored: Vec<(OrderSlot, u32)>) {
    if restored.is_empty() {
        return;
    }
    let mut pairs = restored;
    pairs.sort_by_key(|(slot, _)| slot.0);
    // Восстановленные записи лежат в хвосте `order` — оттуда их и берём.
    let len = playlist.order.len();
    if pairs.len() > len {
        return;
    }
    playlist.order.truncate(len - pairs.len());
    let old_order = std::mem::take(&mut playlist.order);
    playlist.order = merge_order(old_order, pairs);
}

/// Вставить восстановленные записи в `old_order` на заданные слоты за O(N).
fn merge_order(old_order: Vec<u32>, mut restored: Vec<(OrderSlot, u32)>) -> Vec<u32> {
    restored.sort_by_key(|(slot, _)| slot.0);
    let old_len = old_order.len();
    let mut merged = Vec::with_capacity(old_len + restored.len());
    let mut old_iter = old_order.into_iter();
    for (step, (slot, index)) in restored.into_iter().enumerate() {
        let target = slot.0.min(old_len + step);
        while merged.len() < target {
            let Some(existing) = old_iter.next() else {
                break;
            };
            merged.push(existing);
        }
        merged.push(index);
    }
    merged.extend(old_iter);
    merged
}

/// Дописать в порядок воспроизведения записи, которых в нём нет.
///
/// После очистки список могли пополнить: сохранённый порядок о тех записях
/// ничего не знает, и без них «дальше» до них не дойдёт.
fn append_missing_order(playlist: &mut Playlist) {
    let mut covered = vec![false; playlist.items.len()];
    for index in &playlist.order {
        if let Some(slot) = covered.get_mut(*index as usize) {
            *slot = true;
        }
    }
    let missing: Vec<u32> = covered
        .iter()
        .enumerate()
        .filter(|(_, present)| !**present)
        .map(|(index, _)| index as u32)
        .collect();
    playlist.order.extend(missing);
}

#[cfg(test)]
mod tests {
    use super::{
        ItemIndex, OrderSlot, PlaybackState, PlaylistOp, UNDO_LIMIT, UndoStack, VisibleRow,
    };
    use crate::playlist::{Playlist, Selection, TrackId};
    use std::path::Path;

    fn playlist(count: usize) -> Playlist {
        let mut playlist = Playlist::new();
        for index in 0..count {
            playlist.push(Path::new(&format!("/music/track{index}.mp3")));
        }
        playlist
    }

    fn named(names: &[&str]) -> Playlist {
        let mut playlist = Playlist::new();
        for name in names {
            playlist.push(Path::new(&format!("/music/{name}.mp3")));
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

    /// Снимок состояния списка: отмена должна вернуть его целиком.
    #[derive(Debug, PartialEq)]
    struct Snapshot {
        items: Vec<TrackId>,
        order: Vec<u32>,
        visible: Vec<u32>,
        current: Option<TrackId>,
        selection: Selection,
        history: Vec<TrackId>,
    }

    fn snapshot(playlist: &Playlist) -> Snapshot {
        Snapshot {
            items: playlist.items.iter().map(|track| track.id).collect(),
            order: playlist.order.clone(),
            visible: playlist.visible.clone(),
            current: playlist.current,
            selection: playlist.selection.clone(),
            history: playlist.history.clone(),
        }
    }

    #[test]
    fn undo_of_a_removal_restores_the_playback_order() {
        let mut playlist = playlist(5);
        // Перемешанный порядок воспроизведения: «дальше» идёт не по списку.
        playlist.order = vec![4, 2, 0, 3, 1];
        let second = playlist.items()[1].id;
        let fourth = playlist.items()[3].id;
        let before = snapshot(&playlist);

        let mut stack = UndoStack::new();
        stack.remove_tracks(&mut playlist, &[second, fourth]);

        // После удаления в порядке воспроизведения остались только оставшиеся
        // записи.
        assert_eq!(playlist.order, vec![2, 1, 0]);

        assert!(stack.undo(&mut playlist));

        // Список вернулся, и порядок воспроизведения — тоже: «дальше» снова
        // идёт по тем же трекам.
        assert_eq!(snapshot(&playlist), before);
        assert_eq!(playlist.order, vec![4, 2, 0, 3, 1]);
    }

    #[test]
    fn undo_of_a_move_under_a_filter_restores_the_true_order() {
        let mut playlist = named(&["keep0", "hidden1", "keep2", "hidden3"]);
        // Под фильтром видны только треки с «keep» в названии.
        playlist.set_filter(Some("keep"));
        assert_eq!(playlist.visible(), &[0, 2]);

        let mut stack = UndoStack::new();
        stack.move_row(&mut playlist, VisibleRow(0), VisibleRow(1));
        assert_eq!(titles(&playlist), ["hidden1", "keep2", "keep0", "hidden3"]);

        assert!(stack.undo(&mut playlist));

        // Истинный порядок списка вернулся: скрытые строки не поменялись
        // местами.
        playlist.set_filter(None);
        assert_eq!(titles(&playlist), ["keep0", "hidden1", "keep2", "hidden3"]);
    }

    #[test]
    fn undo_of_a_move_of_a_hidden_track_is_not_lost() {
        let mut playlist = playlist(4);
        let third = playlist.items()[2].id;

        let mut stack = UndoStack::new();
        stack.remove_tracks(&mut playlist, &[third]);
        stack.move_row(&mut playlist, VisibleRow(0), VisibleRow(2));
        assert_eq!(titles(&playlist), ["track1", "track3", "track0"]);

        // Фильтр прячет перенесённый трек: отмена всё равно должна вернуть его
        // на место, а не молча ничего не сделать.
        playlist.set_filter(Some("track3"));
        assert!(stack.undo(&mut playlist));
        playlist.set_filter(None);
        assert_eq!(titles(&playlist), ["track0", "track1", "track3"]);

        // Стек продвинулся: следующая отмена отменяет следующую операцию, а не
        // ту же самую.
        assert!(stack.undo(&mut playlist));
        assert_eq!(titles(&playlist), ["track0", "track1", "track2", "track3"]);
        assert!(stack.is_empty());
    }

    #[test]
    fn undo_of_a_removal_restores_the_current_track_and_the_selection() {
        let mut playlist = playlist(4);
        let second = playlist.items()[1].id;
        let third = playlist.items()[2].id;
        playlist.set_current(third);
        playlist.set_current(second);
        playlist.select(second);
        let before = snapshot(&playlist);

        let mut stack = UndoStack::new();
        // Удаляется играющий трек: модель обнуляет его и чистит выделение.
        stack.remove_tracks(&mut playlist, &[second]);
        assert!(playlist.current().is_none());
        assert_eq!(playlist.selection(), &Selection::None);

        assert!(stack.undo(&mut playlist));

        // Играющий трек и выделение вернулись.
        assert_eq!(snapshot(&playlist), before);
        assert_eq!(playlist.current().map(|track| track.id), Some(second));
        assert_eq!(playlist.selection(), &Selection::One(second));
    }

    #[test]
    fn undo_of_a_removal_restores_the_history() {
        let mut playlist = playlist(4);
        let first = playlist.items()[0].id;
        let second = playlist.items()[1].id;
        playlist.set_current(first);
        playlist.set_current(second);
        let before = snapshot(&playlist);
        assert_eq!(playlist.history, vec![first]);

        let mut stack = UndoStack::new();
        // Удаляется запись из истории: модель чистит историю.
        stack.remove_tracks(&mut playlist, &[first]);
        assert!(playlist.history.is_empty());

        assert!(stack.undo(&mut playlist));

        // История переходов вернулась.
        assert_eq!(snapshot(&playlist), before);
        assert_eq!(playlist.history, vec![first]);
    }

    #[test]
    fn undo_of_a_clear_restores_current_selection_and_history() {
        let mut playlist = playlist(4);
        let first = playlist.items()[0].id;
        let third = playlist.items()[2].id;
        playlist.set_current(first);
        playlist.select(third);
        let before = snapshot(&playlist);

        let mut stack = UndoStack::new();
        stack.clear_playlist(&mut playlist);
        assert!(playlist.current().is_none());
        assert!(playlist.history.is_empty());
        assert_eq!(playlist.selection(), &Selection::None);

        assert!(stack.undo(&mut playlist));

        assert_eq!(snapshot(&playlist), before);
        assert_eq!(playlist.current().map(|track| track.id), Some(first));
        assert_eq!(playlist.selection(), &Selection::One(third));
    }

    #[test]
    fn every_operation_returns_the_list_to_its_previous_state() {
        // Удаление.
        {
            let mut list = playlist(5);
            list.order = vec![3, 1, 4, 0, 2];
            let before = snapshot(&list);
            let mut stack = UndoStack::new();
            let third = list.items()[2].id;
            stack.remove_tracks(&mut list, &[third]);
            assert!(stack.undo(&mut list));
            assert_eq!(snapshot(&list), before);
        }

        // Вставка.
        {
            let mut list = playlist(3);
            // Свежая запись: её идентификатор не занят в списке, иначе модель
            // откажется вставлять её.
            let fresh = list.push(Path::new("/music/fresh.mp3"));
            let track = list.track(fresh).expect("трек добавлен").clone();
            list.remove(&[fresh]);
            let before = snapshot(&list);
            let mut stack = UndoStack::new();
            assert!(stack.insert_track(&mut list, ItemIndex(0), track));
            assert!(stack.undo(&mut list));
            assert_eq!(snapshot(&list), before);
        }

        // Перестановка.
        {
            let mut list = playlist(4);
            let before = snapshot(&list);
            let mut stack = UndoStack::new();
            stack.move_row(&mut list, VisibleRow(0), VisibleRow(2));
            assert!(stack.undo(&mut list));
            assert_eq!(snapshot(&list), before);
        }

        // Очистка.
        {
            let mut list = playlist(3);
            let before = snapshot(&list);
            let mut stack = UndoStack::new();
            stack.clear_playlist(&mut list);
            assert!(stack.undo(&mut list));
            assert_eq!(snapshot(&list), before);
        }
    }

    #[test]
    fn the_stack_forgets_the_oldest_operation() {
        let mut playlist = playlist(UNDO_LIMIT + 1);
        let mut stack = UndoStack::new();
        let state = PlaybackState::capture(&playlist);

        // Каждая операция — вставка своей записи: по отмене видно, какая
        // именно операция отменена.
        for track in playlist.items().to_vec() {
            stack.push(PlaylistOp::insert(track, state.clone()));
        }
        assert_eq!(stack.len(), UNDO_LIMIT);

        for _ in 0..UNDO_LIMIT {
            assert!(stack.undo(&mut playlist));
        }

        // Вытеснилась самая старая операция: её запись осталась в списке. Если
        // бы вытеснялась самая новая, в списке осталась бы последняя запись.
        assert_eq!(playlist.len(), 1);
        assert_eq!(playlist.items()[0].title, "track0");
        assert!(!stack.undo(&mut playlist));
    }

    #[test]
    fn undo_fails_when_the_record_is_gone() {
        let mut playlist = playlist(4);
        let mut stack = UndoStack::new();
        stack.move_row(&mut playlist, VisibleRow(0), VisibleRow(2));

        // Перенесённую запись убрали мимо стека: отменять нечего, и отмена
        // говорит об этом, а не делает вид, что отменила.
        let moved = playlist.items()[2].id;
        playlist.remove(&[moved]);
        assert!(!stack.undo(&mut playlist));
    }

    #[test]
    fn undo_of_an_empty_stack_changes_nothing() {
        let mut playlist = playlist(2);
        let mut stack = UndoStack::new();

        assert!(stack.is_empty());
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

    #[test]
    fn a_move_records_its_neighbours_as_anchors() {
        let mut playlist = playlist(4);
        let first = playlist.items()[0].id;
        let third = playlist.items()[2].id;
        let mut stack = UndoStack::new();
        stack.move_row(&mut playlist, VisibleRow(1), VisibleRow(3));

        // Якоря отката — соседи перенесённой записи в истинном списке.
        let op = stack.ops.last().expect("операция в стеке");
        let PlaylistOp::Move {
            track,
            predecessor,
            successor,
            position,
            order_slot,
            ..
        } = op
        else {
            panic!("в стеке не перестановка");
        };
        assert_eq!(track.title, "track1");
        assert_eq!(*predecessor, Some(first));
        assert_eq!(*successor, Some(third));
        assert_eq!(*position, ItemIndex(1));
        assert_eq!(*order_slot, OrderSlot(1));
    }
}
