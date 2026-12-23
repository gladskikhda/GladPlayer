//! Чтение и запись плейлистов M3U/M3U8.
//!
//! Формат — `docs/05-playlist.md` §7 и спека вехи M2
//! (`docs/superpowers/specs/2026-12-09-m2-playlist-design.md` §8): заголовок
//! `#EXTM3U`, строка `#EXTINF:<сек>,<title>` и путь к треку. Относительные
//! пути считаются от каталога плейлиста.
//!
//! Три отличия от «обычного» M3U:
//!
//! - вложенный плейлист (`.m3u`/`.m3u8`) разворачивается на один уровень
//!   (`docs/05-playlist.md` §2): его записи попадают в список, а сам файл
//!   треком не считается;
//! - некорректные строки пропускаются, а файл битым не считается;
//! - предупреждение о пропущенных строках печатает приложение: крейт
//!   `library` логов не ведёт (в нём нет `tracing` — спека D8), поэтому
//!   пропущенные строки возвращаются в [`ReadReport::broken`].
//!
//! Чтение вызывается из io-пула, а не из UI-потока (INV-4): плейлист может
//! лежать на сетевом диске. Запись — только по явному действию экспорта
//! (INV-11).

use std::borrow::Cow;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::time::Duration;

use crate::import::MAX_FILES;

/// Максимальный размер одного файла M3U/M3U8 (16 МБ).
const MAX_M3U_BYTES: u64 = 16 * 1024 * 1024;

/// Запись плейлиста M3U.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct M3uEntry {
    /// Путь к файлу трека.
    pub path: PathBuf,
    /// Отображаемое название трека — как в `#EXTINF`.
    ///
    /// Формат `artist - title` собирает [`display_title`]: у записи нет
    /// отдельного поля «исполнитель», и модуль название не складывает.
    pub title: Option<String>,
    /// Длительность трека, если она известна.
    pub duration: Option<Duration>,
}

/// Некорректная строка плейлиста: разобрать не удалось, запись пропущена.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenLine {
    /// Файл плейлиста, в котором нашли строку.
    pub file: PathBuf,
    /// Номер строки в файле (с единицы).
    pub line: usize,
}

/// Отчёт о чтении плейлиста.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadReport {
    /// Прочитанные записи — в порядке строк файла.
    pub entries: Vec<M3uEntry>,
    /// Строки, которые не удалось разобрать.
    ///
    /// По ним приложение печатает лог `warn`: крейт `library` логов не ведёт
    /// (в нём нет `tracing` — спека D8). Файл при этом битым не считается.
    pub broken: Vec<BrokenLine>,
}

/// Расширения файлов, которые при чтении разворачиваются как вложенный
/// плейлист.
const PLAYLIST_EXTENSIONS: [&str; 2] = ["m3u", "m3u8"];

/// Префикс строки `#EXTINF:`.
const EXTINF_PREFIX: &str = "#EXTINF:";

/// Прочитать плейлист: записи без сведений о пропущенных строках.
///
/// Вложенные плейлисты разворачиваются на один уровень. Ошибка чтения
/// файла — ошибка ввода-вывода: сам плейлист битым считается только за
/// содержимое.
pub fn read(path: &Path) -> io::Result<Vec<M3uEntry>> {
    Ok(read_report(path)?.entries)
}

/// Прочитать плейлист вместе с отчётом о пропущенных строках.
///
/// Приложение печатает по [`ReadReport::broken`] лог `warn` — в крейте
/// `library` логов нет.
pub fn read_report(path: &Path) -> io::Result<ReadReport> {
    let bytes = read_file_limited(path, MAX_M3U_BYTES)?;
    let text = decode_text(&bytes);
    let base = base_dir(path);
    let mut report = ReadReport::default();
    let mut seen_nested = HashSet::new();
    seen_nested.insert(canonical_or_raw(path));
    parse_playlist(&text, path, &base, 0, &mut seen_nested, &mut report);
    Ok(report)
}

/// Прочитать обычный файл с ограничением размера `max_bytes`.
fn read_file_limited(path: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "плейлист не является обычным файлом",
        ));
    }
    if metadata.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("файл плейлиста больше {max_bytes} байт"),
        ));
    }
    let mut bytes = Vec::with_capacity(metadata.len().min(max_bytes) as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("файл плейлиста больше {max_bytes} байт"),
        ));
    }
    Ok(bytes)
}

/// Канонический путь файла (если доступен) — для защиты от повторного
/// разворачивания одного и того же вложенного плейлиста.
fn canonical_or_raw(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Записать плейлист: UTF-8 без BOM, `#EXTM3U`, `#EXTINF` и путь.
///
/// Путь записи относителен к каталогу плейлиста, если так его можно
/// записать; иначе — абсолютный. Разделитель в файле — `/`: формат
/// переносим между системами, а обратный слэш на Unix не разделитель.
pub fn write(path: &Path, entries: &[M3uEntry]) -> io::Result<()> {
    let base = base_dir(path);
    let mut text = String::from("#EXTM3U\n");
    for entry in entries {
        if let Some(directive) = extinf_directive(entry) {
            text.push_str(&directive);
            text.push('\n');
        }
        text.push_str(&playlist_path(&base, &entry.path));
        text.push('\n');
    }
    fs::write(path, text.as_bytes())
}

/// Отображаемое название трека для `#EXTINF`: `artist - title`.
///
/// Название без исполнителя остаётся названием; без названия остаётся
/// исполнитель. Пустые строки не складываются: `artist - ` с дырой в конце
/// читается хуже, чем просто исполнитель.
pub fn display_title(artist: Option<&str>, title: Option<&str>) -> Option<String> {
    let artist = artist.map(str::trim).filter(|value| !value.is_empty());
    let title = title.map(str::trim).filter(|value| !value.is_empty());
    match (artist, title) {
        (Some(artist), Some(title)) => Some(format!("{artist} - {title}")),
        (Some(artist), None) => Some(artist.to_owned()),
        (None, Some(title)) => Some(title.to_owned()),
        (None, None) => None,
    }
}

/// Разобрать содержимое плейлиста.
///
/// `depth` — глубина разворачивания вложенных плейлистов: на верхнем уровне
/// (`0`) вложенный плейлист разворачивается, глубже — нет.
fn parse_playlist(
    text: &str,
    file: &Path,
    base: &Path,
    depth: u32,
    seen_nested: &mut HashSet<PathBuf>,
    report: &mut ReadReport,
) {
    let mut duration: Option<Duration> = None;
    let mut title: Option<String> = None;

    for (index, raw) in text.lines().enumerate() {
        if report.entries.len() >= MAX_FILES {
            break;
        }
        let number = index + 1;
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            if line.eq_ignore_ascii_case("#EXTM3U") {
                continue;
            }
            if let Some(rest) = extinf_rest(line) {
                match parse_extinf(rest) {
                    Ok((parsed_duration, parsed_title)) => {
                        duration = parsed_duration;
                        title = parsed_title;
                    }
                    Err(()) => {
                        report.broken.push(BrokenLine {
                            file: file.to_path_buf(),
                            line: number,
                        });
                        duration = None;
                        title = None;
                    }
                }
            }
            continue;
        }
        let Some(resolved) = resolve_path(line, base) else {
            report.broken.push(BrokenLine {
                file: file.to_path_buf(),
                line: number,
            });
            duration = None;
            title = None;
            continue;
        };
        if depth == 0 && is_playlist_path(&resolved) {
            let key = canonical_or_raw(&resolved);
            if !seen_nested.insert(key) {
                // Повторная ссылка или ссылка на самого себя: не разворачиваем
                // повторно, чтобы исключить лавинообразный рост памяти.
                duration = None;
                title = None;
                continue;
            }
            if let Some(nested) = read_nested(&resolved, seen_nested, report.entries.len()) {
                let remaining = MAX_FILES.saturating_sub(report.entries.len());
                report
                    .entries
                    .extend(nested.entries.into_iter().take(remaining));
                report.broken.extend(nested.broken);
                duration = None;
                title = None;
                continue;
            }
        }
        report.entries.push(M3uEntry {
            path: resolved,
            title: title.take(),
            duration: duration.take(),
        });
    }
}

/// Прочитать вложенный плейлист: `None`, если это не текстовый плейлист.
///
/// Файл, который не читается или не текст, треком не разворачивается: он
/// остаётся обычной записью, и приложение пометит его как отсутствующий.
fn read_nested(
    path: &Path,
    seen_nested: &mut HashSet<PathBuf>,
    already: usize,
) -> Option<ReadReport> {
    if already >= MAX_FILES {
        return Some(ReadReport::default());
    }
    let bytes = read_file_limited(path, MAX_M3U_BYTES).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let base = base_dir(path);
    let mut report = ReadReport::default();
    parse_playlist(text, path, &base, 1, seen_nested, &mut report);
    Some(report)
}

/// Текст плейлиста: UTF-8, BOM отбрасывается.
///
/// Невалидные байты заменяются на `U+FFFD`: из-за них файл битым не
/// считается — читается всё, что прочитать можно.
fn decode_text(bytes: &[u8]) -> Cow<'_, str> {
    let text = String::from_utf8_lossy(bytes);
    match text.strip_prefix('\u{feff}') {
        Some(stripped) => Cow::Owned(stripped.to_owned()),
        None => text,
    }
}

/// Хвост строки `#EXTINF:` — часть после двоеточия.
fn extinf_rest(line: &str) -> Option<&str> {
    let head = line.get(..EXTINF_PREFIX.len())?;
    head.eq_ignore_ascii_case(EXTINF_PREFIX)
        .then_some(&line[EXTINF_PREFIX.len()..])
}

/// Разобрать `#EXTINF:<сек>,<title>`: длительность и название.
///
/// Отрицательная длительность — это «неизвестно» (`-1` так пишут многие
/// плееры), а не ошибка. Поддерживаются дробные секунды и расширенные атрибуты
/// после длительности (например, `#EXTINF:183.5 tvg-id="...",Title`). Ошибка —
/// только нечисловая длительность.
fn parse_extinf(rest: &str) -> Result<(Option<Duration>, Option<String>), ()> {
    let (head, title) = match rest.split_once(',') {
        Some((head, title)) => (head.trim(), Some(title.trim())),
        None => (rest.trim(), None),
    };
    let seconds = head.split_whitespace().next().unwrap_or("");
    let duration = if seconds.is_empty() {
        None
    } else if let Some(abs) = seconds.strip_prefix('-') {
        let parsed: f64 = abs.parse().map_err(|_| ())?;
        if !parsed.is_finite() {
            return Err(());
        }
        None
    } else if let Ok(whole) = seconds.parse::<u64>() {
        Some(Duration::from_secs(whole))
    } else {
        let parsed: f64 = seconds.parse().map_err(|_| ())?;
        if !parsed.is_finite() || parsed < 0.0 || parsed > Duration::MAX.as_secs_f64() {
            return Err(());
        }
        Some(Duration::from_secs_f64(parsed))
    };
    Ok((
        duration,
        title.filter(|value| !value.is_empty()).map(str::to_string),
    ))
}

/// Путь строки плейлиста: относительный — от каталога плейлиста.
///
/// `None` — строка битая: в пути есть управляющие символы, и такой путь
/// нельзя ни сохранить, ни открыть.
fn resolve_path(line: &str, base: &Path) -> Option<PathBuf> {
    if line.chars().any(char::is_control) {
        return None;
    }
    let path = Path::new(line);
    Some(if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    })
}

/// Плейлист ли это: расширение `.m3u` или `.m3u8`.
fn is_playlist_path(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| {
            let lower = value.to_ascii_lowercase();
            PLAYLIST_EXTENSIONS.contains(&lower.as_str())
        })
}

/// Каталог плейлиста: относительные пути считаются от него.
fn base_dir(path: &Path) -> PathBuf {
    path.parent().map_or_else(PathBuf::new, Path::to_path_buf)
}

/// Строка `#EXTINF:` для записи: длительность и название.
///
/// Длительность неизвестна — `-1` (так пишут многие плееры); названия нет —
/// строка без запятой. Переводы строк в названии заменяются на пробел, чтобы
/// строка не разваливалась на две записи при обратном чтении.
fn extinf_directive(entry: &M3uEntry) -> Option<String> {
    let (duration, title) = (entry.duration, entry.title.as_deref());
    if duration.is_none() && title.is_none() {
        return None;
    }
    let seconds = duration.map_or(-1, |value| {
        i64::try_from(value.as_secs()).unwrap_or(i64::MAX)
    });
    let mut directive = format!("#EXTINF:{seconds}");
    if let Some(title) = title {
        let sanitized: String = title
            .chars()
            .map(|ch| if ch == '\r' || ch == '\n' { ' ' } else { ch })
            .collect();
        directive.push(',');
        directive.push_str(&sanitized);
    }
    Some(directive)
}

/// Путь записи в файле: относительный к каталогу плейлиста, если возможно.
///
/// Относительный путь записи считается заданным от каталога плейлиста — так
/// его и прочитает [`read`]. Если относительный путь начинается с `#`, к нему
/// добавляется `./`, чтобы при чтении строка не считалась комментарием.
fn playlist_path(base: &Path, path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    let relative = match absolute.strip_prefix(base) {
        Ok(stripped) => stripped.to_path_buf(),
        Err(_) => absolute,
    };
    let formatted = relative.to_string_lossy().replace(MAIN_SEPARATOR, "/");
    if formatted.starts_with('#') {
        format!("./{formatted}")
    } else {
        formatted
    }
}
