"""Simplified SDF ray-marcher for `render3d` layers (fallback for the Rust path tracer).

Not a path tracer: direct sun + light sources with soft shadows, ambient occlusion, sky ambient,
one reflection/refraction bounce, fog and ACES tone mapping. Procedural meshes are approximated
with SDF stand-ins (island = disc + rocky cone, tree = cones, rock = noisy sphere).
Renders internally at <= `max_width` pixels and upsamples, so it stays usable on any machine.
"""
import math
import numpy as np
from PIL import Image
from .core import hex_rgb, rand2

DEF_CAM = {"kind": "perspective", "position": [0, 1.5, 6], "target": [0, 0.8, 0], "up": [0, 1, 0], "fov": 35, "aperture": 0, "focus": None, "ortho_height": 6, "shift_y": 0}
DEF_SKY = {"kind": "physical", "zenith": "@sky_top", "horizon": "@horizon", "ground": "@ground", "intensity": 1.0, "sun": True,
           "sun_color": "@sun", "sun_intensity": 3.0, "sun_elevation": 30, "sun_azimuth": 220, "sun_size": 2}


def norm(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)


def euler(deg):
    a, b, c = [math.radians(x) for x in deg]
    rx = np.array([[1, 0, 0], [0, math.cos(a), -math.sin(a)], [0, math.sin(a), math.cos(a)]])
    ry = np.array([[math.cos(b), 0, math.sin(b)], [0, 1, 0], [-math.sin(b), 0, math.cos(b)]])
    rz = np.array([[math.cos(c), -math.sin(c), 0], [math.sin(c), math.cos(c), 0], [0, 0, 1]])
    return rz @ ry @ rx


def length2(x, z):
    return np.sqrt(x * x + z * z)


def sd_box(p, b):
    q = np.abs(p) - b
    return np.linalg.norm(np.maximum(q, 0), axis=-1) + np.minimum(np.max(q, axis=-1), 0)


def sd_cone_down(p, r, depth):
    # inverted cone: radius r at y=0 down to a tip at y=-depth
    q = np.stack([length2(p[..., 0], p[..., 2]), p[..., 1]], -1)
    k = r / depth
    w = np.where(p[..., 1] <= 0, np.maximum(q[..., 0] - r * (1 + p[..., 1] / depth), 0), q[..., 0] - r)
    d_side = (q[..., 0] - r * np.clip(1 + q[..., 1] / depth, 0, 1)) / math.sqrt(1 + k * k)
    return np.maximum(np.maximum(d_side, p[..., 1]), -p[..., 1] - depth) + 0 * w


class Obj:
    def __init__(self, o, ctx, mats):
        self.shape = o["shape"]
        self.o = o
        self.R = euler(o.get("rotate", [0, 0, 0]))
        self.pos = np.array(o.get("position", [0, 0, 0]), np.float32)
        self.s = float(o.get("scale", 1.0))
        self.mat = mats.get(o.get("material", "default"), mats["default"])
        self.ctx = ctx
        self.seed = ctx.sd(o.get("seed", 0), 0xA00)
        if self.shape == "island":
            self.trees = []
            R = o["radius"]
            for k in range(int(min(o.get("trees", 7), 40))):
                a = float(rand2(np.array([k]), np.array([1]), self.seed)[0]) * 2 * math.pi
                rn = math.sqrt(float(rand2(np.array([k]), np.array([2]), self.seed)[0])) * 0.65
                hgt = R * (0.28 + 0.2 * float(rand2(np.array([k]), np.array([3]), self.seed)[0]))
                self.trees.append((math.cos(a) * R * rn, math.sin(a) * R * rn, hgt))

    def local(self, p):
        return ((p - self.pos) @ self.R) / self.s

    def sdf(self, p):
        q = self.local(p)
        o = self.o
        s = self.shape
        if s in ("sphere", "icosphere"):
            d = np.linalg.norm(q, axis=-1) - o["radius"]
        elif s == "rock":
            r = o["radius"]
            qq = q * np.array([1, 1 / max(o.get("squash", 1), 0.2), 1])
            n = np.sin(qq[..., 0] * 9 / r) * np.sin(qq[..., 1] * 7 / r) * np.sin(qq[..., 2] * 8 / r)
            d = (np.linalg.norm(qq, axis=-1) - r * (1 + 0.12 * n)) * 0.8
        elif s == "plane":
            d = q[..., 1]
        elif s == "disk":
            d = np.maximum(length2(q[..., 0], q[..., 2]) - o["radius"], np.abs(q[..., 1]) - 1e-3)
        elif s == "box":
            d = sd_box(q, np.array(o["size"]) * 0.5)
        elif s == "round_box":
            r = o["radius"]
            d = sd_box(q, np.array(o["size"]) * 0.5 - r) - r
        elif s == "cylinder":
            dd = np.stack([length2(q[..., 0], q[..., 2]) - o["radius"], np.abs(q[..., 1]) - o["height"] / 2], -1)
            d = np.minimum(np.max(dd, -1), 0) + np.linalg.norm(np.maximum(dd, 0), axis=-1)
        elif s == "torus":
            d = np.sqrt((length2(q[..., 0], q[..., 2]) - o["major"]) ** 2 + q[..., 1] ** 2) - o["minor"]
        elif s == "capsule":
            h = o["height"] / 2
            y = np.clip(q[..., 1], -h, h)
            d = np.sqrt(q[..., 0] ** 2 + (q[..., 1] - y) ** 2 + q[..., 2] ** 2) - o["radius"]
        elif s == "tree":
            d = self._tree(q, 0, 0, o["height"], 0.0)
        elif s == "island":
            R = o["radius"]
            top = sd_box(q - np.array([0, o.get("height", 0.35) * 0.3, 0]), np.array([1e3, o.get("height", 0.35) * 0.3, 1e3]))
            disc = np.maximum(length2(q[..., 0], q[..., 2]) - R * 0.92, top)
            noise = np.sin(q[..., 0] * 5) * np.sin(q[..., 2] * 4.3) * np.sin(q[..., 1] * 3.1) * 0.08 * R
            cone = sd_cone_down(q, R * 0.92, o.get("depth", 1.6)) + noise
            d = np.minimum(disc, cone * 0.8)
            ty = o.get("height", 0.35) * 0.6
            for tx, tz, th in self.trees:
                d = np.minimum(d, self._tree(q, tx, tz, th, ty))
        else:  # terrain or unknown: thin slab so the scene still renders
            d = np.abs(q[..., 1]) - 0.01
        return d * self.s

    def _tree(self, q, tx, tz, h, y0):
        p = q - np.array([tx, y0, tz])
        r = length2(p[..., 0], p[..., 2])
        trunk = np.maximum(r - h * 0.05, np.abs(p[..., 1] - h * 0.15) - h * 0.15)
        cone = np.maximum((r - h * 0.3 * np.clip(1 - (p[..., 1] - h * 0.25) / (h * 0.85), 0, 1)) * 0.85, np.abs(p[..., 1] - h * 0.67) - h * 0.43)
        return np.minimum(trunk, cone)

    def color(self, p):
        base = self.mat["col"]
        if self.shape == "island":
            q = self.local(p)
            c = self.o.get("colors", {})
            col = lambda k, d: hex_rgb(c[k]) if k in c and c[k].startswith("#") else hex_rgb(d)
            grass, dirt, rock, leaves = col("grass", "#7cb35a"), col("dirt", "#9a6644"), col("rock", "#7d7278"), col("leaves", "#3f8f52")
            y = q[..., 1:2]
            r = length2(q[..., 0], q[..., 2])[..., None]
            out = np.where(y > -0.05, np.where(r < self.o["radius"] * 0.9, grass, dirt), np.where(y > -0.35, dirt, rock))
            out = np.where((y > self.o.get("height", 0.35) * 0.62), leaves, out)
            return out * base
        if self.shape == "tree":
            return np.where(self.local(p)[..., 1:2] > self.o["height"] * 0.28, hex_rgb("#3f8f52"), hex_rgb("#6b4630")) * base
        return np.broadcast_to(base, p.shape)


def render3d(sc, ctx, max_width=960):
    W, H = ctx.w, ctx.h
    k = min(1.0, max_width / W)
    w, h = max(int(W * k), 16), max(int(H * k), 16)
    col = lambda s: ctx.c(s)
    mats = {"default": {"kind": "diffuse", "col": np.array([0.75, 0.75, 0.75], np.float32), "rough": 0.5, "ior": 1.5, "emit": 0.0}}
    for name, m in (sc.get("materials") or {}).items():
        mats[name] = {"kind": m.get("kind", "diffuse"), "col": col(m.get("color", "#d0d0d0")), "rough": m.get("roughness", 0.4),
                      "ior": m.get("ior", 1.5), "emit": m.get("emission", 0.0)}
    objs = [Obj(o, ctx, mats) for o in sc.get("objects", [])]
    sky = {**DEF_SKY, **(sc.get("sky") or {})}
    cam = {**DEF_CAM, **(sc.get("camera") or {})}
    zen, hor, gnd = col(sky["zenith"]), col(sky["horizon"]), col(sky["ground"])
    sky_i = sky["intensity"]
    el, az = math.radians(sky["sun_elevation"]), math.radians(sky["sun_azimuth"])
    sun_d = np.array([math.cos(el) * math.sin(az), math.sin(el), math.cos(el) * math.cos(az)], np.float32)
    sun_c = col(sky["sun_color"]) * sky["sun_intensity"] if sky.get("sun", True) else np.zeros(3, np.float32)
    physical = sky["kind"] != "gradient"
    fogc = sc.get("fog")
    lights = []
    for lt in sc.get("lights", []):
        lt = {"kind": "rect", "position": [0, 4, 2], "target": [0, 0, 0], "size": [2, 2], "radius": 0.3, "color": "#ffffff", "intensity": 8, **lt}
        area = lt["size"][0] * lt["size"][1] if lt["kind"] != "sphere" else 4 * math.pi * lt["radius"] ** 2
        lights.append((np.array(lt["position"], np.float32), col(lt["color"]) * lt["intensity"] * area / math.pi,
                       norm(np.array(lt["target"], np.float32) - np.array(lt["position"], np.float32))))

    def skyf(d):
        y = d[..., 1:2]
        c = np.where(y >= 0, hor + (zen - hor) * np.power(np.maximum(y, 0), 0.55), hor + (gnd - hor) * np.minimum(np.power(np.maximum(-y, 0), 0.35), 1))
        if physical:
            mu = np.maximum(d @ sun_d, 0)[..., None]
            c = c + sun_c * (0.025 * mu ** 6 + 0.06 * mu ** 48)
        return c * sky_i

    def scene(p, skip=-1):
        d = np.full(p.shape[:-1], 1e9, np.float32)
        idx = np.full(p.shape[:-1], -1, np.int32)
        for i, ob in enumerate(objs):
            if i == skip:
                continue
            di = ob.sdf(p)
            closer = di < d
            d = np.where(closer, di, d)
            idx = np.where(closer, i, idx)
        return d, idx

    def march(o, d, steps=96, tmax=60.0, skip=-1):
        n = o.shape[0]
        t = np.zeros(n, np.float32)
        hit = np.full(n, -1, np.int32)
        active = np.arange(n)
        for _ in range(steps):
            if active.size == 0:
                break
            p = o[active] + d[active] * t[active, None]
            dist, idx = scene(p, skip)
            done = dist < 1e-3 * (1 + t[active] * 0.5)
            hit[active[done]] = idx[done]
            t[active] += np.where(done, 0, dist * 0.9)
            keep = (~done) & (t[active] < tmax)
            active = active[keep]
        return t, hit

    def normal(p):
        e = 1e-3
        ex, ey, ez = np.array([e, 0, 0]), np.array([0, e, 0]), np.array([0, 0, e])
        n = np.stack([scene(p + ex)[0] - scene(p - ex)[0], scene(p + ey)[0] - scene(p - ey)[0], scene(p + ez)[0] - scene(p - ez)[0]], -1)
        return norm(n)

    def soft_shadow(p, ld, maxt=20.0, k=10.0):
        res = np.ones(p.shape[0], np.float32)
        t = np.full(p.shape[0], 0.02, np.float32)
        for _ in range(40):
            dist, _ = scene(p + ld * t[:, None])
            res = np.minimum(res, np.clip(k * dist / t, 0, 1))
            t += np.clip(dist, 0.02, 0.5)
            if np.all((t > maxt) | (res < 0.01)):
                break
        return np.clip(res, 0, 1)

    def ao(p, n):
        occ = np.zeros(p.shape[0], np.float32)
        for i, hh in enumerate((0.05, 0.15, 0.3, 0.5)):
            dist, _ = scene(p + n * hh)
            occ += (hh - dist) * (0.75 ** i)
        return np.clip(1 - 1.6 * occ, 0, 1)

    def shade(p, n, d, hit):
        c = np.zeros(p.shape, np.float32)
        a = ao(p, n)
        sh = soft_shadow(p + n * 2e-3, np.broadcast_to(sun_d, p.shape))
        ndl = np.maximum(n @ sun_d, 0)
        lit = sun_c * (ndl * sh)[:, None] / math.pi + skyf(n) * (a * 0.9)[:, None] + skyf(-n) * 0.15
        for lp, lc, ln in lights:
            v = lp - p
            dist2 = np.maximum(np.sum(v * v, -1), 1e-3)
            ldv = v / np.sqrt(dist2)[:, None]
            cl = np.maximum(-(ldv @ ln), 0)
            lit = lit + lc * (np.maximum(np.sum(n * ldv, -1), 0) * cl / dist2 * soft_shadow(p + n * 2e-3, ldv, float(np.sqrt(dist2.max())), 16))[:, None]
        for i, ob in enumerate(objs):
            m = hit == i
            if not np.any(m):
                continue
            base = ob.color(p[m])
            if ob.mat["kind"] == "emissive":
                c[m] = base * max(ob.mat["emit"], 0.5)
            else:
                c[m] = base * lit[m]
        return c

    # camera rays at internal resolution
    pos, tgt = np.array(cam["position"], np.float32), np.array(cam["target"], np.float32)
    fwd = norm(tgt - pos)
    right = norm(np.cross(fwd, np.array(cam["up"], np.float32)))
    up = np.cross(right, fwd)
    ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
    sx = ((xs + 0.5) / w) * 2 - 1
    sy = 1 - ((ys + 0.5) / h) * 2 + cam["shift_y"] * 2
    asp = w / h
    if cam["kind"] == "ortho":
        hh = cam["ortho_height"] / 2
        o = pos + right * (sx * hh * asp)[..., None] + up * (sy * hh)[..., None]
        d = np.broadcast_to(fwd, o.shape).copy()
    else:
        th = math.tan(math.radians(cam["fov"]) / 2)
        d = norm(fwd + right * (sx * th * asp)[..., None] + up * (sy * th)[..., None])
        o = np.broadcast_to(pos, d.shape).copy()
    o = o.reshape(-1, 3).astype(np.float32)
    d = d.reshape(-1, 3).astype(np.float32)
    t, hit = march(o, d)
    out = skyf(d)
    alpha = np.where(hit >= 0, 1.0, 0.0 if sc.get("transparent") else 1.0).astype(np.float32)
    hm = hit >= 0
    if np.any(hm):
        p = o[hm] + d[hm] * t[hm, None]
        n = normal(p)
        c = shade(p, n, d[hm], hit[hm])
        # one specular bounce for metal / glass / plastic
        kinds = np.array([objs[i].mat["kind"] for i in hit[hm]])
        spec = np.isin(kinds, ["metal", "glass", "plastic"])
        if np.any(spec):
            ps, ns, ds = p[spec], n[spec], d[hm][spec]
            rd = norm(ds - 2 * np.sum(ds * ns, -1, keepdims=True) * ns)
            t2, h2 = march(ps + ns * 3e-3, rd, steps=64)
            rc = skyf(rd)
            if np.any(h2 >= 0):
                q = (ps + ns * 3e-3)[h2 >= 0] + rd[h2 >= 0] * t2[h2 >= 0, None]
                rc[h2 >= 0] = shade(q, normal(q), rd[h2 >= 0], h2[h2 >= 0])
            cosi = np.clip(-np.sum(ds * ns, -1), 0, 1)
            fres = 0.04 + 0.96 * (1 - cosi) ** 5
            kk = kinds[spec]
            basec = np.stack([objs[i].mat["col"] for i in hit[hm][spec]])
            cs = c[spec]
            metal = kk == "metal"
            cs[metal] = rc[metal] * (basec[metal] + (1 - basec[metal]) * fres[metal, None])
            plast = kk == "plastic"
            cs[plast] = cs[plast] * (1 - fres[plast, None]) + rc[plast] * fres[plast, None]
            glass = kk == "glass"
            if np.any(glass):
                gi = np.where(glass)[0]
                skip_ids = hit[hm][spec][gi]
                trans = np.zeros((gi.size, 3), np.float32)
                for sid in np.unique(skip_ids):
                    mm = skip_ids == sid
                    oo = ps[gi[mm]] - ns[gi[mm]] * 3e-3
                    dd = ds[gi[mm]]
                    t3, h3 = march(oo, dd, steps=64, skip=int(sid))
                    tc = skyf(dd)
                    if np.any(h3 >= 0):
                        q = oo[h3 >= 0] + dd[h3 >= 0] * t3[h3 >= 0, None]
                        tc[h3 >= 0] = shade(q, normal(q), dd[h3 >= 0], h3[h3 >= 0])
                    trans[mm] = tc
                f = np.maximum(fres[glass], 0.06)[:, None]
                cs[glass] = rc[glass] * f + trans * basec[glass] * (1 - f)
            c[spec] = cs
        if fogc:
            fc = col(fogc.get("color", "@horizon")) * sky_i
            T = np.exp(-fogc.get("density", 0.02) * t[hm])[:, None]
            c = c * T + fc * (1 - T)
        out[hm] = c
    ex = 2 ** sc.get("exposure", 0.0)
    x = out * ex
    x = np.clip((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0, 1)
    img = np.concatenate([x * alpha[:, None], alpha[:, None]], -1).reshape(h, w, 4).astype(np.float32)
    if (w, h) != (W, H):
        chans = [np.asarray(Image.fromarray(img[..., i]).resize((W, H), Image.BICUBIC), np.float32) for i in range(4)]
        img = np.clip(np.stack(chans, -1), 0, None)
        img[..., 3] = np.clip(img[..., 3], 0, 1)
        img[..., :3] = np.minimum(img[..., :3], img[..., 3:4])
    return img
