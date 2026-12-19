"""Generate ``assets/app.ico`` (the TopPeek executable icon).

The artwork deliberately reuses the tray icon's language from ``src/tray.rs``:
a deep-blue rounded square (same vertical gradient) carrying a white top-hover
bar, a white panel card and a downward chevron ("the panel peeks down").

Every size is drawn from the same normalised geometry on an 8x supersampled
canvas and downsampled with Lanczos, so small frames stay crisp instead of
being resampled from the 256 px master.

Usage (only needed when the artwork changes; the ICO is checked in)::

    python tools/make_app_icon.py
    python tools/make_app_icon.py --preview some_dir
"""

from __future__ import annotations

import argparse
import io
import struct
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_OUT = ROOT / "assets" / "app.ico"

GRADIENT_TOP = (37, 99, 235)  # #2563EB, matches create_tray_hicon()
GRADIENT_BOTTOM = (29, 78, 216)  # #1D4ED8
GLYPH = (248, 250, 252)  # #F8FAFC

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
# Frames up to this size are stored as 32-bit DIBs (best compatibility with
# shell surfaces); larger frames are stored as PNG to keep the EXE small.
DIB_MAX = 64
SUPERSAMPLE = 8


def _gradient(side: int) -> Image.Image:
    column = Image.new("RGB", (1, side))
    for y in range(side):
        t = y / (side - 1)
        column.putpixel(
            (0, y),
            tuple(round(a + (b - a) * t) for a, b in zip(GRADIENT_TOP, GRADIENT_BOTTOM)),
        )
    return column.resize((side, side), Image.NEAREST)


def render(size: int) -> Image.Image:
    """Render one icon frame at ``size`` px, RGBA."""
    s = size * SUPERSAMPLE

    def rect(x0: float, y0: float, x1: float, y1: float) -> list[int]:
        return [round(x0 * s), round(y0 * s), round(x1 * s), round(y1 * s)]

    # Opaque rounded square; anti-aliasing comes from the supersampled edge.
    alpha = Image.new("L", (s, s), 0)
    ImageDraw.Draw(alpha).rounded_rectangle([0, 0, s - 1, s - 1], radius=0.225 * s, fill=255)

    # Glyph mask: white where the foreground shapes are drawn.
    glyph = Image.new("L", (s, s), 0)
    draw = ImageDraw.Draw(glyph)
    draw.rounded_rectangle(rect(0.205, 0.165, 0.795, 0.315), radius=0.075 * s, fill=255)
    draw.rounded_rectangle(rect(0.205, 0.395, 0.795, 0.845), radius=0.095 * s, fill=255)

    # Knock a downward chevron out of the card. Frames below 32 px get a
    # wider, heavier chevron; at the regular weight it dissolves into mush
    # after downsampling to 16 px.
    if size < 32:
        half_width, top_y, apex_y, stroke = 0.125, 0.545, 0.66, max(0.09, 1.6 / size)
    else:
        half_width, top_y, apex_y, stroke = 0.102, 0.548, 0.652, 0.075
    stroke *= s
    p1 = ((0.5 - half_width) * s, top_y * s)
    apex = (0.5 * s, apex_y * s)
    p3 = ((0.5 + half_width) * s, top_y * s)
    draw.line([p1, apex, p3], fill=0, width=round(stroke), joint="curve")
    for cx, cy in (p1, p3):
        r = stroke / 2
        draw.ellipse([cx - r, cy - r, cx + r, cy + r], fill=0)

    rgb = Image.composite(Image.new("RGB", (s, s), GLYPH), _gradient(s), glyph)
    frame = rgb.convert("RGBA")
    frame.putalpha(alpha)
    return frame.resize((size, size), Image.LANCZOS)


def _dib_frame(img: Image.Image) -> bytes:
    """32-bit bottom-up DIB with an AND mask, as stored inside an ICO/RT_ICON."""
    w, h = img.size
    rgba = img.convert("RGBA")
    raw = rgba.tobytes("raw", "BGRA")  # top-down rows
    stride = w * 4
    xor = b"".join(raw[y * stride : (y + 1) * stride] for y in reversed(range(h)))

    alpha = rgba.getchannel("A").tobytes()
    mask_stride = ((w + 31) // 32) * 4
    mask = bytearray()
    for y in reversed(range(h)):
        row = bytearray(mask_stride)
        for x in range(w):
            if alpha[y * w + x] == 0:
                row[x >> 3] |= 0x80 >> (x & 7)
        mask += row

    header = struct.pack(
        "<IiiHHIIiiII",
        40,  # biSize
        w,
        h * 2,  # colour bitmap + AND mask
        1,
        32,
        0,  # BI_RGB
        len(xor) + len(mask),
        0,
        0,
        0,
        0,
    )
    return header + xor + bytes(mask)


def build_ico() -> bytes:
    frames: list[tuple[int, bytes]] = []
    for size in SIZES:
        img = render(size)
        if size <= DIB_MAX:
            data = _dib_frame(img)
        else:
            buf = io.BytesIO()
            img.save(buf, "PNG", optimize=True)
            data = buf.getvalue()
        frames.append((size, data))

    header = struct.pack("<HHH", 0, 1, len(frames))  # reserved, type=icon, count
    offset = 6 + 16 * len(frames)
    entries = bytearray()
    blob = bytearray()
    for size, data in frames:
        dim = 0 if size >= 256 else size  # 0 encodes 256 in an ICONDIRENTRY
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
        blob += data
    return bytes(header + entries + blob)


def write_preview(directory: Path) -> None:
    directory.mkdir(parents=True, exist_ok=True)
    frames = {size: render(size) for size in SIZES}
    # Three bands: native sizes on a light and a dark surface, then the small
    # frames blown up with nearest-neighbour so pixel problems stay visible.
    sheet = Image.new("RGB", (980, 930), (243, 245, 248))
    ImageDraw.Draw(sheet).rectangle([0, 330, 980, 660], fill=(32, 32, 32))
    x = 24
    for size in (256, 128, 64, 48, 40, 32, 24, 20, 16):
        for top in (24, 354):
            sheet.paste(frames[size], (x, top), frames[size])
        x += size + 28
    x = 24
    for size, zoom in ((16, 10), (20, 10), (24, 8), (32, 6)):
        big = frames[size].resize((size * zoom, size * zoom), Image.NEAREST)
        sheet.paste(big, (x, 930 - 16 - size * zoom), big)
        x += size * zoom + 20
    for size in SIZES:
        frames[size].save(directory / f"app-{size}.png")
    sheet.save(directory / "preview.png")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--preview", type=Path, help="write per-size PNGs and a contact sheet here")
    args = parser.parse_args()

    ico = build_ico()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(ico)
    print(f"wrote {args.out} ({len(ico)} bytes, sizes: {', '.join(map(str, SIZES))})")
    if args.preview:
        write_preview(args.preview)
        print(f"preview written to {args.preview}")


if __name__ == "__main__":
    main()
