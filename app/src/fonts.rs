//! Системный шрифт интерфейса.
//!
//! Шрифт задаётся один раз при старте (`docs/01-design-system.md`, §3):
//! `Segoe UI` на Windows, `SF Pro Text` на macOS, `Inter`/`Cantarell` на Linux.
//! Моноширинный — `Consolas` / `Menlo` / `DejaVu Sans Mono`.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

/// Имя системного шрифта в таблице egui.
pub const SYSTEM_FAMILY: &str = "system";
/// Имя моноширинного шрифта в таблице egui.
pub const MONO_FAMILY: &str = "mono";
/// Имя полужирного семейства в таблице egui.
pub const BOLD_FAMILY: &str = gladplayer_ui::theme::BOLD_FAMILY;

/// Кандидаты системного шрифта по платформам: (пропорциональный, полужирный, моно).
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

fn first_existing(candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|path| path.exists())
}

/// Таблица шрифтов egui: системный шрифт вместо встроенного.
///
/// Если системный шрифт не найден, остаются встроенные шрифты egui —
/// интерфейс остаётся рабочим, но уже не по спецификации.
pub fn system_fonts() -> FontDefinitions {
    let mut definitions = FontDefinitions::default();
    let (proportional, bold, mono) = system_font_paths();

    // Каждый файл читается один раз: egui разбирает и растрирует шрифт при
    // первом обращении, повторное чтение того же TTF дало бы двойной разбор.
    let proportional_bytes = proportional
        .as_ref()
        .and_then(|path| std::fs::read(path).ok());
    let system_registered = proportional_bytes.is_some();
    if let Some(bytes) = proportional_bytes {
        definitions.font_data.insert(
            SYSTEM_FAMILY.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        prepend_family(&mut definitions, FontFamily::Proportional, SYSTEM_FAMILY);
    }

    let bold_bytes = bold.as_ref().and_then(|path| std::fs::read(path).ok());
    let bold_registered = bold_bytes.is_some();
    if let Some(bytes) = bold_bytes {
        definitions.font_data.insert(
            BOLD_FAMILY.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
    }

    // Семейство `system-bold` регистрируется всегда: egui паникует на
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
        .insert(FontFamily::Name(BOLD_FAMILY.into()), bold_fonts);

    if let Some(path) = mono
        && let Ok(bytes) = std::fs::read(&path)
    {
        definitions.font_data.insert(
            MONO_FAMILY.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        prepend_family(&mut definitions, FontFamily::Monospace, MONO_FAMILY);
    }

    definitions
}

fn prepend_family(definitions: &mut FontDefinitions, family: FontFamily, name: &str) {
    let entry = definitions.families.entry(family).or_default();
    entry.retain(|existing| existing != name);
    entry.insert(0, name.to_owned());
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
