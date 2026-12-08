// Embed every presets/*.json into the binary so `lumen preset ...` works with no files around.
use std::{env, fs, path::Path};
fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../presets");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(&dir)
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "json")).map(|p| p.file_stem().unwrap().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    names.sort();
    let mut src = String::from("pub const PRESETS: &[(&str, &str)] = &[\n");
    for n in &names {
        let p = dir.join(format!("{}.json", n)).canonicalize().unwrap();
        println!("cargo:rerun-if-changed={}", p.display());
        src.push_str(&format!("    ({:?}, include_str!({:?})),\n", n, p.display().to_string()));
    }
    src.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("presets_gen.rs"), src).unwrap();
}
