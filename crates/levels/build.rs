//! Embeds the campaign (docs/decisions.md C1): reads `data/campaign/manifest.json` and
//! every level it lists, and writes `$OUT_DIR/campaign.rs` with
//! `CAMPAIGN: &[(number, minified JSON)]` and the minified `MANIFEST_JSON`.

use std::fmt::Write as _;
use std::path::Path;

fn minify(path: &Path) -> String {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let value: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("parsing {}: {e}", path.display()));
    serde_json::to_string(&value).expect("re-serialising JSON")
}

fn main() {
    println!("cargo:rerun-if-changed=data/campaign");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/campaign");
    let manifest_path = dir.join("manifest.json");
    // Without a manifest (before the first `convert-campaign` run, which builds this
    // crate) the campaign is empty; the campaign tests fail on that.
    let manifest = if manifest_path.exists() {
        minify(&manifest_path)
    } else {
        println!("cargo:warning=no data/campaign/manifest.json: the campaign is empty");
        "[]".to_string()
    };
    let entries: Vec<serde_json::Value> = serde_json::from_str(&manifest).expect("manifest");

    let mut out = String::from("pub static CAMPAIGN: &[(u32, &str)] = &[\n");
    for e in &entries {
        let (Some(number), Some(file)) = (e["number"].as_u64(), e["file"].as_str()) else {
            continue; // excluded
        };
        let json = minify(&dir.join(file));
        writeln!(out, "    ({number}, {json:?}),").unwrap();
    }
    out.push_str("];\n");
    writeln!(out, "pub static MANIFEST_JSON: &str = {manifest:?};").unwrap();

    let dest = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("campaign.rs");
    std::fs::write(dest, out).expect("writing campaign.rs");
}
