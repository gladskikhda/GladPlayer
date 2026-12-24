//! Иконка окна приложения (M5-4, D9).
//!
//! На macOS используется растр 256×256 (`icon_macos.rgba`) с системными
//! отступами сетки macOS (`icon.icns`, ≈81 %), чтобы иконка в Dock совпадала
//! по размеру со стандартными приложениями; при запуске из бандла
//! `GladPlayer.app` системная иконка `AppIcon.icns` не перезаписывается.
//! На Windows и Linux используется растр 64×64 (`icon.rgba`).
//! Оба файла встраиваются через `include_bytes!`.

#[cfg(any(target_os = "macos", test))]
use std::path::Path;
use std::sync::{Arc, OnceLock};

use eframe::egui::ViewportBuilder;

/// Сторона иконки окна в пикселях.
#[cfg(target_os = "macos")]
const SIZE: u32 = 256;
/// Сторона иконки окна в пикселях.
#[cfg(not(target_os = "macos"))]
const SIZE: u32 = 64;

/// Встроенный RGBA-растр иконки текущей платформы.
#[cfg(target_os = "macos")]
const ICON_RGBA: &[u8] = include_bytes!("../../packaging/assets/icon_macos.rgba");
/// Встроенный RGBA-растр иконки текущей платформы.
#[cfg(not(target_os = "macos"))]
const ICON_RGBA: &[u8] = include_bytes!("../../packaging/assets/icon.rgba");

/// Данные иконки окна для `ViewportBuilder::with_icon`.
///
/// Кэшируются в одном `Arc`: `egui::ViewportBuilder::patch` сравнивает иконки
/// по `Arc::ptr_eq`, поэтому без кэша каждый кадр вызывал бы системную
/// переустановку иконки окна.
pub fn window_icon() -> Arc<eframe::egui::IconData> {
    static ICON: OnceLock<Arc<eframe::egui::IconData>> = OnceLock::new();
    Arc::clone(ICON.get_or_init(|| {
        Arc::new(eframe::egui::IconData {
            rgba: ICON_RGBA.to_vec(),
            width: SIZE,
            height: SIZE,
        })
    }))
}

/// Проверяет, что исполняемый файл запущен внутри бандла `*.app/Contents/MacOS/`.
#[cfg(any(target_os = "macos", test))]
fn is_app_bundle_exe(exe: &Path) -> bool {
    let mut components = exe.components().rev();
    let Some(_binary) = components.next() else {
        return false;
    };
    let Some(macos_dir) = components.next() else {
        return false;
    };
    let Some(contents_dir) = components.next() else {
        return false;
    };
    let Some(app_dir) = components.next() else {
        return false;
    };
    macos_dir.as_os_str() == "MacOS"
        && contents_dir.as_os_str() == "Contents"
        && Path::new(app_dir.as_os_str())
            .extension()
            .is_some_and(|ext| ext == "app")
}

/// Подключает иконку окна, не затирая `AppIcon.icns` у macOS-бандла.
pub fn apply(builder: ViewportBuilder) -> ViewportBuilder {
    #[cfg(target_os = "macos")]
    {
        if std::env::current_exe()
            .ok()
            .is_some_and(|path| is_app_bundle_exe(&path))
        {
            return builder;
        }
    }
    builder.with_icon(window_icon())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_icon_matches_generated_raster() {
        let icon = window_icon();

        assert_eq!(icon.width, SIZE);
        assert_eq!(icon.height, SIZE);
        assert_eq!(icon.rgba.len(), (SIZE * SIZE * 4) as usize);
    }

    #[test]
    fn detects_macos_app_bundle_paths() {
        assert!(is_app_bundle_exe(Path::new(
            "/Applications/GladPlayer.app/Contents/MacOS/gladplayer-app"
        )));
        assert!(!is_app_bundle_exe(Path::new(
            "/Users/dev/GladPlayer/target/release/gladplayer-app"
        )));
        assert!(!is_app_bundle_exe(Path::new("/usr/bin/gladplayer-app")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_window_icon_has_standard_dock_padding() {
        let icon = window_icon();
        let stride = icon.width as usize;
        let mut min_x = stride;
        let mut max_x = 0;
        let mut min_y = stride;
        let mut max_y = 0;
        for y in 0..stride {
            for x in 0..stride {
                let alpha = icon.rgba[(y * stride + x) * 4 + 3];
                if alpha > 128 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        let width_ratio = (max_x - min_x + 1) as f32 / stride as f32;
        let height_ratio = (max_y - min_y + 1) as f32 / stride as f32;
        // Сетка macOS (824/1024 ≈ 0.805): оставляем узкий допуск ±0.02.
        assert!(
            (0.79..=0.83).contains(&width_ratio),
            "width_ratio={width_ratio:.3}"
        );
        assert!(
            (0.79..=0.83).contains(&height_ratio),
            "height_ratio={height_ratio:.3}"
        );
    }
}
