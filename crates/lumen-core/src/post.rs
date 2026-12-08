//! Final grading: bloom, exposure, warmth, tone mapping, contrast, saturation, vignette, film grain.

use crate::canvas::Canvas;
use crate::color::{from_oklab, linear_to_srgb, srgb_to_linear, to_oklab, Rgb};
use crate::noise::{hash2, smoothstep};
use crate::scene::Post;

fn soft(x: f32) -> f32 {
    let k = 0.82;
    if x <= k {
        x
    } else {
        k + (1.0 - k) * (1.0 - (-(x - k) / (1.0 - k)).exp())
    }
}
fn aces(x: f32) -> f32 {
    let x = x * 0.8;
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
}

pub fn apply(c: &mut Canvas, p: &Post, seed: u32, frame_effects: bool) {
    let (w, h) = (c.w, c.h);
    let s = w.min(h) as f32;
    let bloom = if p.bloom > 0.0 {
        let mut bright = c.clone();
        let thr = p.bloom_threshold;
        for px in bright.px.iter_mut() {
            let a = px[3].max(1e-4);
            let l = (0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2]) / a.max(1.0);
            let k = ((l - thr) / (1.0 - thr).max(0.05)).clamp(0.0, 1.0);
            *px = [px[0] * k, px[1] * k, px[2] * k, 0.0];
        }
        let b1 = bright.blur(p.bloom_radius * s);
        let b2 = bright.blur(p.bloom_radius * s * 4.0);
        Some((b1, b2))
    } else {
        None
    };
    let ex = 2f32.powf(p.exposure);
    let src = c.clone();
    c.fill(|x, y| {
        let mut q = src.get(x, y);
        if let Some((b1, b2)) = &bloom {
            let a = b1.get(x, y);
            let b = b2.get(x, y);
            for k in 0..3 {
                q[k] += (a[k] * 0.6 + b[k] * 0.4) * p.bloom;
            }
        }
        let a = q[3];
        if a <= 1e-5 {
            return [q[0].max(0.0), q[1].max(0.0), q[2].max(0.0), 0.0];
        }
        // straight colour for grading; uncovered additive light keeps alpha
        let mut col = Rgb::new(q[0] / a, q[1] / a, q[2] / a).scale(ex);
        if p.warmth != 0.0 {
            col = Rgb::new(col.r * (1.0 + 0.12 * p.warmth), col.g * (1.0 + 0.03 * p.warmth), col.b * (1.0 - 0.12 * p.warmth));
        }
        col = match p.tonemap.as_str() {
            "aces" => Rgb::new(aces(col.r), aces(col.g), aces(col.b)),
            "none" => Rgb::new(col.r.clamp(0.0, 1.0), col.g.clamp(0.0, 1.0), col.b.clamp(0.0, 1.0)),
            _ => Rgb::new(soft(col.r.max(0.0)), soft(col.g.max(0.0)), soft(col.b.max(0.0))),
        };
        if p.saturation != 1.0 {
            let mut lab = to_oklab(col);
            lab[1] *= p.saturation;
            lab[2] *= p.saturation;
            col = from_oklab(lab);
        }
        let mut v = [linear_to_srgb(col.r.clamp(0.0, 1.0)), linear_to_srgb(col.g.clamp(0.0, 1.0)), linear_to_srgb(col.b.clamp(0.0, 1.0))];
        if p.contrast != 0.0 {
            for k in v.iter_mut() {
                let t = *k;
                let sc = t * t * (3.0 - 2.0 * t);
                *k = (t + (sc - t) * p.contrast * 2.0).clamp(0.0, 1.0);
            }
        }
        if frame_effects {
            if p.vignette > 0.0 {
                let dx = (x as f32 + 0.5) / w as f32 - 0.5;
                let dy = (y as f32 + 0.5) / h as f32 - 0.5;
                let r = (dx * dx + dy * dy).sqrt() * 1.414;
                let k = 1.0 - p.vignette * smoothstep(0.35, 1.15, r);
                for c in v.iter_mut() {
                    *c *= k;
                }
            }
            if p.grain > 0.0 {
                let hh = hash2(x as i32, y as i32, seed ^ 0x6a09);
                let n = ((hh & 0xffff) as f32 / 65535.0 + (hh >> 16) as f32 / 65535.0) - 1.0;
                for c in v.iter_mut() {
                    let wgt = 1.0 - (2.0 * *c - 1.0).powi(2) * 0.6;
                    *c = (*c + n * p.grain * wgt).clamp(0.0, 1.0);
                }
            }
        }
        let a = a.min(1.0);
        [srgb_to_linear(v[0]) * a, srgb_to_linear(v[1]) * a, srgb_to_linear(v[2]) * a, a]
    });
}
