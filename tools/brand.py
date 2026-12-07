"""Generates the Melodify logo files in assets/ (run: python tools/brand.py).

The mark is a rounded tile with a violet to pink gradient and five
equalizer bars whose tops trace an M.
"""
import os
import numpy as np
from PIL import Image, ImageDraw

VIOLET = (123, 97, 255)
PINK = (255, 79, 139)
# bar heights as a fraction of the tallest bar, left to right
BARS = [1.0, 0.66, 0.40, 0.66, 1.0]

HERE = os.path.dirname(os.path.abspath(__file__))
ASSETS = os.path.join(HERE, "..", "assets")


def gradient(size):
    y, x = np.mgrid[0:size, 0:size].astype(np.float32) / (size - 1)
    t = np.clip((x * 0.55 + y * 0.45), 0, 1)[..., None]
    a = np.array(VIOLET, np.float32)
    b = np.array(PINK, np.float32)
    rgb = a * (1 - t) + b * t
    return Image.fromarray(rgb.astype(np.uint8), "RGB")


def logo(size, tile=True, ss=4, bars=None):
    S = size * ss
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    if tile:
        mask = Image.new("L", (S, S), 0)
        ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=int(S * 0.24), fill=255)
        img.paste(gradient(S), (0, 0), mask)
        bar_col = (255, 255, 255, 255)
    else:
        bar_col = None
    d = ImageDraw.Draw(img)
    bars = bars or BARS
    n = len(bars)
    inner = S * (0.62 if n > 3 else 0.54)
    # bars are 1.6 times as wide as the gaps between them
    w = inner / (n + (n - 1) / 1.6)
    gap = w / 1.6
    left = (S - inner) / 2
    tallest = S * 0.56
    bottom = S / 2 + tallest / 2
    grad = gradient(S) if not tile else None
    for i, h in enumerate(bars):
        x0 = left + i * (w + gap)
        y0 = bottom - tallest * h
        box = [x0, y0, x0 + w, bottom]
        if tile:
            d.rounded_rectangle(box, radius=w / 2, fill=bar_col)
        else:
            m = Image.new("L", (S, S), 0)
            ImageDraw.Draw(m).rounded_rectangle(box, radius=w / 2, fill=255)
            img.paste(grad, (0, 0), m)
    return img.resize((size, size), Image.LANCZOS)


def main():
    os.makedirs(ASSETS, exist_ok=True)
    big = logo(1024)
    big.save(os.path.join(ASSETS, "logo.png"))
    logo(512).save(os.path.join(ASSETS, "discord.png"))
    # drawn in the sidebar, the welcome card and the about section
    logo(128).save(os.path.join(ASSETS, "logo_128.png"))
    # every icon size is rendered on its own so small sizes stay crisp
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    # 16 and 20 px only have room for three bars
    imgs = [logo(s, bars=[1.0, 0.5, 1.0]) if s <= 20 else logo(s) for s in sizes]
    imgs[-1].save(os.path.join(ASSETS, "icon.ico"), sizes=[(s, s) for s in sizes], append_images=imgs[:-1])

if __name__ == "__main__":
    main()
