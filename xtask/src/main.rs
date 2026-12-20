//! Служебные команды разработки GladPlayer.
//!
//! Примеры:
//!
//! ```text
//! cargo run -p xtask -- lint-tokens
//! cargo run -p xtask -- lint-i18n
//! cargo run -p xtask -- fixtures
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use xtask::{
    bench_report, bench_start, fixtures, lint_i18n, lint_tokens, package, plan_check,
    workspace_root,
};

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

/// Команда `bench-start`: медиана холодного старта против порога.
fn run_bench_start(args: &[String]) -> ExitCode {
    let mut explicit: Option<PathBuf> = None;
    let mut runs: usize = 10;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--exe" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("bench-start: после --exe нужен путь к бинарнику");
                    return ExitCode::from(2);
                };
                explicit = Some(PathBuf::from(value));
                index += 1;
            }
            "--runs" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("bench-start: после --runs нужно число прогонов");
                    return ExitCode::from(2);
                };
                match value.parse::<usize>() {
                    Ok(parsed) if parsed > 0 => runs = parsed,
                    _ => {
                        eprintln!(
                            "bench-start: --runs требует положительное число, получено: {value}"
                        );
                        return ExitCode::from(2);
                    }
                }
                index += 1;
            }
            other => {
                eprintln!("bench-start: неизвестный параметр: {other}");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }

    let root = workspace_root();
    let exe = match bench_start::resolve_exe(&root, explicit.as_deref()) {
        Ok(exe) => exe,
        Err(error) => {
            eprintln!("bench-start: {error}");
            return ExitCode::FAILURE;
        }
    };
    match bench_start::run(&exe, runs) {
        Ok(report) => {
            println!("{}", bench_start::render_report(&report));
            if report.median > bench_start::BUDGET_MS {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(error) => {
            eprintln!("bench-start: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Команда `bench-report`: таблица метрик Criterion против бюджетов.
fn run_bench_report(args: &[String]) -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--dir" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("bench-report: после --dir нужен путь к каталогу Criterion");
                    return ExitCode::from(2);
                };
                dir = Some(PathBuf::from(value));
                index += 1;
            }
            "--out" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("bench-report: после --out нужен путь к файлу отчёта");
                    return ExitCode::from(2);
                };
                out = Some(PathBuf::from(value));
                index += 1;
            }
            other => {
                eprintln!("bench-report: неизвестный параметр: {other}");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }

    match bench_report::run(dir.as_deref(), out.as_deref()) {
        Ok(markdown) => {
            print!("{markdown}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("bench-report: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Команда `package`: собрать релизные артефакты текущей ОС.
fn run_package(args: &[String]) -> ExitCode {
    let mut no_sign = false;
    for arg in args {
        match arg.as_str() {
            "--no-sign" => no_sign = true,
            other => {
                eprintln!("package: неизвестный параметр: {other}");
                return ExitCode::from(2);
            }
        }
    }
    let root = workspace_root();
    let os = match package::current_os() {
        Ok(os) => os,
        Err(error) => {
            eprintln!("package: {error}");
            return ExitCode::FAILURE;
        }
    };
    match package::run(&root, os, no_sign) {
        Ok(artifacts) => {
            let entries: Vec<(String, PathBuf)> = artifacts
                .iter()
                .filter_map(|path| {
                    let name = path.file_name()?.to_string_lossy().into_owned();
                    Some((name, path.clone()))
                })
                .collect();
            for (name, path) in &entries {
                println!("{name}: {}", path.display());
            }
            match package::sha256sums(&entries) {
                Ok(sums) => print!("{sums}"),
                Err(error) => {
                    eprintln!("package: {error}");
                    return ExitCode::FAILURE;
                }
            }
            println!("package: артефактов — {}", artifacts.len());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("package: {error}");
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
    println!("  bench-start   измерить холодный старт (медиана прогонов, порог 300 мс)");
    println!("  bench-report  сравнить метрики Criterion с бюджетами (--dir, --out)");
    println!("  package       собрать релизные артефакты текущей ОС (--no-sign)");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("lint-tokens") => lint_tokens(),
        Some("lint-i18n") => lint_i18n(),
        Some("plan-check") => plan_check(args.get(1).map(String::as_str)),
        Some("fixtures") => fixtures(),
        Some("bench-start") => run_bench_start(&args[1..]),
        Some("bench-report") => run_bench_report(&args[1..]),
        Some("package") => run_package(&args[1..]),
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
