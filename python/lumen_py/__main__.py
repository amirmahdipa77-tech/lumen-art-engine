"""CLI: python -m lumen_py render scene.json -o out.png [--size desktop] [--seed N] [--palette NAME] [--preview]
       python -m lumen_py preset list | preset render NAME -o out.png | preset show NAME
       python -m lumen_py palette list | check scene.json | inspect image.png"""
import argparse
import json
import os
import sys
import time
import numpy as np
from PIL import Image
from .render import render_scene, load_preset, list_presets, to_image, inspect
from .core import load_palettes, srgb_to_lin


def _render(scene, a):
    t0 = time.time()
    img, transparent, seed, outs, meta = render_scene(scene, a.size, a.seed, a.palette, a.preview, a.quiet, with_meta=True)
    to_image(img, transparent, seed).save(a.output, optimize=True)
    print(f"lumen_py: wrote {a.output} in {time.time() - t0:.1f}s")
    stem, ext = os.path.splitext(a.output)
    for name, c, tr in outs:
        to_image(c, tr, seed).save(f"{stem}_{name}.png", optimize=True)
        print(f"lumen_py: wrote {stem}_{name}.png")
    if meta is not None:
        from . import __version__
        base = os.path.basename(stem)
        meta = dict(meta, generator=f"lumen_py {__version__}", seed=seed, image=os.path.basename(a.output))
        for f in meta.get("frames", []) + meta.get("layers", []):
            f["file"] = f"{base}_{f['name']}.png"
        with open(stem + ".json", "w") as fh:
            json.dump(meta, fh, indent=2)
        print(f"lumen_py: wrote {stem}.json")
    st = inspect(img)
    if not transparent:
        print(f"lumen_py: quality {st['verdict']} (luma {st['mean_luma']:.2f}, contrast {st['contrast']:.2f})" + (" — " + "; ".join(st["issues"]) if st["issues"] else ""))


def check(scene):
    errs, warns = [], []
    from .layers import DEFAULTS
    if not isinstance(scene.get("layers"), list) or not scene["layers"]:
        errs.append('missing or empty "layers": start with a sky or fill layer')
    from . import game
    for i, l in enumerate(scene.get("layers", [])):
        t = l.get("type")
        if t in game.RUST_ONLY:
            errs.append(f"layer {i}: '{t}' needs the Rust engine (prebuilt lumen binary); lumen_py supports icons, ui_kit, topdown_tiles")
            continue
        if t in game.DEFAULTS:
            for k in l:
                if k not in game.DEFAULTS[t] and k not in ("type", "opacity", "blend", "id", "enabled") and not k.startswith("_"):
                    errs.append(f"layer {i} ({t}): unknown key '{k}'. Known: {', '.join(game.DEFAULTS[t])}")
            continue
        if t not in DEFAULTS or t == "post":
            errs.append(f"layer {i}: unknown type '{t}'")
            continue
        for k in l:
            if k not in DEFAULTS[t] and k not in ("type", "opacity", "blend", "id", "enabled") and not k.startswith("_"):
                errs.append(f"layer {i} ({t}): unknown key '{k}'. Known: {', '.join(DEFAULTS[t])}")
    if not errs and not any(l.get("type") in game.DEFAULTS for l in scene.get("layers", [])):
        try:
            render_scene(dict(scene, outputs=[]), size=(64, 40), preview=True, quiet=True)
        except Exception as e:  # noqa
            errs.append(str(e))
    return errs, warns


def main(argv=None):
    ap = argparse.ArgumentParser(prog="lumen_py", description="Lumen Python reference renderer (numpy + Pillow)")
    sub = ap.add_subparsers(dest="cmd", required=True)

    def rargs(p):
        p.add_argument("-o", "--output", default="out.png")
        p.add_argument("--size")
        p.add_argument("--seed", type=int)
        p.add_argument("--palette")
        p.add_argument("--preview", action="store_true")
        p.add_argument("-q", "--quiet", action="store_true")
    r = sub.add_parser("render"); r.add_argument("scene"); rargs(r)
    pr = sub.add_parser("preset"); ps = pr.add_subparsers(dest="pcmd", required=True)
    ps.add_parser("list")
    prr = ps.add_parser("render"); prr.add_argument("name"); rargs(prr)
    psh = ps.add_parser("show"); psh.add_argument("name")
    pa = sub.add_parser("palette"); pa.add_argument("pcmd", choices=["list"])
    c = sub.add_parser("check"); c.add_argument("scene")
    ins = sub.add_parser("inspect"); ins.add_argument("image")
    a = ap.parse_args(argv)
    try:
        if a.cmd == "render":
            scene = json.load(open(a.scene))
            errs, _ = check(scene)
            if errs:
                for e in errs:
                    print("error:", e)
                return 1
            _render(scene, a)
        elif a.cmd == "preset":
            if a.pcmd == "list":
                for n in list_presets():
                    print(f"{n:<22} {load_preset(n).get('description', '')}")
            elif a.pcmd == "show":
                print(json.dumps(load_preset(a.name), indent=1))
            else:
                _render(load_preset(a.name), a)
        elif a.cmd == "palette":
            for n, p in load_palettes().items():
                print(f"{n:<16} {p['mood']}")
        elif a.cmd == "check":
            errs, warns = check(json.load(open(a.scene)))
            for w in warns:
                print("warning:", w)
            for e in errs:
                print("error:", e)
            print("ok: scene is valid" if not errs else "")
            return 1 if errs else 0
        elif a.cmd == "inspect":
            im = np.asarray(Image.open(a.image).convert("RGBA"), np.float32) / 255
            al = im[..., 3:4]
            img = np.concatenate([srgb_to_lin(im[..., :3]) * al, al], -1)
            print(json.dumps(inspect(img), indent=1))
    except (ValueError, KeyError, FileNotFoundError) as e:
        print("error:", e)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
