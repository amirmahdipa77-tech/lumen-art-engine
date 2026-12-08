//! Colour math: sRGB <-> linear, OKLab mixing, parsing of colour specs.

use crate::palette::Palette;

/// Linear-light RGB colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgb {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Rgb {
    pub const BLACK: Rgb = Rgb { r: 0.0, g: 0.0, b: 0.0 };
    pub const WHITE: Rgb = Rgb { r: 1.0, g: 1.0, b: 1.0 };
    pub fn new(r: f32, g: f32, b: f32) -> Self {
        Rgb { r, g, b }
    }
    pub fn splat(v: f32) -> Self {
        Rgb { r: v, g: v, b: v }
    }
    pub fn scale(self, k: f32) -> Self {
        Rgb::new(self.r * k, self.g * k, self.b * k)
    }
    pub fn add(self, o: Rgb) -> Self {
        Rgb::new(self.r + o.r, self.g + o.g, self.b + o.b)
    }
    pub fn mul(self, o: Rgb) -> Self {
        Rgb::new(self.r * o.r, self.g * o.g, self.b * o.b)
    }
    pub fn lerp(self, o: Rgb, t: f32) -> Self {
        Rgb::new(
            self.r + (o.r - self.r) * t,
            self.g + (o.g - self.g) * t,
            self.b + (o.b - self.b) * t,
        )
    }
    pub fn luma(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }
    /// Perceptual mix through OKLab (no muddy midpoints).
    pub fn mix(self, o: Rgb, t: f32) -> Self {
        let a = to_oklab(self);
        let b = to_oklab(o);
        let t = t.clamp(0.0, 1.0);
        from_oklab([
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ])
    }
    pub fn from_hex(s: &str) -> Option<Rgb> {
        let h = s.trim().trim_start_matches('#');
        let v = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        let (r, g, b) = match h.len() {
            6 | 8 => (v(0)?, v(2)?, v(4)?),
            3 => {
                let c = |i: usize| u8::from_str_radix(&h[i..i + 1].repeat(2), 16).ok();
                (c(0)?, c(1)?, c(2)?)
            }
            _ => return None,
        };
        Some(Rgb::new(
            srgb_to_linear(r as f32 / 255.0),
            srgb_to_linear(g as f32 / 255.0),
            srgb_to_linear(b as f32 / 255.0),
        ))
    }
    pub fn to_hex(self) -> String {
        let c = |v: f32| (linear_to_srgb(v.clamp(0.0, 1.0)) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", c(self.r), c(self.g), c(self.b))
    }
    pub fn saturate(self, k: f32) -> Rgb {
        let l = self.luma();
        Rgb::new(l + (self.r - l) * k, l + (self.g - l) * k, l + (self.b - l) * k)
    }
}

#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

pub fn to_oklab(c: Rgb) -> [f32; 3] {
    let l = 0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b;
    let m = 0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b;
    let s = 0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b;
    let (l, m, s) = (l.max(0.0).cbrt(), m.max(0.0).cbrt(), s.max(0.0).cbrt());
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}
pub fn from_oklab(c: [f32; 3]) -> Rgb {
    let l = c[0] + 0.3963377774 * c[1] + 0.2158037573 * c[2];
    let m = c[0] - 0.1055613458 * c[1] - 0.0638541728 * c[2];
    let s = c[0] - 0.0894841775 * c[1] - 1.2914855480 * c[2];
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    Rgb::new(
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    )
}

/// Resolve a colour spec string:
/// `#rrggbb`, `@role`, `mix(A, B, t)`, `shade(A, k)` (k<1 darker, >1 brighter).
pub fn resolve(spec: &str, pal: &Palette) -> Result<Rgb, String> {
    let s = spec.trim();
    if let Some(role) = s.strip_prefix('@') {
        return pal
            .get(role)
            .ok_or_else(|| format!("unknown palette role '@{}' (valid: {})", role, crate::palette::ROLES.join(", ")));
    }
    if s.starts_with('#') {
        return Rgb::from_hex(s).ok_or_else(|| format!("bad hex colour '{}'", s));
    }
    let func = |name: &str| -> Option<Vec<String>> {
        let inner = s.strip_prefix(name)?.trim().strip_prefix('(')?.strip_suffix(')')?;
        Some(split_args(inner))
    };
    if let Some(a) = func("mix") {
        if a.len() != 3 {
            return Err(format!("mix() needs 3 args: '{}'", s));
        }
        let t: f32 = a[2].trim().parse().map_err(|_| format!("bad mix amount in '{}'", s))?;
        return Ok(resolve(&a[0], pal)?.mix(resolve(&a[1], pal)?, t));
    }
    if let Some(a) = func("shade") {
        if a.len() != 2 {
            return Err(format!("shade() needs 2 args: '{}'", s));
        }
        let k: f32 = a[1].trim().parse().map_err(|_| format!("bad shade amount in '{}'", s))?;
        return Ok(resolve(&a[0], pal)?.scale(k));
    }
    Err(format!(
        "can't read colour '{}': use '#rrggbb', '@role', 'mix(@a,@b,0.5)' or 'shade(@a,0.8)'",
        s
    ))
}

fn split_args(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut depth = 0;
    let mut cur = String::new();
    for ch in s.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch)
            }
            ')' => {
                depth -= 1;
                cur.push(ch)
            }
            ',' if depth == 0 => {
                out.push(cur.trim().to_string());
                cur.clear()
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// Gradient made of (position, colour) stops, interpolated in OKLab with smoothstep easing.
#[derive(Clone, Debug)]
pub struct Gradient {
    pub stops: Vec<(f32, [f32; 3])>,
}
impl Gradient {
    pub fn new(stops: Vec<(f32, Rgb)>) -> Self {
        let mut s: Vec<(f32, [f32; 3])> = stops.into_iter().map(|(t, c)| (t, to_oklab(c))).collect();
        s.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        Gradient { stops: s }
    }
    pub fn sample(&self, t: f32) -> Rgb {
        let s = &self.stops;
        if s.is_empty() {
            return Rgb::BLACK;
        }
        if t <= s[0].0 {
            return from_oklab(s[0].1);
        }
        for w in s.windows(2) {
            if t <= w[1].0 {
                let span = (w[1].0 - w[0].0).max(1e-6);
                let mut u = ((t - w[0].0) / span).clamp(0.0, 1.0);
                u = u * u * (3.0 - 2.0 * u) * 0.5 + u * 0.5; // gentle ease, no flat bands
                let a = w[0].1;
                let b = w[1].1;
                return from_oklab([
                    a[0] + (b[0] - a[0]) * u,
                    a[1] + (b[1] - a[1]) * u,
                    a[2] + (b[2] - a[2]) * u,
                ]);
            }
        }
        from_oklab(s[s.len() - 1].1)
    }
}
