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

/// (language, name, path) of every `<dir>/<language>/<name>.<extension>`, sorted.
fn language_files(dir: &Path, extension: &str) -> Vec<(String, String, std::path::PathBuf)> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files = Vec::new();
    for lang in std::fs::read_dir(dir).expect("the folder of the languages exists") {
        let lang = lang.expect("folder entry").path();
        if !lang.is_dir() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", lang.display());
        for e in std::fs::read_dir(&lang).expect("a language folder") {
            let p = e.expect("folder entry").path();
            if p.extension().is_some_and(|x| x == extension) {
                println!("cargo:rerun-if-changed={}", p.display());
                let name = |p: &Path| {
                    p.file_stem()
                        .and_then(|s| s.to_str())
                        .expect("file names are UTF-8")
                        .to_string()
                };
                files.push((name(&lang), name(&p), p));
            }
        }
    }
    files.sort();
    files
}

fn write_generated(name: &str, content: String) {
    let path = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join(name);
    std::fs::write(path, content).expect("writing a generated file");
}

fn manual() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual");
    let files = language_files(&dir, "md");
    let mut out = String::from("static MANUAL: &[(&str, &str, &str)] = &[\n");
    for (lang, name, f) in &files {
        writeln!(
            out,
            "    ({lang:?}, {name:?}, include_str!({:?})),",
            f.display().to_string()
        )
        .expect("writing to a string");
    }
    out.push_str("];\n");
    write_generated("manual.rs", out);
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
    write_generated("icons.rs", out);
}
