//! Модель плейлиста: треки, видимый срез, выделение, порядок воспроизведения.
//!
//! Формат данных — `docs/05-playlist.md` §1, решения вехи —
//! `docs/superpowers/specs/2026-12-09-m2-playlist-design.md` §3.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::filter::{Filter, normalize};

/// Разделитель полей слепка поиска: в запросе его встретить нельзя.
///
/// Разделитель виден внутри крейта: модуль `filter` отбрасывает его в
/// запросе, иначе слово могло бы пересечь границу поля.
pub(crate) const SEARCH_SEPARATOR: &str = "\0";

/// Сколько переходов помнит история: как стек отмены (`docs/05-playlist.md`
/// §8), она хранит последние переходы, а не все.
const HISTORY_LIMIT: usize = 50;

/// Идентификатор трека: монотонный счётчик.
///
/// Идентификатор выдаёт счётчик, а не позиция в списке: фильтрация и
/// перестановка ломают индексы, а счётчик переживает их
/// (`docs/05-playlist.md` §1). Поле закрытое: идентификатор выдаёт плейлист,
/// снаружи крейта его не конструируют.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackId(pub(crate) u64);

/// Состояние файла трека.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TrackState {
    /// Файл есть, теги ещё не прочитаны.
    #[default]
    Unknown,
    /// Теги прочитаны.
    Ok,
    /// Файл недоступен.
    Missing,
    /// Формат не поддерживается.
    Unsupported,
}

/// Запись плейлиста.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Идентификатор трека.
    pub id: TrackId,
    /// Путь к файлу.
    pub path: PathBuf,
    /// Название: из тега, иначе — имя файла без расширения.
    pub title: String,
    /// Исполнитель из тега.
    pub artist: Option<String>,
    /// Альбом из тега.
    pub album: Option<String>,
    /// Длительность, если уже известна.
    pub duration: Option<Duration>,
    /// Частота дискретизации из свойств файла, Гц.
    pub sample_rate: Option<u32>,
    /// Число каналов из свойств файла.
    pub channels: Option<u8>,
    /// Битрейт из свойств файла, кбит/с.
    pub bitrate: Option<u32>,
    /// Состояние файла.
    pub state: TrackState,
    /// Нормализованный слепок поиска (D3).
    ///
    /// Виден внутри крейта: слепок пересобирает [`Track::rebuild_search`],
    /// когда приходят теги (задача 8), — иначе слепок разошёлся бы с
    /// названием трека.
    pub(crate) search: String,
}

impl Track {
    /// Создать трек: название — имя файла без расширения, теги не прочитаны.
    pub fn new(id: TrackId, path: &Path) -> Self {
        let title = file_stem(path);
        let mut track = Self {
            id,
            path: path.to_path_buf(),
            title: title.clone(),
            artist: None,
            album: None,
            duration: None,
            sample_rate: None,
            channels: None,
            bitrate: None,
            state: TrackState::Unknown,
            search: String::new(),
        };
        track.rebuild_search();
        track
    }

    /// Пересобрать слепок поиска — после чтения тегов.
    ///
    /// Слепок нормализован (D3): правило нормализации принадлежит модулю
    /// `filter`, иначе нормализация каждого трека на каждом нажатии клавиши
    /// стоила бы десятков миллисекунд. Слепок пересобирается один раз на
    /// трек — когда пришли теги, — а не на каждый кадр.
    pub fn rebuild_search(&mut self) {
        self.search = build_search(
            &self.title,
            self.artist.as_deref(),
            self.album.as_deref(),
            &file_stem(&self.path),
        );
    }
}

/// Собрать слепок поиска из полей трека.
///
/// Поля нормализуются и соединяются разделителем `'\0'`: в запросе его быть
/// не может, поэтому слово совпадает только внутри одного поля
/// (`docs/05-playlist.md` §5).
pub fn build_search(
    title: &str,
    artist: Option<&str>,
    album: Option<&str>,
    file_name: &str,
) -> String {
    [
        title,
        artist.unwrap_or_default(),
        album.unwrap_or_default(),
        file_name,
    ]
    .map(normalize)
    .join(SEARCH_SEPARATOR)
}

/// Имя файла без расширения — запасное название трека.
pub fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Выделение: всегда по `TrackId`, не по индексам.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Selection {
    /// Ничего не выделено.
    #[default]
    None,
    /// Выделен один трек.
    One(TrackId),
    /// Выделено несколько треков.
    Many(Vec<TrackId>),
}

/// Режим повтора при переходе между треками.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RepeatMode {
    /// После последнего трека воспроизведение останавливается.
    #[default]
    Sequential,
    /// После последнего трека — с начала списка.
    RepeatAll,
    /// Повторяется текущий трек.
    RepeatOne,
}

/// Правила воспроизведения.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PlaybackPolicy {
    /// Режим повтора.
    pub repeat: RepeatMode,
    /// Порядок перемешан: «назад» идёт по истории, а не по индексу.
    pub shuffle: bool,
}

/// Плейлист: истинный порядок, видимый срез, выделение, порядок воспроизведения.
///
/// Поля открыты внутри крейта: модули `filter`, `sort` и `undo` работают с
/// моделью напрямую. Снаружи крейта состояние читается через методы.
#[derive(Clone, Debug, Default)]
pub struct Playlist {
    /// Треки в истинном порядке.
    pub(crate) items: Vec<Track>,
    /// Указатель: идентификатор трека → позиция в `items`.
    ///
    /// Поиск по идентификатору — O(1). Без указателя приложение перебирало бы
    /// список на каждый трек в пачке тегов, и применение пачки становилось
    /// квадратичным: 50 000 тегов — полторы секунды в UI-потоке
    /// (`docs/08-quality.md`, §3, бюджет `tags_50k`).
    ///
    /// Указатель живёт внутри крейта: наружу модель отдаёт только поиск по
    /// идентификатору.
    pub(crate) index: HashMap<TrackId, usize>,
    /// Индексы `items` после фильтрации.
    pub(crate) visible: Vec<u32>,
    /// Активный поисковый запрос.
    pub(crate) filter: Option<Filter>,
    /// Выделение.
    pub(crate) selection: Selection,
    /// Играющий трек.
    pub(crate) current: Option<TrackId>,
    /// Порядок воспроизведения: индексы в `items`.
    pub(crate) order: Vec<u32>,
    /// История переходов назад.
    pub(crate) history: Vec<TrackId>,
    /// Счётчик идентификаторов: следующий выдаваемый `TrackId`.
    pub(crate) next_id: u64,
}

impl Playlist {
    /// Пустой плейлист.
    pub fn new() -> Self {
        Self::default()
    }

    /// Добавить трек; вернуть его идентификатор.
    ///
    /// Трек встаёт в конец списка и в конец порядка воспроизведения. Вызов —
    /// один трек: массовое добавление идёт через [`Playlist::extend`], иначе
    /// пересчёт срезов на каждом добавлении делает вставку квадратичной.
    pub fn push(&mut self, path: &Path) -> TrackId {
        let id = self.take_id();
        self.items.push(Track::new(id, path));
        self.order.push((self.items.len() - 1) as u32);
        self.index.insert(id, self.items.len() - 1);
        self.recompute_visible();
        id
    }

    /// Добавить пачку треков; вернуть их идентификаторы.
    pub fn extend<P: AsRef<Path>>(&mut self, paths: &[P]) -> Vec<TrackId> {
        let mut ids = Vec::with_capacity(paths.len());
        for path in paths {
            let id = self.take_id();
            ids.push(id);
            self.items.push(Track::new(id, path.as_ref()));
            self.order.push((self.items.len() - 1) as u32);
            self.index.insert(id, self.items.len() - 1);
        }
        self.recompute_visible();
        ids
    }

    /// Вставить трек на позицию в `items`; позиция за пределами списка — в конец.
    ///
    /// Возвращает `false`, если трек с таким идентификатором уже есть в списке.
    pub fn insert_at(&mut self, position: usize, track: Track) -> bool {
        if self.position_of(track.id).is_some() {
            return false;
        }
        // Идентификатор вставленного трека выдан мимо счётчика: счётчик
        // обязан остаться впереди, иначе следующий `push` повторит его.
        self.next_id = self.next_id.max(track.id.0.saturating_add(1));
        let position = position.min(self.items.len());
        let old_len = self.items.len();
        self.items.insert(position, track);
        // Позиции треков за вставленным сдвинулись: указатель пересобирается.
        self.reindex();
        // Старые индексы сдвинулись: всё, что стояло на позиции `position` и
        // дальше, сдвинулось на единицу.
        let mapping: Vec<Option<u32>> = (0..old_len)
            .map(|index| {
                Some(if index >= position {
                    index as u32 + 1
                } else {
                    index as u32
                })
            })
            .collect();
        self.remap_order(&mapping);
        // Новый трек — в конец порядка воспроизведения: он встал в конец
        // списка, и играет после прежних.
        self.order.push(position as u32);
        self.recompute_visible();
        true
    }

    /// Вставить пачку треков на позицию в `items`; вернуть их идентификаторы.
    ///
    /// Позиция за пределами списка — в конец. Треки вставляются в порядке
    /// пачки, а в порядке воспроизведения встают после прежних: вставленный
    /// трек играет позже того, что было в списке.
    ///
    /// Нужен для вставки файлов в точку дропа: файлы, брошенные между
    /// строками, встают именно туда, а не в конец
    /// (`docs/05-playlist.md` §2).
    pub fn insert_paths_at(&mut self, position: usize, paths: &[PathBuf]) -> Vec<TrackId> {
        if paths.is_empty() {
            return Vec::new();
        }
        let position = position.min(self.items.len());
        let count = paths.len();
        let mut ids = Vec::with_capacity(count);
        let mut tracks = Vec::with_capacity(count);
        for path in paths {
            let id = self.take_id();
            ids.push(id);
            tracks.push(Track::new(id, path));
        }
        let old_len = self.items.len();
        self.items.splice(position..position, tracks);
        // Позиции треков за вставленными сдвинулись: указатель пересобирается.
        self.reindex();
        // Старые индексы сдвинулись: всё, что стояло на позиции `position` и
        // дальше, сдвинулось на число вставленных треков.
        let shift = count as u32;
        let mapping: Vec<Option<u32>> = (0..old_len)
            .map(|index| {
                Some(if index >= position {
                    index as u32 + shift
                } else {
                    index as u32
                })
            })
            .collect();
        self.remap_order(&mapping);
        // Новые треки — в конец порядка воспроизведения.
        for offset in 0..count {
            self.order.push((position + offset) as u32);
        }
        self.recompute_visible();
        ids
    }

    /// Убрать треки из списка; вернуть удалённые треки.
    ///
    /// Файлы на диске не трогаются: удалённые треки приложение использует
    /// для операции отмены. Возвращённые треки идут в порядке списка.
    pub fn remove(&mut self, ids: &[TrackId]) -> Vec<Track> {
        let removing: HashSet<TrackId> = ids.iter().copied().collect();
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.items.len());
        // Старый индекс → новый; `None` — трек убран из списка.
        let mut mapping: Vec<Option<u32>> = Vec::with_capacity(self.items.len());
        for track in self.items.drain(..) {
            if removing.contains(&track.id) {
                removed.push(track);
                mapping.push(None);
            } else {
                mapping.push(Some(kept.len() as u32));
                kept.push(track);
            }
        }
        self.items = kept;
        // Позиции оставшихся треков сдвинулись: указатель пересобирается.
        self.reindex();
        self.remap_order(&mapping);
        if let Some(current) = self.current
            && removing.contains(&current)
        {
            self.current = None;
        }
        self.history.retain(|id| !removing.contains(id));
        let selected: Vec<TrackId> = match &self.selection {
            Selection::None => Vec::new(),
            Selection::One(id) => vec![*id],
            Selection::Many(ids) => ids.clone(),
        }
        .into_iter()
        .filter(|id| !removing.contains(id))
        .collect();
        self.selection = selection_of(selected);
        self.recompute_visible();
        removed
    }

    /// Переставить трек: `from` и `to` — позиции видимого списка.
    ///
    /// Перенесённый трек встаёт на позицию `to`: строка, на которую
    /// перетащили, освобождает место.
    pub fn move_track(&mut self, from: u32, to: u32) {
        let Some(&from_item) = self.visible.get(from as usize) else {
            return;
        };
        let Some(&to_item) = self.visible.get(to as usize) else {
            return;
        };
        let from_item = from_item as usize;
        let to_item = to_item as usize;
        if from_item == to_item {
            return;
        }
        let old_len = self.items.len();
        let track = self.items.remove(from_item);
        let position = to_item.min(self.items.len());
        self.items.insert(position, track);
        // Трек занял новую позицию, остальные сдвинулись: указатель
        // пересобирается.
        self.reindex();
        // Перенесённый трек занял новую позицию, треки между ним и старым
        // местом сдвинулись на единицу.
        let mapping: Vec<Option<u32>> = (0..old_len)
            .map(|index| {
                if index == from_item {
                    Some(position as u32)
                } else if from_item < index && index <= to_item {
                    Some(index as u32 - 1)
                } else if to_item <= index && index < from_item {
                    Some(index as u32 + 1)
                } else {
                    Some(index as u32)
                }
            })
            .collect();
        self.remap_order(&mapping);
        self.recompute_visible();
    }

    /// Очистить список; вернуть очищенные треки.
    pub fn clear(&mut self) -> Vec<Track> {
        let removed = std::mem::take(&mut self.items);
        self.index.clear();
        self.order.clear();
        self.selection = Selection::None;
        self.current = None;
        self.history.clear();
        self.recompute_visible();
        removed
    }

    /// Число треков.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Пуст ли плейлист.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Трек по индексу в `items`.
    pub fn get(&self, index: usize) -> Option<&Track> {
        self.items.get(index)
    }

    /// Треки в истинном порядке.
    pub fn items(&self) -> &[Track] {
        &self.items
    }

    /// Видимый срез: индексы в `items` после фильтрации.
    pub fn visible(&self) -> &[u32] {
        &self.visible
    }

    /// Порядок воспроизведения: индексы треков в `items`.
    ///
    /// Порядок ведёт к тем же трекам, что и список, — индексы в нём текущие
    /// индексы `items`: удаление и перестановка строк переводят и порядок
    /// (`docs/05-playlist.md` §1).
    pub fn order(&self) -> &[u32] {
        &self.order
    }

    /// Задать порядок воспроизведения.
    ///
    /// Индексы вне списка и повторы отбрасываются, а треки, в порядок не
    /// попавшие, дописываются в конец: порядок всегда ведёт к каждому треку
    /// списка, иначе часть треков никогда не играла бы.
    pub fn set_order(&mut self, order: &[u32]) {
        let count = self.items.len();
        let mut seen = vec![false; count];
        let mut result: Vec<u32> = Vec::with_capacity(count);
        for index in order {
            let index = *index as usize;
            if index < count && !seen[index] {
                seen[index] = true;
                result.push(index as u32);
            }
        }
        for (index, taken) in seen.iter_mut().enumerate() {
            if !*taken {
                *taken = true;
                result.push(index as u32);
            }
        }
        self.order = result;
    }

    /// Перемешать порядок воспроизведения (Фишер—Йетс).
    ///
    /// Первый элемент не может быть текущим треком: иначе перемешивание
    /// выглядело бы как «ничего не изменилось» (`docs/05-playlist.md` §6).
    /// `seed` передаётся снаружи, чтобы тесты были детерминированными.
    pub fn shuffle_order(&mut self, seed: u64) {
        let count = self.items.len();
        let mut order: Vec<u32> = (0..count as u32).collect();
        let mut state = seed | 1;
        for index in (1..count).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let swap = (state % (index as u64 + 1)) as usize;
            order.swap(index, swap);
        }
        if let Some(current) = self.current_index()
            && count > 1
            && order.first() == Some(&(current as u32))
        {
            order.swap(0, 1);
        }
        self.order = order;
    }

    /// Вернуть прямой порядок воспроизведения: как в списке.
    ///
    /// Выключение перемешивания возвращает последовательный обход
    /// (`docs/05-playlist.md` §6).
    pub fn reset_order(&mut self) {
        self.order = (0..self.items.len() as u32).collect();
    }

    /// Применить поисковый запрос и пересчитать видимый срез.
    ///
    /// Пустой запрос — фильтр выключен: срез снова совпадает со всем
    /// списком (`docs/05-playlist.md` §5). Играющий трек сохраняется по
    /// `TrackId`: фильтрация не «съезжает» на него и не прокручивает его в
    /// видимую область — пользователь прокручивает сам
    /// (`docs/05-playlist.md` §4).
    pub fn set_filter(&mut self, query: Option<&str>) {
        self.filter = query.and_then(Filter::new);
        self.recompute_visible();
    }

    /// Пересчитать видимый срез.
    ///
    /// Без фильтра срез совпадает со всем списком; с фильтром — только
    /// совпавшие треки, в порядке списка.
    pub fn recompute_visible(&mut self) {
        let visible = match &self.filter {
            Some(filter) => self
                .items
                .iter()
                .enumerate()
                .filter(|(_, track)| filter.matches(track))
                .map(|(index, _)| index as u32)
                .collect(),
            None => (0..self.items.len() as u32).collect(),
        };
        self.visible = visible;
    }

    /// Трек по идентификатору.
    ///
    /// Поиск — O(1): трек лежит по указателю, а не ищется перебором списка.
    pub fn track(&self, id: TrackId) -> Option<&Track> {
        let position = *self.index.get(&id)?;
        self.items.get(position)
    }

    /// Трек по идентификатору — для изменения полей.
    ///
    /// Поиск — O(1): трек лежит по указателю, а не ищется перебором списка.
    pub fn track_mut(&mut self, id: TrackId) -> Option<&mut Track> {
        let position = *self.index.get(&id)?;
        self.items.get_mut(position)
    }

    /// Позиция трека в `items`.
    pub fn position_of(&self, id: TrackId) -> Option<usize> {
        self.index.get(&id).copied()
    }

    /// Пересобрать указатель: идентификатор трека → позиция в `items`.
    ///
    /// Вызывается там, где позиции треков сдвинулись: вставка, удаление,
    /// перестановка, сортировка. Сама операция линейна — но и сама вставка
    /// линейна: список — это `Vec`.
    pub(crate) fn reindex(&mut self) {
        self.index.clear();
        self.index.reserve(self.items.len());
        for (position, track) in self.items.iter().enumerate() {
            self.index.insert(track.id, position);
        }
    }

    /// Играющий трек.
    pub fn current(&self) -> Option<&Track> {
        self.current.and_then(|id| self.track(id))
    }

    /// Индекс играющего трека в `items`.
    pub fn current_index(&self) -> Option<usize> {
        self.current.and_then(|id| self.position_of(id))
    }

    /// Сделать трек играющим; прежний уходит в историю.
    ///
    /// История — стек, а не журнал: переход на уже пройденный трек снимает
    /// вершину и обрезает историю до цели. Иначе «назад» после первого шага
    /// пошёл бы вперёд (`docs/05-playlist.md` §6: «Prev в шахматном режиме
    /// идёт по истории»).
    ///
    /// Неизвестный идентификатор игнорируется: играющим становится трек
    /// из списка.
    pub fn set_current(&mut self, id: TrackId) {
        if self.position_of(id).is_none() {
            return;
        }
        if let Some(position) = self.history.iter().rposition(|entry| *entry == id) {
            // Цель уже пройдена: это шаг назад по истории. Всё, что пройдено
            // после цели, забывается — иначе «назад» пошёл бы вперёд.
            self.history.truncate(position);
        } else if let Some(previous) = self.current
            && previous != id
        {
            self.history.push(previous);
            // История не растёт без границ: как стек отмены (§8), она
            // хранит последние переходы, а не все.
            if self.history.len() > HISTORY_LIMIT {
                self.history.remove(0);
            }
        }
        self.current = Some(id);
    }

    /// Индекс следующего трека в `items` по правилам воспроизведения.
    ///
    /// `Sequential` на конце списка — `None`, `RepeatAll` — кругом,
    /// `RepeatOne` — текущий трек. При выключенном перемешивании шаг идёт
    /// напрямую по порядку списка `items` (`docs/05-playlist.md`, §8–9), при
    /// включённом — по перемешанному вектору `order`.
    pub fn next_index(&self, policy: &PlaybackPolicy) -> Option<usize> {
        if self.items.is_empty() {
            return None;
        }
        if policy.repeat == RepeatMode::RepeatOne {
            return self.current_index();
        }
        if !policy.shuffle {
            let current = match self.current_index() {
                Some(current) => current,
                None => return Some(0),
            };
            let next = current + 1;
            if next < self.items.len() {
                return Some(next);
            }
            return match policy.repeat {
                RepeatMode::RepeatAll => Some(0),
                _ => None,
            };
        }
        let first = self.order.first().map(|index| *index as usize);
        let current = match self.current_index() {
            Some(current) => current,
            None => return first,
        };
        let Some(position) = self.order_position(current) else {
            return first;
        };
        let next = position + 1;
        if next < self.order.len() {
            return Some(self.order[next] as usize);
        }
        match policy.repeat {
            RepeatMode::RepeatAll => first,
            _ => None,
        }
    }

    /// Индекс предыдущего трека в `items` по правилам воспроизведения.
    ///
    /// В перемешанном порядке «назад» идёт по истории (или назад по `order`),
    /// иначе — напрямую назад по порядку списка `items`.
    pub fn prev_index(&self, policy: &PlaybackPolicy) -> Option<usize> {
        if self.items.is_empty() {
            return None;
        }
        if policy.repeat == RepeatMode::RepeatOne {
            return self.current_index();
        }
        if !policy.shuffle {
            let current = self.current_index()?;
            if current > 0 {
                return Some(current - 1);
            }
            return match policy.repeat {
                RepeatMode::RepeatAll => Some(self.items.len() - 1),
                _ => None,
            };
        }
        if let Some(previous) = self.history.last()
            && let Some(index) = self.position_of(*previous)
        {
            return Some(index);
        }
        let current = self.current_index()?;
        let position = self.order_position(current)?;
        if position > 0 {
            return Some(self.order[position - 1] as usize);
        }
        match policy.repeat {
            RepeatMode::RepeatAll => self.order.last().map(|index| *index as usize),
            _ => None,
        }
    }

    /// Перевести порядок воспроизведения на новые индексы `items`.
    ///
    /// `mapping` — для каждого старого индекса новый; `None` — трек убран
    /// из списка и из порядка выпадает. Порядок треков при этом не меняется:
    /// переставляются только индексы, поэтому перемешивание (задача 6)
    /// переживает удаление и перестановку строк.
    fn remap_order(&mut self, mapping: &[Option<u32>]) {
        self.order = self
            .order
            .iter()
            .filter_map(|index| {
                let old = *index as usize;
                mapping.get(old).copied().flatten()
            })
            .collect();
    }

    /// Выделение.
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// Идентификаторы выделенных треков.
    pub fn selected_ids(&self) -> Vec<TrackId> {
        match &self.selection {
            Selection::None => Vec::new(),
            Selection::One(id) => vec![*id],
            Selection::Many(ids) => ids.clone(),
        }
    }

    /// Выделен ли трек.
    pub fn is_selected(&self, id: TrackId) -> bool {
        match &self.selection {
            Selection::None => false,
            Selection::One(one) => *one == id,
            Selection::Many(ids) => ids.binary_search(&id).is_ok(),
        }
    }

    /// Выделить трек: выделение всегда по `TrackId`.
    ///
    /// Неизвестный идентификатор игнорируется.
    pub fn select(&mut self, id: TrackId) {
        if self.position_of(id).is_none() {
            return;
        }
        self.selection = Selection::One(id);
    }

    /// Выделить набор треков за один проход (`O(K log K)` вместо цикла
    /// по `toggle`). Неизвестные идентификаторы отбрасываются.
    pub fn select_many(&mut self, ids: impl IntoIterator<Item = TrackId>) {
        let valid: Vec<TrackId> = ids
            .into_iter()
            .filter(|id| self.position_of(*id).is_some())
            .collect();
        self.selection = selection_of(valid);
    }

    /// Переключить выделение трека.
    pub fn toggle(&mut self, id: TrackId) {
        if self.position_of(id).is_none() {
            return;
        }
        match &mut self.selection {
            Selection::None => self.selection = Selection::One(id),
            Selection::One(one) if *one == id => self.selection = Selection::None,
            Selection::One(one) => {
                let mut ids = vec![*one, id];
                ids.sort_unstable();
                self.selection = Selection::Many(ids);
            }
            Selection::Many(ids) => match ids.binary_search(&id) {
                Ok(pos) => {
                    ids.remove(pos);
                    if ids.len() == 1 {
                        self.selection = Selection::One(ids[0]);
                    } else if ids.is_empty() {
                        self.selection = Selection::None;
                    }
                }
                Err(pos) => ids.insert(pos, id),
            },
        }
    }

    /// Выделить все видимые треки списка (под фильтром — только отфильтрованные).
    pub fn select_all(&mut self) {
        let ids = self
            .visible
            .iter()
            .filter_map(|&index| self.items.get(index as usize).map(|track| track.id))
            .collect();
        self.selection = selection_of(ids);
    }

    /// Следующий идентификатор: монотонный счётчик.
    fn take_id(&mut self) -> TrackId {
        let id = TrackId(self.next_id);
        // Счётчик не переполняется: на исчерпании `u64` идентификаторы
        // начнут повторяться, и выделение по `TrackId` найдёт чужой трек.
        // Предел недостижим на практике — 18 446 744 073 709 551 615 записей
        // это сотни петабайт, — но плейлист не должен паниковать в пути ввода
        // пользователя (`AGENTS.md` §7).
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    /// Позиция трека в порядке воспроизведения.
    fn order_position(&self, item_index: usize) -> Option<usize> {
        self.order
            .iter()
            .position(|index| *index as usize == item_index)
    }
}

/// Собрать выделение из набора идентификаторов: пусто — `None`, один — `One`.
fn selection_of(mut ids: Vec<TrackId>) -> Selection {
    ids.sort_unstable();
    ids.dedup();
    match ids.len() {
        0 => Selection::None,
        1 => Selection::One(ids[0]),
        _ => Selection::Many(ids),
    }
}

#[cfg(test)]
mod tests {
    use super::{Playlist, RepeatMode, Selection, TrackId};

    fn playlist(count: usize) -> Playlist {
        let mut playlist = Playlist::new();
        for index in 0..count {
            playlist.push(std::path::Path::new(&format!("/music/track{index}.mp3")));
        }
        playlist
    }

    #[test]
    fn ids_come_from_a_counter() {
        let mut playlist = playlist(3);
        let first = playlist.items()[0].id;
        let second = playlist.items()[1].id;

        playlist.remove(&[first]);

        // Идентификатор выдаёт счётчик, а не длина списка: после удаления
        // новый трек получает следующий по счёту, а не индекс.
        let third = playlist.push(std::path::Path::new("/music/new.mp3"));
        assert_eq!(third, TrackId(3));
        assert_eq!(second, TrackId(1));
    }

    #[test]
    fn removed_track_keeps_its_id_out_of_the_selection() {
        let mut playlist = playlist(3);
        let first = playlist.items()[0].id;
        let third = playlist.items()[2].id;

        // Удаление первого трека разводит идентификаторы и индексы: трек
        // `third` стоит теперь на позиции 1, а его идентификатор — 2.
        playlist.remove(&[first]);
        playlist.select(third);

        // Выделение по `TrackId`: выделен именно трек с идентификатором 2,
        // а не тот, что встал на позицию 1.
        assert_eq!(playlist.selection(), &Selection::One(third));
        assert!(playlist.is_selected(third));

        // Удаление соседа выделение не двигает.
        let second = playlist.items()[0].id;
        playlist.remove(&[second]);
        assert_eq!(playlist.selection(), &Selection::One(third));
    }

    #[test]
    fn visible_shrinks_with_the_list() {
        let mut playlist = playlist(3);
        let first = playlist.items()[0].id;

        playlist.remove(&[first]);

        assert_eq!(playlist.visible().len(), 2);
        assert_eq!(playlist.visible(), &[0, 1]);
    }

    #[test]
    fn current_track_is_dropped_with_the_track() {
        let mut playlist = playlist(2);
        let second = playlist.items()[1].id;
        playlist.set_current(second);

        playlist.remove(&[second]);

        assert_eq!(playlist.current(), None);
        assert_eq!(playlist.current_index(), None);
    }

    #[test]
    fn move_track_puts_the_row_on_the_target_place() {
        let mut playlist = playlist(4);
        playlist.move_track(0, 2);

        let titles: Vec<&str> = playlist
            .items()
            .iter()
            .map(|track| track.title.as_str())
            .collect();
        assert_eq!(titles, ["track1", "track2", "track0", "track3"]);
    }

    #[test]
    fn next_stops_at_the_end_without_repeat() {
        let mut playlist = playlist(2);
        let policy = super::PlaybackPolicy {
            repeat: RepeatMode::Sequential,
            shuffle: false,
        };
        playlist.set_current(playlist.items()[1].id);

        assert_eq!(playlist.next_index(&policy), None);
    }

    #[test]
    fn search_snapshot_holds_every_field() {
        let mut playlist = Playlist::new();
        let id = playlist.push(std::path::Path::new("/music/Sultans of Swing.flac"));
        let track = playlist.track_mut(id).expect("трек добавлен");

        // Слепок собирается при создании трека: поля соединены разделителем,
        // которого не бывает в запросе. Полей четыре — название, исполнитель,
        // альбом и имя файла, — значит разделителей три. Слепок нормализован
        // (D3): регистр приведён к нижнему, диакритика снята.
        assert_eq!(track.search, "sultans of swing\0\0\0sultans of swing");

        track.artist = Some("Ваймар".to_string());
        track.album = Some("Take It Easy".to_string());
        track.rebuild_search();

        assert_eq!(
            track.search,
            "sultans of swing\0ваимар\0take it easy\0sultans of swing"
        );
    }

    #[test]
    fn history_leads_back_in_shuffled_order() {
        let mut playlist = playlist(3);
        let policy = super::PlaybackPolicy {
            repeat: RepeatMode::Sequential,
            shuffle: true,
        };
        let first = playlist.items()[0].id;
        let second = playlist.items()[1].id;
        playlist.set_current(first);
        playlist.set_current(second);

        assert_eq!(playlist.prev_index(&policy), Some(0));
    }

    #[test]
    fn history_is_a_stack_not_a_log() {
        let mut playlist = playlist(3);
        let policy = super::PlaybackPolicy {
            repeat: RepeatMode::Sequential,
            shuffle: true,
        };
        let first = playlist.items()[0].id;
        let second = playlist.items()[1].id;
        let third = playlist.items()[2].id;
        playlist.set_current(first);
        playlist.set_current(second);
        playlist.set_current(third);

        // Первый шаг назад: история отдаёт второй трек.
        assert_eq!(playlist.prev_index(&policy), Some(1));

        // Приложение играет найденный трек — история снимает вершину.
        playlist.set_current(second);

        // Второй шаг назад уходит дальше по истории, а не возвращает третий
        // трек: иначе «назад» шёл бы вперёд.
        assert_eq!(playlist.prev_index(&policy), Some(0));
    }

    #[test]
    fn history_is_bounded() {
        let mut playlist = playlist(super::HISTORY_LIMIT + 10);

        // Переходы по разным трекам: история растёт.
        for index in 0..(super::HISTORY_LIMIT + 10) {
            playlist.set_current(playlist.items()[index].id);
        }

        // История не растёт без границ: как стек отмены, она помнит только
        // последние переходы.
        assert_eq!(playlist.history.len(), super::HISTORY_LIMIT);
    }

    #[test]
    fn order_survives_the_removal_of_a_track() {
        let mut playlist = playlist(3);
        let second = playlist.items()[1].id;

        playlist.remove(&[second]);

        // Порядок воспроизведения — индексы в `items`. После удаления индексы
        // оставшихся сдвинулись, и порядок сдвинулся вместе с ними.
        assert_eq!(playlist.order, vec![0, 1]);
    }

    #[test]
    fn order_survives_moving_a_row() {
        let mut playlist = playlist(3);
        // Перемешанный порядок: играет трек 2, потом трек 0, потом трек 1.
        playlist.order = vec![2, 0, 1];

        playlist.move_track(0, 2);

        // Список переставлен: трек 0 теперь последний. Порядок воспроизведения
        // ведёт к тем же трекам, только индексы у них новые.
        assert_eq!(playlist.order, vec![1, 2, 0]);
    }

    #[test]
    fn the_filter_survives_a_change_of_the_list() {
        let mut playlist = Playlist::new();
        let first = playlist.push(std::path::Path::new("/music/sultans of swing.flac"));
        playlist.push(std::path::Path::new("/music/other.mp3"));

        playlist.set_filter(Some("sultans"));
        assert_eq!(playlist.visible, vec![0]);

        // Список изменился — срез пересчитан по активному фильтру: удалённый
        // трек ушёл из среза, новый подходящий — вошёл.
        playlist.remove(&[first]);
        assert!(playlist.visible.is_empty());

        playlist.push(std::path::Path::new("/music/sultans reprise.mp3"));
        assert_eq!(playlist.visible, vec![1]);
    }

    #[test]
    fn the_order_is_read_from_the_model() {
        let mut playlist = playlist(3);
        playlist.order = vec![2, 0, 1];

        // Порядок виден снаружи крейта: приложение сохраняет его в сессии.
        assert_eq!(playlist.order(), &[2, 0, 1]);
    }

    #[test]
    fn a_restored_order_leads_to_every_track() {
        let mut playlist = playlist(3);

        playlist.set_order(&[2, 0]);

        // Трек, в порядок не попавший, дописан в конец: порядок всегда ведёт
        // к каждому треку списка.
        assert_eq!(playlist.order(), &[2, 0, 1]);
    }

    #[test]
    fn a_broken_order_is_repaired() {
        let mut playlist = playlist(3);

        // Индекс вне списка и повтор: такой порядок модель не принимает.
        playlist.set_order(&[7, 1, 1, 0]);

        assert_eq!(playlist.order(), &[1, 0, 2]);
    }

    #[test]
    fn shuffle_order_is_a_permutation_and_not_the_current_first() {
        let mut playlist = playlist(10);
        playlist.set_current(playlist.items()[0].id);

        playlist.shuffle_order(42);

        let mut order = playlist.order().to_vec();
        order.sort_unstable();
        assert_eq!(order, (0..10).collect::<Vec<u32>>());
        assert_ne!(
            playlist.order()[0],
            0,
            "первый элемент перемешанного порядка — не текущий трек"
        );
    }

    #[test]
    fn a_second_shuffle_gives_a_new_order() {
        let mut playlist = playlist(10);
        playlist.shuffle_order(1);
        let first = playlist.order().to_vec();

        playlist.shuffle_order(2);

        assert_ne!(playlist.order(), first.as_slice());
    }

    #[test]
    fn reset_order_returns_the_list_order() {
        let mut playlist = playlist(3);
        playlist.order = vec![2, 0, 1];

        playlist.reset_order();

        assert_eq!(playlist.order(), &[0, 1, 2]);
    }
}
