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
        assert_eq!(r.image.w, 96);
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
