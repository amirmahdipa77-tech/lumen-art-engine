//! Built-in presets (embedded from presets/*.json at build time).

use crate::scene::Scene;

include!(concat!(env!("OUT_DIR"), "/presets_gen.rs"));

pub fn names() -> Vec<&'static str> {
    PRESETS.iter().map(|p| p.0).collect()
}

pub fn get_json(name: &str) -> Option<&'static str> {
    PRESETS.iter().find(|p| p.0 == name).map(|p| p.1)
}

pub fn get(name: &str) -> Result<Scene, String> {
    let js = get_json(name).ok_or_else(|| format!("unknown preset '{}'. Run `lumen preset list`. Available: {}", name, names().join(", ")))?;
    crate::parse_scene(js).map_err(|e| format!("preset '{}': {}", name, e))
}
