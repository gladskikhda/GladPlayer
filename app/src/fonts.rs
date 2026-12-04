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

/// Кандидаты системного шрифта по платформам: (пропорциональный, моно).
fn system_font_paths() -> (Option<PathBuf>, Option<PathBuf>) {
    match std::env::consts::OS {
        "windows" => (
            Some(PathBuf::from(r"C:\Windows\Fonts\segoeui.ttf")),
            Some(PathBuf::from(r"C:\Windows\Fonts\consola.ttf")),
        ),
        "macos" => (
            Some(PathBuf::from("/System/Library/Fonts/SFNS.ttf")),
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
    let (proportional, mono) = system_font_paths();

    if let Some(path) = proportional
        && let Ok(bytes) = std::fs::read(&path)
    {
        definitions.font_data.insert(
            SYSTEM_FAMILY.to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        prepend_family(&mut definitions, FontFamily::Proportional, SYSTEM_FAMILY);
    }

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
