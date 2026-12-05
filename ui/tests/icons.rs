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
