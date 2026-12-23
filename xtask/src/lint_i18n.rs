//! Проверка строк интерфейса (INV-9).
//!
//! Правило `i18n-parity`: таблицы ru/en совпадают по ключам, значения
//! непустые, подстановки `{name}` в паре ключей совпадают.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Правило: расхождение таблиц ru/en.
pub const RULE_PARITY: &str = "i18n-parity";

/// Нарушение правила.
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
    pub message: String,
}

/// Ключ таблицы — значение и строка объявления.
type Table = BTreeMap<String, (String, usize)>;

/// Разобрать таблицу строк `key = "value"` (плоский TOML проекта),
/// сообщая о дублирующихся ключах и незакрытых подстановках.
fn parse_table(source: &str, path: &Path, violations: &mut Vec<Violation>) -> Table {
    let mut table = Table::new();
    for (index, raw) in source.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line_no = index + 1;
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        let Some(inner) = value
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        else {
            continue;
        };
        if has_unclosed_placeholder(inner) {
            violations.push(Violation {
                path: path.to_path_buf(),
                line: line_no,
                column: 1,
                rule: RULE_PARITY,
                message: format!("незакрытая подстановка `{{` в ключе `{key}`"),
            });
        }
        if let Some((_, prev_line)) = table.insert(key.to_owned(), (inner.to_owned(), line_no)) {
            violations.push(Violation {
                path: path.to_path_buf(),
                line: line_no,
                column: 1,
                rule: RULE_PARITY,
                message: format!("дубликат ключа `{key}` (первое объявление в строке {prev_line})"),
            });
        }
    }
    table
}

/// Есть ли в строке незакрытая фигурная скобка `{`.
fn has_unclosed_placeholder(value: &str) -> bool {
    let mut rest = value;
    while let Some((_, after)) = rest.split_once('{') {
        match after.split_once('}') {
            Some((_, tail)) => rest = tail,
            None => return true,
        }
    }
    false
}

/// Подстановки `{name}` в строке.
fn placeholders(value: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = value;
    while let Some((_, after)) = rest.split_once('{') {
        let Some((name, tail)) = after.split_once('}') else {
            break;
        };
        if !name.is_empty() {
            out.insert(name.to_owned());
        }
        rest = tail;
    }
    out
}

/// Проверить пару таблиц ru/en.
fn check_parity(ru: &Table, en: &Table, ru_path: &Path, en_path: &Path) -> Vec<Violation> {
    let mut out = Vec::new();
    let mut push = |path: &Path, line: usize, message: String| {
        out.push(Violation {
            path: path.to_path_buf(),
            line,
            column: 1,
            rule: RULE_PARITY,
            message,
        });
    };
    for (key, (value, line)) in ru {
        if value.trim().is_empty() {
            push(
                ru_path,
                *line,
                format!("пустой перевод ключа `{key}` в ru.toml"),
            );
        }
        match en.get(key) {
            None => push(ru_path, *line, format!("ключа `{key}` нет в en.toml")),
            Some((en_value, en_line)) => {
                if en_value.trim().is_empty() {
                    push(
                        en_path,
                        *en_line,
                        format!("пустой перевод ключа `{key}` в en.toml"),
                    );
                }
                if placeholders(value) != placeholders(en_value) {
                    push(
                        ru_path,
                        *line,
                        format!("подстановки ключа `{key}` не совпадают с en.toml"),
                    );
                }
            }
        }
    }
    for (key, (_, line)) in en {
        if !ru.contains_key(key) {
            push(en_path, *line, format!("ключа `{key}` нет в ru.toml"));
        }
    }
    out.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then((left.line, left.column).cmp(&(right.line, right.column)))
    });
    out
}

/// Проверить дерево: таблицы `ui/i18n/{ru,en}.toml`.
pub fn check_tree(root: &Path) -> Vec<Violation> {
    let ru_path = root.join("ui/i18n/ru.toml");
    let en_path = root.join("ui/i18n/en.toml");
    let mut out = Vec::new();
    let ru_text = match std::fs::read_to_string(&ru_path) {
        Ok(text) => text,
        Err(error) => {
            out.push(Violation {
                path: ru_path.clone(),
                line: 1,
                column: 1,
                rule: RULE_PARITY,
                message: format!("не удалось прочитать таблицу переводов: {error}"),
            });
            String::new()
        }
    };
    let en_text = match std::fs::read_to_string(&en_path) {
        Ok(text) => text,
        Err(error) => {
            out.push(Violation {
                path: en_path.clone(),
                line: 1,
                column: 1,
                rule: RULE_PARITY,
                message: format!("не удалось прочитать таблицу переводов: {error}"),
            });
            String::new()
        }
    };
    let ru = parse_table(&ru_text, &ru_path, &mut out);
    let en = parse_table(&en_text, &en_path, &mut out);
    out.extend(check_parity(&ru, &en, &ru_path, &en_path));
    out.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then((left.line, left.column).cmp(&(right.line, right.column)))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tree(name: &str, ru: &str, en: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("xtask-lint-i18n-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (path, text) in [("ui/i18n/ru.toml", ru), ("ui/i18n/en.toml", en)] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        root
    }

    #[test]
    fn parity_flags_missing_and_extra_keys() {
        let root = tree(
            "missing_extra",
            "a.one = \"Один\"\na.extra = \"Лишний\"\n",
            "a.one = \"One\"\na.only_en = \"Only\"\n",
        );
        let violations = check_tree(&root);
        assert!(
            violations
                .iter()
                .any(|v| v.rule == RULE_PARITY && v.message.contains("a.extra")),
            "ключ только в ru: {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|v| v.rule == RULE_PARITY && v.message.contains("a.only_en")),
            "ключ только в en: {violations:?}"
        );
    }

    #[test]
    fn parity_flags_empty_values_and_placeholder_mismatch() {
        let root = tree(
            "empty_placeholders",
            "a.one = \"\"\na.two = \"Два {n}\"\n",
            "a.one = \"One\"\na.two = \"Two\"\n",
        );
        let violations = check_tree(&root);
        assert!(
            violations
                .iter()
                .any(|v| v.rule == RULE_PARITY && v.message.contains("пустой")),
            "пустой перевод: {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|v| v.rule == RULE_PARITY && v.message.contains("подстановки")),
            "подстановки: {violations:?}"
        );
    }

    #[test]
    fn the_real_tables_are_clean() {
        let violations = check_tree(&crate::workspace_root());
        assert!(
            violations.is_empty(),
            "таблицы ru/en разошлись: {violations:#?}"
        );
    }
}
