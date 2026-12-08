//! Anti-aliased vector rasterisation: exact-area polygon coverage (signed-area accumulation),
//! SVG-like path parsing, bezier flattening and distance-based strokes.

pub type P2 = (f32, f32);

/// Coverage mask for a rectangle of the canvas.
pub struct Mask {
    pub x0: i32,
    pub y0: i32,
    pub w: usize,
    pub h: usize,
    pub a: Vec<f32>,
}

impl Mask {
    #[inline]
    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.a[y * self.w + x]
    }
}

pub fn bbox(polys: &[Vec<P2>]) -> Option<(f32, f32, f32, f32)> {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut any = false;
    for p in polys {
        for &(x, y) in p {
            any = true;
            b.0 = b.0.min(x);
            b.1 = b.1.min(y);
            b.2 = b.2.max(x);
            b.3 = b.3.max(y);
        }
    }
    if any {
        Some(b)
    } else {
        None
    }
}

/// Fill closed polygons (non-zero-ish winding, exact area AA). Coordinates in canvas pixels.
pub fn fill_polys(polys: &[Vec<P2>], cw: usize, ch: usize) -> Option<Mask> {
    let (bx0, by0, bx1, by1) = bbox(polys)?;
    let x0 = (bx0.floor() as i32 - 1).max(0);
    let y0 = (by0.floor() as i32 - 1).max(0);
    let x1 = (bx1.ceil() as i32 + 1).min(cw as i32);
    let y1 = (by1.ceil() as i32 + 1).min(ch as i32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let w = (x1 - x0) as usize;
    let h = (y1 - y0) as usize;
    let stride = w + 4;
    let mut acc = vec![0.0f32; stride * h + 8];
    let maxx = w as f32 + 0.999;
    for poly in polys {
        let n = poly.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let a = poly[i];
            let b = poly[(i + 1) % n];
            let p0 = ((a.0 - x0 as f32).clamp(0.0, maxx), a.1 - y0 as f32);
            let p1 = ((b.0 - x0 as f32).clamp(0.0, maxx), b.1 - y0 as f32);
            draw_line(&mut acc, stride, h, p0, p1);
        }
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let mut s = 0.0f32;
        for x in 0..w {
            s += acc[y * stride + x];
            out[y * w + x] = s.abs().min(1.0);
        }
    }
    Some(Mask { x0, y0, w, h, a: out })
}

fn draw_line(a: &mut [f32], stride: usize, h: usize, p0: P2, p1: P2) {
    if (p0.1 - p1.1).abs() < 1e-9 {
        return;
    }
    let (dir, p0, p1) = if p0.1 < p1.1 { (1.0, p0, p1) } else { (-1.0, p1, p0) };
    if p1.1 <= 0.0 || p0.1 >= h as f32 {
        return;
    }
    let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
    let mut x = p0.0;
    if p0.1 < 0.0 {
        x -= p0.1 * dxdy;
    }
    let ystart = p0.1.max(0.0) as usize;
    let yend = (h as f32).min(p1.1.ceil()) as usize;
    for y in ystart..yend {
        let ls = y * stride;
        let dy = ((y + 1) as f32).min(p1.1) - (y as f32).max(p0.1);
        let xnext = x + dxdy * dy;
        let d = dy * dir;
        let (xa, xb) = if x < xnext { (x, xnext) } else { (xnext, x) };
        let x0f = xa.floor();
        let x0i = x0f as usize;
        let x1c = xb.ceil();
        let x1i = x1c as usize;
        if x1i <= x0i + 1 {
            let xmf = 0.5 * (x + xnext) - x0f;
            a[ls + x0i] += d - d * xmf;
            a[ls + x0i + 1] += d * xmf;
        } else {
            let s = 1.0 / (xb - xa);
            let x0fr = xa - x0f;
            let a0 = 0.5 * s * (1.0 - x0fr) * (1.0 - x0fr);
            let x1fr = xb - x1c + 1.0;
            let am = 0.5 * s * x1fr * x1fr;
            a[ls + x0i] += d * a0;
            if x1i == x0i + 2 {
                a[ls + x0i + 1] += d * (1.0 - a0 - am);
            } else {
                let a1 = s * (1.5 - x0fr);
                a[ls + x0i + 1] += d * (a1 - a0);
                for xi in x0i + 2..x1i - 1 {
                    a[ls + xi] += d * s;
                }
                let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                a[ls + x1i - 1] += d * (1.0 - a2 - am);
            }
            a[ls + x1i] += d * am;
        }
        x = xnext;
    }
}

/// Stroke polylines with round joins/caps using exact distance (coverage = width/2 - d).
pub fn stroke_polys(polys: &[(Vec<P2>, bool)], width: f32, cw: usize, ch: usize) -> Option<Mask> {
    let pts: Vec<Vec<P2>> = polys.iter().map(|p| p.0.clone()).collect();
    let (bx0, by0, bx1, by1) = bbox(&pts)?;
    let r = width * 0.5;
    let x0 = ((bx0 - r).floor() as i32 - 1).max(0);
    let y0 = ((by0 - r).floor() as i32 - 1).max(0);
    let x1 = ((bx1 + r).ceil() as i32 + 1).min(cw as i32);
    let y1 = ((by1 + r).ceil() as i32 + 1).min(ch as i32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let w = (x1 - x0) as usize;
    let h = (y1 - y0) as usize;
    let mut segs = vec![];
    for (p, closed) in polys {
        for i in 0..p.len().saturating_sub(1) {
            segs.push((p[i], p[i + 1]));
        }
        if *closed && p.len() > 2 {
            segs.push((p[p.len() - 1], p[0]));
        }
        if p.len() == 1 {
            segs.push((p[0], p[0]));
        }
    }
    let mut out = vec![0.0f32; w * h];
    use rayon::prelude::*;
    out.par_chunks_mut(w).enumerate().for_each(|(yy, row)| {
        let py = (yy as i32 + y0) as f32 + 0.5;
        for (xx, o) in row.iter_mut().enumerate() {
            let px = (xx as i32 + x0) as f32 + 0.5;
            let mut best = f32::MAX;
            for &(a, b) in &segs {
                let d = seg_dist(px, py, a, b);
                if d < best {
                    best = d;
                }
            }
            *o = (r - best + 0.5).clamp(0.0, 1.0);
        }
    });
    Some(Mask { x0, y0, w, h, a: out })
}

#[inline]
pub fn seg_dist(px: f32, py: f32, a: P2, b: P2) -> f32 {
    let (bax, bay) = (b.0 - a.0, b.1 - a.1);
    let (pax, pay) = (px - a.0, py - a.1);
    let l2 = bax * bax + bay * bay;
    let t = if l2 > 1e-12 { ((pax * bax + pay * bay) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let dx = pax - bax * t;
    let dy = pay - bay * t;
    (dx * dx + dy * dy).sqrt()
}

fn flat_n(len: f32) -> usize {
    ((len / 2.5).ceil() as usize).clamp(4, 256)
}

pub fn quad(p0: P2, p1: P2, p2: P2, out: &mut Vec<P2>, scale: f32) {
    let len = (dist(p0, p1) + dist(p1, p2)) * scale;
    let n = flat_n(len);
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let mt = 1.0 - t;
        out.push((
            mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0,
            mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1,
        ));
    }
}
pub fn cubic(p0: P2, p1: P2, p2: P2, p3: P2, out: &mut Vec<P2>, scale: f32) {
    let len = (dist(p0, p1) + dist(p1, p2) + dist(p2, p3)) * scale;
    let n = flat_n(len);
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let mt = 1.0 - t;
        let a = mt * mt * mt;
        let b = 3.0 * mt * mt * t;
        let c = 3.0 * mt * t * t;
        let d = t * t * t;
        out.push((
            a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
            a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
        ));
    }
}
fn dist(a: P2, b: P2) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Parse an SVG-style path (M L H V C S Q T Z, absolute & relative) into subpaths.
/// Returns (points, closed) in the path's own coordinate space. `scale` = px per unit (for flattening density).
pub fn parse_path(d: &str, scale: f32) -> Result<Vec<(Vec<P2>, bool)>, String> {
    let mut toks: Vec<String> = vec![];
    let mut cur = String::new();
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() && ch != 'e' && ch != 'E' {
            if !cur.is_empty() {
                toks.push(cur.clone());
                cur.clear();
            }
            toks.push(ch.to_string());
        } else if ch == ',' || ch.is_whitespace() {
            if !cur.is_empty() {
                toks.push(cur.clone());
                cur.clear();
            }
        } else if ch == '-' && !cur.is_empty() && !cur.ends_with('e') && !cur.ends_with('E') {
            toks.push(cur.clone());
            cur.clear();
            cur.push(ch);
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        toks.push(cur);
    }
    let mut out: Vec<(Vec<P2>, bool)> = vec![];
    let mut pts: Vec<P2> = vec![];
    let mut p: P2 = (0.0, 0.0);
    let mut start: P2 = (0.0, 0.0);
    let mut last_ctrl: Option<P2> = None;
    let mut i = 0;
    let mut cmd = 'M';
    let num = |i: &mut usize| -> Result<f32, String> {
        let t = toks.get(*i).ok_or("path ended early")?;
        *i += 1;
        t.parse::<f32>().map_err(|_| format!("bad number '{}' in path", t))
    };
    while i < toks.len() {
        if toks[i].len() == 1 && toks[i].chars().next().unwrap().is_ascii_alphabetic() {
            cmd = toks[i].chars().next().unwrap();
            i += 1;
            if cmd == 'Z' || cmd == 'z' {
                if pts.len() > 1 {
                    out.push((std::mem::take(&mut pts), true));
                }
                p = start;
                last_ctrl = None;
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let o = if rel { p } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            'M' => {
                if pts.len() > 1 {
                    out.push((std::mem::take(&mut pts), false));
                }
                pts.clear();
                p = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                start = p;
                pts.push(p);
                cmd = if rel { 'l' } else { 'L' };
                last_ctrl = None;
            }
            'L' => {
                p = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                pts.push(p);
                last_ctrl = None;
            }
            'H' => {
                p = (o.0 + num(&mut i)?, p.1);
                pts.push(p);
                last_ctrl = None;
            }
            'V' => {
                p = (p.0, o.1 + num(&mut i)?);
                pts.push(p);
                last_ctrl = None;
            }
            'C' => {
                let c1 = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                let c2 = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                let e = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                if pts.is_empty() {
                    pts.push(p);
                }
                cubic(p, c1, c2, e, &mut pts, scale);
                last_ctrl = Some(c2);
                p = e;
            }
            'S' => {
                let c1 = match last_ctrl {
                    Some(c) => (2.0 * p.0 - c.0, 2.0 * p.1 - c.1),
                    None => p,
                };
                let c2 = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                let e = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                if pts.is_empty() {
                    pts.push(p);
                }
                cubic(p, c1, c2, e, &mut pts, scale);
                last_ctrl = Some(c2);
                p = e;
            }
            'Q' => {
                let c = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                let e = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                if pts.is_empty() {
                    pts.push(p);
                }
                quad(p, c, e, &mut pts, scale);
                last_ctrl = Some(c);
                p = e;
            }
            'T' => {
                let c = match last_ctrl {
                    Some(c) => (2.0 * p.0 - c.0, 2.0 * p.1 - c.1),
                    None => p,
                };
                let e = (o.0 + num(&mut i)?, o.1 + num(&mut i)?);
                if pts.is_empty() {
                    pts.push(p);
                }
                quad(p, c, e, &mut pts, scale);
                last_ctrl = Some(c);
                p = e;
            }
            other => return Err(format!("unsupported path command '{}' (use M L H V C S Q T Z)", other)),
        }
    }
    if pts.len() > 1 {
        out.push((pts, false));
    }
    Ok(out)
}
