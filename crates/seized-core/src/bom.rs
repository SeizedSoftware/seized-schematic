//! The bill of materials (T5.26, ADR-0068; spec PDAT-023 to PDAT-031): the project's
//! current parts data, read from the document every time, as the bill of materials
//! navigator and the part-based reports see it.
//!
//! An entry is one part reference with its device, or a device without parts, or a project
//! part, or a part a connection carries (PDAT-030). Each falls in a category the project's
//! settings include or leave out (PDAT-029); "combine parts of a device" makes one entry of
//! a device's references of one part. Editing works on the part references themselves:
//! exchanging (PDAT-028), adding project parts (PDAT-027) and renumbering item numbers
//! (PDAT-031).

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::function_definitions::ReportRole;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::value::Value;

/// On a part reference: its bill-of-materials group (PDAT-024).
pub const GROUP_KEY: &str = "part_ref.bill_of_materials_group";
/// On a part reference: its item number (PDAT-031).
pub const ITEM_NUMBER_KEY: &str = "part_ref.item_number";
/// On a function: the item numbers of its parts, joined (PDAT-031; derived).
pub const ITEM_NUMBER_LIST_KEY: &str = "item_number_list";
/// The origin of a project part added in the bill of materials (PDAT-027).
pub const ADDED: &str = "added";

/// What an entry is, for what the bill of materials includes (PDAT-029).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    DeviceWithoutPart,
    TerminalStrip,
    Terminal,
    Cable,
    Plug,
    Pin,
    Busbar,
    BusbarConnectionPoint,
    Connection,
    PrePlanning,
    Other,
}

impl Category {
    pub const ALL: [Category; 11] = [
        Category::DeviceWithoutPart,
        Category::TerminalStrip,
        Category::Terminal,
        Category::Cable,
        Category::Plug,
        Category::Pin,
        Category::Busbar,
        Category::BusbarConnectionPoint,
        Category::Connection,
        Category::PrePlanning,
        Category::Other,
    ];

    /// The category's stable name in exchanged files (PDAT-032).
    pub fn key(self) -> &'static str {
        self.setting()
            .strip_prefix("project.bom.include_")
            .expect("every category setting has the prefix")
    }

    /// The project setting including the category.
    pub fn setting(self) -> &'static str {
        match self {
            Category::DeviceWithoutPart => "project.bom.include_devices_without_part",
            Category::TerminalStrip => "project.bom.include_terminal_strip_parts",
            Category::Terminal => "project.bom.include_terminal_parts",
            Category::Cable => "project.bom.include_cable_parts",
            Category::Plug => "project.bom.include_plug_parts",
            Category::Pin => "project.bom.include_pin_parts",
            Category::Busbar => "project.bom.include_busbar_parts",
            Category::BusbarConnectionPoint => "project.bom.include_busbar_connection_point_parts",
            Category::Connection => "project.bom.include_connection_parts",
            Category::PrePlanning => "project.bom.include_pre_planning_parts",
            Category::Other => "project.bom.include_other_parts",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Category::DeviceWithoutPart => "Devices without part number",
            Category::TerminalStrip => "Terminal strip parts",
            Category::Terminal => "Terminal parts",
            Category::Cable => "Cable parts",
            Category::Plug => "Plug parts",
            Category::Pin => "Pin parts",
            Category::Busbar => "Busbar parts",
            Category::BusbarConnectionPoint => "Busbar connection point parts",
            Category::Connection => "Connection parts",
            Category::PrePlanning => "Pre-planning parts",
            Category::Other => "Others",
        }
    }

    /// The category of part reference `r` by what holds it (PDAT-029, PRE-034): the project,
    /// a planning object or a function. `None` for a part that counts nowhere: a segment
    /// template's, and a planning object's that a function linked to it holds as well.
    pub fn of_reference(doc: &Document, r: &Object, holder: &Object) -> Option<Category> {
        if holder.class == crate::props::class::PROJECT {
            return Some(Category::Other);
        }
        if holder.class == crate::segment_template::CLASS {
            return None;
        }
        if holder.class != crate::segments::CLASS {
            return Some(Category::of(holder));
        }
        let part = |x: &Object| {
            (
                x.text(pr::NUMBER_KEY).to_string(),
                x.text(pr::VARIANT_KEY).to_string(),
            )
        };
        let own = part(r);
        let taken = crate::planning::linked_functions(doc, holder.id)
            .into_iter()
            .any(|f| pr::references(doc, f).into_iter().any(|x| part(x) == own));
        (!taken).then_some(Category::PrePlanning)
    }

    /// The category of the parts of function `f` (PDAT-029), by its kind.
    pub fn of(f: &Object) -> Category {
        match Function(f).definition().map(|d| d.report) {
            Some(ReportRole::TerminalStrip) => Category::TerminalStrip,
            Some(ReportRole::Terminal) => Category::Terminal,
            Some(ReportRole::Cable | ReportRole::Shield) => Category::Cable,
            Some(ReportRole::Plug) => Category::Plug,
            Some(ReportRole::Pin) => Category::Pin,
            Some(ReportRole::Busbar) => Category::Busbar,
            Some(ReportRole::BusbarConnectionPoint) => Category::BusbarConnectionPoint,
            Some(ReportRole::Connection) => Category::Connection,
            _ => Category::Other,
        }
    }
}

/// Project setting (PDAT-029): a device's references of one part are one entry, their
/// quantities added up (terminals of a strip, connections of a cable).
pub const COMBINE_SETTING: &str = "project.bom.combine_parts_of_a_device";

/// Project setting (FUN-053): spares, devices none of whose functions is placed, are in
/// the bill of materials.
pub const SPARES_SETTING: &str = "project.bom.include_spares";

/// What the bill of materials includes (PDAT-029); by default everything, uncombined.
#[derive(Debug, Clone, PartialEq)]
pub struct Include {
    pub categories: Vec<Category>,
    pub combine: bool,
    /// Spares are included (FUN-053).
    pub spares: bool,
    /// CAB-070: a harness or cable unit definition's first part, its assembly part.
    pub harness_assembly: bool,
    /// CAB-070: a definition's further parts and the parts of functions with a harness or
    /// cable unit name.
    pub harness_components: bool,
}

/// CAB-070 project settings: whether wire harness assembly parts and component parts are
/// in the bill of materials (AND-combined with the category settings).
pub const HARNESS_ASSEMBLY_SETTING: &str = "project.bom.include_wire_harness_assembly_parts";
pub const HARNESS_COMPONENTS_SETTING: &str = "project.bom.include_wire_harness_component_parts";

impl Default for Include {
    fn default() -> Self {
        Include {
            categories: Category::ALL.to_vec(),
            combine: false,
            spares: true,
            harness_assembly: true,
            harness_components: true,
        }
    }
}

impl Include {
    pub fn from_settings(s: &crate::settings::Settings) -> Include {
        Include {
            categories: Category::ALL
                .into_iter()
                .filter(|c| s.bool(c.setting()))
                .collect(),
            combine: s.bool(COMBINE_SETTING),
            spares: s.bool(SPARES_SETTING),
            harness_assembly: s.bool(HARNESS_ASSEMBLY_SETTING),
            harness_components: s.bool(HARNESS_COMPONENTS_SETTING),
        }
    }

    pub fn wants(&self, c: Category) -> bool {
        self.categories.contains(&c)
    }
}

/// One entry of the bill of materials (PDAT-023).
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The part references it stands for: one, several when combined, none for a device
    /// without parts or a connection's part.
    pub references: Vec<ObjectId>,
    /// The device's function (its main one), the connection of a connection part, the
    /// planning object of a pre-planning part; none for a project part.
    pub device: Option<ObjectId>,
    /// The device's DT as shown; empty for a project part.
    pub dt: String,
    pub number: String,
    pub variant: String,
    pub quantity: i64,
    pub item_number: String,
    pub group: String,
    pub category: Category,
    /// A project part (PDAT-027): a part of the project, not of a device.
    pub project_part: bool,
}

fn reference_entry(r: &Object, device: Option<ObjectId>, dt: String, category: Category) -> Entry {
    Entry {
        references: vec![r.id],
        device,
        dt,
        number: r.text(pr::NUMBER_KEY).to_string(),
        variant: r.text(pr::VARIANT_KEY).to_string(),
        quantity: r.get(pr::COUNT_KEY).and_then(Value::as_int).unwrap_or(1),
        item_number: r.text(ITEM_NUMBER_KEY).to_string(),
        group: r.text(GROUP_KEY).to_string(),
        category,
        project_part: device.is_none(),
    }
}

/// The bill of materials (PDAT-023): devices with their parts in part-reference order,
/// devices without parts, project parts (alphabetically, PDAT-027) and connection parts
/// (PDAT-030), as `include` chooses; sorted by device tag, project parts last.
pub fn entries(doc: &Document, c: &Completion, include: &Include) -> Vec<Entry> {
    let mut out: Vec<(String, i64, Entry)> = Vec::new();
    let mut with_parts: std::collections::HashSet<ObjectId> = Default::default();
    // FUN-053: the functions of devices none of whose functions is placed, when spares
    // stay out.
    let spares: std::collections::HashSet<ObjectId> = if include.spares {
        Default::default()
    } else {
        crate::function::devices(doc, c)
            .into_iter()
            .filter(|d| {
                !d.functions
                    .iter()
                    .filter_map(|f| doc.get(*f))
                    .any(|f| Function(f).is_placed(doc))
            })
            .flat_map(|d| d.functions)
            .collect()
    };
    // ADR-0089: what switched-off project options hold is left out.
    let hidden = crate::options::Hidden::of(doc);
    // PDAT-025: each part placement's device's functions that may hold its part.
    let holders = crate::panel_layout::placement_holders(doc, c);
    for r in doc.of_class(pr::CLASS) {
        let Some(parent) = r.parent.and_then(|p| doc.get(p)) else {
            continue;
        };
        if hidden.hides(doc, r) {
            continue;
        }
        let position = r.get(pr::POSITION_KEY).and_then(Value::as_int).unwrap_or(0);
        // CAB-016: parts suppressed in the bill of materials are not listed.
        if crate::parts::find(doc, r.text(pr::NUMBER_KEY), r.text(pr::VARIANT_KEY))
            .is_some_and(crate::parts::suppressed)
        {
            continue;
        }
        if parent.class == crate::props::class::PROJECT {
            if include.wants(Category::Other) {
                out.push((
                    format!("\u{10ffff}{}", r.text(pr::NUMBER_KEY)),
                    position,
                    reference_entry(r, None, String::new(), Category::Other),
                ));
            }
            continue;
        }
        // PRE-034: parts entered at a planning object only.
        if parent.class == crate::segments::CLASS {
            if include.wants(Category::PrePlanning)
                && Category::of_reference(doc, r, parent).is_some()
            {
                let name = crate::segments::full_designation(doc, parent);
                out.push((
                    name.clone(),
                    position,
                    reference_entry(r, Some(parent.id), name, Category::PrePlanning),
                ));
            }
            continue;
        }
        if parent.class != crate::function::CLASS {
            continue;
        }
        with_parts.insert(parent.id);
        if crate::panel_layout::is_placement(parent) {
            let held: Vec<&Object> = holders
                .get(&parent.id)
                .into_iter()
                .flatten()
                .filter_map(|h| doc.get(*h))
                .collect();
            if !crate::panel_layout::counted(doc, parent, r, &held) {
                continue;
            }
        }
        if spares.contains(&parent.id) {
            continue;
        }
        let category = Category::of(parent);
        if !include.wants(category) {
            continue;
        }
        // CAB-070: harness parts, AND-combined with the category.
        let harness_ok = if crate::harness::definition_kind(parent).is_some() {
            if crate::harness::is_assembly_part(doc, parent, r) {
                include.harness_assembly
            } else {
                include.harness_components
            }
        } else {
            crate::harness::membership(parent).is_none() || include.harness_components
        };
        if !harness_ok {
            continue;
        }
        let dt = crate::device_tag::shown(doc, parent, c);
        out.push((
            dt.clone(),
            position,
            reference_entry(r, Some(parent.id), dt, category),
        ));
    }
    // Devices without parts: their main function stands for them.
    if include.wants(Category::DeviceWithoutPart) {
        for d in crate::function::devices(doc, c) {
            if d.functions.iter().any(|f| with_parts.contains(f)) {
                continue;
            }
            let Some(main) = d.main.or_else(|| d.functions.first().copied()) else {
                continue;
            };
            if spares.contains(&main) {
                continue;
            }
            let Some(f) = doc.get(main) else { continue };
            if !Function(f).takes_parts() {
                continue;
            }
            let dt = crate::device_tag::shown(doc, f, c);
            out.push((
                dt.clone(),
                0,
                Entry {
                    references: Vec::new(),
                    device: Some(main),
                    dt,
                    number: String::new(),
                    variant: String::new(),
                    quantity: 0,
                    item_number: String::new(),
                    group: String::new(),
                    category: Category::DeviceWithoutPart,
                    project_part: false,
                },
            ));
        }
    }
    // PDAT-030: a connection's part, once per connection.
    if include.wants(Category::Connection) {
        for k in crate::connection::connections(doc).filter(|k| !hidden.hides(doc, k.0)) {
            let number = k.0.text(crate::connection_data::PART_NUMBER_KEY);
            if number.is_empty() {
                continue;
            }
            // CAB-070: the part of a harness's connection is a component part.
            if !include.harness_components && crate::harness::membership(k.0).is_some() {
                continue;
            }
            let dt = crate::device_tag::shown(doc, k.0, c);
            out.push((
                dt.clone(),
                0,
                Entry {
                    references: Vec::new(),
                    device: Some(k.0.id),
                    dt,
                    number: number.to_string(),
                    variant: k
                        .0
                        .text(crate::connection_data::PART_VARIANT_KEY)
                        .to_string(),
                    quantity: 1,
                    item_number: String::new(),
                    group: String::new(),
                    category: Category::Connection,
                    project_part: false,
                },
            ));
        }
    }
    out.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.0)
            .cmp(&crate::page::NaturalKey::new(&b.0))
            .then(a.1.cmp(&b.1))
    });
    let entries: Vec<Entry> = out.into_iter().map(|(_, _, e)| e).collect();
    if include.combine {
        combined(entries)
    } else {
        entries
    }
}

/// PDAT-029 "combine parts of a device": a device's entries of one part made one, their
/// quantities added up, in the order the first of them came.
pub fn combined(entries: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for e in entries {
        let same = |x: &Entry| {
            !e.number.is_empty()
                && x.dt == e.dt
                && x.project_part == e.project_part
                && x.number == e.number
                && x.variant == e.variant
        };
        match out.iter_mut().find(|x| same(x)) {
            Some(x) => {
                x.quantity += e.quantity;
                x.references.extend(e.references);
            }
            None => out.push(e),
        }
    }
    out
}

/// Exchanging the part of `references` for part `number` `variant` (PDAT-028): every
/// reference takes the new part, its quantity and data kept. A device's references are
/// replaced through its Parts rows (FUN-051), so its protection holds; a project part's
/// reference is replaced as it is.
pub fn exchange(
    doc: &Document,
    references: &[ObjectId],
    number: &str,
    variant: &str,
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    let mut functions: Vec<ObjectId> = Vec::new();
    for r in references.iter().filter_map(|r| doc.get(*r)) {
        let Some(parent) = r.parent.and_then(|p| doc.get(p)) else {
            continue;
        };
        if parent.class == crate::function::CLASS {
            if !functions.contains(&parent.id) {
                functions.push(parent.id);
            }
            continue;
        }
        let mut o = r.clone();
        o.id = ObjectId::new();
        o.props
            .insert_raw(pr::NUMBER_KEY, 0, Value::Text(number.into()));
        o.props
            .insert_raw(pr::VARIANT_KEY, 0, Value::Text(variant.into()));
        out.push(Change::Remove(r.id));
        out.push(Change::Insert(o));
    }
    for f in functions {
        let refs = pr::references(doc, f);
        let rows: Vec<pr::Row> = pr::rows(doc, f)
            .into_iter()
            .zip(&refs)
            .map(|(mut row, r)| {
                if references.contains(&r.id) {
                    row.number = number.into();
                    row.variant = variant.into();
                }
                row
            })
            .collect();
        out.extend(pr::set_rows(doc, f, &rows)?);
    }
    Ok(out)
}

/// A project part (PDAT-027): a part reference of the project itself, `quantity` of part
/// `number` `variant`.
pub fn new_project_part(project: ObjectId, number: &str, variant: &str, quantity: i64) -> Object {
    let mut o = Object::new(pr::CLASS);
    o.parent = Some(project);
    let p = &mut o.props;
    p.insert_raw(pr::NUMBER_KEY, 0, Value::Text(number.into()));
    p.insert_raw(pr::VARIANT_KEY, 0, Value::Text(variant.into()));
    p.insert_raw(pr::COUNT_KEY, 0, Value::Int(quantity));
    p.insert_raw(
        crate::cable_parts::PROJECT_PART_KEY,
        0,
        Value::Text(ADDED.into()),
    );
    o
}

/// How item numbers are given (PDAT-031).
#[derive(Debug, Clone, PartialEq)]
pub struct Numbering {
    pub start: i64,
    pub increment: i64,
    /// Digits, zero-padded; 0: as long as needed.
    pub width: usize,
    /// Entries of the same part share a number; otherwise each entry has its own. An entry
    /// without a part number always has its own.
    pub same_for_identical: bool,
    /// A change of this function property (e.g. the page name) restarts the numbering at
    /// `start`; empty: never.
    pub restart_on: String,
}

impl Default for Numbering {
    fn default() -> Self {
        Numbering {
            start: 1,
            increment: 1,
            width: 0,
            same_for_identical: false,
            restart_on: String::new(),
        }
    }
}

/// The item numbers of `entries`, in their order (PDAT-031): one per entry.
pub fn item_numbers(doc: &Document, entries: &[Entry], n: &Numbering) -> Vec<String> {
    let mut next = n.start;
    let mut last_key: Option<String> = None;
    let mut given: Vec<((String, String), i64)> = Vec::new();
    entries
        .iter()
        .map(|e| {
            if !n.restart_on.is_empty() {
                let key = e
                    .device
                    .and_then(|d| doc.get(d))
                    .map(|f| restart_value(doc, f, &n.restart_on))
                    .unwrap_or_default();
                if last_key.as_ref().is_some_and(|k| *k != key) {
                    next = n.start;
                    given.clear();
                }
                last_key = Some(key);
            }
            let part = (e.number.clone(), e.variant.clone());
            let value = match given.iter().find(|(p, _)| *p == part) {
                Some((_, v)) if n.same_for_identical && !e.number.is_empty() => *v,
                _ => {
                    let v = next;
                    next += n.increment;
                    given.push((part, v));
                    v
                }
            };
            format!("{value:0width$}", width = n.width)
        })
        .collect()
}

/// The value of property `key` that restarts the numbering at function `f`: its own, else
/// its page's.
fn restart_value(doc: &Document, f: &Object, key: &str) -> String {
    if let Some(v) = f.get(key) {
        return format!("{v:?}");
    }
    f.parent
        .and_then(|p| doc.get(p))
        .and_then(|p| p.get(key))
        .map(|v| format!("{v:?}"))
        .unwrap_or_default()
}

/// The changes writing `numbers` to the part references of `entries` (PDAT-031); entries
/// without references (devices without parts, connection parts) take none.
pub fn renumber(entries: &[Entry], numbers: &[String]) -> Vec<Change> {
    entries
        .iter()
        .zip(numbers)
        .flat_map(|(e, n)| {
            e.references
                .iter()
                .map(move |r| Change::set(*r, ITEM_NUMBER_KEY, Value::Text(n.clone())))
        })
        .collect()
}

/// The item numbers of function `f`'s parts, joined with commas (PDAT-031: the derived
/// list property).
pub fn item_number_list(doc: &Document, f: &Object) -> String {
    let mut v: Vec<&str> = pr::references(doc, f.id)
        .into_iter()
        .map(|r| r.text(ITEM_NUMBER_KEY))
        .filter(|n| !n.is_empty())
        .collect();
    v.dedup();
    v.join(", ")
}

/// Whether part `part` is discontinued (PDAT-028).
pub fn discontinued(part: &Object) -> bool {
    matches!(
        part.get(crate::parts::DISCONTINUED_KEY),
        Some(Value::Bool(true))
    )
}

/// The replacement part number Exchange part preselects for part `part` (PDAT-028): its
/// replacement number, when it is discontinued and has one.
pub fn replacement(part: &Object) -> Option<String> {
    let r = part.text(crate::parts::REPLACEMENT_KEY).trim();
    (discontinued(part) && !r.is_empty()).then(|| r.to_string())
}

/// Entry `e` as the navigator's filter tests it (PDAT-023): its device's function with its
/// definition and representation type by name, the part reference's properties of its
/// first reference and the project's copy of its part's properties.
pub fn tested(doc: &Document, e: &Entry) -> Object {
    let mut out = e
        .device
        .and_then(|d| doc.get(d))
        .filter(|o| o.class == crate::function::CLASS)
        .map_or_else(
            || Object::new(crate::function::CLASS),
            crate::filter::function_object,
        );
    let mut add = |o: &Object| {
        for (key, slot, value) in o.props.iter() {
            out.props.insert_raw(key, slot, value.clone());
        }
    };
    if let Some(r) = e.references.first().and_then(|r| doc.get(*r)) {
        add(r);
    }
    if let Some(p) = pr::stored(doc, &e.number, &e.variant) {
        add(p);
    }
    out.props
        .insert_raw(pr::NUMBER_KEY, 0, Value::Text(e.number.clone()));
    out.props
        .insert_raw(pr::VARIANT_KEY, 0, Value::Text(e.variant.clone()));
    out.props
        .insert_raw(pr::COUNT_KEY, 0, Value::Int(e.quantity));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;

    fn def(report: ReportRole) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == report && !d.deprecated)
            .unwrap()
            .key
            .clone()
    }

    /// A main function of `report` kind with DT `dt` and parts `parts` (number, quantity).
    fn device(s: &mut Session, report: ReportRole, dt: &str, parts: &[(&str, i64)]) -> ObjectId {
        let mut o = Object::new(crate::function::CLASS);
        o.props
            .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(def(report)));
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        o.props
            .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
        let id = o.id;
        s.commit("f", vec![Change::Insert(o)]).unwrap();
        let rows: Vec<pr::Row> = parts
            .iter()
            .map(|(n, q)| pr::Row {
                count: *q,
                ..pr::Row::new(n, "")
            })
            .collect();
        let c = pr::new_references(id, &rows).unwrap();
        s.commit("p", c).unwrap();
        id
    }

    fn project() -> (Session, ObjectId) {
        let root = Object::new(crate::props::class::PROJECT);
        let id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    #[test]
    fn the_bill_of_materials_lists_devices_project_parts_and_categories() {
        // PDAT-023: devices with their parts, devices without, project parts (PDAT-027:
        // alphabetically, last); PDAT-029: categories and combining a strip's terminals.
        let (mut s, root) = project();
        let k1 = device(&mut s, ReportRole::Device, "K1", &[("0815", 2), ("A1", 1)]);
        device(&mut s, ReportRole::Device, "K2", &[]);
        for _ in 0..3 {
            device(&mut s, ReportRole::Terminal, "X1", &[("UK5", 1)]);
        }
        for n in ["ZZ", "AA"] {
            let o = new_project_part(root, n, "", 4);
            s.commit("pp", vec![Change::Insert(o)]).unwrap();
        }
        let c = Completion::default();
        let all = entries(&s.doc, &c, &Include::default());
        let shown: Vec<(&str, &str, i64)> = all
            .iter()
            .map(|e| (e.dt.as_str(), e.number.as_str(), e.quantity))
            .collect();
        assert_eq!(
            shown,
            [
                ("-K1", "0815", 2),
                ("-K1", "A1", 1),
                ("-K2", "", 0),
                ("-X1", "UK5", 1),
                ("-X1", "UK5", 1),
                ("-X1", "UK5", 1),
                ("", "AA", 4),
                ("", "ZZ", 4),
            ]
        );
        assert_eq!(all[0].device, Some(k1));
        assert!(all[6].project_part);
        // Combined, the strip's terminals are one line of three.
        let combined = entries(
            &s.doc,
            &c,
            &Include {
                combine: true,
                ..Include::default()
            },
        );
        let x1: Vec<&Entry> = combined.iter().filter(|e| e.dt == "-X1").collect();
        assert_eq!(
            (x1.len(), x1[0].quantity, x1[0].references.len()),
            (1, 3, 3)
        );
        // Without terminal parts and devices without parts.
        let fewer = entries(
            &s.doc,
            &c,
            &Include {
                categories: Category::ALL
                    .into_iter()
                    .filter(|c| !matches!(c, Category::Terminal | Category::DeviceWithoutPart))
                    .collect(),
                ..Include::default()
            },
        );
        assert!(fewer.iter().all(|e| e.dt != "-X1" && e.dt != "-K2"));
        // FUN-053: the devices are unplaced, so spares; without spares the project parts
        // stay.
        let placed = entries(
            &s.doc,
            &c,
            &Include {
                spares: false,
                ..Include::default()
            },
        );
        assert!(placed.iter().all(|e| e.project_part));
        assert_eq!(placed.len(), 2);
    }

    #[test]
    fn exchanging_keeps_quantities_and_renumbering_shares_identical_parts() {
        // PDAT-028 acceptance: 0815 by 0915 on two devices, quantities unchanged.
        // PDAT-031 acceptance: start 10, increment 10, identical parts share a number.
        let (mut s, _) = project();
        let k1 = device(&mut s, ReportRole::Device, "K1", &[("0815", 2)]);
        device(&mut s, ReportRole::Device, "K2", &[("0815", 3)]);
        device(&mut s, ReportRole::Device, "K3", &[("0999", 1)]);
        let c = Completion::default();
        let all = entries(&s.doc, &c, &Include::default());
        let old: Vec<ObjectId> = all
            .iter()
            .filter(|e| e.number == "0815")
            .flat_map(|e| e.references.clone())
            .collect();
        let x = exchange(&s.doc, &old, "0915", "").unwrap();
        s.commit("x", x).unwrap();
        let after = entries(&s.doc, &c, &Include::default());
        let parts: Vec<(&str, i64)> = after
            .iter()
            .map(|e| (e.number.as_str(), e.quantity))
            .collect();
        assert_eq!(parts, [("0915", 2), ("0915", 3), ("0999", 1)]);
        let n = Numbering {
            start: 10,
            increment: 10,
            same_for_identical: true,
            ..Numbering::default()
        };
        let numbers = item_numbers(&s.doc, &after, &n);
        assert_eq!(numbers, ["10", "10", "20"]);
        let own = item_numbers(
            &s.doc,
            &after,
            &Numbering {
                same_for_identical: false,
                width: 3,
                ..n.clone()
            },
        );
        assert_eq!(own, ["010", "020", "030"]);
        s.commit("n", renumber(&after, &numbers)).unwrap();
        let k1 = s.doc.get(k1).unwrap();
        assert_eq!(item_number_list(&s.doc, k1), "10");
    }
}
