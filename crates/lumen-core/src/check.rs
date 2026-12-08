//! `lumen check`: validate a scene before rendering, with messages a small model can act on.

use crate::scene::*;
use serde_json::Value;

#[derive(Default, Debug)]
pub struct Report {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

const COMMON: &[&str] = &["type", "opacity", "blend", "id", "enabled"];
const TOP: &[&str] = &["lumen", "name", "description", "tags", "size", "seed", "palette", "palettes", "transparent", "layers", "post", "outputs", "light", "$schema", "_comment"];

fn default_keys(t: &str) -> Option<Vec<String>> {
    let v = match t {
        "fill" => serde_json::to_value(Fill::default()),
        "sky" => serde_json::to_value(Sky::default()),
        "glow" => serde_json::to_value(Glow::default()),
        "sun" => serde_json::to_value(Sun::default()),
        "stars" => serde_json::to_value(Stars::default()),
        "ridge" => serde_json::to_value(Ridge::default()),
        "water" => serde_json::to_value(Water::default()),
        "clouds" => serde_json::to_value(Clouds::default()),
        "aurora" => serde_json::to_value(Aurora::default()),
        "fog" => serde_json::to_value(Fog::default()),
        "grid" => serde_json::to_value(Grid::default()),
        "planet" => serde_json::to_value(Planet::default()),
        "nebula" => serde_json::to_value(Nebula::default()),
        "forest" => serde_json::to_value(Forest::default()),
        "shapes" => serde_json::to_value(Shapes::default()),
        "tileset" => serde_json::to_value(Tileset::default()),
        "scenery" => serde_json::to_value(crate::game::env::Scenery::default()),
        "light_shafts" => serde_json::to_value(crate::game::env::Shafts::default()),
        "terrain_tiles" => serde_json::to_value(crate::game::terrain::TerrainTiles::default()),
        "topdown_tiles" => serde_json::to_value(crate::game::topdown::TopdownTiles::default()),
        "icons" => serde_json::to_value(crate::game::icons::Icons::default()),
        "ui_kit" => serde_json::to_value(crate::game::ui::UiKit::default()),
        "render3d" => serde_json::to_value(crate::tracer::Scene3d::default()),
        _ => return None,
    }
    .ok()?;
    Some(v.as_object()?.keys().cloned().collect())
}

pub const LAYER_TYPES: &[&str] = &[
    "fill", "sky", "glow", "sun", "stars", "ridge", "water", "clouds", "aurora", "fog", "grid", "planet", "nebula", "forest", "shapes", "tileset", "scenery", "light_shafts", "terrain_tiles", "topdown_tiles", "icons", "ui_kit", "render3d",
];

pub fn check(json: &str) -> Report {
    let mut r = Report::default();
    let raw: Value = match serde_json::from_str(json) {
        Ok(v) => v,
        Err(e) => {
            r.errors.push(format!("not valid JSON: {}", e));
            return r;
        }
    };
    let Some(obj) = raw.as_object() else {
        r.errors.push("scene must be a JSON object with a \"layers\" array".into());
        return r;
    };
    for k in obj.keys() {
        if !TOP.contains(&k.as_str()) {
            r.errors.push(format!("unknown top-level key '{}'. Allowed: {}", k, TOP.join(", ")));
        }
    }
    let layers = match obj.get("layers").and_then(|l| l.as_array()) {
        Some(l) => l,
        None => {
            r.errors.push("missing \"layers\" array".into());
            return r;
        }
    };
    if layers.is_empty() {
        r.errors.push("\"layers\" is empty: the image would be blank. Start with a sky or fill layer.".into());
    }
    if layers.len() > 32 {
        r.errors.push(format!("{} layers is too many (max 32). Fewer, stronger layers look cleaner.", layers.len()));
    }
    for (i, l) in layers.iter().enumerate() {
        let Some(lo) = l.as_object() else {
            r.errors.push(format!("layer {} must be an object", i));
            continue;
        };
        let t = lo.get("type").and_then(|t| t.as_str()).unwrap_or("");
        let Some(keys) = default_keys(t) else {
            r.errors.push(format!("layer {}: unknown type '{}'. Valid types: {}", i, t, LAYER_TYPES.join(", ")));
            continue;
        };
        for k in lo.keys() {
            if !keys.contains(k) && !COMMON.contains(&k.as_str()) && !k.starts_with('_') {
                r.errors.push(format!("layer {} ({}): unknown key '{}'. Known keys: {}", i, t, k, keys.join(", ")));
            }
        }
        if let Some(op) = lo.get("opacity").and_then(|v| v.as_f64()) {
            if !(0.0..=1.0).contains(&op) {
                r.errors.push(format!("layer {} ({}): opacity {} must be within 0..1", i, t, op));
            }
        }
        for key in ["x", "y", "y0", "y1"] {
            if let Some(v) = lo.get(key).and_then(|v| v.as_f64()) {
                if !(-0.5..=1.5).contains(&v) {
                    r.warnings.push(format!("layer {} ({}): {}={} is far outside the frame (0..1 = left/top to right/bottom)", i, t, key, v));
                }
            }
        }
        match t {
            "stars" => {
                if lo.get("count").and_then(|v| v.as_u64()).unwrap_or(0) > 2500 {
                    r.warnings.push(format!("layer {} (stars): more than 2500 stars reads as noise; 300-1200 is the sweet spot", i));
                }
            }
            "ridge" => {
                if lo.get("amplitude").and_then(|v| v.as_f64()).unwrap_or(0.0) > 0.7 {
                    r.warnings.push(format!("layer {} (ridge): amplitude > 0.7 makes walls, not mountains", i));
                }
            }
            "shapes" => {
                let n = lo.get("items").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                if n > 600 {
                    r.errors.push(format!("layer {} (shapes): {} items (max 600)", i, n));
                } else if n > 80 {
                    r.warnings.push(format!("layer {} (shapes): {} items may look cluttered; keep compositions to a few strong shapes", i, n));
                }
            }
            "render3d" => {
                let n = lo.get("objects").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                if n > 400 {
                    r.errors.push(format!("layer {} (render3d): {} objects (max 400)", i, n));
                }
                if n == 0 {
                    r.warnings.push(format!("layer {} (render3d): no objects, only sky will render", i));
                }
                if lo.get("spp").and_then(|v| v.as_u64()).unwrap_or(0) > 4096 {
                    r.errors.push(format!("layer {} (render3d): spp too high (max 4096)", i));
                }
            }
            _ => {}
        }
    }
    let n_sun = layers.iter().filter(|l| l.get("type").and_then(|t| t.as_str()) == Some("sun")).count();
    if n_sun > 2 {
        r.warnings.push(format!("{} suns: one light source reads as intentional, several read as chaos", n_sun));
    }
    if r.errors.is_empty() {
        match crate::parse_scene(json) {
            Err(e) => r.errors.push(e),
            Ok(scene) => {
                let first = scene.layers.iter().find(|l| l.enabled != Some(false));
                let opaque_first = matches!(
                    first.map(|l| &l.kind),
                    Some(LayerKind::Fill(_)) | Some(LayerKind::Sky(_)) | Some(LayerKind::Tileset(_)) | Some(LayerKind::TerrainTiles(_)) | Some(LayerKind::TopdownTiles(_)) | Some(LayerKind::Icons(_)) | Some(LayerKind::UiKit(_))
                ) || matches!(first.map(|l| &l.kind), Some(LayerKind::Render3d(s)) if !s.transparent)
                    || matches!(first.map(|l| &l.kind), Some(LayerKind::Scenery(s)) if s.element == "cave_back");
                if !opaque_first && !scene.transparent {
                    r.warnings.push("first layer is not a background (sky/fill/opaque render3d): edges may be black or empty".into());
                }
                if let Some(Value::String(p)) = Some(&scene.palette) {
                    if !scene.palettes.is_empty() && !scene.palettes.contains(p) {
                        r.warnings.push(format!("palette '{}' is not in this scene's recommended list ({})", p, scene.palettes.join(", ")));
                    }
                }
                if let Some(v) = &scene.size {
                    if let Err(e) = parse_size(v) {
                        r.errors.push(e);
                    }
                }
                // tiny dry-run render catches bad colours, roles, paths, materials
                let mut s2 = scene.clone();
                for l in s2.layers.iter_mut() {
                    if let LayerKind::Render3d(sc) = &mut l.kind {
                        sc.spp = 1;
                        sc.preview_spp = 1;
                        sc.denoise = false;
                    }
                }
                let opts = crate::RenderOpts { size: Some((64, 40)), preview: true, quiet: true, ..Default::default() };
                if let Err(e) = crate::render_scene(&s2, &opts) {
                    r.errors.push(e);
                }
            }
        }
    }
    r
}

fn schema_of(v: &Value) -> Value {
    match v {
        Value::Null => serde_json::json!({}),
        Value::Bool(b) => serde_json::json!({"type":"boolean","default":b}),
        Value::Number(n) => {
            if n.is_f64() {
                serde_json::json!({"type":"number","default":n})
            } else {
                serde_json::json!({"type":"integer","default":n})
            }
        }
        Value::String(s) => serde_json::json!({"type":"string","default":s}),
        Value::Array(a) => serde_json::json!({"type":"array","default":a}),
        Value::Object(o) => {
            let props: serde_json::Map<String, Value> = o.iter().map(|(k, v)| (k.clone(), schema_of(v))).collect();
            serde_json::json!({"type":"object","properties":props})
        }
    }
}

/// JSON Schema (draft 2020-12) generated from the engine's own defaults, so it never drifts.
pub fn schema() -> Value {
    let mut variants = vec![];
    for t in LAYER_TYPES {
        let v = match *t {
            "fill" => serde_json::to_value(Fill::default()),
            "sky" => serde_json::to_value(Sky::default()),
            "glow" => serde_json::to_value(Glow::default()),
            "sun" => serde_json::to_value(Sun::default()),
            "stars" => serde_json::to_value(Stars::default()),
            "ridge" => serde_json::to_value(Ridge::default()),
            "water" => serde_json::to_value(Water::default()),
            "clouds" => serde_json::to_value(Clouds::default()),
            "aurora" => serde_json::to_value(Aurora::default()),
            "fog" => serde_json::to_value(Fog::default()),
            "grid" => serde_json::to_value(Grid::default()),
            "planet" => serde_json::to_value(Planet::default()),
            "nebula" => serde_json::to_value(Nebula::default()),
            "forest" => serde_json::to_value(Forest::default()),
            "shapes" => serde_json::to_value(Shapes::default()),
            "tileset" => serde_json::to_value(Tileset::default()),
        "scenery" => serde_json::to_value(crate::game::env::Scenery::default()),
        "light_shafts" => serde_json::to_value(crate::game::env::Shafts::default()),
        "terrain_tiles" => serde_json::to_value(crate::game::terrain::TerrainTiles::default()),
        "topdown_tiles" => serde_json::to_value(crate::game::topdown::TopdownTiles::default()),
        "icons" => serde_json::to_value(crate::game::icons::Icons::default()),
        "ui_kit" => serde_json::to_value(crate::game::ui::UiKit::default()),
            _ => serde_json::to_value(crate::tracer::Scene3d::default()),
        }
        .unwrap();
        let mut s = schema_of(&v);
        let props = s["properties"].as_object_mut().unwrap();
        props.insert("type".into(), serde_json::json!({"const": t}));
        props.insert("opacity".into(), serde_json::json!({"type":"number","minimum":0,"maximum":1,"default":1}));
        props.insert("blend".into(), serde_json::json!({"enum":["normal","add","screen","multiply","overlay","soft_light"],"default":"normal"}));
        props.insert("id".into(), serde_json::json!({"type":"string"}));
        props.insert("enabled".into(), serde_json::json!({"type":"boolean"}));
        s["required"] = serde_json::json!(["type"]);
        s["title"] = serde_json::json!(t);
        variants.push(s);
    }
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Lumen scene",
        "description": "Declarative Lumen scene. Colours: '#rrggbb', '@role' (palette role), 'mix(@a,@b,t)', 'shade(@a,k)'. Positions are fractions of the frame (0..1, y from top). Sizes/radii are fractions of the shorter side unless noted.",
        "type": "object",
        "required": ["layers"],
        "properties": {
            "lumen": {"const": 1},
            "name": {"type":"string"},
            "description": {"type":"string"},
            "tags": {"type":"array","items":{"type":"string"}},
            "size": {"description":"WxH string, [w,h], or one of: phone, phone-hd, android, tablet, fhd, desktop, 4k, ultrawide, square, preview"},
            "seed": {"type":"integer"},
            "palette": {"description":"palette name (lumen palette list) or {\"colors\":{role:hex}}", "enum_hint": crate::palette::names()},
            "palettes": {"type":"array","items":{"type":"string"}},
            "transparent": {"type":"boolean"},
            "layers": {"type":"array","maxItems":32,"items":{"oneOf": variants}},
            "post": schema_of(&serde_json::to_value(Post::default()).unwrap()),
            "outputs": {"type":"array","items":{"type":"object","required":["name","layers"],"properties":{"name":{"type":"string"},"layers":{"type":"array","items":{"type":"string"}},"transparent":{"type":"boolean"}}}}
        }
    })
}
