//! Curated palettes (embedded from palettes/palettes.json).

use crate::color::Rgb;
use serde_json::Value;
use std::collections::BTreeMap;

pub const PALETTES_JSON: &str = include_str!("../../../palettes/palettes.json");

pub const ROLES: [&str; 15] = [
    "sky_top", "sky_mid", "horizon", "sun", "glow", "far", "mid", "near", "ground", "water", "accent",
    "accent2", "highlight", "shadow", "ink",
];

#[derive(Clone, Debug)]
pub struct Palette {
    pub name: String,
    pub mood: String,
    pub colors: BTreeMap<String, Rgb>,
}

impl Palette {
    pub fn get(&self, role: &str) -> Option<Rgb> {
        self.colors.get(role).copied()
    }
}

pub fn all() -> Vec<Palette> {
    let v: Value = serde_json::from_str(PALETTES_JSON).expect("palettes.json");
    let mut out = vec![];
    for (name, p) in v["palettes"].as_object().unwrap() {
        out.push(parse_one(name, p).expect("palette"));
    }
    out
}

fn parse_one(name: &str, p: &Value) -> Result<Palette, String> {
    let mut colors = BTreeMap::new();
    let obj = p["colors"].as_object().ok_or("palette needs 'colors'")?;
    for role in ROLES {
        let hex = obj
            .get(role)
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("palette '{}' missing role '{}'", name, role))?;
        colors.insert(role.to_string(), Rgb::from_hex(hex).ok_or(format!("bad hex {}", hex))?);
    }
    Ok(Palette {
        name: name.to_string(),
        mood: p["mood"].as_str().unwrap_or("").to_string(),
        colors,
    })
}

pub fn names() -> Vec<String> {
    all().into_iter().map(|p| p.name).collect()
}

/// Look up a palette by name, or parse an inline palette object `{"colors":{role:hex}}`
/// (missing roles are filled from `base`).
pub fn resolve(v: &Value, base: &str) -> Result<Palette, String> {
    match v {
        Value::String(s) => all()
            .into_iter()
            .find(|p| &p.name == s)
            .ok_or_else(|| format!("unknown palette '{}'. Run `lumen palette list`. Available: {}", s, names().join(", "))),
        Value::Object(o) => {
            let mut p = all().into_iter().find(|p| p.name == base).unwrap_or_else(|| all().remove(0));
            p.name = "custom".into();
            let cols = o.get("colors").and_then(|c| c.as_object()).ok_or("inline palette needs a 'colors' object")?;
            for (k, hv) in cols {
                if !ROLES.contains(&k.as_str()) {
                    return Err(format!("unknown palette role '{}' (valid: {})", k, ROLES.join(", ")));
                }
                let hex = hv.as_str().ok_or("palette colours must be '#rrggbb' strings")?;
                p.colors.insert(k.clone(), Rgb::from_hex(hex).ok_or(format!("bad hex '{}'", hex))?);
            }
            Ok(p)
        }
        Value::Null => resolve(&Value::String(base.to_string()), base),
        _ => Err("palette must be a name or {\"colors\":{...}}".into()),
    }
}
