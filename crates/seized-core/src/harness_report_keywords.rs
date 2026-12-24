//! Report keyword sets and the processing XML (T10.83, ADR-0170; spec HDOC-051, HDOC-052):
//! every value of a harness report's rows under the name an external processor finds it by.
//!
//! A report type's keywords are its whole column registry (shown or not), the free
//! properties of the part a row's object uses (`userdef_…`) and that part's master data
//! (`master_…`). The processing XML holds them all, row by row, with the project's name and
//! the export's date and time, so a processor needs nothing but the file.

use crate::harness_report_content::Content;
use crate::harness_reports::{self as rep, ReportType};
use crate::object::{Document, Object};
use crate::value::Value;

pub const USERDEF_PREFIX: &str = "userdef_";
pub const MASTER_PREFIX: &str = "master_";

/// `name` as an XML name's tail: characters other than ASCII letters, digits and `_`
/// become `_xHHHH_` (a space `_x0020_`), as spreadsheet applications write them.
pub fn escape(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for u in c.encode_utf16(&mut units) {
                out.push_str(&format!("_x{u:04X}_"));
            }
        }
    }
    out
}

/// The name [`escape`] wrote.
pub fn unescape(name: &str) -> String {
    let mut units: Vec<u16> = Vec::new();
    let mut rest = name;
    while let Some(c) = rest.chars().next() {
        let code = rest
            .strip_prefix("_x")
            .and_then(|r| Some((r.get(..4)?, r.get(4..)?.strip_prefix('_')?)))
            .and_then(|(hex, after)| Some((u16::from_str_radix(hex, 16).ok()?, after)));
        match code {
            Some((unit, after)) => {
                units.push(unit);
                rest = after;
            }
            None => {
                units.extend(c.encode_utf16(&mut [0; 2]).iter());
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    String::from_utf16_lossy(&units)
}

/// A free property's keyword.
pub fn userdef(name: &str) -> String {
    format!("{USERDEF_PREFIX}{}", escape(name))
}

/// A master data property's keyword: its key without the parts' `part.` prefix, a slot
/// past the first numbered.
pub fn master(key: &str, slot: u16) -> String {
    let key = key.strip_prefix("part.").unwrap_or(key);
    match slot {
        0 => format!("{MASTER_PREFIX}{}", escape(key)),
        n => format!("{MASTER_PREFIX}{}_{n}", escape(key)),
    }
}

fn text(v: &Value) -> Option<String> {
    Some(match v {
        Value::Text(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        Value::Dec(d) => d.to_string(),
        Value::Bool(b) => if *b { "Yes" } else { "No" }.to_string(),
        other => other.as_text()?.to_string(),
    })
}

/// The prefixed keywords of `part`, in key order: its free properties, then its master
/// data. Free properties are kept out of the master data they are stored in.
pub fn part_keywords(part: &Object) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = crate::harness_part_extras::free_properties(part)
        .into_iter()
        .map(|f| (userdef(&f.name), f.value))
        .collect();
    out.extend(
        part.props
            .iter()
            .filter(|(k, _, _)| *k != crate::harness_part_extras::FREE_KEY)
            .filter_map(|(k, s, v)| Some((master(k, s), text(v)?))),
    );
    out
}

/// Report `o` with every column of its type shown.
fn whole(o: &Object, t: ReportType) -> Object {
    let mut whole = o.clone();
    let keys: Vec<&str> = t.columns().iter().map(|c| c.key.as_ref()).collect();
    whole
        .props
        .insert_raw(rep::COLUMNS_KEY, 0, Value::Text(keys.join(",")));
    whole
}

fn xml_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The processing XML of report `o` (ADR-0170): the type, the report's and the project's
/// names, the export's `date` and `time` as the application gives them, and each row with
/// every keyword it has.
pub fn processing_xml(
    doc: &Document,
    o: &Object,
    date: &str,
    time: &str,
) -> Result<String, String> {
    let t = rep::report_type(o).ok_or("The document is no report")?;
    let content = Content::stored(o).ok_or(crate::harness_report_content::NEVER_UPDATED)?;
    let project = doc
        .iter()
        .find(|p| p.class == crate::props::class::PROJECT && p.parent.is_none())
        .map(|p| p.text("project_name").to_string())
        .unwrap_or_default();
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<report type=\"{}\" name=\"{}\" project=\"{}\" date=\"{}\" time=\"{}\">\n",
        t.key(),
        xml_text(o.text(crate::harness_project::NAME_KEY)),
        xml_text(&project),
        xml_text(date),
        xml_text(time),
    );
    for r in rep::rows(&whole(o, t)) {
        out.push_str(&format!("  <row kind=\"{}\">", r.kind.key()));
        let mut put = |k: &str, v: &str| {
            out.push_str(&format!("<{k}>{}</{k}>", xml_text(v)));
        };
        for (c, v) in t.columns().iter().zip(&r.cells) {
            put(&c.key, v);
        }
        for (k, v) in content.part_data(&r.part).into_iter().flatten() {
            put(k, v);
        }
        out.push_str("</row>\n");
    }
    out.push_str("</report>\n");
    Ok(out)
}

/// A report type's processing settings (ADR-0170; spec HDOC-067): the program's key, the
/// extra arguments' key, and their labels. User settings only: a project never chooses what
/// runs.
pub struct ProcessorSettings {
    pub program: &'static str,
    pub arguments: &'static str,
    pub program_label: &'static str,
    pub arguments_label: &'static str,
}

pub fn processor_settings(t: ReportType) -> ProcessorSettings {
    macro_rules! p {
        ($k:literal, $l:literal) => {
            ProcessorSettings {
                program: concat!("user.harness.report_processor.", $k),
                arguments: concat!("user.harness.report_processor_arguments.", $k),
                program_label: concat!($l, ": program"),
                arguments_label: concat!($l, ": arguments"),
            }
        };
    }
    match t {
        ReportType::Accessory => p!("accessory", "Accessory"),
        ReportType::AssemblyDevice => p!("assembly_device", "Assembly/device"),
        ReportType::BomAggregated => p!("bom_aggregated", "BOM aggregated"),
        ReportType::BomSingleLine => p!("bom_single_line", "BOM single-line"),
        ReportType::Cable => p!("cable", "Cable"),
        ReportType::CableUnits => p!("cable_units", "Cable units"),
        ReportType::ConnectableObject => p!("connectable_object", "Connectable object"),
        ReportType::SpecialComponents => p!("special_components", "Special components"),
        ReportType::SurfaceProtection => p!("surface_protection", "Surface protection"),
        ReportType::WireHarnesses => p!("wire_harnesses", "Wire harnesses"),
        ReportType::WireList => p!("wire_list", "Wire list"),
    }
}

/// A processor's extra arguments (ADR-0170): split at white space, double quotes grouping
/// (`""` inside quotes is a quote); never handed to a shell.
pub fn split_arguments(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let arg = cur.get_or_insert_with(String::new);
                loop {
                    match chars.next() {
                        Some('"') if chars.peek() == Some(&'"') => {
                            chars.next();
                            arg.push('"');
                        }
                        Some('"') => break,
                        Some(c) => arg.push(c),
                        None => return Err("An argument's quote is not closed".into()),
                    }
                }
            }
            c if c.is_whitespace() => out.extend(cur.take()),
            c => cur.get_or_insert_with(String::new).push(c),
        }
    }
    out.extend(cur);
    Ok(out)
}

/// The keyword documentation (HDOC-052): each report type's set, generated from the column
/// registries; `docs/report-keywords.md` holds it.
pub fn documentation() -> String {
    let mut s = String::from(
        "# Harness report keywords\n\n\
         Generated from the report column registries (ADR-0159, ADR-0170; spec HDOC-052). Do not edit:\n\
         `SEIZED_BLESS=1 cargo test -p seized-core --lib harness_report_keywords` rewrites it.\n\n\
         External report processing (HDOC-051) hands a program an XML file. Its `report` element has the\n\
         attributes `type`, `name`, `project`, `date` and `time`. Each `row` element has a `kind` (`main`,\n\
         `sub` or `totals`) and one child element per keyword. A spreadsheet template of the sample processor\n\
         `seized-report-xlsx` names a keyword between dollar signs: `$length$`.\n\n\
         Every type also has, for rows of an object that uses a part:\n\n\
         - `userdef_<name>`: the part's free properties;\n\
         - `master_<key>`: the part's master data, its property key without `part.`, with a slot past\n\
         \x20 the first appended as `_<n>`.\n\n\
         In both, characters other than ASCII letters, digits and `_` are written `_xHHHH_`: a space is `_x0020_`.\n\n\
         Templates may also use `$project$`, `$date$` and `$time$` anywhere.\n",
    );
    for t in ReportType::ALL {
        s.push_str(&format!(
            "\n## {} (`{}`)\n\n| Keyword | Column |\n|---|---|\n",
            t.label(),
            t.key()
        ));
        for c in t.columns() {
            s.push_str(&format!("| `{}` | {} |\n", c.key, c.caption));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_escape_what_an_xml_name_cannot_hold() {
        assert_eq!(userdef("Colour code"), "userdef_Colour_x0020_code");
        assert_eq!(userdef("Ø"), "userdef__x00D8_");
        for name in ["Colour code", "Ø 5_x", "a_x00", "\u{1F50C}"] {
            assert_eq!(unescape(&escape(name)), name);
        }
        assert_eq!(master("part.manufacturer", 0), "master_manufacturer");
        assert_eq!(
            master("part.erp_pdm_number_n", 2),
            "master_erp_pdm_number_n_2"
        );
        assert_eq!(
            master("address.long_name", 0),
            "master_address_x002E_long_name"
        );
    }

    #[test]
    fn the_processing_xml_has_every_keyword_of_each_row() {
        // HDOC-051, HDOC-052: hidden columns, free properties and master data all reach the
        // processor.
        use crate::command::{Change, apply_raw};
        let (mut doc, r) = crate::harness_reports::tests::slice();
        crate::harness_reports::tests::retype(&mut doc, r, ReportType::ConnectableObject, &[]);
        let root = doc
            .iter()
            .find(|o| o.class == crate::props::class::PROJECT && o.parent.is_none())
            .unwrap()
            .id;
        let part = doc.of_class(crate::parts::CLASS).next().unwrap();
        let free = crate::harness_part_extras::set_free_properties(
            part,
            &[crate::harness_part_extras::Free {
                name: "Colour code".into(),
                kind: crate::harness_part_extras::FreeType::Text,
                value: "RD".into(),
                unit: String::new(),
                edited: false,
            }],
        )
        .unwrap();
        apply_raw(
            &mut doc,
            vec![
                free,
                Change::set(root, "project_name", Value::Text("Car & Co".into())),
                Change::set(r, rep::COLUMNS_KEY, Value::Text("name".into())),
            ],
        );
        let xml = processing_xml(
            &doc,
            &crate::harness_reports::tests::current(&doc, r),
            "2026-11-24",
            "17:05",
        )
        .unwrap();
        assert!(xml.contains(
            "type=\"connectable_object\" name=\"Wire list 1\" project=\"Car &amp; Co\" date=\"2026-11-24\" time=\"17:05\""
        ));
        let row = xml.lines().find(|l| l.contains("<name>X1</name>")).unwrap();
        // The report shows only Name; the part number reaches the processor all the same.
        assert!(row.contains("<part_number>C-2</part_number>"), "{row}");
        assert!(row.contains("<userdef_Colour_x0020_code>RD</userdef_Colour_x0020_code>"));
        assert!(row.contains("<master_part_number>C-2</master_part_number>"));
        assert!(!row.contains("master_harness_free_properties"));
    }

    #[test]
    fn arguments_split_at_spaces_and_quotes_group() {
        assert_eq!(
            split_arguments(r#" --sheet "My BOM" -q ""a"" "say ""hi""" "#).unwrap(),
            ["--sheet", "My BOM", "-q", "a", "say \"hi\""]
        );
        assert!(split_arguments("").unwrap().is_empty());
        assert!(split_arguments("\"open").is_err());
        assert_eq!(
            processor_settings(ReportType::WireList).arguments,
            "user.harness.report_processor_arguments.wire_list"
        );
    }

    #[test]
    fn the_keyword_documentation_matches_the_registries() {
        // HDOC-052: the eleven documented sets cannot drift from the code.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/report-keywords.md");
        let want = documentation();
        if std::env::var_os("SEIZED_BLESS").is_some() {
            std::fs::write(path, &want).unwrap();
        }
        let have = std::fs::read_to_string(path).unwrap_or_default();
        assert!(
            have == want,
            "docs/report-keywords.md is out of date; run with SEIZED_BLESS=1"
        );
        assert_eq!(want.matches("\n## ").count(), 11);
    }
}
