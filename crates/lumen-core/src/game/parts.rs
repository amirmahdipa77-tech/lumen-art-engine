//! Lit SDF parts: the renderer behind icons and UI. Every part is a signed-distance shape with a
//! material and a height profile; normals come from the profile, so every part gets real form
//! (bevels, domes, pillows, flat facets) under the one scene light, plus specular, environment
//! reflection for metals, a shared outline, rim light and a soft drop shadow.

use super::*;
use crate::canvas::{Canvas, Px};
use crate::color::Rgb;
use crate::noise::*;

pub type Sdf = Box<dyn Fn(f32, f32) -> f32 + Send + Sync>;

#[derive(Clone, Copy, PartialEq)]
pub enum Profile {
    /// rounded edge of width `bevel`, flat top
    Bevel,
    /// fully rounded, like a cushion / sphere section
    Dome,
    /// flat with a hard chamfer
    Chamfer,
    /// recessed (inverted bevel): engraved / inset
    Inset,
    /// one fixed normal (gem facets)
    Facet([f32; 3]),
    /// cylinder across an axis (angle in radians)
    Cylinder(f32),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tex {
    None,
    /// wood grain along an angle (radians)
    Wood(f32),
    Leather,
    Paper,
    Brushed(f32),
    Bands(f32, f32),
    Sparkle,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Matte,
    Metal,
    Gem,
    Glass,
    Emissive,
}

pub struct Part {
    pub sd: Sdf,
    pub color: Rgb,
    /// darker colour at the bottom of the part (vertical gradient), 0 = off
    pub grad: f32,
    pub kind: Kind,
    pub profile: Profile,
    pub bevel: f32,
    pub spec: f32,
    pub gloss: f32,
    pub tex: Tex,
    pub alpha: f32,
    /// clip to another part (index) — e.g. liquid inside a flask
    pub clip: Option<usize>,
    /// does this part contribute to the shared outline / shadow silhouette
    pub silhouette: bool,
    pub glow: f32,
}

impl Part {
    pub fn new(sd: Sdf, color: Rgb) -> Part {
        Part { sd, color, grad: 0.25, kind: Kind::Matte, profile: Profile::Bevel, bevel: 8.0, spec: 0.25, gloss: 24.0, tex: Tex::None, alpha: 1.0, clip: None, silhouette: true, glow: 0.0 }
    }
    pub fn metal(mut self) -> Part {
        self.kind = Kind::Metal;
        self.spec = 0.9;
        self.gloss = 40.0;
        self
    }
    pub fn gem(mut self) -> Part {
        self.kind = Kind::Gem;
        self.spec = 1.0;
        self.gloss = 60.0;
        self
    }
    pub fn glass(mut self) -> Part {
        self.kind = Kind::Glass;
        self.spec = 1.0;
        self.gloss = 70.0;
        self
    }
    pub fn emissive(mut self, g: f32) -> Part {
        self.kind = Kind::Emissive;
        self.glow = g;
        self
    }
    pub fn profile(mut self, p: Profile, bevel: f32) -> Part {
        self.profile = p;
        self.bevel = bevel;
        self
    }
    pub fn tex(mut self, t: Tex) -> Part {
        self.tex = t;
        self
    }
    pub fn spec(mut self, s: f32, g: f32) -> Part {
        self.spec = s;
        self.gloss = g;
        self
    }
    pub fn grad(mut self, g: f32) -> Part {
        self.grad = g;
        self
    }
    pub fn alpha(mut self, a: f32) -> Part {
        self.alpha = a;
        self
    }
    pub fn clip(mut self, i: usize) -> Part {
        self.clip = Some(i);
        self
    }
    pub fn deco(mut self) -> Part {
        self.silhouette = false;
        self
    }
}

pub struct Style {
    pub outline: f32,
    pub outline_color: Rgb,
    pub shadow: f32,
    pub shadow_offset: f32,
    pub shadow_blur: f32,
    pub rim: f32,
    pub rim_color: Rgb,
    pub sky: Rgb,
    pub ground: Rgb,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            outline: 5.0,
            outline_color: Rgb::from_hex("#1a1426").unwrap(),
            shadow: 0.45,
            shadow_offset: 7.0,
            shadow_blur: 7.0,
            rim: 0.45,
            rim_color: Rgb::from_hex("#9fd8ff").unwrap(),
            sky: Rgb::from_hex("#dfefff").unwrap(),
            ground: Rgb::from_hex("#4a3a33").unwrap(),
        }
    }
}

fn profile_slope(p: Profile, d: f32, b: f32) -> f32 {
    // returns dh/dd (height change per pixel inwards)
    let b = b.max(0.5);
    match p {
        Profile::Bevel => {
            let t = d / b;
            if t >= 1.0 {
                0.0
            } else {
                1.2 * (1.0 - t).powf(1.5)
            }
        }
        Profile::Dome => {
            let t = (d / b).min(1.0);
            let s = 1.0 - t;
            (s / (1.0 - s * s).max(0.02).sqrt()).min(4.0) * 0.6
        }
        Profile::Chamfer => {
            if d < b {
                0.9
            } else {
                0.0
            }
        }
        Profile::Inset => {
            let t = d / b;
            if t >= 1.0 {
                0.0
            } else {
                -0.9 * (1.0 - t)
            }
        }
        _ => 0.0,
    }
}

/// Render parts into a w x h canvas. Coordinates are canvas pixels.
pub fn render(parts: &[Part], w: usize, h: usize, lit: &Lit, st: &Style, seed: u32) -> Canvas {
    // silhouette field for outline + shadow
    let mut sil = Canvas::new(w, h);
    sil.fill(|x, y| {
        let (px_, py_) = (x as f32 + 0.5, y as f32 + 0.5);
        let mut d = f32::MAX;
        for p in parts.iter().filter(|p| p.silhouette) {
            d = d.min((p.sd)(px_, py_));
        }
        [d, 0.0, 0.0, cov(d - st.outline)]
    });
    // drop shadow: silhouette blurred and pushed away from the light
    let mut sh = Canvas::new(w, h);
    for i in 0..sh.px.len() {
        sh.px[i] = [0.0, 0.0, 0.0, sil.px[i][3]];
    }
    let shb = sh.blur(st.shadow_blur);
    let (ox, oy) = (-lit.l2[0] * st.shadow_offset, -lit.l2[1] * st.shadow_offset);
    let mut out = Canvas::new(w, h);
    let oc = st.outline_color;
    out.fill(|x, y| {
        let (px_, py_) = (x as f32 + 0.5, y as f32 + 0.5);
        let s = shb.sample(px_ - ox, py_ - oy)[3] * st.shadow;
        let mut acc: Px = px(st.outline_color.scale(0.0), s);
        let sd_u = sil.px[y * w + x][0];
        acc = over(acc, px(oc, cov(sd_u - st.outline)));
        // supersample parts 2x2 for clean small details
        let mut col_acc = [0.0f32; 4];
        for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let (fx, fy) = (x as f32 + sx, y as f32 + sy);
            let mut a2: Px = [0.0; 4];
            for p in parts.iter() {
                let d = (p.sd)(fx, fy);
                if d > 0.75 {
                    continue;
                }
                let mut a = clamp01(0.5 - d * 2.0) * p.alpha;
                if let Some(ci) = p.clip {
                    a *= clamp01(0.5 - (parts[ci].sd)(fx, fy) * 2.0);
                }
                if a <= 0.0 {
                    continue;
                }
                let c = shade_part(p, fx, fy, d, lit, st, sd_u, seed);
                a2 = over(a2, px(c, a));
            }
            for k in 0..4 {
                col_acc[k] += a2[k] * 0.25;
            }
        }
        over(acc, col_acc)
    });
    out
}

#[allow(clippy::too_many_arguments)]
fn shade_part(p: &Part, x: f32, y: f32, d: f32, lit: &Lit, st: &Style, sd_u: f32, seed: u32) -> Rgb {
    let din = (-d).max(0.0);
    let n = match p.profile {
        Profile::Facet(n) => norm3(n),
        Profile::Cylinder(ang) => {
            // distance across the axis, normalised by local half-width estimate (bevel = half width)
            let (ax, ay) = (ang.cos(), ang.sin());
            let e = 0.75;
            let gx = ((p.sd)(x + e, y) - (p.sd)(x - e, y)) / (2.0 * e);
            let gy = ((p.sd)(x, y + e) - (p.sd)(x, y - e)) / (2.0 * e);
            // component of the outward gradient across the axis
            let across = -gx * ay + gy * ax;
            let k = clamp01(1.0 - din / p.bevel.max(1.0));
            let s = across.signum() * k.sqrt();
            norm3([-ay * s, ax * s, (1.0 - s * s).max(0.05).sqrt()])
        }
        _ => {
            let e = 0.75;
            let gx = ((p.sd)(x + e, y) - (p.sd)(x - e, y)) / (2.0 * e);
            let gy = ((p.sd)(x, y + e) - (p.sd)(x, y - e)) / (2.0 * e);
            let sl = profile_slope(p.profile, din, p.bevel);
            norm3([gx * sl, gy * sl, 1.0])
        }
    };
    // albedo with vertical gradient and texture
    let mut alb = p.color;
    let ndl = dot3(n, lit.l);
    match p.tex {
        Tex::Wood(a) => {
            let (ax, ay) = (a.cos(), a.sin());
            let along = x * ax + y * ay;
            let across = -x * ay + y * ax;
            let g = (across * 0.32 + fbm(along * 0.02, across * 0.08, seed ^ 3, 3, 0.5) * 4.0).sin();
            alb = alb.scale(0.86 + 0.12 * g + 0.06 * fbm(along * 0.1, across * 0.5, seed ^ 4, 2, 0.5));
        }
        Tex::Leather => {
            alb = alb.scale(0.92 + 0.1 * fbm(x * 0.25, y * 0.25, seed ^ 5, 3, 0.5));
        }
        Tex::Paper => {
            alb = alb.scale(0.95 + 0.06 * fbm(x * 0.08, y * 0.08, seed ^ 6, 3, 0.5) + 0.03 * fbm(x * 0.6, y * 0.6, seed ^ 7, 2, 0.5));
        }
        Tex::Brushed(a) => {
            let (ax, ay) = (a.cos(), a.sin());
            let across = -x * ay + y * ax;
            alb = alb.scale(0.96 + 0.05 * fbm(across * 0.9, (x * ax + y * ay) * 0.02, seed ^ 8, 2, 0.5));
        }
        Tex::Bands(a, period) => {
            let (ax, ay) = (a.cos(), a.sin());
            let along = x * ax + y * ay;
            let f = (along / period).fract();
            alb = alb.scale(0.82 + 0.25 * smoothstep(0.0, 0.25, f) * smoothstep(1.0, 0.7, f));
        }
        Tex::Sparkle => {
            let v = rand2((x * 0.25) as i32, (y * 0.25) as i32, seed ^ 9);
            if v > 0.985 {
                alb = alb.mix(Rgb::WHITE, 0.6);
            }
        }
        Tex::None => {}
    }
    let mut c = match p.kind {
        Kind::Matte => lit.shade(alb, n, 1.0 - p.grad * 0.0, 1.0),
        Kind::Metal => {
            // metals: dim diffuse + environment (sky above, ground below) tinted by the metal
            let env = st.ground.lerp(st.sky, clamp01(0.5 - n[1] * 0.9 + 0.1));
            let diff = lit.shade(alb, n, 1.0, 1.0).scale(0.55);
            diff.add(env.mul(alb).scale(0.55))
        }
        Kind::Gem => {
            let body = alb.scale(0.25 + 0.75 * clamp01(ndl * 0.8 + 0.35));
            let inner = alb.mix(Rgb::WHITE, 0.15).scale(0.35 * clamp01(n[1] + 0.4));
            body.add(inner)
        }
        Kind::Glass => {
            let env = st.ground.lerp(st.sky, clamp01(0.5 - n[1] * 0.9));
            alb.scale(0.55).add(env.mul(alb).scale(0.35)).add(Rgb::splat(0.08))
        }
        Kind::Emissive => alb.scale(0.85 + 0.15 * clamp01(ndl)).add(alb.scale(p.glow)),
    };
    // vertical darkening across the part (bbox-free: use world y relative to the part's form)
    if p.grad > 0.0 {
        c = c.scale(1.0 - p.grad * clamp01(n[1] * 0.6 + 0.25) * 0.6);
    }
    // specular (Blinn)
    if p.spec > 0.0 {
        let hv = norm3([lit.l[0], lit.l[1], lit.l[2] + 1.0]);
        let s = clamp01(dot3(n, hv)).powf(p.gloss) * p.spec;
        let tint = if p.kind == Kind::Metal { alb.mix(Rgb::WHITE, 0.55) } else { Rgb::WHITE };
        c = c.add(lit.color.mul(tint).scale(s));
    }
    // rim light on the silhouette edge facing away from the light (cool back light)
    let edge = smoothstep(-6.0, 0.0, sd_u);
    if edge > 0.0 && st.rim > 0.0 {
        let n2 = (n[0] * n[0] + n[1] * n[1]).sqrt().max(1e-4);
        let away = clamp01(-(n[0] * lit.l2[0] + n[1] * lit.l2[1]) / n2);
        c = c.add(st.rim_color.mul(alb.mix(Rgb::WHITE, 0.5)).scale(edge * away * st.rim * 0.6));
    }
    c
}

// ---------- shape helpers (closures) ----------

pub fn circle(cx: f32, cy: f32, r: f32) -> Sdf {
    Box::new(move |x, y| sdf::circle(x, y, cx, cy, r))
}
pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Sdf {
    Box::new(move |x, y| sdf::ellipse(x, y, cx, cy, rx, ry))
}
pub fn rrect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Sdf {
    let (cx, cy, hw, hh) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5, (x1 - x0) * 0.5, (y1 - y0) * 0.5);
    Box::new(move |x, y| sdf::rrect(x, y, cx, cy, hw, hh, r))
}
pub fn poly(pts: Vec<[f32; 2]>) -> Sdf {
    Box::new(move |x, y| sdf::poly(x, y, &pts))
}
pub fn capsule(a: [f32; 2], b: [f32; 2], ra: f32, rb: f32) -> Sdf {
    Box::new(move |x, y| sdf::taper(x, y, a[0], a[1], b[0], b[1], ra, rb))
}
/// rotated rounded rect: centre, half sizes, angle
pub fn rbox(cx: f32, cy: f32, hw: f32, hh: f32, r: f32, ang: f32) -> Sdf {
    let (c, s) = (ang.cos(), ang.sin());
    Box::new(move |x, y| {
        let dx = x - cx;
        let dy = y - cy;
        let lx = dx * c + dy * s;
        let ly = -dx * s + dy * c;
        sdf::rrect(lx, ly, 0.0, 0.0, hw, hh, r)
    })
}
pub fn ring(cx: f32, cy: f32, r: f32, w: f32) -> Sdf {
    Box::new(move |x, y| (sdf::circle(x, y, cx, cy, r)).abs() - w)
}
pub fn sub(a: Sdf, b: Sdf) -> Sdf {
    Box::new(move |x, y| a(x, y).max(-b(x, y)))
}
pub fn union(a: Sdf, b: Sdf) -> Sdf {
    Box::new(move |x, y| a(x, y).min(b(x, y)))
}
pub fn inter(a: Sdf, b: Sdf) -> Sdf {
    Box::new(move |x, y| a(x, y).max(b(x, y)))
}
pub fn smooth_union(a: Sdf, b: Sdf, k: f32) -> Sdf {
    Box::new(move |x, y| sdf::smin(a(x, y), b(x, y), k))
}
pub fn offset(a: Sdf, o: f32) -> Sdf {
    Box::new(move |x, y| a(x, y) + o)
}
pub fn half_below(y0: f32) -> Sdf {
    Box::new(move |_x, y| y0 - y)
}
/// scale a shape authored in a 256-unit design space to a cell of size `cell` at offset (ox, oy)
pub fn place(a: Sdf, k: f32, ox: f32, oy: f32) -> Sdf {
    Box::new(move |x, y| a((x - ox) / k, (y - oy) / k) * k)
}
