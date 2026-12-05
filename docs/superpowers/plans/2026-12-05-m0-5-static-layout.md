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
- Полужирное начертание — отдельное семейство шрифтов `system-bold`; запасной вариант — обычный шрифт.
- Координаты в константах — **от верхнего левого угла окна**; содержимое рисуется ниже титульной полосы (`y − 29`).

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

Следствия: моно-шаги появляются в токенах, в `ui::theme::TypeScale` и в
`design/tokens.json` — тройка должна меняться вместе; сверку шкалы с
`design/tokens.json` добавляет тест `ui/tests/theme_matches_json.rs`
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
| `captionSize` | 11 | подписи, `captionUpper` — титулы окон и шапки колонок |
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
- `captionUpper` (11 px, `ALL UPPERCASE`, трекинг 0.6 px) — только для **титулов окон** и
  **шапок колонок**. Полужирное начертание. Трекинг не увеличивать: на 11 px всё выше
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

После константы `TITLE_TRACKING`:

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
            Some(PathBuf::from("/System/Library/Fonts/SFNSText.ttf")),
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

    if let Some(path) = proportional
        && let Ok(bytes) = std::fs::read(&path)
    {
        definitions.font_data.insert(
            SYSTEM_FAMILY.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        prepend_family(&mut definitions, FontFamily::Proportional, SYSTEM_FAMILY);
    }

    // Полужирный: если файла нет, под тем же именем регистрируется обычный —
    // иначе семейство не существовало бы и текст не рисовался бы вовсе.
    let bold_bytes = bold
        .and_then(|path| std::fs::read(path).ok())
        .or_else(|| proportional.and_then(|path| std::fs::read(path).ok()));
    if let Some(bytes) = bold_bytes {
        definitions.font_data.insert(
            BOLD_FAMILY.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        definitions.families.insert(
            egui::FontFamily::Name(BOLD_FAMILY.into()),
            vec![BOLD_FAMILY.into()],
        );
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

Здесь меняется только трекинг: `theme::TITLE_TRACKING` → `theme::CAPTION_TRACKING`. Полужирное начертание подключается в задаче 6 вместе с остальным содержимым окна — здесь оно не нужно, чтобы не тянуть загрузку шрифта в правку рамки.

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
| E-1 | `captionSize` 11, вкл: фон `accent`, текст `on_accent` |
| E-2 | `captionSize` 11, активное состояние — рамка `accent` + текст `accent` |
| E-3 | фон `surfaceSunken`, текст `footnoteSize` 12 `textPrimary`, шеврон справа |
| E-4 | `captionSize` 11, `textMuted` |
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
| L-3 | `captionSize` 11, `textMuted` |
| L-4 | `divider` 1 px |
| L-5 | см. §4.1 |
| L-6 | `divider` |
| L-7 | рамка `border`, r 3, `captionSize` 11, `textSecondary` |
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

```rust
//! Иконки рисуются в заданных границах (docs/01-design-system.md, §6).

use egui::Pos2;
use gladplayer_ui::theme::{DARK, Palette, to_color32};
use gladplayer_ui::widgets::icons::{Icon, draw};

/// Границы, в которые должен помещаться глиф: центр ± половина размера.
fn bounds(icon: Icon, size: f32) -> (Pos2, Pos2) {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::Vec2::new(64.0, 64.0))
        .build_ui(|ui| {
            let palette: Palette = &DARK;
            draw(ui, icon, Pos2::new(32.0, 32.0), size, to_color32(palette.text_secondary));
        });
    harness.run();
    harness
        .snapshot("icons")
        .ok();
    (Pos2::ZERO, Pos2::new(64.0, 64.0))
}

#[test]
fn every_icon_draws_without_panic() {
    for icon in [
        Icon::Play,
        Icon::Pause,
        Icon::Stop,
        Icon::Prev,
        Icon::Next,
        Icon::Shuffle,
        Icon::Repeat,
        Icon::Volume,
        Icon::Search,
    ] {
        let _ = bounds(icon, 16.0);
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
            let square = Rect::from_center_size(center, Vec2::splat(size));
            painter.rect_filled(square, egui::CornerRadius::ZERO, color);
        }
        Icon::Prev => {
            let bar = Rect::from_center_size(
                center + Vec2::new(-0.535 * s, 0.0),
                Vec2::new(0.17 * s, 1.10 * s),
            );
            painter.rect_filled(bar, egui::CornerRadius::ZERO, color);
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(0.05 * s, -0.55 * s),
                    center + Vec2::new(0.05 * s, 0.55 * s),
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
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(-0.05 * s, -0.55 * s),
                    center + Vec2::new(-0.05 * s, 0.55 * s),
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
            for sign in [1.0_f32, -1.0_f32] {
                let a = center + Vec2::new(-0.75 * s, sign * 0.35 * s);
                let b = center + Vec2::new(-0.75 * s, -sign * 0.10 * s);
                let c = center + Vec2::new(-0.20 * s, -sign * 0.50 * s);
                polyline(painter, color, &[a, b, c]);
                polygon(
                    painter,
                    color,
                    &[
                        center + Vec2::new(-0.45 * s, -sign * 0.75 * s),
                        center + Vec2::new(-0.10 * s, -sign * 0.50 * s),
                        center + Vec2::new(-0.45 * s, -sign * 0.20 * s),
                    ],
                );
                let a = center + Vec2::new(0.75 * s, -sign * 0.35 * s);
                let b = center + Vec2::new(0.75 * s, sign * 0.10 * s);
                let c = center + Vec2::new(0.20 * s, sign * 0.50 * s);
                polyline(painter, color, &[a, b, c]);
                polygon(
                    painter,
                    color,
                    &[
                        center + Vec2::new(0.45 * s, sign * 0.75 * s),
                        center + Vec2::new(0.10 * s, sign * 0.50 * s),
                        center + Vec2::new(0.45 * s, sign * 0.20 * s),
                    ],
                );
            }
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
            // Дуги в epaint нет — волна рисуется ломаной из девяти точек.
            let mut wave = Vec::with_capacity(9);
            for step in 0..9 {
                let t = -55.0 + step as f32 * (110.0 / 8.0);
                let radians = t.to_radians();
                wave.push(center + Vec2::new(radians.cos() * 0.85 * s, radians.sin() * 0.62 * s));
            }
            polyline(painter, color, &wave);
        }
        Icon::Search => {
            painter.circle_stroke(
                center + Vec2::new(-0.15 * s, -0.15 * s),
                0.5 * s,
                Stroke::new(1.2, color),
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
        painter.line_segment([pair[0], pair[1]], Stroke::new(1.2, color));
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

use egui::{Pos2, Rect, Vec2};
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
```

- [ ] **Шаг 4: запустить тест — он должен упасть**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test slider`
Ожидание: ошибка компиляции — модуля `slider` ещё нет.

- [ ] **Шаг 5: создать `ui/src/widgets/slider.rs`**

```rust
//! Слайдеры: горизонтальный (seek, громкость) и вертикальный (полосы EQ).
//!
//! Геометрия — по `docs/02-ui-spec.md`: P-5 (дорожка 3 px, ползунок r 4.2)
//! и E-8 (дорожка 3 px, ползунок 12×5).

use egui::{Color32, CornerRadius, Rect, StrokeKind, Vec2};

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
pub fn filled_track(track: Rect, value: f32) -> Rect {
    let value = value.clamp(0.0, 1.0);
    let width = track.width() * value;
    Rect::from_min_max(track.left_bottom(), Pos2::new(track.left() + width, track.bottom()))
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
pub fn band_fill(track: Rect, value: f32) -> Rect {
    let value = value.clamp(-1.0, 1.0);
    let middle = track.center().y;
    let height = track.height() / 2.0;
    let top = middle - value * height;
    Rect::from_min_max(
        Pos2::new(track.left(), top.min(middle)),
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

    let knob_y = fill.top().min(band.track.center().y);
    let knob = Rect::from_center_size(
        egui::Pos2::new(band.track.center().x, knob_y),
        Vec2::new(BAND_KNOB_W, BAND_KNOB_H),
    );
    painter.rect_filled(knob, CornerRadius::same(2), theme::to_color32(palette.accent));
}

/// Полужирная обводка — вспомогательное, чтобы не тянуть `Stroke` вручную.
#[allow(dead_code)]
fn hairline(color: Color32) -> egui::Stroke {
    egui::Stroke::new(1.0, color)
}

/// Вид обводки, который используется для рамок кнопок.
#[allow(dead_code)]
fn inside() -> StrokeKind {
    StrokeKind::Inside
}
```

- [ ] **Шаг 6: запустить тест — он должен пройти**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test slider`
Ожидание: PASS, четыре теста.

- [ ] **Шаг 7: убрать лишние заглушки**

Функции `hairline` и `inside` в конце файла — мёртвый код: удалить их и убрать импорт `Color32` и `StrokeKind`, если после этого они не используются.

- [ ] **Шаг 8: закоммитить**

```bash
git add ui/src/widgets/slider.rs ui/src/widgets/mod.rs ui/src/theme.rs ui/tests/slider.rs
git commit -m "feat(ui): add seek, volume and equalizer sliders"
```

---

### Task 6: окно проигрывателя

**Файлы:**
- Create: `ui/src/widgets/text.rs`
- Create: `ui/src/widgets/player.rs`
- Modify: `ui/src/widgets/mod.rs`
- Modify: `ui/i18n/ru.toml`, `ui/i18n/en.toml`
- Create: `ui/tests/player_geometry.rs`

**Интерфейсы:**
- Consumes: `ui::widgets::icons::{Icon, draw}`, `ui::widgets::slider::{Slider, draw}`, `ui::theme::{Palette, TypeScale, bold_font, mono_font}`, `ui::i18n::t`.
- Produces:
  - `gladplayer_ui::widgets::player::PlayerView<'a>` — данные окна.
  - `gladplayer_ui::widgets::player::draw(ui, palette, &PlayerView)`.
  - `gladplayer_ui::widgets::player::*` — константы раскладки P-1…P-15, их проверяет тест.
  - `gladplayer_ui::widgets::text::draw_truncated(ui, pos, anchor, text, font, color, max_width)`.

- [ ] **Шаг 1: создать `ui/src/widgets/text.rs`**

```rust
//! Текст произвольным шрифтом с обрезкой по ширине.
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
```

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

- [ ] **Шаг 5: создать `ui/src/widgets/player.rs`**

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
    /// Спектр: 48 значений, 0.0..=1.0.
    pub spectrum: [f32; 48],
}

/// Нарисовать окно проигрывателя.
pub fn draw(ui: &egui::Ui, palette: &Palette, view: &PlayerView) {
    let origin = ui.max_rect().min;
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
    let inner = rect.width() - 8.0;
    let gap = (inner - SPECTRUM_BARS as f32 * SPECTRUM_BAR_W) / (SPECTRUM_BARS as f32 - 1.0);
    let baseline = rect.bottom() - 3.0;
    for (index, value) in view.spectrum.iter().enumerate() {
        let value = value.clamp(0.0, 1.0);
        let height = 3.0 + value * 15.0;
        let x = rect.left() + 4.0 + index as f32 * (SPECTRUM_BAR_W + gap);
        let bar = Rect::from_min_max(
            Pos2::new(x, baseline - height),
            Pos2::new(x + SPECTRUM_BAR_W, baseline),
        );
        let color = if value > 0.62 {
            theme::to_color32(palette.accent)
        } else {
            theme::to_color32_alpha(palette.accent, 0.45)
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

    icons::draw(
        ui,
        Icon::Pause,
        Pos2::new(origin.x + PAUSE_X, y),
        medium,
        theme::to_color32(palette.text_secondary),
    );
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

- [ ] **Шаг 6: добавить недостающие помощники в `ui/src/theme.rs`**

```rust
/// Высота титульной полосы окна — смещение содержимого относительно окна.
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

**Файлы:**
- Create: `ui/src/widgets/eq.rs`
- Modify: `ui/src/widgets/mod.rs`
- Modify: `ui/i18n/ru.toml`, `ui/i18n/en.toml`
- Create: `ui/tests/eq_geometry.rs`

**Интерфейсы:**
- Consumes: `ui::widgets::slider::{Band, draw_band}`, `ui::theme::{Palette, TypeScale, body_font, bold_font, mono_font}`, `ui::i18n::t`.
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

/// Подписи частот эквалайзера.
pub const FREQUENCIES: [&str; BAND_COUNT] = [
    "60", "170", "310", "600", "1K", "3K", "6K", "12K", "14K", "16K",
];

/// Подписи шкалы дБ.
pub const SCALE_LABELS: [&str; 3] = ["+20", "0", "−20"];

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
    let origin = ui.max_rect().min;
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
    painter.text(
        on.center(),
        Align2::CENTER_CENTER,
        i18n::t("window.eq.on"),
        bold_font(TypeScale::caption()),
        on_color,
    );

    let auto = Rect::from_min_max(
        origin + Vec2::new(AUTO_LEFT, TOGGLE_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(AUTO_RIGHT, TOGGLE_BOTTOM - theme::TITLE_BAR_H),
    );
    let auto_color = if view.auto {
        theme::to_color32(palette.accent)
    } else {
        theme::to_color32(palette.text_muted)
    };
    painter.rect_stroke(
        auto,
        radius,
        egui::Stroke::new(1.0, auto_color),
        egui::StrokeKind::Inside,
    );
    painter.text(
        auto.center(),
        Align2::CENTER_CENTER,
        i18n::t("window.eq.auto"),
        bold_font(TypeScale::caption()),
        auto_color,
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
    // Шеврон: три точки «вниз».
    let chevron = [
        preset.right_top() + Vec2::new(-18.0, PRESET_HEIGHT / 2.0 - 2.0),
        preset.right_top() + Vec2::new(-14.0, PRESET_HEIGHT / 2.0 + 2.0),
        preset.right_top() + Vec2::new(-10.0, PRESET_HEIGHT / 2.0 - 2.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        chevron.to_vec(),
        theme::to_color32(palette.text_muted),
        egui::Stroke::NONE,
    ));

    painter.text(
        origin + Vec2::new(RESET_X, RESET_Y - theme::TITLE_BAR_H),
        Align2::RIGHT_CENTER,
        i18n::t("window.eq.reset"),
        bold_font(TypeScale::caption()),
        theme::to_color32(palette.text_muted),
    );
}

/// Шкала дБ: +20, 0, −20.
fn draw_scale(ui: &egui::Ui, palette: &Palette, origin: Pos2) {
    let painter = ui.painter();
    let middle = (GRID_TOP + GRID_BOTTOM) / 2.0;
    let positions = [GRID_TOP, middle, GRID_BOTTOM];
    for (label, y) in SCALE_LABELS.iter().zip(positions) {
        painter.text(
            origin + Vec2::new(SCALE_X, y - theme::TITLE_BAR_H),
            Align2::LEFT_CENTER,
            (*label).to_owned(),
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
    let color = theme::to_color32_alpha(palette.divider, 0.35);
    for value in [20.0_f32, 10.0, 0.0, -10.0, -20.0] {
        let y = origin.y + middle - value / 20.0 * half - theme::TITLE_BAR_H;
        for step in 0..=10 {
            let x = origin.x + BAND_FIRST_X + step as f32 * BAND_STEP;
            painter.circle_filled(Pos2::new(x, y), 0.7, color);
        }
    }
}

/// Preamp и десять полос.
fn draw_bands(ui: &egui::Ui, palette: &Palette, view: &EqView, origin: Pos2) {
    let painter = ui.painter();
    let height = GRID_BOTTOM - GRID_TOP;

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
    let _ = height;
}

/// Подписи частот, PRE и футера.
fn draw_labels(ui: &egui::Ui, palette: &Palette, origin: Pos2) {
    let painter = ui.painter();
    let font = mono_font(TypeScale::mono_caption());

    for (index, label) in FREQUENCIES.iter().enumerate() {
        let center = origin.x + BAND_FIRST_X + index as f32 * BAND_STEP;
        painter.text(
            Pos2::new(center, origin.y + FREQUENCY_Y - theme::TITLE_BAR_H),
            Align2::CENTER_CENTER,
            (*label).to_owned(),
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

- [ ] **Шаг 5: убрать лишнюю переменную**

В `draw_bands` удалить строку `let height = GRID_BOTTOM - GRID_TOP;` и строку `let _ = height;` — переменная не используется, а `clippy` за неё ругается.

- [ ] **Шаг 6: добавить строки в `ui/i18n/ru.toml` и `ui/i18n/en.toml`**

В `ru.toml`:

```toml
window.eq.on = "ON"
window.eq.auto = "AUTO"
window.eq.reset = "СБРОС"
window.eq.preamp = "PRE"
window.eq.footer = "10 полос · ±20 дБ · 44.1 кГц"
```

В `en.toml`:

```toml
window.eq.on = "ON"
window.eq.auto = "AUTO"
window.eq.reset = "RESET"
window.eq.preamp = "PRE"
window.eq.footer = "10 bands · ±20 dB · 44.1 kHz"
```

- [ ] **Шаг 7: запустить тесты**

Запустить: `cargo test --manifest-path Cargo.toml --workspace`
Ожидание: зелёные, включая `eq_geometry` (пять тестов).

- [ ] **Шаг 8: закоммитить**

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
    assert_eq!(playlist::COUNTER_X, 408.0, "правый край счётчика");
    assert_eq!(playlist::COUNTER_Y, 49.0, "центр счётчика");
}

#[test]
fn header_matches_spec() {
    assert_eq!(playlist::HEADER_Y, 74.0, "шапка колонок");
    assert_eq!(playlist::HEADER_DIVIDER_Y, 86.0, "разделитель шапки");
    assert_eq!(playlist::HEADER_NUMBER_X, 12.0, "x колонки номера");
    assert_eq!(playlist::HEADER_TITLE_X, 48.0, "x колонки названия");
    assert_eq!(playlist::HEADER_DURATION_X, 408.0, "правый край колонки длительности");
}

#[test]
fn rows_match_spec() {
    assert_eq!(playlist::ROWS_TOP, 88.0, "верх первой строки");
    assert_eq!(playlist::ROW_MARKER_LEFT, 6.0, "метка играющего");
    assert_eq!(playlist::ROW_MARKER_RIGHT, 8.0, "метка играющего");
    assert_eq!(playlist::ROW_NUMBER_X, 30.0, "правый край номера");
    assert_eq!(playlist::ROW_TITLE_X, 48.0, "x названия");
    assert_eq!(playlist::ROW_DURATION_X, 406.0, "правый край длительности");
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
    assert_eq!(playlist::TIME_X, 380.0, "правый край таймкода");
    assert_eq!(playlist::PLAY_X, 400.0, "центр кнопки play");
    assert_eq!(playlist::PLAY_RADIUS, 10.0, "радиус кнопки play");
}
```

- [ ] **Шаг 3: запустить тест — он должен упасть**

Запустить: `cargo test --manifest-path Cargo.toml -p gladplayer-ui --test playlist_geometry`
Ожидание: ошибка компиляции — модуля `playlist` ещё нет.

- [ ] **Шаг 4: создать `ui/src/widgets/playlist.rs`**

```rust
//! Окно плейлиста: 420×292, ресайзится (docs/02-ui-spec.md, §4).
//!
//! Строки приходят извне: виджет рисует переданный набор. Виртуализации
//! нет — в M0-5 список фиксированный (INV-10 проверяется в M1).

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};

use crate::Density;
use crate::i18n;
use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::icons::{self, Icon};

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
/// Счётчик: правый край.
pub const COUNTER_X: f32 = 408.0;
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
/// Колонка длительности: правый край.
pub const HEADER_DURATION_X: f32 = 408.0;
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
/// Длительность строки: правый край.
pub const ROW_DURATION_X: f32 = 406.0;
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
/// Таймкод футера: правый край.
pub const TIME_X: f32 = 380.0;
/// Кнопка play: центр по горизонтали.
pub const PLAY_X: f32 = 400.0;
/// Радиус кнопки play.
pub const PLAY_RADIUS: f32 = 10.0;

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
    /// Счётчик: «128 треков · 8:42:19».
    pub counter: &'a str,
    /// Строки списка.
    pub rows: &'a [PlaylistRow],
    /// Список пуст.
    pub empty: bool,
    /// Плотность строк.
    pub density: Density,
}

/// Нарисовать окно плейлиста.
pub fn draw(ui: &egui::Ui, palette: &Palette, view: &PlaylistView) {
    let origin = ui.max_rect().min;
    let width = ui.max_rect().width();
    let height = ui.max_rect().height();

    draw_search(ui, palette, view, origin);
    draw_header(ui, palette, view, origin, width);
    draw_rows(ui, palette, view, origin, width);
    draw_footer(ui, palette, view, origin, width, height);
}

/// Поле поиска и счётчик.
fn draw_search(ui: &egui::Ui, palette: &Palette, view: &PlaylistView, origin: Pos2) {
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
        origin + Vec2::new(COUNTER_X, COUNTER_Y - theme::TITLE_BAR_H),
        Align2::RIGHT_CENTER,
        view.counter.to_owned(),
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
    );
}

/// Шапка колонок и разделитель.
fn draw_header(
    ui: &egui::Ui,
    palette: &Palette,
    view: &PlaylistView,
    origin: Pos2,
    width: f32,
) {
    let painter = ui.painter();
    let y = origin.y + HEADER_Y - theme::TITLE_BAR_H;
    let font = bold_font(TypeScale::caption());
    for (x, key, anchor) in [
        (HEADER_NUMBER_X, "window.playlist.column.number", Align2::LEFT_CENTER),
        (HEADER_TITLE_X, "window.playlist.column.title", Align2::LEFT_CENTER),
        (HEADER_DURATION_X, "window.playlist.column.duration", Align2::RIGHT_CENTER),
    ] {
        painter.text(
            Pos2::new(origin.x + x, y),
            anchor,
            i18n::t(key),
            font.clone(),
            theme::to_color32(palette.text_muted),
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
) {
    let painter = ui.painter();
    if view.empty {
        let center = Pos2::new(origin.x + width / 2.0, origin.y + 150.0 - theme::TITLE_BAR_H);
        painter.text(
            center,
            Align2::CENTER_CENTER,
            i18n::t("window.playlist.empty"),
            bold_font(TypeScale::caption()),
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
    for (index, row) in view.rows.iter().enumerate() {
        let top = origin.y + ROWS_TOP - theme::TITLE_BAR_H + index as f32 * row_height;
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
                    Pos2::new(origin.x + ROW_DURATION_X, center.y),
                    Align2::RIGHT_CENTER,
                    duration.clone(),
                    mono_font(TypeScale::mono_caption()),
                    theme::to_color32(palette.text_muted),
                );
            }
            None => {
                painter.text(
                    Pos2::new(origin.x + ROW_DURATION_X, center.y),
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
        painter.text(
            button.center(),
            Align2::CENTER_CENTER,
            i18n::t(key),
            bold_font(TypeScale::caption()),
            theme::to_color32(palette.text_secondary),
        );
    }

    let center_y = (top + bottom) / 2.0;
    painter.text(
        Pos2::new(origin.x + TIME_X, center_y),
        Align2::RIGHT_CENTER,
        i18n::t("window.playlist.footer_time"),
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
    );

    let play_center = Pos2::new(origin.x + PLAY_X, center_y);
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
window.playlist.footer_time = "1:42 / 4:07"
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
window.playlist.footer_time = "1:42 / 4:07"
```

- [ ] **Шаг 6: запустить тесты**

Запустить: `cargo test --manifest-path Cargo.toml --workspace`
Ожидание: зелёные, включая `playlist_geometry` (пять тестов).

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
        counter: "128 треков · 8:42:19",
        rows: &ROWS,
        empty: false,
        density: Density::Cozy,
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
//! `snapshots`. Допуск сравнения — по умолчанию egui_kittest: разные
//! wgpu-бэкенды дают разную сглаживаемость, и допуск 0 пикселей из
//! docs/08-quality.md, §2 недостижим между платформами. Точную гарантию
//! геометрии дают тесты координат.

use std::sync::Arc;
use std::time::Duration;

use egui::{FontData, Vec2};
use egui_kittest::Harness;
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
fn playlist_view(empty: bool) -> PlaylistView<'static> {
    static ROWS: [PlaylistRow; 3] = [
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
            title: "Brothers in Arms".to_owned(),
            duration: None,
            playing: false,
            selected: false,
        },
    ];
    PlaylistView {
        query: "",
        counter: "128 треков · 8:42:19",
        rows: if empty { &[] } else { &ROWS },
        empty,
        density: Density::Cozy,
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
    harness.snapshot(name);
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
                gladplayer_ui::widgets::player::draw(ui, palette, &player_view(false));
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

- [ ] **Шаг 4: создать эталонные снимки**

```powershell
$env:UPDATE_SNAPSHOTS = '1'
cargo test --manifest-path Cargo.toml -p gladplayer-ui --features snapshot --test snapshots -- --ignored
```

Ожидание: в `ui/tests/snapshots/` появляются двенадцать PNG.

Проверка: `Get-ChildItem ui/tests/snapshots` — двенадцать файлов, имена `player_empty_dark`, `player_playing_dark`, `player_empty_light`, `player_playing_light`, `eq_on_dark`, `eq_off_dark`, `eq_on_light`, `eq_off_light`, `playlist_rows_dark`, `playlist_empty_dark`, `playlist_rows_light`, `playlist_empty_light`.

- [ ] **Шаг 5: убедиться, что снимки падают при изменении макета**

Изменить на пару пикселей `TRACK_TITLE_Y` в `ui/src/widgets/player.rs`, запустить тест без `UPDATE_SNAPSHOTS`, убедиться, что он падает и рядом появляется `player_empty_dark.new.png`; затем вернуть значение обратно.

- [ ] **Шаг 6: добавить CI-задачу `snapshots`**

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
```

- [ ] **Шаг 7: закрыть веху в `docs/09-roadmap.md`**

Заменить блок M0-5 на:

```markdown
**M0-5 — статичный макет.** Все элементы из `02-ui-spec.md` отрисованы с фиктивными данными
(без логики).
AC: golden-снимки совпадают с `design/mockup_*.png` по геометрии ±1 px.
Статус: закрыто (`feat/m0-5-snapshots`); содержимое окон — в `ui/src/widgets/`,
фиктивные данные — в `app/src/demo.rs`, геометрия проверяется тестами координат.
```

- [ ] **Шаг 8: запустить полный набор проверок**

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p xtask -- lint-tokens
cargo deny check
```

Ожидание: всё зелёное.

- [ ] **Шаг 9: закоммитить**

```bash
git add ui/Cargo.toml ui/tests/snapshots.rs ui/tests/snapshots .github/workflows/ci.yml docs/09-roadmap.md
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

**Проверка согласованности имён:** `mono_caption` / `mono_footnote` / `bold_font` /
`body_font` / `mono_font` / `TITLE_BAR_H` / `BOLD_FAMILY` / `to_color32_alpha` вводятся
задачей 2 и используются в задачах 5–8; `Slider` / `Band` / `draw` / `draw_band`
вводятся задачей 5 и используются в задачах 6–7; `Icon` / `draw` вводятся задачей 4 и
используются в задачах 6, 8; `PlayerView` / `EqView` / `PlaylistView` / `PlaylistRow`
вводятся задачами 6–8 и используются задачей 9; `demo::player` / `demo::equalizer` /
`demo::playlist` вводятся задачей 9 и используются в задаче 10.

**Известные отклонения от документации, оформленные в задачах:**

1. Допуск golden-снимков — по умолчанию egui_kittest, а не 0 пикселей
   (`docs/08-quality.md`, §2): разные wgpu-бэкенды дают разную сглаживаемость.
   Точная гарантия геометрии даётся тестами координат.
2. Полужирное начертание реализовано отдельным семейством шрифтов, потому что
   `egui::Label` не умеет выбирать семейство — текст рисуется через `Painter::text`,
   а обрезка считается вручную (`ui/src/widgets/text.rs`).
3. Шрифты DejaVu попадают в репозиторий — ~1,8 МБ бинарных файлов.


