# M0-1 + M0-2: каркас workspace и frameless-окно — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Собрать workspace из шести крейтов с туллингом и CI (M0-1) и открыть одно frameless-окно проигрывателя 420×170 с титульной полосой, перетаскиванием и кнопкой закрытия (M0-2).

**Architecture:** Крейты-пакеты `gladplayer-{app,ui,audio,library,store}` + `xtask`; зависимости строго `app → ui → library → store`, `app → audio`, `audio → store`. `ui` — единственный крейт, знающий про `egui`: он держит палитру (`ui::theme`), локализацию (`ui::i18n`) и виджет рамки окна (`ui::widgets::frame`). `app` держит `AppState` и цикл событий; UI читает `&AppState` (INV-5).

**Tech Stack:** Rust 1.100.1 (edition 2024), `winit` + `egui` (+ `egui_winit`, `egui_wgpu`, `wgpu`), `serde`/`toml`/`serde_json`, `anyhow`, `thiserror`, `tracing`.

**Design:** `docs/superpowers/specs/2026-12-03-m0-skeleton-window-design.md`

## Global Constraints

- Rust-канал зафиксирован в `rust-toolchain.toml`: `1.100.1`, компоненты `rustfmt`, `clippy`.
- Цвет, размер шрифта, отступ и радиус задаются только через `ui::theme` (INV-1, INV-2). Hex-литерал вне `ui/src/theme.rs` — дефект.
- Пользовательские строки — только через `ui::i18n::t(key)`; в разметке строк нет (INV-9).
- `unsafe` запрещён на уровне workspace (`unsafe_code = "forbid"`), `// SAFETY:` не нужен, пока нет `unsafe` (INV-6).
- Каждая новая зависимость — отдельный коммит с обоснованием (INV-7); лицензии — из `deny.toml`.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` — зелёные.
- Один PR — одна задача roadmap; ≤400 изменённых строк.
- Коммиты: `<тип>(<скоуп>): <императив>` — `feat(ui): add window frame widget`.

---

## Структура файлов

| Файл | Ответственность |
|---|---|
| `Cargo.toml` | workspace: members, edition, workspace-lints, path-зависимости |
| `rust-toolchain.toml` | зафиксированный канал Rust |
| `deny.toml` | лицензии/advsories для `cargo deny` |
| `.github/workflows/ci.yml` | задачи `lint`, `test`, `bench`, `package` |
| `app/src/main.rs` | точка входа, запуск цикла событий |
| `app/src/brand.rs` | `APP_NAME`, `APP_VERSION` |
| `app/src/state.rs` | `AppState` — источник истины (INV-5) |
| `app/src/window.rs` | создание окна, egui-контекст, шрифты, `WindowFrame` |
| `ui/src/lib.rs` | корень крейта, тип `Density` |
| `ui/src/theme.rs` | токены дизайн-системы (перенесён из `design/tokens.rs`) |
| `ui/src/i18n.rs` | разбор `i18n/*.toml`, `t(key)` |
| `ui/i18n/ru.toml`, `ui/i18n/en.toml` | строки интерфейса |
| `ui/src/widgets/frame.rs` | `WindowFrame`: титул, грип, кнопки, drag-зона |
| `ui/tests/theme_matches_json.rs` | палитра Rust == `design/tokens.json` |
| `ui/tests/i18n.rs` | ключи ru/en совпадают, `t()` возвращает строку |

---

### Task 1: Workspace-каркас (M0-1)

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `deny.toml`, `.gitignore`, `.github/workflows/ci.yml`
- Create: `app/Cargo.toml`, `app/src/main.rs`, `app/src/brand.rs`, `app/src/state.rs`
- Create: `ui/Cargo.toml`, `ui/src/lib.rs`, `audio/Cargo.toml`, `audio/src/lib.rs`
- Create: `library/Cargo.toml`, `library/src/lib.rs`, `library/src/playlist.rs`
- Create: `store/Cargo.toml`, `store/src/lib.rs`, `xtask/Cargo.toml`, `xtask/src/main.rs`

**Interfaces:**
- Produces: пакеты `gladplayer-app|ui|audio|library|store`, `xtask`; workspace-линты (`unsafe_code = "forbid"`), `gladplayer_ui::Density`, `gladplayer_app::state::AppState` (пока приватный модуль бинаря).

- [ ] **Step 1: Создать манифесты и исходники шести крейтов**

`Cargo.toml` (workspace) — members `app ui audio library store xtask`, `resolver = "3"`, `edition = "2024"`, `rust-version = "1.85"`, workspace-lints. Каждый крейт: `version.workspace = true`, `[lints] workspace = true`.

- [ ] **Step 2: Проверить сборку**

Run: `cargo build --workspace`
Expected: успех, 6 пакетов собраны, без предупреждений.

- [ ] **Step 3: Проверить формат и линты**

Run: `cargo fmt --all --check` → пусто; `cargo clippy --workspace --all-targets -- -D warnings` → без ошибок.

- [ ] **Step 4: Коммит**

```bash
git add Cargo.toml rust-toolchain.toml deny.toml .gitignore .github app ui audio library store xtask
git commit -m "chore(workspace): scaffold six crates with lint and CI skeleton"
```

---

### Task 2: Зависимости слоя отрисовки

**Files:**
- Modify: `ui/Cargo.toml`, `app/Cargo.toml`

**Interfaces:**
- Consumes: крейты из Task 1.
- Produces: `egui`, `egui_winit`, `egui_wgpu`, `wgpu`, `winit` в `ui`/`app`; `serde`, `serde_json`, `toml` для конфигурации и локализации.

- [ ] **Step 1: Добавить зависимости**

```bash
cargo add --package gladplayer-ui egui egui_winit egui_wgpu wgpu
cargo add --package gladplayer-app winit
cargo add --package gladplayer-ui serde --features derive
cargo add --package gladplayer-ui toml
cargo add --package gladplayer-store serde --features derive
cargo add --package gladplayer-store toml
cargo add --package gladplayer-store serde_json
cargo add --package gladplayer-ui --dev serde_json
```

- [ ] **Step 2: Проверить разрешение версий**

Run: `cargo tree -p gladplayer-ui --depth 1`
Expected: egui/wgpu-стек разрешён без конфликтов; версии зафиксированы в `Cargo.lock`.

- [ ] **Step 3: Коммит с обоснованием (INV-7)**

```bash
git add ui/Cargo.toml app/Cargo.toml Cargo.lock
git commit -m "deps(ui): add egui, winit and wgpu stack

egui + egui_winit + egui_wgpu — immediate-mode отрисовка по ADR-0004,
wgpu-рендер по ADR-0003. winit — окна и frameless-режим по ADR-0005.
Лицензии MIT/Apache-2.0, совместимы с GPL-3.0 проекта.
Замена: нет — egui выбран в ADR-0004, альтернативы отвергнуты там же."
```

---

### Task 3: Токены дизайн-системы в `ui::theme`

**Files:**
- Create (перенос): `ui/src/theme.rs` ← `design/tokens.rs`
- Modify: `ui/src/lib.rs` — тип `Density`
- Create: `ui/tests/theme_matches_json.rs`

**Interfaces:**
- Produces: `gladplayer_ui::theme::{Palette, Rgba, DARK, LIGHT, Theme, ThemeMode, space, radius, size, icon, TypeScale, px, snap, mono_family}`; `gladplayer_ui::Density`; `theme::to_color32(Rgba) -> egui::Color32`.

- [ ] **Step 1: Перенести файл токенов**

`git mv design/tokens.rs ui/src/theme.rs` (файл уже перенесён; в коммите — фиксация переноса).

- [ ] **Step 2: Добавить `Density` и `to_color32`**

В `ui/src/lib.rs`:

```rust
/// Плотность строк списка: `dense` / `cozy` / `comfortable`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Density {
    /// Плотный список: 24 px на строку.
    Dense,
    /// Обычный список: 28 px на строку.
    #[default]
    Cozy,
    /// Свободный список: 32 px на строку.
    Comfortable,
}
```

В `ui/src/theme.rs` — конвертация в цвет egui:

```rust
impl Palette {
    /// Экземпляр палитры для egui.
    pub fn colors(&self) -> egui::Colors {
        egui::Colors {
            background: to_color32(self.background),
            surface: to_color32(self.surface),
            ...
        }
    }
}

/// Приведение токена цвета к `egui::Color32`.
pub fn to_color32(c: Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.0, c.1, c.2, c.3)
}
```

- [ ] **Step 3: Написать тест сверки с JSON**

`ui/tests/theme_matches_json.rs`: читает `../../design/tokens.json` через `serde_json`, сравнивает каждое поле `color.dark`/`color.light` с `theme::DARK`/`theme::LIGHT` и `size.listRowHeight*` с `theme::size::list_row_height(Density::*)`.

- [ ] **Step 4: Запустить тесты**

Run: `cargo test -p gladplayer-ui` → PASS.

- [ ] **Step 5: Коммит**

```bash
git add ui/src/theme.rs ui/src/lib.rs ui/tests/theme_matches_json.rs design
git commit -m "feat(ui): move design tokens into ui::theme"
```

---

### Task 4: Локализация

**Files:**
- Create: `ui/src/i18n.rs`, `ui/i18n/ru.toml`, `ui/i18n/en.toml`
- Create: `ui/tests/i18n.rs`

**Interfaces:**
- Produces: `gladplayer_ui::i18n::{Language, t, set_language}`.

- [ ] **Step 1: Написать `ui/src/i18n.rs`**

```rust
//! Строки интерфейса. Правило INV-9: в разметке строк нет, только `t(key)`.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Язык интерфейса.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Language {
    /// Русский.
    #[default]
    Ru,
    /// Английский.
    En,
}

static RU: OnceLock<HashMap<String, String>> = OnceLock::new();
static EN: OnceLock<HashMap<String, String>> = OnceLock::new();

fn table(lang: Language) -> &'static HashMap<String, String> {
    match lang {
        Language::Ru => RU.get_or_init(|| parse(include_str!("../i18n/ru.toml"))),
        Language::En => EN.get_or_init(|| parse(include_str!("../i18n/en.toml"))),
    }
}

fn parse(src: &str) -> HashMap<String, String> {
    toml::from_str::<HashMap<String, String>>(src).unwrap_or_default()
}

/// Строка по ключу для текущего языка.
pub fn t(key: &str) -> String {
    t_for(current(), key)
}

/// Строка по ключу для указанного языка.
pub fn t_for(lang: Language, key: &str) -> String {
    table(lang).get(key).cloned().unwrap_or_else(|| key.to_owned())
}
```

Текущий язык хранится в `AtomicU8`; `set_language(Language)` переключает его без перезапуска (требование M4-3, закладывается сейчас).

- [ ] **Step 2: Написать тесты**

`ui/tests/i18n.rs`: наборы ключей ru и en совпадают; `t_for(Language::Ru, "window.close")` непустой и отличается от ключа; неизвестный ключ возвращает сам ключ.

- [ ] **Step 3: Запустить тесты**

Run: `cargo test -p gladplayer-ui` → PASS.

- [ ] **Step 4: Коммит**

```bash
git add ui/src/i18n.rs ui/i18n ui/tests/i18n.rs
git commit -m "feat(ui): add ru/en string tables and i18n lookup"
```

---

### Task 5: Виджет рамки окна

**Files:**
- Create: `ui/src/widgets/mod.rs`, `ui/src/widgets/frame.rs`
- Modify: `ui/src/lib.rs` — `pub mod widgets;`
- Create: `ui/tests/frame_geometry.rs`

**Interfaces:**
- Produces: `gladplayer_ui::widgets::frame::{WindowFrame, FrameGeometry, TITLE_HEIGHT, GRIP_RECT, CLOSE_BUTTON}`; `WindowFrame::new(title: String) -> Self`, `.show(&self, ui: &mut egui::Ui, palette: &Palette) -> FrameResponse`.

- [ ] **Step 1: Описать геометрию константами**

Значения — из `docs/02-ui-spec.md`, §1: высота титула 29, разделитель на `y = 29`, грип в `(12..20, 12..17)`, заголовок с `x = 30`, зона закрытия `x = w-19 … w-10`.

- [ ] **Step 2: Реализовать отрисовку**

Титульная полоса — `panelHeaderBg`, заголовок — `captionUpper` 11 px, `textMuted`, трекинг 1.0, uppercase. Кнопка закрытия — иконка X 10×9, `textMuted`, hover — `textPrimary`, хит-зона 22×22. Клик по титулу вне кнопок — `ViewportCommand::StartDrag`.

- [ ] **Step 3: Написать тест геометрии**

`ui/tests/frame_geometry.rs` проверяет, что константы рамки равны значениям спецификации (29, 12, 20, 30, 19, 10).

- [ ] **Step 4: Запустить тесты и коммит**

```bash
cargo test -p gladplayer-ui
git add ui/src/widgets ui/src/lib.rs ui/tests/frame_geometry.rs
git commit -m "feat(ui): add window frame widget"
```

---

### Task 6: Окно проигрывателя

**Files:**
- Create: `app/src/window.rs`
- Modify: `app/src/main.rs`, `app/src/state.rs`

**Interfaces:**
- Consumes: `gladplayer_ui::theme`, `gladplayer_ui::i18n`, `gladplayer_ui::widgets::frame::WindowFrame`.
- Produces: запускаемое окно 420×170 без декораций; `E`/`L` — в M0-4.

- [ ] **Step 1: Создать окно**

`NativeOptions` с `ViewportBuilder::default().with_inner_size([420.0, 170.0]).with_decorations(false).with_resizable(false)`; egui-контекст с системным шрифтом (`Segoe UI` / `SF Pro Text` / `Inter`), палитра — из `ui::theme::Theme::resolve(state.theme, system_dark)`.

- [ ] **Step 2: Отрисовать окно**

`CentralPanel` без отступов; тело — `surface`; сверху — `WindowFrame` с заголовком `t("window.player.title")`.

- [ ] **Step 3: Собрать и запустить**

Run: `cargo run -p gladplayer-app` → окно 420×170 без рамки ОС, перетаскивается за титул, крестик закрывает.

- [ ] **Step 4: Коммит**

```bash
git add app/src
git commit -m "feat(app): open frameless player window"
```

---

## Проверка готовности среза

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p xtask -- lint-tokens   # появится в M0-3
```

Ручная проверка: окно открывается, перетаскивается, закрывается; ресайза нет; тема тёмная.
