#!/usr/bin/env python3
"""Render the game-art gallery images with a lumen binary:  python3 tools/make_gallery.py ./lumen
Writes gallery/*.jpg (composites suitable for a README or a phone screen)."""
import os, subprocess, sys, tempfile
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GAL = os.path.join(ROOT, "gallery")
BIN = sys.argv[1] if len(sys.argv) > 1 else "lumen"


def render(preset, out, *extra):
    subprocess.run([BIN, "preset", "render", preset, "-o", out, "-q", *extra], check=True, stderr=subprocess.DEVNULL)


def on_bg(im, top=(38, 44, 66), bottom=(18, 20, 32), pad=0):
    w, h = im.size
    bg = Image.new("RGBA", (w + 2 * pad, h + 2 * pad))
    for y in range(bg.size[1]):
        t = y / max(1, bg.size[1] - 1)
        c = tuple(int(top[i] + (bottom[i] - top[i]) * t) for i in range(3)) + (255,)
        bg.paste(c, (0, y, bg.size[0], y + 1))
    bg.alpha_composite(im.convert("RGBA"), (pad, pad))
    return bg.convert("RGB")


def save(im, name, width=None):
    if width and im.size[0] > width:
        im = im.resize((width, round(im.size[1] * width / im.size[0])), Image.LANCZOS)
    im.convert("RGB").save(os.path.join(GAL, name), quality=90, optimize=True)


def layers_strip(stem, names, cols=2, width=1920):
    tiles = [Image.open(f"{stem}_{n}.png").convert("RGBA") for n in names]
    w, h = tiles[0].size
    tw = width // cols - 12
    th = round(h * tw / w)
    rows = (len(tiles) + cols - 1) // cols
    sheet = Image.new("RGBA", (cols * (tw + 12) + 12, rows * (th + 12) + 12), (24, 26, 38, 255))
    for i, t in enumerate(tiles):
        t = t.resize((tw, th), Image.LANCZOS)
        chk = Image.new("RGBA", (tw, th), (70, 72, 86, 255))
        s = 16
        for y in range(0, th, s):
            for x in range(0, tw, s):
                if (x // s + y // s) % 2:
                    chk.paste((92, 94, 108, 255), (x, y, x + s, y + s))
        chk.alpha_composite(t)
        sheet.paste(chk, (12 + (i % cols) * (tw + 12), 12 + (i // cols) * (th + 12)))
    return sheet.convert("RGB")


def main():
    os.makedirs(GAL, exist_ok=True)
    with tempfile.TemporaryDirectory() as d:
        s = os.path.join(d, "pf")
        render("parallax-forest", s + ".png")
        save(Image.open(s + ".png"), "parallax-forest.jpg")
        save(layers_strip(s, ["1_sky", "2_mountains", "3_treeline", "4_trees", "5_light", "6_ground", "7_foreground"] + [], cols=2), "parallax-layers.jpg")
        s = os.path.join(d, "cave")
        render("parallax-crystal-cave", s + ".png")
        save(Image.open(s + ".png"), "parallax-crystal-cave.jpg")
        s = os.path.join(d, "pt")
        render("platformer-tileset", s + ".png")
        save(Image.open(s + "_preview.png"), "platformer-level.jpg", 1920)
        save(on_bg(Image.open(s + ".png"), pad=24), "platformer-tileset.jpg")
        s = os.path.join(d, "td")
        render("tileset", s + ".png")
        save(Image.open(s + "_preview.png"), "tileset.jpg", 1920)
        s = os.path.join(d, "ic")
        render("rpg-icons", s + ".png")
        save(on_bg(Image.open(s + ".png"), pad=24), "rpg-icons.jpg")
        s = os.path.join(d, "ui")
        render("ui-kit", s + ".png")
        save(on_bg(Image.open(s + ".png"), pad=24), "ui-kit.jpg")
    print("gallery updated")


if __name__ == "__main__":
    main()
