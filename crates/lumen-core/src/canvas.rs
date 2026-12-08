//! Float RGBA canvas (linear light, premultiplied alpha), compositing, blur, PNG I/O with dithering.

use crate::color::{linear_to_srgb, srgb_to_linear, Rgb};
use crate::noise::hash2;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

pub type Px = [f32; 4];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    #[default]
    Normal,
    Add,
    Screen,
    Multiply,
    Overlay,
    SoftLight,
}

#[derive(Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Px>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Canvas { w, h, px: vec![[0.0; 4]; w * h] }
    }
    #[inline]
    pub fn get(&self, x: usize, y: usize) -> Px {
        self.px[y * self.w + x]
    }
    /// Bilinear sample with clamped edges, coordinates in pixel space (centre of pixel = i+0.5).
    pub fn sample(&self, x: f32, y: f32) -> Px {
        let fx = (x - 0.5).clamp(0.0, (self.w - 1) as f32);
        let fy = (y - 0.5).clamp(0.0, (self.h - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let a = self.get(x0, y0);
        let b = self.get(x1, y0);
        let c = self.get(x0, y1);
        let d = self.get(x1, y1);
        let mut o = [0.0; 4];
        for i in 0..4 {
            let ab = a[i] + (b[i] - a[i]) * tx;
            let cd = c[i] + (d[i] - c[i]) * tx;
            o[i] = ab + (cd - ab) * ty;
        }
        o
    }
    /// Fill every pixel from a function of (x, y) in pixel coordinates (parallel over rows).
    pub fn fill<F: Fn(usize, usize) -> Px + Sync>(&mut self, f: F) {
        let w = self.w;
        self.px.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, p) in row.iter_mut().enumerate() {
                *p = f(x, y);
            }
        });
    }
    pub fn fill_rows<F: Fn(usize, &mut [Px]) + Sync>(&mut self, f: F) {
        let w = self.w;
        self.px.par_chunks_mut(w).enumerate().for_each(|(y, row)| f(y, row));
    }

    pub fn composite(&mut self, src: &Canvas, blend: Blend, opacity: f32) {
        let op = opacity.clamp(0.0, 1.0);
        self.px.par_iter_mut().zip(src.px.par_iter()).for_each(|(d, s)| {
            *d = blend_px(*d, *s, blend, op);
        });
    }

    pub fn crop(&self, f: [f32; 4]) -> Canvas {
        let x0 = ((f[0] * self.w as f32).round() as usize).min(self.w - 1);
        let y0 = ((f[1] * self.h as f32).round() as usize).min(self.h - 1);
        let w = ((f[2] * self.w as f32).round() as usize).clamp(1, self.w - x0);
        let h = ((f[3] * self.h as f32).round() as usize).clamp(1, self.h - y0);
        let mut c = Canvas::new(w, h);
        for y in 0..h {
            for x in 0..w {
                c.px[y * w + x] = self.px[(y + y0) * self.w + x + x0];
            }
        }
        c
    }
    pub fn blur(&self, radius: f32) -> Canvas {
        if radius < 0.5 {
            return self.clone();
        }
        // three box passes approximate a gaussian with sigma ~ radius
        let r = ((radius * radius * 4.0 / 3.0 + 1.0).sqrt() * 0.5).max(1.0) as usize;
        let mut c = self.clone();
        for _ in 0..3 {
            c = c.box_h(r).transpose().box_h(r).transpose();
        }
        c
    }

    fn box_h(&self, r: usize) -> Canvas {
        let w = self.w;
        let mut out = Canvas::new(self.w, self.h);
        out.px.par_chunks_mut(w).zip(self.px.par_chunks(w)).for_each(|(o, row)| {
            let n = (2 * r + 1) as f32;
            let mut acc = [0.0f32; 4];
            let at = |i: isize| row[i.clamp(0, w as isize - 1) as usize];
            for i in -(r as isize)..=(r as isize) {
                let p = at(i);
                for k in 0..4 {
                    acc[k] += p[k];
                }
            }
            for x in 0..w {
                for k in 0..4 {
                    o[x][k] = acc[k] / n;
                }
                let add = at(x as isize + r as isize + 1);
                let sub = at(x as isize - r as isize);
                for k in 0..4 {
                    acc[k] += add[k] - sub[k];
                }
            }
        });
        out
    }

    fn transpose(&self) -> Canvas {
        let mut out = Canvas::new(self.h, self.w);
        let (w, h) = (self.w, self.h);
        out.px.par_chunks_mut(h).enumerate().for_each(|(x, col)| {
            for y in 0..h {
                col[y] = self.px[y * w + x];
            }
        });
        out
    }

    /// Convert to 8-bit sRGBA with triangular dither (kills banding in smooth gradients).
    pub fn to_rgba8(&self, dither: bool, seed: u32) -> Vec<u8> {
        let w = self.w;
        let mut out = vec![0u8; self.w * self.h * 4];
        out.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let p = self.px[y * w + x];
                let a = p[3].clamp(0.0, 1.0);
                for k in 0..3 {
                    let c = if a > 1e-5 { p[k] / a.max(1e-5) } else { p[k] };
                    let s = linear_to_srgb(c.clamp(0.0, 1.0)) * 255.0;
                    let d = if dither {
                        let h = hash2(x as i32, y as i32, seed.wrapping_add(k as u32 * 77));
                        let r1 = (h & 0xffff) as f32 / 65535.0;
                        let r2 = (h >> 16) as f32 / 65535.0;
                        r1 + r2 - 1.0
                    } else {
                        0.0
                    };
                    row[x * 4 + k] = (s + d).round().clamp(0.0, 255.0) as u8;
                }
                row[x * 4 + 3] = (a * 255.0).round() as u8;
            }
        });
        out
    }

    pub fn save_png(&self, path: &str, transparent: bool, seed: u32) -> Result<(), String> {
        let mut c = self.clone();
        if !transparent {
            for p in c.px.iter_mut() {
                p[3] = 1.0;
            }
        }
        let data = c.to_rgba8(true, seed);
        write_png(path, self.w as u32, self.h as u32, &data, transparent)
    }

    pub fn load_png(path: &str) -> Result<Canvas, String> {
        let f = std::fs::File::open(path).map_err(|e| format!("{}: {}", path, e))?;
        let mut dec = png::Decoder::new(std::io::BufReader::new(f));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let ch = info.color_type.samples();
        let (w, h) = (info.width as usize, info.height as usize);
        let mut c = Canvas::new(w, h);
        for i in 0..w * h {
            let s = &buf[i * ch..i * ch + ch];
            let (r, g, b, a) = match ch {
                1 => (s[0], s[0], s[0], 255),
                2 => (s[0], s[0], s[0], s[1]),
                3 => (s[0], s[1], s[2], 255),
                _ => (s[0], s[1], s[2], s[3]),
            };
            let a = a as f32 / 255.0;
            let l = |v: u8| srgb_to_linear(v as f32 / 255.0) * a;
            c.px[i] = [l(r), l(g), l(b), a];
        }
        Ok(c)
    }
}

pub fn write_png(path: &str, w: u32, h: u32, rgba: &[u8], alpha: bool) -> Result<(), String> {
    if let Some(dir) = std::path::Path::new(path).parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    let f = std::fs::File::create(path).map_err(|e| format!("{}: {}", path, e))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    let data: Vec<u8>;
    if alpha {
        enc.set_color(png::ColorType::Rgba);
        data = rgba.to_vec();
    } else {
        enc.set_color(png::ColorType::Rgb);
        data = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    }
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Best);
    enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut wr = enc.write_header().map_err(|e| e.to_string())?;
    wr.write_image_data(&data).map_err(|e| e.to_string())
}

#[inline]
pub fn px_from(c: Rgb, a: f32) -> Px {
    [c.r * a, c.g * a, c.b * a, a]
}
/// Additive light (premultiplied colour with zero alpha adds under normal blending).
#[inline]
pub fn px_add(c: Rgb, k: f32) -> Px {
    [c.r * k, c.g * k, c.b * k, 0.0]
}
/// Normal "over" for premultiplied pixels.
#[inline]
pub fn over(d: Px, s: Px) -> Px {
    let ia = 1.0 - s[3];
    [s[0] + d[0] * ia, s[1] + d[1] * ia, s[2] + d[2] * ia, s[3] + d[3] * ia]
}

#[inline]
pub fn blend_px(d: Px, s: Px, mode: Blend, op: f32) -> Px {
    let s = [s[0] * op, s[1] * op, s[2] * op, s[3] * op];
    match mode {
        Blend::Normal => over(d, s),
        Blend::Add => [d[0] + s[0], d[1] + s[1], d[2] + s[2], (d[3] + s[3]).min(1.0)],
        _ => {
            let sa = s[3];
            if sa <= 1e-6 {
                return [d[0] + s[0], d[1] + s[1], d[2] + s[2], d[3]];
            }
            let da = d[3];
            let mut o = [0.0; 4];
            for k in 0..3 {
                let cs = s[k] / sa;
                let cb = if da > 1e-6 { d[k] / da } else { 0.0 };
                let b = match mode {
                    Blend::Screen => cb + cs - cb * cs,
                    Blend::Multiply => cb * cs,
                    Blend::Overlay => {
                        if cb <= 0.5 {
                            2.0 * cb * cs
                        } else {
                            1.0 - 2.0 * (1.0 - cb) * (1.0 - cs)
                        }
                    }
                    Blend::SoftLight => {
                        if cs <= 0.5 {
                            cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb)
                        } else {
                            let dd = if cb <= 0.25 { ((16.0 * cb - 12.0) * cb + 4.0) * cb } else { cb.sqrt() };
                            cb + (2.0 * cs - 1.0) * (dd - cb)
                        }
                    }
                    _ => cs,
                };
                o[k] = (1.0 - da) * s[k] + (1.0 - sa) * d[k] + sa * da * b;
            }
            o[3] = sa + da * (1.0 - sa);
            o
        }
    }
}
