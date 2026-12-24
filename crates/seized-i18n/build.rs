//! Embeds the translations: the files `crates/seized-schematic/i18n/<language>/*.toml` become
//! the entry of that language in `BUNDLES` in `$OUT_DIR/i18n.rs`.

use std::fmt::Write;
use std::path::{Path, PathBuf};

/// What lies in `dir`, sorted; cargo builds again when that changes.
fn entries(dir: &Path) -> Vec<PathBuf> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("the folder of the translations exists")
        .map(|e| e.expect("folder entry").path())
        .collect();
    all.sort();
    all
}

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seized-schematic/i18n");
    let mut out = String::from("static BUNDLES: &[(&str, &[&str])] = &[\n");
    for language in entries(&dir).iter().filter(|p| p.is_dir()) {
        let code = language
            .file_name()
            .and_then(|n| n.to_str())
            .expect("folder names are UTF-8");
        writeln!(out, "    ({code:?}, &[").expect("writing to a string");
        for f in entries(language) {
            if f.extension().is_some_and(|x| x == "toml") {
                println!("cargo:rerun-if-changed={}", f.display());
                writeln!(out, "        include_str!({:?}),", f.display().to_string())
                    .expect("writing to a string");
            }
        }
        out.push_str("    ]),\n");
    }
    out.push_str("];\n");
    let target = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&target).join("i18n.rs"), out).expect("writing a generated file");
}
