# M0-5. Статичный макет — план реализации

> **Для агентных исполнителей:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Цель:** отрисовать все элементы трёх окон (проигрыватель, эквалайзер, плейлист) фиктивными данными — без звука и без логики.

**Архитектура:** содержимое окон живёт в крейте `ui` (`ui/src/widgets/{icons,slider,player,eq,playlist}.rs`), каждый модуль принимает view-model из простых типов без egui и рисует сам; фиктивные данные подставляет `app/src/demo.rs`, а `app/src/draw.rs` вызывает виджет после рамки. Геометрия — именованные константы в координатах окна, тесты сверяют их с таблицами `docs/02-ui-spec.md`.

**Стек:** Rust 2024, egui/eframe 0.32.3, egui_kittest 0.32.3 (фичи `snapshot` + `wgpu`), Pillow 13 для генерации макетов, DejaVu 2.37 (вендоренная).

Спецификация: `docs/superpowers/specs/2026-12-04-m0-5-static-layout-design.md`.

## Глобальные ограничения

- Язык кода, комментариев и документации — русский.
- Формат коммита: `<тип>(<скоуп>): <императив>` **на английском языке**, например `feat(ui): draw player window layout`. Решение владельца от 2026-12-05, правило закреплено в `AGENTS.md` §3.
- INV-1: цвет — только из `ui::theme::Palette`; hex-литералы запрещены вне `ui/src/theme.rs`.
- INV-2: размеры — только токены `ui::theme` либо именованные константы раскладки рядом с кодом.
- INV-5: виджет не решает, что показывать, и ничего не хранит; решение — за вызывающим.
- INV-6: `unsafe` не используется.
- INV-9: все пользовательские строки — через `i18n::t`; таблицы `ru` и `en` меняются в одном PR.
- INV-10: цикл по всем трекам в отрисовке запрещён.
- INV-11: файлы пользователя не читаются и не пишутся.
- Один PR — одна задача; не больше 400 изменённых строк.
- Перед каждым коммитом: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo run -p xtask -- lint-tokens`.
- Коммит локально; пушит владелец.
- Типографика (ADR-0011): `caption` 11, `monoCaption` 11, `footnote` 12, `monoFootnote` 12, `bodySmall` 13, `body` 14, `subheading` 16; трекинг `captionUpper` 0.6 px; иконки 12 px (shuffle, repeat, поиск) и 16 px (транспорт, громкость).
- `captionUpper` — титулы окон, шапки колонок, надписи кнопок и переключателей. Вес по месту: титул окна — обычное начертание, шапки колонок, надписи кнопок и переключателей — полужирные (решение владельца от 2026-12-05).
- Полужирное начертание — отдельное семейство шрифтов `system-bold`; запасной вариант — обычный шрифт.
- Координаты в константах — **от верхнего левого угла окна**. Виджет содержимого рисует **в области ниже титульной полосы** (начало области — `y = 29`) и переводит координаты таблицы: `y_содержимого = y_окна − 29` (дизайн-спека, §6). Поэтому начало координат виджета — не верх окна, а верх области содержимого: `origin.y = окно.min.y + 29`, а в координатах таблицы вычитается 29.
- Колонки, привязанные к **правому** краю окна, задаются смещением от него, а не абсолютной координатой: плейлист ресайзится (`*_RIGHT_OFFSET`). Абсолютные координаты допустимы только для левого края и для внутренних точек.

---

### Task 1: ADR-0011 и правка дизайн-системы

**Файлы:**
- Create: `docs/adr/0011-typography-scale-mono.md`
- Modify: `docs/01-design-system.md` (§3 «Типографика»)

**Интерфейсы:**
- Consumes: ничего.
- Produces: ADR-0011 — решение о шкале; правка §3 в `docs/01-design-system.md`, на которую ссылаются задачи 2 и 3.

- [ ] **Шаг 1: создать ADR-0011**

Файл `docs/adr/0011-typography-scale-mono.md`:

```markdown
# 0011. Шкала типографики Slate: моно-шаги и один размерной ряд

Статус: принято

Контекст: `docs/01-design-system.md`, §3 задаёт шкалу 11/12/13/14/16/18/20/24 px
и один трекинг `captionUpper` 0.6 px, но моно-шагов в ней нет, хотя то же
правило требует моноширинный шрифт для всего, что меняется чаще раза в
секунду: таймкодов, номеров строк, длительностей, счётчика, частот эквалайзера.
`design/tokens.json` и `ui::theme` моно-шагов тоже не содержат, поэтому
таймкоды пришлось бы рисовать размером `bodySmall` (13 px) — это в 1,37 раза
крупнее, чем таймкод в эталонном макете (9,5 px), и ломает плотность окна
проигрывателя.
Второе расхождение: `docs/02-ui-spec.md` называет размер иконок транспорта
14 px, а в шкале `icon` такого шага нет (есть 12, 16, 18, 24).

Решение: размеры шрифтов и иконок брать только из шкалы, зафиксированной в
`design/tokens.json` и продублированной в `ui::theme::TypeScale`; шкалу
типографики дополнить двумя моно-шагами (`monoCaption` 11 px,
`monoFootnote` 12 px), а размер иконок транспорта заменить существующим шагом
`icon.medium` (16 px).

Следствия: моно-шаги появляются в `design/tokens.json` и в
`ui::theme::TypeScale` — пара должна меняться вместе; сверку шкалы с
`design/tokens.json` расширяет тест `ui/tests/theme_matches_json.rs`
(задача 2 вехи M0-5); `docs/02-ui-spec.md` и `design/make_mockup.py`
приводятся к этим размерам в задаче 3 вехи M0-5; плотность окна
проигрывателя сохраняется, таймкод становится 12 px вместо 13 px;
размер иконок транспорта растёт с 14 до 16 px, что не меняет геометрию
окна — центры иконок остаются на месте; если понадобится размер 14 px,
это будет отдельное решение с новым шагом шкалы.

Альтернативы: расширить шкалу `icon` шагом 14 px — отвергнуто, лишний
шаг ради одного размера; оставить моно на `bodySmall` 13 px — отвергнуто,
таймкод в 1,37 раза крупнее, чем в макете (9,5 px), и ломает сетку окна; завести
отдельную моно-шкалу 7.5/8.5/9/9.5 px по размерам макета — отвергнуто,
это вторая размерность шкалы, а задача — привести макет к токенам, а не
наоборот.
```

- [ ] **Шаг 2: исправить §3 в `docs/01-design-system.md`**

Заменить подзаголовок «Шрифт — системный стек …» и таблицу размеров на:

```markdown
Шрифт — системный стек (`Segoe UI Variable`/`Segoe UI` на Windows, `SF Pro Text` на macOS,
`Inter`/`Cantarell` на Linux), задаётся один раз в `app/src/main.rs`. Размеры — в **px**
(`pixelSize`), не в pt: px предсказуем между ОС.

| Токен | px | Где в плеере |
|---|---|---|
| `captionSize` | 11 | подписи, `captionUpper` — титулы окон, шапки колонок, надписи кнопок и переключателей |
| `monoCaptionSize` | 11 | бейдж формата, счётчик, номера и длительности строк, частота, шкала дБ |
| `footnoteSize` | 12 | исполнитель, плейсхолдер поиска, пресет EQ, «нет файла» |
| `monoFootnoteSize` | 12 | таймкод проигрывателя |
| `bodySmallSize` | 13 | строки плейлиста, вторичный текст |
| `bodySize` | 14 | кнопки, поля, меню, тело текста |
| `subheadingSize` | 16 | название трека в проигрывателе (полужирное) |
| `headingSize3` | 18 | заголовок окна настроек |
| `headingSize2` | 20 | — (резерв) |
| `headingSize1` | 24 | — (резерв) |
```

И сразу после таблицы добавить абзац о соответствии имён (в документе — с суффиксом
`Size`, в `design/tokens.json` — без него, в коде — имена методов):

```markdown
Имена шагов в этом документе — `captionSize`, `monoCaptionSize`, `footnoteSize`,
`monoFootnoteSize`, `bodySmallSize`, `bodySize`, `subheadingSize`, `headingSize3`,
`headingSize2`, `headingSize1` (и `iconSizeSmall` / `iconSizeMedium` в §6); в
`design/tokens.json` — те же без суффикса `Size`: `caption`, `monoCaption`, `footnote`,
`monoFootnote`, `bodySmall`, `body`, `subheading`, `heading3`, `heading2`, `heading1`
(и `icon.small` / `icon.medium`); в коде — `ui::theme::TypeScale::{caption, mono_caption,
footnote, mono_footnote, body_small, body, subheading, heading3, heading2, heading1}`
и `ui::theme::icon::{SMALL, MEDIUM, LARGE, INDICATOR}`.
```

И в списке правил заменить строку про `captionUpper`:

```markdown
- `captionUpper` (11 px, `ALL UPPERCASE`, трекинг 0.6 px) — только для **титулов окон**,
  **шапок колонок** и **надписей кнопок и переключателей**. Вес по месту: титул окна —
  обычное начертание, шапки колонок, надписи кнопок и переключателей — полужирные
  (решение владельца от 2026-12-05). Трекинг не увеличивать: на 11 px всё выше
  1.0 px рассыпается.
- Моноширинный (`monoFamily`: Menlo / Consolas / DejaVu Sans Mono) — всё, что меняется
  во времени и должно не дёргаться: таймкоды, номера треков, кГц, счётчики, версии.
  Правило: **если значение обновляется чаще раза в секунду — оно моно**.
  Размеры моно — те же шаги шкалы: `monoCaptionSize` 11 px и `monoFootnoteSize` 12 px.
```

- [ ] **Шаг 3: уточнить вводную `docs/01-design-system.md`**

После абзаца «Палитра и шкалы взяты без изменений из исходного QML-файла …» добавить
отдельным абзацем:

```markdown
Шкала типографики дополнена двумя моно-шагами (`monoCaptionSize` 11, `monoFootnoteSize` 12) —
см. ADR-0011.
```

- [ ] **Шаг 4: проверить, что документ не противоречит себе**

Запустить: `Select-String -Path docs/01-design-system.md -Pattern '14 px'` — ожидание: пусто (шага 14 px в шкале больше нет).

- [ ] **Шаг 5: закоммитить**

```bash
git add docs/adr/0011-typography-scale-mono.md docs/01-design-system.md
git commit -m "docs(adr): define Slate type scale with mono steps"
```

---

### Task 2: моно-шаги, полужирное семейство и трекинг титула

**Файлы:**
- Modify: `design/tokens.json` (раздел `type`)
- Modify: `ui/src/theme.rs` (`TypeScale`, константа семейства)
- Modify: `app/src/fonts.rs` (загрузка полужирного шрифта)
- Modify: `ui/src/widgets/frame.rs` (трекинг титула, полужирное начертание)
- Modify: `ui/tests/theme_matches_json.rs` (сверка шкалы)

**Интерфейсы:**
- Consumes: ADR-0011 (Task 1).
- Produces:
  - `ui::theme::TypeScale::mono_caption() -> f32` (11.0), `mono_footnote() -> f32` (12.0).
  - `ui::theme::BOLD_FAMILY: &str` — имя семейства `"system-bold"`.
  - `ui::theme::bold_family() -> egui::FontFamily`.
  - `app::fonts::system_fonts()` — регистрирует семейство `system-bold` (запасной вариант — обычный шрифт).

- [ ] **Шаг 1: расширить `design/tokens.json`**

В раздел `type` добавить два ключа — после `"caption": 11,`:

```json
    "caption": 11,
    "monoCaption": 11,
    "footnote": 12,
    "monoFootnote": 12,
```

- [ ] **Шаг 2: добавить моно-шаги в `ui/src/theme.rs`**

В `impl TypeScale` после метода `caption()`:

```rust
    /// Моноширинная подпись: таймкоды, номера строк, счётчики, частоты.
    pub fn mono_caption() -> f32 {
        px(11.0)
    }
    /// Моноширинный таймкод проигрывателя — на шаг крупнее подписи.
    pub fn mono_footnote() -> f32 {
        px(12.0)
    }
```

- [ ] **Шаг 3: добавить семейство полужирного шрифта в `ui/src/theme.rs`**

После константы `CAPTION_TRACKING`:

```rust
/// Имя полужирного семейства в таблице шрифтов egui.
pub const BOLD_FAMILY: &str = "system-bold";

/// Полужирное семейство: используется для титулов и заглавных подписей.
///
/// Если полужирный шрифт не найден, `app::fonts` регистрирует под этим именем
/// обычный — текст останется видимым.
pub fn bold_family() -> egui::FontFamily {
    egui::FontFamily::Name(BOLD_FAMILY.into())
}
```

- [ ] **Шаг 4: перевести моно-стиль egui на новый шаг**

В `ui/src/theme.rs`, функция `apply`, заменить блок `TextStyle::Monospace`:

```rust
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(TypeScale::mono_caption(), egui::FontFamily::Monospace),
    );
```

- [ ] **Шаг 5: загрузить полужирный шрифт в `app/src/fonts.rs`**

Добавить рядом с `MONO_FAMILY`:

```rust
/// Имя полужирного семейства в таблице egui.
pub const BOLD_FAMILY: &str = gladplayer_ui::theme::BOLD_FAMILY;
```

И расширить `system_font_paths()` до трёх путей — вернуть кортеж `(proportional, bold, mono)`:

```rust
fn system_font_paths() -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    match std::env::consts::OS {
        "windows" => (
            Some(PathBuf::from(r"C:\Windows\Fonts\segoeui.ttf")),
            Some(PathBuf::from(r"C:\Windows\Fonts\segoeuib.ttf")),
            Some(PathBuf::from(r"C:\Windows\Fonts\consola.ttf")),
        ),
        "macos" => (
            Some(PathBuf::from("/System/Library/Fonts/SFNS.ttf")),
            // `SFNSText.ttf` — переменный шрифт: face 0 у него Regular, и
            // полужирного начертания egui из него не получит. Поэтому берём
            // отдельные файлы с готовым полужирным начертанием.
            first_existing(&[
                "/System/Library/Fonts/SFNSText-Bold.otf",
                "/System/Library/Fonts/SFNSDisplay-Bold.otf",
            ]),
            Some(PathBuf::from("/System/Library/Fonts/Menlo.ttc")),
        ),
        _ => (
            first_existing(&[
                "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
                "/usr/share/fonts/TTF/Inter-Regular.ttf",
                "/usr/share/fonts/truetype/cantarell/Cantarell-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            ]),
            first_existing(&[
                "/usr/share/fonts/truetype/inter/Inter-Bold.ttf",
                "/usr/share/fonts/TTF/Inter-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
            ]),
            first_existing(&[
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
            ]),
        ),
    }
}
```

В `system_fonts()` после загрузки пропорционального шрифта добавить регистрацию полужирного с запасным вариантом:

```rust
    let (proportional, bold, mono) = system_font_paths();

    // Каждый файл читается один раз: egui разбирает и растрирует шрифт при
    // первом обращении, повторное чтение того же TTF дало бы двойной разбор.
    let proportional_bytes = proportional
        .as_ref()
        .and_then(|path| std::fs::read(path).ok());
    if let Some(bytes) = proportional_bytes {
        definitions.font_data.insert(
            SYSTEM_FAMILY.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        prepend_family(&mut definitions, FontFamily::Proportional, SYSTEM_FAMILY);
    }

    let bold_bytes = bold.as_ref().and_then(|path| std::fs::read(path).ok());
    if let Some(bytes) = bold_bytes {
        definitions.font_data.insert(
            BOLD_FAMILY.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
    }

    // Семейство `system-bold` регистрируется **всегда**: egui паникует на
    // семействе, которому не привязан ни один шрифт
    // (epaint-0.32.3/src/text/fonts.rs:711). Под именем `system-bold` всегда
    // оказывается шрифт, который точно есть в `font_data`: полужирный, иначе
    // обычный системный, иначе встроенный шрифт egui. Байты обычного шрифта
    // при этом не дублируются — семейство просто ссылается на него.
    let bold_fonts = if bold_registered {
        vec![BOLD_FAMILY.to_owned()]
    } else if system_registered {
        vec![SYSTEM_FAMILY.to_owned()]
    } else {
        builtin_proportional_fonts(&definitions)
    };
    definitions
        .families
        .insert(egui::FontFamily::Name(BOLD_FAMILY.into()), bold_fonts);
```

Здесь `system_registered` и `bold_registered` — признаки того, что файл шрифта
прочитан:

```rust
    let system_registered = proportional_bytes.is_some();
    let bold_registered = bold_bytes.is_some();
```

А вспомогательные функции добавить рядом с `system_font_paths()`:

```rust
/// Первый существующий путь из списка кандидатов.
fn first_existing(candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|path| path.exists())
}

/// Первый встроенный шрифт egui: он есть и в `font_data`, и в семействе
/// `Proportional` (фича `default_fonts` у egui включена по умолчанию).
///
/// Если встроенных шрифтов нет, возвращается пустой список: egui на пустом
/// семействе не паникует, но текст не рисуется.
fn builtin_proportional_fonts(definitions: &FontDefinitions) -> Vec<String> {
    let Some(names) = definitions.families.get(&FontFamily::Proportional) else {
        return Vec::new();
    };
    match names.first() {
        Some(name) => vec![name.clone()],
        None => Vec::new(),
    }
}
```

- [ ] **Шаг 6: перевести титул окна на трекинг 0.6 и полужирное начертание**

В `ui/src/widgets/frame.rs`, метод `draw_title` — заменить вызов:

```rust
    fn draw_title(&self, ui: &egui::Ui, palette: &Palette, title_rect: Rect) {
        text_tracked(
            ui,
            TITLE_LEFT,
            title_rect.center().y,
            &self.title.to_uppercase(),
            TypeScale::caption(),
            theme::to_color32(palette.text_muted),
            theme::CAPTION_TRACKING,
        );
    }
```

Здесь меняется только трекинг: `theme::TITLE_TRACKING` → `theme::CAPTION_TRACKING`. Титул окна рисуется обычным начертанием — так же, как в эталоне `design/make_mockup.py` (решение владельца от 2026-12-05), поэтому `bold_font` в рамке не нужен.

Семейство `system-bold` при этом подключается уже в задаче 2 и регистрируется безусловно: egui паникует на семействе, которому не привязан ни один шрифт, — значит, семейство должно существовать всегда, даже если полужирного файла в системе нет (тогда под тем же именем встаёт обычный шрифт). Полужирное начертание в самих окнах появляется позже, в задачах 6–8, — там, где рисуются подписи `captionUpper`.

- [ ] **Шаг 7: расширить тест сверки с `design/tokens.json`**

В `ui/tests/theme_matches_json.rs` добавить импорт `TypeScale` в существующий `use` и новый тест:

```rust
use gladplayer_ui::theme::{DARK, LIGHT, Palette, Rgba, TypeScale, size};
```

```rust
#[test]
fn type_scale_matches_tokens_json() {
    let json = tokens();
    let type_scale = &json["type"];

    let cases = [
        ("caption", TypeScale::caption()),
        ("monoCaption", TypeScale::mono_caption()),
        ("footnote", TypeScale::footnote()),
        ("monoFootnote", TypeScale::mono_footnote()),
        ("bodySmall", TypeScale::body_small()),
        ("body", TypeScale::body()),
        ("subheading", TypeScale::subheading()),
        ("heading3", TypeScale::heading3()),
        ("heading2", TypeScale::heading2()),
        ("heading1", TypeScale::heading1()),
    ];

    for (name, value) in cases {
        let expected = type_scale[name]
            .as_f64()
            .unwrap_or_else(|| panic!("в type есть ключ {name}"));
        assert_eq!(
            f64::from(value),
            expected,
            "размер шрифта {name} разошёлся с design/tokens.json"
        );
    }
}
```

- [ ] **Шаг 8: запустить тесты**

Запустить: `cargo test --manifest-path Cargo.toml --workspace`
Ожидание: все тесты зелёные, включая `type_scale_matches_tokens_json`.

- [ ] **Шаг 9: закоммитить**

```bash
git add design/tokens.json ui/src/theme.rs app/src/fonts.rs ui/src/widgets/frame.rs ui/tests/theme_matches_json.rs
git commit -m "feat(ui): add mono type steps and bold font family"
```

---

### Task 3: вендоренный DejaVu, новые макеты и правка таблиц спецификации

**Файлы:**
- Create: `design/fonts/DejaVuSans.ttf`, `design/fonts/DejaVuSans-Bold.ttf`, `design/fonts/DejaVuSansMono.ttf`, `design/fonts/LICENSE`
- Modify: `design/make_mockup.py`
- Modify: `design/mockup_dark.png`, `design/mockup_light.png` (перегенерация)
- Modify: `docs/02-ui-spec.md` (§2, §3, §4 — колонки «Токены»)

**Интерфейсы:**
- Consumes: шкала из Task 2 (`monoCaption` 11, `monoFootnote` 12, `caption` 11, `footnote` 12, `bodySmall` 13, `subheading` 16).
- Produces: эталонные PNG, согласованные с `ui::theme`; таблицы `docs/02-ui-spec.md` с теми же размерами — их читают задачи 6–8 как источник координат.

- [ ] **Шаг 1: скачать и разложить шрифты**

```powershell
$zip = Join-Path $env:TEMP 'dejavu-ttf.zip'
Invoke-WebRequest -Uri 'https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/dejavu-fonts-ttf-2.37.zip' -OutFile $zip -UseBasicParsing
$root = 'C:\Users\gladskih\Documents\GitHub\GladPlayer'
New-Item -ItemType Directory -Force -Path "$root\design\fonts" | Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [System.IO.Compression.ZipFile]::OpenRead($zip)
foreach ($name in @('DejaVuSans.ttf', 'DejaVuSans-Bold.ttf', 'DejaVuSansMono.ttf')) {
    $entry = $archive.Entries | Where-Object { $_.FullName -eq "dejavu-fonts-ttf-2.37/ttf/$name" }
    [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, "$root\design\fonts\$name", $true)
}
$license = $archive.Entries | Where-Object { $_.FullName -eq 'dejavu-fonts-ttf-2.37/LICENSE' }
[System.IO.Compression.ZipFileExtensions]::ExtractToFile($license, "$root\design\fonts\LICENSE", $true)
$archive.Dispose()
```

Проверка: `Get-ChildItem design/fonts` — четыре файла, `DejaVuSans.ttf` около 757 КБ, `DejaVuSans-Bold.ttf` около 706 КБ, `DejaVuSansMono.ttf` около 341 КБ, `LICENSE` около 9 КБ.

- [ ] **Шаг 2: переписать размеры в `design/make_mockup.py`**

В `frame()` заменить строку заголовка:

```python
    # Титул окна рисуется обычным начертанием — так же, как в рамке
    # приложения (ui/src/widgets/frame.rs); полужирным идут подписи
    # колонок, кнопок и название трека.
    cv.text((x + 30, y + 15), title, font("regular", 11), c["text_muted"], "lm", tracking=0.6)
```

В `draw_player()`:

```python
    cv.text((x + 12, y + 44), "Sultans of Swing", font("bold", 16), c["text_primary"], "lm")
    cv.text((x + 12, y + 63), "Dire Straits — Alchemy Live", font("regular", 12), c["text_secondary"], "lm")
    cv.rect((x + w - 128, y + 36, x + w - 12, y + 54), fill=c["surface_sunken"], r=3)
    cv.text((x + w - 70, y + 45), "FLAC 44.1 · 2ch", font("mono", 11), c["text_muted"], "mm")
```

и таймкоды:

```python
    cv.text((x + 12, y + 126), "1:42", font("mono", 12), c["text_secondary"], "lm")
    cv.text((x + w - 12, y + 126), "4:07", font("mono", 12), c["text_muted"], "rm")
```

и размеры иконок транспорта:

```python
    i_shuffle(cv, x + 18, my, 6, c["text_muted"])
    i_repeat(cv, x + 42, my, 6, c["accent"])
    i_prev(cv, x + 144, my, 8, c["text_secondary"])
    cv.circle(x + 178, my, 14, fill=c["accent"])
    i_play(cv, x + 178, my, 8, c["on_accent"])
    i_pause(cv, x + 212, my, 8, c["text_secondary"])
    i_stop(cv, x + 244, my, 8, c["text_secondary"])
    i_next(cv, x + 276, my, 8, c["text_secondary"])
    i_volume(cv, x + 306, my, 8, c["text_muted"])
```

В `draw_eq()`:

```python
    cv.text((x + 32, oy), "ON", font("bold", 11), c["on_accent"], "mm", tracking=0.6)
    cv.text((x + 84, oy), "AUTO", font("bold", 11), c["text_muted"], "mm", tracking=0.6)
    cv.text((x + 128, oy), "Flat", font("regular", 12), c["text_primary"], "lm")
    cv.text((x + w - 12, oy), "СБРОС", font("bold", 11), c["text_muted"], "rm", tracking=0.6)
    cv.text((x + 14, dy), lbl, font("mono", 11), c["text_muted"], "lm")
    cv.text(pre_x, y + 152, "PRE", font("mono", 11), c["text_muted"], "mm")
    cv.text((cx, y + 152), f, font("mono", 11), c["text_muted"], "mm")
    cv.text((x + 12, y + 174), "10 полос · ±20 дБ · 44.1 кГц", font("regular", 11), c["text_muted"], "lm")
```

В `draw_playlist()`:

```python
    cv.text((x + 36, y + 49), "Поиск", font("regular", 12), c["text_muted"], "lm")
    cv.text((x + w - 12, y + 49), "128 треков · 8:42:19", font("mono", 11), c["text_muted"], "rm")
    cv.text((x + 12, hy), "#", font("bold", 11), c["text_muted"], "lm", tracking=0.6)
    cv.text((x + 48, hy), "НАЗВАНИЕ", font("bold", 11), c["text_muted"], "lm", tracking=0.6)
    cv.text((x + w - 12, hy), "ДЛИТ.", font("bold", 11), c["text_muted"], "rm", tracking=0.6)
    cv.text((x + 30, cy), num, font("mono", 11), num_col, "rm")
    cv.text((x + 48, cy), title, font("regular", 13), c["text_muted"], "lm")
    cv.text((x + w - 14, cy), "нет файла", font("regular", 11), c["attention"], "rm")
    cv.text((x + 48, cy), title, font("regular", 13), title_col, "lm")
    cv.text((x + w - 14, cy), dur, font("mono", 11), c["text_muted"], "rm")
    cv.text((bx + bw / 2, fy + 10), label, font("bold", 11), c["text_secondary"], "mm", tracking=0.6)
    cv.text((x + w - 40, fy + 10), "1:42 / 4:07", font("mono", 11), c["text_muted"], "rm")
```

- [ ] **Шаг 3: перегенерировать макеты**

```powershell
python design/make_mockup.py design
```

Ожидание: `wrote .../mockup_dark.png` и `wrote .../mockup_light.png`, размер 936×1432 у обоих.

- [ ] **Шаг 4: посмотреть оба макета глазами**

Открыть `design/mockup_dark.png` и `design/mockup_light.png`: титулы окон — заглавными, подписи не наезжают друг на друга, бейдж формата помещается в свою плашку, подписи частот EQ не сталкиваются, кнопки футера вмещают текст.

- [ ] **Шаг 5: привести таблицы `docs/02-ui-spec.md` к новым размерам**

В §2 заменить колонку «Токены» у элементов P-1…P-15:

| ID | Токены (новые) |
|---|---|
| P-1 | `subheadingSize` 16 bold, `textPrimary` |
| P-2 | `footnoteSize` 12, `textSecondary` |
| P-3 | фон `surfaceSunken`, `monoCaptionSize` 11, `textMuted` |
| P-4 | фон `surfaceSunken`, столбики `accent` |
| P-5 | незаполненное `divider`, заполненное `accent`, ползунок — круг r 4.2 `accent` с точкой `surface` |
| P-6 | `monoFootnoteSize` 12, `textSecondary` |
| P-7 | `monoFootnoteSize` 12, `textMuted` |
| P-8 | `iconSizeSmall` 12, `textMuted` |
| P-9 | `iconSizeSmall` 12, `textMuted` |
| P-10 | `iconSizeMedium` 16, `textSecondary` |
| P-11 | круг r 14, заливка `accent`, глиф `on_accent` |
| P-12 | `iconSizeMedium` 16, `textSecondary` |
| P-13 | `iconSizeMedium` 16, `textSecondary` |
| P-14 | `iconSizeMedium` 16, `textSecondary` |
| P-15 | иконка `iconSizeMedium` 16; дорожка `320..408` |

В §3 заменить колонку «Токены» у E-1…E-12:

| ID | Токены (новые) |
|---|---|
| E-1 | `captionUpper` 11, вкл: фон `accent`, текст `on_accent` |
| E-2 | `captionUpper` 11, активное состояние — рамка `accent` + текст `accent` |
| E-3 | фон `surfaceSunken`, текст `footnoteSize` 12 `textPrimary`, шеврон справа |
| E-4 | `captionUpper` 11, `textMuted` |
| E-5 | `monoCaptionSize` 11, `textMuted` |
| E-6 | точки 1.4 px, `divider` смешанный с `surface` (35 %) |
| E-7 | как E-8, значение 0 дБ |
| E-8 | дорожка `divider` 3 px, заливка снизу `accent` 55 %, ползунок 12×5 `accent` r 2 |
| E-9 | `divider` 1 px |
| E-10 | `monoCaptionSize` 11, `textMuted` |
| E-11 | `monoCaptionSize` 11, `textMuted`, текст `PRE` |
| E-12 | `captionSize` 11, `textMuted` |

В §4 заменить колонку «Токены» у L-1…L-10:

| ID | Токены (новые) |
|---|---|
| L-1 | фон `surfaceSunken`, плейсхолдер `Поиск` `footnoteSize` 12 `textMuted`, иконка-лупа слева |
| L-2 | `monoCaptionSize` 11, `textMuted` |
| L-3 | `captionUpper` 11, `textMuted` |
| L-4 | `divider` 1 px |
| L-5 | см. §4.1 |
| L-6 | `divider` |
| L-7 | рамка `border`, r 3, `captionUpper` 11, `textSecondary` |
| L-8 | `monoCaptionSize` 11, `textMuted` |
| L-9 | заливка `accent`, глиф `on_accent` |
| L-10 | ползунок `border`, hover `textMuted`, мин. длина 24 |

В §4.1 заменить токены строки: номер — `monoCaptionSize` 11, название — `bodySmallSize` 13, длительность — `monoCaptionSize` 11, «нет файла» — `captionSize` 11 `accentAttention`.

- [ ] **Шаг 6: закоммитить**

```bash
git add design/fonts design/make_mockup.py design/mockup_dark.png design/mockup_light.png docs/02-ui-spec.md
git commit -m "chore(design): regenerate mockups on the token type scale"
```

---

### Task 4: векторные иконки

**Файлы:**
- Create: `ui/src/widgets/icons.rs`
- Modify: `ui/src/widgets/mod.rs`
- Create: `ui/tests/icons.rs`

**Интерфейсы:**
- Consumes: `ui::theme::Palette`, `ui::theme::to_color32`, `ui::theme::icon`.
- Produces:
  - `gladplayer_ui::widgets::icons::Icon` — перечисление глифов.
  - `gladplayer_ui::widgets::icons::draw(ui: &egui::Ui, icon: Icon, center: egui::Pos2, size: f32, color: egui::Color32)` — `size` — полная высота глифа в px (12 или 16).

- [ ] **Шаг 1: объявить модуль**

В `ui/src/widgets/mod.rs` добавить строку `pub mod icons;` рядом с `pub mod frame;`.

- [ ] **Шаг 2: написать тест `ui/tests/icons.rs`**

Проверка — по координатам, без golden-снимков (решение владельца от 2026-12-05):
`Harness::snapshot` закрыт фичей `egui_kittest/snapshot`, а она включается только
в задаче 10, — в задаче 4 такой код просто не компилируется.

Тест измеряет **bbox фигур глифа** — объединение `Shape::visual_bounding_rect()`
фигур цвета глифа — и сверяет его с опорным bbox, снятым с `design/mockup_dark.png`,
в пределах ±1 px. Сверка только суммарного bbox не видно лишних или зеркальных
фигур внутри того же bbox, поэтому обязательна вторая проверка: ожидаемое число
фигур на глиф (play 1, pause 2, stop 1, prev 2, next 2, shuffle 8, repeat 6,
volume 9, search 2) — она ловит и лишний штрих, и пропавший.

Фон панели отсекается фильтром по цвету: харнесс рисует содержимое внутри
`CentralPanel` с `Frame::central_panel`, и в список фигур попадает фон рамки —
он не совпадает с цветом глифа, поэтому в измерение не входит.

```rust
//! Иконки рисуются в заданных границах (docs/01-design-system.md, §6).
//!
//! Проверка без golden-снимков (решение владельца от 2026-12-05): точная
//! геометрия проверяется по координатам — измеренный bbox каждого глифа
//! сравнивается с опорным bbox, снятым с эталона `design/mockup_dark.png`.

use egui::{Color32, Rect, Shape, Vec2};
use gladplayer_ui::theme;
use gladplayer_ui::widgets::icons::{Icon, draw};

/// Сторона холста теста, px.
const CANVAS: f32 = 64.0;

/// Центр глифа на холсте.
const CENTER: egui::Pos2 = egui::Pos2::new(32.0, 32.0);

/// Допуск сравнения с опорным bbox макета, px.
const TOLERANCE: f32 = 1.0;

/// Допуск на толщину обводки при проверке попадания в квадрат размера, px.
const STROKE_SLACK: f32 = 1.0;

/// Все глифы модуля.
const ICONS: [Icon; 9] = [
    Icon::Play,
    Icon::Pause,
    Icon::Stop,
    Icon::Prev,
    Icon::Next,
    Icon::Shuffle,
    Icon::Repeat,
    Icon::Volume,
    Icon::Search,
];

/// Опорный bbox из `design/mockup_dark.png`: смещения от центра глифа, px.
///
/// (иконка, размер глифа, (min_x, min_y, max_x, max_y)).
/// У `Play` глиф нарисован цветом `on_accent` поверх акцентного круга, но
/// опорный bbox снять можно — цветовой фильтр его отделяет.
const REFERENCE: [(Icon, f32, [f32; 4]); 9] = [
    (Icon::Play, theme::icon::MEDIUM, [-3.00, -4.50, 4.50, 4.00]),
    (Icon::Prev, theme::icon::MEDIUM, [-5.00, -4.50, 4.00, 4.00]),
    (Icon::Pause, theme::icon::MEDIUM, [-3.50, -4.50, 3.00, 4.00]),
    (Icon::Stop, theme::icon::MEDIUM, [-4.00, -4.00, 4.00, 4.00]),
    (Icon::Next, theme::icon::MEDIUM, [-4.00, -4.50, 4.50, 4.00]),
    (
        Icon::Shuffle,
        theme::icon::SMALL,
        [-6.00, -6.00, 6.00, 5.50],
    ),
    (Icon::Repeat, theme::icon::SMALL, [-5.00, -4.50, 5.00, 4.50]),
    (
        Icon::Volume,
        theme::icon::MEDIUM,
        [-7.00, -6.00, 6.50, 6.00],
    ),
    (Icon::Search, theme::icon::SMALL, [-4.00, -4.00, 4.50, 4.50]),
];

/// Ожидаемое число фигур глифа — часть контракта набора.
///
/// По одному bbox геометрию не отличить: зеркальная копия петли `Repeat`
/// даёт тот же габарит. Число фигур ловит и лишний штрих, и пропавший.
const SHAPES: [(Icon, usize); 9] = [
    (Icon::Play, 1),    // треугольник
    (Icon::Pause, 2),   // две полосы
    (Icon::Stop, 1),    // квадрат
    (Icon::Prev, 2),    // полоса и треугольник
    (Icon::Next, 2),    // полоса и треугольник
    (Icon::Shuffle, 8), // две ломаные по три отрезка и два треугольника
    (Icon::Repeat, 6),  // две ломаные по два отрезка и два треугольника
    (Icon::Volume, 9),  // треугольник и дуга из девяти точек (восемь отрезков)
    (Icon::Search, 2),  // круг и отрезок
];

/// Измеренные габариты глифа.
struct Measured {
    /// Объединение габаритов фигур глифа.
    bounds: Rect,
    /// Число фигур глифа.
    shapes: usize,
    /// Габариты относительно центра глифа: (min_x, min_y, max_x, max_y).
    offsets: [f32; 4],
}

/// Нарисовать глиф на холсте и измерить нарисованные фигуры.
fn measure(kind: Icon, size: f32) -> Measured {
    let color = theme::to_color32(theme::DARK.text_secondary);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(Vec2::new(CANVAS, CANVAS))
        .build_ui(|ui| {
            draw(ui, kind, CENTER, size, color);
        });
    harness.run();

    let mut bounds = Rect::NOTHING;
    let mut shapes = 0;
    for clipped in harness.output().shapes.iter() {
        // Холст закрыт фоновым прямоугольником панели, поэтому глифом
        // считаются только фигуры его цвета.
        if !is_glyph_color(&clipped.shape, color) {
            continue;
        }
        shapes += 1;
        bounds = bounds.union(clipped.shape.visual_bounding_rect());
    }
    Measured {
        offsets: [
            bounds.min.x - CENTER.x,
            bounds.min.y - CENTER.y,
            bounds.max.x - CENTER.x,
            bounds.max.y - CENTER.y,
        ],
        bounds,
        shapes,
    }
}

/// Цвет фигуры: заливка или обводка.
fn is_glyph_color(shape: &Shape, color: Color32) -> bool {
    match shape {
        Shape::Path(path) => {
            path.fill == color
                || matches!(
                    path.stroke.color,
                    egui::epaint::ColorMode::Solid(stroke) if stroke == color
                )
        }
        Shape::Rect(rect) => rect.fill == color || rect.stroke.color == color,
        Shape::Circle(circle) => circle.fill == color || circle.stroke.color == color,
        Shape::Ellipse(ellipse) => ellipse.fill == color || ellipse.stroke.color == color,
        Shape::LineSegment { stroke, .. } => stroke.color == color,
        _ => false,
    }
}

/// Каждый глиф рисуется в обеих размерных категориях и помещается
/// в квадрат `size × size` с центром в точке иконки.
#[test]
fn every_icon_draws_at_both_sizes() {
    for kind in ICONS {
        for size in [theme::icon::SMALL, theme::icon::MEDIUM] {
            let measured = measure(kind, size);
            assert!(measured.shapes > 0, "{kind:?} не нарисовал ни одной фигуры");

            let half = size / 2.0 + STROKE_SLACK;
            assert!(
                measured.bounds.min.x >= CENTER.x - half
                    && measured.bounds.max.x <= CENTER.x + half
                    && measured.bounds.min.y >= CENTER.y - half
                    && measured.bounds.max.y <= CENTER.y + half,
                "{kind:?} @{size}: габариты {:?} вышли за квадрат {half}×{half}",
                measured.bounds
            );
        }
    }
}

/// Геометрия глифа совпадает с эталонным макетом в пределах допуска.
#[test]
fn glyph_geometry_matches_mockup() {
    for (kind, size, reference) in REFERENCE {
        let measured = measure(kind, size);
        assert!(measured.shapes > 0, "{kind:?} не нарисовал ни одной фигуры");

        for (side, (got, want)) in measured.offsets.iter().zip(reference.iter()).enumerate() {
            assert!(
                (got - want).abs() <= TOLERANCE,
                "{kind:?} @{size}: сторона {side} — измерено {got:.2} px, в макете {want:.2} px"
            );
        }
    }
}

/// Глиф состоит ровно из ожидаемого числа фигур.
///
/// Без этой проверки тест не отличает эталонный глиф от его зеркальной
/// копии: габариты у них совпадают.
#[test]
fn glyph_draws_expected_number_of_shapes() {
    for (kind, expected) in SHAPES {
        for size in [theme::icon::SMALL, theme::icon::MEDIUM] {
            let measured = measure(kind, size);
            assert_eq!(
                measured.shapes, expected,
                "{kind:?} @{size}: фигур {} вместо {expected}",
                measured.shapes
            );
        }
    }
}
```

- [ ] **Шаг 3: запустить тест — он должен упасть**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test icons`
Ожидание: ошибка компиляции — модуля `icons` ещё нет.

- [ ] **Шаг 4: создать `ui/src/widgets/icons.rs`**

```rust
//! Векторные иконки интерфейса.
//!
//! Глифы рисуются путями, без внешних SVG-ассетов (docs/01-design-system.md, §6).
//! Геометрия перенесена из `design/make_mockup.py`: там она уже посчитана в
//! координатах, так что макет и интерфейс рисуют одну и ту же фигуру.
//!
//! Размер глифа — полная высота в px: `icon::SMALL` (12) или `icon::MEDIUM` (16).

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// Толщина обводки линейных глифов, px.
///
/// Значение взято из эталона `design/make_mockup.py` (`cv.line(..., 1.2)`).
/// Отдельного токена толщины обводки в `design/tokens.json` нет, а добавление
/// токена палитры — изменение дизайн-системы, которое по `AGENTS.md` §4
/// требует ADR; поэтому константа живёт рядом с кодом (INV-2).
const STROKE_WIDTH: f32 = 1.2;

/// Глиф интерфейса.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Треугольник вправо.
    Play,
    /// Две вертикальные черты.
    Pause,
    /// Квадрат.
    Stop,
    /// Стрелка влево.
    Prev,
    /// Стрелка вправо.
    Next,
    /// Перемешивание.
    Shuffle,
    /// Повтор.
    Repeat,
    /// Динамик с волной.
    Volume,
    /// Лупа.
    Search,
}

/// Нарисовать глиф в точке `center`.
///
/// `size` — полная высота глифа: геометрия считается от её половины.
pub fn draw(ui: &egui::Ui, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let painter = ui.painter();
    let s = size / 2.0;
    match icon {
        Icon::Play => {
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(-0.32 * s, -0.55 * s),
                    center + Vec2::new(-0.32 * s, 0.55 * s),
                    center + Vec2::new(0.60 * s, 0.0),
                ],
            );
        }
        Icon::Pause => {
            let bar = Rect::from_center_size(
                center + Vec2::new(-0.27 * s, 0.0),
                Vec2::new(0.30 * s, 1.10 * s),
            );
            painter.rect_filled(bar, egui::CornerRadius::ZERO, color);
            let bar = Rect::from_center_size(
                center + Vec2::new(0.27 * s, 0.0),
                Vec2::new(0.30 * s, 1.10 * s),
            );
            painter.rect_filled(bar, egui::CornerRadius::ZERO, color);
        }
        Icon::Stop => {
            // Квадрат со стороной `s` (8×8 px при `s = 8`), как в эталоне
            // `i_stop`: `cv.rect((cx - s*0.5, cy - s*0.5, cx + s*0.5, cy + s*0.5))`.
            let square = Rect::from_center_size(center, Vec2::splat(s));
            painter.rect_filled(square, egui::CornerRadius::ZERO, color);
        }
        Icon::Prev => {
            let bar = Rect::from_center_size(
                center + Vec2::new(-0.535 * s, 0.0),
                Vec2::new(0.17 * s, 1.10 * s),
            );
            painter.rect_filled(bar, egui::CornerRadius::ZERO, color);
            // Вертикальное ребро треугольника — на `cx + s*0.5`, как в эталоне
            // `i_prev` (`cx + s*0.5`).
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(0.50 * s, -0.55 * s),
                    center + Vec2::new(0.50 * s, 0.55 * s),
                    center + Vec2::new(-0.40 * s, 0.0),
                ],
            );
        }
        Icon::Next => {
            let bar = Rect::from_center_size(
                center + Vec2::new(0.535 * s, 0.0),
                Vec2::new(0.17 * s, 1.10 * s),
            );
            painter.rect_filled(bar, egui::CornerRadius::ZERO, color);
            // Вертикальное ребро треугольника — на `cx - s*0.5`, как в эталоне
            // `i_next` (`cx - s*0.5`).
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(-0.50 * s, -0.55 * s),
                    center + Vec2::new(-0.50 * s, 0.55 * s),
                    center + Vec2::new(0.40 * s, 0.0),
                ],
            );
        }
        Icon::Shuffle => {
            for sign in [1.0_f32, -1.0_f32] {
                let a = center + Vec2::new(-1.0 * s, -sign * 0.55 * s);
                let b = center + Vec2::new(-0.4 * s, -sign * 0.55 * s);
                let c = center + Vec2::new(0.3 * s, sign * 0.55 * s);
                let d = center + Vec2::new(0.6 * s, sign * 0.55 * s);
                polyline(painter, color, &[a, b, c, d]);
                polygon(
                    painter,
                    color,
                    &[
                        center + Vec2::new(0.55 * s, sign * 0.15 * s),
                        center + Vec2::new(1.0 * s, sign * 0.55 * s),
                        center + Vec2::new(0.55 * s, sign * 0.95 * s),
                    ],
                );
            }
        }
        Icon::Repeat => {
            // Одно направление петли — как в эталоне `i_repeat`: левая
            // ломаная с наконечником вниз, правая — с наконечником вверх.
            // Зеркальная копия (цикл по `sign`) дала бы «бабочку» с четырьмя
            // наконечниками, а эталон рисует петлю с двумя.
            let a = center + Vec2::new(-0.75 * s, 0.35 * s);
            let b = center + Vec2::new(-0.75 * s, -0.10 * s);
            let c = center + Vec2::new(-0.20 * s, -0.50 * s);
            polyline(painter, color, &[a, b, c]);
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(-0.45 * s, -0.75 * s),
                    center + Vec2::new(-0.10 * s, -0.50 * s),
                    center + Vec2::new(-0.45 * s, -0.20 * s),
                ],
            );
            let a = center + Vec2::new(0.75 * s, -0.35 * s);
            let b = center + Vec2::new(0.75 * s, 0.10 * s);
            let c = center + Vec2::new(0.20 * s, 0.50 * s);
            polyline(painter, color, &[a, b, c]);
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(0.45 * s, 0.75 * s),
                    center + Vec2::new(0.10 * s, 0.50 * s),
                    center + Vec2::new(0.45 * s, 0.20 * s),
                ],
            );
        }
        Icon::Volume => {
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(-0.85 * s, -0.28 * s),
                    center + Vec2::new(-0.45 * s, -0.28 * s),
                    center + Vec2::new(0.10 * s, -0.75 * s),
                    center + Vec2::new(0.10 * s, 0.75 * s),
                    center + Vec2::new(-0.45 * s, 0.28 * s),
                    center + Vec2::new(-0.85 * s, 0.28 * s),
                ],
            );
            // Дуги в epaint нет — дуга рисуется ломаной из девяти точек.
            // Эллипс и углы взяты из эталона: центр (cx + 0.125s, cy),
            // полуоси (0.725s, 0.62s), θ от -55° до +55°.
            let mut wave = Vec::with_capacity(9);
            for step in 0..9 {
                let t = -55.0 + step as f32 * (110.0 / 8.0);
                let radians = t.to_radians();
                wave.push(
                    center
                        + Vec2::new(
                            0.125 * s + radians.cos() * 0.725 * s,
                            radians.sin() * 0.62 * s,
                        ),
                );
            }
            polyline(painter, color, &wave);
        }
        Icon::Search => {
            painter.circle_stroke(
                center + Vec2::new(-0.15 * s, -0.15 * s),
                0.5 * s,
                Stroke::new(STROKE_WIDTH, color),
            );
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(0.22 * s, 0.22 * s),
                    center + Vec2::new(0.70 * s, 0.70 * s),
                ],
            );
        }
    }
}

/// Выпуклый многоугольник.
fn polygon(painter: &Painter, color: Color32, points: &[Pos2]) {
    painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
}

/// Ломаная из точек.
fn polyline(painter: &Painter, color: Color32, points: &[Pos2]) {
    for pair in points.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(STROKE_WIDTH, color));
    }
}
```

- [ ] **Шаг 5: запустить тест — он должен пройти**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test icons`
Ожидание: PASS.

- [ ] **Шаг 6: закоммитить**

```bash
git add ui/src/widgets/icons.rs ui/src/widgets/mod.rs ui/tests/icons.rs
git commit -m "feat(ui): draw vector icons"
```

---

---

### Task 5: слайдеры — горизонтальный и вертикальный

**Файлы:**
- Create: `ui/src/widgets/slider.rs`
- Modify: `ui/src/widgets/mod.rs`
- Modify: `ui/src/theme.rs` (полупрозрачный цвет)
- Create: `ui/tests/slider.rs`
- Modify: `design/make_mockup.py`, `design/mockup_dark.png`, `design/mockup_light.png` (заливка полосы EQ — 55 % `accent`)

**Интерфейсы:**
- Consumes: `ui::theme::{Palette, to_color32, to_color32_alpha}`.
- Produces:
  - `gladplayer_ui::widgets::slider::{Slider, Band}` — входные данные слайдеров.
  - `gladplayer_ui::widgets::slider::draw(ui, palette, &Slider)` — горизонтальный.
  - `gladplayer_ui::widgets::slider::draw_band(ui, palette, &Band)` — вертикальный.
  - `gladplayer_ui::widgets::slider::{filled_track, knob_center, band_fill}` — чистые функции, их проверяет тест.

- [ ] **Шаг 1: добавить полупрозрачный цвет в `ui/src/theme.rs`**

После функции `to_color32`:

```rust
/// Цвет токена с заданной прозрачностью.
///
/// Нужен для приглушённых заливок: полоса EQ заполнена `accent` на 55 %
/// поверх `surface` (docs/02-ui-spec.md, §3, E-8).
///
/// **Ловушка.** `alpha` — это доля САМОГО цвета, а не доля фона: `0.55`
/// означает «55 % `accent` поверх фона», а не «45 % `accent` поверх фона».
/// Именно из-за этого в задачах 6 и 7 путались значения (`0.45` вместо
/// `0.55`) — сверяться надо со спецификацией, а не с ощущением.
pub fn to_color32_alpha(color: Rgba, alpha: f32) -> egui::Color32 {
    let alpha = (f32::from(color.3) * alpha.clamp(0.0, 1.0)).round() as u8;
    egui::Color32::from_rgba_unmultiplied(color.0, color.1, color.2, alpha)
}
```

- [ ] **Шаг 2: объявить модуль**

В `ui/src/widgets/mod.rs` добавить `pub mod slider;`.

- [ ] **Шаг 3: написать тест `ui/tests/slider.rs`**

```rust
//! Слайдеры считаются от заданных значений (docs/02-ui-spec.md, §2 P-5, §3 E-8).

use egui::{Pos2, Rect};
use gladplayer_ui::widgets::slider::{band_fill, filled_track, knob_center};

fn track() -> Rect {
    Rect::from_min_max(Pos2::new(12.0, 113.0), Pos2::new(408.0, 116.0))
}

#[test]
fn filled_part_starts_at_the_left_edge() {
    let filled = filled_track(track(), 0.25);
    assert_eq!(filled.left(), 12.0, "заполнение начинается с левого края");
    assert_eq!(filled.top(), 113.0, "заполнение не выше дорожки");
    assert_eq!(filled.bottom(), 116.0, "заполнение не ниже дорожки");
    assert!((filled.right() - (12.0 + (408.0 - 12.0) * 0.25)).abs() < 0.001);
}

#[test]
fn knob_sits_at_the_filled_edge() {
    let knob = knob_center(track(), 0.25);
    assert!((knob.x - (12.0 + (408.0 - 12.0) * 0.25)).abs() < 0.001);
    assert!((knob.y - 114.5).abs() < 0.001, "ползунок по центру дорожки");
}

#[test]
fn empty_track_fills_nothing() {
    let filled = filled_track(track(), 0.0);
    assert_eq!(filled.left(), 12.0);
    assert_eq!(filled.right(), 12.0, "при нуле заполнение пустое");
}

#[test]
fn band_fill_grows_from_the_bottom() {
    let track = Rect::from_min_max(Pos2::new(118.5, 70.0), Pos2::new(121.5, 142.0));
    let zero = band_fill(track, 0.0);
    assert!((zero.bottom() - 142.0).abs() < 0.001, "заливка доходит до низа");
    assert!((zero.top() - 106.0).abs() < 0.001, "при нуле заливка — половина дорожки");

    let high = band_fill(track, 1.0);
    assert!(high.top() < zero.top(), "выше значение — выше заливка");
    assert!((high.bottom() - 142.0).abs() < 0.001, "низ заливки не меняется");
}

#[test]
fn negative_value_fills_below_the_middle() {
    let track = Rect::from_min_max(Pos2::new(118.5, 70.0), Pos2::new(121.5, 142.0));
    let low = band_fill(track, -1.0);
    assert!(
        low.top() > 106.0,
        "при отрицательном значении заливка начинается ниже середины дорожки"
    );
    assert!((low.top() - 142.0).abs() < 0.001, "при −1.0 заливка схлопывается у низа");
    assert!((low.bottom() - 142.0).abs() < 0.001, "низ заливки не меняется");
}
```

Проверка отрицательного значения обязательна: тест, который смотрит только на
`0.0` и `1.0`, пропускает потерю знака — с `.min(middle)` в `band_fill` любое
отрицательное значение рисовалось как ноль, и ползунок EQ стоял на середине
вместо своей позиции.

- [ ] **Шаг 4: запустить тест — он должен упасть**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test slider`
Ожидание: ошибка компиляции — модуля `slider` ещё нет.

- [ ] **Шаг 5: создать `ui/src/widgets/slider.rs`**

```rust
//! Слайдеры: горизонтальный (seek, громкость) и вертикальный (полосы EQ).
//!
//! Геометрия — по `docs/02-ui-spec.md`: P-5 (дорожка 3 px, ползунок r 4.2)
//! и E-8 (дорожка 3 px, ползунок 12×5).

use egui::{CornerRadius, Pos2, Rect, Vec2};

use crate::theme::{self, Palette};

/// Высота дорожки, px.
pub const TRACK_HEIGHT: f32 = 3.0;
/// Радиус ползунка горизонтального слайдера, px.
pub const KNOB_RADIUS: f32 = 4.2;
/// Радиус точки внутри ползунка, px.
pub const KNOB_DOT: f32 = 1.6;
/// Ширина дорожки вертикальной полосы, px.
pub const BAND_WIDTH: f32 = 3.0;
/// Размер ползунка вертикальной полосы, px.
pub const BAND_KNOB_W: f32 = 12.0;
/// Высота ползунка вертикальной полосы, px.
pub const BAND_KNOB_H: f32 = 5.0;

/// Горизонтальный слайдер.
#[derive(Clone, Copy, Debug)]
pub struct Slider {
    /// Прямоугольник дорожки.
    pub track: Rect,
    /// Доля заполнения: 0.0..=1.0.
    pub value: f32,
}

/// Вертикальная полоса эквалайзера.
#[derive(Clone, Copy, Debug)]
pub struct Band {
    /// Прямоугольник дорожки.
    pub track: Rect,
    /// Значение: −1.0..=1.0, ноль — середина дорожки.
    pub value: f32,
}

/// Прямоугольник заполненной части горизонтальной дорожки.
///
/// Заливка занимает всю высоту дорожки: от её левого верхнего угла до позиции
/// значения. Внимание: брать `left_bottom()` нельзя — тогда заливка
/// схлопывается в нулевую высоту и горизонтальный слайдер рисуется пустым.
pub fn filled_track(track: Rect, value: f32) -> Rect {
    let value = value.clamp(0.0, 1.0);
    let width = track.width() * value;
    Rect::from_min_max(
        track.left_top(),
        Pos2::new(track.left() + width, track.bottom()),
    )
}

/// Центр ползунка горизонтального слайдера.
pub fn knob_center(track: Rect, value: f32) -> egui::Pos2 {
    let value = value.clamp(0.0, 1.0);
    egui::Pos2::new(
        track.left() + track.width() * value,
        track.center().y,
    )
}

/// Прямоугольник заполненной части вертикальной полосы: от значения до низа.
///
/// Значение — −1.0..=1.0, ноль — середина дорожки. Позиция значения:
/// `middle - value * (track.height() / 2.0)`. Заливка идёт от этой позиции
/// до низа дорожки, поэтому при отрицательном значении она оказывается
/// ниже середины, а не схлопывается в ноль.
pub fn band_fill(track: Rect, value: f32) -> Rect {
    let value = value.clamp(-1.0, 1.0);
    let middle = track.center().y;
    let height = track.height() / 2.0;
    let top = middle - value * height;
    Rect::from_min_max(
        Pos2::new(track.left(), top),
        Pos2::new(track.right(), track.bottom()),
    )
}

/// Нарисовать горизонтальный слайдер.
pub fn draw(ui: &egui::Ui, palette: &Palette, slider: &Slider) {
    let painter = ui.painter();
    let radius = CornerRadius::same(TRACK_HEIGHT as u8 / 2);
    painter.rect_filled(slider.track, radius, theme::to_color32(palette.divider));

    let filled = filled_track(slider.track, slider.value);
    if filled.width() > 0.0 {
        painter.rect_filled(filled, radius, theme::to_color32(palette.accent));
    }

    let knob = knob_center(slider.track, slider.value);
    painter.circle_filled(knob, KNOB_RADIUS, theme::to_color32(palette.accent));
    painter.circle_filled(knob, KNOB_DOT, theme::to_color32(palette.surface));
}

/// Нарисовать вертикальную полосу эквалайзера.
pub fn draw_band(ui: &egui::Ui, palette: &Palette, band: &Band) {
    let painter = ui.painter();
    let radius = CornerRadius::same(BAND_WIDTH as u8 / 2);
    painter.rect_filled(band.track, radius, theme::to_color32(palette.divider));

    let fill = band_fill(band.track, band.value);
    painter.rect_filled(
        fill,
        radius,
        theme::to_color32_alpha(palette.accent, 0.55),
    );

    // Ползунок стоит на позиции значения — без ограничения по центру,
    // иначе отрицательные значения EQ не видно: ползунок всегда был бы
    // на середине дорожки.
    let knob_y = fill.top();
    let knob = Rect::from_center_size(
        egui::Pos2::new(band.track.center().x, knob_y),
        Vec2::new(BAND_KNOB_W, BAND_KNOB_H),
    );
    painter.rect_filled(knob, CornerRadius::same(2), theme::to_color32(palette.accent));
}
```

- [ ] **Шаг 6: запустить тест — он должен пройти**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test slider`
Ожидание: PASS, пять тестов.

- [ ] **Шаг 7: поправить заливку и шкалу полос EQ в эталонном макете**

Макет расходится со спецификацией в двух местах.

**Заливка.** В `design/make_mockup.py` заливка полосы EQ считается как
`blend(c["accent"], c["surface"], 0.55)`, а `blend(a, b, t) = (1 − t)·a + t·b` — это
**45 % `accent`**, а не 55 %. Спецификация E-8 (`docs/02-ui-spec.md`, §3) требует
«заливка снизу `accent` 55 %», и код из шага 5 рисует именно 55 %
(`to_color32_alpha(palette.accent, 0.55)` — это 55 % самого цвета, см. шаг 1).
Правка эталона — множитель 0.55 → 0.45:

```python
        cv.rect((cx - 1.5, ty, cx + 1.5, g_bot), fill=blend(c["accent"], c["surface"], 0.45), r=1.5)
```

**Шкала.** Полосы в макете рисуются как `ty = g_mid - (val / 20.0) * (half - 4)` —
с запасом 4 px, то есть ±20 дБ попадают на `74` и `138`, тогда как шкала дБ и сетка
в том же макете стоят по краям дорожки (`+20` → `70`, `0` → `106`, `−20` → `142`),
как и требует спецификация E-5 и E-8 («0 дБ в центре дорожки, диапазон ±20 дБ»).
Макет противоречит сам себе; код из шага 5 спецификации соответствует
(`band_fill` при `value = ±1.0` → края дорожки). Правка эталона — убрать запас:

```python
        ty = g_mid - (val / 20.0) * half
```

Затем перегенерировать макеты:

```powershell
python design/make_mockup.py design
```

Ожидание: `wrote .../mockup_dark.png` и `wrote .../mockup_light.png`; заливка полос
EQ на макете совпадает с кодом (55 % `accent` поверх `surface`), а ползунок полосы
при ±20 дБ стоит на краях дорожки (`70` и `142`), как на шкале дБ.

Проверка: попиксельный diff PNG «до/после» затрагивает только прямоугольники полос
эквалайзера (заливка и положение ползунков); вне них изменённых пикселей нет.

- [ ] **Шаг 8: закоммитить**

```bash
git add ui/src/widgets/slider.rs ui/src/widgets/mod.rs ui/src/theme.rs ui/tests/slider.rs design/make_mockup.py design/mockup_dark.png design/mockup_light.png
git commit -m "feat(ui): add seek, volume and equalizer sliders"
```

---

### Task 6: окно проигрывателя

> **Задача выполняется тремя частями** — так, чтобы каждый PR укладывался в лимит
> 400 изменённых строк (`AGENTS.md` §3): сырой код этой задачи — около 570 строк.
> **6a** — текстовые помощники и шрифтовые токены (`ui/src/widgets/text.rs`, помощники
> в `ui/src/theme.rs`, перевод рамки окна на `text::draw_tracked`, тест `ui/tests/text.rs`);
> **6b** — само окно (`ui/src/widgets/player.rs`, строки в i18n); **6c** — тест геометрии
> `ui/tests/player_geometry.rs`. Шаги ниже идут в этом порядке: 1–2 и 5 → 6a, 6–7 → 6b,
> 3–4 → 6c.

**Файлы:**
- Create: `ui/src/widgets/text.rs`
- Create: `ui/src/widgets/player.rs`
- Modify: `ui/src/widgets/mod.rs`
- Modify: `ui/src/widgets/frame.rs`
- Modify: `ui/src/theme.rs` (помощники `body_font`, `bold_font`, `mono_font`, `TITLE_BAR_H`)
- Modify: `ui/i18n/ru.toml`, `ui/i18n/en.toml`
- Create: `ui/tests/player_geometry.rs`

**Интерфейсы:**
- Consumes: `ui::widgets::icons::{Icon, draw}`, `ui::widgets::slider::{Slider, draw}`, `ui::theme::{Palette, TypeScale, bold_font, mono_font}`, `ui::i18n::t`.
- Produces:
  - `gladplayer_ui::widgets::player::PlayerView<'a>` — данные окна.
  - `gladplayer_ui::widgets::player::draw(ui, palette, &PlayerView)`.
  - `gladplayer_ui::widgets::player::*` — константы раскладки P-1…P-15, их проверяет тест.
  - `gladplayer_ui::widgets::text::draw_truncated(ui, pos, anchor, text, font, color, max_width)`.
  - `gladplayer_ui::widgets::text::draw_tracked(ui, pos, anchor, text, font, color, tracking)` — текст с межбуквенным интервалом (общий для всех окон).

- [ ] **Шаг 1: создать `ui/src/widgets/text.rs`**

```rust
//! Текст произвольным шрифтом: обрезка по ширине и межбуквенный интервал.
//!
//! `egui::Label` умеет обрезать, но не умеет выбирать семейство шрифта,
//! а полужирное начертание — отдельное семейство (`theme::bold_family`).
//! Поэтому текст рисуется через `Painter::text`, а обрезка считается вручную.

use egui::{Align2, Color32, FontId, Pos2};

/// Нарисовать текст, обрезав его по ширине; лишнее заменяется многоточием.
///
/// Обрезка считается перебором префиксов — на каждый символ приходится
/// раскладка шрифта. Для названия трека это десятки вызовов за кадр;
/// если станет заметно, префиксы подбираются по бинарному поиску.
pub fn draw_truncated(
    ui: &egui::Ui,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) {
    let ctx = ui.ctx();
    let width = ctx.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), color).size().x);
    if width <= max_width {
        ui.painter().text(pos, anchor, text.to_owned(), font, color);
        return;
    }

    let ellipsis = "…";
    let ellipsis_width =
        ctx.fonts(|f| f.layout_no_wrap(ellipsis.to_owned(), font.clone(), color).size().x);

    let mut fitted = String::new();
    for ch in text.chars() {
        let mut candidate = fitted.clone();
        candidate.push(ch);
        let w = ctx.fonts(|f| f.layout_no_wrap(candidate.clone(), font.clone(), color).size().x);
        if w + ellipsis_width > max_width {
            break;
        }
        fitted = candidate;
    }
    fitted.push_str(ellipsis);
    ui.painter().text(pos, anchor, fitted, font, color);
}

/// Нарисовать текст с межбуквенным интервалом.
///
/// egui не умеет межбуквенный интервал, поэтому глифы ставятся по одному:
/// сначала считается суммарная ширина строки (сумма ширин глифов плюс
/// `tracking` между ними), потом — начало строки по `Align2`, и только затем
/// глифы рисуются один за другим.
///
/// Нужен подписям `captionUpper`: верхний регистр, трекинг 0.6 px и
/// полужирное начертание. `egui::Label` не умеет выбирать семейство шрифта,
/// поэтому такие подписи рисуются вручную — как титул окна в рамке.
pub fn draw_tracked(
    ui: &egui::Ui,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
) {
    let chars: Vec<char> = text.chars().collect();
    let mut widths = Vec::with_capacity(chars.len());
    ui.ctx().fonts(|fonts| {
        for ch in &chars {
            widths.push(fonts.glyph_width(&font, *ch));
        }
    });

    // Суммарная ширина строки: сумма ширин глифов и интервалы между ними.
    let gaps = chars.len().saturating_sub(1) as f32;
    let total: f32 = widths.iter().sum::<f32>() + tracking * gaps;

    // Начало строки — по горизонтальной части `Align2`.
    let mut x = match anchor {
        Align2::CENTER_CENTER | Align2::CENTER_TOP | Align2::CENTER_BOTTOM => pos.x - total / 2.0,
        Align2::RIGHT_CENTER | Align2::RIGHT_TOP | Align2::RIGHT_BOTTOM => pos.x - total,
        _ => pos.x,
    };
    // Вертикальная привязка глифа — по вертикальной части `Align2`.
    let vertical = match anchor {
        Align2::LEFT_TOP | Align2::CENTER_TOP | Align2::RIGHT_TOP => Align2::LEFT_TOP,
        Align2::LEFT_BOTTOM | Align2::CENTER_BOTTOM | Align2::RIGHT_BOTTOM => Align2::LEFT_BOTTOM,
        _ => Align2::LEFT_CENTER,
    };

    let painter = ui.painter();
    for (ch, width) in chars.iter().zip(widths.iter()) {
        painter.text(
            Pos2::new(x, pos.y),
            vertical,
            ch.to_string(),
            font.clone(),
            color,
        );
        x += width + tracking;
    }
}
```

Приватный `text_tracked` из `ui/src/widgets/frame.rs` (он рисует титул окна)
переносится в этот модуль: титул окна — обычное начертание, но трекинг ему
нужен тот же, а дублировать расчёт ширины в двух местах нельзя. В `frame.rs`
остаётся вызов `text::draw_tracked` с обычным шрифтом (`theme::body_font`).

В `ui/src/widgets/frame.rs` вызов в `draw_title` заменить на:

```rust
text::draw_tracked(
    ui,
    Pos2::new(TITLE_LEFT, title_rect.center().y),
    Align2::LEFT_CENTER,
    &self.title.to_uppercase(),
    theme::body_font(TypeScale::caption()),
    theme::to_color32(palette.text_muted),
    theme::CAPTION_TRACKING,
);
```

Приватную `fn text_tracked` из `frame.rs` удалить — вместе с импортами, которые
после этого остаются неиспользуемыми: `Color32`, `FontFamily`, `FontId`. Добавить
импорт `use crate::widgets::text;`.

Подписи `captionUpper` в окнах (шапки колонок, надписи кнопок и переключателей)
рисуются через `draw_tracked` с `theme::CAPTION_TRACKING` и
`bold_font(TypeScale::caption())` — в задачах 7 и 8.

- [ ] **Шаг 2: объявить модули**

В `ui/src/widgets/mod.rs` добавить:

```rust
pub mod player;
pub mod text;
```

- [ ] **Шаг 3: написать тест геометрии `ui/tests/player_geometry.rs`**

```rust
//! Геометрия проигрывателя совпадает со спецификацией
//! (docs/02-ui-spec.md, §2). Расхождение — дефект макета.

use gladplayer_ui::widgets::player;

#[test]
fn window_size_matches_spec() {
    assert_eq!(player::WIDTH, 420.0, "ширина проигрывателя");
    assert_eq!(player::HEIGHT, 170.0, "высота проигрывателя");
}

#[test]
fn now_playing_matches_spec() {
    assert_eq!(player::TRACK_TITLE_X, 12.0, "x названия трека");
    assert_eq!(player::TRACK_TITLE_Y, 44.0, "центр названия трека");
    assert_eq!(player::TRACK_TITLE_MAX_W, 268.0, "ширина названия трека");
    assert_eq!(player::SUBTITLE_X, 12.0, "x подзаголовка");
    assert_eq!(player::SUBTITLE_Y, 63.0, "центр подзаголовка");
}

#[test]
fn codec_badge_matches_spec() {
    assert_eq!(player::CODEC_LEFT, 292.0, "левая граница бейджа");
    assert_eq!(player::CODEC_RIGHT, 408.0, "правая граница бейджа");
    assert_eq!(player::CODEC_TOP, 36.0, "верхняя граница бейджа");
    assert_eq!(player::CODEC_BOTTOM, 54.0, "нижняя граница бейджа");
}

#[test]
fn spectrum_matches_spec() {
    assert_eq!(player::SPECTRUM_LEFT, 12.0, "левая граница спектра");
    assert_eq!(player::SPECTRUM_RIGHT, 408.0, "правая граница спектра");
    assert_eq!(player::SPECTRUM_TOP, 76.0, "верхняя граница спектра");
    assert_eq!(player::SPECTRUM_BOTTOM, 102.0, "нижняя граница спектра");
    assert_eq!(player::SPECTRUM_BARS, 48, "число столбиков спектра");
}

#[test]
fn seek_and_times_match_spec() {
    assert_eq!(player::SEEK_LEFT, 12.0, "левая граница seek");
    assert_eq!(player::SEEK_RIGHT, 408.0, "правая граница seek");
    assert_eq!(player::SEEK_Y, 114.0, "центр seek");
    assert_eq!(player::TIME_X, 12.0, "x времени проигрывания");
    assert_eq!(player::TIME_Y, 126.0, "центр времени проигрывания");
    assert_eq!(player::DURATION_X, 408.0, "x длительности");
    assert_eq!(player::DURATION_Y, 126.0, "центр длительности");
}

#[test]
fn transport_matches_spec() {
    assert_eq!(player::SHUFFLE_X, 18.0, "центр shuffle");
    assert_eq!(player::REPEAT_X, 42.0, "центр repeat");
    assert_eq!(player::PREV_X, 144.0, "центр prev");
    assert_eq!(player::PLAY_X, 178.0, "центр play");
    assert_eq!(player::PAUSE_X, 212.0, "центр pause");
    assert_eq!(player::STOP_X, 244.0, "центр stop");
    assert_eq!(player::NEXT_X, 276.0, "центр next");
    assert_eq!(player::VOLUME_X, 306.0, "центр громкости");
    assert_eq!(player::VOLUME_TRACK_LEFT, 320.0, "левая граница громкости");
    assert_eq!(player::VOLUME_TRACK_RIGHT, 408.0, "правая граница громкости");
    assert_eq!(player::TRANSPORT_Y, 148.0, "линия транспорта");
    assert_eq!(player::PLAY_RADIUS, 14.0, "радиус кнопки play");
}
```

- [ ] **Шаг 4: запустить тест — он должен упасть**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test player_geometry`
Ожидание: ошибка компиляции — модуля `player` ещё нет.

- [ ] **Шаг 5: добавить недостающие помощники в `ui/src/theme.rs`**

Шаг идёт раньше модуля проигрывателя: `player.rs` вызывает эти помощники
(`body_font`, `bold_font`, `mono_font`, `TITLE_BAR_H`) и без них не компилируется.

```rust
/// Высота титульной полосы окна — смещение содержимого относительно окна.
///
/// Дублирует `widgets::frame::TITLE_HEIGHT` (обе = 29). Это осознанно:
/// рамка рисует титульную полосу, а виджеты содержимого смещают свои
/// координаты на ту же величину. Расхождения быть не должно — если
/// значения разойдутся, содержимое уедет относительно рамки.
pub const TITLE_BAR_H: f32 = 29.0;

/// Шрифт заданного размера в обычном семействе.
pub fn body_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Proportional)
}

/// Полужирный шрифт заданного размера.
pub fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, bold_family())
}

/// Моноширинный шрифт заданного размера.
pub fn mono_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Monospace)
}
```

- [ ] **Шаг 6: создать `ui/src/widgets/player.rs`**

```rust
//! Окно проигрывателя: 420×170, статичная раскладка (docs/02-ui-spec.md, §2).
//!
//! Логики нет: виджет рисует переданные данные. Состояния (`empty`, `playing`,
//! `loading`, `error`) — это разные наборы данных, которые подставляет
//! вызывающий (INV-5).

use std::time::Duration;

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};

use crate::i18n;
use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::icons::{self, Icon};
use crate::widgets::slider::{self, Slider};
use crate::widgets::text::draw_truncated;

/// Ширина окна, px.
pub const WIDTH: f32 = 420.0;
/// Высота окна, px.
pub const HEIGHT: f32 = 170.0;

/// Название трека: x.
pub const TRACK_TITLE_X: f32 = 12.0;
/// Название трека: центр по вертикали.
pub const TRACK_TITLE_Y: f32 = 44.0;
/// Название трека: предельная ширина.
pub const TRACK_TITLE_MAX_W: f32 = 268.0;
/// Подзаголовок: x.
pub const SUBTITLE_X: f32 = 12.0;
/// Подзаголовок: центр по вертикали.
pub const SUBTITLE_Y: f32 = 63.0;
/// Бейдж формата: левая граница.
pub const CODEC_LEFT: f32 = 292.0;
/// Бейдж формата: правая граница.
pub const CODEC_RIGHT: f32 = 408.0;
/// Бейдж формата: верхняя граница.
pub const CODEC_TOP: f32 = 36.0;
/// Бейдж формата: нижняя граница.
pub const CODEC_BOTTOM: f32 = 54.0;
/// Полоса спектра: левая граница.
pub const SPECTRUM_LEFT: f32 = 12.0;
/// Полоса спектра: правая граница.
pub const SPECTRUM_RIGHT: f32 = 408.0;
/// Полоса спектра: верхняя граница.
pub const SPECTRUM_TOP: f32 = 76.0;
/// Полоса спектра: нижняя граница.
pub const SPECTRUM_BOTTOM: f32 = 102.0;
/// Число столбиков спектра.
pub const SPECTRUM_BARS: usize = 48;
/// Ширина столбика спектра.
pub const SPECTRUM_BAR_W: f32 = 4.0;
/// Отступ полосы спектра от края дорожки, px.
pub const SPECTRUM_PAD: f32 = 4.0;
/// Внутренняя ширина полосы спектра, px.
pub const SPECTRUM_INNER_W: f32 = 8.0;
/// Высота базовой линии столбиков, px.
pub const SPECTRUM_BASELINE: f32 = 3.0;
/// Максимальная высота столбика, px.
pub const SPECTRUM_MAX_H: f32 = 15.0;
/// Seek: левая граница.
pub const SEEK_LEFT: f32 = 12.0;
/// Seek: правая граница.
pub const SEEK_RIGHT: f32 = 408.0;
/// Seek: центр по вертикали.
pub const SEEK_Y: f32 = 114.0;
/// Время проигрывания: x.
pub const TIME_X: f32 = 12.0;
/// Время проигрывания: центр по вертикали.
pub const TIME_Y: f32 = 126.0;
/// Длительность: x по правому краю.
pub const DURATION_X: f32 = 408.0;
/// Длительность: центр по вертикали.
pub const DURATION_Y: f32 = 126.0;
/// Shuffle: центр по горизонтали.
pub const SHUFFLE_X: f32 = 18.0;
/// Repeat: центр по горизонтали.
pub const REPEAT_X: f32 = 42.0;
/// Prev: центр по горизонтали.
pub const PREV_X: f32 = 144.0;
/// Play: центр по горизонтали.
pub const PLAY_X: f32 = 178.0;
/// Pause: центр по горизонтали.
pub const PAUSE_X: f32 = 212.0;
/// Stop: центр по горизонтали.
pub const STOP_X: f32 = 244.0;
/// Next: центр по горизонтали.
pub const NEXT_X: f32 = 276.0;
/// Громкость: центр по горизонтали.
pub const VOLUME_X: f32 = 306.0;
/// Дорожка громкости: левая граница.
pub const VOLUME_TRACK_LEFT: f32 = 320.0;
/// Дорожка громкости: правая граница.
pub const VOLUME_TRACK_RIGHT: f32 = 408.0;
/// Линия транспорта: центр по вертикали.
pub const TRANSPORT_Y: f32 = 148.0;
/// Радиус кнопки play.
pub const PLAY_RADIUS: f32 = 14.0;

/// Данные окна проигрывателя.
#[derive(Clone, Debug)]
pub struct PlayerView<'a> {
    /// Название трека.
    pub title: &'a str,
    /// Исполнитель и альбом.
    pub subtitle: &'a str,
    /// Формат и характеристики файла, например `FLAC 44.1 · 2ch`.
    pub codec: &'a str,
    /// Текущая позиция.
    pub position: Duration,
    /// Длительность трека.
    pub duration: Duration,
    /// Идёт ли воспроизведение.
    pub playing: bool,
    /// Открывается ли файл.
    pub loading: bool,
    /// Громкость: 0.0..=1.0.
    pub volume: f32,
    /// Спектр: `SPECTRUM_BARS` значений, 0.0..=1.0.
    pub spectrum: [f32; SPECTRUM_BARS],
}

/// Нарисовать окно проигрывателя.
pub fn draw(ui: &egui::Ui, palette: &Palette, view: &PlayerView) {
    // Содержимое рисуется ниже титульной полосы: начало области содержимого —
    // `окно.min.y + 29`, а координаты таблицы переводятся как
    // `y_содержимого = y_окна − 29` (дизайн-спека, §6). Если взять начало
    // координат от верха окна, весь контент уедет на 29 px на титульную полосу.
    let window = ui.max_rect();
    let origin = Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H);
    draw_title(ui, palette, view, origin);
    draw_codec(ui, palette, view, origin);
    draw_spectrum(ui, palette, view, origin);
    draw_seek(ui, palette, view, origin);
    draw_times(ui, palette, view, origin);
    draw_transport(ui, palette, view, origin);
}

/// Название трека и подзаголовок.
fn draw_title(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let title = if view.title.is_empty() {
        i18n::t("window.player.nothing_playing")
    } else {
        view.title.to_owned()
    };
    let color = if view.title.is_empty() {
        theme::to_color32(palette.text_muted)
    } else {
        theme::to_color32(palette.text_primary)
    };
    draw_truncated(
        ui,
        origin + Vec2::new(TRACK_TITLE_X, TRACK_TITLE_Y - theme::TITLE_BAR_H),
        Align2::LEFT_CENTER,
        &title,
        bold_font(TypeScale::subheading()),
        color,
        TRACK_TITLE_MAX_W,
    );

    if !view.subtitle.is_empty() {
        draw_truncated(
            ui,
            origin + Vec2::new(SUBTITLE_X, SUBTITLE_Y - theme::TITLE_BAR_H),
            Align2::LEFT_CENTER,
            view.subtitle,
            theme::body_font(TypeScale::footnote()),
            theme::to_color32(palette.text_secondary),
            TRACK_TITLE_MAX_W,
        );
    }
}

/// Бейдж формата файла.
fn draw_codec(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let painter = ui.painter();
    let rect = Rect::from_min_max(
        origin + Vec2::new(CODEC_LEFT, CODEC_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(CODEC_RIGHT, CODEC_BOTTOM - theme::TITLE_BAR_H),
    );
    painter.rect_filled(
        rect,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );
    let text = if view.codec.is_empty() {
        i18n::t("window.player.codec_unknown")
    } else {
        view.codec.to_owned()
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
    );
}

/// Полоса спектра.
fn draw_spectrum(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let painter = ui.painter();
    let rect = Rect::from_min_max(
        origin + Vec2::new(SPECTRUM_LEFT, SPECTRUM_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(SPECTRUM_RIGHT, SPECTRUM_BOTTOM - theme::TITLE_BAR_H),
    );
    // Фон полосы — `surface_sunken` с радиусом 3 (эталон
    // `design/make_mockup.py:251`, спецификация P-4 «фон `surfaceSunken`»).
    // Без фона полупрозрачные низкие столбики смешиваются с `surface` окна
    // вместо `surface_sunken`, и полоса выглядит другой.
    painter.rect_filled(
        rect,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );
    let inner = rect.width() - SPECTRUM_INNER_W;
    let gap = (inner - SPECTRUM_BARS as f32 * SPECTRUM_BAR_W) / (SPECTRUM_BARS as f32 - 1.0);
    let baseline = rect.bottom() - SPECTRUM_BASELINE;
    for (index, value) in view.spectrum.iter().enumerate() {
        let value = value.clamp(0.0, 1.0);
        let height = SPECTRUM_BASELINE + value * SPECTRUM_MAX_H;
        let x = rect.left() + SPECTRUM_PAD + index as f32 * (SPECTRUM_BAR_W + gap);
        let bar = Rect::from_min_max(
            Pos2::new(x, baseline - height),
            Pos2::new(x + SPECTRUM_BAR_W, baseline),
        );
        let color = if value > 0.62 {
            theme::to_color32(palette.accent)
        } else {
            // Низкие столбики — 55 % `accent` на фоне (спецификация P-4);
            // `to_color32_alpha` трактует долю как долю самого цвета.
            theme::to_color32_alpha(palette.accent, 0.55)
        };
        painter.rect_filled(bar, CornerRadius::same(1), color);
    }
}

/// Дорожка seek.
fn draw_seek(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let half = slider::TRACK_HEIGHT / 2.0;
    let track = Rect::from_min_max(
        origin + Vec2::new(SEEK_LEFT, SEEK_Y - theme::TITLE_BAR_H - half),
        origin + Vec2::new(SEEK_RIGHT, SEEK_Y - theme::TITLE_BAR_H + half),
    );
    let value = if view.duration.is_zero() {
        0.0
    } else {
        view.position.as_secs_f32() / view.duration.as_secs_f32()
    };
    slider::draw(ui, palette, &Slider { track, value });
}

/// Время проигрывания и длительность.
fn draw_times(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let painter = ui.painter();
    let font = mono_font(TypeScale::mono_footnote());
    painter.text(
        origin + Vec2::new(TIME_X, TIME_Y - theme::TITLE_BAR_H),
        Align2::LEFT_CENTER,
        format_time(view.position),
        font.clone(),
        theme::to_color32(palette.text_secondary),
    );

    let duration = if view.loading {
        "…".to_owned()
    } else if view.duration.is_zero() {
        i18n::t("window.player.codec_unknown")
    } else {
        format_time(view.duration)
    };
    painter.text(
        origin + Vec2::new(DURATION_X, DURATION_Y - theme::TITLE_BAR_H),
        Align2::RIGHT_CENTER,
        duration,
        font,
        theme::to_color32(palette.text_muted),
    );
}

/// Транспорт и громкость.
fn draw_transport(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let y = origin.y + TRANSPORT_Y - theme::TITLE_BAR_H;
    let small = theme::icon::SMALL;
    let medium = theme::icon::MEDIUM;

    icons::draw(
        ui,
        Icon::Shuffle,
        Pos2::new(origin.x + SHUFFLE_X, y),
        small,
        theme::to_color32(palette.text_muted),
    );
    icons::draw(
        ui,
        Icon::Repeat,
        Pos2::new(origin.x + REPEAT_X, y),
        small,
        theme::to_color32(palette.text_muted),
    );
    icons::draw(
        ui,
        Icon::Prev,
        Pos2::new(origin.x + PREV_X, y),
        medium,
        theme::to_color32(palette.text_secondary),
    );

    let play_center = Pos2::new(origin.x + PLAY_X, y);
    ui.painter()
        .circle_filled(play_center, PLAY_RADIUS, theme::to_color32(palette.accent));
    icons::draw(
        ui,
        if view.playing { Icon::Pause } else { Icon::Play },
        play_center,
        medium,
        theme::to_color32(palette.on_accent),
    );

    // Отдельная кнопка паузы (P-12, `PAUSE_X = 212`) по спецификации P-12
    // скрыта, пока играет: тогда же P-11 показывает pause. Рисовать её всегда
    // нельзя — в состоянии «играет» получаются две паузы.
    if !view.playing {
        icons::draw(
            ui,
            Icon::Pause,
            Pos2::new(origin.x + PAUSE_X, y),
            medium,
            theme::to_color32(palette.text_secondary),
        );
    }
    icons::draw(
        ui,
        Icon::Stop,
        Pos2::new(origin.x + STOP_X, y),
        medium,
        theme::to_color32(palette.text_secondary),
    );
    icons::draw(
        ui,
        Icon::Next,
        Pos2::new(origin.x + NEXT_X, y),
        medium,
        theme::to_color32(palette.text_secondary),
    );
    icons::draw(
        ui,
        Icon::Volume,
        Pos2::new(origin.x + VOLUME_X, y),
        medium,
        theme::to_color32(palette.text_muted),
    );

    let track = Rect::from_min_max(
        origin + Vec2::new(VOLUME_TRACK_LEFT, y - slider::TRACK_HEIGHT / 2.0),
        origin + Vec2::new(VOLUME_TRACK_RIGHT, y + slider::TRACK_HEIGHT / 2.0),
    );
    slider::draw(
        ui,
        palette,
        &Slider {
            track,
            value: view.volume,
        },
    );
}

/// Время в формате `м:сс`.
fn format_time(value: Duration) -> String {
    let total = value.as_secs();
    format!("{}:{:02}", total / 60, total % 60)
}
```

- [ ] **Шаг 7: добавить строки в `ui/i18n/ru.toml` и `ui/i18n/en.toml`**

В `ru.toml`:

```toml
window.player.codec_unknown = "—"
```

В `en.toml`:

```toml
window.player.codec_unknown = "—"
```

Ключ используется в `player.rs` для пустого бейджа формата и для неизвестной длительности.

- [ ] **Шаг 8: запустить тесты**

Запустить: `cargo test --manifest-path Cargo.toml --workspace`
Ожидание: зелёные, включая `player_geometry` (шесть тестов) и `i18n` (наборы ключей ru и en совпали).

- [ ] **Шаг 9: закоммитить**

```bash
git add ui/src/widgets/player.rs ui/src/widgets/text.rs ui/src/widgets/mod.rs ui/src/theme.rs ui/i18n/ru.toml ui/i18n/en.toml ui/tests/player_geometry.rs
git commit -m "feat(ui): draw player window layout"
```

---

---

### Task 7: окно эквалайзера

> **Задача выполняется двумя частями** — так, чтобы каждый PR укладывался в лимит
> 400 изменённых строк (`AGENTS.md` §3): сырой код этой задачи — около 420 строк
> (модуль 333, строки i18n 36, тест 49).
> **7a** — само окно (`ui/src/widgets/eq.rs`, объявление модуля, строки в i18n);
> **7b** — тест геометрии `ui/tests/eq_geometry.rs`. Шаги ниже идут в этом порядке:
> 1 и 4–7 → 7a, 2–3 и 6 → 7b. «Красный» шаг 3 (тест должен упасть из-за отсутствующего
> модуля) остаётся в части 7b и относится к состоянию до части 7a.

**Файлы:**
- Create: `ui/src/widgets/eq.rs`
- Modify: `ui/src/widgets/mod.rs`
- Modify: `ui/i18n/ru.toml`, `ui/i18n/en.toml`
- Create: `ui/tests/eq_geometry.rs`

**Интерфейсы:**
- Consumes: `ui::widgets::slider::{Band, draw_band}`, `ui::widgets::text::draw_tracked`, `ui::theme::{Palette, TypeScale, body_font, bold_font, mono_font}`, `ui::i18n::t`.
- Produces:
  - `gladplayer_ui::widgets::eq::EqView<'a>` — данные окна.
  - `gladplayer_ui::widgets::eq::draw(ui, palette, &EqView)`.
  - `gladplayer_ui::widgets::eq::*` — константы раскладки E-1…E-12.

- [ ] **Шаг 1: объявить модуль**

В `ui/src/widgets/mod.rs` добавить `pub mod eq;`.

- [ ] **Шаг 2: написать тест геометрии `ui/tests/eq_geometry.rs`**

```rust
//! Геометрия эквалайзера совпадает со спецификацией
//! (docs/02-ui-spec.md, §3). Расхождение — дефект макета.

use gladplayer_ui::widgets::eq;

#[test]
fn window_size_matches_spec() {
    assert_eq!(eq::WIDTH, 420.0, "ширина эквалайзера");
    assert_eq!(eq::HEIGHT, 190.0, "высота эквалайзера");
}

#[test]
fn toggles_match_spec() {
    assert_eq!(eq::ON_LEFT, 12.0, "левая граница ON");
    assert_eq!(eq::ON_RIGHT, 52.0, "правая граница ON");
    assert_eq!(eq::AUTO_LEFT, 58.0, "левая граница AUTO");
    assert_eq!(eq::AUTO_RIGHT, 110.0, "правая граница AUTO");
    assert_eq!(eq::TOGGLE_TOP, 31.0, "верхняя граница тумблеров");
    assert_eq!(eq::TOGGLE_BOTTOM, 51.0, "нижняя граница тумблеров");
}

#[test]
fn preset_and_reset_match_spec() {
    assert_eq!(eq::PRESET_LEFT, 118.0, "левая граница пресета");
    assert_eq!(eq::PRESET_RIGHT, 238.0, "правая граница пресета");
    assert_eq!(eq::PRESET_HEIGHT, 20.0, "высота пресета");
    assert_eq!(eq::RESET_X, 408.0, "правый край «СБРОС»");
    assert_eq!(eq::RESET_Y, 41.0, "центр «СБРОС»");
}

#[test]
fn scale_and_bands_match_spec() {
    assert_eq!(eq::SCALE_X, 14.0, "x шкалы дБ");
    assert_eq!(eq::GRID_TOP, 70.0, "верх дорожки");
    assert_eq!(eq::GRID_BOTTOM, 142.0, "низ дорожки");
    assert_eq!(eq::PREAMP_X, 64.0, "центр preamp");
    assert_eq!(eq::BAND_FIRST_X, 120.0, "центр первой полосы");
    assert_eq!(eq::BAND_STEP, 31.8, "шаг полос");
    assert_eq!(eq::BAND_COUNT, 10, "число полос");
    assert_eq!(eq::DIVIDER_X, 96.0, "разделитель preamp");
}

#[test]
fn labels_match_spec() {
    assert_eq!(eq::FREQUENCY_Y, 152.0, "подписи частот");
    assert_eq!(eq::PREAMP_LABEL_Y, 152.0, "подпись PRE");
    assert_eq!(eq::FOOTER_X, 12.0, "x подписи футера");
    assert_eq!(eq::FOOTER_Y, 174.0, "y подписи футера");
}
```

- [ ] **Шаг 3: запустить тест — он должен упасть**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test eq_geometry`
Ожидание: ошибка компиляции — модуля `eq` ещё нет.

- [ ] **Шаг 4: создать `ui/src/widgets/eq.rs`**

```rust
//! Окно эквалайзера: 420×190, статичная раскладка (docs/02-ui-spec.md, §3).
//!
//! Значения полос приходят извне: виджет только рисует их.

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};

use crate::i18n;
use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::slider::{self, Band};
use crate::widgets::text::draw_tracked;

/// Толщина обводки шеврона пресета, px.
///
/// Значение взято из эталона `design/make_mockup.py` (`cv.line(..., 1.2)`).
const CHEVRON_STROKE: f32 = 1.2;

/// Ширина окна, px.
pub const WIDTH: f32 = 420.0;
/// Высота окна, px.
pub const HEIGHT: f32 = 190.0;
/// Тумблер ON: левая граница.
pub const ON_LEFT: f32 = 12.0;
/// Тумблер ON: правая граница.
pub const ON_RIGHT: f32 = 52.0;
/// Тумблер AUTO: левая граница.
pub const AUTO_LEFT: f32 = 58.0;
/// Тумблер AUTO: правая граница.
pub const AUTO_RIGHT: f32 = 110.0;
/// Тумблеры: верхняя граница.
pub const TOGGLE_TOP: f32 = 31.0;
/// Тумблеры: нижняя граница.
pub const TOGGLE_BOTTOM: f32 = 51.0;
/// Селектор пресета: левая граница.
pub const PRESET_LEFT: f32 = 118.0;
/// Селектор пресета: правая граница.
pub const PRESET_RIGHT: f32 = 238.0;
/// Селектор пресета: высота.
pub const PRESET_HEIGHT: f32 = 20.0;
/// «СБРОС»: правый край.
pub const RESET_X: f32 = 408.0;
/// «СБРОС»: центр по вертикали.
pub const RESET_Y: f32 = 41.0;
/// Шкала дБ: x.
pub const SCALE_X: f32 = 14.0;
/// Дорожка полос: верх.
pub const GRID_TOP: f32 = 70.0;
/// Дорожка полос: низ.
pub const GRID_BOTTOM: f32 = 142.0;
/// Preamp: центр по горизонтали.
pub const PREAMP_X: f32 = 64.0;
/// Первая полоса: центр по горизонтали.
pub const BAND_FIRST_X: f32 = 120.0;
/// Шаг между полосами.
pub const BAND_STEP: f32 = 31.8;
/// Число полос.
pub const BAND_COUNT: usize = 10;
/// Разделитель preamp: x.
pub const DIVIDER_X: f32 = 96.0;
/// Подписи частот: центр по вертикали.
pub const FREQUENCY_Y: f32 = 152.0;
/// Подпись PRE: центр по вертикали.
pub const PREAMP_LABEL_Y: f32 = 152.0;
/// Подпись футера: x.
pub const FOOTER_X: f32 = 12.0;
/// Подпись футера: центр по вертикали.
pub const FOOTER_Y: f32 = 174.0;

/// Ключи подписей частот эквалайзера — по порядку полос.
///
/// Подписи — пользовательские строки (INV-9), поэтому берутся из i18n:
/// `i18n::t` принимает только `&str`, ключи хранятся статическим массивом.
const FREQ_KEYS: [&str; BAND_COUNT] = [
    "window.eq.freq.1",
    "window.eq.freq.2",
    "window.eq.freq.3",
    "window.eq.freq.4",
    "window.eq.freq.5",
    "window.eq.freq.6",
    "window.eq.freq.7",
    "window.eq.freq.8",
    "window.eq.freq.9",
    "window.eq.freq.10",
];

/// Ключи подписей шкалы дБ — сверху вниз.
const SCALE_KEYS: [&str; 3] = [
    "window.eq.scale.plus",
    "window.eq.scale.zero",
    "window.eq.scale.minus",
];

/// Данные окна эквалайзера.
#[derive(Clone, Debug)]
pub struct EqView<'a> {
    /// Включён ли эквалайзер.
    pub enabled: bool,
    /// Работает ли автоматический режим.
    pub auto: bool,
    /// Название пресета.
    pub preset: &'a str,
    /// Preamp: −1.0..=1.0.
    pub preamp: f32,
    /// Полосы: десять значений −1.0..=1.0.
    pub bands: [f32; BAND_COUNT],
}

/// Нарисовать окно эквалайзера.
pub fn draw(ui: &egui::Ui, palette: &Palette, view: &EqView) {
    // Начало координат — верх области содержимого (ниже титульной полосы),
    // см. задачу 6 и дизайн-спеку, §6.
    let window = ui.max_rect();
    let origin = Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H);
    draw_toggles(ui, palette, view, origin);
    draw_preset(ui, palette, view, origin);
    draw_scale(ui, palette, origin);
    draw_grid(ui, palette, origin);
    draw_bands(ui, palette, view, origin);
    draw_labels(ui, palette, origin);
}

/// Тумблеры ON и AUTO.
fn draw_toggles(ui: &egui::Ui, palette: &Palette, view: &EqView, origin: Pos2) {
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);

    let on = Rect::from_min_max(
        origin + Vec2::new(ON_LEFT, TOGGLE_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(ON_RIGHT, TOGGLE_BOTTOM - theme::TITLE_BAR_H),
    );
    if view.enabled {
        painter.rect_filled(on, radius, theme::to_color32(palette.accent));
    } else {
        painter.rect_stroke(
            on,
            radius,
            egui::Stroke::new(1.0, theme::to_color32(palette.border)),
            egui::StrokeKind::Inside,
        );
    }
    let on_color = if view.enabled {
        theme::to_color32(palette.on_accent)
    } else {
        theme::to_color32(palette.text_muted)
    };
    // Подпись `captionUpper`: верхний регистр, трекинг 0.6 px, полужирное
    // начертание (см. `docs/01-design-system.md`, §3).
    draw_tracked(
        ui,
        on.center(),
        Align2::CENTER_CENTER,
        &i18n::t("window.eq.on"),
        bold_font(TypeScale::caption()),
        on_color,
        theme::CAPTION_TRACKING,
    );

    let auto = Rect::from_min_max(
        origin + Vec2::new(AUTO_LEFT, TOGGLE_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(AUTO_RIGHT, TOGGLE_BOTTOM - theme::TITLE_BAR_H),
    );
    // Спецификация E-2: выключено — рамка `border`, текст `textMuted`;
    // включено — рамка `accent`, текст `accent`. Цвета разные, поэтому
    // считаются отдельно.
    let auto_border = if view.auto {
        theme::to_color32(palette.accent)
    } else {
        theme::to_color32(palette.border)
    };
    let auto_color = if view.auto {
        theme::to_color32(palette.accent)
    } else {
        theme::to_color32(palette.text_muted)
    };
    painter.rect_stroke(
        auto,
        radius,
        egui::Stroke::new(1.0, auto_border),
        egui::StrokeKind::Inside,
    );
    draw_tracked(
        ui,
        auto.center(),
        Align2::CENTER_CENTER,
        &i18n::t("window.eq.auto"),
        bold_font(TypeScale::caption()),
        auto_color,
        theme::CAPTION_TRACKING,
    );
}

/// Селектор пресета и «СБРОС».
fn draw_preset(ui: &egui::Ui, palette: &Palette, view: &EqView, origin: Pos2) {
    let painter = ui.painter();
    let top = origin.y + RESET_Y - theme::TITLE_BAR_H - PRESET_HEIGHT / 2.0;
    let preset = Rect::from_min_max(
        origin + Vec2::new(PRESET_LEFT, top),
        origin + Vec2::new(PRESET_RIGHT, top + PRESET_HEIGHT),
    );
    painter.rect_filled(
        preset,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );
    painter.text(
        preset.left_top() + Vec2::new(10.0, PRESET_HEIGHT / 2.0),
        Align2::LEFT_CENTER,
        view.preset.to_owned(),
        body_font(TypeScale::footnote()),
        theme::to_color32(palette.text_primary),
    );
    // Шеврон: ломаная из двух отрезков, как в эталоне
    // `cv.line([(x+220, oy-2), (x+224, oy+2), (x+228, oy-2)], ..., 1.2)`.
    // Залитый треугольник выглядел бы другой фигурой.
    let chevron = [
        preset.right_top() + Vec2::new(-18.0, PRESET_HEIGHT / 2.0 - 2.0),
        preset.right_top() + Vec2::new(-14.0, PRESET_HEIGHT / 2.0 + 2.0),
        preset.right_top() + Vec2::new(-10.0, PRESET_HEIGHT / 2.0 - 2.0),
    ];
    let chevron_color = theme::to_color32(palette.text_muted);
    for pair in chevron.windows(2) {
        painter.line_segment(
            [pair[0], pair[1]],
            egui::Stroke::new(CHEVRON_STROKE, chevron_color),
        );
    }

    draw_tracked(
        ui,
        origin + Vec2::new(RESET_X, RESET_Y - theme::TITLE_BAR_H),
        Align2::RIGHT_CENTER,
        &i18n::t("window.eq.reset"),
        bold_font(TypeScale::caption()),
        theme::to_color32(palette.text_muted),
        theme::CAPTION_TRACKING,
    );
}

/// Шкала дБ: +20, 0, −20.
fn draw_scale(ui: &egui::Ui, palette: &Palette, origin: Pos2) {
    let painter = ui.painter();
    let middle = (GRID_TOP + GRID_BOTTOM) / 2.0;
    let positions = [GRID_TOP, middle, GRID_BOTTOM];
    for (key, y) in SCALE_KEYS.iter().zip(positions) {
        painter.text(
            origin + Vec2::new(SCALE_X, y - theme::TITLE_BAR_H),
            Align2::LEFT_CENTER,
            i18n::t(*key),
            mono_font(TypeScale::mono_caption()),
            theme::to_color32(palette.text_muted),
        );
    }
}

/// Сетка: точки на горизонталях +20, +10, 0, −10, −20.
fn draw_grid(ui: &egui::Ui, palette: &Palette, origin: Pos2) {
    let painter = ui.painter();
    let middle = (GRID_TOP + GRID_BOTTOM) / 2.0;
    let half = (GRID_BOTTOM - GRID_TOP) / 2.0;
    // Спецификация E-6: «`divider` смешанный с `surface` (35 %)» — то есть
    // 65 % `divider` и 35 % `surface`. Эталон это `blend(divider, surface, 0.35)`,
    // а `blend(a, b, t) = (1 − t)·a + t·b`. `to_color32_alpha` трактует долю
    // как долю САМОГО цвета, поэтому здесь 0.65, а не 0.35.
    let color = theme::to_color32_alpha(palette.divider, 0.65);
    for value in [20.0_f32, 10.0, 0.0, -10.0, -20.0] {
        let y = origin.y + middle - value / 20.0 * half - theme::TITLE_BAR_H;
        for step in 0..10 {
            // Точек по центру каждой полосы: полос десять (E-8, центры
            // `x 120 … 406`), поэтому сетка не выходит за правый край окна.
            let x = origin.x + BAND_FIRST_X + step as f32 * BAND_STEP;
            painter.circle_filled(Pos2::new(x, y), 0.7, color);
        }
    }
}

/// Preamp и десять полос.
fn draw_bands(ui: &egui::Ui, palette: &Palette, view: &EqView, origin: Pos2) {
    let painter = ui.painter();

    let divider = Rect::from_min_max(
        origin + Vec2::new(DIVIDER_X, GRID_TOP - theme::TITLE_BAR_H - 4.0),
        origin + Vec2::new(DIVIDER_X + 1.0, GRID_BOTTOM - theme::TITLE_BAR_H + 4.0),
    );
    painter.rect_filled(divider, CornerRadius::ZERO, theme::to_color32(palette.divider));

    let preamp = Rect::from_min_max(
        origin + Vec2::new(PREAMP_X - slider::BAND_WIDTH / 2.0, GRID_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(PREAMP_X + slider::BAND_WIDTH / 2.0, GRID_BOTTOM - theme::TITLE_BAR_H),
    );
    slider::draw_band(ui, palette, &Band { track: preamp, value: view.preamp });

    for (index, value) in view.bands.iter().enumerate() {
        let center = origin.x + BAND_FIRST_X + index as f32 * BAND_STEP;
        let track = Rect::from_min_max(
            origin + Vec2::new(center - slider::BAND_WIDTH / 2.0, GRID_TOP - theme::TITLE_BAR_H),
            origin + Vec2::new(center + slider::BAND_WIDTH / 2.0, GRID_BOTTOM - theme::TITLE_BAR_H),
        );
        slider::draw_band(ui, palette, &Band { track, value: *value });
    }
}

/// Подписи частот, PRE и футера.
fn draw_labels(ui: &egui::Ui, palette: &Palette, origin: Pos2) {
    let painter = ui.painter();
    let font = mono_font(TypeScale::mono_caption());

    for (index, key) in FREQ_KEYS.iter().enumerate() {
        let center = origin.x + BAND_FIRST_X + index as f32 * BAND_STEP;
        painter.text(
            Pos2::new(center, origin.y + FREQUENCY_Y - theme::TITLE_BAR_H),
            Align2::CENTER_CENTER,
            i18n::t(*key),
            font.clone(),
            theme::to_color32(palette.text_muted),
        );
    }

    painter.text(
        Pos2::new(
            origin.x + PREAMP_X,
            origin.y + PREAMP_LABEL_Y - theme::TITLE_BAR_H,
        ),
        Align2::CENTER_CENTER,
        i18n::t("window.eq.preamp"),
        font,
        theme::to_color32(palette.text_muted),
    );

    painter.text(
        origin + Vec2::new(FOOTER_X, FOOTER_Y - theme::TITLE_BAR_H),
        Align2::LEFT_CENTER,
        i18n::t("window.eq.footer"),
        body_font(TypeScale::caption()),
        theme::to_color32(palette.text_muted),
    );
}
```

- [ ] **Шаг 5: добавить строки в `ui/i18n/ru.toml` и `ui/i18n/en.toml`**

В `ru.toml`:

```toml
window.eq.on = "ON"
window.eq.auto = "AUTO"
window.eq.reset = "СБРОС"
window.eq.preamp = "PRE"
window.eq.footer = "10 полос · ±20 дБ · 44.1 кГц"
window.eq.scale.plus = "+20"
window.eq.scale.zero = "0"
window.eq.scale.minus = "−20"
window.eq.freq.1 = "60"
window.eq.freq.2 = "170"
window.eq.freq.3 = "310"
window.eq.freq.4 = "600"
window.eq.freq.5 = "1K"
window.eq.freq.6 = "3K"
window.eq.freq.7 = "6K"
window.eq.freq.8 = "12K"
window.eq.freq.9 = "14K"
window.eq.freq.10 = "16K"
```

В `en.toml`:

```toml
window.eq.on = "ON"
window.eq.auto = "AUTO"
window.eq.reset = "RESET"
window.eq.preamp = "PRE"
window.eq.footer = "10 bands · ±20 dB · 44.1 kHz"
window.eq.scale.plus = "+20"
window.eq.scale.zero = "0"
window.eq.scale.minus = "−20"
window.eq.freq.1 = "60"
window.eq.freq.2 = "170"
window.eq.freq.3 = "310"
window.eq.freq.4 = "600"
window.eq.freq.5 = "1K"
window.eq.freq.6 = "3K"
window.eq.freq.7 = "6K"
window.eq.freq.8 = "12K"
window.eq.freq.9 = "14K"
window.eq.freq.10 = "16K"
```

Подписи частот и шкалы дБ — пользовательские строки, поэтому они в i18n
(INV-9). Числовые значения в ru и en совпадают, но наборы ключей должны
совпадать полностью — это проверяет тест i18n.

- [ ] **Шаг 6: запустить тесты**

Запустить: `cargo test --manifest-path Cargo.toml --workspace`
Ожидание: зелёные, включая `eq_geometry` (пять тестов).

- [ ] **Шаг 7: закоммитить**

```bash
git add ui/src/widgets/eq.rs ui/src/widgets/mod.rs ui/i18n/ru.toml ui/i18n/en.toml ui/tests/eq_geometry.rs
git commit -m "feat(ui): draw equalizer window layout"
```

---

### Task 8: окно плейлиста

**Файлы:**
- Create: `ui/src/widgets/playlist.rs`
- Modify: `ui/src/widgets/mod.rs`
- Modify: `ui/i18n/ru.toml`, `ui/i18n/en.toml`
- Create: `ui/tests/playlist_geometry.rs`

**Интерфейсы:**
- Consumes: `ui::widgets::icons::{Icon, draw}`, `ui::Density`, `ui::theme::{Palette, TypeScale, body_font, bold_font, mono_font}`, `ui::i18n::t`.
- Produces:
  - `gladplayer_ui::widgets::playlist::{PlaylistRow, PlaylistView}` — данные окна.
  - `gladplayer_ui::widgets::playlist::draw(ui, palette, &PlaylistView)`.
  - `gladplayer_ui::widgets::playlist::*` — константы раскладки L-1…L-10.

- [ ] **Шаг 1: объявить модуль**

В `ui/src/widgets/mod.rs` добавить `pub mod playlist;`.

- [ ] **Шаг 2: написать тест геометрии `ui/tests/playlist_geometry.rs`**

```rust
//! Геометрия плейлиста совпадает со спецификацией
//! (docs/02-ui-spec.md, §4). Расхождение — дефект макета.

use gladplayer_ui::widgets::playlist;

#[test]
fn window_size_matches_spec() {
    assert_eq!(playlist::WIDTH, 420.0, "ширина плейлиста");
    assert_eq!(playlist::HEIGHT, 292.0, "высота плейлиста");
}

#[test]
fn search_and_counter_match_spec() {
    assert_eq!(playlist::SEARCH_LEFT, 12.0, "левая граница поиска");
    assert_eq!(playlist::SEARCH_RIGHT, 192.0, "правая граница поиска");
    assert_eq!(playlist::SEARCH_TOP, 37.0, "верхняя граница поиска");
    assert_eq!(playlist::SEARCH_BOTTOM, 61.0, "нижняя граница поиска");
    assert_eq!(playlist::SEARCH_ICON_X, 24.0, "иконка поиска");
    assert_eq!(playlist::SEARCH_TEXT_X, 36.0, "плейсхолдер поиска");
    assert_eq!(
        playlist::COUNTER_RIGHT_OFFSET,
        12.0,
        "отступ счётчика от правого края окна"
    );
    assert_eq!(playlist::COUNTER_Y, 49.0, "центр счётчика");
}

#[test]
fn header_matches_spec() {
    assert_eq!(playlist::HEADER_Y, 74.0, "шапка колонок");
    assert_eq!(playlist::HEADER_DIVIDER_Y, 86.0, "разделитель шапки");
    assert_eq!(playlist::HEADER_NUMBER_X, 12.0, "x колонки номера");
    assert_eq!(playlist::HEADER_TITLE_X, 48.0, "x колонки названия");
    assert_eq!(
        playlist::HEADER_DURATION_RIGHT_OFFSET,
        12.0,
        "отступ колонки длительности от правого края окна"
    );
}

#[test]
fn rows_match_spec() {
    assert_eq!(playlist::ROWS_TOP, 88.0, "верх первой строки");
    assert_eq!(playlist::ROW_MARKER_LEFT, 6.0, "метка играющего");
    assert_eq!(playlist::ROW_MARKER_RIGHT, 8.0, "метка играющего");
    assert_eq!(playlist::ROW_NUMBER_X, 30.0, "правый край номера");
    assert_eq!(playlist::ROW_TITLE_X, 48.0, "x названия");
    assert_eq!(
        playlist::ROW_DURATION_RIGHT_OFFSET,
        14.0,
        "отступ длительности строки от правого края окна"
    );
}

#[test]
fn footer_matches_spec() {
    assert_eq!(playlist::FOOTER_DIVIDER_OFFSET, 36.0, "разделитель футера");
    assert_eq!(playlist::FOOTER_TOP_OFFSET, 30.0, "верх кнопок футера");
    assert_eq!(playlist::FOOTER_BOTTOM_OFFSET, 10.0, "низ кнопок футера");
    assert_eq!(playlist::BUTTON_ADD_X, 12.0, "x «+ ФАЙЛ»");
    assert_eq!(playlist::BUTTON_REMOVE_X, 80.0, "x «− ФАЙЛ»");
    assert_eq!(playlist::BUTTON_ALL_X, 148.0, "x «ВСЕ»");
    assert_eq!(playlist::BUTTON_ADD_W, 62.0, "ширина «+ ФАЙЛ»");
    assert_eq!(playlist::BUTTON_REMOVE_W, 62.0, "ширина «− ФАЙЛ»");
    assert_eq!(playlist::BUTTON_ALL_W, 44.0, "ширина «ВСЕ»");
    assert_eq!(
        playlist::TIME_RIGHT_OFFSET,
        40.0,
        "отступ таймкода от правого края окна"
    );
    assert_eq!(
        playlist::PLAY_RIGHT_OFFSET,
        20.0,
        "отступ кнопки play от правого края окна"
    );
    assert_eq!(playlist::PLAY_RADIUS, 10.0, "радиус кнопки play");
}

#[test]
fn right_columns_follow_window_width() {
    // Правые колонки считаются от ширины окна: при ширине 420 получаются
    // координаты макета, при другой ширине — сдвинутые от правого края.
    let width = 420.0;
    assert_eq!(
        width - playlist::COUNTER_RIGHT_OFFSET,
        408.0,
        "правый край счётчика при ширине 420"
    );
    assert_eq!(
        width - playlist::HEADER_DURATION_RIGHT_OFFSET,
        408.0,
        "правый край колонки длительности при ширине 420"
    );
    assert_eq!(
        width - playlist::ROW_DURATION_RIGHT_OFFSET,
        406.0,
        "правый край длительности строки при ширине 420"
    );
    assert_eq!(
        width - playlist::TIME_RIGHT_OFFSET,
        380.0,
        "правый край таймкода при ширине 420"
    );
    assert_eq!(
        width - playlist::PLAY_RIGHT_OFFSET,
        400.0,
        "центр кнопки play при ширине 420"
    );
}
```

- [ ] **Шаг 3: запустить тест — он должен упасть**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test playlist_geometry`
Ожидание: ошибка компиляции — модуля `playlist` ещё нет.

- [ ] **Шаг 4: создать `ui/src/widgets/playlist.rs`**

```rust
//! Окно плейлиста: 420×292, ресайзится (docs/02-ui-spec.md, §4).
//!
//! Строки приходят извне: виджет рисует переданный набор. Рисуются только
//! видимые строки (INV-10): диапазон считается по высоте области списка и
//! высоте строки, лишнее обрезается по клип-ректу.

use std::ops::Range;

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};

use crate::Density;
use crate::i18n;
use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::icons::Icon;
use crate::widgets::text::draw_tracked;

/// Ширина окна, px.
pub const WIDTH: f32 = 420.0;
/// Высота окна, px.
pub const HEIGHT: f32 = 292.0;
/// Поле поиска: левая граница.
pub const SEARCH_LEFT: f32 = 12.0;
/// Поле поиска: правая граница.
pub const SEARCH_RIGHT: f32 = 192.0;
/// Поле поиска: верхняя граница.
pub const SEARCH_TOP: f32 = 37.0;
/// Поле поиска: нижняя граница.
pub const SEARCH_BOTTOM: f32 = 61.0;
/// Иконка поиска: центр по горизонтали.
pub const SEARCH_ICON_X: f32 = 24.0;
/// Плейсхолдер поиска: x.
pub const SEARCH_TEXT_X: f32 = 36.0;
/// Счётчик: отступ от правого края окна.
pub const COUNTER_RIGHT_OFFSET: f32 = 12.0;
/// Счётчик: центр по вертикали.
pub const COUNTER_Y: f32 = 49.0;
/// Шапка колонок: центр по вертикали.
pub const HEADER_Y: f32 = 74.0;
/// Разделитель шапки: y.
pub const HEADER_DIVIDER_Y: f32 = 86.0;
/// Колонка номера: x.
pub const HEADER_NUMBER_X: f32 = 12.0;
/// Колонка названия: x.
pub const HEADER_TITLE_X: f32 = 48.0;
/// Колонка длительности: отступ от правого края окна.
pub const HEADER_DURATION_RIGHT_OFFSET: f32 = 12.0;
/// Строки: верх первой строки.
pub const ROWS_TOP: f32 = 88.0;
/// Метка играющего: левая граница.
pub const ROW_MARKER_LEFT: f32 = 6.0;
/// Метка играющего: правая граница.
pub const ROW_MARKER_RIGHT: f32 = 8.0;
/// Номер строки: правый край.
pub const ROW_NUMBER_X: f32 = 30.0;
/// Название строки: x.
pub const ROW_TITLE_X: f32 = 48.0;
/// Длительность строки: отступ от правого края окна.
pub const ROW_DURATION_RIGHT_OFFSET: f32 = 14.0;
/// Разделитель футера: смещение от низа окна.
pub const FOOTER_DIVIDER_OFFSET: f32 = 36.0;
/// Верх кнопок футера: смещение от низа окна.
pub const FOOTER_TOP_OFFSET: f32 = 30.0;
/// Низ кнопок футера: смещение от низа окна.
pub const FOOTER_BOTTOM_OFFSET: f32 = 10.0;
/// Кнопка «+ ФАЙЛ»: x.
pub const BUTTON_ADD_X: f32 = 12.0;
/// Кнопка «− ФАЙЛ»: x.
pub const BUTTON_REMOVE_X: f32 = 80.0;
/// Кнопка «ВСЕ»: x.
pub const BUTTON_ALL_X: f32 = 148.0;
/// Кнопка «+ ФАЙЛ»: ширина.
pub const BUTTON_ADD_W: f32 = 62.0;
/// Кнопка «− ФАЙЛ»: ширина.
pub const BUTTON_REMOVE_W: f32 = 62.0;
/// Кнопка «ВСЕ»: ширина.
pub const BUTTON_ALL_W: f32 = 44.0;
/// Таймкод футера: отступ от правого края окна.
pub const TIME_RIGHT_OFFSET: f32 = 40.0;
/// Кнопка play: отступ от правого края окна.
pub const PLAY_RIGHT_OFFSET: f32 = 20.0;
/// Радиус кнопки play.
pub const PLAY_RADIUS: f32 = 10.0;

/// Число строк запаса сверху и снизу.
///
/// `docs/02-ui-spec.md`, §4.2: «в кадре только видимые + 2 строки запаса».
pub const ROW_OVERSCAN: usize = 2;

/// Диапазон строк, которые рисуются: видимые плюс запас.
///
/// Чистая функция — её проверяет тест на большом списке. INV-10 запрещает
/// цикл «по всем трекам» в отрисовке, поэтому виджет рисует только строки,
/// попадающие в область списка, а остальное обрезается по клип-ректу.
///
/// Смещения прокрутки нет: в M0-5 рисуется фиксированный набор (дизайн-спека,
/// §10.7); виртуализация по прокрутке — задача M1.
pub fn visible_range(rows: usize, row_height: f32, list_height: f32) -> Range<usize> {
    if rows == 0 || row_height <= 0.0 || list_height <= 0.0 {
        return 0..0;
    }
    let visible = (list_height / row_height).ceil() as usize;
    let last = visible.saturating_add(ROW_OVERSCAN).min(rows);
    0..last
}

/// Строка плейлиста.
#[derive(Clone, Debug)]
pub struct PlaylistRow {
    /// Порядковый номер.
    pub number: u32,
    /// Название трека.
    pub title: String,
    /// Длительность; `None` — файл недоступен.
    pub duration: Option<String>,
    /// Играет ли трек.
    pub playing: bool,
    /// Выделена ли строка.
    pub selected: bool,
}

/// Данные окна плейлиста.
#[derive(Clone, Debug)]
pub struct PlaylistView<'a> {
    /// Текст в поле поиска.
    pub query: &'a str,
    /// Счётчик: «128 треков · 8:42:19» — данные, а не переводимая строка
    /// (INV-9): это число треков и суммарное время, они не переводятся.
    pub counter: &'a str,
    /// Строки списка.
    pub rows: &'a [PlaylistRow],
    /// Список пуст.
    pub empty: bool,
    /// Плотность строк.
    pub density: Density,
    /// Таймкод футера: позиция и длительность трека.
    pub footer_time: &'a str,
}

/// Нарисовать окно плейлиста.
pub fn draw(ui: &egui::Ui, palette: &Palette, view: &PlaylistView) {
    // Начало координат — верх области содержимого (ниже титульной полосы),
    // см. задачу 6 и дизайн-спеку, §6.
    let window = ui.max_rect();
    let origin = Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H);
    let width = window.width();
    let height = window.height();

    draw_search(ui, palette, view, origin, width);
    draw_header(ui, palette, origin, width);
    draw_rows(ui, palette, view, origin, width, height);
    draw_footer(ui, palette, view, origin, width, height);
}

/// Поле поиска и счётчик.
fn draw_search(
    ui: &egui::Ui,
    palette: &Palette,
    view: &PlaylistView,
    origin: Pos2,
    width: f32,
) {
    let painter = ui.painter();
    let field = Rect::from_min_max(
        origin + Vec2::new(SEARCH_LEFT, SEARCH_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(SEARCH_RIGHT, SEARCH_BOTTOM - theme::TITLE_BAR_H),
    );
    painter.rect_filled(
        field,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );
    let center = field.center();
    crate::widgets::icons::draw(
        ui,
        Icon::Search,
        Pos2::new(origin.x + SEARCH_ICON_X, center.y),
        theme::icon::SMALL,
        theme::to_color32(palette.text_muted),
    );
    let text = if view.query.is_empty() {
        i18n::t("window.playlist.search")
    } else {
        view.query.to_owned()
    };
    painter.text(
        Pos2::new(origin.x + SEARCH_TEXT_X, center.y),
        Align2::LEFT_CENTER,
        text,
        body_font(TypeScale::footnote()),
        theme::to_color32(palette.text_muted),
    );
    painter.text(
        Pos2::new(
            origin.x + width - COUNTER_RIGHT_OFFSET,
            origin.y + COUNTER_Y - theme::TITLE_BAR_H,
        ),
        Align2::RIGHT_CENTER,
        view.counter.to_owned(),
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
    );
}

/// Шапка колонок и разделитель.
fn draw_header(ui: &egui::Ui, palette: &Palette, origin: Pos2, width: f32) {
    let painter = ui.painter();
    let y = origin.y + HEADER_Y - theme::TITLE_BAR_H;
    let font = bold_font(TypeScale::caption());
    // Правая колонка привязана к правому краю окна: окно ресайзится,
    // поэтому колонка считается от ширины, а не от абсолютного `x`.
    let duration_x = origin.x + width - HEADER_DURATION_RIGHT_OFFSET;
    for (x, key, anchor) in [
        (
            origin.x + HEADER_NUMBER_X,
            "window.playlist.column.number",
            Align2::LEFT_CENTER,
        ),
        (
            origin.x + HEADER_TITLE_X,
            "window.playlist.column.title",
            Align2::LEFT_CENTER,
        ),
        (
            duration_x,
            "window.playlist.column.duration",
            Align2::RIGHT_CENTER,
        ),
    ] {
        // Шапка колонок — `captionUpper`: верхний регистр, трекинг 0.6 px,
        // полужирное начертание.
        draw_tracked(
            ui,
            Pos2::new(x, y),
            anchor,
            &i18n::t(key),
            font.clone(),
            theme::to_color32(palette.text_muted),
            theme::CAPTION_TRACKING,
        );
    }
    let divider_y = origin.y + HEADER_DIVIDER_Y - theme::TITLE_BAR_H;
    painter.hline(
        egui::emath::Rangef::new(origin.x + 12.0, origin.x + width - 12.0),
        divider_y,
        egui::Stroke::new(1.0, theme::to_color32(palette.divider)),
    );
}

/// Строки списка.
fn draw_rows(
    ui: &egui::Ui,
    palette: &Palette,
    view: &PlaylistView,
    origin: Pos2,
    width: f32,
    height: f32,
) {
    let painter = ui.painter();
    let list_top = origin.y + ROWS_TOP - theme::TITLE_BAR_H;
    let list_bottom = origin.y + height - FOOTER_DIVIDER_OFFSET - theme::TITLE_BAR_H;

    if view.empty {
        // Пустое состояние — по центру области списка (`docs/02-ui-spec.md`,
        // §4.2: «по центру `surface` область»).
        let center = Pos2::new(origin.x + width / 2.0, (list_top + list_bottom) / 2.0);
        // Пустое состояние — `captionSize` 11 обычным начертанием: строка
        // записана строчными, трекинга нет (`docs/02-ui-spec.md`, §4.2).
        painter.text(
            center,
            Align2::CENTER_CENTER,
            i18n::t("window.playlist.empty"),
            body_font(TypeScale::caption()),
            theme::to_color32(palette.text_muted),
        );
        painter.text(
            center + Vec2::new(0.0, 18.0),
            Align2::CENTER_CENTER,
            i18n::t("window.playlist.empty_hint"),
            body_font(TypeScale::footnote()),
            theme::to_color32(palette.text_muted),
        );
        return;
    }

    let row_height = theme::size::list_row_height(view.density);

    // INV-10: рисуются только видимые строки (плюс запас). Диапазон считает
    // чистая функция `visible_range`, лишнее обрезается по клип-ректу.
    let range = visible_range(view.rows.len(), row_height, list_bottom - list_top);
    let clip = Rect::from_min_max(
        Pos2::new(origin.x, list_top),
        Pos2::new(origin.x + width, list_bottom),
    );
    let painter = painter.with_clip_rect(clip);

    // Колонка длительности привязана к правому краю окна: ширина меняется
    // при ресайзе, поэтому координата считается от ширины.
    let duration_x = origin.x + width - ROW_DURATION_RIGHT_OFFSET;

    for index in range {
        let row = &view.rows[index];
        let top = list_top + index as f32 * row_height;
        let center = Pos2::new(origin.x, top + row_height / 2.0);

        if row.selected || row.playing {
            let background = Rect::from_min_max(
                Pos2::new(origin.x + ROW_MARKER_LEFT, top + 2.0),
                Pos2::new(origin.x + width - ROW_MARKER_LEFT, top + row_height - 2.0),
            );
            painter.rect_filled(
                background,
                CornerRadius::same(theme::radius::CONTROL as u8),
                theme::to_color32(palette.selected),
            );
        }
        if row.playing {
            let marker = Rect::from_min_max(
                Pos2::new(origin.x + ROW_MARKER_LEFT, center.y - 7.0),
                Pos2::new(origin.x + ROW_MARKER_RIGHT, center.y + 7.0),
            );
            painter.rect_filled(
                marker,
                CornerRadius::same(1),
                theme::to_color32(palette.accent),
            );
        }

        let number_color = if row.playing {
            theme::to_color32(palette.text_primary)
        } else {
            theme::to_color32(palette.text_muted)
        };
        painter.text(
            Pos2::new(origin.x + ROW_NUMBER_X, center.y),
            Align2::RIGHT_CENTER,
            format!("{:02}", row.number),
            mono_font(TypeScale::mono_caption()),
            number_color,
        );

        let title_color = if row.playing {
            theme::to_color32(palette.text_primary)
        } else {
            theme::to_color32(palette.text_secondary)
        };
        painter.text(
            Pos2::new(origin.x + ROW_TITLE_X, center.y),
            Align2::LEFT_CENTER,
            row.title.clone(),
            body_font(TypeScale::body_small()),
            title_color,
        );

        match &row.duration {
            Some(duration) => {
                painter.text(
                    Pos2::new(duration_x, center.y),
                    Align2::RIGHT_CENTER,
                    duration.clone(),
                    mono_font(TypeScale::mono_caption()),
                    theme::to_color32(palette.text_muted),
                );
            }
            None => {
                painter.text(
                    Pos2::new(duration_x, center.y),
                    Align2::RIGHT_CENTER,
                    i18n::t("window.playlist.missing"),
                    body_font(TypeScale::caption()),
                    theme::to_color32(palette.accent_attention),
                );
            }
        }
    }
}

/// Футер: разделитель, кнопки, таймкод, кнопка play.
fn draw_footer(
    ui: &egui::Ui,
    palette: &Palette,
    view: &PlaylistView,
    origin: Pos2,
    width: f32,
    height: f32,
) {
    let painter = ui.painter();
    let divider_y = origin.y + height - FOOTER_DIVIDER_OFFSET - theme::TITLE_BAR_H;
    painter.hline(
        egui::emath::Rangef::new(origin.x + 12.0, origin.x + width - 12.0),
        divider_y,
        egui::Stroke::new(1.0, theme::to_color32(palette.divider)),
    );

    let top = origin.y + height - FOOTER_TOP_OFFSET - theme::TITLE_BAR_H;
    let bottom = origin.y + height - FOOTER_BOTTOM_OFFSET - theme::TITLE_BAR_H;
    for (x, w, key) in [
        (BUTTON_ADD_X, BUTTON_ADD_W, "window.playlist.add"),
        (BUTTON_REMOVE_X, BUTTON_REMOVE_W, "window.playlist.remove"),
        (BUTTON_ALL_X, BUTTON_ALL_W, "window.playlist.all"),
    ] {
        let button = Rect::from_min_max(
            Pos2::new(origin.x + x, top),
            Pos2::new(origin.x + x + w, bottom),
        );
        painter.rect_stroke(
            button,
            CornerRadius::same(theme::radius::CONTROL as u8),
            egui::Stroke::new(1.0, theme::to_color32(palette.border)),
            egui::StrokeKind::Inside,
        );
        // Надписи кнопок — `captionUpper`: верхний регистр, трекинг 0.6 px,
        // полужирное начертание.
        draw_tracked(
            ui,
            button.center(),
            Align2::CENTER_CENTER,
            &i18n::t(key),
            bold_font(TypeScale::caption()),
            theme::to_color32(palette.text_secondary),
            theme::CAPTION_TRACKING,
        );
    }

    let center_y = (top + bottom) / 2.0;
    // Таймкод — данные (`view.footer_time`), а не переводимая строка:
    // это позиция и длительность трека, они не переводятся.
    painter.text(
        Pos2::new(origin.x + width - TIME_RIGHT_OFFSET, center_y),
        Align2::RIGHT_CENTER,
        view.footer_time.to_owned(),
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
    );

    let play_center = Pos2::new(origin.x + width - PLAY_RIGHT_OFFSET, center_y);
    painter.circle_filled(
        play_center,
        PLAY_RADIUS,
        theme::to_color32(palette.accent),
    );
    crate::widgets::icons::draw(
        ui,
        Icon::Play,
        play_center,
        theme::icon::SMALL,
        theme::to_color32(palette.on_accent),
    );
}
```

- [ ] **Шаг 5: добавить строки в `ui/i18n/ru.toml` и `ui/i18n/en.toml`**

В `ru.toml`:

```toml
window.playlist.search = "Поиск"
window.playlist.column.number = "#"
window.playlist.column.title = "НАЗВАНИЕ"
window.playlist.column.duration = "ДЛИТ."
window.playlist.add = "+ ФАЙЛ"
window.playlist.remove = "− ФАЙЛ"
window.playlist.all = "ВСЕ"
window.playlist.missing = "нет файла"
window.playlist.empty = "плейлист пуст"
window.playlist.empty_hint = "Перетащите файлы или нажмите + ФАЙЛ"
```

В `en.toml`:

```toml
window.playlist.search = "Search"
window.playlist.column.number = "#"
window.playlist.column.title = "TITLE"
window.playlist.column.duration = "DUR."
window.playlist.add = "+ FILE"
window.playlist.remove = "− FILE"
window.playlist.all = "ALL"
window.playlist.missing = "no file"
window.playlist.empty = "playlist is empty"
window.playlist.empty_hint = "Drop files or press + FILE"
```

Ключа `window.playlist.footer_time` в таблицах нет: таймкод футера — это данные
(позиция и длительность трека), он приходит полем `PlaylistView::footer_time`, а
не переводится (INV-9).

- [ ] **Шаг 6: запустить тесты**

Запустить: `cargo test --manifest-path Cargo.toml --workspace`
Ожидание: зелёные, включая `playlist_geometry` (шесть тестов).

- [ ] **Шаг 7: закоммитить**

```bash
git add ui/src/widgets/playlist.rs ui/src/widgets/mod.rs ui/i18n/ru.toml ui/i18n/en.toml ui/tests/playlist_geometry.rs
git commit -m "feat(ui): draw playlist window layout"
```

---

### Task 9: фиктивные данные и подключение к окнам

**Файлы:**
- Create: `app/src/demo.rs`
- Modify: `app/src/lib.rs`
- Modify: `app/src/draw.rs`

**Интерфейсы:**
- Consumes: `gladplayer_ui::widgets::{player::PlayerView, eq::EqView, playlist::{PlaylistRow, PlaylistView}}`, `gladplayer_ui::Density`.
- Produces: `app::demo::{player, equalizer, playlist}` — данные для трёх окон.

- [ ] **Шаг 1: создать `app/src/demo.rs`**

```rust
//! Фиктивные данные для статичного макета (M0-5).
//!
//! Значения — из эталонного макета `design/mockup_dark.png`. В M1 их
//! заменят данные из `AppState`; до тех пор виджеты рисуют то, что
//! подставляет вызывающий (INV-5).

use std::time::Duration;

use gladplayer_ui::Density;
use gladplayer_ui::widgets::eq::EqView;
use gladplayer_ui::widgets::player::PlayerView;
use gladplayer_ui::widgets::playlist::{PlaylistRow, PlaylistView};

/// Данные окна проигрывателя.
pub fn player() -> PlayerView<'static> {
    PlayerView {
        title: "Sultans of Swing",
        subtitle: "Dire Straits — Alchemy Live",
        codec: "FLAC 44.1 · 2ch",
        position: Duration::from_secs(102),
        duration: Duration::from_secs(247),
        playing: true,
        loading: false,
        volume: 0.68,
        spectrum: spectrum(),
    }
}

/// Данные окна эквалайзера.
pub fn equalizer() -> EqView<'static> {
    EqView {
        enabled: true,
        auto: false,
        preset: "Flat",
        preamp: 0.0,
        bands: [-0.05, 0.15, 0.275, 0.2, 0.05, -0.075, 0.075, 0.225, 0.3, 0.125],
    }
}

/// Данные окна плейлиста.
pub fn playlist() -> PlaylistView<'static> {
    PlaylistView {
        query: "",
        // Счётчик и таймкод — данные, а не переводимые строки (INV-9):
        // это числа (счётчик треков, позиция и длительность), их подставляет
        // вызывающий.
        counter: "128 треков · 8:42:19",
        rows: &ROWS,
        empty: false,
        density: Density::Dense,
        footer_time: "1:42 / 4:07",
    }
}

/// Спектр: 48 значений, как в макете.
fn spectrum() -> [f32; 48] {
    let mut values = [0.0_f32; 48];
    for (index, value) in values.iter_mut().enumerate() {
        let a = (index as f32 * 0.55).sin().abs();
        let b = (index as f32 * 0.19 + 1.2).sin().abs();
        *value = (a * 0.55 + b * 0.45).min(1.0) * 0.92;
    }
    values
}

/// Строки плейлиста — из макета.
static ROWS: [PlaylistRow; 7] = [
    PlaylistRow {
        number: 1,
        title: "Private Investigations".to_owned(),
        duration: Some("6:46".to_owned()),
        playing: false,
        selected: false,
    },
    PlaylistRow {
        number: 2,
        title: "Sultans of Swing".to_owned(),
        duration: Some("5:47".to_owned()),
        playing: true,
        selected: true,
    },
    PlaylistRow {
        number: 3,
        title: "Down to the Waterline".to_owned(),
        duration: Some("4:10".to_owned()),
        playing: false,
        selected: false,
    },
    PlaylistRow {
        number: 4,
        title: "Romeo and Juliet".to_owned(),
        duration: Some("6:00".to_owned()),
        playing: false,
        selected: false,
    },
    PlaylistRow {
        number: 5,
        title: "Tunnel of Love".to_owned(),
        duration: Some("8:11".to_owned()),
        playing: false,
        selected: false,
    },
    PlaylistRow {
        number: 6,
        title: "Telegraph Road".to_owned(),
        duration: Some("14:20".to_owned()),
        playing: false,
        selected: false,
    },
    PlaylistRow {
        number: 7,
        title: "Brothers in Arms".to_owned(),
        duration: None,
        playing: false,
        selected: false,
    },
];
```

- [ ] **Шаг 2: объявить модуль**

В `app/src/lib.rs` добавить `pub mod demo;` рядом с остальными модулями.

- [ ] **Шаг 3: подключить виджеты в `app/src/draw.rs`**

В функции `draw_window`, после блока с рамкой, добавить вызов виджета содержимого:

```rust
            let outcome = WindowFrame::new(i18n::t(spec.title_key))
                .with_maximize(spec.kind == WindowKind::Playlist)
                .show(ui, palette);
            apply_outcome(ctx, spec, outcome.action, state);
            draw_content(ui, palette, spec);
            if spec.resizable {
                resize_handles(ui, ctx, spec);
            }
```

И добавить функцию рядом с `apply_outcome`:

```rust
/// Содержимое окна: в M0-5 это фиктивные данные (`crate::demo`).
fn draw_content(ui: &mut egui::Ui, palette: &theme::Palette, spec: WindowSpec) {
    match spec.kind {
        WindowKind::Player => player::draw(ui, palette, &demo::player()),
        WindowKind::Equalizer => eq::draw(ui, palette, &demo::equalizer()),
        WindowKind::Playlist => playlist::draw(ui, palette, &demo::playlist()),
    }
}
```

И в начало файла добавить импорты:

```rust
use gladplayer_ui::widgets::{eq, player, playlist};

use crate::demo;
```

- [ ] **Шаг 4: собрать и запустить**

```bash
cargo build --manifest-path Cargo.toml --workspace
cargo run --manifest-path Cargo.toml -p gladplayer-app
```

Ожидание: три окна со статичным содержимым; проигрыватель — «Sultans of Swing», эквалайзер — пресет «Flat» с полосами, плейлист — семь строк, вторая играющая.

- [ ] **Шаг 5: проверить вручную**

- окно проигрывателя 420×170: название, подзаголовок, бейдж «FLAC 44.1 · 2ch», спектр, seek, таймкоды, транспорт, громкость — всё на своих местах;
- `E` и `L` по-прежнему показывают и прячут окна;
- перетаскивание и ресайз плейлиста работают, содержимое перерисовывается под новую ширину;
- крестик проигрывателя завершает приложение.

- [ ] **Шаг 6: закоммитить**

```bash
git add app/src/demo.rs app/src/lib.rs app/src/draw.rs
git commit -m "feat(app): show static window content with demo data"
```

---

### Task 10: golden-снимки и CI-задача

**Файлы:**
- Modify: `ui/Cargo.toml`
- Create: `ui/tests/snapshots.rs`
- Create: `ui/tests/snapshots/*.png`
- Modify: `.github/workflows/ci.yml`
- Modify: `.gitignore`
- Modify: `docs/08-quality.md`
- Modify: `docs/09-roadmap.md`

**Интерфейсы:**
- Consumes: `gladplayer_ui::widgets::{frame::WindowFrame, player, eq, playlist}`, `gladplayer_ui::theme`, `egui_kittest`.
- Produces: 12 эталонных снимков и CI-задача `snapshots`.

- [ ] **Шаг 1: включить фичи `egui_kittest`**

В `ui/Cargo.toml` добавить раздел `[features]` и оставить `dev-dependencies` без изменений:

```toml
[features]
snapshot = ["egui_kittest/snapshot", "egui_kittest/wgpu"]
```

Цель теста объявляется явно — иначе `cargo test --workspace` без фичи `snapshot`
не собирает `ui/tests/snapshots.rs` (`Harness::snapshot` есть только при
`egui_kittest/wgpu`), и CI-задача `test` на трёх ОС падает с ошибкой компиляции:

```toml
[[test]]
name = "snapshots"
path = "tests/snapshots.rs"
required-features = ["snapshot"]
```

- [ ] **Шаг 2: создать `ui/tests/snapshots.rs`**

Данные для снимков — локальные: крейт `ui` не может зависеть от `app`
(зависимость уже обратная), поэтому фиктивные значения повторяются здесь.

```rust
//! Golden-снимки трёх окон (docs/08-quality.md, §2).
//!
//! Рендер детерминирован: шрифты вендоренные (DejaVu), а не системные —
//! иначе снимок на Windows не совпал бы с тем же снимком на macOS.
//!
//! Тест помечен `#[ignore]`: локально его запускают вручную, в CI — задача
//! `snapshots`. Допуск — 0 пикселей (docs/08-quality.md, §2): эталон снят в том
//! же окружении (`ubuntu-latest`), в котором его сравнивает CI, поэтому
//! растеризация совпадает. На машине разработчика снимок может отличаться —
//! поэтому вне Linux он складывается в отдельный каталог (`snapshot_dir`) и
//! эталон CI не затирает. Точную гарантию геометрии дают тесты координат.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use egui::{FontData, Vec2};
use egui_kittest::{Harness, OsThreshold, SnapshotOptions};
use gladplayer_ui::Density;
use gladplayer_ui::i18n;
use gladplayer_ui::theme::{self, Theme, ThemeMode};
use gladplayer_ui::widgets::eq::EqView;
use gladplayer_ui::widgets::frame::WindowFrame;
use gladplayer_ui::widgets::player::PlayerView;
use gladplayer_ui::widgets::playlist::{PlaylistRow, PlaylistView};

/// Шрифты снимка: вендоренный DejaVu.
fn fonts() -> egui::FontDefinitions {
    let mut definitions = egui::FontDefinitions::default();
    definitions.font_data.insert(
        "dejavu".to_owned(),
        Arc::new(FontData::from_owned(
            include_bytes!("../../design/fonts/DejaVuSans.ttf").to_vec(),
        )),
    );
    definitions.font_data.insert(
        "dejavu-bold".to_owned(),
        Arc::new(FontData::from_owned(
            include_bytes!("../../design/fonts/DejaVuSans-Bold.ttf").to_vec(),
        )),
    );
    definitions.font_data.insert(
        "dejavu-mono".to_owned(),
        Arc::new(FontData::from_owned(
            include_bytes!("../../design/fonts/DejaVuSansMono.ttf").to_vec(),
        )),
    );
    definitions
        .families
        .insert(egui::FontFamily::Proportional, vec!["dejavu".into()]);
    definitions
        .families
        .insert(egui::FontFamily::Monospace, vec!["dejavu-mono".into()]);
    definitions.families.insert(
        egui::FontFamily::Name(theme::BOLD_FAMILY.into()),
        vec!["dejavu-bold".into()],
    );
    definitions
}

/// Данные окна проигрывателя.
fn player_view(playing: bool) -> PlayerView<'static> {
    let mut spectrum = [0.0_f32; 48];
    for (index, value) in spectrum.iter_mut().enumerate() {
        let a = (index as f32 * 0.55).sin().abs();
        let b = (index as f32 * 0.19 + 1.2).sin().abs();
        *value = (a * 0.55 + b * 0.45).min(1.0) * 0.92;
    }
    PlayerView {
        title: "Sultans of Swing",
        subtitle: "Dire Straits — Alchemy Live",
        codec: "FLAC 44.1 · 2ch",
        position: Duration::from_secs(102),
        duration: Duration::from_secs(247),
        playing,
        loading: false,
        volume: 0.68,
        spectrum,
    }
}

/// Данные пустого окна проигрывателя: ничего не открыто.
fn player_view_empty() -> PlayerView<'static> {
    PlayerView {
        title: "",
        subtitle: "",
        codec: "",
        position: Duration::ZERO,
        duration: Duration::ZERO,
        playing: false,
        loading: false,
        volume: 0.68,
        spectrum: [0.0_f32; 48],
    }
}

/// Данные окна эквалайзера.
fn eq_view(enabled: bool) -> EqView<'static> {
    EqView {
        enabled,
        auto: false,
        preset: "Flat",
        preamp: 0.0,
        bands: [-0.05, 0.15, 0.275, 0.2, 0.05, -0.075, 0.075, 0.225, 0.3, 0.125],
    }
}

/// Данные окна плейлиста.
///
/// Строки повторяют эталонный макет (`design/make_mockup.py`, `PLAYLIST_ROWS`):
/// семь видимых строк, у седьмой нет файла. Восьмая строка — за нижней
/// границей списка (восемь строк — это состояние плейлиста из
/// `docs/08-quality.md`, §2), в кадр она не попадает: виджет рисует только
/// видимые строки (INV-10). Тогда снимок сравним с макетом, а не с
/// абстрактным набором.
fn playlist_view(empty: bool) -> PlaylistView<'static> {
    static ROWS: [PlaylistRow; 8] = [
        PlaylistRow {
            number: 1,
            title: "Private Investigations".to_owned(),
            duration: Some("6:46".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 2,
            title: "Sultans of Swing".to_owned(),
            duration: Some("5:47".to_owned()),
            playing: true,
            selected: true,
        },
        PlaylistRow {
            number: 3,
            title: "Down to the Waterline".to_owned(),
            duration: Some("4:10".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 4,
            title: "Romeo and Juliet".to_owned(),
            duration: Some("6:00".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 5,
            title: "Tunnel of Love".to_owned(),
            duration: Some("8:11".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 6,
            title: "Telegraph Road".to_owned(),
            duration: Some("14:20".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 7,
            title: "Brothers in Arms".to_owned(),
            duration: None,
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 8,
            title: "Money for Nothing".to_owned(),
            duration: Some("4:26".to_owned()),
            playing: false,
            selected: false,
        },
    ];
    PlaylistView {
        query: "",
        // Счётчик и таймкод — данные, а не переводимые строки (INV-9):
        // это числа, их подставляет вызывающий.
        counter: "128 треков · 8:42:19",
        rows: if empty { &[] } else { &ROWS },
        empty,
        density: Density::Dense,
        footer_time: "1:42 / 4:07",
    }
}

/// Каталог снимков.
///
/// Эталон CI лежит в `ui/tests/snapshots/` и снят на `ubuntu-latest` — в том же
/// окружении, где CI его сравнивает. На других ОС снимки кладутся в
/// подкаталог `local`, чтобы локальный прогон не затирал эталон.
fn snapshot_dir() -> PathBuf {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    if cfg!(target_os = "linux") {
        base
    } else {
        base.join("local")
    }
}

/// Снимок одного окна.
fn snapshot<F>(name: &str, dark: bool, size: Vec2, draw: F)
where
    F: Fn(&egui::Ui, &theme::Palette),
{
    let mut harness = Harness::builder()
        .with_size(size)
        .with_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        })
        // Без `.wgpu()` харнесс остаётся на `LazyRenderer`, и `render()`
        // возвращает «No default renderer available» — снимок не получится.
        .wgpu()
        .build_ui(|ui| {
            let ctx = ui.ctx();
            ctx.set_fonts(fonts());
            let theme = Theme::resolve(
                if dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                dark,
            );
            theme::apply(ctx, &theme);
            draw(ui, theme.palette);
        });
    harness.run();
    harness.snapshot_options(
        name,
        &SnapshotOptions::new()
            // Цветовой допуск на пиксель — по умолчанию egui_kittest (0.6):
            // сглаживание шрифта между бэкендами может отличаться.
            .threshold(0.6_f32)
            // Допуск по числу пикселей — ноль: полное совпадение
            // (docs/08-quality.md, §2). Значение задано явно, чтобы расхождение
            // с эталоном нельзя было спрятать за молчаливым дефолтом.
            .failed_pixel_count_threshold(OsThreshold::new(0))
            .output_path(snapshot_dir()),
    );
}

#[test]
#[ignore = "требует wgpu-рендерера; запускается в CI-задаче snapshots"]
fn windows_match_golden_snapshots() {
    for dark in [true, false] {
        let suffix = if dark { "dark" } else { "light" };

        snapshot(
            &format!("player_empty_{suffix}"),
            dark,
            Vec2::new(420.0, 170.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.player.title")).show(ui, palette);
                gladplayer_ui::widgets::player::draw(ui, palette, &player_view_empty());
            },
        );
        snapshot(
            &format!("player_playing_{suffix}"),
            dark,
            Vec2::new(420.0, 170.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.player.title")).show(ui, palette);
                gladplayer_ui::widgets::player::draw(ui, palette, &player_view(true));
            },
        );
        snapshot(
            &format!("eq_on_{suffix}"),
            dark,
            Vec2::new(420.0, 190.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.eq.title")).show(ui, palette);
                gladplayer_ui::widgets::eq::draw(ui, palette, &eq_view(true));
            },
        );
        snapshot(
            &format!("eq_off_{suffix}"),
            dark,
            Vec2::new(420.0, 190.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.eq.title")).show(ui, palette);
                gladplayer_ui::widgets::eq::draw(ui, palette, &eq_view(false));
            },
        );
        snapshot(
            &format!("playlist_rows_{suffix}"),
            dark,
            Vec2::new(420.0, 292.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.playlist.title"))
                    .with_maximize(true)
                    .show(ui, palette);
                gladplayer_ui::widgets::playlist::draw(ui, palette, &playlist_view(false));
            },
        );
        snapshot(
            &format!("playlist_empty_{suffix}"),
            dark,
            Vec2::new(420.0, 292.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.playlist.title"))
                    .with_maximize(true)
                    .show(ui, palette);
                gladplayer_ui::widgets::playlist::draw(ui, palette, &playlist_view(true));
            },
        );
    }
}
```

- [ ] **Шаг 3: запустить тест — он должен упасть**

Эталонов ещё нет, поэтому тест обязан падать на их отсутствии, а не молча проходить:

```powershell
cargo test --manifest-path Cargo.toml -p gladplayer-ui --features snapshot --test snapshots -- --ignored
```

Ожидание: падение с ошибкой открытия эталона (`OpenSnapshot`). Значит, тест собран,
фича `snapshot` подключилась и сравнение действительно работает.

- [ ] **Шаг 4: создать эталонные снимки**

Эталоны снимаются **в том же окружении, где их сравнивает CI**. CI-задача `snapshots`
работает на `ubuntu-latest`, поэтому эталонные PNG снимаются там же: растеризация
Direct3D (Windows) и Vulkan (Linux) расходится по краям текста, и при допуске
0 пикселей (`docs/08-quality.md`, §2) сравнение было бы красным всегда.

Порядок:

1. Добавить в `.github/workflows/ci.yml` задачу `snapshots-bless` (шаг 6): она гоняет
   тот же тест с `UPDATE_SNAPSHOTS=1` и выкладывает PNG артефактом.
2. Запустить workflow вручную (`workflow_dispatch`) на ветке задачи.
3. Скачать артефакт `snapshots-linux` и положить PNG в `ui/tests/snapshots/`.

Локальный запуск эталон **не** даёт:

```powershell
$env:UPDATE_SNAPSHOTS = '1'
cargo test --manifest-path Cargo.toml -p gladplayer-ui --features snapshot --test snapshots -- --ignored
```

На Windows снимки складываются в `ui/tests/snapshots/local/` (каталог выбирает
`snapshot_dir()`), эталон CI в `ui/tests/snapshots/` не затрагивается. В
`.gitignore` добавить строку `/ui/tests/snapshots/local/`; коммитить нужно только
файлы `ui/tests/snapshots/*.png` — ровно двенадцать.

Проверка: `Get-ChildItem ui/tests/snapshots -Filter *.png` — двенадцать файлов, имена `player_empty_dark`, `player_playing_dark`, `player_empty_light`, `player_playing_light`, `eq_on_dark`, `eq_off_dark`, `eq_on_light`, `eq_off_light`, `playlist_rows_dark`, `playlist_empty_dark`, `playlist_rows_light`, `playlist_empty_light`.

- [ ] **Шаг 5: убедиться, что снимки падают при изменении макета**

Изменить на пару пикселей `TRACK_TITLE_Y` в `ui/src/widgets/player.rs`, запустить тест без `UPDATE_SNAPSHOTS`, убедиться, что он падает и рядом появляется `player_empty_dark.new.png`; затем вернуть значение обратно.

- [ ] **Шаг 6: добавить CI-задачи `snapshots` и `snapshots-bless`**

В `.github/workflows/ci.yml` добавить:

```yaml
  snapshots:
    name: snapshots
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - name: system dependencies
        run: |
          sudo apt-get update
          sudo apt-get install -y libasound2-dev libxkbcommon-dev libwayland-dev libx11-dev mesa-vulkan-drivers
      - name: golden snapshots
        run: cargo test -p gladplayer-ui --features snapshot --test snapshots -- --ignored

  snapshots-bless:
    name: snapshots (переснять эталоны)
    if: github.event_name == 'workflow_dispatch'
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - name: system dependencies
        run: |
          sudo apt-get update
          sudo apt-get install -y libasound2-dev libxkbcommon-dev libwayland-dev libx11-dev mesa-vulkan-drivers
      - name: re-render the references
        env:
          UPDATE_SNAPSHOTS: '1'
        run: cargo test -p gladplayer-ui --features snapshot --test snapshots -- --ignored
      - name: upload the references
        uses: actions/upload-artifact@v4
        with:
          name: snapshots-linux
          path: ui/tests/snapshots/*.png
```

Задача `snapshots` сравнивает с эталоном и падает, если макет разошёлся. Задача
`snapshots-bless` эталон переснимает и отдаёт артефактом — вручную, по запросу
(`workflow_dispatch`), чтобы она не мешала обычному прогону.

Если после обновления образа runner-а эталон перестал совпадать (сменилась версия
mesa/Vulkan) — переснять эталон через `snapshots-bless` и закоммитить новые PNG.

- [ ] **Шаг 7: закрыть веху в `docs/09-roadmap.md`**

Заменить блок M0-5 на:

```markdown
**M0-5 — статичный макет.** Все элементы из `02-ui-spec.md` отрисованы с фиктивными данными
(без логики).
AC: golden-снимки зафиксированы (12 шт., CI `ubuntu-latest`); геометрия сверяется с `design/mockup_*.png` тестами координат `ui/tests/{player,eq,playlist}_geometry.rs` (±1 px).
Статус: закрыто (`feat/m0-5-snapshots`); содержимое окон — в `ui/src/widgets/`,
фиктивные данные — в `app/src/demo.rs`, геометрия проверяется тестами координат.
```

- [ ] **Шаг 8: уточнить допуск в `docs/08-quality.md`, §2**

В §2 «Golden-рендер» заменить строку про допуск:

Было:

```markdown
- Допуск сравнения: 0 пикселей (полное совпадение). Шрифты в CI фиксированы (vendored DejaVu),
```

Стало:

```markdown
- Допуск: 0 отличающихся пикселей; цветовой порог — по умолчанию egui_kittest (0.6). Шрифты в CI фиксированы (vendored DejaVu),
```

Остальной текст пункта не меняется.

- [ ] **Шаг 9: запустить полный набор проверок**

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p xtask -- lint-tokens
cargo deny check
```

Ожидание: всё зелёное.

- [ ] **Шаг 10: закоммитить**

```bash
git add ui/Cargo.toml ui/tests/snapshots.rs ui/tests/snapshots .github/workflows/ci.yml docs/08-quality.md docs/09-roadmap.md .gitignore
git commit -m "test(ui): add golden snapshots and CI job"
```

---

## Самопроверка плана

**Покрытие спецификации:**

| Требование спецификации | Задача |
|---|---|
| ADR-0011 + шкала типографики (§4) | 1, 2 |
| Моно-шаги `monoCaption` 11, `monoFootnote` 12 | 2 |
| Полужирное семейство `system-bold` | 2 |
| Трекинг `captionUpper` 0.6 | 2 |
| Размеры иконок 12/16 | 2, 3, 4 |
| Вендоренный DejaVu и перегенерация макетов (§9, §10.5) | 3 |
| Таблицы `docs/02-ui-spec.md` под новую шкалу | 3 |
| Векторные иконки (§5.1) | 4 |
| Слайдеры seek, громкость, полосы EQ (§5.1) | 5 |
| Окно проигрывателя P-1…P-15 | 6 |
| Окно эквалайзера E-1…E-12 | 7 |
| Окно плейлиста L-1…L-10 и строки | 8 |
| Локализация ru/en (§5.3) | 6, 7, 8 |
| Фиктивные данные и стыковка с `app` (§5.4) | 9 |
| Тесты геометрии ±1 px (§9) | 6, 7, 8 |
| 12 golden-снимков и CI-задача (§9) | 10 |

**Проверка на заглушки:** в плане нет «TBD», «TODO» и «по аналогии с задачей N» — каждый
шаг содержит конкретный код, конкретную команду и ожидаемый результат.

**Проверка согласованности имён:** `mono_caption` / `mono_footnote` / `BOLD_FAMILY` /
`bold_family` вводятся задачей 2 и используются в задачах 5–8; `to_color32_alpha`
вводится задачей 5 и используется в задачах 6, 7; `body_font` / `bold_font` /
`mono_font` / `TITLE_BAR_H` вводятся задачей 6 и используются в задачах 6–8;
`SPECTRUM_BARS` вводится задачей 6; `draw_tracked` / `text::draw_tracked` вводятся
задачей 6 (модуль `ui/src/widgets/text.rs`) и используются в задачах 6–8;
`slider::band_fill` вводится задачей 5 и проверяется её тестом; `Slider` / `Band` /
`draw` / `draw_band` вводятся задачей 5 и используются в задачах 6–7; `Icon` / `draw`
вводятся задачей 4 и используются в задачах 6, 8; `PlayerView` / `EqView` /
`PlaylistView` / `PlaylistRow` вводятся задачами 6–8 и используются задачей 9;
`demo::player` / `demo::equalizer` / `demo::playlist` вводятся задачей 9 и
используются задачей 10.

**Известные отклонения от документации, оформленные в задачах:**

1. Допуск golden-снимков — 0 пикселей, как и требует `docs/08-quality.md`, §2.
   Чтобы это было возможно, эталон снимается в том же окружении, где его
   сравнивает CI (`ubuntu-latest`), а на других ОС снимки кладутся в отдельный
   каталог `local/`. Точная гарантия геометрии всё равно даётся тестами координат.
2. Полужирное начертание реализовано отдельным семейством шрифтов, потому что
   `egui::Label` не умеет выбирать семейство — текст рисуется через `Painter::text`,
   а обрезка считается вручную (`ui/src/widgets/text.rs`).
3. Шрифты DejaVu попадают в репозиторий — ~1,8 МБ бинарных файлов.


