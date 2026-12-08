"""Vector shapes layer and seamless tiles (Python port)."""
import math
import re
import numpy as np
from PIL import Image, ImageDraw
from .core import px, over, blend, blur, gradient, fbm, rand2, voronoi_p, hash2, smoothstep, hex_rgb, mix, M
from .layers import P

SS = 4


def _circle_pts(cx, cy, r, a0=0, a1=360, n=None):
    n = n or max(16, min(720, int(abs(a1 - a0) / 360 * 2 * math.pi * r / 1.5)))
    return [(cx + r * math.cos(math.radians(a0 + (a1 - a0) * i / n)), cy + r * math.sin(math.radians(a0 + (a1 - a0) * i / n))) for i in range(n + 1)]


def _rot(pts, cx, cy, deg):
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return [(cx + (x - cx) * c - (y - cy) * s, cy + (x - cx) * s + (y - cy) * c) for x, y in pts]


def parse_path(d):
    toks = re.findall(r"[MLHVCSQTZmlhvcsqtz]|-?\d*\.?\d+(?:[eE][-+]?\d+)?", d)
    out, pts = [], []
    p = start = (0.0, 0.0)
    last = None
    i, cmd = 0, "M"

    def num():
        nonlocal i
        v = float(toks[i])
        i += 1
        return v

    def bez(p0, c1, c2, e, n=24):
        for k in range(1, n + 1):
            t = k / n
            mt = 1 - t
            pts.append((mt ** 3 * p0[0] + 3 * mt * mt * t * c1[0] + 3 * mt * t * t * c2[0] + t ** 3 * e[0],
                        mt ** 3 * p0[1] + 3 * mt * mt * t * c1[1] + 3 * mt * t * t * c2[1] + t ** 3 * e[1]))

    while i < len(toks):
        if toks[i].isalpha():
            cmd = toks[i]
            i += 1
            if cmd in "Zz":
                if len(pts) > 1:
                    out.append((pts, True))
                pts, p, last = [], start, None
                continue
        rel = cmd.islower()
        o = p if rel else (0.0, 0.0)
        C = cmd.upper()
        if C == "M":
            if len(pts) > 1:
                out.append((pts, False))
            p = (o[0] + num(), o[1] + num())
            start = p
            pts = [p]
            cmd = "l" if rel else "L"
            last = None
        elif C == "L":
            p = (o[0] + num(), o[1] + num()); pts.append(p); last = None
        elif C == "H":
            p = (o[0] + num(), p[1]); pts.append(p); last = None
        elif C == "V":
            p = (p[0], o[1] + num()); pts.append(p); last = None
        elif C in "CS":
            if C == "C":
                c1 = (o[0] + num(), o[1] + num())
            else:
                c1 = (2 * p[0] - last[0], 2 * p[1] - last[1]) if last else p
            c2 = (o[0] + num(), o[1] + num())
            e = (o[0] + num(), o[1] + num())
            if not pts:
                pts.append(p)
            bez(p, c1, c2, e)
            last, p = c2, e
        elif C in "QT":
            if C == "Q":
                c = (o[0] + num(), o[1] + num())
            else:
                c = (2 * p[0] - last[0], 2 * p[1] - last[1]) if last else p
            e = (o[0] + num(), o[1] + num())
            if not pts:
                pts.append(p)
            bez(p, (p[0] + 2 / 3 * (c[0] - p[0]), p[1] + 2 / 3 * (c[1] - p[1])), (e[0] + 2 / 3 * (c[0] - e[0]), e[1] + 2 / 3 * (c[1] - e[1])), e)
            last, p = c, e
        else:
            raise ValueError(f"unsupported path command '{cmd}'")
    if len(pts) > 1:
        out.append((pts, False))
    return out


def geom_polys(it):
    """Returns (fill_polys, holes, stroke_paths[(pts, closed)]) in viewbox units."""
    s = it["shape"]
    if s == "circle":
        p = _circle_pts(it["cx"], it["cy"], it["r"], n=180)
        return [p], [], [(p, True)]
    if s == "ellipse":
        p = [(it["cx"] + it["rx"] * math.cos(t), it["cy"] + it["ry"] * math.sin(t)) for t in np.linspace(0, 2 * math.pi, 180)]
        p = _rot(p, it["cx"], it["cy"], it.get("rotate", 0))
        return [p], [], [(p, True)]
    if s == "rect":
        x, y, w, h = it["x"], it["y"], it["w"], it["h"]
        r = min(it.get("radius", 0), w / 2, h / 2)
        pts = []
        for cx, cy, a0 in ((x + w - r, y + r, -90), (x + w - r, y + h - r, 0), (x + r, y + h - r, 90), (x + r, y + r, 180)):
            pts += _circle_pts(cx, cy, r, a0, a0 + 90, n=12 if r > 0 else 1)
        pts = _rot(pts, x + w / 2, y + h / 2, it.get("rotate", 0))
        return [pts], [], [(pts, True)]
    if s == "ring":
        o = _circle_pts(it["cx"], it["cy"], it["r"] + it["width"] / 2, n=180)
        i = _circle_pts(it["cx"], it["cy"], max(it["r"] - it["width"] / 2, 0), n=180)
        return [o], [i], [(_circle_pts(it["cx"], it["cy"], it["r"], n=180), True)]
    if s == "arc":
        return [], [], [(_circle_pts(it["cx"], it["cy"], it["r"], it["start"], it["end"]), False)]
    if s == "polygon":
        p = [tuple(q) for q in it["points"]]
        return [p], [], [(p, True)]
    if s == "line":
        return [], [], [([tuple(q) for q in it["points"]], False)]
    if s == "path":
        subs = parse_path(it["d"])
        return [p for p, _ in subs], [], subs
    raise ValueError(f"unknown shape '{s}'")


def _paint(p, pal, vx, vy):
    if isinstance(p, str):
        return np.broadcast_to(pal.col(p), vx.shape + (3,))
    if "linear" in p:
        g = p["linear"]
        a, b = g["from"], g["to"]
        dx, dy = b[0] - a[0], b[1] - a[1]
        t = ((vx - a[0]) * dx + (vy - a[1]) * dy) / max(dx * dx + dy * dy, 1e-9)
        return gradient(g["stops"], pal, t)
    g = p["radial"]
    t = np.hypot(vx - g["center"][0], vy - g["center"][1]) / max(g["radius"], 1e-6)
    return gradient(g["stops"], pal, t)


def shapes(l, ctx, canvas):
    W, H = ctx.w, ctx.h
    vw, vh = P(l, "viewbox")
    fx, fy = W / vw, H / vh
    fit = P(l, "fit")
    if fit == "stretch":
        sx, sy, ox, oy = fx, fy, 0, 0
    else:
        s = max(fx, fy) if fit == "cover" else min(fx, fy)
        sx = sy = s
        ox, oy = (W - vw * s) / 2, (H - vh * s) / 2
    scale = min(sx, sy)
    out = np.zeros((H, W, 4), np.float32)
    for it in P(l, "items"):
        fills, holes, strokes = geom_polys(it)
        T = lambda pts: [(ox + x * sx, oy + y * sy) for x, y in pts]
        layers = []
        if it.get("fill") is not None and fills:
            layers.append(("fill", it["fill"], [T(p) for p in fills], [T(p) for p in holes], 0))
        if it.get("stroke"):
            st = it["stroke"]
            layers.append(("stroke", st["color"], [(T(p), c) for p, c in strokes], [], st["width"] * scale))
        blur_r = it.get("blur", 0) * scale
        for kind, paint, geo, hol, width in layers:
            allp = [q for g in geo for q in (g[0] if kind == "stroke" else g)]
            if not allp:
                continue
            pad = width / 2 + blur_r * 3 + 3
            x0 = max(int(min(q[0] for q in allp) - pad), 0)
            y0 = max(int(min(q[1] for q in allp) - pad), 0)
            x1 = min(int(max(q[0] for q in allp) + pad) + 1, W)
            y1 = min(int(max(q[1] for q in allp) + pad) + 1, H)
            if x1 <= x0 or y1 <= y0:
                continue
            img = Image.new("L", ((x1 - x0) * SS, (y1 - y0) * SS), 0)
            dr = ImageDraw.Draw(img)
            L = lambda pts: [((x - x0) * SS, (y - y0) * SS) for x, y in pts]
            if kind == "fill":
                for g in geo:
                    if len(g) > 2:
                        dr.polygon(L(g), fill=255)
                for g in hol:
                    if len(g) > 2:
                        dr.polygon(L(g), fill=0)
            else:
                ww = max(width * SS, 1)
                r = ww / 2
                for pts, closed in geo:
                    pp = L(pts + ([pts[0]] if closed else []))
                    for (ax, ay), (bx, by) in zip(pp[:-1], pp[1:]):
                        dx, dy = bx - ax, by - ay
                        ln = math.hypot(dx, dy)
                        if ln < 1e-6:
                            continue
                        nx, ny = -dy / ln * r, dx / ln * r
                        dr.polygon([(ax + nx, ay + ny), (bx + nx, by + ny), (bx - nx, by - ny), (ax - nx, ay - ny)], fill=255)
                    for q in (pp if len(pp) < 400 else pp[::2] + [pp[-1]]):
                        dr.ellipse([q[0] - r, q[1] - r, q[0] + r, q[1] + r], fill=255)
            m = np.asarray(img.resize((x1 - x0, y1 - y0), Image.BOX), dtype=np.float32) / 255
            if blur_r > 0:
                m = blur(m, blur_r)
            vx = (np.arange(x0, x1, dtype=np.float32)[None, :] + 0.5 - ox) / sx
            vy = (np.arange(y0, y1, dtype=np.float32)[:, None] + 0.5 - oy) / sy
            vx, vy = np.broadcast_arrays(vx, vy)
            col = _paint(paint, ctx.pal, vx, vy)
            out[y0:y1, x0:x1] = blend(out[y0:y1, x0:x1], px(col, m * it.get("opacity", 1.0)), it.get("blend", "normal"))
    sh = P(l, "shadow")
    if sh:
        sh = {"dx": 0, "dy": 8, "blur": 12, "color": "@ink", "opacity": 0.35, **sh}
        a = blur(out[..., 3], sh["blur"] * scale)
        dx, dy = int(round(sh["dx"] * scale)), int(round(sh["dy"] * scale))
        a = np.roll(np.roll(a, dy, 0), dx, 1)
        out = over(px(ctx.c(sh["color"]), a * sh["opacity"]), out)
    if P(l, "glow") > 0:
        b = blur(out, P(l, "glow_radius") * scale)
        out[..., :3] += b[..., :3] * P(l, "glow")
    return out


# ----------------------------------------------------------------------------- tiles

KINDS = ["grass", "stone", "water", "sand", "dirt", "brick", "wood", "snow", "lava"]
H_ = hex_rgb


def _pf(u, v, n, seed, oct_):
    return fbm(u * n, v * n, seed, oct_, 0.5, n, n)


def _lerp(a, b, t):
    t = np.clip(np.asarray(t, np.float32), 0, 1)[..., None] if np.ndim(t) else t
    return a + (b - a) * t


def tile(kind, u, v, lx, ly, t, seed):
    grain = (rand2(np.mod(lx, t), np.mod(ly, t), seed ^ 0xF00) - 0.5) * 0.06
    g1 = (1 + grain)[..., None]
    if kind == "grass":
        n = _pf(u, v, 4, seed, 4)
        c = mix(H_("#4c9a4a"), H_("#6fbf5a"), 0.5 + n * 0.9)
        f1, _, ids = voronoi_p(u * 14, v * 14, seed ^ 1, 14, 0.9)
        blade = (f1 < 0.09) & (((ids >> M(3)) & M(1)) == 1)
        c = np.where(blade[..., None], mix(c, np.broadcast_to(H_("#2f6e3a"), c.shape), 0.5), c)
        blade2 = (f1 < 0.07) & (((ids >> M(4)) & M(3)) == 0)
        c = np.where(blade2[..., None], mix(c, np.broadcast_to(H_("#a6e07a"), c.shape), 0.5), c)
        return c * g1
    if kind == "stone":
        f1, f2, ids = voronoi_p(u * 4, v * 4, seed, 4, 0.8)
        tone = (ids & M(0xFF)).astype(np.float32) / 255
        stone = mix(mix(H_("#8b8f98"), H_("#a9aeb6"), tone), H_("#7a7f87"), (_pf(u, v, 8, seed ^ 9, 3) * 0.5 + 0.5) * 0.5)
        b = smoothstep(0, 0.09, f2 - f1)
        f1b, _, _ = voronoi_p(u * 4 + 0.02, v * 4 + 0.02, seed, 4, 0.8)
        lit = np.clip((f1b - f1) * 18, -1, 1)
        stone = stone * (1 + lit * 0.12 * b)[..., None]
        return mix(H_("#4a4d55"), stone, b) * g1
    if kind == "water":
        w1 = _pf(u, v, 3, seed, 3)
        f1, f2, _ = voronoi_p(u * 5 + w1 * 0.6, v * 5 + w1 * 0.6, seed ^ 3, 5, 1.0)
        caus = 1 - smoothstep(0, 0.12, f2 - f1)
        base = mix(H_("#2f7fd0"), H_("#3fa0e6"), 0.5 + 0.6 * _pf(u, v, 2, seed ^ 5, 3))
        return mix(base, np.broadcast_to(H_("#bfe9ff"), base.shape), caus * 0.55)
    if kind == "sand":
        r = np.sin((v * 5 + 0.6 * _pf(u, v, 2, seed, 3)) * 2 * math.pi)
        base = mix(H_("#e8c98f"), H_("#f2dcac"), 0.5 + 0.3 * r)
        sp = rand2(np.mod(lx, t), np.mod(ly, t), seed ^ 0x51) > 0.985
        return np.where(sp[..., None], mix(base, np.broadcast_to(H_("#b88a4f"), base.shape), 0.6), base) * g1
    if kind == "dirt":
        base = mix(H_("#7a5233"), H_("#94683f"), 0.5 + _pf(u, v, 4, seed, 5))
        f1, _, ids = voronoi_p(u * 7, v * 7, seed ^ 8, 7, 0.9)
        peb = np.where((ids & M(7)) == 0, 1 - smoothstep(0.12, 0.2, f1), 0)
        return mix(base, np.broadcast_to(H_("#a88c6e"), base.shape), peb * 0.8) * g1
    if kind == "brick":
        rv = v * 4
        row = np.floor(rv)
        ru = u * 2 + np.where(np.mod(row, 2) == 1, 0.5, 0)
        fx, fy = ru - np.floor(ru), rv - row
        ids = hash2(np.mod(np.floor(ru), 2).astype(np.int64), row.astype(np.int64), seed)
        edge = np.minimum(np.minimum(fx, 1 - fx) / 2, np.minimum(fy, 1 - fy) / 4)
        brick = mix(H_("#b5553c"), H_("#c96f4f"), (ids & M(0xFF)).astype(np.float32) / 255)
        lit = np.where(fy < 0.2, 0.08, np.where(fy > 0.85, -0.1, 0))
        return mix(np.broadcast_to(H_("#d9cbb5") * 0.85, brick.shape), brick * (1 + lit)[..., None], smoothstep(0, 0.018, edge)) * g1
    if kind == "wood":
        pu = u * 4
        pi = np.floor(pu)
        fx = pu - pi
        ids = hash2(pi.astype(np.int64), np.zeros_like(pi, dtype=np.int64), seed)
        g = _pf(u * 0.25 + (ids & M(15)).astype(np.float32) * 0.1, v, 4, seed ^ 7, 3)
        ring = np.sin((g * 9 + fx * 2) * math.pi) * 0.5 + 0.5
        wood = mix(mix(H_("#9a6a3f"), H_("#b8834f"), (ids & M(0xFF)).astype(np.float32) / 255 * 0.7), H_("#7d5230"), ring * 0.35)
        return mix(np.broadcast_to(H_("#3d2a1b"), wood.shape), wood, smoothstep(0, 0.03, np.minimum(fx, 1 - fx))) * g1
    if kind == "snow":
        return mix(H_("#e8f0fa"), H_("#ffffff"), 0.5 + _pf(u, v, 3, seed, 4))
    if kind == "lava":
        w1 = _pf(u, v, 2, seed, 3)
        f1, f2, _ = voronoi_p(u * 4 + w1, v * 4 + w1, seed ^ 3, 4, 1.0)
        crack = 1 - smoothstep(0, 0.18, f2 - f1)
        crust = mix(H_("#2b1612"), H_("#4a2219"), 0.5 + _pf(u, v, 6, seed, 3))
        hot = mix(H_("#ff7a1a"), H_("#ffd23f"), crack * crack)
        return mix(crust, hot, crack)
    raise ValueError(f"unknown tile kind '{kind}'. Available: {', '.join(KINDS)}")


def tileset(l, ctx, canvas):
    t = max(int(P(l, "tile")), 8)
    cols = max(int(P(l, "columns")), 1)
    kinds = P(l, "kinds")
    out = np.zeros((ctx.h, ctx.w, 4), np.float32)
    seed = ctx.sd(P(l, "seed"), 0x900)
    ly, lx = np.mgrid[0:t, 0:t]
    acc = None
    for idx, k in enumerate(kinds):
        cx, cy = idx % cols, idx // cols
        if (cy + 1) * t > ctx.h or (cx + 1) * t > ctx.w:
            continue
        acc = 0
        for sx, sy in ((0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)):
            acc = acc + tile(k, (lx + sx) / t, (ly + sy) / t, lx, ly, t, seed)
        out[cy * t:(cy + 1) * t, cx * t:(cx + 1) * t] = px(acc / 4, np.ones((t, t), np.float32))
    return out
