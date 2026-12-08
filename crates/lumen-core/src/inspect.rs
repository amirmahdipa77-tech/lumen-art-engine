//! `lumen inspect`: objective image-quality checks an AI can run before sending a result.

use crate::canvas::Canvas;
use crate::color::linear_to_srgb;
use serde::Serialize;

#[derive(Serialize, Debug)]
pub struct Stats {
    pub width: usize,
    pub height: usize,
    pub mean_luma: f32,
    pub contrast: f32,
    pub dark_fraction: f32,
    pub clipped_fraction: f32,
    pub colorfulness: f32,
    pub edge_density: f32,
    pub transparent_fraction: f32,
    pub verdict: String,
    pub issues: Vec<String>,
}

pub fn inspect(c: &Canvas) -> Stats {
    let n = (c.w * c.h) as f32;
    let mut lum = vec![0.0f32; c.w * c.h];
    let (mut sum, mut sum2, mut dark, mut clip, mut transp) = (0.0f64, 0.0f64, 0.0, 0.0, 0.0);
    let (mut rg_s, mut yb_s, mut rg2, mut yb2) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for (i, p) in c.px.iter().enumerate() {
        let a = p[3].max(1e-5);
        if p[3] < 0.05 {
            transp += 1.0;
        }
        let s = [linear_to_srgb((p[0] / a).clamp(0.0, 1.0)), linear_to_srgb((p[1] / a).clamp(0.0, 1.0)), linear_to_srgb((p[2] / a).clamp(0.0, 1.0))];
        let l = 0.299 * s[0] + 0.587 * s[1] + 0.114 * s[2];
        lum[i] = l;
        sum += l as f64;
        sum2 += (l * l) as f64;
        if l < 0.04 {
            dark += 1.0;
        }
        if s[0].max(s[1]).max(s[2]) > 0.995 {
            clip += 1.0;
        }
        let rg = (s[0] - s[1]) as f64;
        let yb = (0.5 * (s[0] + s[1]) - s[2]) as f64;
        rg_s += rg;
        yb_s += yb;
        rg2 += rg * rg;
        yb2 += yb * yb;
    }
    let nn = n as f64;
    let mean = sum / nn;
    let std = (sum2 / nn - mean * mean).max(0.0).sqrt();
    let rg_m = rg_s / nn;
    let yb_m = yb_s / nn;
    let colorful = ((rg2 / nn - rg_m * rg_m).max(0.0) + (yb2 / nn - yb_m * yb_m).max(0.0)).sqrt() + 0.3 * (rg_m * rg_m + yb_m * yb_m).sqrt();
    let mut edges = 0.0;
    for y in 1..c.h - 1 {
        for x in 1..c.w - 1 {
            let i = y * c.w + x;
            let gx = lum[i + 1] - lum[i - 1];
            let gy = lum[i + c.w] - lum[i - c.w];
            if (gx * gx + gy * gy).sqrt() > 0.12 {
                edges += 1.0;
            }
        }
    }
    let edge_density = edges / n;
    let mut issues = vec![];
    let tf = transp / n;
    if tf < 0.95 {
        if std < 0.035 {
            issues.push("almost no contrast: the image will look empty or flat".to_string());
        }
        if mean < 0.06 {
            issues.push("very dark overall: raise exposure or use a lighter palette".to_string());
        }
        if mean > 0.93 {
            issues.push("very bright / washed out".to_string());
        }
        if clip / n > 0.08 {
            issues.push(format!("{:.0}% of pixels are clipped white: lower exposure/glow", clip / n * 100.0));
        }
        if edge_density > 0.12 {
            issues.push(format!("busy image (edge density {:.2}): simplify, fewer elements or softer detail", edge_density));
        }
        if dark / n > 0.7 {
            issues.push("over 70% near-black: probably missing a sky/background or light".to_string());
        }
    } else {
        issues.push("image is almost fully transparent".to_string());
    }
    Stats {
        width: c.w,
        height: c.h,
        mean_luma: mean as f32,
        contrast: std as f32,
        dark_fraction: dark / n,
        clipped_fraction: clip / n,
        colorfulness: colorful as f32,
        edge_density,
        transparent_fraction: tf,
        verdict: if issues.is_empty() { "ok".into() } else { "review".into() },
        issues,
    }
}
