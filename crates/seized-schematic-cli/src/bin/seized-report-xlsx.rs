//! The sample external report processor (T10.83, ADR-0170; spec HDOC-051).
//!
//! Seized Schematic runs a configured program with a report's processing XML, the output
//! file and the user's further arguments. This one fills a spreadsheet template:
//!
//! ```text
//! seized-report-xlsx <report.xml> <output.xlsx> <template directory>
//! ```
//!
//! The template is `<template directory>/<report type>.xlsx` (`wire_list.xlsx`,
//! `bom_aggregated.xlsx`, ...). Its first sheet is filled:
//!
//! * `$project$`, `$date$` and `$time$` anywhere become the project's name and the export's
//!   date and time;
//! * one row holds a cell `START` and, right of it, a cell `END`: the first and last data
//!   columns. The row below them is repeated for each report row, its `$keyword$`s filled
//!   from the row (docs/report-keywords.md lists them). The markers are cleared.
//!
//! It is meant as a starting point: everything specific to the template format lives in
//! `seized_io::workbook_template::fill_report`, and this file only reads the arguments.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn run(args: &[String]) -> Result<(), String> {
    let [xml, out, templates] = args else {
        return Err(
            "usage: seized-report-xlsx <report.xml> <output.xlsx> <template directory>".into(),
        );
    };
    let text = std::fs::read_to_string(xml).map_err(|e| format!("{xml}: {e}"))?;
    let data = seized_io::workbook_template::report_data(&text)?;
    // The type picks a file name: only the registry's characters.
    let kind = &data.kind;
    if kind.is_empty() || !kind.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
        return Err(format!("not a report type: {kind}"));
    }
    let template_path: PathBuf = Path::new(templates).join(format!("{kind}.xlsx"));
    let template =
        std::fs::read(&template_path).map_err(|e| format!("{}: {e}", template_path.display()))?;
    let bytes = seized_io::workbook_template::fill_report(&template, &data)
        .map_err(|e| format!("{}: {e}", template_path.display()))?;
    std::fs::write(out, bytes).map_err(|e| format!("{out}: {e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("seized-report-xlsx: {e}");
            ExitCode::FAILURE
        }
    }
}
