//! Проверка линтера токенов: находит цвет вне `ui::theme` (INV-1).
//!
//! Фикстуры собираются во временном каталоге: сам тест не должен содержать
//! hex-литерал цвета, иначе линтер нашёл бы его в собственном тесте.

use std::fs;
use std::path::{Path, PathBuf};

use xtask::{lint_tokens, workspace_root};

/// Каталог для фикстур: уникальный на тест.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("slate-lint-tokens-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("временный каталог создаётся");
    dir
}

/// Исходник с hex-цветом. Литерал собирается по частям, чтобы тест сам
/// не попадал под линтер.
fn offending_source() -> String {
    format!("let accent = \"#{}{}\";\n", "ff", "0000")
}

/// Исходник без нарушений.
fn clean_source() -> String {
    "let accent = theme::accent();\n".to_owned()
}

#[test]
fn detects_hex_color_in_file() {
    let dir = temp_dir("detects_hex_color_in_file");
    let file = dir.join("widget.rs");
    fs::write(&file, offending_source()).expect("файл записывается");

    let violations = lint_tokens::check_tree(&dir);
    fs::remove_dir_all(&dir).ok();

    assert_eq!(violations.len(), 1, "ожидалось одно нарушение");
    assert_eq!(violations[0].rule, lint_tokens::HEX_RULE);
    assert_eq!(violations[0].line, 1);
    assert!(violations[0].message.contains("ui::theme"));
}

#[test]
fn clean_file_passes() {
    let dir = temp_dir("clean_file_passes");
    let file = dir.join("widget.rs");
    fs::write(&file, clean_source()).expect("файл записывается");

    let violations = lint_tokens::check_tree(&dir);
    fs::remove_dir_all(&dir).ok();

    assert!(
        violations.is_empty(),
        "чистый файл не должен давать нарушений: {violations:?}"
    );
}

#[test]
fn theme_file_is_exempt() {
    let dir = temp_dir("theme_file_is_exempt");
    let theme = dir.join("ui").join("src").join("theme.rs");
    fs::create_dir_all(theme.parent().expect("каталог темы")).expect("каталог создаётся");
    fs::write(&theme, offending_source()).expect("файл записывается");

    let widget = dir.join("widget.rs");
    fs::write(&widget, offending_source()).expect("файл записывается");

    let violations = lint_tokens::check_tree(&dir);
    fs::remove_dir_all(&dir).ok();

    assert_eq!(
        violations.len(),
        1,
        "файл палитры исключён, нарушитель вне палитры — нет"
    );
    assert!(
        violations[0].path.ends_with("widget.rs"),
        "нарушитель — файл вне ui/src/theme.rs"
    );
}

/// Исходник с прямым конструктором цвета egui. Имя метода собирается по
/// частям, чтобы тест сам не попадал под линтер.
fn egui_constructor_source() -> String {
    format!("let color = egui::Color32::from{}(255, 0, 0);\n", "_rgb")
}

#[test]
fn detects_egui_color_constructor() {
    let source = egui_constructor_source();
    let violations = lint_tokens::check_source(Path::new("ui/src/widget.rs"), &source);

    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].rule, lint_tokens::CONSTRUCTOR_RULE);
}

#[test]
fn workspace_tree_is_clean() {
    let root = workspace_root();

    let violations = lint_tokens::check_tree(&root);
    assert!(
        violations.is_empty(),
        "в дереве workspace найдены нарушения INV-1: {violations:#?}"
    );
}
