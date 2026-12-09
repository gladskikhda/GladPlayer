//! Сверка плана вехи с кодом в репозитории.
//!
//! План вехи (`docs/superpowers/plans/…`) хранит копию кода закрытых задач:
//! секция `### Task N:` показывает состояние файлов на конец задачи `N`.
//! Инструмент проверяет, что копия не разошлась с репозиторием:
//!
//! 1. **`block-unmapped`** — каждый блок ` ```rust ` закрытой секции сопоставлен
//!    с файлом крейта `audio` (`audio/src/`, `audio/tests/`), крейта
//!    `library` (`library/src/`, `library/tests/`) или крейта `xtask`
//    (`xtask/src/`, `xtask/tests/`);
//! 2. **`code-mismatch`** — для каждого файла код из закрытой секции с
//!    наибольшим номером совпадает с файлом репозитория (сравнение побайтовое
//!    после нормализации CRLF → LF);
//! 3. **`map-mismatch`** / **`map-missing`** — «Карта файлов» плана совпадает с
//!    тем, в каких закрытых секциях файл реально встречается.
//!
//! Область действия — закрытые задачи: их номера перечислены в самом плане
//! («Закрытые задачи: …» в разделе «Карта файлов»). Список растёт по мере
//! закрытия задач вехи.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Нарушение сверки плана с репозиторием.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// Файл плана, в котором найдено нарушение.
    pub path: PathBuf,
    /// Номер строки (с единицы).
    pub line: usize,
    /// Номер колонки (с единицы).
    pub column: usize,
    /// Имя правила.
    pub rule: &'static str,
    /// Описание нарушения.
    pub message: String,
}

/// Правило: блок кода не сопоставлен с файлом крейта `audio`, `app`, `library`
/// или `xtask`.
pub const UNMAPPED_RULE: &str = "block-unmapped";
/// Правило: код в плане разошёлся с репозиторием.
pub const MISMATCH_RULE: &str = "code-mismatch";
/// Правило: «Карта файлов» не совпадает с фактическими секциями.
pub const MAP_MISMATCH_RULE: &str = "map-mismatch";
/// Правило: файла нет в «Карте файлов».
pub const MAP_MISSING_RULE: &str = "map-missing";
/// Правило: в плане нет списка закрытых задач.
pub const SCOPE_RULE: &str = "closed-tasks";

/// Каталоги крейтов `audio`, `app`, `library` и `xtask`, код которых показывают
/// закрытые секции.
const CODE_ROOTS: [&str; 9] = [
    "audio/src/",
    "audio/tests/",
    "audio/benches/",
    "app/src/",
    "app/tests/",
    "library/src/",
    "library/tests/",
    "xtask/src/",
    "xtask/tests/",
];

/// План вехи по умолчанию: текущая веха M2.
///
/// Активен один план на веху: план предыдущей вехи остаётся её записью и
/// больше не сверяется с репозиторием — иначе любая правка кода после
/// закрытия вехи ломала бы сверку.
pub const DEFAULT_PLAN: &str = "docs/superpowers/plans/2026-12-09-m2-playlist.md";

/// Метка со списком закрытых задач в плане.
const CLOSED_MARK: &str = "Закрытые задачи:";

/// Заголовок раздела с картой файлов.
const MAP_HEADING: &str = "## Карта файлов";

/// Блок ` ```rust ` в секции плана.
#[derive(Clone, Debug)]
struct Block {
    /// Файл, которому принадлежит блок.
    file: Option<String>,
    /// Блок дописывается в конец файла, а не заменяет его.
    append: bool,
    /// Содержимое блока.
    content: String,
    /// Номер строки начала блока (с единицы).
    line: usize,
}

/// Секция плана: границы строк и номер задачи.
#[derive(Clone, Debug)]
struct Section {
    /// Номер задачи.
    number: u32,
    /// Номер строки заголовка секции (с единицы).
    line: usize,
    /// Первая строка тела секции.
    start: usize,
    /// Последняя строка тела секции (не включительно).
    end: usize,
}

/// Файл закрытой секции: код из плана и где он лежит.
#[derive(Clone, Debug)]
struct FileState {
    /// Номер закрытой секции с наибольшим кодом файла.
    section: u32,
    /// Код файла из плана.
    content: String,
    /// Номер строки блока с этим кодом (с единицы).
    line: usize,
}

/// Проверить план относительно репозитория.
pub fn check_plan(root: &Path, plan_path: &Path) -> Vec<Violation> {
    let Ok(text) = std::fs::read_to_string(plan_path) else {
        return vec![violation(
            plan_path,
            1,
            SCOPE_RULE,
            format!("план не читается: {}", plan_path.display()),
        )];
    };
    check_plan_text(root, plan_path, &text)
}

/// Проверить текст плана относительно репозитория.
pub fn check_plan_text(root: &Path, plan_path: &Path, text: &str) -> Vec<Violation> {
    let normalized = text.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut violations = Vec::new();

    let closed = parse_closed_tasks(&lines);
    if closed.is_empty() {
        violations.push(violation(
            plan_path,
            1,
            SCOPE_RULE,
            format!("в плане нет списка закрытых задач: строка «{CLOSED_MARK} …» в разделе «{MAP_HEADING}»"),
        ));
        return violations;
    }

    let sections = parse_sections(&lines);
    let mut files: BTreeMap<String, FileState> = BTreeMap::new();
    let mut appears: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();

    for section in &sections {
        if !closed.contains(&section.number) {
            continue;
        }
        let blocks = parse_blocks(&lines, section);
        for block in &blocks {
            let Some(file) = block.file.as_deref() else {
                violations.push(violation(
                    plan_path,
                    block.line,
                    UNMAPPED_RULE,
                    "блок кода не сопоставлен с файлом: укажите файл строкой выше блока".to_owned(),
                ));
                continue;
            };
            if !is_code_path(file) {
                violations.push(violation(
                    plan_path,
                    block.line,
                    UNMAPPED_RULE,
                    format!(
                        "блок кода сопоставлен с файлом вне крейтов audio, app, \
                         library и xtask: {file}"
                    ),
                ));
                continue;
            }
            appears
                .entry(file.to_owned())
                .or_default()
                .insert(section.number);
        }
        for (file, content) in section_contents(&blocks) {
            let line = blocks
                .iter()
                .find(|block| block.file.as_deref() == Some(file.as_str()))
                .map_or(section.line, |block| block.line);
            let state = files.entry(file.clone()).or_insert(FileState {
                section: 0,
                content: String::new(),
                line,
            });
            if section.number >= state.section {
                state.section = section.number;
                state.content = content;
                state.line = line;
            }
        }
    }

    for (file, state) in &files {
        let path = root.join(file);
        let Ok(actual) = std::fs::read_to_string(&path) else {
            violations.push(violation(
                plan_path,
                state.line,
                MISMATCH_RULE,
                format!("файла нет в репозитории: {file}"),
            ));
            continue;
        };
        if actual.replace("\r\n", "\n") != state.content {
            violations.push(violation(
                plan_path,
                state.line,
                MISMATCH_RULE,
                format!(
                    "код в плане разошёлся с репозиторием: {file} (секция {})",
                    state.section
                ),
            ));
        }
    }

    let map = parse_map(&lines);
    for (file, tasks) in &appears {
        let expected: Vec<u32> = tasks.iter().copied().collect();
        match map.get(file) {
            None => violations.push(violation(
                plan_path,
                1,
                MAP_MISSING_RULE,
                format!("файла нет в «Карте файлов»: {file}"),
            )),
            Some(actual) if actual != &expected => violations.push(violation(
                plan_path,
                1,
                MAP_MISMATCH_RULE,
                format!(
                    "«Карта файлов» расходится с фактом: {file} — в карте {}, а в секциях {}",
                    format_tasks(actual),
                    format_tasks(&expected)
                ),
            )),
            Some(_) => {}
        }
    }

    violations
}

/// Нарушение сверки.
fn violation(path: &Path, line: usize, rule: &'static str, message: String) -> Violation {
    Violation {
        path: path.to_path_buf(),
        line,
        column: 1,
        rule,
        message,
    }
}

/// Номера задач списком.
fn format_tasks(tasks: &[u32]) -> String {
    tasks
        .iter()
        .map(u32::to_string)
        .collect::<Vec<String>>()
        .join(", ")
}

/// Путь к файлу крейта `audio`, `library` или `xtask`.
fn is_code_path(path: &str) -> bool {
    CODE_ROOTS.iter().any(|root| path.starts_with(root))
}

/// Номера закрытых задач из плана.
fn parse_closed_tasks(lines: &[&str]) -> Vec<u32> {
    let Some(line) = lines.iter().find(|line| line.contains(CLOSED_MARK)) else {
        return Vec::new();
    };
    let tail = line.split_once(CLOSED_MARK).map_or("", |(_, tail)| tail);
    let mut tasks = Vec::new();
    for part in tail.split(',') {
        let digits: String = part
            .trim()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if let Ok(number) = digits.parse::<u32>() {
            tasks.push(number);
        }
    }
    tasks
}

/// Границы секций плана.
fn parse_sections(lines: &[&str]) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let Some(number) = task_number(line) else {
            continue;
        };
        let start = index + 1;
        let end = lines
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, candidate)| task_number(candidate).is_some())
            .map_or(lines.len(), |(next, _)| next);
        sections.push(Section {
            number,
            line: index + 1,
            start,
            end,
        });
    }
    sections
}

/// Номер задачи в заголовке секции.
fn task_number(line: &str) -> Option<u32> {
    let tail = line.strip_prefix("### Task ")?;
    let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

/// Блоки ` ```rust ` секции.
fn parse_blocks(lines: &[&str], section: &Section) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut current: Option<String> = None;
    let mut append = false;
    let mut index = section.start;
    while index < section.end {
        let line = lines[index];
        if let Some(path) = code_path(line) {
            current = Some(path);
            // Маркер дописывания — слово «дописать», без учёта регистра: в
            // плане встречается и «Дописать» (с заглавной). Проверять
            // «описать» нельзя: эта подстрока входит и в слово «дописать», и
            // такой блок (замена файла) был бы приписан к чужому файлу.
            append = line.to_lowercase().contains("дописать");
        }
        if line.starts_with("```rust") {
            let mut body: Vec<&str> = Vec::new();
            let mut cursor = index + 1;
            while cursor < section.end && !lines[cursor].starts_with("```") {
                body.push(lines[cursor]);
                cursor += 1;
            }
            blocks.push(Block {
                file: current.clone(),
                append,
                content: format!("{}\n", body.join("\n")),
                line: index + 1,
            });
            index = cursor + 1;
            continue;
        }
        index += 1;
    }
    blocks
}

/// Путь к файлу в обратных кавычках: первый такой путь в строке.
fn code_path(line: &str) -> Option<String> {
    let mut rest = line;
    while let Some(start) = rest.find('`') {
        let after = &rest[start + 1..];
        let end = after.find('`')?;
        let candidate = &after[..end];
        if candidate.ends_with(".rs") && candidate.contains('/') {
            return Some(candidate.to_owned());
        }
        rest = &after[end + 1..];
    }
    None
}

/// Содержимое файлов секции: блоки без «дописать» заменяют файл, «дописать»
/// дописывается в конец.
fn section_contents(blocks: &[Block]) -> BTreeMap<String, String> {
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for block in blocks {
        let Some(file) = block.file.as_deref() else {
            continue;
        };
        if block.append {
            files
                .entry(file.to_owned())
                .or_default()
                .push_str(&block.content);
        } else {
            files.insert(file.to_owned(), block.content.clone());
        }
    }
    files
}

/// «Карта файлов»: путь → номера задач.
fn parse_map(lines: &[&str]) -> BTreeMap<String, Vec<u32>> {
    let mut map: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut inside = false;
    for line in lines {
        if line.starts_with("## ") {
            inside = line.trim() == MAP_HEADING;
            continue;
        }
        if !inside || !line.starts_with("| `") {
            continue;
        }
        let cells: Vec<&str> = line.split('|').collect();
        if cells.len() < 4 {
            continue;
        }
        let file = cells[1].trim().trim_matches('`').to_owned();
        let tasks: Vec<u32> = cells[3]
            .split(',')
            .filter_map(|part| part.trim().parse::<u32>().ok())
            .collect();
        if tasks.is_empty() {
            continue;
        }
        map.insert(file, tasks);
    }
    map
}
