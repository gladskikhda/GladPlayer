"""Сборка производных растровых файлов из финальной иконки GladPlayer.

Исходные финальные ассеты (подготовлены владельцем):

- `GladPlayer.svg`, `macOS.svg`, `Windows.svg` — векторные исходники
  (масштабы 1.00 / 0.88 / 1.04 соответственно);
- `icon.icns` — macOS (сетка ≈828/1024, стандартный размер для Dock);
- `icon.ico` — Windows (16…256 px, масштаб 1.04).

Скрипт пересобирает из `icon.icns` производные файлы:

- `icon.png` 512×512 — AppImage и общие нужды;
- `icon_macos.rgba` — 256×256 RGBA без заголовка (окно/Dock на macOS вне бандла);
- `icons/hicolor/{512,256,128}/apps/gladplayer.png` — `.deb` и AppImage.

Мелкие размеры (`64/48/32/16` в `icons/hicolor/` и `icon.rgba`) берутся
напрямую из оптимизированных растров архива и этим скриптом не затираются.

Нужен Pillow; сеть не используется.
Запуск из любого каталога: `python3 packaging/assets/make_icon.py`.
"""

from __future__ import annotations

import io
import struct
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
ICNS_PATH = HERE / "icon.icns"
MACOS_SCALE = 0.88


def read_icns_chunks(path: Path) -> dict[bytes, bytes]:
    """Прочитать PNG-чанки из `.icns`."""
    raw = path.read_bytes()
    chunks: dict[bytes, bytes] = {}
    offset = 8
    while offset < len(raw):
        chunk_type, chunk_len = struct.unpack(">4sI", raw[offset : offset + 8])
        chunks[chunk_type] = raw[offset + 8 : offset + chunk_len]
        offset += chunk_len
    return chunks


def main() -> None:
    chunks = read_icns_chunks(ICNS_PATH)
    ic08 = Image.open(io.BytesIO(chunks[b"ic08"])).convert("RGBA")
    ic10 = Image.open(io.BytesIO(chunks[b"ic10"])).convert("RGBA")

    # macOS RGBA с системными отступами 24 px в 256×256 (совпадает с icon.icns).
    (HERE / "icon_macos.rgba").write_bytes(ic08.tobytes())

    # Кадрируем ic10 до масштаба GladPlayer.svg (1 / 0.88).
    side = round(ic10.width * MACOS_SCALE)
    pad = (ic10.width - side) // 2
    base = ic10.crop((pad, pad, pad + side, pad + side))

    for size in (512, 256, 128):
        image = base.resize((size, size), Image.Resampling.LANCZOS)
        if size == 512:
            image.save(HERE / "icon.png", format="PNG")
        target = HERE / "icons" / "hicolor" / f"{size}x{size}" / "apps"
        target.mkdir(parents=True, exist_ok=True)
        image.save(target / "gladplayer.png", format="PNG")

    print("make_icon: готово — icon.png, icon_macos.rgba, icons/hicolor/{512,256,128}")


if __name__ == "__main__":
    main()
