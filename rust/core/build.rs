// Embeds every pack in spec/packs, so callers name packs instead of shipping
// their JSON.
use std::{env, fs, path::Path};

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/packs");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("spec/packs")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    let mut out = String::from("/// The packs in spec/packs, by name.\npub fn embedded(name: &str) -> Option<&'static str> {\n    match name {\n");
    for n in &names {
        let stem = n.trim_end_matches(".json");
        let path = dir.join(n).canonicalize().unwrap();
        println!("cargo:rerun-if-changed={}", path.display());
        out.push_str(&format!("        {:?} => Some(include_str!({:?})),\n", stem, path.display().to_string()));
    }
    out.push_str("        _ => None,\n    }\n}\n\n/// Every embedded pack's name.\npub const NAMES: &[&str] = &[");
    for n in &names {
        out.push_str(&format!("{:?}, ", n.trim_end_matches(".json")));
    }
    out.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("packs.rs"), out).unwrap();
}
