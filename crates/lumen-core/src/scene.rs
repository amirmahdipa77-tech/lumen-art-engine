//! Declarative scene format (JSON). See `lumen schema` and SKILL.md for the authoring guide.

use crate::canvas::Blend;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type Stops = Vec<(f32, String)>;

fn one() -> f32 {
    1.0
}
fn v1() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scene {
    #[serde(default = "v1")]
    pub lumen: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// "desktop" | "phone" | "4k" | [w,h] | "1920x1080"
    #[serde(default)]
    pub size: Option<Value>,
    #[serde(default)]
    pub seed: u32,
    /// palette name or {"colors":{role:"#hex"}}
    #[serde(default)]
    pub palette: Value,
    /// palettes that are known to look good with this scene
    #[serde(default)]
    pub palettes: Vec<String>,
    #[serde(default)]
    pub transparent: bool,
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub post: Post,
    #[serde(default)]
    pub outputs: Vec<Output>,
    /// the one light shared by all game layers (sun / moon)
    #[serde(default)]
    pub light: Option<crate::game::Light>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Output {
    pub name: String,
    pub layers: Vec<String>,
    #[serde(default)]
    pub transparent: bool,
    /// optional crop [x, y, w, h] as fractions of the frame
    #[serde(default)]
    pub crop: Option<[f32; 4]>,
    /// parallax scroll factor recorded in the metadata (0 = static sky, 1 = moves with the camera)
    #[serde(default)]
    pub parallax: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer {
    #[serde(flatten)]
    pub kind: LayerKind,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LayerKind {
    Fill(Fill),
    Sky(Sky),
    Glow(Glow),
    Sun(Sun),
    Stars(Stars),
    Ridge(Ridge),
    Water(Water),
    Clouds(Clouds),
    Aurora(Aurora),
    Fog(Fog),
    Grid(Grid),
    Planet(Planet),
    Nebula(Nebula),
    Forest(Forest),
    Shapes(Shapes),
    Tileset(Tileset),
    Scenery(crate::game::env::Scenery),
    LightShafts(crate::game::env::Shafts),
    TerrainTiles(crate::game::terrain::TerrainTiles),
    TopdownTiles(crate::game::topdown::TopdownTiles),
    Icons(crate::game::icons::Icons),
    UiKit(crate::game::ui::UiKit),
    Render3d(Box<crate::tracer::Scene3d>),
}

impl LayerKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            LayerKind::Fill(_) => "fill",
            LayerKind::Sky(_) => "sky",
            LayerKind::Glow(_) => "glow",
            LayerKind::Sun(_) => "sun",
            LayerKind::Stars(_) => "stars",
            LayerKind::Ridge(_) => "ridge",
            LayerKind::Water(_) => "water",
            LayerKind::Clouds(_) => "clouds",
            LayerKind::Aurora(_) => "aurora",
            LayerKind::Fog(_) => "fog",
            LayerKind::Grid(_) => "grid",
            LayerKind::Planet(_) => "planet",
            LayerKind::Nebula(_) => "nebula",
            LayerKind::Forest(_) => "forest",
            LayerKind::Shapes(_) => "shapes",
            LayerKind::Tileset(_) => "tileset",
            LayerKind::Scenery(_) => "scenery",
            LayerKind::LightShafts(_) => "light_shafts",
            LayerKind::TerrainTiles(_) => "terrain_tiles",
            LayerKind::TopdownTiles(_) => "topdown_tiles",
            LayerKind::Icons(_) => "icons",
            LayerKind::UiKit(_) => "ui_kit",
            LayerKind::Render3d(_) => "render3d",
        }
    }
}

macro_rules! dflt {
    ($t:ident { $($f:ident : $v:expr),* $(,)? }) => {
        impl Default for $t { fn default() -> Self { $t { $($f: $v),* } } }
    };
}
fn s(x: &str) -> String {
    x.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Fill {
    pub color: String,
}
dflt!(Fill { color: s("@sky_top") });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sky {
    pub stops: Stops,
    /// vertical range [top, bottom] (0..1) the gradient spans
    pub span: [f32; 2],
}
dflt!(Sky { stops: vec![(0.0, s("@sky_top")), (0.6, s("@sky_mid")), (1.0, s("@horizon"))], span: [0.0, 1.0] });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Glow {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub color: String,
    pub strength: f32,
    /// vertical squash (<1 = wide horizontal glow)
    pub squash: f32,
}
dflt!(Glow { x: 0.5, y: 0.6, radius: 0.5, color: s("@glow"), strength: 0.5, squash: 1.0 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sun {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub color: String,
    pub color_bottom: Option<String>,
    pub glow: f32,
    pub glow_strength: f32,
    pub glow_color: String,
    pub bands: u32,
    pub band_start: f32,
    /// "disc" | "moon"
    pub style: String,
}
dflt!(Sun { x: 0.5, y: 0.55, radius: 0.08, color: s("@sun"), color_bottom: None, glow: 4.0, glow_strength: 0.5, glow_color: s("@glow"), bands: 0, band_start: 0.45, style: s("disc") });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Stars {
    pub count: u32,
    pub y0: f32,
    pub y1: f32,
    pub size: f32,
    pub color: String,
    pub twinkle: f32,
    pub fade: f32,
    pub seed: u32,
}
dflt!(Stars { count: 500, y0: 0.0, y1: 0.7, size: 1.0, color: s("@highlight"), twinkle: 0.03, fade: 0.6, seed: 0 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Snow {
    pub line: f32,
    pub color: String,
    pub amount: f32,
}
dflt!(Snow { line: 0.6, color: s("@highlight"), amount: 1.0 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Peak {
    pub x: f32,
    pub height: f32,
    pub width: f32,
}
dflt!(Peak { x: 0.5, height: 0.5, width: 0.25 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Ridge {
    /// base line (valleys) as fraction of height from top
    pub y: f32,
    /// peak height as fraction of image height
    pub amplitude: f32,
    /// horizontal feature size (in image heights)
    pub scale: f32,
    pub octaves: u32,
    pub roughness: f32,
    /// smooth | hills | jagged | lowpoly | dunes
    pub style: String,
    pub color: String,
    pub color_bottom: Option<String>,
    pub gradient_depth: f32,
    pub haze: f32,
    pub haze_color: String,
    pub mist: f32,
    pub mist_depth: f32,
    pub mist_color: String,
    pub light: f32,
    pub light_x: f32,
    pub shade_color: Option<String>,
    pub snow: Option<Snow>,
    pub rim: f32,
    pub rim_color: String,
    pub shadow: f32,
    pub shadow_size: f32,
    pub peak: Option<Peak>,
    pub tile: bool,
    pub facet: f32,
    pub seed: u32,
}
dflt!(Ridge {
    y: 0.7, amplitude: 0.2, scale: 0.6, octaves: 5, roughness: 0.5, style: s("smooth"), color: s("@mid"),
    color_bottom: None, gradient_depth: 0.35, haze: 0.0, haze_color: s("@horizon"), mist: 0.0, mist_depth: 0.25,
    mist_color: s("@horizon"), light: 0.35, light_x: 0.5, shade_color: None, snow: None, rim: 0.0, rim_color: s("@glow"), shadow: 0.0,
    shadow_size: 0.03, peak: None, tile: false, facet: 0.05, seed: 0
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Water {
    pub y: f32,
    pub color: String,
    pub color_far: String,
    pub reflect: f32,
    pub ripple: f32,
    pub scale: f32,
    pub streaks: f32,
    pub sun_x: Option<f32>,
    pub glitter: f32,
    pub glitter_width: f32,
    pub glitter_color: String,
    pub darken: f32,
    pub waves: f32,
    pub seed: u32,
}
dflt!(Water {
    y: 0.7, color: s("@water"), color_far: s("@horizon"), reflect: 0.65, ripple: 1.0, scale: 1.0, streaks: 0.3,
    sun_x: None, glitter: 0.6, glitter_width: 1.0, glitter_color: s("@sun"), darken: 0.25, waves: 0.0, seed: 0
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Clouds {
    pub y0: f32,
    pub y1: f32,
    pub coverage: f32,
    pub softness: f32,
    pub scale: f32,
    pub stretch: f32,
    pub color: String,
    pub shade: String,
    pub light_x: f32,
    pub light_y: f32,
    pub density: f32,
    pub edge_glow: f32,
    pub glow_color: String,
    pub seed: u32,
}
dflt!(Clouds {
    y0: 0.1, y1: 0.45, coverage: 0.45, softness: 0.12, scale: 0.6, stretch: 3.0, color: s("@highlight"),
    shade: s("@sky_mid"), light_x: 0.5, light_y: 0.6, density: 0.9, edge_glow: 0.3, glow_color: s("@glow"), seed: 0
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Aurora {
    pub y: f32,
    pub height: f32,
    pub color: String,
    pub color_top: String,
    pub intensity: f32,
    pub ribbons: u32,
    pub sway: f32,
    pub rays: f32,
    pub seed: u32,
}
dflt!(Aurora { y: 0.42, height: 0.3, color: s("@accent"), color_top: s("@accent2"), intensity: 1.0, ribbons: 2, sway: 0.08, rays: 0.6, seed: 0 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Fog {
    pub y: f32,
    pub height: f32,
    pub color: String,
    pub density: f32,
    pub wisps: f32,
    pub from_bottom: bool,
    pub seed: u32,
}
dflt!(Fog { y: 0.7, height: 0.08, color: s("@horizon"), density: 0.5, wisps: 0.4, from_bottom: false, seed: 0 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub y: f32,
    pub color: String,
    pub floor: String,
    pub floor_far: String,
    pub spacing: f32,
    pub width: f32,
    pub glow: f32,
}
dflt!(Grid { y: 0.62, color: s("@accent2"), floor: s("@ink"), floor_far: s("@sky_mid"), spacing: 1.0, width: 1.2, glow: 0.6 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rings {
    pub inner: f32,
    pub outer: f32,
    pub tilt: f32,
    pub angle: f32,
    pub color: String,
    pub color2: String,
    pub opacity: f32,
}
dflt!(Rings { inner: 1.35, outer: 2.2, tilt: 14.0, angle: -12.0, color: s("@highlight"), color2: s("@accent"), opacity: 0.85 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Planet {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub colors: Vec<String>,
    pub light: [f32; 3],
    pub atmosphere: String,
    pub atmosphere_strength: f32,
    pub bands: f32,
    pub turbulence: f32,
    pub night: String,
    pub rings: Option<Rings>,
    pub seed: u32,
}
dflt!(Planet {
    x: 0.62, y: 0.45, radius: 0.22, colors: vec![s("@mid"), s("@accent"), s("@highlight")], light: [-0.6, -0.35, 0.7],
    atmosphere: s("@accent2"), atmosphere_strength: 0.6, bands: 7.0, turbulence: 0.35, night: s("@shadow"), rings: None, seed: 0
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Nebula {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub width: f32,
    pub length: f32,
    pub colors: Vec<String>,
    pub intensity: f32,
    pub scale: f32,
    pub dust: f32,
    pub seed: u32,
}
dflt!(Nebula {
    x: 0.4, y: 0.5, angle: -25.0, width: 0.25, length: 0.9, colors: vec![s("@glow"), s("@accent"), s("@accent2")],
    intensity: 0.7, scale: 1.4, dust: 0.5, seed: 0
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Forest {
    pub y: f32,
    pub height: f32,
    pub density: f32,
    pub color: String,
    pub undulation: f32,
    pub jitter: f32,
    /// pine | round
    pub style: String,
    pub tile: bool,
    pub seed: u32,
}
dflt!(Forest { y: 0.85, height: 0.12, density: 18.0, color: s("@near"), undulation: 0.03, jitter: 0.6, style: s("pine"), tile: false, seed: 0 });

// ---------- generic vector shapes ----------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Shapes {
    pub viewbox: [f32; 2],
    /// contain | cover | stretch
    pub fit: String,
    pub items: Vec<Shape>,
    pub shadow: Option<DropShadow>,
    pub glow: f32,
    pub glow_radius: f32,
}
dflt!(Shapes { viewbox: [1000.0, 1000.0], fit: s("contain"), items: vec![], shadow: None, glow: 0.0, glow_radius: 20.0 });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DropShadow {
    pub dx: f32,
    pub dy: f32,
    pub blur: f32,
    pub color: String,
    pub opacity: f32,
}
dflt!(DropShadow { dx: 0.0, dy: 8.0, blur: 12.0, color: s("@ink"), opacity: 0.35 });

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shape {
    #[serde(flatten)]
    pub geom: Geom,
    #[serde(default)]
    pub fill: Option<Paint>,
    #[serde(default)]
    pub stroke: Option<Stroke>,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default)]
    pub blend: Blend,
    /// soften this shape (blur radius in viewbox units)
    #[serde(default)]
    pub blur: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Geom {
    Circle { cx: f32, cy: f32, r: f32 },
    Ellipse { cx: f32, cy: f32, rx: f32, ry: f32, #[serde(default)] rotate: f32 },
    Rect { x: f32, y: f32, w: f32, h: f32, #[serde(default)] radius: f32, #[serde(default)] rotate: f32 },
    Polygon { points: Vec<[f32; 2]> },
    Path { d: String },
    Line { points: Vec<[f32; 2]> },
    Ring { cx: f32, cy: f32, r: f32, width: f32 },
    Arc { cx: f32, cy: f32, r: f32, start: f32, end: f32 },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Paint {
    Color(String),
    Linear { linear: LinearG },
    Radial { radial: RadialG },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LinearG {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub stops: Stops,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RadialG {
    pub center: [f32; 2],
    pub radius: f32,
    pub stops: Stops,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stroke {
    pub color: Paint,
    pub width: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tileset {
    pub tile: u32,
    pub columns: u32,
    pub kinds: Vec<String>,
    pub seed: u32,
}
dflt!(Tileset { tile: 128, columns: 4, kinds: vec![s("grass"), s("stone"), s("water"), s("sand")], seed: 0 });

// ---------- post ----------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Post {
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub warmth: f32,
    pub vignette: f32,
    pub grain: f32,
    pub bloom: f32,
    pub bloom_threshold: f32,
    pub bloom_radius: f32,
    /// soft | aces | none
    pub tonemap: String,
}
dflt!(Post {
    exposure: 0.0, contrast: 0.0, saturation: 1.0, warmth: 0.0, vignette: 0.2, grain: 0.012, bloom: 0.0,
    bloom_threshold: 0.75, bloom_radius: 0.02, tonemap: s("soft")
});

/// Named output sizes.
pub fn parse_size(v: &Value) -> Result<(usize, usize), String> {
    match v {
        Value::Array(a) if a.len() == 2 => {
            let w = a[0].as_u64().ok_or("size width must be an integer")? as usize;
            let h = a[1].as_u64().ok_or("size height must be an integer")? as usize;
            Ok((w, h))
        }
        Value::String(s) => size_name(s),
        _ => Err("size must be a name (phone, desktop, 4k...) or [w,h]".into()),
    }
}

pub const SIZE_NAMES: &[(&str, usize, usize)] = &[
    ("phone", 1179, 2556),
    ("phone-hd", 1290, 2796),
    ("android", 1440, 3120),
    ("tablet", 2048, 2732),
    ("fhd", 1920, 1080),
    ("desktop", 2560, 1440),
    ("4k", 3840, 2160),
    ("ultrawide", 3440, 1440),
    ("square", 2048, 2048),
    ("preview", 960, 540),
    ("preview-phone", 590, 1278),
];

pub fn size_name(s: &str) -> Result<(usize, usize), String> {
    let s = s.trim().to_lowercase();
    for (n, w, h) in SIZE_NAMES {
        if *n == s {
            return Ok((*w, *h));
        }
    }
    if let Some((a, b)) = s.split_once('x') {
        let w = a.trim().parse::<usize>().map_err(|_| format!("bad size '{}'", s))?;
        let h = b.trim().parse::<usize>().map_err(|_| format!("bad size '{}'", s))?;
        return Ok((w, h));
    }
    Err(format!(
        "unknown size '{}'. Use WxH or one of: {}",
        s,
        SIZE_NAMES.iter().map(|x| x.0).collect::<Vec<_>>().join(", ")
    ))
}
