//! Wire fabrication files (T8.10, ADR-0122, ADR-0137; spec RTE-033, RTE-035, RTE-036,
//! RTE-039, RTE-041): the generic wires parts list in its character set, the machines' files
//! with the same columns and the machine data after them, and the removal list.

use seized_core::wirefab::{Charset, HEADERS, Machine, Removal, Scheme, Wire};
use seized_core::wirefab_machine::{self, Label, WireRow};

/// The column that says whether a wire is printed with an endless text (RTE-040).
const CONTINUOUS: &str = "Continuous text";

fn yes(b: bool) -> String {
    if b { "1" } else { "0" }.to_string()
}

/// The bytes of the generic wires parts list (RTE-033): tab-separated with a header row,
/// in the scheme's character set (RTE-035).
pub fn generic_list(scheme: &Scheme, rows: &[Wire]) -> Vec<u8> {
    let mut text = HEADERS.join("\t");
    text.push('\t');
    text.push_str(CONTINUOUS);
    text.push_str("\r\n");
    for w in rows {
        // A tab or line break inside a value would break the row.
        let cols: Vec<String> = w
            .columns(scheme)
            .iter()
            .map(|c| c.replace(['\t', '\r', '\n'], " "))
            .chain([yes(scheme.is_continuous(w))])
            .collect();
        text.push_str(&cols.join("\t"));
        text.push_str("\r\n");
    }
    encode(&text, scheme.charset)
}

/// `text` in `charset`: ANSI is Windows-1252, ASCII replaces what it cannot hold with `?`,
/// Unicode is UTF-16LE with a byte order mark.
pub fn encode(text: &str, charset: Charset) -> Vec<u8> {
    match charset {
        Charset::Ansi => encoding_rs::WINDOWS_1252.encode(text).0.into_owned(),
        Charset::Ascii => text
            .chars()
            .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
            .collect(),
        Charset::Unicode => {
            let mut out = vec![0xFF, 0xFE];
            for u in text.encode_utf16() {
                out.extend_from_slice(&u.to_le_bytes());
            }
            out
        }
    }
}

/// The columns a machine file writes after the generic ones (ADR-0137): the ends' dual
/// sleeves and machine commands (RTE-005, RTE-036), and the machine's labels (RTE-039).
fn extra_headers(machine: Machine) -> Vec<&'static str> {
    let mut h = vec![
        "Dual sleeve source",
        "Dual sleeve target",
        "Machine command source",
        "Machine command target",
    ];
    match machine {
        Machine::RittalWt => h.extend([
            "Print text source",
            "Print text target",
            "Print text center",
        ]),
        Machine::KomaxZeta => h.extend([
            "Processing source",
            "Processing target",
            "WireKey",
            "Labels",
            "FontKey",
            CONTINUOUS,
            "Text spacing",
            "Marker tube source",
            "Marker tube target",
            "TubeKey",
            "Marker tube text size",
            "Marker tube layout",
            "Hose length",
        ]),
        Machine::CadCabel => h.extend(["CadCabel wire type", "CadCabel cable code", CONTINUOUS]),
        _ => h.push(CONTINUOUS),
    }
    h
}

fn extra_columns(scheme: &Scheme, w: &Wire) -> Vec<String> {
    let directions = &scheme.direction_texts;
    let labeling = &scheme.labeling;
    let row = wirefab_machine::wire_row(&scheme.wires, w);
    let key = |f: fn(&WireRow) -> &String| row.map_or(String::new(), |r| f(r).clone());
    let mut out = vec![
        yes(w.dual_sleeve_source),
        yes(w.dual_sleeve_target),
        w.command_source.clone(),
        w.command_target.clone(),
    ];
    match scheme.machine {
        Machine::RittalWt => out.extend(labeling.wt_texts(w, directions)),
        Machine::KomaxZeta => {
            for (termination, part, stripping) in [
                (
                    &w.termination_source,
                    &w.termination_part_source,
                    w.stripping_source,
                ),
                (
                    &w.termination_target,
                    &w.termination_part_target,
                    w.stripping_target,
                ),
            ] {
                let rows = &scheme.komax;
                let of =
                    wirefab_machine::komax_commands(rows, termination, part, w.area, stripping);
                out.push(of.join("|"));
            }
            // Each text as end:text@distance/rotation, end S or T.
            let labels = labeling.komax_labels(w, directions);
            let label = |l: &Label| {
                let end = if l.at_target { "T" } else { "S" };
                format!("{end}:{}@{}/{}", l.text, l.distance, l.rotation)
            };
            let labels: Vec<String> = labels.iter().map(label).collect();
            let continuous = labeling.continuous_label(w, directions);
            let (text, spacing) =
                continuous.map_or(Default::default(), |(t, s)| (t, s.to_string()));
            let tubes = labeling.tube_texts(w, directions);
            let hose = wirefab_machine::parse_mm(&labeling.hose_length).filter(|_| tubes.is_some());
            let [source, target] = tubes.unwrap_or_default().map(|lines| {
                let used: Vec<String> = lines.into_iter().filter(|l| !l.is_empty()).collect();
                used.join("|")
            });
            out.extend([key(|r| &r.wire_key), labels.join("|"), key(|r| &r.font_key)]);
            out.extend([text, spacing, source, target]);
            out.push(key(|r| &r.tube_key));
            out.push(row.map_or(String::new(), |r| r.tube_text_size.to_string()));
            out.push(key(|r| &r.layout));
            out.push(hose.map_or(String::new(), |l| l.to_string()));
        }
        Machine::CadCabel => {
            out.extend([key(|r| &r.wire_type), key(|r| &r.cable_code)]);
            out.push(yes(scheme.is_continuous(w)));
        }
        _ => out.push(yes(scheme.is_continuous(w))),
    }
    out
}

/// The bytes of a machine's file (ADR-0122, ADR-0137): the generic columns and the machine
/// data, semicolon-separated in UTF-8, the machine named in a first comment line. The
/// machines' native formats are not written (KNOWN-GAPS).
pub fn machine_file(scheme: &Scheme, rows: &[Wire]) -> Vec<u8> {
    if scheme.machine == Machine::Generic {
        return generic_list(scheme, rows);
    }
    let mut headers: Vec<&str> = HEADERS.to_vec();
    headers.extend(extra_headers(scheme.machine));
    let mut text = format!("# {}\n{}\n", scheme.machine.label(), headers.join(";"));
    for w in rows {
        let cols: Vec<String> = w
            .columns(scheme)
            .into_iter()
            .chain(extra_columns(scheme, w))
            .map(|c| {
                if c.contains([';', '"', '\n']) {
                    format!("\"{}\"", c.replace('"', "\"\"").replace('\n', " "))
                } else {
                    c
                }
            })
            .collect();
        text.push_str(&cols.join(";"));
        text.push('\n');
    }
    text.into_bytes()
}

/// The removal list (RTE-041): tab-delimited Unicode text, the machine and the exported
/// columns but the number, and whether the connection was deleted or its length changed.
pub fn removal_list(rows: &[Removal]) -> Vec<u8> {
    let mut text = ["Machine", "Removal"]
        .into_iter()
        .chain(HEADERS[1..].iter().copied())
        .collect::<Vec<_>>()
        .join("\t");
    text.push_str("\r\n");
    for r in rows {
        let cols: Vec<String> = [
            r.machine.label().to_string(),
            if r.deleted {
                "Deleted"
            } else {
                "Length changed"
            }
            .to_string(),
        ]
        .into_iter()
        .chain(r.columns.iter().map(|c| c.replace(['\t', '\r', '\n'], " ")))
        .collect();
        text.push_str(&cols.join("\t"));
        text.push_str("\r\n");
    }
    encode(&text, Charset::Unicode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::object::ObjectId;

    fn wire(n: usize, color: &str) -> Wire {
        Wire {
            connection: ObjectId::new(),
            number: n,
            color: color.into(),
            cross_section: "1.5".into(),
            area: Some(1.5),
            stripping_source: None,
            stripping_target: None,
            part: String::new(),
            termination_part_source: String::new(),
            termination_part_target: String::new(),
            source: "-K1".into(),
            source_point: "A1".into(),
            target: "-K2".into(),
            target_point: "13".into(),
            length: 455.0,
            termination_source: "Crimp".into(),
            termination_target: String::new(),
            direction_source: String::new(),
            direction_target: String::new(),
            bundle: "1".into(),
            designation: "W1".into(),
            track: "Wire duct;Wire duct".into(),
            space: None,
            dual_sleeve_source: true,
            dual_sleeve_target: false,
            command_source: "CRIMP 1".into(),
            command_target: String::new(),
        }
    }

    #[test]
    fn the_generic_list_has_a_header_and_numbered_rows_in_its_charset() {
        let rows = [wire(1, "BK"), wire(2, "Grün")];
        let mut scheme = Scheme::shipped(Machine::Generic);
        let ansi = generic_list(&scheme, &rows);
        let text = encoding_rs::WINDOWS_1252.decode(&ansi).0.into_owned();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("No.\tColour/number"));
        assert!(lines[1].starts_with("1\tBK\t1.5\t-K1\tA1\t-K2\t13\t455\tCrimp"));
        assert!(lines[2].starts_with("2\tGrün"));
        assert_eq!(lines[1].split('\t').count(), HEADERS.len() + 1);
        scheme.charset = Charset::Ascii;
        assert!(generic_list(&scheme, &rows).contains(&b'?'));
        scheme.charset = Charset::Unicode;
        assert_eq!(&generic_list(&scheme, &rows)[..2], &[0xFF, 0xFE]);
    }

    #[test]
    fn the_scheme_names_directions_converts_awg_and_marks_continuous_texts() {
        // RTE-034, RTE-040: the user's text for a direction before the program's, 18 AWG as
        // 0.823 mm² or as it is, the endless text from a wire length on.
        let mut w = wire(1, "BK");
        w.cross_section = "18AWG".into();
        w.area = Some(0.823);
        w.direction_source = "Up".into();
        w.direction_target = "Left".into();
        let mut scheme = Scheme::shipped(Machine::Generic);
        scheme.direction_texts[0] = "TOP".into();
        let mut scheme = scheme.with_directions(["oben", "unten", "links", "rechts"]);
        let row = |s: &Scheme| {
            let text = String::from_utf8(generic_list(s, std::slice::from_ref(&w))).unwrap();
            let line = text.lines().nth(1).unwrap();
            line.split('\t').map(str::to_string).collect::<Vec<_>>()
        };
        let got = row(&scheme);
        assert_eq!((&*got[2], &*got[10], &*got[11]), ("0.823", "TOP", "links"));
        assert_eq!(got[15], "1", "no length: every wire");
        scheme.keep_awg = true;
        scheme.continuous_from = Some(500.0);
        let got = row(&scheme);
        assert_eq!((&*got[2], &*got[15]), ("18AWG", "0"));
    }

    #[test]
    fn machine_files_quote_separators() {
        let mut w = wire(1, "BK");
        w.designation = "a;b".into();
        let mut scheme = Scheme::shipped(Machine::KomaxZeta);
        scheme.labeling.print = true;
        scheme.labeling.start = vec![seized_core::wirefab_machine::EndText {
            elements: vec![seized_core::wirefab_machine::Element::SourceDt],
            distance: "15".into(),
        }];
        let text = String::from_utf8(machine_file(&scheme, &[w])).unwrap();
        assert!(text.starts_with("# Komax Zeta\n"));
        assert!(text.contains("\"a;b\""));
        // RTE-036, RTE-039: the dual sleeve, the command and the label after the columns.
        let row = text.lines().nth(2).unwrap();
        let head: Vec<&str> = text.lines().nth(1).unwrap().split(';').collect();
        assert!(row.contains(";1;0;CRIMP 1;;"), "{row}");
        let cells: Vec<&str> = row.split(';').collect();
        let labels = head.iter().position(|h| *h == "Labels").unwrap();
        // Two more: the quoted designation and route hold a semicolon each.
        assert_eq!(cells[labels + 2], "S:-K1@15/0", "{row}");
        assert_eq!(cells.len(), head.len() + 2);
    }

    #[test]
    fn the_removal_list_is_unicode_with_a_header() {
        // RTE-041: tab-delimited Unicode text.
        let rows = [Removal {
            machine: Machine::Generic,
            columns: vec!["BK".into(), "1.5".into()],
            deleted: true,
        }];
        let bytes = removal_list(&rows);
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        assert!(text.starts_with("Machine\tRemoval\tColour/number"));
        assert!(text.contains("General wires parts list\tDeleted\tBK\t1.5"));
    }
}
