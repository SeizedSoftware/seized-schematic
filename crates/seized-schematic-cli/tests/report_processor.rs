//! The sample report processor run as Seized Schematic runs it (HDOC-051, HDOC-052).

use std::process::Command;

#[test]
fn the_sample_processor_fills_a_cable_template_per_wire_row() {
    // HDOC-052 AC: a template referencing a cable-report keyword is filled for each wire row.
    let dir = tempfile::tempdir().unwrap();
    let templates = dir.path().join("templates");
    std::fs::create_dir(&templates).unwrap();
    let template = seized_io::list_file::write_xlsx(&[(
        "Cables",
        vec![
            vec!["$project$".to_string(), "$date$".to_string()],
            vec!["START".to_string(), "END".to_string()],
            vec!["$name$".to_string(), "$cross_section$".to_string()],
        ],
    )]);
    std::fs::write(templates.join("cable.xlsx"), template).unwrap();
    let xml = dir.path().join("report.xml");
    std::fs::write(
        &xml,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<report type="cable" name="Cables" project="Car" date="2026-11-24" time="17:05">
  <row kind="main"><name>CB-2</name><cross_section></cross_section></row>
  <row kind="sub"><name>a</name><cross_section>0.5</cross_section></row>
  <row kind="sub"><name>b</name><cross_section>0.75</cross_section></row>
</report>
"#,
    )
    .unwrap();
    let out = dir.path().join("out.xlsx");
    let status = Command::new(env!("CARGO_BIN_EXE_seized-report-xlsx"))
        .arg(&xml)
        .arg(&out)
        .arg(&templates)
        .status()
        .unwrap();
    assert!(status.success());
    let rows = seized_io::list_file::read_xlsx(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(rows[0], ["Car", "2026-11-24"]);
    assert_eq!(rows[2], ["CB-2", ""]);
    assert_eq!(rows[3], ["a", "0.5"]);
    assert_eq!(rows[4], ["b", "0.75"]);
    // A missing template fails with a message, and no output.
    let missing = Command::new(env!("CARGO_BIN_EXE_seized-report-xlsx"))
        .arg(&xml)
        .arg(dir.path().join("none.xlsx"))
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("cable.xlsx"));
}
