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

def i_play(cv, cx, cy, s, col):
    cv.poly([(cx - s * 0.32, cy - s * 0.55), (cx - s * 0.32, cy + s * 0.55), (cx + s * 0.6, cy)], col)


def i_pause(cv, cx, cy, s, col):
    cv.rect((cx - s * 0.42, cy - s * 0.55, cx - s * 0.12, cy + s * 0.55), fill=col)
    cv.rect((cx + s * 0.12, cy - s * 0.55, cx + s * 0.42, cy + s * 0.55), fill=col)


def i_stop(cv, cx, cy, s, col):
    cv.rect((cx - s * 0.5, cy - s * 0.5, cx + s * 0.5, cy + s * 0.5), fill=col)


def i_prev(cv, cx, cy, s, col):
    cv.rect((cx - s * 0.62, cy - s * 0.55, cx - s * 0.45, cy + s * 0.55), fill=col)
    cv.poly([(cx + s * 0.5, cy - s * 0.55), (cx + s * 0.5, cy + s * 0.55), (cx - s * 0.4, cy)], col)


def i_next(cv, cx, cy, s, col):
    cv.rect((cx + s * 0.45, cy - s * 0.55, cx + s * 0.62, cy + s * 0.55), fill=col)
    cv.poly([(cx - s * 0.5, cy - s * 0.55), (cx - s * 0.5, cy + s * 0.55), (cx + s * 0.4, cy)], col)


def i_shuffle(cv, cx, cy, s, col):
    cv.line([(cx - s, cy - s * 0.55), (cx - s * 0.4, cy - s * 0.55), (cx + s * 0.3, cy + s * 0.55), (cx + s * 0.6, cy + s * 0.55)], col, 1.2)
    cv.poly([(cx + s * 0.55, cy + s * 0.15), (cx + s * 1.0, cy + s * 0.55), (cx + s * 0.55, cy + s * 0.95)], col)
    cv.line([(cx - s, cy + s * 0.55), (cx - s * 0.4, cy + s * 0.55), (cx + s * 0.3, cy - s * 0.55), (cx + s * 0.6, cy - s * 0.55)], col, 1.2)
    cv.poly([(cx + s * 0.55, cy - s * 0.95), (cx + s * 1.0, cy - s * 0.55), (cx + s * 0.55, cy - s * 0.15)], col)


def i_repeat(cv, cx, cy, s, col):
    cv.line([(cx - s * 0.75, cy + s * 0.15), (cx - s * 0.75, cy - s * 0.15),
             (cx - s * 0.40, cy - s * 0.50), (cx + s * 0.65, cy - s * 0.50)], col, 1.2)
    cv.poly([(cx + s * 0.55, cy - s * 0.85), (cx + s * 1.00, cy - s * 0.50),
             (cx + s * 0.55, cy - s * 0.15)], col)
    cv.line([(cx + s * 0.75, cy - s * 0.15), (cx + s * 0.75, cy + s * 0.15),
             (cx + s * 0.40, cy + s * 0.50), (cx - s * 0.65, cy + s * 0.50)], col, 1.2)
    cv.poly([(cx - s * 0.55, cy + s * 0.15), (cx - s * 1.00, cy + s * 0.50),
             (cx - s * 0.55, cy + s * 0.85)], col)


def i_volume(cv, cx, cy, s, col):
    cv.poly([(cx - s * 0.85, cy - s * 0.28), (cx - s * 0.45, cy - s * 0.28), (cx + s * 0.1, cy - s * 0.75),
             (cx + s * 0.1, cy + s * 0.75), (cx - s * 0.45, cy + s * 0.28), (cx - s * 0.85, cy + s * 0.28)], col)
    cv.arc((cx - s * 0.6, cy - s * 0.62, cx + s * 0.85, cy + s * 0.62), -55, 55, col, 1.2)


def i_search(cv, cx, cy, s, col):
    cv.circle(cx - s * 0.15, cy - s * 0.15, s * 0.5, outline=col, w=1.2)
    cv.line([(cx + s * 0.22, cy + s * 0.22), (cx + s * 0.7, cy + s * 0.7)], col, 1.2)


def i_eq(cv, cx, cy, s, col):
    for x, knob in ((-0.55, -0.20), (0.0, 0.25), (0.55, -0.35)):
        cv.line([(cx + x * s, cy - s * 0.6), (cx + x * s, cy + s * 0.6)], col, 1.2)
        cv.line([(cx + (x - 0.18) * s, cy + knob * s),
                 (cx + (x + 0.18) * s, cy + knob * s)], col, 1.2)


def i_list(cv, cx, cy, s, col):
    for y in (-0.45, 0.0, 0.45):
        cv.circle(cx - 0.75 * s, cy + y * s, 0.09 * s, fill=col)
        cv.line([(cx - 0.45 * s, cy + y * s), (cx + 0.75 * s, cy + y * s)], col, 1.2)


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

    # spectrum strip
    bx0, bx1 = x + 12, x + w - 12
    by0, by1 = y + 168, y + 194
    cv.rect((bx0, by0, bx1, by1), fill=c["surface_sunken"], r=3)
    n = 48
    inner = (bx1 - bx0) - 8
    bw = 4.0
    gap = (inner - n * bw) / (n - 1)
    for i in range(n):
        v = abs(math.sin(i * 0.55)) * 0.55 + abs(math.sin(i * 0.19 + 1.2)) * 0.45
        v = min(1.0, v * 0.92)
        bh = 3 + v * 15
        xx = bx0 + 4 + i * (bw + gap)
        col = c["accent"] if v > 0.62 else blend(c["accent"], c["surface_sunken"], 0.45)
        cv.rect((xx, by1 - 3 - bh, xx + bw, by1 - 3), fill=col, r=1)

    # seek
    sy = y + 206
    slider(cv, c, x + 12, x + w - 12, sy, 0.42)
    cv.text((x + 12, y + 218), "1:42", font("mono", 12), c["text_secondary"], "lm")
    cv.text((x + w - 12, y + 218), "4:07", font("mono", 12), c["text_muted"], "rm")

    # transport: единый блок из шести кнопок, круг play/pause — на оси окна
    # (x 210), громкость прижата вправо (docs/02-ui-spec.md, §2, P-8…P-15).
    my = y + 250
    i_shuffle(cv, x + 96, my, 9, c["text_muted"])
    i_repeat(cv, x + 134, my, 9, c["accent"])
    i_prev(cv, x + 172, my, 12, c["text_secondary"])
    cv.circle(x + 210, my, 20, fill=c["accent"])
    i_play(cv, x + 210, my, 12, c["on_accent"])
    i_stop(cv, x + 248, my, 12, c["text_secondary"])
    i_next(cv, x + 286, my, 12, c["text_secondary"])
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
    ("01", "Private Investigations", "6:46"),
    ("02", "Sultans of Swing", "5:47"),
    ("03", "Down to the Waterline", "4:10"),
    ("04", "Romeo and Juliet", "6:00"),
    ("05", "Tunnel of Love", "8:11"),
    ("06", "Telegraph Road", "14:20"),
    ("07", "Brothers in Arms", "6:59"),
]


def draw_playlist(cv, c, x, y, w, h):
    frame(cv, c, x, y, w, h, "ПЛЕЙЛИСТ")
    # search + counter
    cv.rect((x + 12, y + 37, x + 192, y + 61), fill=c["surface_sunken"], r=3)
    i_search(cv, x + 24, y + 49, 6, c["text_muted"])
    cv.text((x + 36, y + 49), "Поиск", font("regular", 12), c["text_muted"], "lm")
    cv.text((x + w - 12, y + 49), "128 треков · 8:42:19", font("mono", 11), c["text_muted"], "rm")

    # header
    hy = y + 74
    cv.text((x + 12, hy), "#", font("bold", 11), c["text_muted"], "lm", tracking=0.6)
    cv.text((x + 48, hy), "НАЗВАНИЕ", font("bold", 11), c["text_muted"], "lm", tracking=0.6)
    cv.text((x + w - 12, hy), "ДЛИТ.", font("bold", 11), c["text_muted"], "rm", tracking=0.6)
    cv.line([(x + 12, y + 86), (x + w - 12, y + 86)], c["divider"], 1)

    # rows
    ry = y + 88
    for i, (num, title, dur) in enumerate(PLAYLIST_ROWS):
        cy = ry + i * 24 + 12
        if i == 1:
            cv.rect((x + 6, cy - 10, x + w - 6, cy + 10), fill=c["selected"], r=3)
            cv.rect((x + 6, cy - 7, x + 8, cy + 7), fill=c["accent"], r=1)
            num_col, title_col = c["text_primary"], c["text_primary"]
        else:
            num_col, title_col = c["text_muted"], c["text_secondary"]
        cv.text((x + 30, cy), num, font("mono", 11), num_col, "rm")
        if i == 6:
            cv.text((x + 48, cy), title, font("regular", 13), c["text_muted"], "lm")
            cv.text((x + w - 14, cy), "нет файла", font("regular", 11), c["attention"], "rm")
        else:
            cv.text((x + 48, cy), title, font("regular", 13), title_col, "lm")
            cv.text((x + w - 14, cy), dur, font("mono", 11), c["text_muted"], "rm")

    # footer
    fy = y + h - 30
    cv.line([(x + 12, fy - 6), (x + w - 12, fy - 6)], c["divider"], 1)
    for label, bx, bw in (
        ("+ ФАЙЛ/ПАПКА", x + 12, 116),
        ("− ФАЙЛ", x + 134, 62),
        ("ВСЕ", x + 202, 44),
    ):
        cv.rect((bx, fy, bx + bw, fy + 20), outline=c["border"], r=3)
        cv.text((bx + bw / 2, fy + 10), label, font("bold", 11), c["text_secondary"], "mm", tracking=0.6)

    cv.text((x + w - 40, fy + 10), "1:42 / 4:07", font("mono", 11), c["text_muted"], "rm")
    cv.circle(x + w - 20, fy + 10, 10, fill=c["accent"])
    i_play(cv, x + w - 20, fy + 10, 5.5, c["on_accent"])


def build(c, path):
    pad = 24
    PW, PH = 420, 280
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
