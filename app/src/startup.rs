//! Замер времени холодного старта (M5-1, D1).
//!
//! Диагностический флаг `SLATE_STARTUP_REPORT=<абсолютный путь>`: при первом
//! кадре приложение пишет в файл время от входа в `main` до `update` и
//! закрывается. Обычный запуск флаг не задаёт — проба ничего не делает.

use std::path::PathBuf;
use std::time::Instant;

use eframe::egui;

/// Переменная окружения с путём отчёта о холодном старте.
pub const REPORT_ENV: &str = "SLATE_STARTUP_REPORT";

/// Проба холодного старта: пишет миллисекунды до первого кадра и закрывает окно.
#[derive(Debug)]
pub struct StartupProbe {
    /// Момент входа в `main`.
    started: Instant,
    /// Куда писать отчёт; `None` — обычный запуск.
    report: Option<PathBuf>,
    /// Отчёт уже записан и окно закрыто.
    reported: bool,
}

impl StartupProbe {
    /// Проба с явным путём отчёта (`None` — обычный запуск).
    pub fn new(started: Instant, report: Option<PathBuf>) -> Self {
        Self {
            started,
            report,
            reported: false,
        }
    }

    /// Проба с путём из `SLATE_STARTUP_REPORT`.
    ///
    /// Пустое или относительное значение игнорируется с предупреждением:
    /// рабочий каталог процесса может быть другим, и отчёт ушёл бы мимо.
    pub fn from_env(started: Instant) -> Self {
        let report = match std::env::var_os(REPORT_ENV) {
            None => None,
            Some(value) if value.is_empty() => {
                tracing::warn!("{REPORT_ENV} пуст — отчёт о старте не пишется");
                None
            }
            Some(value) => {
                let path = PathBuf::from(value);
                if path.is_absolute() {
                    Some(path)
                } else {
                    tracing::warn!(
                        path = %path.display(),
                        "{REPORT_ENV} должен быть абсолютным путём — отчёт о старте не пишется"
                    );
                    None
                }
            }
        };
        Self::new(started, report)
    }

    /// При первом вызове с путём отчёта записать время до кадра и закрыть окно.
    pub fn poll(&mut self, ctx: &egui::Context) {
        if self.reported {
            return;
        }
        let Some(path) = self.report.as_deref() else {
            return;
        };
        self.reported = true;
        let ms = self.started.elapsed().as_secs_f64() * 1000.0;
        if let Err(error) = std::fs::write(path, format!("{ms:.3}\n")) {
            tracing::warn!(
                %error,
                path = %path.display(),
                "не удалось записать отчёт о старте"
            );
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Уникальный временный путь для отчёта.
    fn report_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("slate-startup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("инвариант: временный каталог создаётся");
        dir.join("startup.txt")
    }

    /// Проба пишет миллисекунды один раз и не перезаписывает файл.
    #[test]
    fn probe_writes_milliseconds_once() {
        let path = report_path("once");
        let started = Instant::now() - Duration::from_millis(50);
        let mut probe = StartupProbe::new(started, Some(path.clone()));
        let ctx = egui::Context::default();

        probe.poll(&ctx);
        let first = std::fs::read_to_string(&path).expect("отчёт записан");
        let value: f64 = first.trim().parse().expect("в отчёте число");
        assert!(
            value > 0.0,
            "ожидалось положительное время, получено {value}"
        );

        std::thread::sleep(Duration::from_millis(10));
        probe.poll(&ctx);
        let second = std::fs::read_to_string(&path).expect("отчёт на месте");
        assert_eq!(first, second, "повторный poll не перезаписывает отчёт");
        let _ = std::fs::remove_dir_all(path.parent().expect("каталог отчёта"));
    }

    /// Без пути отчёта проба — пустышка: не паникует и ничего не делает.
    #[test]
    fn probe_without_report_is_noop() {
        let mut probe = StartupProbe::new(Instant::now(), None);
        let ctx = egui::Context::default();

        probe.poll(&ctx);
        probe.poll(&ctx);
    }
}
