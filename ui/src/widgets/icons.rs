//! Векторные иконки интерфейса.
//!
//! Геометрия глифов — открытый набор Lucide (lucide.dev, лицензия ISC,
//! ревизия 0.525.0; ADR-0030): пути на сетке 24×24 встроены константами и
//! масштабируются под размер иконки — без внешних SVG-ассетов и крейтов
//! (docs/01-design-system.md, §6). Толщина штриха масштабируется вместе с
//! сеткой — 2 единицы на 24, то есть `size / 12` (ADR-0030). Наконечники
//! прямые: egui 0.32 не рисует круглых, фирменные «круглые» концы Lucide
//! вырождаются в срезы (ADR-0030).
//!
//! Размер глифа — полная высота в px. Цвет приходит аргументом: палитра —
//! только через `ui::theme::Palette` (INV-1).

use egui::epaint::PathShape;
use egui::{Color32, Pos2, Shape, Stroke, Vec2};

/// Глиф интерфейса.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Треугольник вправо (Lucide `play`).
    Play,
    /// Две вертикальные черты (Lucide `pause`).
    Pause,
    /// Квадрат (Lucide `square`).
    Stop,
    /// Стрелка влево (Lucide `skip-back`).
    Prev,
    /// Стрелка вправо (Lucide `skip-forward`).
    Next,
    /// Перемешивание (Lucide `shuffle`).
    Shuffle,
    /// Повтор (Lucide `repeat`).
    Repeat,
    /// Динамик с волной (Lucide `volume-2`).
    Volume,
    /// Динамик перечёркнут: звук выключен (Lucide `volume-x`).
    VolumeMuted,
    /// Лупа (Lucide `search`).
    Search,
    /// Плюс (Lucide `plus`).
    Plus,
    /// Минус (Lucide `minus`).
    Minus,
    /// Крестик закрытия (Lucide `x`).
    Close,
    /// Свернуть окно: горизонтальная черта (Lucide `minus`).
    Minimize,
    /// Развернуть окно: рамка (Lucide `square`).
    Maximize,
    /// Шеврон вниз (Lucide `chevron-down`).
    Chevron,
    /// Эквалайзер: три ползунка (Lucide `sliders-horizontal`).
    Eq,
    /// Список: строки с маркерами (Lucide `list`).
    List,
    /// Часы (Lucide `clock`).
    Clock,
    /// Предупреждение: треугольник с восклицательным знаком
    /// (Lucide `triangle-alert`).
    Warning,
    /// Папка (Lucide `folder`).
    Folder,
    /// Выделить всё: список с галочками (Lucide `list-checks`).
    SelectAll,
    /// Справка и настройки: круг с вопросом (Lucide `circle-help`).
    Help,
}

/// Глиф Lucide: SVG-пути сетки 24×24 и круги `(cx, cy, r, заливка)`.
///
/// Точки сетки переводятся в экранные: `center + (p − 12) · size / 24`.
struct Glyph {
    paths: &'static [&'static str],
    circles: &'static [(f32, f32, f32, bool)],
}

const PLAY: Glyph = Glyph {
    paths: &["M6 3 20 12 6 21z"],
    circles: &[],
};
const PAUSE: Glyph = Glyph {
    paths: &["M6 4h4v16H6z", "M14 4h4v16h-4z"],
    circles: &[],
};
const SQUARE: Glyph = Glyph {
    paths: &["M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"],
    circles: &[],
};
const PREV: Glyph = Glyph {
    paths: &["M19 20 9 12 19 4z", "M5 19V5"],
    circles: &[],
};
const NEXT: Glyph = Glyph {
    paths: &["M5 4 15 12 5 20z", "M19 5v14"],
    circles: &[],
};
const SHUFFLE: Glyph = Glyph {
    paths: &[
        "m18 14 4 4-4 4",
        "m18 2 4 4-4 4",
        "M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22",
        "M2 6h1.972a4 4 0 0 1 3.6 2.2",
        "M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45",
    ],
    circles: &[],
};
const REPEAT: Glyph = Glyph {
    paths: &[
        "m17 2 4 4-4 4",
        "M3 11v-1a4 4 0 0 1 4-4h14",
        "m7 22-4-4 4-4",
        "M21 13v1a4 4 0 0 1-4 4H3",
    ],
    circles: &[],
};
/// Динамик: общий контур `volume-2` и `volume-x`.
const SPEAKER: &str = "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z";
const VOLUME: Glyph = Glyph {
    paths: &[
        SPEAKER,
        "M16 9a5 5 0 0 1 0 6",
        "M19.364 18.364a9 9 0 0 0 0-12.728",
    ],
    circles: &[],
};
const VOLUME_MUTED: Glyph = Glyph {
    paths: &[SPEAKER, "M22 9 16 15", "M16 9 22 15"],
    circles: &[],
};
const SEARCH: Glyph = Glyph {
    paths: &["m21 21-4.34-4.34"],
    circles: &[(11.0, 11.0, 8.0, false)],
};
const PLUS: Glyph = Glyph {
    paths: &["M5 12h14", "M12 5v14"],
    circles: &[],
};
const MINUS: Glyph = Glyph {
    paths: &["M5 12h14"],
    circles: &[],
};
const CLOSE: Glyph = Glyph {
    paths: &["M18 6 6 18", "m6 6 12 12"],
    circles: &[],
};
const CHEVRON: Glyph = Glyph {
    paths: &["m6 9 6 6 6-6"],
    circles: &[],
};
const EQ: Glyph = Glyph {
    paths: &[
        "M21 4H14",
        "M10 4H3",
        "M21 12H12",
        "M8 12H3",
        "M21 20H16",
        "M12 20H3",
        "M14 2v4",
        "M8 10v4",
        "M16 18v4",
    ],
    circles: &[],
};
const LIST: Glyph = Glyph {
    paths: &["M8 6h13", "M8 12h13", "M8 18h13"],
    // Маркеры Lucide рисует точечными отрезками `M3 6h.01` с круглыми
    // наконечниками; egui рисует прямые — точки заменены кружками радиуса
    // в 1 единицу сетки (половина штриха Lucide).
    circles: &[
        (3.0, 6.0, 1.0, true),
        (3.0, 12.0, 1.0, true),
        (3.0, 18.0, 1.0, true),
    ],
};
const CLOCK: Glyph = Glyph {
    paths: &["M12 6v6l4 2"],
    circles: &[(12.0, 12.0, 10.0, false)],
};
const WARNING: Glyph = Glyph {
    paths: &[
        "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3",
        "M12 9v4",
    ],
    circles: &[(12.0, 17.0, 1.0, true)],
};
const FOLDER: Glyph = Glyph {
    paths: &[
        "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
    ],
    circles: &[],
};
const SELECT_ALL: Glyph = Glyph {
    paths: &[
        "m3 17 2 2 4-4",
        "m3 7 2 2 4-4",
        "M13 6h8",
        "M13 12h8",
        "M13 18h8",
    ],
    circles: &[],
};
const HELP: Glyph = Glyph {
    paths: &["M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"],
    circles: &[(12.0, 12.0, 10.0, false), (12.0, 17.0, 1.0, true)],
};

/// Нарисовать глиф в точке `center`.
///
/// `size` — полная высота глифа.
pub fn draw(ui: &egui::Ui, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let painter = ui.painter();
    // Штрих Lucide — 2 единицы сетки 24×24, масштабируется с иконкой
    // (`size / 12`; ADR-0030).
    let stroke = Stroke::new(size / 12.0, color);
    let glyph = match icon {
        Icon::Play => PLAY,
        Icon::Pause => PAUSE,
        Icon::Stop | Icon::Maximize => SQUARE,
        Icon::Prev => PREV,
        Icon::Next => NEXT,
        Icon::Shuffle => SHUFFLE,
        Icon::Repeat => REPEAT,
        Icon::Volume => VOLUME,
        Icon::VolumeMuted => VOLUME_MUTED,
        Icon::Search => SEARCH,
        Icon::Plus => PLUS,
        Icon::Minus | Icon::Minimize => MINUS,
        Icon::Close => CLOSE,
        Icon::Chevron => CHEVRON,
        Icon::Eq => EQ,
        Icon::List => LIST,
        Icon::Clock => CLOCK,
        Icon::Warning => WARNING,
        Icon::Folder => FOLDER,
        Icon::SelectAll => SELECT_ALL,
        Icon::Help => HELP,
    };
    let k = size / 24.0;
    for data in glyph.paths {
        for subpath in parse_path(data) {
            let points: Vec<Pos2> = subpath
                .points
                .iter()
                .map(|p| center + Vec2::new((p.x - 12.0) * k, (p.y - 12.0) * k))
                .collect();
            let shape = if subpath.closed {
                Shape::Path(PathShape::closed_line(points, stroke))
            } else {
                Shape::Path(PathShape::line(points, stroke))
            };
            painter.add(shape);
        }
    }
    for (cx, cy, r, filled) in glyph.circles {
        let c = center + Vec2::new((cx - 12.0) * k, (cy - 12.0) * k);
        if *filled {
            painter.circle_filled(c, r * k, color);
        } else {
            painter.circle_stroke(c, r * k, stroke);
        }
    }
}

/// Подпуть в координатах сетки 24×24.
struct SubPath {
    points: Vec<Pos2>,
    /// Путь замкнут командой `Z` — рисуется `closed_line`, стык на шве
    /// обрабатывается тесселятором.
    closed: bool,
}

/// Разобрать SVG-путь Lucide в ломаные сетки 24×24.
///
/// Поддержка — команды, которые встречаются в наборе: `M m L l H h V v
/// A a C c Q q Z z`. Повтор координат продолжает команду, а после `M`/`m`
/// читается как `L`/`l`. Дуги и кривые семплируются в ломаные: egui строит
/// `PathShape` только по точкам. Некорректный путь отдаёт то, что успело
/// разобраться, — паника в путях интерфейса запрещена.
fn parse_path(data: &str) -> Vec<SubPath> {
    let tokens = tokenize(data);
    let mut out = Vec::new();
    let mut cur: Vec<Pos2> = Vec::new();
    let mut closed = false;
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    let (mut sx, mut sy) = (0.0_f32, 0.0_f32);
    let mut cmd = ' ';
    let mut i = 0;
    while i < tokens.len() {
        if let Token::Cmd(c) = tokens[i] {
            if matches!(c, 'Z' | 'z') {
                // `Z`/`z` не имеет числовых аргументов и завершает текущий
                // подконтур немедленно: обработка здесь гарантирует замкнутость
                // треугольников/прямоугольников/динамика/папки (`PathShape::closed_line`).
                if !cur.is_empty() {
                    out.push(SubPath {
                        points: std::mem::take(&mut cur),
                        closed: true,
                    });
                }
                closed = false;
                (cx, cy) = (sx, sy);
                cmd = ' ';
            } else {
                cmd = c;
            }
            i += 1;
            continue;
        }
        if !matches!(tokens[i], Token::Num(_)) {
            i += 1;
            continue;
        }
        let number = |tokens: &[Token], i: &mut usize| -> Option<f32> {
            let value = match tokens.get(*i) {
                Some(Token::Num(value)) => *value,
                _ => f32::NAN,
            };
            *i += 1;
            value.is_finite().then_some(value)
        };
        let pair = |tokens: &[Token], i: &mut usize| -> Option<(f32, f32)> {
            let x = number(tokens, i)?;
            let y = number(tokens, i)?;
            Some((x, y))
        };
        match cmd {
            'M' | 'm' => {
                let Some((x, y)) = pair(&tokens, &mut i) else {
                    break;
                };
                if cmd == 'M' {
                    cx = x;
                    cy = y;
                } else {
                    cx += x;
                    cy += y;
                }
                if !cur.is_empty() {
                    out.push(SubPath {
                        points: std::mem::take(&mut cur),
                        closed,
                    });
                }
                closed = false;
                sx = cx;
                sy = cy;
                cur.push(Pos2::new(cx, cy));
                cmd = if cmd == 'M' { 'L' } else { 'l' };
            }
            'L' | 'l' => {
                let Some((x, y)) = pair(&tokens, &mut i) else {
                    break;
                };
                if cmd == 'L' {
                    cx = x;
                    cy = y;
                } else {
                    cx += x;
                    cy += y;
                }
                cur.push(Pos2::new(cx, cy));
            }
            'H' | 'h' => {
                let Some(x) = number(&tokens, &mut i) else {
                    break;
                };
                cx = if cmd == 'H' { x } else { cx + x };
                cur.push(Pos2::new(cx, cy));
            }
            'V' | 'v' => {
                let Some(y) = number(&tokens, &mut i) else {
                    break;
                };
                cy = if cmd == 'V' { y } else { cy + y };
                cur.push(Pos2::new(cx, cy));
            }
            'C' | 'c' => {
                let (Some((x1, y1)), Some((x2, y2)), Some((x, y))) = (
                    pair(&tokens, &mut i),
                    pair(&tokens, &mut i),
                    pair(&tokens, &mut i),
                ) else {
                    break;
                };
                let [p1, p2, p3] = relative(cmd == 'c', (cx, cy), [(x1, y1), (x2, y2), (x, y)]);
                cur.extend(cubic_points(Pos2::new(cx, cy), p1, p2, p3));
                cx = p3.x;
                cy = p3.y;
            }
            'Q' | 'q' => {
                let (Some((x1, y1)), Some((x, y))) = (pair(&tokens, &mut i), pair(&tokens, &mut i))
                else {
                    break;
                };
                let [p1, p2] = relative(cmd == 'q', (cx, cy), [(x1, y1), (x, y)]);
                cur.extend(quad_points(Pos2::new(cx, cy), p1, p2));
                cx = p2.x;
                cy = p2.y;
            }
            'A' | 'a' => {
                let Some((rx, ry)) = pair(&tokens, &mut i) else {
                    break;
                };
                let (Some(rotation), Some(large), Some(sweep), Some((x, y))) = (
                    number(&tokens, &mut i),
                    number(&tokens, &mut i),
                    number(&tokens, &mut i),
                    pair(&tokens, &mut i),
                ) else {
                    break;
                };
                let [end] = relative(cmd == 'a', (cx, cy), [(x, y)]);
                let start = Pos2::new(cx, cy);
                cur.extend(arc_points(start, rx, ry, rotation, large, sweep, end));
                cx = end.x;
                cy = end.y;
            }
            _ => {
                // Команда не из набора: пропускаем её координаты.
                i += 1;
            }
        }
    }
    if !cur.is_empty() {
        out.push(SubPath {
            points: cur,
            closed,
        });
    }
    out
}

/// Перевести пары координат в абсолютные точки, если команда относительная.
fn relative<const N: usize>(
    is_relative: bool,
    origin: (f32, f32),
    pairs: [(f32, f32); N],
) -> [Pos2; N] {
    pairs.map(|(x, y)| {
        if is_relative {
            Pos2::new(origin.0 + x, origin.1 + y)
        } else {
            Pos2::new(x, y)
        }
    })
}

/// Токен SVG-пути.
enum Token {
    Cmd(char),
    Num(f32),
}

/// Разбить строку пути на команды и числа.
///
/// Числа — грамматика набора Lucide: десятичные с точкой, со знаком и без
/// ведущего нуля (`.705`); экспоненты в наборе не встречаются.
fn tokenize(data: &str) -> Vec<Token> {
    let bytes = data.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'M' | b'm' | b'L' | b'l' | b'H' | b'h' | b'V' | b'v' | b'A' | b'a' | b'C' | b'c'
            | b'Q' | b'q' | b'Z' | b'z' => {
                out.push(Token::Cmd(bytes[i] as char));
                i += 1;
            }
            b' ' | b',' | b'\n' | b'\r' | b'\t' => i += 1,
            b'+' | b'-' | b'.' | b'0'..=b'9' => {
                let start = i;
                if bytes[i] == b'+' || bytes[i] == b'-' {
                    i += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i < bytes.len() && bytes[i] == b'.' {
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let value = data[start..i].parse::<f32>().unwrap_or(0.0);
                out.push(Token::Num(value));
            }
            _ => i += 1,
        }
    }
    out
}

/// Семплы кубической кривой Безье: 16 отрезков, стартовая точка уже в ломаной.
fn cubic_points(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2) -> Vec<Pos2> {
    const STEPS: usize = 16;
    (1..=STEPS)
        .map(|step| {
            let t = step as f32 / STEPS as f32;
            let a = (1.0 - t) * (1.0 - t) * (1.0 - t);
            let b = 3.0 * (1.0 - t) * (1.0 - t) * t;
            let c = 3.0 * (1.0 - t) * t * t;
            let d = t * t * t;
            Pos2::new(
                a * p0.x + b * p1.x + c * p2.x + d * p3.x,
                a * p0.y + b * p1.y + c * p2.y + d * p3.y,
            )
        })
        .collect()
}

/// Семплы квадратичной кривой Безье: 12 отрезков, стартовая точка уже в ломаной.
fn quad_points(p0: Pos2, p1: Pos2, p2: Pos2) -> Vec<Pos2> {
    const STEPS: usize = 12;
    (1..=STEPS)
        .map(|step| {
            let t = step as f32 / STEPS as f32;
            let a = (1.0 - t) * (1.0 - t);
            let b = 2.0 * (1.0 - t) * t;
            let c = t * t;
            Pos2::new(
                a * p0.x + b * p1.x + c * p2.x,
                a * p0.y + b * p1.y + c * p2.y,
            )
        })
        .collect()
}

/// Семплы эллиптической дуги из концевой параметризации (приложение F.6.5
/// спецификации SVG): шаг — не больше 5°, стартовая точка уже в ломаной.
fn arc_points(
    p0: Pos2,
    rx: f32,
    ry: f32,
    rotation_deg: f32,
    large: f32,
    sweep: f32,
    p1: Pos2,
) -> Vec<Pos2> {
    if rx <= 0.0 || ry <= 0.0 || (p0 - p1).length_sq() < f32::EPSILON {
        return vec![p1];
    }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    let phi = rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let (dx, dy) = ((p0.x - p1.x) / 2.0, (p0.y - p1.y) / 2.0);
    let x1 = cos_phi * dx + sin_phi * dy;
    let y1 = -sin_phi * dx + cos_phi * dy;
    // Коррекция радиусов: дуга, не проходящая через обе точки, растягивается.
    let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let denominator = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    if denominator <= 0.0 {
        return vec![p1];
    }
    let numerator = rx * rx * ry * ry - denominator;
    // Если флаг большой дуги не совпадает с направлением, коэффициент берётся
    // со знаком плюс, иначе — со знаком минус (F.6.5).
    let coef = (numerator / denominator)
        .max(0.0)
        .sqrt()
        .copysign(if large != sweep { 1.0 } else { -1.0 });
    let (cxp, cyp) = (coef * rx * y1 / ry, -coef * ry * x1 / rx);
    let center = Pos2::new(
        cos_phi * cxp - sin_phi * cyp + (p0.x + p1.x) / 2.0,
        sin_phi * cxp + cos_phi * cyp + (p0.y + p1.y) / 2.0,
    );
    let (ux, uy) = ((x1 - cxp) / rx, (y1 - cyp) / ry);
    let (vx, vy) = ((-x1 - cxp) / rx, (-y1 - cyp) / ry);
    let theta = uy.atan2(ux);
    let mut delta = vy.atan2(vx) - theta;
    if sweep >= 0.5 && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    if sweep < 0.5 && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    }
    let steps = ((delta.abs() / 5.0_f32.to_radians()).ceil() as usize).max(2);
    (1..=steps)
        .map(|step| {
            let t = theta + delta * step as f32 / steps as f32;
            let (sin_t, cos_t) = t.sin_cos();
            Pos2::new(
                center.x + rx * cos_t * cos_phi - ry * sin_t * sin_phi,
                center.y + rx * cos_t * sin_phi + ry * sin_t * cos_phi,
            )
        })
        .collect()
}
