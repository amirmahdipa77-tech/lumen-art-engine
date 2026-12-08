//! Platformer terrain: an autotile / 9-slice set (top, sides, corners, inner corners, floating
//! platform pieces, centre variants) that joins seamlessly in any combination, lit by the scene
//! light with grass caps, lit lips, bevelled rims, embedded stones and occlusion; plus decoration
//! sprites and a level preview assembled from the tiles.

use super::env::{Crown, Foot, Rock, Tuft};
use super::sheet::{blit, crop_px, Frame, SheetOut};
use super::*;
use crate::canvas::Canvas;
use crate::color::Rgb;
use crate::layers2d::Ctx;
use crate::noise::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TerrainTiles {
    /// tile size in pixels
    pub tile: u32,
    /// grass | snow | moss_stone
    pub material: String,
    pub top: String,
    pub soil: String,
    pub rock: String,
    pub foliage: String,
    pub foliage_dark: String,
    pub accent: String,
    /// also render bushes, rocks, tufts, flowers as separate sprites
    pub decorations: bool,
    /// also render a small level built from the tiles (out_preview.png)
    pub preview: bool,
    pub sky_top: String,
    pub sky_bottom: String,
    pub seed: u32,
}
impl Default for TerrainTiles {
    fn default() -> Self {
        let s = |x: &str| x.to_string();
        TerrainTiles {
            tile: 128,
            material: s("grass"),
            top: s("#74bd45"),
            soil: s("#6e4a33"),
            rock: s("#8f8a86"),
            foliage: s("#5aa63e"),
            foliage_dark: s("#1d5240"),
            accent: s("#ffcf5a"),
            decorations: true,
            preview: true,
            sky_top: s("#5aa6e6"),
            sky_bottom: s("#dff1f2"),
            seed: 0,
        }
    }
}

const COLS: usize = 8;
const TILE_ROWS: usize = 3;
const DECO_ROWS: usize = 2;
/// decoration ground line, in tiles above the frame bottom
const GROUND: f32 = 0.12;

pub fn atlas_size(l: &TerrainTiles) -> (usize, usize) {
    let t = l.tile.clamp(16, 512) as usize;
    (COLS * t, (TILE_ROWS + if l.decorations { DECO_ROWS } else { 0 }) * t)
}

/// Which sides of a tile are open (air) and which inner corner is notched.
#[derive(Clone, Copy, Default)]
struct Kind {
    top: bool,
    bottom: bool,
    left: bool,
    right: bool,
    // inner corners (diagonal air): tl, tr, bl, br
    itl: bool,
    itr: bool,
    ibl: bool,
    ibr: bool,
    variant: u32,
}

fn kind(name: &str) -> Kind {
    let mut k = Kind::default();
    match name {
        "tl" => (k.top, k.left) = (true, true),
        "t" | "t_2" => k.top = true,
        "tr" => (k.top, k.right) = (true, true),
        "l" => k.left = true,
        "c" | "c_2" | "c_3" => {}
        "r" => k.right = true,
        "bl" => (k.bottom, k.left) = (true, true),
        "b" | "b_2" => k.bottom = true,
        "br" => (k.bottom, k.right) = (true, true),
        "itl" => k.itl = true,
        "itr" => k.itr = true,
        "ibl" => k.ibl = true,
        "ibr" => k.ibr = true,
        "pl" => (k.top, k.bottom, k.left) = (true, true, true),
        "pm" => (k.top, k.bottom) = (true, true),
        "pr" => (k.top, k.bottom, k.right) = (true, true, true),
        "p1" => (k.top, k.bottom, k.left, k.right) = (true, true, true, true),
        _ => {}
    }
    k.variant = if name.ends_with("_2") { 1 } else if name.ends_with("_3") { 2 } else { 0 };
    k
}

const LAYOUT: [[&str; COLS]; TILE_ROWS] = [
    ["tl", "t", "t_2", "tr", "itl", "itr", "p1", "c_3"],
    ["l", "c", "c_2", "r", "ibl", "ibr", "pl", "pr"],
    ["bl", "b", "b_2", "br", "pm", "", "", ""],
];

fn role(name: &str) -> &'static str {
    match name {
        "tl" => "corner_top_left",
        "t" | "t_2" => "top",
        "tr" => "corner_top_right",
        "l" => "left",
        "c" | "c_2" | "c_3" => "center",
        "r" => "right",
        "bl" => "corner_bottom_left",
        "b" | "b_2" => "bottom",
        "br" => "corner_bottom_right",
        "itl" => "inner_top_left",
        "itr" => "inner_top_right",
        "ibl" => "inner_bottom_left",
        "ibr" => "inner_bottom_right",
        "pl" => "platform_left",
        "pm" => "platform_middle",
        "pr" => "platform_right",
        "p1" => "platform_single",
        _ => "",
    }
}

struct Mat {
    top: Rgb,
    top_lit: Rgb,
    top_dark: Rgb,
    soil: Rgb,
    rock: Rgb,
    snow: bool,
}

/// periodic (per tile) 1D noise in [-1, 1]
fn pn(v: f32, t: f32, freq: i32, seed: u32) -> f32 {
    fbm_p(v / t * freq as f32, 0.37, seed, 3, 0.5, freq, 0)
}

fn shade_tile(k: Kind, x: f32, y: f32, t: f32, m: &Mat, lit: &Lit, seed: u32) -> Px {
    let mt = 0.24 * t;
    let ms = 0.07 * t;
    let mb = 0.1 * t;
    let wt = pn(x, t, 2, seed ^ 1) * 0.022 * t;
    let wl = pn(y, t, 2, seed ^ 2) * 0.02 * t;
    let wr = pn(y, t, 2, seed ^ 3) * 0.02 * t;
    let wb = pn(x, t, 3, seed ^ 4) * 0.03 * t;
    let big = 1e6f32;
    let dt = if k.top { y - (mt + wt) } else { big };
    let db = if k.bottom { (t - mb - wb) - y } else { big };
    let dl = if k.left { x - (ms + wl) } else { big };
    let dr = if k.right { (t - ms - wr) - x } else { big };
    let r = 0.12 * t;
    let round = |a: f32, b: f32| -> f32 {
        if a < r && b < r {
            r - ((r - a).powi(2) + (r - b).powi(2)).sqrt()
        } else {
            a.min(b)
        }
    };
    let mut d = dt.min(db).min(dl).min(dr);
    if k.top && k.left {
        d = d.min(round(dt, dl));
    }
    if k.top && k.right {
        d = d.min(round(dt, dr));
    }
    if k.bottom && k.left {
        d = d.min(round(db, dl));
    }
    if k.bottom && k.right {
        d = d.min(round(db, dr));
    }
    // inner corner notches: air quarter where the neighbours' surfaces meet
    let mut notch_top = false;
    let rr = 0.05 * t;
    let notch = |nx: f32, ny: f32| -> f32 {
        // signed distance into solid from an air quarter {nx<0, ny<0} with a rounded (filleted) corner
        let qx = nx + rr;
        let qy = ny + rr;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rr
    };
    let ntl = mt + pn(x, t, 2, seed ^ 1) * 0.022 * t;
    if k.itl {
        let nd = notch(x - (ms + pn(y, t, 2, seed ^ 3) * 0.02 * t), y - ntl);
        if nd < d {
            d = nd;
            notch_top = (y - ntl) >= (x - ms) - 0.5;
        }
    }
    if k.itr {
        let nd = notch((t - ms - pn(y, t, 2, seed ^ 2) * 0.02 * t) - x, y - ntl);
        if nd < d {
            d = nd;
            notch_top = (y - ntl) >= ((t - ms) - x) - 0.5;
        }
    }
    let nbl = t - mb - pn(x, t, 3, seed ^ 4) * 0.03 * t;
    if k.ibl {
        let nd = notch(x - (ms + pn(y, t, 2, seed ^ 3) * 0.02 * t), nbl - y);
        d = d.min(nd);
    }
    if k.ibr {
        let nd = notch((t - ms - pn(y, t, 2, seed ^ 2) * 0.02 * t) - x, nbl - y);
        d = d.min(nd);
    }

    // grass blades standing on top surfaces (in the air just above the cap)
    let top_surface = (k.top && dt <= dl.min(dr) + 0.5) || notch_top || ((k.itl || k.itr) && y < ntl + 0.3 * t && d < 0.0 && (y - ntl).abs() < 0.12 * t);
    let mut out: Px = [0.0; 4];
    let surf_y = mt + wt;
    if (k.top || k.itl || k.itr) && y < surf_y + 2.0 && y > surf_y - 0.14 * t {
        // allowed horizontal span for blades
        let ok_x = |xx: f32| -> bool {
            let left_ok = !k.left || xx > ms + 0.06 * t;
            let right_ok = !k.right || xx < t - ms - 0.06 * t;
            let notch_l = !k.itl || xx < ms - 0.04 * t;
            let notch_r = !k.itr || xx > t - ms + 0.04 * t;
            (k.top && left_ok && right_ok) || (k.itl && notch_l) || (k.itr && notch_r)
        };
        let nbl = 14;
        for i in 0..nbl {
            let bx0 = (i as f32 + rand2(i, 0, seed ^ 9) * 0.8) / nbl as f32 * t;
            for off in [-t, 0.0, t] {
                let bx = bx0 + off;
                if !ok_x(bx.rem_euclid(t)) && off == 0.0 {
                    continue;
                }
                if off != 0.0 && !(k.top && !k.left && !k.right) {
                    continue;
                }
                let hgt = t * (0.05 + 0.06 * rand2(i, 1, seed ^ 9));
                let lean = (rand2(i, 2, seed ^ 9) - 0.5) * 0.6 * hgt;
                let base_y = mt + pn(bx.rem_euclid(t), t, 2, seed ^ 1) * 0.022 * t + 2.0;
                let tt = (base_y - y) / hgt;
                if !(0.0..=1.0).contains(&tt) {
                    continue;
                }
                let cx = bx + lean * tt * tt;
                let hw = t * 0.011 * (1.0 - tt) + 0.3;
                let a = clamp01(hw - (x - cx).abs() + 0.5);
                if a > 0.0 {
                    let c = m.top.mix(m.top_lit, 0.3 + 0.6 * tt);
                    let c = lit.shade(c, [lit.l2[0] * 0.3, -0.6, 0.75], 0.85 + 0.15 * tt, 1.0);
                    out = over(out, px(c, a));
                }
            }
        }
    }
    let a = cov(-d);
    if a <= 0.0 {
        return if out[3] > 0.0 { out } else { [0.0; 4] };
    }
    // nearest surface orientation
    let sides = [(dt, [0.0f32, -1.0]), (db, [0.0, 1.0]), (dl, [-1.0, 0.0]), (dr, [1.0, 0.0])];
    let mut nrm = [0.0f32, 0.0];
    let mut wsum = 0.0;
    for (dd, n) in sides {
        if dd < big * 0.5 {
            let wgt = (-(dd.max(0.0)) / (0.05 * t)).exp();
            nrm[0] += n[0] * wgt;
            nrm[1] += n[1] * wgt;
            wsum += wgt;
        }
    }
    if notch_top {
        nrm = [0.0, -1.0];
        wsum = 1.0;
    }
    let edge_n = if wsum > 1e-4 { let l = (nrm[0] * nrm[0] + nrm[1] * nrm[1]).sqrt().max(1e-4); [nrm[0] / l, nrm[1] / l] } else { [0.0, 0.0] };
    let dd = d.max(0.0);
    // interior soil (tile-periodic so every interior tile joins any other)
    let per = 3;
    let n1 = fbm_p(x / t * per as f32, y / t * per as f32, seed ^ 11, 4, 0.5, per, per);
    let band = ((y / t) * std::f32::consts::TAU * 2.0 + n1 * 2.0).sin() * 0.5 + 0.5;
    let speck = fbm_p(x / t * 12.0, y / t * 12.0, seed ^ 14, 2, 0.5, 12, 12);
    let mut alb = m.soil.scale(0.84 + 0.1 * band + 0.12 * n1 + 0.08 * smoothstep(0.25, 0.5, speck) - 0.08 * smoothstep(-0.25, -0.5, speck));
    let mut n3 = [0.0f32, 0.0, 1.0];
    // embedded stones: periodic voronoi; variants add a big stone / pebble cluster in the middle
    let (f1, f2, id) = voronoi_p(x / t * 5.0, y / t * 5.0, seed ^ 12, 5, 0.7);
    let stone_sel = false && ((id & 0xff) as f32 / 255.0) < 0.2;
    let stone = |cd: f32, shade: f32, alb: &mut Rgb, n3: &mut [f32; 3]| {
        if cd < 0.0 {
            return;
        }
        let k = smoothstep(0.0, 0.18, cd);
        *alb = m.rock.scale(0.42 + 0.15 * shade).mix(m.soil, 0.5);
        *n3 = norm3([-0.45 * (1.0 - k) * lit.l2[0].signum() * -1.0, -0.5 * (1.0 - k), 0.6 + k]);
    };
    if stone_sel && dd > 0.14 * t {
        // rounded pebble inside its cell, slightly squashed, darker than the soil
        let rr = 0.3 + 0.08 * (((id >> 16) & 0xff) as f32 / 255.0);
        let wob = fbm_p(x / t * 16.0, y / t * 16.0, seed ^ 13, 2, 0.5, 16, 16) * 0.06;
        let cd = (rr - f1 + wob) / rr;
        stone(cd, ((id >> 8) & 0xff) as f32 / 255.0, &mut alb, &mut n3);
        if cd < 0.0 && cd > -0.18 {
            alb = alb.scale(0.78);
        }
        let _ = f2;
    }
    if k.variant == 1 && dd > 0.2 * t {
        let cx = 0.55 * t;
        let cy = 0.62 * t;
        let rd = sdf::ellipse(x, y, cx, cy, 0.2 * t, 0.13 * t);
        if rd < 0.0 {
            let cd = -rd / (0.13 * t);
            stone(cd, 0.8, &mut alb, &mut n3);
        } else if rd < 2.0 {
            alb = alb.scale(0.65);
        }
    }
    if k.variant == 2 && dd > 0.2 * t {
        for (i, (cx, cy, rr)) in [(0.35, 0.45, 0.06), (0.5, 0.55, 0.045), (0.62, 0.42, 0.05), (0.42, 0.68, 0.04)].iter().enumerate() {
            let rd = sdf::circle(x, y, cx * t, cy * t, rr * t);
            if rd < 0.0 {
                stone(-rd / (rr * t), 0.4 + 0.15 * i as f32, &mut alb, &mut n3);
            } else if rd < 1.5 {
                alb = alb.scale(0.7);
            }
        }
    }
    // occlusion near surfaces (inside only): under the grass, inside walls, above the underside
    let grass_th = if top_surface || (k.top && dt < 0.4 * t) {
        let drip = (pn(x, t, 7, seed ^ 21) * 0.5 + 0.5).powf(3.0) * 0.12 * t + (pn(x, t, 16, seed ^ 22) * 0.5 + 0.5).powf(5.0) * 0.07 * t;
        if m.snow { 0.14 * t + drip * 0.6 } else { 0.13 * t + drip }
    } else {
        0.0
    };
    let from_top = if notch_top { y - ntl } else { dt };
    let in_grass = grass_th > 0.0 && from_top < grass_th && from_top > -2.0;
    let mut c;
    if in_grass {
        let tt = clamp01(from_top / grass_th);
        let n = norm3([edge_n[0] * 0.5, -0.85 + 0.6 * tt, 0.5 + 0.4 * tt]);
        let streak = fbm_p(x / t * 24.0, y / t * 3.0, seed ^ 23, 2, 0.5, 24, 3);
        let mut ga = m.top.mix(m.top_dark, tt * tt * 0.8).scale(0.95 + 0.1 * streak);
        ga = ga.mix(m.top_lit, (1.0 - tt).powi(3) * 0.6);
        c = lit.shade(ga, n, 1.0 - 0.2 * tt, 1.0);
        // lit lip at the very top
        c = c.add(lit.color.mul(m.top_lit).scale(smoothstep(3.0, 0.0, from_top) * 0.3));
        // dark contact under the drips
        c = c.scale(1.0 - 0.3 * smoothstep(grass_th - 3.0, grass_th, from_top));
    } else {
        let below_grass = if grass_th > 0.0 { from_top - grass_th } else { big };
        let ao_grass = 1.0 - 0.5 * (-below_grass.max(0.0) / (0.07 * t)).exp() * lit.ao;
        // side / underside rim: bevel catching the light, then a cooler darker face
        let rim_w = 0.07 * t;
        let side_like = edge_n[1] > -0.5;
        let mut n = n3;
        let mut ao = ao_grass;
        if side_like && dd < rim_w {
            let k2 = 1.0 - dd / rim_w;
            n = norm3([edge_n[0] * k2 * 0.9 + n3[0] * 0.3, edge_n[1] * k2 * 0.9 + n3[1] * 0.3, 0.45 + 0.55 * (1.0 - k2)]);
            alb = alb.mix(m.rock.mix(m.soil, 0.4), k2 * 0.6);
        }
        if side_like {
            ao *= 1.0 - 0.25 * (-dd / (0.12 * t)).exp() * lit.ao;
        }
        if edge_n[1] > 0.5 {
            // underside: shadowed
            ao *= 0.55 + 0.45 * smoothstep(0.0, 0.25 * t, dd);
        }
        c = lit.shade(alb, n, ao, 1.0);
        if m.snow && k.top && below_grass < 0.04 * t {
            c = c.lerp(Rgb::new(0.85, 0.9, 1.0), 0.2);
        }
    }
    // crisp dark outline for readability
    let outline = smoothstep(2.2, 0.6, d);
    c = c.lerp(m.soil.scale(0.25), outline * 0.75);
    over(px(c, a), out)
}

fn tile_canvas(name: &str, t: usize, m: &Mat, lit: &Lit, seed: u32) -> Canvas {
    let k = kind(name);
    let mut c = Canvas::new(t, t);
    let tf = t as f32;
    c.fill(|x, y| {
        // 2x2 supersampling for crisp, clean edges
        let mut acc = [0.0f32; 4];
        for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let p = shade_tile(k, x as f32 + ox, y as f32 + oy, tf, m, lit, seed);
            for i in 0..4 {
                acc[i] += p[i] * 0.25;
            }
        }
        acc
    });
    c
}

pub fn render(l: &TerrainTiles, ctx: &Ctx) -> Result<SheetOut, String> {
    let t = l.tile.clamp(16, 512) as usize;
    let (aw, ah) = atlas_size(l);
    let lit = ctx.light.resolve(ctx)?;
    let snow = l.material == "snow";
    let top = ctx.c(&l.top)?;
    let m = Mat {
        top,
        top_lit: if snow { Rgb::new(1.0, 1.0, 1.0) } else { top.mix(Rgb::new(1.0, 0.96, 0.6), 0.45) },
        top_dark: if snow { top.mix(Rgb::new(0.45, 0.55, 0.85), 0.5) } else { top.mix(Rgb::new(0.05, 0.22, 0.2), 0.55) },
        soil: ctx.c(&l.soil)?,
        rock: ctx.c(&l.rock)?,
        snow,
    };
    let seed = ctx.seed(l.seed, 0x7e11);
    let mut img = Canvas::new(aw, ah);
    let mut frames = vec![];
    let mut tiles: Vec<(String, Canvas)> = vec![];
    for (ry, row) in LAYOUT.iter().enumerate() {
        for (cx, name) in row.iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            let c = tile_canvas(name, t, &m, &lit, seed);
            blit(&mut img, &c, (cx * t) as isize, (ry * t) as isize);
            frames.push(Frame::new(name, cx * t, ry * t, t, t).role(role(name)).seamless());
            tiles.push((name.to_string(), c));
        }
    }
    // decorations
    let mut decos: Vec<(String, Canvas)> = vec![];
    let mut pivots: Vec<serde_json::Value> = vec![];
    if l.decorations {
        let leaf = ctx.c(&l.foliage)?;
        let leaf_d = ctx.c(&l.foliage_dark)?;
        let acc = ctx.c(&l.accent)?;
        let tf = t as f32;
        let u = tf / 128.0;
        let specs: [(&str, usize, usize); 10] = [
            ("bush_a", 2, 1),
            ("bush_b", 1, 1),
            ("rock_a", 1, 1),
            ("rock_b", 1, 1),
            ("tuft_a", 1, 1),
            ("tuft_b", 1, 1),
            ("flowers", 1, 1),
            ("mushrooms", 1, 1),
            ("pebbles", 1, 1),
            ("tree", 2, 2),
        ];
        let mut rng = Rng::new(seed, 77);
        let positions = [(0, 3), (2, 3), (3, 3), (4, 3), (5, 3), (6, 3), (7, 3), (0, 4), (1, 4), (2, 3)];
        let _ = positions;
        // pack: row 3 = bush_a(2) bush_b rock_a rock_b tuft_a tuft_b flowers ; row 4 = mushrooms pebbles tree(2x1 scaled) ...
        let mut cursor = (0usize, TILE_ROWS);
        let _ = &mut pivots;
        for (name, cw, chh) in specs.iter() {
            let (cw, chh) = if *name == "tree" { (2, 1) } else { (*cw, *chh) };
            if cursor.0 + cw > COLS {
                cursor = (0, cursor.1 + 1);
            }
            if cursor.1 >= TILE_ROWS + DECO_ROWS {
                break;
            }
            let (w, h) = (cw * t, chh * t);
            // draw on a roomy canvas, then fit into the frame with transparent padding
            let (bw2, bh2) = (w * 2, h * 2);
            let mut c = Canvas::new(bw2, bh2);
            let base = bh2 as f32 * 0.7;
            let cxp = bw2 as f32 * 0.5;
            let w = bw2;
            let h = bh2;
            let mut objs: Vec<Box<dyn Obj>> = vec![];
            let pl = Arc::new(vec![]);
            let mut foot = Foot { x: cxp, y: base, w: 0.3 * tf, h: 0.3 * tf };
            match *name {
                "bush_a" => {
                    objs.push(Box::new(Crown::new(&mut rng, cxp, base, 0.62 * tf, 1.5 * tf, 0.0, leaf, leaf_d, leaf_d, lit, u)));
                    foot = Foot { x: cxp, y: base, w: 1.3 * tf, h: 0.4 * tf };
                }
                "bush_b" => {
                    objs.push(Box::new(Crown::new(&mut rng, cxp, base, 0.5 * tf, 0.78 * tf, 0.0, leaf.mix(leaf_d, 0.15), leaf_d, leaf_d, lit, u)));
                    foot = Foot { x: cxp, y: base, w: 0.7 * tf, h: 0.3 * tf };
                }
                "rock_a" => {
                    objs.push(Box::new(Rock::new(&mut rng, cxp, base, 0.34 * tf, 0.42 * tf, m.rock, Some(top.scale(0.8)), lit, pl.clone(), u, w as f32, false)));
                    foot = Foot { x: cxp, y: base, w: 0.7 * tf, h: 0.3 * tf };
                }
                "rock_b" => {
                    objs.push(Box::new(Rock::new(&mut rng, cxp - 0.1 * tf, base, 0.25 * tf, 0.26 * tf, m.rock.scale(0.95), Some(top.scale(0.8)), lit, pl.clone(), u, w as f32, false)));
                    objs.push(Box::new(Rock::new(&mut rng, cxp + 0.22 * tf, base, 0.13 * tf, 0.13 * tf, m.rock, None, lit, pl.clone(), u, w as f32, false)));
                    foot = Foot { x: cxp, y: base, w: 0.7 * tf, h: 0.2 * tf };
                }
                "tuft_a" | "tuft_b" => {
                    let hh = if *name == "tuft_a" { 0.45 } else { 0.32 } * tf;
                    objs.push(Box::new(Tuft::new(&mut rng, cxp, base, hh, 0.35 * tf, top.mix(leaf_d, 0.5), m.top_lit, lit, u)));
                    foot = Foot { x: cxp, y: base, w: 0.35 * tf, h: 0.05 * tf };
                }
                "flowers" => {
                    objs.push(Box::new(Tuft::new(&mut rng, cxp, base, 0.3 * tf, 0.4 * tf, top.mix(leaf_d, 0.5), m.top_lit, lit, u)));
                    for i in 0..4 {
                        let fx = cxp + (i as f32 - 1.5) * 0.14 * tf;
                        let fh = rng.range(0.32, 0.5) * tf;
                        objs.push(Box::new(super::env::flower(fx, base, fh, 0.06 * tf, if i % 2 == 0 { acc } else { Rgb::new(0.95, 0.95, 1.0) }, top.scale(0.6), lit)));
                    }
                    foot = Foot { x: cxp, y: base, w: 0.5 * tf, h: 0.05 * tf };
                }
                "mushrooms" => {
                    for (i, (dx, hh, rr)) in [(-0.16, 0.36, 0.17), (0.12, 0.24, 0.12), (0.3, 0.15, 0.08)].iter().enumerate() {
                        let mx = cxp + dx * tf;
                        let _ = i;
                        objs.push(Box::new(super::env::mushroom(mx, base, hh * tf, rr * tf, Rgb::new(0.78, 0.16, 0.14), Rgb::new(0.92, 0.88, 0.8), None, false, lit, u, 0.05)));
                    }
                    foot = Foot { x: cxp, y: base, w: 0.5 * tf, h: 0.1 * tf };
                }
                "pebbles" => {
                    for (dx, rr) in [(-0.25, 0.08), (-0.05, 0.11), (0.18, 0.07), (0.32, 0.05)] {
                        objs.push(Box::new(Rock::new(&mut rng, cxp + dx * tf, base, rr * tf * 1.3, rr * tf, m.rock, None, lit, pl.clone(), u, w as f32, false)));
                    }
                    foot = Foot { x: cxp, y: base, w: 0.7 * tf, h: 0.05 * tf };
                }
                "tree" => {
                    // a small tree fits 2x1 cells: crown wide
                    objs.push(Box::new(Crown::new(&mut rng, cxp, base, 0.88 * tf, 1.25 * tf, 0.3, leaf, leaf_d, Rgb::new(0.36, 0.24, 0.17), lit, u)));
                    foot = Foot { x: cxp, y: base, w: 0.5 * tf, h: 0.8 * tf };
                }
                _ => {}
            }
            // soft contact shadow baked into the sprite so it sits on any ground
            let sh = super::env::contact_shadow(foot, w, h, &lit, u);
            comp(&mut c, &sh);
            let mut layer = Canvas::new(w, h);
            draw(&mut layer, &objs, false);
            comp(&mut c, &layer);
            let (w, h) = (cw * t, chh * t);
            let c = fit(&c, w, h, (0.04 * tf).max(3.0), base, h as f32 - GROUND * tf);
            let _ = GROUND;
            blit(&mut img, &c, (cursor.0 * t) as isize, (cursor.1 * t) as isize);
            frames.push(Frame::new(name, cursor.0 * t, cursor.1 * t, w, h).role("decoration"));
            pivots.push(serde_json::json!({"name": name, "pivot": [0.5, (h as f32 - GROUND * tf) / h as f32]}));
            decos.push((name.to_string(), c));
            cursor.0 += cw;
        }
    }
    let mut extras = vec![];
    if l.preview {
        extras.push(("preview".to_string(), preview(l, ctx, &tiles, &decos, t)?, false));
    }
    let meta = serde_json::json!({
        "kind": "platformer_autotile",
        "tile_size": t,
        "autotile": "9-slice + inner corners + one-way platform pieces; pick by which neighbours are solid",
        "rules": {
            "top": "air above", "left": "air left", "right": "air right", "bottom": "air below",
            "corner_*": "air on both named sides", "inner_*": "all 4 sides solid, the named diagonal is air",
            "platform_*": "air above and below (1 tile thick)", "center": "fully surrounded (use _2/_3 variants at random)"
        },
        "surface_offset_px": (0.24 * t as f32).round(),
        "decoration_pivots": pivots,
        "decoration_note": "pivot = ground contact point (fraction of the frame); place it on the tile surface line",
        "light": {"angle": ctx.light.angle, "elevation": ctx.light.elevation}
    });
    let _ = crop_px;
    Ok(SheetOut { image: img, frames, extras, meta })
}

/// Assemble a small level from the tiles (proves seamless joins) with decorations and a sky.
fn preview(l: &TerrainTiles, ctx: &Ctx, tiles: &[(String, Canvas)], decos: &[(String, Canvas)], t: usize) -> Result<Canvas, String> {
    const W: usize = 16;
    const H: usize = 9;
    let mut solid = [[false; W]; H];
    for r in 6..H {
        for c in 0..W {
            solid[r][c] = !(c == 6 || c == 7);
        }
    }
    for r in 4..6 {
        for c in 10..15 {
            solid[r][c] = true;
        }
    }
    for c in 2..5 {
        solid[3][c] = true;
    }
    solid[2][8] = true;
    let at = |r: isize, c: isize| -> bool {
        if c < 0 || c >= W as isize {
            return r >= 6;
        }
        if r >= H as isize {
            return solid[H - 1][c as usize];
        }
        if r < 0 {
            return false;
        }
        solid[r as usize][c as usize]
    };
    let (pw, ph) = (W * t, H * t);
    let mut img = Canvas::new(pw, ph);
    let st = ctx.c(&l.sky_top)?;
    let sb = ctx.c(&l.sky_bottom)?;
    img.fill(|_, y| px(st.mix(sb, (y as f32 / ph as f32).powf(0.8)), 1.0));
    // distant hills for context
    let sub = crate::layers2d::Ctx { w: pw, h: ph, pal: ctx.pal, seed: ctx.seed, preview: ctx.preview, light: ctx.light.clone() };
    let mut hills = Canvas::new(pw, ph);
    let sc = super::env::Scenery { element: "treeline".into(), y: 0.74, height: 0.2, depth: 0.8, foliage: "#6aa58a".into(), foliage_dark: "#4a7f80".into(), haze_color: l.sky_bottom.clone(), haze: 0.45, mist: 0.4, density: 0.6, conifers: 0.4, seed: 3, ..Default::default() };
    super::env::render(&sc, &sub, &mut hills)?;
    comp(&mut img, &hills);
    let get = |n: &str| tiles.iter().find(|x| x.0 == n).map(|x| &x.1);
    let mut rng = Rng::new(ctx.seed, 99);
    let mut tops = vec![];
    for r in 0..H {
        for c in 0..W {
            if !solid[r][c] {
                continue;
            }
            let (ri, ci) = (r as isize, c as isize);
            let up = at(ri - 1, ci);
            let dn = at(ri + 1, ci);
            let lf = at(ri, ci - 1);
            let rt = at(ri, ci + 1);
            let name: String = if !up && !dn {
                match (lf, rt) {
                    (false, false) => "p1",
                    (false, true) => "pl",
                    (true, false) => "pr",
                    _ => "pm",
                }
                .into()
            } else if !up {
                match (lf, rt) {
                    (false, _) => "tl".into(),
                    (_, false) => "tr".into(),
                    _ => if rng.f() < 0.35 { "t_2".into() } else { "t".into() },
                }
            } else if !dn {
                match (lf, rt) {
                    (false, _) => "bl".into(),
                    (_, false) => "br".into(),
                    _ => if rng.f() < 0.35 { "b_2".into() } else { "b".into() },
                }
            } else if !lf {
                "l".into()
            } else if !rt {
                "r".into()
            } else if !at(ri - 1, ci - 1) {
                "itl".into()
            } else if !at(ri - 1, ci + 1) {
                "itr".into()
            } else if !at(ri + 1, ci - 1) {
                "ibl".into()
            } else if !at(ri + 1, ci + 1) {
                "ibr".into()
            } else {
                let v = rng.f();
                if v < 0.2 { "c_2".into() } else if v < 0.35 { "c_3".into() } else { "c".into() }
            };
            if let Some(tc) = get(&name) {
                blit(&mut img, tc, (c * t) as isize, (r * t) as isize);
            }
            if !up && (name == "t" || name == "t_2" || name == "pm") {
                tops.push((r, c));
            }
        }
    }
    // decorations on a few top tiles (sparse: composition over clutter)
    let surf = (0.24 * t as f32) as isize;
    let order = ["tree", "bush_a", "rock_a", "flowers", "tuft_a", "mushrooms", "rock_b", "tuft_b", "bush_b", "pebbles"];
    let picks = [(6usize, 1usize), (6, 4), (6, 13), (4, 11), (4, 13), (6, 9), (6, 15), (3, 3), (6, 2), (6, 12)];
    for (i, (r, c)) in picks.iter().enumerate() {
        if !tops.contains(&(*r, *c)) && !(*r == 4 || *r == 3 || *r == 6) {
            continue;
        }
        if !tops.contains(&(*r, *c)) {
            continue;
        }
        if let Some((_, d)) = decos.iter().find(|d| d.0 == order[i % order.len()]) {
            let x = (*c * t) as isize + t as isize / 2 - d.w as isize / 2;
            let y = (*r * t) as isize + surf - (d.h as f32 - GROUND * t as f32) as isize + 3;
            blit(&mut img, d, x, y);
        }
    }
    Ok(img)
}

/// Fit a sprite drawn on a roomy canvas into w x h: keeps 1:1 scale when it fits, otherwise scales
/// down; bottom-aligned (its ground line sits `pad` above the frame bottom), centred horizontally.
fn fit(src: &Canvas, w: usize, h: usize, pad: f32, base: f32, ground_dst: f32) -> Canvas {
    let (mut x0, mut y0, mut x1, mut y1) = (src.w, src.h, 0usize, 0usize);
    for y in 0..src.h {
        for x in 0..src.w {
            if src.get(x, y)[3] > 0.004 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    let mut out = Canvas::new(w, h);
    if x1 < x0 {
        return out;
    }
    let cx = (x0 + x1 + 1) as f32 * 0.5;
    let bw = (x1 - x0 + 1) as f32;
    let above = (base - y0 as f32).max(1.0);
    let below = (y1 as f32 + 1.0 - base).max(0.0);
    let _ = below;
    let s = ((w as f32 - 2.0 * pad) / bw).min((ground_dst - pad) / above).min(1.0);
    out.fill(|x, y| {
        let mut acc = [0.0f32; 4];
        for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let dx = x as f32 + ox - w as f32 * 0.5;
            let dy = y as f32 + oy - ground_dst;
            let sx = cx + dx / s;
            let sy = base + dy / s;
            if sx < 0.0 || sy < 0.0 || sx >= src.w as f32 || sy >= src.h as f32 {
                continue;
            }
            let p = src.sample(sx, sy);
            let fade = if sy > base { clamp01((h as f32 - 1.5 - (y as f32 + oy)) / (h as f32 - ground_dst).max(1.0) * 1.6) } else { 1.0 };
            for k in 0..4 {
                acc[k] += p[k] * 0.25 * fade;
            }
        }
        acc
    });
    out
}
