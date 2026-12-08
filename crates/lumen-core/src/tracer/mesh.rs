//! Triangle meshes with a BVH, plus procedural low-poly generators (island, trees, rocks, terrain).

use super::math::*;
use crate::noise::{fbm, rand2, ridged};

#[derive(Clone, Copy, Debug)]
pub struct Tri {
    pub a: V3,
    pub e1: V3,
    pub e2: V3,
    pub n: V3,
    pub col: V3,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    min: V3,
    max: V3,
    /// leaf: first tri index; inner: index of left child (right = left+1)
    idx: u32,
    count: u32,
}

#[derive(Debug, Default)]
pub struct Mesh {
    pub tris: Vec<Tri>,
    nodes: Vec<Node>,
    pub min: V3,
    pub max: V3,
}

impl Mesh {
    pub fn from_tris(raw: Vec<(V3, V3, V3, V3)>) -> Mesh {
        let mut tris: Vec<Tri> = raw
            .into_iter()
            .filter_map(|(a, b, c, col)| {
                let e1 = b - a;
                let e2 = c - a;
                let n = e1.cross(e2);
                if n.len() < 1e-12 {
                    return None;
                }
                Some(Tri { a, e1, e2, n: n.norm(), col })
            })
            .collect();
        let mut nodes = vec![];
        if !tris.is_empty() {
            let n = tris.len();
            nodes.push(Node { min: V3::ZERO, max: V3::ZERO, idx: 0, count: 0 });
            build(&mut tris, &mut nodes, 0, 0, n);
        }
        let (min, max) = if nodes.is_empty() { (V3::ZERO, V3::ZERO) } else { (nodes[0].min, nodes[0].max) };
        Mesh { tris, nodes, min, max }
    }

    pub fn intersect(&self, o: V3, d: V3, tmax: f32) -> Option<(f32, usize)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = v3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let mut best = tmax;
        let mut hit = None;
        let mut stack = [0u32; 64];
        let mut sp = 1;
        stack[0] = 0;
        while sp > 0 {
            sp -= 1;
            let nd = &self.nodes[stack[sp] as usize];
            if slab(nd.min, nd.max, o, inv, best).is_none() {
                continue;
            }
            if nd.count > 0 {
                for i in nd.idx..nd.idx + nd.count {
                    let t = &self.tris[i as usize];
                    if let Some(tt) = tri_hit(t, o, d) {
                        if tt < best {
                            best = tt;
                            hit = Some(i as usize);
                        }
                    }
                }
            } else if sp + 2 < 64 {
                stack[sp] = nd.idx;
                stack[sp + 1] = nd.idx + 1;
                sp += 2;
            }
        }
        hit.map(|i| (best, i))
    }
}

fn centroid(t: &Tri) -> V3 {
    t.a + (t.e1 + t.e2) * (1.0 / 3.0)
}

fn build(tris: &mut [Tri], nodes: &mut Vec<Node>, ni: usize, start: usize, end: usize) {
    let mut mn = V3::splat(f32::MAX);
    let mut mx = V3::splat(f32::MIN);
    let mut cmn = V3::splat(f32::MAX);
    let mut cmx = V3::splat(f32::MIN);
    for t in &tris[start..end] {
        for p in [t.a, t.a + t.e1, t.a + t.e2] {
            mn = mn.min(p);
            mx = mx.max(p);
        }
        let c = centroid(t);
        cmn = cmn.min(c);
        cmx = cmx.max(c);
    }
    nodes[ni].min = mn - V3::splat(1e-5);
    nodes[ni].max = mx + V3::splat(1e-5);
    let n = end - start;
    if n <= 4 {
        nodes[ni].idx = start as u32;
        nodes[ni].count = n as u32;
        return;
    }
    let ext = cmx - cmn;
    let axis = if ext.x > ext.y && ext.x > ext.z { 0 } else if ext.y > ext.z { 1 } else { 2 };
    let mid = start + n / 2;
    tris[start..end].select_nth_unstable_by(n / 2, |a, b| centroid(a).get(axis).partial_cmp(&centroid(b).get(axis)).unwrap_or(std::cmp::Ordering::Equal));
    let l = nodes.len();
    nodes.push(Node { min: V3::ZERO, max: V3::ZERO, idx: 0, count: 0 });
    nodes.push(Node { min: V3::ZERO, max: V3::ZERO, idx: 0, count: 0 });
    nodes[ni].idx = l as u32;
    nodes[ni].count = 0;
    build(tris, nodes, l, start, mid);
    build(tris, nodes, l + 1, mid, end);
}

#[inline]
pub fn slab(mn: V3, mx: V3, o: V3, inv: V3, tmax: f32) -> Option<(f32, f32)> {
    let t1 = (mn - o) * inv;
    let t2 = (mx - o) * inv;
    let tn = t1.min(t2);
    let tf = t1.max(t2);
    let t0 = tn.x.max(tn.y).max(tn.z).max(0.0);
    let t1 = tf.x.min(tf.y).min(tf.z).min(tmax);
    if t0 <= t1 {
        Some((t0, t1))
    } else {
        None
    }
}

#[inline]
fn tri_hit(t: &Tri, o: V3, d: V3) -> Option<f32> {
    let p = d.cross(t.e2);
    let det = t.e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - t.a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(t.e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let tt = t.e2.dot(q) * inv;
    if tt > 1e-5 {
        Some(tt)
    } else {
        None
    }
}

// ------------------- generators -------------------

pub type RawTri = (V3, V3, V3, V3);

fn hexc(s: &str) -> V3 {
    let c = crate::color::Rgb::from_hex(s).unwrap_or(crate::color::Rgb::WHITE);
    v3(c.r, c.g, c.b)
}

pub fn icosphere(sub: u32) -> (Vec<V3>, Vec<[usize; 3]>) {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut v: Vec<V3> = [
        (-1.0, t, 0.0), (1.0, t, 0.0), (-1.0, -t, 0.0), (1.0, -t, 0.0),
        (0.0, -1.0, t), (0.0, 1.0, t), (0.0, -1.0, -t), (0.0, 1.0, -t),
        (t, 0.0, -1.0), (t, 0.0, 1.0), (-t, 0.0, -1.0), (-t, 0.0, 1.0),
    ]
    .iter()
    .map(|p| v3(p.0, p.1, p.2).norm())
    .collect();
    let mut f: Vec<[usize; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..sub {
        let mut cache = std::collections::HashMap::new();
        let mut nf = vec![];
        let mut mid = |a: usize, b: usize, v: &mut Vec<V3>| -> usize {
            let k = if a < b { (a, b) } else { (b, a) };
            *cache.entry(k).or_insert_with(|| {
                v.push(((v[a] + v[b]) * 0.5).norm());
                v.len() - 1
            })
        };
        for tri in &f {
            let a = mid(tri[0], tri[1], &mut v);
            let b = mid(tri[1], tri[2], &mut v);
            let c = mid(tri[2], tri[0], &mut v);
            nf.push([tri[0], a, c]);
            nf.push([tri[1], b, a]);
            nf.push([tri[2], c, b]);
            nf.push([a, b, c]);
        }
        f = nf;
    }
    (v, f)
}

pub fn rock(out: &mut Vec<RawTri>, c: V3, r: f32, seed: u32, col: V3, squash: f32) {
    let (v, f) = icosphere(1);
    let vv: Vec<V3> = v
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let k = 0.75 + 0.45 * rand2(i as i32, 7, seed);
            c + v3(p.x * r * k, p.y * r * k * squash, p.z * r * k)
        })
        .collect();
    for (i, t) in f.iter().enumerate() {
        let tint = 0.85 + 0.25 * rand2(i as i32, 3, seed);
        out.push((vv[t[0]], vv[t[1]], vv[t[2]], col * tint));
    }
}

pub fn tree(out: &mut Vec<RawTri>, base: V3, height: f32, style: &str, seed: u32, leaves: V3, trunk: V3) {
    let seg = 7;
    let tw = height * 0.05;
    let th = height * 0.3;
    // trunk prism
    for i in 0..seg {
        let a0 = i as f32 / seg as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / seg as f32 * std::f32::consts::TAU;
        let p0 = base + v3(a0.cos() * tw, 0.0, a0.sin() * tw);
        let p1 = base + v3(a1.cos() * tw, 0.0, a1.sin() * tw);
        let q0 = p0 + v3(0.0, th, 0.0);
        let q1 = p1 + v3(0.0, th, 0.0);
        out.push((p0, q0, p1, trunk));
        out.push((p1, q0, q1, trunk));
    }
    if style == "round" {
        let c = base + v3(0.0, th + height * 0.32, 0.0);
        rock(out, c, height * 0.36, seed, leaves, 1.0);
        rock(out, c + v3(height * 0.15, height * 0.12, 0.05), height * 0.22, seed ^ 5, leaves * 1.08, 1.0);
    } else {
        let tiers = 3;
        for k in 0..tiers {
            let kf = k as f32;
            let y0 = base.y + th * 0.7 + kf * height * 0.2;
            let r = height * (0.3 - kf * 0.07);
            let top = v3(base.x, y0 + height * (0.42 - kf * 0.05), base.z);
            let tint = 1.0 + kf * 0.06;
            for i in 0..seg {
                let a0 = (i as f32 + rand2(k, 1, seed) ) / seg as f32 * std::f32::consts::TAU;
                let a1 = (i as f32 + 1.0 + rand2(k, 1, seed)) / seg as f32 * std::f32::consts::TAU;
                let p0 = v3(base.x + a0.cos() * r, y0, base.z + a0.sin() * r);
                let p1 = v3(base.x + a1.cos() * r, y0, base.z + a1.sin() * r);
                let sh = 0.9 + 0.2 * rand2(i, k, seed);
                out.push((p0, top, p1, leaves * (tint * sh)));
                out.push((p1, v3(base.x, y0, base.z), p0, leaves * 0.6));
            }
        }
    }
}

pub struct IslandParams {
    pub radius: f32,
    pub height: f32,
    pub depth: f32,
    pub seed: u32,
    pub trees: u32,
    pub rocks: u32,
    pub grass: V3,
    pub grass2: V3,
    pub dirt: V3,
    pub rock: V3,
    pub leaves: V3,
    pub trunk: V3,
    pub tree_style: String,
}

pub fn island(p: &IslandParams) -> Vec<RawTri> {
    let mut out = vec![];
    let rings: usize = 20;
    let segs: usize = 56;
    let s = p.seed;
    let edge_r = |a: f32| p.radius * (0.82 + 0.18 * (0.5 + 0.5 * fbm(a.cos() * 1.3 + 3.0, a.sin() * 1.3, s, 3, 0.5)));
    let top_h = |x: f32, z: f32, rn: f32| -> f32 {
        let n = 0.5 + 0.5 * fbm(x / p.radius * 1.6, z / p.radius * 1.6, s ^ 0x33, 4, 0.5);
        p.height * (n * (1.0 - rn.powf(3.0)) * 0.9 + 0.1 * (1.0 - rn))
    };
    // vertex grid for the top: ring 0 = centre
    let mut top: Vec<Vec<V3>> = vec![];
    for i in 0..=rings {
        let rn = i as f32 / rings as f32;
        let mut ring = vec![];
        for j in 0..segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU + if i % 2 == 1 { 0.5 / segs as f32 * std::f32::consts::TAU } else { 0.0 };
            let jit = if i > 0 && i < rings { (rand2(i as i32, j as i32, s) - 0.5) * 0.4 / rings as f32 } else { 0.0 };
            let r = edge_r(a) * (rn + jit);
            let (x, z) = (a.cos() * r, a.sin() * r);
            ring.push(v3(x, top_h(x, z, rn), z));
        }
        top.push(ring);
    }
    let gcol = |a: V3, b: V3, c: V3, i: i32, j: i32| -> V3 {
        let n = (b - a).cross(c - a).norm();
        let n = if n.y < 0.0 { -n } else { n };
        let t = rand2(i, j, s ^ 0x99);
        let g = p.grass.lerp(p.grass2, t * 0.7 + (1.0 - n.y) * 2.0);
        if n.y < 0.75 { p.dirt.lerp(g, 0.4) } else { g }
    };
    for i in 0..rings {
        for j in 0..segs {
            let j1 = (j + 1) % segs;
            let (a, b) = (top[i][j], top[i][j1]);
            let (c, d) = (top[i + 1][j], top[i + 1][j1]);
            if i == 0 {
                let ctr = v3(0.0, top_h(0.0, 0.0, 0.0), 0.0);
                out.push((ctr, d, c, gcol(ctr, d, c, i as i32, j as i32)));
                continue;
            }
            out.push((a, d, c, gcol(a, d, c, i as i32, j as i32 * 2)));
            out.push((a, b, d, gcol(a, b, d, i as i32, j as i32 * 2 + 1)));
        }
    }
    // cliffs and rocky underside: levels downward from the rim
    let levels: i32 = 9;
    let mut prev: Vec<V3> = top[rings].clone();
    for k in 1..=levels {
        let kf = k as f32 / levels as f32;
        let mut ring = vec![];
        for j in 0..segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let shrink = if k == 1 { 0.97 } else { (1.0 - kf.powf(0.75)).max(0.0) };
            let jit = 0.82 + 0.3 * rand2(k, j as i32, s ^ 0x5);
            let r = edge_r(a) * shrink * if k == 1 { 1.0 } else { jit };
            let y = if k == 1 { -p.depth * 0.08 } else { -p.depth * kf.powf(1.1) * (0.9 + 0.2 * rand2(j as i32, k, s)) };
            let tip = k == levels;
            ring.push(if tip { v3(0.0, -p.depth, 0.0) } else { v3(a.cos() * r, y, a.sin() * r) });
        }
        for j in 0..segs {
            let j1 = (j + 1) % segs;
            let col = if k == 1 {
                p.dirt * (0.9 + 0.2 * rand2(j as i32, 0, s))
            } else {
                let t = (k as f32 / levels as f32) * 0.6 + 0.4 * rand2(j as i32, k, s ^ 7);
                p.rock.lerp(p.dirt * 0.8, (1.0 - t) * 0.5) * (0.75 + 0.35 * rand2(k, j as i32, s ^ 1))
            };
            out.push((prev[j], ring[j], prev[j1], col));
            out.push((prev[j1], ring[j], ring[j1], col * 0.95));
        }
        prev = ring;
    }
    // trees and rocks on top
    let mut placed: Vec<V3> = vec![];
    let mut tries = 0;
    while placed.len() < p.trees as usize && tries < 500 {
        tries += 1;
        let a = rand2(tries, 1, s ^ 0x71) * std::f32::consts::TAU;
        let rn = rand2(tries, 2, s ^ 0x71).sqrt() * 0.72;
        let r = edge_r(a) * rn;
        let (x, z) = (a.cos() * r, a.sin() * r);
        let pos = v3(x, top_h(x, z, rn) - 0.02, z);
        if placed.iter().any(|q| ((q.x - x).powi(2) + (q.z - z).powi(2)).sqrt() < p.radius * 0.13) {
            continue;
        }
        placed.push(pos);
        let hgt = p.radius * (0.28 + 0.2 * rand2(tries, 3, s));
        let style = if p.tree_style == "mixed" { if tries % 3 == 0 { "round" } else { "pine" } } else { p.tree_style.as_str() };
        let lv = p.leaves * (0.85 + 0.3 * rand2(tries, 4, s));
        tree(&mut out, pos, hgt, style, s ^ tries as u32, lv, p.trunk);
    }
    for k in 0..p.rocks {
        let a = rand2(k as i32, 9, s) * std::f32::consts::TAU;
        let rn = 0.5 + 0.4 * rand2(k as i32, 10, s);
        let r = edge_r(a) * rn;
        let (x, z) = (a.cos() * r, a.sin() * r);
        let rr = p.radius * (0.035 + 0.04 * rand2(k as i32, 11, s));
        rock(&mut out, v3(x, top_h(x, z, rn), z), rr, s ^ (k * 13), p.rock, 0.7);
    }
    out
}

pub fn terrain(size: f32, height: f32, res: u32, seed: u32, water: f32) -> Vec<RawTri> {
    let n = res.clamp(8, 400) as i32;
    let hgt = |i: i32, j: i32| -> f32 {
        let x = i as f32 / n as f32 - 0.5;
        let z = j as f32 / n as f32 - 0.5;
        let r = ridged(x * 3.0 + 10.0, z * 3.0, seed, 5, 0.5, 0);
        let fall = 1.0 - ((x * x + z * z).sqrt() * 1.6).min(1.0).powf(2.0);
        (r * 1.2 * fall).max(water) * height
    };
    let pt = |i: i32, j: i32| v3((i as f32 / n as f32 - 0.5) * size, hgt(i, j), (j as f32 / n as f32 - 0.5) * size);
    let colr = |a: V3, b: V3, c: V3| -> V3 {
        let y = (a.y + b.y + c.y) / 3.0 / height;
        let nrm = (b - a).cross(c - a).norm();
        let up = nrm.y.abs();
        if y <= water + 0.001 {
            hexc("#3d7fb5")
        } else if y < water + 0.04 {
            hexc("#e3cf9a")
        } else if y > 0.75 && up > 0.6 {
            hexc("#f4f7fb")
        } else if up < 0.75 {
            hexc("#7d7a78")
        } else {
            hexc("#5c9a4e").lerp(hexc("#3f7a3c"), y)
        }
    };
    let mut out = vec![];
    for j in 0..n {
        for i in 0..n {
            let (a, b, c, d) = (pt(i, j), pt(i + 1, j), pt(i, j + 1), pt(i + 1, j + 1));
            out.push((a, c, b, colr(a, c, b)));
            out.push((b, c, d, colr(b, c, d)));
        }
    }
    out
}
