//! Геометрия текстовых помощников: трекинг и обрезка по ширине.
//!
//! Проверка идёт по нарисованным фигурам: egui не отдаёт позицию строки
//! наружу, но каждая фигура `Shape::Text` знает своё начало, а галлей —
//! текст, который в ней нарисован.

use egui::{Align2, FontId, Pos2, Vec2};
use egui_kittest::Harness;
use gladplayer_ui::theme::{self, TypeScale};
use gladplayer_ui::widgets::text;

/// Строка для проверки: латиница — в шрифте egui она гарантированно есть.
const SAMPLE: &str = "GLADPLAYER";

/// Допуск сравнения координат, px: накопление ошибок округления.
const EPS: f32 = 0.01;

/// Шрифт подписи — как у титула окна.
fn sample_font() -> FontId {
    theme::body_font(TypeScale::caption())
}

/// Цвет подписи из палитры.
fn sample_color() -> egui::Color32 {
    theme::to_color32(theme::DARK.text_primary)
}

/// Нарисованные фигуры с текстом — в порядке отрисовки.
fn text_shapes<'h>(harness: &'h Harness<'_>) -> Vec<&'h egui::epaint::TextShape> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) => Some(shape),
            _ => None,
        })
        .collect()
}

/// Позиции `x` нарисованных глифов.
fn glyph_x(shapes: &[&egui::epaint::TextShape]) -> Vec<f32> {
    shapes.iter().map(|shape| shape.pos.x).collect()
}

/// Тексты нарисованных строк.
fn drawn_texts(shapes: &[&egui::epaint::TextShape]) -> Vec<String> {
    shapes
        .iter()
        .map(|shape| shape.galley.text().to_owned())
        .collect()
}

/// Ширина одного глифа в шрифте подписи.
fn glyph_width(harness: &Harness<'_>, ch: char) -> f32 {
    let font = sample_font();
    harness.ctx.fonts(|fonts| fonts.glyph_width(&font, ch))
}

/// Ширины всех глифов строки.
fn glyph_widths(harness: &Harness<'_>) -> Vec<f32> {
    SAMPLE.chars().map(|ch| glyph_width(harness, ch)).collect()
}

/// Суммарная ширина строки с трекингом: сумма ширин глифов плюс
/// `tracking × (n − 1)`.
fn tracked_width(harness: &Harness<'_>) -> f32 {
    let widths = glyph_widths(harness);
    widths.iter().sum::<f32>() + theme::CAPTION_TRACKING * (widths.len() as f32 - 1.0)
}

/// Три строки с трекингом: левое, центральное и правое выравнивание.
fn tracked_rows() -> Harness<'static> {
    let mut harness = Harness::builder()
        .with_size(Vec2::new(400.0, 120.0))
        .build_ui(|ui| {
            for (index, anchor) in [
                Align2::LEFT_CENTER,
                Align2::CENTER_CENTER,
                Align2::RIGHT_CENTER,
            ]
            .into_iter()
            .enumerate()
            {
                text::draw_tracked(
                    ui,
                    Pos2::new(100.0, 20.0 + index as f32 * 30.0),
                    anchor,
                    SAMPLE,
                    sample_font(),
                    sample_color(),
                    theme::CAPTION_TRACKING,
                );
            }
        });
    harness.run();
    harness
}

/// Строка, обрезанная по ширине.
fn truncated(max_width: f32) -> Harness<'static> {
    let mut harness = Harness::builder()
        .with_size(Vec2::new(400.0, 60.0))
        .build_ui(move |ui| {
            text::draw_truncated(
                ui,
                Pos2::new(10.0, 30.0),
                Align2::LEFT_CENTER,
                SAMPLE,
                sample_font(),
                sample_color(),
                max_width,
            );
        });
    harness.run();
    harness
}

#[test]
fn tracked_text_starts_at_pos_and_keeps_tracking() {
    let harness = tracked_rows();
    let shapes = text_shapes(&harness);
    assert_eq!(
        shapes.len(),
        3 * SAMPLE.chars().count(),
        "по фигуре на каждый глиф каждой из трёх строк"
    );
    let widths = glyph_widths(&harness);

    // При левом выравнивании первый глиф стоит на `pos.x`.
    let left = glyph_x(&shapes[..SAMPLE.chars().count()]);
    assert!(
        (left[0] - 100.0).abs() < EPS,
        "первый глиф на {}, а не на 100",
        left[0]
    );

    // Следующий глиф сдвинут на ширину предыдущего плюс трекинг.
    for index in 1..left.len() {
        let expected =
            100.0 + widths[..index].iter().sum::<f32>() + theme::CAPTION_TRACKING * index as f32;
        assert!(
            (left[index] - expected).abs() < EPS,
            "глиф {index} стоит на {}, а не на {expected}",
            left[index]
        );
    }
}

#[test]
fn tracked_text_is_centered_and_right_aligned() {
    let harness = tracked_rows();
    let shapes = text_shapes(&harness);
    let count = SAMPLE.chars().count();
    let total = tracked_width(&harness);
    let widths = glyph_widths(&harness);

    // При центральном выравнивании строка смещена от `pos.x` так, что её
    // середина совпадает с `pos.x`: первый глиф уходит влево на
    // `(total − width_первого_глифа) / 2` от центра глифа.
    let center = glyph_x(&shapes[count..2 * count]);
    let first_center = center[0] + widths[0] / 2.0;
    assert!(
        (100.0 - first_center - (total - widths[0]) / 2.0).abs() < EPS,
        "центр строки не на pos.x: {first_center}"
    );
    assert!(
        (center[0] - (100.0 - total / 2.0)).abs() < EPS,
        "первый глиф центральной строки на {}",
        center[0]
    );

    // При правом выравнивании последний глиф заканчивается на `pos.x`.
    let right = glyph_x(&shapes[2 * count..]);
    let last = right.len() - 1;
    assert!(
        (right[last] + widths[last] - 100.0).abs() < EPS,
        "последний глиф правой строки на {}",
        right[last]
    );
    assert!(
        (right[0] - (100.0 - total)).abs() < EPS,
        "первый глиф правой строки на {}",
        right[0]
    );
}

#[test]
fn truncated_text_gets_an_ellipsis() {
    let harness = truncated(40.0);
    let texts = drawn_texts(&text_shapes(&harness));
    assert_eq!(texts.len(), 1, "строка нарисована одним куском");
    assert!(
        texts[0].ends_with('…'),
        "обрезанный текст заканчивается многоточием: {}",
        texts[0]
    );
    assert!(
        texts[0].chars().count() < SAMPLE.chars().count(),
        "текст укорочен: {}",
        texts[0]
    );
}

#[test]
fn text_that_fits_is_drawn_whole() {
    let harness = truncated(400.0);
    let texts = drawn_texts(&text_shapes(&harness));
    assert_eq!(texts, vec![SAMPLE.to_owned()], "текст без обрезки");
}

#[test]
fn draw_truncated_reports_truncation_and_is_truncated_agrees() {
    use std::cell::Cell;
    use std::rc::Rc;

    let cut = Rc::new(Cell::new(false));
    let flag = Rc::clone(&cut);
    let mut harness = Harness::builder()
        .with_size(Vec2::new(400.0, 60.0))
        .build_ui(move |ui| {
            let short = text::draw_truncated(
                ui,
                Pos2::new(10.0, 20.0),
                Align2::LEFT_CENTER,
                "OK",
                sample_font(),
                sample_color(),
                200.0,
            );
            let long = text::draw_truncated(
                ui,
                Pos2::new(10.0, 40.0),
                Align2::LEFT_CENTER,
                SAMPLE,
                sample_font(),
                sample_color(),
                10.0,
            );
            flag.set(short || !long);
            assert!(text::is_truncated(ui, SAMPLE, sample_font(), 10.0));
            assert!(!text::is_truncated(ui, SAMPLE, sample_font(), 1000.0));
        });
    harness.run();
    assert!(
        !cut.get(),
        "короткая строка не обрезана, длинная — обрезана"
    );
}
