//! Generic vector shapes layer (for graphic designs, icons, UI, Bauhaus compositions).

use crate::canvas::{blend_px, over, px_add, px_from, Canvas};
use crate::color::{Gradient, Rgb};
use crate::layers2d::Ctx;
use crate::raster::{fill_polys, parse_path, stroke_polys, Mask, P2};
use crate::scene::*;
use rayon::prelude::*;

struct Xf {
    s: f32,
    ox: f32,
    oy: f32,
    sx: f32,
    sy: f32,
}
impl Xf {
    fn p(&self, x: f32, y: f32) -> P2 {
        (self.ox + x * self.sx, self.oy + y * self.sy)
    }
    fn inv(&self, px: f32, py: f32) -> (f32, f32) {
        ((px - self.ox) / self.sx, (py - self.oy) / self.sy)
    }
}

enum PaintR {
    Solid(Rgb),
    Lin { a: [f32; 2], b: [f32; 2], g: Gradient },
    Rad { c: [f32; 2], r: f32, g: Gradient },
}
impl PaintR {
    fn at(&self, x: f32, y: f32) -> Rgb {
        match self {
            PaintR::Solid(c) => *c,
            PaintR::Lin { a, b, g } => {
                let d = [b[0] - a[0], b[1] - a[1]];
                let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
                g.sample(((x - a[0]) * d[0] + (y - a[1]) * d[1]) / l2)
            }
            PaintR::Rad { c, r, g } => {
                let dx = x - c[0];
                let dy = y - c[1];
                g.sample((dx * dx + dy * dy).sqrt() / r.max(1e-6))
            }
        }
    }
}

fn paint(p: &Paint, ctx: &Ctx) -> Result<PaintR, String> {
    Ok(match p {
        Paint::Color(c) => PaintR::Solid(ctx.c(c)?),
        Paint::Linear { linear } => PaintR::Lin { a: linear.from, b: linear.to, g: ctx.grad(&linear.stops)? },
        Paint::Radial { radial } => PaintR::Rad { c: radial.center, r: radial.radius, g: ctx.grad(&radial.stops)? },
    })
}

/// Coverage by signed distance over a pixel-space box.
fn sdf_mask<F: Fn(f32, f32) -> f32 + Sync>(b: (f32, f32, f32, f32), cw: usize, ch: usize, f: F) -> Option<Mask> {
    let x0 = (b.0.floor() as i32 - 2).max(0);
    let y0 = (b.1.floor() as i32 - 2).max(0);
    let x1 = (b.2.ceil() as i32 + 2).min(cw as i32);
    let y1 = (b.3.ceil() as i32 + 2).min(ch as i32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let w = (x1 - x0) as usize;
    let h = (y1 - y0) as usize;
    let mut a = vec![0.0f32; w * h];
    a.par_chunks_mut(w).enumerate().for_each(|(yy, row)| {
        for (xx, o) in row.iter_mut().enumerate() {
            let px = (x0 + xx as i32) as f32 + 0.5;
            let py = (y0 + yy as i32) as f32 + 0.5;
            *o = (0.5 - f(px, py)).clamp(0.0, 1.0);
        }
    });
    Some(Mask { x0, y0, w, h, a })
}

fn rot(x: f32, y: f32, cx: f32, cy: f32, deg: f32) -> (f32, f32) {
    let a = -deg.to_radians();
    let (c, s) = (a.cos(), a.sin());
    let dx = x - cx;
    let dy = y - cy;
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

fn geom_fill_mask(g: &Geom, xf: &Xf, cw: usize, ch: usize) -> Result<Option<Mask>, String> {
    let s = xf.s;
    Ok(match g {
        Geom::Circle { cx, cy, r } => {
            let (px, py) = xf.p(*cx, *cy);
            let rr = r * s;
            sdf_mask((px - rr, py - rr, px + rr, py + rr), cw, ch, |x, y| ((x - px).powi(2) + (y - py).powi(2)).sqrt() - rr)
        }
        Geom::Ellipse { cx, cy, rx, ry, rotate } => {
            let (px, py) = xf.p(*cx, *cy);
            let (a, b) = (rx * s, ry * s);
            let m = a.max(b);
            let rotv = *rotate;
            sdf_mask((px - m, py - m, px + m, py + m), cw, ch, |x, y| {
                let (lx, ly) = rot(x, y, px, py, rotv);
                let nx = (lx - px) / a;
                let ny = (ly - py) / b;
                let k = (nx * nx + ny * ny).sqrt();
                // gradient-normalised approximation of ellipse distance
                let gx = nx / a;
                let gy = ny / b;
                let gl = (gx * gx + gy * gy).sqrt().max(1e-6);
                (k - 1.0) * k / gl
            })
        }
        Geom::Rect { x, y, w, h, radius, rotate } => {
            let (px, py) = xf.p(*x + w * 0.5, *y + h * 0.5);
            let (hw, hh) = (w * 0.5 * s, h * 0.5 * s);
            let r = (radius * s).min(hw).min(hh);
            let m = (hw * hw + hh * hh).sqrt();
            let rotv = *rotate;
            sdf_mask((px - m, py - m, px + m, py + m), cw, ch, |xx, yy| {
                let (lx, ly) = rot(xx, yy, px, py, rotv);
                let qx = (lx - px).abs() - hw + r;
                let qy = (ly - py).abs() - hh + r;
                let ox = qx.max(0.0);
                let oy = qy.max(0.0);
                (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
            })
        }
        Geom::Ring { cx, cy, r, width } => {
            let (px, py) = xf.p(*cx, *cy);
            let rr = r * s;
            let hw = width * s * 0.5;
            sdf_mask((px - rr - hw, py - rr - hw, px + rr + hw, py + rr + hw), cw, ch, |x, y| {
                (((x - px).powi(2) + (y - py).powi(2)).sqrt() - rr).abs() - hw
            })
        }
        Geom::Polygon { points } => {
            let poly: Vec<P2> = points.iter().map(|p| xf.p(p[0], p[1])).collect();
            fill_polys(&[poly], cw, ch)
        }
        Geom::Path { d } => {
            let subs = parse_path(d, s)?;
            let polys: Vec<Vec<P2>> = subs.iter().map(|(p, _)| p.iter().map(|q| xf.p(q.0, q.1)).collect()).collect();
            fill_polys(&polys, cw, ch)
        }
        Geom::Line { .. } | Geom::Arc { .. } => None,
    })
}

fn geom_outline(g: &Geom, xf: &Xf) -> Result<Vec<(Vec<P2>, bool)>, String> {
    let s = xf.s;
    let circle = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32, closed: bool| -> (Vec<P2>, bool) {
        let n = ((r * s * (a1 - a0).abs().to_radians()) / 2.0).ceil().clamp(8.0, 720.0) as usize;
        let pts = (0..=n)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
                xf.p(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        (pts, closed)
    };
    Ok(match g {
        Geom::Circle { cx, cy, r } => vec![circle(*cx, *cy, *r, 0.0, 360.0, true)],
        Geom::Ring { cx, cy, r, .. } => vec![circle(*cx, *cy, *r, 0.0, 360.0, true)],
        Geom::Arc { cx, cy, r, start, end } => vec![circle(*cx, *cy, *r, *start, *end, false)],
        Geom::Ellipse { cx, cy, rx, ry, rotate } => {
            let n = 180;
            let pts = (0..n)
                .map(|i| {
                    let a = i as f32 / n as f32 * std::f32::consts::TAU;
                    let (x, y) = (cx + rx * a.cos(), cy + ry * a.sin());
                    let (x, y) = rot(x, y, *cx, *cy, -rotate);
                    xf.p(x, y)
                })
                .collect();
            vec![(pts, true)]
        }
        Geom::Rect { x, y, w, h, radius, rotate } => {
            let r = radius.min(w * 0.5).min(h * 0.5);
            let (cx, cy) = (x + w * 0.5, y + h * 0.5);
            let mut pts = vec![];
            let corners = [(x + w - r, y + r, -90.0), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 90.0), (x + r, y + r, 180.0)];
            for (ccx, ccy, a0) in corners {
                let n = if r > 0.0 { 12 } else { 1 };
                for i in 0..=n {
                    let a = ((a0 as f32) + 90.0 * i as f32 / n as f32).to_radians();
                    let (px, py) = rot(ccx + r * a.cos(), ccy + r * a.sin(), cx, cy, -rotate);
                    pts.push(xf.p(px, py));
                }
            }
            vec![(pts, true)]
        }
        Geom::Polygon { points } => vec![(points.iter().map(|p| xf.p(p[0], p[1])).collect(), true)],
        Geom::Line { points } => vec![(points.iter().map(|p| xf.p(p[0], p[1])).collect(), false)],
        Geom::Path { d } => parse_path(d, s)?
            .into_iter()
            .map(|(p, c)| (p.into_iter().map(|q| xf.p(q.0, q.1)).collect(), c))
            .collect(),
    })
}

fn apply_mask(out: &mut Canvas, m: &Mask, p: &PaintR, xf: &Xf, op: f32, blend: crate::canvas::Blend) {
    let w = out.w;
    let rows: Vec<(usize, &mut [crate::canvas::Px])> = out.px.chunks_mut(w).enumerate().collect();
    rows.into_par_iter().for_each(|(y, row)| {
        let yy = y as i32 - m.y0;
        if yy < 0 || yy >= m.h as i32 {
            return;
        }
        for xx in 0..m.w {
            let a = m.at(xx, yy as usize) * op;
            if a <= 0.0 {
                continue;
            }
            let x = m.x0 as usize + xx;
            let (vx, vy) = xf.inv(x as f32 + 0.5, y as f32 + 0.5);
            let c = p.at(vx, vy);
            row[x] = blend_px(row[x], px_from(c, a), blend, 1.0);
        }
    });
}

pub fn render(l: &Shapes, ctx: &Ctx, out: &mut Canvas) -> Result<(), String> {
    let (cw, ch) = (ctx.w, ctx.h);
    let (vw, vh) = (l.viewbox[0].max(1e-3), l.viewbox[1].max(1e-3));
    let (fx, fy) = (cw as f32 / vw, ch as f32 / vh);
    let xf = match l.fit.as_str() {
        "stretch" => Xf { s: fx.min(fy), ox: 0.0, oy: 0.0, sx: fx, sy: fy },
        "cover" => {
            let s = fx.max(fy);
            Xf { s, ox: (cw as f32 - vw * s) * 0.5, oy: (ch as f32 - vh * s) * 0.5, sx: s, sy: s }
        }
        _ => {
            let s = fx.min(fy);
            Xf { s, ox: (cw as f32 - vw * s) * 0.5, oy: (ch as f32 - vh * s) * 0.5, sx: s, sy: s }
        }
    };
    for it in &l.items {
        let mut target = if it.blur > 0.0 { Canvas::new(cw, ch) } else { Canvas::new(0, 0) };
        let dst: &mut Canvas = if it.blur > 0.0 { &mut target } else { out };
        let blend = if it.blur > 0.0 { crate::canvas::Blend::Normal } else { it.blend };
        let op = if it.blur > 0.0 { 1.0 } else { it.opacity };
        if let Some(f) = &it.fill {
            let p = paint(f, ctx)?;
            if let Some(m) = geom_fill_mask(&it.geom, &xf, cw, ch)? {
                apply_mask(dst, &m, &p, &xf, op, blend);
            }
        }
        if let Some(st) = &it.stroke {
            let p = paint(&st.color, ctx)?;
            let outline = geom_outline(&it.geom, &xf)?;
            if let Some(m) = stroke_polys(&outline, st.width * xf.s, cw, ch) {
                apply_mask(dst, &m, &p, &xf, op, blend);
            }
        }
        if it.blur > 0.0 {
            let b = target.blur(it.blur * xf.s);
            out.composite(&b, it.blend, it.opacity);
        }
    }
    if let Some(sh) = &l.shadow {
        let c = ctx.c(&sh.color)?;
        let blurred = out.blur(sh.blur * xf.s);
        let (dx, dy) = ((sh.dx * xf.s).round() as i64, (sh.dy * xf.s).round() as i64);
        let mut res = Canvas::new(cw, ch);
        let src = &*out;
        res.fill(|x, y| {
            let sx = x as i64 - dx;
            let sy = y as i64 - dy;
            let a = if sx >= 0 && sy >= 0 && (sx as usize) < cw && (sy as usize) < ch {
                blurred.get(sx as usize, sy as usize)[3]
            } else {
                0.0
            };
            over(px_from(c, a * sh.opacity), src.get(x, y))
        });
        *out = res;
    }
    if l.glow > 0.0 {
        let b = out.blur(l.glow_radius * xf.s);
        let k = l.glow;
        let src = out.clone();
        out.fill(|x, y| {
            let p = src.get(x, y);
            let g = b.get(x, y);
            let mut q = p;
            let add = px_add(Rgb::new(g[0], g[1], g[2]), k);
            q[0] += add[0];
            q[1] += add[1];
            q[2] += add[2];
            q
        });
    }
    Ok(())
}
