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

/// Game-asset checks: seam continuity for tiling images, transparent padding and silhouette
/// readability for sprites.
#[derive(Serialize, Debug, Default)]
pub struct GameReport {
    pub file: String,
    pub check: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seam_x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seam_y: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding_px: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragments: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silhouette_contrast: Option<f32>,
    pub verdict: String,
    pub issues: Vec<String>,
}

fn val(p: &crate::canvas::Px) -> [f32; 4] {
    let a = p[3];
    let lum = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
    [linear_to_srgb(p[0].clamp(0.0, 1.0)), linear_to_srgb(p[1].clamp(0.0, 1.0)), linear_to_srgb(p[2].clamp(0.0, 1.0)), a + lum * 0.0]
}

fn pdiff(a: &crate::canvas::Px, b: &crate::canvas::Px) -> f32 {
    let (x, y) = (val(a), val(b));
    ((x[0] - y[0]).abs() + (x[1] - y[1]).abs() + (x[2] - y[2]).abs()) / 3.0 + (x[3] - y[3]).abs()
}

/// Ratio of the wrap-around seam difference to the typical neighbour difference (1 = invisible).
pub fn seam_ratio(c: &Canvas, horizontal: bool) -> f32 {
    let (w, h) = (c.w, c.h);
    let (mut edge, mut inner, mut n_in) = (0.0f64, 0.0f64, 0.0f64);
    if horizontal {
        for y in 0..h {
            edge += pdiff(&c.get(w - 1, y), &c.get(0, y)) as f64;
            for x in (0..w - 1).step_by((w / 64).max(1)) {
                inner += pdiff(&c.get(x, y), &c.get(x + 1, y)) as f64;
                n_in += 1.0;
            }
        }
        edge /= h as f64;
    } else {
        for x in 0..w {
            edge += pdiff(&c.get(x, h - 1), &c.get(x, 0)) as f64;
            for y in (0..h - 1).step_by((h / 64).max(1)) {
                inner += pdiff(&c.get(x, y), &c.get(x, y + 1)) as f64;
                n_in += 1.0;
            }
        }
        edge /= w as f64;
    }
    let inner = inner / n_in.max(1.0);
    if edge < 0.004 {
        return 1.0;
    }
    (edge / inner.max(0.002)) as f32
}

/// `tile`: "x" (parallax layer), "xy" (tile), or "" (no seam check). `sprite`: padding + silhouette.
pub fn inspect_game(c: &Canvas, file: &str, tile: &str, sprite: bool) -> GameReport {
    inspect_game_opts(c, file, tile, sprite, true)
}

pub fn inspect_game_opts(c: &Canvas, file: &str, tile: &str, sprite: bool, need_padding: bool) -> GameReport {
    let mut r = GameReport { file: file.into(), check: format!("{}{}", if tile.is_empty() { String::new() } else { format!("tile:{} ", tile) }, if sprite { "sprite" } else { "" }).trim().to_string(), ..Default::default() };
    if tile.contains('x') {
        let s = seam_ratio(c, true);
        r.seam_x = Some(s);
        if s > 3.0 {
            r.issues.push(format!("visible horizontal seam (left/right edges differ {:.1}x more than neighbouring pixels): not tileable", s));
        }
    }
    if tile.contains('y') {
        let s = seam_ratio(c, false);
        r.seam_y = Some(s);
        if s > 3.0 {
            r.issues.push(format!("visible vertical seam (top/bottom edges differ {:.1}x): not tileable", s));
        }
    }
    if sprite {
        let (w, h) = (c.w, c.h);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
        let mut cov = 0.0f64;
        for y in 0..h {
            for x in 0..w {
                let a = c.get(x, y)[3];
                cov += a as f64;
                if a > 0.02 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        let coverage = (cov / (w * h) as f64) as f32;
        r.coverage = Some(coverage);
        if x1 < x0 {
            r.issues.push("sprite is empty (fully transparent)".into());
        } else {
            let pad = x0.min(y0).min(w - 1 - x1).min(h - 1 - y1) as i64;
            r.padding_px = Some(pad);
            if pad < 1 && need_padding {
                r.issues.push("sprite touches the image border: add transparent padding (it will be clipped or bleed in atlases)".into());
            }
            if coverage < 0.03 {
                r.issues.push("sprite covers <3% of its frame: too small / mostly empty frame".into());
            }
            // fragments (connected components of solid pixels) and silhouette contrast
            let solid: Vec<bool> = c.px.iter().map(|p| p[3] > 0.5).collect();
            let mut seen = vec![false; w * h];
            let mut frags = 0usize;
            let mut big = 0usize;
            for i in 0..w * h {
                if solid[i] && !seen[i] {
                    frags += 1;
                    let mut stack = vec![i];
                    seen[i] = true;
                    let mut n = 0;
                    while let Some(j) = stack.pop() {
                        n += 1;
                        let (x, y) = (j % w, j / w);
                        let nb = [(x > 0).then(|| j - 1), (x + 1 < w).then(|| j + 1), (y > 0).then(|| j - w), (y + 1 < h).then(|| j + w)];
                        for k in nb.into_iter().flatten() {
                            if solid[k] && !seen[k] {
                                seen[k] = true;
                                stack.push(k);
                            }
                        }
                    }
                    if n > (w * h) / 2000 {
                        big += 1;
                    }
                }
            }
            r.fragments = Some(big);
            if big > 12 {
                r.issues.push(format!("silhouette breaks into {} separate pieces: hard to read at game scale", big));
            }
            let (mut eb, mut nb_, mut ei, mut ni) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let i = y * w + x;
                    if !solid[i] {
                        continue;
                    }
                    let p = c.px[i];
                    let a = p[3].max(1e-4);
                    let l = linear_to_srgb(((0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]) / a).clamp(0.0, 1.0));
                    let edge = !solid[i - 1] || !solid[i + 1] || !solid[i - w] || !solid[i + w];
                    if edge {
                        eb += l as f64;
                        nb_ += 1.0;
                    } else {
                        ei += l as f64;
                        ni += 1.0;
                    }
                }
            }
            if nb_ > 0.0 && ni > 0.0 {
                let el = (eb / nb_) as f32;
                let il = (ei / ni) as f32;
                // readable if the outline is clearly dark or clearly light against a mid background
                let contrast = (el - 0.5).abs().max((el - il).abs());
                r.silhouette_contrast = Some(contrast);
                if contrast < 0.08 {
                    r.issues.push("weak silhouette: edge tone is mid-grey and close to the fill; add an outline, rim light or darker edge".into());
                }
            }
        }
    }
    r.verdict = if r.issues.is_empty() { "ok".into() } else { "review".into() };
    r
}
