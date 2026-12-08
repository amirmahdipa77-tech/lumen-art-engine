//! Top-down seamless tiles: every material is a periodic height field + albedo, lit by the scene
//! light (normals from the height field), with cavity occlusion, edge catch-lights and specular.
//! Each material comes in 3 interchangeable variants (details live away from the tile borders,
//! so any variant joins any other).

use super::sheet::{blit, Frame, SheetOut};
use super::*;
use crate::canvas::Canvas;
use crate::color::Rgb;
use crate::layers2d::Ctx;
use crate::noise::*;
use serde::{Deserialize, Serialize};

pub const MATERIALS: &[&str] = &["grass", "dirt", "cobble", "water", "sand", "brick", "planks", "lava"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TopdownTiles {
    pub tile: u32,
    pub kinds: Vec<String>,
    /// variants per material (1..3)
    pub variants: u32,
    /// also render out_preview.png: each material as a 3x3 block of random variants
    pub preview: bool,
    pub seed: u32,
}
impl Default for TopdownTiles {
    fn default() -> Self {
        TopdownTiles { tile: 128, kinds: MATERIALS.iter().map(|s| s.to_string()).collect(), variants: 3, preview: true, seed: 0 }
    }
}

pub fn atlas_size(l: &TopdownTiles) -> (usize, usize) {
    let t = l.tile.clamp(16, 512) as usize;
    let v = l.variants.clamp(1, 3) as usize;
    let per_row = (6 / v).max(1);
    let rows = (l.kinds.len() + per_row - 1) / per_row;
    (per_row * v * t, rows.max(1) * t)
}

fn hx(s: &str) -> Rgb {
    Rgb::from_hex(s).unwrap()
}

/// Sample: height (0..1), albedo, specular, emission.
struct S {
    h: f32,
    c: Rgb,
    spec: f32,
    emit: Rgb,
}

fn pf(u: f32, v: f32, n: i32, seed: u32, oct: u32) -> f32 {
    fbm_p(u * n as f32, v * n as f32, seed, oct, 0.5, n, n)
}

/// interior detail mask: a disc fully inside the tile (variants never touch the borders)
fn disc(u: f32, v: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
    smoothstep(r, r * 0.8, d)
}

fn sample(kind: &str, u: f32, v: f32, var: u32, seed: u32) -> S {
    let none = Rgb::BLACK;
    match kind {
        "grass" => {
            let n = pf(u, v, 3, seed, 4);
            let (f1, f2, id) = voronoi_p(u * 5.0, v * 5.0, seed ^ 3, 5, 0.9);
            let clump = smoothstep(0.0, 0.5, f2 - f1);
            let _ = f1;
            // short blades: anisotropic high-frequency strokes in two directions
            let b1 = pf(u * 1.0 + 0.03 * pf(u, v, 5, seed ^ 9, 2), v * 0.25, 40, seed ^ 4, 2);
            let b2 = pf(u * 0.3, v + 0.03 * pf(u, v, 5, seed ^ 10, 2), 36, seed ^ 6, 2);
            let blades = (b1 * 0.6 + b2 * 0.4).max(-0.3);
            let tone = ((id & 255) as f32 / 255.0 - 0.5) * 0.08;
            let mut c = hx("#4f9a3c").mix(hx("#7cc24f"), 0.5 + n * 0.8 + tone * 2.0);
            c = c.scale(0.88 + 0.22 * smoothstep(-0.2, 0.4, blades));
            let mut h = 0.4 + 0.1 * clump + 0.12 * blades.max(0.0);
            // blade tufts on a jittered periodic grid: 3 short strokes fanning from a root
            let g = 9;
            let (gu, gv) = (u * g as f32, v * g as f32);
            let (cu, cv) = (gu.floor() as i32, gv.floor() as i32);
            let mut best = 0.0f32;
            let mut tip = 0.0f32;
            for dj in -1..=1 {
                for di in -1..=1 {
                    let (ci, cj) = ((cu + di).rem_euclid(g), (cv + dj).rem_euclid(g));
                    let bx = (cu + di) as f32 + 0.2 + 0.6 * rand2(ci, cj, seed ^ 81);
                    let by = (cv + dj) as f32 + 0.3 + 0.5 * rand2(ci, cj, seed ^ 82);
                    for b in 0..3 {
                        let ang = (b as f32 - 1.0) * 0.45 + (rand2(ci, cj, seed ^ (83 + b)) - 0.5) * 0.3;
                        let len = 0.45 + 0.25 * rand2(ci + b as i32, cj, seed ^ 86);
                        let (tx, ty) = (bx + ang.sin() * len, by - ang.cos() * len);
                        let (d, t) = sdf::seg(gu, gv, bx, by, tx, ty);
                        let wdt = 0.075 * (1.0 - t * 0.8);
                        if d < wdt {
                            let k = smoothstep(wdt, wdt * 0.4, d);
                            if k > best {
                                best = k;
                                tip = t;
                            }
                        }
                    }
                }
            }
            if best > 0.0 {
                c = c.mix(hx("#3d7f33").mix(hx("#a6dd6b"), tip), best * 0.85);
                h = h.max(0.5 + 0.4 * tip * best);
            }
            if var == 1 {
                // tiny flowers
                for (cx, cy, col) in [(0.35, 0.4, hx("#fff2a8")), (0.62, 0.58, hx("#ffffff")), (0.48, 0.7, hx("#ff9fc7")), (0.7, 0.33, hx("#fff2a8"))] {
                    let k = disc(u, v, cx, cy, 0.035);
                    c = c.mix(col, k);
                    h = h.max(0.8 * k);
                }
            } else if var == 2 {
                let k = disc(u, v, 0.5, 0.52, 0.16) * smoothstep(-0.1, 0.3, pf(u, v, 8, seed ^ 5, 2));
                c = c.mix(hx("#3e8a3a"), k * 0.6);
                h += 0.15 * k;
            }
            S { h, c, spec: 0.05, emit: none }
        }
        "dirt" => {
            let n = pf(u, v, 4, seed ^ 11, 4);
            let (f1, _f2, id) = voronoi_p(u * 6.0, v * 6.0, seed ^ 12, 6, 0.8);
            let f1 = f1 + 0.08 * pf(u, v, 24, seed ^ 14, 2);
            let pebble = ((id & 255) as f32 / 255.0) < 0.09 && f1 < 0.3;
            let mut c = hx("#8a6244").mix(hx("#a87d55"), 0.5 + n * 0.7);
            let mut h = 0.4 + 0.2 * n;
            if pebble {
                let k = 1.0 - f1 / 0.3;
                c = hx("#97897a").scale(0.85 + 0.2 * ((id >> 8) & 255) as f32 / 255.0);
                h = 0.45 + 0.2 * k.sqrt();
            }
            if var == 1 {
                let d = ((u - 0.5).powi(2) / 0.03 + (v - 0.5).powi(2) / 0.018).sqrt();
                if d < 1.0 {
                    c = hx("#8f8a86").scale(0.9 + 0.1 * pf(u, v, 10, seed ^ 13, 2));
                    h = 0.55 + 0.4 * (1.0 - d * d).sqrt();
                }
            } else if var == 2 {
                // two soft wheel ruts across the middle
                for rv in [0.4, 0.6] {
                    let k = smoothstep(0.06, 0.0, (v - rv).abs()) * smoothstep(0.1, 0.3, u) * smoothstep(0.9, 0.7, u);
                    h -= 0.1 * k;
                    c = c.scale(1.0 - 0.1 * k);
                }
            }
            S { h, c, spec: 0.03, emit: none }
        }
        "cobble" => {
            let (f1, f2, id) = voronoi_p(u * 4.0, v * 4.0, seed ^ 21, 4, 0.75);
            let gap = f2 - f1;
            let dome = smoothstep(0.02, 0.22, gap);
            let tone = ((id & 255) as f32 / 255.0 - 0.5) * 0.25;
            let n = pf(u, v, 8, seed ^ 22, 3);
            let mut c = hx("#8d8f96").scale(0.95 + tone + 0.08 * n);
            let mortar = 1.0 - smoothstep(0.02, 0.07, gap);
            c = c.mix(hx("#4b4440"), mortar);
            let mut h = 0.2 + 0.7 * dome.powf(0.6) + 0.05 * n;
            if var == 1 {
                // a crack across the middle stone
                let crack = (u - 0.5 + 0.12 * (v * 14.0).sin() * 0.3 - (v - 0.5) * 0.6).abs();
                let k = smoothstep(0.01, 0.0, crack) * disc(u, v, 0.5, 0.5, 0.18);
                h -= 0.35 * k;
                c = c.scale(1.0 - 0.5 * k);
            } else if var == 2 {
                // moss in the mortar
                let k = mortar * disc(u, v, 0.48, 0.5, 0.3) * smoothstep(-0.2, 0.3, pf(u, v, 10, seed ^ 23, 2));
                c = c.mix(hx("#5e8f3a"), k);
                h += 0.15 * k;
            }
            S { h, c, spec: 0.12, emit: none }
        }
        "water" => {
            let w1 = (u * std::f32::consts::TAU * 2.0 + v * std::f32::consts::TAU * 1.0 + pf(u, v, 3, seed ^ 31, 2) * 2.0).sin();
            let w2 = (v * std::f32::consts::TAU * 3.0 - u * std::f32::consts::TAU + pf(u, v, 4, seed ^ 32, 2) * 2.0).sin();
            let (f1, f2, _) = voronoi_p(u * 5.0 + 0.3 * pf(u, v, 2, seed ^ 33, 2), v * 5.0, seed ^ 34, 5, 0.9);
            let caustic = smoothstep(0.08, 0.0, f2 - f1);
            let mut c = hx("#2a7fb0").mix(hx("#3fa8d0"), 0.5 + 0.25 * (w1 + w2) * 0.5);
            c = c.add(hx("#bff4ff").scale(caustic * 0.2));
            let mut h = 0.5 + 0.06 * (w1 + w2);
            let mut spec = 0.9;
            if var == 1 {
                // lily pad with a notch
                let d = ((u - 0.52).powi(2) + (v - 0.48).powi(2)).sqrt();
                let a = (v - 0.48).atan2(u - 0.52);
                let notch = a > 0.2 && a < 0.65;
                if d < 0.14 && !notch {
                    c = hx("#4f9a3c").mix(hx("#7fc65a"), 0.5 + 0.5 * (a * 9.0).sin() * 0.3 + (1.0 - d / 0.14) * 0.3);
                    h = 0.75 + 0.1 * (1.0 - d / 0.14);
                    spec = 0.2;
                } else if d < 0.16 && !notch {
                    c = c.scale(0.75);
                }
            } else if var == 2 {
                let d = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
                let ring = (d * 60.0).sin() * smoothstep(0.25, 0.1, d) * smoothstep(0.02, 0.06, d);
                h += 0.08 * ring;
            }
            S { h, c, spec, emit: none }
        }
        "sand" => {
            let r = (u * std::f32::consts::TAU * 3.0 + v * std::f32::consts::TAU * 2.0 + pf(u, v, 2, seed ^ 41, 3) * 3.0).sin();
            let grain = rand2((u * 256.0) as i32, (v * 256.0) as i32, seed ^ 42);
            let mut c = hx("#e3c48a").mix(hx("#f0d9a6"), 0.5 + 0.35 * r).scale(0.95 + 0.08 * grain);
            let mut h = 0.5 + 0.12 * r;
            if var == 1 {
                // spiral shell
                let d = ((u - 0.5).powi(2) + (v - 0.45).powi(2)).sqrt();
                if d < 0.07 {
                    let a = (v - 0.45).atan2(u - 0.5);
                    c = hx("#fbe9e0").mix(hx("#e9a98f"), ((a * 3.0 + d * 80.0).sin() * 0.5 + 0.5) * 0.6);
                    h = 0.7 + 0.25 * (1.0 - d / 0.07);
                }
            } else if var == 2 {
                let d = ((u - 0.55).powi(2) / 0.012 + (v - 0.5).powi(2) / 0.008).sqrt();
                if d < 1.0 {
                    c = hx("#9a948d");
                    h = 0.6 + 0.35 * (1.0 - d * d).sqrt();
                }
            }
            S { h, c, spec: 0.05, emit: none }
        }
        "brick" => {
            let rows = 4.0;
            // shifted so no mortar line sits on the tile border (seams stay invisible)
            let v = (v + 0.125).fract();
            let row = (v * rows).floor();
            let off = if row as i32 % 2 == 0 { 0.125 } else { 0.375 };
            let bu = ((u + off) * 2.0).fract();
            let bv = (v * rows).fract();
            let id = (((u + off) * 2.0).floor() as i32).rem_euclid(2) * 7 + row as i32 * 13;
            let ex = (bu.min(1.0 - bu) * 2.0 * 4.0).min(bv.min(1.0 - bv) * 2.0 * 1.0 * 2.0);
            let bevel = smoothstep(0.05, 0.25, ex);
            let tone = rand2(id.rem_euclid(8), row as i32, seed ^ 51) - 0.5;
            let n = pf(u, v, 8, seed ^ 52, 3);
            let mut c = hx("#a24a3a").scale(0.9 + 0.2 * tone + 0.08 * n);
            let mortar = 1.0 - smoothstep(0.02, 0.07, ex);
            c = c.mix(hx("#c9b9a3"), mortar);
            let mut h = 0.25 + 0.65 * bevel + 0.04 * n;
            if var == 1 {
                let k = disc(u, v, 0.42, 0.58, 0.07);
                h -= 0.35 * k;
                c = c.mix(hx("#6e2f26"), k * 0.8);
            } else if var == 2 {
                let k = mortar.max(0.3 * (1.0 - bevel)) * disc(u, v, 0.55, 0.45, 0.28) * smoothstep(-0.2, 0.35, pf(u, v, 9, seed ^ 53, 2));
                c = c.mix(hx("#5e8f3a"), k);
            }
            S { h, c, spec: 0.08, emit: none }
        }
        "planks" => {
            let n_pl = 4.0;
            let v = (v + 0.125).fract();
            let p = (v * n_pl).floor();
            let pv = (v * n_pl).fract();
            let tone = rand2(p as i32, 0, seed ^ 61) - 0.5;
            let grain = (u * std::f32::consts::TAU * 7.0 + pf(u, v, 2, seed ^ 62 ^ p as u32, 3) * 6.0 + p * 3.0).sin();
            let mut c = hx("#a8743f").scale(0.92 + 0.18 * tone + 0.06 * grain);
            let groove = smoothstep(0.0, 0.06, pv.min(1.0 - pv));
            let mut h = 0.3 + 0.6 * groove + 0.03 * grain;
            c = c.scale(0.55 + 0.45 * groove);
            // nails near the plank ends (u = 0 seam, inside the tile)
            for nu in [0.06, 0.94] {
                let d = ((u - nu).powi(2) + ((pv - 0.5) / n_pl).powi(2)).sqrt();
                if d < 0.018 {
                    c = hx("#5c5e66");
                    h = 0.95;
                }
            }
            if var == 1 {
                let d = ((u - 0.5).powi(2) * 4.0 + (v - 0.62).powi(2) * 9.0).sqrt();
                if d < 0.12 {
                    c = c.scale(0.7 + 0.3 * ((d * 90.0).sin() * 0.5 + 0.5));
                }
            } else if var == 2 {
                if p == 1.0 {
                    c = c.scale(0.78);
                }
            }
            S { h, c, spec: 0.12, emit: none }
        }
        "lava" => {
            let (f1, f2, id) = voronoi_p(u * 4.0 + 0.2 * pf(u, v, 3, seed ^ 71, 2), v * 4.0, seed ^ 72, 4, 0.85);
            let gap = f2 - f1;
            let crack = 1.0 - smoothstep(0.0, 0.1, gap);
            let tone = ((id & 255) as f32 / 255.0) * 0.2;
            let n = pf(u, v, 8, seed ^ 73, 3);
            let mut c = hx("#2b1d1d").scale(0.8 + tone + 0.15 * n);
            let mut h = 0.3 + 0.6 * smoothstep(0.05, 0.3, gap) + 0.05 * n;
            let mut emit = hx("#ff6a1a").mix(hx("#ffd24a"), crack * crack).scale(crack * 1.6);
            emit = emit.add(hx("#ff4a10").scale(smoothstep(0.25, 0.08, gap) * 0.25));
            if var == 1 {
                let d = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
                if d < 0.08 {
                    c = hx("#ff7a20");
                    emit = hx("#ffb040").scale(1.3 * (1.0 - d / 0.08) + 0.5);
                    h = 0.2 + 0.4 * (1.0 - d / 0.08);
                }
            } else if var == 2 {
                emit = emit.scale(1.0 + 0.6 * disc(u, v, 0.5, 0.5, 0.3));
            }
            c = c.mix(hx("#ff8a2a"), crack * 0.8);
            S { h, c, spec: 0.3, emit }
        }
        _ => S { h: 0.5, c: hx("#ff00ff"), spec: 0.0, emit: none },
    }
}

fn tile(kind: &str, t: usize, var: u32, lit: &Lit, seed: u32) -> Canvas {
    let mut c = Canvas::new(t, t);
    let tf = t as f32;
    let e = 1.0 / tf;
    let depth = match kind {
        "water" => 2.5,
        "sand" => 3.0,
        "grass" => 5.0,
        _ => 7.0,
    };
    c.fill(|x, y| {
        let mut acc = [0.0f32; 4];
        for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let u = (x as f32 + ox) / tf;
            let v = (y as f32 + oy) / tf;
            let s = sample(kind, u, v, var, seed);
            let hx_ = sample(kind, (u + e).fract(), v, var, seed).h - sample(kind, (u - e + 1.0).fract(), v, var, seed).h;
            let hy_ = sample(kind, u, (v + e).fract(), var, seed).h - sample(kind, u, (v - e + 1.0).fract(), var, seed).h;
            let n = norm3([-hx_ * depth * tf / 64.0, -hy_ * depth * tf / 64.0, 1.0]);
            // cavity occlusion: low points are darker
            let ao = 0.55 + 0.45 * smoothstep(0.1, 0.6, s.h);
            let mut col = lit.shade(s.c, n, ao, 1.0);
            let hv = norm3([lit.l[0], lit.l[1], lit.l[2] + 1.0]);
            col = col.add(lit.color.scale(clamp01(dot3(n, hv)).powf(40.0) * s.spec));
            // edge catch-light on rims facing the light
            let rim = clamp01((n[0] * lit.l2[0] + n[1] * lit.l2[1]) * 2.0) * (1.0 - n[2]) * 0.6;
            col = col.add(s.c.mix(Rgb::WHITE, 0.5).scale(rim * 0.35));
            col = col.add(s.emit);
            let p = px(col, 1.0);
            for k in 0..4 {
                acc[k] += p[k] * 0.25;
            }
        }
        acc
    });
    c
}

pub fn render(l: &TopdownTiles, ctx: &Ctx) -> Result<SheetOut, String> {
    let t = l.tile.clamp(16, 512) as usize;
    let nv = l.variants.clamp(1, 3) as usize;
    let per_row = (6 / nv).max(1);
    let (aw, ah) = atlas_size(l);
    let lit = ctx.light.resolve(ctx)?;
    let seed = ctx.seed(l.seed, 0x70d0);
    let mut img = Canvas::new(aw, ah);
    let mut frames = vec![];
    let mut tiles: Vec<Vec<Canvas>> = vec![];
    for (i, k) in l.kinds.iter().enumerate() {
        if !MATERIALS.contains(&k.as_str()) {
            return Err(format!("unknown top-down material '{}' (available: {})", k, MATERIALS.join(", ")));
        }
        let mut vs = vec![];
        for v in 0..nv {
            let c = tile(k, t, v as u32, &lit, seed);
            let (cx, cy) = ((i % per_row) * nv + v, i / per_row);
            blit(&mut img, &c, (cx * t) as isize, (cy * t) as isize);
            let name = if v == 0 { k.clone() } else { format!("{}_{}", k, v + 1) };
            frames.push(Frame::new(&name, cx * t, cy * t, t, t).role(k).seamless());
            vs.push(c);
        }
        tiles.push(vs);
    }
    let mut extras = vec![];
    if l.preview {
        // each material as a 3x3 block of random variants: proves seams and variant mixing
        let gap = t / 4;
        let cols = 4usize.min(tiles.len());
        let rows = (tiles.len() + cols - 1) / cols;
        let (pw, ph) = (cols * 3 * t + (cols + 1) * gap, rows * 3 * t + (rows + 1) * gap);
        let mut p = Canvas::new(pw, ph);
        let bg = Rgb::from_hex("#1d2030").unwrap();
        p.fill(|_, _| px(bg, 1.0));
        let mut rng = Rng::new(seed, 5);
        for (i, vs) in tiles.iter().enumerate() {
            let (bx, by) = (gap + (i % cols) * (3 * t + gap), gap + (i / cols) * (3 * t + gap));
            for r in 0..3 {
                for c in 0..3 {
                    let v = if rng.f() < 0.55 { 0 } else { rng.int(vs.len()) };
                    blit(&mut p, &vs[v], (bx + c * t) as isize, (by + r * t) as isize);
                }
            }
        }
        extras.push(("preview".to_string(), p, false));
    }
    let meta = serde_json::json!({"kind": "topdown_tiles", "tile_size": t, "variants": nv, "note": "every tile is seamless with itself and with the other variants of its material; mix variants at random"});
    Ok(SheetOut { image: img, frames, extras, meta })
}
