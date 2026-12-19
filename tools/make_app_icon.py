"""Generate ``assets/app.ico`` (the TopPeek executable icon).

The artwork follows the reference design supplied for v1.3.5: a near-black
line drawing on a white rounded tile — a top-hover bar resting on a panel card
with a downward chevron and a soft grey drop shadow behind the card.

All proportions were measured from the 2048 px reference image and are expressed
as fractions of the tile's outer size (1228 px there):

========================  ==================
outer tile stroke         0.0309, radius 0.244
top bar                   x 0.151..0.849, y 0.187..0.332, radius 0.052, stroke 0.0326
panel card                x 0.224..0.776, y 0.261..0.790, radius 0.068, stroke 0.0326
drop shadow               panel card shifted (+0.036, +0.040), #D6D6D8
chevron                   caps (0.383, 0.480) / (0.617, 0.480), apex (0.5, 0.603), stroke 0.0277
========================  ==================

Each size is rendered from the same normalised geometry on an 8x supersampled
canvas and downsampled with Lanczos. Frames below 32 px get thicker strokes (and
no shadow) so the line art survives downsampling to 16 px.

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

INK = (26, 26, 26)  # #1A1A1A, measured median of the reference strokes
PAPER = (255, 255, 255)
SHADOW = (214, 214, 216)  # #D6D6D8

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
# Frames up to this size are stored as 32-bit DIBs (best compatibility with
# shell surfaces); larger frames are stored as PNG to keep the EXE small.
DIB_MAX = 64
SUPERSAMPLE = 8

# Normalised reference geometry.
TILE_RADIUS = 0.2443
TILE_STROKE = 0.03094
BAR_RECT = (0.15065, 0.18730, 0.84935, 0.33225)
BAR_RADIUS = 0.05212
PANEL_RECT = (0.22394, 0.26059, 0.77606, 0.78257)
PANEL_RADIUS = 0.06759
CARD_STROKE = 0.03257
SHADOW_OFFSET = (0.03583, 0.03990)
CHEVRON_LEFT = (0.38314, 0.48046)
CHEVRON_APEX = (0.5, 0.60261)
CHEVRON_RIGHT = (0.61686, 0.48046)
CHEVRON_STROKE = 0.02769


def render(size: int) -> Image.Image:
    """Render one icon frame at ``size`` px, RGBA."""
    s = size * SUPERSAMPLE
    small = size < 32

    # Small frames are pixel-hinted on the target grid: edges and strokes snap
    # to whole pixels before supersampling, so 1 px outlines land on pixel
    # boundaries instead of smearing across two grey ones. The shadow is dropped
    # and the outlined bar becomes a solid ink pill, because a 1 px stroke cannot
    # describe a 2 px tall capsule.
    def box(rect: tuple[float, float, float, float], dx: float = 0.0, dy: float = 0.0) -> list[float]:
        if small:
            x0 = round((rect[0] + dx) * size)
            y0 = round((rect[1] + dy) * size)
            x1 = round((rect[2] + dx) * size)
            y1 = round((rect[3] + dy) * size)
            return [x0 * SUPERSAMPLE, y0 * SUPERSAMPLE, x1 * SUPERSAMPLE - 1, y1 * SUPERSAMPLE - 1]
        x0, y0, x1, y1 = rect
        return [(x0 + dx) * s, (y0 + dy) * s, (x1 + dx) * s - 1, (y1 + dy) * s - 1]

    def radius(normalised: float) -> float:
        if small:
            return round(normalised * size) * SUPERSAMPLE
        return normalised * s

    # Opaque RGB canvas; transparency comes from a separate rounded-tile mask so
    # Lanczos resampling never blends colour with undefined transparent pixels.
    # Pixels outside the tile are painted with INK as well: the tile's outermost
    # colour is its black outline, so partially transparent edge pixels must
    # resample ink-against-ink instead of ink-against-white (which would leave a
    # grey halo around the tile).
    rgb = Image.new("RGB", (s, s), INK)
    draw = ImageDraw.Draw(rgb)

    draw.rounded_rectangle(
        [0, 0, s - 1, s - 1],
        radius=radius(TILE_RADIUS),
        fill=PAPER,
        outline=INK,
        width=SUPERSAMPLE if small else round(TILE_STROKE * s),
    )

    if small:
        panel = (0.185, 0.318, 0.815, 0.790)
        draw.rounded_rectangle(box(panel), radius=radius(0.082), fill=PAPER, outline=INK, width=SUPERSAMPLE)
        panel_left = round(panel[0] * size)
        panel_right = round(panel[2] * size)
        bar_top = round((0.262 - 0.058) * size)
        bar_bottom = round((0.262 + 0.058) * size)
        draw.rounded_rectangle(
            [
                (panel_left - 1) * SUPERSAMPLE,
                bar_top * SUPERSAMPLE,
                (panel_right + 1) * SUPERSAMPLE - 1,
                bar_bottom * SUPERSAMPLE - 1,
            ],
            radius=((bar_bottom - bar_top + 1) * SUPERSAMPLE) // 2,
            fill=INK,
        )
        chevron_width = max(1.2, CHEVRON_STROKE * size) * SUPERSAMPLE
        left = (round(CHEVRON_LEFT[0] * size) * SUPERSAMPLE, round(CHEVRON_LEFT[1] * size) * SUPERSAMPLE)
        apex = (round(CHEVRON_APEX[0] * size) * SUPERSAMPLE, round(CHEVRON_APEX[1] * size) * SUPERSAMPLE)
        right = (round(CHEVRON_RIGHT[0] * size) * SUPERSAMPLE, round(CHEVRON_RIGHT[1] * size) * SUPERSAMPLE)
    else:
        draw.rounded_rectangle(
            box(PANEL_RECT, *SHADOW_OFFSET),
            radius=radius(PANEL_RADIUS),
            fill=SHADOW,
        )
        card_width = round(CARD_STROKE * s)
        draw.rounded_rectangle(
            box(PANEL_RECT),
            radius=radius(PANEL_RADIUS),
            fill=PAPER,
            outline=INK,
            width=card_width,
        )
        draw.rounded_rectangle(
            box(BAR_RECT),
            radius=radius(BAR_RADIUS),
            fill=PAPER,
            outline=INK,
            width=card_width,
        )
        chevron_width = CHEVRON_STROKE * s
        left = (CHEVRON_LEFT[0] * s, CHEVRON_LEFT[1] * s)
        apex = (CHEVRON_APEX[0] * s, CHEVRON_APEX[1] * s)
        right = (CHEVRON_RIGHT[0] * s, CHEVRON_RIGHT[1] * s)

    draw.line([left, apex, right], fill=INK, width=round(chevron_width), joint="curve")
    for cx, cy in (left, right):
        dot = chevron_width / 2
        draw.ellipse([cx - dot, cy - dot, cx + dot, cy + dot], fill=INK)

    alpha = Image.new("L", (s, s), 0)
    ImageDraw.Draw(alpha).rounded_rectangle([0, 0, s - 1, s - 1], radius=radius(TILE_RADIUS), fill=255)

    frame = rgb.resize((size, size), Image.LANCZOS).convert("RGBA")
    frame.putalpha(alpha.resize((size, size), Image.LANCZOS))
    return frame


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
