//! Semantic 2D layers: each renders into its own premultiplied linear buffer.

use crate::canvas::{over, px_add, px_from, Canvas, Px};
use crate::color::{resolve, Gradient, Rgb};
use crate::noise::*;
use crate::palette::Palette;
use crate::scene::*;

pub struct Ctx<'a> {
    pub w: usize,
    pub h: usize,
    pub pal: &'a Palette,
    pub seed: u32,
    pub preview: bool,
    pub light: crate::game::Light,
}

impl<'a> Ctx<'a> {
    pub fn c(&self, spec: &str) -> Result<Rgb, String> {
        resolve(spec, self.pal)
    }
    pub fn s(&self) -> f32 {
        self.w.min(self.h) as f32
    }
    pub fn grad(&self, stops: &Stops) -> Result<Gradient, String> {
        let mut v = vec![];
        for (t, c) in stops {
            v.push((*t, self.c(c)?));
        }
        if v.is_empty() {
            return Err("gradient needs at least one stop".into());
        }
        Ok(Gradient::new(v))
    }
    pub fn seed(&self, local: u32, salt: u32) -> u32 {
        self.seed.wrapping_mul(0x9e37_79b1).wrapping_add(local.wrapping_mul(7919)).wrapping_add(salt)
    }
}

pub fn render(kind: &LayerKind, ctx: &Ctx, canvas: &Canvas, index: u32) -> Result<Canvas, String> {
    let mut out = Canvas::new(ctx.w, ctx.h);
    match kind {
        LayerKind::Fill(l) => {
            let c = ctx.c(&l.color)?;
            out.fill(|_, _| px_from(c, 1.0));
        }
        LayerKind::Sky(l) => sky(l, ctx, &mut out)?,
        LayerKind::Glow(l) => glow(l, ctx, &mut out)?,
        LayerKind::Sun(l) => sun(l, ctx, &mut out)?,
        LayerKind::Stars(l) => stars(l, ctx, &mut out, index)?,
        LayerKind::Ridge(l) => ridge(l, ctx, &mut out, index)?,
        LayerKind::Water(l) => water(l, ctx, &mut out, canvas, index)?,
        LayerKind::Clouds(l) => clouds(l, ctx, &mut out, index)?,
        LayerKind::Aurora(l) => aurora(l, ctx, &mut out, index)?,
        LayerKind::Fog(l) => fog(l, ctx, &mut out, index)?,
        LayerKind::Grid(l) => grid(l, ctx, &mut out)?,
        LayerKind::Planet(l) => planet(l, ctx, &mut out, index)?,
        LayerKind::Nebula(l) => nebula(l, ctx, &mut out, index)?,
        LayerKind::Forest(l) => forest(l, ctx, &mut out, index)?,
        LayerKind::Shapes(l) => crate::shapes::render(l, ctx, &mut out)?,
        LayerKind::Tileset(l) => crate::tiles::render(l, ctx, &mut out)?,
        LayerKind::Scenery(l) => crate::game::env::render(l, ctx, &mut out)?,
        LayerKind::LightShafts(l) => crate::game::env::shafts(l, ctx, canvas, &mut out)?,
        LayerKind::TerrainTiles(_) | LayerKind::TopdownTiles(_) | LayerKind::Icons(_) | LayerKind::UiKit(_) => {
            out = crate::game::sheet::render(kind, ctx)?.image;
        }
        LayerKind::Render3d(sc) => {
            out = crate::tracer::render(sc, ctx)?;
        }
    }
    Ok(out)
}

fn sky(l: &Sky, ctx: &Ctx, out: &mut Canvas) -> Result<(), String> {
    let g = ctx.grad(&l.stops)?;
    let (a, b) = (l.span[0], l.span[1]);
    let h = ctx.h as f32;
    let rows: Vec<Rgb> = (0..ctx.h)
        .map(|y| g.sample((((y as f32 + 0.5) / h) - a) / (b - a).max(1e-4)))
        .collect();
    out.fill(|_, y| px_from(rows[y], 1.0));
    Ok(())
}

fn glow(l: &Glow, ctx: &Ctx, out: &mut Canvas) -> Result<(), String> {
    let c = ctx.c(&l.color)?;
    let (cx, cy) = (l.x * ctx.w as f32, l.y * ctx.h as f32);
    let r = (l.radius * ctx.s()).max(1.0);
    let sq = l.squash.max(0.05);
    out.fill(|x, y| {
        let dx = (x as f32 + 0.5 - cx) / r;
        let dy = (y as f32 + 0.5 - cy) / (r * sq);
        let d2 = dx * dx + dy * dy;
        let g = l.strength * ((-d2 * 2.2).exp() * 0.7 + 0.3 / (1.0 + d2 * 6.0));
        px_add(c, g)
    });
    Ok(())
}

fn sun(l: &Sun, ctx: &Ctx, out: &mut Canvas) -> Result<(), String> {
    let top = ctx.c(&l.color)?;
    let bot = match &l.color_bottom {
        Some(c) => ctx.c(c)?,
        None => top,
    };
    let gc = ctx.c(&l.glow_color)?;
    let (cx, cy) = (l.x * ctx.w as f32, l.y * ctx.h as f32);
    let r = (l.radius * ctx.s()).max(1.0);
    let moon = l.style == "moon";
    let seed = ctx.seed(0, 0x50);
    out.fill(|x, y| {
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        let dx = px - cx;
        let dy = py - cy;
        let d = (dx * dx + dy * dy).sqrt();
        let mut cov = (r - d + 0.5).clamp(0.0, 1.0);
        let v = ((py - (cy - r)) / (2.0 * r)).clamp(0.0, 1.0);
        let mut col = top.mix(bot, v);
        if l.bands > 0 && v > l.band_start && cov > 0.0 {
            let local = (v - l.band_start) / (1.0 - l.band_start);
            let bh = 2.0 * r * (1.0 - l.band_start) / l.bands as f32;
            let f = (local * l.bands as f32).fract() * bh;
            let gap = bh * (0.08 + 0.55 * local);
            cov *= (f - gap + 0.5).clamp(0.0, 1.0);
        }
        if moon && cov > 0.0 {
            let nx = dx / r;
            let ny = dy / r;
            let z = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
            let crater = fbm(nx * 3.0, ny * 3.0, seed, 4, 0.55);
            let shade = 0.78 + 0.22 * z + crater * 0.12;
            col = col.scale(shade);
        }
        let dd = (d - r).max(0.0) / (r * l.glow.max(0.1));
        let g = l.glow_strength * (0.65 / (1.0 + dd * dd * 18.0) + 0.35 * (-dd * 2.0).exp());
        let mut p = px_from(col, cov);
        let k = g * (1.0 - cov);
        p[0] += gc.r * k;
        p[1] += gc.g * k;
        p[2] += gc.b * k;
        p
    });
    Ok(())
}

fn stars(l: &Stars, ctx: &Ctx, out: &mut Canvas, idx: u32) -> Result<(), String> {
    let base = ctx.c(&l.color)?;
    let warm = ctx.c("@sun").unwrap_or(base);
    let cool = ctx.c("@accent2").unwrap_or(base);
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let y0 = l.y0 * h;
    let y1 = l.y1 * h;
    let count = l.count.min(4000).max(1) as f32;
    let area = w * (y1 - y0).max(1.0);
    let cell = (area / count).sqrt();
    let nx = (w / cell).ceil() as i32;
    let ny = ((y1 - y0) / cell).ceil() as i32;
    let seed = ctx.seed(l.seed, 0x5a + idx);
    let unit = ctx.s() / 1400.0 * l.size;
    for j in 0..ny {
        for i in 0..nx {
            let sx = (i as f32 + rand2(i, j, seed)) * cell;
            let sy = y0 + (j as f32 + rand2(i, j, seed ^ 0xbeef)) * cell;
            if sy > y1 || sx > w {
                continue;
            }
            let b = rand2(i, j, seed ^ 0x1234).powf(3.5);
            let rad = (0.55 + 2.2 * b) * unit;
            let fade = 1.0 - l.fade * smoothstep(y0, y1, sy);
            let tint = rand2(i, j, seed ^ 0x777);
            let col = if tint < 0.15 {
                base.mix(warm, 0.35)
            } else if tint > 0.85 {
                base.mix(cool, 0.35)
            } else {
                base
            };
            let inten = (0.25 + 1.6 * b) * fade;
            splat(out, sx, sy, rad.max(0.45), col, inten);
            if rand2(i, j, seed ^ 0x4242) < l.twinkle && b > 0.25 {
                let len = rad * 9.0;
                for k in 1..(len as i32) {
                    let f = 1.0 - k as f32 / len;
                    let a = inten * 0.35 * f * f;
                    for (ddx, ddy) in [(k as f32, 0.0), (-(k as f32), 0.0), (0.0, k as f32), (0.0, -(k as f32))] {
                        splat(out, sx + ddx, sy + ddy, 0.5, col, a);
                    }
                }
            }
        }
    }
    Ok(())
}

/// Additive gaussian dot.
fn splat(out: &mut Canvas, x: f32, y: f32, r: f32, c: Rgb, k: f32) {
    let rr = (r * 2.5).ceil() as i32 + 1;
    let (xi, yi) = (x as i32, y as i32);
    for j in -rr..=rr {
        for i in -rr..=rr {
            let px = xi + i;
            let py = yi + j;
            if px < 0 || py < 0 || px >= out.w as i32 || py >= out.h as i32 {
                continue;
            }
            let dx = px as f32 + 0.5 - x;
            let dy = py as f32 + 0.5 - y;
            let g = (-(dx * dx + dy * dy) / (r * r)).exp() * k;
            let p = &mut out.px[py as usize * out.w + px as usize];
            p[0] += c.r * g;
            p[1] += c.g * g;
            p[2] += c.b * g;
        }
    }
}

// ---------------- ridge (mountains, hills, dunes, low-poly) ----------------

struct Profile {
    edge: Vec<f32>,
    n: Vec<f32>,
    smooth_slope: Vec<f32>,
}

/// Mountain range silhouette: overlapping asymmetric peaks plus ridged detail.
fn peaks_n(u: f32, seed: u32, period: i32, rough: f32, oct: u32) -> f32 {
    let (cell, ncell) = if period > 0 {
        let n = ((period as f32 / 0.55).round() as i32).max(1);
        (period as f32 / n as f32, n)
    } else {
        (0.55, 0)
    };
    let ci = (u / cell).floor() as i32;
    let mut m = 0.0f32;
    for k in ci - 3..=ci + 3 {
        let kk = if ncell > 0 { k.rem_euclid(ncell) } else { k };
        let xi = (k as f32 + 0.2 + 0.6 * rand2(kk, 1, seed)) * cell;
        let hi = 0.4 + 0.6 * rand2(kk, 2, seed);
        let si = 1.3 + 1.3 * rand2(kk, 3, seed);
        let a = rand2(kk, 4, seed);
        let d = u - xi;
        let v = hi - if d < 0.0 { -d * si * (0.75 + 0.5 * a) } else { d * si * (1.25 - 0.5 * a) };
        m = m.max(v);
    }
    let det = (ridged(u * 4.0, 0.37, seed ^ 0x3c, oct.saturating_sub(1).max(1), 0.5, if period > 0 { period * 4 } else { 0 }) - 0.5) * 0.22 * rough;
    (m + det).clamp(0.0, 1.3)
}

fn ridge_n(l: &Ridge, u: f32, seed: u32, period: i32) -> f32 {
    let oct = l.octaves.clamp(1, 8);
    match l.style.as_str() {
        "jagged" | "lowpoly" => peaks_n(u, seed, period, l.roughness, oct),
        "dunes" => {
            let v = fbm_p(u * 0.7, 3.1, seed, 3, 0.5, period.max(0), 0);
            let ph = u * 1.3 + 0.45 * v;
            let f = ph - ph.floor();
            let rise = 0.72;
            let t = if f < rise { smoothstep(0.0, rise, f) } else { 1.0 - smoothstep(rise, 1.0, f).powf(0.7) };
            let amp = 0.55 + 0.45 * (0.5 + 0.5 * fbm_p(u * 0.35, 7.7, seed ^ 99, 2, 0.5, if period > 0 { (period / 2).max(1) } else { 0 }, 0));
            t * amp
        }
        _ => {
            let g = if l.style == "hills" { l.roughness * 0.6 } else { l.roughness };
            let oct = if l.style == "hills" { oct.min(3) } else { oct };
            (0.5 + 0.85 * fbm_p(u, 0.37, seed, oct, g, period, 0)).clamp(0.0, 1.0)
        }
    }
}

fn ridge_profile(l: &Ridge, ctx: &Ctx, seed: u32) -> Profile {
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let scale = l.scale.max(0.02);
    let period = if l.tile { ((w / h / scale).round() as i32).max(1) } else { 0 };
    let ucoord = |x: f32| -> f32 {
        if l.tile {
            x / w * period as f32
        } else {
            (x - w * 0.5) / h / scale + 17.3
        }
    };
    let peak = |x: f32| -> f32 {
        match &l.peak {
            Some(p) => {
                let dx = (x - p.x * w) / h / p.width.max(0.01);
                if l.style == "jagged" || l.style == "lowpoly" {
                    p.height * (1.0 - dx.abs()).max(0.0).powf(1.15)
                } else {
                    p.height * (-dx * dx).exp()
                }
            }
            None => 0.0,
        }
    };
    let mut n = vec![0.0f32; ctx.w];
    if l.style == "lowpoly" {
        let step = (l.facet.max(0.01) * h * 1.6).max(4.0);
        let nv = (w / step).ceil() as i32 + 2;
        let verts: Vec<(f32, f32)> = (-1..nv)
            .map(|k| {
                let jit = if l.tile && (k <= 0 || k >= nv - 2) { 0.0 } else { (rand2(k, 3, seed) - 0.5) * 0.6 };
                let x = (k as f32 + jit) * step;
                let xx = if l.tile { x.rem_euclid(w) } else { x };
                (x, ridge_n(l, ucoord(xx), seed, period) + peak(x))
            })
            .collect();
        let mut vi = 0;
        for (x, nv_) in n.iter_mut().enumerate() {
            let px = x as f32 + 0.5;
            while vi + 2 < verts.len() && verts[vi + 1].0 < px {
                vi += 1;
            }
            let (a, b) = (verts[vi], verts[vi + 1]);
            let t = ((px - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
            *nv_ = a.1 + (b.1 - a.1) * t;
        }
    } else {
        for (x, v) in n.iter_mut().enumerate() {
            let px = x as f32 + 0.5;
            *v = ridge_n(l, ucoord(px), seed, period) + peak(px);
        }
    }
    let edge: Vec<f32> = n.iter().map(|v| l.y * h - l.amplitude * h * v).collect();
    // slope of a lightly smoothed silhouette: decides which side of each peak faces the light
    let r = ((h * 0.03) as usize).max(1);
    let wn = edge.len();
    let smooth_slope = (0..wn)
        .map(|i| {
            let a = edge[i.saturating_sub(r)];
            let b = edge[(i + r).min(wn - 1)];
            (b - a) / ((i + r).min(wn - 1) - i.saturating_sub(r)).max(1) as f32
        })
        .collect();
    Profile { edge, n, smooth_slope }
}

fn ridge(l: &Ridge, ctx: &Ctx, out: &mut Canvas, idx: u32) -> Result<(), String> {
    let seed = ctx.seed(l.seed, 0x100 + idx * 31);
    let top = ctx.c(&l.color)?;
    let bottom = match &l.color_bottom {
        Some(c) => ctx.c(c)?,
        None => top,
    };
    let haze_c = ctx.c(&l.haze_color)?;
    let mist_c = ctx.c(&l.mist_color)?;
    let rim_c = ctx.c(&l.rim_color)?;
    let shade_c = match &l.shade_color {
        Some(c) => ctx.c(c)?,
        None => ctx.c("@shadow")?,
    };
    let ink = ctx.c("@ink")?;
    let snow = match &l.snow {
        Some(s) => Some((s, ctx.c(&s.color)?)),
        None => None,
    };
    let prof = ridge_profile(l, ctx, seed);
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let dir = if l.light_x * w >= w * 0.5 { 1.0f32 } else { -1.0 };
    let shadow_px = l.shadow_size * h;
    let grad_px = (l.gradient_depth * h).max(1.0);
    let mist_px = (l.mist_depth * h).max(1.0);
    let scale = l.scale.max(0.02);
    let facet = (l.facet.max(0.01) * h).max(3.0);
    let lowpoly = l.style == "lowpoly";
    // 3D light for low-poly facets
    let lv = {
        let v = [dir * 0.75, -0.55, 0.55];
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / n, v[1] / n, v[2] / n]
    };
    let tile_w = w;
    let zf = |x: f32, y: f32| -> f32 {
        // height field used for facet / gully shading
        let (u, v) = if l.tile {
            (x / tile_w * ((w / h / scale).round().max(1.0)), y / h / scale)
        } else {
            ((x - w * 0.5) / h / scale, y / h / scale)
        };
        let p = if l.tile { (w / h / scale).round().max(1.0) as i32 } else { 0 };
        ridged(u * 1.7, v * 2.2 + 5.0, seed ^ 0x77, 4, 0.5, p * 2)
    };
    out.fill(|x, y| {
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        let e = prof.edge[x];
        let xl = x.saturating_sub(1);
        let xr = (x + 1).min(ctx.w - 1);
        let slope = (prof.edge[xr] - prof.edge[xl]) / ((xr - xl).max(1) as f32);
        let depth = py - e;
        let sd = depth / (1.0 + slope * slope).sqrt();
        let cov = (sd + 0.5).clamp(0.0, 1.0);
        if cov <= 0.0 {
            if l.shadow > 0.0 && -depth < shadow_px {
                let t = 1.0 - (-depth / shadow_px);
                return px_from(ink, l.shadow * t * t);
            }
            return [0.0; 4];
        }
        let t = (depth / grad_px).clamp(0.0, 1.0);
        let mut c = top.mix(bottom, t);
        // lighting
        if l.light > 0.0 {
            let lit: f32;
            if lowpoly {
                // jittered lattice triangulation of a height field -> flat-shaded facets
                let gx = px / facet;
                let gy = py / facet;
                let ix = gx.floor() as i32;
                let iy = gy.floor() as i32;
                let pt = |i: i32, j: i32| -> (f32, f32) {
                    let wi = if l.tile { i.rem_euclid((w / facet).round().max(1.0) as i32) } else { i };
                    let jx = (rand2(wi, j, seed ^ 0xa1) - 0.5) * 0.7;
                    let jy = (rand2(wi, j, seed ^ 0xb2) - 0.5) * 0.7;
                    ((i as f32 + 0.5 + jx) * facet, (j as f32 + 0.5 + jy) * facet)
                };
                // locate the jittered-lattice triangle that really contains the pixel
                let fx = gx - 0.5;
                let fy = gy - 0.5;
                let cx0 = fx.floor() as i32;
                let cy0 = fy.floor() as i32;
                let _ = (ix, iy);
                let inside = |t: &[(f32, f32); 3]| -> bool {
                    let e = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (py - a.1) - (b.1 - a.1) * (px - a.0);
                    let d0 = e(t[0], t[1]);
                    let d1 = e(t[1], t[2]);
                    let d2 = e(t[2], t[0]);
                    (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
                };
                let mut tri = [pt(cx0, cy0), pt(cx0 + 1, cy0), pt(cx0 + 1, cy0 + 1)];
                'search: for dj in [0, -1, 1] {
                    for di in [0, -1, 1] {
                        let (c0, c1) = (cx0 + di, cy0 + dj);
                        let (p00, p10, p01, p11) = (pt(c0, c1), pt(c0 + 1, c1), pt(c0, c1 + 1), pt(c0 + 1, c1 + 1));
                        for t in [[p00, p10, p11], [p00, p11, p01]] {
                            if inside(&t) {
                                tri = t;
                                break 'search;
                            }
                        }
                    }
                }
                let amp = facet * 2.2;
                let v3: Vec<[f32; 3]> = tri.iter().map(|p| [p.0, p.1, zf(p.0, p.1) * amp]).collect();
                let a = [v3[1][0] - v3[0][0], v3[1][1] - v3[0][1], v3[1][2] - v3[0][2]];
                let b = [v3[2][0] - v3[0][0], v3[2][1] - v3[0][1], v3[2][2] - v3[0][2]];
                let mut nrm = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
                if nrm[2] < 0.0 {
                    nrm = [-nrm[0], -nrm[1], -nrm[2]];
                }
                let nl = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt().max(1e-6);
                let d = (nrm[0] * lv[0] + nrm[1] * lv[1] + nrm[2] * lv[2]) / nl;
                lit = (d - 0.62) * 2.6 + slope.clamp(-1.0, 1.0) * dir * 0.25 * (-depth / (h * 0.02)).exp();
            } else if l.style == "dunes" {
                let sx = ((px + depth * 0.8).clamp(0.0, w - 2.0)) as usize;
                let s2 = prof.edge[(sx + 1).min(ctx.w - 1)] - prof.edge[sx.saturating_sub(1)];
                lit = (s2 * dir * 1.5).clamp(-1.0, 1.0) * (1.0 - 0.6 * t);
            } else {
                let near = (-depth / (h * 0.03)).exp();
                let gx = zf(px + 2.0, py) - zf(px - 2.0, py);
                let gully = (gx * dir * 6.0).clamp(-1.0, 1.0);
                let edge_l = (slope * dir * 1.2).clamp(-1.0, 1.0);
                let rough = if l.style == "jagged" { 1.0 } else { 0.35 };
                lit = edge_l * near * 0.6 + gully * rough * (1.0 - near * 0.5) * (1.0 - 0.5 * t);
            }
            let lit = lit.clamp(-1.0, 1.0) * l.light;
            if lit >= 0.0 {
                c = c.mix(c.scale(1.45).mix(rim_c, 0.25), lit);
            } else {
                c = c.mix(c.mix(shade_c, 0.55), -lit);
            }
        }
        if let Some((s, sc)) = &snow {
            // snow caps that follow the silhouette, thick at the peaks, jagged lower edge, two-tone
            let n = prof.n[x];
            if n > s.line {
                let reach = (n - s.line) * l.amplitude * h * 0.7 * s.amount;
                let jag = 0.7 + 0.6 * (0.5 + 0.5 * fbm(px / h * 22.0, depth / h * 4.0, seed ^ 0x51, 3, 0.55));
                let m = (reach * jag - depth + 0.5).clamp(0.0, 1.0);
                if m > 0.0 {
                    let sl = (prof.smooth_slope[x] * dir * 3.0).clamp(-1.0, 1.0);
                    let lit_snow = sc.mix(sc.mix(shade_c, 0.45), smoothstep(0.1, -0.1, sl));
                    c = c.mix(lit_snow, m);
                }
            }
        }
        if l.rim > 0.0 {
            let k = (-depth / (h * 0.004)).exp() * l.rim * (0.5 + 0.5 * (slope * dir).clamp(-1.0, 1.0));
            c = c.add(rim_c.scale(k));
        }
        if l.mist > 0.0 {
            c = c.mix(mist_c, l.mist * smoothstep(0.0, 1.0, depth / mist_px));
        }
        if l.haze > 0.0 {
            c = c.mix(haze_c, l.haze);
        }
        let mut p = px_from(c, cov);
        if l.shadow > 0.0 && cov < 1.0 {
            let sh = px_from(ink, l.shadow * (1.0 - cov));
            p = over(sh, p);
        }
        p
    });
    Ok(())
}

// ---------------- water ----------------

fn water(l: &Water, ctx: &Ctx, out: &mut Canvas, canvas: &Canvas, idx: u32) -> Result<(), String> {
    let deep = ctx.c(&l.color)?;
    let far = ctx.c(&l.color_far)?;
    let gl = ctx.c(&l.glitter_color)?;
    let hi = ctx.c("@highlight")?;
    let seed = ctx.seed(l.seed, 0x200 + idx);
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let yh = l.y * h;
    let sc = l.scale.max(0.05);
    out.fill(|x, y| {
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        let cov = (py + 0.5 - yh).clamp(0.0, 1.0);
        if cov <= 0.0 {
            return [0.0; 4];
        }
        let dy = (py - yh).max(0.5);
        let dz = (dy / (h - yh).max(1.0)).clamp(0.0, 1.0);
        // perspective coordinates on the water plane
        let wx = (px - w * 0.5) / dy * 0.35 / sc;
        let wz = h / dy * 0.06 / sc;
        let e = 0.05;
        let n0 = fbm(wx, wz * 3.0, seed, 4, 0.5);
        let nx = fbm(wx + e, wz * 3.0, seed, 4, 0.5) - n0;
        let nz = fbm(wx, wz * 3.0 + e, seed, 4, 0.5) - n0;
        let amp = l.ripple * h * 0.05 * (0.1 + dz);
        let wave = if l.waves > 0.0 { (wz * 9.0 + n0 * 3.0).sin() * l.waves } else { 0.0 };
        let rx = px + nx * amp * 3.0;
        let ry = 2.0 * yh - py + (nz * amp * 4.0 + wave * h * 0.004 * (0.3 + dz)) - 1.0;
        let refl = canvas.sample(rx, ry.clamp(0.5, yh - 0.5));
        let ra = refl[3].max(1e-4);
        let rc = Rgb::new(refl[0] / ra, refl[1] / ra, refl[2] / ra);
        let base = far.mix(deep, smoothstep(0.0, 0.85, dz));
        let fres = l.reflect * (0.95 - 0.55 * dz.sqrt());
        let mut c = base.lerp(rc.scale(0.92).mix(base, 0.12), fres.clamp(0.0, 1.0));
        if l.streaks > 0.0 {
            let s = fbm(wx * 0.15, wz * 22.0, seed ^ 0x33, 3, 0.5);
            let line = smoothstep(0.28, 0.6, s) * (1.0 - dz * 0.7);
            c = c.mix(hi.mix(rc, 0.6), line * l.streaks * 0.35);
        }
        if l.waves > 0.0 {
            let crest = smoothstep(0.55, 0.95, (wz * 9.0 + n0 * 3.0).sin() * 0.5 + 0.5);
            c = c.add(rc.scale(crest * l.waves * 0.12)).scale(1.0 - (1.0 - crest) * l.waves * 0.12);
        }
        if let Some(sx) = l.sun_x {
            let spread = (0.012 + 0.16 * dz.powf(0.9)) * w * l.glitter_width;
            let dx = (px - sx * w) / spread;
            let sp = fbm(wx * 2.5, wz * 26.0, seed ^ 0x99, 3, 0.55);
            let spark = smoothstep(0.12, 0.5, sp) * (-dx * dx).exp();
            let column = (-dx * dx * 0.7).exp() * 0.25 * (1.0 - dz);
            c = c.add(gl.scale((spark * 1.3 + column) * l.glitter));
        }
        c = c.scale(1.0 - l.darken * dz);
        px_from(c, cov)
    });
    Ok(())
}

// ---------------- clouds ----------------

fn clouds(l: &Clouds, ctx: &Ctx, out: &mut Canvas, idx: u32) -> Result<(), String> {
    let lit_c = ctx.c(&l.color)?;
    let sh_c = ctx.c(&l.shade)?;
    let gl_c = ctx.c(&l.glow_color)?;
    let seed = ctx.seed(l.seed, 0x300 + idx);
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let sc = l.scale.max(0.05);
    let th = 1.0 - l.coverage;
    let (sunx, suny) = (l.light_x * w, l.light_y * h);
    out.fill(|x, y| {
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        let v = (py / h - l.y0) / (l.y1 - l.y0).max(1e-3);
        if !(-0.05..=1.05).contains(&v) {
            return [0.0; 4];
        }
        let m = smoothstep(0.0, 0.35, v) * smoothstep(1.0, 0.6, v);
        if m <= 0.0 {
            return [0.0; 4];
        }
        let u = (px - w * 0.5) / h / sc;
        let vv = py / h / sc * l.stretch;
        let dens = |u: f32, vv: f32| (0.5 + 0.6 * warped(u, vv, seed, 5, 0.9)) * m;
        let d = dens(u, vv);
        let a = smoothstep(th - l.softness, th + l.softness, d);
        if a <= 0.001 {
            return [0.0; 4];
        }
        let (ldx, ldy) = (sunx - px, suny - py);
        let ll = (ldx * ldx + ldy * ldy).sqrt().max(1.0);
        let k = 0.04;
        let d2 = dens(u + ldx / ll * k, vv + ldy / ll * k * l.stretch);
        let lit = ((d - d2) * 7.0 + 0.55).clamp(0.0, 1.0);
        let bottom = smoothstep(0.3, 1.0, v) * 0.35;
        let mut c = sh_c.mix(lit_c, (lit - bottom).clamp(0.0, 1.0));
        let prox = (-(ll / h) * 3.0).exp();
        c = c.add(gl_c.scale(l.edge_glow * prox * (1.0 - a) * 1.5 + l.edge_glow * prox * 0.3));
        px_from(c, a * l.density)
    });
    Ok(())
}

// ---------------- aurora ----------------

fn aurora(l: &Aurora, ctx: &Ctx, out: &mut Canvas, idx: u32) -> Result<(), String> {
    let c0 = ctx.c(&l.color)?;
    let c1 = ctx.c(&l.color_top)?;
    let seed = ctx.seed(l.seed, 0x400 + idx);
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let nrib = l.ribbons.clamp(1, 4);
    out.fill(|x, y| {
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        let mut acc = Rgb::BLACK;
        for k in 0..nrib {
            let ks = seed.wrapping_add(k * 101);
            let u = (px - w * 0.5) / h;
            let base = (l.y - k as f32 * 0.07) * h
                + l.sway * h * (fbm(u * 0.9 + k as f32 * 7.0, 1.3, ks, 3, 0.5) * 1.6 + (u * 1.3 + k as f32).sin() * 0.4);
            let hgt = (base - py) / (l.height * h * (1.0 - k as f32 * 0.2));
            if hgt < -0.15 {
                continue;
            }
            let prof = (-hgt.max(0.0) * 2.4).exp() * smoothstep(-0.12, 0.12, hgt);
            let warp = fbm(u * 1.4, py / h * 0.25, ks ^ 0x9, 2, 0.5) * 0.18;
            let ray = 0.5 + 0.5 * fbm((u + warp) * 55.0, py / h * 0.35, ks ^ 0x5, 2, 0.5);
            let rays = 1.0 - l.rays + l.rays * ray * ray * 1.8;
            let curtain = smoothstep(-0.25, 0.55, fbm(u * 1.1 + k as f32 * 3.0, 0.7, ks ^ 0x13, 3, 0.5) + 0.15);
            let col = c0.mix(c1, (hgt * 1.1).clamp(0.0, 1.0));
            let s = prof * rays * curtain * l.intensity * (1.0 - k as f32 * 0.3);
            acc = acc.add(col.scale(s.max(0.0)));
        }
        px_add(acc, 1.0)
    });
    Ok(())
}

// ---------------- fog ----------------

fn fog(l: &Fog, ctx: &Ctx, out: &mut Canvas, idx: u32) -> Result<(), String> {
    let c = ctx.c(&l.color)?;
    let seed = ctx.seed(l.seed, 0x500 + idx);
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    out.fill(|x, y| {
        let yy = (y as f32 + 0.5) / h;
        let base = if l.from_bottom {
            smoothstep(l.y - l.height, l.y + l.height, yy)
        } else {
            let d = (yy - l.y) / l.height.max(1e-3);
            (-d * d).exp()
        };
        if base < 0.002 {
            return [0.0; 4];
        }
        let u = (x as f32 + 0.5 - w * 0.5) / h;
        let n = 0.5 + 0.5 * fbm(u * 2.5, yy * 9.0, seed, 4, 0.5);
        let a = (l.density * base * (1.0 - l.wisps + l.wisps * n * 1.4)).clamp(0.0, 1.0);
        px_from(c, a)
    });
    Ok(())
}

// ---------------- synthwave grid ----------------

fn grid(l: &Grid, ctx: &Ctx, out: &mut Canvas) -> Result<(), String> {
    let lc = ctx.c(&l.color)?;
    let fl = ctx.c(&l.floor)?;
    let ff = ctx.c(&l.floor_far)?;
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let yh = l.y * h;
    let sp = l.spacing.max(0.05);
    out.fill(|x, y| {
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        let cov = (py + 0.5 - yh).clamp(0.0, 1.0);
        if cov <= 0.0 {
            return [0.0; 4];
        }
        let dy = (py - yh).max(0.25);
        let near = (dy / (h - yh).max(1.0)).clamp(0.0, 1.0);
        let k = h * 0.5;
        let z = k / dy;
        let dzdp = k / (dy * dy);
        let wx = (px - w * 0.5) / dy * 0.9;
        let dxdp = 0.9 / dy;
        let lw = l.width * (0.6 + 1.6 * near);
        // horizontal lines
        let fz = (z / sp).fract();
        let dist_z = fz.min(1.0 - fz) * sp / dzdp;
        let spz = sp / dzdp;
        let fade_z = smoothstep(2.5, 10.0, spz);
        let fx = (wx / sp + 0.5).rem_euclid(1.0);
        let dist_x = fx.min(1.0 - fx) * sp / dxdp;
        let spx = sp / dxdp;
        let fade_x = smoothstep(2.5, 10.0, spx);
        let line = ((lw * 0.5 - dist_z + 0.5).clamp(0.0, 1.0) * fade_z).max((lw * 0.5 - dist_x + 0.5).clamp(0.0, 1.0) * fade_x);
        let gw = lw * 4.0;
        let glow = ((-dist_z / gw).exp() * fade_z).max((-dist_x / gw).exp() * fade_x) * l.glow * 0.5;
        let mut c = ff.mix(fl, smoothstep(0.0, 0.6, near));
        let hz = (-dy / (h * 0.02)).exp();
        c = c.add(lc.scale(hz * 0.6));
        c = c.lerp(lc, line * (0.5 + 0.5 * near.sqrt()));
        c = c.add(lc.scale(glow * (0.3 + 0.7 * (1.0 - near))));
        px_from(c, cov)
    });
    Ok(())
}

// ---------------- planet ----------------

fn planet(l: &Planet, ctx: &Ctx, out: &mut Canvas, idx: u32) -> Result<(), String> {
    let mut stops = vec![];
    let n = l.colors.len().max(1);
    for (i, c) in l.colors.iter().enumerate() {
        stops.push((i as f32 / (n.max(2) - 1) as f32, ctx.c(c)?));
    }
    if stops.is_empty() {
        return Err("planet needs at least one colour".into());
    }
    let g = Gradient::new(stops);
    let atm = ctx.c(&l.atmosphere)?;
    let night = ctx.c(&l.night)?;
    let seed = ctx.seed(l.seed, 0x600 + idx);
    let (cx, cy) = (l.x * ctx.w as f32, l.y * ctx.h as f32);
    let r = l.radius * ctx.s();
    let ll = {
        let v = l.light;
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-5);
        [v[0] / n, v[1] / n, v[2] / n]
    };
    let rings = match &l.rings {
        Some(rg) => Some((rg, ctx.c(&rg.color)?, ctx.c(&rg.color2)?)),
        None => None,
    };
    let ring_sample = |sx: f32, sy: f32| -> Option<(Px, f32)> {
        let (rg, c1, c2) = rings.as_ref()?;
        let a = rg.angle.to_radians();
        let (ca, sa) = (a.cos(), a.sin());
        let u = (sx * ca + sy * sa) / r;
        let v = (-sx * sa + sy * ca) / r;
        let t = rg.tilt.to_radians().max(0.02);
        let b = v / t.sin();
        let rho = (u * u + b * b).sqrt();
        if rho < rg.inner || rho > rg.outer {
            return None;
        }
        let z = b * t.cos();
        let rr = (rho - rg.inner) / (rg.outer - rg.inner);
        let bands = 0.55 + 0.45 * fbm(rho * 9.0, 0.5, seed ^ 0x77, 3, 0.6);
        let gap = smoothstep(0.02, 0.05, (rr - 0.62).abs());
        let edge = smoothstep(0.0, 0.04, rr) * smoothstep(1.0, 0.94, rr);
        let col = c1.mix(*c2, (rr * 1.3 + fbm(rho * 3.0, 2.0, seed, 2, 0.5) * 0.4).clamp(0.0, 1.0));
        // planet shadow on the ring: ray from ring point toward the light
        let p3 = [u, -b * t.sin(), z];
        let p3 = [p3[0] * ca - p3[1] * sa, p3[0] * sa + p3[1] * ca, p3[2]];
        let p3 = [p3[0], p3[1], p3[2]];
        let bq = p3[0] * ll[0] + p3[1] * ll[1] + p3[2] * ll[2];
        let cq = p3[0] * p3[0] + p3[1] * p3[1] + p3[2] * p3[2] - 1.0;
        let in_shadow = bq < 0.0 && bq * bq - cq > 0.0;
        let lit = if in_shadow { 0.12 } else { 1.0 };
        let a_ = rg.opacity * bands * gap * edge;
        Some((px_from(col.scale(lit), a_), z))
    };
    out.fill(|x, y| {
        let sx = x as f32 + 0.5 - cx;
        let sy = y as f32 + 0.5 - cy;
        let d = (sx * sx + sy * sy).sqrt();
        let nx = sx / r;
        let ny = sy / r;
        let cov = (r - d + 0.5).clamp(0.0, 1.0);
        let ring = ring_sample(sx, sy);
        let mut p = [0.0f32; 4];
        // atmosphere halo outside
        let halo_d = (d / r - 1.0).max(0.0);
        if halo_d < 0.4 {
            let dir_l = (-(nx * ll[0] + ny * ll[1]) * -1.0).clamp(-1.0, 1.0);
            let k = (-halo_d * 22.0).exp() * l.atmosphere_strength * (0.25 + 0.75 * smoothstep(-0.3, 0.8, dir_l));
            p = px_add(atm, k);
        }
        if let Some((rp, z)) = ring {
            if z < 0.0 && cov < 1.0 {
                p = over(p, [rp[0] * (1.0 - cov), rp[1] * (1.0 - cov), rp[2] * (1.0 - cov), rp[3] * (1.0 - cov)]);
            }
        }
        if cov > 0.0 {
            let (nxx, nyy) = (nx.clamp(-1.0, 1.0), ny.clamp(-1.0, 1.0));
            let nz = (1.0 - nxx * nxx - nyy * nyy).max(0.0).sqrt();
            let lat = -nyy;
            let lon = nxx.atan2(nz);
            let turb = fbm(lon * 1.5, lat * 6.0, seed, 5, 0.55) * l.turbulence;
            let band = 0.5 + 0.5 * (lat * l.bands + turb * 6.0 + fbm(lat * 3.0, 0.0, seed ^ 3, 2, 0.5) * 2.0).sin();
            let fine = fbm(lon * 4.0 + turb * 2.0, lat * 22.0, seed ^ 0x45, 4, 0.5) * 0.18;
            let mut c = g.sample((band + fine).clamp(0.0, 1.0));
            let ndl = nxx * ll[0] + -nyy * -ll[1] * -1.0 + nz * ll[2];
            let ndl = {
                let _ = ndl;
                nxx * ll[0] + nyy * ll[1] + nz * ll[2]
            };
            let lit = smoothstep(-0.12, 0.55, ndl);
            c = night.mix(c, lit.max(0.04)).scale(0.25 + 0.85 * lit.powf(0.8));
            let fres = (1.0 - nz).powf(3.0);
            c = c.add(atm.scale(fres * l.atmosphere_strength * smoothstep(-0.2, 0.6, ndl)));
            let sp = px_from(c, cov);
            p = over(p, sp);
        }
        if let Some((rp, z)) = ring {
            if z >= 0.0 {
                p = over(p, rp);
            }
        }
        p
    });
    Ok(())
}

// ---------------- nebula ----------------

fn nebula(l: &Nebula, ctx: &Ctx, out: &mut Canvas, idx: u32) -> Result<(), String> {
    let mut stops = vec![];
    let n = l.colors.len().max(2);
    for (i, c) in l.colors.iter().enumerate() {
        stops.push((i as f32 / (n - 1) as f32, ctx.c(c)?));
    }
    let g = Gradient::new(stops);
    let seed = ctx.seed(l.seed, 0x700 + idx);
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let (cx, cy) = (l.x * w, l.y * h);
    let a = l.angle.to_radians();
    let (ca, sa) = (a.cos(), a.sin());
    let s = ctx.s();
    out.fill(|x, y| {
        let dx = (x as f32 + 0.5 - cx) / s;
        let dy = (y as f32 + 0.5 - cy) / s;
        let along = dx * ca + dy * sa;
        let across = -dx * sa + dy * ca;
        let wob = fbm(along * 1.5, 0.3, seed ^ 0x21, 3, 0.5) * l.width * 0.8;
        let m = (-((across - wob) / l.width).powi(2)).exp() * (-(along / l.length).powi(2)).exp();
        if m < 0.003 {
            return [0.0; 4];
        }
        let u = dx * l.scale * 2.0;
        let v = dy * l.scale * 2.0;
        let d = 0.5 + 0.55 * warped(u, v, seed, 6, 1.6);
        let dens = smoothstep(0.25, 1.0, d).powf(1.6) * m;
        let ct = (0.5 + 0.8 * fbm(u * 0.6 + 3.0, v * 0.6, seed ^ 0x55, 3, 0.5) + m * 0.2).clamp(0.0, 1.0);
        let col = g.sample(ct);
        let dust = smoothstep(0.52, 0.78, 0.5 + 0.6 * warped(u * 1.7 + 9.0, v * 1.7, seed ^ 0x66, 5, 1.2)) * l.dust * m.sqrt();
        let e = dens * l.intensity * (1.0 - dust * 0.8);
        let core = (-((across - wob) / (l.width * 0.25)).powi(2)).exp() * (-(along / (l.length * 0.5)).powi(2)).exp();
        let em = col.scale(e).add(col.mix(Rgb::WHITE, 0.5).scale(core * l.intensity * 0.12));
        [em.r, em.g, em.b, (dust * 0.85).min(0.9)]
    });
    Ok(())
}

// ---------------- forest silhouettes ----------------

fn forest(l: &Forest, ctx: &Ctx, out: &mut Canvas, idx: u32) -> Result<(), String> {
    let col = ctx.c(&l.color)?;
    let seed = ctx.seed(l.seed, 0x800 + idx);
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let spacing = (h / l.density.max(1.0)).max(2.0);
    let n = (w / spacing).ceil() as i32;
    let period = if l.tile { ((w / h * 2.0).round() as i32).max(1) } else { 0 };
    let base_y = |px: f32| -> f32 {
        let u = if l.tile { px / w * period as f32 } else { px / h * 2.0 };
        l.y * h + l.undulation * h * fbm_p(u, 0.5, seed, 3, 0.5, period, 0)
    };
    struct Tree {
        x: f32,
        top: f32,
        base: f32,
        hw: f32,
        shade: f32,
    }
    let mut trees = vec![];
    for i in -2..n + 2 {
        let r = |k: u32| rand2(i.rem_euclid(n.max(1)), k as i32, seed);
        let mut x = (i as f32 + 0.5 + (r(1) - 0.5) * l.jitter) * spacing;
        if l.tile {
            x = x.rem_euclid(w);
        }
        let th = l.height * h * (0.55 + 0.45 * r(2)) * (0.8 + 0.4 * (0.5 + 0.5 * fbm(x / h * 3.0, 9.0, seed, 2, 0.5)));
        let b = base_y(x) + th * 0.08;
        trees.push(Tree { x, top: b - th, base: b, hw: th * if l.style == "round" { 0.3 } else { 0.21 }, shade: 0.92 + 0.16 * r(3) });
        if l.tile {
            // wrap copies for seamless edges
            for off in [-w, w] {
                trees.push(Tree { x: x + off, top: b - th, base: b, hw: th * if l.style == "round" { 0.3 } else { 0.21 }, shade: 0.92 + 0.16 * r(3) });
            }
        }
    }
    let maxw = l.height * h * 0.35 + 2.0;
    let bins = ((w / maxw).ceil() as usize).max(1);
    let mut binv: Vec<Vec<usize>> = vec![vec![]; bins];
    for (i, t) in trees.iter().enumerate() {
        let b0 = ((t.x - t.hw) / maxw).floor().max(0.0) as usize;
        let b1 = (((t.x + t.hw) / maxw).floor().max(0.0) as usize).min(bins - 1);
        for b in b0.min(bins - 1)..=b1 {
            binv[b].push(i);
        }
    }
    let round = l.style == "round";
    let bases: Vec<f32> = (0..ctx.w).map(|x| base_y(x as f32 + 0.5)).collect();
    out.fill(|x, y| {
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        let mut cov = (py - bases[x] + 0.5).clamp(0.0, 1.0);
        let mut shade = 1.0f32;
        let b = ((px / maxw) as usize).min(bins - 1);
        if cov < 1.0 {
            for &ti in &binv[b] {
                let t = &trees[ti];
                if py < t.top - 2.0 || py > t.base + 2.0 || (px - t.x).abs() > t.hw + 2.0 {
                    continue;
                }
                let th = t.base - t.top;
                let c = if round {
                    let cy = t.top + t.hw;
                    let dx = px - t.x;
                    let dy = (py - cy) * 0.8;
                    let d = (dx * dx + dy * dy).sqrt() + fbm(dx / t.hw * 2.0, dy / t.hw * 2.0, seed ^ ti as u32, 2, 0.5) * t.hw * 0.12;
                    let crown = (t.hw - d + 0.5).clamp(0.0, 1.0);
                    let trunk_w = t.hw * 0.12;
                    let trunk = if py > cy { (trunk_w - (px - t.x).abs() + 0.5).clamp(0.0, 1.0) * (t.base - py + 0.5).clamp(0.0, 1.0) } else { 0.0 };
                    crown.max(trunk)
                } else {
                    let mut best = 0.0f32;
                    for tier in 0..3 {
                        let tf = tier as f32;
                        let ay = t.top + tf * th * 0.2;
                        let by = t.top + th * (0.42 + tf * 0.24);
                        let bw = t.hw * (0.62 + tf * 0.19);
                        let hh = by - ay;
                        if py < ay - 1.0 || py > by + 1.0 {
                            continue;
                        }
                        let half = bw * ((py - ay) / hh).max(0.0);
                        let cosv = hh / (hh * hh + bw * bw).sqrt();
                        let ds = (half - (px - t.x).abs()) * cosv;
                        let db = by - py;
                        best = best.max((ds.min(db) + 0.5).clamp(0.0, 1.0));
                    }
                    let trunk_w = t.hw * 0.08;
                    let trunk = (trunk_w - (px - t.x).abs() + 0.5).clamp(0.0, 1.0) * ((py - (t.top + th * 0.5)) + 0.5).clamp(0.0, 1.0);
                    best.max(trunk)
                };
                if c > 0.0 {
                    shade = shade.min(t.shade);
                }
                cov = 1.0 - (1.0 - cov) * (1.0 - c);
            }
        }
        if cov <= 0.0 {
            return [0.0; 4];
        }
        px_from(col.scale(shade), cov)
    });
    Ok(())
}
