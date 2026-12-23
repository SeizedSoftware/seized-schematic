//! Configuration files of the project generator (T12.7; spec BLD-026, BLD-027): the XML and
//! XLSX forms of a [`seized_core::bld_exchange::Exchange`].

use seized_core::bld_exchange::Exchange;

use crate::list_file::{Rows, xml_escape};

/// The configuration in XML (BLD-027): `Configuration` naming the configurator, a
/// `ConfigurationVariables` block, and a `TypicalInstance` per instantiable element with an
/// `Instance` per instance.
pub fn write_xml(x: &Exchange) -> String {
    let entries = |values: &[(String, String)], indent: &str| -> String {
        values
            .iter()
            .map(|(n, v)| {
                format!(
                    "{indent}<ConfigurationVariable name=\"{}\">{}</ConfigurationVariable>\n",
                    xml_escape(n),
                    xml_escape(v)
                )
            })
            .collect()
    };
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Configuration typical=\"{}\">\n  <ConfigurationVariables>\n",
        xml_escape(&x.configurator)
    );
    out.push_str(&entries(&x.values, "    "));
    out.push_str("  </ConfigurationVariables>\n");
    for (name, instances) in &x.instances {
        out.push_str(&format!(
            "  <TypicalInstance name=\"{}\">\n",
            xml_escape(name)
        ));
        for i in instances {
            out.push_str("    <Instance>\n      <ConfigurationVariables>\n");
            out.push_str(&entries(i, "        "));
            out.push_str("      </ConfigurationVariables>\n    </Instance>\n");
        }
        out.push_str("  </TypicalInstance>\n");
    }
    out.push_str("</Configuration>\n");
    out
}

fn variables(node: roxmltree::Node<'_, '_>) -> Vec<(String, String)> {
    node.children()
        .filter(|n| n.has_tag_name("ConfigurationVariables"))
        .flat_map(|b| b.children())
        .filter(|n| n.has_tag_name("ConfigurationVariable"))
        .map(|n| {
            (
                n.attribute("name").unwrap_or_default().to_string(),
                n.text().unwrap_or_default().trim().to_string(),
            )
        })
        .collect()
}

/// Reads a configuration in XML (BLD-027); order is irrelevant, comments (a template's) are
/// skipped.
pub fn read_xml(text: &str) -> Result<Exchange, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("Configuration") {
        return Err("The file holds no Configuration".into());
    }
    Ok(Exchange {
        configurator: root.attribute("typical").unwrap_or_default().to_string(),
        values: variables(root),
        instances: root
            .children()
            .filter(|n| n.has_tag_name("TypicalInstance"))
            .map(|t| {
                (
                    t.attribute("name").unwrap_or_default().to_string(),
                    t.children()
                        .filter(|n| n.has_tag_name("Instance"))
                        .map(variables)
                        .collect(),
                )
            })
            .collect(),
    })
}

/// The configuration as the rows of a worksheet (BLD-026): A1 the configurator, then a row
/// per variable (name, value), then per instantiable element a header row (its name and the
/// variable names), a row per instance (its name and the values) and a blank row.
pub fn to_rows(x: &Exchange) -> Rows {
    let mut rows: Rows = vec![vec![x.configurator.clone()]];
    rows.extend(x.values.iter().map(|(n, v)| vec![n.clone(), v.clone()]));
    for (name, instances) in &x.instances {
        rows.push(Vec::new());
        let mut header = vec![name.clone()];
        let mut columns: Vec<String> = Vec::new();
        for i in instances {
            for (n, _) in i {
                if !columns.contains(n) {
                    columns.push(n.clone());
                }
            }
        }
        header.extend(columns.iter().cloned());
        rows.push(header);
        for i in instances {
            let mut row = vec![name.clone()];
            row.extend(columns.iter().map(|c| {
                i.iter()
                    .find(|(n, _)| n == c)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            }));
            rows.push(row);
        }
    }
    rows
}

/// Reads the rows of a configuration worksheet (BLD-026). A row whose first cell names one of
/// `instantiable` (by internal name) and that is not in a block starts an instance block;
/// the rows after it repeating that name are its instances, a blank row ends it. Other rows
/// are a variable and its value; rows without a name are skipped.
pub fn from_rows(rows: &Rows, instantiable: &[String]) -> Exchange {
    use seized_core::bld_exchange::internal_name;
    let cell =
        |r: &Vec<String>, k: usize| r.get(k).map(|c| c.trim().to_string()).unwrap_or_default();
    let mut x = Exchange {
        configurator: rows.first().map(|r| cell(r, 0)).unwrap_or_default(),
        ..Exchange::default()
    };
    let mut block: Option<(String, Vec<String>)> = None;
    for r in rows.iter().skip(1) {
        let first = cell(r, 0);
        if r.iter().all(|c| c.trim().is_empty()) {
            block = None;
            continue;
        }
        if let Some((name, columns)) = &block
            && internal_name(&first) == internal_name(name)
        {
            let values = columns
                .iter()
                .enumerate()
                .map(|(k, c)| (c.clone(), cell(r, k + 1)))
                .filter(|(c, _)| !c.is_empty())
                .collect();
            if let Some(last) = x.instances.last_mut() {
                last.1.push(values);
            }
            continue;
        }
        if instantiable.iter().any(|e| e == internal_name(&first)) {
            let columns: Vec<String> = (1..r.len()).map(|k| cell(r, k)).collect();
            x.instances.push((first.clone(), Vec::new()));
            block = Some((first, columns));
            continue;
        }
        block = None;
        if !first.is_empty() {
            x.values.push((first, cell(r, 1)));
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
        p.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    fn sample() -> Exchange {
        Exchange {
            configurator: "Line".into(),
            values: pairs(&[("Spannung {Voltage}", "400"), ("Site", "A & B")]),
            instances: vec![(
                "Motor".into(),
                vec![
                    pairs(&[("Name", "M1"), ("Power", "4")]),
                    pairs(&[("Name", "M2"), ("Power", "7")]),
                ],
            )],
        }
    }

    #[test]
    fn xml_round_trips_and_reads_a_template() {
        let x = sample();
        assert_eq!(read_xml(&write_xml(&x)).unwrap(), x);
        // A template's comments and empty entries.
        let t = "<?xml version=\"1.0\"?><Configuration typical=\"Line\"><ConfigurationVariables>\
                 <!-- Voltage, text: 230 | 400 --><ConfigurationVariable name=\"Voltage\"></ConfigurationVariable>\
                 </ConfigurationVariables></Configuration>";
        assert_eq!(read_xml(t).unwrap().values, pairs(&[("Voltage", "")]));
        assert!(read_xml("<Other/>").is_err());
    }

    #[test]
    fn a_worksheet_round_trips_through_a_workbook() {
        let x = sample();
        let bytes = crate::list_file::write_xlsx(&[("Configuration", to_rows(&x))]);
        let rows = crate::list_file::read_xlsx(&bytes).unwrap();
        assert_eq!(from_rows(&rows, &["Motor".into()]), x);
        // Order is irrelevant and a header may carry display names; a blank row ends a block.
        let rows: Rows = vec![
            vec!["".into()],
            vec!["Motoren {Motor}".into(), "Name".into()],
            vec!["Motoren {Motor}".into(), "M1".into()],
            vec![],
            vec!["Motor".into(), "M9".into()],
        ];
        let x = from_rows(&rows, &["Motor".into()]);
        assert_eq!(x.instances.len(), 2, "a second block");
        assert_eq!(x.instances[0].1, vec![pairs(&[("Name", "M1")])]);
    }
}
