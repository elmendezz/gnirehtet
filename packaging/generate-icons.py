#!/usr/bin/env python3
"""Genera el icono de la app (PNG por tamaños, .ico para Windows) con Pillow."""
import math
import struct
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SECONDARY_TOP = (0x6E, 0x82, 0x84)
SECONDARY_BOTTOM = (0x43, 0x57, 0x59)
DARK = (0x2E, 0x3D, 0x3F)
WHITE = (255, 255, 255)


def draw_icon(size: int) -> Image.Image:
    s = size
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    # Fondo: cuadrado redondeado en color secundario con degradado vertical.
    inset = int(s * 0.03)
    radius = int(s * 0.22)
    bg = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    bd = ImageDraw.Draw(bg)
    for y in range(s):
        t = y / max(1, s - 1)
        c = tuple(int(SECONDARY_TOP[i] + (SECONDARY_BOTTOM[i] - SECONDARY_TOP[i]) * t) for i in range(3))
        bd.line([(0, y), (s, y)], fill=c + (255,))
    mask = Image.new("L", (s, s), 0)
    md = ImageDraw.Draw(mask)
    md.rounded_rectangle([inset, inset, s - inset, s - inset], radius=radius, fill=255)
    img.paste(bg, (0, 0), mask)

    d = ImageDraw.Draw(img)
    cx, cy = s * 0.5, s * 0.52
    base = s * 0.27
    pts = []
    n = 48
    for i in range(n):
        a = 2 * math.pi * i / n
        r = base * (1 + 0.06 * math.sin(3 * a + 0.7) + 0.03 * math.cos(5 * a - 1.1))
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    d.polygon(pts, fill=WHITE + (255,))

    # Flecha doble vertical (tethering bidireccional) sobre el blob.
    stem_w = s * 0.045
    top_y, bot_y = cy - s * 0.17, cy + s * 0.17
    d.rectangle([cx - stem_w / 2, top_y, cx + stem_w / 2, bot_y], fill=DARK + (255,))
    ah_w, ah_h = s * 0.085, s * 0.075
    d.polygon([(cx - ah_w, top_y + ah_h), (cx + ah_w, top_y + ah_h), (cx, top_y - ah_h)], fill=DARK + (255,))
    d.polygon([(cx - ah_w, bot_y - ah_h), (cx + ah_w, bot_y - ah_h), (cx, bot_y + ah_h)], fill=DARK + (255,))
    return img


def write_ico(path: Path, sizes):
    pngs = []
    for size in sizes:
        import io
        buf = io.BytesIO()
        draw_icon(size).save(buf, format="PNG")
        pngs.append((size, buf.getvalue()))
    out = struct.pack("<HHH", 0, 1, len(pngs))
    offset = 6 + 16 * len(pngs)
    entries = b""
    data = b""
    for size, png in pngs:
        w = 0 if size >= 256 else size
        h = 0 if size >= 256 else size
        entries += struct.pack("<BBBBHHII", w, h, 0, 0, 1, 32, len(png), offset)
        data += png
        offset += len(png)
    path.write_bytes(out + entries + data)


def main():
    icon_root = ROOT / "packaging" / "icons"
    for size in (16, 32, 48, 64, 128, 256, 512):
        img = draw_icon(size)
        dest = icon_root / f"hicolor" / f"{size}x{size}" / "apps" / "gnirehtet-elmendezz.png"
        dest.parent.mkdir(parents=True, exist_ok=True)
        img.save(dest)
        print("wrote", dest)
    (ROOT / "assets").mkdir(exist_ok=True)
    draw_icon(512).save(ROOT / "assets" / "icon-512.png")
    ico_path = ROOT / "crates" / "gnirehtet" / "assets" / "icon.ico"
    ico_path.parent.mkdir(parents=True, exist_ok=True)
    write_ico(ico_path, [16, 32, 48, 64, 128, 256])
    print("wrote", ico_path)


if __name__ == "__main__":
    main()
