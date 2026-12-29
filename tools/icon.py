"""Draws the sign of the program into crates/app/assets, as a picture and as an icon for Windows,
and into docs as a drawing.

    python tools/icon.py
"""
from pathlib import Path

from PIL import Image, ImageDraw

HOME = Path(__file__).resolve().parent.parent
OUT = HOME / "crates/app/assets"
# A ball lit from above, two halves with a gap, the same as in crates/ui/src/icons.rs
TOP, BOTTOM, GAP = "#e4e4e4", "#a9a6ff", 0.09


def sign(n):
    s = max(1, 2048 // n)
    big = n * s
    im = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, big - 1, big - 1), big * 0.18, fill="#1d1d1d")
    # Small pictures need less air around them.
    air = 0.12 if n <= 24 else 0.2
    k = big * (0.5 - air)
    for first, gap, colour in [(180, -GAP, TOP), (0, GAP, BOTTOM)]:
        d.pieslice((big / 2 - k, big / 2 - k + gap * k, big / 2 + k, big / 2 + k + gap * k), first, first + 180, fill=colour)
    return im.resize((n, n), Image.LANCZOS)


OUT.mkdir(exist_ok=True)
sign(256).save(OUT / "icon.png", optimize=True)
sizes = [16, 20, 24, 32, 48, 64, 256]
all = [sign(n) for n in sizes]
all[-1].save(OUT / "normalwright.ico", sizes=[(n, n) for n in sizes], append_images=all[:-1])
k = 256 * 0.3
halves = "".join(
    f'<path d="M{128 - k:.1f} {128 + gap * k:.1f}A{k:.1f} {k:.1f} 0 0 {turn} {128 + k:.1f} {128 + gap * k:.1f}Z" fill="{colour}"/>'
    for turn, gap, colour in [(1, -GAP, TOP), (0, GAP, BOTTOM)]
)
(HOME / "docs/icon.svg").write_text(
    f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><rect width="256" height="256" rx="46" fill="#1d1d1d"/>{halves}</svg>\n',
    encoding="utf-8",
)
