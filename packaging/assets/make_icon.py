"""Генератор иконки GladPlayer (M5-4, D9).

Рисует заглушку «тёмный квадрат с глифом play» из палитры
`design/tokens.json` и сохраняет все форматы для упаковки:

- `icon.png` 512×512 — окно и AppImage;
- `icon.ico` — Windows;
- `icon.icns` — macOS;
- `icon.rgba` — 64×64 RGBA без заголовка для окна egui;
- `icons/hicolor/<size>/apps/gladplayer.png` — `.deb`.

Нужен Pillow (как у `design/make_mockup.py`); сеть не используется.
Запуск из любого каталога: `python packaging/assets/make_icon.py`.
"""

from __future__ import annotations

import io
import json
import struct
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
TOKENS = ROOT / "design" / "tokens.json"

SIZES = (512, 256, 128, 64, 48, 32, 16)
ICO_SIZES = ((16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256))
ICNS_TYPES = {
    16: b"icp4",
    32: b"icp5",
    64: b"icp6",
    128: b"ic07",
    256: b"ic08",
    512: b"ic09",
}
WINDOW_SIZE = 64
SUPERSAMPLE = 4


def color(name: str) -> tuple[int, int, int, int]:
    """Цвет тёмной темы из design/tokens.json в RGBA."""
    tokens = json.loads(TOKENS.read_text(encoding="utf-8"))
    value = tokens["color"]["dark"][name].lstrip("#")
    red, green, blue = (int(value[index : index + 2], 16) for index in (0, 2, 4))
    return (red, green, blue, 255)


def render(
    size: int,
    surface: tuple[int, int, int, int],
    accent: tuple[int, int, int, int],
) -> Image.Image:
    """Нарисовать заглушку иконки заданного размера с суперсэмплингом."""
    big = size * SUPERSAMPLE
    image = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle(
        (0, 0, big - 1, big - 1),
        radius=round(big * 0.22),
        fill=surface,
    )
    # Треугольник play чуть сдвинут вправо — оптический центр.
    draw.polygon(
        [
            (round(big * 0.38), round(big * 0.27)),
            (round(big * 0.72), round(big * 0.50)),
            (round(big * 0.38), round(big * 0.73)),
        ],
        fill=accent,
    )
    return image.resize((size, size), Image.Resampling.LANCZOS)


def write_icns(path: Path, images: dict[int, Image.Image]) -> None:
    """Собрать .icns из PNG-чанков (icp4/icp5/icp6/ic07/ic08/ic09)."""
    chunks = []
    for size, icon_type in ICNS_TYPES.items():
        buffer = io.BytesIO()
        images[size].save(buffer, format="PNG")
        data = buffer.getvalue()
        chunks.append(icon_type + struct.pack(">I", len(data) + 8) + data)
    body = b"".join(chunks)
    path.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)


def main() -> None:
    surface = color("surface")
    accent = color("accent")
    images = {size: render(size, surface, accent) for size in SIZES}

    images[512].save(HERE / "icon.png", format="PNG")
    images[512].save(HERE / "icon.ico", format="ICO", sizes=ICO_SIZES)
    write_icns(HERE / "icon.icns", images)
    (HERE / "icon.rgba").write_bytes(images[WINDOW_SIZE].tobytes())

    for size, image in images.items():
        target = HERE / "icons" / "hicolor" / f"{size}x{size}" / "apps"
        target.mkdir(parents=True, exist_ok=True)
        image.save(target / "gladplayer.png", format="PNG")

    print(
        "make_icon: готово — icon.png, icon.ico, icon.icns, icon.rgba, icons/hicolor"
    )


if __name__ == "__main__":
    main()
