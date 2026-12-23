//! Иконка окна приложения (M5-4, D9).
//!
//! RGBA-растр 64×64 генерируется `packaging/assets/make_icon.py` и лежит
//! рядом с генератором; в бинарь попадает через `include_bytes!`.

use std::sync::{Arc, OnceLock};

/// Сторона иконки в пикселях.
const SIZE: u32 = 64;

/// Данные иконки окна для `ViewportBuilder::with_icon`.
///
/// Кэшируются в одном `Arc`: `egui::ViewportBuilder::patch` сравнивает иконки
/// по `Arc::ptr_eq`, поэтому без кэша каждый кадр вызывал бы системную
/// переустановку иконки окна.
pub fn window_icon() -> Arc<eframe::egui::IconData> {
    static ICON: OnceLock<Arc<eframe::egui::IconData>> = OnceLock::new();
    Arc::clone(ICON.get_or_init(|| {
        let rgba = include_bytes!("../../packaging/assets/icon.rgba");
        Arc::new(eframe::egui::IconData {
            rgba: rgba.to_vec(),
            width: SIZE,
            height: SIZE,
        })
    }))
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
}
