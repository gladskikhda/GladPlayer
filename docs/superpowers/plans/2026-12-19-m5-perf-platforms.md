# M5 «Производительность и платформы» Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Закрыть M5-1…M5-4: измерить и привести к бюджетам производительность, добавить медиаклавиши и системные медиа-сервисы на трёх ОС, сделать интерфейс Wayland/HiDPI-корректным, собрать установочные артефакты трёх платформ.

**Architecture:** Измерения — тонкие команды `xtask` без новых зависимостей и отчёт в `docs/reports/`. Медиауправление — общая модель в `app/src/media/` (действия через канал, обновления через `request_repaint`), платформенные бэкенды за `cfg(target_os)`. Wayland/HiDPI — чистые функции раскладки в `app/src/layout.rs` с `pixels_per_point` и признак позиционирования из `RawDisplayHandle`. Упаковка — скрипты `packaging/` + диспетчер `xtask package`, CI-матрица по тегу.

**Tech Stack:** Rust 1.85 (edition 2024), `eframe`/`egui` 0.32, `winit` 0.30, `zbus` 5.13, `windows` 0.61, `objc2` 0.6 + `block2` 0.6, `criterion` 0.5, WiX/codesign/notarytool/appimagetool/dpkg-deb.

**Spec:** `docs/superpowers/specs/2026-12-19-m5-perf-platforms-design.md` (D1–D10), `docs/00-product.md` (§Бюджеты ресурсов), `docs/07-platform.md`, `docs/08-quality.md`, `docs/02-ui-spec.md` §6, `docs/09-roadmap.md` §M5.

## Global Constraints

- Коммиты: тема по-английски, остальное по-русски; один PR — одна задача, ≤ 400 non-doc строк; новые зависимости — отдельными коммитами с обоснованием в PR (INV-7).
- INV-1/INV-2: цвета/размеры/радиусы только из `ui::theme`; `cargo run -p xtask -- lint-tokens` зелёный.
- INV-3/INV-4: RT-колбэк не трогаем (изменения в `audio/callback.rs` вне M5 без отдельного решения); медиа-колбэки не блокируют UI — только канал + `request_repaint`, UI забирает `try_recv`.
- INV-5: источник истины — `AppState`; медиа-бэкенды получают снимки состояния, но не владеют им.
- INV-6: `unsafe` — только после одобрения открытого решения 2 спеки, только в `app/src/media/{windows,macos}.rs`, с `// SAFETY:`; линт workspace `unsafe_code` меняется `forbid` → `deny` отдельным коммитом и ADR-0027.
- INV-7: `zbus`, `windows`, `raw-window-handle`, `objc2`, `objc2-foundation`, `block2` — отдельными коммитами, каждый с обоснованием; новых тяжёлых зависимостей, кроме них, нет; `serde_json`/`image` в `xtask`/`app` не добавляем.
- INV-8: медиа-сервисы — локальные системные API (D-Bus/COM/ObjC), сетевых вызовов нет.
- INV-9: новых пользовательских строк нет; ошибки/логи — `tracing`, не UI; если появится строка интерфейса — ключи в `ru.toml` и `en.toml`, `cargo run -p xtask -- lint-i18n` зелёный.
- INV-11: запись — только в каталог конфигурации и по явному действию; упаковочные скрипты пишут только в `target/` и переданный каталог артефактов; в измерительных процедурах конфиг-каталог подменяется временным (`APPDATA`/`XDG_CONFIG_HOME`), пользовательский `config.toml` не трогается.
- INV-12: пороги `docs/08-quality.md` §3 и `00-product.md` не меняются без ADR; тесты `ui/benches/*`, `library/benches/*`, `audio/benches/*`, `audio/tests/no_alloc.rs` не удаляются и не ослабляются.
- Гейты после каждой задачи: `cargo fmt --all --check`; clippy `--target-dir D:/cargo-target/clean -- -D warnings`; тесты `--target-dir D:/cargo-target/clean -j 2`; `xtask lint-tokens`, `lint-i18n`; `cargo run -p xtask --target-dir D:/cargo-target/clean -- plan-check`.
- Снимок плана M3-1: после правок `app/src/{draw,audio_client,state,window,main,lib}.rs`, `app/src/layout.rs`, `app/Cargo.toml` и др. — `cargo fmt --all`, затем `python .superpowers/sdd/2026-12-17-m3-1-eq-dsp/sync_plan.py . 7 <файлы>` и `plan-check`.
- Файлы репозитория в CRLF (в индексе LF): после `write_file`/`edit_file`/`cargo fmt` приводить изменённые `.rs`/`.md` к CRLF python-скриптом (`replace(b'\r\n', b'\n').replace(b'\n', b'\r\n')`); `Cargo.lock` — LF.
- Команды локально — `unsandboxed: true` с причиной; push — `GIT_TERMINAL_PROMPT=0 git push ...` с `timeout_ms`; PowerShell-скрипты `.superpowers` не запускать параллельно.
- M5-3 ручная проверка Wayland/HiDPI и M5-4 чистая ВМ — на владельце/CI; в PR указывать, что проверено руками, а что — нет.
- Открытые решения `docs/superpowers/specs/2026-12-19-m5-perf-platforms-design.md` §5 закрыты владельцем 19.12.2026: шесть ресурсных метрик считаются, RSS при превышении — ADR-0028; узкий `unsafe` в `app/src/media/{windows,macos}.rs` одобрен; медиа-виджет без seek/громкости; иконка — заглушка; подписей нет (условные шаги); Windows/Linux x86_64 + macOS universal; ручная проверка Wayland/HiDPI — на владельце.

## Review Focus

1. **Медиа-API недоступны или падают** (нет D-Bus сессии, SMTC не создался, macOS без MediaPlayer): приложение запускается и работает как раньше; инициализация пишет один `tracing::warn!`, действие не паникует. Тест: `MediaService` с бэкендом, возвращающим ошибку/пустой poll, — no-op и `apply_action` не требует бэкенда.
2. **Медиа-клавиша на спящем приложении или в фоне**: колбэк будит UI через `request_repaint`, действие применяется на следующем кадре; Play/Pause в `Stopped` запускает текущий/первый трек; двойное быстрое нажатие не теряет и не инвертирует состояние дважды. Тест: `MediaService::with_backend` с очередью действий → `poll` отдаёт их по одному, `apply_action` из `Stopped` → `Load`, из `Playing` → `Pause`.
3. **Wayland и позиция окна**: на Wayland не отправляется `OuterPosition`, `x/y` не перезаписываются, размер плейлиста сохраняется; старые `x/y` из X11 не стираются; `ensure_on_screen`/`about_position` не двигают окна. Тест: `layout::display_supports_positions` (RawDisplayHandle::Wayland → false) и `layout::saved_position(..., false)`/`placement(..., false)` не возвращают позицию.
4. **Дробный масштаб 125/150/200 %**: размеры окон вверх до целого физического пикселя, позиции/ресайз/стек кратны 1/pp; минимальный размер не уменьшается; при `pp = 1.0` прежние числа не изменились. Тесты `app/tests/layout.rs` на `pp = 1.25, 1.5, 2.0`.
5. **Упаковка на чистой системе**: Windows без Visual C++ Redistributable (статический CRT), путь установки с пробелами/кириллицей; macOS universal бинарь запускается на Intel и Apple Silicon, Gatekeeper при подписи; Linux AppImage запускается без FUSE (`--appimage-extract-and-run`) и `.deb` ставится `apt install ./…`; отсутствие секретов подписи не ломает сборку. Проверка — CI-джоб `package` и ручной чек-лист в PR.

---

### Task 1: `xtask bench-start` и `StartupProbe`

**Files:**
- Create: `app/src/startup.rs`
- Create: `xtask/src/bench_start.rs`
- Modify: `app/src/lib.rs`, `app/src/main.rs`, `app/src/window.rs`, `xtask/src/lib.rs`, `xtask/src/main.rs`, `docs/08-quality.md` (§7)

**Interfaces:**
- Consumes: `PlayerApp::new` (`app/src/window.rs`), `workspace_root()` (`xtask/src/lib.rs`).
- Produces:
  - `app::startup::StartupProbe`:
    - `pub fn new(started: Instant, report: Option<PathBuf>) -> Self`
    - `pub fn from_env(started: Instant) -> Self` — читает `SLATE_STARTUP_REPORT`; пустое/недоступное значение = `None`.
    - `pub fn poll(&mut self, ctx: &egui::Context)` — при первом вызове с `Some(path)` пишет `elapsed.as_secs_f64() * 1000.0` в файл и шлёт `ViewportCommand::Close`; повторные вызовы ничего не делают.
  - `PlayerApp::new(cc: &CreationContext<'_>, config: Config, config_path: Option<PathBuf>, started_at: Instant) -> Self` — добавляется параметр; `main.rs` фиксирует `let started = Instant::now();` первым действием и передаёт его.
  - `xtask::bench_start`:
    - `pub const BUDGET_MS: f64 = 300.0;`
    - `pub fn median(values: &mut [f64]) -> Option<f64>`
    - `pub fn resolve_exe(root: &Path, explicit: Option<&Path>) -> Result<PathBuf, String>`
    - `pub struct StartupReport { pub runs: Vec<f64>, pub median: f64 }`
    - `pub fn run(exe: &Path, runs: usize) -> Result<StartupReport, String>`
    - `pub fn render_report(report: &StartupReport) -> String` — строки прогонов, медиана, вердикт «в пределах» / «превышение».
    - CLI: `cargo run -p xtask -- bench-start [--exe <path>] [--runs <N>]`; код 1 при превышении или ошибке запуска.

- [ ] **Step 1: Написать падающие тесты**

В `xtask/src/bench_start.rs` (модуль `tests`):
- `median_of_odd_runs` — `median(&mut [180.0, 120.0, 150.0]) == Some(150.0)`;
- `median_of_even_runs` — `median(&mut [100.0, 200.0]) == Some(150.0)`;
- `median_of_empty_is_none`;
- `resolve_exe_prefers_explicit` — временный каталог с файлом `bin/gladplayer-app.exe`/`gladplayer-app` (по ОС) и явным путём;
- `render_report_marks_overrun` — медиана `350.0` → в строке есть «превышение», медиана `120.0` → «в пределах».

В `app/src/startup.rs` (модуль `tests`):
- `probe_writes_milliseconds_once` — временный путь, `StartupProbe::new(Instant::now() - Duration::from_millis(50), Some(path))`, `ctx = egui::Context::default()`, два вызова `poll`; файл содержит одно число > 0, после повторного вызова содержимое не меняется.
- `probe_without_report_is_noop` — `poll` не паникует и не создаёт файлов.

- [ ] **Step 2: Запустить тесты — убедиться, что падают**

Run: `cargo test -p xtask bench_start --target-dir D:/cargo-target/clean -j 2`
Expected: ошибка компиляции — модуля/функций нет.

- [ ] **Step 3: Реализовать `StartupProbe` и `bench_start`**

- `app/src/startup.rs`: `StartupProbe` хранит `started`, `report: Option<PathBuf>`, `reported: bool`; запись — `std::fs::write(path, format!("{ms:.3}\n"))`; `SLATE_STARTUP_REPORT` читается через `std::env::var_os`, путь пустой/относительный игнорируется с `tracing::warn!`.
- `main.rs`: `let started = Instant::now();` до `tracing_subscriber`; передать в `PlayerApp::new` через замыкание `eframe::run_native`.
- `window.rs`: поле `startup: StartupProbe` в `PlayerApp`; в начале `update` вызвать `self.startup.poll(ctx)` до отрисовки.
- `xtask/src/bench_start.rs`: `run` создаёт `target/tmp/startup-<pid>-<n>.txt`, запускает `Command::new(exe).env("SLATE_STARTUP_REPORT", &path)` (унаследованные env сохраняются), ждёт `status()`, читает/парсит `f64`, удаляет файл; медиана сортирует копию; `render_report` печатает «метрика startup: X мс, порог Y мс — …».
- `xtask/src/main.rs`: разобрать `bench-start`, `--exe`, `--runs` (по умолчанию 10; `0` → ошибка), вывести usage-строку команды.
- `docs/08-quality.md` §7: добавить `SLATE_STARTUP_REPORT=<path>` в список флагов с описанием: пишет время от входа в `main` до первого кадра и закрывает приложение.

- [ ] **Step 4: Запустить тесты и команду**

Run: `cargo test -p xtask bench_start --target-dir D:/cargo-target/clean -j 2`, `cargo test -p gladplayer-app startup --target-dir D:/cargo-target/clean -j 2`, `cargo run -p xtask --target-dir D:/cargo-target/clean -- bench-start --runs 3`
Expected: тесты PASS; команда печатает три прогона и медиану (для ручной проверки нужен собранный release-бинарник; в PR указать, какой exe использовался).

- [ ] **Step 5: Commit**

```bash
git add app/src/startup.rs app/src/lib.rs app/src/main.rs app/src/window.rs xtask/src/bench_start.rs xtask/src/lib.rs xtask/src/main.rs docs/08-quality.md
git commit -m "feat(xtask): add startup benchmark"
```

---

### Task 2: `xtask bench-report`, CI-джоб `bench` и устранение расхождений в документах

**Files:**
- Create: `xtask/src/bench_report.rs`
- Modify: `xtask/src/lib.rs`, `xtask/src/main.rs`, `.github/workflows/ci.yml`, `docs/08-quality.md` (§3, §8), `docs/00-product.md`, `docs/03-architecture.md` (§1), `docs/07-platform.md` (§4)

**Interfaces:**
- Consumes: `workspace_root()`; выходные файлы Criterion `<dir>/criterion/<bench>/new/estimates.json`.
- Produces:
  - `xtask::bench_report`:
    - `pub struct Budget { pub name: &'static str, pub budget_ms: f64, pub source: &'static str }`
    - `pub const BUDGETS: &[Budget]` — 9 критериев из `docs/08-quality.md` §3: `frame_playlist_50k` 1.0, `scroll_50k` 1.2, `filter_50k` 40.0, `tags_50k` 50.0, `import_10k` 400.0, `eq_10band` 4.0, `spectrum_1s` 20.0, `resample_44_48` 6.0, `audio_callback` 5.6 (для `audio_callback` учесть, что Criterion печатает на кадр/блок; порог указан в мс — сравнивать `mean` в мс).
    - `pub fn mean_ms(json: &str) -> Option<f64>` — извлекает `mean.point_estimate` (в наносекундах → делит на 1e6).
    - `pub struct Measurement { pub name: String, pub measured_ms: Option<f64>, pub budget_ms: f64, pub passed: bool }`
    - `pub fn collect(criterion_dir: &Path) -> Result<Vec<Measurement>, String>` — отсутствующий каталог/файл/нечисловое значение → ошибка с именем метрики; ищет `<criterion_dir>/<name>/new/estimates.json`.
    - `pub fn render_markdown(measurements: &[Measurement]) -> String`.
    - `pub fn run(dir: Option<&Path>, out: Option<&Path>) -> Result<String, String>`
    - CLI: `cargo run -p xtask -- bench-report [--dir <criterion-dir>] [--out <file>]`; по умолчанию dir — `workspace_root()/target/criterion`.

- [ ] **Step 1: Написать падающие тесты**

В `xtask/src/bench_report.rs`:
- `mean_point_estimate_ignores_other_fields` — JSON с `"mean":{"point_estimate":2099559.3,...}` и `"median":{"point_estimate":...}` → `mean_ms == Some(2.0995593)` (допуск 1e-6);
- `missing_metric_is_an_error` — пустой временный каталог → `collect` возвращает `Err` с именем первой метрики;
- `budgets_match_quality_doc` — `BUDGETS` содержит ровно 9 имён и пороги 1.0/1.2/40.0/50.0/400.0/4.0/20.0/6.0/5.6;
- `render_marks_pass_and_overrun` — при `measured_ms = Some(5.0)` и бюджете 4.0 строка содержит «превышение», при 2.0 — «в пределах».

- [ ] **Step 2: Запустить тесты — убедиться, что падают**

Run: `cargo test -p xtask bench_report --target-dir D:/cargo-target/clean -j 2`
Expected: ошибка компиляции.

- [ ] **Step 3: Реализовать `bench-report`**

- Разбор `estimates.json` без `serde`: найти `"mean"` → ближайший после него `"point_estimate"` (до следующей `}` или `"median"`), распарсить `f64`; тест на реальном фрагменте Criterion 0.5.
- `collect`: для каждой записи `BUDGETS` читать `<criterion_dir>/<name>/new/estimates.json`; для `frame_playlist_50k`/`scroll_50k` Criterion пишет также `_frame`-величину — она не браться (имя функции отдельное, но в `BUDGETS` только базовое).
- `render_markdown`: таблица `| Метрика | Измерено, мс | Бюджет, мс | Вердикт |`; «в пределах»/«превышение».
- `xtask/src/main.rs`: регистрация команды и usage; код 0 при успешном чтении даже с превышением (отчёт, а не гейт), 1 при ошибке чтения/отсутствии файла.

- [ ] **Step 4: CI-джоб `bench` и документация**

- `.github/workflows/ci.yml`, джоб `bench`: заменить `cargo bench --workspace --no-run` на `cargo bench --workspace`, затем шаг `cargo run -p xtask -- bench-report --out target/bench-report.md` и `actions/upload-artifact@v4` (`name: bench-report`, `path: target/bench-report.md`); джоб остаётся отчётным (не валит PR на превышении порога, но валит на ошибке сборки/чтения).
- `docs/00-product.md`: в строке «Время на открытие 10 000» заменить `xtask bench-scan` на `library/benches/import.rs` (`import_10k`).
- `docs/08-quality.md` §8: заменить абзац про `xtask bench-compare` на процесс: `cargo bench --workspace -- --save-baseline prev` (эталон), далее `cargo bench --workspace -- --baseline prev` для сравнения, плюс `xtask bench-report` и отчёт в `docs/reports/`; §3: пометить, что `startup` измеряется `xtask bench-start` медианой 10 прогонов, а не Criterion.
- `docs/03-architecture.md` §1: в списке команд `xtask` указать `bench-start`, `bench-report` (добавить `package` в задаче 10).
- `docs/07-platform.md` §4: строку `bench` описать фактически: ubuntu, `cargo bench --workspace`, отчёт-артефакт `bench-report.md`; ручные RSS/CPU — по процедуре `docs/08-quality.md` §3.1.

- [ ] **Step 5: Запустить тесты/линтеры и commit**

Run: `cargo test -p xtask --target-dir D:/cargo-target/clean -j 2`; `cargo fmt --all --check`; `cargo run -p xtask --target-dir D:/cargo-target/clean -- lint-tokens`; `lint-i18n`
Expected: PASS.

```bash
git add xtask/src/bench_report.rs xtask/src/lib.rs xtask/src/main.rs .github/workflows/ci.yml docs/08-quality.md docs/00-product.md docs/03-architecture.md docs/07-platform.md
git commit -m "feat(xtask): report benchmark budgets"
```

---

### Task 3: Замер бюджетов, отчёт и разрешение ADR-0010

**Files:**
- Create: `docs/reports/2026-12-19-m5-budgets.md`
- Modify: `docs/08-quality.md` (§3.1 — процедура измерения ресурсов)
- Возможно: `docs/adr/0028-rss-budget-revision.md` (если после замера порог меняется — по решению владельца, открытое решение 1)
- Возможно: исправления по результатам замера (отдельным коммитом в рамках задачи; файлы — по факту)

**Interfaces:**
- Consumes: `xtask bench-report`, `xtask bench-start` из задач 1–2; процедура измерения RSS/CPU через системные инструменты ОС; `SLATE_AUDIO_NULL=1`, `SLATE_THEME`, временный `APPDATA`/`XDG_CONFIG_HOME` для плейлиста 50 000 (пользовательский конфиг не трогается).
- Produces: отчёт `docs/reports/2026-12-19-m5-budgets.md` (таблица всех 10 бенчмарков + 6 ресурсных метрик с окружением/командами) и решение по RSS (выполнен бюджет / новый ADR).

- [ ] **Step 1: Добавить процедуру в документацию**

В `docs/08-quality.md` новый подраздел §3.1 «Ресурсные метрики (RSS/CPU)»: как измерять на каждой ОС (`Task Manager`/`Get-Process`; `pidstat -p <pid> 1 30` или `ps -o %cpu,rss`; `Activity Monitor`/`ps`), условия: release-сборка, пустой плейлист и плейлист 50 000 (временный конфиг-каталог с `session.json`, `APPDATA`/`XDG_CONFIG_HOME` подменяется на процесс), пауза ≥ 30 с для CPU простоя, воспроизведение с `SLATE_AUDIO_NULL=1` при недоступном устройстве (отмечается в отчёте), с EQ и без EQ. Явно: это ручная процедура, не CI-гейт; результат фиксируется в `docs/reports/` и PR.

- [ ] **Step 2: Снять измерения**

Run (в корне/воркридже, пути — по фактическому target-dir):
`cargo bench --workspace` → `cargo run -p xtask -- bench-report --dir <target-dir>/criterion --out target/bench-report.md`;
`cargo build --release -p gladplayer-app` → `cargo run -p xtask -- bench-start --exe <release-exe> --runs 10`;
шесть ресурсных метрик — по §3.1; записать окружение (ОС, CPU/RAM, профиль, дата).

- [ ] **Step 3: Свести отчёт и вердикты**

Создать `docs/reports/2026-12-19-m5-budgets.md`: таблица «метрика / порог / измерено / вердикт» для всех пунктов `docs/08-quality.md` §3 и шести строк `docs/00-product.md`; примечание о `startup` (медиана 10) и о ручных RSS/CPU; ссылки на команды. Если какая-то метрика вне бюджета: исследовать/исправить (если это код — отдельный коммит с тестом/бенчмарком, не ослабляя порог, INV-12), при RSS — по решению 1: либо снижение потребления, либо `docs/adr/0028-rss-budget-revision.md` (новый ADR со ссылкой на 0010, измеренным полом и новыми порогами), затем обновить `docs/00-product.md` и `docs/08-quality.md`.

- [ ] **Step 4: Проверка**

Run: `cargo fmt --all --check`; `cargo test --workspace --target-dir D:/cargo-target/clean -j 2`; `cargo run -p xtask --target-dir D:/cargo-target/clean -- lint-tokens`; `lint-i18n`; `plan-check`
Expected: PASS; отчёт заполнен, все строки имеют вердикт.

- [ ] **Step 5: Commit**

```bash
git add docs/reports/2026-12-19-m5-budgets.md docs/08-quality.md docs/00-product.md [изменённые файлы/ADR]
git commit -m "docs(quality): record the m5 budget measurements"
```

---

### Task 4: Общая модель медиауправления и транспортные действия

**Files:**
- Create: `app/src/media/mod.rs`
- Modify: `app/src/lib.rs`, `app/src/audio_client.rs`, `app/src/draw.rs`, `app/src/window.rs`
- Test: `app/src/media/mod.rs` (`#[cfg(test)]`), `app/src/audio_client.rs` (`#[cfg(test)]`), новый `app/tests/media.rs`

**Interfaces:**
- Consumes: `AudioClient`, `AppState`, `Playlist::next_index/prev_index/set_current`, `PlaybackPolicy`, `load_current`, `stop_playback`.
- Produces:
  - в `app/src/audio_client.rs`:
    - `pub fn toggle_play(client: &mut AudioClient, state: &mut AppState)`
    - `pub fn stop_playback(client: &mut AudioClient, state: &mut AppState)` (перенос из `draw.rs`)
    - `pub fn play(client: &mut AudioClient, state: &mut AppState)` — возобновляет с паузы или грузит текущий/первый трек из `Stopped`
    - `pub fn pause(client: &mut AudioClient, state: &mut AppState)` — `Pause` только из `Playing`
    - `pub fn skip_next(client: &mut AudioClient, state: &mut AppState) -> bool`
    - `pub fn skip_previous(client: &mut AudioClient, state: &mut AppState) -> bool`
  - в `app/src/media/mod.rs`:
    - `pub enum MediaAction { PlayPause, Play, Pause, Stop, Next, Previous }` (`Clone, Copy, Debug, PartialEq, Eq`)
    - `pub struct MediaSnapshot { pub title: String, pub artist: Option<String>, pub album: Option<String>, pub duration: Option<Duration>, pub position: Duration, pub playing: bool, pub can_next: bool, pub can_previous: bool }` (`Clone, Debug, PartialEq`)
    - `pub trait MediaBackend: Send { fn publish(&mut self, snapshot: &MediaSnapshot); fn actions(&mut self) -> Vec<MediaAction>; }`
    - `pub struct MediaService`:
      - `pub fn new(cc: &eframe::CreationContext<'_>) -> Self` — вызывает `platform::start(cc)`; ошибка/нет бэкенда → no-op + `tracing::warn!`;
      - `pub fn with_backend(backend: Box<dyn MediaBackend>) -> Self` — для тестов;
      - `pub fn poll(&mut self) -> Vec<MediaAction>`;
      - `pub fn publish_if_changed(&mut self, snapshot: MediaSnapshot)` — сравнивает с последним; шлёт в бэкенд только изменившийся (позиция сравнивается с точностью до секунды, чтобы не слать каждый кадр);
    - `pub fn snapshot(state: &AppState) -> MediaSnapshot`;
    - `pub fn apply_action(client: &mut AudioClient, state: &mut AppState, action: MediaAction)`;
    - `fn platform::start(cc: &eframe::CreationContext<'_>) -> Result<Box<dyn MediaBackend>, String>` — в этой задаче заглушка `Ok(Box::new(NullBackend))`; реальные бэкенды в задачах 5–7.

- [ ] **Step 1: Написать падающие тесты**

`app/src/audio_client.rs`:
- `skip_next_moves_to_the_next_track_and_loads_it` — плейлист из двух треков, текущий первый, `AudioClient::new_null()`, `skip_next == true`, `current` второй, в отправленных командах есть `Load` для второго;
- `skip_next_at_the_end_does_nothing` — `RepeatMode::Off`, последний трек → `false`, текущий не изменился;
- `skip_previous_uses_history_in_shuffle` — shuffle + переходы, `skip_previous` возвращает прежний трек;
- `toggle_play_from_stopped_loads_current` — `Stopped` → `Load`, `Playing` → `Pause`, `Paused` → `Play` (проверка команд через `sent_commands()`);
- `play_is_idempotent_and_pause_only_stops_playing` — `play` из `Playing` ничего не шлёт, `pause` из `Paused`/`Stopped` ничего не шлёт.

`app/tests/media.rs`:
- `media_actions_apply_to_transport` — `apply_action` для `PlayPause`/`Play`/`Pause`/`Next`/`Previous`/`Stop` меняет `AppState.transport`/`current` как кнопки;
- `media_snapshot_takes_metadata_from_the_current_track` — title/artist/album/duration/playing/can_next/can_previous;
- `media_service_polls_backend_actions_in_order` — бэкенд-подделка с очередью `[PlayPause, Next]`: первый `poll` даёт их, второй — пусто;
- `media_service_publishes_only_changes` — подсчёт вызовов `publish` в подделке: одинаковый снимок дважды → один вызов, смена позиции на < 1 с не публикуется, смена трека/состояния — публикуется;
- `media_service_without_backend_does_not_panic` — `MediaService::new` недоступен в тесте без `CreationContext`; проверить, что `platform::start_error`/`NullBackend` no-op; `publish_if_changed` и `poll` безопасны.

- [ ] **Step 2: Запустить тесты — убедиться, что падают**

Run: `cargo test -p gladplayer-app media --target-dir D:/cargo-target/clean -j 2`
Expected: ошибка компиляции — модуля/функций нет.

- [ ] **Step 3: Реализовать перенос политики и модуль**

- Перенести `toggle_play` и `stop_playback` из `draw.rs` в `audio_client.rs`; в `draw.rs` вызывать их.
- `skip_next`: `state.prune_play_next()`; если `play_next.front()` есть — взять его, иначе `next_index(state)` → индекс → id; `set_current(id)`, `prune_play_next()`, `load_current(client, state)`, `true`; нет id → `false`.
- `skip_previous`: `prev_index(&state.policy)` → id → `set_current(id)`, `load_current`, `true`; нет → `false` (история меняется самим `set_current`).
- `MediaSnapshot::from_state`/`snapshot`: `playlist.current()`, `duration` (у текущего трека), `position`, `playing = transport == Playing`, `can_next = next_index(state).is_some()`, `can_previous = prev_index(&state.policy).is_some()`.
- `MediaService`: поля `backend: Option<Box<dyn MediaBackend>>`, `last: Option<MediaSnapshot>`; `publish_if_changed` сравнивает снимки (позицию — по `as_secs()`), обновляет `last` и вызывает `publish`.
- `window.rs`: поле `media: MediaService`; в `PlayerApp::new` создать `MediaService::new(cc)`; в `update` после насоса `client.pump` применить `for action in self.media.poll() { media::apply_action(&mut client, &mut state, action); }`; после событий/состояния собрать/опубликовать снимок (`media.publish_if_changed(media::snapshot(&state))`); на смену языка/метаданных не завязано.

- [ ] **Step 4: Запустить тесты и гейты**

Run: `cargo test -p gladplayer-app --target-dir D:/cargo-target/clean -j 2`; `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --target-dir D:/cargo-target/clean -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add app/src/media app/src/lib.rs app/src/audio_client.rs app/src/draw.rs app/src/window.rs app/tests/media.rs
git commit -m "feat(media): add the shared media control model"
```

---

### Task 5: ADR-0027 и Linux-бэкенд MPRIS (`zbus`)

**Files:**
- Create: `docs/adr/0027-platform-media-controls.md`
- Modify: `app/Cargo.toml` (target linux `zbus = "5.13.2"`), `app/src/media/mod.rs`, `app/src/media/linux.rs` (новый)
- Test: `app/src/media/linux.rs` (`#[cfg(target_os = "linux", test)]` — чистые функции)

**Interfaces:**
- Consumes: `MediaBackend`, `MediaSnapshot`, `MediaAction`, `egui::Context`.
- Produces:
  - ADR-0027 (шаблон `AGENTS.md` §4): контекст (медиаклавиши ОС, `egui-winit` их не доставляет), решение (официальные биндинги: `zbus` Linux, `windows` Windows, `objc2`+`block2` macOS; узкий `unsafe` только в двух модулях; смена `unsafe_code: forbid -> deny`), следствия (новые прямые зависимости, все уже в `Cargo.lock`; Linux без `libdbus`; SAFETY-комментарии), альтернативы (`souvlaki`/безопасная обёртка, локальные клавиши только, свой FFI), вес/лицензии/порог 200 КБ по факту сборки (измерить `.rlib`/дерево на доступной платформе, приложить числа в PR; если число > 200 КБ — это тот ADR, который покрывает превышение).
  - `app/src/media/linux.rs`:
    - `pub fn start(ctx: &egui::Context) -> Result<Box<dyn MediaBackend>, String>`
    - внутренние структуры `MprisRoot` / `MprisPlayer` с `#[zbus::interface]`; общий `Arc<Mutex<Option<MediaSnapshot>>>`; канал `Sender<MediaAction>`; блокирующий поток `zbus::blocking::Connection::session()`, `object_server().at("/org/mpris/MediaPlayer2", ...)`, `request_name("org.mpris.MediaPlayer2.gladplayer")`.
    - методы MPRIS: `PlayPause` → `MediaAction::PlayPause`, `Play` → `MediaAction::Play`, `Pause` → `MediaAction::Pause`, `Stop` → `MediaAction::Stop`, `Next` → `MediaAction::Next`, `Previous` → `MediaAction::Previous` (D4); `toggle_play` остаётся для `PlayPause`.
    - `MediaBackend::publish`: обновить снимок и попросить поток MPRIS разослать `PropertiesChanged` (через канал команд во внутренний поток или `zbus` `object_server` notification; конкретный механизм — `connection.emit_signal`/`PropertiesChanged`); `Position` читается из снимка (микросекунды).
    - `MediaBackend::actions`: `try_recv` из канала действий; каждый метод MPRIS/клавиша шлёт `MediaAction` и вызывает `ctx.request_repaint()`.
  - `app/src/media/mod.rs`: в `platform::start` для `target_os = "linux"` вызвать `linux::start(cc.egui_ctx)`; иначе заглушка.
  - `metadata` MPRIS: `HashMap<String, OwnedValue>` с ключами `xesam:title`, `xesam:artist` (`Array<String>`/vector), `xesam:album`, `mpris:length` (`i64` микросекунды); тест `mpris_metadata_maps_snapshot_fields` (функция построения словаря от `MediaSnapshot`).

- [ ] **Step 1: Написать тесты**

`app/src/media/linux.rs`:
- `mpris_metadata_maps_snapshot_fields` — снимок с title/artist/album/duration → словарь содержит нужные ключи и микросекунды;
- `mpris_button_maps_to_media_action` — сопоставление названий методов/кнопок (`PlayPause`/`Play`/`Pause`/`Stop`/`Next`/`Previous`) → одноимённый `MediaAction`;
- `position_is_reported_in_microseconds` — `Duration::from_millis(1500)` → `1_500_000`.

- [ ] **Step 2: Запустить тесты — убедиться, что падают**

Run: на Linux/CI `cargo test -p gladplayer-app media::linux --target-dir D:/cargo-target/clean -j 2` (на Windows тест compile-gated; тесты-функции проверить на Linux CI)
Expected: ошибка компиляции/нет модуля.

- [ ] **Step 3: ADR и зависимость отдельными коммитами**

- Создать `docs/adr/0027-platform-media-controls.md`; если решение 2 ещё не одобрено — не начинать задачу 6–7, но ADR можно вынести в PR задачи 5 после одобрения.
- Отдельный коммит `build(app): add zbus` с изменением `app/Cargo.toml` (target linux) и обоснованием в PR; `cargo deny check` зелёный (лицензия MIT, версия уже в `Cargo.lock`).

- [ ] **Step 4: Реализовать `linux.rs` и подключить**

- Определить `#[zbus::interface(name = "org.mpris.MediaPlayer2")]` и `#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]`; свойства через `#[zbus(property)]`; методы шлют действие в канал и будят UI; `publish` обновляет `Arc<Mutex<...>>` и уведомляет D-Bus поток (например, канал `Sync`-команд с `zbus` `object_server`/`emit_signal`).
- Ошибка подключения к шине/имени — `Err(String)`, `MediaService` пишет `warn!` и работает без медиа-сервиса.
- Потоковая модель: отдельный `std::thread`, не блокирует UI (INV-4); завершение — по `Drop` или по завершении процесса (поток detached, без join в `Drop` UI-потока).

- [ ] **Step 5: Тесты, сборка и commit**

Run: `cargo test -p gladplayer-app --target-dir D:/cargo-target/clean -j 2`; на Linux (CI) `cargo test -p gladplayer-app media::linux`; `cargo clippy --workspace --all-targets --target-dir D:/cargo-target/clean -- -D warnings`; `cargo deny check`
Expected: PASS.

```bash
git add docs/adr/0027-platform-media-controls.md
git commit -m "docs(adr): document the platform media bindings"
git add app/Cargo.toml Cargo.lock
git commit -m "build(app): add zbus"
git add app/src/media/mod.rs app/src/media/linux.rs
git commit -m "feat(media): add the mpris backend"
```

---

### Task 6: Windows SMTC

**Files:**
- Create: `app/src/media/windows.rs`
- Modify: `Cargo.toml` (линт `unsafe_code = "deny"`, если решение 2 одобрено), `app/Cargo.toml` (target windows deps `windows = "0.61.3"` с фичами, `raw-window-handle = "0.6"`), `app/src/media/mod.rs`

**Interfaces:**
- Consumes: `MediaBackend`, `MediaSnapshot`, `MediaAction`, `eframe::CreationContext<'_>` (`HasWindowHandle`/`HasDisplayHandle`), `raw_window_handle::HasWindowHandle`, `RawWindowHandle::Win32`.
- Produces:
  - `app/src/media/windows.rs`:
    - `pub fn start(ctx: &egui::Context, window: RawWindowHandle) -> Result<Box<dyn MediaBackend>, String>`
    - `fn button_action(button: SystemMediaTransportControlsButton) -> Option<MediaAction>`
    - `SmtcBackend` хранит `SystemMediaTransportControls` (Send+Sync), `Sender<MediaAction>`/receiver, `egui::Context`; `publish` обновляет `DisplayUpdater`/`MusicProperties`/`PlaybackStatus`/`UpdateTimelineProperties`; `ButtonPressed`-обработчик шлёт `MediaAction` и `ctx.request_repaint()`.
  - `app/src/media/mod.rs`: для `target_os = "windows"` получить `RawWindowHandle` из `cc.window_handle()` (метод трейта `HasWindowHandle`), при `RawWindowHandle::Win32` вызвать `windows::start(cc.egui_ctx, raw)`, иначе `Err`.
  - Все обращения к `ISystemMediaTransportControlsInterop::GetForWindow` и `HWND` — в `unsafe`-блоках с комментариями `// SAFETY:` (INV-6); `#[allow(unsafe_code)]` на модуле `windows.rs`; в описании PR — упоминание `unsafe`.

- [ ] **Step 1: Тесты**

В `windows.rs` (модуль `tests`):
- `smtc_buttons_map_to_actions` — `Play` → `Play`, `Pause` → `Pause`, `Stop` → `Stop`, `Next` → `Next`, `Previous` → `Previous`, `Record/FastForward/Rewind` → `None`;
- `timeline_uses_duration_and_position` — чистая функция формирования `(start, end, pos)` из `MediaSnapshot` (если вынести);
- `metadata_fields_are_empty_safe` — снимок без artist/album не паникует, ставит только title.

- [ ] **Step 2: Запустить тесты — убедиться, что падают**

Run: `cargo test -p gladplayer-app media::windows --target-dir D:/cargo-target/clean -j 2` (на Windows; в CI на windows-джобе)
Expected: ошибка компиляции/не найден модуль.

- [ ] **Step 3: Зависимости и линт отдельными коммитами**

- После одобрения решения 2: отдельный коммит `build: deny unsafe except media backends` — `[workspace.lints.rust] unsafe_code = "deny"`, `app/src/media/windows.rs` (и позже `macos.rs`) получают `#[allow(unsafe_code)]`; PR отмечает каждый `unsafe` (INV-6).
- Отдельный коммит `build(app): add windows smtc bindings`: `raw-window-handle = "0.6"` (общая зависимость `app`), `windows = { version = "0.61.3", features = ["Media", "Foundation", "Win32_System_WinRT", "Win32_Foundation"] }` под `cfg(target_os = "windows")`; обоснование/вес/лицензии в PR/ADR-0027.

- [ ] **Step 4: Реализовать бэкенд**

- Из `RawWindowHandle::Win32(handle)` построить `HWND(handle.hwnd.get() as *mut c_void)` (Windows `windows::Win32::Foundation::HWND`); получить `ISystemMediaTransportControlsInterop` через `windows::core::factory::<...>`/`RoGetActivationFactory` (безопасные обёртки `windows` crate), затем `unsafe { interop.GetForWindow::<SystemMediaTransportControls>(hwnd) }`; при ошибке вернуть `Err` (не паника).
- Включить `IsEnabled=true`, `IsPlayEnabled`, `IsPauseEnabled`, `IsNextEnabled`, `IsPreviousEnabled`, `IsStopEnabled`; подписаться на `ButtonPressed` через `TypedEventHandler::new`; в обработчике сопоставить кнопку, отправить `MediaAction`, вызвать `request_repaint`.
- `publish`: `DisplayUpdater` → `Type = MediaPlaybackType::Music`; `MusicProperties` — `set_Title`, `set_Artist`, `set_AlbumTitle` (пустые строки допустимы); `Update()`; `SetPlaybackStatus(Playing/Paused/Stopped)`; `UpdateTimelineProperties` с длительностью/позицией (`TimeSpan` в 100-нс единицах `Duration::from_secs...`).
- Все методы `windows` — безопасные; `unsafe` только на `GetForWindow` (и, если API требует `HWND` как raw), с `// SAFETY:`.

- [ ] **Step 5: Тесты, сборка, commit**

Run: `cargo test -p gladplayer-app media::windows --target-dir D:/cargo-target/clean -j 2` (Windows); `cargo check -p gladplayer-app --target x86_64-pc-windows-msvc`; `cargo clippy --workspace --all-targets --target-dir D:/cargo-target/clean -- -D warnings`
Expected: PASS; ручная проверка медиаклавиш на Windows — в PR (Play/Pause/Next/Prev в системном виджете и клавишами).

```bash
git add Cargo.toml app/src/media/windows.rs app/Cargo.toml Cargo.lock app/src/media/mod.rs
git commit -m "feat(media): add the windows smtc backend"
```

---

### Task 7: macOS `MPRemoteCommandCenter` + `MPNowPlayingInfoCenter`

**Files:**
- Create: `app/build.rs`, `app/src/media/macos.rs`
- Modify: `app/Cargo.toml` (target macos deps `objc2 = "0.6.5"`, `objc2-foundation = "0.3.2"`, `block2 = "0.6.2"`), `app/src/media/mod.rs`, `docs/adr/0027-platform-media-controls.md` (если нужны уточнения по весу — до принятия; после принятия не редактировать)

**Interfaces:**
- Consumes: `MediaBackend`, `MediaSnapshot`, `MediaAction`, `eframe::CreationContext`.
- Produces:
  - `app/build.rs`: на `target_os = "macos"` `println!("cargo:rustc-link-lib=framework=MediaPlayer");` (без unsafe; `build.rs` — безопасный код).
  - `app/src/media/macos.rs`:
    - `pub fn start(ctx: &egui::Context) -> Result<Box<dyn MediaBackend>, String>`
    - `MacBackend`: `MPRemoteCommandCenter::sharedCommandCenter()`; для `playCommand`, `pauseCommand`, `togglePlayPauseCommand`, `stopCommand`, `nextTrackCommand`, `previousTrackCommand` — `addTargetWithHandler:` с `block2::RcBlock::new` (или `StackBlock`), который отправляет `MediaAction` в канал и вызывает `ctx.request_repaint()`; `publish` обновляет `MPNowPlayingInfoCenter::defaultCenter().setNowPlayingInfo(...)` словарём с ключами `MPMediaItemPropertyTitle`, `MPMediaItemPropertyArtist`, `MPMediaItemPropertyAlbumTitle`, `MPMediaItemPropertyPlaybackDuration`, `MPNowPlayingInfoPropertyElapsedPlaybackTime`, `MPNowPlayingInfoPropertyPlaybackRate` (0/1).
  - `app/src/media/mod.rs`: для `target_os = "macos"` вызвать `macos::start(cc.egui_ctx)`.
  - Все `unsafe`-вызовы `msg_send!`/создание блоков/удаление target — только в `macos.rs` с `#[allow(unsafe_code)]` и `// SAFETY:`; при ошибке инициализации — `Err(String)` и warn в `MediaService`.

- [ ] **Step 1: Тесты**

В `macos.rs` (модуль `tests`, `#[cfg(target_os = "macos")]`):
- `now_playing_info_maps_snapshot_fields` — снимок с title/artist/album/duration/position/playing → словарь содержит все ключи и корректные типы (`NSString`/`NSNumber`), `playbackRate` 1.0/0.0;
- `command_selectors_are_expected` — проверка строковых имён селекторов (константы модуля) не меняются без теста.

- [ ] **Step 2: Запустить тесты — убедиться, что падают**

Run: `cargo test -p gladplayer-app media::macos --target-dir D:/cargo-target/clean -j 2` (на macOS/CI)
Expected: ошибка компиляции/нет модуля.

- [ ] **Step 3: Зависимости отдельными коммитами**

- `build(app): add objc2 media bindings` — target macos `objc2`, `objc2-foundation`, `block2` (версии из `Cargo.lock`), обоснование/вес/лицензии в PR (INV-7), `cargo deny check` зелёный.

- [ ] **Step 4: Реализовать бэкенд и подключить**

- Найти классы `MPRemoteCommandCenter`, `MPNowPlayingInfoCenter` через `objc2::runtime::AnyClass::get` (безопасно? если метод unsafe — под `#[allow(unsafe_code)]`); `sharedCommandCenter`, `defaultCenter`; создание `NSMutableDictionary`/`NSString`/`NSNumber` через `objc2-foundation`; команды и блоки — через `msg_send!` с `// SAFETY:`.
- `MPNowPlayingInfoCenter` может требовать запуск в app bundle (M5-4); если в CLI запуск не работает — не паниковать, вернуть `Err`/warn.
- `Drop`/завершение: снять target-ы не обязательно (процесс умирает), но не паниковать при повторном `start`.

- [ ] **Step 5: Тесты, сборка и commit**

Run: на macOS `cargo test -p gladplayer-app media::macos --target-dir D:/cargo-target/clean -j 2`; `cargo check -p gladplayer-app --target aarch64-apple-darwin` (и x86_64); `cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS; ручная проверка на macOS — в PR (медиа-клавиши/пункт меню «Сейчас играет»).

```bash
git add app/build.rs app/Cargo.toml Cargo.lock app/src/media/macos.rs app/src/media/mod.rs
git commit -m "feat(media): add the macos remote command backend"
```

---

### Task 8: Раскладка окон на физической пиксельной сетке

**Files:**
- Modify: `app/src/layout.rs`, `app/src/window.rs`, `app/src/draw.rs`, `app/tests/layout.rs`

**Interfaces:**
- Consumes: `ctx.pixels_per_point()`.
- Produces:
  - `app/src/layout.rs`:
    - `pub fn snap_pixels(value: f32, pixels_per_point: f32) -> f32` (`(value * pp).round() / pp`, `pp <= 0` → `value`);
    - `pub fn round_up_pixels(value: f32, pixels_per_point: f32) -> f32` (`(value * pp).ceil() / pp`);
    - `pub fn window_size(kind: WindowKind, geometry: &WindowGeometry, pixels_per_point: f32) -> Vec2`;
    - `pub fn stack_layout(area: Rect, pixels_per_point: f32) -> Vec<(WindowKind, Pos2)>`;
    - `pub fn positions(geometry: &WindowGeometry, area: Rect, pixels_per_point: f32) -> Vec<(WindowKind, Pos2)>`;
    - `pub fn resize(window: Rect, edge: ResizeEdge, pointer: Pos2, minimum: Vec2, pixels_per_point: f32) -> ResizeResult`.
  - `window.rs`/`draw.rs`: вызовы получают `ctx.pixels_per_point()`; `about_position` и `resize_handles` — с `pp`; `track_geometry` сохраняет позицию/размер, округлённые `snap_pixels`/`round_up_pixels` по текущему `pp`.
  - Существующее поведение при `pp = 1.0` не меняется (`snap_pixels(v, 1.0) = v.round()` совпадает с `theme::snap`).

- [ ] **Step 1: Написать падающие тесты в `app/tests/layout.rs`**

- `stack_is_on_the_physical_pixel_grid_at_fractional_scales` — для `pp` из `[1.25, 1.5, 2.0]` у всех позиций `stack_layout(screen(), pp)` `(v * pp).fract().abs() < 1e-4`;
- `window_size_rounds_up_to_whole_physical_pixels` — `pp = 1.25`: `window_size(Player, ..., pp)` → `(width * pp).fract() == 0`, `width == 420`, `height >= 170`, `(height * pp).ceil() == height * pp`; для EQ/Playlist размеры не меньше токенов;
- `resize_snaps_to_physical_pixels` — `resize(..., pp = 1.5)` возвращает размер/позицию, кратные 1/1.5, не меньше минимума;
- `saved_position_kept_when_visible_at_fractional_scale` — сохранённая позиция `(100.0, 200.0)` при `pp=1.5` остаётся кратной сетке;
- `unit_scale_keeps_existing_numbers` — при `pp=1.0` `stack_layout` даёт те же значения, что раньше (сравнить с зафиксированными числами).

- [ ] **Step 2: Запустить тесты — убедиться, что падают**

Run: `cargo test -p gladplayer-app --test layout --target-dir D:/cargo-target/clean -j 2`
Expected: ошибка компиляции из-за новых сигнатур.

- [ ] **Step 3: Реализовать привязку**

- `snap_pixels`/`round_up_pixels` — чистые; `stack_layout` округляет `x/y` и шаги; `positions` проверяет `area.contains_rect` по размеру `window_size(..., pp)`; `resize` округляет размеры/позицию через `snap_pixels`; `window_size` — `round_up_pixels` для фиксированных окон, сохранённый размер плейлиста — `round_up_pixels` и не меньше `PLAYLIST_MIN`.
- `window.rs`: `declare_children` — `let pp = ctx.pixels_per_point();` перед `positions`; `ensure_on_screen` — `stack_layout(area, pp)`; `window_size(..., pp)`; `draw.rs`: `toggle_maximize`/`about_position`/`resize_handles` — `pp` из `ctx`; `track_geometry` — округлить `position`/`size` перед сравнением/сохранением.
- Обновить старые вызовы в `app/tests/layout.rs` (`pp = 1.0`).

- [ ] **Step 4: Тесты и гейты**

Run: `cargo test -p gladplayer-app --test layout --target-dir D:/cargo-target/clean -j 2`; `cargo test --workspace --target-dir D:/cargo-target/clean -j 2`; `cargo fmt --all --check`
Expected: PASS; старые тесты `layout`/`windows` зелёные.

- [ ] **Step 5: Commit**

```bash
git add app/src/layout.rs app/src/window.rs app/src/draw.rs app/tests/layout.rs
git commit -m "fix(layout): snap window geometry to physical pixels"
```

---

### Task 9: Wayland — отказ от позиционирования и сохранение размера

**Files:**
- Modify: `app/src/layout.rs`, `app/src/state.rs`, `app/src/window.rs`, `app/src/draw.rs`, `app/tests/layout.rs`, `docs/02-ui-spec.md` (§5), `docs/07-platform.md` (§6)
- Depends on: `raw-window-handle` (добавлен в задаче 6; если задача 6 ещё не влита — добавить отдельным коммитом `build(app): add raw-window-handle`)

**Interfaces:**
- Consumes: `raw_window_handle::{HasDisplayHandle, RawDisplayHandle}`; `CreationContext<'_>` реализует `HasDisplayHandle`.
- Produces:
  - `app/src/layout.rs`:
    - `pub fn display_supports_positions(display: Option<raw_window_handle::RawDisplayHandle>) -> bool` — `false` для `RawDisplayHandle::Wayland(_)`, `true` для остальных/`None`;
    - `pub fn apply_window_position(saved: Option<Pos2>, position: Pos2, supported: bool) -> Option<Pos2>` — при `supported` `Some(position)`, иначе `None` (для `with_position`);
    - `pub fn saved_window_position(position: Pos2, supported: bool) -> Option<Pos2>` — при `supported` `Some(snap_pixels(position, ...))`, иначе `None` (используется `track_geometry`).
  - `AppState`: поле `pub window_positions_supported: bool` (по умолчанию `true`); в `PlayerApp::new` установить по `cc.display_handle().map(|h| display_supports_positions(Some(h.as_raw()))).unwrap_or(true)`.
  - `window.rs`: `declare_children` не вызывает `.with_position` при `false`; `about_position` возвращает `None` при `false`; `ensure_on_screen` — ранний выход при `false`; `track_geometry` — сохраняет позицию только через `saved_window_position` (`None` не записывает и не перезаписывает сохранённое), размер плейлиста сохраняется всегда; `toggle_maximize` — при `false` только `InnerSize`.
  - `docs/02-ui-spec.md` §5/`docs/07-platform.md` §6: Wayland — позиции окон не применяются и не сохраняются, размер плейлиста сохраняется; Wayland не требует X11-фолбэка.

- [ ] **Step 1: Написать падающие тесты**

В `app/src/layout.rs` (или `app/tests/layout.rs`):
- `wayland_does_not_support_positions` — `RawDisplayHandle::Wayland(...)` → `display_supports_positions(Some(..)) == false`; `RawDisplayHandle::X11(...)`/`None` → `true` (сконструировать `WaylandDisplayHandle`/`X11DisplayHandle` с `NonNull::dangling()` безопасно; для X11 — через публичный конструктор или `RawDisplayHandle::X11`; если конструктор X11 недоступен — проверить `None`/Wayland, X11 покрыть на уровне перечисления внутри функции);
- `position_is_not_applied_on_wayland` — `apply_window_position(Some(...), pos, false) == None`, при `true` — `Some(pos)`;
- `position_is_not_saved_on_wayland` — `saved_window_position(pos, false) == None`, при `true` — кратно физической сетке.

В `app/src/window.rs` (модуль `tests`):
- `wayland_branch_keeps_size_and_skips_position` — если вынести решение в чистую функцию `track_geometry_update`, проверить: при `supported=false` `geometry.playlist` уже `Some` не меняется, `geometry.playlist_size` обновляется; при `supported=true` — оба обновляются.

- [ ] **Step 2: Запустить тесты — убедиться, что падают**

Run: `cargo test -p gladplayer-app wayland --target-dir D:/cargo-target/clean -j 2`
Expected: ошибка компиляции/нет функций.

- [ ] **Step 3: Реализовать признак и ветки**

- Добавить поле в `AppState::default` и `from_config...`; в `PlayerApp::new` вычислить `window_positions_supported` до создания `PlayerApp` (передать в `AppState` через `lock` или параметр при создании; если `AppState` строится до `Self`, установить поле после `from_config_with_session`).
- `declare_children`: `let supported = lock(&self.state).window_positions_supported;` вычислить `positions`, но `builder = builder.with_position(...)` только если `supported`; для `about` — только если `supported`.
- `ensure_on_screen`: если `!supported`, вернуть (позиционирование недоступно).
- `track_geometry`: `saved_window_position(position, supported)`; для размера — сохранять как раньше (с `round_up_pixels` из задачи 8); обновить `dirty` только при фактическом изменении.
- `draw.rs::toggle_maximize`: при `!supported` не отправлять `OuterPosition` (разворачивание только `InnerSize`).
- Документы обновить.

- [ ] **Step 4: Тесты, гейты и ручная проверка**

Run: `cargo test -p gladplayer-app --target-dir D:/cargo-target/clean -j 2`; `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --target-dir D:/cargo-target/clean -- -D warnings`
Expected: PASS; в PR указать ручную проверку Wayland (или пометку, что нужна владельцу — открытое решение 7).

- [ ] **Step 5: Commit**

```bash
git add app/src/layout.rs app/src/state.rs app/src/window.rs app/src/draw.rs app/tests/layout.rs docs/02-ui-spec.md docs/07-platform.md
git commit -m "fix(window): respect wayland positioning limits"
```

---

### Task 10: Проверка HiDPI (текст и отрисовка) и ручной чек-лист

**Files:**
- Create: `ui/tests/scale.rs` (или `app/tests/hidpi.rs` — по месту, если `egui::RawInput` доступен в `ui`/`app`)
- Modify: `docs/08-quality.md` (§5 чек-лист), при обнаружении дефектов — `ui/src/*`/`app/src/*` теми же правилами

**Interfaces:**
- Consumes: `egui::Context`, `egui::RawInput` с `native_pixels_per_point`, виджеты `ui::widgets::{player,eq,playlist,about}`.
- Produces: тест(ы), что отрисовка трёх окон и «О программе» при `pp = 1.25, 1.5, 2.0` не паникует, рисует текст/фигуры и не зависит от предыдущего кадра (повторный прогон даёт те же метрики/число шейпов); ручной чек-лист 125/150/200 в `docs/08-quality.md` §5.

- [ ] **Step 1: Написать тест**

`ui/tests/scale.rs`:
- `windows_render_at_fractional_scales` — для `pp` из `[1.25, 1.5, 2.0]` собрать `RawInput { screen_rect: 420×…, .. }` с `viewports`/`native_pixels_per_point = Some(pp)` (точный API egui 0.32 — проверить в `egui::RawInput`); выполнить `ctx.run` с `player::draw`, `eq::draw`, `playlist::draw`, `about::draw` (минимальные `PlayerView`/`PlaylistView`/`EqView`/`Theme`); проверить `output.shapes` непусты и есть `Shape::Text`, а `ctx.pixels_per_point()` равен `pp` (в пределах допуска);
- `text_layout_is_stable_across_frames` — два кадра при одном `pp`: число текстовых шейпов и их `galley.rect` совпадают (шрифты не «плывут» между кадрами).

- [ ] **Step 2: Запустить — убедиться, что падает/красный**

Run: `cargo test -p gladplayer-ui --test scale --target-dir D:/cargo-target/clean -j 2`
Expected: компиляция/тест падает (файла нет).

- [ ] **Step 3: Реализовать тест и исправить найденные дефекты**

- Если виджеты требуют состояние, которого нет в тесте — собрать минимальные структуры из `ui::widgets` (как в `ui/tests/player_geometry.rs`/`playlist_geometry.rs`).
- Если на дробном `pp` обнаружится размытость/дрейф текста в коде приложения/виджета — исправить в `ui`/`app` в этом же PR (токены не меняем; при необходимости — тест-регрессия).

- [ ] **Step 4: Документировать ручную проверку**

В `docs/08-quality.md` §5 добавить строку: «Масштаб 125/150/200 % (Windows и Wayland GNOME/KDE): три окна и «О программе» — текст не смазан, размеры/позиции целые, шрифты не меняют высоту между кадрами». В PR приложить результаты ручной проверки или явно запросить её у владельца.

- [ ] **Step 5: Тесты, гейты и commit**

Run: `cargo test -p gladplayer-ui --test scale --target-dir D:/cargo-target/clean -j 2`; `cargo test --workspace --target-dir D:/cargo-target/clean -j 2`; `cargo run -p xtask --target-dir D:/cargo-target/clean -- lint-tokens`
Expected: PASS.

```bash
git add ui/tests/scale.rs docs/08-quality.md [исправленные файлы]
git commit -m "test(ui): cover fractional hidpi scales"
```

---

### Task 11: Иконка приложения, `xtask package` и статический CRT

**Files:**
- Create: `packaging/assets/make_icon.py`, `packaging/assets/icon.png`, `packaging/assets/icon.ico`, `packaging/assets/icon.icns`, `packaging/assets/icon.rgba` (или готовые от владельца), `app/src/icon.rs`, `xtask/src/package.rs`
- Modify: `app/src/brand.rs`/`app/src/lib.rs`, `app/src/window.rs`, `xtask/src/lib.rs`, `xtask/src/main.rs`, `.github/workflows/ci.yml`, `README.md`, `docs/03-architecture.md`, `docs/07-platform.md` (§2, §3)

**Interfaces:**
- Consumes: `design/tokens.json`/палитра токенов (для простого знака), `workspace_root()`.
- Produces:
  - `packaging/assets/make_icon.py` — генератор PNG/ICO/ICNS/RGBA из одного описания (PIL; как `design/make_mockup.py`), без сетевых вызовов; результат коммитится.
  - `app::icon::window_icon() -> egui::IconData` — RGBA из `include_bytes!("icon.rgba")`, размер 32×32 (или 64×64, кратный 4); подключается в `window.rs` `ViewportBuilder::with_icon(icon)` для корневого, дочерних окон и «О программе».
  - `xtask::package`:
    - `pub enum PackageOs { Windows, MacOs, Linux }`
    - `pub fn current_os() -> Result<PackageOs, String>`
    - `pub fn artifact_names(version: &str, os: PackageOs) -> Vec<String>` — имена из D10;
    - `pub fn sha256sums(entries: &[(String, PathBuf)]) -> Result<String, String>` (или вызов системного `sha256sum`/`Get-FileHash`; без новых зависимостей);
    - `pub fn run(root: &Path, os: PackageOs, no_sign: bool) -> Result<Vec<PathBuf>, String>` — вызывает `packaging/<os>/package.(ps1|sh)` с аргументами;
    - CLI `cargo run -p xtask -- package [--no-sign]`.
  - `.github/workflows/ci.yml`: во всех Windows-джобах (test matrix, lint, package) выставить `RUSTFLAGS: -C target-feature=+crt-static` для `matrix.os == 'windows-latest'`; README/07-platform: убрать требование Visual C++ Redistributable, описать сборку со статическим CRT.

- [ ] **Step 1: Тесты `xtask::package`**

В `xtask/src/package.rs`:
- `artifact_names_windows`/`macos`/`linux` — содержат расширения `.msi`/`.zip`, `.dmg`/`.app`, `.AppImage`/`.deb` и версию;
- `sha256sums_format` — строки `hash  filename` в формате `sha256sum` (64 hex + два пробела + имя);
- `unknown_os_error`/`run_missing_script` — понятная ошибка.

- [ ] **Step 2: Запустить — убедиться, что падает**

Run: `cargo test -p xtask package --target-dir D:/cargo-target/clean -j 2`
Expected: ошибка компиляции.

- [ ] **Step 3: Реализовать иконку и `xtask package`**

- `packaging/assets/make_icon.py`: нарисовать знак (квадрат палитры `surface`/`accent` с глифом play по `design/tokens.json` или исходник владельца) в 512/256/128/64/48/32/16 PNG; собрать `icon.ico` (multi-size), `icon.icns` (icp4/icp5/icp6 + PNG chunks) и `icon.rgba` (64×64 RGBA без PNG-заголовка); скрипт без новых зависимостей, кроме PIL (как `make_mockup.py`).
- `app/src/icon.rs` + `window.rs`: `ViewportBuilder::with_icon(Arc::new(icon::window_icon()))` для всех вьюпортов; не менять golden-снимки (иконка окна в виджеты не входит).
- `xtask/src/package.rs`: пути скриптов относительно `workspace_root()/packaging/<os>/package`; `no_sign` передаётся как `--no-sign` / `-NoSign`; вывод артефактов и SHA256.
- CI Windows env `RUSTFLAGS`; README: в таблице требований Windows убрать «При запуске нужен VCRUNTIME140.dll», описать `cargo build` со статическим CRT и ссылку на `packaging/`.

- [ ] **Step 4: Тесты, сборка и commit**

Run: `python packaging/assets/make_icon.py` (проверить создание файлов), `cargo test -p xtask package --target-dir D:/cargo-target/clean -j 2`, `cargo test -p gladplayer-app --target-dir D:/cargo-target/clean -j 2`, `cargo fmt --all --check`
Expected: PASS; `cargo run -p xtask -- package --no-sign` на машине без скриптов ОС даёт понятную ошибку (или успешно после задач 12–14).

```bash
git add packaging/assets app/src/icon.rs app/src/lib.rs app/src/window.rs xtask/src/package.rs xtask/src/lib.rs xtask/src/main.rs .github/workflows/ci.yml README.md docs/03-architecture.md docs/07-platform.md
git commit -m "build: add app icon and the package dispatcher"
```

---

### Task 12: Windows — `.msi`, portable `.zip`, подпись

**Files:**
- Create: `packaging/windows/package.ps1`, `packaging/windows/GladPlayer.wxs` (или шаблон)
- Modify: `app/build.rs`? (иконка exe через `winres`? нет новой зависимости — ресурс иконки в exe можно не менять; ярлык MSI использует ico), `docs/07-platform.md` (§3, §5), `README.md` при необходимости

**Interfaces:**
- Consumes: `target/release/gladplayer-app.exe` (статический CRT), `packaging/assets/icon.ico`, `LICENSE`, `README.md`, `SHA256SUMS` (в задаче 14).
- Produces:
  - `packaging/windows/package.ps1 [-NoSign] [-OutDir target/package]` — собирает release с `RUSTFLAGS=-C target-feature=+crt-static`, создаёт `GladPlayer-<ver>-x64.zip` (exe + LICENSE + README), генерирует/использует `GladPlayer.wxs`, собирает WiX MSI (`wix build` / `candle`+`light` в зависимости от установленной версии WiX), кладёт артефакты в `target/package`; при наличии `WINDOWS_CERT_PFX`/`WINDOWS_CERT_PASSWORD` и не `-NoSign` — `signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /f ... /p ...` для exe и msi.
  - MSI: ставит в `ProgramFiles64Folder\GladPlayer`, ярлык в меню «Пуск», запись Add/Remove Programs, `ALLUSERS=1`/per-machine; `UpgradeCode` фиксированный GUID; версия из `Cargo.toml` (`0.1.0`).
  - `docs/07-platform.md` §3: артефакты и заметка о подписи; §5: секреты/условность.

- [ ] **Step 1: Написать скрипт и манифест**

- PowerShell 5.1-совместимый (как `.superpowers`-скрипты): `$ErrorActionPreference = 'Stop'`, параметры `[switch]$NoSign`, `[string]$OutDir`.
- Проверка, что `cargo` в PATH; версия — из `Cargo.toml` (регулярка `^version\s*=\s*"([^"]+)"` в `[workspace.package]`); сборка — `cargo build --release -p gladplayer-app` с `$env:RUSTFLAGS='-C target-feature=+crt-static'`; чистый `OutDir`.
- WiX манифест: `Product`/`Package` с `UpgradeCode`, `MajorUpgrade`, `Directory`, `Component` с exe и ico, `Shortcut`, `RemoveFolder`, `Icon`; соответствующий синтаксис WiX v3/v4 — определить по установленной в CI версии; при отсутствии WiX — понятная ошибка.
- Подпись — только при наличии обоих секретов; `signtool` ищется в PATH (Windows SDK), иначе ошибка при подписи и предупреждение при `-NoSign`.

- [ ] **Step 2: Локальная/CI проверка**

Run: на Windows `cargo run -p xtask -- package --no-sign` (или `powershell -File packaging/windows/package.ps1 -NoSign`); проверить наличие `GladPlayer-<ver>-x64.msi` и `.zip` в `target/package`, запуск `msiexec /i` на чистой ВМ (ручной чек-лист PR), отсутствие зависимости от `VCRUNTIME140.dll` (в Проводнике/`dumpbin` или запуск на VM без Redistributable).
Expected: артефакты собраны, установка и запуск на чистой ВМ Windows 10 21H2+; в PR — результат.

- [ ] **Step 3: Commit**

```bash
git add packaging/windows docs/07-platform.md README.md
git commit -m "build(windows): add the msi and portable zip packaging"
```

---

### Task 13: macOS — `.app`, universal, `.dmg`, `codesign` + нотаризация

**Files:**
- Create: `packaging/macos/package.sh`, `packaging/macos/Info.plist`
- Modify: `docs/07-platform.md` (§3, §5)

**Interfaces:**
- Consumes: `packaging/assets/icon.icns`, `Cargo.toml` version, targets `aarch64-apple-darwin` + `x86_64-apple-darwin` (установлены в CI: `rustup target add`).
- Produces:
  - `packaging/macos/package.sh [-NoSign]`:
    - собирает два таргета `cargo build --release -p gladplayer-app --target ...`; `lipo -create ... -output .../GladPlayer.app/Contents/MacOS/gladplayer-app`; `lipo -info` — `arm64 x86_64`;
    - собирает `GladPlayer.app/Contents/{MacOS,Resources,Info.plist}`: `Info.plist` с `CFBundleIdentifier` (`dev.gladskikh.gladplayer`), `CFBundleName` (`GladPlayer`), `CFBundleExecutable` (`gladplayer-app`), `CFBundleShortVersionString`, `CFBundleVersion`, `LSMinimumSystemVersion` (`12.0`), `NSHighResolutionCapable` (`true`), `CFBundleIconFile` (`AppIcon`); `iconutil -c icns` из `icon.icns` (или копирование готового);
    - `hdiutil create -volname GladPlayer -srcfolder GladPlayer.app -ov -format UDZO GladPlayer-<ver>-universal.dmg` (в staging с симлинком `Applications` → `/Applications`);
    - без `--no-sign`: `codesign --force --deep --options runtime --sign "$APPLE_SIGN_IDENTITY" GladPlayer.app` (и `.dmg`), проверка `codesign -dv`; нотаризация `xcrun notarytool submit ... --wait` + `xcrun stapler staple` — только если заданы `APPLE_ID`/`APPLE_TEAM_ID`/`APPLE_APP_PASSWORD` (или ключ); без секретов — артефакт без подписи и пометка в логе;
    - артефакты в `target/package`.
  - `docs/07-platform.md` §3/§5: состав `.app`, universal, нотаризация/условия секретов.

- [ ] **Step 1: Написать `Info.plist` и скрипт**

- `Info.plist` — статичный шаблон с `@VERSION@`, заменяемой `sed`/`plutil` или `PlistBuddy`; проверить `plutil -lint` на CI.
- Скрипт `#!/usr/bin/env bash`, `set -euo pipefail`; функции для сборки/упаковки; при отсутствии `lipo`/`hdiutil`/`codesign` — понятная ошибка (CI macos есть).
- Проверить, что `icon.icns` валиден (`iconutil` требует iconset с PNG `icon_16x16.png` … `icon_512x512@2x.png`; если готовый `icon.icns` — достаточно).

- [ ] **Step 2: Локальная/CI проверка**

Run: `bash packaging/macos/package.sh --no-sign` на macOS (или CI workflow_dispatch); `plutil -lint GladPlayer.app/Contents/Info.plist`; `lipo -info GladPlayer.app/Contents/MacOS/gladplayer-app`; на чистой ВМ macOS 12+ открыть `.dmg`/скопировать `.app`, запустить; при наличии секретов — проверить `spctl --assess` и `stapler validate`.
Expected: артефакты и запуск; результат — в PR.

- [ ] **Step 3: Commit**

```bash
git add packaging/macos docs/07-platform.md
git commit -m "build(macos): add the universal app and dmg packaging"
```

---

### Task 14: Linux — `.AppImage` и `.deb`

**Files:**
- Create: `packaging/linux/package.sh`, `packaging/linux/gladplayer.desktop`, `packaging/linux/control.template`
- Modify: `docs/07-platform.md` (§3, §5)

**Interfaces:**
- Consumes: `target/release/gladplayer-app`, `packaging/assets/icon.png`/`icons`, `Cargo.toml` version; сборка в `ubuntu:20.04` (glibc 2.31) в CI.
- Produces:
  - `packaging/linux/package.sh` (внутри контейнера или на ubuntu с glibc 2.31):
    - `cargo build --release -p gladplayer-app` (с `libasound2-dev libxkbcommon-dev libwayland-dev libx11-dev`);
    - `.deb`: staging `usr/bin/gladplayer-app`, `usr/share/applications/gladplayer.desktop`, `usr/share/icons/hicolor/*/apps/gladplayer.png`, `usr/share/doc/gladplayer/{copyright,README.md}`, `DEBIAN/control` (Package `gladplayer`, Version, Architecture `amd64`, Maintainer, Depends `libasound2`, Description), `dpkg-deb --build --root-owner-group`; `gladplayer.desktop` — `Name=GladPlayer`, `Exec=gladplayer-app`, `Terminal=false`, `Type=Application`, `Categories=AudioVideo;Audio;Player;`, `MimeType=audio/mpeg;audio/flac;audio/ogg;audio/x-vorbis+ogg;audio/wav;audio/mp4;audio/aac;`, `StartupWMClass=GladPlayer`;
    - `.AppImage`: AppDir (`usr/bin`, `.desktop`, `AppRun` симлинк/скрипт на `usr/bin/gladplayer-app`, иконка, `usr/lib` при необходимости); `linuxdeploy`/`appimagetool` (скачать/использовать в CI, при отсутствии — понятная ошибка) → `GladPlayer-<ver>-x86_64.AppImage`; `chmod +x`.
  - `docs/07-platform.md` §3: состав и требования к сборке (glibc 2.31, ubuntu:20.04).

- [ ] **Step 1: Написать шаблоны и скрипт**

- `control.template` с `@VERSION@`, `@ARCH@`; `gladplayer.desktop`; скрипт `bash`, `set -euo pipefail`.
- В CI `.github/workflows/ci.yml` linux package шаг: запустить `docker run --rm -v "$PWD":/src -w /src ubuntu:20.04 ...` (или джоб с `container: ubuntu:20.04`) с установкой тулчейна/зависимостей и `packaging/linux/package.sh`; проверить, что `glibc`-символы не выше 2.31 (`objdump -T`/`ldd` или сборка в контейнере гарантирует).

- [ ] **Step 2: Проверка артефактов**

Run: в контейнере/локально `bash packaging/linux/package.sh`; `dpkg-deb --info`/`--contents`; `./GladPlayer-<ver>-x86_64.AppImage --appimage-extract` (без FUSE) и запуск `squashfs-root/AppRun` на чистой ВМ Ubuntu 20.04/22.04; `apt install ./gladplayer_<ver>_amd64.deb` и запуск.
Expected: установка/запуск на чистой ВМ; результат — в PR.

- [ ] **Step 3: Commit**

```bash
git add packaging/linux docs/07-platform.md
git commit -m "build(linux): add the appimage and deb packaging"
```

---

### Task 15: CI-матрица упаковки, `SHA256SUMS`, черновик релиза и итоговые документы

**Files:**
- Modify: `.github/workflows/ci.yml`, `docs/07-platform.md` (§3, §4), `docs/03-architecture.md` (§1 — добавить `package`), `README.md`
- Create: при необходимости `packaging/README.md` (переменные/секреты/локальный запуск)

**Interfaces:**
- Consumes: `xtask package`, скрипты задач 12–14, артефакты в `target/package`.
- Produces:
  - CI-джоб `package`: матрица `{windows, macos, ubuntu}` на `refs/tags/v*` и `workflow_dispatch` (с `--no-sign` по умолчанию для dispatch без секретов; для тега — подпись при наличии секретов); каждый джоб вызывает `cargo run -p xtask -- package` (без `--no-sign` для тега, с `--no-sign` для ручного прогона без секретов), загружает артефакты `actions/upload-artifact@v4`;
  - сводный шаг/джоб `release-summary` (needs: package): собирает все артефакты, формирует `SHA256SUMS` (формат `sha256sum`: 64 hex + два пробела + имя), загружает `SHA256SUMS`; на теге — публикует черновик релиза (`softprops/action-gh-release`/`gh release upload` — выбрать один, без изменения стека приложения), прикладывает `SHA256SUMS` и артефакты; при отсутствии токена/секретов — не падает на `workflow_dispatch`;
  - `docs/03-architecture.md` §1: `xtask` команды `bench-start`, `bench-report`, `package`;
  - `docs/07-platform.md` §3/§4/§5: фактический конвейер, имена артефактов, секреты и условия подписи, порог размера ≤ 12 МБ;
  - `README.md`: требования и команды упаковки, статический CRT, ссылка на `packaging/`.

- [ ] **Step 1: Собрать CI-матрицу**

- В `.github/workflows/ci.yml` добавить джоб `package_matrix` (или расширить существующий `package`) с `strategy.matrix.os: [windows-latest, macos-latest, ubuntu-latest]` и условием `if: startsWith(github.ref, 'refs/tags/v') || github.event_name == 'workflow_dispatch'`; шаги установки зависимостей (Linux — docker/контейнер ubuntu:20.04; macOS — rustup targets; Windows — WiX) и `cargo run -p xtask -- package` (с `--no-sign`, если тег не задан и секреты не заданы).
- Проверить, что `RUSTFLAGS` для Windows-джобов (test и package) даёт статический CRT, и что `cargo test` на Windows с этим флагом не ломается.
- Сводный джоб `release` с `needs`, скачиванием артефактов, `sha256sum`/PowerShell-эквивалентом, загрузкой `SHA256SUMS` и черновика релиза; для ручного `workflow_dispatch` — только артефакты/`SHA256SUMS` без публикации.

- [ ] **Step 2: Документы**

- Обновить `docs/07-platform.md` §3–§5, `docs/03-architecture.md` §1, README (раздел сборки/упаковки) под фактические скрипты и имена; указать секреты `WINDOWS_CERT_PFX`/`WINDOWS_CERT_PASSWORD`, `APPLE_SIGN_IDENTITY`/`APPLE_CERT_P12`/`APPLE_ID`/`APPLE_TEAM_ID`/`APPLE_APP_PASSWORD` и поведение без них.
- `cargo fmt --all --check`; `cargo run -p xtask -- lint-i18n`; `lint-tokens`; `plan-check`.

- [ ] **Step 3: Проверка**

Run: `workflow_dispatch` (после пуша ветки/PR) → джоб `package` на трёх ОС; скачать артефакты и `SHA256SUMS`; проверить `sha256sum -c`/`Get-FileHash`.
Expected: три платформы дают артефакты; имена совпадают с D10; `SHA256SUMS` проверяется; ручная проверка на чистых ВМ — отдельно (AC M5-4) и отражена в PR.

- [ ] **Step 4: Commit**

```bash
git add .github/workflows/ci.yml docs/07-platform.md docs/03-architecture.md README.md packaging/README.md
git commit -m "ci: package release artifacts on tags"
```

---

## Self-review notes

- Покрытие спеки: D1/D2 — задачи 1–2; D3 — задача 3; D4 — задача 4; D5 — задачи 5–7; D6/D8 — задачи 8, 10; D7 — задача 9; D9/D10 — задачи 11–15.
- Открытые решения §5 спеки должны быть закрыты до соответствующих задач; если владелец выберет безопасную обёртку вместо узкого `unsafe`, задачи 6–7 заменяются реализацией через неё без изменения остальных интерфейсов `MediaBackend`.
- `plan-check` сверяет план M3-1; новый план сверке не подлежит, но его снимки/команды не должны ломать `plan-check` (файлы `app/src/{draw,audio_client,state,window,main,lib}.rs` синхронизировать после каждой задачи через `sync_plan.py`).
