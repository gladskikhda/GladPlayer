#!/usr/bin/env python3
"""Mockup generator: Winamp functional skeleton rendered with the neutral token palette.

Источник истины для макета: правка дизайна = правка этого скрипта
(см. `docs/02-ui-spec.md`, README раздел «Дизайн»).

Запуск:
    python3 design/make_mockup.py [каталог-вывода]

Каталог вывода по умолчанию — каталог самого скрипта (`design/`).
Шрифты ищутся в порядке: `$SLATE_FONT_DIR` → `design/fonts/` (вендоренные
DejaVu) → системные DejaVu (Linux) → системные шрифты ОС (fallback).
Эталонные PNG в репозитории собраны DejaVu; на машине без DejaVu картинка
совпадёт по геометрии, но не по начертанию.
"""
from PIL import Image, ImageDraw, ImageFont
import math
import os
import sys
from pathlib import Path

S = 2

HERE = Path(__file__).resolve().parent
OUT = HERE

# Логическая роль шрифта -> кандидаты (первый найденный и используется).
FONT_CANDIDATES = {
    "regular": ["DejaVuSans.ttf", "Arial.ttf", "arial.ttf", "Helvetica.ttc", "LiberationSans-Regular.ttf"],
    "bold": ["DejaVuSans-Bold.ttf", "Arial_Bold.ttf", "arialbd.ttf", "Helvetica.ttc", "LiberationSans-Bold.ttf"],
    "mono": ["DejaVuSansMono.ttf", "Consola.ttf", "consola.ttf", "Menlo.ttc", "LiberationMono-Regular.ttf"],
    "mono_bold": ["DejaVuSansMono-Bold.ttf", "Consola_Bold.ttf", "consolab.ttf", "Menlo.ttc", "LiberationMono-Bold.ttf"],
}

FONT_DIR_CANDIDATES = [
    HERE / "fonts",
    Path("/usr/share/fonts/truetype/dejavu"),
    Path("/usr/share/fonts/dejavu"),
    Path("/usr/share/fonts/TTF"),
    Path("/Library/Fonts"),
    Path("/System/Library/Fonts"),
    Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts",
]

_cache = {}


def font_dir():
    """Каталог со шрифтами: первая папка, где нашёлся хотя бы один файл."""
    override = os.environ.get("SLATE_FONT_DIR")
    dirs = ([Path(override)] if override else []) + FONT_DIR_CANDIDATES
    for directory in dirs:
        if not directory.is_dir():
            continue
        for names in FONT_CANDIDATES.values():
            for name in names:
                if (directory / name).is_file():
                    return directory
    return None


def font(role, size):
    key = (role, round(size, 2))
    if key not in _cache:
        directory = font_dir()
        if directory is None:
            raise SystemExit(
                "Шрифты не найдены. Укажите каталог через SLATE_FONT_DIR "
                "или положите DejaVu в design/fonts/."
            )
        names = FONT_CANDIDATES[role]
        path = next((directory / name for name in names if (directory / name).is_file()), None)
        if path is None:
            raise SystemExit(f"Шрифт для роли {role} не найден в {directory}")
        _cache[key] = ImageFont.truetype(str(path), max(1, int(round(size * S))))
    return _cache[key]


def hex2rgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


def blend(a, b, t):
    x, y = hex2rgb(a), hex2rgb(b)
    return "#%02x%02x%02x" % tuple(int(round(x[i] + (y[i] - x[i]) * t)) for i in range(3))


DARK = dict(
    background="#1c1c1c", surface="#242424", surface_alt="#2b2b2b", surface_sunken="#161616",
    divider="#333333", border="#3d3d3d",
    text_primary="#ececec", text_secondary="#b4b4b4", text_muted="#7a7a7a",
    accent="#b0b0b0", selected="#333333", attention="#EF6C00",
    card_surface="#2f2f2f", panel_header="#232323", on_accent="#1c1c1c",
)
LIGHT = dict(
    background="#f2f2f2", surface="#fafafa", surface_alt="#ffffff", surface_sunken="#e8e8e8",
    divider="#dcdcdc", border="#cfcfcf",
    text_primary="#1a1a1a", text_secondary="#4a4a4a", text_muted="#8c8c8c",
    accent="#4a4a4a", selected="#e2e2e2", attention="#EF6C00",
    card_surface="#ffffff", panel_header="#f6f7f9", on_accent="#ffffff",
)


class CV:
    def __init__(self, draw):
        self.d = draw

    def rect(self, box, fill=None, outline=None, w=1, r=0):
        x0, y0, x1, y1 = [v * S for v in box]
        if x1 < x0:
            x0, x1 = x1, x0
        if y1 < y0:
            y0, y1 = y1, y0
        ow = int(round(w * S)) if outline else 0
        if r:
            self.d.rounded_rectangle((x0, y0, x1, y1), radius=r * S, fill=fill,
                                     outline=outline, width=ow)
        else:
            self.d.rectangle((x0, y0, x1, y1), fill=fill, outline=outline, width=ow)

    def line(self, pts, fill, w=1):
        self.d.line([(p[0] * S, p[1] * S) for p in pts], fill=fill,
                    width=max(1, int(round(w * S))))

    def poly(self, pts, fill):
        self.d.polygon([(p[0] * S, p[1] * S) for p in pts], fill=fill)

    def circle(self, cx, cy, r, fill=None, outline=None, w=1):
        self.d.ellipse(((cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S),
                       fill=fill, outline=outline,
                       width=max(1, int(round(w * S))) if outline else 0)

    def arc(self, box, start, end, fill, w=1):
        x0, y0, x1, y1 = [v * S for v in box]
        self.d.arc((x0, y0, x1, y1), start, end, fill=fill,
                   width=max(1, int(round(w * S))))

    def text(self, xy, s, f, fill, anchor="lm", tracking=0.0):
        if tracking:
            x, y = xy
            # С трекингом текст рисуется по глифам, поэтому якорь применяем
            # вручную: иначе подписи, выровненные по центру или правому
            # краю, наезжают на соседние элементы.
            h_anchor = anchor[0]
            v_anchor = anchor[1] if len(anchor) > 1 else "m"
            width = sum(self.d.textlength(ch, font=f) for ch in s) / S + tracking * max(0, len(s) - 1)
            if h_anchor == "m":
                x -= width / 2
            elif h_anchor == "r":
                x -= width
            for ch in s:
                self.d.text((x * S, y * S), ch, font=f, fill=fill, anchor="l" + v_anchor)
                x += self.d.textlength(ch, font=f) / S + tracking
        else:
            self.d.text((xy[0] * S, xy[1] * S), s, font=f, fill=fill, anchor=anchor)


# ---------------------------------------------------------------- icons

# Геометрия глифов — набор Lucide (lucide.dev, лицензия ISC, ревизия
# 0.525.0; ADR-0030): те же пути на сетке 24×24, что и в
# `ui/src/widgets/icons.rs`. Штрих масштабируется с сеткой — 2 единицы на
# 24; в вызовах `s` означает половину размера глифа, поэтому штрих `s / 6`.
#
# Разбор путей — минимальный, под команды набора Lucide:
# `M m L l H h V v A a C c Q q Z z`; дуги и кривые семплируются в ломаные.

LUCIDE = {
    "play": (["M6 3 20 12 6 21z"], []),
    "pause": (["M6 4h4v16H6z", "M14 4h4v16h-4z"], []),
    "square": (["M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"], []),
    "skip-back": (["M19 20 9 12 19 4z", "M5 19V5"], []),
    "skip-forward": (["M5 4 15 12 5 20z", "M19 5v14"], []),
    "shuffle": (["m18 14 4 4-4 4", "m18 2 4 4-4 4",
                 "M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22",
                 "M2 6h1.972a4 4 0 0 1 3.6 2.2",
                 "M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45"], []),
    "repeat": (["m17 2 4 4-4 4", "M3 11v-1a4 4 0 0 1 4-4h14",
                "m7 22-4-4 4-4", "M21 13v1a4 4 0 0 1-4 4H3"], []),
    "volume-2": (["M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z",
                  "M16 9a5 5 0 0 1 0 6",
                  "M19.364 18.364a9 9 0 0 0 0-12.728"], []),
    "search": (["m21 21-4.34-4.34"], [(11, 11, 8, False)]),
    "sliders-horizontal": (["M21 4H14", "M10 4H3", "M21 12H12", "M8 12H3",
                            "M21 20H16", "M12 20H3", "M14 2v4", "M8 10v4",
                            "M16 18v4"], []),
    "list": (["M8 6h13", "M8 12h13", "M8 18h13"],
             [(3, 6, 1, True), (3, 12, 1, True), (3, 18, 1, True)]),
    "plus": (["M5 12h14", "M12 5v14"], []),
    "minus": (["M5 12h14"], []),
    "x": (["M18 6 6 18", "m6 6 12 12"], []),
    "list-checks": (["m3 17 2 2 4-4", "m3 7 2 2 4-4",
                     "M13 6h8", "M13 12h8", "M13 18h8"], []),
}


def _path_tokens(d):
    tokens = []
    i = 0
    while i < len(d):
        ch = d[i]
        if ch in "MmLlHhVvAaCcqZz":
            tokens.append(("cmd", ch))
            i += 1
        elif ch in " ,\n\t":
            i += 1
        elif ch in "+-." or ch.isdigit():
            start = i
            if ch in "+-":
                i += 1
            while i < len(d) and d[i].isdigit():
                i += 1
            if i < len(d) and d[i] == ".":
                i += 1
                while i < len(d) and d[i].isdigit():
                    i += 1
            tokens.append(("num", float(d[start:i])))
        else:
            i += 1
    return tokens


def _arc_points(p0, rx, ry, rot, large, sweep, p1):
    # Концевая параметризация эллиптической дуги (приложение F.6.5 SVG).
    if rx <= 0 or ry <= 0 or (abs(p0[0] - p1[0]) < 1e-9 and abs(p0[1] - p1[1]) < 1e-9):
        return [p1]
    phi = math.radians(rot)
    sp, cp = math.sin(phi), math.cos(phi)
    dx, dy = (p0[0] - p1[0]) / 2.0, (p0[1] - p1[1]) / 2.0
    x1 = cp * dx + sp * dy
    y1 = -sp * dx + cp * dy
    lam = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry)
    if lam > 1.0:
        r = math.sqrt(lam)
        rx, ry = rx * r, ry * r
    denom = rx * rx * y1 * y1 + ry * ry * x1 * x1
    if denom <= 0.0:
        return [p1]
    coef = math.sqrt(max(0.0, (rx * rx * ry * ry - denom) / denom))
    coef = -coef if large == sweep else coef
    cxp, cyp = coef * rx * y1 / ry, -coef * ry * x1 / rx
    cx = cp * cxp - sp * cyp + (p0[0] + p1[0]) / 2.0
    cy = sp * cxp + cp * cyp + (p0[1] + p1[1]) / 2.0
    theta = math.atan2((y1 - cyp) / ry, (x1 - cxp) / rx)
    delta = math.atan2((-y1 - cyp) / ry, (-x1 - cxp) / rx) - theta
    if sweep >= 0.5 and delta < 0.0:
        delta += 2 * math.pi
    if sweep < 0.5 and delta > 0.0:
        delta -= 2 * math.pi
    steps = max(2, math.ceil(abs(delta) / math.radians(5)))
    points = []
    for step in range(1, steps + 1):
        t = theta + delta * step / steps
        points.append((cx + rx * math.cos(t) * cp - ry * math.sin(t) * sp,
                       cy + rx * math.cos(t) * sp + ry * math.sin(t) * cp))
    return points


def _parse_path(d):
    tokens = _path_tokens(d)
    out, cur = [], []
    closed = False
    cx = cy = sx = sy = 0.0
    cmd = ""
    i = 0

    def num():
        nonlocal i
        if i < len(tokens) and tokens[i][0] == "num":
            value = tokens[i][1]
            i += 1
            return value
        return None

    def pair():
        x, y = num(), num()
        return (x, y) if x is not None and y is not None else None

    while i < len(tokens):
        kind = tokens[i][0]
        if kind == "cmd":
            cmd = tokens[i][1]
            i += 1
            continue
        rel = cmd.islower()
        if cmd in ("M", "m"):
            p = pair()
            if p is None:
                break
            x, y = p
            if cur:
                out.append((cur, closed))
                cur, closed = [], False
            cx, cy = (cx + x, cy + y) if rel else (x, y)
            sx, sy = cx, cy
            cur.append((cx, cy))
            cmd = "l" if rel else "L"
        elif cmd in ("L", "l"):
            p = pair()
            if p is None:
                break
            x, y = p
            cx, cy = (cx + x, cy + y) if rel else (x, y)
            cur.append((cx, cy))
        elif cmd in ("H", "h"):
            x = num()
            if x is None:
                break
            cx = cx + x if rel else x
            cur.append((cx, cy))
        elif cmd in ("V", "v"):
            y = num()
            if y is None:
                break
            cy = cy + y if rel else y
            cur.append((cx, cy))
        elif cmd in ("C", "c"):
            p, q, r = pair(), pair(), pair()
            if p is None or q is None or r is None:
                break
            p1 = (cx + p[0], cy + p[1]) if rel else p
            p2 = (cx + q[0], cy + q[1]) if rel else q
            p3 = (cx + r[0], cy + r[1]) if rel else r
            for step in range(1, 17):
                t = step / 16.0
                a = (1 - t) ** 3
                b = 3 * (1 - t) ** 2 * t
                c = 3 * (1 - t) * t * t
                dd = t ** 3
                cur.append((a * cx + b * p1[0] + c * p2[0] + dd * p3[0],
                            a * cy + b * p1[1] + c * p2[1] + dd * p3[1]))
            cx, cy = p3
        elif cmd in ("Q", "q"):
            p, r = pair(), pair()
            if p is None or r is None:
                break
            p1 = (cx + p[0], cy + p[1]) if rel else p
            p2 = (cx + r[0], cy + r[1]) if rel else r
            for step in range(1, 13):
                t = step / 12.0
                a = (1 - t) ** 2
                b = 2 * (1 - t) * t
                c = t * t
                cur.append((a * cx + b * p1[0] + c * p2[0],
                            a * cy + b * p1[1] + c * p2[1]))
            cx, cy = p2
        elif cmd in ("A", "a"):
            p, rot, large, sweep, r = pair(), num(), num(), num(), pair()
            if p is None or None in (rot, large, sweep) or r is None:
                break
            p1 = (cx + r[0], cy + r[1]) if rel else r
            cur.extend(_arc_points((cx, cy), p[0], p[1], rot, large, sweep, p1))
            cx, cy = p1
        elif cmd in ("Z", "z"):
            if cur:
                out.append((cur, True))
                cur, closed = [], False
            cx, cy = sx, sy
            i += 1
        else:
            i += 1
    if cur:
        out.append((cur, closed))
    return out


def lucide(cv, cx, cy, s, col, name):
    paths, circles = LUCIDE[name]
    k = s / 12.0
    w = s / 6.0
    for d in paths:
        for points, closed in _parse_path(d):
            pts = [(cx + (x - 12) * k, cy + (y - 12) * k) for x, y in points]
            if closed:
                pts.append(pts[0])
            cv.line(pts, col, w)
    for gx, gy, r, filled in circles:
        if filled:
            cv.circle(cx + (gx - 12) * k, cy + (gy - 12) * k, r * k, fill=col)
        else:
            cv.circle(cx + (gx - 12) * k, cy + (gy - 12) * k, r * k, outline=col, w=w)


def i_play(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "play")


def i_pause(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "pause")


def i_stop(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "square")


def i_prev(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "skip-back")


def i_next(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "skip-forward")


def i_shuffle(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "shuffle")


def i_repeat(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "repeat")


def i_volume(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "volume-2")


def i_search(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "search")


def i_eq(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "sliders-horizontal")


def i_list(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "list")


def i_plus(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "plus")


def i_minus(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "minus")


def i_select_all(cv, cx, cy, s, col):
    lucide(cv, cx, cy, s, col, "list-checks")


# ---------------------------------------------------------------- chrome

def frame(cv, c, x, y, w, h, title):
    # Углы прямые: клиентская область frameless-окна непрозрачна, и
    # скругление оставило бы неокрашенные углы — чёрные точки (ADR-0018).
    cv.rect((x, y, x + w, y + h), fill=c["surface"], outline=c["border"])
    cv.rect((x + 1, y + 1, x + w - 1, y + 29), fill=c["panel_header"])
    cv.rect((x + 1, y + 24, x + w - 1, y + 29), fill=c["panel_header"])
    cv.line([(x + 1, y + 29), (x + w - 1, y + 29)], c["divider"], 1)
    # drag grip
    for i in range(3):
        for j in range(2):
            cv.circle(x + 12 + i * 4, y + 12 + j * 5, 0.9, fill=c["text_muted"])
    # Титул окна рисуется обычным начертанием — так же, как в рамке
    # приложения (ui/src/widgets/frame.rs); полужирным идут подписи
    # колонок, кнопок и название трека.
    cv.text((x + 30, y + 15), title, font("regular", 11), c["text_muted"], "lm", tracking=0.6)
    # window buttons
    cv.line([(x + w - 56, y + 15), (x + w - 46, y + 15)], c["text_muted"], 1.2)
    cv.rect((x + w - 36, y + 10.5, x + w - 27, y + 19.5), outline=c["text_muted"], w=1.2, r=1)
    cv.line([(x + w - 19, y + 10.5), (x + w - 10, y + 19.5)], c["text_muted"], 1.2)
    cv.line([(x + w - 10, y + 10.5), (x + w - 19, y + 19.5)], c["text_muted"], 1.2)


def slider(cv, c, x0, x1, y, pos, h=3):
    cv.rect((x0, y - h / 2, x1, y + h / 2), fill=c["divider"], r=h / 2)
    xp = x0 + (x1 - x0) * pos
    cv.rect((x0, y - h / 2, xp, y + h / 2), fill=c["accent"], r=h / 2)
    cv.circle(xp, y, 4.2, fill=c["accent"])
    cv.circle(xp, y, 1.6, fill=c["surface"])


# ---------------------------------------------------------------- windows

def draw_player(cv, c, x, y, w, h):
    frame(cv, c, x, y, w, h, "ПЛЕЕР")
    # cover placeholder (app logo): обложка по высоте блока метаданных
    # (M5-R2, docs/02-ui-spec.md §2, P-16…P-20)
    cv.rect((x + 12, y + 42, x + 92, y + 122), fill=c["surface_sunken"], r=3)
    cv.circle(x + 52, y + 82, 20, fill=c["surface"])
    i_play(cv, x + 52, y + 82, 11, c["accent"])
    # now playing
    cv.text((x + 104, y + 50), "Sultans of Swing", font("bold", 16), c["text_primary"], "lm")
    cv.text((x + 104, y + 72), "Dire Straits", font("regular", 14), c["text_secondary"], "lm")
    cv.text((x + 104, y + 94), "Alchemy Live", font("regular", 14), c["text_secondary"], "lm")
    cv.text((x + 104, y + 116), "FLAC, 44.1 kHz, 320 kbps, Stereo", font("regular", 12), c["text_secondary"], "lm")
    # panel buttons
    i_eq(cv, x + 396, y + 54, 9, c["text_primary"])
    i_list(cv, x + 396, y + 90, 9, c["text_primary"])

    # spectrum strip: подложки нет — столбики прямо на surface (M5-R5)
    bx0, bx1 = x + 12, x + w - 12
    by1 = y + 161
    n = 48
    inner = bx1 - bx0
    bw = 4.0
    gap = (inner - n * bw) / (n - 1)
    for i in range(n):
        v = abs(math.sin(i * 0.55)) * 0.55 + abs(math.sin(i * 0.19 + 1.2)) * 0.45
        v = min(1.0, v * 0.92)
        bh = 3 + v * 15
        xx = bx0 + i * (bw + gap)
        col = c["accent"] if v > 0.62 else blend(c["accent"], c["surface"], 0.45)
        cv.rect((xx, by1 - bh, xx + bw, by1), fill=col, r=1)

    # seek
    sy = y + 173
    slider(cv, c, x + 12, x + w - 12, sy, 0.42)
    cv.text((x + 12, y + 185), "1:42", font("mono", 12), c["text_secondary"], "lm")
    cv.text((x + w - 12, y + 185), "4:07", font("mono", 12), c["text_muted"], "rm")

    # transport: слева — shuffle/repeat (отступ 12 px, шаг 28), по центру
    # окна (x 146..274, ось 210) — prev/play/stop/next с одинаковым
    # визуальным зазором 12 px, справа — громкость (docs/02-ui-spec.md, §2, P-8…P-15).
    my = y + 217
    i_shuffle(cv, x + 21, my, 9, c["text_muted"])
    i_repeat(cv, x + 49, my, 9, c["accent"])
    # Точка активного повтора — как у shuffle (M5-R6)
    cv.circle(x + 49, my + 10, 1, fill=c["accent"])
    i_prev(cv, x + 154, my, 12, c["text_secondary"])
    cv.circle(x + 194, my, 20, fill=c["accent"])
    i_play(cv, x + 194, my, 12, c["on_accent"])
    i_stop(cv, x + 236, my, 12, c["text_secondary"])
    i_next(cv, x + 266, my, 12, c["text_secondary"])
    i_volume(cv, x + 320, my, 12, c["text_muted"])
    slider(cv, c, x + 336, x + w - 12, my, 0.68)


def draw_eq(cv, c, x, y, w, h):
    frame(cv, c, x, y, w, h, "ЭКВАЛАЙЗЕР")
    oy = y + 41
    cv.rect((x + 12, oy - 10, x + 52, oy + 10), fill=c["accent"], r=3)
    cv.text((x + 32, oy), "ON", font("bold", 11), c["on_accent"], "mm", tracking=0.6)
    cv.rect((x + 58, oy - 10, x + 110, oy + 10), outline=c["border"], r=3)
    cv.text((x + 84, oy), "AUTO", font("bold", 11), c["text_muted"], "mm", tracking=0.6)
    cv.rect((x + 118, oy - 10, x + 238, oy + 10), fill=c["surface_sunken"], r=3)
    cv.text((x + 128, oy), "Flat", font("regular", 12), c["text_primary"], "lm")
    cv.line([(x + 220, oy - 2), (x + 224, oy + 2), (x + 228, oy - 2)], c["text_muted"], 1.2)
    cv.text((x + w - 12, oy), "СБРОС", font("bold", 11), c["text_muted"], "rm", tracking=0.6)

    g_top, g_bot = y + 70, y + 142
    g_mid = (g_top + g_bot) / 2
    half = (g_bot - g_top) / 2
    # dB ladder
    for lbl, dy in (("+20", g_top), ("0", g_mid), ("−20", g_bot)):
        cv.text((x + 12, dy), lbl, font("mono", 11), c["text_muted"], "lm")
    # grid
    for v in (20, 10, 0, -10, -20):
        gy = g_mid - v / 20 * half
        for k in range(0, 10):
            gx = x + 74 + k * 36
            cv.circle(gx, gy, 0.7, fill=blend(c["divider"], c["surface"], 0.35))

    pre_x = x + 46
    cv.line([(x + 60, g_top - 4), (x + 60, g_bot + 4)], c["divider"], 1)

    def band(cx, val):
        ty = g_mid - (val / 20.0) * half
        cv.rect((cx - 1.5, g_top, cx + 1.5, g_bot), fill=c["divider"], r=1.5)
        cv.rect((cx - 1.5, ty, cx + 1.5, g_bot), fill=blend(c["accent"], c["surface"], 0.45), r=1.5)
        cv.rect((cx - 6, ty - 2.5, cx + 6, ty + 2.5), fill=c["accent"], r=2)

    band(pre_x, 0)
    cv.text((pre_x, y + 152), "PRE", font("mono", 11), c["text_muted"], "mm")
    freqs = ["60", "170", "310", "600", "1K", "3K", "6K", "12K", "14K", "16K"]
    vals = [-1, 3, 5.5, 4, 1, -1.5, 1.5, 4.5, 6, 2.5]
    for i, (f, v) in enumerate(zip(freqs, vals)):
        cx = x + 74 + i * 36
        band(cx, v)
        cv.text((cx, y + 152), f, font("mono", 11), c["text_muted"], "mm")

    cv.text((x + 12, y + 174), "10 полос · ±20 дБ · 44.1 кГц", font("regular", 11), c["text_muted"], "lm")


PLAYLIST_ROWS = [
    ("01", "Dire Straits", "Private Investigations", "6:46", "Alchemy Live"),
    ("02", "Dire Straits", "Sultans of Swing", "5:47", "Communiqué"),
    ("03", "Dire Straits", "Down to the Waterline", "4:10", "Dire Straits"),
    ("04", "Dire Straits", "Romeo and Juliet", "6:00", "Alchemy Live"),
    ("05", "Dire Straits", "Tunnel of Love", "8:11", "Alchemy Live"),
]


def draw_playlist(cv, c, x, y, w, h):
    frame(cv, c, x, y, w, h, "ПЛЕЙЛИСТ")
    # Строки: шапки нет — список начинается сразу под титульной полосой
    # (M5-R10, docs/02-ui-spec.md §4, L-1). Строка двухстрочная: строка 1 —
    # номер, «Исполнитель — Название», длительность у правого края; строка 2 —
    # альбом. Высота строки 36 (плотно), центры строк 1/2 — 11 и 26 от верха.
    ry = y + 31
    row_h = 36
    for i, (num, artist, title, dur, album) in enumerate(PLAYLIST_ROWS):
        top = ry + i * row_h
        cy1, cy2, cy = top + 11, top + 26, top + row_h / 2
        if i == 1:
            cv.rect((x + 6, top + 2, x + w - 6, top + row_h - 2), fill=c["selected"], r=3)
            cv.rect((x + 6, cy - 7, x + 8, cy + 7), fill=c["accent"], r=1)
            num_col, line1_col = c["text_primary"], c["text_primary"]
        else:
            num_col, line1_col = c["text_muted"], c["text_secondary"]
        cv.text((x + 30, cy1), num, font("mono", 11), num_col, "rm")
        cv.text((x + 48, cy1), f"{artist} — {title}", font("regular", 13), line1_col, "lm")
        cv.text((x + 48, cy2), album, font("regular", 12), c["text_muted"], "lm")
        if i == 4:
            cv.text((x + w - 14, cy1), "нет файла", font("regular", 11), c["attention"], "rm")
        else:
            cv.text((x + w - 14, cy1), dur, font("mono", 11), c["text_muted"], "rm")

    # Подвал: разделитель, счётчик над ним по центру, поиск и значки
    # «добавить / удалить / выделить всё» (L-2…L-5). Значки прижаты к правому
    # краю: хит-зоны 24 px, правый край последней — w-8, зазор до края равен
    # нижнему (M5-R11).
    cv.line([(x + 12, y + h - 50), (x + w - 12, y + h - 50)], c["divider"], 1)
    cv.text((x + w / 2, y + h - 40), "128 треков · 8:42:19", font("mono", 11), c["text_muted"], "mm")

    fy = y + h - 32
    fmid = y + h - 20
    cv.rect((x + 12, fy, x + 192, fy + 24), fill=c["surface_sunken"], r=3)
    i_search(cv, x + 24, fmid, 6, c["text_muted"])
    cv.text((x + 36, fmid), "Поиск", font("regular", 12), c["text_muted"], "lm")
    i_plus(cv, x + w - 76, fmid, 8, c["text_secondary"])
    i_minus(cv, x + w - 48, fmid, 8, c["text_secondary"])
    i_select_all(cv, x + w - 20, fmid, 8, c["text_secondary"])


def build(c, path):
    pad = 24
    PW, PH = 420, 250  # M5-R4: высота окна 250
    EW, EH = 420, 190
    LW, LH = 420, 292
    gap = 8
    W = PW + pad * 2
    H = pad * 2 + PH + EH + LH + gap * 2
    img = Image.new("RGB", (W * S, H * S), c["background"])
    cv = CV(ImageDraw.Draw(img))
    draw_player(cv, c, pad, pad, PW, PH)
    draw_eq(cv, c, pad, pad + PH + gap, EW, EH)
    draw_playlist(cv, c, pad, pad + PH + gap + EH + gap, LW, LH)
    img.save(path)
    print("wrote", path, img.size)


if __name__ == "__main__":
    out_dir = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else OUT
    out_dir.mkdir(parents=True, exist_ok=True)
    build(DARK, str(out_dir / "mockup_dark.png"))
    build(LIGHT, str(out_dir / "mockup_light.png"))
