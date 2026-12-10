//! Импорт файлов: обход каталогов и добавление треков в плейлист.
//!
//! Правила обхода — `docs/05-playlist.md` §2 и решения спеки
//! `docs/superpowers/specs/2026-12-09-m2-playlist-design.md` §4.1:
//! глубина рекурсии ≤ 32, символические ссылки не разворачиваются,
//! пропускаются каталоги `.`, `node_modules`, `.git` и скрытые, лимит
//! 200 000 файлов на импорт. Теги при импорте не читаются — их читает
//! пул `pool` (D4).
//!
//! Обход синхронный, но вызывается из io-пула, а не из UI-потока
//! (INV-4): UI-поток не ждёт диск.

use std::cmp::Ordering;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

use crate::playlist::{Playlist, TrackId};

/// Признак отмены обхода.
///
/// Обход каталога длинный, а пользователь может его отменить: без этого
/// кнопка «Отмена» только выбрасывала бы результат, а дерево каталогов
/// читалось бы до конца. Флаг проверяется на каждом каталоге, поэтому обход
/// останавливается сразу.
///
/// Токен клонируется: копия уходит в io-пул, а отмена приходит из UI-потока.
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    /// Флаг отмены: `true` — обход пора остановить.
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    /// Новый токен: обход не отменён.
    pub fn new() -> Self {
        Self::default()
    }

    /// Отменить обход.
    pub fn cancel(&self) {
        self.flag.store(true, AtomicOrdering::SeqCst);
    }

    /// Отменён ли обход.
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(AtomicOrdering::SeqCst)
    }
}

/// Максимальная глубина обхода: каталог этой глубины — последний, чьи
/// файлы ещё попадают в список (`docs/05-playlist.md` §2).
pub const MAX_DEPTH: usize = 32;

/// Максимум файлов на один импорт: дальше — обрезка и предупреждение
/// (`docs/05-playlist.md` §2).
pub const MAX_FILES: usize = 200_000;

/// Расширения, которые умеет декодер (`audio/src/decode/mod.rs`).
pub const SUPPORTED_EXTENSIONS: &[&str] =
    &["mp3", "flac", "ogg", "oga", "opus", "wav", "aac", "m4a"];

/// Правила обхода: глубина и лимит файлов.
///
/// Значения по умолчанию — из `docs/05-playlist.md` §2. Правила задаются
/// своими: тестам нужен маленький лимит, иначе фикстура на 200 000
/// файлов не собирается за разумное время.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanRules {
    /// Максимальная глубина обхода: корень — глубина 1, каталог глубины
    /// `max_depth` — последний, чьи файлы ещё попадают в список.
    pub max_depth: usize,
    /// Максимум файлов на один импорт: дальше — обрезка.
    pub max_files: usize,
}

impl Default for ScanRules {
    fn default() -> Self {
        Self {
            max_depth: MAX_DEPTH,
            max_files: MAX_FILES,
        }
    }
}

/// Результат обхода каталога.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    /// Найденные файлы в порядке обхода. Порядок системный, не
    /// отсортированный: сортировка — дело модуля `sort`.
    pub paths: Vec<PathBuf>,
    /// Обход обрезан по лимиту файлов: приложение предупреждает об этом
    /// пользователя.
    pub truncated: bool,
    /// Записи, которые не удалось прочитать: каталоги без прав доступа и
    /// битые ссылки.
    pub unreadable: usize,
}

/// Результат импорта каталога в плейлист.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Import {
    /// Идентификаторы добавленных треков — в порядке списка.
    pub ids: Vec<TrackId>,
    /// Обход обрезан по лимиту файлов.
    ///
    /// Предупреждение печатает приложение: крейт `library` логов не ведёт
    /// (в нём нет `tracing` — спека D8), поэтому признак обрезки приходит
    /// в поле, а не в лог.
    pub truncated: bool,
}

/// Запись каталога: имя, путь и признак «это каталог».
///
/// Содержимое каталога читает диалог выбора файлов: один уровень, без
/// вложенных каталогов (решение D4 спеки вехи,
/// `docs/superpowers/specs/2026-12-09-m2-playlist-design.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    /// Имя записи — без пути.
    pub name: String,
    /// Полный путь к записи.
    pub path: PathBuf,
    /// Каталог ли это.
    pub is_dir: bool,
}

/// Прочитать содержимое каталога на один уровень.
///
/// Возвращает файлы и каталоги верхнего уровня: вложенные каталоги не
/// разворачиваются — обход папки целиком остаётся отдельной операцией
/// [`scan_dir`].
///
/// Порядок предсказуемый: сначала каталоги, потом файлы, внутри группы — по
/// имени, регистронезависимо. Системный порядок не значит: список в диалоге
/// должен быть одинаковым от запуска к запуску.
///
/// Файлы пользователя только читаются (INV-11): ничего не пишется и не
/// удаляется. Чтение идёт в io-пуле, а не в UI-потоке (INV-4).
pub fn list_dir(dir: &Path) -> io::Result<Vec<DirEntry>> {
    let entries = fs::read_dir(dir)?;
    let mut listed = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            // Запись не прочиталась: пропускаем её, каталог в целом не падает.
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let is_dir = entry_is_dir(&entry, &path);
        listed.push(DirEntry { name, path, is_dir });
    }
    listed.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| compare_names(&left.name, &right.name))
    });
    Ok(listed)
}

/// Каталог ли запись.
///
/// `file_type` не следует за ссылкой, поэтому ссылка на каталог видна
/// отдельной проверкой: `path.is_dir()` смотрит на цель ссылки. Ссылка на
/// файл остаётся файлом, битая ссылка — файлом же.
fn entry_is_dir(entry: &fs::DirEntry, path: &Path) -> bool {
    match entry.file_type() {
        Ok(file_type) if file_type.is_dir() => true,
        Ok(file_type) if file_type.is_symlink() => path.is_dir(),
        Ok(_) => false,
        Err(_) => false,
    }
}

/// Сравнение имён без учёта регистра; равные по регистру — по байтам.
fn compare_names(left: &str, right: &str) -> Ordering {
    left.to_lowercase()
        .cmp(&right.to_lowercase())
        .then_with(|| left.cmp(right))
}

/// Поддерживается ли файл расширением.
///
/// Сравнение регистронезависимое: `Track.MP3` — тот же трек, что
/// `track.mp3`.
pub fn is_supported(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    SUPPORTED_EXTENSIONS
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
}

/// Обойти каталог и собрать пути к аудиофайлам.
///
/// Правила обхода — `docs/05-playlist.md` §2:
///
/// - глубина рекурсии ≤ [`MAX_DEPTH`];
/// - символические ссылки не разворачиваются: каталог-ссылка не
///   обходится (за ссылкой может стоять родительский каталог, и обход
///   ушёл бы в цикл), файл-ссылка добавляется как файл;
/// - пропускаются каталоги `.`, `node_modules`, `.git` и скрытые (имя
///   начинается с точки);
/// - лимит [`MAX_FILES`] файлов на импорт: дальше — обрезка.
///
/// Файлы пользователя только читаются: обход ничего не пишет и не
/// удаляет (INV-11).
pub fn scan_dir(dir: &Path) -> io::Result<Scan> {
    scan_dir_with(dir, ScanRules::default())
}

/// Обойти каталог по заданным правилам.
///
/// Отдельная функция — ради малого лимита в тестах: обход на 200 000
/// файлов не проверить на фикстуре за разумное время.
pub fn scan_dir_with(dir: &Path, rules: ScanRules) -> io::Result<Scan> {
    scan_dir_with_cancel(dir, rules, &CancelToken::new())
}

/// Обойти каталог по правилам, с возможностью отмены.
///
/// Обход останавливается, как только токен отменён: найденное до отмены
/// возвращается, остальное не читается.
pub fn scan_dir_with_cancel(
    dir: &Path,
    rules: ScanRules,
    cancel: &CancelToken,
) -> io::Result<Scan> {
    // `symlink_metadata` не следует за ссылкой — в отличие от `metadata`.
    let metadata = fs::symlink_metadata(dir)?;
    if metadata.file_type().is_symlink() {
        // Каталог-ссылка не обходится.
        return Ok(Scan::default());
    }
    if !metadata.is_dir() {
        return Err(io::Error::from(io::ErrorKind::NotADirectory));
    }
    let mut scan = Scan::default();
    walk(dir, 1, rules, &mut scan, cancel);
    Ok(scan)
}

/// Обойти путь: каталог — рекурсивно, файл — как есть.
///
/// Ссылка на каталог не обходится, ссылка на файл добавляется как файл
/// (`docs/superpowers/specs/2026-12-09-m2-playlist-design.md` §4.1).
pub fn scan_path(path: &Path) -> io::Result<Scan> {
    scan_path_with(path, &CancelToken::new())
}

/// Обойти путь с возможностью отмены.
///
/// Каталог — рекурсивно, файл — как есть; обход останавливается по токену.
pub fn scan_path_with(path: &Path, cancel: &CancelToken) -> io::Result<Scan> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() {
        // Ссылка на каталог не обходится; ссылка на файл — обычный файл.
        // `metadata` здесь следует за ссылкой — это ровно то, что нужно:
        // выяснить, на что она указывает.
        let Ok(target) = fs::metadata(path) else {
            // Битая ссылка: пропускаем.
            return Ok(Scan {
                unreadable: 1,
                ..Scan::default()
            });
        };
        if target.is_file() && is_supported(path) {
            return Ok(Scan {
                paths: vec![path.to_path_buf()],
                ..Scan::default()
            });
        }
        return Ok(Scan::default());
    }
    if metadata.is_dir() {
        return scan_dir_with_cancel(path, ScanRules::default(), cancel);
    }
    if metadata.is_file() && is_supported(path) {
        return Ok(Scan {
            paths: vec![path.to_path_buf()],
            ..Scan::default()
        });
    }
    Ok(Scan::default())
}

/// Добавить пути в плейлист; вернуть идентификаторы добавленных треков.
///
/// Добавление массовое: `Playlist::push` пересчитывает видимый срез на
/// каждом треке, и вставка по одному делает импорт квадратичным (бюджет
/// `import_10k` — `docs/08-quality.md` §3).
pub fn import(playlist: &mut Playlist, paths: &[PathBuf]) -> Vec<TrackId> {
    playlist.extend(paths)
}

/// Обойти каталог и добавить найденные файлы в плейлист.
///
/// Возвращает идентификаторы добавленных треков и признак обрезки по
/// лимиту файлов: предупреждение пользователю печатает приложение.
pub fn import_dir(playlist: &mut Playlist, dir: &Path) -> io::Result<Import> {
    let scan = scan_dir(dir)?;
    let ids = import(playlist, &scan.paths);
    Ok(Import {
        ids,
        truncated: scan.truncated,
    })
}

/// Обойти каталог: файлы и подкаталоги.
///
/// `depth` — глубина каталога: корень — 1.
fn walk(dir: &Path, depth: usize, rules: ScanRules, scan: &mut Scan, cancel: &CancelToken) {
    if cancel.is_cancelled() {
        // Обход отменили: дальше не читаем.
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => {
            // Каталог недоступен: импорт не падает из-за одного закрытого
            // каталога — он просто пропускается.
            scan.unreadable += 1;
            return;
        }
    };
    for entry in entries {
        if scan.truncated {
            // Лимит файлов исчерпан: обход обрезан.
            return;
        }
        if cancel.is_cancelled() {
            // Обход отменили: остальное не читаем.
            return;
        }
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        // `file_type` не следует за ссылкой — тот же признак, что даёт
        // `symlink_metadata`, но без лишнего системного вызова на файл.
        let Ok(file_type) = entry.file_type() else {
            scan.unreadable += 1;
            continue;
        };
        if file_type.is_symlink() {
            // Ссылка на каталог не обходится; ссылка на файл — обычный
            // файл: путь ссылки добавляется как есть.
            if path.is_file() && is_supported(&path) {
                push_file(scan, path, rules);
            }
            continue;
        }
        if file_type.is_dir() {
            if is_skipped_dir(&entry.file_name()) {
                continue;
            }
            // Глубина: каталог глубины `max_depth` — последний, чьи файлы
            // ещё попадают в список.
            if depth < rules.max_depth {
                walk(&path, depth + 1, rules, scan, cancel);
            }
            continue;
        }
        if file_type.is_file() && is_supported(&path) {
            push_file(scan, path, rules);
        }
    }
}

/// Добавить файл в результат обхода; обрезать список по лимиту файлов.
fn push_file(scan: &mut Scan, path: PathBuf, rules: ScanRules) {
    if scan.paths.len() >= rules.max_files {
        scan.truncated = true;
        return;
    }
    scan.paths.push(path);
}

/// Каталог пропускается: служебный или скрытый.
///
/// Скрытым считается каталог, имя которого начинается с точки: этим
/// покрыты и `.git`, и `.`, и любые `.`-каталоги. Правило касается
/// каталогов — скрытые файлы в список попадают (`docs/05-playlist.md`
/// §2).
fn is_skipped_dir(name: &OsStr) -> bool {
    if name.as_encoded_bytes().first() == Some(&b'.') {
        return true;
    }
    matches!(name.to_str(), Some("node_modules"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_extensions_are_accepted() {
        for extension in SUPPORTED_EXTENSIONS {
            let path = PathBuf::from(format!("song.{extension}"));
            assert!(is_supported(&path), "{extension} должен поддерживаться");
        }
    }

    #[test]
    fn extension_case_does_not_matter() {
        assert!(is_supported(Path::new("/music/Track.MP3")));
        assert!(is_supported(Path::new("/music/Track.Flac")));
    }

    #[test]
    fn unknown_extensions_are_rejected() {
        assert!(!is_supported(Path::new("/music/cover.jpg")));
        assert!(!is_supported(Path::new("/music/notes.txt")));
        assert!(!is_supported(Path::new("/music/song.wma")));
        assert!(!is_supported(Path::new("/music/song")));
    }

    #[test]
    fn service_and_hidden_directories_are_skipped() {
        assert!(is_skipped_dir(OsStr::new(".git")));
        assert!(is_skipped_dir(OsStr::new(".")));
        assert!(is_skipped_dir(OsStr::new(".cache")));
        assert!(is_skipped_dir(OsStr::new("node_modules")));
        assert!(!is_skipped_dir(OsStr::new("albums")));
        assert!(!is_skipped_dir(OsStr::new("node_modules_old")));
    }

    #[test]
    fn default_rules_match_the_spec() {
        let rules = ScanRules::default();
        assert_eq!(rules.max_depth, MAX_DEPTH);
        assert_eq!(rules.max_files, MAX_FILES);
    }
}
