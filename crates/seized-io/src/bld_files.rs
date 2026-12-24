//! Configuration files of the project generator (T12.7; spec BLD-026, BLD-027): the XML and
//! XLSX forms of a [`seized_core::bld_exchange::Exchange`].

use seized_core::bld::Content;
use seized_core::bld_exchange::{Block, Entries, Exchange, Instances, instantiable};

use crate::list_file::{Rows, xml_escape};

/// The configuration in XML (BLD-027): `Configuration` naming the configurator, a
/// `ConfigurationVariables` block, and a `TypicalInstance` per instantiable element with an
/// `Instance` per instance, which holds the same for the elements inside it.
pub fn write_xml(x: &Exchange) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Configuration typical=\"{}\">\n",
        xml_escape(&x.configurator)
    );
    write_block(&x.values, &x.instances, "  ", &mut out);
    out.push_str("</Configuration>\n");
    out
}

fn write_block(values: &Entries, instances: &[(String, Vec<Block>)], pad: &str, out: &mut String) {
    out.push_str(&format!("{pad}<ConfigurationVariables>\n"));
    for (n, v) in values {
        out.push_str(&format!(
            "{pad}  <ConfigurationVariable name=\"{}\">{}</ConfigurationVariable>\n",
            xml_escape(n),
            xml_escape(v)
        ));
    }
    out.push_str(&format!("{pad}</ConfigurationVariables>\n"));
    for (name, blocks) in instances {
        out.push_str(&format!(
            "{pad}<TypicalInstance name=\"{}\">\n",
            xml_escape(name)
        ));
        for b in blocks {
            out.push_str(&format!("{pad}  <Instance>\n"));
            write_block(&b.values, &b.instances, &format!("{pad}    "), out);
            out.push_str(&format!("{pad}  </Instance>\n"));
        }
        out.push_str(&format!("{pad}</TypicalInstance>\n"));
    }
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
    // Deeper than a library nests, and what a file from outside may ask of the stack.
    let deep = |n: roxmltree::Node<'_, '_>| n.ancestors().nth(200).is_some();
    if root.descendants().any(deep) {
        return Err("The file nests too deep".into());
    }
    Ok(Exchange {
        configurator: root.attribute("typical").unwrap_or_default().to_string(),
        values: variables(root),
        instances: blocks(root),
    })
}

/// Reads configuration file `name` (BLD-026, BLD-027), XML or XLSX by its extension, for
/// `configurator` of library content `c`, or the one the file names.
pub fn read(
    c: &Content,
    configurator: Option<&str>,
    name: &str,
    bytes: &[u8],
) -> Result<Exchange, String> {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    if ext.eq_ignore_ascii_case("xml") {
        read_xml(&String::from_utf8_lossy(bytes))
    } else if ext.eq_ignore_ascii_case("xlsx") {
        let rows = crate::list_file::read_small_xlsx(bytes)?;
        let first = rows.first().and_then(|r| r.first());
        let named = first.map_or("", |c| c.trim());
        let known = instantiable(c, configurator.unwrap_or(named));
        Ok(from_rows(&rows, &known))
    } else {
        Err("give an .xml or .xlsx file".into())
    }
}

/// Configuration `x` as a file, in XML or as a workbook.
pub fn write(x: &Exchange, xml: bool) -> Vec<u8> {
    if xml {
        write_xml(x).into_bytes()
    } else {
        crate::list_file::write_xlsx(&[("Configuration", to_rows(x))])
    }
}

fn blocks(node: roxmltree::Node<'_, '_>) -> Instances {
    node.children()
        .filter(|n| n.has_tag_name("TypicalInstance"))
        .map(|t| {
            let instances = t.children().filter(|n| n.has_tag_name("Instance"));
            (
                t.attribute("name").unwrap_or_default().to_string(),
                instances
                    .map(|i| Block {
                        values: variables(i),
                        instances: blocks(i),
                    })
                    .collect(),
            )
        })
        .collect()
}

/// The configuration as the rows of a worksheet (BLD-026): A1 the configurator, then a row
/// per variable (name, value), then per instantiable element a header row (its name and the
/// variable names), a row per instance (its name and the values) and a blank row. An element
/// inside an instance goes by its path: `Rack#2/Module` is the second rack's modules.
pub fn to_rows(x: &Exchange) -> Rows {
    let mut rows: Rows = vec![vec![x.configurator.clone()]];
    rows.extend(x.values.iter().map(|(n, v)| vec![n.clone(), v.clone()]));
    block_rows(&x.instances, "", &mut rows);
    rows
}

fn block_rows(instances: &[(String, Vec<Block>)], inside: &str, rows: &mut Rows) {
    for (name, blocks) in instances {
        let label = format!("{inside}{name}");
        rows.push(Vec::new());
        let mut columns: Vec<String> = Vec::new();
        for (n, _) in blocks.iter().flat_map(|b| &b.values) {
            if !columns.contains(n) {
                columns.push(n.clone());
            }
        }
        let mut header = vec![label.clone()];
        header.extend(columns.iter().cloned());
        rows.push(header);
        for b in blocks {
            let mut row = vec![label.clone()];
            row.extend(columns.iter().map(|c| {
                b.values
                    .iter()
                    .find(|(n, _)| n == c)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            }));
            rows.push(row);
        }
        for (k, b) in blocks.iter().enumerate() {
            block_rows(&b.instances, &format!("{label}#{}/", k + 1), rows);
        }
    }
}

/// The instances the block labelled `label` goes to: the file's own, or those of the
/// instance a path like `Rack#2/Module` names, of the last block with that name.
fn block_home<'a>(
    mut home: &'a mut Instances,
    label: &'a str,
) -> (Option<&'a mut Instances>, &'a str) {
    use seized_core::bld_exchange::internal_name;
    let mut rest = label;
    while let Some((element, k, below)) = rest.split_once('#').and_then(|(e, r)| {
        let (k, below) = r.split_once('/')?;
        Some((e, k.parse::<usize>().ok()?, below))
    }) {
        let found = home
            .iter_mut()
            .rev()
            .find(|(n, _)| internal_name(n) == internal_name(element))
            .and_then(|(_, b)| b.get_mut(k.wrapping_sub(1)));
        match found {
            Some(b) => home = &mut b.instances,
            None => return (None, below),
        }
        rest = below;
    }
    (Some(home), rest)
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
            let last = block_home(&mut x.instances, &first).0;
            if let Some((_, blocks)) = last.and_then(|home| home.last_mut()) {
                blocks.push(Block {
                    values,
                    instances: Vec::new(),
                });
            }
            continue;
        }
        let element = first.rsplit_once('/').map_or(first.as_str(), |(_, e)| e);
        let known = |n: &str| instantiable.iter().any(|e| e == internal_name(n));
        if known(&first) || known(element) {
            let columns: Vec<String> = (1..r.len()).map(|k| cell(r, k)).collect();
            if let (Some(home), name) = block_home(&mut x.instances, &first) {
                home.push((name.to_string(), Vec::new()));
            }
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

    fn block(p: &[(&str, &str)]) -> Block {
        Block {
            values: pairs(p),
            instances: Vec::new(),
        }
    }

    fn sample() -> Exchange {
        Exchange {
            configurator: "Line".into(),
            values: pairs(&[("Spannung {Voltage}", "400"), ("Site", "A & B")]),
            instances: vec![(
                "Motor".into(),
                vec![
                    block(&[("Name", "M1"), ("Power", "4")]),
                    Block {
                        instances: vec![(
                            "Sensor".into(),
                            vec![block(&[("Tag", "B1")]), block(&[("Tag", "B2")])],
                        )],
                        ..block(&[("Name", "M2"), ("Power", "7")])
                    },
                ],
            )],
        }
    }

    #[test]
    fn a_file_that_nests_without_end_is_refused() {
        let (open, close) = (
            "<TypicalInstance><Instance>",
            "</Instance></TypicalInstance>",
        );
        let deep = |n: usize| {
            let (a, b) = (open.repeat(n), close.repeat(n));
            read_xml(&format!("<Configuration>{a}{b}</Configuration>"))
        };
        assert!(deep(60).is_ok());
        assert_eq!(deep(20_000).unwrap_err(), "The file nests too deep");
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
        assert_eq!(from_rows(&rows, &["Motor".into(), "Sensor".into()]), x);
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
        assert_eq!(x.instances[0].1, vec![block(&[("Name", "M1")])]);
    }
}
