//! Game-art toolkit: a shared 2D lighting model plus generators for parallax environments,
//! autotile terrain, top-down tiles, item icons and UI kits. Everything here is deterministic
//! by seed and lit by one consistent light, so every asset of a set belongs together.

pub mod env;
pub mod icons;
pub mod parts;
pub mod sheet;
pub mod terrain;
pub mod topdown;
pub mod ui;

use crate::canvas::{over, Canvas, Px};
use crate::color::Rgb;
use crate::layers2d::Ctx;
use crate::noise::smoothstep;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

fn s(x: &str) -> String {
    x.to_string()
}

/// One directional light (sun or moon) shared by every game layer of a scene.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Light {
    /// direction the light comes FROM, degrees: 90 = straight above, 135 = upper-left, 45 = upper-right
    pub angle: f32,
    /// how frontal the light is for shape shading (0 = pure side light, 90 = flat from the viewer)
    pub elevation: f32,
    pub color: String,
    pub intensity: f32,
    /// sky fill light (lights faces turned up / away from the sun)
    pub ambient: String,
    pub ambient_strength: f32,
    /// light bounced up from the ground into shadow sides
    pub bounce: String,
    pub bounce_strength: f32,
    /// rim light on the lit silhouette edge (0..1)
    pub rim: f32,
    /// opacity of cast shadows on the ground (0..1)
    pub shadow: f32,
    pub shadow_color: String,
    /// length of cast shadows relative to object height (0 = from the light angle)
    pub shadow_length: f32,
    /// contact / ambient occlusion strength (0..1)
    pub ao: f32,
    /// hue-shifted, saturated band where light turns into shadow (0..1)
    pub terminator: f32,
}
impl Default for Light {
    fn default() -> Self {
        Light {
            angle: 125.0,
            elevation: 40.0,
            color: s("#fff1d2"),
            intensity: 1.0,
            ambient: s("#9fc4ff"),
            ambient_strength: 0.38,
            bounce: s("#c9a66b"),
            bounce_strength: 0.12,
            rim: 0.55,
            shadow: 0.55,
            shadow_color: s("#1b2340"),
            shadow_length: 0.0,
            ao: 0.6,
            terminator: 0.35,
        }
    }
}

/// Resolved light, ready for shading.
#[derive(Clone, Copy, Debug)]
pub struct Lit {
    /// unit vector towards the light (x right, y down, z towards the viewer)
    pub l: [f32; 3],
    /// unit 2D direction towards the light in screen space
    pub l2: [f32; 2],
    pub color: Rgb,
    pub ambient: Rgb,
    pub bounce: Rgb,
    pub shadow_color: Rgb,
    pub rim: f32,
    pub shadow: f32,
    pub shadow_len: f32,
    pub ao: f32,
    pub terminator: f32,
}

impl Light {
    pub fn resolve(&self, ctx: &Ctx) -> Result<Lit, String> {
        let a = self.angle.to_radians();
        let e = self.elevation.clamp(0.0, 89.0).to_radians();
        let l2 = [a.cos(), -a.sin()];
        let l = norm3([l2[0] * e.cos(), l2[1] * e.cos(), e.sin()]);
        let alt = a.sin().abs().max(0.15);
        let shadow_len = if self.shadow_length > 0.0 { self.shadow_length } else { (a.cos().abs() / alt).clamp(0.2, 2.5) };
        Ok(Lit {
            l,
            l2,
            color: ctx.c(&self.color)?.scale(self.intensity),
            ambient: ctx.c(&self.ambient)?.scale(self.ambient_strength),
            bounce: ctx.c(&self.bounce)?.scale(self.bounce_strength),
            shadow_color: ctx.c(&self.shadow_color)?,
            rim: self.rim,
            shadow: self.shadow,
            shadow_len,
            ao: self.ao,
            terminator: self.terminator,
        })
    }
}

#[inline]
pub fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}
#[inline]
pub fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
#[inline]
pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

impl Lit {
    /// Stylised physically-motivated shading: wrapped diffuse with a soft terminator, hue-shifted
    /// terminator band, sky ambient from above, ground bounce from below, occlusion.
    pub fn shade(&self, albedo: Rgb, n: [f32; 3], ao: f32, vis: f32) -> Rgb {
        let ndl = dot3(n, self.l);
        let d = smoothstep(-0.12, 0.55, ndl) * (0.35 + 0.65 * clamp01(ndl + 0.2)) * vis;
        let up = clamp01(-n[1] * 0.5 + 0.5);
        let down = clamp01(n[1]);
        let mut light = self.color.scale(d);
        light = light.add(self.ambient.scale(0.45 + 0.55 * up));
        light = light.add(self.bounce.scale(down));
        let mut c = albedo.mul(light).scale(ao);
        if self.terminator > 0.0 {
            // a thin, more saturated band where the form turns away from the light
            let band = (1.0 - ((ndl - 0.05) / 0.22).powi(2)).max(0.0) * vis;
            c = c.add(albedo.saturate(1.6).mul(self.color).scale(band * self.terminator * 0.18 * ao));
        }
        c
    }
    /// Rim light for a pixel near the silhouette: `edge` 1 at the outline, 0 inside.
    pub fn rim_light(&self, n: [f32; 3], edge: f32) -> f32 {
        let n2 = (n[0] * n[0] + n[1] * n[1]).sqrt().max(1e-5);
        let facing = clamp01((n[0] * self.l2[0] + n[1] * self.l2[1]) / n2);
        self.rim * edge * facing.powf(1.5)
    }
}

/// Atmospheric perspective: further layers get lighter, hazier and less saturated.
#[derive(Clone, Copy, Debug)]
pub struct Haze {
    pub color: Rgb,
    pub amount: f32,
    pub desat: f32,
}
impl Haze {
    pub fn none() -> Haze {
        Haze { color: Rgb::WHITE, amount: 0.0, desat: 0.0 }
    }
    #[inline]
    pub fn apply(&self, c: Rgb, extra: f32) -> Rgb {
        let a = clamp01(self.amount + extra);
        if a <= 0.0 {
            return c;
        }
        let c = c.saturate(1.0 - self.desat * a);
        c.lerp(self.color, a)
    }
}

/// Anything that can be evaluated per pixel: returns premultiplied colour (coverage in alpha).
pub trait Obj: Sync + Send {
    fn bbox(&self) -> [f32; 4]; // x0 y0 x1 y1
    fn eval(&self, x: f32, y: f32) -> Option<Px>;
}

/// Paint objects in order. Rows render in parallel; with `wrap_w` objects that cross the left/right
/// edge are repeated so the result tiles horizontally.
pub fn draw(out: &mut Canvas, objs: &[Box<dyn Obj>], wrap: bool) {
    let w = out.w as f32;
    let h = out.h;
    let mut items: Vec<(usize, f32, [f32; 4])> = vec![];
    for (i, o) in objs.iter().enumerate() {
        let b = o.bbox();
        let offs: &[f32] = if wrap { &[-1.0, 0.0, 1.0] } else { &[0.0] };
        for &k in offs {
            let off = k * w;
            if b[2] + off < 0.0 || b[0] + off > w {
                continue;
            }
            items.push((i, off, [b[0] + off, b[1], b[2] + off, b[3]]));
        }
    }
    let ow = out.w;
    out.px.par_chunks_mut(ow).enumerate().for_each(|(y, row)| {
        let py = y as f32 + 0.5;
        for (i, off, b) in &items {
            if py < b[1] - 1.0 || py > b[3] + 1.0 {
                continue;
            }
            let x0 = (b[0].floor().max(0.0)) as usize;
            let x1 = ((b[2].ceil() + 1.0).max(0.0) as usize).min(ow);
            let o = &objs[*i];
            for x in x0..x1 {
                if let Some(p) = o.eval(x as f32 + 0.5 - off, py) {
                    row[x] = over(row[x], p);
                }
            }
        }
    });
    let _ = h;
}

/// Gaussian-ish blur that wraps horizontally (keeps tiling layers seamless).
pub fn blur_wrap(c: &Canvas, radius: f32) -> Canvas {
    if radius < 0.5 {
        return c.clone();
    }
    let pad = ((radius * 3.0).ceil() as usize).min(c.w);
    let mut big = Canvas::new(c.w + 2 * pad, c.h);
    for y in 0..c.h {
        for x in 0..big.w {
            let sx = (x as isize - pad as isize).rem_euclid(c.w as isize) as usize;
            big.px[y * big.w + x] = c.px[y * c.w + sx];
        }
    }
    let b = big.blur(radius);
    let mut out = Canvas::new(c.w, c.h);
    for y in 0..c.h {
        for x in 0..c.w {
            out.px[y * c.w + x] = b.px[y * b.w + x + pad];
        }
    }
    out
}

/// Bloom for emissive content: returns a glow canvas (premultiplied, alpha carries intensity so it
/// survives export on transparency).
pub fn bloom(emissive: &Canvas, radius: f32, strength: f32, wrap: bool) -> Canvas {
    let bl = |c: &Canvas, r: f32| if wrap { blur_wrap(c, r) } else { c.blur(r) };
    let b1 = bl(emissive, radius * 0.35);
    let b2 = bl(emissive, radius);
    let b3 = bl(emissive, radius * 2.6);
    let mut out = Canvas::new(emissive.w, emissive.h);
    for i in 0..out.px.len() {
        let mut p = [0.0f32; 4];
        for k in 0..4 {
            p[k] = (b1.px[i][k] * 0.5 + b2.px[i][k] * 0.35 + b3.px[i][k] * 0.3) * strength;
        }
        // keep colour, encode intensity as alpha (screen-like over any background)
        let a = (p[0].max(p[1]).max(p[2])).min(1.0);
        if a > 1e-5 {
            let k = a / p[0].max(p[1]).max(p[2]).max(1e-5);
            p = [p[0] * k, p[1] * k, p[2] * k, a];
        } else {
            p = [0.0; 4];
        }
        out.px[i] = p;
    }
    out
}

/// Composite `src` over `dst` (both premultiplied).
pub fn comp(dst: &mut Canvas, src: &Canvas) {
    dst.px.par_iter_mut().zip(src.px.par_iter()).for_each(|(d, s)| *d = over(*d, *s));
}

/// Darken `dst` where `mask` has alpha: cast shadows / occlusion tinted towards `color`.
pub fn darken(dst: &mut Canvas, mask: &Canvas, color: Rgb, strength: f32) {
    let m = color.r.max(color.g).max(color.b).max(1e-4);
    let tint = [0.18 + 0.5 * color.r / m, 0.18 + 0.5 * color.g / m, 0.18 + 0.5 * color.b / m];
    dst.px.par_iter_mut().zip(mask.px.par_iter()).for_each(|(d, mk)| {
        let k = clamp01(mk[3] * strength);
        if k > 0.0 && d[3] > 0.0 {
            for c in 0..3 {
                d[c] *= 1.0 - k + k * tint[c];
            }
        }
    });
}

/// Signed distance helpers (negative inside).
pub mod sdf {
    #[inline]
    pub fn circle(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
        ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r
    }
    #[inline]
    pub fn ellipse(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
        // good-enough ellipse distance (scaled circle, corrected by gradient length)
        let dx = (px - cx) / rx;
        let dy = (py - cy) / ry;
        let k = (dx * dx + dy * dy).sqrt();
        let g = ((dx / rx).powi(2) + (dy / ry).powi(2)).sqrt().max(1e-6);
        (k * k - 1.0) / (2.0 * g * k.max(1e-6)).max(1e-6) * 1.0
    }
    #[inline]
    pub fn rrect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
        let r = r.min(hw).min(hh);
        let qx = (px - cx).abs() - hw + r;
        let qy = (py - cy).abs() - hh + r;
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    }
    #[inline]
    pub fn seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> (f32, f32) {
        let (vx, vy) = (bx - ax, by - ay);
        let t = (((px - ax) * vx + (py - ay) * vy) / (vx * vx + vy * vy).max(1e-9)).clamp(0.0, 1.0);
        let (dx, dy) = (px - ax - vx * t, py - ay - vy * t);
        ((dx * dx + dy * dy).sqrt(), t)
    }
    /// tapered capsule from a (radius ra) to b (radius rb)
    #[inline]
    pub fn taper(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, ra: f32, rb: f32) -> f32 {
        let (d, t) = seg(px, py, ax, ay, bx, by);
        d - (ra + (rb - ra) * t)
    }
    /// polygon (any winding), exact
    pub fn poly(px: f32, py: f32, pts: &[[f32; 2]]) -> f32 {
        let n = pts.len();
        let mut d = f32::MAX;
        let mut inside = false;
        let mut j = n - 1;
        for i in 0..n {
            let (a, b) = (pts[j], pts[i]);
            let (dd, _) = seg(px, py, a[0], a[1], b[0], b[1]);
            d = d.min(dd);
            if (b[1] > py) != (a[1] > py) && px < (a[0] - b[0]) * (py - b[1]) / (a[1] - b[1]) + b[0] {
                inside = !inside;
            }
            j = i;
        }
        if inside {
            -d
        } else {
            d
        }
    }
    #[inline]
    pub fn smin(a: f32, b: f32, k: f32) -> f32 {
        let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
        b + (a - b) * h - k * h * (1.0 - h)
    }
}

/// Coverage from a signed distance in pixels (analytic anti-aliasing).
#[inline]
pub fn cov(sd: f32) -> f32 {
    clamp01(0.5 - sd)
}

#[inline]
pub fn px(c: Rgb, a: f32) -> Px {
    [c.r * a, c.g * a, c.b * a, a]
}

/// Seeded random stream.
#[derive(Clone)]
pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u32, salt: u32) -> Rng {
        Rng(((seed as u64) << 32 | salt as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 16_777_216.0
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn int(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Poisson-like placement along a line with composition rules: items keep a minimum gap, density
/// follows `density(x)` (0..1) so there are deliberate clearings and clusters, never uniform clutter.
pub fn place_along(rng: &mut Rng, width: f32, min_gap: f32, max_gap: f32, density: &dyn Fn(f32) -> f32) -> Vec<f32> {
    let mut xs = vec![];
    let mut x = rng.range(0.0, max_gap);
    let mut guard = 0;
    while x < width && guard < 10000 {
        guard += 1;
        let d = clamp01(density(x));
        if d > 0.05 && rng.f() < d.powf(0.7) {
            xs.push(x);
            x += min_gap + (max_gap - min_gap) * (1.0 - d) * rng.f() + rng.range(0.0, min_gap * 0.6);
        } else {
            x += min_gap * 0.5;
        }
    }
    // keep the wrap seam as wide as other gaps
    if xs.len() > 1 {
        let last = *xs.last().unwrap();
        if width - last + xs[0] < min_gap {
            xs.pop();
        }
    }
    xs
}
