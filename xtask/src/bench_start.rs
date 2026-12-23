//! Измерение холодного старта (M5-1, D1).
//!
//! Запускает собранный бинарник с `SLATE_STARTUP_REPORT`, читает время от
//! входа в `main` до первого кадра и сравнивает медиану с порогом
//! `docs/00-product.md`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Порог холодного старта из `docs/00-product.md`: от входа в `main` до
/// первого кадра.
pub const BUDGET_MS: f64 = 300.0;

/// Имя исполняемого файла приложения на текущей ОС.
fn exe_name() -> String {
    format!("gladplayer-app{}", std::env::consts::EXE_SUFFIX)
}

/// Медиана прогонов; пустой список — `None`.
pub fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Some(sorted[mid])
    } else {
        Some((sorted[mid - 1] + sorted[mid]) / 2.0)
    }
}

/// Путь к бинарнику: явный или `target/release/gladplayer-app(.exe)`.
///
/// Каталог цели учитывает `CARGO_TARGET_DIR`, как и cargo.
pub fn resolve_exe(root: &Path, explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
        return Err(format!("бинарник не найден: {}", path.display()));
    }
    let base = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => root.join("target"),
    };
    let candidate = base.join("release").join(exe_name());
    if candidate.is_file() {
        Ok(candidate)
    } else {
        Err(format!(
            "бинарник не найден: {} (соберите release или укажите --exe)",
            candidate.display()
        ))
    }
}

/// Результаты прогонов холодного старта.
#[derive(Clone, Debug, PartialEq)]
pub struct StartupReport {
    /// Времена прогонов, мс.
    pub runs: Vec<f64>,
    /// Медиана прогонов, мс.
    pub median: f64,
}

/// Запустить бинарник `runs` раз и собрать времена холодного старта.
///
/// Отчёт каждого прогона пишется во временный файл и удаляется после чтения:
/// пользовательский каталог конфигурации не трогается (INV-11).
pub fn run(exe: &Path, runs: usize) -> Result<StartupReport, String> {
    if runs == 0 {
        return Err("число прогонов должно быть больше нуля".to_owned());
    }
    let dir = temp_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("не удалось создать {}: {err}", dir.display()))?;

    let mut times = Vec::with_capacity(runs);
    for index in 0..runs {
        let report_path = dir.join(format!("startup-{}-{index}.txt", std::process::id()));
        let _ = std::fs::remove_file(&report_path);
        let output = Command::new(exe)
            .env("SLATE_STARTUP_REPORT", &report_path)
            .output()
            .map_err(|err| format!("не удалось запустить {}: {err}", exe.display()))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let _ = std::fs::remove_file(&report_path);
            return Err(format!(
                "процесс завершился с ошибкой ({}) на прогоне {}: {}",
                output.status,
                index + 1,
                stderr.trim()
            ));
        }
        let text = std::fs::read_to_string(&report_path).map_err(|err| {
            format!(
                "отчёт о старте не прочитан ({}): {err}",
                report_path.display()
            )
        })?;
        let _ = std::fs::remove_file(&report_path);
        let value: f64 = text
            .trim()
            .parse()
            .map_err(|err| format!("в отчёте о старте не число («{}»): {err}", text.trim()))?;
        if !value.is_finite() || value < 0.0 {
            return Err(format!(
                "в отчёте о старте некорректное время («{}»)",
                text.trim()
            ));
        }
        times.push(value);
    }
    let median = median(&mut times).expect("инвариант: runs > 0, список прогонов не пуст");
    Ok(StartupReport {
        runs: times,
        median,
    })
}

/// Текст отчёта для консоли: прогоны, медиана и вердикт.
pub fn render_report(report: &StartupReport) -> String {
    let runs = report
        .runs
        .iter()
        .map(|value| format!("{value:.1}"))
        .collect::<Vec<_>>()
        .join(", ");
    let verdict = if report.median > BUDGET_MS {
        "превышение порога"
    } else {
        "в пределах порога"
    };
    format!(
        "прогоны, мс: {runs}\nметрика startup: {:.1} мс, порог {BUDGET_MS:.0} мс — {verdict}",
        report.median
    )
}

/// Каталог временных отчётов прогонов (`target/tmp` рядом с текущим каталогом).
fn temp_dir() -> PathBuf {
    let base = match std::env::current_dir() {
        Ok(dir) if dir.is_absolute() => dir,
        _ => std::env::temp_dir(),
    };
    base.join("target/tmp")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Временный корень для теста.
    fn temp_root(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("slate-bench-start-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("инвариант: временный каталог создаётся");
        dir
    }

    /// Медиана нечётного числа прогонов — средний элемент.
    #[test]
    fn median_of_odd_runs() {
        let mut values = [180.0, 120.0, 150.0];
        assert_eq!(median(&mut values), Some(150.0));
    }

    /// Медиана чётного числа прогонов — среднее двух центральных.
    #[test]
    fn median_of_even_runs() {
        let mut values = [100.0, 200.0];
        assert_eq!(median(&mut values), Some(150.0));
    }

    /// Пустой список прогонов медианы не даёт.
    #[test]
    fn median_of_empty_is_none() {
        let mut values: [f64; 0] = [];
        assert_eq!(median(&mut values), None);
    }

    /// Явный путь к бинарнику имеет приоритет над путём по умолчанию.
    #[test]
    fn resolve_exe_prefers_explicit() {
        let root = temp_root("explicit");
        let default_dir = root.join("target/release");
        std::fs::create_dir_all(&default_dir).unwrap();
        std::fs::write(default_dir.join(exe_name()), b"").unwrap();
        let explicit = root.join("bin").join(exe_name());
        std::fs::create_dir_all(explicit.parent().unwrap()).unwrap();
        std::fs::write(&explicit, b"").unwrap();

        let resolved = resolve_exe(&root, Some(&explicit)).expect("явный путь принят");
        assert_eq!(resolved, explicit);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Отчёт различает превышение порога и попадание в пределы.
    #[test]
    fn render_report_marks_overrun() {
        let over = StartupReport {
            runs: vec![350.0],
            median: 350.0,
        };
        assert!(render_report(&over).contains("превышение"));

        let ok = StartupReport {
            runs: vec![120.0],
            median: 120.0,
        };
        assert!(render_report(&ok).contains("в пределах"));
    }
}
