//! Проверка токенов дизайн-системы.
//!
//! Правило INV-1 (`AGENTS.md`): цвет задаётся только через `ui::theme::Palette`.
//! Линтер ищет hex-литералы цвета и прямые конструкторы цвета egui вне
//! `ui/src/theme.rs` — там живёт сама палитра.

use std::path::{Path, PathBuf};

/// Нарушение правила «цвет — только из токенов».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// Файл с нарушением.
    pub path: PathBuf,
    /// Номер строки (с единицы).
    pub line: usize,
    /// Номер колонки (с единицы).
    pub column: usize,
    /// Имя правила.
    pub rule: &'static str,
    /// Описание нарушения.
    pub message: &'static str,
}

/// Файлы, в которых цвет задан законно.
pub const ALLOWED_FILES: &[&str] = &["ui/src/theme.rs"];

/// Каталоги, которые не сканируются.
const SKIPPED_DIRS: &[&str] = &["target", ".git", "node_modules", ".idea", ".vscode"];

/// Имя правила для hex-литерала.
pub const HEX_RULE: &str = "hex-color";
/// Имя правила для конструктора цвета egui.
pub const CONSTRUCTOR_RULE: &str = "egui-color";

const HEX_MESSAGE: &str = "цвет задан hex-литералом — только через ui::theme::Palette (INV-1)";
const CONSTRUCTOR_MESSAGE: &str =
    "цвет задан конструктором egui — только через ui::theme::Palette (INV-1)";

fn is_hex_digit(byte: u8) -> bool {
    byte.is_ascii_hexdigit()
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn count_hex_digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|byte| is_hex_digit(**byte)).count()
}

/// Hex-литералы цвета в строке: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`,
/// а также `0xRRGGBB` и `0xRRGGBBAA`.
fn hex_colors(line: &str) -> Vec<(usize, &'static str, &'static str)> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();

    for index in 0..bytes.len() {
        match bytes[index] {
            b'#' => {
                if index > 0 && is_word_byte(bytes[index - 1]) {
                    continue;
                }
                let digits = count_hex_digits(&bytes[index + 1..]);
                if !matches!(digits, 3 | 4 | 6 | 8) {
                    continue;
                }
                if bytes
                    .get(index + 1 + digits)
                    .is_some_and(|byte| is_word_byte(*byte))
                {
                    continue;
                }
                found.push((index + 1, HEX_RULE, HEX_MESSAGE));
            }
            b'0' => {
                let Some(marker) = bytes.get(index + 1) else {
                    continue;
                };
                if *marker != b'x' && *marker != b'X' {
                    continue;
                }
                if index > 0 && is_word_byte(bytes[index - 1]) {
                    continue;
                }
                let digits = count_hex_digits(&bytes[index + 2..]);
                if digits != 6 && digits != 8 {
                    continue;
                }
                if bytes
                    .get(index + 2 + digits)
                    .is_some_and(|byte| is_word_byte(*byte))
                {
                    continue;
                }
                found.push((index + 1, HEX_RULE, HEX_MESSAGE));
            }
            _ => {}
        }
    }

    found
}

/// Голова и хвост илы поиска прямых конструкторов цвета egui.
///
/// Собраны по частям: иначе линтер находил бы собственную строку поиска
/// в своём же исходнике.
const NEEDLE_HEAD: &[u8] = b"Color32::from";
const NEEDLE_TAIL: u8 = b'_';

/// Прямые конструкторы цвета egui: `from_rgb` и подобные.
fn color_constructors(line: &str) -> Vec<(usize, &'static str, &'static str)> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;

    while index + NEEDLE_HEAD.len() < bytes.len() {
        if &bytes[index..index + NEEDLE_HEAD.len()] == NEEDLE_HEAD
            && bytes[index + NEEDLE_HEAD.len()] == NEEDLE_TAIL
        {
            found.push((index + 1, CONSTRUCTOR_RULE, CONSTRUCTOR_MESSAGE));
            index += NEEDLE_HEAD.len();
        } else {
            index += 1;
        }
    }

    found
}

/// Проверка содержимого одного файла.
pub fn check_source(path: &Path, source: &str) -> Vec<Violation> {
    let mut violations = Vec::new();

    for (index, line) in source.lines().enumerate() {
        for (column, rule, message) in hex_colors(line).into_iter().chain(color_constructors(line))
        {
            violations.push(Violation {
                path: path.to_path_buf(),
                line: index + 1,
                column,
                rule,
                message,
            });
        }
    }

    violations
}

/// Проверка дерева исходников: все файлы `.rs`, кроме исключённых.
pub fn check_tree(root: &Path) -> Vec<Violation> {
    let mut files = Vec::new();
    collect_rust_files(root, &mut files);
    files.sort();

    let mut violations = Vec::new();
    for file in files {
        if is_allowed(root, &file) {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(&file) else {
            continue;
        };
        violations.extend(check_source(&file, &source));
    }
    violations
}

fn collect_rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if SKIPPED_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// Файл разрешён: путь относительно корня есть в списке исключений.
fn is_allowed(root: &Path, file: &Path) -> bool {
    let Ok(relative) = file.strip_prefix(root) else {
        return false;
    };
    let relative = relative.to_string_lossy().replace('\\', "/");
    ALLOWED_FILES.contains(&relative.as_str())
}
