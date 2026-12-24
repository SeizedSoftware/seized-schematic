//! Devices of production guidance (T12.19, ADR-0213; spec BLD-039, BLD-043, BLD-048): the
//! barcode scanner, label data for the printer vendor's software, workplaces with PINs and
//! their devices, and the wire-fabrication machine's CSV with its holders.

use serde::{Deserialize, Serialize};

use crate::prod_order::{ConnectionKind, Order, WorkStep};

/// What a scan did (BLD-043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scan {
    /// The items found, the one to open among them; the others hidden.
    Show { hits: Vec<usize>, selected: usize },
    /// The same code again: the full list back.
    Restore,
}

/// The barcode scanner's state (BLD-043): the code last scanned and the location shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scanner {
    last: Option<String>,
    at: usize,
}

impl Scanner {
    /// A scanned `code` on order `o` (BLD-043 AC): the components it finds by GTIN or part
    /// number, the first opened; the same code again restores the full list, unless it found
    /// several locations, which it steps through first.
    pub fn scan(&mut self, o: &Order, code: &str) -> Result<Scan, String> {
        let code = code.trim();
        let hits = crate::prod_work::search(o, code);
        if hits.is_empty() {
            self.last = None;
            return Err(format!("Nothing matches {code}"));
        }
        if self.last.as_deref() == Some(code) {
            if self.at + 1 < hits.len() {
                self.at += 1;
                return Ok(Scan::Show {
                    selected: hits[self.at],
                    hits,
                });
            }
            self.last = None;
            self.at = 0;
            return Ok(Scan::Restore);
        }
        self.last = Some(code.to_string());
        self.at = 0;
        Ok(Scan::Show {
            selected: hits[0],
            hits,
        })
    }
}

/// A connection property a label carries (BLD-039).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelField {
    Designation,
    From,
    To,
    Color,
    CrossSection,
    Cable,
}

/// What separates a label's fields (BLD-039): a default one or a character of the user's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Separator {
    Semicolon,
    Comma,
    Tab,
    Space,
    Custom(char),
}

impl Separator {
    fn as_char(self) -> char {
        match self {
            Separator::Semicolon => ';',
            Separator::Comma => ',',
            Separator::Tab => '\t',
            Separator::Space => ' ',
            Separator::Custom(c) => c,
        }
    }
}

/// The user's labelling settings (BLD-039). The font and the size are for the labels this
/// program draws itself, for a printer of the system: a label printer's software lays out its
/// own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LabelSettings {
    pub fields: Vec<LabelField>,
    pub separator: Separator,
    /// The font family; empty takes the built-in one.
    pub font: String,
    /// The height of the letters, mm.
    pub letters: f64,
    /// The width and height of a label, mm.
    pub label: (f64, f64),
}

impl Default for LabelSettings {
    fn default() -> Self {
        LabelSettings {
            fields: vec![LabelField::From, LabelField::To],
            separator: Separator::Semicolon,
            font: String::new(),
            letters: 2.5,
            label: (50.0, 12.0),
        }
    }
}

/// The labels of `count` that `range` names (BLD-039): numbers and ranges from 1, `1-3, 7`;
/// all of them when it is empty.
pub fn label_range(range: &str, count: usize) -> Result<Vec<usize>, String> {
    if range.trim().is_empty() {
        return Ok((0..count).collect());
    }
    let mut out = Vec::new();
    for part in range.split(',') {
        let number = |t: &str| {
            t.trim()
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=count).contains(n))
                .ok_or_else(|| format!("{}: give labels from 1 to {count}, as in 1-3, 7", t.trim()))
        };
        let (from, to) = match part.split_once('-') {
            Some((a, b)) => (number(a)?, number(b)?),
            None => (number(part)?, number(part)?),
        };
        if from > to {
            return Err(format!("{}: the range runs backwards", part.trim()));
        }
        out.extend(from - 1..to);
    }
    Ok(out)
}

/// The label data of items `indexes` of `step` (BLD-039 AC): a line per connection, its chosen
/// fields joined by the separator, for the printer vendor's software, which owns the layout; a
/// rail's or component's label is its tag (BLD-035, BLD-036).
pub fn label_data(
    o: &Order,
    step: WorkStep,
    indexes: &[usize],
    s: &LabelSettings,
) -> Result<String, String> {
    if step != WorkStep::Connections {
        return Ok(indexes
            .iter()
            .map(|index| {
                let r = crate::prod_work::ItemRef {
                    step,
                    index: *index,
                };
                format!("{}\n", crate::prod_notes::item_label(o, r))
            })
            .collect());
    }
    if s.fields.is_empty() {
        return Err("Choose what the labels carry".into());
    }
    if matches!(s.separator, Separator::Custom(c) if c.is_control() && c != '\t') {
        return Err("Choose a printable separator".into());
    }
    let sep = s.separator.as_char().to_string();
    let mut out = String::new();
    for k in indexes {
        let w = o
            .data
            .connections
            .get(*k)
            .ok_or_else(|| format!("The order has no connection {k}"))?;
        let line: Vec<&str> = s
            .fields
            .iter()
            .map(|f| match f {
                LabelField::Designation => w.designation.as_str(),
                LabelField::From => w.from.as_str(),
                LabelField::To => w.to.as_str(),
                LabelField::Color => w.color.as_str(),
                LabelField::CrossSection => w.cross_section.as_str(),
                LabelField::Cable => w.cable.as_str(),
            })
            .collect();
        out.push_str(&line.join(&sep));
        out.push('\n');
    }
    Ok(out)
}

/// A device's interface (BLD-048).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interface {
    Printer,
    WireFabrication,
}

/// A device of a workplace (BLD-048).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub interface: Interface,
    pub name: String,
    pub address: String,
}

/// Where a device takes its data (BLD-048).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Address {
    /// `name:9100`: over the network.
    Network(String),
    /// A folder its software watches.
    Folder(std::path::PathBuf),
}

impl Device {
    /// What the device's address means: a host and port, else a folder.
    pub fn address(&self) -> Result<Address, String> {
        let text = self.address.trim();
        if text.is_empty() {
            return Err(format!("{} has no address", self.name));
        }
        let network = text.rsplit_once(':').is_some_and(|(host, port)| {
            !host.is_empty() && !host.contains(['/', '\\']) && port.parse::<u16>().is_ok()
        });
        Ok(if network {
            Address::Network(text.to_string())
        } else {
            Address::Folder(text.into())
        })
    }
}

/// A workplace (BLD-048): an id of at most three digits, a name, a PIN of four digits when
/// PIN protection is on, and its devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workplace {
    pub id: u16,
    pub name: String,
    #[serde(default)]
    pub pin: String,
    #[serde(default)]
    pub devices: Vec<Device>,
}

/// The workplaces settings (BLD-048).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workplaces {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub pin_protection: bool,
    #[serde(default)]
    pub list: Vec<Workplace>,
}

impl Workplaces {
    /// Refuses workplaces that break BLD-048: ids beyond three digits or twice, PINs other
    /// than four digits or twice. A missing PIN under protection is allowed (it blocks the
    /// sign-in until set).
    pub fn check(&self) -> Result<(), String> {
        let mut ids = std::collections::BTreeSet::new();
        let mut pins = std::collections::BTreeSet::new();
        for w in &self.list {
            if w.id > 999 {
                return Err(format!(
                    "Workplace {}: an id has at most three digits",
                    w.id
                ));
            }
            if !ids.insert(w.id) {
                return Err(format!("Two workplaces have the id {}", w.id));
            }
            if w.name.trim().is_empty() {
                return Err(format!("Workplace {}: name it", w.id));
            }
            if !w.pin.is_empty() {
                if w.pin.len() != 4 || !w.pin.chars().all(|c| c.is_ascii_digit()) {
                    return Err(format!("Workplace {}: a PIN has four digits", w.id));
                }
                if !pins.insert(w.pin.clone()) {
                    return Err(format!(
                        "Workplace {}: another workplace has this PIN",
                        w.id
                    ));
                }
            }
        }
        Ok(())
    }

    /// The workplaces lacking the PIN protection needs (BLD-048: flagged).
    pub fn lacking_pins(&self) -> Vec<u16> {
        if !self.pin_protection {
            return Vec::new();
        }
        self.list
            .iter()
            .filter(|w| w.pin.is_empty())
            .map(|w| w.id)
            .collect()
    }

    /// Signs in at workplace `id` with `pin` (BLD-048 AC): with PIN protection on, only with
    /// its PIN, and not at all while it has none.
    pub fn sign_in(&self, id: u16, pin: &str) -> Result<&Workplace, String> {
        if !self.enabled {
            return Err("Workplaces are switched off".into());
        }
        let w = self
            .list
            .iter()
            .find(|w| w.id == id)
            .ok_or_else(|| format!("There is no workplace {id}"))?;
        if self.pin_protection {
            if w.pin.is_empty() {
                return Err(format!("{}: set its PIN before signing in", w.name));
            }
            if w.pin != pin {
                return Err("The PIN is wrong".into());
            }
        }
        Ok(w)
    }
}

/// A sign-in at a workplace (BLD-048).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignIn {
    pub id: u16,
    #[serde(default)]
    pub pin: String,
}

/// A workplace as answered on sign-in: its PIN stays on the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedIn {
    pub id: u16,
    pub name: String,
    pub devices: Vec<Device>,
}

impl From<&Workplace> for SignedIn {
    fn from(w: &Workplace) -> Self {
        SignedIn {
            id: w.id,
            name: w.name.clone(),
            devices: w.devices.clone(),
        }
    }
}

/// The wires of connections `indexes` for a wire-fabrication machine (BLD-048): a header and
/// a line per wire, separated by semicolons. Cables are not fabricated.
pub fn machine_data(o: &Order, indexes: &[usize]) -> Result<String, String> {
    const EXTRA: [&str; 5] = [
        "Length",
        "Stripping length source",
        "Stripping length target",
        "Wire termination source",
        "Wire termination target",
    ];
    let cell = |t: &str| {
        if t.contains([';', '"', '\n', '\r']) {
            format!("\"{}\"", t.replace('"', "\"\""))
        } else {
            t.to_string()
        }
    };
    let mut out = format!(
        "Wire;Source;Target;Colour;Cross-section;{}\n",
        EXTRA.join(";")
    );
    let mut wires = 0;
    for w in indexes
        .iter()
        .filter_map(|k| o.data.connections.get(*k))
        .filter(|w| w.kind == ConnectionKind::Wire)
    {
        let line: Vec<String> = [&w.designation, &w.from, &w.to, &w.color, &w.cross_section]
            .into_iter()
            .map(|t| cell(t))
            .chain(
                EXTRA
                    .iter()
                    .map(|k| cell(w.extra.get(*k).map_or("", String::as_str))),
            )
            .collect();
        out.push_str(&line.join(";"));
        out.push('\n');
        wires += 1;
    }
    if wires == 0 {
        return Err(format!("{}: there is no wire to fabricate", o.name));
    }
    Ok(out)
}

/// The wire-fabrication machine's CSV sent for an order (BLD-048).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineFile {
    pub csv: String,
}

/// The most holders the wire-fabrication machine takes per order (BLD-048).
pub const MAX_HOLDERS: usize = 13;

/// What a machine CSV did to an order (BLD-048).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolderResult {
    /// Connections given a holder.
    pub assigned: usize,
    /// Wires of the file the order does not have.
    pub unknown: Vec<String>,
    /// The holders used, in order.
    pub holders: Vec<String>,
}

/// Reads the wire-fabrication machine's CSV into order `o` (BLD-048): lines `wire;holder`
/// (a header line is skipped), the wire named by its designation or as `source - target`;
/// each connection found gets its holder. Cables are not fabricated; more than 13 holders are
/// refused and nothing changes then.
pub fn read_machine_csv(o: &mut Order, text: &str) -> Result<HolderResult, String> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut cells = line.split([';', ',']).map(str::trim);
        let (wire, holder) = (cells.next().unwrap_or(""), cells.next().unwrap_or(""));
        if n == 0 && wire.eq_ignore_ascii_case("wire") {
            continue;
        }
        if wire.is_empty() || holder.is_empty() {
            return Err(format!("Line {}: give the wire and its holder", n + 1));
        }
        pairs.push((wire.to_string(), holder.to_string()));
    }
    let mut holders: Vec<String> = Vec::new();
    for (_, h) in &pairs {
        if !holders.contains(h) {
            holders.push(h.clone());
        }
    }
    let mut existing: Vec<String> = o
        .data
        .connections
        .iter()
        .map(|w| w.holder.clone())
        .filter(|h| !h.is_empty())
        .collect();
    existing.extend(holders.iter().cloned());
    existing.sort();
    existing.dedup();
    if existing.len() > MAX_HOLDERS {
        return Err(format!(
            "The machine takes at most {MAX_HOLDERS} holders per order, not {}",
            existing.len()
        ));
    }
    let mut result = HolderResult {
        holders,
        ..HolderResult::default()
    };
    for (wire, holder) in pairs {
        let found = o.data.connections.iter_mut().find(|w| {
            w.kind != ConnectionKind::Cable
                && (w.designation == wire
                    || format!("{} - {}", w.from, w.to) == wire
                    || format!("{} - {}", w.to, w.from) == wire)
        });
        match found {
            Some(w) => {
                w.holder = holder;
                result.assigned += 1;
            }
            None => result.unknown.push(wire),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prod_order::{from_rows, template};
    use std::collections::BTreeMap;

    fn order() -> Order {
        let mut rows = template();
        let mut extra = rows[4].clone();
        extra[1] = "W2".into();
        extra[6] = "-K1:A2".into();
        extra[7] = "-X1:2".into();
        rows.push(extra);
        let mut part = rows[3].clone();
        part[1] = "-K2".into();
        rows.push(part);
        Order {
            id: "o".into(),
            name: "Cabinet 1".into(),
            workplaces: Vec::new(),
            created: 0,
            edited: 0,
            in_use_by: None,
            check_mode: false,
            data: from_rows(&rows).unwrap(),
            modification_mode: false,
            modifications: Vec::new(),
            steps: BTreeMap::new(),
            locks: BTreeMap::new(),
            groups: Default::default(),
            history: Vec::new(),
            instructions: Vec::new(),
            comments: Vec::new(),
            tags: BTreeMap::new(),
            activity: Vec::new(),
            people: Default::default(),
        }
    }

    #[test]
    fn scanning_a_code_twice_restores_the_list() {
        // BLD-043 AC; a code found twice steps through both first.
        let o = order();
        let mut s = Scanner::default();
        assert_eq!(
            s.scan(&o, "CON-9A").unwrap(),
            Scan::Show {
                hits: vec![0, 1],
                selected: 0
            }
        );
        assert_eq!(
            s.scan(&o, "CON-9A").unwrap(),
            Scan::Show {
                hits: vec![0, 1],
                selected: 1
            }
        );
        assert_eq!(s.scan(&o, "CON-9A").unwrap(), Scan::Restore);
        assert!(s.scan(&o, "nothing").is_err());
        let one = s.scan(&o, "-K2").unwrap();
        assert_eq!(
            one,
            Scan::Show {
                hits: vec![1],
                selected: 1
            }
        );
        assert_eq!(s.scan(&o, "-K2").unwrap(), Scan::Restore);
    }

    #[test]
    fn the_chosen_separator_stands_between_label_fields() {
        // BLD-039 AC.
        let o = order();
        let s = LabelSettings {
            fields: vec![LabelField::Designation, LabelField::From, LabelField::To],
            separator: Separator::Custom('|'),
            ..LabelSettings::default()
        };
        assert_eq!(
            label_data(&o, WorkStep::Connections, &[0, 1], &s).unwrap(),
            "W1|-K1:A1|-X1:1\nW2|-K1:A2|-X1:2\n"
        );
        let tab = LabelSettings {
            separator: Separator::Tab,
            ..s.clone()
        };
        assert_eq!(
            label_data(&o, WorkStep::Connections, &[0], &tab).unwrap(),
            "W1\t-K1:A1\t-X1:1\n"
        );
        assert!(label_data(&o, WorkStep::Connections, &[9], &s).is_err());
        assert!(
            label_data(
                &o,
                WorkStep::Connections,
                &[0],
                &LabelSettings {
                    fields: vec![],
                    ..s
                }
            )
            .is_err()
        );
    }

    #[test]
    fn a_range_picks_labels() {
        // BLD-039: page range.
        assert_eq!(label_range("", 3).unwrap(), [0, 1, 2]);
        assert_eq!(label_range("1-2, 4", 4).unwrap(), [0, 1, 3]);
        for bad in ["0", "5", "3-1", "x", "1,"] {
            assert!(label_range(bad, 4).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_address_is_a_network_device_or_a_folder() {
        let at = |a: &str| {
            Device {
                interface: Interface::Printer,
                name: "P".into(),
                address: a.into(),
            }
            .address()
        };
        let net = |a: &str| Ok(Address::Network(a.into()));
        let folder = |a: &str| Ok(Address::Folder(a.into()));
        assert_eq!(at("printer-1:9100"), net("printer-1:9100"));
        assert_eq!(at("[::1]:9100"), net("[::1]:9100"));
        for f in [
            "/srv/labels",
            "C:\\labels",
            "\\\\server\\labels",
            "C:/labels:1",
        ] {
            assert_eq!(at(f), folder(f));
        }
        assert!(at(" ").is_err());
    }

    #[test]
    fn a_machine_gets_the_wires_and_no_cables() {
        // BLD-048.
        let mut o = order();
        o.data.connections[0].from = "-K1;x".into();
        o.data.connections[0]
            .extra
            .insert("Length".into(), "420".into());
        o.data.connections[1].kind = ConnectionKind::Cable;
        let text = machine_data(&o, &[0, 1]).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].starts_with("W1;\"-K1;x\";-X1:1;"), "{}", lines[1]);
        assert!(lines[1].ends_with(";420;;;;"), "{}", lines[1]);
        assert!(machine_data(&o, &[1]).is_err());
    }

    #[test]
    fn a_pin_protected_workplace_needs_its_pin() {
        // BLD-048 AC.
        let mut w = Workplaces {
            enabled: true,
            pin_protection: true,
            list: vec![
                Workplace {
                    id: 1,
                    name: "Bench 1".into(),
                    pin: "1234".into(),
                    devices: vec![],
                },
                Workplace {
                    id: 2,
                    name: "Bench 2".into(),
                    pin: String::new(),
                    devices: vec![],
                },
            ],
        };
        w.check().unwrap();
        assert_eq!(w.lacking_pins(), [2]);
        assert!(w.sign_in(2, "").unwrap_err().contains("PIN"), "no PIN yet");
        assert!(w.sign_in(1, "0000").is_err());
        assert_eq!(w.sign_in(1, "1234").unwrap().name, "Bench 1");
        w.pin_protection = false;
        assert!(w.sign_in(2, "").is_ok());
        w.list[1].pin = "1234".into();
        assert!(w.check().is_err(), "PINs are unique");
        w.list[1].pin = "12a4".into();
        assert!(w.check().is_err());
        w.list[1].pin.clear();
        w.list[1].id = 1000;
        assert!(w.check().is_err());
    }

    #[test]
    fn the_machine_csv_gives_holders() {
        // BLD-048: holders from the machine's file, at most 13.
        let mut o = order();
        let r = read_machine_csv(&mut o, "Wire;Holder\nW1;H1\n-K1:A2 - -X1:2;H2\nW9;H3\n").unwrap();
        assert_eq!(r.assigned, 2);
        assert_eq!(r.unknown, ["W9"]);
        assert_eq!(o.data.connections[1].holder, "H2");
        let many: String = (0..14).map(|k| format!("W1;H{k}\n")).collect();
        assert!(read_machine_csv(&mut o, &many).unwrap_err().contains("13"));
        assert_eq!(o.data.connections[0].holder, "H1", "nothing changed");
        assert!(read_machine_csv(&mut o, "W1\n").is_err());
    }
}
