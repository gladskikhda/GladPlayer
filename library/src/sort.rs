//! Сортировка плейлиста: порядок по названию, исполнителю, альбому,
//! длительности и пути.
//!
//! Сравнение строк — по нормализованной форме (правило модуля `filter`),
//! равные строки — по пути, чтобы порядок был стабильным. Сортировка меняет
//! истинный порядок `items`, а не только отображение: пользователь ожидает,
//! что «дальше» пойдёт по новому порядку (`docs/05-playlist.md` §9).
//!
//! Модуль владеет и состоянием сортировки ([`Sorter`]): колонки и направление
//! — дело интерфейса, а модель плейлиста о них не знает. Повторный клик по
//! той же колонке меняет направление.

use std::cmp::Ordering;
use std::time::Duration;

use crate::filter::normalize;
use crate::playlist::{Playlist, Track};

/// Колонка сортировки.
///
/// Набор колонок — как в шапке списка (`docs/05-playlist.md` §9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortKey {
    /// Название трека.
    Title,
    /// Исполнитель.
    Artist,
    /// Альбом.
    Album,
    /// Длительность.
    Duration,
    /// Путь к файлу.
    Path,
}

/// Направление сортировки.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SortDir {
    /// По возрастанию: от меньшего к большему.
    #[default]
    Asc,
    /// По убыванию: от большего к меньшему.
    Desc,
}

/// Состояние сортировки: текущая колонка и направление.
///
/// Состояние живёт в модуле `sort`, а не в `Playlist`: модель знает треки, а
/// колонки и направление — дело интерфейса. Повторный клик по той же колонке
/// меняет направление, клик по другой — начинает сортировку по возрастанию.
///
/// Колонка хранится как «нет сортировки» (`None`), пока список не отсортирован:
/// иначе первый клик по колонке «название» выглядел бы как повторный и
/// переворачивал бы направление вместо того, чтобы его задать.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sorter {
    /// Колонка активной сортировки: `None` — сортировки ещё не было.
    key: Option<SortKey>,
    /// Направление активной сортировки.
    dir: SortDir,
}

impl Sorter {
    /// Новое состояние: сортировки ещё нет, направление — по возрастанию.
    pub fn new() -> Self {
        Self::default()
    }

    /// Колонка активной сортировки: `None` — список ещё не отсортирован.
    pub fn key(&self) -> Option<SortKey> {
        self.key
    }

    /// Направление активной сортировки.
    pub fn dir(&self) -> SortDir {
        self.dir
    }

    /// Клик по колонке: обновить состояние и вернуть новое направление.
    ///
    /// Та же колонка — направление переворачивается; другая колонка —
    /// направление по возрастанию.
    fn toggle(&mut self, key: SortKey) -> SortDir {
        if self.key == Some(key) {
            self.dir = match self.dir {
                SortDir::Asc => SortDir::Desc,
                SortDir::Desc => SortDir::Asc,
            };
        } else {
            self.key = Some(key);
            self.dir = SortDir::Asc;
        }
        self.dir
    }

    /// Клик по колонке: обновить состояние и отсортировать плейлист.
    ///
    /// Возвращает новое направление — по нему интерфейс рисует шеврон у
    /// подписи колонки.
    pub fn apply(&mut self, playlist: &mut Playlist, key: SortKey) -> SortDir {
        let dir = self.toggle(key);
        playlist.sort(key, dir);
        dir
    }
}

impl Playlist {
    /// Отсортировать список по колонке в заданном направлении.
    ///
    /// Сортируется весь список, а не только видимый срез: при активном
    /// фильтре срез пересчитывается по новому порядку
    /// (`docs/05-playlist.md` §9). Порядок воспроизведения переводится на
    /// новые индексы — иначе перемешивание (задача 6) потерялось бы.
    ///
    /// Выделение, играющий трек и история переживают сортировку сами: они
    /// хранят `TrackId`, а не индексы.
    pub fn sort(&mut self, key: SortKey, dir: SortDir) {
        let count = self.items.len();
        if count < 2 {
            self.recompute_visible();
            return;
        }
        // Ключ и путь считаются один раз на трек: сравнение по нормализованной
        // форме внутри сортировки стоило бы слишком дорого.
        let mut rows: Vec<Row> = std::mem::take(&mut self.items)
            .into_iter()
            .enumerate()
            .map(|(index, track)| Row::new(index, track, key))
            .collect();
        rows.sort_by(|left, right| left.compare(right, dir));
        // Старый индекс → новый: по этой таблице переводится порядок
        // воспроизведения.
        let mut new_index = vec![0u32; count];
        for (position, row) in rows.iter().enumerate() {
            new_index[row.index] = position as u32;
        }
        self.items = rows.into_iter().map(|row| row.track).collect();
        // Треки поменялись местами — указатель «идентификатор → позиция»
        // пересобирается, иначе поиск по идентификатору вёл бы в старые
        // позиции.
        self.reindex();
        // Порядок воспроизведения ведёт к тем же трекам, только индексы у них
        // новые. Индекс вне `items` не бывает: порядок ведёт модель.
        let order: Vec<u32> = self
            .order
            .iter()
            .filter_map(|index| new_index.get(*index as usize).copied())
            .collect();
        self.order = order;
        self.recompute_visible();
    }
}

/// Строка сортировки: ключ трека, путь, старый индекс и сам трек.
struct Row {
    /// Значение ключа в нормализованной форме.
    value: SortValue,
    /// Нормализованный путь: по нему выстраиваются равные по ключу треки.
    path: String,
    /// Старый индекс трека в `items`.
    index: usize,
    /// Трек: переезжает вместе со строкой сортировки.
    track: Track,
}

impl Row {
    /// Строка сортировки для трека.
    fn new(index: usize, track: Track, key: SortKey) -> Self {
        let path = normalize(&track.path.to_string_lossy());
        let value = SortValue::of(&track, key, &path);
        Self {
            value,
            path,
            index,
            track,
        }
    }

    /// Сравнить две строки: сначала по ключу, потом по пути.
    ///
    /// Направление обращает сравнение целиком, включая разбивку по пути:
    /// «обратный порядок» — это полное обращение порядка, а не только смены
    /// знака у сравнения по колонке (`docs/05-playlist.md` §9). Иначе треки с
    /// одинаковым названием шли бы по пути одинаково в обоих направлениях, и
    /// переворот списка был бы неполным.
    fn compare(&self, other: &Self, dir: SortDir) -> Ordering {
        let by_key = self.value.compare(&other.value);
        let ordering = if by_key == Ordering::Equal {
            self.path
                .cmp(&other.path)
                .then(self.index.cmp(&other.index))
        } else {
            by_key
        };
        match dir {
            SortDir::Asc => ordering,
            SortDir::Desc => ordering.reverse(),
        }
    }
}

/// Значение ключа сортировки.
enum SortValue {
    /// Строка в нормализованной форме.
    Text(String),
    /// Длительность трека: `None` — длительность неизвестна.
    Duration(Option<Duration>),
}

impl SortValue {
    /// Значение ключа для трека.
    ///
    /// Отсутствующие исполнитель и альбом считаются пустой строкой: неизвестное
    /// поле встаёт в начало при сортировке по возрастанию. Неизвестная
    /// длительность — тоже: она короче любой известной.
    fn of(track: &Track, key: SortKey, path: &str) -> Self {
        match key {
            SortKey::Title => Self::Text(normalize(&track.title)),
            SortKey::Artist => Self::Text(normalize(track.artist.as_deref().unwrap_or_default())),
            SortKey::Album => Self::Text(normalize(track.album.as_deref().unwrap_or_default())),
            SortKey::Duration => Self::Duration(track.duration),
            SortKey::Path => Self::Text(path.to_owned()),
        }
    }

    /// Сравнить два значения одного ключа.
    fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Text(left), Self::Text(right)) => left.cmp(right),
            (Self::Duration(left), Self::Duration(right)) => left.cmp(right),
            // Ключ у всех треков один, разные варианты не сравниваются.
            _ => Ordering::Equal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SortDir, SortKey, Sorter};

    /// Клик по колонке: первым задаёт направление, повторным — переворачивает.
    ///
    /// Проверяется приватный [`Sorter::toggle`]: интегральный тест видит
    /// только [`Sorter::apply`], а контракт переключения — здесь.
    #[test]
    fn the_click_switches_the_direction() {
        let mut sorter = Sorter::new();

        // До первого клика сортировки нет: колонка не выбрана, и первый клик
        // по «названию» задаёт направление, а не переворачивает его.
        assert_eq!(sorter.key(), None);
        assert_eq!(sorter.toggle(SortKey::Title), SortDir::Asc);
        assert_eq!(sorter.key(), Some(SortKey::Title));

        // Повторный клик по той же колонке — обратный порядок.
        assert_eq!(sorter.toggle(SortKey::Title), SortDir::Desc);
        assert_eq!(sorter.toggle(SortKey::Title), SortDir::Asc);

        // Другая колонка — снова по возрастанию.
        assert_eq!(sorter.toggle(SortKey::Album), SortDir::Asc);
        assert_eq!(sorter.key(), Some(SortKey::Album));
    }
}
