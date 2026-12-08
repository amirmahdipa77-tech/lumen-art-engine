"""Colour, palettes, noise and canvas helpers for the Lumen Python reference renderer (numpy only)."""
import json
import os
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))


def _find(rel):
    for base in (REPO, os.getcwd(), os.path.join(HERE, "data")):
        p = os.path.join(base, rel)
        if os.path.exists(p):
            return p
    raise FileNotFoundError(rel + " (run from the lumen repo or keep palettes/ and presets/ next to python/)")


ROLES = ["sky_top", "sky_mid", "horizon", "sun", "glow", "far", "mid", "near", "ground", "water", "accent",
         "accent2", "highlight", "shadow", "ink"]

# ----------------------------------------------------------------------------- colour

def srgb_to_lin(c):
    c = np.asarray(c, dtype=np.float32)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4).astype(np.float32)


def lin_to_srgb(c):
    c = np.clip(np.asarray(c, dtype=np.float32), 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * np.power(c, 1 / 2.4) - 0.055).astype(np.float32)


def hex_rgb(s):
    h = s.strip().lstrip("#")
    if len(h) == 3:
        h = "".join(ch * 2 for ch in h)
    if len(h) not in (6, 8):
        raise ValueError(f"bad hex colour '{s}'")
    return srgb_to_lin(np.array([int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)], dtype=np.float32))


def to_oklab(c):
    c = np.asarray(c, dtype=np.float32)
    r, g, b = c[..., 0], c[..., 1], c[..., 2]
    l = np.cbrt(np.maximum(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b, 0))
    m = np.cbrt(np.maximum(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b, 0))
    s = np.cbrt(np.maximum(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b, 0))
    return np.stack([0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
                     1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
                     0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s], -1)


def from_oklab(c):
    L, a, b = c[..., 0], c[..., 1], c[..., 2]
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return np.stack([4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
                     -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
                     -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s], -1).astype(np.float32)


def mix(a, b, t):
    """Perceptual (OKLab) mix; t may be an array (broadcast to (...,1))."""
    t = np.clip(np.asarray(t, dtype=np.float32), 0, 1)
    if t.ndim:
        t = t[..., None]
    A, B = to_oklab(a), to_oklab(b)
    return from_oklab(A + (B - A) * t)


def load_palettes():
    with open(_find("palettes/palettes.json")) as f:
        return json.load(f)["palettes"]


class Palette:
    def __init__(self, spec, base="ember-dusk"):
        pals = load_palettes()
        if spec is None:
            spec = base
        if isinstance(spec, str):
            if spec not in pals:
                raise ValueError(f"unknown palette '{spec}'. Available: {', '.join(pals)}")
            self.name, cols = spec, pals[spec]["colors"]
        else:
            self.name = "custom"
            cols = dict(pals.get(base, next(iter(pals.values())))["colors"])
            for k, v in spec.get("colors", {}).items():
                if k not in ROLES:
                    raise ValueError(f"unknown palette role '{k}'")
                cols[k] = v
        self.c = {k: hex_rgb(v) for k, v in cols.items()}

    def col(self, s):
        s = s.strip()
        if s.startswith("@"):
            if s[1:] not in self.c:
                raise ValueError(f"unknown palette role '{s}' (valid: {', '.join(ROLES)})")
            return self.c[s[1:]]
        if s.startswith("#"):
            return hex_rgb(s)
        for fn in ("mix", "shade"):
            if s.startswith(fn + "("):
                args = _split(s[len(fn) + 1:-1])
                if fn == "mix":
                    return mix(self.col(args[0]), self.col(args[1]), float(args[2]))
                return self.col(args[0]) * float(args[1])
        raise ValueError(f"can't read colour '{s}'")


def _split(s):
    out, depth, cur = [], 0, ""
    for ch in s:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur.strip())
    return out


def gradient(stops, pal, t):
    """OKLab gradient sampled at array t."""
    st = sorted([(float(p), pal.col(c)) for p, c in stops], key=lambda x: x[0])
    t = np.asarray(t, dtype=np.float32)
    pos = np.array([p for p, _ in st], dtype=np.float32)
    labs = np.stack([to_oklab(c) for _, c in st])
    if len(st) == 1:
        return np.broadcast_to(st[0][1], t.shape + (3,)).astype(np.float32)
    idx = np.clip(np.searchsorted(pos, t, side="right") - 1, 0, len(st) - 2)
    span = np.maximum(pos[idx + 1] - pos[idx], 1e-6)
    u = np.clip((t - pos[idx]) / span, 0, 1)
    u = u * u * (3 - 2 * u) * 0.5 + u * 0.5
    lab = labs[idx] + (labs[idx + 1] - labs[idx]) * u[..., None]
    return from_oklab(lab)


# ----------------------------------------------------------------------------- noise

M = np.uint32


def hash2(x, y, seed):
    x = np.asarray(x).astype(np.int64).astype(np.uint32)
    y = np.asarray(y).astype(np.int64).astype(np.uint32)
    with np.errstate(over="ignore"):
        s = M((int(seed) * 0xCB1AB31F + 0x9E3779B9) & 0xFFFFFFFF)
        h = (x * M(0x8DA6B343)) ^ (y * M(0xD8163841)) ^ s
        h ^= h >> M(15)
        h = h * M(0x2C1B3C6D)
        h ^= h >> M(12)
        h = h * M(0x297A2D39)
        h ^= h >> M(15)
    return h


def rand2(x, y, seed):
    return (hash2(x, y, seed) >> M(8)).astype(np.float32) / 16777216.0


GX = np.array([1, -1, 0, 0, .7071, -.7071, .7071, -.7071], dtype=np.float32)
GY = np.array([0, 0, 1, -1, .7071, .7071, -.7071, -.7071], dtype=np.float32)


def perlin(x, y, seed, px=0, py=0):
    x = np.asarray(x, dtype=np.float32)
    y = np.asarray(y, dtype=np.float32)
    xi = np.floor(x)
    yi = np.floor(y)
    fx = x - xi
    fy = y - yi
    ix = xi.astype(np.int64)
    iy = yi.astype(np.int64)

    def w(i, p):
        return np.mod(i, p) if p > 0 else i

    def g(i, j, dx, dy):
        h = hash2(w(i, px), w(j, py), seed) & M(7)
        return GX[h] * dx + GY[h] * dy

    u = fx * fx * fx * (fx * (fx * 6 - 15) + 10)
    v = fy * fy * fy * (fy * (fy * 6 - 15) + 10)
    a = g(ix, iy, fx, fy)
    b = g(ix + 1, iy, fx - 1, fy)
    c = g(ix, iy + 1, fx, fy - 1)
    d = g(ix + 1, iy + 1, fx - 1, fy - 1)
    ab = a + (b - a) * u
    cd = c + (d - c) * u
    return (ab + (cd - ab) * v) * 1.414


def fbm(x, y, seed, octaves=5, gain=0.5, px=0, py=0):
    s = 0.0
    amp = 1.0
    norm = 0.0
    x = np.asarray(x, dtype=np.float32)
    y = np.asarray(y, dtype=np.float32)
    for o in range(octaves):
        s = s + amp * perlin(x, y, (seed + o * 1013) & 0xFFFFFFFF, px, py)
        norm += amp
        amp *= gain
        x = x * 2
        y = y * 2
        px *= 2
        py *= 2
    return s / norm


def ridged(x, y, seed, octaves=5, gain=0.5, px=0):
    s = 0.0
    amp = 1.0
    norm = 0.0
    w = 1.0
    x = np.asarray(x, dtype=np.float32)
    y = np.asarray(y, dtype=np.float32)
    for o in range(octaves):
        n = 1 - np.abs(perlin(x, y, (seed + o * 7919) & 0xFFFFFFFF, px, 0))
        n = n * n * w
        w = np.clip(n * 1.6, 0, 1)
        s = s + n * amp
        norm += amp
        amp *= gain
        x = x * 2
        y = y * 2
        px *= 2
    return s / norm


def warped(x, y, seed, octaves=5, warp=1.0):
    qx = fbm(x, y, seed ^ 0xA5A5, 4)
    qy = fbm(np.asarray(x) + 5.2, np.asarray(y) + 1.3, seed ^ 0x5A5A, 4)
    return fbm(np.asarray(x) + warp * qx, np.asarray(y) + warp * qy, seed, octaves)


def smoothstep(e0, e1, x):
    t = np.clip((np.asarray(x, dtype=np.float32) - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def voronoi_p(x, y, seed, period, jitter=0.8):
    xi = np.floor(x).astype(np.int64)
    yi = np.floor(y).astype(np.int64)
    f1 = np.full(np.shape(x), 9.0, np.float32)
    f2 = np.full(np.shape(x), 9.0, np.float32)
    ids = np.zeros(np.shape(x), np.uint32)
    for j in (-1, 0, 1):
        for i in (-1, 0, 1):
            cx, cy = xi + i, yi + j
            h = hash2(np.mod(cx, period), np.mod(cy, period), seed)
            ox = 0.5 + jitter * ((h & M(0xFFFF)).astype(np.float32) / 65535 - 0.5)
            oy = 0.5 + jitter * (((h >> M(16)) & M(0xFFFF)).astype(np.float32) / 65535 - 0.5)
            d = np.hypot(cx + ox - x, cy + oy - y)
            closer = d < f1
            f2 = np.where(closer, f1, np.minimum(f2, d))
            ids = np.where(closer, h, ids)
            f1 = np.where(closer, d, f1)
    return f1, f2, ids


# ----------------------------------------------------------------------------- canvas (H x W x 4, premultiplied linear)

def px(col, a):
    a = np.asarray(a, dtype=np.float32)
    col = np.asarray(col, dtype=np.float32)
    if col.ndim == 1:
        col = np.broadcast_to(col, a.shape + (3,))
    return np.concatenate([col * a[..., None], a[..., None]], -1).astype(np.float32)


def additive(col, k):
    k = np.asarray(k, dtype=np.float32)
    col = np.asarray(col, dtype=np.float32)
    if col.ndim == 1:
        col = np.broadcast_to(col, k.shape + (3,))
    return np.concatenate([col * k[..., None], np.zeros(k.shape + (1,), np.float32)], -1)


def over(d, s):
    return s + d * (1 - s[..., 3:4])


def blend(d, s, mode="normal", op=1.0):
    s = s * op
    if mode == "normal":
        return over(d, s)
    if mode == "add":
        o = d + s
        o[..., 3] = np.minimum(d[..., 3] + s[..., 3], 1)
        return o
    sa = s[..., 3:4]
    da = d[..., 3:4]
    cs = np.where(sa > 1e-6, s[..., :3] / np.maximum(sa, 1e-6), 0)
    cb = np.where(da > 1e-6, d[..., :3] / np.maximum(da, 1e-6), 0)
    if mode == "screen":
        B = cb + cs - cb * cs
    elif mode == "multiply":
        B = cb * cs
    elif mode == "overlay":
        B = np.where(cb <= 0.5, 2 * cb * cs, 1 - 2 * (1 - cb) * (1 - cs))
    elif mode == "soft_light":
        dd = np.where(cb <= 0.25, ((16 * cb - 12) * cb + 4) * cb, np.sqrt(cb))
        B = np.where(cs <= 0.5, cb - (1 - 2 * cs) * cb * (1 - cb), cb + (2 * cs - 1) * (dd - cb))
    else:
        B = cs
    rgb = (1 - da) * s[..., :3] + (1 - sa) * d[..., :3] + sa * da * B
    # pure additive light (alpha 0) still adds
    rgb = np.where(sa > 1e-6, rgb, d[..., :3] + s[..., :3])
    return np.concatenate([rgb, sa + da * (1 - sa)], -1).astype(np.float32)


def box_blur(img, r):
    if r < 1:
        return img
    out = img
    for axis in (0, 1):
        pad = [(0, 0)] * img.ndim
        pad[axis] = (r + 1, r)
        p = np.pad(out, pad, mode="edge")
        c = np.cumsum(p, axis=axis, dtype=np.float64)
        n = out.shape[axis]
        hi = np.take(c, np.arange(2 * r + 1, 2 * r + 1 + n), axis=axis)
        lo = np.take(c, np.arange(0, n), axis=axis)
        out = ((hi - lo) / (2 * r + 1)).astype(np.float32)
    return out


def blur(img, radius):
    if radius < 0.5:
        return img
    r = max(1, int((radius * radius * 4 / 3 + 1) ** 0.5 * 0.5))
    for _ in range(3):
        img = box_blur(img, r)
    return img


def bilinear(img, x, y):
    h, w = img.shape[:2]
    fx = np.clip(x - 0.5, 0, w - 1)
    fy = np.clip(y - 0.5, 0, h - 1)
    x0 = np.floor(fx).astype(np.int64)
    y0 = np.floor(fy).astype(np.int64)
    x1 = np.minimum(x0 + 1, w - 1)
    y1 = np.minimum(y0 + 1, h - 1)
    tx = (fx - x0)[..., None]
    ty = (fy - y0)[..., None]
    a = img[y0, x0]
    b = img[y0, x1]
    c = img[y1, x0]
    d = img[y1, x1]
    return (a + (b - a) * tx) * (1 - ty) + (c + (d - c) * tx) * ty
