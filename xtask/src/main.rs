//! Служебные команды разработки GladPlayer.
//!
//! Примеры:
//!
//! ```text
//! cargo run -p xtask -- lint-tokens
//! cargo run -p xtask -- lint-i18n
//! cargo run -p xtask -- fixtures
//! ```

use std::process::ExitCode;

use xtask::{fixtures, lint_i18n, lint_tokens, plan_check, workspace_root};

/// Команда `lint-tokens`: цвет вне `ui::theme` — нарушение INV-1.
fn lint_tokens() -> ExitCode {
    let root = workspace_root();
    let violations = lint_tokens::check_tree(&root);

    if violations.is_empty() {
        println!("lint-tokens: нарушений не найдено");
        return ExitCode::SUCCESS;
    }

    for violation in &violations {
        println!(
            "{}:{}:{}: [{}] {}",
            violation.path.display(),
            violation.line,
            violation.column,
            violation.rule,
            violation.message
        );
    }
    println!("lint-tokens: нарушений — {}", violations.len());
    ExitCode::FAILURE
}

/// Команда `lint-i18n`: строки интерфейса только через i18n (INV-9).
fn lint_i18n() -> ExitCode {
    let root = workspace_root();
    let violations = lint_i18n::check_tree(&root);

    if violations.is_empty() {
        println!("lint-i18n: нарушений не найдено");
        return ExitCode::SUCCESS;
    }

    for violation in &violations {
        println!(
            "{}:{}:{}: [{}] {}",
            violation.path.display(),
            violation.line,
            violation.column,
            violation.rule,
            violation.message
        );
    }
    println!("lint-i18n: нарушений — {}", violations.len());
    ExitCode::FAILURE
}

/// Команда `plan-check`: сверка кода в плане вехи с репозиторием.
///
/// Путь к плану можно задать аргументом; по умолчанию — план текущей вехи.
fn plan_check(plan: Option<&str>) -> ExitCode {
    let root = workspace_root();
    let plan_path = match plan {
        Some(path) => root.join(path),
        None => root.join(plan_check::DEFAULT_PLAN),
    };
    let violations = plan_check::check_plan(&root, &plan_path);

    if violations.is_empty() {
        println!("plan-check: расхождений не найдено");
        return ExitCode::SUCCESS;
    }

    for violation in &violations {
        println!(
            "{}:{}:{}: [{}] {}",
            violation.path.display(),
            violation.line,
            violation.column,
            violation.rule,
            violation.message
        );
    }
    println!("plan-check: расхождений — {}", violations.len());
    ExitCode::FAILURE
}

/// Команда `fixtures`: собрать набор тестовых файлов.
fn fixtures() -> ExitCode {
    let root = workspace_root();
    let dir = root.join("target/fixtures");
    let references = root.join("audio/tests/fixtures/binaries");
    match fixtures::generate(&dir, &references) {
        Ok(files) => {
            for file in &files {
                println!("{}", file.display());
            }
            println!("fixtures: файлов — {}", files.len());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("fixtures: {err}");
            ExitCode::FAILURE
        }
    }
}

fn usage() {
    println!("Использование: cargo run -p xtask -- <команда>");
    println!();
    println!("Команды:");
    println!("  lint-tokens   проверить, что цвет задан только через ui::theme (INV-1)");
    println!("  lint-i18n     проверить, что строки интерфейса только через i18n (INV-9)");
    println!("  plan-check    сверить код в плане вехи с репозиторием");
    println!("  fixtures      собрать набор тестовых файлов в target/fixtures");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("lint-tokens") => lint_tokens(),
        Some("lint-i18n") => lint_i18n(),
        Some("plan-check") => plan_check(args.get(1).map(String::as_str)),
        Some("fixtures") => fixtures(),
        Some("help" | "--help" | "-h") => {
            usage();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("неизвестная команда: {other}");
            usage();
            ExitCode::from(2)
        }
        None => {
            usage();
            ExitCode::from(2)
        }
    }
}
