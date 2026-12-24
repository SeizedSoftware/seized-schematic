//! Harness report files (T10.13, ADR-0159; spec HDOC-058): a report written as txt, csv,
//! xml (with the type's style sheet to write beside it), xls or xlsx. The text formats are
//! the core's; workbooks go through the list file writers (ADR-0061).

use crate::list_file::CellValue;
use seized_core::harness_report_content as content;
use seized_core::harness_reports as rep;
use seized_core::harness_translation::Translations;
use seized_core::object::{Document, Object};

/// The export formats (HDOC-058).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Txt,
    Csv,
    Xml,
    Xls,
    Xlsx,
}

impl Format {
    pub const ALL: [Format; 5] = [
        Format::Txt,
        Format::Csv,
        Format::Xml,
        Format::Xls,
        Format::Xlsx,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Txt => "txt",
            Format::Csv => "csv",
            Format::Xml => "xml",
            Format::Xls => "xls",
            Format::Xlsx => "xlsx",
        }
    }

    pub fn of(key: &str) -> Option<Format> {
        Self::ALL
            .into_iter()
            .find(|f| f.extension().eq_ignore_ascii_case(key.trim()))
    }
}

/// A report file and, for xml, the style sheet to write beside it (its file name and
/// text).
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub bytes: Vec<u8>,
    pub style_sheet: Option<(String, String)>,
}

/// Report `o` of project `doc` in `format`, its captions and Type column translated by
/// `tr` into the report's language when it has one (HDOC-049).
pub fn export(
    doc: &Document,
    o: &Object,
    format: Format,
    tr: Option<&Translations>,
) -> Result<Written, String> {
    let t = rep::report_type(o).ok_or("The document is no report")?;
    if content::Content::stored(o).is_none() {
        return Err(content::NEVER_UPDATED.into());
    }
    Ok(match format {
        Format::Txt => Written {
            bytes: rep::to_txt(doc, o, tr).into_bytes(),
            style_sheet: None,
        },
        Format::Csv => Written {
            bytes: rep::to_csv(doc, o, tr).into_bytes(),
            style_sheet: None,
        },
        Format::Xml => Written {
            bytes: rep::to_xml(doc, o, tr).into_bytes(),
            style_sheet: Some((t.style_sheet_name(), t.style_sheet().to_string())),
        },
        Format::Xls | Format::Xlsx => {
            let mut rows: Vec<Vec<CellValue>> = Vec::new();
            if rep::with_header(o) {
                let header = rep::header(doc, o, tr);
                rows.push(header.into_iter().map(CellValue::Text).collect());
            }
            let numeric: Vec<bool> = rep::columns(o)
                .iter()
                .map(|c| seized_core::harness_report_cells::numeric(&c.key))
                .collect();
            let row = |r: rep::Row| {
                r.cells
                    .into_iter()
                    .zip(&numeric)
                    .map(|(v, n)| {
                        if *n {
                            CellValue::number(v)
                        } else {
                            CellValue::Text(v)
                        }
                    })
                    .collect()
            };
            rows.extend(rep::display_rows(o, tr).into_iter().map(row));
            let sheets = [(t.label(), rows)];
            Written {
                bytes: if format == Format::Xls {
                    crate::list_file::write_xls(&sheets)?
                } else {
                    crate::list_file::write_workbook(&sheets)
                },
                style_sheet: None,
            }
        }
    })
}

/// Writes report `o` to `path` in the format its extension names, with the style sheet
/// beside an xml file: `style_sheet`, else the delivered one (HDOC-072).
pub fn write(
    doc: &Document,
    o: &Object,
    path: &std::path::Path,
    tr: Option<&Translations>,
    style_sheet: Option<&std::path::Path>,
) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let format = Format::of(ext)
        .ok_or_else(|| format!("{}: not txt, csv, xml, xls or xlsx", path.display()))?;
    let mut w = export(doc, o, format, tr)?;
    if let (Some((_, text)), Some(own)) = (&mut w.style_sheet, style_sheet) {
        *text = std::fs::read_to_string(own).map_err(|e| format!("{}: {e}", own.display()))?;
    }
    std::fs::write(path, &w.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some((name, text)) = w.style_sheet {
        let beside = path.with_file_name(name);
        std::fs::write(&beside, text).map_err(|e| format!("{}: {e}", beside.display()))?;
    }
    Ok(())
}
