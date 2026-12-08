//! # lumen-core
//! Engine behind `lumen`: renders declarative JSON scenes (2D semantic layers + 3D path-traced
//! layers) into clean, high-quality images. By AmPa Studio. MIT licensed.

pub mod canvas;
pub mod check;
pub mod color;
pub mod game;
pub mod inspect;
pub mod layers2d;
pub mod noise;
pub mod palette;
pub mod post;
pub mod presets;
pub mod raster;
pub mod scene;
pub mod shapes;
pub mod tiles;
pub mod tracer;

use canvas::Canvas;
use scene::{LayerKind, Scene};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default, Clone, Debug)]
pub struct RenderOpts {
    pub size: Option<(usize, usize)>,
    pub seed: Option<u32>,
    pub palette: Option<String>,
    pub preview: bool,
    pub spp: Option<u32>,
    pub quiet: bool,
}

pub struct Rendered {
    pub image: Canvas,
    pub transparent: bool,
    pub seed: u32,
    /// extra named outputs (e.g. parallax layers): (name, image, transparent)
    pub outputs: Vec<(String, Canvas, bool)>,
    /// game metadata (frames, 9-slice margins, tile size, parallax factors); the CLI writes it as JSON
    pub meta: Option<serde_json::Value>,
}

pub fn parse_scene(json: &str) -> Result<Scene, String> {
    serde_json::from_str::<Scene>(json).map_err(|e| format!("scene JSON error: {}", e))
}

pub fn scene_size(scene: &Scene, opts: &RenderOpts) -> Result<(usize, usize), String> {
    // atlases (tiles, icons, UI) are pixel-exact: their size comes from the layer, not --size
    if let Some(sz) = scene.layers.iter().filter(|l| l.enabled != Some(false)).find_map(|l| game::sheet::natural_size(&l.kind)) {
        return Ok(sz);
    }
    let (w, h) = match opts.size {
        Some(s) => s,
        None => match &scene.size {
            Some(v) => scene::parse_size(v)?,
            None => (1920, 1080),
        },
    };
    if !(16..=8192).contains(&w) || !(16..=8192).contains(&h) {
        return Err(format!("size {}x{} out of range (16..8192)", w, h));
    }
    Ok((w, h))
}

pub fn render_scene(scene: &Scene, opts: &RenderOpts) -> Result<Rendered, String> {
    let (w, h) = scene_size(scene, opts)?;
    let pal_v = match &opts.palette {
        Some(p) => serde_json::Value::String(p.clone()),
        None => scene.palette.clone(),
    };
    let base_pal = scene.palettes.first().cloned().unwrap_or_else(|| "ember-dusk".into());
    let pal = palette::resolve(&pal_v, &base_pal)?;
    let seed = opts.seed.unwrap_or(scene.seed);
    let ctx = layers2d::Ctx { w, h, pal: &pal, seed, preview: opts.preview, light: scene.light.clone().unwrap_or_default() };
    let mut canvas = Canvas::new(w, h);
    let wanted: Vec<String> = scene.outputs.iter().flat_map(|o| o.layers.clone()).collect();
    let mut kept: Vec<(String, Canvas)> = vec![];
    let mut sheet_outputs: Vec<(String, Canvas, bool)> = vec![];
    let mut meta: Option<serde_json::Value> = None;
    for (i, layer) in scene.layers.iter().enumerate() {
        if layer.enabled == Some(false) {
            continue;
        }
        let t0 = std::time::Instant::now();
        let kind = match (&layer.kind, opts.spp) {
            (LayerKind::Render3d(sc), Some(spp)) => {
                let mut s2 = (**sc).clone();
                s2.spp = spp;
                s2.preview_spp = spp;
                LayerKind::Render3d(Box::new(s2))
            }
            (k, _) => k.clone(),
        };
        let buf = if game::sheet::is_sheet(&kind) {
            let so = game::sheet::render(&kind, &ctx).map_err(|e| format!("layer {} ({}): {}", i, layer.kind.type_name(), e))?;
            for f in &so.frames {
                sheet_outputs.push((f.name.clone(), game::sheet::crop_px(&so.image, f.x, f.y, f.w, f.h), true));
            }
            for (n, c, tr) in &so.extras {
                sheet_outputs.push((n.clone(), c.clone(), *tr));
            }
            let mut m = so.meta.clone();
            m["frames"] = serde_json::to_value(&so.frames).unwrap_or_default();
            m["atlas"] = serde_json::json!({"w": so.image.w, "h": so.image.h});
            meta = Some(m);
            so.image
        } else {
            layers2d::render(&kind, &ctx, &canvas, i as u32).map_err(|e| format!("layer {} ({}): {}", i, layer.kind.type_name(), e))?
        };
        canvas.composite(&buf, layer.blend, layer.opacity);
        if !opts.quiet {
            eprintln!("  layer {:>2} {:<9} {:>7.2}s", i, layer.kind.type_name(), t0.elapsed().as_secs_f32());
        }
        if let Some(id) = &layer.id {
            if wanted.contains(id) {
                let mut b = buf;
                if layer.opacity < 1.0 {
                    for p in b.px.iter_mut() {
                        for k in 0..4 {
                            p[k] *= layer.opacity;
                        }
                    }
                }
                kept.push((id.clone(), b));
            }
        }
    }
    let mut outputs = vec![];
    for o in &scene.outputs {
        let mut c = Canvas::new(w, h);
        for id in &o.layers {
            let b = kept.iter().find(|k| &k.0 == id).ok_or_else(|| format!("output '{}' references unknown layer id '{}'", o.name, id))?;
            c.composite(&b.1, canvas::Blend::Normal, 1.0);
        }
        post::apply(&mut c, &scene.post, seed, false);
        if let Some(cr) = o.crop {
            c = c.crop(cr);
        }
        outputs.push((o.name.clone(), c, o.transparent));
    }
    if scene.outputs.iter().any(|o| o.parallax.is_some()) {
        let layers: Vec<serde_json::Value> = scene
            .outputs
            .iter()
            .map(|o| serde_json::json!({"name": o.name, "parallax": o.parallax.unwrap_or(1.0), "transparent": o.transparent, "seamless_x": o.parallax.unwrap_or(1.0) > 0.0}))
            .collect();
        meta = Some(serde_json::json!({"kind": "parallax", "size": [w, h], "layers": layers, "order": "back to front",
            "light": scene.light.as_ref().map(|l| serde_json::json!({"angle": l.angle, "elevation": l.elevation}))}));
    }
    outputs.extend(sheet_outputs);
    post::apply(&mut canvas, &scene.post, seed, !scene.transparent);
    Ok(Rendered { image: canvas, transparent: scene.transparent, seed, outputs, meta })
}
