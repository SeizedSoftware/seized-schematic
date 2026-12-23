//! Embeds the icon library (ADR-0041): every `icons/<action id>.svg` and `icons/ui/<name>.svg`
//! becomes an entry of `ICONS` in `$OUT_DIR/icons.rs` (keys `<action id>` and `ui/<name>`,
//! sorted), so adding an icon is adding its file. The user manual (ADR-0229) is embedded the
//! same way: every `docs/manual/<language>/<name>.md` becomes an entry of `MANUAL` in
//! `$OUT_DIR/manual.rs`. On Windows, also the program's own icon and version (ADR-0226).

use std::fmt::Write;
use std::path::Path;

/// The program's icon and version, as Explorer and the installer show them.
#[cfg(windows)]
fn windows_resource() {
    let icon = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packaging/icons/seized-schematic.ico"
    );
    println!("cargo:rerun-if-changed={icon}");
    winresource::WindowsResource::new()
        .set_icon(icon)
        .set("ProductName", "Seized Schematic")
        .set("FileDescription", "Seized Schematic")
        .set("CompanyName", "Seized Software")
        .compile()
        .expect("the Windows SDK compiles the resource");
}

fn main() {
    #[cfg(windows)]
    windows_resource();
    icons();
    manual();
}

fn manual() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<(String, String, std::path::PathBuf)> = Vec::new();
    for lang in std::fs::read_dir(&dir).expect("the manual exists") {
        let lang = lang.expect("manual folder entry").path();
        if !lang.is_dir() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", lang.display());
        for e in std::fs::read_dir(&lang).expect("a manual language folder") {
            let p = e.expect("manual folder entry").path();
            if p.extension().is_some_and(|x| x == "md") {
                let name = |p: &Path| {
                    p.file_stem()
                        .and_then(|s| s.to_str())
                        .expect("manual file names are UTF-8")
                        .to_string()
                };
                files.push((name(&lang), name(&p), p));
            }
        }
    }
    files.sort();
    let mut out = String::from("static MANUAL: &[(&str, &str, &str)] = &[\n");
    for (lang, name, f) in &files {
        println!("cargo:rerun-if-changed={}", f.display());
        writeln!(
            out,
            "    ({lang:?}, {name:?}, include_str!({:?})),",
            f.display().to_string()
        )
        .expect("writing to a string");
    }
    out.push_str("];\n");
    let path = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("manual.rs");
    std::fs::write(path, out).expect("writing the manual table");
}

fn icons() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
    let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
    for (sub, prefix) in [("", ""), ("ui", "ui/")] {
        let d = dir.join(sub);
        println!("cargo:rerun-if-changed={}", d.display());
        for e in std::fs::read_dir(&d).expect("the icons folders exist") {
            let p = e.expect("icons folder entry").path();
            if p.extension().is_some_and(|x| x == "svg") {
                let stem = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .expect("icon names are UTF-8");
                files.push((format!("{prefix}{stem}"), p));
            }
        }
    }
    files.sort();
    let mut out = String::from("pub static ICONS: &[(&str, &[u8])] = &[\n");
    for (id, f) in &files {
        println!("cargo:rerun-if-changed={}", f.display());
        writeln!(
            out,
            "    ({id:?}, include_bytes!({:?})),",
            f.display().to_string()
        )
        .expect("writing to a string");
    }
    out.push_str("];\n");
    let path = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("icons.rs");
    std::fs::write(path, out).expect("writing the icon table");
}
