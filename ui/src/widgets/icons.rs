//! Векторные иконки интерфейса.
//!
//! Глифы рисуются путями, без внешних SVG-ассетов (docs/01-design-system.md, §6).
//! Геометрия перенесена из `design/make_mockup.py`: там она уже посчитана в
//! координатах, так что макет и интерфейс рисуют одну и ту же фигуру.
//!
//! Размер глифа — полная высота в px: `theme::icon::SMALL` (12) или
//! `theme::icon::MEDIUM` (16). Цвет приходит аргументом: палитра — только
//! через `ui::theme::Palette` (INV-1).
//!
//! Оговорка к рисованию: egui 0.32 не умеет круглых наконечников
//! (`StrokeKind` — только `Inside | Middle | Outside`), а ломаная рисуется
//! набором отдельных `Shape::LineSegment`, поэтому на изломах стык прямой,
//! без общего контура.

use crate::theme;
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
    /// Динамик перечёркнут: звук выключен.
    VolumeMuted,
    /// Лупа.
    Search,
    /// Плюс.
    Plus,
    /// Минус.
    Minus,
    /// Крестик закрытия.
    Close,
    /// Свернуть окно: горизонтальная черта.
    Minimize,
    /// Развернуть окно: рамка.
    Maximize,
    /// Шеврон вниз.
    Chevron,
    /// Эквалайзер: три ползунка.
    Eq,
    /// Список: строки с маркерами.
    List,
    /// Часы.
    Clock,
    /// Предупреждение: треугольник с восклицательным знаком.
    Warning,
    /// Папка.
    Folder,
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
            let square = Rect::from_center_size(center, Vec2::splat(s));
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
                    center + Vec2::new(0.50 * s, -0.55 * s),
                    center + Vec2::new(0.50 * s, 0.55 * s),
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
                    center + Vec2::new(-0.50 * s, -0.55 * s),
                    center + Vec2::new(-0.50 * s, 0.55 * s),
                    center + Vec2::new(0.40 * s, 0.0),
                ],
            );
        }
        Icon::Shuffle => {
            for sign in [1.0_f32, -1.0_f32] {
                let a = center + Vec2::new(-s, -sign * 0.55 * s);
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
            // Петля из двух стрелок навстречу друг другу: верхняя полоса
            // идёт слева направо с наконечником у правого края, нижняя —
            // справа налево с наконечником у левого. Прежние короткие
            // ломаные на 12 px читались как две отдельные засечки.
            let a = center + Vec2::new(-0.75 * s, 0.15 * s);
            let b = center + Vec2::new(-0.75 * s, -0.15 * s);
            let c = center + Vec2::new(-0.40 * s, -0.50 * s);
            let d = center + Vec2::new(0.65 * s, -0.50 * s);
            polyline(painter, color, &[a, b, c, d]);
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(0.55 * s, -0.85 * s),
                    center + Vec2::new(1.00 * s, -0.50 * s),
                    center + Vec2::new(0.55 * s, -0.15 * s),
                ],
            );
            let a = center + Vec2::new(0.75 * s, -0.15 * s);
            let b = center + Vec2::new(0.75 * s, 0.15 * s);
            let c = center + Vec2::new(0.40 * s, 0.50 * s);
            let d = center + Vec2::new(-0.65 * s, 0.50 * s);
            polyline(painter, color, &[a, b, c, d]);
            polygon(
                painter,
                color,
                &[
                    center + Vec2::new(-0.55 * s, 0.15 * s),
                    center + Vec2::new(-s, 0.50 * s),
                    center + Vec2::new(-0.55 * s, 0.85 * s),
                ],
            );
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
            // Дуга — по эталону `design/make_mockup.py` (`cv.arc`).
            let wave = volume_arc(center, s);
            polyline(painter, color, &wave);
        }
        Icon::VolumeMuted => {
            // Тот же динамик, но без волны и с перечёркиванием: звук
            // выключен (`docs/02-ui-spec.md`, §2, P-15).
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
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(-0.70 * s, 0.70 * s),
                    center + Vec2::new(0.55 * s, -0.70 * s),
                ],
            );
        }
        Icon::Search => {
            painter.circle_stroke(
                center + Vec2::new(-0.15 * s, -0.15 * s),
                0.5 * s,
                Stroke::new(theme::stroke::GLYPH, color),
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
        Icon::Plus => {
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(-0.60 * s, 0.0),
                    center + Vec2::new(0.60 * s, 0.0),
                ],
            );
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(0.0, -0.60 * s),
                    center + Vec2::new(0.0, 0.60 * s),
                ],
            );
        }
        Icon::Minus => {
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(-0.60 * s, 0.0),
                    center + Vec2::new(0.60 * s, 0.0),
                ],
            );
        }
        Icon::Close => {
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(-0.50 * s, -0.50 * s),
                    center + Vec2::new(0.50 * s, 0.50 * s),
                ],
            );
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(0.50 * s, -0.50 * s),
                    center + Vec2::new(-0.50 * s, 0.50 * s),
                ],
            );
        }
        Icon::Minimize => {
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(-0.60 * s, 0.0),
                    center + Vec2::new(0.60 * s, 0.0),
                ],
            );
        }
        Icon::Maximize => {
            let square = Rect::from_center_size(center, Vec2::splat(1.10 * s));
            painter.rect_stroke(
                square,
                egui::CornerRadius::ZERO,
                Stroke::new(theme::stroke::GLYPH, color),
                egui::StrokeKind::Inside,
            );
        }
        Icon::Chevron => {
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(-0.50 * s, -0.25 * s),
                    center + Vec2::new(0.0, 0.25 * s),
                    center + Vec2::new(0.50 * s, -0.25 * s),
                ],
            );
        }
        Icon::Eq => {
            for (x, knob_y) in [(-0.55, -0.20), (0.0, 0.25), (0.55, -0.35)] {
                let x = x * s;
                polyline(
                    painter,
                    color,
                    &[
                        center + Vec2::new(x, -0.60 * s),
                        center + Vec2::new(x, 0.60 * s),
                    ],
                );
                polyline(
                    painter,
                    color,
                    &[
                        center + Vec2::new(x - 0.18 * s, knob_y * s),
                        center + Vec2::new(x + 0.18 * s, knob_y * s),
                    ],
                );
            }
        }
        Icon::List => {
            for y in [-0.45, 0.0, 0.45] {
                let y = y * s;
                painter.circle_filled(center + Vec2::new(-0.75 * s, y), 0.09 * s, color);
                polyline(
                    painter,
                    color,
                    &[
                        center + Vec2::new(-0.45 * s, y),
                        center + Vec2::new(0.75 * s, y),
                    ],
                );
            }
        }
        Icon::Clock => {
            painter.circle_stroke(center, 0.65 * s, Stroke::new(theme::stroke::GLYPH, color));
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(0.0, -0.38 * s),
                    center + Vec2::new(0.0, 0.0),
                    center + Vec2::new(0.28 * s, 0.22 * s),
                ],
            );
        }
        Icon::Warning => {
            let top = center + Vec2::new(0.0, -0.72 * s);
            let right = center + Vec2::new(0.78 * s, 0.62 * s);
            let left = center + Vec2::new(-0.78 * s, 0.62 * s);
            polyline(painter, color, &[top, right, left, top]);
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(0.0, -0.28 * s),
                    center + Vec2::new(0.0, 0.20 * s),
                ],
            );
            painter.circle_filled(center + Vec2::new(0.0, 0.42 * s), 0.10 * s, color);
        }
        Icon::Folder => {
            polyline(
                painter,
                color,
                &[
                    center + Vec2::new(-0.78 * s, -0.50 * s),
                    center + Vec2::new(-0.18 * s, -0.50 * s),
                    center + Vec2::new(-0.02 * s, -0.30 * s),
                    center + Vec2::new(0.78 * s, -0.30 * s),
                    center + Vec2::new(0.78 * s, 0.52 * s),
                    center + Vec2::new(-0.78 * s, 0.52 * s),
                    center + Vec2::new(-0.78 * s, -0.50 * s),
                ],
            );
        }
    }
}

/// Точки дуги громкости относительно центра глифа: 9 точек, θ от −55° до +55°.
///
/// Геометрия — как в эталоне `design/make_mockup.py` (`cv.arc`): дуга вписана
/// в bbox `(cx − 0.6s, cy − 0.62s, cx + 0.85s, cy + 0.62s)`, то есть это
/// эллипс с центром `(cx + 0.125s, cy)` и полуосями `(0.725s, 0.62s)`.
pub fn volume_arc(center: Pos2, s: f32) -> [Pos2; 9] {
    let mut arc = [Pos2::ZERO; 9];
    for (step, point) in arc.iter_mut().enumerate() {
        let theta = (-55.0 + step as f32 * (110.0 / 8.0)).to_radians();
        *point = center + Vec2::new(0.125 * s + theta.cos() * 0.725 * s, theta.sin() * 0.62 * s);
    }
    arc
}

/// Выпуклый многоугольник.
fn polygon(painter: &Painter, color: Color32, points: &[Pos2]) {
    painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
}

/// Ломаная из точек.
fn polyline(painter: &Painter, color: Color32, points: &[Pos2]) {
    for pair in points.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(theme::stroke::GLYPH, color));
    }
}
