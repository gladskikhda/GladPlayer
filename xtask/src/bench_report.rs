//! Отчёт по бенчмаркам Criterion против бюджетов `docs/08-quality.md` §3
//! (M5-1, D2).
//!
//! Разбор `estimates.json` минимальный и без внешних зависимостей (INV-7):
//! нужно только `mean.point_estimate` из девяти именованных метрик.

use std::path::Path;

/// Бюджет одной метрики из `docs/08-quality.md` §3.
#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    /// Имя бенчмарка (и каталога Criterion).
    pub name: &'static str,
    /// Порог в миллисекундах.
    pub budget_ms: f64,
    /// Где определён бенчмарк.
    pub source: &'static str,
}

/// Девять бюджетов Criterion из `docs/08-quality.md` §3.
///
/// `startup` сюда не входит: его измеряет `xtask bench-start`, а не Criterion.
pub const BUDGETS: &[Budget] = &[
    Budget {
        name: "frame_playlist_50k",
        budget_ms: 1.0,
        source: "ui/benches/frame.rs",
    },
    Budget {
        name: "scroll_50k",
        budget_ms: 1.2,
        source: "ui/benches/scroll.rs",
    },
    Budget {
        name: "filter_50k",
        budget_ms: 40.0,
        source: "library/benches/filter.rs",
    },
    Budget {
        name: "tags_50k",
        budget_ms: 50.0,
        source: "library/benches/tags.rs",
    },
    Budget {
        name: "import_10k",
        budget_ms: 400.0,
        source: "library/benches/import.rs",
    },
    Budget {
        name: "eq_10band",
        budget_ms: 4.0,
        source: "audio/benches/eq.rs",
    },
    Budget {
        name: "spectrum_1s",
        budget_ms: 20.0,
        source: "audio/benches/spectrum.rs",
    },
    Budget {
        name: "resample_44_48",
        budget_ms: 6.0,
        source: "audio/benches/resample.rs",
    },
    Budget {
        name: "audio_callback",
        budget_ms: 5.6,
        source: "audio/benches/callback.rs",
    },
];

/// `mean.point_estimate` из JSON Criterion в миллисекундах.
///
/// Criterion пишет время в наносекундах; поле `mean` содержит вложенный
/// `confidence_interval`, поэтому ищем `point_estimate` до следующего
/// `"median"`, а не до первой закрывающей скобки.
pub fn mean_ms(json: &str) -> Option<f64> {
    let mean_pos = json.find("\"mean\"")?;
    let after_mean = &json[mean_pos + "\"mean\"".len()..];
    let end = after_mean.find("\"median\"").unwrap_or(after_mean.len());
    let section = &after_mean[..end];
    let point_pos = section.find("\"point_estimate\"")?;
    let after_point = &section[point_pos + "\"point_estimate\"".len()..];
    let colon = after_point.find(':')?;
    let number = after_point[colon + 1..].trim_start();
    let end = number
        .find(|ch: char| !(ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+' | 'e' | 'E')))
        .unwrap_or(number.len());
    number[..end].parse::<f64>().ok().map(|ns| ns / 1_000_000.0)
}

/// Измеренная метрика и её вердикт.
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    /// Имя бенчмарка.
    pub name: String,
    /// Измеренное среднее, мс (`None` — данных нет).
    pub measured_ms: Option<f64>,
    /// Порог, мс.
    pub budget_ms: f64,
    /// Укладывается ли метрика в порог.
    pub passed: bool,
}

/// Собрать измерения всех девяти метрик из каталога Criterion.
///
/// Отсутствующий каталог, файл или нечисловое значение — ошибка с именем
/// метрики: тихий ноль скрыл бы поломку бенчмарка.
pub fn collect(criterion_dir: &Path) -> Result<Vec<Measurement>, String> {
    if !criterion_dir.is_dir() {
        return Err(format!(
            "каталог Criterion не найден: {}",
            criterion_dir.display()
        ));
    }
    let mut measurements = Vec::with_capacity(BUDGETS.len());
    for budget in BUDGETS {
        let path = criterion_dir
            .join(budget.name)
            .join("new")
            .join("estimates.json");
        let text = std::fs::read_to_string(&path).map_err(|err| {
            format!(
                "метрика {}: не удалось прочитать {}: {err}",
                budget.name,
                path.display()
            )
        })?;
        let measured_ms = mean_ms(&text).ok_or_else(|| {
            format!(
                "метрика {}: в {} нет mean.point_estimate",
                budget.name,
                path.display()
            )
        })?;
        measurements.push(Measurement {
            name: budget.name.to_owned(),
            measured_ms: Some(measured_ms),
            budget_ms: budget.budget_ms,
            passed: measured_ms <= budget.budget_ms,
        });
    }
    Ok(measurements)
}

/// Markdown-таблица «метрика — измерено — бюджет — вердикт».
pub fn render_markdown(measurements: &[Measurement]) -> String {
    let mut out = String::new();
    out.push_str("| Метрика | Измерено, мс | Бюджет, мс | Вердикт |\n");
    out.push_str("|---|---:|---:|---|\n");
    for measurement in measurements {
        let measured = match measurement.measured_ms {
            Some(value) => format_measured(value),
            None => "—".to_owned(),
        };
        let verdict = match (measurement.measured_ms, measurement.passed) {
            (Some(_), true) => "в пределах",
            (Some(_), false) => "превышение",
            (None, _) => "нет данных",
        };
        out.push_str(&format!(
            "| `{}` | {measured} | {:.2} | {verdict} |\n",
            measurement.name, measurement.budget_ms
        ));
    }
    out
}

/// Формат измеренного значения: у микросекундных метрик два знака дают ноль.
fn format_measured(value: f64) -> String {
    if value.abs() < 0.01 {
        format!("{value:.4}")
    } else {
        format!("{value:.2}")
    }
}

/// Собрать отчёт и, если задан `out`, записать его в файл.
pub fn run(dir: Option<&Path>, out: Option<&Path>) -> Result<String, String> {
    let dir = match dir {
        Some(path) => path.to_path_buf(),
        None => default_criterion_dir(),
    };
    let measurements = collect(&dir)?;
    let markdown = render_markdown(&measurements);
    if let Some(path) = out {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("не удалось создать {}: {err}", parent.display()))?;
        }
        std::fs::write(path, &markdown)
            .map_err(|err| format!("не удалось записать {}: {err}", path.display()))?;
    }
    Ok(markdown)
}

/// Каталог Criterion по умолчанию: `CARGO_TARGET_DIR`/`target` + `/criterion`.
fn default_criterion_dir() -> std::path::PathBuf {
    let base = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) if !dir.is_empty() => std::path::PathBuf::from(dir),
        _ => crate::workspace_root().join("target"),
    };
    base.join("criterion")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Временный каталог для теста.
    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("slate-bench-report-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("инвариант: временный каталог создаётся");
        dir
    }

    /// `mean.point_estimate` извлекается из `mean`, а не из соседних полей.
    #[test]
    fn mean_point_estimate_ignores_other_fields() {
        let json = r#"{
            "median": { "point_estimate": 1000000.0, "standard_error": 1.0 },
            "mean": {
                "confidence_interval": {
                    "confidence_level": 0.95,
                    "lower_bound": 2000000.0,
                    "upper_bound": 2200000.0
                },
                "point_estimate": 2099559.3,
                "standard_error": 50.0
            }
        }"#;

        let value = mean_ms(json).expect("mean найден");
        assert!((value - 2.0995593).abs() < 1e-6, "получено {value}");
    }

    /// Отсутствующая метрика — ошибка с именем первой метрики.
    #[test]
    fn missing_metric_is_an_error() {
        let dir = temp_dir("missing");
        let error = collect(&dir).expect_err("пустой каталог — ошибка");
        assert!(
            error.contains("frame_playlist_50k"),
            "в ошибке нет имени метрики: {error}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Пороги отчёта совпадают с таблицей `docs/08-quality.md` §3.
    #[test]
    fn budgets_match_quality_doc() {
        let names_and_budgets: Vec<(&str, f64)> = BUDGETS
            .iter()
            .map(|budget| (budget.name, budget.budget_ms))
            .collect();
        assert_eq!(
            names_and_budgets,
            vec![
                ("frame_playlist_50k", 1.0),
                ("scroll_50k", 1.2),
                ("filter_50k", 40.0),
                ("tags_50k", 50.0),
                ("import_10k", 400.0),
                ("eq_10band", 4.0),
                ("spectrum_1s", 20.0),
                ("resample_44_48", 6.0),
                ("audio_callback", 5.6),
            ]
        );
    }

    /// Таблица отмечает превышение и попадание в пределы.
    #[test]
    fn render_marks_pass_and_overrun() {
        let over = Measurement {
            name: "eq_10band".to_owned(),
            measured_ms: Some(5.0),
            budget_ms: 4.0,
            passed: false,
        };
        assert!(render_markdown(&[over]).contains("превышение"));

        let ok = Measurement {
            name: "eq_10band".to_owned(),
            measured_ms: Some(2.0),
            budget_ms: 4.0,
            passed: true,
        };
        assert!(render_markdown(&[ok]).contains("в пределах"));
    }

    /// Малые значения не округляются до нуля в таблице.
    #[test]
    fn render_keeps_small_values_visible() {
        let small = Measurement {
            name: "audio_callback".to_owned(),
            measured_ms: Some(0.0025),
            budget_ms: 5.6,
            passed: true,
        };
        let table = render_markdown(&[small]);
        assert!(table.contains("0.0025"), "таблица: {table}");
        assert!(!table.contains("| 0.00 |"), "таблица: {table}");
    }
}
