//! Deterministic gradient noise, fBm, ridged noise, domain warp and periodic (tileable) variants.

#[inline]
pub fn hash2(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f).wrapping_add(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    h
}
#[inline]
pub fn hash1(x: i32, seed: u32) -> u32 {
    hash2(x, 0x1234_5678u32 as i32, seed)
}
/// Uniform float in [0,1) from integer coords.
#[inline]
pub fn rand2(x: i32, y: i32, seed: u32) -> f32 {
    (hash2(x, y, seed) >> 8) as f32 / 16_777_216.0
}

const GRAD: [(f32, f32); 8] = [
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (0.7071, 0.7071),
    (-0.7071, 0.7071),
    (0.7071, -0.7071),
    (-0.7071, -0.7071),
];

#[inline]
fn wrap(i: i32, p: i32) -> i32 {
    if p > 0 {
        i.rem_euclid(p)
    } else {
        i
    }
}

/// Gradient (Perlin-style) noise in roughly [-1,1]. `period` > 0 makes it tile in that axis.
#[inline]
pub fn perlin(x: f32, y: f32, seed: u32, px: i32, py: i32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let fx = x - xi;
    let fy = y - yi;
    let (ix, iy) = (xi as i32, yi as i32);
    let g = |i: i32, j: i32, dx: f32, dy: f32| {
        let h = hash2(wrap(i, px), wrap(j, py), seed) & 7;
        let (gx, gy) = GRAD[h as usize];
        gx * dx + gy * dy
    };
    let u = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
    let v = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
    let a = g(ix, iy, fx, fy);
    let b = g(ix + 1, iy, fx - 1.0, fy);
    let c = g(ix, iy + 1, fx, fy - 1.0);
    let d = g(ix + 1, iy + 1, fx - 1.0, fy - 1.0);
    let ab = a + (b - a) * u;
    let cd = c + (d - c) * u;
    (ab + (cd - ab) * v) * 1.414
}

#[inline]
pub fn noise(x: f32, y: f32, seed: u32) -> f32 {
    perlin(x, y, seed, 0, 0)
}

/// Fractal Brownian motion, result roughly in [-1,1].
pub fn fbm(x: f32, y: f32, seed: u32, octaves: u32, gain: f32) -> f32 {
    fbm_p(x, y, seed, octaves, gain, 0, 0)
}

/// fBm that tiles with integer period (px, py) at base frequency (0 = no tiling).
pub fn fbm_p(x: f32, y: f32, seed: u32, octaves: u32, gain: f32, px: i32, py: i32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 1.0;
    let mut norm = 0.0;
    let (mut fx, mut fy) = (x, y);
    let (mut ppx, mut ppy) = (px, py);
    for o in 0..octaves {
        sum += amp * perlin(fx, fy, seed.wrapping_add(o * 1013), ppx, ppy);
        norm += amp;
        amp *= gain;
        fx *= 2.0;
        fy *= 2.0;
        ppx *= 2;
        ppy *= 2;
    }
    sum / norm
}

/// Ridged multifractal in [0,1]: sharp crests, good for mountains.
pub fn ridged(x: f32, y: f32, seed: u32, octaves: u32, gain: f32, px: i32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 1.0;
    let mut norm = 0.0;
    let mut w = 1.0f32;
    let (mut fx, mut fy) = (x, y);
    let mut pp = px;
    for o in 0..octaves {
        let n = 1.0 - perlin(fx, fy, seed.wrapping_add(o * 7919), pp, 0).abs();
        let n = n * n * w;
        w = (n * 1.6).clamp(0.0, 1.0);
        sum += n * amp;
        norm += amp;
        amp *= gain;
        fx *= 2.0;
        fy *= 2.0;
        pp *= 2;
    }
    sum / norm
}

/// Domain-warped fBm in roughly [-1,1].
pub fn warped(x: f32, y: f32, seed: u32, octaves: u32, warp: f32) -> f32 {
    let qx = fbm(x, y, seed ^ 0xa5a5, 4, 0.5);
    let qy = fbm(x + 5.2, y + 1.3, seed ^ 0x5a5a, 4, 0.5);
    fbm(x + warp * qx, y + warp * qy, seed, octaves, 0.5)
}

#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Periodic Worley / Voronoi: returns (f1, f2, cell id hash) with cells tiling every `period` cells.
pub fn voronoi_p(x: f32, y: f32, seed: u32, period: i32, jitter: f32) -> (f32, f32, u32) {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let mut f1 = 9.0f32;
    let mut f2 = 9.0f32;
    let mut id = 0u32;
    for j in -1..=1 {
        for i in -1..=1 {
            let cx = xi + i;
            let cy = yi + j;
            let wx = wrap(cx, period);
            let wy = wrap(cy, period);
            let h = hash2(wx, wy, seed);
            let ox = 0.5 + jitter * ((h & 0xffff) as f32 / 65535.0 - 0.5);
            let oy = 0.5 + jitter * (((h >> 16) & 0xffff) as f32 / 65535.0 - 0.5);
            let dx = cx as f32 + ox - x;
            let dy = cy as f32 + oy - y;
            let d = (dx * dx + dy * dy).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
                id = h;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f1, f2, id)
}
