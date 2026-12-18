//! Иконки рисуются в заданных границах (docs/01-design-system.md, §6).
//!
//! Проверка без golden-снимков (решение владельца от 2026-12-05): геометрия
//! проверяется по координатам — измеренный bbox глифа сравнивается с опорным
//! bbox, снятым с эталона `design/mockup_dark.png`.

use egui::{Color32, Rect, Shape, Vec2};
use gladplayer_ui::theme;
use gladplayer_ui::widgets::icons::{Icon, draw, volume_arc};

/// Сторона холста теста, px.
const CANVAS: f32 = 64.0;

/// Центр глифа на холсте.
const CENTER: egui::Pos2 = egui::Pos2::new(32.0, 32.0);

/// Допуск сравнения с опорным bbox макета, px.
const TOLERANCE: f32 = 1.0;

/// Допуск на толщину обводки при проверке попадания в квадрат размера, px.
const STROKE_SLACK: f32 = 1.0;

/// Допуск проверки точек дуги, px.
const ARC_TOLERANCE: f32 = 0.01;

/// Опорные данные глифов из `design/mockup_dark.png`.
///
/// (глиф, размер, (min_x, min_y, max_x, max_y), число фигур). Число фигур —
/// часть контракта: по одному bbox содержимое не отличить (зеркальная копия
/// петли `Repeat` даёт тот же габарит).
#[rustfmt::skip]
const GLYPHS: [(Icon, f32, [f32; 4], usize); 9] = [
    (Icon::Play,    theme::icon::MEDIUM, [-3.00, -4.50, 4.50, 4.00], 1),
    (Icon::Prev,    theme::icon::MEDIUM, [-5.00, -4.50, 4.00, 4.00], 2),
    (Icon::Pause,   theme::icon::MEDIUM, [-3.50, -4.50, 3.00, 4.00], 2),
    (Icon::Stop,    theme::icon::MEDIUM, [-4.00, -4.00, 4.00, 4.00], 1),
    (Icon::Next,    theme::icon::MEDIUM, [-4.00, -4.50, 4.50, 4.00], 2),
    (Icon::Shuffle, theme::icon::SMALL,  [-6.00, -6.00, 6.00, 5.50], 8),
    (Icon::Repeat,  theme::icon::SMALL,  [-5.00, -4.50, 5.00, 4.50], 6),
    (Icon::Volume,  theme::icon::MEDIUM, [-7.00, -6.00, 6.50, 6.00], 9),
    (Icon::Search,  theme::icon::SMALL,  [-4.00, -4.00, 4.50, 4.50], 2),
];

/// Ожидаемые точки дуги громкости при s = 8, относительно центра глифа.
///
/// Дуга вписана в bbox `(cx − 0.6s, cy − 0.62s, cx + 0.85s, cy + 0.62s)`
/// эталона: центр эллипса `(cx + 0.125s, cy)`, полуоси `(0.725s, 0.62s)`.
#[rustfmt::skip]
const ARC: [[f32; 2]; 9] = [
    [4.32674, -4.06299],
    [5.36067, -3.27036],
    [6.14466, -2.29027],
    [6.63378, -1.17892],
    [6.80000,  0.00000],
    [6.63378,  1.17892],
    [6.14466,  2.29027],
    [5.36067,  3.27036],
    [4.32674,  4.06299],
];

/// Нарисовать глиф на холсте и измерить нарисованные фигуры.
///
/// Возвращает объединение габаритов фигур глифа и число этих фигур.
fn measure(kind: Icon, size: f32) -> (Rect, usize) {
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
    (bounds, shapes)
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
        Shape::LineSegment { stroke, .. } => stroke.color == color,
        _ => false,
    }
}

/// Весь набор глифов (docs/01-design-system.md, §6).
const ALL_ICONS: [Icon; 21] = [
    Icon::Play,
    Icon::Pause,
    Icon::Stop,
    Icon::Prev,
    Icon::Next,
    Icon::Shuffle,
    Icon::Repeat,
    Icon::Volume,
    Icon::VolumeMuted,
    Icon::Search,
    Icon::Plus,
    Icon::Minus,
    Icon::Close,
    Icon::Minimize,
    Icon::Maximize,
    Icon::Chevron,
    Icon::Eq,
    Icon::List,
    Icon::Clock,
    Icon::Warning,
    Icon::Folder,
];

/// Каждый глиф рисуется во всех трёх размерах 12/16/18 px (M4-1)
/// и помещается в квадрат `size × size` с центром в точке иконки.
#[test]
fn every_icon_draws_at_all_sizes() {
    for kind in ALL_ICONS {
        for size in [theme::icon::SMALL, theme::icon::MEDIUM, theme::icon::LARGE] {
            let (bounds, shapes) = measure(kind, size);
            assert!(shapes > 0, "{kind:?} @{size} не нарисовал ни одной фигуры");
            let half = size / 2.0 + STROKE_SLACK;
            assert!(
                bounds.min.x >= CENTER.x - half
                    && bounds.max.x <= CENTER.x + half
                    && bounds.min.y >= CENTER.y - half
                    && bounds.max.y <= CENTER.y + half,
                "{kind:?} @{size}: габариты {bounds:?} вышли за квадрат {half}×{half}"
            );
            assert!(
                bounds.width() > 0.0 && bounds.height() > 0.0,
                "{kind:?} @{size}: пустой габарит {bounds:?}"
            );
        }
    }
}

/// Каждый глиф рисуется в обеих размерных категориях и помещается
/// в квадрат `size × size` с центром в точке иконки.
#[test]
fn every_icon_draws_at_both_sizes() {
    for (kind, _, _, _) in GLYPHS {
        for size in [theme::icon::SMALL, theme::icon::MEDIUM] {
            let (bounds, shapes) = measure(kind, size);
            assert!(shapes > 0, "{kind:?} не нарисовал ни одной фигуры");

            let half = size / 2.0 + STROKE_SLACK;
            assert!(
                bounds.min.x >= CENTER.x - half
                    && bounds.max.x <= CENTER.x + half
                    && bounds.min.y >= CENTER.y - half
                    && bounds.max.y <= CENTER.y + half,
                "{kind:?} @{size}: габариты {bounds:?} вышли за квадрат {half}×{half}"
            );
        }
    }
}

/// Геометрия глифа совпадает с эталонным макетом, а сам глиф состоит из
/// ожидаемого числа фигур: по одному bbox содержимое не отличить.
#[test]
fn glyph_matches_mockup() {
    for (kind, size, reference, shapes) in GLYPHS {
        let (bounds, count) = measure(kind, size);
        assert_eq!(
            count, shapes,
            "{kind:?} @{size}: фигур {count} вместо {shapes}"
        );

        let offsets = [
            bounds.min.x - CENTER.x,
            bounds.min.y - CENTER.y,
            bounds.max.x - CENTER.x,
            bounds.max.y - CENTER.y,
        ];
        for (side, (got, want)) in offsets.iter().zip(reference.iter()).enumerate() {
            assert!(
                (got - want).abs() <= TOLERANCE,
                "{kind:?} @{size}: сторона {side} — измерено {got:.2} px, в макете {want:.2} px"
            );
        }
    }
}

/// Глиф «динамик перечёркнут» отличается от обычного динамика и помещается
/// в квадрат глифа (`docs/02-ui-spec.md`, §2, P-15).
///
/// Эталона в макете нет: макет показывает плеер со включённым звуком, поэтому
/// у глифа mute своя проверка — он отличается от обычного динамика.
#[test]
fn muted_volume_differs_from_volume() {
    let size = theme::icon::MEDIUM;
    let (plain_bounds, plain_shapes) = measure(Icon::Volume, size);
    let (muted_bounds, muted_shapes) = measure(Icon::VolumeMuted, size);

    assert!(muted_shapes > 0, "глиф mute не нарисовал ни одной фигуры");
    assert!(
        muted_shapes < plain_shapes,
        "у mute должно быть меньше фигур: у обычного динамика есть дуга"
    );
    assert_ne!(
        muted_bounds, plain_bounds,
        "габариты mute совпали с обычным динамиком"
    );

    let half = size / 2.0 + STROKE_SLACK;
    assert!(
        muted_bounds.min.x >= CENTER.x - half
            && muted_bounds.max.x <= CENTER.x + half
            && muted_bounds.min.y >= CENTER.y - half
            && muted_bounds.max.y <= CENTER.y + half,
        "габариты {muted_bounds:?} вышли за квадрат {half}×{half}"
    );
}

/// Дуга громкости — девять точек эллипса с центром `(cx + 0.125s)`.
///
/// Проверяются сами точки: bbox и число фигур у прежней формулы дуги такие же.
#[test]
fn volume_arc_points_match_mockup() {
    for (step, point) in volume_arc(CENTER, 8.0).iter().enumerate() {
        let expected = ARC[step];
        let got = [point.x - CENTER.x, point.y - CENTER.y];
        assert!(
            (got[0] - expected[0]).abs() <= ARC_TOLERANCE
                && (got[1] - expected[1]).abs() <= ARC_TOLERANCE,
            "точка {step} дуги: измерено ({:.2},{:.2}), в макете ({:.2},{:.2})",
            got[0],
            got[1],
            expected[0],
            expected[1]
        );
    }
}
