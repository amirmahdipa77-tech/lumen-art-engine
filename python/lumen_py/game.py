"""Game-art layers for the Python fallback (port of crates/lumen-core/src/game/*):
shared 2D light, lit SDF parts (icons, ui_kit) and seamless top-down tiles (topdown_tiles).

`scenery`, `light_shafts` and `terrain_tiles` (parallax environments, platformer autotiles) are
Rust-only: use the prebuilt `lumen` binary for those presets."""
import math
import numpy as np
from .core import fbm, rand2, smoothstep, voronoi_p, px, over, blur, hex_rgb

RUST_ONLY = {"scenery", "light_shafts", "terrain_tiles"}
SHEETS = {"icons", "ui_kit", "topdown_tiles"}

LIGHT_DEFAULT = dict(angle=125.0, elevation=40.0, color="#fff1d2", intensity=1.0, ambient="#9fc4ff", ambient_strength=0.38,
                     bounce="#c9a66b", bounce_strength=0.12, rim=0.55, shadow=0.55, shadow_color="#1b2340", shadow_length=0.0,
                     ao=0.6, terminator=0.35)
ICONS_DEFAULT = dict(cell=256, columns=4, items=["gem", "potion_red", "potion_blue", "coin", "sword", "shield", "bow", "scroll", "key", "chest", "heart", "mushroom"],
                     outline=5.0, outline_color="#1a1426", shadow=0.45, rim=0.5, rim_color="#9fd8ff", seed=0)
UI_DEFAULT = dict(panel="#2b3350", trim="#d9a441", primary="#3f8cff", secondary="#3fbf6a", health="#e5394f", mana="#3d86ff", stamina="#f2b632", scale=1.0, seed=0)
TOPDOWN_DEFAULT = dict(tile=128, kinds=["grass", "dirt", "cobble", "water", "sand", "brick", "planks", "lava"], variants=3, preview=True, seed=0)
DEFAULTS = {"icons": ICONS_DEFAULT, "ui_kit": UI_DEFAULT, "topdown_tiles": TOPDOWN_DEFAULT}


def C(h):
    return np.asarray(hex_rgb(h), np.float32) if isinstance(h, str) else np.asarray(h, np.float32)


def norm(v):
    l = np.sqrt(sum(c * c for c in v))
    l = np.maximum(l, 1e-6)
    return [c / l for c in v]


def clamp01(x):
    return np.clip(x, 0.0, 1.0)


def luma(c):
    return 0.2126 * c[..., 0] + 0.7152 * c[..., 1] + 0.0722 * c[..., 2]


def saturate(c, k):
    l = luma(c)[..., None]
    return l + (c - l) * k


class Lit:
    def __init__(self, light, ctx):
        L = dict(LIGHT_DEFAULT)
        L.update(light or {})
        a = math.radians(L["angle"])
        e = math.radians(min(max(L["elevation"], 0), 89))
        self.l2 = (math.cos(a), -math.sin(a))
        self.l = norm([self.l2[0] * math.cos(e), self.l2[1] * math.cos(e), math.sin(e)])
        col = lambda s: np.asarray(ctx.c(s), np.float32)
        self.color = col(L["color"]) * L["intensity"]
        self.ambient = col(L["ambient"]) * L["ambient_strength"]
        self.bounce = col(L["bounce"]) * L["bounce_strength"]
        self.rim = L["rim"]
        self.terminator = L["terminator"]
        self.ao = L["ao"]

    def shade(self, albedo, n, ao=1.0, vis=1.0):
        ndl = n[0] * self.l[0] + n[1] * self.l[1] + n[2] * self.l[2]
        d = smoothstep(-0.12, 0.55, ndl) * (0.35 + 0.65 * clamp01(ndl + 0.2)) * vis
        up = clamp01(-n[1] * 0.5 + 0.5)
        down = clamp01(n[1])
        light = self.color * d[..., None] + self.ambient * (0.45 + 0.55 * up)[..., None] + self.bounce * down[..., None]
        c = albedo * light * np.asarray(ao)[..., None] if np.ndim(ao) else albedo * light * ao
        if self.terminator > 0:
            band = np.maximum(1 - ((ndl - 0.05) / 0.22) ** 2, 0) * vis
            c = c + saturate(albedo, 1.6) * self.color * (band * self.terminator * 0.18)[..., None]
        return c


# ----------------------------------------------------------------------------- SDF helpers (vectorised)

def s_circle(cx, cy, r):
    return lambda X, Y: np.hypot(X - cx, Y - cy) - r


def s_ellipse(cx, cy, rx, ry):
    def f(X, Y):
        dx = (X - cx) / rx
        dy = (Y - cy) / ry
        k = np.sqrt(dx * dx + dy * dy)
        g = np.maximum(np.sqrt((dx / rx) ** 2 + (dy / ry) ** 2), 1e-6)
        return (k * k - 1) / np.maximum(2 * g * np.maximum(k, 1e-6), 1e-6)
    return f


def rrect_d(X, Y, cx, cy, hw, hh, r):
    r = min(r, hw, hh)
    qx = np.abs(X - cx) - hw + r
    qy = np.abs(Y - cy) - hh + r
    return np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - r


def s_rrect(x0, y0, x1, y1, r):
    cx, cy, hw, hh = (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2, (y1 - y0) / 2
    return lambda X, Y: rrect_d(X, Y, cx, cy, hw, hh, r)


def seg_d(X, Y, ax, ay, bx, by):
    vx, vy = bx - ax, by - ay
    t = np.clip(((X - ax) * vx + (Y - ay) * vy) / max(vx * vx + vy * vy, 1e-9), 0, 1)
    return np.hypot(X - ax - vx * t, Y - ay - vy * t), t


def s_capsule(a, b, ra, rb):
    def f(X, Y):
        d, t = seg_d(X, Y, a[0], a[1], b[0], b[1])
        return d - (ra + (rb - ra) * t)
    return f


def s_poly(pts):
    pts = [tuple(p) for p in pts]

    def f(X, Y):
        d = np.full(X.shape, 1e9, np.float32)
        inside = np.zeros(X.shape, bool)
        n = len(pts)
        j = n - 1
        for i in range(n):
            a, b = pts[j], pts[i]
            dd, _ = seg_d(X, Y, a[0], a[1], b[0], b[1])
            d = np.minimum(d, dd)
            if a[1] != b[1]:
                cond = ((b[1] > Y) != (a[1] > Y)) & (X < (a[0] - b[0]) * (Y - b[1]) / (a[1] - b[1]) + b[0])
                inside ^= cond
            j = i
        return np.where(inside, -d, d)
    return f


def s_rbox(cx, cy, hw, hh, r, ang):
    c, s = math.cos(ang), math.sin(ang)

    def f(X, Y):
        dx, dy = X - cx, Y - cy
        return rrect_d(dx * c + dy * s, -dx * s + dy * c, 0, 0, hw, hh, r)
    return f


def smin(a, b, k):
    h = np.clip(0.5 + 0.5 * (b - a) / k, 0, 1)
    return b + (a - b) * h - k * h * (1 - h)


def u_(a, b):
    return lambda X, Y: np.minimum(a(X, Y), b(X, Y))


def sub_(a, b):
    return lambda X, Y: np.maximum(a(X, Y), -b(X, Y))


def inter_(a, b):
    return lambda X, Y: np.maximum(a(X, Y), b(X, Y))


def su_(a, b, k):
    return lambda X, Y: smin(a(X, Y), b(X, Y), k)


def off_(a, o):
    return lambda X, Y: a(X, Y) + o


def place(a, k, ox, oy):
    return lambda X, Y: a((X - ox) / k, (Y - oy) / k) * k


# ----------------------------------------------------------------------------- lit parts

class Part:
    def __init__(self, sd, color):
        self.sd, self.color = sd, C(color)
        self.grad, self.kind, self.profile, self.bevel = 0.25, "matte", ("bevel",), 8.0
        self.spec, self.gloss, self.tex, self.alpha, self.clip, self.sil, self.glow = 0.25, 24.0, None, 1.0, None, True, 0.0

    def metal(self):
        self.kind, self.spec, self.gloss = "metal", 0.9, 40.0
        return self

    def gem(self):
        self.kind, self.spec, self.gloss = "gem", 1.0, 60.0
        return self

    def glass(self):
        self.kind, self.spec, self.gloss = "glass", 1.0, 70.0
        return self

    def emissive(self, g):
        self.kind, self.glow = "emissive", g
        return self

    def prof(self, p, bevel=0.0):
        self.profile, self.bevel = p, bevel
        return self

    def tx(self, t):
        self.tex = t
        return self

    def sp(self, s, g):
        self.spec, self.gloss = s, g
        return self

    def gr(self, g):
        self.grad = g
        return self

    def al(self, a):
        self.alpha = a
        return self

    def cl(self, i):
        self.clip = i
        return self

    def deco(self):
        self.sil = False
        return self


FLAT = ("facet", (0.0, 0.0, 1.0))


def _slope(kind, d, b):
    b = max(b, 0.5)
    t = d / b
    if kind == "bevel":
        return np.where(t >= 1, 0.0, 1.2 * np.clip(1 - t, 0, 1) ** 1.5)
    if kind == "dome":
        s = 1 - np.minimum(t, 1)
        return np.minimum(s / np.sqrt(np.maximum(1 - s * s, 0.02)), 4.0) * 0.6
    if kind == "chamfer":
        return np.where(d < b, 0.9, 0.0)
    if kind == "inset":
        return np.where(t >= 1, 0.0, -0.9 * np.clip(1 - t, 0, 1))
    return np.zeros_like(d)


STYLE = dict(outline=5.0, outline_color="#1a1426", shadow=0.45, shadow_offset=7.0, shadow_blur=7.0, rim=0.45, rim_color="#9fd8ff", sky="#dfefff", ground="#4a3a33")


def render_parts(parts, w, h, lit, st, seed, ss=2):
    st = {**STYLE, **st}
    xs = (np.arange(w * ss, dtype=np.float32) + 0.5) / ss
    ys = (np.arange(h * ss, dtype=np.float32) + 0.5) / ss
    X, Y = np.meshgrid(xs, ys)
    sd_u = np.full(X.shape, 1e9, np.float32)
    for p in parts:
        if p.sil:
            sd_u = np.minimum(sd_u, p.sd(X, Y))
    cov = lambda d: np.clip(0.5 - d * ss, 0, 1)
    oc = C(st["outline_color"])
    sil_a = cov(sd_u - st["outline"])
    sh = blur(sil_a[..., None], st["shadow_blur"] * ss)[..., 0]
    ox, oy = int(round(-lit.l2[0] * st["shadow_offset"] * ss)), int(round(-lit.l2[1] * st["shadow_offset"] * ss))
    shs = np.zeros_like(sh)
    H2, W2 = sh.shape
    shs[max(oy, 0):H2 + min(oy, 0), max(ox, 0):W2 + min(ox, 0)] = sh[max(-oy, 0):H2 - max(oy, 0), max(-ox, 0):W2 - max(ox, 0)]
    acc = px(np.zeros(3, np.float32), shs * st["shadow"])
    acc = over(acc, px(oc, sil_a))
    sky, ground, rimc = C(st["sky"]), C(st["ground"]), C(st["rim_color"])
    hv = norm([lit.l[0], lit.l[1], lit.l[2] + 1.0])
    for p in parts:
        d = p.sd(X, Y)
        a = cov(d) * p.alpha
        if p.clip is not None:
            a = a * cov(parts[p.clip].sd(X, Y))
        if not np.any(a > 0):
            continue
        din = np.maximum(-d, 0)
        e = 0.75
        pk = p.profile[0]
        if pk == "facet":
            n = norm([np.full(X.shape, p.profile[1][0]), np.full(X.shape, p.profile[1][1]), np.full(X.shape, p.profile[1][2])])
        else:
            gx = (p.sd(X + e, Y) - p.sd(X - e, Y)) / (2 * e)
            gy = (p.sd(X, Y + e) - p.sd(X, Y - e)) / (2 * e)
            if pk == "cyl":
                ang = p.profile[1]
                ax, ay = math.cos(ang), math.sin(ang)
                across = -gx * ay + gy * ax
                k = clamp01(1 - din / max(p.bevel, 1))
                s = np.sign(across) * np.sqrt(k)
                n = norm([-ay * s, ax * s, np.sqrt(np.maximum(1 - s * s, 0.05))])
            else:
                sl = _slope(pk, din, p.bevel)
                n = norm([gx * sl, gy * sl, np.ones_like(gx)])
        alb = np.broadcast_to(p.color, X.shape + (3,)).astype(np.float32)
        ndl = n[0] * lit.l[0] + n[1] * lit.l[1] + n[2] * lit.l[2]
        t = p.tex
        if t:
            if t[0] == "wood":
                ax, ay = math.cos(t[1]), math.sin(t[1])
                along, across = X * ax + Y * ay, -X * ay + Y * ax
                g = np.sin(across * 0.32 + fbm(along * 0.02, across * 0.08, seed ^ 3, 3) * 4.0)
                alb = alb * (0.86 + 0.12 * g + 0.06 * fbm(along * 0.1, across * 0.5, seed ^ 4, 2))[..., None]
            elif t[0] == "leather":
                alb = alb * (0.92 + 0.1 * fbm(X * 0.25, Y * 0.25, seed ^ 5, 3))[..., None]
            elif t[0] == "paper":
                alb = alb * (0.95 + 0.06 * fbm(X * 0.08, Y * 0.08, seed ^ 6, 3) + 0.03 * fbm(X * 0.6, Y * 0.6, seed ^ 7, 2))[..., None]
            elif t[0] == "brushed":
                ax, ay = math.cos(t[1]), math.sin(t[1])
                alb = alb * (0.96 + 0.05 * fbm((-X * ay + Y * ax) * 0.9, (X * ax + Y * ay) * 0.02, seed ^ 8, 2))[..., None]
            elif t[0] == "bands":
                ax, ay = math.cos(t[1]), math.sin(t[1])
                f = np.mod((X * ax + Y * ay) / t[2], 1.0)
                alb = alb * (0.82 + 0.25 * smoothstep(0, 0.25, f) * smoothstep(1.0, 0.7, f))[..., None]
        if p.kind == "metal":
            env = ground + (sky - ground) * clamp01(0.5 - n[1] * 0.9 + 0.1)[..., None]
            c = lit.shade(alb, n) * 0.55 + env * alb * 0.55
        elif p.kind == "gem":
            c = alb * (0.25 + 0.75 * clamp01(ndl * 0.8 + 0.35))[..., None] + (alb * 0.85 + 0.15) * 0.35 * clamp01(n[1] + 0.4)[..., None]
        elif p.kind == "glass":
            env = ground + (sky - ground) * clamp01(0.5 - n[1] * 0.9)[..., None]
            c = alb * 0.55 + env * alb * 0.35 + 0.08
        elif p.kind == "emissive":
            c = alb * (0.85 + 0.15 * clamp01(ndl))[..., None] + alb * p.glow
        else:
            c = lit.shade(alb, n)
        if p.grad > 0:
            c = c * (1 - p.grad * clamp01(n[1] * 0.6 + 0.25) * 0.6)[..., None]
        if p.spec > 0:
            s = clamp01(n[0] * hv[0] + n[1] * hv[1] + n[2] * hv[2]) ** p.gloss * p.spec
            tint = alb * 0.45 + 0.55 if p.kind == "metal" else np.ones(3, np.float32)
            c = c + lit.color * tint * s[..., None]
        edge = smoothstep(-6.0, 0.0, sd_u)
        if st["rim"] > 0:
            n2 = np.maximum(np.hypot(n[0], n[1]), 1e-4)
            away = clamp01(-(n[0] * lit.l2[0] + n[1] * lit.l2[1]) / n2)
            c = c + rimc * (alb * 0.5 + 0.5) * (edge * away * st["rim"] * 0.6)[..., None]
        acc = over(acc, px(c, a))
    return acc.reshape(h, ss, w, ss, 4).mean(axis=(1, 3))


# ----------------------------------------------------------------------------- icons

PI = math.pi


def rot(p, c, a):
    s, co = math.sin(a), math.cos(a)
    dx, dy = p[0] - c[0], p[1] - c[1]
    return (c[0] + dx * co - dy * s, c[1] + dx * s + dy * co)


def icon_parts(name):
    v = []
    W = (1.0, 1.0, 1.0)
    if name == "gem":
        base = C("#22c98a")
        t1, t2, g1, g2, m1, m2, c = (92, 66), (164, 66), (44, 108), (212, 108), (104, 108), (152, 108), (128, 220)
        for pts, n, k in [([g1, m1, c], (-0.55, 0.3, 0.78), 0.8), ([m1, m2, c], (0, 0.25, 0.97), 1.0), ([m2, g2, c], (0.6, 0.3, 0.74), 0.7),
                          ([t1, m1, g1], (-0.6, -0.55, 0.58), 1.0), ([t2, g2, m2], (0.6, -0.5, 0.62), 0.8), ([t1, t2, m2, m1], (-0.05, -0.35, 0.94), 1.05)]:
            v.append(Part(s_poly(pts), base * k).gem().prof(("facet", n)).gr(0))
        v.append(Part(s_poly([(106, 74), (128, 74), (120, 100), (102, 100)]), "#eafff6").deco().prof(("facet", (-0.2, -0.4, 0.9))).al(0.75))
        v.append(Part(s_capsule((60, 108), (196, 108), 1.6, 1.6), "#c8ffe9").deco().al(0.7).sp(0, 1))
        v.append(Part(s_capsule(t1, g1, 1.4, 1.4), "#d9fff0").deco().al(0.8).sp(0, 1))

        def star(X, Y, cx=184, cy=64, r=22):
            dx, dy = np.abs(X - cx), np.abs(Y - cy)
            return np.sqrt(dx * dy) * 2.2 + (dx + dy) * 0.18 - r * 0.35 + np.maximum(np.hypot(dx, dy) - r, 0)
        v.append(Part(star, "#ffffff").deco().prof(FLAT).emissive(0.6))
    elif name in ("potion_red", "potion_blue"):
        red = name == "potion_red"
        liquid, ll, glass = ("#e8304e", "#ff8a8a", "#cfe8f3") if red else ("#2f7bff", "#7fd0ff", "#cfe8f3")
        llw = C(ll) * 0.6 + 0.4
        if red:
            v.append(Part(u_(s_circle(128, 152, 70), s_rrect(108, 62, 148, 110, 8)), glass).glass().prof(("dome",), 70).al(0.9))
            v.append(Part(lambda X, Y: np.maximum(np.hypot(X - 128, Y - 152) - 62, 128 + 6 * np.sin(X * 0.07) - Y), liquid).emissive(0.12).prof(("dome",), 62).cl(0).deco())
            v.append(Part(s_ellipse(128, 136, 58, 7), ll).deco().prof(("facet", (0, -0.6, 0.8))).al(0.9))
            for bx, by, br in [(150, 176, 8), (118, 192, 5), (162, 154, 4)]:
                v.append(Part(s_circle(bx, by, br), llw).deco().prof(("dome",), br).al(0.85))
            v.append(Part(s_rrect(100, 54, 156, 70, 6), C(glass) * 0.9).glass().prof(("cyl", 0.0), 8))
            v.append(Part(s_rrect(110, 28, 146, 60, 7), "#b5774a").tx(("wood", PI / 2)).prof(("cyl", PI / 2), 18).sp(0.15, 10))
            v.append(Part(lambda X, Y: np.maximum(np.maximum(np.abs(np.hypot(X - 128, Y - 152) - 52) - 5, Y - 150), X - 110), W).deco().al(0.8).sp(0, 1).prof(FLAT))
            v.append(Part(s_circle(158, 118, 6), W).deco().al(0.9).prof(FLAT))
        else:
            v.append(Part(su_(s_rrect(84, 104, 172, 222, 26), s_rrect(110, 56, 146, 112, 6), 14), glass).glass().prof(("cyl", PI / 2), 44).al(0.9))
            v.append(Part(lambda X, Y: np.maximum(rrect_d(X, Y, 128, 163, 38, 53, 22), 124 + 5 * np.cos(X * 0.08) - Y), liquid).emissive(0.15).prof(("cyl", PI / 2), 38).cl(0).deco())
            v.append(Part(s_ellipse(128, 126, 37, 5), ll).deco().prof(("facet", (0, -0.6, 0.8))))
            for bx, by, br in [(108, 190, 6), (140, 170, 4.5), (124, 206, 3.5)]:
                v.append(Part(s_circle(bx, by, br), llw).deco().prof(("dome",), br).al(0.85))
            v.append(Part(s_rrect(104, 48, 152, 62, 6), C(glass) * 0.9).glass().prof(("cyl", 0.0), 7))
            v.append(Part(s_rrect(112, 22, 144, 52, 7), "#a86d45").tx(("wood", PI / 2)).prof(("cyl", PI / 2), 16).sp(0.15, 10))
            v.append(Part(s_rrect(94, 116, 104, 206, 5), W).deco().al(0.7).sp(0, 1).prof(FLAT))
            v.append(Part(s_circle(98, 100, 4), W).deco().al(0.85).prof(FLAT))
    elif name == "coin":
        gold = C("#f2b632")
        v.append(Part(s_circle(128, 140, 86), "#b9781c").metal().prof(("cyl", 0.0), 20))
        v.append(Part(s_circle(128, 128, 86), gold).metal().prof(("bevel",), 14).tx(("brushed", 0.3)))
        v.append(Part(s_circle(128, 128, 62), gold * 0.92).metal().prof(("inset",), 8).deco())
        pts = []
        for i in range(10):
            a = -PI / 2 + i * PI / 5
            r = 40 if i % 2 == 0 else 17
            pts.append((128 + math.cos(a) * r, 130 + math.sin(a) * r))
        v.append(Part(s_poly(pts), gold * 0.7 + C("#fff2b0") * 0.3).metal().prof(("bevel",), 7).deco())
    elif name == "sword":
        c = (128, 128)
        R = lambda p: rot(p, c, PI / 4)
        tip, bl, br, sl, sr, mb, mt = R((128, 22)), R((108, 150)), R((148, 150)), R((108, 52)), R((148, 52)), R((128, 150)), R((128, 46))
        steel = C("#c9d4e3")
        v.append(Part(s_poly([bl, sl, tip, mt, mb]), steel).metal().prof(("facet", (-0.45, -0.45, 0.77))).tx(("brushed", PI / 4)))
        v.append(Part(s_poly([mb, mt, tip, sr, br]), steel * 0.8).metal().prof(("facet", (0.35, 0.35, 0.87))).tx(("brushed", PI / 4)))
        v.append(Part(s_capsule(R((128, 140)), R((128, 70)), 3.5, 2.0), steel * 0.6).metal().prof(("inset",), 3).deco())
        g = R((128, 158))
        v.append(Part(s_rbox(g[0], g[1], 46, 10, 8, PI / 4), "#e3a72f").metal().prof(("cyl", PI / 4), 10))
        v.append(Part(s_capsule(R((128, 168)), R((128, 210)), 9, 9), "#6b3f2a").prof(("cyl", -PI / 4), 9).tx(("bands", PI / 4, 9.0)).sp(0.1, 8))
        p = R((128, 222))
        v.append(Part(s_circle(p[0], p[1], 14), "#e3a72f").metal().prof(("dome",), 14))
        v.append(Part(s_circle(g[0], g[1], 7), "#e8457a").gem().prof(("dome",), 7).deco())
    elif name == "shield":
        def shape(inset):
            def f(X, Y):
                top = rrect_d(X, Y, 128, 84, 76, 38, 14)
                low = np.maximum(np.maximum(np.hypot(X - 74.4, Y - 110) - 129.6, np.hypot(X - 181.6, Y - 110) - 129.6), 100 - Y)
                return np.minimum(top, low) + inset
            return f
        v.append(Part(shape(0), "#b8c2d1").metal().prof(("bevel",), 12).tx(("brushed", 0.0)))
        v.append(Part(shape(16), "#2d5fb8").prof(("dome",), 70).deco().sp(0.25, 16))
        chev = s_poly([(78, 96), (128, 140), (178, 96), (178, 122), (128, 166), (78, 122)])
        v.append(Part(inter_(chev, shape(16)), "#f0b93a").metal().prof(("bevel",), 6).deco())
        for rx, ry in [(70, 64), (186, 64), (128, 58), (84, 170), (172, 170), (128, 214)]:
            v.append(Part(s_circle(rx, ry, 6), "#e8edf5").metal().prof(("dome",), 6).deco())
    elif name == "bow":
        cx, cy, r = 206, 128, 112

        def limb(X, Y):
            dx, dy = X - cx, Y - cy
            ang = np.arctan2(dy, dx)
            t = np.clip((np.abs(ang) - PI * 0.62) / (PI * 0.38), 0, 1)
            half = 3.5 + 8 * t ** 0.6
            d = np.abs(np.hypot(dx, dy) - r) - half
            return np.maximum(d, (PI * 0.62 - np.abs(ang)) * r)
        v.append(Part(limb, "#9a5b32").tx(("wood", PI / 2)).prof(("dome",), 10).sp(0.3, 18))
        top = (cx + math.cos(PI * 0.62) * r, cy - math.sin(PI * 0.62) * r)
        bot = (top[0], 256 - top[1])
        v.append(Part(s_circle(top[0], top[1], 7), "#e3a72f").metal().prof(("dome",), 7))
        v.append(Part(s_circle(bot[0], bot[1], 7), "#e3a72f").metal().prof(("dome",), 7))
        v.append(Part(s_rrect(78, 106, 110, 150, 9), "#4a2c22").tx(("bands", PI / 2, 8.0)).prof(("cyl", PI / 2), 16))
        v.append(Part(s_capsule(top, bot, 1.8, 1.8), "#efe6d2").sp(0, 1).prof(FLAT))
        v.append(Part(s_capsule((92, 128), (206, 128), 3.5, 3.5), "#c9925c").tx(("wood", 0.0)).prof(("cyl", 0.0), 3.5).deco())
        v.append(Part(s_poly([(70, 128), (96, 116), (92, 128), (96, 140)]), "#c9d4e3").metal().prof(("facet", (-0.3, -0.3, 0.9))))
        v.append(Part(s_poly([(190, 128), (212, 112), (222, 114), (204, 128), (222, 142), (212, 144)]), "#e8457a").prof(("bevel",), 3))
    elif name == "scroll":
        paper = C("#f1e2bf")
        v.append(Part(lambda X, Y: rrect_d(X, Y, 128, 128, 62, 64, 4), paper).tx(("paper",)).prof(("bevel",), 10).sp(0.05, 8).gr(0.2))
        v.append(Part(s_rrect(84, 92, 172, 96, 2), paper * 0.7).deco().prof(("inset",), 2))
        v.append(Part(s_rrect(84, 160, 172, 164, 2), paper * 0.7).deco().prof(("inset",), 2))
        v.append(Part(s_ellipse(128, 128, 22, 22), paper * 0.8).deco().prof(("inset",), 4))
        for cy in (60, 196):
            v.append(Part(s_rrect(54, cy - 16, 202, cy + 16, 16), paper * 0.92).tx(("paper",)).prof(("cyl", 0.0), 16).sp(0.1, 10))
            for ex in (54, 202):
                v.append(Part(s_ellipse(ex, cy, 7, 15), "#8a5a3a").prof(("dome",), 7).deco())
        v.append(Part(s_poly([(150, 176), (164, 176), (170, 226), (160, 218), (150, 228)]), "#b3263a").prof(("bevel",), 3))
        v.append(Part(lambda X, Y: np.hypot(X - 164, Y - 170) - 18 + 1.5 * np.sin(np.arctan2(Y - 170, X - 164) * 9), "#d03a4c").prof(("dome",), 16).sp(0.5, 30))
        v.append(Part(s_circle(164, 170, 9), "#d03a4c").prof(("inset",), 4).deco())
    elif name == "key":
        gold = C("#e9b23a")
        c, a = (128, 128), PI / 4
        R = lambda p: rot(p, c, a)
        bc = R((128, 64))
        v.append(Part(sub_(s_circle(bc[0], bc[1], 40), s_circle(bc[0], bc[1], 17)), gold).metal().prof(("dome",), 12))
        v.append(Part(s_capsule(R((128, 100)), R((128, 222)), 10, 10), gold).metal().prof(("cyl", a + PI / 2), 10))
        for yy, ln in [(196, 30), (214, 22)]:
            p = R((128 + ln * 0.5 + 6, yy))
            v.append(Part(s_rbox(p[0], p[1], ln * 0.5 + 4, 7, 3, a), gold * 0.95).metal().prof(("bevel",), 4))
        col = R((128, 112))
        v.append(Part(s_rbox(col[0], col[1], 18, 7, 5, a), gold * 1.05).metal().prof(("cyl", a), 7))
    elif name == "chest":
        wood, gold = C("#a9653a"), C("#e9b23a")
        v.append(Part(s_rrect(44, 116, 212, 212, 10), wood).tx(("wood", 0.0)).prof(("bevel",), 8).gr(0.35).sp(0.1, 10))
        for gy in (148, 180):
            v.append(Part(s_rrect(52, gy - 1.5, 204, gy + 1.5, 1), wood * 0.55).deco().prof(("inset",), 2))
        lid = lambda X, Y: np.minimum(np.maximum(rrect_d(X, Y, 128, 96, 84, 30, 10), -(Y - 54)), np.maximum(s_ellipse(128, 96, 84, 40)(X, Y), Y - 96))
        v.append(Part(lid, wood * 1.08).tx(("wood", 0.0)).prof(("cyl", 0.0), 36).sp(0.15, 12))
        v.append(Part(s_rrect(44, 110, 212, 126, 4), gold).metal().prof(("cyl", 0.0), 8))
        for bx in (70, 186):
            v.append(Part(s_rrect(bx - 9, 58, bx + 9, 212, 4), gold * 0.95).metal().prof(("bevel",), 5))
            for ry in (76, 140, 196):
                v.append(Part(s_circle(bx, ry, 3.5), "#fff1c0").metal().prof(("dome",), 3.5).deco())
        v.append(Part(s_rrect(110, 108, 146, 150, 8), gold).metal().prof(("bevel",), 6))
        v.append(Part(u_(s_circle(128, 124, 6), s_rrect(125, 124, 131, 140, 2)), "#2a1a12").deco().prof(("inset",), 2).sp(0, 1))
    elif name == "heart":
        def heart(X, Y):
            px_ = np.abs(X - 128) / 150
            py_ = (186 - Y) / 150 + 0.04
            d1 = np.hypot(px_ - 0.25, py_ - 0.75) - math.sqrt(2) / 4
            a = np.hypot(px_, py_ - 1)
            m = 0.5 * np.maximum(px_ + py_, 0)
            b = np.hypot(px_ - m, py_ - m)
            d2 = np.minimum(a, b) * np.sign(px_ - py_)
            return np.where(py_ + px_ > 1, d1, d2) * 150
        v.append(Part(heart, "#e8304e").prof(("dome",), 56).sp(0.8, 40).gr(0.2))
        v.append(Part(s_ellipse(92, 92, 16, 10), W).deco().al(0.55).prof(FLAT))
    elif name == "mushroom":
        cap = lambda X, Y: np.maximum(s_ellipse(128, 122, 92, 70)(X, Y), Y - 128 + 6 * ((X - 128) / 92) ** 2)
        v.append(Part(s_rrect(100, 116, 156, 222, 22), "#efe3cc").prof(("cyl", PI / 2), 28).tx(("paper",)).sp(0.1, 10))
        v.append(Part(s_ellipse(128, 130, 80, 14), "#c7a98a").prof(("inset",), 6).deco())
        v.append(Part(cap, "#d8323c").prof(("dome",), 70).sp(0.6, 30))
        for sx, sy, sr in [(98, 84, 13), (146, 72, 10), (170, 104, 9), (78, 114, 7), (124, 104, 7)]:
            v.append(Part(s_ellipse(sx, sy, sr, sr * 0.8), "#fff6ea").prof(("dome",), sr).deco().sp(0.3, 20))
    else:
        return None
    return v


def sheet_icons(l, ctx, lit):
    p = {**ICONS_DEFAULT, **l}
    cell = int(min(max(p["cell"], 32), 1024))
    items = p["items"]
    cols = min(max(int(p["columns"]), 1), len(items))
    rows = (len(items) + cols - 1) // cols
    img = np.zeros((rows * cell, cols * cell, 4), np.float32)
    k = cell / 256.0
    st = dict(outline=p["outline"] * k, outline_color=p["outline_color"], shadow=p["shadow"], shadow_offset=7 * k, shadow_blur=7 * k, rim=p["rim"], rim_color=p["rim_color"])
    frames = []
    for i, name in enumerate(items):
        ps = icon_parts(name)
        if ps is None:
            raise ValueError(f"unknown icon '{name}'")
        kk, off = k * 0.88, cell * 0.06
        for q in ps:
            q.sd = place(q.sd, kk, off - 2 * k, off - 4 * k)
            q.bevel *= kk
        c = render_parts(ps, cell, cell, lit, st, (ctx.seed + i) & 0xFFFFFFFF)
        cx, cy = i % cols, i // cols
        img[cy * cell:(cy + 1) * cell, cx * cell:(cx + 1) * cell] = c
        frames.append(dict(name=name, x=cx * cell, y=cy * cell, w=cell, h=cell, role="icon"))
    return img, frames, [], {"kind": "icons", "cell": cell, "columns": cols}


# ----------------------------------------------------------------------------- UI kit

def _button(c, w, h, state):
    pad = 10.0
    r = (h - 2 * pad) * 0.32
    press = 4.0 if state == "pressed" else 0.0
    base = c * 0.82 + 0.18 if state == "hover" else (c * 0.78 if state == "pressed" else c)
    v = [Part(s_rrect(pad, pad + 6, w - pad, h - pad, r), c * 0.45).prof(("bevel",), 4).gr(0),
         Part(s_rrect(pad, pad + press, w - pad, h - pad - 6 + press, r), base).prof(("bevel",), 9).sp(0.35, 22).gr(0.35),
         Part(s_rrect(pad + 8, pad + 4 + press, w - pad - 8, pad + (h - 2 * pad) * 0.42 + press, r * 0.7), (1, 1, 1)).deco().al(0.08 if state == "pressed" else 0.2).prof(("facet", (0, -0.2, 1))).sp(0, 1)]
    if state == "hover":
        v.append(Part(lambda X, Y: np.abs(rrect_d(X, Y, w / 2, h / 2 - 3, w / 2 - pad - 1.5, h / 2 - pad - 4, r)) - 1.6, c * 0.3 + 0.7).deco().emissive(0.4).prof(FLAT))
    return v


def sheet_ui(l, ctx, lit):
    p = {**UI_DEFAULT, **l}
    k = min(max(p["scale"], 0.25), 4.0)
    col = lambda s: np.asarray(ctx.c(s), np.float32)
    panel, trim, prim, sec = col(p["panel"]), col(p["trim"]), col(p["primary"]), col(p["secondary"])
    L = lambda c, t: c * (1 - t) + t
    items = []

    def add(name, x, y, w, h, nine, role, parts, shadow=True):
        items.append((name, x, y, w, h, nine, role, parts, shadow))
    w, h = 400.0, 400.0
    v = [Part(s_rrect(12, 12, w - 12, h - 12, 30), trim).metal().prof(("bevel",), 10).sp(0.8, 30),
         Part(s_rrect(30, 30, w - 30, h - 30, 18), panel).prof(("inset",), 10).gr(0.2).sp(0.1, 10).deco(),
         Part(lambda X, Y: np.abs(rrect_d(X, Y, w / 2, h / 2, w / 2 - 40, h / 2 - 40, 12)) - 1.0, L(panel, 0.25)).deco().al(0.5).prof(FLAT)]
    for sx, sy in [(30, 30), (w - 30, 30), (30, h - 30), (w - 30, h - 30)]:
        v.append(Part(s_circle(sx, sy, 11), L(trim, 0.15)).metal().prof(("dome",), 11).deco())
    add("panel", 0, 0, 400, 400, [64, 64, 64, 64], "panel", v)
    w, h = 240.0, 150.0
    body = panel * 0.75 + np.array([0.6, 0.65, 0.8], np.float32) * 0.25
    add("tooltip", 0, 410, 240, 150, [36, 36, 36, 36], "panel", [Part(s_rrect(10, 10, w - 10, h - 10, 18), body * 0.6).prof(("bevel",), 4),
        Part(s_rrect(14, 14, w - 14, h - 14, 14), body).prof(("bevel",), 6).gr(0.3).sp(0.2, 16),
        Part(s_rrect(22, 20, w - 22, 24, 2), L(body, 0.5)).deco().al(0.5).prof(FLAT)])
    bw, bh = 280, 110
    for ci, (cn, cc) in enumerate([("primary", prim), ("secondary", sec)]):
        for si, stt in enumerate(["normal", "hover", "pressed"]):
            add(f"button_{cn}_{stt}", 410 + ci * (bw + 14), si * (bh + 10), bw, bh, [44, 34, 44, 40], f"button:{stt}", _button(cc, bw, bh, stt))
    w, h = 420.0, 56.0
    add("bar_frame", 0, 580, 420, 56, [30, 0, 30, 0], "bar", [Part(s_rrect(6, 6, w - 6, h - 6, 20), trim).metal().prof(("bevel",), 6).sp(0.8, 30),
        Part(s_rrect(14, 14, w - 14, h - 14, 13), (0.03, 0.035, 0.06)).prof(("inset",), 6).deco()], False)
    for i, fn in enumerate(["health", "mana", "stamina"]):
        fc = col(p[fn])
        add(f"bar_fill_{fn}", 14, 646 + i * 40, 392, 28, [16, 0, 16, 0], "bar_fill", [Part(s_rrect(0, 0, 392, 28, 13), fc).prof(("cyl", 0.0), 14).sp(0.6, 26).gr(0),
            Part(s_rrect(8, 4, 384, 10, 3), (1, 1, 1)).deco().al(0.35).prof(FLAT).sp(0, 1)], False)
    for i, sel in enumerate([False, True]):
        w = h = 128.0
        v = [Part(s_rrect(8, 8, w - 8, h - 8, 18), L(trim, 0.1) if sel else panel * 0.75 + trim * 0.25).metal().prof(("bevel",), 6).sp(0.6, 26),
             Part(s_rrect(18, 18, w - 18, h - 18, 12), panel * 0.55).prof(("inset",), 10).deco()]
        if sel:
            v.append(Part(lambda X, Y: np.abs(rrect_d(X, Y, 64, 64, 43, 43, 10)) - 2, L(trim, 0.6)).deco().emissive(0.6).prof(FLAT))
        add("slot_selected" if sel else "slot", 440 + i * 140, 400, 128, 128, [30, 30, 30, 30], "slot", v)
    for i, on in enumerate([False, True]):
        v = [Part(s_rrect(8, 8, 80, 80, 16), trim).metal().prof(("bevel",), 6).sp(0.7, 28), Part(s_rrect(18, 18, 70, 70, 9), panel * 0.6).prof(("inset",), 7).deco()]
        if on:
            v.append(Part(u_(s_capsule((28, 45), (40, 58), 5.5, 5.5), s_capsule((40, 58), (62, 30), 5.5, 5.5)), sec).prof(("dome",), 6).sp(0.5, 24).deco())
        add("checkbox_on" if on else "checkbox_off", 720 + i * 100, 400, 88, 88, None, "toggle", v)
    add("slider_track", 440, 540, 320, 40, [16, 0, 16, 0], "slider", [Part(s_rrect(8, 12, 312, 28, 8), (0.04, 0.045, 0.08)).prof(("inset",), 5),
        Part(s_rrect(10, 14, 176, 26, 6), prim).prof(("cyl", 0.0), 6).sp(0.6, 26).deco()], False)
    add("slider_knob", 770, 530, 72, 72, None, "slider", [Part(s_circle(36, 36, 26), L(trim, 0.1)).metal().prof(("dome",), 26).sp(0.9, 40),
        Part(s_circle(36, 36, 9), trim * 0.7).metal().prof(("inset",), 5).deco()])
    for i, g in enumerate(["play", "pause", "close"]):
        for j, pr in enumerate([False, True]):
            ps_ = 3.0 if pr else 0.0
            cc = C("#e2484f") if g == "close" else prim
            v = [Part(s_circle(50, 54, 40), cc * 0.45).prof(("bevel",), 4), Part(s_circle(50, 50 + ps_, 40), cc * 0.78 if pr else cc).prof(("dome",), 40).sp(0.6, 30)]
            if g == "play":
                gs = s_poly([(40, 32 + ps_), (70, 50 + ps_), (40, 68 + ps_)])
            elif g == "pause":
                gs = u_(s_rrect(36, 32 + ps_, 46, 68 + ps_, 3), s_rrect(54, 32 + ps_, 64, 68 + ps_, 3))
            else:
                gs = u_(s_capsule((36, 36 + ps_), (64, 64 + ps_), 5, 5), s_capsule((64, 36 + ps_), (36, 64 + ps_), 5, 5))
            v.append(Part(off_(gs, -1.0), (0.97, 0.97, 1.0)).prof(("dome",), 5).sp(0.3, 20).deco())
            add(f"round_{g}_{'pressed' if pr else 'normal'}", 420 + (i * 2 + j) * 100, 620, 100, 100, None, "round_button", v)
    w = 360.0
    add("divider", 440, 740, 360, 24, [28, 0, 28, 0], "divider", [Part(s_rrect(20, 10, w - 20, 14, 2), trim).metal().prof(("cyl", 0.0), 2),
        Part(lambda X, Y: (np.abs(X - 15) + np.abs(Y - 12) - 6.5) * 0.7071, L(trim, 0.1)).metal().prof(("bevel",), 4),
        Part(lambda X, Y: (np.abs(X - (w - 15)) + np.abs(Y - 12) - 6.5) * 0.7071, L(trim, 0.1)).metal().prof(("bevel",), 4)], False)
    w = 380.0
    add("header", 0, 780, 380, 96, [60, 0, 60, 0], "header", [Part(s_poly([(8, 30), (48, 30), (48, 80), (8, 80), (24, 55)]), prim * 0.55).prof(("bevel",), 4),
        Part(s_poly([(w - 8, 30), (w - 48, 30), (w - 48, 80), (w - 8, 80), (w - 24, 55)]), prim * 0.55).prof(("bevel",), 4),
        Part(s_rrect(34, 14, w - 34, 72, 10), prim).prof(("cyl", 0.0), 29).sp(0.5, 24),
        Part(s_rrect(34, 14, w - 34, 20, 3), trim).metal().prof(("cyl", 0.0), 3).deco(),
        Part(s_rrect(34, 66, w - 34, 72, 3), trim).metal().prof(("cyl", 0.0), 3).deco()])
    AW, AH = int(1024 * k), int(1024 * k)
    img = np.zeros((AH, AW, 4), np.float32)
    frames = []
    for idx, (name, x, y, w, h, nine, role, parts, shadow) in enumerate(items):
        m = 0.0 if role in ("bar_fill", "divider", "bar") else 6.0
        W_, H_ = int(round(w * k)), int(round(h * k))
        fx, fy = (w - 2 * m) / w, (h - 2 * m) / h
        f = min(fx, fy)
        ox, oy = (m + w * (fx - f) * 0.5) * k, (m + h * (fy - f) * 0.5) * k
        for q in parts:
            q.sd = place(q.sd, k * f, ox, oy)
            q.bevel *= k * f
        st = dict(outline=2.5 * k, shadow=0.4 if shadow else 0.0, shadow_offset=4 * k, shadow_blur=4 * k, rim=0.3)
        c = render_parts(parts, W_, H_, lit, st, (ctx.seed + idx) & 0xFFFFFFFF)
        X0, Y0 = int(round(x * k)), int(round(y * k))
        region = img[Y0:Y0 + H_, X0:X0 + W_]
        img[Y0:Y0 + H_, X0:X0 + W_] = over(region, c[:region.shape[0], :region.shape[1]])
        fr = dict(name=name, x=X0, y=Y0, w=W_, h=H_, role=role)
        if nine:
            sc = min(1 - 2 * m / min(w, h), 1)
            fr["nine_slice"] = [0 if v == 0 else int(round((v * sc + m) * k)) for v in nine]
        frames.append(fr)
    return img, frames, [], {"kind": "ui_kit", "scale": k, "nine_slice_order": "left, top, right, bottom (px)"}


# ----------------------------------------------------------------------------- top-down tiles

def pf(u, v, n, seed, oct_=4):
    return fbm(u * n, v * n, seed, oct_, 0.5, n, n)


def disc(u, v, cx, cy, r):
    return smoothstep(r, r * 0.8, np.hypot(u - cx, v - cy))


def seg2(x, y, ax, ay, bx, by):
    vx, vy = bx - ax, by - ay
    t = np.clip(((x - ax) * vx + (y - ay) * vy) / np.maximum(vx * vx + vy * vy, 1e-9), 0, 1)
    return np.hypot(x - ax - vx * t, y - ay - vy * t), t


def td_sample(kind, u, v, var, seed):
    """returns h, albedo (..,3), spec, emission (..,3)"""
    Z = np.zeros(u.shape + (3,), np.float32)
    hx = C
    mixc = lambda a, b, t: a + (b - a) * np.asarray(t)[..., None]
    if kind == "grass":
        n = pf(u, v, 3, seed)
        f1, f2, ids = voronoi_p(u * 5, v * 5, seed ^ 3, 5, 0.9)
        clump = smoothstep(0, 0.5, f2 - f1)
        b1 = pf(u + 0.03 * pf(u, v, 5, seed ^ 9, 2), v * 0.25, 40, seed ^ 4, 2)
        b2 = pf(u * 0.3, v + 0.03 * pf(u, v, 5, seed ^ 10, 2), 36, seed ^ 6, 2)
        blades = np.maximum(b1 * 0.6 + b2 * 0.4, -0.3)
        tone = ((ids & 255).astype(np.float32) / 255 - 0.5) * 0.08
        c = mixc(hx("#4f9a3c"), hx("#7cc24f"), clamp01(0.5 + n * 0.8 + tone * 2))
        c = c * (0.88 + 0.22 * smoothstep(-0.2, 0.4, blades))[..., None]
        h = 0.4 + 0.1 * clump + 0.12 * np.maximum(blades, 0)
        g = 9
        gu, gv = u * g, v * g
        cu, cv = np.floor(gu).astype(np.int64), np.floor(gv).astype(np.int64)
        best = np.zeros(u.shape, np.float32)
        tip = np.zeros(u.shape, np.float32)
        for dj in (-1, 0, 1):
            for di in (-1, 0, 1):
                ci, cj = np.mod(cu + di, g), np.mod(cv + dj, g)
                bx = (cu + di) + 0.2 + 0.6 * rand2(ci, cj, seed ^ 81)
                by = (cv + dj) + 0.3 + 0.5 * rand2(ci, cj, seed ^ 82)
                for b in range(3):
                    ang = (b - 1) * 0.45 + (rand2(ci, cj, seed ^ (83 + b)) - 0.5) * 0.3
                    ln = 0.45 + 0.25 * rand2(ci + b, cj, seed ^ 86)
                    tx, ty = bx + np.sin(ang) * ln, by - np.cos(ang) * ln
                    d, t = seg2(gu, gv, bx, by, tx, ty)
                    wd = 0.075 * (1 - t * 0.8)
                    k = np.where(d < wd, smoothstep(wd, wd * 0.4, d), 0)
                    upd = k > best
                    best = np.where(upd, k, best)
                    tip = np.where(upd, t, tip)
        bc = mixc(hx("#3d7f33"), hx("#a6dd6b"), tip)
        c = c + (bc - c) * (best * 0.85)[..., None]
        h = np.maximum(h, np.where(best > 0, 0.5 + 0.4 * tip * best, 0))
        if var == 1:
            for cx, cy, col in [(0.35, 0.4, "#fff2a8"), (0.62, 0.58, "#ffffff"), (0.48, 0.7, "#ff9fc7"), (0.7, 0.33, "#fff2a8")]:
                k = disc(u, v, cx, cy, 0.035)
                c = mixc(c, hx(col), k)
                h = np.maximum(h, 0.8 * k)
        elif var == 2:
            k = disc(u, v, 0.5, 0.52, 0.16) * smoothstep(-0.1, 0.3, pf(u, v, 8, seed ^ 5, 2))
            c = mixc(c, hx("#3e8a3a"), k * 0.6)
            h = h + 0.15 * k
        return h, c, 0.05, Z
    if kind == "dirt":
        n = pf(u, v, 4, seed ^ 11)
        f1, _, ids = voronoi_p(u * 6, v * 6, seed ^ 12, 6, 0.8)
        f1 = f1 + 0.08 * pf(u, v, 24, seed ^ 14, 2)
        peb = ((ids & 255).astype(np.float32) / 255 < 0.09) & (f1 < 0.3)
        c = mixc(hx("#8a6244"), hx("#a87d55"), clamp01(0.5 + n * 0.7))
        h = 0.4 + 0.2 * n
        k = np.sqrt(np.clip(1 - f1 / 0.3, 0, 1))
        pc = hx("#97897a") * (0.85 + 0.2 * ((ids >> 8) & 255).astype(np.float32) / 255)[..., None]
        c = np.where(peb[..., None], pc, c)
        h = np.where(peb, 0.45 + 0.2 * k, h)
        if var == 1:
            d = np.sqrt((u - 0.5) ** 2 / 0.03 + (v - 0.5) ** 2 / 0.018)
            m = d < 1
            c = np.where(m[..., None], hx("#8f8a86") * (0.9 + 0.1 * pf(u, v, 10, seed ^ 13, 2))[..., None], c)
            h = np.where(m, 0.55 + 0.4 * np.sqrt(np.clip(1 - d * d, 0, 1)), h)
        elif var == 2:
            for rv in (0.4, 0.6):
                k = smoothstep(0.06, 0, np.abs(v - rv)) * smoothstep(0.1, 0.3, u) * smoothstep(0.9, 0.7, u)
                h = h - 0.1 * k
                c = c * (1 - 0.1 * k)[..., None]
        return h, c, 0.03, Z
    if kind == "cobble":
        f1, f2, ids = voronoi_p(u * 4, v * 4, seed ^ 21, 4, 0.75)
        gap = f2 - f1
        dome = smoothstep(0.02, 0.22, gap)
        tone = ((ids & 255).astype(np.float32) / 255 - 0.5) * 0.25
        n = pf(u, v, 8, seed ^ 22, 3)
        c = hx("#8d8f96") * (0.95 + tone + 0.08 * n)[..., None]
        mortar = 1 - smoothstep(0.02, 0.07, gap)
        c = mixc(c, hx("#4b4440"), mortar)
        h = 0.2 + 0.7 * dome ** 0.6 + 0.05 * n
        if var == 1:
            crack = np.abs(u - 0.5 + 0.036 * np.sin(v * 14) - (v - 0.5) * 0.6)
            k = smoothstep(0.01, 0, crack) * disc(u, v, 0.5, 0.5, 0.18)
            h = h - 0.35 * k
            c = c * (1 - 0.5 * k)[..., None]
        elif var == 2:
            k = mortar * disc(u, v, 0.48, 0.5, 0.3) * smoothstep(-0.2, 0.3, pf(u, v, 10, seed ^ 23, 2))
            c = mixc(c, hx("#5e8f3a"), k)
            h = h + 0.15 * k
        return h, c, 0.12, Z
    if kind == "water":
        T = 2 * PI
        w1 = np.sin(u * T * 2 + v * T + pf(u, v, 3, seed ^ 31, 2) * 2)
        w2 = np.sin(v * T * 3 - u * T + pf(u, v, 4, seed ^ 32, 2) * 2)
        f1, f2, _ = voronoi_p(u * 5 + 0.3 * pf(u, v, 2, seed ^ 33, 2), v * 5, seed ^ 34, 5, 0.9)
        caustic = smoothstep(0.08, 0, f2 - f1)
        c = mixc(hx("#2a7fb0"), hx("#3fa8d0"), clamp01(0.5 + 0.25 * (w1 + w2) * 0.5)) + hx("#bff4ff") * (caustic * 0.2)[..., None]
        h = 0.5 + 0.06 * (w1 + w2)
        spec = np.full(u.shape, 0.9, np.float32)
        if var == 1:
            d = np.hypot(u - 0.52, v - 0.48)
            a = np.arctan2(v - 0.48, u - 0.52)
            notch = (a > 0.2) & (a < 0.65)
            pad = (d < 0.14) & ~notch
            rim = (d >= 0.14) & (d < 0.16) & ~notch
            pc = mixc(hx("#4f9a3c"), hx("#7fc65a"), clamp01(0.5 + 0.15 * np.sin(a * 9) + (1 - d / 0.14) * 0.3))
            c = np.where(pad[..., None], pc, np.where(rim[..., None], c * 0.75, c))
            h = np.where(pad, 0.75 + 0.1 * (1 - d / 0.14), h)
            spec = np.where(pad, 0.2, spec)
        elif var == 2:
            d = np.hypot(u - 0.5, v - 0.5)
            h = h + 0.08 * np.sin(d * 60) * smoothstep(0.25, 0.1, d) * smoothstep(0.02, 0.06, d)
        return h, c, spec, Z
    if kind == "sand":
        r = np.sin(u * 2 * PI * 3 + v * 2 * PI * 2 + pf(u, v, 2, seed ^ 41, 3) * 3)
        grain = rand2(np.floor(u * 256).astype(np.int64), np.floor(v * 256).astype(np.int64), seed ^ 42)
        c = mixc(hx("#e3c48a"), hx("#f0d9a6"), clamp01(0.5 + 0.35 * r)) * (0.95 + 0.08 * grain)[..., None]
        h = 0.5 + 0.12 * r
        if var == 1:
            d = np.hypot(u - 0.5, v - 0.45)
            m = d < 0.07
            a = np.arctan2(v - 0.45, u - 0.5)
            c = np.where(m[..., None], mixc(hx("#fbe9e0"), hx("#e9a98f"), (np.sin(a * 3 + d * 80) * 0.5 + 0.5) * 0.6), c)
            h = np.where(m, 0.7 + 0.25 * (1 - d / 0.07), h)
        elif var == 2:
            d = np.sqrt((u - 0.55) ** 2 / 0.012 + (v - 0.5) ** 2 / 0.008)
            m = d < 1
            c = np.where(m[..., None], hx("#9a948d"), c)
            h = np.where(m, 0.6 + 0.35 * np.sqrt(np.clip(1 - d * d, 0, 1)), h)
        return h, c, 0.05, Z
    if kind == "brick":
        v2 = np.mod(v + 0.125, 1.0)
        row = np.floor(v2 * 4)
        off = np.where(np.mod(row, 2) == 0, 0.125, 0.375)
        bu = np.mod((u + off) * 2, 1.0)
        bv = np.mod(v2 * 4, 1.0)
        bid = np.mod(np.floor((u + off) * 2).astype(np.int64), 2) * 7 + row.astype(np.int64) * 13
        ex = np.minimum(np.minimum(bu, 1 - bu) * 8, np.minimum(bv, 1 - bv) * 4)
        bevel = smoothstep(0.05, 0.25, ex)
        tone = rand2(np.mod(bid, 8), row.astype(np.int64), seed ^ 51) - 0.5
        n = pf(u, v, 8, seed ^ 52, 3)
        c = hx("#a24a3a") * (0.9 + 0.2 * tone + 0.08 * n)[..., None]
        mortar = 1 - smoothstep(0.02, 0.07, ex)
        c = mixc(c, hx("#c9b9a3"), mortar)
        h = 0.25 + 0.65 * bevel + 0.04 * n
        if var == 1:
            k = disc(u, v, 0.42, 0.58, 0.07)
            h = h - 0.35 * k
            c = mixc(c, hx("#6e2f26"), k * 0.8)
        elif var == 2:
            k = np.maximum(mortar, 0.3 * (1 - bevel)) * disc(u, v, 0.55, 0.45, 0.28) * smoothstep(-0.2, 0.35, pf(u, v, 9, seed ^ 53, 2))
            c = mixc(c, hx("#5e8f3a"), k)
        return h, c, 0.08, Z
    if kind == "planks":
        v2 = np.mod(v + 0.125, 1.0)
        pidx = np.floor(v2 * 4)
        pv = np.mod(v2 * 4, 1.0)
        tone = rand2(pidx.astype(np.int64), np.zeros_like(pidx, dtype=np.int64), seed ^ 61) - 0.5
        grain = np.sin(u * 2 * PI * 7 + pf(u, v, 2, seed ^ 62, 3) * 6 + pidx * 3)
        c = hx("#a8743f") * (0.92 + 0.18 * tone + 0.06 * grain)[..., None]
        groove = smoothstep(0, 0.06, np.minimum(pv, 1 - pv))
        h = 0.3 + 0.6 * groove + 0.03 * grain
        c = c * (0.55 + 0.45 * groove)[..., None]
        for nu in (0.06, 0.94):
            m = np.hypot(u - nu, (pv - 0.5) / 4) < 0.018
            c = np.where(m[..., None], hx("#5c5e66"), c)
            h = np.where(m, 0.95, h)
        if var == 1:
            d = np.sqrt((u - 0.5) ** 2 * 4 + (v - 0.62) ** 2 * 9)
            c = np.where((d < 0.12)[..., None], c * (0.7 + 0.3 * (np.sin(d * 90) * 0.5 + 0.5))[..., None], c)
        elif var == 2:
            c = np.where((pidx == 1)[..., None], c * 0.78, c)
        return h, c, 0.12, Z
    if kind == "lava":
        f1, f2, ids = voronoi_p(u * 4 + 0.2 * pf(u, v, 3, seed ^ 71, 2), v * 4, seed ^ 72, 4, 0.85)
        gap = f2 - f1
        crack = 1 - smoothstep(0, 0.1, gap)
        tone = (ids & 255).astype(np.float32) / 255 * 0.2
        n = pf(u, v, 8, seed ^ 73, 3)
        c = hx("#2b1d1d") * (0.8 + tone + 0.15 * n)[..., None]
        h = 0.3 + 0.6 * smoothstep(0.05, 0.3, gap) + 0.05 * n
        emit = mixc(hx("#ff6a1a"), hx("#ffd24a"), crack * crack) * (crack * 1.6)[..., None] + hx("#ff4a10") * (smoothstep(0.25, 0.08, gap) * 0.25)[..., None]
        if var == 1:
            d = np.hypot(u - 0.5, v - 0.5)
            m = d < 0.08
            c = np.where(m[..., None], hx("#ff7a20"), c)
            emit = np.where(m[..., None], hx("#ffb040") * (1.3 * (1 - d / 0.08) + 0.5)[..., None], emit)
            h = np.where(m, 0.2 + 0.4 * (1 - d / 0.08), h)
        elif var == 2:
            emit = emit * (1 + 0.6 * disc(u, v, 0.5, 0.5, 0.3))[..., None]
        c = mixc(c, hx("#ff8a2a"), crack * 0.8)
        return h, c, 0.3, emit
    raise ValueError(f"unknown top-down material '{kind}'")


def td_tile(kind, t, var, lit, seed):
    ss = 2
    g = (np.arange(t * ss, dtype=np.float32) + 0.5) / (t * ss)
    U, V = np.meshgrid(g, g)
    e = 1.0 / t
    depth = {"water": 2.5, "sand": 3.0, "grass": 5.0}.get(kind, 7.0)
    h, c, spec, emit = td_sample(kind, U, V, var, seed)
    hx_ = td_sample(kind, np.mod(U + e, 1), V, var, seed)[0] - td_sample(kind, np.mod(U - e, 1), V, var, seed)[0]
    hy_ = td_sample(kind, U, np.mod(V + e, 1), var, seed)[0] - td_sample(kind, U, np.mod(V - e, 1), var, seed)[0]
    n = norm([-hx_ * depth * t / 64, -hy_ * depth * t / 64, np.ones_like(hx_)])
    ao = 0.55 + 0.45 * smoothstep(0.1, 0.6, h)
    col = lit.shade(c, n, ao)
    hv = norm([lit.l[0], lit.l[1], lit.l[2] + 1.0])
    col = col + lit.color * (clamp01(n[0] * hv[0] + n[1] * hv[1] + n[2] * hv[2]) ** 40 * spec)[..., None]
    rim = clamp01((n[0] * lit.l2[0] + n[1] * lit.l2[1]) * 2) * (1 - n[2]) * 0.6
    col = col + (c * 0.5 + 0.5) * (rim * 0.35)[..., None] + emit
    img = px(col, np.ones(U.shape, np.float32))
    return img.reshape(t, ss, t, ss, 4).mean(axis=(1, 3))


def sheet_topdown(l, ctx, lit):
    p = {**TOPDOWN_DEFAULT, **l}
    t = int(min(max(p["tile"], 16), 512))
    nv = int(min(max(p["variants"], 1), 3))
    per_row = max(6 // nv, 1)
    kinds = p["kinds"]
    rows = (len(kinds) + per_row - 1) // per_row
    img = np.zeros((rows * t, per_row * nv * t, 4), np.float32)
    seed = ctx.sd(p.get("seed", 0), 0x70D0)
    frames, tiles = [], []
    for i, k in enumerate(kinds):
        vs = []
        for v in range(nv):
            c = td_tile(k, t, v, lit, seed)
            cx, cy = (i % per_row) * nv + v, i // per_row
            img[cy * t:(cy + 1) * t, cx * t:(cx + 1) * t] = c
            frames.append(dict(name=k if v == 0 else f"{k}_{v + 1}", x=cx * t, y=cy * t, w=t, h=t, role=k, seamless=True))
            vs.append(c)
        tiles.append(vs)
    extras = []
    if p.get("preview", True):
        gap = t // 4
        cols = min(4, len(tiles))
        prow = (len(tiles) + cols - 1) // cols
        pw, ph = cols * 3 * t + (cols + 1) * gap, prow * 3 * t + (prow + 1) * gap
        pimg = px(C("#1d2030"), np.ones((ph, pw), np.float32))
        rng = np.random.default_rng(seed)
        for i, vs in enumerate(tiles):
            bx, by = gap + (i % cols) * (3 * t + gap), gap + (i // cols) * (3 * t + gap)
            for r in range(3):
                for c in range(3):
                    vv = 0 if rng.random() < 0.55 else int(rng.integers(len(vs)))
                    pimg[by + r * t:by + (r + 1) * t, bx + c * t:bx + (c + 1) * t] = vs[vv]
        extras.append(("preview", pimg, False))
    return img, frames, extras, {"kind": "topdown_tiles", "tile_size": t, "variants": nv}


def natural_size(l):
    t = l["type"]
    if t == "icons":
        p = {**ICONS_DEFAULT, **l}
        cell = int(min(max(p["cell"], 32), 1024))
        n = max(len(p["items"]), 1)
        cols = min(max(int(p["columns"]), 1), n)
        return cols * cell, ((n + cols - 1) // cols) * cell
    if t == "ui_kit":
        k = min(max({**UI_DEFAULT, **l}["scale"], 0.25), 4.0)
        return int(1024 * k), int(1024 * k)
    if t == "topdown_tiles":
        p = {**TOPDOWN_DEFAULT, **l}
        tt = int(min(max(p["tile"], 16), 512))
        nv = int(min(max(p["variants"], 1), 3))
        per_row = max(6 // nv, 1)
        return per_row * nv * tt, max((len(p["kinds"]) + per_row - 1) // per_row, 1) * tt
    return None


def render_sheet(l, ctx, light):
    lit = Lit(light, ctx)
    t = l["type"]
    if t == "icons":
        return sheet_icons(l, ctx, lit)
    if t == "ui_kit":
        return sheet_ui(l, ctx, lit)
    return sheet_topdown(l, ctx, lit)
