"""Scene pipeline, post-processing, PNG output and quality inspection (Python reference renderer)."""
import json
import math
import os
import time
import numpy as np
from PIL import Image
from .core import Palette, blend, blur, lin_to_srgb, srgb_to_lin, to_oklab, from_oklab, rand2, smoothstep, _find
from .layers import Ctx, LAYERS, DEFAULTS
from .shapes import shapes, tileset
from .raymarch import render3d
from . import game

SIZES = {"phone": (1179, 2556), "phone-hd": (1290, 2796), "android": (1440, 3120), "tablet": (2048, 2732), "fhd": (1920, 1080),
         "desktop": (2560, 1440), "4k": (3840, 2160), "ultrawide": (3440, 1440), "square": (2048, 2048), "preview": (960, 540),
         "preview-phone": (590, 1278)}


def parse_size(v):
    if isinstance(v, (list, tuple)):
        return int(v[0]), int(v[1])
    s = str(v).lower().strip()
    if s in SIZES:
        return SIZES[s]
    if "x" in s:
        a, b = s.split("x")
        return int(a), int(b)
    raise ValueError(f"unknown size '{v}'. Use WxH or one of: {', '.join(SIZES)}")


def _soft(x):
    k = 0.82
    return np.where(x <= k, x, k + (1 - k) * (1 - np.exp(-(x - k) / (1 - k))))


def post(img, p, seed, frame=True):
    p = {**DEFAULTS["post"], **(p or {})}
    h, w = img.shape[:2]
    S = min(w, h)
    if p["bloom"] > 0:
        a = np.maximum(img[..., 3:4], 1e-4)
        l = (0.2126 * img[..., 0] + 0.7152 * img[..., 1] + 0.0722 * img[..., 2])[..., None] / np.maximum(a, 1)
        k = np.clip((l - p["bloom_threshold"]) / max(1 - p["bloom_threshold"], 0.05), 0, 1)
        br = img[..., :3] * k
        img = img.copy()
        img[..., :3] += (blur(br, p["bloom_radius"] * S) * 0.6 + blur(br, p["bloom_radius"] * S * 4) * 0.4) * p["bloom"]
    a = img[..., 3:4]
    col = np.where(a > 1e-5, img[..., :3] / np.maximum(a, 1e-5), img[..., :3]) * 2 ** p["exposure"]
    if p["warmth"]:
        col = col * np.array([1 + 0.12 * p["warmth"], 1 + 0.03 * p["warmth"], 1 - 0.12 * p["warmth"]], np.float32)
    tm = p["tonemap"]
    if tm == "aces":
        x = col * 0.8
        col = np.clip((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0, 1)
    elif tm == "none":
        col = np.clip(col, 0, 1)
    else:
        col = _soft(np.maximum(col, 0))
    if p["saturation"] != 1:
        lab = to_oklab(col)
        lab[..., 1:] *= p["saturation"]
        col = from_oklab(lab)
    v = lin_to_srgb(np.clip(col, 0, 1))
    if p["contrast"]:
        v = np.clip(v + (v * v * (3 - 2 * v) - v) * p["contrast"] * 2, 0, 1)
    if frame:
        if p["vignette"] > 0:
            yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
            r = np.hypot((xx + 0.5) / w - 0.5, (yy + 0.5) / h - 0.5) * 1.414
            v = v * (1 - p["vignette"] * smoothstep(0.35, 1.15, r))[..., None]
        if p["grain"] > 0:
            yy, xx = np.mgrid[0:h, 0:w]
            n = rand2(xx, yy, seed ^ 0x6A09) + rand2(xx, yy, seed ^ 0x1F2E) - 1
            v = np.clip(v + (n * p["grain"])[..., None] * (1 - (2 * v - 1) ** 2 * 0.6), 0, 1)
    aa = np.minimum(img[..., 3:4], 1)
    return np.concatenate([srgb_to_lin(v) * aa, aa], -1).astype(np.float32)


def to_image(img, transparent, seed=0):
    a = np.clip(img[..., 3:4], 0, 1)
    c = np.where(a > 1e-5, img[..., :3] / np.maximum(a, 1e-5), img[..., :3])
    s = lin_to_srgb(np.clip(c, 0, 1)) * 255
    h, w = img.shape[:2]
    yy, xx = np.mgrid[0:h, 0:w]
    s = s + (rand2(xx, yy, seed) + rand2(xx, yy, seed ^ 77) - 1)[..., None]  # triangular dither
    rgb = np.clip(np.round(s), 0, 255).astype(np.uint8)
    if transparent:
        return Image.fromarray(np.concatenate([rgb, np.round(a * 255).astype(np.uint8)], -1), "RGBA")
    return Image.fromarray(rgb, "RGB")


def render_layer(l, ctx, canvas):
    t = l["type"]
    if t in LAYERS:
        return LAYERS[t](l, ctx, canvas)
    if t == "shapes":
        return shapes(l, ctx, canvas)
    if t == "tileset":
        return tileset(l, ctx, canvas)
    if t == "render3d":
        return render3d(l, ctx, max_width=480 if ctx.preview else 960)
    if t in game.RUST_ONLY:
        raise ValueError(f"layer type '{t}' (parallax environments / platformer terrain) needs the Rust engine: "
                         "download the prebuilt `lumen` binary (see SKILL.md step 1); lumen_py renders icons, ui_kit and topdown_tiles")
    raise ValueError(f"unknown layer type '{t}'")


def render_scene(scene, size=None, seed=None, palette=None, preview=False, quiet=False, with_meta=False):
    w, h = parse_size(size) if size else (parse_size(scene["size"]) if scene.get("size") else (1920, 1080))
    sheet = next((l for l in scene["layers"] if l.get("enabled") is not False and l.get("type") in game.SHEETS), None)
    if sheet is not None:
        w, h = game.natural_size(sheet)  # atlases are pixel-exact
    base = (scene.get("palettes") or ["ember-dusk"])[0]
    pal = Palette(palette if palette else scene.get("palette"), base)
    seed = scene.get("seed", 0) if seed is None else seed
    ctx = Ctx(w, h, pal, seed, preview)
    canvas = np.zeros((h, w, 4), np.float32)
    wanted = {i for o in scene.get("outputs", []) for i in o["layers"]}
    kept = {}
    sheet_outs = []
    meta = None
    for i, l in enumerate(scene["layers"]):
        if l.get("enabled") is False:
            continue
        t0 = time.time()
        l = dict(l, _index=i)
        if l["type"] in game.SHEETS:
            img, frames, extras, m = game.render_sheet(l, ctx, scene.get("light"))
            buf = img
            for f in frames:
                sheet_outs.append((f["name"], img[f["y"]:f["y"] + f["h"], f["x"]:f["x"] + f["w"]], True))
            sheet_outs.extend(extras)
            meta = dict(m, frames=frames, atlas={"w": img.shape[1], "h": img.shape[0]})
        else:
            buf = render_layer(l, ctx, canvas)
        op = l.get("opacity", 1.0)
        canvas = blend(canvas, buf, l.get("blend", "normal"), op)
        if not quiet:
            print(f"  layer {i:>2} {l['type']:<9} {time.time() - t0:6.2f}s", flush=True)
        if l.get("id") in wanted:
            kept[l["id"]] = buf * op
    outputs = []
    for o in scene.get("outputs", []):
        c = np.zeros((h, w, 4), np.float32)
        for lid in o["layers"]:
            c = blend(c, kept[lid])
        c = post(c, scene.get("post"), seed, False)
        if o.get("crop"):
            x, y, cw, ch = o["crop"]
            c = c[int(round(y * h)):int(round((y + ch) * h)), int(round(x * w)):int(round((x + cw) * w))]
        outputs.append((o["name"], c, o.get("transparent", False)))
    if any("parallax" in o for o in scene.get("outputs", [])):
        meta = {"kind": "parallax", "size": [w, h], "layers": [{"name": o["name"], "parallax": o.get("parallax", 1.0), "transparent": o.get("transparent", False),
                "seamless_x": o.get("parallax", 1.0) > 0} for o in scene.get("outputs", [])]}
    outputs.extend(sheet_outs)
    transparent = bool(scene.get("transparent"))
    canvas = post(canvas, scene.get("post"), seed, not transparent)
    if with_meta:
        return canvas, transparent, seed, outputs, meta
    return canvas, transparent, seed, outputs


def inspect(img):
    a = img[..., 3]
    c = np.where(a[..., None] > 1e-5, img[..., :3] / np.maximum(a[..., None], 1e-5), 0)
    s = lin_to_srgb(np.clip(c, 0, 1))
    l = 0.299 * s[..., 0] + 0.587 * s[..., 1] + 0.114 * s[..., 2]
    gy, gx = np.gradient(l)
    st = {"mean_luma": float(l.mean()), "contrast": float(l.std()), "dark_fraction": float((l < 0.04).mean()),
          "clipped_fraction": float((s.max(-1) > 0.995).mean()), "edge_density": float((np.hypot(gx, gy) * 2 > 0.12).mean()),
          "transparent_fraction": float((a < 0.05).mean())}
    issues = []
    if st["transparent_fraction"] < 0.95:
        if st["contrast"] < 0.035:
            issues.append("almost no contrast: the image will look empty or flat")
        if st["mean_luma"] < 0.06:
            issues.append("very dark overall")
        if st["mean_luma"] > 0.93:
            issues.append("very bright / washed out")
        if st["clipped_fraction"] > 0.08:
            issues.append("too many clipped whites")
        if st["edge_density"] > 0.12:
            issues.append("busy image: simplify")
    st["issues"] = issues
    st["verdict"] = "ok" if not issues else "review"
    return st


def load_preset(name):
    path = _find(os.path.join("presets", name + ".json"))
    with open(path) as f:
        return json.load(f)


def list_presets():
    d = os.path.dirname(_find("presets/mountain-lake-sunset.json"))
    return sorted(f[:-5] for f in os.listdir(d) if f.endswith(".json") and not f.startswith("_"))
