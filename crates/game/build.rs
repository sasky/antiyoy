//! Lists `assets/models/*.glb` at build time so the game knows which placeholders
//! to replace with Blender output (no runtime probing, which would cost a request
//! per model on the web).
use std::{env, fs, path::Path};

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            e.path()
                .file_name()?
                .to_str()?
                .strip_suffix(".glb")
                .map(str::to_owned)
        })
        .collect();
    names.sort();
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("glb_models.rs");
    fs::write(out, format!("/// `.glb` files present in assets/models at build time.\npub const GLB_MODELS: &[&str] = &{names:?};\n")).unwrap();
}
