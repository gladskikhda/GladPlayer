//! Служебные команды разработки GladPlayer.
//!
//! Примеры:
//!
//! ```text
//! cargo run -p xtask -- lint-tokens
//! ```

use std::process::ExitCode;

use xtask::{lint_tokens, workspace_root};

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

fn usage() {
    println!("Использование: cargo run -p xtask -- <команда>");
    println!();
    println!("Команды:");
    println!("  lint-tokens   проверить, что цвет задан только через ui::theme (INV-1)");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("lint-tokens") => lint_tokens(),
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
