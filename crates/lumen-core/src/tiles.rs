//! Seamless game tiles (every function is periodic over the tile, so tiles repeat without seams).

use crate::canvas::{px_from, Canvas};
use crate::color::Rgb;
use crate::layers2d::Ctx;
use crate::noise::*;
use crate::scene::Tileset;

pub const KINDS: &[&str] = &["grass", "stone", "water", "sand", "dirt", "brick", "wood", "snow", "lava"];

fn hx(s: &str) -> Rgb {
    Rgb::from_hex(s).unwrap()
}

/// periodic fbm over the unit tile
fn pf(u: f32, v: f32, n: i32, seed: u32, oct: u32) -> f32 {
    fbm_p(u * n as f32, v * n as f32, seed, oct, 0.5, n, n)
}

fn bevel(edge: f32, width: f32) -> f32 {
    smoothstep(0.0, width, edge)
}

pub fn tile_color(kind: &str, u: f32, v: f32, lx: i32, ly: i32, t: i32, seed: u32) -> Rgb {
    let grain = (rand2(lx.rem_euclid(t), ly.rem_euclid(t), seed ^ 0xf00) - 0.5) * 0.06;
    match kind {
        "grass" => {
            let n = pf(u, v, 4, seed, 4);
            let base = hx("#4c9a4a").mix(hx("#6fbf5a"), 0.5 + n * 0.9);
            let mut c = base;
            // blades: short strokes in a periodic grid
            let g = 14;
            let (gu, gv) = (u * g as f32, v * g as f32);
            for dj in -1..=1 {
                for di in -1..=1 {
                    let ci = (gu.floor() as i32 + di).rem_euclid(g);
                    let cj = (gv.floor() as i32 + dj).rem_euclid(g);
                    let bx = gu.floor() + di as f32 + rand2(ci, cj, seed ^ 1);
                    let by = gv.floor() + dj as f32 + rand2(ci, cj, seed ^ 2);
                    let tilt = (rand2(ci, cj, seed ^ 3) - 0.5) * 0.8;
                    let len = 0.6 + 0.5 * rand2(ci, cj, seed ^ 4);
                    let t_ = ((by - gv) / len).clamp(0.0, 1.0);
                    let xx = bx + tilt * (1.0 - t_) * len;
                    let d = (gu - xx).abs();
                    let inside = gv <= by && gv >= by - len;
                    if inside && d < 0.09 * (t_ + 0.2) {
                        let light = rand2(ci, cj, seed ^ 5) > 0.5;
                        c = if light { c.mix(hx("#a6e07a"), 0.55 * (1.0 - t_)) } else { c.mix(hx("#2f6e3a"), 0.5) };
                    }
                }
            }
            let fl = voronoi_p(u * 6.0, v * 6.0, seed ^ 0x77, 6, 0.9);
            if rand2((fl.2 & 0xff) as i32, 0, seed) < 0.08 && fl.0 < 0.08 {
                c = if fl.2 & 1 == 0 { hx("#fff3b0") } else { hx("#ffffff") };
            }
            c.scale(1.0 + grain)
        }
        "stone" => {
            let (f1, f2, id) = voronoi_p(u * 4.0, v * 4.0, seed, 4, 0.8);
            let edge = f2 - f1;
            let tone = (id & 0xff) as f32 / 255.0;
            let stone = hx("#8b8f98").mix(hx("#a9aeb6"), tone).mix(hx("#7a7f87"), (pf(u, v, 8, seed ^ 9, 3) * 0.5 + 0.5) * 0.5);
            let mortar = hx("#4a4d55");
            let b = bevel(edge, 0.09);
            // fake top-left light on each stone dome
            let (f1b, _, _) = voronoi_p(u * 4.0 + 0.02, v * 4.0 + 0.02, seed, 4, 0.8);
            let lit = ((f1b - f1) * 18.0).clamp(-1.0, 1.0);
            let c = stone.scale(1.0 + lit * 0.12 * b);
            mortar.mix(c, b).scale(1.0 + grain)
        }
        "water" => {
            let w1 = pf(u, v, 3, seed, 3);
            let (f1, f2, _) = voronoi_p(u * 5.0 + w1 * 0.6, v * 5.0 + w1 * 0.6, seed ^ 3, 5, 1.0);
            let caustic = 1.0 - smoothstep(0.0, 0.12, f2 - f1);
            let base = hx("#2f7fd0").mix(hx("#3fa0e6"), 0.5 + 0.6 * pf(u, v, 2, seed ^ 5, 3));
            base.mix(hx("#bfe9ff"), caustic * 0.55)
        }
        "sand" => {
            let r = ((v * 5.0 + 0.6 * pf(u, v, 2, seed, 3)) * std::f32::consts::TAU).sin();
            let base = hx("#e8c98f").mix(hx("#f2dcac"), 0.5 + 0.5 * r * 0.6);
            let speck = rand2(lx.rem_euclid(t), ly.rem_euclid(t), seed ^ 0x51);
            let c = if speck > 0.985 { base.mix(hx("#b88a4f"), 0.6) } else { base };
            c.scale(1.0 + grain)
        }
        "dirt" => {
            let n = pf(u, v, 4, seed, 5);
            let base = hx("#7a5233").mix(hx("#94683f"), 0.5 + n);
            let (f1, _, id) = voronoi_p(u * 7.0, v * 7.0, seed ^ 8, 7, 0.9);
            let peb = if id & 7 == 0 { 1.0 - smoothstep(0.12, 0.2, f1) } else { 0.0 };
            base.mix(hx("#a88c6e"), peb * 0.8).scale(1.0 + grain)
        }
        "brick" => {
            let rows = 4.0;
            let cols = 2.0;
            let rv = v * rows;
            let row = rv.floor();
            let off = if (row as i32) % 2 == 1 { 0.5 } else { 0.0 };
            let ru = u * cols + off;
            let fx = ru - ru.floor();
            let fy = rv - row;
            let id = hash2(ru.floor().rem_euclid(cols) as i32, row as i32, seed);
            let edge = (fx.min(1.0 - fx) / cols * 1.0).min(fy.min(1.0 - fy) / rows);
            let tone = (id & 0xff) as f32 / 255.0;
            let brick = hx("#b5553c").mix(hx("#c96f4f"), tone).scale(1.0 + pf(u, v, 8, seed ^ id, 3) * 0.1);
            let b = bevel(edge, 0.018);
            let lit = if fy < 0.2 { 0.08 } else if fy > 0.85 { -0.1 } else { 0.0 };
            hx("#d9cbb5").scale(0.85).mix(brick.scale(1.0 + lit), b).scale(1.0 + grain)
        }
        "wood" => {
            let planks = 4.0;
            let pu = u * planks;
            let pi = pu.floor();
            let fx = pu - pi;
            let id = hash2(pi as i32, 0, seed);
            let g = pf(u * 0.25 + (id & 15) as f32 * 0.1, v, 4, seed ^ id, 3);
            let ring = ((g * 9.0 + fx * 2.0) * std::f32::consts::PI).sin() * 0.5 + 0.5;
            let tone = (id & 0xff) as f32 / 255.0;
            let wood = hx("#9a6a3f").mix(hx("#b8834f"), tone * 0.7).mix(hx("#7d5230"), ring * 0.35);
            let gap = bevel(fx.min(1.0 - fx), 0.03);
            hx("#3d2a1b").mix(wood, gap).scale(1.0 + grain)
        }
        "snow" => {
            let n = pf(u, v, 3, seed, 4);
            let base = hx("#e8f0fa").mix(hx("#ffffff"), 0.5 + n);
            let sp = rand2(lx.rem_euclid(t), ly.rem_euclid(t), seed ^ 0x9);
            if sp > 0.992 { hx("#bcd3f0") } else { base }
        }
        "lava" => {
            let w1 = pf(u, v, 2, seed, 3);
            let (f1, f2, _) = voronoi_p(u * 4.0 + w1, v * 4.0 + w1, seed ^ 3, 4, 1.0);
            let crack = 1.0 - smoothstep(0.0, 0.18, f2 - f1);
            let crust = hx("#2b1612").mix(hx("#4a2219"), 0.5 + pf(u, v, 6, seed, 3));
            crust.mix(hx("#ff7a1a").mix(hx("#ffd23f"), crack * crack), crack)
        }
        _ => hx("#ff00ff"),
    }
}

pub fn render(l: &Tileset, ctx: &Ctx, out: &mut Canvas) -> Result<(), String> {
    for k in &l.kinds {
        if !KINDS.contains(&k.as_str()) {
            return Err(format!("unknown tile kind '{}'. Available: {}", k, KINDS.join(", ")));
        }
    }
    let t = l.tile.max(8) as i32;
    let cols = l.columns.max(1) as i32;
    let seed = ctx.seed(l.seed, 0x900);
    out.fill(|x, y| {
        let (cx, cy) = (x as i32 / t, y as i32 / t);
        let idx = (cy * cols + cx) as usize;
        if cx >= cols || idx >= l.kinds.len() {
            return [0.0; 4];
        }
        let lx = x as i32 % t;
        let ly = y as i32 % t;
        // 2x2 supersample for crisp but smooth detail
        let mut acc = Rgb::BLACK;
        for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let u = (lx as f32 + sx) / t as f32;
            let v = (ly as f32 + sy) / t as f32;
            acc = acc.add(tile_color(&l.kinds[idx], u, v, lx, ly, t, seed.wrapping_add(idx as u32 * 0)));
        }
        px_from(acc.scale(0.25), 1.0)
    });
    Ok(())
}
