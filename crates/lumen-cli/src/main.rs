//! `lumen` — render meaningful, clean, high-end wallpapers and game art from JSON scenes.
//! By AmPa Studio. MIT licensed.

use clap::{Parser, Subcommand};
use lumen_core::{canvas::Canvas, check, inspect, palette, presets, scene, RenderOpts};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

#[derive(Parser)]
#[command(name = "lumen", version, about = "Lumen art engine by AmPa Studio — clean, meaningful 2D/3D wallpapers & game art from JSON scenes")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(clap::Args, Clone)]
struct RenderArgs {
    /// output PNG path
    #[arg(short, long, default_value = "out.png")]
    output: String,
    /// size: phone | phone-hd | android | tablet | fhd | desktop | 4k | ultrawide | square | preview | WxH
    #[arg(long)]
    size: Option<String>,
    #[arg(long)]
    width: Option<usize>,
    #[arg(long)]
    height: Option<usize>,
    /// samples per pixel for 3D layers (overrides the scene)
    #[arg(long)]
    spp: Option<u32>,
    #[arg(long)]
    seed: Option<u32>,
    /// palette name (see `lumen palette list`)
    #[arg(long)]
    palette: Option<String>,
    /// fast low-quality preview (low spp for 3D)
    #[arg(long)]
    preview: bool,
    /// suppress per-layer timing
    #[arg(short, long)]
    quiet: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// Render a scene JSON file to PNG
    Render {
        scene: String,
        #[command(flatten)]
        args: RenderArgs,
    },
    /// Built-in presets
    Preset {
        #[command(subcommand)]
        cmd: PresetCmd,
    },
    /// Curated palettes
    Palette {
        #[command(subcommand)]
        cmd: PaletteCmd,
    },
    /// Validate a scene (exit code 1 on errors)
    Check { scene: String },
    /// Print the JSON schema of the scene format
    Schema,
    /// Quality report for a PNG (contrast, exposure, clutter). Game checks: --tile x|xy (seams),
    /// --sprite (padding, silhouette), or pass the render's .json to check every exported asset.
    Inspect {
        image: String,
        #[arg(long)]
        json: bool,
        /// check seamless tiling: x (parallax layer) or xy (tile)
        #[arg(long)]
        tile: Option<String>,
        /// check a transparent sprite: padding, fragments, silhouette readability
        #[arg(long)]
        sprite: bool,
    },
    /// List named output sizes
    Sizes,
}

#[derive(Subcommand)]
enum PresetCmd {
    /// List presets
    List {
        #[arg(long)]
        json: bool,
    },
    /// Render a preset
    Render {
        name: String,
        #[command(flatten)]
        args: RenderArgs,
    },
    /// Print a preset's scene JSON (copy it to customise)
    Show { name: String },
}

#[derive(Subcommand)]
enum PaletteCmd {
    List {
        #[arg(long)]
        json: bool,
    },
    Show { name: String },
}

fn opts(a: &RenderArgs) -> Result<RenderOpts, String> {
    let size = match (&a.size, a.width, a.height) {
        (_, Some(w), Some(h)) => Some((w, h)),
        (Some(s), _, _) => Some(scene::size_name(s)?),
        (None, Some(_), None) | (None, None, Some(_)) => return Err("give both --width and --height (or --size)".into()),
        _ => None,
    };
    if let Some(p) = &a.palette {
        palette::resolve(&serde_json::Value::String(p.clone()), "ember-dusk")?;
    }
    Ok(RenderOpts { size, seed: a.seed, palette: a.palette.clone(), preview: a.preview, spp: a.spp, quiet: a.quiet })
}

fn do_render(sc: &scene::Scene, a: &RenderArgs) -> Result<(), String> {
    let o = opts(a)?;
    let t0 = Instant::now();
    let (w, h) = lumen_core::scene_size(sc, &o)?;
    eprintln!("lumen: rendering '{}' at {}x{}{}", if sc.name.is_empty() { "scene" } else { &sc.name }, w, h, if o.preview { " (preview)" } else { "" });
    let r = lumen_core::render_scene(sc, &o)?;
    r.image.save_png(&a.output, r.transparent, r.seed)?;
    eprintln!("lumen: wrote {} in {:.1}s", a.output, t0.elapsed().as_secs_f32());
    let p = Path::new(&a.output);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or("out".into());
    let dir = p.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    for (name, img, tr) in &r.outputs {
        let op = dir.join(format!("{}_{}.png", stem, name));
        img.save_png(&op.to_string_lossy(), *tr, r.seed)?;
        eprintln!("lumen: wrote {}", op.display());
    }
    if let Some(mut m) = r.meta.clone() {
        m["generator"] = serde_json::json!(format!("lumen {}", lumen_core::VERSION));
        m["seed"] = serde_json::json!(r.seed);
        m["image"] = serde_json::json!(p.file_name().map(|f| f.to_string_lossy().to_string()));
        let file_of = |n: &str| format!("{}_{}.png", stem, n);
        if let Some(fr) = m.get_mut("frames").and_then(|f| f.as_array_mut()) {
            for f in fr.iter_mut() {
                let n = f["name"].as_str().unwrap_or("").to_string();
                f["file"] = serde_json::json!(file_of(&n));
            }
        }
        if let Some(ls) = m.get_mut("layers").and_then(|f| f.as_array_mut()) {
            for f in ls.iter_mut() {
                let n = f["name"].as_str().unwrap_or("").to_string();
                f["file"] = serde_json::json!(file_of(&n));
            }
        }
        let jp = dir.join(format!("{}.json", stem));
        std::fs::write(&jp, serde_json::to_string_pretty(&m).unwrap()).map_err(|e| e.to_string())?;
        eprintln!("lumen: wrote {}", jp.display());
    }
    let st = inspect::inspect(&r.image);
    if !r.transparent {
        eprintln!(
            "lumen: quality {} (luma {:.2}, contrast {:.2}, edges {:.3}){}",
            st.verdict,
            st.mean_luma,
            st.contrast,
            st.edge_density,
            if st.issues.is_empty() { String::new() } else { format!(" — {}", st.issues.join("; ")) }
        );
    }
    Ok(())
}

fn run() -> Result<ExitCode, String> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Render { scene, args } => {
            let js = std::fs::read_to_string(&scene).map_err(|e| format!("{}: {}", scene, e))?;
            let rep = check::check(&js);
            for w in &rep.warnings {
                eprintln!("warning: {}", w);
            }
            if !rep.errors.is_empty() {
                for e in &rep.errors {
                    eprintln!("error: {}", e);
                }
                return Ok(ExitCode::from(1));
            }
            let sc = lumen_core::parse_scene(&js)?;
            do_render(&sc, &args)?;
        }
        Cmd::Preset { cmd } => match cmd {
            PresetCmd::List { json } => {
                let mut rows = vec![];
                for n in presets::names() {
                    if n.starts_with('_') {
                        continue;
                    }
                    let s = presets::get(n)?;
                    rows.push(serde_json::json!({"name": n, "description": s.description, "tags": s.tags, "palette": s.palette, "palettes": s.palettes}));
                }
                if json {
                    println!("{}", serde_json::to_string_pretty(&rows).unwrap());
                } else {
                    for r in rows {
                        println!("{:<22} {}", r["name"].as_str().unwrap(), r["description"].as_str().unwrap_or(""));
                        println!("{:<22} palettes: {}", "", r["palettes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default());
                    }
                }
            }
            PresetCmd::Render { name, args } => {
                let sc = presets::get(&name)?;
                do_render(&sc, &args)?;
            }
            PresetCmd::Show { name } => {
                println!("{}", presets::get_json(&name).ok_or_else(|| format!("unknown preset '{}'", name))?);
            }
        },
        Cmd::Palette { cmd } => match cmd {
            PaletteCmd::List { json } => {
                let all = palette::all();
                if json {
                    let v: Vec<_> = all
                        .iter()
                        .map(|p| serde_json::json!({"name": p.name, "mood": p.mood, "colors": p.colors.iter().map(|(k, c)| (k.clone(), c.to_hex())).collect::<std::collections::BTreeMap<_, _>>()}))
                        .collect();
                    println!("{}", serde_json::to_string_pretty(&v).unwrap());
                } else {
                    for p in all {
                        println!("{:<16} {}", p.name, p.mood);
                    }
                }
            }
            PaletteCmd::Show { name } => {
                let p = palette::resolve(&serde_json::Value::String(name), "ember-dusk")?;
                for r in palette::ROLES {
                    println!("{:<10} {}", r, p.get(r).unwrap().to_hex());
                }
            }
        },
        Cmd::Check { scene } => {
            let js = std::fs::read_to_string(&scene).map_err(|e| format!("{}: {}", scene, e))?;
            let rep = check::check(&js);
            for w in &rep.warnings {
                println!("warning: {}", w);
            }
            for e in &rep.errors {
                println!("error: {}", e);
            }
            if rep.errors.is_empty() {
                println!("ok: scene is valid{}", if rep.warnings.is_empty() { "" } else { " (see warnings)" });
            } else {
                return Ok(ExitCode::from(1));
            }
        }
        Cmd::Schema => println!("{}", serde_json::to_string_pretty(&check::schema()).unwrap()),
        Cmd::Inspect { image, json, tile, sprite } => {
            if image.ends_with(".json") {
                // check every asset of a game render (frames / layers listed in its metadata)
                let txt = std::fs::read_to_string(&image).map_err(|e| format!("{}: {}", image, e))?;
                let m: serde_json::Value = serde_json::from_str(&txt).map_err(|e| e.to_string())?;
                let dir = Path::new(&image).parent().map(|d| d.to_path_buf()).unwrap_or_default();
                let mut reports = vec![];
                let kind = m["kind"].as_str().unwrap_or("");
                let mut items: Vec<(String, String, bool, bool)> = vec![];
                if let Some(ls) = m["layers"].as_array() {
                    for l in ls {
                        let t = if l["seamless_x"].as_bool().unwrap_or(true) { "x" } else { "" };
                        items.push((l["file"].as_str().unwrap_or("").to_string(), t.into(), false, false));
                    }
                }
                if let Some(fs) = m["frames"].as_array() {
                    for f in fs {
                        let seamless = f["seamless"].as_bool().unwrap_or(false);
                        let deco = f["role"].as_str().map_or(false, |r| r == "decoration" || r == "icon") || kind == "ui_kit" || kind == "icons";
                        let t = if seamless { if kind == "platformer_autotile" { "" } else { "xy" } } else { "" };
                        let pad = f["role"].as_str().map_or(true, |r| r != "bar_fill");
                        items.push((f["file"].as_str().unwrap_or("").to_string(), t.into(), deco, pad));
                    }
                }
                let mut bad = 0;
                for (f, t, sp, pad) in items {
                    let c = Canvas::load_png(&dir.join(&f).to_string_lossy())?;
                    let r = inspect::inspect_game_opts(&c, &f, &t, sp, pad);
                    if r.verdict != "ok" {
                        bad += 1;
                    }
                    reports.push(r);
                }
                if json {
                    println!("{}", serde_json::to_string_pretty(&reports).unwrap());
                } else {
                    for r in &reports {
                        println!("{:<34} {:<8} {}", r.file, r.verdict, r.issues.join("; "));
                    }
                    println!("{} assets checked, {} need review", reports.len(), bad);
                }
                return Ok(ExitCode::SUCCESS);
            }
            let c = Canvas::load_png(&image)?;
            let st = inspect::inspect(&c);
            let game = if tile.is_some() || sprite { Some(inspect::inspect_game(&c, &image, tile.as_deref().unwrap_or(""), sprite)) } else { None };
            if json {
                let mut v = serde_json::to_value(&st).unwrap();
                if let Some(g) = &game {
                    v["game"] = serde_json::to_value(g).unwrap();
                }
                println!("{}", serde_json::to_string_pretty(&v).unwrap());
            } else {
                println!("{}x{}  verdict: {}", st.width, st.height, st.verdict);
                println!("mean luma {:.2}  contrast {:.2}  colourfulness {:.2}  edge density {:.3}  clipped {:.1}%", st.mean_luma, st.contrast, st.colorfulness, st.edge_density, st.clipped_fraction * 100.0);
                for i in st.issues {
                    println!("issue: {}", i);
                }
                if let Some(g) = game {
                    println!("game check ({}): {}", g.check, g.verdict);
                    if let Some(s) = g.seam_x { println!("  seam x {:.2} (1 = invisible, >2.5 visible)", s); }
                    if let Some(s) = g.seam_y { println!("  seam y {:.2}", s); }
                    if let Some(p) = g.padding_px { println!("  transparent padding {} px", p); }
                    if let Some(c) = g.silhouette_contrast { println!("  silhouette contrast {:.2}  fragments {}", c, g.fragments.unwrap_or(0)); }
                    for i in g.issues { println!("issue: {}", i); }
                }
            }
        }
        Cmd::Sizes => {
            for (n, w, h) in scene::SIZE_NAMES {
                println!("{:<14} {}x{}", n, w, h);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::from(1)
        }
    }
}
