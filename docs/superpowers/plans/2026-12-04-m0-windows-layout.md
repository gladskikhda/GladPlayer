# M0-4. Три окна и раскладка — план реализации

> **Для агентских исполнителей:** обязательный под-скилл: `superpowers:subagent-driven-development`
> (рекомендуется) или `superpowers:executing-plans` — выполнять план по задачам.
> Шаги отмечаются чекбоксами (`- [ ]`).

**Цель:** три независимых OS-окна (проигрыватель, эквалайзер, плейлист) с
раскладкой по умолчанию, сохранением геометрии между запусками и переключением
по `E`/`L`.

**Архитектура:** корневой вьюпорт eframe — проигрыватель; эквалайзер и
плейлист — отложенные вьюпорты egui (`Context::show_viewport_deferred`).
Общее состояние — `Arc<Mutex<AppState>>` (INV-5). Геометрия — в
`config.toml` (`toml_edit`, комментарии сохраняются), пути — через
`directories`.

**Стек:** Rust 1.100.1 (edition 2024), eframe/egui 0.32.3, toml_edit 0.25,
directories 6, egui_kittest 0.32.3.

## Ограничения проекта

- Цвета, размеры, отступы, радиусы — только из `ui::theme` (INV-1, INV-2).
- Пользовательские строки — только через `i18n::t` (INV-9).
- Состояние UI — из `AppState`, виджеты не хранят своё (INV-5).
- `unsafe` запрещён (INV-6).
- Новая зависимость — отдельный коммит с обоснованием: что даёт, чем
  заменима, вес, лицензия (INV-7).
- Публичные типы между крейтами — `Clone + Debug`; ошибки — через `thiserror`
  в `app`, в `store` — свой тип без новых зависимостей.
- Никаких `println!`/`dbg!`/`todo!()` в путях исполнения.
- Один PR — одна задача; больше 400 изменённых строк — дробить. Поэтому M0-4
  разбит на три PR: `feat/m0-store-config`, `feat/m0-layout`, `feat/m0-windows`
  (стек поверх `feat/m0-window`).
- Коммит: `<тип>(<скоуп>): <императив>`.
- Пуш — только по команде пользователя; коммиты локальные.

---

### Задача 1: `store` — слой конфигурации

**Файлы:**
- Изменить: `store/Cargo.toml`
- Создать: `store/src/paths.rs`
- Создать: `store/src/config.rs`
- Изменить: `store/src/lib.rs`
- Тест: `store/tests/config.rs`

**Интерфейсы (используются в задачах 4 и 5):**
- `store::paths::config_dir() -> Option<PathBuf>`
- `store::paths::config_file() -> Option<PathBuf>`
- `store::config::Config` — поля `schema_version: u32`, `ui: UiConfig`,
  `windows: WindowsConfig`; `Config::default()`, `Config::load(&Path) -> Result<Config, StoreError>`,
  `Config::save(&Path) -> Result<(), StoreError>`
- `store::config::UiConfig` — `theme`, `language`, `density: String`,
  `show_eq: bool`, `show_playlist: bool`
- `store::config::WindowConfig` — `x`, `y`, `w`, `h: Option<f32>`
- `store::config::WindowsConfig` — `player`, `equalizer`, `playlist: WindowConfig`
- `store::config::StoreError` — `Read`, `Parse`, `Write`, `NoConfigDir`
  (поля `path: PathBuf`, `message: String`)

- [ ] **Шаг 1: отдельный коммит с зависимостями (INV-7)**

В `store/Cargo.toml`:

```toml
[dependencies]
toml_edit = "0.25"
directories = "6"
```

Коммит:

```bash
git add store/Cargo.toml Cargo.lock
git commit -m "deps(store): add toml_edit and directories for config layer

toml_edit — запись config.toml с сохранением комментариев пользователя
(docs/06-persistence.md, §2: файл правится руками и коммитится в dotfiles).
Замена: serde + toml пишут файл целиком и теряют комментарии.
Вес: ~150 КБ в бинаре, лицензия MIT OR Apache-2.0.

directories — пути каталога конфигурации по ОС (docs/06-persistence.md, §1:
%APPDATA%\\Slate, ~/Library/Application Support/Slate, $XDG_CONFIG_HOME/slate).
Замена: ручной разбор переменных окружения на трёх ОС.
Вес: ~30 КБ, лицензия MIT OR Apache-2.0."
```

- [ ] **Шаг 2: тест `store/tests/config.rs` — падающий**

```rust
//! Конфигурация: чтение, запись, сохранение комментариев.

use std::fs;
use std::path::PathBuf;

use gladplayer_store::config::{Config, StoreError, UiConfig, WindowConfig};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("slate-store-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("временный каталог создаётся");
    dir
}

#[test]
fn missing_file_yields_defaults() {
    let dir = temp_dir("missing_file_yields_defaults");
    let path = dir.join("config.toml");

    let config = Config::load(&path).expect("отсутствующий файл — не ошибка");

    assert_eq!(config.schema_version, 2);
    assert_eq!(config.ui.theme, "system");
    assert_eq!(config.ui.show_eq, true);
    assert_eq!(config.windows.player.x, None);
}

#[test]
fn round_trip_preserves_values() {
    let dir = temp_dir("round_trip_preserves_values");
    let path = dir.join("config.toml");
    let mut config = Config::default();
    config.ui.theme = "dark".to_owned();
    config.ui.language = "en".to_owned();
    config.ui.show_playlist = false;
    config.windows.player = WindowConfig { x: Some(1180.0), y: Some(640.0), w: None, h: None };
    config.windows.playlist = WindowConfig { x: Some(1180.0), y: Some(1016.0), w: Some(420.0), h: Some(292.0) };

    config.save(&path).expect("конфиг записывается");
    let loaded = Config::load(&path).expect("конфиг читается");

    assert_eq!(loaded.ui.theme, "dark");
    assert_eq!(loaded.ui.language, "en");
    assert_eq!(loaded.ui.show_playlist, false);
    assert_eq!(loaded.windows.player.x, Some(1180.0));
    assert_eq!(loaded.windows.playlist.h, Some(292.0));
}

#[test]
fn comments_and_unknown_keys_are_preserved() {
    let dir = temp_dir("comments_and_unknown_keys_are_preserved");
    let path = dir.join("config.toml");
    fs::write(&path, "# ручной комментарий\ncustom = 42\n\n[ui]\ntheme = \"light\"\n")
        .expect("файл записывается");

    let mut config = Config::load(&path).expect("конфиг читается");
    config.ui.theme = "dark".to_owned();
    config.save(&path).expect("конфиг записывается");

    let text = fs::read_to_string(&path).expect("файл читается");
    assert!(text.contains("# ручной комментарий"), "комментарий должен сохраниться");
    assert!(text.contains("custom = 42"), "неизвестный ключ должен сохраниться");
    assert!(text.contains("dark"), "новое значение должно быть записано");
}

#[test]
fn broken_file_is_reported_and_backed_up() {
    let dir = temp_dir("broken_file_is_reported_and_backed_up");
    let path = dir.join("config.toml");
    fs::write(&path, "это не TOML = = =\n").expect("файл записывается");

    let error = Config::load(&path).expect_err("битый файл — ошибка чтения");

    assert!(matches!(error, StoreError::Parse { .. }));
    assert!(path.with_extension("toml.bak").exists(), "исходник откладывается в .bak");
}

#[test]
fn save_leaves_no_temp_file() {
    let dir = temp_dir("save_leaves_no_temp_file");
    let path = dir.join("config.toml");

    Config::default().save(&path).expect("конфиг записывается");

    assert!(!path.with_extension("toml.tmp").exists(), "временный файл не остаётся");
    assert!(path.exists(), "конфиг создан");
}

#[test]
fn ui_defaults_match_the_spec() {
    let config = Config::default();
    assert_eq!(config.ui.theme, "system");
    assert_eq!(config.ui.language, "ru");
    assert_eq!(config.ui.density, "cozy");
    assert!(config.ui.show_eq);
    assert!(config.ui.show_playlist);
    let _ = UiConfig::default();
}
```

- [ ] **Шаг 3: запустить тест — должен упасть**

```powershell
cargo test -p gladplayer-store --test config
```

Ожидаемо: ошибка компиляции — нет модуля `config`.

- [ ] **Шаг 4: реализовать `store/src/paths.rs`**

```rust
//! Каталоги конфигурации (docs/06-persistence.md, §1).
//!
//! Пути — через `directories`: никаких «путей рядом с бинарником».

use std::path::PathBuf;

/// Имя каталога приложения в путях конфигурации.
const APP_DIR: &str = "Slate";

/// Каталог конфигурации: `%APPDATA%\Slate`, `~/Library/Application Support/Slate`,
/// `$XDG_CONFIG_HOME/slate`.
pub fn config_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", APP_DIR).map(|dirs| dirs.config_dir().to_path_buf())
}

/// Путь к файлу настроек `config.toml`.
pub fn config_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("config.toml"))
}
```

- [ ] **Шаг 5: реализовать `store/src/config.rs`**

```rust
//! Чтение и запись `config.toml` (docs/06-persistence.md, §3).
//!
//! Запись через `toml_edit`: пользовательские комментарии и неизвестные ключи
//! сохраняются. Запись атомарная: `<file>.tmp` → `fsync` → `rename`.

use std::io::Write;
use std::path::{Path, PathBuf};

use toml_edit::{value, DocumentMut, Item};

/// Версия схемы, которую понимает бинарь.
pub const SCHEMA_VERSION: u32 = 2;

/// Ошибка чтения или записи конфигурации.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// Файл не прочитан.
    Read { path: PathBuf, message: String },
    /// Файл не разобран.
    Parse { path: PathBuf, message: String },
    /// Файл не записан.
    Write { path: PathBuf, message: String },
    /// Каталог конфигурации недоступен.
    NoConfigDir,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read { path, message } => {
                write!(formatter, "не удалось прочитать {}: {message}", path.display())
            }
            Self::Parse { path, message } => {
                write!(formatter, "не удалось разобрать {}: {message}", path.display())
            }
            Self::Write { path, message } => {
                write!(formatter, "не удалось записать {}: {message}", path.display())
            }
            Self::NoConfigDir => write!(formatter, "каталог конфигурации недоступен"),
        }
    }
}

impl std::error::Error for StoreError {}

/// Настройки интерфейса: секция `[ui]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiConfig {
    /// Режим темы: `system` / `dark` / `light`.
    pub theme: String,
    /// Язык интерфейса: `ru` / `en`.
    pub language: String,
    /// Плотность строк списка: `dense` / `cozy` / `comfortable`.
    pub density: String,
    /// Показывать ли окно эквалайзера.
    pub show_eq: bool,
    /// Показывать ли окно плейлиста.
    pub show_playlist: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: "system".to_owned(),
            language: "ru".to_owned(),
            density: "cozy".to_owned(),
            show_eq: true,
            show_playlist: true,
        }
    }
}

/// Геометрия одного окна: секция `[windows.*]`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowConfig {
    /// Позиция по горизонтали, если окно уже где-то стояло.
    pub x: Option<f32>,
    /// Позиция по вертикали.
    pub y: Option<f32>,
    /// Ширина (только у плейлиста).
    pub w: Option<f32>,
    /// Высота (только у плейлиста).
    pub h: Option<f32>,
}

/// Позиции и размеры трёх окон.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowsConfig {
    /// Проигрыватель.
    pub player: WindowConfig,
    /// Эквалайзер.
    pub equalizer: WindowConfig,
    /// Плейлист.
    pub playlist: WindowConfig,
}

/// Конфигурация приложения целиком.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Версия схемы файла.
    pub schema_version: u32,
    /// Настройки интерфейса.
    pub ui: UiConfig,
    /// Геометрия окон.
    pub windows: WindowsConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            ui: UiConfig::default(),
            windows: WindowsConfig::default(),
        }
    }
}

impl Config {
    /// Читает конфиг. Отсутствующий файл — значения по умолчанию.
    /// Битый файл откладывается в `<file>.bak` и тоже даёт ошибку: вызывающий
    /// решает, что делать (docs/06-persistence.md, §6).
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => {
                return Err(StoreError::Read {
                    path: path.to_path_buf(),
                    message: error.to_string(),
                });
            }
        };
        match text.parse::<DocumentMut>() {
            Ok(document) => Ok(Self::from_document(&document)),
            Err(error) => {
                let _ = std::fs::rename(path, path.with_extension("toml.bak"));
                Err(StoreError::Parse {
                    path: path.to_path_buf(),
                    message: error.to_string(),
                })
            }
        }
    }

    /// Пишет конфиг атомарно и сохраняет комментарии: сначала читаем текущий
    /// файл (если он есть) и правим значения в нём.
    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let mut document = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .unwrap_or_default();
        self.patch(&mut document);

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| StoreError::Write {
                path: path.to_path_buf(),
                message: error.to_string(),
            })?;
        }

        let temporary = path.with_extension("toml.tmp");
        {
            let mut file = std::fs::File::create(&temporary).map_err(|error| StoreError::Write {
                path: temporary.clone(),
                message: error.to_string(),
            })?;
            file.write_all(document.to_string().as_bytes())
                .map_err(|error| StoreError::Write {
                    path: temporary.clone(),
                    message: error.to_string(),
                })?;
            file.sync_all().map_err(|error| StoreError::Write {
                path: temporary.clone(),
                message: error.to_string(),
            })?;
        }
        std::fs::rename(&temporary, path).map_err(|error| StoreError::Write {
            path: path.to_path_buf(),
            message: error.to_string(),
        })
    }

    /// Переносит значения конфигурации в документ.
    fn patch(&self, document: &mut DocumentMut) {
        document["schema_version"] = value(self.schema_version as i64);
        document["ui"]["theme"] = value(self.ui.theme.clone());
        document["ui"]["language"] = value(self.ui.language.clone());
        document["ui"]["density"] = value(self.ui.density.clone());
        document["ui"]["show_eq"] = value(self.ui.show_eq);
        document["ui"]["show_playlist"] = value(self.ui.show_playlist);
        patch_window(document, "player", self.windows.player);
        patch_window(document, "equalizer", self.windows.equalizer);
        patch_window(document, "playlist", self.windows.playlist);
    }

    /// Читает значения конфигурации из документа.
    fn from_document(document: &DocumentMut) -> Self {
        let mut config = Self::default();
        if let Some(version) = document.get("schema_version").and_then(Item::as_integer) {
            config.schema_version = version as u32;
        }
        if let Some(ui) = document.get("ui").and_then(Item::as_table_like) {
            if let Some(theme) = ui.get("theme").and_then(Item::as_str) {
                config.ui.theme = theme.to_owned();
            }
            if let Some(language) = ui.get("language").and_then(Item::as_str) {
                config.ui.language = language.to_owned();
            }
            if let Some(density) = ui.get("density").and_then(Item::as_str) {
                config.ui.density = density.to_owned();
            }
            if let Some(show_eq) = ui.get("show_eq").and_then(Item::as_bool) {
                config.ui.show_eq = show_eq;
            }
            if let Some(show_playlist) = ui.get("show_playlist").and_then(Item::as_bool) {
                config.ui.show_playlist = show_playlist;
            }
        }
        config.windows = WindowsConfig {
            player: read_window(document, "player"),
            equalizer: read_window(document, "equalizer"),
            playlist: read_window(document, "playlist"),
        };
        config
    }
}

/// Записывает геометрию окна в документ.
fn patch_window(document: &mut DocumentMut, name: &str, window: WindowConfig) {
    if let Some(x) = window.x {
        document["windows"][name]["x"] = number(x);
    }
    if let Some(y) = window.y {
        document["windows"][name]["y"] = number(y);
    }
    if let Some(w) = window.w {
        document["windows"][name]["w"] = number(w);
    }
    if let Some(h) = window.h {
        document["windows"][name]["h"] = number(h);
    }
}

/// Читает геометрию окна из документа.
fn read_window(document: &DocumentMut, name: &str) -> WindowConfig {
    let Some(window) = document
        .get("windows")
        .and_then(Item::as_table_like)
        .and_then(|windows| windows.get(name))
        .and_then(Item::as_table_like)
    else {
        return WindowConfig::default();
    };
    WindowConfig {
        x: window.get("x").and_then(number_of),
        y: window.get("y").and_then(number_of),
        w: window.get("w").and_then(number_of),
        h: window.get("h").and_then(number_of),
    }
}

/// Значение TOML: целое без дробной части, иначе — float.
fn number(raw: f32) -> toml_edit::Value {
    if raw.fract() == 0.0 {
        value(raw as i64)
    } else {
        value(raw as f64)
    }
}

/// Число из элемента TOML: и целое, и дробное.
fn number_of(item: &Item) -> Option<f32> {
    match item {
        Item::Value(inner) => inner
            .as_float()
            .or_else(|| inner.as_integer().map(|value| value as f64))
            .map(|value| value as f32),
        _ => None,
    }
}
```

- [ ] **Шаг 6: подключить модули в `store/src/lib.rs`**

```rust
//! Конфигурация и состояние сессии GladPlayer.
//!
//! Форматы файлов и пути описаны в `docs/06-persistence.md`.

pub mod config;
pub mod paths;

pub use config::{Config, StoreError, UiConfig, WindowConfig, WindowsConfig};
```

- [ ] **Шаг 7: запустить тесты — должны пройти**

```powershell
cargo test -p gladplayer-store --test config
```

Ожидаемо: 6 тестов зелёные.

- [ ] **Шаг 8: коммит**

```bash
git add store/src store/tests
git commit -m "feat(store): add config file layer with atomic write"
```

---

### Задача 2: `ui` — рамка окна сообщает действие

**Файлы:**
- Изменить: `ui/src/widgets/frame.rs`
- Изменить: `ui/tests/frame_interaction.rs`
- Изменить: `app/src/window.rs` (точка вызова — чтобы крейт собирался)

**Интерфейсы:**
- `ui::widgets::frame::FrameAction` — `None` / `Minimize` / `Maximize` / `Close`
- `ui::widgets::frame::FrameOutcome` — поля `drag: egui::Response`,
  `action: FrameAction`
- `WindowFrame::show(&self, ui, palette) -> FrameOutcome` (было `-> egui::Response`)

- [ ] **Шаг 1: тест в `ui/tests/frame_interaction.rs` — падающий**

Заменить helper `frame()` и проверки кнопок:

```rust
/// Действие, запрошенное кнопками рамки в последнем кадре.
fn action(harness: &Harness<'_>) -> FrameAction {
    harness
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .and_then(|viewport| viewport.commands.first().cloned())
        .map(|_| FrameAction::None)
        .unwrap_or(FrameAction::None)
}
```

Заменить на полноценный захват действия: helper `frame()` возвращает
`(Harness<'static>, egui::Rect, Arc<Mutex<FrameAction>>)`, а в замыкании
харнесса:

```rust
let outcome = WindowFrame::new("Player").show(ui, &theme::DARK);
*sink.lock().expect("замок не отравлен") = Some(outcome.action);
```

Тесты:

```rust
#[test]
fn close_button_requests_close() {
    let (mut harness, window, action) = frame();
    let pos = egui::pos2(window.right() - 14.5, title_bar_y(window));

    press(&mut harness, pos);
    release(&mut harness, pos);

    assert_eq!(
        *action.lock().expect("замок не отравлен"),
        FrameAction::Close,
        "клик по крестику должен возвращать FrameAction::Close"
    );
}

#[test]
fn minimize_button_requests_minimize() {
    let (mut harness, window, action) = frame();
    let pos = egui::pos2(window.right() - 51.0, title_bar_y(window));

    press(&mut harness, pos);
    release(&mut harness, pos);

    assert_eq!(
        *action.lock().expect("замок не отравлен"),
        FrameAction::Minimize
    );
}
```

Тест `title_bar_drag_requests_start_drag` остаётся: перетаскивание — механизм
рамки, она по-прежнему шлёт `ViewportCommand::StartDrag`.

- [ ] **Шаг 2: запустить тест — должен упасть**

```powershell
cargo test -p gladplayer-ui --test frame_interaction
```

Ожидаемо: ошибка компиляции — нет `FrameAction`.

- [ ] **Шаг 3: реализовать `FrameAction` и `FrameOutcome` в `ui/src/widgets/frame.rs`**

```rust
/// Действие, запрошенное кнопками окна.
///
/// Рамка только сообщает о нажатии: политику (выход из приложения или
/// скрытие окна) решает крейт `app`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameAction {
    /// Ничего не нажато.
    #[default]
    None,
    /// Свернуть окно.
    Minimize,
    /// Развернуть окно.
    Maximize,
    /// Закрыть окно.
    Close,
}

/// Результат отрисовки рамки: ответ зоны перетаскивания и действие кнопки.
#[derive(Clone, Debug)]
pub struct FrameOutcome {
    /// Ответ зоны перетаскивания за титул.
    pub drag: egui::Response,
    /// Что запросили кнопки окна.
    pub action: FrameAction,
}
```

В `WindowFrame::show` заменить отправку команд на возврат действия:

```rust
    /// Отрисовать рамку в текущем `Ui`.
    ///
    /// Возвращает ответ зоны титульной полосы (он же отвечает за
    /// перетаскивание окна) и действие, запрошенное кнопками окна.
    pub fn show(&self, ui: &mut egui::Ui, palette: &Palette) -> FrameOutcome {
```

внутри: кнопка «свернуть» — `action = FrameAction::Minimize` вместо
`ViewportCommand::Minimized(true)`; кнопка «развернуть» — `FrameAction::Maximize`;
крестик — `FrameAction::Close` вместо `ViewportCommand::Close`. Отправка
`ViewportCommand::StartDrag` при перетаскивании остаётся в рамке.

- [ ] **Шаг 4: обновить точку вызова в `app/src/window.rs`**

```rust
                let outcome = WindowFrame::new(i18n::t("window.player.title")).show(ui, theme.palette);
                let _ = outcome.action;
```

- [ ] **Шаг 5: запустить тесты**

```powershell
cargo test -p gladplayer-ui
cargo clippy --workspace --all-targets -- -D warnings
```

Ожидаемо: тесты `ui` зелёные, clippy чист.

- [ ] **Шаг 6: коммит**

```bash
git add ui/src/widgets/frame.rs ui/tests/frame_interaction.rs app/src/window.rs
git commit -m "feat(ui): report window button actions from frame widget"
```

---

### Задача 3: `app` — чистые функции раскладки и ресайза

**Файлы:**
- Создать: `app/src/layout.rs`
- Тест: `app/tests/layout.rs`

**Интерфейсы (используются в задаче 4):**
- `app::layout::WindowKind` — `Player` / `Equalizer` / `Playlist`; `WindowKind::size() -> egui::Vec2`;
  `WindowKind::STACK: [WindowKind; 3]` (порядок сверху вниз)
- `app::layout::WindowGeometry` — `player`, `equalizer`, `playlist: Option<egui::Pos2>`,
  `playlist_size: Option<egui::Vec2>`
- `app::layout::stack_layout(egui::Rect) -> Vec<(WindowKind, egui::Pos2)>`
- `app::layout::positions(&WindowGeometry, egui::Rect) -> Vec<(WindowKind, egui::Pos2)>`
- `app::layout::ResizeEdge` — `Left` / `Right` / `Bottom`
- `app::layout::ResizeResult` — `size: egui::Vec2`, `position: Option<egui::Pos2>`
- `app::layout::edge_at(egui::Rect, egui::Pos2, f32) -> Option<ResizeEdge>`
- `app::layout::resize(egui::Rect, ResizeEdge, egui::Pos2, egui::Vec2) -> ResizeResult`

- [ ] **Шаг 1: тест `app/tests/layout.rs` — падающий**

```rust
//! Раскладка окон: дефолтный стек, восстановление позиций, ресайз.

use egui::{pos2, Rect, Vec2};
use gladplayer_app::layout::{
    ResizeEdge, WindowGeometry, WindowKind, edge_at, positions, resize, stack_layout,
};

/// Прямоугольник экрана 1920×1080.
fn screen() -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(1920.0, 1080.0))
}

#[test]
fn stack_order_is_player_eq_playlist() {
    let layout = stack_layout(screen());
    let kinds: Vec<WindowKind> = layout.iter().map(|(kind, _)| *kind).collect();

    assert_eq!(kinds, vec![WindowKind::Player, WindowKind::Equalizer, WindowKind::Playlist]);
}

#[test]
fn stack_gap_is_eight() {
    let layout = stack_layout(screen());
    let player = layout[0].1;
    let equalizer = layout[1].1;
    let playlist = layout[2].1;

    assert_eq!(equalizer.y - (player.y + WindowKind::Player.size().y), 8.0);
    assert_eq!(playlist.y - (equalizer.y + WindowKind::Equalizer.size().y), 8.0);
}

#[test]
fn stack_is_anchored_to_bottom_right() {
    let layout = stack_layout(screen());
    let x = layout[0].1.x;
    let playlist_bottom = layout[2].1.y + WindowKind::Playlist.size().y;

    assert_eq!(x, layout[1].1.x);
    assert_eq!(x, layout[2].1.x);
    assert_eq!(x + WindowKind::Player.size().x + 8.0, 1920.0);
    assert_eq!(playlist_bottom + 8.0, 1080.0);
}

#[test]
fn saved_position_is_kept_when_visible() {
    let geometry = WindowGeometry {
        player: Some(pos2(100.0, 200.0)),
        ..WindowGeometry::default()
    };

    let layout = positions(&geometry, screen());

    assert_eq!(layout[0].1, pos2(100.0, 200.0));
}

#[test]
fn saved_position_off_screen_falls_back_to_stack() {
    let geometry = WindowGeometry {
        player: Some(pos2(5000.0, 5000.0)),
        ..WindowGeometry::default()
    };

    let layout = positions(&geometry, screen());
    let stack = stack_layout(screen());

    assert_eq!(layout[0].1, stack[0].1);
}

#[test]
fn edge_detection_excludes_top_edge() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 292.0));

    assert_eq!(edge_at(rect, pos2(1.0, 1.0), 4.0), None, "верхний край — титул");
    assert_eq!(edge_at(rect, pos2(1.0, 100.0), 4.0), Some(ResizeEdge::Left));
    assert_eq!(edge_at(rect, pos2(418.0, 100.0), 4.0), Some(ResizeEdge::Right));
    assert_eq!(edge_at(rect, pos2(200.0, 290.0), 4.0), Some(ResizeEdge::Bottom));
}

#[test]
fn resize_keeps_minimum_size() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 292.0));

    let result = resize(rect, ResizeEdge::Right, pos2(10.0, 100.0), Vec2::new(320.0, 200.0));

    assert_eq!(result.size.x, 320.0);
    assert_eq!(result.position, None);
}

#[test]
fn resize_left_moves_window_origin() {
    let rect = Rect::from_min_size(pos2(100.0, 100.0), Vec2::new(420.0, 292.0));

    let result = resize(rect, ResizeEdge::Left, pos2(0.0, 150.0), Vec2::new(320.0, 200.0));

    assert_eq!(result.size.x, 420.0);
    assert_eq!(result.position, Some(pos2(0.0, 100.0)));
}
```

- [ ] **Шаг 2: запустить тест — должен упасть**

```powershell
cargo test -p gladplayer-app --test layout
```

Ожидаемо: ошибка компиляции — нет модуля `layout`.

- [ ] **Шаг 3: создать `app/src/layout.rs`**

```rust
//! Раскладка окон и ресайз: чистые функции без GUI (docs/02-ui-spec.md, §5).
//!
//! Все размеры — из токенов `ui::theme` (INV-2), координаты — логические
//! пункты (ui points), как в `ViewportInfo::outer_rect`.

use egui::{Pos2, Rect, Vec2};
use gladplayer_ui::theme;

/// Какое это окно.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowKind {
    /// Проигрыватель — корневое окно приложения.
    Player,
    /// Эквалайзер.
    Equalizer,
    /// Плейлист.
    Playlist,
}

impl WindowKind {
    /// Порядок окон в стеке сверху вниз (docs/02-ui-spec.md, §5).
    pub const STACK: [WindowKind; 3] = [Self::Player, Self::Equalizer, Self::Playlist];

    /// Размер окна по умолчанию — из токенов.
    pub fn size(self) -> Vec2 {
        match self {
            Self::Player => Vec2::new(theme::size::PLAYER_W, theme::size::PLAYER_H),
            Self::Equalizer => Vec2::new(theme::size::EQ_W, theme::size::EQ_H),
            Self::Playlist => Vec2::new(theme::size::PLAYLIST_W, theme::size::PLAYLIST_H),
        }
    }
}

/// Сохранённая геометрия окон.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowGeometry {
    /// Позиция проигрывателя.
    pub player: Option<Pos2>,
    /// Позиция эквалайзера.
    pub equalizer: Option<Pos2>,
    /// Позиция плейлиста.
    pub playlist: Option<Pos2>,
    /// Размер плейлиста.
    pub playlist_size: Option<Vec2>,
}

/// Позиции окон дефолтного стека: колонка в правом нижнем углу области.
///
/// Зазор между окнами — `WINDOW_GAP`, отступ от края — `SNAP_DISTANCE`.
pub fn stack_layout(area: Rect) -> Vec<(WindowKind, Pos2)> {
    let gap = theme::size::WINDOW_GAP;
    let margin = theme::size::SNAP_DISTANCE;
    let height: f32 = WindowKind::STACK
        .iter()
        .map(|kind| kind.size().y)
        .sum::<f32>()
        + gap * (WindowKind::STACK.len() as f32 - 1.0);
    let width = theme::size::PLAYER_W;

    let x = theme::snap(area.right() - width - margin);
    let mut y = theme::snap(area.bottom() - height - margin);

    let mut layout = Vec::with_capacity(WindowKind::STACK.len());
    for kind in WindowKind::STACK {
        layout.push((kind, Pos2::new(x, y)));
        y = theme::snap(y + kind.size().y + gap);
    }
    layout
}

/// Позиции окон: сохранённые, если помещаются на экране, иначе — стек.
pub fn positions(geometry: &WindowGeometry, area: Rect) -> Vec<(WindowKind, Pos2)> {
    let stack = stack_layout(area);
    stack
        .iter()
        .map(|(kind, fallback)| {
            let saved = match kind {
                WindowKind::Player => geometry.player,
                WindowKind::Equalizer => geometry.equalizer,
                WindowKind::Playlist => geometry.playlist,
            };
            let position = match saved {
                Some(position) if area.contains(Rect::from_min_size(position, kind.size())) => {
                    position
                }
                _ => *fallback,
            };
            (*kind, position)
        })
        .collect()
}

/// Край окна, за который тянут.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeEdge {
    /// Левый край — окно растёт влево.
    Left,
    /// Правый край.
    Right,
    /// Нижний край.
    Bottom,
}

/// Результат перетаскивания края окна.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeResult {
    /// Новый размер окна.
    pub size: Vec2,
    /// Новая позиция окна, если она изменилась.
    pub position: Option<Pos2>,
}

/// Край под указателем. Верхний край не участвует: там титульная полоса.
pub fn edge_at(window: Rect, pointer: Pos2, thickness: f32) -> Option<ResizeEdge> {
    if !window.contains(pointer) {
        return None;
    }
    if pointer.x <= window.left() + thickness {
        return Some(ResizeEdge::Left);
    }
    if pointer.x >= window.right() - thickness {
        return Some(ResizeEdge::Right);
    }
    if pointer.y >= window.bottom() - thickness {
        return Some(ResizeEdge::Bottom);
    }
    None
}

/// Новый размер и позиция окна после перетаскивания края.
pub fn resize(window: Rect, edge: ResizeEdge, pointer: Pos2, minimum: Vec2) -> ResizeResult {
    match edge {
        ResizeEdge::Right => ResizeResult {
            size: Vec2::new(
                theme::snap((pointer.x - window.left()).max(minimum.x)),
                window.height(),
            ),
            position: None,
        },
        ResizeEdge::Bottom => ResizeResult {
            size: Vec2::new(
                window.width(),
                theme::snap((pointer.y - window.top()).max(minimum.y)),
            ),
            position: None,
        },
        ResizeEdge::Left => {
            let width = theme::snap((window.right() - pointer.x).max(minimum.x));
            ResizeResult {
                size: Vec2::new(width, window.height()),
                position: Some(Pos2::new(window.right() - width, window.top())),
            }
        }
    }
}
```

Подключить модуль в `app/src/main.rs`:

```rust
mod brand;
mod fonts;
mod layout;
mod state;
mod window;
```

- [ ] **Шаг 4: запустить тесты**

```powershell
cargo test -p gladplayer-app --test layout
```

Ожидаемо: 7 тестов зелёные.

- [ ] **Шаг 5: коммит**

```bash
git add app/src/layout.rs app/src/main.rs app/tests/layout.rs
git commit -m "feat(app): add window layout and resize helpers"
```

---

### Задача 4: `app` — три окна, горячие клавиши, ресайз, сохранение

**Файлы:**
- Изменить: `app/src/state.rs`
- Создать: `app/src/windows.rs`
- Изменить: `app/src/window.rs`
- Изменить: `app/src/main.rs`
- Тест: `app/tests/windows.rs`

**Интерфейсы:**
- `app::state::AppState` — `theme`, `density`, `show_eq`, `show_playlist`,
  `geometry: WindowGeometry`, `dirty: bool`
- `app::state::SharedState` — `Arc<Mutex<AppState>>`
- `app::windows::WindowSpec` — `kind`, `viewport_id()`, `title_key()`, `resizable`, `minimum`
- `app::windows::toggle(&SharedState, WindowKind)`
- `app::windows::outcome_for(WindowKind, FrameAction) -> WindowOutcome`
- `app::windows::WindowOutcome` — `None` / `Exit` / `Hide(WindowKind)`

- [ ] **Шаг 1: тест `app/tests/windows.rs` — падающий**

```rust
//! Политика окон: переключение видимости и реакция на кнопки рамки.

use std::sync::{Arc, Mutex};

use gladplayer_app::state::AppState;
use gladplayer_app::windows::{WindowKind, WindowOutcome, outcome_for, toggle};
use gladplayer_ui::widgets::frame::FrameAction;

fn state() -> Arc<Mutex<AppState>> {
    Arc::new(Mutex::new(AppState::default()))
}

#[test]
fn toggle_flips_visibility() {
    let state = state();

    toggle(&state, WindowKind::Equalizer);
    assert!(!state.lock().expect("замок не отравлен").show_eq);

    toggle(&state, WindowKind::Equalizer);
    assert!(state.lock().expect("замок не отравлен").show_eq);
}

#[test]
fn player_close_exits_the_application() {
    assert_eq!(
        outcome_for(WindowKind::Player, FrameAction::Close),
        WindowOutcome::Exit
    );
}

#[test]
fn other_windows_close_hides_them() {
    assert_eq!(
        outcome_for(WindowKind::Equalizer, FrameAction::Close),
        WindowOutcome::Hide(WindowKind::Equalizer)
    );
    assert_eq!(
        outcome_for(WindowKind::Playlist, FrameAction::Close),
        WindowOutcome::Hide(WindowKind::Playlist)
    );
}

#[test]
fn minimize_only_minimizes() {
    assert_eq!(
        outcome_for(WindowKind::Player, FrameAction::Minimize),
        WindowOutcome::None
    );
}
```

- [ ] **Шаг 2: запустить тест — должен упасть**

```powershell
cargo test -p gladplayer-app --test windows
```

- [ ] **Шаг 3: расширить `app/src/state.rs`**

```rust
//! Состояние приложения — единственный источник истины для UI (INV-5).
//!
//! Виджеты не хранят собственное состояние: всё, что нужно знать
//! интерфейсу, лежит здесь и передаётся в отрисовку срезом `&AppState`.

use std::sync::{Arc, Mutex};

use gladplayer_ui::Density;
use gladplayer_ui::theme::ThemeMode;

use crate::layout::WindowGeometry;

/// Состояние, общее для трёх окон.
pub type SharedState = Arc<Mutex<AppState>>;

/// Состояние приложения.
#[derive(Clone, Debug)]
pub struct AppState {
    /// Тема оформления: `System` / `Dark` / `Light`.
    pub theme: ThemeMode,
    /// Плотность строк списка.
    pub density: Density,
    /// Показывать ли окно эквалайзера.
    pub show_eq: bool,
    /// Показывать ли окно плейлиста.
    pub show_playlist: bool,
    /// Геометрия окон: позиции и размер плейлиста.
    pub geometry: WindowGeometry,
    /// Признак несохранённой геометрии.
    pub dirty: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            density: Density::Cozy,
            show_eq: true,
            show_playlist: true,
            geometry: WindowGeometry::default(),
            dirty: false,
        }
    }
}
```

Метод `from_environment` (SLATE_THEME) сохраняется без изменений.

- [ ] **Шаг 4: создать `app/src/windows.rs`**

```rust
//! Описание трёх окон и политика поведения (docs/02-ui-spec.md, §1, §5).

use std::sync::{Arc, Mutex};

use eframe::egui::ViewportId;
use gladplayer_ui::widgets::frame::FrameAction;

use crate::layout::WindowKind;
use crate::state::SharedState;

/// Описание окна приложения.
#[derive(Clone, Copy, Debug)]
pub struct WindowSpec {
    /// Какое это окно.
    pub kind: WindowKind,
    /// Ключ заголовка в таблицах i18n.
    pub title_key: &'static str,
    /// Ресайзится ли окно.
    pub resizable: bool,
    /// Минимальный размер (только для ресайзного окна).
    pub minimum: Option<egui::Vec2>,
}

/// Проигрыватель — корневое окно.
pub const PLAYER: WindowSpec = WindowSpec {
    kind: WindowKind::Player,
    title_key: "window.player.title",
    resizable: false,
    minimum: None,
};

/// Эквалайзер.
pub const EQUALIZER: WindowSpec = WindowSpec {
    kind: WindowKind::Equalizer,
    title_key: "window.eq.title",
    resizable: false,
    minimum: None,
};

/// Плейлист — единственное ресайзное окно.
pub const PLAYLIST: WindowSpec = WindowSpec {
    kind: WindowKind::Playlist,
    title_key: "window.playlist.title",
    resizable: true,
    minimum: Some(egui::Vec2::new(
        gladplayer_ui::theme::size::PLAYLIST_MIN_W,
        gladplayer_ui::theme::size::PLAYLIST_MIN_H,
    )),
};

impl WindowSpec {
    /// Устойчивый идентификатор вьюпорта.
    pub fn viewport_id(&self) -> ViewportId {
        match self.kind {
            WindowKind::Player => ViewportId::ROOT,
            WindowKind::Equalizer => ViewportId::from_hash_of("gladplayer/eq"),
            WindowKind::Playlist => ViewportId::from_hash_of("gladplayer/playlist"),
        }
    }
}

/// Что делать с окном по действию рамки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowOutcome {
    /// Ничего не делать.
    None,
    /// Закрыть приложение.
    Exit,
    /// Скрыть окно.
    Hide(WindowKind),
}

/// Политика: проигрыватель закрывает приложение, остальные окна скрываются.
pub fn outcome_for(kind: WindowKind, action: FrameAction) -> WindowOutcome {
    match action {
        FrameAction::Close => match kind {
            WindowKind::Player => WindowOutcome::Exit,
            other => WindowOutcome::Hide(other),
        },
        _ => WindowOutcome::None,
    }
}

/// Переключить видимость окна.
pub fn toggle(state: &SharedState, kind: WindowKind) {
    let Ok(mut state) = state.lock() else {
        return;
    };
    match kind {
        WindowKind::Equalizer => state.show_eq = !state.show_eq,
        WindowKind::Playlist => state.show_playlist = !state.show_playlist,
        WindowKind::Player => {}
    }
    state.dirty = true;
}

/// Общее состояние из `Arc<Mutex<…>>`.
pub type Shared = Arc<Mutex<crate::state::AppState>>;
```

- [ ] **Шаг 5: переписать `app/src/window.rs`**

Ключевые части (полный файл — по образцу ниже):

```rust
//! Три окна приложения: проигрыватель, эквалайзер, плейлист.
//!
//! Корневой вьюпорт — проигрыватель; эквалайзер и плейлист — отложенные
//! вьюпорты egui (`show_viewport_deferred`). Общее состояние — `SharedState`
//! (INV-5).

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, ViewportBuilder, ViewportId};
use eframe::{App, CreationContext, NativeOptions};

use gladplayer_store::Config;
use gladplayer_ui::i18n;
use gladplayer_ui::theme::{self, Theme};
use gladplayer_ui::widgets::frame::WindowFrame;

use crate::brand;
use crate::fonts;
use crate::layout::{self, WindowGeometry, WindowKind};
use crate::state::{AppState, SharedState};
use crate::windows::{self, WindowOutcome, WindowSpec};

/// Как часто сохраняется геометрия.
const SAVE_INTERVAL: Duration = Duration::from_millis(500);

/// Толщина зоны ресайза, px.
const RESIZE_THICKNESS: f32 = 4.0;

/// Приложение: корневое окно проигрывателя и дочерние окна.
pub struct PlayerApp {
    state: SharedState,
    config: Config,
    config_path: Option<PathBuf>,
    last_save: Instant,
    prepared: HashSet<ViewportId>,
}

impl PlayerApp {
    /// Создаёт приложение из конфигурации.
    pub fn new(config: Config, config_path: Option<PathBuf>) -> Self {
        let mut state = AppState::from_environment();
        state.show_eq = config.ui.show_eq;
        state.show_playlist = config.ui.show_playlist;
        state.geometry = geometry_from_config(&config);
        Self {
            state: Arc::new(Mutex::new(state)),
            config,
            config_path,
            last_save: Instant::now(),
            prepared: HashSet::new(),
        }
    }
}
```

Далее — `impl App for PlayerApp`:

```rust
impl App for PlayerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let theme = {
            let state = self.state.lock().expect("замок не отравлен");
            Theme::resolve(state.theme, ctx.style().visuals.dark_mode)
        };
        theme::apply(ctx, &theme);
        ctx.set_fonts(fonts::system_fonts());

        self.declare_children(ctx);
        self.draw_player(ctx, theme.palette);
        self.track_geometry(ctx);
        self.save_if_needed();
    }
}
```

`declare_children` объявляет видимые дочерние окна:

```rust
    /// Объявить видимые дочерние окна. Скрытое окно не объявляется — egui
    /// закрывает его в конце прохода.
    fn declare_children(&mut self, ctx: &egui::Context) {
        let (show_eq, show_playlist, geometry) = {
            let state = self.state.lock().expect("замок не отравлен");
            (state.show_eq, state.show_playlist, state.geometry)
        };
        let area = monitor_area(ctx);
        let positions = layout::positions(&geometry, area);
        let specs = [windows::EQUALIZER, windows::PLAYLIST];
        for spec in specs {
            let visible = match spec.kind {
                WindowKind::Equalizer => show_eq,
                WindowKind::Playlist => show_playlist,
                WindowKind::Player => true,
            };
            if !visible {
                continue;
            }
            let position = positions
                .iter()
                .find(|(kind, _)| *kind == spec.kind)
                .map(|(_, position)| *position)
                .unwrap_or(Pos2::ZERO);
            let mut builder = ViewportBuilder::default()
                .with_title(i18n::t(spec.title_key))
                .with_inner_size(spec.kind.size())
                .with_decorations(false)
                .with_resizable(spec.resizable)
                .with_position(position);
            if let Some(minimum) = spec.minimum {
                builder = builder.with_min_inner_size(minimum);
            }
            let state = Arc::clone(&self.state);
            ctx.show_viewport_deferred(spec.viewport_id(), builder, move |ctx, _class| {
                draw_child(ctx, spec, Arc::clone(&state));
            });
        }
    }
```

`draw_child` рисует окно и обрабатывает клавиши и кнопки:

```rust
/// Отрисовать содержимое дочернего окна.
fn draw_child(ctx: &egui::Context, spec: WindowSpec, state: SharedState) {
    let theme = {
        let guard = state.lock().expect("замок не отравлен");
        Theme::resolve(guard.theme, ctx.style().visuals.dark_mode)
    };
    theme::apply(ctx, &theme);
    ctx.set_fonts(fonts::system_fonts());

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let palette = theme.palette;
            ui.painter().rect_filled(
                ui.max_rect(),
                egui::CornerRadius::same(theme::radius::PANEL as u8),
                theme::to_color32(palette.surface),
            );
            let outcome = WindowFrame::new(i18n::t(spec.title_key))
                .with_maximize(spec.kind == WindowKind::Playlist)
                .show(ui, palette);
            match windows::outcome_for(spec.kind, outcome.action) {
                WindowOutcome::Exit => {
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Close);
                }
                WindowOutcome::Hide(kind) => {
                    windows::toggle(&state, kind);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
                WindowOutcome::None => {}
            }
        });
}
```

Горячие клавиши — общий обработчик, вызываемый из обоих путей отрисовки:

```rust
/// Обработать глобальные клавиши: `E` — эквалайзер, `L` — плейлист.
fn handle_shortcuts(ctx: &egui::Context, state: &SharedState) {
    let mut changed = None;
    ctx.input(|input| {
        if input.key_pressed(egui::Key::E) {
            changed = Some(WindowKind::Equalizer);
        } else if input.key_pressed(egui::Key::L) {
            changed = Some(WindowKind::Playlist);
        }
    });
    if let Some(kind) = changed {
        windows::toggle(state, kind);
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}
```

`track_geometry` запоминает перемещения и размеры:

```rust
    /// Запомнить текущую позицию окон, если она изменилась.
    fn track_geometry(&mut self, ctx: &egui::Context) {
        let outer = ctx.input(|input| input.viewport().outer_rect);
        let Some(rect) = outer else {
            return;
        };
        let kind = if ctx.viewport_id() == ViewportId::ROOT {
            WindowKind::Player
        } else if ctx.viewport_id() == windows::EQUALIZER.viewport_id() {
            WindowKind::Equalizer
        } else {
            WindowKind::Playlist
        };
        let mut state = self.state.lock().expect("замок не отравлен");
        let geometry = &mut state.geometry;
        let changed = match kind {
            WindowKind::Player => set_position(&mut geometry.player, rect.min),
            WindowKind::Equalizer => set_position(&mut geometry.equalizer, rect.min),
            WindowKind::Playlist => {
                let size = rect.size();
                let changed = set_position(&mut geometry.playlist, rect.min);
                if geometry.playlist_size != Some(size) {
                    geometry.playlist_size = Some(size);
                    true
                } else {
                    changed
                }
            }
        };
        if changed {
            state.dirty = true;
        }
    }
```

`save_if_needed` пишет конфиг не чаще, чем раз в `SAVE_INTERVAL`:

```rust
    /// Сохранить геометрию, если она изменилась и прошло достаточно времени.
    fn save_if_needed(&mut self) {
        if self.last_save.elapsed() < SAVE_INTERVAL {
            return;
        }
        let dirty = {
            let mut state = self.state.lock().expect("замок не отравлен");
            let dirty = state.dirty;
            state.dirty = false;
            dirty
        };
        if !dirty {
            return;
        }
        let Some(path) = self.config_path.clone() else {
            return;
        };
        let geometry = {
            let state = self.state.lock().expect("замок не отравлен");
            state.geometry
        };
        self.config.windows.player = window_config(geometry.player, None, None);
        self.config.windows.equalizer = window_config(geometry.equalizer, None, None);
        self.config.windows.playlist = window_config(
            geometry.playlist,
            geometry.playlist_size.map(|size| size.x),
            geometry.playlist_size.map(|size| size.y),
        );
        if let Err(error) = self.config.save(&path) {
            tracing::warn!(%error, "не удалось сохранить конфигурацию");
        }
        self.last_save = Instant::now();
    }
```

Вспомогательные функции:

```rust
/// Запомнить позицию окна; вернуть `true`, если она изменилась.
fn set_position(slot: &mut Option<egui::Pos2>, position: egui::Pos2) -> bool {
    if *slot == Some(position) {
        return false;
    }
    *slot = Some(position);
    true
}

/// Конфигурация окна из сохранённой геометрии.
fn window_config(
    position: Option<egui::Pos2>,
    width: Option<f32>,
    height: Option<f32>,
) -> gladplayer_store::WindowConfig {
    gladplayer_store::WindowConfig {
        x: position.map(|position| position.x),
        y: position.map(|position| position.y),
        w: width,
        h: height,
    }
}

/// Геометрия окон из конфигурации.
fn geometry_from_config(config: &Config) -> WindowGeometry {
    WindowGeometry {
        player: position(config.windows.player.x, config.windows.player.y),
        equalizer: position(config.windows.equalizer.x, config.windows.equalizer.y),
        playlist: position(config.windows.playlist.x, config.windows.playlist.y),
        playlist_size: match (config.windows.playlist.w, config.windows.playlist.h) {
            (Some(width), Some(height)) => Some(egui::Vec2::new(width, height)),
            _ => None,
        },
    }
}

/// Позиция из пары координат.
fn position(x: Option<f32>, y: Option<f32>) -> Option<egui::Pos2> {
    match (x, y) {
        (Some(x), Some(y)) => Some(egui::Pos2::new(x, y)),
        _ => None,
    }
}

/// Прямоугольник монитора: egui отдаёт только полный размер экрана.
fn monitor_area(ctx: &egui::Context) -> egui::Rect {
    let size = ctx.input(|input| input.viewport().monitor_size);
    match size {
        Some(size) => egui::Rect::from_min_size(egui::Pos2::ZERO, size),
        None => egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1920.0, 1080.0)),
    }
}
```

- [ ] **Шаг 6: обновить `app/src/main.rs`**

```rust
mod brand;
mod fonts;
mod layout;
mod state;
mod window;
mod windows;

use anyhow::Result;
use tracing_subscriber::EnvFilter;

use crate::window::PlayerApp;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!(
        app = brand::APP_NAME,
        version = brand::APP_VERSION,
        "старт приложения"
    );

    let config_path = gladplayer_store::paths::config_file();
    let config = match &config_path {
        Some(path) => match gladplayer_store::Config::load(path) {
            Ok(config) => config,
            Err(error) => {
                tracing::warn!(%error, "конфигурация не прочитана — берём значения по умолчанию");
                gladplayer_store::Config::default()
            }
        },
        None => {
            tracing::warn!("каталог конфигурации недоступен — настройки не сохраняются");
            gladplayer_store::Config::default()
        }
    };

    eframe::run_native(
        brand::APP_NAME,
        window::native_options(config.windows.player),
        Box::new(|_cc| Ok(Box::new(PlayerApp::new(config, config_path)))),
    )
    .map_err(Into::into)
}
```

`native_options` теперь принимает сохранённую позицию:

```rust
/// Параметры нативного окна: без декора, фиксированный размер.
pub fn native_options(player: gladplayer_store::WindowConfig) -> NativeOptions {
    let mut viewport = ViewportBuilder::default()
        .with_title(brand::APP_NAME)
        .with_inner_size([theme::size::PLAYER_W, theme::size::PLAYER_H])
        .with_decorations(false)
        .with_resizable(false);
    if let (Some(x), Some(y)) = (player.x, player.y) {
        viewport = viewport.with_position(egui::Pos2::new(x, y));
    }
    NativeOptions {
        viewport,
        ..Default::default()
    }
}
```

- [ ] **Шаг 7: подключить ресайз плейлиста**

В `draw_child`, если `spec.resizable`, после рамки добавить обработку краёв:

```rust
            if spec.resizable {
                resize_handles(ui, ctx, spec);
            }
```

```rust
/// Зоны ресайза у краёв окна (верхний край — титул, он не ресайзится).
fn resize_handles(ui: &mut egui::Ui, ctx: &egui::Context, spec: WindowSpec) {
    let Some(minimum) = spec.minimum else {
        return;
    };
    let window = ui.max_rect();
    let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    let Some(edge) = layout::edge_at(window, pointer, RESIZE_THICKNESS) else {
        return;
    };
    let cursor = match edge {
        layout::ResizeEdge::Left | layout::ResizeEdge::Right => {
            egui::CursorIcon::ResizeHorizontal
        }
        layout::ResizeEdge::Bottom => egui::CursorIcon::ResizeVertical,
    };
    ui.ctx().set_cursor_icon(cursor);

    let response = ui.interact(window, ui.id().with("resize"), egui::Sense::drag());
    if response.dragged() {
        let result = layout::resize(window, edge, pointer, minimum);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(result.size));
        if let Some(position) = result.position {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(position));
        }
    }
}
```

- [ ] **Шаг 8: запустить тесты и линтеры**

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

- [ ] **Шаг 9: коммит**

```bash
git add app/src app/tests
git commit -m "feat(app): open three windows with saved layout and shortcuts"
```

---

### Задача 5: документы, ручная проверка, замеры

**Файлы:**
- Изменить: `docs/06-persistence.md` (формулировка §2 про геометрию окон)
- Изменить: `docs/09-roadmap.md` (M0-4 — закрыто)
- Изменить: `README.md` (статус)

- [ ] **Шаг 1: поправить `docs/06-persistence.md`, §2**

Строку таблицы файлов:

```markdown
| `session.json` | JSON | состояние между запусками: плейлист, позиция, EQ |
```

и добавить в таблицу файлов `config.toml`:

```markdown
| `config.toml` | TOML | настройки (тема, язык, плотность, ресемплер, устройства), геометрия окон (`[windows.*]`) |
```

- [ ] **Шаг 2: отметить M0-4 в `docs/09-roadmap.md`**

```markdown
**M0-4 — три окна и раскладка.** Проигрыватель, эквалайзер, плейлист; стек по умолчанию,
сохранение геометрии.
AC: окна открываются в правильных позициях, позиции восстанавливаются после перезапуска;
`E`/`L` скрывают и показывают окна.
Статус: закрыто (`feat/m0-windows`); окна — отложенные вьюпорты egui.
```

- [ ] **Шаг 3: обновить `README.md`**

В разделе «Статус» перечислить закрытые задачи до M0-4 и следующую веху M0-5.

- [ ] **Шаг 4: ручная проверка (docs/08-quality.md, §5)**

Проверить на Windows:

1. `cargo run -p gladplayer-app` — открываются три окна стеком в правом нижнем углу.
2. `E` и `L` скрывают и показывают эквалайзер и плейлист; работает из любого окна.
3. Перетаскивание окна за титул; после перезапуска позиция сохраняется.
4. Ресайз плейлиста за левый, правый и нижний край; верхний край не ресайзится; размер сохраняется.
5. Крестик проигрывателя завершает приложение; крестик эквалайзера — скрывает окно.
6. `config.toml` создан в `%APPDATA%\Slate\`, комментарии в нём сохраняются после записи.

- [ ] **Шаг 5: замеры бюджета**

- старт до первого кадра: медиана 10 прогонов (бюджет ≤300 мс);
- RSS после старта (бюджет ≤45 МБ).

Результаты — в описание PR.

- [ ] **Шаг 6: коммит и открыть PR**

```bash
git add docs README.md
git commit -m "docs(repo): mark M0-4 closed and fix persistence wording"
```

PR: `feat/m0-windows` → `feat/m0-window`. Перед созданием — согласование с
пользователем (AGENTS.md, §6: «Спросить перед любым PR»).

---

## Самопроверка плана

**Покрытие спецификации:** §4.1 вьюпорты — задачи 4; §4.2 состояние — задачи 3–4;
§4.3 модули — задачи 1–4; §5 раскладка — задача 3; §6 конфигурация — задача 1;
§7 взаимодействие — задача 4; §8 ошибки — задачи 1 и 4; §9 тесты — задачи 1–4;
§10 отклонения — в описании PR; §12 порядок работ — задачи 1–5.

**Типы:** `WindowKind` определён в задаче 3 и используется в задаче 4;
`WindowGeometry` — задача 3, используется в задаче 4; `Config`/`WindowConfig` —
задача 1, используются в задаче 4; `FrameAction` — задача 2, используется в
задаче 4.

**Пробелы:** портативный режим (`portable.marker`) и снап окон сознательно вне
объёма (спецификация, §10).
