//! Иконка окна приложения (M5-4, D9).
//!
//! RGBA-растр 64×64 генерируется `packaging/assets/make_icon.py` и лежит
//! рядом с генератором; в бинарь попадает через `include_bytes!`.

/// Сторона иконки в пикселях.
const SIZE: u32 = 64;

/// Данные иконки окна для `ViewportBuilder::with_icon`.
pub fn window_icon() -> eframe::egui::IconData {
    let rgba = include_bytes!("../../packaging/assets/icon.rgba");
    eframe::egui::IconData {
        rgba: rgba.to_vec(),
        width: SIZE,
        height: SIZE,
    }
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
