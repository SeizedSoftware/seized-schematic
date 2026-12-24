//! Parts data for the configurator (T11.35; spec ECM-050, ECU-049, ECU-054 to ECU-056,
//! ECA-043, ECA-044): parts of the parts database filtered into a parts package (ADR-0072),
//! the package as a map parameter and as a table for an SQL data source, the shortened paths
//! of a parts archive, and the instruction file that lists a schematic's pages and fragments
//! with their macros and values.

use crate::config_component::{Datum, MapKind};
use crate::parts_exchange::Element;

/// Whether part element `part` has every `(attribute, value)` of `filter` (ECM-050); an empty
/// filter takes every part.
pub fn matches(part: &Element, filter: &[(String, String)]) -> bool {
    filter.iter().all(|(k, v)| {
        part.attrs
            .iter()
            .any(|(a, x)| a == k.trim() && x.trim() == v.trim())
    })
}

/// Package `pkg` with only the parts `filter` takes; its other records stay.
pub fn filter_package(pkg: &Element, filter: &[(String, String)]) -> Element {
    Element {
        name: pkg.name.clone(),
        attrs: pkg.attrs.clone(),
        children: pkg
            .children
            .iter()
            .filter(|c| c.name != "part" || matches(c, filter))
            .cloned()
            .collect(),
    }
}

/// The parts of package `pkg` as a map (ECM-050): each part number to the map of its
/// attributes, all as text.
pub fn parts_map(pkg: &Element) -> Datum {
    Datum::Map(
        MapKind::Map,
        pkg.children
            .iter()
            .filter(|c| c.name == "part")
            .map(|p| {
                let number = p
                    .attrs
                    .iter()
                    .find(|(k, _)| k == "part_number")
                    .map_or_else(String::new, |(_, v)| v.clone());
                (
                    Datum::Str(number),
                    Datum::Map(
                        MapKind::Map,
                        p.attrs
                            .iter()
                            .map(|(k, v)| (Datum::Str(k.clone()), Datum::Str(v.clone())))
                            .collect(),
                    ),
                )
            })
            .collect(),
    )
}

/// The parts of package `pkg` as a table (ECU-049): the attribute names of all parts as
/// columns (`part_number` first, then by name), a row per part, missing values empty.
pub fn table(pkg: &Element) -> (Vec<String>, Vec<Vec<String>>) {
    let parts: Vec<&Element> = pkg.children.iter().filter(|c| c.name == "part").collect();
    let mut columns: Vec<String> = parts
        .iter()
        .flat_map(|p| p.attrs.iter().map(|(k, _)| k.clone()))
        .collect();
    columns.sort();
    columns.dedup();
    if let Some(k) = columns.iter().position(|c| c == "part_number") {
        let c = columns.remove(k);
        columns.insert(0, c);
    }
    let rows = parts
        .iter()
        .map(|p| {
            columns
                .iter()
                .map(|c| {
                    p.attrs
                        .iter()
                        .find(|(k, _)| k == c)
                        .map_or_else(String::new, |(_, v)| v.clone())
                })
                .collect()
        })
        .collect();
    (columns, rows)
}

/// The path a parts archive stores file `path` under (ECU-054): what follows the last folder
/// named `marker` (or `marker` + `s`), else the file name; `/`-separated.
pub fn shortened(path: &str, marker: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let plural = format!("{marker}s");
    match parts
        .iter()
        .rposition(|p| p.eq_ignore_ascii_case(marker) || p.eq_ignore_ascii_case(&plural))
    {
        Some(k) if k + 1 < parts.len() => parts[k + 1..].join("/"),
        _ => parts.last().map_or_else(String::new, |p| (*p).to_string()),
    }
}

/// Whether `code` may name a folder of an archive (ECU-054): not empty, no path separators
/// or characters folders cannot hold.
pub fn valid_company_code(code: &str) -> bool {
    let c = code.trim();
    !c.is_empty()
        && c != "."
        && c != ".."
        && !c
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
}

/// One entry of an instruction file (ECU-056): a page or a fragment, its macro file as the
/// folder holds it, and its values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    pub component: String,
    pub kind: &'static str,
    pub page: String,
    pub macro_file: String,
    pub values: Vec<(String, String)>,
}

pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The instruction XML of `entries` for project `project` (ECU-056).
pub fn instruction_xml(project: &str, entries: &[Instruction]) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<instructions project=\"{}\">\n",
        escape(project)
    );
    for e in entries {
        out.push_str(&format!(
            "  <{} component=\"{}\" page=\"{}\" macro=\"{}\">\n",
            e.kind,
            escape(&e.component),
            escape(&e.page),
            escape(&e.macro_file)
        ));
        for (k, v) in &e.values {
            out.push_str(&format!(
                "    <value name=\"{}\" value=\"{}\"/>\n",
                escape(k),
                escape(v)
            ));
        }
        out.push_str(&format!("  </{}>\n", e.kind));
    }
    out.push_str("</instructions>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(number: &str, manufacturer: &str) -> Element {
        Element {
            name: "part".into(),
            attrs: vec![
                ("part_number".into(), number.into()),
                ("manufacturer".into(), manufacturer.into()),
            ],
            children: Vec::new(),
        }
    }

    fn package() -> Element {
        Element {
            name: "parts-package".into(),
            attrs: Vec::new(),
            children: vec![
                part("SIE.1", "SIE"),
                part("PXC.2", "PXC"),
                part("SIE.3", "SIE"),
                Element::new("address"),
            ],
        }
    }

    #[test]
    fn filtering_by_manufacturer_keeps_only_its_parts() {
        // ECM-050 AC.
        let f = filter_package(&package(), &[("manufacturer".into(), "SIE".into())]);
        let numbers: Vec<&str> = f
            .children
            .iter()
            .filter(|c| c.name == "part")
            .map(|p| p.attrs[0].1.as_str())
            .collect();
        assert_eq!(numbers, ["SIE.1", "SIE.3"]);
        assert!(
            f.children.iter().any(|c| c.name == "address"),
            "other records stay"
        );
        let Datum::Map(_, m) = parts_map(&f) else {
            panic!()
        };
        assert_eq!(m.len(), 2);
        assert_eq!(filter_package(&package(), &[]).children.len(), 4);
        let (cols, rows) = table(&f);
        assert_eq!(cols, ["part_number", "manufacturer"]);
        assert_eq!(rows[1], ["SIE.3", "SIE"]);
    }

    #[test]
    fn archive_paths_and_company_codes() {
        // ECU-054 AC: the structure below `partxml` or `pictures` is kept.
        assert_eq!(
            shortened("c:/temp/edz/data/partxml/myParts/part.xml", "partxml"),
            "myParts/part.xml"
        );
        assert_eq!(
            shortened(r"C:\data\pictures\myPictures\part.jpg", "picture"),
            "myPictures/part.jpg"
        );
        assert_eq!(shortened("/elsewhere/part.xml", "partxml"), "part.xml");
        assert!(valid_company_code("ACME_01"));
        assert!(!valid_company_code(""));
        assert!(!valid_company_code("a/b"));
        let x = instruction_xml(
            "Line",
            &[Instruction {
                component: "Line.M.Page".into(),
                kind: "page",
                page: "1".into(),
                macro_file: "Page.sschpm".into(),
                values: vec![("Title".into(), "A & B".into())],
            }],
        );
        assert!(
            x.contains(r#"<value name="Title" value="A &amp; B"/>"#),
            "{x}"
        );
    }
}
