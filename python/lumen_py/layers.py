"""Semantic 2D layers (Python port of crates/lumen-core/src/layers2d.rs)."""
import json
import math
import os
import numpy as np
from PIL import Image, ImageDraw
from .core import (px, additive, over, gradient, fbm, ridged, warped, perlin, smoothstep, rand2, mix, bilinear, HERE)

with open(os.path.join(HERE, "defaults.json")) as _f:
    DEFAULTS = json.load(_f)


class Ctx:
    def __init__(self, w, h, pal, seed, preview=False):
        self.w, self.h, self.pal, self.seed, self.preview = w, h, pal, seed, preview
        self.S = float(min(w, h))
        self.X, self.Y = np.meshgrid(np.arange(w, dtype=np.float32) + 0.5, np.arange(h, dtype=np.float32) + 0.5)

    def c(self, s):
        return self.pal.col(s)

    def sd(self, local, salt):
        return (self.seed * 0x9E3779B1 + (local or 0) * 7919 + salt) & 0xFFFFFFFF


def P(layer, key):
    t = layer["type"]
    if key in layer:
        return layer[key]
    return DEFAULTS[t].get(key)


def sub(d, key, defaults):
    v = dict(defaults)
    v.update(d or {})
    return v


# ----------------------------------------------------------------------------- simple layers

def fill(l, ctx, canvas):
    return px(ctx.c(P(l, "color")), np.ones((ctx.h, ctx.w), np.float32))


def sky(l, ctx, canvas):
    a, b = P(l, "span")
    t = ((np.arange(ctx.h, dtype=np.float32) + 0.5) / ctx.h - a) / max(b - a, 1e-4)
    rows = gradient(P(l, "stops"), ctx.pal, t)
    col = np.broadcast_to(rows[:, None, :], (ctx.h, ctx.w, 3))
    return px(col, np.ones((ctx.h, ctx.w), np.float32))


def glow(l, ctx, canvas):
    c = ctx.c(P(l, "color"))
    r = max(P(l, "radius") * ctx.S, 1)
    dx = (ctx.X - P(l, "x") * ctx.w) / r
    dy = (ctx.Y - P(l, "y") * ctx.h) / (r * max(P(l, "squash"), 0.05))
    d2 = dx * dx + dy * dy
    g = P(l, "strength") * (np.exp(-d2 * 2.2) * 0.7 + 0.3 / (1 + d2 * 6))
    return additive(c, g)


def sun(l, ctx, canvas):
    top = ctx.c(P(l, "color"))
    bot = ctx.c(P(l, "color_bottom")) if P(l, "color_bottom") else top
    gc = ctx.c(P(l, "glow_color"))
    cx, cy = P(l, "x") * ctx.w, P(l, "y") * ctx.h
    r = max(P(l, "radius") * ctx.S, 1)
    dx, dy = ctx.X - cx, ctx.Y - cy
    d = np.hypot(dx, dy)
    cov = np.clip(r - d + 0.5, 0, 1)
    v = np.clip((ctx.Y - (cy - r)) / (2 * r), 0, 1)
    col = mix(top, bot, v)
    bands = P(l, "bands")
    if bands:
        bs = P(l, "band_start")
        local = np.clip((v - bs) / (1 - bs), 0, 1)
        bh = 2 * r * (1 - bs) / bands
        f = np.mod(local * bands, 1.0) * bh
        gap = bh * (0.08 + 0.55 * local)
        cov = np.where(v > bs, cov * np.clip(f - gap + 0.5, 0, 1), cov)
    if P(l, "style") == "moon":
        nx, ny = dx / r, dy / r
        z = np.sqrt(np.maximum(1 - nx * nx - ny * ny, 0))
        cr = fbm(nx * 3, ny * 3, ctx.sd(0, 0x50), 4, 0.55)
        col = col * (0.78 + 0.22 * z + cr * 0.12)[..., None]
    dd = np.maximum(d - r, 0) / (r * max(P(l, "glow"), 0.1))
    g = P(l, "glow_strength") * (0.65 / (1 + dd * dd * 18) + 0.35 * np.exp(-dd * 2))
    out = px(col, cov)
    out[..., :3] += gc * (g * (1 - cov))[..., None]
    return out


def stars(l, ctx, canvas):
    out = np.zeros((ctx.h, ctx.w, 4), np.float32)
    base = ctx.c(P(l, "color"))
    warm, cool = ctx.c("@sun"), ctx.c("@accent2")
    w, h = ctx.w, ctx.h
    y0, y1 = P(l, "y0") * h, P(l, "y1") * h
    count = max(1, min(P(l, "count"), 4000))
    cell = math.sqrt(w * max(y1 - y0, 1) / count)
    nx, ny = int(math.ceil(w / cell)), int(math.ceil((y1 - y0) / cell))
    seed = ctx.sd(P(l, "seed"), 0x5A + l.get("_index", 0))
    unit = ctx.S / 1400 * P(l, "size")
    J, I = np.meshgrid(np.arange(ny), np.arange(nx), indexing="ij")
    sx = (I + rand2(I, J, seed)) * cell
    sy = y0 + (J + rand2(I, J, seed ^ 0xBEEF)) * cell
    b = rand2(I, J, seed ^ 0x1234) ** 3.5
    tint = rand2(I, J, seed ^ 0x777)
    tw = rand2(I, J, seed ^ 0x4242)
    for x, y, bb, tt, t2 in zip(sx.ravel(), sy.ravel(), b.ravel(), tint.ravel(), tw.ravel()):
        if y > y1 or x > w:
            continue
        rad = max((0.55 + 2.2 * bb) * unit, 0.45)
        fade = 1 - P(l, "fade") * float(smoothstep(y0, y1, y))
        col = mix(base, warm, 0.35) if tt < 0.15 else (mix(base, cool, 0.35) if tt > 0.85 else base)
        inten = (0.25 + 1.6 * bb) * fade
        _splat(out, x, y, rad, col, inten)
        if t2 < P(l, "twinkle") and bb > 0.25:
            ln = int(rad * 9)
            for k in range(1, ln):
                f = 1 - k / ln
                a = inten * 0.35 * f * f
                for ddx, ddy in ((k, 0), (-k, 0), (0, k), (0, -k)):
                    _splat(out, x + ddx, y + ddy, 0.5, col, a)
    return out


def _splat(out, x, y, r, c, k):
    rr = int(math.ceil(r * 2.5)) + 1
    xi, yi = int(x), int(y)
    xa, xb = max(xi - rr, 0), min(xi + rr + 1, out.shape[1])
    ya, yb = max(yi - rr, 0), min(yi + rr + 1, out.shape[0])
    if xa >= xb or ya >= yb:
        return
    gx = np.arange(xa, xb) + 0.5 - x
    gy = np.arange(ya, yb) + 0.5 - y
    g = np.exp(-(gy[:, None] ** 2 + gx[None, :] ** 2) / (r * r)) * k
    out[ya:yb, xa:xb, :3] += g[..., None] * c


# ----------------------------------------------------------------------------- ridge

def peaks_n(u, seed, period, rough, oct_):
    if period > 0:
        nc = max(int(round(period / 0.55)), 1)
        cell = period / nc
    else:
        nc, cell = 0, 0.55
    ci = np.floor(u / cell).astype(np.int64)
    m = np.zeros_like(u)
    for off in range(-3, 4):
        k = ci + off
        kk = np.mod(k, nc) if nc > 0 else k
        xi = (k + 0.2 + 0.6 * rand2(kk, np.full_like(kk, 1), seed)) * cell
        hi = 0.4 + 0.6 * rand2(kk, np.full_like(kk, 2), seed)
        si = 1.3 + 1.3 * rand2(kk, np.full_like(kk, 3), seed)
        a = rand2(kk, np.full_like(kk, 4), seed)
        d = u - xi
        v = hi - np.where(d < 0, -d * si * (0.75 + 0.5 * a), d * si * (1.25 - 0.5 * a))
        m = np.maximum(m, v)
    det = (ridged(u * 4, np.full_like(u, 0.37), seed ^ 0x3C, max(oct_ - 1, 1), 0.5, period * 4 if period > 0 else 0) - 0.5) * 0.22 * rough
    return np.clip(m + det, 0, 1.3)


def _ridge_n(l, u, seed, period):
    style = P(l, "style")
    oct_ = int(min(max(P(l, "octaves"), 1), 8))
    rough = P(l, "roughness")
    if style in ("jagged", "lowpoly"):
        return peaks_n(u, seed, period, rough, oct_)
    if style == "dunes":
        v = fbm(u * 0.7, np.full_like(u, 3.1), seed, 3, 0.5, max(period, 0))
        ph = u * 1.3 + 0.45 * v
        f = ph - np.floor(ph)
        rise = 0.72
        t = np.where(f < rise, smoothstep(0, rise, f), 1 - np.power(smoothstep(rise, 1, f), 0.7))
        amp = 0.55 + 0.45 * (0.5 + 0.5 * fbm(u * 0.35, np.full_like(u, 7.7), seed ^ 99, 2, 0.5, max(period // 2, 1) if period > 0 else 0))
        return t * amp
    g = rough * 0.6 if style == "hills" else rough
    o = min(oct_, 3) if style == "hills" else oct_
    return np.clip(0.5 + 0.85 * fbm(u, np.full_like(u, 0.37), seed, o, g, period), 0, 1)


def ridge(l, ctx, canvas):
    w, h = ctx.w, ctx.h
    seed = ctx.sd(P(l, "seed"), 0x100 + l.get("_index", 0) * 31)
    scale = max(P(l, "scale"), 0.02)
    tile = P(l, "tile")
    period = max(int(round(w / h / scale)), 1) if tile else 0
    xs = np.arange(w, dtype=np.float32) + 0.5

    def ucoord(x):
        return x / w * period if tile else (x - w * 0.5) / h / scale + 17.3

    peak = P(l, "peak")

    def pk(x):
        if not peak:
            return 0
        p = dict(DEFAULTS["ridge"]["peak"] or {})
        p = {"x": 0.5, "height": 0.5, "width": 0.25, **(peak or {})}
        dx = (x - p["x"] * w) / h / max(p["width"], 0.01)
        if P(l, "style") in ("jagged", "lowpoly"):
            return p["height"] * np.maximum(1 - np.abs(dx), 0) ** 1.15
        return p["height"] * np.exp(-dx * dx)

    if P(l, "style") == "lowpoly":
        step = max(max(P(l, "facet"), 0.01) * h * 1.6, 4)
        nv = int(math.ceil(w / step)) + 2
        k = np.arange(-1, nv)
        jit = (rand2(k, np.full_like(k, 3), seed) - 0.5) * 0.6
        if tile:
            jit = np.where((k <= 0) | (k >= nv - 2), 0, jit)
        vx = (k + jit) * step
        vxx = np.mod(vx, w) if tile else vx
        vn = _ridge_n(l, ucoord(vxx).astype(np.float32), seed, period) + pk(vx)
        n = np.interp(xs, vx, vn)
    else:
        n = _ridge_n(l, ucoord(xs), seed, period) + pk(xs)
    n = n.astype(np.float32)
    edge = P(l, "y") * h - P(l, "amplitude") * h * n
    top = ctx.c(P(l, "color"))
    bottom = ctx.c(P(l, "color_bottom")) if P(l, "color_bottom") else top
    shade_c = ctx.c(P(l, "shade_color") or "@shadow")
    rim_c = ctx.c(P(l, "rim_color"))
    E = edge[None, :]
    slope = np.gradient(edge)[None, :].astype(np.float32)
    depth = ctx.Y - E
    cov = np.clip(depth / np.sqrt(1 + slope * slope) + 0.5, 0, 1)
    t = np.clip(depth / max(P(l, "gradient_depth") * h, 1), 0, 1)
    c = mix(top, bottom, t)
    dirv = 1.0 if P(l, "light_x") >= 0.5 else -1.0
    light = P(l, "light")
    if light > 0:
        def zf(x, y):
            if tile:
                pp = max(round(w / h / scale), 1)
                return ridged(x / w * pp * 1.7, y / h / scale * 2.2 + 5, seed ^ 0x77, 4, 0.5, int(pp) * 2)
            return ridged((x - w * 0.5) / h / scale * 1.7, y / h / scale * 2.2 + 5, seed ^ 0x77, 4, 0.5)
        style = P(l, "style")
        if style == "dunes":
            sx = np.clip(ctx.X + depth * 0.8, 0, w - 2).astype(np.int64)
            s2 = edge[np.minimum(sx + 1, w - 1)] - edge[np.maximum(sx - 1, 0)]
            lit = np.clip(s2 * dirv * 1.5, -1, 1) * (1 - 0.6 * t)
        elif style == "lowpoly":
            facet = max(max(P(l, "facet"), 0.01) * h, 3)
            lit = _lowpoly_light(ctx, facet, seed, zf, dirv, tile) + np.clip(slope, -1, 1) * dirv * 0.25 * np.exp(-np.maximum(depth, 0) / (h * 0.02))
        else:
            near = np.exp(-np.maximum(depth, 0) / (h * 0.03))
            gx = zf(ctx.X + 2, ctx.Y) - zf(ctx.X - 2, ctx.Y)
            gully = np.clip(gx * dirv * 6, -1, 1)
            edge_l = np.clip(slope * dirv * 1.2, -1, 1)
            rough = 1.0 if style == "jagged" else 0.35
            lit = edge_l * near * 0.6 + gully * rough * (1 - near * 0.5) * (1 - 0.5 * t)
        lit = np.clip(lit, -1, 1) * light
        bright = mix(c * 1.45, np.broadcast_to(rim_c, c.shape), 0.25)
        darkc = mix(c, np.broadcast_to(shade_c, c.shape), 0.55)
        c = np.where(lit[..., None] >= 0, mix(c, bright, np.maximum(lit, 0)), mix(c, darkc, np.maximum(-lit, 0)))
    snow = P(l, "snow")
    if snow:
        s = {"line": 0.6, "color": "@highlight", "amount": 1.0, **snow}
        amp = P(l, "amplitude")
        reach = np.maximum(n - s["line"], 0)[None, :] * amp * h * 0.7 * s["amount"]
        jag = 0.7 + 0.6 * (0.5 + 0.5 * fbm(ctx.X / h * 22, depth / h * 4, seed ^ 0x51, 3, 0.55))
        m = np.clip(reach * jag - depth + 0.5, 0, 1)
        r = max(int(h * 0.03), 1)
        ep = np.pad(edge, r, mode="edge")
        sslope = ((ep[2 * r:] - ep[:-2 * r]) / (2 * r))[None, :]
        sl = np.clip(sslope * dirv * 3, -1, 1)
        scol = np.broadcast_to(ctx.c(s["color"]), c.shape)
        shaded = mix(scol, np.broadcast_to(shade_c, c.shape), 0.45)
        c = mix(c, mix(scol, shaded, smoothstep(0.1, -0.1, sl)), m)
    if P(l, "rim") > 0:
        k = np.exp(-np.maximum(depth, 0) / (h * 0.004)) * P(l, "rim") * (0.5 + 0.5 * np.clip(slope * dirv, -1, 1))
        c = c + rim_c * k[..., None]
    if P(l, "mist") > 0:
        c = mix(c, np.broadcast_to(ctx.c(P(l, "mist_color")), c.shape), P(l, "mist") * smoothstep(0, 1, depth / max(P(l, "mist_depth") * h, 1)))
    if P(l, "haze") > 0:
        c = mix(c, np.broadcast_to(ctx.c(P(l, "haze_color")), c.shape), P(l, "haze"))
    out = px(c, cov)
    sh = P(l, "shadow")
    if sh > 0:
        ink = ctx.c("@ink")
        size = P(l, "shadow_size") * h
        dd = -depth
        a_above = np.where((dd > 0) & (dd < size), sh * np.clip(1 - dd / size, 0, 1) ** 2, 0)
        a_edge = np.where(cov > 0, sh * (1 - cov), 0)
        out = over(px(ink, np.clip(np.maximum(a_above, a_edge), 0, 1)), out)
    return out


def _lowpoly_light(ctx, facet, seed, zf, dirv, tile):
    w = ctx.w
    fx = ctx.X / facet - 0.5
    fy = ctx.Y / facet - 0.5
    cx0 = np.floor(fx).astype(np.int64)
    cy0 = np.floor(fy).astype(np.int64)
    period = max(int(round(w / facet)), 1)

    def pt(i, j):
        wi = np.mod(i, period) if tile else i
        jx = (rand2(wi, j, seed ^ 0xA1) - 0.5) * 0.7
        jy = (rand2(wi, j, seed ^ 0xB2) - 0.5) * 0.7
        return (i + 0.5 + jx) * facet, (j + 0.5 + jy) * facet

    def inside(t0, t1, t2):
        e = lambda a, b: (b[0] - a[0]) * (ctx.Y - a[1]) - (b[1] - a[1]) * (ctx.X - a[0])
        d0, d1, d2 = e(t0, t1), e(t1, t2), e(t2, t0)
        return ((d0 >= 0) & (d1 >= 0) & (d2 >= 0)) | ((d0 <= 0) & (d1 <= 0) & (d2 <= 0))

    p00 = pt(cx0, cy0)
    b = list(pt(cx0 + 1, cy0))
    c = list(pt(cx0 + 1, cy0 + 1))
    a0 = [p00[0].copy(), p00[1].copy()]
    found = np.zeros(ctx.X.shape, bool)
    for dj in (0, -1, 1):
        for di in (0, -1, 1):
            q00, q10, q01, q11 = pt(cx0 + di, cy0 + dj), pt(cx0 + di + 1, cy0 + dj), pt(cx0 + di, cy0 + dj + 1), pt(cx0 + di + 1, cy0 + dj + 1)
            for t0, t1, t2 in ((q00, q10, q11), (q00, q11, q01)):
                m = inside(t0, t1, t2) & ~found
                for k in (0, 1):
                    a0[k] = np.where(m, t0[k], a0[k])
                    b[k] = np.where(m, t1[k], b[k])
                    c[k] = np.where(m, t2[k], c[k])
                found |= m
    p00 = a0
    amp = facet * 2.2
    z0 = zf(p00[0], p00[1]) * amp
    z1 = zf(b[0], b[1]) * amp
    z2 = zf(c[0], c[1]) * amp
    ax, ay, az = b[0] - p00[0], b[1] - p00[1], z1 - z0
    bx, by, bz = c[0] - p00[0], c[1] - p00[1], z2 - z0
    nx, ny, nz = ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx
    sgn = np.where(nz < 0, -1, 1)
    nx, ny, nz = nx * sgn, ny * sgn, nz * sgn
    lv = np.array([dirv * 0.75, -0.55, 0.55])
    lv = lv / np.linalg.norm(lv)
    d = (nx * lv[0] + ny * lv[1] + nz * lv[2]) / np.maximum(np.sqrt(nx * nx + ny * ny + nz * nz), 1e-6)
    return (d - 0.62) * 2.6


# ----------------------------------------------------------------------------- water, clouds, aurora, fog, grid

def water(l, ctx, canvas):
    w, h = ctx.w, ctx.h
    deep, far = ctx.c(P(l, "color")), ctx.c(P(l, "color_far"))
    gl, hi = ctx.c(P(l, "glitter_color")), ctx.c("@highlight")
    seed = ctx.sd(P(l, "seed"), 0x200 + l.get("_index", 0))
    yh = P(l, "y") * h
    sc = max(P(l, "scale"), 0.05)
    out = np.zeros((h, w, 4), np.float32)
    r0 = int(max(math.floor(yh) - 1, 0))
    X, Y = ctx.X[r0:], ctx.Y[r0:]
    cov = np.clip(Y + 0.5 - yh, 0, 1)
    dy = np.maximum(Y - yh, 0.5)
    dz = np.clip(dy / max(h - yh, 1), 0, 1)
    wx = (X - w * 0.5) / dy * 0.35 / sc
    wz = h / dy * 0.06 / sc
    e = 0.05
    n0 = fbm(wx, wz * 3, seed, 4, 0.5)
    nx = fbm(wx + e, wz * 3, seed, 4, 0.5) - n0
    nz = fbm(wx, wz * 3 + e, seed, 4, 0.5) - n0
    amp = P(l, "ripple") * h * 0.05 * (0.1 + dz)
    waves = P(l, "waves")
    wave = np.sin(wz * 9 + n0 * 3) * waves if waves > 0 else 0
    rx = X + nx * amp * 3
    ry = 2 * yh - Y + (nz * amp * 4 + wave * h * 0.004 * (0.3 + dz)) - 1
    refl = bilinear(canvas, rx, np.clip(ry, 0.5, max(yh - 0.5, 0.5)))
    ra = np.maximum(refl[..., 3:4], 1e-4)
    rc = refl[..., :3] / ra
    base = mix(far, deep, smoothstep(0, 0.85, dz))
    fres = np.clip(P(l, "reflect") * (0.95 - 0.55 * np.sqrt(dz)), 0, 1)
    c = base + (mix(rc * 0.92, base, 0.12) - base) * fres[..., None]
    if P(l, "streaks") > 0:
        s = fbm(wx * 0.15, wz * 22, seed ^ 0x33, 3, 0.5)
        line = smoothstep(0.28, 0.6, s) * (1 - dz * 0.7)
        c = mix(c, mix(np.broadcast_to(hi, rc.shape), rc, 0.6), line * P(l, "streaks") * 0.35)
    if waves > 0:
        crest = smoothstep(0.55, 0.95, np.sin(wz * 9 + n0 * 3) * 0.5 + 0.5)
        c = (c + rc * (crest * waves * 0.12)[..., None]) * (1 - (1 - crest) * waves * 0.12)[..., None]
    if P(l, "sun_x") is not None:
        spread = (0.012 + 0.16 * dz ** 0.9) * w * P(l, "glitter_width")
        dxs = (X - P(l, "sun_x") * w) / spread
        sp = fbm(wx * 2.5, wz * 26, seed ^ 0x99, 3, 0.55)
        spark = smoothstep(0.12, 0.5, sp) * np.exp(-dxs * dxs)
        column = np.exp(-dxs * dxs * 0.7) * 0.25 * (1 - dz)
        c = c + gl * ((spark * 1.3 + column) * P(l, "glitter"))[..., None]
    c = c * (1 - P(l, "darken") * dz)[..., None]
    out[r0:] = px(c, cov)
    return out


def clouds(l, ctx, canvas):
    w, h = ctx.w, ctx.h
    out = np.zeros((h, w, 4), np.float32)
    y0, y1 = P(l, "y0"), P(l, "y1")
    ra, rb = max(int((y0 - 0.05 * (y1 - y0)) * h), 0), min(int((y1 + 0.05 * (y1 - y0)) * h) + 1, h)
    if rb <= ra:
        return out
    X, Y = ctx.X[ra:rb], ctx.Y[ra:rb]
    lit_c, sh_c, gl_c = ctx.c(P(l, "color")), ctx.c(P(l, "shade")), ctx.c(P(l, "glow_color"))
    seed = ctx.sd(P(l, "seed"), 0x300 + l.get("_index", 0))
    sc = max(P(l, "scale"), 0.05)
    st = P(l, "stretch")
    th = 1 - P(l, "coverage")
    soft = P(l, "softness")
    v = (Y / h - y0) / max(y1 - y0, 1e-3)
    m = smoothstep(0, 0.35, v) * smoothstep(1.0, 0.6, v)
    u = (X - w * 0.5) / h / sc
    vv = Y / h / sc * st
    d = (0.5 + 0.6 * warped(u, vv, seed, 5, 0.9)) * m
    a = smoothstep(th - soft, th + soft, d)
    sunx, suny = P(l, "light_x") * w, P(l, "light_y") * h
    ldx, ldy = sunx - X, suny - Y
    ll = np.maximum(np.hypot(ldx, ldy), 1)
    k = 0.04
    d2 = (0.5 + 0.6 * warped(u + ldx / ll * k, vv + ldy / ll * k * st, seed, 5, 0.9)) * m
    lit = np.clip((d - d2) * 7 + 0.55, 0, 1)
    bottom = smoothstep(0.3, 1.0, v) * 0.35
    c = mix(sh_c, lit_c, np.clip(lit - bottom, 0, 1))
    prox = np.exp(-(ll / h) * 3)
    eg = P(l, "edge_glow")
    c = c + gl_c * (eg * prox * (1 - a) * 1.5 + eg * prox * 0.3)[..., None]
    out[ra:rb] = px(c, a * P(l, "density"))
    return out


def aurora(l, ctx, canvas):
    w, h = ctx.w, ctx.h
    c0, c1 = ctx.c(P(l, "color")), ctx.c(P(l, "color_top"))
    seed = ctx.sd(P(l, "seed"), 0x400 + l.get("_index", 0))
    acc = np.zeros((h, w, 3), np.float32)
    u = (ctx.X - w * 0.5) / h
    for k in range(int(min(max(P(l, "ribbons"), 1), 4))):
        ks = (seed + k * 101) & 0xFFFFFFFF
        ux = u[0]
        base = (P(l, "y") - k * 0.07) * h + P(l, "sway") * h * (fbm(ux * 0.9 + k * 7, np.full_like(ux, 1.3), ks, 3, 0.5) * 1.6 + np.sin(ux * 1.3 + k) * 0.4)
        hgt = (base[None, :] - ctx.Y) / (P(l, "height") * h * (1 - k * 0.2))
        prof = np.exp(-np.maximum(hgt, 0) * 2.4) * smoothstep(-0.12, 0.12, hgt)
        warp = fbm(u * 1.4, ctx.Y / h * 0.25, ks ^ 0x9, 2, 0.5) * 0.18
        ray = 0.5 + 0.5 * fbm((u + warp) * 55, ctx.Y / h * 0.35, ks ^ 0x5, 2, 0.5)
        rays = 1 - P(l, "rays") + P(l, "rays") * ray * ray * 1.8
        curtain = smoothstep(-0.25, 0.55, fbm(ux * 1.1 + k * 3, np.full_like(ux, 0.7), ks ^ 0x13, 3, 0.5) + 0.15)[None, :]
        col = mix(c0, c1, np.clip(hgt * 1.1, 0, 1))
        s = prof * rays * curtain * P(l, "intensity") * (1 - k * 0.3)
        acc += col * np.maximum(s, 0)[..., None]
    out = np.zeros((h, w, 4), np.float32)
    out[..., :3] = acc
    return out


def fog(l, ctx, canvas):
    c = ctx.c(P(l, "color"))
    seed = ctx.sd(P(l, "seed"), 0x500 + l.get("_index", 0))
    yy = ctx.Y / ctx.h
    y, hh = P(l, "y"), max(P(l, "height"), 1e-3)
    base = smoothstep(y - hh, y + hh, yy) if P(l, "from_bottom") else np.exp(-((yy - y) / hh) ** 2)
    u = (ctx.X - ctx.w * 0.5) / ctx.h
    n = 0.5 + 0.5 * fbm(u * 2.5, yy * 9, seed, 4, 0.5)
    wisps = P(l, "wisps")
    a = np.clip(P(l, "density") * base * (1 - wisps + wisps * n * 1.4), 0, 1)
    return px(c, a)


def grid(l, ctx, canvas):
    w, h = ctx.w, ctx.h
    lc, fl, ff = ctx.c(P(l, "color")), ctx.c(P(l, "floor")), ctx.c(P(l, "floor_far"))
    yh = P(l, "y") * h
    sp = max(P(l, "spacing"), 0.05)
    cov = np.clip(ctx.Y + 0.5 - yh, 0, 1)
    dy = np.maximum(ctx.Y - yh, 0.25)
    near = np.clip(dy / max(h - yh, 1), 0, 1)
    k = h * 0.5
    z = k / dy
    dzdp = k / (dy * dy)
    wx = (ctx.X - w * 0.5) / dy * 0.9
    dxdp = 0.9 / dy
    lw = P(l, "width") * (0.6 + 1.6 * near)
    fz = np.mod(z / sp, 1)
    dist_z = np.minimum(fz, 1 - fz) * sp / dzdp
    fade_z = smoothstep(2.5, 10, sp / dzdp)
    fx = np.mod(wx / sp + 0.5, 1)
    dist_x = np.minimum(fx, 1 - fx) * sp / dxdp
    fade_x = smoothstep(2.5, 10, sp / dxdp)
    line = np.maximum(np.clip(lw * 0.5 - dist_z + 0.5, 0, 1) * fade_z, np.clip(lw * 0.5 - dist_x + 0.5, 0, 1) * fade_x)
    gw = lw * 4
    g = np.maximum(np.exp(-dist_z / gw) * fade_z, np.exp(-dist_x / gw) * fade_x) * P(l, "glow") * 0.5
    c = mix(ff, fl, smoothstep(0, 0.6, near))
    c = c + lc * (np.exp(-dy / (h * 0.02)) * 0.6)[..., None]
    c = c + (lc - c) * (line * (0.5 + 0.5 * np.sqrt(near)))[..., None]
    c = c + lc * (g * (0.3 + 0.7 * (1 - near)))[..., None]
    return px(c, cov)


# ----------------------------------------------------------------------------- planet, nebula, forest

def planet(l, ctx, canvas):
    cols = P(l, "colors") or ["@mid"]
    n = len(cols)
    stops = [[i / max(n - 1, 1), c] for i, c in enumerate(cols)]
    atm, night = ctx.c(P(l, "atmosphere")), ctx.c(P(l, "night"))
    seed = ctx.sd(P(l, "seed"), 0x600 + l.get("_index", 0))
    cx, cy = P(l, "x") * ctx.w, P(l, "y") * ctx.h
    r = P(l, "radius") * ctx.S
    lv = np.array(P(l, "light"), np.float32)
    lv = lv / max(np.linalg.norm(lv), 1e-5)
    sx, sy = ctx.X - cx, ctx.Y - cy
    d = np.hypot(sx, sy)
    nx, ny = sx / r, sy / r
    cov = np.clip(r - d + 0.5, 0, 1)
    out = np.zeros((ctx.h, ctx.w, 4), np.float32)
    halo_d = np.maximum(d / r - 1, 0)
    dir_l = np.clip(nx * lv[0] + ny * lv[1], -1, 1)
    hk = np.where(halo_d < 0.4, np.exp(-halo_d * 22) * P(l, "atmosphere_strength") * (0.25 + 0.75 * smoothstep(-0.3, 0.8, dir_l)), 0)
    out = additive(atm, hk)
    rings = P(l, "rings")
    ring_px = None
    if rings:
        rg = {"inner": 1.35, "outer": 2.2, "tilt": 14, "angle": -12, "color": "@highlight", "color2": "@accent", "opacity": 0.85, **rings}
        a = math.radians(rg["angle"])
        ca, sa = math.cos(a), math.sin(a)
        uu = (sx * ca + sy * sa) / r
        vv = (-sx * sa + sy * ca) / r
        t = max(math.radians(rg["tilt"]), 0.02)
        b = vv / math.sin(t)
        rho = np.sqrt(uu * uu + b * b)
        inr = (rho >= rg["inner"]) & (rho <= rg["outer"])
        z = b * math.cos(t)
        rr = (rho - rg["inner"]) / (rg["outer"] - rg["inner"])
        bands = 0.55 + 0.45 * fbm(rho * 9, np.full_like(rho, 0.5), seed ^ 0x77, 3, 0.6)
        gap = smoothstep(0.02, 0.05, np.abs(rr - 0.62))
        edge = smoothstep(0, 0.04, rr) * smoothstep(1, 0.94, rr)
        col = mix(ctx.c(rg["color"]), ctx.c(rg["color2"]), np.clip(rr * 1.3 + fbm(rho * 3, np.full_like(rho, 2.0), seed, 2, 0.5) * 0.4, 0, 1))
        p3x, p3y = uu * ca - (-b * math.sin(t)) * sa, uu * sa + (-b * math.sin(t)) * ca
        bq = p3x * lv[0] + p3y * lv[1] + z * lv[2]
        cq = p3x ** 2 + p3y ** 2 + z ** 2 - 1
        shadow = (bq < 0) & (bq * bq - cq > 0)
        col = col * np.where(shadow, 0.12, 1.0)[..., None]
        ra_ = np.where(inr, rg["opacity"] * bands * gap * edge, 0)
        ring_px = px(col, ra_)
        back = np.where((z < 0)[..., None], ring_px * (1 - cov)[..., None], 0)
        out = over(out, back)
    nxx, nyy = np.clip(nx, -1, 1), np.clip(ny, -1, 1)
    nz = np.sqrt(np.maximum(1 - nxx ** 2 - nyy ** 2, 0))
    lat, lon = -nyy, np.arctan2(nxx, nz)
    turb = fbm(lon * 1.5, lat * 6, seed, 5, 0.55) * P(l, "turbulence")
    band = 0.5 + 0.5 * np.sin(lat * P(l, "bands") + turb * 6 + fbm(lat * 3, np.zeros_like(lat), seed ^ 3, 2, 0.5) * 2)
    fine = fbm(lon * 4 + turb * 2, lat * 22, seed ^ 0x45, 4, 0.5) * 0.18
    c = gradient(stops, ctx.pal, np.clip(band + fine, 0, 1))
    ndl = nxx * lv[0] + nyy * lv[1] + nz * lv[2]
    lit = smoothstep(-0.12, 0.55, ndl)
    c = mix(night, c, np.maximum(lit, 0.04)) * (0.25 + 0.85 * lit ** 0.8)[..., None]
    c = c + atm * ((1 - nz) ** 3 * P(l, "atmosphere_strength") * smoothstep(-0.2, 0.6, ndl))[..., None]
    out = over(out, px(c, cov))
    if ring_px is not None:
        out = over(out, np.where((z >= 0)[..., None], ring_px, 0))
    return out


def nebula(l, ctx, canvas):
    cols = P(l, "colors")
    stops = [[i / max(len(cols) - 1, 1), c] for i, c in enumerate(cols)]
    seed = ctx.sd(P(l, "seed"), 0x700 + l.get("_index", 0))
    a = math.radians(P(l, "angle"))
    ca, sa = math.cos(a), math.sin(a)
    dx = (ctx.X - P(l, "x") * ctx.w) / ctx.S
    dy = (ctx.Y - P(l, "y") * ctx.h) / ctx.S
    along = dx * ca + dy * sa
    across = -dx * sa + dy * ca
    W, Lg = P(l, "width"), P(l, "length")
    wob = fbm(along * 1.5, np.full_like(along, 0.3), seed ^ 0x21, 3, 0.5) * W * 0.8
    m = np.exp(-((across - wob) / W) ** 2) * np.exp(-(along / Lg) ** 2)
    u, v = dx * P(l, "scale") * 2, dy * P(l, "scale") * 2
    d = 0.5 + 0.55 * warped(u, v, seed, 6, 1.6)
    dens = smoothstep(0.25, 1, d) ** 1.6 * m
    ct = np.clip(0.5 + 0.8 * fbm(u * 0.6 + 3, v * 0.6, seed ^ 0x55, 3, 0.5) + m * 0.2, 0, 1)
    col = gradient(stops, ctx.pal, ct)
    dust = smoothstep(0.52, 0.78, 0.5 + 0.6 * warped(u * 1.7 + 9, v * 1.7, seed ^ 0x66, 5, 1.2)) * P(l, "dust") * np.sqrt(m)
    e = dens * P(l, "intensity") * (1 - dust * 0.8)
    core = np.exp(-((across - wob) / (W * 0.25)) ** 2) * np.exp(-(along / (Lg * 0.5)) ** 2)
    em = col * e[..., None] + mix(col, np.ones(3, np.float32), 0.5) * (core * P(l, "intensity") * 0.12)[..., None]
    return np.concatenate([em, np.minimum(dust * 0.85, 0.9)[..., None]], -1).astype(np.float32)


def forest(l, ctx, canvas):
    """Tree silhouettes drawn with Pillow at 3x supersampling."""
    w, h = ctx.w, ctx.h
    SS = 3
    col = ctx.c(P(l, "color"))
    seed = ctx.sd(P(l, "seed"), 0x800 + l.get("_index", 0))
    tile = P(l, "tile")
    spacing = max(h / max(P(l, "density"), 1), 2)
    n = int(math.ceil(w / spacing))
    period = max(int(round(w / h * 2)), 1) if tile else 0
    xs = np.arange(w + 1, dtype=np.float32)
    u = xs / w * period if tile else xs / h * 2
    base = P(l, "y") * h + P(l, "undulation") * h * fbm(u, np.full_like(u, 0.5), seed, 3, 0.5, period)
    img = Image.new("L", (w * SS, h * SS), 0)
    dr = ImageDraw.Draw(img)
    poly = [(0, h * SS)] + [(float(x) * SS, float(b) * SS) for x, b in zip(xs, base)] + [(w * SS, h * SS)]
    dr.polygon(poly, fill=255)
    round_ = P(l, "style") == "round"

    def basey(x):
        uu = (x / w * period) if tile else x / h * 2
        return P(l, "y") * h + P(l, "undulation") * h * float(fbm(np.array([uu], np.float32), np.array([0.5], np.float32), seed, 3, 0.5, period)[0])

    for i in range(-2, n + 2):
        ii = i % max(n, 1)
        r = lambda k: float(rand2(np.array([ii]), np.array([k]), seed)[0])
        x = (i + 0.5 + (r(1) - 0.5) * P(l, "jitter")) * spacing
        if tile:
            x = x % w
        th = P(l, "height") * h * (0.55 + 0.45 * r(2)) * (0.8 + 0.4 * (0.5 + 0.5 * float(fbm(np.array([x / h * 3], np.float32), np.array([9.0], np.float32), seed, 2, 0.5)[0])))
        b = basey(x) + th * 0.08
        hw = th * (0.3 if round_ else 0.21)
        for off in ([-w, 0, w] if tile else [0]):
            X = x + off
            if round_:
                cy = b - th + hw
                dr.ellipse([(X - hw) * SS, (cy - hw / 0.8) * SS, (X + hw) * SS, (cy + hw / 0.8) * SS], fill=255)
                dr.rectangle([(X - hw * 0.12) * SS, cy * SS, (X + hw * 0.12) * SS, b * SS], fill=255)
            else:
                top = b - th
                for tier in range(3):
                    ay = top + tier * th * 0.2
                    by = top + th * (0.42 + tier * 0.24)
                    bw = hw * (0.62 + tier * 0.19)
                    dr.polygon([(X * SS, ay * SS), ((X + bw) * SS, by * SS), ((X - bw) * SS, by * SS)], fill=255)
                dr.rectangle([(X - hw * 0.08) * SS, (top + th * 0.5) * SS, (X + hw * 0.08) * SS, b * SS], fill=255)
    a = np.asarray(img.resize((w, h), Image.LANCZOS), dtype=np.float32) / 255
    return px(col, a)


LAYERS = {"fill": fill, "sky": sky, "glow": glow, "sun": sun, "stars": stars, "ridge": ridge, "water": water,
          "clouds": clouds, "aurora": aurora, "fog": fog, "grid": grid, "planet": planet, "nebula": nebula, "forest": forest}
