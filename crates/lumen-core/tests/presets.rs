//! Every built-in preset and example must validate and render (tiny, fast) without errors.

use lumen_core::{check, presets, render_scene, RenderOpts};

fn tiny() -> RenderOpts {
    RenderOpts { size: Some((96, 54)), preview: true, spp: Some(1), quiet: true, ..Default::default() }
}

#[test]
fn presets_validate_and_render() {
    assert!(presets::names().len() >= 14);
    for name in presets::names() {
        let js = presets::get_json(name).unwrap();
        let rep = check::check(js);
        assert!(rep.errors.is_empty(), "{}: {:?}", name, rep.errors);
        let sc = presets::get(name).unwrap();
        let r = render_scene(&sc, &tiny()).unwrap_or_else(|e| panic!("{}: {}", name, e));
        // atlases (tiles / icons / UI) are pixel-exact and keep their own size
        let atlas = sc.layers.iter().any(|l| lumen_core::game::sheet::is_sheet(&l.kind));
        if !atlas {
            assert_eq!(r.image.w, 96, "{}", name);
        }
    }
}

#[test]
fn examples_validate() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map_or(false, |x| x == "json") {
            let js = std::fs::read_to_string(&p).unwrap();
            let rep = check::check(&js);
            assert!(rep.errors.is_empty(), "{}: {:?}", p.display(), rep.errors);
        }
    }
}

#[test]
fn check_reports_unknown_keys_and_roles() {
    let rep = check::check(r#"{"layers":[{"type":"sky","colour":"red"}]}"#);
    assert!(rep.errors.iter().any(|e| e.contains("unknown key 'colour'")));
    let rep = check::check(r#"{"layers":[{"type":"fill","color":"@nope"}]}"#);
    assert!(rep.errors.iter().any(|e| e.contains("unknown palette role")));
    let rep = check::check(r#"{"layers":[]}"#);
    assert!(!rep.errors.is_empty());
}

#[test]
fn palettes_complete() {
    let all = lumen_core::palette::all();
    assert!(all.len() >= 15);
    for p in all {
        for r in lumen_core::palette::ROLES {
            assert!(p.get(r).is_some(), "{} missing {}", p.name, r);
        }
    }
}

#[test]
fn game_sheets_export_frames_and_metadata() {
    for (name, min_frames) in [("rpg-icons", 12), ("ui-kit", 20), ("platformer-tileset", 21), ("tileset", 24)] {
        let sc = presets::get(name).unwrap();
        let r = render_scene(&sc, &tiny()).unwrap();
        let meta = r.meta.expect("sheet metadata");
        let frames = meta["frames"].as_array().unwrap();
        assert!(frames.len() >= min_frames, "{}: {} frames", name, frames.len());
        // every frame is exported as its own image, and lies inside the atlas
        for f in frames {
            let n = f["name"].as_str().unwrap();
            assert!(r.outputs.iter().any(|o| o.0 == n), "{}: missing output {}", name, n);
            assert!(f["x"].as_u64().unwrap() + f["w"].as_u64().unwrap() <= r.image.w as u64);
            assert!(f["y"].as_u64().unwrap() + f["h"].as_u64().unwrap() <= r.image.h as u64);
        }
    }
}

#[test]
fn seamless_tiles_have_no_seams() {
    use lumen_core::inspect::seam_ratio;
    let sc = presets::get("tileset").unwrap();
    let r = render_scene(&sc, &tiny()).unwrap();
    for (n, img, _) in &r.outputs {
        if n == "preview" {
            continue;
        }
        assert!(seam_ratio(img, true) < 3.0, "{} x seam", n);
        assert!(seam_ratio(img, false) < 3.0, "{} y seam", n);
    }
}

#[test]
fn parallax_layers_tile_horizontally() {
    use lumen_core::inspect::seam_ratio;
    for name in ["parallax-forest", "parallax-crystal-cave"] {
        let sc = presets::get(name).unwrap();
        let opts = RenderOpts { size: Some((384, 216)), preview: true, quiet: true, ..Default::default() };
        let r = render_scene(&sc, &opts).unwrap();
        let meta = r.meta.unwrap();
        for l in meta["layers"].as_array().unwrap() {
            if !l["seamless_x"].as_bool().unwrap() {
                continue;
            }
            let n = l["name"].as_str().unwrap();
            let img = &r.outputs.iter().find(|o| o.0 == n).unwrap().1;
            assert!(seam_ratio(img, true) < 3.0, "{} {} seam {}", name, n, seam_ratio(img, true));
        }
    }
}
