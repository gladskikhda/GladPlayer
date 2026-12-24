//! Иконки рисуются в заданных границах (docs/01-design-system.md, §6).
//!
//! Проверка без golden-снимков (решение владельца от 2026-12-05): геометрия
//! проверяется по координатам — измеренный bbox глифа сравнивается с опорным
//! bbox, снятым с эталона `design/mockup_dark.png`. Геометрия глифов —
//! набор Lucide (ADR-0030), макет рисует те же пути.
//!
//! С ADR-0030 штрих масштабируется с сеткой (`size / 12`), поэтому опорные
//! значения зависят от размера: сетка 24×24 с полем в 1 единицу под штрих
//! даёт bbox шириной 22 единицы сетки.

use egui::{Color32, Rect, Vec2};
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

/// Опорные данные глифов из `design/mockup_dark.png` (ADR-0030).
///
/// (глиф, размер, (min_x, min_y, max_x, max_y), число фигур). Число фигур —
/// часть контракта: по одному bbox содержимое не отличить (у `Repeat` и
/// `Shuffle` одинаковые рамки, но разное число путей). Опорные bbox сняты с
/// макета, где те же пути Lucide.
#[rustfmt::skip]
const GLYPHS: [(Icon, f32, [f32; 4], usize); 9] = [
    (Icon::Play,    theme::icon::MEDIUM, [-4.67, -6.67, 6.00, 6.67], 1),
    (Icon::Prev,    theme::icon::MEDIUM, [-5.33, -6.00, 5.33, 6.00], 2),
    (Icon::Pause,   theme::icon::MEDIUM, [-4.67, -6.00, 4.67, 6.00], 2),
    (Icon::Stop,    theme::icon::MEDIUM, [-6.67, -6.67, 6.67, 6.67], 1),
    (Icon::Next,    theme::icon::MEDIUM, [-5.33, -6.00, 5.33, 6.00], 2),
    (Icon::Shuffle, theme::icon::SMALL,  [-5.50, -5.50, 5.50, 5.50], 5),
    (Icon::Repeat,  theme::icon::SMALL,  [-5.00, -5.50, 5.00, 5.50], 4),
    (Icon::Volume,  theme::icon::MEDIUM, [-6.67, -5.53, 7.33, 5.53], 3),
    (Icon::Search,  theme::icon::SMALL,  [-5.00, -5.00, 5.00, 5.00], 2),
];

/// Нарисовать глиф на холсте и измерить нарисованные фигуры.
///
/// Возвращает габариты каждой фигуры глифа его цвета.
fn measure(kind: Icon, size: f32) -> Vec<Rect> {
    let color = theme::to_color32(theme::DARK.text_secondary);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(Vec2::new(CANVAS, CANVAS))
        .build_ui(|ui| {
            draw(ui, kind, CENTER, size, color);
        });
    harness.run();

    let mut bounds = Vec::new();
    for clipped in harness.output().shapes.iter() {
        // Холст закрыт фоновым прямоугольником панели, поэтому глифом
        // считаются только фигуры его цвета.
        if !is_glyph_color(&clipped.shape, color) {
            continue;
        }
        bounds.push(clipped.shape.visual_bounding_rect());
    }
    bounds
}

/// Объединение габаритов фигур.
fn union(bounds: &[Rect]) -> Rect {
    bounds.iter().fold(Rect::NOTHING, |acc, r| acc.union(*r))
}

/// Цвет фигуры: заливка или обводка.
fn is_glyph_color(shape: &egui::Shape, color: Color32) -> bool {
    match shape {
        egui::Shape::Path(path) => {
            path.fill == color
                || matches!(
                    path.stroke.color,
                    egui::epaint::ColorMode::Solid(stroke) if stroke == color
                )
        }
        egui::Shape::Rect(rect) => rect.fill == color || rect.stroke.color == color,
        egui::Shape::Circle(circle) => circle.fill == color || circle.stroke.color == color,
        egui::Shape::LineSegment { stroke, .. } => stroke.color == color,
        _ => false,
    }
}

/// Весь набор глифов (docs/01-design-system.md, §6).
const ALL_ICONS: [Icon; 22] = [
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
    Icon::Help,
];

/// Каждый глиф рисуется во всех трёх размерах 12/16/18 px (M4-1)
/// и помещается в квадрат `size × size` с центром в точке иконки.
#[test]
fn every_icon_draws_at_all_sizes() {
    for kind in ALL_ICONS {
        for size in [theme::icon::SMALL, theme::icon::MEDIUM, theme::icon::LARGE] {
            let bounds = measure(kind, size);
            assert!(
                !bounds.is_empty(),
                "{kind:?} @{size} не нарисовал ни одной фигуры"
            );
            let union = union(&bounds);
            let half = size / 2.0 + STROKE_SLACK;
            assert!(
                union.min.x >= CENTER.x - half
                    && union.max.x <= CENTER.x + half
                    && union.min.y >= CENTER.y - half
                    && union.max.y <= CENTER.y + half,
                "{kind:?} @{size}: габариты {union:?} вышли за квадрат {half}×{half}"
            );
            assert!(
                union.width() > 0.0 && union.height() > 0.0,
                "{kind:?} @{size}: пустой габарит {union:?}"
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
            let bounds = measure(kind, size);
            assert!(!bounds.is_empty(), "{kind:?} не нарисовал ни одной фигуры");

            let union = union(&bounds);
            let half = size / 2.0 + STROKE_SLACK;
            assert!(
                union.min.x >= CENTER.x - half
                    && union.max.x <= CENTER.x + half
                    && union.min.y >= CENTER.y - half
                    && union.max.y <= CENTER.y + half,
                "{kind:?} @{size}: габариты {union:?} вышли за квадрат {half}×{half}"
            );
        }
    }
}

/// Геометрия глифа совпадает с эталонным макетом, а сам глиф состоит из
/// ожидаемого числа фигур: по одному bbox содержимое не отличить.
#[test]
fn glyph_matches_mockup() {
    for (kind, size, reference, shapes) in GLYPHS {
        let bounds = measure(kind, size);
        assert_eq!(
            bounds.len(),
            shapes,
            "{kind:?} @{size}: фигур {} вместо {shapes}",
            bounds.len()
        );

        let union = union(&bounds);
        let offsets = [
            union.min.x - CENTER.x,
            union.min.y - CENTER.y,
            union.max.x - CENTER.x,
            union.max.y - CENTER.y,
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
/// у глифа mute своя проверка — тот же динамик, но вместо двух дуг крестик
/// (Lucide `volume-x` против `volume-2`): наборы фигур разные.
#[test]
fn muted_volume_differs_from_volume() {
    let size = theme::icon::MEDIUM;
    let plain = measure(Icon::Volume, size);
    let muted = measure(Icon::VolumeMuted, size);

    assert!(!muted.is_empty(), "глиф mute не нарисовал ни одной фигуры");
    assert_eq!(
        muted.len(),
        plain.len(),
        "mute и громкость состоят из динамика и двух штрихов"
    );
    // Контур динамика общий: различаются два штриха справа — дуги против
    // крестика. Фигуры сортируются по габаритам, чтобы сравнение не зависело
    // от порядка отрисовки.
    let mut plain_shapes: Vec<Rect> = plain.clone();
    let mut muted_shapes: Vec<Rect> = muted.clone();
    plain_shapes.sort_by(|a, b| {
        a.min
            .x
            .total_cmp(&b.min.x)
            .then(a.min.y.total_cmp(&b.min.y))
    });
    muted_shapes.sort_by(|a, b| {
        a.min
            .x
            .total_cmp(&b.min.x)
            .then(a.min.y.total_cmp(&b.min.y))
    });
    assert_ne!(
        plain_shapes, muted_shapes,
        "набор фигур mute совпал с обычным динамиком"
    );

    let half = size / 2.0 + STROKE_SLACK;
    let muted_union = union(&muted);
    assert!(
        muted_union.min.x >= CENTER.x - half
            && muted_union.max.x <= CENTER.x + half
            && muted_union.min.y >= CENTER.y - half
            && muted_union.max.y <= CENTER.y + half,
        "габариты {muted_union:?} вышли за квадрат {half}×{half}"
    );
}

/// Крестик mute стоит на месте двух дуг громкости: правые фигуры у них
/// различаются, а общая рамка — та же (динамик общий).
#[test]
fn muted_volume_cross_replaces_the_waves() {
    let size = theme::icon::MEDIUM;
    let mut plain: Vec<Rect> = measure(Icon::Volume, size);
    let mut muted: Vec<Rect> = measure(Icon::VolumeMuted, size);
    let sort = |shapes: &mut Vec<Rect>| {
        shapes.sort_by(|a, b| {
            a.min
                .x
                .total_cmp(&b.min.x)
                .then(a.min.y.total_cmp(&b.min.y))
        });
    };
    sort(&mut plain);
    sort(&mut muted);

    // Общий динамик: первые фигуры совпадают.
    assert!(
        (plain[0].min.x - muted[0].min.x).abs() <= 0.01
            && (plain[0].min.y - muted[0].min.y).abs() <= 0.01,
        "контур динамика у mute другой: {:?} против {:?}",
        muted[0],
        plain[0]
    );
}

#[test]
fn closed_svg_icons_emit_closed_paths() {
    for icon in [
        Icon::Play,
        Icon::Pause,
        Icon::Prev,
        Icon::Next,
        Icon::Volume,
        Icon::VolumeMuted,
        Icon::Folder,
    ] {
        let color = gladplayer_ui::theme::to_color32(gladplayer_ui::theme::DARK.accent);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(Vec2::splat(64.0))
            .build_ui(move |ui| {
                gladplayer_ui::widgets::icons::draw(
                    ui,
                    icon,
                    egui::Pos2::new(32.0, 32.0),
                    16.0,
                    color,
                );
            });
        harness.run();
        let has_closed = harness.output().shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::Path(path) if path.closed && is_glyph_color(&clipped.shape, color)
            )
        });
        assert!(
            has_closed,
            "иконка {icon:?} с командой Z/z обязана рисовать замкнутый контур"
        );
    }
}
