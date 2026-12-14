#!/usr/bin/env python3
"""Generate the original BC-1 Emulator Rust app icon.

The artwork is an original, functional homage to a compact-disc portable
player (dark body, orange disc, LCD, transport keys and jog wheel). No
Teenage Engineering logo or asset is used.

Outputs:
  assets/icon.png            1024x1024 master
  assets/icon.ico            multi-size Windows icon
  assets/icon.icns           macOS icon
  assets/icon_256.rgba       raw RGBA used by the egui window icon
  packaging/icons/hicolor/<size>/apps/bc1-emulator.png
"""

from __future__ import annotations

import math
import os
import struct
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
HICOLOR = ROOT / "packaging" / "icons" / "hicolor"

S = 2048  # supersampled canvas
FINAL = 1024

BG_TOP = (43, 43, 40)
BG_BOTTOM = (20, 20, 18)
BODY_TOP = (238, 234, 225)
BODY_BOTTOM = (203, 197, 184)
DARK = (36, 36, 33)
DARKER = (22, 22, 20)
ORANGE = (255, 106, 42)
ORANGE_DARK = (201, 72, 18)
LCD = (190, 207, 163)
LCD_INK = (42, 52, 36)
SILVER = (214, 211, 202)
SILVER_DARK = (150, 147, 138)
KEY = (63, 63, 58)
KEY_LIGHT = (236, 232, 223)

FONT = {
    "B": ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
    "C": ["01111", "10000", "10000", "10000", "10000", "10000", "01111"],
    "D": ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
    "1": ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
}


def lerp(a: tuple[int, int, int], b: tuple[int, int, int], t: float) -> tuple[int, int, int]:
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def vertical_gradient(img: Image.Image, box, top, bottom, radius=0):
    x0, y0, x1, y1 = box
    h = max(1, y1 - y0)
    grad = Image.new("RGBA", (x1 - x0, h))
    gd = ImageDraw.Draw(grad)
    for y in range(h):
        gd.line([(0, y), (x1 - x0, y)], fill=lerp(top, bottom, y / h))
    mask = Image.new("L", (x1 - x0, h), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        [0, 0, x1 - x0 - 1, h - 1], radius=radius, fill=255
    )
    img.paste(grad, (x0, y0), mask)


def pixel_text(draw: ImageDraw.ImageDraw, text: str, x: int, y: int, px: int, color):
    cx = x
    for ch in text:
        glyph = FONT[ch]
        for row, bits in enumerate(glyph):
            for col, bit in enumerate(bits):
                if bit == "1":
                    draw.rectangle(
                        [cx + col * px, y + row * px,
                         cx + (col + 1) * px - 1, y + (row + 1) * px - 1],
                        fill=color,
                    )
        cx += 6 * px


def triangle(draw, box, direction, color):
    x0, y0, x1, y1 = box
    if direction == "right":
        draw.polygon([(x0, y0), (x1, (y0 + y1) / 2), (x0, y1)], fill=color)
    elif direction == "left":
        draw.polygon([(x1, y0), (x0, (y0 + y1) / 2), (x1, y1)], fill=color)
    elif direction == "up":
        draw.polygon([(x0, y1), ((x0 + x1) / 2, y0), (x1, y1)], fill=color)


def build() -> Image.Image:
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    # Rounded-square background.
    vertical_gradient(img, (0, 0, S, S), BG_TOP, BG_BOTTOM, radius=455)
    draw = ImageDraw.Draw(img)

    # Soft orange rim light.
    draw.rounded_rectangle([8, 8, S - 8, S - 8], radius=448,
                           outline=(255, 106, 42, 90), width=6)

    # Device shadow, body and faceplate.
    draw.rounded_rectangle([270, 330, 1810, 1810], radius=160,
                           fill=(0, 0, 0, 110))
    vertical_gradient(img, (250, 292, 1790, 1752), BODY_TOP, BODY_BOTTOM, radius=155)
    draw = ImageDraw.Draw(img)
    draw.rounded_rectangle([250, 292, 1790, 1752], radius=155,
                           outline=(255, 255, 255, 120), width=7)
    draw.rounded_rectangle([278, 320, 1762, 1724], radius=132,
                           outline=(120, 115, 104, 90), width=4)

    # ---------------- CD lid ----------------
    lid_cx, lid_cy, lid_r = 748, 902, 388
    draw.ellipse([lid_cx - lid_r, lid_cy - lid_r, lid_cx + lid_r, lid_cy + lid_r],
                 fill=DARKER, outline=(120, 116, 106, 255), width=12)

    disc_r = 348
    draw.ellipse([lid_cx - disc_r, lid_cy - disc_r, lid_cx + disc_r, lid_cy + disc_r],
                 fill=SILVER_DARK)
    # Concentric silver grooves.
    for r in range(disc_r, 150, -18):
        draw.ellipse([lid_cx - r, lid_cy - r, lid_cx + r, lid_cy + r],
                     outline=lerp(SILVER_DARK, SILVER, (disc_r - r) / disc_r))
    draw.ellipse([lid_cx - disc_r + 8, lid_cy - disc_r + 8,
                  lid_cx + disc_r - 8, lid_cy + disc_r - 8],
                 fill=SILVER)

    # Orange label ring and centre hole.
    draw.ellipse([lid_cx - 168, lid_cy - 168, lid_cx + 168, lid_cy + 168],
                 fill=ORANGE)
    draw.ellipse([lid_cx - 52, lid_cy - 52, lid_cx + 52, lid_cy + 52],
                 fill=DARKER)
    draw.ellipse([lid_cx - 14, lid_cy - 14, lid_cx + 14, lid_cy + 14],
                 fill=(245, 245, 240))

    # Specular highlight on the disc.
    draw.arc([lid_cx - disc_r + 26, lid_cy - disc_r + 26,
              lid_cx + disc_r - 26, lid_cy + disc_r - 26],
             start=200, end=300, fill=(255, 255, 255, 150), width=22)
    draw.arc([lid_cx - 250, lid_cy - 250, lid_cx + 250, lid_cy + 250],
             start=205, end=285, fill=(255, 255, 255, 90), width=12)

    # ---------------- LCD ----------------
    lx0, ly0, lx1, ly1 = 1218, 648, 1680, 868
    draw.rounded_rectangle([lx0 - 14, ly0 - 14, lx1 + 14, ly1 + 14],
                           radius=30, fill=(120, 116, 106, 255))
    draw.rounded_rectangle([lx0, ly0, lx1, ly1], radius=18, fill=LCD)
    # LCD scanlines.
    for yy in range(ly0 + 12, ly1 - 8, 10):
        draw.line([(lx0 + 10, yy), (lx1 - 10, yy)], fill=(176, 193, 150), width=1)
    pixel_text(draw, "BC", 1262, 706, 21, LCD_INK)
    # Small track number placeholder.
    pixel_text(draw, "1", 1262, 800, 5, LCD_INK)
    draw.rounded_rectangle([1290, 800, 1380, 806], radius=3, fill=LCD_INK)
    # Play indicator.
    triangle(draw, (1556, 738, 1610, 790), "right", LCD_INK)
    # Battery bars.
    for i in range(3):
        draw.rectangle([1556 + i * 28, 812, 1578 + i * 28, 834], fill=LCD_INK)

    # ---------------- Transport keys ----------------
    key_y0, key_y1 = 946, 1038
    keys = [
        (1218, "prev"),
        (1330, "play"),
        (1442, "stop"),
        (1554, "next"),
    ]
    for kx, kind in keys:
        fill = ORANGE if kind == "play" else KEY
        draw.rounded_rectangle([kx, key_y0, kx + 98, key_y1], radius=18, fill=fill)
        draw.rounded_rectangle([kx, key_y0, kx + 98, key_y0 + 14], radius=9,
                               fill=(255, 255, 255, 34))
        ink = (255, 255, 255) if kind == "play" else KEY_LIGHT
        if kind == "play":
            triangle(draw, (kx + 34, key_y0 + 20, kx + 72, key_y1 - 20), "right", ink)
        elif kind == "stop":
            draw.rectangle([kx + 32, key_y0 + 22, kx + 66, key_y1 - 22], fill=ink)
        elif kind == "prev":
            draw.rectangle([kx + 28, key_y0 + 24, kx + 38, key_y1 - 24], fill=ink)
            triangle(draw, (kx + 42, key_y0 + 24, kx + 76, key_y1 - 24), "left", ink)
        else:
            draw.rectangle([kx + 62, key_y0 + 24, kx + 72, key_y1 - 24], fill=ink)
            triangle(draw, (kx + 24, key_y0 + 24, kx + 58, key_y1 - 24), "right", ink)

    # ---------------- Jog wheel ----------------
    jx, jy, jr = 1468, 1322, 184
    draw.ellipse([jx - jr - 12, jy - jr - 12, jx + jr + 12, jy + jr + 12],
                 fill=(150, 145, 134, 255))
    draw.ellipse([jx - jr, jy - jr, jx + jr, jy + jr], fill=KEY)
    draw.ellipse([jx - jr + 26, jy - jr + 26, jx + jr - 26, jy + jr - 26],
                 fill=DARK)
    for rr in range(jr - 48, 54, -18):
        draw.ellipse([jx - rr, jy - rr, jx + rr, jy + rr],
                     outline=(72, 72, 66), width=2)
    draw.ellipse([jx - 52, jy - 52, jx + 52, jy + 52], fill=(26, 26, 24))
    draw.ellipse([jx - 16, jy - 16, jx + 16, jy + 16], fill=ORANGE)
    ang = math.radians(-58)
    draw.line(
        [(jx + math.cos(ang) * 84, jy + math.sin(ang) * 84),
         (jx + math.cos(ang) * 160, jy + math.sin(ang) * 160)],
        fill=ORANGE, width=16,
    )

    # ---------------- CD badge ----------------
    draw.rounded_rectangle([330, 1386, 830, 1516], radius=26, fill=DARK)
    pixel_text(draw, "CD", 374, 1412, 11, (238, 234, 225))
    draw.ellipse([790, 1440, 818, 1468], fill=ORANGE)

    # Small feet.
    draw.rounded_rectangle([420, 1748, 590, 1790], radius=20, fill=(24, 24, 22))
    draw.rounded_rectangle([1450, 1748, 1620, 1790], radius=20, fill=(24, 24, 22))

    return img.resize((FINAL, FINAL), Image.LANCZOS)


def write_icns(master: Image.Image, path: Path):
    """Write a modern PNG-based .icns (no external tools needed)."""
    chunks = []
    specs = [
        (b"icp4", 16), (b"icp5", 32), (b"icp6", 64),
        (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024),
        (b"ic11", 32), (b"ic12", 64), (b"ic13", 256), (b"ic14", 512),
    ]
    for tag, size in specs:
        from io import BytesIO

        buf = BytesIO()
        master.resize((size, size), Image.LANCZOS).save(buf, format="PNG")
        data = buf.getvalue()
        chunks.append(tag + struct.pack(">I", len(data) + 8) + data)
    body = b"".join(chunks)
    path.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)


def main():
    ASSETS.mkdir(parents=True, exist_ok=True)
    master = build()
    master.save(ASSETS / "icon.png")

    # Raw RGBA for the egui window icon (no runtime PNG dependency).
    (ASSETS / "icon_256.rgba").write_bytes(
        master.resize((256, 256), Image.LANCZOS).tobytes()
    )

    # Windows .ico (multi-resolution).
    master.save(
        ASSETS / "icon.ico",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

    # macOS .icns.
    write_icns(master, ASSETS / "icon.icns")

    # Linux hicolor theme.
    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        d = HICOLOR / f"{size}x{size}" / "apps"
        d.mkdir(parents=True, exist_ok=True)
        master.resize((size, size), Image.LANCZOS).save(d / "bc1-emulator.png")

    print(f"icon written to {ASSETS}")


if __name__ == "__main__":
    main()
