//! RPG item icons built from lit SDF parts: consistent top-left light, bevelled forms, specular,
//! metal reflections, faceted gems, glass with liquid, rim light, outline and drop shadow.
//! Exported as a sprite sheet + one transparent PNG per icon + JSON frames.

use super::parts::*;
use super::sheet::{blit, Frame, SheetOut};
use super::*;
use crate::canvas::Canvas;
use crate::color::Rgb;
use crate::layers2d::Ctx;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

pub const ALL: &[&str] = &["gem", "potion_red", "potion_blue", "coin", "sword", "shield", "bow", "scroll", "key", "chest", "heart", "mushroom"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Icons {
    /// cell size in pixels (icons are designed at 256 and scale cleanly)
    pub cell: u32,
    pub columns: u32,
    /// which icons, in order (default: all 12)
    pub items: Vec<String>,
    /// outline width in design units (0 = no outline)
    pub outline: f32,
    pub outline_color: String,
    pub shadow: f32,
    pub rim: f32,
    pub rim_color: String,
    pub seed: u32,
}
impl Default for Icons {
    fn default() -> Self {
        Icons { cell: 256, columns: 4, items: ALL.iter().map(|s| s.to_string()).collect(), outline: 5.0, outline_color: "#1a1426".into(), shadow: 0.45, rim: 0.5, rim_color: "#9fd8ff".into(), seed: 0 }
    }
}

pub fn atlas_size(l: &Icons) -> (usize, usize) {
    let c = l.cell.clamp(32, 1024) as usize;
    let n = l.items.len().max(1);
    let cols = (l.columns.max(1) as usize).min(n);
    (cols * c, ((n + cols - 1) / cols) * c)
}

fn hx(s: &str) -> Rgb {
    Rgb::from_hex(s).unwrap()
}

fn rot(p: [f32; 2], c: [f32; 2], a: f32) -> [f32; 2] {
    let (s, co) = (a.sin(), a.cos());
    let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
    [c[0] + dx * co - dy * s, c[1] + dx * s + dy * co]
}

/// Build one icon's parts in the 256-unit design space.
pub fn icon_parts(name: &str) -> Option<Vec<Part>> {
    let mut v: Vec<Part> = vec![];
    match name {
        "gem" => {
            let base = hx("#22c98a");
            let (t1, t2, g1, g2, m1, m2, c) = ([92.0, 66.0], [164.0, 66.0], [44.0, 108.0], [212.0, 108.0], [104.0, 108.0], [152.0, 108.0], [128.0, 220.0]);
            let facets: [(Vec<[f32; 2]>, [f32; 3], f32); 6] = [
                (vec![g1, m1, c], [-0.55, 0.3, 0.78], 0.8),
                (vec![m1, m2, c], [0.0, 0.25, 0.97], 1.0),
                (vec![m2, g2, c], [0.6, 0.3, 0.74], 0.7),
                (vec![t1, m1, g1], [-0.6, -0.55, 0.58], 1.0),
                (vec![t2, g2, m2], [0.6, -0.5, 0.62], 0.8),
                (vec![t1, t2, m2, m1], [-0.05, -0.35, 0.94], 1.05),
            ];
            for (pts, n, k) in facets {
                v.push(Part::new(poly(pts), base.scale(k)).gem().profile(Profile::Facet(n), 0.0).grad(0.0));
            }
            // inner fire + table glint + facet edge catch-lights
            v.push(Part::new(poly(vec![[106.0, 74.0], [128.0, 74.0], [120.0, 100.0], [102.0, 100.0]]), hx("#eafff6")).deco().profile(Profile::Facet([-0.2, -0.4, 0.9]), 0.0).alpha(0.75));
            v.push(Part::new(capsule([60.0, 108.0], [196.0, 108.0], 1.6, 1.6), hx("#c8ffe9")).deco().alpha(0.7).spec(0.0, 1.0));
            v.push(Part::new(capsule(t1, g1, 1.4, 1.4), hx("#d9fff0")).deco().alpha(0.8).spec(0.0, 1.0));
            let star = |cx: f32, cy: f32, r: f32| -> Sdf {
                Box::new(move |x, y| {
                    let dx = (x - cx).abs();
                    let dy = (y - cy).abs();
                    (dx * dy).sqrt() * 2.2 + (dx + dy) * 0.18 - r * 0.35 + ((dx * dx + dy * dy).sqrt() - r).max(0.0)
                })
            };
            v.push(Part::new(star(184.0, 64.0, 22.0), hx("#ffffff")).deco().profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0).emissive(0.6));
        }
        "potion_red" | "potion_blue" => {
            let red = name == "potion_red";
            let liquid = if red { hx("#e8304e") } else { hx("#2f7bff") };
            let liquid_lit = if red { hx("#ff8a8a") } else { hx("#7fd0ff") };
            let glass = hx("#cfe8f3");
            if red {
                // round flask
                v.push(Part::new(union(circle(128.0, 152.0, 70.0), rrect(108.0, 62.0, 148.0, 110.0, 8.0)), glass).glass().profile(Profile::Dome, 70.0).alpha(0.9));
                let body: usize = 0;
                v.push(Part::new(Box::new(|x, y| sdf::circle(x, y, 128.0, 152.0, 62.0).max(128.0 + 6.0 * (x * 0.07).sin() - y)), liquid).emissive(0.12).profile(Profile::Dome, 62.0).clip(body).deco());
                v.push(Part::new(Box::new(|x, y| sdf::ellipse(x, y, 128.0, 136.0, 58.0, 7.0)), liquid_lit).deco().profile(Profile::Facet([0.0, -0.6, 0.8]), 0.0).alpha(0.9));
                for (bx, by, br) in [(150.0, 176.0, 8.0), (118.0, 192.0, 5.0), (162.0, 154.0, 4.0)] {
                    v.push(Part::new(circle(bx, by, br), liquid_lit.mix(Rgb::WHITE, 0.4)).deco().profile(Profile::Dome, br).alpha(0.85));
                }
                v.push(Part::new(rrect(100.0, 54.0, 156.0, 70.0, 6.0), glass.scale(0.9)).glass().profile(Profile::Cylinder(0.0), 8.0));
                v.push(Part::new(rrect(110.0, 28.0, 146.0, 60.0, 7.0), hx("#b5774a")).tex(Tex::Wood(PI * 0.5)).profile(Profile::Cylinder(PI * 0.5), 18.0).spec(0.15, 10.0));
                // glass highlights
                v.push(Part::new(Box::new(|x, y| (sdf::circle(x, y, 128.0, 152.0, 52.0).abs() - 5.0).max(-(x - 70.0) * 0.0 + (y - 150.0)).max(x - 110.0)), Rgb::WHITE).deco().alpha(0.8).spec(0.0, 1.0).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0));
                v.push(Part::new(circle(158.0, 118.0, 6.0), Rgb::WHITE).deco().alpha(0.9).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0));
            } else {
                // tall bottle
                let bottle = smooth_union(rrect(84.0, 104.0, 172.0, 222.0, 26.0), rrect(110.0, 56.0, 146.0, 112.0, 6.0), 14.0);
                v.push(Part::new(bottle, glass).glass().profile(Profile::Cylinder(PI * 0.5), 44.0).alpha(0.9));
                v.push(Part::new(Box::new(|x, y| sdf::rrect(x, y, 128.0, 163.0, 38.0, 53.0, 22.0).max(124.0 + 5.0 * (x * 0.08).cos() - y)), liquid).emissive(0.15).profile(Profile::Cylinder(PI * 0.5), 38.0).clip(0).deco());
                v.push(Part::new(Box::new(|x, y| sdf::ellipse(x, y, 128.0, 126.0, 37.0, 5.0)), liquid_lit).deco().profile(Profile::Facet([0.0, -0.6, 0.8]), 0.0));
                for (bx, by, br) in [(108.0, 190.0, 6.0), (140.0, 170.0, 4.5), (124.0, 206.0, 3.5)] {
                    v.push(Part::new(circle(bx, by, br), liquid_lit.mix(Rgb::WHITE, 0.4)).deco().profile(Profile::Dome, br).alpha(0.85));
                }
                v.push(Part::new(rrect(104.0, 48.0, 152.0, 62.0, 6.0), glass.scale(0.9)).glass().profile(Profile::Cylinder(0.0), 7.0));
                v.push(Part::new(rrect(112.0, 22.0, 144.0, 52.0, 7.0), hx("#a86d45")).tex(Tex::Wood(PI * 0.5)).profile(Profile::Cylinder(PI * 0.5), 16.0).spec(0.15, 10.0));
                v.push(Part::new(rrect(94.0, 116.0, 104.0, 206.0, 5.0), Rgb::WHITE).deco().alpha(0.7).spec(0.0, 1.0).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0));
                v.push(Part::new(circle(98.0, 100.0, 4.0), Rgb::WHITE).deco().alpha(0.85).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0));
            }
        }
        "coin" => {
            let gold = hx("#f2b632");
            v.push(Part::new(circle(128.0, 140.0, 86.0), hx("#b9781c")).metal().profile(Profile::Cylinder(0.0), 20.0));
            v.push(Part::new(circle(128.0, 128.0, 86.0), gold).metal().profile(Profile::Bevel, 14.0).tex(Tex::Brushed(0.3)));
            v.push(Part::new(circle(128.0, 128.0, 62.0), gold.scale(0.92)).metal().profile(Profile::Inset, 8.0).deco());
            // raised star emblem
            let mut pts = vec![];
            for i in 0..10 {
                let a = -PI / 2.0 + i as f32 * PI / 5.0;
                let r = if i % 2 == 0 { 40.0 } else { 17.0 };
                pts.push([128.0 + a.cos() * r, 130.0 + a.sin() * r]);
            }
            v.push(Part::new(poly(pts), gold.mix(hx("#fff2b0"), 0.3)).metal().profile(Profile::Bevel, 7.0).deco());
        }
        "sword" => {
            let a = -PI / 4.0; // blade points to the top-right
            let c = [128.0, 128.0];
            let tip = rot([128.0, 22.0], c, PI / 4.0);
            let _ = a;
            let bl = rot([108.0, 150.0], c, PI / 4.0);
            let br = rot([148.0, 150.0], c, PI / 4.0);
            let sl = rot([108.0, 52.0], c, PI / 4.0);
            let sr = rot([148.0, 52.0], c, PI / 4.0);
            let mid_b = rot([128.0, 150.0], c, PI / 4.0);
            let mid_t = rot([128.0, 46.0], c, PI / 4.0);
            let steel = hx("#c9d4e3");
            v.push(Part::new(poly(vec![bl, sl, tip, mid_t, mid_b]), steel).metal().profile(Profile::Facet([-0.45, -0.45, 0.77]), 0.0).tex(Tex::Brushed(PI / 4.0)));
            v.push(Part::new(poly(vec![mid_b, mid_t, tip, sr, br]), steel.scale(0.8)).metal().profile(Profile::Facet([0.35, 0.35, 0.87]), 0.0).tex(Tex::Brushed(PI / 4.0)));
            // fuller groove
            let f0 = rot([128.0, 140.0], c, PI / 4.0);
            let f1 = rot([128.0, 70.0], c, PI / 4.0);
            v.push(Part::new(capsule(f0, f1, 3.5, 2.0), steel.scale(0.6)).metal().profile(Profile::Inset, 3.0).deco());
            // guard, grip, pommel
            let g = rot([128.0, 158.0], c, PI / 4.0);
            v.push(Part::new(rbox(g[0], g[1], 46.0, 10.0, 8.0, PI / 4.0), hx("#e3a72f")).metal().profile(Profile::Cylinder(PI / 4.0), 10.0));
            let h0 = rot([128.0, 168.0], c, PI / 4.0);
            let h1 = rot([128.0, 210.0], c, PI / 4.0);
            v.push(Part::new(capsule(h0, h1, 9.0, 9.0), hx("#6b3f2a")).profile(Profile::Cylinder(-PI / 4.0), 9.0).tex(Tex::Bands(PI / 4.0, 9.0)).spec(0.1, 8.0));
            let p = rot([128.0, 222.0], c, PI / 4.0);
            v.push(Part::new(circle(p[0], p[1], 14.0), hx("#e3a72f")).metal().profile(Profile::Dome, 14.0));
            v.push(Part::new(circle(g[0], g[1], 7.0), hx("#e8457a")).gem().profile(Profile::Dome, 7.0).deco());
        }
        "shield" => {
            let shape = |inset: f32| -> Sdf {
                Box::new(move |x, y| {
                    let top = sdf::rrect(x, y, 128.0, 84.0, 76.0, 38.0, 14.0);
                    let a = sdf::circle(x, y, 74.4, 110.0, 129.6);
                    let b = sdf::circle(x, y, 181.6, 110.0, 129.6);
                    let low = a.max(b).max(100.0 - y);
                    top.min(low) + inset
                })
            };
            v.push(Part::new(shape(0.0), hx("#b8c2d1")).metal().profile(Profile::Bevel, 12.0).tex(Tex::Brushed(0.0)));
            v.push(Part::new(shape(16.0), hx("#2d5fb8")).profile(Profile::Dome, 70.0).deco().spec(0.25, 16.0));
            // gold chevron emblem
            let chev = poly(vec![[78.0, 96.0], [128.0, 140.0], [178.0, 96.0], [178.0, 122.0], [128.0, 166.0], [78.0, 122.0]]);
            v.push(Part::new(inter(chev, shape(16.0)), hx("#f0b93a")).metal().profile(Profile::Bevel, 6.0).deco());
            for (rx, ry) in [(70.0, 64.0), (186.0, 64.0), (128.0, 58.0), (84.0, 170.0), (172.0, 170.0), (128.0, 214.0)] {
                v.push(Part::new(circle(rx, ry, 6.0), hx("#e8edf5")).metal().profile(Profile::Dome, 6.0).deco());
            }
        }
        "bow" => {
            // limb: arc from top to bottom bulging left, tapered tips
            let limb: Sdf = Box::new(|x, y| {
                let (cx, cy, r) = (214.0, 128.0, 128.0);
                let dx = x - cx;
                let dy = y - cy;
                let ang = dy.atan2(dx); // ~pi at the middle-left
                let t = ((ang.abs() - PI * 0.62) / (PI * 0.38)).clamp(0.0, 1.0); // 0 at tips .. 1 middle
                let half = 3.5 + 8.0 * t.powf(0.6);
                let d = ((dx * dx + dy * dy).sqrt() - r).abs() - half;
                let cut = PI * 0.62 - ang.abs();
                d.max(cut * r)
            });
            v.push(Part::new(limb, hx("#9a5b32")).tex(Tex::Wood(PI * 0.5)).profile(Profile::Dome, 10.0).spec(0.3, 18.0));
            // tips (nocks) and grip wrap
            let top = [214.0 + (PI * 0.62).cos() * 128.0, 128.0 - (PI * 0.62).sin() * 128.0];
            let bot = [top[0], 256.0 - top[1]];
            v.push(Part::new(circle(top[0], top[1], 7.0), hx("#e3a72f")).metal().profile(Profile::Dome, 7.0));
            v.push(Part::new(circle(bot[0], bot[1], 7.0), hx("#e3a72f")).metal().profile(Profile::Dome, 7.0));
            v.push(Part::new(rrect(76.0, 104.0, 108.0, 152.0, 9.0), hx("#4a2c22")).tex(Tex::Bands(PI * 0.5, 8.0)).profile(Profile::Cylinder(PI * 0.5), 16.0));
            // string + arrow
            v.push(Part::new(capsule(top, bot, 1.8, 1.8), hx("#efe6d2")).spec(0.0, 1.0).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0));
            v.push(Part::new(capsule([86.0, 128.0], [210.0, 128.0], 3.5, 3.5), hx("#c9925c")).tex(Tex::Wood(0.0)).profile(Profile::Cylinder(0.0), 3.5).deco());
            v.push(Part::new(poly(vec![[64.0, 128.0], [90.0, 116.0], [86.0, 128.0], [90.0, 140.0]]), hx("#c9d4e3")).metal().profile(Profile::Facet([-0.3, -0.3, 0.9]), 0.0));
            v.push(Part::new(poly(vec![[196.0, 128.0], [222.0, 110.0], [232.0, 112.0], [212.0, 128.0], [232.0, 144.0], [222.0, 146.0]]), hx("#e8457a")).profile(Profile::Bevel, 3.0));
        }
        "scroll" => {
            let paper = hx("#f1e2bf");
            let sheet: Sdf = Box::new(|x, y| sdf::rrect(x, y, 128.0, 128.0, 62.0, 64.0, 4.0) + 2.0 * ((y * 0.05).sin() * 0.0));
            v.push(Part::new(sheet, paper).tex(Tex::Paper).profile(Profile::Bevel, 10.0).spec(0.05, 8.0).grad(0.2));
            // faint ruled ornament band (decorative, no text)
            v.push(Part::new(rrect(84.0, 92.0, 172.0, 96.0, 2.0), paper.scale(0.7)).deco().profile(Profile::Inset, 2.0));
            v.push(Part::new(rrect(84.0, 160.0, 172.0, 164.0, 2.0), paper.scale(0.7)).deco().profile(Profile::Inset, 2.0));
            v.push(Part::new(ellipse(128.0, 128.0, 22.0, 22.0), paper.scale(0.8)).deco().profile(Profile::Inset, 4.0));
            // rolls
            for cy in [60.0, 196.0] {
                v.push(Part::new(rrect(54.0, cy - 16.0, 202.0, cy + 16.0, 16.0), paper.scale(0.92)).tex(Tex::Paper).profile(Profile::Cylinder(0.0), 16.0).spec(0.1, 10.0));
                for ex in [54.0, 202.0] {
                    v.push(Part::new(ellipse(ex, cy, 7.0, 15.0), hx("#8a5a3a")).profile(Profile::Dome, 7.0).deco());
                }
            }
            // wax seal + ribbon
            v.push(Part::new(poly(vec![[150.0, 176.0], [164.0, 176.0], [170.0, 226.0], [160.0, 218.0], [150.0, 228.0]]), hx("#b3263a")).profile(Profile::Bevel, 3.0));
            v.push(Part::new(Box::new(|x, y| sdf::circle(x, y, 164.0, 170.0, 18.0) + 1.5 * ((y - 170.0).atan2(x - 164.0) * 9.0).sin()), hx("#d03a4c")).profile(Profile::Dome, 16.0).spec(0.5, 30.0));
            v.push(Part::new(circle(164.0, 170.0, 9.0), hx("#d03a4c")).profile(Profile::Inset, 4.0).deco());
        }
        "key" => {
            let gold = hx("#e9b23a");
            let c = [128.0, 128.0];
            let a = PI / 4.0;
            let r = |p: [f32; 2]| rot(p, c, a);
            let bow_c = r([128.0, 64.0]);
            v.push(Part::new(sub(circle(bow_c[0], bow_c[1], 40.0), circle(bow_c[0], bow_c[1], 17.0)), gold).metal().profile(Profile::Dome, 12.0));
            let s0 = r([128.0, 100.0]);
            let s1 = r([128.0, 222.0]);
            v.push(Part::new(capsule(s0, s1, 10.0, 10.0), gold).metal().profile(Profile::Cylinder(a + PI / 2.0), 10.0));
            for (yy, len) in [(196.0, 30.0), (214.0, 22.0)] {
                let p = r([128.0 + len * 0.5 + 6.0, yy]);
                v.push(Part::new(rbox(p[0], p[1], len * 0.5 + 4.0, 7.0, 3.0, a), gold.scale(0.95)).metal().profile(Profile::Bevel, 4.0));
            }
            let collar = r([128.0, 112.0]);
            v.push(Part::new(rbox(collar[0], collar[1], 18.0, 7.0, 5.0, a), gold.scale(1.05)).metal().profile(Profile::Cylinder(a), 7.0));
            v.push(Part::new(circle(bow_c[0], bow_c[1] - 0.0, 6.0), hx("#2fd17a")).gem().profile(Profile::Dome, 6.0).deco().alpha(0.0));
        }
        "chest" => {
            let wood = hx("#a9653a");
            let gold = hx("#e9b23a");
            v.push(Part::new(rrect(44.0, 116.0, 212.0, 212.0, 10.0), wood).tex(Tex::Wood(0.0)).profile(Profile::Bevel, 8.0).grad(0.35).spec(0.1, 10.0));
            for gy in [148.0, 180.0] {
                v.push(Part::new(rrect(52.0, gy - 1.5, 204.0, gy + 1.5, 1.0), wood.scale(0.55)).deco().profile(Profile::Inset, 2.0));
            }
            let lid: Sdf = Box::new(|x, y| sdf::rrect(x, y, 128.0, 96.0, 84.0, 30.0, 10.0).max(-(y - 54.0)).min(sdf::ellipse(x, y, 128.0, 96.0, 84.0, 40.0).max(y - 96.0)));
            v.push(Part::new(lid, wood.scale(1.08)).tex(Tex::Wood(0.0)).profile(Profile::Cylinder(0.0), 36.0).spec(0.15, 12.0));
            v.push(Part::new(rrect(44.0, 110.0, 212.0, 126.0, 4.0), gold).metal().profile(Profile::Cylinder(0.0), 8.0));
            for bx in [70.0, 186.0] {
                v.push(Part::new(rrect(bx - 9.0, 58.0, bx + 9.0, 212.0, 4.0), gold.scale(0.95)).metal().profile(Profile::Bevel, 5.0));
                for ry in [76.0, 140.0, 196.0] {
                    v.push(Part::new(circle(bx, ry, 3.5), hx("#fff1c0")).metal().profile(Profile::Dome, 3.5).deco());
                }
            }
            v.push(Part::new(rrect(110.0, 108.0, 146.0, 150.0, 8.0), gold).metal().profile(Profile::Bevel, 6.0));
            v.push(Part::new(union(circle(128.0, 124.0, 6.0), rrect(125.0, 124.0, 131.0, 140.0, 2.0)), hx("#2a1a12")).deco().profile(Profile::Inset, 2.0).spec(0.0, 1.0));
        }
        "heart" => {
            let heart: Sdf = Box::new(|x, y| {
                // classic heart SDF (iq), scaled to the icon
                let px_ = (x - 128.0).abs() / 150.0;
                let py_ = (186.0 - y) / 150.0 + 0.04;
                let d = if py_ + px_ > 1.0 {
                    ((px_ - 0.25).powi(2) + (py_ - 0.75).powi(2)).sqrt() - 2f32.sqrt() / 4.0
                } else {
                    let a = (px_ * px_ + (py_ - 1.0).powi(2)).sqrt();
                    let m = 0.5 * (px_ + py_).max(0.0);
                    let b = ((px_ - m).powi(2) + (py_ - m).powi(2)).sqrt();
                    a.min(b) * (px_ - py_).signum()
                };
                d * 150.0
            });
            v.push(Part::new(heart, hx("#e8304e")).profile(Profile::Dome, 56.0).spec(0.8, 40.0).grad(0.2));
            v.push(Part::new(ellipse(92.0, 92.0, 16.0, 10.0), Rgb::WHITE).deco().alpha(0.55).profile(Profile::Facet([0.0, 0.0, 1.0]), 0.0));
        }
        "mushroom" => {
            let cap: Sdf = Box::new(|x, y| sdf::ellipse(x, y, 128.0, 122.0, 92.0, 70.0).max(y - 128.0 - 6.0 * ((x - 128.0) / 92.0).powi(2) * -1.0));
            v.push(Part::new(rrect(100.0, 116.0, 156.0, 222.0, 22.0), hx("#efe3cc")).profile(Profile::Cylinder(PI * 0.5), 28.0).tex(Tex::Paper).spec(0.1, 10.0));
            v.push(Part::new(ellipse(128.0, 130.0, 80.0, 14.0), hx("#c7a98a")).profile(Profile::Inset, 6.0).deco());
            v.push(Part::new(cap, hx("#d8323c")).profile(Profile::Dome, 70.0).spec(0.6, 30.0));
            for (sx, sy, sr) in [(98.0, 84.0, 13.0), (146.0, 72.0, 10.0), (170.0, 104.0, 9.0), (78.0, 114.0, 7.0), (124.0, 104.0, 7.0)] {
                v.push(Part::new(ellipse(sx, sy, sr, sr * 0.8), hx("#fff6ea")).profile(Profile::Dome, sr).deco().spec(0.3, 20.0));
            }
        }
        _ => return None,
    }
    Some(v)
}

pub fn render(l: &Icons, ctx: &Ctx) -> Result<SheetOut, String> {
    let cell = l.cell.clamp(32, 1024) as usize;
    let (aw, ah) = atlas_size(l);
    let cols = aw / cell;
    let lit = ctx.light.resolve(ctx)?;
    let k = cell as f32 / 256.0;
    let st = parts::Style {
        outline: l.outline * k,
        outline_color: ctx.c(&l.outline_color)?,
        shadow: l.shadow,
        shadow_offset: 7.0 * k,
        shadow_blur: 7.0 * k,
        rim: l.rim,
        rim_color: ctx.c(&l.rim_color)?,
        ..Default::default()
    };
    let mut img = Canvas::new(aw, ah);
    let mut frames = vec![];
    for (i, name) in l.items.iter().enumerate() {
        let mut ps = icon_parts(name).ok_or_else(|| format!("unknown icon '{}' (available: {})", name, ALL.join(", ")))?;
        // scale from the 256 design space into the cell and shrink 6% to leave room for the shadow
        let kk = k * 0.92;
        let off = cell as f32 * 0.04;
        for p in ps.iter_mut() {
            let sd = std::mem::replace(&mut p.sd, Box::new(|_, _| 0.0));
            p.sd = place(sd, kk, off - 2.0 * k, off - 4.0 * k);
            p.bevel *= kk;
        }
        let c = parts::render(&ps, cell, cell, &lit, &st, ctx.seed(l.seed, i as u32));
        let (cx, cy) = (i % cols, i / cols);
        blit(&mut img, &c, (cx * cell) as isize, (cy * cell) as isize);
        frames.push(Frame::new(name, cx * cell, cy * cell, cell, cell).role("icon"));
    }
    let meta = serde_json::json!({"kind": "icons", "cell": cell, "columns": cols, "light": {"angle": ctx.light.angle}, "padding_note": "icons keep ~4% transparent padding for outline + drop shadow"});
    Ok(SheetOut { image: img, frames, extras: vec![], meta })
}
