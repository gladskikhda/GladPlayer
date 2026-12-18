//! Состояние между запусками: `session.json` (docs/06-persistence.md, §4).
//!
//! Файл пишется целиком и часто, поэтому комментарии в нём не нужны, а
//! формат — JSON. Запись атомарная: `<file>.tmp` → `fsync` → `rename` (§5).
//!
//! Ограничения файла: не больше 100 000 элементов и не больше 32 МБ. Файл
//! больше 32 МБ не читается — он считается повреждённым, откладывается в
//! `session.json.bak`, а вызывающий продолжает с пустым состоянием: битая
//! сессия не должна мешать запуску приложения.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::StoreError;

/// Версия схемы `session.json`.
pub const SESSION_SCHEMA_VERSION: u32 = 2;

/// Максимальный размер файла сессии: больше — файл повреждён.
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// Максимальное число элементов плейлиста в файле.
pub const MAX_ITEMS: usize = 100_000;

/// Число полос эквалайзера в файле (`docs/06-persistence.md`, §4).
const EQ_BAND_COUNT: usize = 10;

/// Десять полос по умолчанию: плоская кривая.
fn flat_bands() -> Vec<f32> {
    vec![0.0; EQ_BAND_COUNT]
}

/// Состояние эквалайзера в файле сессии (`docs/06-persistence.md`, §4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqSession {
    /// Включён ли эквалайзер.
    pub enabled: bool,
    /// Preamp, дБ.
    pub preamp: f32,
    /// Усиление полос, дБ.
    #[serde(default = "flat_bands")]
    pub bands: Vec<f32>,
    /// Название пресета, если выбран; пусто — пресетов ещё нет (M3-3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}

impl Default for EqSession {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp: 0.0,
            bands: flat_bands(),
            preset: None,
        }
    }
}

/// Состояние между запусками: плейлист, порядок, позиция и эквалайзер.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// Версия схемы файла.
    pub schema_version: u32,
    /// Плейлист: треки, порядок воспроизведения, текущий трек и позиция.
    pub playlist: PlaylistSession,
    /// Эквалайзер: включение, preamp и полосы.
    #[serde(default)]
    pub eq: EqSession,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            schema_version: SESSION_SCHEMA_VERSION,
            playlist: PlaylistSession::default(),
            eq: EqSession::default(),
        }
    }
}

/// Плейлист в файле сессии.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistSession {
    /// Индекс играющего трека в `items`.
    pub current: Option<u32>,
    /// Позиция воспроизведения, мс.
    pub position_ms: u64,
    /// Порядок воспроизведения: индексы в `items`.
    pub order: Vec<u32>,
    /// Треки плейлиста.
    pub items: Vec<SessionItem>,
}

/// Трек в файле сессии.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionItem {
    /// Путь к файлу трека.
    pub path: PathBuf,
    /// Название трека.
    pub title: String,
    /// Длительность трека, мс; 0 — длительность неизвестна.
    pub duration_ms: u64,
}

/// Прочитать состояние сессии.
///
/// Отсутствующий файл — пустое состояние: приложение начинает с нуля.
/// Битый файл (в том числе слишком большой) откладывается в
/// `session.json.bak`, а вызывающий получает ошибку и решает сам, что
/// делать: приложение обязано запуститься (`docs/08-quality.md`, §5).
pub fn load_session(path: &Path) -> Result<Session, StoreError> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Файла нет — это не ошибка: состояния ещё не было.
            return Ok(Session::default());
        }
        Err(error) => {
            return Err(StoreError::Read {
                path: path.to_path_buf(),
                message: error.to_string(),
            });
        }
    };
    if metadata.len() > MAX_FILE_BYTES {
        // Файл больше 32 МБ: читать его нельзя — состояние повреждено.
        backup(path);
        return Err(StoreError::Parse {
            path: path.to_path_buf(),
            message: format!("файл больше {MAX_FILE_BYTES} байт — состояние повреждено"),
        });
    }
    let text = std::fs::read_to_string(path).map_err(|error| StoreError::Read {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    let session: Session = match serde_json::from_str(&text) {
        Ok(session) => session,
        Err(error) => {
            backup(path);
            return Err(StoreError::Parse {
                path: path.to_path_buf(),
                message: error.to_string(),
            });
        }
    };
    Ok(Session {
        schema_version: session.schema_version,
        playlist: limited(session.playlist),
        eq: limited_eq(&session.eq),
    })
}

/// Записать состояние сессии атомарно.
///
/// Файл больше 100 000 элементов не пишется: лишние элементы отбрасываются
/// (docs/06-persistence.md, §4). Запись идёт через временный файл в том же
/// каталоге: `fsync` → `rename`, поэтому читатель видит либо прежний файл,
/// либо новый — целого файла посреди записи не бывает.
pub fn save_session(path: &Path, session: &Session) -> Result<(), StoreError> {
    let count = session.playlist.items.len().min(MAX_ITEMS);
    let order = limited_order(&session.playlist.order, count);
    let current = session
        .playlist
        .current
        .filter(|index| (*index as usize) < count);
    let eq = limited_eq(&session.eq);
    let file = SessionFile {
        schema_version: SESSION_SCHEMA_VERSION,
        playlist: PlaylistFile {
            current,
            position_ms: session.playlist.position_ms,
            order: &order,
            items: &session.playlist.items[..count],
        },
        eq: &eq,
    };
    let bytes = serde_json::to_vec(&file).map_err(|error| StoreError::Write {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| StoreError::Write {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
    }

    let temporary = path.with_extension("json.tmp");
    {
        let mut file = std::fs::File::create(&temporary).map_err(|error| StoreError::Write {
            path: temporary.clone(),
            message: error.to_string(),
        })?;
        file.write_all(&bytes).map_err(|error| StoreError::Write {
            path: temporary.clone(),
            message: error.to_string(),
        })?;
        file.sync_all().map_err(|error| StoreError::Write {
            path: temporary.clone(),
            message: error.to_string(),
        })?;
    }
    std::fs::rename(&temporary, path).map_err(|error| StoreError::Write {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

/// Отложить повреждённый файл: `session.json` → `session.json.bak`.
///
/// Ошибка переименования не должна ронять чтение: файл просто останется на
/// месте и будет битым в следующий раз.
fn backup(path: &Path) {
    let _ = std::fs::rename(path, path.with_extension("json.bak"));
}

/// Ограничить плейлист файла: не больше 100 000 элементов.
fn limited(playlist: PlaylistSession) -> PlaylistSession {
    let mut items = playlist.items;
    items.truncate(MAX_ITEMS);
    let count = items.len();
    let order = limited_order(&playlist.order, count);
    let current = playlist.current.filter(|index| (*index as usize) < count);
    PlaylistSession {
        current,
        position_ms: playlist.position_ms,
        order,
        items,
    }
}

/// Эквалайзер ровно с десятью полосами: лишние отбрасываются,
/// недостающие дополняются нулём.
fn limited_eq(eq: &EqSession) -> EqSession {
    let mut bands = Vec::with_capacity(EQ_BAND_COUNT);
    for index in 0..EQ_BAND_COUNT {
        bands.push(eq.bands.get(index).copied().unwrap_or(0.0));
    }
    EqSession {
        enabled: eq.enabled,
        preamp: eq.preamp,
        bands,
        preset: eq.preset.clone(),
    }
}

/// Порядок без индексов вне списка и без повторов.
///
/// Индексы вне списка ведут в никуда: такой порядок модель не примет. Треки,
/// в порядок не попавшие, дописываются в конец — но это уже забота
/// получателя (`Playlist::set_order`).
fn limited_order(order: &[u32], count: usize) -> Vec<u32> {
    let mut seen = vec![false; count];
    let mut result: Vec<u32> = Vec::with_capacity(count);
    for index in order {
        let index = *index as usize;
        if index < count && !seen[index] {
            seen[index] = true;
            result.push(index as u32);
        }
    }
    result
}

/// Файл сессии для записи: как [`Session`], но элементы — срез.
///
/// Копировать список треков ради записи незачем: снимок и так собран в
/// памяти, а лишняя копия стоила бы десятков мегабайт на длинном плейлисте.
#[derive(Serialize)]
struct SessionFile<'a> {
    /// Версия схемы файла.
    schema_version: u32,
    /// Плейлист: треки, порядок, текущий трек и позиция.
    playlist: PlaylistFile<'a>,
    /// Эквалайзер: включение, preamp и полосы.
    eq: &'a EqSession,
}

/// Плейлист файла сессии для записи.
#[derive(Serialize)]
struct PlaylistFile<'a> {
    /// Индекс играющего трека в `items`.
    current: Option<u32>,
    /// Позиция воспроизведения, мс.
    position_ms: u64,
    /// Порядок воспроизведения: индексы в `items`.
    order: &'a [u32],
    /// Треки плейлиста.
    items: &'a [SessionItem],
}
