//! CPU path tracer: analytic + SDF + mesh (BVH) primitives, PBR-ish materials (diffuse, plastic,
//! metal, glass, emissive), physical-ish sky with sun, rect/sphere area lights with next-event
//! estimation, thin-lens depth of field, analytic fog, ACES tone mapping and an edge-aware
//! à-trous denoiser. Parallel over rows with rayon.

pub mod math;
pub mod mesh;

use crate::canvas::Canvas;
use crate::layers2d::Ctx;
use math::*;
use mesh::Mesh;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

fn s(x: &str) -> String {
    x.to_string()
}
macro_rules! dflt {
    ($t:ident { $($f:ident : $v:expr),* $(,)? }) => {
        impl Default for $t { fn default() -> Self { $t { $($f: $v),* } } }
    };
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene3d {
    pub camera: Camera,
    pub sky: Sky3,
    pub materials: BTreeMap<String, Material>,
    pub objects: Vec<Object>,
    pub lights: Vec<Light>,
    pub spp: u32,
    pub preview_spp: u32,
    pub bounces: u32,
    pub denoise: bool,
    pub exposure: f32,
    pub transparent: bool,
    pub fog: Option<Fog3>,
    pub clamp: f32,
    pub seed: u32,
}
dflt!(Scene3d {
    camera: Camera::default(), sky: Sky3::default(), materials: BTreeMap::new(), objects: vec![], lights: vec![],
    spp: 48, preview_spp: 12, bounces: 6, denoise: true, exposure: 0.0, transparent: false, fog: None, clamp: 6.0, seed: 0
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Camera {
    /// perspective | ortho
    pub kind: String,
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov: f32,
    pub aperture: f32,
    pub focus: Option<f32>,
    pub ortho_height: f32,
    /// shift the image vertically (fraction of frame), keeps verticals straight
    pub shift_y: f32,
}
dflt!(Camera { kind: s("perspective"), position: [0.0, 1.5, 6.0], target: [0.0, 0.8, 0.0], up: [0.0, 1.0, 0.0], fov: 35.0, aperture: 0.0, focus: None, ortho_height: 6.0, shift_y: 0.0 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sky3 {
    /// physical | gradient
    pub kind: String,
    pub zenith: String,
    pub horizon: String,
    pub ground: String,
    pub intensity: f32,
    pub sun: bool,
    pub sun_color: String,
    pub sun_intensity: f32,
    pub sun_elevation: f32,
    pub sun_azimuth: f32,
    pub sun_size: f32,
}
dflt!(Sky3 {
    kind: s("physical"), zenith: s("@sky_top"), horizon: s("@horizon"), ground: s("@ground"), intensity: 1.0, sun: true,
    sun_color: s("@sun"), sun_intensity: 3.0, sun_elevation: 30.0, sun_azimuth: 220.0, sun_size: 2.0
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    /// diffuse | plastic | metal | glass | emissive
    pub kind: String,
    pub color: String,
    /// default: glass 0, metal 0.15, others 0.4
    pub roughness: Option<f32>,
    pub ior: f32,
    pub emission: f32,
    /// glass: colour gained per unit distance travelled inside (Beer)
    pub density: f32,
    /// checker pattern: second colour and scale (world units)
    pub checker: Option<(String, f32)>,
}
dflt!(Material { kind: s("diffuse"), color: s("#d0d0d0"), roughness: None, ior: 1.5, emission: 0.0, density: 0.0, checker: None });

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Object {
    #[serde(flatten)]
    pub shape: Shape3,
    #[serde(default = "dmat")]
    pub material: String,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotate: [f32; 3],
    #[serde(default = "one")]
    pub scale: f32,
}
fn dmat() -> String {
    s("default")
}
fn one() -> f32 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Shape3 {
    Sphere { radius: f32 },
    Plane {},
    Disk { radius: f32 },
    Box { size: [f32; 3] },
    RoundBox { size: [f32; 3], radius: f32 },
    Cylinder { radius: f32, height: f32 },
    Torus { major: f32, minor: f32 },
    Capsule { radius: f32, height: f32 },
    Island {
        radius: f32,
        #[serde(default = "d_h")] height: f32,
        #[serde(default = "d_d")] depth: f32,
        #[serde(default)] seed: u32,
        #[serde(default = "d_trees")] trees: u32,
        #[serde(default = "d_rocks")] rocks: u32,
        #[serde(default = "d_style")] tree_style: String,
        #[serde(default)] colors: BTreeMap<String, String>,
    },
    Tree { height: f32, #[serde(default = "d_style")] style: String, #[serde(default)] seed: u32, #[serde(default)] colors: BTreeMap<String, String> },
    Rock { radius: f32, #[serde(default)] seed: u32, #[serde(default = "one")] squash: f32 },
    Terrain { size: f32, height: f32, #[serde(default = "d_res")] res: u32, #[serde(default)] seed: u32, #[serde(default)] water: f32 },
    Icosphere { radius: f32, #[serde(default = "d_sub")] subdivisions: u32 },
}
fn d_h() -> f32 {
    0.35
}
fn d_d() -> f32 {
    1.6
}
fn d_trees() -> u32 {
    7
}
fn d_rocks() -> u32 {
    4
}
fn d_style() -> String {
    s("pine")
}
fn d_res() -> u32 {
    96
}
fn d_sub() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Light {
    /// rect | sphere
    pub kind: String,
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub size: [f32; 2],
    pub radius: f32,
    pub color: String,
    pub intensity: f32,
    pub visible: bool,
}
dflt!(Light { kind: s("rect"), position: [0.0, 4.0, 2.0], target: [0.0, 0.0, 0.0], size: [2.0, 2.0], radius: 0.3, color: s("#ffffff"), intensity: 8.0, visible: false });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Fog3 {
    pub density: f32,
    pub color: String,
    pub sun_scatter: f32,
}
dflt!(Fog3 { density: 0.02, color: s("@horizon"), sun_scatter: 0.6 });

// ------------------------------------------------------------------ runtime

#[derive(Clone, Copy, PartialEq)]
enum MK {
    Diffuse,
    Plastic,
    Metal,
    Glass,
    Emissive,
}

struct Mat {
    k: MK,
    col: V3,
    rough: f32,
    ior: f32,
    emit: V3,
    density: f32,
    checker: Option<(V3, f32)>,
}

enum Geo {
    Sphere(f32),
    Plane,
    Disk(f32),
    Box(V3),
    Sdf(SdfK, V3),
    Cyl(f32, f32),
    Mesh(Arc<Mesh>),
}
#[derive(Clone, Copy)]
enum SdfK {
    Torus(f32, f32),
    RoundBox(V3, f32),
    Capsule(f32, f32),
}

struct Obj {
    geo: Geo,
    mat: usize,
    rot: M3,
    inv: M3,
    pos: V3,
    scale: f32,
    bmin: V3,
    bmax: V3,
    infinite: bool,
}

struct Lt {
    rect: bool,
    c: V3,
    n: V3,
    u: V3,
    v: V3,
    w: f32,
    h: f32,
    r: f32,
    le: V3,
    visible: bool,
}

struct Hit {
    t: f32,
    n: V3,
    mat: usize,
    col: V3,
    light: Option<usize>,
}

struct World {
    objs: Vec<Obj>,
    mats: Vec<Mat>,
    lights: Vec<Lt>,
    sky_kind_physical: bool,
    zen: V3,
    hor: V3,
    gnd: V3,
    sky_i: f32,
    sun: Option<(V3, V3, f32)>, // dir, irradiance colour, cos(half angle)
    fog: Option<(f32, V3, f32)>,
}

fn rgb(ctx: &Ctx, sp: &str) -> Result<V3, String> {
    let c = ctx.c(sp)?;
    Ok(v3(c.r, c.g, c.b))
}

fn local_bounds(g: &Geo) -> Option<(V3, V3)> {
    Some(match g {
        Geo::Sphere(r) => (V3::splat(-r), V3::splat(*r)),
        Geo::Plane => return None,
        Geo::Disk(r) => (v3(-r, -1e-3, -r), v3(*r, 1e-3, *r)),
        Geo::Box(h) => (-*h, *h),
        Geo::Sdf(_, h) => (-*h, *h),
        Geo::Cyl(r, h) => (v3(-r, -h, -r), v3(*r, *h, *r)),
        Geo::Mesh(m) => (m.min, m.max),
    })
}

fn build_world(sc: &Scene3d, ctx: &Ctx) -> Result<World, String> {
    let mut mats = vec![Mat { k: MK::Diffuse, col: V3::splat(0.75), rough: 0.5, ior: 1.5, emit: V3::ZERO, density: 0.0, checker: None }];
    let mut mat_idx: BTreeMap<String, usize> = BTreeMap::new();
    mat_idx.insert(s("default"), 0);
    for (name, m) in &sc.materials {
        let k = match m.kind.as_str() {
            "diffuse" => MK::Diffuse,
            "plastic" => MK::Plastic,
            "metal" => MK::Metal,
            "glass" => MK::Glass,
            "emissive" => MK::Emissive,
            o => return Err(format!("material '{}': unknown kind '{}' (diffuse, plastic, metal, glass, emissive)", name, o)),
        };
        let col = rgb(ctx, &m.color)?;
        let checker = match &m.checker {
            Some((c2, sc_)) => Some((rgb(ctx, c2)?, *sc_)),
            None => None,
        };
        mat_idx.insert(name.clone(), mats.len());
        let rough = m.roughness.unwrap_or(match k { MK::Glass => 0.0, MK::Metal => 0.15, _ => 0.4 });
        mats.push(Mat { k, col, rough: rough.clamp(0.0, 1.0), ior: m.ior.max(1.0), emit: col * m.emission, density: m.density, checker });
    }
    let pal_col = |key: &str, colors: &BTreeMap<String, String>, dflt: &str| -> Result<V3, String> {
        match colors.get(key) {
            Some(c) => rgb(ctx, c),
            None => rgb(ctx, dflt),
        }
    };
    let mut objs = vec![];
    for (i, o) in sc.objects.iter().enumerate() {
        let mat = *mat_idx.get(&o.material).ok_or_else(|| {
            format!("object {} uses unknown material '{}' (defined: {})", i, o.material, mat_idx.keys().cloned().collect::<Vec<_>>().join(", "))
        })?;
        let geo = match &o.shape {
            Shape3::Sphere { radius } => Geo::Sphere(*radius),
            Shape3::Plane {} => Geo::Plane,
            Shape3::Disk { radius } => Geo::Disk(*radius),
            Shape3::Box { size } => Geo::Box(V3::from(*size) * 0.5),
            Shape3::RoundBox { size, radius } => Geo::Sdf(SdfK::RoundBox(V3::from(*size) * 0.5, *radius), V3::from(*size) * 0.5 + V3::splat(1e-3)),
            Shape3::Cylinder { radius, height } => Geo::Cyl(*radius, height * 0.5),
            Shape3::Torus { major, minor } => Geo::Sdf(SdfK::Torus(*major, *minor), v3(major + minor, *minor, major + minor) + V3::splat(1e-3)),
            Shape3::Capsule { radius, height } => Geo::Sdf(SdfK::Capsule(*radius, height * 0.5), v3(*radius, height * 0.5 + radius, *radius) + V3::splat(1e-3)),
            Shape3::Island { radius, height, depth, seed, trees, rocks, tree_style, colors } => {
                let p = mesh::IslandParams {
                    radius: *radius,
                    height: *height,
                    depth: *depth,
                    seed: ctx.seed(*seed, 0xa00),
                    trees: (*trees).min(60),
                    rocks: (*rocks).min(30),
                    grass: pal_col("grass", colors, "#6fae4f")?,
                    grass2: pal_col("grass2", colors, "#9cc95a")?,
                    dirt: pal_col("dirt", colors, "#8a5a3b")?,
                    rock: pal_col("rock", colors, "#6e6a72")?,
                    leaves: pal_col("leaves", colors, "#3f8a4a")?,
                    trunk: pal_col("trunk", colors, "#6b4630")?,
                    tree_style: tree_style.clone(),
                };
                Geo::Mesh(Arc::new(Mesh::from_tris(mesh::island(&p))))
            }
            Shape3::Tree { height, style, seed, colors } => {
                let mut t = vec![];
                mesh::tree(&mut t, V3::ZERO, *height, style, ctx.seed(*seed, 0xb00), pal_col("leaves", colors, "#3f8a4a")?, pal_col("trunk", colors, "#6b4630")?);
                Geo::Mesh(Arc::new(Mesh::from_tris(t)))
            }
            Shape3::Rock { radius, seed, squash } => {
                let mut t = vec![];
                mesh::rock(&mut t, V3::ZERO, *radius, ctx.seed(*seed, 0xc00), V3::ONE, *squash);
                Geo::Mesh(Arc::new(Mesh::from_tris(t)))
            }
            Shape3::Terrain { size, height, res, seed, water } => Geo::Mesh(Arc::new(Mesh::from_tris(mesh::terrain(*size, *height, *res, ctx.seed(*seed, 0xd00), *water)))),
            Shape3::Icosphere { radius, subdivisions } => {
                let (v, f) = mesh::icosphere((*subdivisions).min(5));
                let t = f.iter().map(|t| (v[t[0]] * *radius, v[t[1]] * *radius, v[t[2]] * *radius, V3::ONE)).collect();
                Geo::Mesh(Arc::new(Mesh::from_tris(t)))
            }
        };
        let rot = M3::euler(o.rotate);
        let inv = rot.t();
        let pos = V3::from(o.position);
        let scale = o.scale.max(1e-4);
        let (bmin, bmax, infinite) = match local_bounds(&geo) {
            Some((a, b)) => {
                let mut mn = V3::splat(f32::MAX);
                let mut mx = V3::splat(f32::MIN);
                for i in 0..8 {
                    let c = v3(if i & 1 == 0 { a.x } else { b.x }, if i & 2 == 0 { a.y } else { b.y }, if i & 4 == 0 { a.z } else { b.z });
                    let w = rot.mv(c) * scale + pos;
                    mn = mn.min(w);
                    mx = mx.max(w);
                }
                (mn - V3::splat(1e-3), mx + V3::splat(1e-3), false)
            }
            None => (V3::ZERO, V3::ZERO, true),
        };
        objs.push(Obj { geo, mat, rot, inv, pos, scale, bmin, bmax, infinite });
    }
    let mut lights = vec![];
    for l in &sc.lights {
        let c = V3::from(l.position);
        let n = (V3::from(l.target) - c).norm();
        let (u, v) = onb(n);
        lights.push(Lt { rect: l.kind != "sphere", c, n, u, v, w: l.size[0], h: l.size[1], r: l.radius.max(1e-3), le: rgb(ctx, &l.color)? * l.intensity, visible: l.visible });
    }
    let sk = &sc.sky;
    let sun = if sk.sun {
        let el = sk.sun_elevation.to_radians();
        let az = sk.sun_azimuth.to_radians();
        let d = v3(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).norm();
        Some((d, rgb(ctx, &sk.sun_color)? * sk.sun_intensity, (sk.sun_size.max(0.05) * 0.5).to_radians().cos()))
    } else {
        None
    };
    let fog = match &sc.fog {
        Some(f) => Some((f.density, rgb(ctx, &f.color)? * sc.sky.intensity, f.sun_scatter)),
        None => None,
    };
    Ok(World {
        objs,
        mats,
        lights,
        sky_kind_physical: sk.kind != "gradient",
        zen: rgb(ctx, &sk.zenith)?,
        hor: rgb(ctx, &sk.horizon)?,
        gnd: rgb(ctx, &sk.ground)?,
        sky_i: sk.intensity,
        sun,
        fog,
    })
}

fn sdf(k: SdfK, p: V3) -> f32 {
    match k {
        SdfK::Torus(r1, r2) => {
            let q = (p.x * p.x + p.z * p.z).sqrt() - r1;
            (q * q + p.y * p.y).sqrt() - r2
        }
        SdfK::RoundBox(b, r) => {
            let q = p.abs() - b + V3::splat(r);
            q.max(V3::ZERO).len() + q.x.max(q.y).max(q.z).min(0.0) - r
        }
        SdfK::Capsule(r, h) => {
            let y = p.y.clamp(-h, h);
            (p - v3(0.0, y, 0.0)).len() - r
        }
    }
}

impl World {
    fn intersect(&self, o: V3, d: V3, tmax: f32) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        let mut tb = tmax;
        let inv_d = v3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        for ob in &self.objs {
            if !ob.infinite && mesh::slab(ob.bmin, ob.bmax, o, inv_d, tb).is_none() {
                continue;
            }
            let lo = ob.inv.mv(o - ob.pos) * (1.0 / ob.scale);
            let ld = ob.inv.mv(d) * (1.0 / ob.scale);
            if let Some((t, n, col)) = local_hit(&ob.geo, lo, ld, tb) {
                if t < tb {
                    tb = t;
                    best = Some(Hit { t, n: ob.rot.mv(n).norm(), mat: ob.mat, col, light: None });
                }
            }
        }
        for (i, l) in self.lights.iter().enumerate() {
            if !l.visible {
                continue;
            }
            if let Some(t) = light_hit(l, o, d) {
                if t < tb {
                    tb = t;
                    best = Some(Hit { t, n: -l.n, mat: 0, col: V3::ONE, light: Some(i) });
                }
            }
        }
        best
    }
    fn occluded(&self, o: V3, d: V3, dist: f32) -> bool {
        let inv_d = v3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        for ob in &self.objs {
            if self.mats[ob.mat].k == MK::Emissive {
                continue;
            }
            if !ob.infinite && mesh::slab(ob.bmin, ob.bmax, o, inv_d, dist).is_none() {
                continue;
            }
            let lo = ob.inv.mv(o - ob.pos) * (1.0 / ob.scale);
            let ld = ob.inv.mv(d) * (1.0 / ob.scale);
            if let Some((t, _, _)) = local_hit(&ob.geo, lo, ld, dist) {
                if t < dist {
                    return true;
                }
            }
        }
        false
    }
    fn sky(&self, d: V3, with_sun: bool) -> V3 {
        let y = d.y;
        let mut c = if y >= 0.0 {
            self.hor.lerp(self.zen, y.max(0.0).powf(0.55))
        } else {
            self.hor.lerp(self.gnd, (-y).powf(0.35).min(1.0))
        };
        if let Some((sd, sc, cosr)) = self.sun {
            if self.sky_kind_physical {
                let mu = d.dot(sd).max(0.0);
                let horizon_glow = (1.0 - y.abs()).powf(6.0) * 0.35;
                c += sc * (0.025 * mu.powf(6.0) + 0.06 * mu.powf(48.0) + 0.02 * horizon_glow * mu);
            }
            if with_sun && d.dot(sd) > cosr {
                let solid = std::f32::consts::TAU * (1.0 - cosr);
                c += sc * (1.0 / solid);
            }
        }
        c * self.sky_i
    }
}

fn local_hit(g: &Geo, o: V3, d: V3, tmax: f32) -> Option<(f32, V3, V3)> {
    match g {
        Geo::Sphere(r) => {
            let a = d.dot(d);
            let b = o.dot(d);
            let c = o.dot(o) - r * r;
            let disc = b * b - a * c;
            if disc < 0.0 {
                return None;
            }
            let sq = disc.sqrt();
            let mut t = (-b - sq) / a;
            if t < 1e-4 {
                t = (-b + sq) / a;
            }
            if t < 1e-4 || t > tmax {
                return None;
            }
            Some((t, (o + d * t) * (1.0 / r), V3::ONE))
        }
        Geo::Plane | Geo::Disk(_) => {
            if d.y.abs() < 1e-9 {
                return None;
            }
            let t = -o.y / d.y;
            if t < 1e-4 || t > tmax {
                return None;
            }
            if let Geo::Disk(r) = g {
                let p = o + d * t;
                if p.x * p.x + p.z * p.z > r * r {
                    return None;
                }
            }
            Some((t, v3(0.0, 1.0, 0.0), V3::ONE))
        }
        Geo::Box(h) => {
            let inv = v3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
            let t1 = (-*h - o) * inv;
            let t2 = (*h - o) * inv;
            let tn = t1.min(t2);
            let tf = t1.max(t2);
            let t0 = tn.x.max(tn.y).max(tn.z);
            let t1_ = tf.x.min(tf.y).min(tf.z);
            if t0 > t1_ || t1_ < 1e-4 {
                return None;
            }
            let t = if t0 > 1e-4 { t0 } else { t1_ };
            if t > tmax {
                return None;
            }
            let p = o + d * t;
            let q = v3(p.x / h.x, p.y / h.y, p.z / h.z);
            let a = q.abs();
            let n = if a.x > a.y && a.x > a.z {
                v3(q.x.signum(), 0.0, 0.0)
            } else if a.y > a.z {
                v3(0.0, q.y.signum(), 0.0)
            } else {
                v3(0.0, 0.0, q.z.signum())
            };
            Some((t, n, V3::ONE))
        }
        Geo::Cyl(r, h) => {
            let mut best: Option<(f32, V3)> = None;
            let a = d.x * d.x + d.z * d.z;
            if a > 1e-12 {
                let b = o.x * d.x + o.z * d.z;
                let c = o.x * o.x + o.z * o.z - r * r;
                let disc = b * b - a * c;
                if disc >= 0.0 {
                    let sq = disc.sqrt();
                    for t in [(-b - sq) / a, (-b + sq) / a] {
                        if t > 1e-4 && t < tmax {
                            let y = o.y + d.y * t;
                            if y.abs() <= *h && best.map_or(true, |b| t < b.0) {
                                let p = o + d * t;
                                best = Some((t, v3(p.x, 0.0, p.z).norm()));
                            }
                        }
                    }
                }
            }
            if d.y.abs() > 1e-9 {
                for cy in [-*h, *h] {
                    let t = (cy - o.y) / d.y;
                    if t > 1e-4 && t < tmax {
                        let p = o + d * t;
                        if p.x * p.x + p.z * p.z <= r * r && best.map_or(true, |b| t < b.0) {
                            best = Some((t, v3(0.0, cy.signum(), 0.0)));
                        }
                    }
                }
            }
            best.map(|(t, n)| (t, n, V3::ONE))
        }
        Geo::Sdf(k, h) => {
            let dl = d.len();
            let dn = d * (1.0 / dl);
            let inv = v3(1.0 / dn.x, 1.0 / dn.y, 1.0 / dn.z);
            let (t0, t1) = mesh::slab(-*h, *h, o, inv, tmax * dl)?;
            let mut t = t0;
            let inside = sdf(*k, o + dn * t) < 0.0;
            let sign = if inside { -1.0 } else { 1.0 };
            for _ in 0..160 {
                let p = o + dn * t;
                let dist = sdf(*k, p) * sign;
                if dist < 2e-4 {
                    if t < 2e-3 && !inside && t == t0 && t0 == 0.0 {
                        // started on surface, nudge
                    }
                    let e = 1e-4;
                    let n = v3(
                        sdf(*k, p + v3(e, 0.0, 0.0)) - sdf(*k, p - v3(e, 0.0, 0.0)),
                        sdf(*k, p + v3(0.0, e, 0.0)) - sdf(*k, p - v3(0.0, e, 0.0)),
                        sdf(*k, p + v3(0.0, 0.0, e)) - sdf(*k, p - v3(0.0, 0.0, e)),
                    )
                    .norm();
                    let tw = t / dl;
                    if tw < 1e-4 {
                        t += 1e-3;
                        continue;
                    }
                    return Some((tw, n, V3::ONE));
                }
                t += dist.max(1e-4) * 0.9;
                if t > t1 {
                    return None;
                }
            }
            None
        }
        Geo::Mesh(m) => {
            let (t, i) = m.intersect(o, d, tmax)?;
            let tri = &m.tris[i];
            let n = if tri.n.dot(d) > 0.0 { -tri.n } else { tri.n };
            Some((t, n, tri.col))
        }
    }
}

fn light_hit(l: &Lt, o: V3, d: V3) -> Option<f32> {
    if l.rect {
        let dn = d.dot(l.n);
        if dn.abs() < 1e-9 {
            return None;
        }
        let t = (l.c - o).dot(l.n) / dn;
        if t < 1e-4 {
            return None;
        }
        let p = o + d * t - l.c;
        if p.dot(l.u).abs() <= l.w * 0.5 && p.dot(l.v).abs() <= l.h * 0.5 {
            Some(t)
        } else {
            None
        }
    } else {
        let oc = o - l.c;
        let b = oc.dot(d);
        let c = oc.dot(oc) - l.r * l.r;
        let disc = b * b - c;
        if disc < 0.0 {
            return None;
        }
        let t = -b - disc.sqrt();
        if t > 1e-4 {
            Some(t)
        } else {
            None
        }
    }
}

fn schlick(f0: f32, c: f32) -> f32 {
    f0 + (1.0 - f0) * (1.0 - c.clamp(0.0, 1.0)).powi(5)
}

fn fresnel_diel(cosi: f32, eta: f32) -> f32 {
    let sint2 = eta * eta * (1.0 - cosi * cosi).max(0.0);
    if sint2 >= 1.0 {
        return 1.0;
    }
    let cost = (1.0 - sint2).sqrt();
    let rs = (eta * cosi - cost) / (eta * cosi + cost);
    let rp = (cosi - eta * cost) / (cosi + eta * cost);
    0.5 * (rs * rs + rp * rp)
}

/// Direct light from sun + area lights at a diffuse point.
fn direct(w: &World, p: V3, n: V3, rng: &mut Rng) -> V3 {
    let mut l = V3::ZERO;
    let inv_pi = std::f32::consts::FRAC_1_PI;
    if let Some((sd, sc, cosr)) = w.sun {
        // sample a direction inside the sun cone
        let (t, b) = onb(sd);
        let u1 = rng.f();
        let u2 = rng.f();
        let ct = 1.0 - u1 * (1.0 - cosr);
        let st = (1.0 - ct * ct).max(0.0).sqrt();
        let phi = std::f32::consts::TAU * u2;
        let dir = (t * (st * phi.cos()) + b * (st * phi.sin()) + sd * ct).norm();
        let c = n.dot(dir);
        if c > 0.0 && !w.occluded(p + n * 1e-3, dir, 1e5) {
            l += sc * (c * inv_pi);
        }
    }
    for lt in &w.lights {
        let (q, nq, area) = if lt.rect {
            let q = lt.c + lt.u * ((rng.f() - 0.5) * lt.w) + lt.v * ((rng.f() - 0.5) * lt.h);
            (q, lt.n, lt.w * lt.h)
        } else {
            let z = 1.0 - 2.0 * rng.f();
            let r = (1.0 - z * z).max(0.0).sqrt();
            let ph = std::f32::consts::TAU * rng.f();
            let nn = v3(r * ph.cos(), r * ph.sin(), z);
            (lt.c + nn * lt.r, nn, 4.0 * std::f32::consts::PI * lt.r * lt.r)
        };
        let dv = q - p;
        let d2 = dv.dot(dv).max(1e-6);
        let dist = d2.sqrt();
        let dir = dv * (1.0 / dist);
        let c = n.dot(dir);
        let cl = if lt.rect { (-dir).dot(nq) } else { (-dir).dot(nq) };
        if c <= 0.0 || cl <= 0.0 {
            continue;
        }
        if w.occluded(p + n * 1e-3, dir, dist - 2e-3) {
            continue;
        }
        l += lt.le * (inv_pi * c * cl * area / d2);
    }
    l
}

struct Sample {
    l: V3,
    alpha: f32,
    albedo: V3,
    normal: V3,
    depth: f32,
}

fn trace(w: &World, mut o: V3, mut d: V3, max_b: u32, clampv: f32, transparent: bool, rng: &mut Rng) -> Sample {
    let mut l = V3::ZERO;
    let mut thr = V3::ONE;
    let mut spec = true;
    let mut out = Sample { l: V3::ZERO, alpha: 1.0, albedo: V3::ONE, normal: V3::ZERO, depth: 1e4 };
    let mut fog_t = 1.0;
    let mut fog_add = V3::ZERO;
    // denoiser features come from the first non-specular hit (keeps refraction/reflection sharp)
    let mut feat = false;
    let mut dist_acc = 0.0f32;
    for depth in 0..max_b {
        let hit = w.intersect(o, d, 1e5);
        let hit = match hit {
            None => {
                if depth == 0 && transparent {
                    out.alpha = 0.0;
                    out.albedo = V3::ONE;
                    break;
                }
                let sky = w.sky(d, spec);
                let mut add = thr * sky;
                if depth > 0 && add.maxc() > clampv {
                    add = add * (clampv / add.maxc());
                }
                l += add;
                if !feat {
                    out.albedo = (thr * sky).max(V3::splat(1e-3));
                    out.normal = -d;
                    out.depth = dist_acc + 1e3;
                }
                if depth == 0 {
                    if let Some((den, fc, ss)) = w.fog {
                        let _ = den;
                        let sun_s = w.sun.map(|(sd, sc, _)| sc * (ss * 0.05 * d.dot(sd).max(0.0).powf(8.0))).unwrap_or(V3::ZERO);
                        // sky seen through distant fog: blend towards fog near the horizon
                        let k = (1.0 - d.y.abs()).powf(10.0) * 0.6;
                        l = l.lerp(fc + sun_s, k);
                    }
                }
                break;
            }
            Some(h) => h,
        };
        let p = o + d * hit.t;
        dist_acc += hit.t;
        if depth == 0 {
            if let Some((den, fc, ss)) = w.fog {
                fog_t = (-den * hit.t).exp();
                let sun_s = w.sun.map(|(sd, sc, _)| sc * (ss * 0.08 * d.dot(sd).max(0.0).powf(6.0))).unwrap_or(V3::ZERO);
                fog_add = (fc + sun_s) * (1.0 - fog_t);
            }
        }
        if let Some(li) = hit.light {
            if spec {
                l += thr * w.lights[li].le;
            }
            if !feat {
                out.albedo = (thr * w.lights[li].le).max(V3::splat(1e-3));
                out.normal = hit.n;
                out.depth = dist_acc;
                feat = true;
            }
            break;
        }
        let m = &w.mats[hit.mat];
        let mut base = m.col * hit.col;
        if let Some((c2, sc)) = m.checker {
            let q = (p * (1.0 / sc.max(1e-3))).abs();
            let ch = ((q.x.floor() + q.z.floor() + q.y.floor()) as i64) & 1;
            if ch == 1 {
                base = c2 * hit.col;
            }
        }
        let n = hit.n;
        let front = d.dot(n) < 0.0;
        let nf = if front { n } else { -n };
        if !feat {
            let specular = m.k == MK::Glass || (m.k == MK::Metal && m.rough < 0.3);
            if !specular || depth + 1 == max_b {
                out.albedo = match m.k {
                    MK::Glass | MK::Metal => thr * base,
                    MK::Emissive => thr * m.emit,
                    _ => thr * base,
                }
                .max(V3::splat(1e-3));
                out.normal = nf;
                out.depth = dist_acc;
                feat = true;
            }
        }
        match m.k {
            MK::Emissive => {
                l += thr * m.emit;
                break;
            }
            MK::Diffuse | MK::Plastic => {
                let mut wd = 1.0;
                if m.k == MK::Plastic {
                    let cosi = (-d).dot(nf).max(0.0);
                    let f = schlick(0.04, cosi) * (1.0 - m.rough * 0.5);
                    let pr = f.max(0.08).min(0.9);
                    if rng.f() < pr {
                        let h = ggx_h(nf, m.rough.max(0.02), rng);
                        let nd = reflect(d, h);
                        if nd.dot(nf) <= 0.0 {
                            break;
                        }
                        thr = thr * (f / pr);
                        o = p + nf * 1e-3;
                        d = nd;
                        spec = m.rough < 0.35;
                        continue;
                    }
                    wd = (1.0 - f) / (1.0 - pr);
                }
                let mut dl = thr * base * direct(w, p, nf, rng) * wd;
                if depth > 0 && dl.maxc() > clampv {
                    dl = dl * (clampv / dl.maxc());
                }
                l += dl;
                thr = thr * base * wd;
                o = p + nf * 1e-3;
                d = cosine_dir(nf, rng);
                spec = false;
            }
            MK::Metal => {
                let h = ggx_h(nf, m.rough.max(0.005), rng);
                let nd = reflect(d, h);
                if nd.dot(nf) <= 0.0 {
                    break;
                }
                let cosi = nd.dot(h).max(0.0);
                let f = base + (V3::ONE - base) * (1.0 - cosi).powi(5);
                thr = thr * f;
                o = p + nf * 1e-3;
                d = nd;
                spec = true;
            }
            MK::Glass => {
                let h = if m.rough > 0.0 { ggx_h(nf, m.rough, rng) } else { nf };
                let eta = if front { 1.0 / m.ior } else { m.ior };
                let cosi = (-d).dot(h).clamp(0.0, 1.0);
                let f = fresnel_diel(cosi, eta);
                if rng.f() < f {
                    let nd = reflect(d, h);
                    o = p + nf * 1e-3;
                    d = nd;
                } else {
                    let k = 1.0 - eta * eta * (1.0 - cosi * cosi);
                    let t = d * eta + h * (eta * cosi - k.max(0.0).sqrt());
                    o = p - nf * 1e-3;
                    d = t.norm();
                    if front {
                        thr = thr * base.lerp(V3::ONE, 0.25);
                    } else if m.density > 0.0 {
                        // Beer absorption over the path travelled inside
                        let a = (V3::ONE - base) * (-m.density * hit.t);
                        thr = thr * a.exp();
                    }
                }
                spec = true;
            }
        }
        if depth >= 3 {
            let q = thr.maxc().min(0.95);
            if rng.f() > q {
                break;
            }
            thr = thr * (1.0 / q);
        }
    }
    out.l = l * fog_t + fog_add * if out.alpha > 0.0 && out.depth < 1e4 { 1.0 } else { 0.0 };
    out
}

fn aces(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
}

pub fn render(sc: &Scene3d, ctx: &Ctx) -> Result<Canvas, String> {
    let w = build_world(sc, ctx)?;
    let (wd, ht) = (ctx.w, ctx.h);
    let cam = &sc.camera;
    let pos = V3::from(cam.position);
    let tgt = V3::from(cam.target);
    let fwd = (tgt - pos).norm();
    let right = fwd.cross(V3::from(cam.up)).norm();
    let up = right.cross(fwd);
    let aspect = wd as f32 / ht as f32;
    let ortho = cam.kind == "ortho";
    let th = (cam.fov.to_radians() * 0.5).tan();
    let focus = cam.focus.unwrap_or((tgt - pos).len());
    let spp = if ctx.preview { sc.preview_spp.max(1) } else { sc.spp.max(1) };
    let maxb = sc.bounces.clamp(1, 16);
    let seed = ctx.seed(sc.seed, 0xe00) as u64;
    let n = wd * ht;
    let mut col = vec![V3::ZERO; n];
    let mut alb = vec![V3::ZERO; n];
    let mut nor = vec![V3::ZERO; n];
    let mut dep = vec![0.0f32; n];
    let mut alpha = vec![0.0f32; n];
    col.par_chunks_mut(wd)
        .zip(alb.par_chunks_mut(wd))
        .zip(nor.par_chunks_mut(wd))
        .zip(dep.par_chunks_mut(wd))
        .zip(alpha.par_chunks_mut(wd))
        .enumerate()
        .for_each(|(y, ((((cr, ar), nr), dr), alr))| {
            let mut rng = Rng::new(seed ^ ((y as u64) << 20) ^ 0x5bd1e995);
            for x in 0..wd {
                let mut acc = V3::ZERO;
                let mut aa = V3::ZERO;
                let mut na = V3::ZERO;
                let mut da = 0.0;
                let mut al = 0.0;
                for si in 0..spp {
                    // stratified jitter on a small grid
                    let g = (spp as f32).sqrt().ceil() as u32;
                    let jx = ((si % g) as f32 + rng.f()) / g as f32;
                    let jy = ((si / g) as f32 + rng.f()) / g as f32;
                    let sx = ((x as f32 + jx) / wd as f32) * 2.0 - 1.0;
                    let sy = 1.0 - ((y as f32 + jy) / ht as f32) * 2.0 + cam.shift_y * 2.0;
                    let (o, d) = if ortho {
                        let hh = cam.ortho_height * 0.5;
                        (pos + right * (sx * hh * aspect) + up * (sy * hh), fwd)
                    } else {
                        let d = (fwd + right * (sx * th * aspect) + up * (sy * th)).norm();
                        if cam.aperture > 0.0 {
                            let fp = pos + d * (focus / d.dot(fwd));
                            let r = cam.aperture * 0.5 * rng.f().sqrt();
                            let a = std::f32::consts::TAU * rng.f();
                            let o = pos + right * (r * a.cos()) + up * (r * a.sin());
                            (o, (fp - o).norm())
                        } else {
                            (pos, d)
                        }
                    };
                    let s = trace(&w, o, d, maxb, sc.clamp.max(1.0), sc.transparent, &mut rng);
                    let mut lv = s.l;
                    if !(lv.x.is_finite() && lv.y.is_finite() && lv.z.is_finite()) {
                        lv = V3::ZERO;
                    }
                    acc += lv;
                    aa += s.albedo;
                    na += s.normal;
                    da += s.depth.min(1e4);
                    al += s.alpha;
                }
                let k = 1.0 / spp as f32;
                cr[x] = acc * k;
                ar[x] = aa * k;
                nr[x] = na.norm();
                dr[x] = da * k;
                alr[x] = al * k;
            }
        });
    if sc.denoise {
        col = atrous(&col, &alb, &nor, &dep, wd, ht, spp);
    }
    let ex = 2f32.powf(sc.exposure);
    let mut out = Canvas::new(wd, ht);
    out.fill(|x, y| {
        let i = y * wd + x;
        let c = col[i] * ex;
        let a = alpha[i];
        let t = [aces(c.x), aces(c.y), aces(c.z)];
        [t[0].min(a), t[1].min(a), t[2].min(a), a]
    });
    // radiance includes zero for uncovered samples, so colour is already "premultiplied" by coverage
    Ok(out)
}

/// Edge-aware à-trous wavelet denoiser guided by albedo, normal and depth (demodulated).
fn atrous(col: &[V3], alb: &[V3], nor: &[V3], dep: &[f32], w: usize, h: usize, spp: u32) -> Vec<V3> {
    let eps = V3::splat(1e-3);
    let mut irr: Vec<V3> = col
        .iter()
        .zip(alb.iter())
        .map(|(c, a)| {
            let a = a.max(eps);
            v3(c.x / a.x, c.y / a.y, c.z / a.z)
        })
        .collect();
    let kern = [1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 16.0];
    let iters = if spp >= 256 { 3 } else { 5 };
    let mut sigma_c = 0.6f32 * (32.0 / spp as f32).sqrt().clamp(0.4, 3.0);
    for it in 0..iters {
        let step = 1usize << it;
        let src = irr.clone();
        irr.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let i = y * w + x;
                let cp = src[i];
                let np = nor[i];
                let dp = dep[i];
                let ap = alb[i];
                let mut sum = V3::ZERO;
                let mut ws = 0.0;
                for j in 0..5 {
                    let yy = y as isize + (j as isize - 2) * step as isize;
                    if yy < 0 || yy >= h as isize {
                        continue;
                    }
                    for k in 0..5 {
                        let xx = x as isize + (k as isize - 2) * step as isize;
                        if xx < 0 || xx >= w as isize {
                            continue;
                        }
                        let q = yy as usize * w + xx as usize;
                        let cq = src[q];
                        let dc = cp - cq;
                        let lc = (dc.dot(dc)).sqrt() / (cp.luma().max(cq.luma()) + 0.05);
                        let wc = (-lc / sigma_c).exp();
                        let wn = np.dot(nor[q]).max(0.0).powf(64.0);
                        let wz = (-(dp - dep[q]).abs() / (0.02 * dp.max(0.1) * step as f32 + 1e-3)).exp();
                        let da = ap - alb[q];
                        let wa = (-(da.dot(da)) * 40.0).exp();
                        let wt = kern[j] * kern[k] * wc * wn * wz * wa;
                        sum += cq * wt;
                        ws += wt;
                    }
                }
                row[x] = if ws > 1e-8 { sum * (1.0 / ws) } else { cp };
            }
        });
        sigma_c *= 0.6;
    }
    irr.iter().zip(alb.iter()).map(|(c, a)| *c * a.max(eps)).collect()
}
