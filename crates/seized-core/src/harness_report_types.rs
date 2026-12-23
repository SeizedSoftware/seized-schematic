//! The report types beside the wire list (T10.74, ADR-0159; spec HDOC-055, HDOC-056): their
//! column registries and how each turns the harness model into rows, with the per-type
//! settings of HDOC-056 deciding which sub-entity rows follow a main row.

use crate::harness_accessories as ha;
use crate::harness_cable as hc;
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_library::ItemType;
use crate::harness_paths as hpa;
use crate::harness_pins as pn;
use crate::harness_project::{self as hpj, DocKind};
use crate::harness_protection as hp;
use crate::harness_reports::{Column, ReportType, Row, RowKind, setting, sources};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

const fn col(key: &'static str, caption: &'static str) -> Column {
    Column { key, caption }
}

pub const ACCESSORY: &[Column] = &[
    col("host", "Host"),
    col("part_number", "Part number"),
    col("variant", "Variant"),
    col("amount", "Amount"),
];

pub const ASSEMBLY: &[Column] = &[
    col("name", "Name"),
    col("part_number", "Part number"),
    col("variant", "Variant"),
    col("type", "Type"),
];

pub const BOM_AGGREGATED: &[Column] = &[
    col("part_number", "Part number"),
    col("variant", "Variant"),
    col("quantity", "Quantity"),
    col("supplier", "Supplier"),
];

pub const BOM_SINGLE_LINE: &[Column] = &[
    col("name", "Name"),
    col("part_number", "Part number"),
    col("variant", "Variant"),
    col("length", "Length"),
];

pub const CABLE: &[Column] = &[
    col("name", "Name"),
    col("harness", "Wire harness"),
    col("part_number", "Part number"),
    col("color", "Color"),
    col("cross_section", "Cross-section"),
    col("length", "Length"),
];

pub const CABLE_UNITS: &[Column] = &[
    col("name", "Name"),
    col("document", "Document"),
    col("part_number", "Part number"),
    col("content", "Content"),
    col("quantity", "Quantity"),
];

pub const CONNECTABLE: &[Column] = &[
    col("name", "Name"),
    col("part_number", "Part number"),
    col("variant", "Variant"),
    col("type", "Type"),
    col("pins", "Pins"),
    col("pin", "Pin"),
];

pub const SURFACE_PROTECTION: &[Column] = &[
    col("name", "Name"),
    col("part_number", "Part number"),
    col("variant", "Variant"),
    col("length", "Length"),
];

pub const HARNESSES: &[Column] = &[
    col("name", "Name"),
    col("document", "Document"),
    col("members", "Members"),
    col("quantity", "Quantity"),
];

fn mm(v: f64) -> String {
    format!("{v:.1}")
}

fn name_of(doc: &Document, id: ObjectId) -> String {
    doc.get(id)
        .map(|o| o.text(hd::NAME_KEY).to_string())
        .unwrap_or_default()
}

/// A row of `kind` with the cells `get` gives for `cols`.
fn row(
    kind: RowKind,
    object: Option<ObjectId>,
    cols: &[Column],
    get: impl Fn(&str) -> String,
) -> Row {
    Row {
        kind,
        object,
        cells: cols.iter().map(|c| get(c.key)).collect(),
    }
}

/// The 3D documents of report `o`'s variant (HDOC-054: wire harnesses and cable units reports
/// cover all of them).
fn variant_documents<'d>(doc: &'d Document, o: &Object) -> Vec<&'d Object> {
    let Some(v) = o.parent else {
        return Vec::new();
    };
    [DocKind::Workspace, DocKind::Workdesk, DocKind::Cablespace]
        .into_iter()
        .flat_map(|k| hpj::documents(doc, v, k))
        .collect()
}

fn stored<'d>(doc: &'d Document, o: &Object) -> Option<&'d Object> {
    crate::part_reference::stored(doc, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
}

fn type_label(o: &Object) -> String {
    hd::item_type(o)
        .map(|t| t.label().to_string())
        .unwrap_or_default()
}

fn placement_cell(o: &Object, key: &str) -> String {
    match key {
        "name" => o.text(hd::NAME_KEY).to_string(),
        "part_number" => o.text(hd::PART_KEY).to_string(),
        "variant" => o.text(hd::VARIANT_KEY).to_string(),
        "type" => type_label(o),
        _ => String::new(),
    }
}

/// The pin rows of placement `o` (HDOC-056: show pins).
fn pin_rows(doc: &Document, o: &Object, cols: &[Column]) -> Vec<Row> {
    let Some(part) = stored(doc, o) else {
        return Vec::new();
    };
    pn::top_pins(doc, part.id)
        .into_iter()
        .map(|p| {
            row(RowKind::Sub, Some(p.id), cols, |k| match k {
                "pin" => p.text(pn::DESIGNATION_KEY).to_string(),
                "name" => o.text(hd::NAME_KEY).to_string(),
                _ => String::new(),
            })
        })
        .collect()
}

/// A cable node's cell (HDOC-056: a cable's wires and other content).
fn node_cell(n: &Object, key: &str) -> String {
    match key {
        "name" => match hc::node_kind(n) {
            Some(hc::Node::Wire) | None => n.text(hc::NODE_NAME_KEY).to_string(),
            Some(k) => format!("{}: {}", k.label(), n.text(hc::NODE_NAME_KEY)),
        },
        "color" => n.text(hc::NODE_COLOR_KEY).to_string(),
        "cross_section" => n
            .get(hc::NODE_SECTION_KEY)
            .and_then(Value::as_dec)
            .map(|v| format!("{v}"))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// The rows below cable path `cable`: its wires (`wires`) and its other nodes (`other`), in
/// tree order.
pub(crate) fn cable_content(
    doc: &Document,
    cable: &Object,
    cols: &[Column],
    wires: bool,
    other: bool,
) -> Vec<Row> {
    let Some(part) =
        crate::part_reference::stored(doc, cable.text(hpa::PART_KEY), cable.text(hpa::VARIANT_KEY))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack: Vec<&Object> = hc::children(doc, part.id).into_iter().rev().collect();
    while let Some(n) = stack.pop() {
        let is_wire = hc::node_kind(n) == Some(hc::Node::Wire);
        if (is_wire && wires) || (!is_wire && other) {
            out.push(row(RowKind::Sub, Some(n.id), cols, |k| node_cell(n, k)));
        }
        stack.extend(hc::children(doc, n.id).into_iter().rev());
    }
    out
}

/// A cable or wire path's cell in the cable and single-line reports.
pub(crate) fn path_cell(doc: &Document, p: &Object, key: &str) -> String {
    match key {
        "name" => p.text(hd::NAME_KEY).to_string(),
        "harness" => hg::harness_of(doc, p)
            .map(|h| name_of(doc, h))
            .unwrap_or_default(),
        "part_number" => p.text(hpa::PART_KEY).to_string(),
        "variant" => p.text(hpa::VARIANT_KEY).to_string(),
        "length" => mm(crate::harness_reports::rounded(
            doc,
            crate::harness_routing::length(doc, p),
        )),
        _ => String::new(),
    }
}

fn is_path(o: &Object, kind: &str) -> bool {
    o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == kind
}

/// `(part number, supplier)` lines counted from bill of materials `lines`, merged by part
/// number unless `separately`: merged lines show the variant and supplier they share, else
/// "-".
fn aggregated(doc: &Document, objects: &[&Object], separately: bool) -> Vec<[String; 4]> {
    let lines = crate::harness_path_parts::bill_of_materials_of(doc, objects);
    let mut out: Vec<[String; 4]> = Vec::new();
    for l in lines {
        let supplier = crate::part_reference::stored(doc, &l.number, &l.variant)
            .map(|p| p.text(crate::parts::SUPPLIER_KEY).to_string())
            .unwrap_or_default();
        let found = out
            .iter_mut()
            .find(|r| r[0] == l.number && (!separately || r[3] == supplier));
        match found {
            Some(r) => {
                let q: usize = r[2].parse().unwrap_or(0);
                r[2] = (q + l.quantity).to_string();
                if r[1] != l.variant {
                    r[1] = "-".into();
                }
                if r[3] != supplier {
                    r[3] = "-".into();
                }
            }
            None => out.push([l.number, l.variant, l.quantity.to_string(), supplier]),
        }
    }
    out
}

/// Report `o`'s rows for type `t` (any but the wire list), its columns `cols`.
pub fn rows(doc: &Document, o: &Object, t: ReportType, cols: &[Column]) -> Vec<Row> {
    let objects = crate::harness_nailboard::source_objects(doc, &sources(o));
    let on = |k: &str| setting(o, k);
    let placements = || {
        objects
            .iter()
            .copied()
            .filter(|x| x.class == hd::PLACEMENT_CLASS)
    };
    let mut out = Vec::new();
    match t {
        ReportType::WireList => {}
        ReportType::Accessory => {
            for a in objects.iter().filter(|x| x.class == ha::CLASS) {
                out.push(row(RowKind::Main, Some(a.id), cols, |k| match k {
                    "host" => ObjectId::parse(a.text(ha::HOST_KEY))
                        .map(|h| name_of(doc, h))
                        .unwrap_or_default(),
                    "part_number" => a.text(ha::PART_KEY).to_string(),
                    "variant" => a.text(ha::VARIANT_KEY).to_string(),
                    "amount" => match a.text(ha::AMOUNT_KEY) {
                        "" => "1".to_string(),
                        v => v.to_string(),
                    },
                    _ => String::new(),
                }));
            }
        }
        ReportType::AssemblyDevice => {
            for p in placements().filter(|p| {
                matches!(
                    hd::item_type(p),
                    Some(ItemType::Assembly | ItemType::Device)
                )
            }) {
                out.push(row(RowKind::Main, Some(p.id), cols, |k| {
                    placement_cell(p, k)
                }));
                if on("show_sub_parts")
                    && let Some(part) = stored(doc, p)
                {
                    for (_, i) in crate::harness_part_logic::contents(doc, part.id) {
                        out.push(row(RowKind::Sub, None, cols, |k| match k {
                            "part_number" => i.number.clone(),
                            "variant" => i.variant.clone(),
                            _ => String::new(),
                        }));
                    }
                }
                if on("show_accessories")
                    && let Some(d) = p.parent
                {
                    for a in ha::of_host(doc, d, p.id) {
                        out.push(row(RowKind::Sub, Some(a.id), cols, |k| match k {
                            "part_number" => a.text(ha::PART_KEY).to_string(),
                            "variant" => a.text(ha::VARIANT_KEY).to_string(),
                            "type" => "Accessory".to_string(),
                            _ => String::new(),
                        }));
                    }
                }
            }
        }
        ReportType::BomAggregated => {
            for l in aggregated(doc, &objects, on("suppliers_separately")) {
                out.push(row(RowKind::Main, None, cols, |k| match k {
                    "part_number" => l[0].clone(),
                    "variant" => l[1].clone(),
                    "quantity" => l[2].clone(),
                    "supplier" => l[3].clone(),
                    _ => String::new(),
                }));
            }
        }
        ReportType::BomSingleLine => {
            // HDOC-055: each placed part and each wire piece separately.
            for p in placements() {
                out.push(row(RowKind::Main, Some(p.id), cols, |k| {
                    placement_cell(p, k)
                }));
            }
            for w in objects
                .iter()
                .filter(|x| is_path(x, "wire") || is_path(x, "cable"))
            {
                out.push(row(RowKind::Main, Some(w.id), cols, |k| {
                    path_cell(doc, w, k)
                }));
            }
        }
        ReportType::Cable => {
            for c in objects.iter().filter(|x| is_path(x, "cable")) {
                out.push(row(RowKind::Main, Some(c.id), cols, |k| {
                    path_cell(doc, c, k)
                }));
                out.extend(cable_content(
                    doc,
                    c,
                    cols,
                    on("show_wires"),
                    on("show_other_content"),
                ));
            }
        }
        ReportType::CableUnits => {
            let mut units: Vec<(&Object, &Object)> = variant_documents(doc, o)
                .into_iter()
                .flat_map(|d| {
                    crate::harness_cable_units::units(doc, d.id)
                        .into_iter()
                        .map(move |u| (d, u))
                })
                .collect();
            units.sort_by_key(|(_, u)| u.text(hd::NAME_KEY).to_lowercase());
            let part = |u: &Object| u.text(crate::harness_cable_units::PART_KEY).to_string();
            if on("group_by_part") {
                let mut parts: Vec<(String, usize)> = Vec::new();
                for (_, u) in &units {
                    match parts.iter_mut().find(|(p, _)| *p == part(u)) {
                        Some(e) => e.1 += 1,
                        None => parts.push((part(u), 1)),
                    }
                }
                for (p, n) in parts {
                    out.push(row(RowKind::Main, None, cols, |k| match k {
                        "part_number" => p.clone(),
                        "quantity" => n.to_string(),
                        _ => String::new(),
                    }));
                }
            } else {
                for (d, u) in units {
                    out.push(row(RowKind::Main, Some(u.id), cols, |k| match k {
                        "name" => u.text(hd::NAME_KEY).to_string(),
                        "document" => d.text(hpj::NAME_KEY).to_string(),
                        "part_number" => part(u),
                        "content" => crate::harness_cable_units::content(u).len().to_string(),
                        "quantity" => "1".to_string(),
                        _ => String::new(),
                    }));
                }
            }
        }
        ReportType::ConnectableObject | ReportType::SpecialComponents => {
            let special = t == ReportType::SpecialComponents;
            for p in placements().filter(|p| {
                let is_special = hd::item_type(p).is_some_and(ItemType::is_special_component);
                let has_pins =
                    stored(doc, p).is_some_and(|part| !pn::top_pins(doc, part.id).is_empty());
                if special {
                    is_special
                } else {
                    has_pins && !is_special
                }
            }) {
                let pins = pin_rows(doc, p, cols);
                let count = pins.len();
                out.push(row(RowKind::Main, Some(p.id), cols, |k| match k {
                    "pins" => count.to_string(),
                    _ => placement_cell(p, k),
                }));
                if on("show_pins") {
                    out.extend(pins);
                }
            }
        }
        ReportType::SurfaceProtection => {
            for p in objects
                .iter()
                .filter(|x| x.class == hp::CLASS || x.class == hp::SHRINK_CLASS)
            {
                out.push(row(RowKind::Main, Some(p.id), cols, |k| match k {
                    "name" => p.text(hd::NAME_KEY).to_string(),
                    "part_number" => p.text(hp::PART_KEY).to_string(),
                    "variant" => p.text(hp::VARIANT_KEY).to_string(),
                    "length" => p
                        .get(hp::LENGTH_KEY)
                        .and_then(Value::as_dec)
                        .map(mm)
                        .unwrap_or_default(),
                    _ => String::new(),
                }));
            }
        }
        ReportType::WireHarnesses => {
            for d in variant_documents(doc, o) {
                for h in hg::harnesses(doc, d.id) {
                    let n = hg::members(doc, d.id, h.id).len();
                    out.push(row(RowKind::Main, Some(h.id), cols, |k| match k {
                        "name" => h.text(hd::NAME_KEY).to_string(),
                        "document" => d.text(hpj::NAME_KEY).to_string(),
                        "members" => n.to_string(),
                        "quantity" => "1".to_string(),
                        _ => String::new(),
                    }));
                }
            }
        }
    }
    out
}
