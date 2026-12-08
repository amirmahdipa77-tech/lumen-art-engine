//! Side-view game environments (parallax layers): lit mountains, organic trees with clustered
//! foliage, ground with grass, rocks, cast shadows and contact occlusion, water with reflections,
//! caves with emissive crystals that light their surroundings, depth-of-field foreground framing,
//! and volumetric light shafts. All horizontally seamless when `tile` is on.

use super::*;
use crate::canvas::{Canvas, Px};
use crate::color::Rgb;
use crate::layers2d::Ctx;
use crate::noise::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Scenery {
    /// clouds | mountains | treeline | trees | ground | foreground | cave_back | cave_rocks | cave_ground | cave_ceiling | motes
    pub element: String,
    /// 0 = nearest .. 1 = farthest: drives haze, desaturation and value range
    pub depth: f32,
    /// ground / base line (fraction of image height from the top)
    pub y: f32,
    /// typical element height (fraction of image height)
    pub height: f32,
    /// 0..1 how full the layer is (composition keeps clearings and breathing room either way)
    pub density: f32,
    /// x (0..1) of the focal clearing: fewer objects there so light and the player read clearly
    pub focus: f32,
    pub tile: bool,
    /// depth-of-field blur in pixels at 1080p (foreground framing)
    pub blur: f32,
    pub haze: f32,
    pub haze_color: String,
    /// extra mist rising from the base of the layer (0..1)
    pub mist: f32,
    pub foliage: String,
    pub foliage_dark: String,
    pub trunk: String,
    pub rock: String,
    pub ground: String,
    pub grass: String,
    /// flowers / crystals / glowing details
    pub accent: String,
    /// emissive colour (crystals, spores, mushrooms)
    pub emissive: String,
    /// bloom strength for emissive details
    pub glow: f32,
    /// water pool width as a fraction of the layer (0 = none)
    pub water: f32,
    pub water_color: String,
    /// snow on mountain tops (0..1)
    pub snow: f32,
    /// conifer share for tree layers (0..1)
    pub conifers: f32,
    pub seed: u32,
}
impl Default for Scenery {
    fn default() -> Self {
        let s = |x: &str| x.to_string();
        Scenery {
            element: s("trees"),
            depth: 0.5,
            y: 0.8,
            height: 0.3,
            density: 0.6,
            focus: 0.5,
            tile: true,
            blur: 0.0,
            haze: -1.0,
            haze_color: s("#bfe0ee"),
            mist: 0.0,
            foliage: s("#5fa83f"),
            foliage_dark: s("#1f5a4a"),
            trunk: s("#6b4a35"),
            rock: s("#8a8f96"),
            ground: s("#6b4a33"),
            grass: s("#7cc24a"),
            accent: s("#ffd36b"),
            emissive: s("#6ff3ff"),
            glow: 0.8,
            water: 0.0,
            water_color: s("#2f6f8f"),
            snow: 0.0,
            conifers: 0.25,
            seed: 0,
        }
    }
}

/// Volumetric light shafts from the scene's light, computed from what is already painted (gaps in
/// the canopy produce beams). Parallel rays, so the result tiles horizontally.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Shafts {
    pub strength: f32,
    pub color: String,
    /// ray length as a fraction of image height
    pub length: f32,
    /// luminance where the sky starts to emit (0..1)
    pub threshold: f32,
    /// beam breakup (0 = smooth haze, 1 = distinct beams)
    pub beams: f32,
    /// vertical band [top, bottom] where shafts are visible
    pub span: [f32; 2],
    pub tile: bool,
    pub seed: u32,
}
impl Default for Shafts {
    fn default() -> Self {
        Shafts { strength: 0.55, color: "#fff0c8".into(), length: 0.45, threshold: 0.45, beams: 0.7, span: [0.1, 0.95], tile: true, seed: 0 }
    }
}

// ------------------------------------------------------------------------------------------------
// shared environment context

pub struct Env {
    pub w: f32,
    pub h: f32,
    pub u: f32, // pixels per design unit (1080p = 1)
    pub lit: Lit,
    pub seed: u32,
    pub tile: bool,
}
impl Env {
    /// periodic fbm over x (period = layer width) so tiling layers stay seamless
    pub fn nx(&self, x: f32, freq: f32, y: f32, seed: u32, oct: u32) -> f32 {
        if self.tile {
            let p = (self.w / self.h * freq).round().max(1.0);
            fbm_p(x / self.w * p, y, seed, oct, 0.5, p as i32, 0)
        } else {
            fbm(x / self.h * freq, y, seed, oct, 0.5)
        }
    }
    /// periodic distance along x
    pub fn dx(&self, a: f32, b: f32) -> f32 {
        let d = a - b;
        if self.tile {
            let w = self.w;
            d - (d / w).round() * w
        } else {
            d
        }
    }
}

#[derive(Clone, Copy)]
pub struct PointLight {
    pub x: f32,
    pub y: f32,
    pub color: Rgb,
    pub radius: f32,
}

fn point_light(pls: &[PointLight], x: f32, y: f32, n: [f32; 3], w: f32, tile: bool) -> Rgb {
    let mut acc = Rgb::BLACK;
    for p in pls {
        let mut dx = p.x - x;
        if tile {
            dx -= (dx / w).round() * w;
        }
        let dy = p.y - y;
        let d2 = dx * dx + dy * dy;
        if d2 > p.radius * p.radius * 4.0 {
            continue;
        }
        let d = d2.sqrt().max(1.0);
        let l = norm3([dx / d, dy / d, 0.35]);
        let ndl = clamp01(dot3(n, l) * 0.8 + 0.2);
        let fall = (1.0 / (1.0 + (d / p.radius).powi(2) * 2.5)) * clamp01(2.0 - d / p.radius);
        acc = acc.add(p.color.scale(ndl * fall));
    }
    acc
}

/// In-air scatter around point lights (glow pools that do not depend on surface colour).
fn light_pool(pls: &[PointLight], x: f32, y: f32, w: f32, tile: bool) -> Rgb {
    let mut acc = Rgb::BLACK;
    for p in pls {
        let mut dx = p.x - x;
        if tile {
            dx -= (dx / w).round() * w;
        }
        let dy = p.y - y;
        let d2 = (dx * dx + dy * dy) / (p.radius * p.radius);
        if d2 > 4.0 {
            continue;
        }
        acc = acc.add(p.color.scale((-d2 * 2.5).exp() * 0.045));
    }
    acc
}

// ------------------------------------------------------------------------------------------------
// objects

struct Cluster {
    c: [f32; 2],
    r: f32,
    lobes: f32,
    phase: f32,
}

/// Broadleaf tree / bush: tapered trunk with branches + layered foliage clusters, each shaded as a
/// form, the whole crown shaded as one bigger form, clusters casting soft shadows on the ones behind.
pub struct Crown {
    x: f32,
    base: f32,
    top: f32,
    tw: f32,
    bend: f32,
    branches: Vec<([f32; 2], [f32; 2], f32, f32)>,
    cl: Vec<Cluster>,
    cc: [f32; 2],
    cr: [f32; 2],
    leaf: Rgb,
    leaf_dark: Rgb,
    leaf_lit: Rgb,
    bark: Rgb,
    lit: Lit,
    seed: u32,
    u: f32,
    bb: [f32; 4],
    sil: f32, // 1 = pure silhouette tint (foreground)
    sil_col: Rgb,
    has_trunk: bool,
}

impl Crown {
    #[allow(clippy::too_many_arguments)]
    pub fn new(rng: &mut Rng, x: f32, base: f32, height: f32, width: f32, trunk_frac: f32, leaf: Rgb, leaf_dark: Rgb, bark: Rgb, lit: Lit, u: f32) -> Crown {
        let crown_h = height * (1.0 - trunk_frac);
        let cc = [x + rng.range(-0.06, 0.06) * width, base - height + crown_h * 0.5];
        let cr = [width * 0.5, crown_h * 0.5];
        let mut cl = vec![];
        // the crown is 2-3 overlapping masses (irregular, never a lollipop), each built from clumps
        let nm = 2 + rng.int(2);
        let mut masses = vec![];
        for m in 0..nm {
            let ox = if m == 0 { 0.0 } else { rng.range(-0.4, 0.4) };
            let oy = if m == 0 { 0.08 } else { rng.range(-0.35, 0.12) };
            let s = if m == 0 { 0.8 } else { rng.range(0.5, 0.65) };
            masses.push(([cc[0] + ox * cr[0], cc[1] + oy * cr[1]], [cr[0] * s, cr[1] * s]));
        }
        for (mc, mr) in &masses {
            let n = 6 + rng.int(4);
            for i in 0..n {
                let ang = rng.range(0.0, std::f32::consts::TAU);
                let rad = if i < 2 { rng.range(0.0, 0.25) } else { rng.range(0.4, 0.78) };
                let px = mc[0] + ang.cos() * rad * mr[0];
                let py = mc[1] + ang.sin() * rad * mr[1];
                let r = mr[0].min(mr[1]) * if i < 2 { rng.range(0.6, 0.75) } else { rng.range(0.34, 0.52) };
                cl.push(Cluster { c: [px, py], r, lobes: (7 + rng.int(5)) as f32, phase: rng.range(0.0, 6.28) });
            }
        }
        // crowning clumps on top, towards the light
        for _ in 0..2 {
            let px = cc[0] + (rng.range(-0.4, 0.3) + lit.l2[0] * 0.15) * cr[0];
            let py = cc[1] - cr[1] * rng.range(0.4, 0.65);
            cl.push(Cluster { c: [px, py], r: cr[0].min(cr[1]) * rng.range(0.28, 0.4), lobes: (7 + rng.int(4)) as f32, phase: rng.range(0.0, 6.28) });
        }
        // bridge clumps keep secondary masses attached to the main one
        for (mc, mr) in masses.iter().skip(1) {
            let bx = (mc[0] + cc[0]) * 0.5;
            let by = (mc[1] + cc[1]) * 0.5;
            cl.push(Cluster { c: [bx, by], r: mr[0].min(mr[1]) * 0.75, lobes: 8.0, phase: rng.range(0.0, 6.28) });
        }
        // bushes (no trunk) sit on the ground: lowest clump touches the base line
        if trunk_frac <= 0.05 {
            let bottom = cl.iter().map(|c| c.c[1] + c.r * 0.85).fold(f32::MIN, f32::max);
            let dy = base - bottom;
            for c in cl.iter_mut() {
                c.c[1] += dy;
            }
            // and widen the footing with two low clumps
            for sgn in [-1.0f32, 1.0] {
                let r = cr[0].min(cr[1]) * 0.5;
                cl.insert(0, Cluster { c: [cc[0] + sgn * cr[0] * 0.45, base - r * 0.8], r, lobes: 8.0, phase: rng.range(0.0, 6.28) });
            }
        }
        // paint order: lower & shadow-side first, upper/lit side last
        cl.sort_by(|a, b| {
            let ka = a.c[1] * 1.0 - (a.c[0] - cc[0]) * lit.l2[0] * 0.6;
            let kb = b.c[1] * 1.0 - (b.c[0] - cc[0]) * lit.l2[0] * 0.6;
            kb.partial_cmp(&ka).unwrap()
        });
        let tw = (width * 0.07).max(2.0 * u);
        let top = cc[1] + cr[1] * 0.1;
        let mut branches = vec![];
        if trunk_frac > 0.05 {
            for k in 0..3 {
                let c = &cl[cl.len() - 1 - k * 2 % cl.len()];
                let sy = top + (base - top) * rng.range(0.0, 0.25);
                branches.push(([x, sy], [c.c[0], c.c[1] + c.r * 0.3], tw * 0.45, tw * 0.15));
            }
        }
        let pad = cr[0].max(cr[1]) * 0.25 + 4.0;
        let bb = [cc[0] - cr[0] * 1.6 - pad, cc[1] - cr[1] * 1.6 - pad, cc[0] + cr[0] * 1.6 + pad, base.max(cc[1] + cr[1] * 1.6) + 2.0];
        let leaf_lit = leaf.mix(Rgb::new(1.0, 0.93, 0.45), 0.45);
        Crown { x, base, top, tw, bend: rng.range(-0.5, 0.5) * tw, branches, cl, cc, cr, leaf, leaf_dark, leaf_lit, bark, lit, seed: rng.next() as u32, u, bb, sil: 0.0, sil_col: Rgb::BLACK, has_trunk: trunk_frac > 0.05 }
    }
    pub fn silhouette(mut self, col: Rgb, amount: f32) -> Self {
        self.sil = amount;
        self.sil_col = col;
        self
    }

    fn cluster_sd(&self, c: &Cluster, x: f32, y: f32) -> (f32, f32, f32, f32) {
        let dx = x - c.c[0];
        let dy = y - c.c[1];
        let d = (dx * dx + dy * dy).sqrt();
        let th = dy.atan2(dx);
        let lobe = (c.lobes * th * 0.5 + c.phase).cos().abs().powf(0.6);
        let wob = noise(th.cos() * 2.0 + c.c[0] * 0.01, th.sin() * 2.0 + c.c[1] * 0.01, self.seed);
        let leafy = noise(th * c.lobes * 1.7, c.c[1] * 0.01, self.seed ^ 3);
        let re = c.r * (0.88 + 0.1 * lobe + 0.06 * wob + 0.035 * leafy);
        (d - re, d, re, th)
    }
}

impl Obj for Crown {
    fn bbox(&self) -> [f32; 4] {
        self.bb
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let lit = &self.lit;
        let u = self.u;
        let mut out: Px = [0.0; 4];
        // trunk
        if self.has_trunk && y > self.top - self.tw && y < self.base + 1.0 {
            let t = clamp01((y - self.top) / (self.base - self.top).max(1.0));
            let flare = self.tw * 0.9 * (-(self.base - y) / (self.tw * 1.4)).exp();
            let hw = self.tw * (0.55 + 0.45 * t) + flare;
            let cx = self.x + self.bend * (1.0 - t) * (1.0 - t) * 2.0;
            let sd = (x - cx).abs() - hw;
            let mut a = cov(sd).min(cov(y - self.base));
            let mut uu = ((x - cx) / hw).clamp(-1.0, 1.0);
            let mut sdb = 1e9f32;
            for b in &self.branches {
                let s = sdf::taper(x, y, b.0[0], b.0[1], b.1[0], b.1[1], b.2, b.3);
                if s < sdb {
                    sdb = s;
                }
            }
            if sdb < sd {
                a = a.max(cov(sdb));
                uu = 0.0;
            }
            if a > 0.0 {
                let n = norm3([uu, -0.1, (1.0 - uu * uu).max(0.0).sqrt()]);
                let streak = fbm((x - cx) / (2.5 * u), y / (40.0 * u), self.seed ^ 5, 3, 0.5);
                let alb = self.bark.scale(0.85 + 0.25 * streak);
                let under = smoothstep(self.cc[1] + self.cr[1] * 0.2, self.cc[1] + self.cr[1] * 1.3, y);
                let ao = (0.45 + 0.55 * under) * (1.0 - 0.25 * (-(self.base - y) / (3.0 * u)).exp() * lit.ao);
                let c = lit.shade(alb, n, ao, 0.4 + 0.6 * under);
                out = super::px(c, a);
            }
        }
        // foliage clusters back-to-front
        let ncl = self.cl.len();
        for i in 0..ncl {
            let c = &self.cl[i];
            if (x - c.c[0]).abs() > c.r * 1.3 || (y - c.c[1]).abs() > c.r * 1.3 {
                continue;
            }
            let (sd, d, re, _) = self.cluster_sd(c, x, y);
            let a = cov(sd);
            if a <= 0.0 {
                continue;
            }
            let rho = (d / re).min(1.0);
            let (lx, ly) = if d > 1e-4 { ((x - c.c[0]) / d * rho, (y - c.c[1]) / d * rho) } else { (0.0, 0.0) };
            let nl = [lx, ly, (1.0 - rho * rho).max(0.0).sqrt()];
            let qx = ((x - self.cc[0]) / self.cr[0]).clamp(-1.2, 1.2);
            let qy = ((y - self.cc[1]) / self.cr[1]).clamp(-1.2, 1.2);
            let q2 = (qx * qx + qy * qy).min(1.0);
            let nc = [qx.clamp(-1.0, 1.0), qy.clamp(-1.0, 1.0), (1.0 - q2).sqrt()];
            let n = norm3([nl[0] * 0.45 + nc[0] * 0.75, nl[1] * 0.45 + nc[1] * 0.75, nl[2] * 0.45 + nc[2] * 0.75]);
            // soft shadow cast by clusters in front (painted later) towards the light
            let mut vis = 1.0f32;
            for j in i + 1..ncl {
                let cj = &self.cl[j];
                let sx = x + lit.l2[0] * cj.r * 0.45;
                let sy = y + lit.l2[1] * cj.r * 0.45;
                let (sdj, _, _, _) = self.cluster_sd(cj, sx, sy);
                vis = vis.min(0.35 + 0.65 * smoothstep(-cj.r * 0.3, cj.r * 0.1, sdj));
            }
            // occlusion: deeper inside the crown and towards its underside
            let ao = (1.0 - 0.38 * smoothstep(-0.3, 1.0, qy) * lit.ao) * (0.8 + 0.2 * rho.powi(2)) * (0.75 + 0.25 * smoothstep(-c.r * 0.6, 0.0, sd));
            // leaf texture: small cells, brighter on the lit side only
            let (f1, f2, id) = voronoi_p(x / (5.5 * u), y / (4.5 * u), self.seed ^ 77, 1 << 14, 0.9);
            let cell = (id & 255) as f32 / 255.0;
            let edge = smoothstep(0.0, 0.18, f2 - f1);
            let mut alb = self.leaf.mix(self.leaf_dark, 0.25 * (1.0 - nc[2]) + 0.1 * cell);
            let ndl = dot3(n, lit.l);
            alb = alb.mix(self.leaf_lit, clamp01(ndl * vis) * 0.6 * (0.6 + 0.4 * cell));
            alb = alb.scale(0.9 + 0.1 * edge + 0.06 * (cell - 0.5));
            let mut col = lit.shade(alb, n, ao, vis);
            // rim light on the crown's lit outline
            let rim_e = smoothstep(-6.0 * u, 0.0, sd) * smoothstep(0.55, 1.0, q2.sqrt());
            col = col.add(lit.color.mul(self.leaf_lit).scale(lit.rim_light(nc, rim_e) * vis * 0.9));
            if self.sil > 0.0 {
                col = col.lerp(self.sil_col, self.sil);
            }
            out = over(out, super::px(col, a));
        }
        if out[3] <= 0.0 {
            None
        } else {
            Some(out)
        }
    }
}

/// Conifer: stacked drooping tiers, each shaded as a cone, upper tiers shadowing lower ones.
pub struct Conifer {
    x: f32,
    base: f32,
    tiers: Vec<(Vec<[f32; 2]>, f32, f32, f32)>, // polygon, top y, bottom y, half width
    tw: f32,
    leaf: Rgb,
    leaf_lit: Rgb,
    bark: Rgb,
    lit: Lit,
    bb: [f32; 4],
    u: f32,
}
impl Conifer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(rng: &mut Rng, x: f32, base: f32, height: f32, width: f32, leaf: Rgb, bark: Rgb, lit: Lit, u: f32) -> Conifer {
        let n = 5 + rng.int(3);
        let top = base - height;
        let trunk_vis = height * 0.08;
        let bottom = base - trunk_vis;
        let span = bottom - top;
        let step = span / (n as f32 + 0.6);
        let th = step * 1.9;
        let mut tiers = vec![];
        for i in 0..n {
            let fi = i as f32 / (n - 1).max(1) as f32; // 0 bottom .. 1 top
            let by = bottom - i as f32 * step;
            let ty = if i == n - 1 { top } else { (by - th).max(top) };
            let hw = width * 0.5 * (1.0 - fi * 0.72) * rng.range(0.92, 1.06);
            let tips = (3 + (hw / (7.0 * u)) as usize).min(7);
            let mut poly = vec![[x + rng.range(-0.6, 0.6) * u, ty]];
            for k in 0..=tips * 2 {
                let f = k as f32 / (tips * 2) as f32; // 0 right .. 1 left
                let px_ = x + hw * (1.0 - 2.0 * f);
                let sag = (1.0 - (2.0 * f - 1.0).powi(2)) * (by - ty) * 0.06;
                let py_ = if k % 2 == 0 { by + sag } else { by + sag - (by - ty) * rng.range(0.1, 0.18) };
                poly.push([px_, py_]);
            }
            tiers.push((poly, ty, by, hw));
        }
        let bb = [x - width * 0.6, top - 2.0, x + width * 0.6, base + 2.0];
        Conifer { x, base, tiers, tw: (width * 0.05).max(1.5 * u), leaf, leaf_lit: leaf.mix(Rgb::new(1.0, 0.95, 0.55), 0.4), bark, lit, bb, u }
    }
}
impl Obj for Conifer {
    fn bbox(&self) -> [f32; 4] {
        self.bb
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let lit = &self.lit;
        let mut out: Px = [0.0; 4];
        let sd = (x - self.x).abs() - self.tw;
        let a = cov(sd).min(cov(y - self.base)).min(cov(self.bb[1] + (self.base - self.bb[1]) * 0.45 - y));
        if a > 0.0 {
            let uu = ((x - self.x) / self.tw).clamp(-1.0, 1.0);
            let c = lit.shade(self.bark, norm3([uu, 0.0, 1.0 - uu.abs()]), 0.6, 0.5);
            out = super::px(c, a);
        }
        for (i, (poly, ty, by, hw)) in self.tiers.iter().enumerate() {
            if y < ty - 2.0 || y > by + 2.0 {
                continue;
            }
            let s = sdf::poly(x, y, poly);
            let a = cov(s);
            if a <= 0.0 {
                continue;
            }
            let v = clamp01((y - ty) / (by - ty).max(1.0));
            let hwy = (hw * v).max(1.0);
            let uu = ((x - self.x) / hwy).clamp(-1.0, 1.0);
            let n = norm3([uu * 1.1, -0.3 + v * 0.35, (1.0 - uu * uu).max(0.05).sqrt() * 0.8]);
            // shadow from the tier above on the top of this tier
            let shade_top = if i + 1 < self.tiers.len() { 0.55 + 0.45 * smoothstep(0.0, 0.45, v) } else { 1.0 };
            let ao = shade_top * (0.85 + 0.15 * v);
            let ndl = dot3(n, lit.l);
            let alb = self.leaf.mix(self.leaf_lit, clamp01(ndl) * 0.4);
            let mut col = lit.shade(alb, n, ao, shade_top);
            let rim_e = smoothstep(-3.0 * self.u, 0.0, s);
            col = col.add(lit.color.mul(self.leaf_lit).scale(lit.rim_light(n, rim_e) * 0.8));
            out = over(out, super::px(col, a));
        }
        if out[3] > 0.0 {
            Some(out)
        } else {
            None
        }
    }
}

/// Faceted rock: convex silhouette split into planar facets, each lit by its own normal, with
/// catch-light bevels on facet edges, moss on up-facing facets and contact darkening at the base.
pub struct Rock {
    pts: Vec<[f32; 2]>,
    seeds: Vec<([f32; 2], [f32; 3])>,
    base: f32,
    hgt: f32,
    albedo: Rgb,
    moss: Option<Rgb>,
    lit: Lit,
    pl: Arc<Vec<PointLight>>,
    bb: [f32; 4],
    u: f32,
    w: f32,
    tile: bool,
    seed: u32,
    sil: f32,
    sil_col: Rgb,
}
impl Rock {
    #[allow(clippy::too_many_arguments)]
    pub fn new(rng: &mut Rng, cx: f32, base: f32, rw: f32, rh: f32, albedo: Rgb, moss: Option<Rgb>, lit: Lit, pl: Arc<Vec<PointLight>>, u: f32, w: f32, tile: bool) -> Rock {
        let k = 7 + rng.int(4);
        let cy = base - rh * 0.55;
        let mut pts = vec![];
        for i in 0..k {
            let a = std::f32::consts::TAU * (i as f32 + rng.range(-0.3, 0.3)) / k as f32;
            let r = rng.range(0.8, 1.05);
            let mut p = [cx + a.cos() * rw * r, cy + a.sin() * rh * 0.6 * r];
            if a.sin() < 0.0 {
                p[1] = cy + a.sin() * rh * 0.55 * r * rng.range(0.85, 1.15);
            }
            p[1] = p[1].min(base + rh * 0.04);
            pts.push(p);
        }
        // facets: seeds inside, normal points outwards from the rock centre and a bit up
        let mut seeds = vec![];
        let nf = 4 + rng.int(4);
        for i in 0..nf {
            let a = std::f32::consts::TAU * (i as f32 + rng.range(0.0, 0.6)) / nf as f32;
            let r = rng.range(0.25, 0.75);
            let p = [cx + a.cos() * rw * r, cy + a.sin() * rh * 0.5 * r];
            let n = norm3([a.cos() * rng.range(0.5, 0.95), a.sin() * 0.7 - 0.35, rng.range(0.55, 0.9)]);
            seeds.push((p, n));
        }
        seeds.push(([cx, cy], norm3([rng.range(-0.15, 0.15), -0.3, 1.0])));
        let bb = [cx - rw * 1.1 - 2.0, cy - rh * 0.7 - 2.0, cx + rw * 1.1 + 2.0, base + rh * 0.1 + 2.0];
        Rock { pts, seeds, base, hgt: rh, albedo, moss, lit, pl, bb, u, w, tile, seed: rng.next() as u32, sil: 0.0, sil_col: Rgb::BLACK }
    }
    pub fn silhouette(mut self, col: Rgb, amount: f32) -> Self {
        self.sil = amount;
        self.sil_col = col;
        self
    }
}
impl Obj for Rock {
    fn bbox(&self) -> [f32; 4] {
        self.bb
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let s = sdf::poly(x, y, &self.pts);
        let a = cov(s);
        if a <= 0.0 {
            return None;
        }
        let (mut d1, mut d2) = (f32::MAX, f32::MAX);
        let (mut n1, mut n2) = ([0.0; 3], [0.0; 3]);
        for (p, n) in &self.seeds {
            let d = ((x - p[0]).powi(2) + (y - p[1]).powi(2) * 1.6).sqrt();
            if d < d1 {
                d2 = d1;
                n2 = n1;
                d1 = d;
                n1 = *n;
            } else if d < d2 {
                d2 = d;
                n2 = *n;
            }
        }
        let gap = d2 - d1;
        let bl = smoothstep(0.0, 1.6 * self.u, gap);
        let n = norm3(mix3(mix3(n1, n2, 0.5), n1, bl));
        let edge = 1.0 - smoothstep(0.0, 1.4 * self.u, gap);
        let ndl = dot3(n, self.lit.l);
        let grain = fbm(x / (6.0 * self.u), y / (6.0 * self.u), self.seed, 3, 0.5);
        let mut alb = self.albedo.scale(0.9 + 0.18 * grain);
        if let Some(m) = self.moss {
            let up = smoothstep(-0.25, -0.6, n[1]) * smoothstep(-0.2, 0.3, grain + 0.15);
            alb = alb.mix(m, up * 0.85);
        }
        let ao = (1.0 - 0.45 * self.lit.ao * smoothstep(self.base - self.hgt * 0.35, self.base, y)) * (0.92 + 0.08 * smoothstep(-4.0 * self.u, 0.0, s).powi(0));
        let mut col = self.lit.shade(alb, n, ao, 1.0);
        col = col.add(alb.mul(point_light(&self.pl, x, y, n, self.w, self.tile)));
        // catch light on facet edges that face the light
        col = col.add(self.lit.color.scale(edge * clamp01(ndl + 0.1) * 0.12));
        let rim_e = smoothstep(-3.0 * self.u, 0.0, s);
        col = col.add(self.lit.color.mul(alb).scale(self.lit.rim_light(n, rim_e) * 0.8));
        if self.sil > 0.0 {
            col = col.lerp(self.sil_col, self.sil);
        }
        Some(super::px(col, a))
    }
}

/// Grass tuft: a fan of tapered, curved blades, dark at the root and lit at the tips.
pub struct Tuft {
    blades: Vec<([f32; 2], [f32; 2], [f32; 2], f32, f32)>, // root, ctrl, tip, width, shade
    dark: Rgb,
    lite: Rgb,
    lit: Lit,
    bb: [f32; 4],
    sil: f32,
    sil_col: Rgb,
}
impl Tuft {
    #[allow(clippy::too_many_arguments)]
    pub fn new(rng: &mut Rng, x: f32, base: f32, h: f32, spread: f32, dark: Rgb, lite: Rgb, lit: Lit, u: f32) -> Tuft {
        let n = 5 + rng.int(6);
        let mut blades = vec![];
        for i in 0..n {
            let f = (i as f32 + 0.5) / n as f32 - 0.5;
            let root = [x + f * spread * 0.5 + rng.range(-1.0, 1.0) * u, base + 1.5 * u];
            let len = h * rng.range(0.55, 1.0) * (1.0 - f.abs() * 0.6);
            let lean = f * 1.4 + rng.range(-0.25, 0.25);
            let tip = [root[0] + lean * len * 0.6, root[1] - len * (1.0 - lean.abs() * 0.25)];
            let ctrl = [root[0] + lean * len * 0.1, root[1] - len * 0.6];
            blades.push((root, ctrl, tip, (h * 0.07).max(1.4 * u) * rng.range(0.8, 1.2), rng.range(0.0, 1.0)));
        }
        blades.sort_by(|a, b| a.4.partial_cmp(&b.4).unwrap());
        let pad = h * 0.1 + 3.0;
        let bb = [x - spread - h * 0.8 - pad, base - h - pad, x + spread + h * 0.8 + pad, base + 3.0 * u];
        Tuft { blades, dark, lite, lit, bb, sil: 0.0, sil_col: Rgb::BLACK }
    }
    pub fn silhouette(mut self, col: Rgb, amount: f32) -> Self {
        self.sil = amount;
        self.sil_col = col;
        self
    }
}
fn qbez(a: [f32; 2], b: [f32; 2], c: [f32; 2], t: f32) -> [f32; 2] {
    let m = 1.0 - t;
    [m * m * a[0] + 2.0 * m * t * b[0] + t * t * c[0], m * m * a[1] + 2.0 * m * t * b[1] + t * t * c[1]]
}
impl Obj for Tuft {
    fn bbox(&self) -> [f32; 4] {
        self.bb
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let mut out: Px = [0.0; 4];
        for (root, ctrl, tip, w, sh) in &self.blades {
            let mut best = (f32::MAX, 0.0f32, 0.0f32);
            let segs = 6;
            let mut prev = *root;
            for k in 1..=segs {
                let t = k as f32 / segs as f32;
                let p = qbez(*root, *ctrl, *tip, t);
                let (d, tt) = sdf::seg(x, y, prev[0], prev[1], p[0], p[1]);
                let tg = (k as f32 - 1.0 + tt) / segs as f32;
                let side = (p[0] - prev[0]) * (y - prev[1]) - (p[1] - prev[1]) * (x - prev[0]);
                if d - w * (1.0 - tg).powf(0.8) < best.0 {
                    best = (d - w * (1.0 - tg).powf(0.8), tg, side.signum());
                }
                prev = p;
            }
            let a = cov(best.0);
            if a <= 0.0 {
                continue;
            }
            let t = best.1;
            let alb = self.dark.mix(self.lite, t.powf(0.8) * (0.7 + 0.3 * sh));
            let n = norm3([best.2 * 0.5 * -self.lit.l2[0].signum(), -0.4, 0.8]);
            let mut col = self.lit.shade(alb, n, 0.55 + 0.45 * t, 0.4 + 0.6 * t);
            if self.sil > 0.0 {
                col = col.lerp(self.sil_col, self.sil);
            }
            out = over(out, super::px(col, a));
        }
        if out[3] > 0.0 {
            Some(out)
        } else {
            None
        }
    }
}

/// Small flower head on a stem.
pub struct Flower {
    x: f32,
    base: f32,
    h: f32,
    r: f32,
    col: Rgb,
    stem: Rgb,
    lit: Lit,
    bb: [f32; 4],
}
impl Obj for Flower {
    fn bbox(&self) -> [f32; 4] {
        self.bb
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let top = self.base - self.h;
        let mut out: Px = [0.0; 4];
        let s = sdf::taper(x, y, self.x, self.base, self.x + self.r * 0.3, top, self.r * 0.18, self.r * 0.12);
        if cov(s) > 0.0 {
            out = super::px(self.lit.shade(self.stem, [0.0, -0.3, 0.95], 0.8, 1.0), cov(s));
        }
        let cx = self.x + self.r * 0.3;
        let d = ((x - cx).powi(2) + (y - top).powi(2)).sqrt();
        let th = (y - top).atan2(x - cx);
        let re = self.r * (0.75 + 0.25 * (th * 5.0).cos().abs().powf(0.5));
        let a = cov(d - re);
        if a > 0.0 {
            let rho = (d / re).min(1.0);
            let n = norm3([(x - cx) / re, (y - top) / re, (1.0 - rho * rho).max(0.0).sqrt() + 0.3]);
            let mut c = self.lit.shade(self.col, n, 1.0, 1.0);
            if d < self.r * 0.28 {
                c = self.lit.shade(Rgb::new(1.0, 0.75, 0.2), n, 1.0, 1.0);
            }
            out = over(out, super::px(c, a));
        }
        if out[3] > 0.0 {
            Some(out)
        } else {
            None
        }
    }
}

/// Crystal cluster: hexagonal shards with a lit face, a shadow face, a bright ridge and an inner
/// glow; in `emit` mode it renders only its emission (fed to bloom and to point lights).
pub struct Crystal {
    shards: Vec<(Vec<[f32; 2]>, [f32; 2], [f32; 2], f32)>, // outline, base, tip, half width
    col: Rgb,
    emit: bool,
    lit: Lit,
    bb: [f32; 4],
    u: f32,
}
impl Crystal {
    #[allow(clippy::too_many_arguments)]
    pub fn new(rng: &mut Rng, x: f32, base: f32, size: f32, up: f32, col: Rgb, lit: Lit, u: f32, emit: bool) -> Crystal {
        let n = 3 + rng.int(4);
        let mut shards = vec![];
        for i in 0..n {
            let f = if n > 1 { i as f32 / (n - 1) as f32 - 0.5 } else { 0.0 };
            let ang = (f * 1.5 + rng.range(-0.2, 0.2)) * up;
            let len = size * rng.range(0.5, 1.0) * (1.0 - f.abs() * 0.7);
            let hw = len * rng.range(0.13, 0.2);
            let b = [x + f * size * 0.5, base + size * 0.04 * up.signum()];
            let dir = [ang.sin(), -ang.cos() * up.signum()];
            let tip = [b[0] + dir[0] * len, b[1] + dir[1] * len];
            let px_ = [-dir[1], dir[0]];
            let sh = len * 0.78;
            let pts = vec![
                [b[0] - px_[0] * hw, b[1] - px_[1] * hw],
                [b[0] - px_[0] * hw + dir[0] * sh, b[1] - px_[1] * hw + dir[1] * sh],
                tip,
                [b[0] + px_[0] * hw + dir[0] * sh, b[1] + px_[1] * hw + dir[1] * sh],
                [b[0] + px_[0] * hw, b[1] + px_[1] * hw],
            ];
            shards.push((pts, b, tip, hw));
        }
        // centre shards drawn last (front)
        shards.sort_by(|a, b| (b.1[0] - x).abs().partial_cmp(&(a.1[0] - x).abs()).unwrap());
        let pad = size * 0.3;
        let bb = [x - size - pad, base.min(base - size * up.signum()) - pad, x + size + pad, base.max(base - size * up.signum()) + pad];
        Crystal { shards, col, emit, lit, bb, u }
    }
}
impl Obj for Crystal {
    fn bbox(&self) -> [f32; 4] {
        self.bb
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let mut out: Px = [0.0; 4];
        for (pts, b, tip, hw) in &self.shards {
            let s = sdf::poly(x, y, pts);
            let a = cov(s);
            if a <= 0.0 {
                continue;
            }
            let dir = [tip[0] - b[0], tip[1] - b[1]];
            let len = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
            let d = [dir[0] / len, dir[1] / len];
            let rel = [x - b[0], y - b[1]];
            let along = clamp01((rel[0] * d[0] + rel[1] * d[1]) / len);
            let across = (rel[0] * -d[1] + rel[1] * d[0]) / hw.max(1.0); // -1..1
            let face_lit = across * -self.lit.l2[0].signum() * -1.0 < 0.0;
            let ridge = 1.0 - smoothstep(0.0, 0.16, across.abs());
            if self.emit {
                let e = 0.35 + 0.65 * along.powf(1.5);
                out = over(out, super::px(self.col.scale(e * (0.7 + 0.3 * ridge)), a));
                continue;
            }
            let core = self.col.scale(0.55 + 0.45 * along);
            let dark = self.col.mix(Rgb::new(0.02, 0.02, 0.08), 0.55);
            let mut c = if face_lit { core } else { dark.mix(core, 0.25 + 0.3 * along) };
            c = c.add(Rgb::splat(1.0).scale(ridge * (0.25 + 0.5 * along)));
            let edge = smoothstep(-1.6 * self.u, 0.0, s);
            c = c.add(self.col.mix(Rgb::WHITE, 0.6).scale(edge * 0.6));
            out = over(out, super::px(c, a));
        }
        if out[3] > 0.0 {
            Some(out)
        } else {
            None
        }
    }
}

/// Stalactite / stalagmite / pillar: lumpy tapered column shaded as a cylinder, lit by point lights.
pub struct Spike {
    x: f32,
    y0: f32,
    y1: f32,
    w0: f32,
    w1: f32,
    albedo: Rgb,
    lit: Lit,
    pl: Arc<Vec<PointLight>>,
    seed: u32,
    u: f32,
    w: f32,
    tile: bool,
    bb: [f32; 4],
    sil: f32,
    sil_col: Rgb,
}
impl Spike {
    #[allow(clippy::too_many_arguments)]
    pub fn new(seed: u32, x: f32, y0: f32, y1: f32, w0: f32, w1: f32, albedo: Rgb, lit: Lit, pl: Arc<Vec<PointLight>>, u: f32, w: f32, tile: bool) -> Spike {
        let m = w0.max(w1) * 1.4 + 3.0;
        Spike { x, y0, y1, w0, w1, albedo, lit, pl, seed, u, w, tile, bb: [x - m, y0.min(y1) - 2.0, x + m, y0.max(y1) + 2.0], sil: 0.0, sil_col: Rgb::BLACK }
    }
    pub fn silhouette(mut self, col: Rgb, amount: f32) -> Self {
        self.sil = amount;
        self.sil_col = col;
        self
    }
}
impl Obj for Spike {
    fn bbox(&self) -> [f32; 4] {
        self.bb
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let (lo, hi) = (self.y0.min(self.y1), self.y0.max(self.y1));
        if y < lo - 1.0 || y > hi + 1.0 {
            return None;
        }
        let t = clamp01((y - self.y0) / (self.y1 - self.y0));
        let lump = 1.0 + 0.12 * noise(y / (26.0 * self.u), self.x * 0.01, self.seed) + 0.025 * noise(y / (7.0 * self.u), 3.0, self.seed);
        let flare = 1.0 + 0.6 * (-(t / 0.08)).exp();
        let hw = (self.w0 + (self.w1 - self.w0) * t.powf(0.75)) * lump * flare;
        let cx = self.x + noise(y / (60.0 * self.u), 1.0, self.seed ^ 9) * self.w0 * 0.25;
        let s = (x - cx).abs() - hw;
        let a = cov(s).min(cov(lo - y)).min(cov(y - hi)).max(0.0);
        let end_cap = if self.y1 > self.y0 { cov(y - self.y1 + 0.0) } else { 1.0 };
        let a = a * if self.y1 > self.y0 { 1.0 - (1.0 - end_cap) * 0.0 } else { 1.0 };
        if a <= 0.0 || hw <= 0.3 {
            return None;
        }
        let uu = ((x - cx) / hw).clamp(-1.0, 1.0);
        // three soft facets across the column read as carved stone
        let q = uu * 1.5;
        let fq = (q + 1.5).floor() - 1.5;
        let uf = ((fq + 0.5 + (smoothstep(0.4, 0.6, q - fq) - 0.5)) / 1.5).clamp(-1.0, 1.0);
        let uu = uu * 0.4 + uf * 0.6;
        let n = norm3([uu, -0.15, (1.0 - uu * uu).max(0.0).sqrt()]);
        let bands = 0.9 + 0.1 * (y / (11.0 * self.u) + noise(x / (10.0 * self.u), y / (30.0 * self.u), self.seed) * 2.0).sin();
        let alb = self.albedo.scale(bands);
        let mut c = self.lit.shade(alb, n, 0.75 + 0.25 * (1.0 - uu.abs()), 1.0);
        c = c.add(alb.mul(point_light(&self.pl, x, y, n, self.w, self.tile)).scale(1.4));
        c = c.add(light_pool(&self.pl, x, y, self.w, self.tile));
        let rim_e = smoothstep(-3.0 * self.u, 0.0, s);
        c = c.add(self.lit.color.mul(alb).scale(self.lit.rim_light(n, rim_e) * 0.8));
        if self.sil > 0.0 {
            c = c.lerp(self.sil_col, self.sil);
        }
        Some(super::px(c, a))
    }
}

/// Mushroom (glowing in caves).
pub struct Mushroom {
    x: f32,
    base: f32,
    h: f32,
    r: f32,
    cap: Rgb,
    stem: Rgb,
    glow: Option<Rgb>,
    emit: bool,
    lit: Lit,
    u: f32,
    bb: [f32; 4],
    lean: f32,
}
impl Obj for Mushroom {
    fn bbox(&self) -> [f32; 4] {
        self.bb
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let top = self.base - self.h;
        let cx = self.x + self.lean * self.h;
        let mut out: Px = [0.0; 4];
        let s = sdf::taper(x, y, self.x, self.base, cx, top, self.r * 0.26, self.r * 0.18);
        if cov(s) > 0.0 && !self.emit {
            let uu = ((x - (self.x + (cx - self.x) * clamp01((self.base - y) / self.h))) / (self.r * 0.24)).clamp(-1.0, 1.0);
            let n = norm3([uu, 0.0, (1.0 - uu * uu).max(0.0).sqrt()]);
            out = super::px(self.lit.shade(self.stem, n, 0.6 + 0.4 * clamp01((y - top) / self.h), 1.0), cov(s));
        }
        // cap: half ellipse with slightly curled rim
        let dy = (y - top) / (self.r * 0.62);
        let dx = (x - cx) / self.r;
        let e = (dx * dx + dy.min(0.0).powi(2)).sqrt();
        let under = dy > 0.0 && dy < 0.28 - dx.abs() * 0.18;
        let inside_d = if dy <= 0.0 { (e - 1.0) * self.r } else if under { (dx.abs() - 1.0) * self.r } else { 1e9 };
        let a = cov(inside_d.max(if dy > 0.0 { (dy - 0.28 + dx.abs() * 0.18) * self.r * 0.62 } else { -1e9 }));
        if a > 0.0 {
            if self.emit {
                if let Some(g) = self.glow {
                    let k = if dy > 0.0 { 1.0 } else { 0.35 + 0.3 * (1.0 + dy) };
                    out = over(out, super::px(g.scale(k), a));
                }
            } else {
                let nz = (1.0 - e.min(1.0).powi(2)).sqrt();
                let n = if dy > 0.0 { [0.0, 0.8, 0.6] } else { norm3([dx, dy, nz]) };
                let spots = voronoi_p(x / (self.r * 0.35), y / (self.r * 0.35), (self.x as u32) ^ 0x51, 1 << 14, 0.8);
                let mut alb = self.cap;
                if spots.0 < 0.22 && dy < -0.15 {
                    alb = alb.mix(Rgb::new(1.0, 0.95, 0.85), 0.8);
                }
                let mut c = self.lit.shade(alb, n, if dy > 0.0 { 0.5 } else { 1.0 }, 1.0);
                if let Some(g) = self.glow {
                    c = c.add(g.scale(if dy > 0.0 { 0.9 } else { 0.25 }));
                }
                let rim_e = smoothstep(0.82, 1.0, e);
                c = c.add(self.lit.color.mul(alb).scale(self.lit.rim_light(n, rim_e)));
                out = over(out, super::px(c, a));
            }
        }
        let _ = self.u;
        if out[3] > 0.0 {
            Some(out)
        } else {
            None
        }
    }
}

/// Glowing mote / spore / firefly.
pub struct Mote {
    x: f32,
    y: f32,
    r: f32,
    col: Rgb,
}
impl Obj for Mote {
    fn bbox(&self) -> [f32; 4] {
        [self.x - self.r * 3.0, self.y - self.r * 3.0, self.x + self.r * 3.0, self.y + self.r * 3.0]
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let d = ((x - self.x).powi(2) + (y - self.y).powi(2)).sqrt();
        let core = cov(d - self.r);
        let halo = (-(d / (self.r * 1.6)).powi(2)).exp() * 0.5;
        let a = (core + halo).min(1.0);
        if a < 0.003 {
            return None;
        }
        Some(super::px(self.col.mix(Rgb::WHITE, core * 0.5), a))
    }
}

// ------------------------------------------------------------------------------------------------
// shadows

/// Cast-shadow footprint of an object standing on the ground.
#[derive(Clone, Copy)]
pub struct Foot {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Paint cast shadows (projected away from the light, softer with distance) and tight contact
/// occlusion into an alpha mask.
fn shadow_mask(env: &Env, feet: &[Foot], cw: usize, ch: usize) -> Canvas {
    let mut m = Canvas::new(cw, ch);
    let dirx = -env.lit.l2[0].signum() * env.lit.l2[0].abs().max(0.15);
    let len_k = env.lit.shadow_len;
    let u = env.u;
    let w = env.w;
    let tile = env.tile;
    m.fill_rows(|y, row| {
        let py = y as f32 + 0.5;
        for f in feet {
            let len = (f.h * len_k * 0.9).max(f.w);
            let th = (f.w * 0.16 + f.h * 0.035).max(3.0 * u);
            if py < f.y - th * 2.5 || py > f.y + th * 3.5 {
                continue;
            }
            let x0 = f.x.min(f.x + dirx * len) - f.w - th * 4.0;
            let x1 = f.x.max(f.x + dirx * len) + f.w + th * 4.0;
            let xs = [x0.floor() as i32, x1.ceil() as i32];
            for xi in xs[0]..xs[1] {
                let xx = if tile { xi.rem_euclid(cw as i32) } else { xi };
                if xx < 0 || xx >= cw as i32 {
                    continue;
                }
                let px = xi as f32 + 0.5;
                let along = (px - f.x) * dirx.signum();
                let t = along / len;
                let vy = py - f.y - th * 0.35;
                // cast shadow: elongated, widening and softening with distance
                let mut a = 0.0f32;
                if t > -0.15 {
                    let tt = t.max(0.0);
                    let sig = th * (0.5 + 1.6 * tt);
                    let wfall = (1.0 - smoothstep(0.55, 1.05, tt)) * smoothstep(-0.15, 0.06, t);
                    a = (-(vy * vy) / (2.0 * sig * sig)).exp() * wfall * (1.0 - 0.55 * tt);
                    let lat = (px - f.x).abs() / (f.w * 0.5 + len * tt + 1.0);
                    a *= 1.0 - smoothstep(0.9, 1.3, lat);
                }
                // contact occlusion right under the object
                let ex = (px - f.x) / (f.w * 0.62 + 2.0 * u);
                let ey = (py - f.y - th * 0.1) / (th * 0.55 + 1.5 * u);
                let c = (1.0 - (ex * ex + ey * ey)).max(0.0).powf(0.7) * env.lit.ao * 1.15;
                let v = (a * env.lit.shadow + c).min(1.0);
                let p = &mut row[xx as usize];
                p[3] = 1.0 - (1.0 - p[3]) * (1.0 - v);
            }
        }
    });
    let _ = w;
    m
}

// ------------------------------------------------------------------------------------------------
// layer renderers

pub fn render(l: &Scenery, ctx: &Ctx, out: &mut Canvas) -> Result<(), String> {
    let lit = ctx.light.resolve(ctx)?;
    let env = Env { w: ctx.w as f32, h: ctx.h as f32, u: ctx.h as f32 / 1080.0, lit, seed: ctx.seed(l.seed, 0x6a3e), tile: l.tile };
    let default_haze = match l.element.as_str() {
        "mountains" => 0.45,
        "treeline" => 0.35,
        _ => l.depth * 0.55,
    };
    let haze = Haze { color: ctx.c(&l.haze_color)?, amount: if l.haze >= 0.0 { l.haze } else { default_haze }, desat: 0.5 };
    let mut emissive: Option<Canvas> = None;
    match l.element.as_str() {
        "mountains" => mountains(l, ctx, &env, out)?,
        "treeline" => treeline(l, ctx, &env, out)?,
        "trees" => trees(l, ctx, &env, out, false)?,
        "ground" => trees(l, ctx, &env, out, true)?,
        "foreground" => foreground(l, ctx, &env, out)?,
        "cave_back" => cave_back(l, ctx, &env, out)?,
        "cave_rocks" | "cave_ground" | "cave_ceiling" => emissive = Some(cave(l, ctx, &env, out)?),
        "motes" => emissive = Some(motes(l, ctx, &env, out)?),
        "clouds" => clouds(l, ctx, &env, out)?,
        e => return Err(format!("unknown scenery element '{}' (clouds, mountains, treeline, trees, ground, foreground, cave_back, cave_rocks, cave_ground, cave_ceiling, motes)", e)),
    }
    // atmospheric perspective + base mist
    if haze.amount > 0.0 || l.mist > 0.0 {
        let base = l.y * env.h;
        let top = base - l.height * env.h;
        let mist = l.mist;
        out.fill_rows(|y, row| {
            let py = y as f32 + 0.5;
            let extra = mist * smoothstep(top, base, py);
            for p in row.iter_mut() {
                if p[3] <= 0.0 {
                    continue;
                }
                let c = Rgb::new(p[0] / p[3], p[1] / p[3], p[2] / p[3]);
                let c = haze.apply(c, extra);
                *p = super::px(c, p[3]);
            }
        });
    }
    if let Some(em) = emissive {
        let g = bloom(&em, 26.0 * env.u, l.glow, l.tile);
        let g = if haze.amount > 0.0 {
            let mut g2 = g;
            for p in g2.px.iter_mut() {
                for k in 0..3 {
                    p[k] *= 1.0 - haze.amount * 0.5;
                }
                p[3] *= 1.0 - haze.amount * 0.5;
            }
            g2
        } else {
            g
        };
        comp(out, &g);
    }
    if l.blur > 0.0 {
        *out = if l.tile { blur_wrap(out, l.blur * env.u) } else { out.blur(l.blur * env.u) };
    }
    Ok(())
}

/// Lit mountain range: big planar faces from the ridge profile, erosion gullies, snow, base mist.
fn mountains(l: &Scenery, ctx: &Ctx, env: &Env, out: &mut Canvas) -> Result<(), String> {
    let rock = ctx.c(&l.rock)?;
    let snow_c = Rgb::new(0.92, 0.95, 1.0);
    let base = l.y * env.h;
    let amp = l.height * env.h;
    let seed = env.seed;
    let w = ctx.w;
    // ridge profile: a few dominant peaks + detail, one hero peak away from the focal clearing
    let mut rng = Rng::new(seed, 1);
    let np = 3 + rng.int(2);
    let mut peaks = vec![];
    for i in 0..np {
        let x = (i as f32 + rng.range(0.15, 0.85)) / np as f32 * env.w;
        let near_focus = env.dx(x, l.focus * env.w).abs() / env.w;
        let hgt = rng.range(0.55, 0.9) * (0.75 + 0.5 * smoothstep(0.05, 0.3, near_focus));
        peaks.push((x, hgt, rng.range(0.16, 0.26) * env.w));
    }
    let prof: Vec<f32> = (0..w)
        .map(|xi| {
            let x = xi as f32 + 0.5;
            let mut v = 0.0f32;
            for (px, ph, pw) in &peaks {
                let d = env.dx(x, *px).abs() / pw;
                let t = (1.0 - d).max(0.0);
                v = v.max(ph * t.powf(1.25));
            }
            let det = env.nx(x, 9.0, 0.3, seed ^ 3, 4) * 0.08 + env.nx(x, 30.0, 0.7, seed ^ 4, 3) * 0.025;
            (v * 0.85 + 0.12 + det).max(0.05)
        })
        .collect();
    // smoothed slope (big planar faces), wrap-aware
    let raw: Vec<f32> = (0..w).map(|x| (prof[(x + 1) % w] - prof[(x + w - 1) % w]) * 0.5 * amp).collect();
    let rad = ((env.w * 0.006) as usize).max(1);
    let slope: Vec<f32> = (0..w)
        .map(|x| {
            let mut a = 0.0;
            for k in 0..=2 * rad {
                a += raw[(x + w + k - rad) % w];
            }
            a / (2 * rad + 1) as f32
        })
        .collect();
    let lit = env.lit;
    let u = env.u;
    out.fill(|xi, yi| {
        let x = xi as f32 + 0.5;
        let y = yi as f32 + 0.5;
        let top = base - prof[xi] * amp;
        let a = cov(top - y);
        if a <= 0.0 {
            return [0.0; 4];
        }
        let d = (y - top) / amp; // depth below the ridge in range heights
        let gully = env.nx(x + d * amp * 0.5, 16.0, d * 1.3, seed ^ 7, 3);
        let fine = env.nx(x, 50.0, d * 3.0, seed ^ 8, 2);
        let face = (-slope[xi] * 1.6).clamp(-1.6, 1.6) * (1.0 - smoothstep(0.0, 1.2, d) * 0.5);
        let s0 = face + gully * 1.1 + fine * 0.15;
        // posterise into clean planes (soft 2px-ish transitions)
        let q = s0 * 2.2;
        let fl = q.floor();
        let s = (fl + smoothstep(0.42, 0.58, q - fl)) / 2.2;
        let n = norm3([-s * 0.75, -0.3 + 0.25 * d.min(1.0), 0.7]);
        let mut alb = rock.scale(0.94 + 0.1 * fine);
        if l.snow > 0.0 {
            let line = l.snow * 0.32 * prof[xi] + 0.05 * gully + 0.02 * fine;
            let k = smoothstep(line + 0.012, line - 0.012, d);
            alb = alb.mix(snow_c, k);
        }
        let mut c = lit.shade(alb, n, 1.0, 1.0);
        let rim_e = smoothstep(3.0 * u, 0.0, y - top);
        c = c.add(lit.color.scale(rim_e * lit.rim * 0.2));
        super::px(c, a)
    });
    Ok(())
}

/// Distant canopy line: overlapping rounded crowns and a few spires, simply lit, hazy.
fn treeline(l: &Scenery, ctx: &Ctx, env: &Env, out: &mut Canvas) -> Result<(), String> {
    let leaf = ctx.c(&l.foliage)?;
    let dark = ctx.c(&l.foliage_dark)?;
    let base = l.y * env.h;
    let hh = l.height * env.h;
    let mut rng = Rng::new(env.seed, 2);
    let mut bumps: Vec<(f32, f32, f32, bool)> = vec![];
    let step = hh * 0.32 * (1.3 - l.density * 0.6);
    let mut x = 0.0;
    while x < env.w {
        let fh = 0.55 + 0.45 * (0.5 + 0.5 * env.nx(x, 4.0, 0.2, env.seed, 3));
        let spire = rng.f() < l.conifers * 0.6;
        let r = hh * rng.range(0.28, 0.42) * fh;
        bumps.push((x, base - hh * fh * rng.range(0.55, 0.8), r, spire));
        x += step * rng.range(0.6, 1.2);
    }
    let lit = env.lit;
    let u = env.u;
    let mut objs: Vec<Box<dyn Obj>> = vec![];
    struct Band {
        base: f32,
        hh: f32,
        col: Rgb,
        lit: Lit,
    }
    impl Obj for Band {
        fn bbox(&self) -> [f32; 4] {
            [-1e5, self.base - self.hh * 0.3, 1e5, 1e5]
        }
        fn eval(&self, _x: f32, y: f32) -> Option<Px> {
            if y < self.base - self.hh * 0.3 {
                return None;
            }
            let c = self.lit.shade(self.col, [0.0, -0.2, 1.0], 0.7, 0.6);
            Some(super::px(c, 1.0))
        }
    }
    struct Bump {
        x: f32,
        y: f32,
        r: f32,
        spire: bool,
        leaf: Rgb,
        dark: Rgb,
        lit: Lit,
        base: f32,
        u: f32,
    }
    impl Obj for Bump {
        fn bbox(&self) -> [f32; 4] {
            let top = if self.spire { self.y - self.r * 2.2 } else { self.y - self.r };
            [self.x - self.r * 1.2, top - 2.0, self.x + self.r * 1.2, self.base + 2.0]
        }
        fn eval(&self, x: f32, y: f32) -> Option<Px> {
            let (a, n) = if self.spire {
                let top = self.y - self.r * 2.2;
                let t = clamp01((y - top) / (self.base - top));
                let hw = self.r * 0.55 * t.powf(0.8) + 0.5;
                let jag = (1.0 + 0.15 * ((y - top) / (5.0 * self.u)).sin().abs()) * hw;
                let a = cov((x - self.x).abs() - jag).min(cov(top - y));
                let uu = ((x - self.x) / jag).clamp(-1.0, 1.0);
                (a, norm3([uu, -0.2, 1.0 - uu.abs() * 0.7]))
            } else {
                let d = ((x - self.x).powi(2) + ((y - self.y) * 1.15).powi(2)).sqrt();
                let th = (y - self.y).atan2(x - self.x);
                let re = self.r * (0.92 + 0.08 * (th * 7.0).cos().abs());
                let a = if y > self.y { cov((x - self.x).abs() - re) } else { cov(d - re) };
                let rho = (d / re).min(1.0);
                let nx = ((x - self.x) / re).clamp(-1.0, 1.0);
                (a, norm3([nx, if y < self.y { (y - self.y) / re } else { 0.2 }, (1.0 - rho * rho).max(0.1).sqrt()]))
            };
            if a <= 0.0 {
                return None;
            }
            let down = clamp01((y - self.y) / (self.base - self.y + 1.0));
            let alb = self.leaf.mix(self.dark, down * 0.8);
            let c = self.lit.shade(alb, n, 1.0 - 0.35 * down, 1.0 - 0.5 * down);
            Some(super::px(c, a))
        }
    }
    objs.push(Box::new(Band { base, hh, col: dark, lit }));
    bumps.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    for (x, y, r, spire) in bumps {
        objs.push(Box::new(Bump { x, y, r, spire, leaf, dark, lit, base: base + 2.0, u }));
    }
    // band fill covers everything below
    draw(out, &objs, env.tile);
    Ok(())
}

/// Ground profile shared by tree and ground layers: undulating, optional raised ledge + pool.
struct GroundProf {
    top: Vec<f32>,
    slope: Vec<f32>,
    water: Option<(f32, f32, f32)>, // x0, x1 (pixels, may wrap), water level
}
fn ground_profile(l: &Scenery, env: &Env, w: usize, ledge: bool) -> GroundProf {
    let base = l.y * env.h;
    let und = env.h * 0.012 * (1.0 + l.depth);
    let mut top: Vec<f32> = (0..w).map(|xi| base + env.nx(xi as f32 + 0.5, 3.0, 0.4, env.seed ^ 21, 3) * und * 2.0).collect();
    let mut water = None;
    if ledge {
        // one raised ledge (a readable platform) on the side opposite the focal point
        let cx = ((l.focus + 0.5).fract()) * env.w;
        let half = env.w * 0.16;
        let rise = env.h * 0.06;
        for (xi, t) in top.iter_mut().enumerate() {
            let d = env.dx(xi as f32 + 0.5, cx).abs();
            let k = smoothstep(half + env.h * 0.09, half - env.h * 0.03, d);
            *t -= rise * k;
        }
    }
    if l.water > 0.0 {
        let cx = l.focus * env.w + env.w * 0.12;
        let half = l.water * env.w * 0.5;
        let lvl = base + env.h * 0.012;
        for (xi, t) in top.iter_mut().enumerate() {
            let d = env.dx(xi as f32 + 0.5, cx).abs();
            let k = smoothstep(half * 1.25, half * 0.45, d);
            *t = *t * (1.0 - k) + (lvl + env.h * 0.06) * k;
        }
        water = Some((cx - half * 0.88, cx + half * 0.88, lvl));
    }
    // light smoothing
    let mut sm = top.clone();
    for _ in 0..2 {
        let src = sm.clone();
        for x in 0..w {
            sm[x] = (src[(x + w - 1) % w] + 2.0 * src[x] + src[(x + 1) % w]) * 0.25;
        }
    }
    let slope = (0..w).map(|x| (sm[(x + 1) % w] - sm[(x + w - 1) % w]) * 0.5).collect();
    GroundProf { top: sm, slope, water }
}

/// Paint the ground band: grass cap with drips and a lit lip, dirt face with strata and pebbles,
/// occlusion under the grass, cliff faces lit by their orientation.
fn paint_ground(l: &Scenery, ctx: &Ctx, env: &Env, gp: &GroundProf, out: &mut Canvas, near: bool) -> Result<(), String> {
    let grass = ctx.c(&l.grass)?;
    let dirt = ctx.c(&l.ground)?;
    let rock = ctx.c(&l.rock)?;
    let lit = env.lit;
    let u = env.u * if near { 1.0 } else { 0.7 };
    let seed = env.seed;
    let gth = 14.0 * u * if near { 2.0 } else { 1.0 };
    out.fill(|xi, yi| {
        let x = xi as f32 + 0.5;
        let y = yi as f32 + 0.5;
        let top = gp.top[xi];
        let d = y - top;
        let a = cov(-d);
        if a <= 0.0 {
            return [0.0; 4];
        }
        let sl = gp.slope[xi];
        let steep = smoothstep(0.6, 1.6, sl.abs());
        // grass thickness with hanging drips
        let drip = env.nx(x, 70.0, 1.1, seed ^ 31, 2).max(0.0).powf(2.0) * 2.2 + (env.nx(x, 220.0, 2.0, seed ^ 33, 1) * 0.5 + 0.5).powf(6.0) * 0.8;
        let th = gth * (0.75 + 0.35 * env.nx(x, 14.0, 0.2, seed ^ 32, 2) + drip) * (1.0 - steep * 0.7);
        let in_grass = d < th;
        let mut c;
        if in_grass {
            let t = clamp01(d / th);
            let n = norm3([sl * 0.6, -0.9 + t * 0.9, 0.45 + t * 0.5]);
            let blades = fbm(x / (2.2 * u), y / (7.0 * u), seed ^ 35, 3, 0.5);
            let alb = grass.scale(1.0 - 0.32 * t + 0.1 * blades).mix(grass.mix(Rgb::new(0.1, 0.25, 0.22), 0.5), t * t * 0.7);
            let edge = smoothstep(-2.5 * u, 0.0, -d);
            c = lit.shade(alb, n, 1.0 - 0.25 * t, 1.0);
            c = c.add(lit.color.mul(grass.mix(Rgb::WHITE, 0.4)).scale(edge * 0.35 * (1.0 - steep)));
            // dark contact line under the grass drips
            let lip = smoothstep(th - 2.0 * u, th, d);
            c = c.scale(1.0 - 0.35 * lip);
        } else if !near {
            // distant forest floor: grassy meadow darkening into the undergrowth
            let dd = d - th;
            let t = clamp01(dd / (env.h * 0.12));
            let mott = fbm(x / (30.0 * u), y / (8.0 * u), seed ^ 44, 3, 0.5);
            let alb = grass.mix(Rgb::new(0.05, 0.16, 0.14), 0.35 + 0.45 * t).scale(0.9 + 0.12 * mott);
            let n = norm3([sl * 0.5, -0.7 + 0.5 * t, 0.7]);
            let ao = 1.0 - 0.35 * (-dd / (8.0 * u)).exp() * lit.ao;
            c = lit.shade(alb, n, ao, 1.0 - 0.4 * t);
        } else {
            let dd = d - th;
            // soil face: soft strata, a few embedded stones, roots of darkness under the grass
            let strata = fbm(x / (140.0 * u), y / (14.0 * u), seed ^ 41, 3, 0.5);
            let band = (y / (22.0 * u) + strata * 2.5).sin() * 0.5 + 0.5;
            let fine = fbm(x / (4.0 * u), y / (4.0 * u), seed ^ 42, 2, 0.5);
            let mut alb = dirt.scale(0.82 + 0.12 * band + 0.1 * strata + 0.05 * fine);
            let (f1, _f2, id) = voronoi_p(x / (34.0 * u), y / (24.0 * u), seed ^ 43, 1 << 14, 0.8);
            let stone = ((id & 0xff) as f32 / 255.0) < 0.025 && dd > 30.0 * u;
            let f1 = f1 + 0.08 * fbm(x / (6.0 * u), y / (6.0 * u), seed ^ 45, 2, 0.5);
            let mut n = norm3([sl * 0.8, 0.12, 1.0]);
            if stone {
                let r = 0.36;
                if f1 < r {
                    let k = (1.0 - f1 / r).sqrt();
                    let tone = ((id >> 8) & 0xff) as f32 / 255.0;
                    alb = rock.mix(dirt, 0.45).scale(0.65 + 0.2 * tone);
                    // stone bulges towards the viewer, lit from the light side
                    let (gx, gy) = (fbm(x / (34.0 * u) + 0.01, y / (24.0 * u), 3, 1, 0.5), 0.0);
                    let _ = gx;
                    n = norm3([-0.25 * (1.0 - k), -0.55 * (1.0 - k) + gy, 0.5 + k]);
                } else if f1 < r + 0.06 {
                    alb = alb.scale(0.62);
                }
            }
            let ao = (1.0 - 0.6 * (-dd / (12.0 * u)).exp() * lit.ao) * (1.0 - 0.5 * smoothstep(0.0, env.h * 0.3, dd));
            c = lit.shade(alb, n, ao, 0.85);
        }
        super::px(c, a)
    });
    Ok(())
}

/// Trees on a ground band (mid layers) or the near ground with rocks, tufts, flowers and a pool.
fn trees(l: &Scenery, ctx: &Ctx, env: &Env, out: &mut Canvas, near: bool) -> Result<(), String> {
    let w = ctx.w;
    let leaf = ctx.c(&l.foliage)?;
    let leaf_d = ctx.c(&l.foliage_dark)?;
    let bark = ctx.c(&l.trunk)?;
    let rock = ctx.c(&l.rock)?;
    let grass = ctx.c(&l.grass)?;
    let accent = ctx.c(&l.accent)?;
    let lit = env.lit;
    let u = env.u;
    let gp = ground_profile(l, env, w, near);
    let gy = |x: f32| -> f32 {
        let xi = (x.rem_euclid(env.w) as usize).min(w - 1);
        gp.top[xi]
    };
    paint_ground(l, ctx, env, &gp, out, near)?;
    let mut rng = Rng::new(env.seed, 3);
    let hh = l.height * env.h;
    let focus = l.focus * env.w;
    let in_water = |x: f32| -> bool {
        if let Some((x0, x1, _)) = gp.water {
            let c = (x0 + x1) * 0.5;
            env.dx(x, c).abs() < (x1 - x0) * 0.5 + hh * 0.08
        } else {
            false
        }
    };
    // composition: density dips to a clearing at the focal point, clusters elsewhere
    let dens = |x: f32| -> f32 {
        let d = env.dx(x, focus).abs() / env.w;
        let clearing = smoothstep(0.06, 0.2, d);
        let groups = 0.55 + 0.45 * env.nx(x, 3.0, 5.5, env.seed ^ 51, 2);
        l.density * clearing * groups * 1.6
    };
    let mut feet = vec![];
    let mut back: Vec<Box<dyn Obj>> = vec![];
    let mut front: Vec<Box<dyn Obj>> = vec![];
    let pl = Arc::new(vec![]);
    if !near {
        // back row: smaller, darker, hazier trees that close the gaps (depth inside one layer)
        let haze_c = ctx.c(&l.haze_color)?;
        let xs = place_along(&mut rng, env.w, hh * 0.22, hh * 0.5, &|x| 0.5 + 0.5 * dens(x));
        for x in xs {
            if in_water(x) {
                continue;
            }
            let mut r2 = Rng::new(rng.next() as u32, 9);
            let height = hh * r2.range(0.5, 0.72);
            let base = gy(x) + 2.0 * u;
            let lv = leaf.mix(leaf_d, 0.45).mix(haze_c, 0.22);
            let ld = leaf_d.mix(haze_c, 0.18);
            if r2.f() < l.conifers {
                let wd = height * r2.range(0.32, 0.4);
                back.push(Box::new(Conifer::new(&mut r2, x, base, height, wd, ld.mix(lv, 0.4), bark.mix(haze_c, 0.3), lit, u)));
            } else {
                let wd = height * r2.range(0.7, 0.95);
                let tf = r2.range(0.15, 0.25);
                back.push(Box::new(Crown::new(&mut r2, x, base, height, wd, tf, lv, ld, bark.mix(haze_c, 0.3), lit, u)));
            }
        }
        let xs = place_along(&mut rng, env.w, hh * 0.32, hh * 0.9, &dens);
        let mut items = vec![];
        for x in xs {
            if in_water(x) {
                continue;
            }
            let s = rng.range(0.7, 1.1);
            let base = gy(x) + 3.0 * u;
            let conifer = rng.f() < l.conifers;
            items.push((x, base, s, conifer, rng.next() as u32));
        }
        // taller trees behind
        items.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
        for (x, base, s, conifer, sd) in items {
            let mut r2 = Rng::new(sd, 7);
            let height = hh * s;
            if conifer {
                let width = height * r2.range(0.34, 0.42);
                back.push(Box::new(Conifer::new(&mut r2, x, base, height, width, leaf_d.mix(leaf, 0.3), bark, lit, u)));
                feet.push(Foot { x, y: base, w: width * 0.5, h: height });
            } else {
                let width = height * r2.range(0.62, 0.9);
                let leaf_v = leaf.mix(leaf_d, r2.range(0.0, 0.25));
                let tf = r2.range(0.2, 0.3);
                back.push(Box::new(Crown::new(&mut r2, x, base, height, width, tf, leaf_v, leaf_d, bark, lit, u)));
                feet.push(Foot { x, y: base, w: width * 0.35, h: height });
            }
        }
        // bushes between trunks
        let xs = place_along(&mut rng, env.w, hh * 0.18, hh * 0.6, &|x| dens(x) * 0.8);
        for x in xs {
            if in_water(x) {
                continue;
            }
            let base = gy(x) + 4.0 * u;
            let bw = hh * rng.range(0.16, 0.26);
            front.push(Box::new(Crown::new(&mut rng, x, base, bw * 0.75, bw, 0.0, leaf.mix(leaf_d, 0.15), leaf_d, bark, lit, u)));
            feet.push(Foot { x, y: base, w: bw * 0.5, h: bw * 0.5 });
        }
    } else {
        // near ground: rocks, bushes, tufts, flowers. Bigger elements framed around the clearing.
        let xs = place_along(&mut rng, env.w, hh * 0.5, hh * 1.6, &|x| dens(x) * 0.9);
        for x in xs {
            if in_water(x) {
                continue;
            }
            let base = gy(x) + 4.0 * u;
            if rng.f() < 0.5 {
                let rw = hh * rng.range(0.1, 0.18);
                let rh = rw * rng.range(0.8, 1.2);
                back.push(Box::new(Rock::new(&mut rng, x, base, rw, rh, rock, Some(grass.scale(0.8)), lit, pl.clone(), u, env.w, env.tile)));
                feet.push(Foot { x, y: base, w: rw * 1.6, h: rh });
            } else {
                let bw = hh * rng.range(0.22, 0.34);
                back.push(Box::new(Crown::new(&mut rng, x, base, bw * 0.7, bw, 0.0, leaf.mix(leaf_d, 0.1), leaf_d, bark, lit, u)));
                feet.push(Foot { x, y: base, w: bw * 0.55, h: bw * 0.5 });
            }
        }
        // half-buried boulders in the soil face (drawn behind the grass objects)
        let soil_top = gp.top.iter().cloned().fold(0.0f32, f32::max);
        let xs = place_along(&mut rng, env.w, hh * 0.9, hh * 2.4, &|x| 0.4 + 0.4 * dens(x));
        let mut embedded: Vec<Box<dyn Obj>> = vec![];
        for x in xs {
            let depth = rng.range(0.25, 0.75) * (env.h - soil_top);
            let base = soil_top + depth + hh * 0.12;
            if base > env.h + hh * 0.1 {
                continue;
            }
            let rw = hh * rng.range(0.1, 0.2);
            let rh_ = rw * rng.range(0.6, 0.9);
            embedded.push(Box::new(Rock::new(&mut rng, x, base, rw, rh_, rock.mix(ctx.c(&l.ground)?, 0.35).scale(0.85), None, lit, pl.clone(), u, env.w, env.tile)));
        }
        {
            let mut emb = Canvas::new(ctx.w, ctx.h);
            draw(&mut emb, &embedded, env.tile);
            // keep only inside the soil, darkened with depth
            for (i, p) in emb.px.iter_mut().enumerate() {
                let y = (i / ctx.w) as f32 + 0.5;
                let xi = i % ctx.w;
                let k = smoothstep(gp.top[xi] + 30.0 * u, gp.top[xi] + 44.0 * u, y);
                let dk = 1.0 - 0.45 * smoothstep(gp.top[xi], env.h, y);
                for c in 0..3 {
                    p[c] *= k * dk;
                }
                p[3] *= k;
            }
            comp(out, &emb);
        }
        // small pebbles
        let xs = place_along(&mut rng, env.w, hh * 0.15, hh * 0.7, &|x| dens(x) * 0.7);
        for x in xs {
            if in_water(x) {
                continue;
            }
            let base = gy(x) + 3.0 * u;
            let rw = hh * rng.range(0.03, 0.055);
            front.push(Box::new(Rock::new(&mut rng, x, base, rw, rw * 0.8, rock.scale(1.05), Some(grass.scale(0.8)), lit, pl.clone(), u, env.w, env.tile)));
            feet.push(Foot { x, y: base, w: rw * 1.5, h: rw * 0.7 });
        }
        // flowers in small groups (accent colour), never everywhere
        let xs = place_along(&mut rng, env.w, hh * 0.04, hh * 1.4, &|x| (dens(x) - 0.25).max(0.0) * (0.5 + 0.5 * env.nx(x, 6.0, 9.0, env.seed ^ 61, 2)));
        for x in xs {
            if in_water(x) {
                continue;
            }
            let base = gy(x) + 2.0 * u;
            let fh = hh * rng.range(0.06, 0.1);
            let r = fh * 0.22;
            let col = if rng.f() < 0.7 { accent } else { Rgb::new(0.95, 0.95, 0.98) };
            front.push(Box::new(Flower { x, base, h: fh, r, col, stem: grass.scale(0.6), lit, bb: [x - r * 2.0, base - fh - r * 2.0, x + r * 2.0 + fh * 0.4, base + 2.0] }));
        }
    }
    // grass tufts along the whole edge (denser near objects, sparse in the clearing)
    let tuft_h = if near { 26.0 } else { 15.0 } * u;
    let xs = place_along(&mut rng, env.w, tuft_h * 0.9, tuft_h * 4.0, &|x| 0.35 + dens(x) * 0.5);
    for x in xs {
        if in_water(x) {
            continue;
        }
        let base = gy(x) + 1.0 * u;
        let th_ = tuft_h * rng.range(0.7, 1.3);
        front.push(Box::new(Tuft::new(&mut rng, x, base, th_, tuft_h * 0.8, grass.scale(0.45).mix(leaf_d, 0.4), grass.mix(Rgb::new(1.0, 0.95, 0.6), 0.35), lit, u)));
    }
    let sm = shadow_mask(env, &feet, ctx.w, ctx.h);
    darken(out, &sm, lit.shadow_color, 1.0);
    let mut layer = Canvas::new(ctx.w, ctx.h);
    draw(&mut layer, &back, env.tile);
    draw(&mut layer, &front, env.tile);
    comp(out, &layer);
    if let Some((x0, x1, lvl)) = gp.water {
        water_pool(l, ctx, env, out, x0, x1, lvl, &gp)?;
    }
    Ok(())
}

/// Water strip: reflection of the layer itself (flipped about the water line, ripple-distorted,
/// darkened by depth and tinted), sky colour where nothing reflects, highlights and shore foam.
#[allow(clippy::too_many_arguments)]
fn water_pool(l: &Scenery, ctx: &Ctx, env: &Env, out: &mut Canvas, x0: f32, x1: f32, lvl: f32, gp: &GroundProf) -> Result<(), String> {
    let wc = ctx.c(&l.water_color)?;
    let sky = ctx.c(&l.haze_color)?;
    let src = out.clone();
    let u = env.u;
    let w = env.w;
    let seed = env.seed;
    let lit = env.lit;
    let cx = (x0 + x1) * 0.5;
    let half = (x1 - x0) * 0.5;
    out.fill_rows(|yi, row| {
        let y = yi as f32 + 0.5;
        if y < lvl - 1.0 {
            return;
        }
        for (xi, p) in row.iter_mut().enumerate() {
            let x = xi as f32 + 0.5;
            let dxc = env.dx(x, cx).abs();
            if dxc > half * 1.2 + 2.0 {
                continue;
            }
            let bottom = gp.top[xi];
            if y > bottom + 1.0 || bottom < lvl {
                continue;
            }
            let a = cov(lvl - y).min(cov(y - bottom));
            if a <= 0.0 {
                continue;
            }
            let depth = clamp01((y - lvl) / (env.h * 0.06));
            let rip = (y / (3.0 * u) + fbm(x / (40.0 * u), y / (6.0 * u), seed ^ 71, 2, 0.5) * 3.0).sin() * (1.5 + depth * 4.0) * u;
            let ry = 2.0 * lvl - y;
            let sx = (x + rip).rem_euclid(w);
            let r = src.sample(sx, ry.max(0.5));
            let ra = r[3];
            let refl = if ra > 0.0 { Rgb::new(r[0] / ra, r[1] / ra, r[2] / ra) } else { sky };
            let refl = sky.lerp(refl, ra * 0.85);
            let mut c = refl.mix(wc, 0.35 + 0.45 * depth).scale(0.85 - 0.25 * depth);
            // horizontal glints, stronger towards the light side, and a bright waterline
            let gl = fbm(x / (60.0 * u), y / (2.2 * u), seed ^ 73, 2, 0.5);
            c = c.add(lit.color.scale(smoothstep(0.35, 0.6, gl) * 0.18 * (1.0 - depth)));
            c = c.add(lit.color.scale(smoothstep(2.5 * u, 0.0, (y - lvl).abs()) * 0.35));
            // foam at the shores
            c = c.add(Rgb::splat(0.5).scale(smoothstep(5.0 * u, 0.0, bottom - y) * 0.5));
            *p = over(*p, super::px(c, a));
        }
    });
    Ok(())
}

/// Foreground framing: dark, blurred plants at the bottom and leafy branches dipping in from the top.
fn foreground(l: &Scenery, ctx: &Ctx, env: &Env, out: &mut Canvas) -> Result<(), String> {
    let leaf = ctx.c(&l.foliage)?;
    let dark = ctx.c(&l.foliage_dark)?;
    let ink = dark.scale(0.25);
    let lit = env.lit;
    let u = env.u;
    let mut rng = Rng::new(env.seed, 9);
    let mut objs: Vec<Box<dyn Obj>> = vec![];
    let focus = l.focus * env.w;
    let base = env.h + 10.0 * u;
    // bottom plants: clumps away from the focal area
    let xs = place_along(&mut rng, env.w, env.h * 0.2, env.h * 0.7, &|x| smoothstep(0.12, 0.3, env.dx(x, focus).abs() / env.w) * l.density * 1.5);
    for x in xs {
        let h = env.h * l.height * rng.range(0.7, 1.2);
        for k in 0..2 {
            let xx = x + (k as f32 - 0.5) * h * 0.3;
            let th_ = h * rng.range(0.6, 1.0);
            objs.push(Box::new(Tuft::new(&mut rng, xx, base, th_, h * 0.7, ink, dark.mix(leaf, 0.2), lit, u).silhouette(ink, 0.55)));
        }
        if rng.f() < 0.0 {
            objs.push(Box::new(Rock::new(&mut rng, x + h * 0.3, base, h * 0.35, h * 0.35, dark.scale(0.6), None, lit, Arc::new(vec![]), u, env.w, env.tile).silhouette(ink, 0.6)));
        }
    }
    draw(out, &objs, env.tile);
    Ok(())
}

/// Cave background: deep gradient, a glowing far chamber at the focal point, and two faint ranks
/// of distant columns catching that glow on their rims.
fn cave_back(l: &Scenery, ctx: &Ctx, env: &Env, out: &mut Canvas) -> Result<(), String> {
    let top = ctx.c(&l.foliage_dark)?; // reuse: darkest tone
    let rock = ctx.c(&l.rock)?;
    let em = ctx.c(&l.emissive)?;
    let haze = ctx.c(&l.haze_color)?;
    let seed = env.seed;
    let focus = l.focus * env.w;
    let (w, h) = (env.w, env.h);
    let u = env.u;
    // two ranks of hanging and rising formations (far = hazier); a few meet as columns
    let mut ranks: Vec<Vec<(f32, f32, f32, f32, f32)>> = vec![];
    let mut rng = Rng::new(seed, 11);
    for r in 0..2 {
        let mut v = vec![];
        let xs = place_along(&mut rng, w, h * 0.1, h * 0.3, &|x| 0.6 + 0.3 * smoothstep(0.02, 0.1, env.dx(x, focus).abs() / w));
        for x in xs {
            let join = false;
            let top_len = if join { 0.55 } else { rng.range(0.12, 0.35) } * h;
            let bot_len = if join { 0.55 } else { rng.range(0.1, 0.3) } * h;
            v.push((x, h * rng.range(0.035, 0.06) * (1.0 + r as f32 * 0.3), top_len, bot_len, rng.f()));
        }
        ranks.push(v);
    }
    out.fill(|xi, yi| {
        let x = xi as f32 + 0.5;
        let y = yi as f32 + 0.5;
        let fy = y / h;
        let dxf = env.dx(x, focus) / h;
        let g = (-(dxf * dxf * 1.6 + (fy - 0.58).powi(2) * 4.0)).exp();
        // distant chamber seen through an irregular opening in the back wall
        let ang = (fy - 0.55).atan2(dxf);
        let edge_n = noise(ang.cos() * 1.8, ang.sin() * 1.8, seed ^ 21) * 0.12 + noise(ang.cos() * 6.0, ang.sin() * 6.0, seed ^ 22) * 0.04;
        let open_d = ((dxf / 0.62).powi(2) + ((fy - 0.52) / 0.42).powi(2)).sqrt() - 1.0 - edge_n;
        let open = smoothstep(0.02, -0.02, open_d);
        let mut c = top.lerp(haze, (smoothstep(0.0, 0.7, fy) * 0.45 + 0.15) * (0.4 + 0.6 * g)).lerp(top, smoothstep(0.85, 1.0, fy) * 0.4);
        c = c.add(em.mix(haze, 0.3).scale(g * g * 0.5 + g * 0.12));
        for (ri, rank) in ranks.iter().enumerate().rev() {
            let k = if ri == 1 { 0.78 } else { 0.55 };
            for (cx, hw0, tl, bl, ph) in rank {
                let ddx = env.dx(x, *cx);
                if ddx.abs() > hw0 * 2.0 {
                    continue;
                }
                let wob = 1.0 + 0.1 * noise(y / (40.0 * u), *cx * 0.01, seed ^ 3);
                // hanging part
                let t1 = clamp01(y / tl);
                let hw1 = if y < *tl { hw0 * (1.0 - t1).powf(0.8) * wob } else { -1.0 };
                // rising part
                let t2 = clamp01((h - y) / bl);
                let hw2 = if y > h - bl { hw0 * 1.3 * (1.0 - t2).powf(0.8) * wob } else { -1.0 };
                let hw = hw1.max(hw2);
                if hw <= 0.0 {
                    continue;
                }
                let a = cov(ddx.abs() - hw);
                if a <= 0.0 {
                    continue;
                }
                let uu = (ddx / hw).clamp(-1.0, 1.0);
                let toward = -(env.dx(x, focus)).signum();
                let rim = smoothstep(0.5, 1.0, uu * toward) * (0.2 + g);
                let col = rock.scale(0.5 + 0.1 * ph).lerp(top.lerp(haze, 0.5), k).add(em.scale(rim * 0.35));
                c = c.lerp(col, a);
            }
        }
        // back wall: large dark slabs, faceted, catching the chamber light on their rims
        let (f1, f2, id) = voronoi_p(x / (h * 0.11), y / (h * 0.085), seed ^ 23, ((w / (h * 0.11)).round() as i32).max(1), 0.85);
        let cell = (id & 255) as f32 / 255.0;
        let crack = smoothstep(0.0, 0.07, f2 - f1);
        let facing = clamp01(0.5 + 0.5 * ((cell * 6.28).cos() * -dxf.signum()));
        let wall = top.lerp(rock.scale(0.55), 0.35 + 0.15 * cell).add(em.mix(haze, 0.5).scale(0.06 * facing * (0.3 + g))).scale(0.78 + 0.22 * crack);
        let rimlit = smoothstep(-0.06, 0.0, open_d) * smoothstep(0.03, 0.0, open_d);
        let wall = wall.add(em.scale(rimlit * 0.25 * (0.4 + g)));
        c = wall.lerp(c, open);
        super::px(c, 1.0)
    });
    Ok(())
}

/// Cave layers: rock columns / floor / ceiling with crystal clusters that glow, bloom and light the
/// rock around them, plus glowing mushrooms on floors.
fn cave(l: &Scenery, ctx: &Ctx, env: &Env, out: &mut Canvas) -> Result<Canvas, String> {
    let rock = ctx.c(&l.rock)?;
    let em = ctx.c(&l.emissive)?;
    let acc = ctx.c(&l.accent)?;
    let dirt = ctx.c(&l.ground)?;
    let lit = env.lit;
    let u = env.u;
    let (w, h) = (env.w, env.h);
    let focus = l.focus * w;
    let mut rng = Rng::new(env.seed, 13);
    let hh = l.height * h;
    let kind = l.element.as_str();
    let mut objs: Vec<Box<dyn Obj>> = vec![];
    let mut emit: Vec<Box<dyn Obj>> = vec![];
    let mut lights = vec![];
    let mut crystals = vec![];
    let dens = |x: f32| -> f32 { l.density * smoothstep(0.05, 0.2, env.dx(x, focus).abs() / w) * (0.6 + 0.4 * env.nx(x, 3.0, 4.0, env.seed ^ 5, 2)) * 1.5 };
    let floor = l.y * h;
    // decide crystal sites first (they are the light sources)
    let site_xs = place_along(&mut rng, w, hh * 0.6, hh * 2.2, &|x| dens(x) * 0.8);
    for x in &site_xs {
        let col = if rng.f() < 0.72 || kind == "cave_ceiling" { em } else { acc };
        let size = hh * rng.range(0.22, 0.4);
        let (by, up) = match kind {
            "cave_ceiling" => (h * 0.05 + env.nx(*x, 3.0, 0.7, env.seed ^ 17, 3) * h * 0.04 - 4.0 * u, -1.0),
            _ => (floor + 3.0 * u, 1.0),
        };
        crystals.push((*x, by, size, up, col, rng.next() as u32));
        lights.push(PointLight { x: *x, y: by - up * size * 0.45, color: col.scale(1.9), radius: size * 3.0 });
    }
    let pl = Arc::new(lights);
    match kind {
        "cave_ground" | "cave_rocks" => {
            // floor band with lit edge (cave_ground) or a row of stalagmite columns (cave_rocks)
            let gp_top: Vec<f32> = (0..ctx.w).map(|xi| floor + env.nx(xi as f32 + 0.5, 4.0, 0.3, env.seed ^ 7, 3) * h * 0.02).collect();
            let gp2 = gp_top.clone();
            let plc = pl.clone();
            let wv = w;
            let tile = env.tile;
            out.fill(|xi, yi| {
                let y = yi as f32 + 0.5;
                let x = xi as f32 + 0.5;
                let d = y - gp2[xi];
                let a = cov(-d);
                if a <= 0.0 {
                    return [0.0; 4];
                }
                let f = fbm(x / (40.0 * u), y / (10.0 * u), 77, 3, 0.5);
                let f2 = fbm(x / (9.0 * u), y / (6.0 * u), 78, 2, 0.5);
                let lip = smoothstep(7.0 * u, 0.0, d);
                let n = norm3([f2 * 0.4, -0.95 * lip + 0.15 * (1.0 - lip), 0.4 + 0.6 * (1.0 - lip)]);
                let alb = dirt.scale(0.8 + 0.25 * f + 0.1 * f2).lerp(rock.scale(0.9), lip * 0.6);
                let ao = 1.0 - 0.6 * smoothstep(0.0, h * 0.3, d);
                let mut c = lit.shade(alb, n, ao, 1.0);
                c = c.add(alb.mul(point_light(&plc, x, y, n, wv, tile)).scale(1.0 - smoothstep(0.0, h * 0.25, d) * 0.7));
                c = c.add(light_pool(&plc, x, y, wv, tile).scale(1.0 - smoothstep(0.0, h * 0.15, d)));
                super::px(c, a)
            });
            if kind == "cave_rocks" {
                let xs = place_along(&mut rng, w, hh * 0.35, hh * 1.1, &dens);
                for x in xs {
                    let top = floor - hh * rng.range(0.35, 0.85);
                    let w0 = hh * rng.range(0.1, 0.17);
                    objs.push(Box::new(Spike::new(rng.next() as u32, x, floor + 4.0 * u, top, w0, w0 * 0.12, rock, lit, pl.clone(), u, w, env.tile)));
                    // hanging partner from the ceiling
                    if rng.f() < 0.7 {
                        let len = hh * rng.range(0.25, 0.55);
                        objs.push(Box::new(Spike::new(rng.next() as u32, x + rng.range(-0.3, 0.3) * w0, -4.0 * u, len, w0 * 1.2, w0 * 0.1, rock, lit, pl.clone(), u, w, env.tile)));
                    }
                }
            } else {
                // boulders and mushrooms on the floor
                let xs = place_along(&mut rng, w, hh * 0.3, hh * 1.2, &dens);
                for x in xs {
                    let base = gp_top[(x.rem_euclid(w) as usize).min(ctx.w - 1)] + 4.0 * u;
                    if rng.f() < 0.55 {
                        let rw = hh * rng.range(0.12, 0.22);
                        let rh_ = rw * rng.range(0.7, 1.1);
                        objs.push(Box::new(Rock::new(&mut rng, x, base, rw, rh_, rock, None, lit, pl.clone(), u, w, env.tile)));
                    } else {
                        for k in 0..(2 + rng.int(3)) {
                            let mh = hh * rng.range(0.08, 0.16);
                            let xx = x + k as f32 * mh * 0.6;
                            let r = mh * rng.range(0.45, 0.6);
                            let m = Mushroom { x: xx, base, h: mh, r, cap: acc.scale(0.6), stem: Rgb::new(0.75, 0.72, 0.8), glow: Some(acc.scale(0.6)), emit: false, lit, u, bb: [xx - r * 1.3, base - mh - r, xx + r * 1.3 + mh * 0.3, base + 2.0], lean: rng.range(-0.15, 0.15) };
                            emit.push(Box::new(Mushroom { emit: true, ..Mushroom { x: xx, base, h: mh, r, cap: acc, stem: acc, glow: Some(acc.scale(0.9)), emit: true, lit, u, bb: m.bb, lean: m.lean } }));
                            objs.push(Box::new(m));
                        }
                    }
                }
                // tufts of pale cave grass
                let xs = place_along(&mut rng, w, hh * 0.08, hh * 0.5, &|x| dens(x) * 0.7);
                for x in xs {
                    let base = gp_top[(x.rem_euclid(w) as usize).min(ctx.w - 1)] + 2.0 * u;
                    let th_ = hh * rng.range(0.06, 0.1);
                    objs.push(Box::new(Tuft::new(&mut rng, x, base, th_, hh * 0.06, dirt.scale(0.5), em.mix(dirt, 0.6), lit, u)));
                }
            }
        }
        "cave_ceiling" => {
            // dark ceiling band with stalactites (foreground framing)
            let band: Vec<f32> = (0..ctx.w).map(|xi| h * 0.06 + env.nx(xi as f32 + 0.5, 3.0, 0.7, env.seed ^ 17, 3) * h * 0.04).collect();
            let plc = pl.clone();
            let tile = env.tile;
            out.fill(|xi, yi| {
                let y = yi as f32 + 0.5;
                let x = xi as f32 + 0.5;
                let a = cov(y - band[xi]);
                if a <= 0.0 {
                    return [0.0; 4];
                }
                let n = [0.0, 0.6, 0.8];
                let c = lit.shade(rock.scale(0.6), n, 0.6, 0.3).add(rock.mul(point_light(&plc, x, y, n, w, tile)));
                super::px(c, a)
            });
            let xs = place_along(&mut rng, w, hh * 0.25, hh * 1.0, &|x| smoothstep(0.08, 0.25, env.dx(x, focus).abs() / w) * l.density * 1.4);
            for x in xs {
                let len = hh * rng.range(0.6, 1.4);
                let w0 = hh * rng.range(0.08, 0.16);
                objs.push(Box::new(Spike::new(rng.next() as u32, x, 0.0, len, w0, w0 * 0.08, rock.scale(0.7), lit, pl.clone(), u, w, env.tile)));
            }
        }
        _ => {}
    }
    for (x, by, size, up, col, sd) in &crystals {
        let mut r1 = Rng::new(*sd, 1);
        let mut r2 = Rng::new(*sd, 1);
        objs.push(Box::new(Crystal::new(&mut r1, *x, *by, *size, *up, *col, lit, u, false)));
        emit.push(Box::new(Crystal::new(&mut r2, *x, *by, *size, *up, *col, lit, u, true)));
    }
    let mut feet = vec![];
    for (x, by, size, up, _, _) in &crystals {
        if *up > 0.0 {
            feet.push(Foot { x: *x, y: *by, w: size * 0.6, h: size * 0.3 });
        }
    }
    if kind != "cave_ceiling" {
        let sm = shadow_mask(env, &feet, ctx.w, ctx.h);
        darken(out, &sm, lit.shadow_color, 0.8);
    }
    let mut layer = Canvas::new(ctx.w, ctx.h);
    draw(&mut layer, &objs, env.tile);
    comp(out, &layer);
    // glow pools on surfaces around crystals
    let mut em_c = Canvas::new(ctx.w, ctx.h);
    draw(&mut em_c, &emit, env.tile);
    Ok(em_c)
}

/// Floating glowing motes (fireflies, spores, dust in light).
fn motes(l: &Scenery, ctx: &Ctx, env: &Env, out: &mut Canvas) -> Result<Canvas, String> {
    let em = ctx.c(&l.emissive)?;
    let mut rng = Rng::new(env.seed, 21);
    let n = (40.0 * l.density * env.w / env.h).round() as usize;
    let mut objs: Vec<Box<dyn Obj>> = vec![];
    let y0 = (l.y - l.height) * env.h;
    let y1 = l.y * env.h;
    for _ in 0..n {
        let x = rng.range(0.0, env.w);
        let y = rng.range(y0, y1);
        let r = env.u * rng.range(1.2, 3.2);
        objs.push(Box::new(Mote { x, y, r, col: em.scale(rng.range(0.6, 1.0)) }));
    }
    draw(out, &objs, env.tile);
    Ok(out.clone())
}

/// Volumetric shafts from the light through gaps in what is already painted.
pub fn shafts(l: &Shafts, ctx: &Ctx, canvas: &Canvas, out: &mut Canvas) -> Result<(), String> {
    let lit = ctx.light.resolve(ctx)?;
    let col = ctx.c(&l.color)?;
    let k = 4usize;
    let (sw, sh) = ((ctx.w / k).max(1), (ctx.h / k).max(1));
    // emission: bright, open sky
    let mut emi = vec![0.0f32; sw * sh];
    for y in 0..sh {
        for x in 0..sw {
            let mut acc = 0.0;
            for j in 0..k {
                for i in 0..k {
                    let p = canvas.get((x * k + i).min(ctx.w - 1), (y * k + j).min(ctx.h - 1));
                    let a = p[3].max(1e-4);
                    let lum = (0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]) / a;
                    acc += smoothstep(l.threshold, l.threshold + 0.35, crate::color::linear_to_srgb(lum.clamp(0.0, 1.0)));
                }
            }
            emi[y * sw + x] = acc / (k * k) as f32;
        }
    }
    let steps = 56;
    let len = l.length * sh as f32;
    let (dx, dy) = (lit.l2[0], lit.l2[1]);
    let seed = ctx.seed(l.seed, 0x5af7);
    let tile = l.tile;
    let mut acc = vec![0.0f32; sw * sh];
    acc.par_chunks_mut(sw).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            let mut s = 0.0;
            let mut wsum = 0.0;
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let fx = x as f32 + dx * len * t;
                let fy = y as f32 + dy * len * t;
                if fy < 0.0 {
                    break;
                }
                let xi = if tile { (fx.round() as i32).rem_euclid(sw as i32) } else { fx.round() as i32 };
                let yi = fy.round() as i32;
                if xi < 0 || xi >= sw as i32 || yi >= sh as i32 {
                    continue;
                }
                let wgt = 1.0 - t;
                s += emi[yi as usize * sw + xi as usize] * wgt;
                wsum += wgt;
            }
            *v = if wsum > 0.0 { s / (steps as f32 * 0.5) } else { 0.0 };
        }
    });
    // beam breakup along the perpendicular axis (constant along the ray direction)
    let per = [-dy, dx];
    let wpx = ctx.w as f32;
    out.fill(|xi, yi| {
        let x = xi as f32 + 0.5;
        let y = yi as f32 + 0.5;
        let sx = (x / k as f32 - 0.5).max(0.0);
        let sy = (y / k as f32 - 0.5).max(0.0);
        let (x0, y0) = (sx.floor() as usize, sy.floor() as usize);
        let (tx, ty) = (sx - x0 as f32, sy - y0 as f32);
        let g = |xx: usize, yy: usize| acc[yy.min(sh - 1) * sw + if tile { xx % sw } else { xx.min(sw - 1) }];
        let v = (g(x0, y0) * (1.0 - tx) + g(x0 + 1, y0) * tx) * (1.0 - ty) + (g(x0, y0 + 1) * (1.0 - tx) + g(x0 + 1, y0 + 1) * tx) * ty;
        // perpendicular coordinate, made periodic for tiling
        let pc = x * per[0] + y * per[1];
        let period = (wpx * per[0].abs()).max(1.0);
        let pf = if tile { pc / period * 14.0 } else { pc / ctx.h as f32 * 9.0 };
        let beam = if tile { fbm_p(pf, 0.5, seed, 3, 0.55, 14, 0) } else { fbm(pf, 0.5, seed, 3, 0.55) };
        let b = 1.0 - l.beams + l.beams * smoothstep(-0.1, 0.45, beam) * 1.3;
        let fy = y / ctx.h as f32;
        let span = smoothstep(l.span[0] - 0.1, l.span[0] + 0.1, fy) * (1.0 - smoothstep(l.span[1] - 0.25, l.span[1], fy));
        let a = clamp01(v * b * span * l.strength);
        super::px(col, a)
    });
    let _ = wpx;
    Ok(())
}

/// Soft cumulus bank: overlapping puffs with a flattened base, lit top / cool shaded underside.
struct Cloud {
    puffs: Vec<([f32; 2], f32)>,
    base: f32,
    cx: f32,
    wd: f32,
    hgt: f32,
    lit_c: Rgb,
    shade_c: Rgb,
    lit: Lit,
    soft: f32,
    bb: [f32; 4],
}
impl Obj for Cloud {
    fn bbox(&self) -> [f32; 4] {
        self.bb
    }
    fn eval(&self, x: f32, y: f32) -> Option<Px> {
        let mut sd = f32::MAX;
        let mut nw = [0.0f32; 3];
        let mut wsum = 0.0;
        for (c, r) in self.puffs.iter() {
            let d = ((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt() - r;
            sd = sdf::smin(sd, d, r * 0.3);
            let wgt = (-(d / (r * 0.18)).max(-8.0)).exp();
            let dx = (x - c[0]) / r;
            let dy = (y - c[1]) / r;
            let rho = (dx * dx + dy * dy).sqrt().min(1.0);
            nw[0] += dx.clamp(-1.0, 1.0) * wgt;
            nw[1] += dy.clamp(-1.0, 1.0) * wgt;
            nw[2] += (1.0 - rho * rho).max(0.0).sqrt() * wgt;
            wsum += wgt;
        }
        sd = sd.max(y - self.base);
        let a = smoothstep(self.soft, -self.soft, sd);
        if a <= 0.002 {
            return None;
        }
        let nl = [nw[0] / wsum, nw[1] / wsum, nw[2] / wsum];
        let qx = ((x - self.cx) / self.wd).clamp(-1.0, 1.0);
        let qy = ((y - (self.base - self.hgt * 0.5)) / self.hgt).clamp(-1.0, 1.0);
        let n = norm3([nl[0] * 0.6 + qx * 0.4, nl[1] * 0.6 + qy * 0.5, nl[2] * 0.6 + 0.4]);
        let ndl = dot3(n, self.lit.l);
        let under = smoothstep(self.base - self.hgt * 0.45, self.base, y);
        let k = clamp01(smoothstep(-0.3, 0.6, ndl) - under * 0.6);
        let mut col = self.shade_c.mix(self.lit_c, k);
        // silver lining on the lit edge
        let edge = smoothstep(-self.soft * 4.0, 0.0, sd);
        col = col.add(self.lit.color.scale(edge * clamp01(ndl) * 0.25));
        Some(super::px(col, a * (0.92 - 0.12 * under)))
    }
}

fn clouds(l: &Scenery, ctx: &Ctx, env: &Env, out: &mut Canvas) -> Result<(), String> {
    let lit_c = ctx.c(&l.foliage)?;
    let shade_c = ctx.c(&l.foliage_dark)?;
    let mut rng = Rng::new(env.seed, 31);
    let hh = l.height * env.h;
    let focus = l.focus * env.w;
    let xs = place_along(&mut rng, env.w, hh * 1.6, hh * 4.0, &|x| l.density * smoothstep(0.1, 0.22, env.dx(x, focus).abs() / env.w) * 1.4);
    let mut objs: Vec<Box<dyn Obj>> = vec![];
    for x in xs {
        let wd = hh * rng.range(1.0, 2.0);
        let hgt = hh * rng.range(0.45, 0.8);
        let base = l.y * env.h + rng.range(-1.0, 1.0) * hh * 0.8;
        let mut puffs = vec![];
        let np = 5 + rng.int(5);
        for i in 0..np {
            let f = (i as f32 + rng.range(0.2, 0.8)) / np as f32;
            let px_ = x - wd + 2.0 * wd * f;
            let mid = 1.0 - (2.0 * f - 1.0).powi(2);
            let r = hgt * (0.35 + 0.55 * mid) * rng.range(0.75, 1.1);
            puffs.push(([px_, base - r * rng.range(0.55, 0.9)], r));
        }
        let pad = hgt + 8.0 * env.u;
        objs.push(Box::new(Cloud { puffs, base, cx: x, wd, hgt, lit_c, shade_c, lit: env.lit, soft: 2.5 * env.u, bb: [x - wd - pad, base - hgt * 2.2 - pad, x + wd + pad, base + 4.0] }));
    }
    draw(out, &objs, env.tile);
    Ok(())
}

pub fn flower(x: f32, base: f32, h: f32, r: f32, col: Rgb, stem: Rgb, lit: Lit) -> Flower {
    Flower { x, base, h, r, col, stem, lit, bb: [x - r * 2.0, base - h - r * 2.0, x + r * 2.0 + h * 0.4, base + 2.0] }
}

#[allow(clippy::too_many_arguments)]
pub fn mushroom(x: f32, base: f32, h: f32, r: f32, cap: Rgb, stem: Rgb, glow: Option<Rgb>, emit: bool, lit: Lit, u: f32, lean: f32) -> Mushroom {
    Mushroom { x, base, h, r, cap, stem, glow, emit, lit, u, bb: [x - r * 1.4, base - h - r, x + r * 1.4 + h * 0.3, base + 2.0], lean }
}

/// Soft cast shadow + contact occlusion for one footprint, as a dark semi-transparent canvas.
pub fn contact_shadow(f: Foot, w: usize, h: usize, lit: &Lit, u: f32) -> Canvas {
    // sprites carry a compact shadow (the long cast shadow belongs to the level, not the sprite)
    let mut l2 = *lit;
    l2.shadow_len = lit.shadow_len.min(0.5);
    let env = Env { w: w as f32, h: h as f32, u, lit: l2, seed: 0, tile: false };
    let f = Foot { h: f.h.min(f.w * 1.2), ..f };
    let m = shadow_mask(&env, &[f], w, h);
    let mut out = Canvas::new(w, h);
    let c = lit.shadow_color.scale(0.6);
    for (o, s) in out.px.iter_mut().zip(m.px.iter()) {
        let a = (s[3] * 0.7).min(0.85);
        *o = super::px(c, a);
    }
    out
}
