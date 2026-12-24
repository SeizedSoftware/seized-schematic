//! What a report's or drawing table's cells hold (T14.24, ADR-0284; spec HDOC-052, HDOC-055,
//! HDOC-057): the keyword sets of the report types and the value of every keyword for an
//! entry, the thing a row stands for.
//!
//! A keyword is looked up from the particular to the general: what the entry itself says
//! (its amount, its host), then its object (a wire's ends, a connector's place), then its
//! part's master data, then where it belongs (its harness, cable unit, document, project).
//! So "name" is a wire's name in a wire row and a connector's in a connector row, and one
//! function serves every set.

use std::borrow::Cow;
use std::sync::LazyLock;

use crate::harness_attached as at;
use crate::harness_cable as hc;
use crate::harness_cable_place as cp;
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_length_types as lt;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_part as hp;
use crate::harness_paths::{self as hpa, End, EndField, EndSide};
use crate::harness_pins as pn;
use crate::harness_project as hpj;
use crate::harness_protection as pr;
use crate::harness_report_keywords as kw;
use crate::harness_reports::{Column, ReportType, RowKind, rounded};
use crate::harness_routing as hr;
use crate::harness_special as hs;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

type Set = &'static [(&'static str, &'static str)];

/// Where an entry belongs and its part's master data: in every type.
const COMMON: Set = &[
    ("project", "Project"),
    ("document", "Document"),
    ("harness", "Wire harness"),
    ("harness_description", "Wire harness description"),
    ("harness_erp_number", "Wire harness ERP number"),
    ("harness_part_number", "Wire harness part number"),
    ("cable_unit", "Cable unit"),
    ("cable_unit_description", "Cable unit description"),
    ("cable_unit_erp_number", "Cable unit ERP number"),
    ("cable_unit_part_number", "Cable unit part number"),
    ("part_number", "Part number"),
    ("variant", "Variant"),
    ("variant_name", "Variant name"),
    ("type", "Type"),
    ("part_description", "Description"),
    ("designation_1", "Designation 1"),
    ("designation_2", "Designation 2"),
    ("designation_3", "Designation 3"),
    ("erp_number", "ERP number"),
    ("internal_number", "Internal number"),
    ("manufacturer", "Manufacturer"),
    ("manufacturer_number", "Manufacturer number"),
    ("supplier", "Supplier"),
    ("supplier_number", "Supplier number"),
    ("library_version", "Library version"),
    ("part_status", "Part status"),
    ("lead_time", "Lead time"),
    ("temperature_min", "Minimum temperature"),
    ("temperature_max", "Maximum temperature"),
    ("quantity_per_package", "Quantity per package"),
    ("product_color", "Product color"),
    ("fixed_length", "Fixed length"),
    ("quantity_length", "Quantity/length"),
    ("order_quantity", "Order quantity"),
    ("cost_per_item", "Cost per item"),
    ("cost_per_unit", "Cost per unit"),
    ("currency", "Currency"),
    ("raw_total_cost", "Raw total cost"),
    ("total_cost", "Total cost"),
    ("weight_per_item", "Weight per item"),
    ("weight_per_unit", "Weight per unit"),
    ("total_weight", "Total weight"),
    ("bending_radius_factor", "Minimum bending radius factor"),
    ("alternative_parts", "Alternative parts"),
    ("displayed_device_tag", "Displayed device tag"),
    ("full_device_tag", "Full device tag"),
    ("function_text", "Function text"),
    ("electrical_options", "Electrical options"),
    ("bom_id", "Project BOM ID"),
];

/// Wires and cables themselves.
const PATH: Set = &[
    ("color", "Color"),
    ("stripe_color", "Stripe color"),
    ("cross_section", "Cross-section"),
    ("wire_strands", "Wire strands"),
    ("outside_diameter", "Outside diameter"),
    ("insulation", "Insulation"),
    ("imprint", "Imprint"),
    ("material_code", "Material code"),
    ("raw_length", "Raw length"),
    ("global_extra_length", "Global extra length"),
    ("extra_length", "Extra length"),
    ("embedded_length", "Embedded length"),
    ("length", "Length"),
    ("manufactured_length", "Manufactured length"),
    ("twisted_group", "Twisted group"),
    ("twisted_length", "Twisted length"),
    ("twisted_with", "Twisted with"),
    ("label_name", "Label name"),
    ("label_text", "Label text"),
    ("parent_bundles", "Parent bundles"),
    ("parent_cables", "Parent cables"),
];

/// What a wire list has beyond a cable report.
const WIRE: Set = &[
    ("electrical_class", "Electrical class"),
    ("separation_code", "Separation code"),
];

/// The two ends of a wire or cable: `from_…` and `to_…` for the object there, `…_from` and
/// `…_to` for the lengths and coatings, as the first reports named them.
const END: Set = &[
    ("object", "object"),
    ("object_structureless", "object without structure"),
    ("object_part_number", "object part number"),
    ("object_erp_number", "object ERP number"),
    ("object_internal_number", "object internal number"),
    ("object_manufacturer", "object manufacturer"),
    ("object_supplier", "object supplier"),
    ("displayed_device_tag", "displayed device tag"),
    ("full_device_tag", "full device tag"),
    ("pin", "pin"),
    ("pin_level", "pin level"),
    ("plug", "plug"),
    ("connection_point", "connection point designation"),
    ("function_text", "function text"),
    ("terminal", "terminal"),
    ("wire_terminal", "wire terminal"),
    ("wire_terminal_variant", "wire terminal variant"),
    ("cavity_seal", "cavity seal"),
    ("crimp_applicator", "crimp applicator"),
    ("crimp_applicator_variant", "crimp applicator variant"),
    ("crimp_applicator_id", "crimp applicator ID"),
    ("crimp_force", "crimp force"),
    ("tool_options", "tool options"),
    ("contact_index", "contact index"),
    ("device_position", "device position"),
];
const END_LENGTHS: Set = &[
    ("stripping_length", "Stripping length"),
    ("residual_length", "Residual length"),
    ("exposed_length", "Exposed length"),
    ("untwisted_length", "Untwisted length"),
    ("exposed_twisted_length", "Exposed twisted length"),
    ("residual_twisted_length", "Residual twisted length"),
    ("residual_insulation_length", "Residual insulation length"),
    ("fixed_extra_length", "Fixed extra length"),
    ("coating", "Coating"),
    ("coating_length", "Coating length"),
    ("coating_material", "Coating material"),
];

/// Connectable objects and special components.
const CONNECTABLE: Set = &[
    ("pins", "Pins"),
    ("pin", "Pin"),
    ("pin_level", "Pin level"),
    ("connection_point", "Connection point designation"),
    ("wire", "Wire"),
    ("cavity_size", "Pin cavity size"),
    ("cavity_plug", "Cavity plug"),
    ("cavity_seal", "Cavity seal"),
    ("wire_terminal", "Wire terminal"),
    ("terminal_core_size", "Terminal core size"),
    ("terminal_material", "Terminal material"),
    ("terminal_outside_diameter", "Terminal outside diameter"),
    ("coating", "Coating"),
    ("coating_length", "Coating length"),
    ("coating_material", "Coating material"),
    ("parent_assembly", "Parent assembly"),
    ("parent_cable", "Parent cable"),
    ("position_x", "Position X"),
    ("position_y", "Position Y"),
    ("position_z", "Position Z"),
];
const ROTATION: Set = &[
    ("rotation_x", "Rotation X"),
    ("rotation_y", "Rotation Y"),
    ("rotation_z", "Rotation Z"),
];
const SPECIAL: Set = &[
    ("capacity", "Capacity"),
    ("rated_current", "Rated current"),
    ("resistance", "Resistance"),
    ("max_voltage", "Maximum voltage"),
    ("power_consumption", "Power consumption"),
    ("power_dissipation", "Power dissipation"),
    ("response_time", "Time to respond"),
];

const PROTECTION: Set = &[
    ("length", "Length"),
    ("length_correction", "Length correction"),
    ("crossing", "Crossing"),
    ("density", "Density"),
    ("diameter", "Diameter"),
    ("diameter_min", "Minimum diameter"),
    ("diameter_max", "Maximum diameter"),
    ("max_bundle_diameter", "Maximum bundle diameter"),
    ("fill_ratio", "Fill ratio"),
    ("overlap_length", "Overlap length"),
    ("overlap_ratio", "Overlap ratio"),
    ("shrink_diameter", "Shrink diameter"),
    ("thickness", "Thickness"),
    ("width", "Width"),
];

/// Each type's own keywords, its first columns; the rest of its set follows.
fn own(t: ReportType) -> Set {
    match t {
        ReportType::Accessory => &[
            ("name", "Name"),
            ("host", "Host"),
            ("amount", "Amount"),
            ("category", "Category"),
        ],
        ReportType::AssemblyDevice => &[
            ("name", "Name"),
            ("assembly_name", "Assembly name"),
            ("part_of", "Part of"),
            ("composition", "Composition"),
            ("quantity", "Quantity"),
        ],
        ReportType::BomAggregated => &[
            ("quantity", "Quantity"),
            ("length", "Length"),
            ("object_names", "Object names"),
            ("count", "Count"),
        ],
        ReportType::BomSingleLine => &[
            ("name", "Name"),
            ("quantity", "Quantity"),
            ("length", "Length"),
        ],
        ReportType::Cable | ReportType::WireList => &[("name", "Name")],
        ReportType::CableUnits => &[
            ("name", "Name"),
            ("content", "Content"),
            ("quantity", "Quantity"),
            ("count", "Count"),
            ("document_description", "Document description"),
            ("document_revision", "Document revision"),
        ],
        ReportType::WireHarnesses => &[
            ("name", "Name"),
            ("members", "Members"),
            ("quantity", "Quantity"),
            ("count", "Count"),
            ("document_description", "Document description"),
            ("document_revision", "Document revision"),
        ],
        ReportType::ConnectableObject | ReportType::SpecialComponents => &[("name", "Name")],
        ReportType::SurfaceProtection => &[("name", "Name"), ("passes_through", "Passes through")],
    }
}

/// Report type `t`'s keyword set (HDOC-052).
pub fn registry(t: ReportType) -> &'static [Column] {
    static SETS: LazyLock<Vec<(ReportType, Vec<Column>)>> =
        LazyLock::new(|| ReportType::ALL.into_iter().map(|t| (t, build(t))).collect());
    SETS.iter()
        .find(|(x, _)| *x == t)
        .map_or(&[], |(_, c)| c.as_slice())
}

fn build(t: ReportType) -> Vec<Column> {
    let mut out: Vec<Column> = Vec::new();
    let mut add = |key: Cow<'static, str>, caption: Cow<'static, str>| {
        if !out.iter().any(|c| c.key == key) {
            out.push(Column { key, caption });
        }
    };
    let sets: &[Set] = match t {
        ReportType::Cable => &[PATH],
        ReportType::WireList => &[PATH, WIRE],
        ReportType::ConnectableObject => &[CONNECTABLE, ROTATION],
        ReportType::SpecialComponents => &[CONNECTABLE, CRIMP, SPECIAL],
        ReportType::SurfaceProtection => &[PROTECTION],
        _ => &[],
    };
    for (k, c) in own(t).iter().chain(sets.iter().copied().flatten()) {
        add(Cow::Borrowed(k), Cow::Borrowed(c));
    }
    if matches!(t, ReportType::Cable | ReportType::WireList) {
        for (end, caption) in [("from", "From"), ("to", "To")] {
            for (k, c) in END {
                add(format!("{end}_{k}").into(), format!("{caption} {c}").into());
            }
            for (k, c) in END_LENGTHS {
                add(format!("{k}_{end}").into(), format!("{c} {end}").into());
            }
        }
    }
    for (k, c) in COMMON {
        add(Cow::Borrowed(k), Cow::Borrowed(c));
    }
    out
}

/// Whether the values of keyword `key` are numbers: a spreadsheet gets them as such, while
/// a part number of digits only stays the text it is.
pub fn numeric(key: &str) -> bool {
    let key = key
        .strip_suffix("_from")
        .or_else(|| key.strip_suffix("_to"))
        .unwrap_or(key);
    if ["position_", "rotation_", "temperature_", "diameter"]
        .iter()
        .any(|p| key.starts_with(p))
    {
        return true;
    }
    if ["length", "weight", "cost", "diameter", "quantity", "_unit"]
        .iter()
        .any(|e| key.ends_with(e))
        && key != "cable_unit"
    {
        return true;
    }
    matches!(
        key,
        "amount"
            | "count"
            | "pins"
            | "cross_section"
            | "wire_strands"
            | "lead_time"
            | "quantity_per_package"
            | "bending_radius_factor"
            | "cost_per_item"
            | "weight_per_item"
            | "crimp_force"
            | "capacity"
            | "rated_current"
            | "resistance"
            | "max_voltage"
            | "power_consumption"
            | "power_dissipation"
            | "response_time"
            | "length_correction"
            | "density"
            | "fill_ratio"
            | "overlap_ratio"
            | "thickness"
            | "width"
    )
}

/// What a row stands for.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub kind: RowKind,
    pub object: Option<ObjectId>,
    /// Its part's number and variant.
    pub part: (String, String),
    /// How many of it, and the length each has, mm, when it is counted by length.
    pub quantity: f64,
    pub length: Option<f64>,
    /// What it belongs to when its object is a part's own (a pin, a cable's node): the
    /// placed part or the cable, which says where the entry lies.
    pub host: Option<ObjectId>,
    /// All it stands for, when that is more than its object.
    pub objects: Vec<ObjectId>,
    /// What only the entry knows; it wins over everything else.
    pub own: Vec<(&'static str, String)>,
}

impl Entry {
    pub fn new(kind: RowKind, object: Option<ObjectId>) -> Entry {
        Entry {
            kind,
            object,
            part: Default::default(),
            quantity: 1.0,
            length: None,
            host: None,
            objects: object.into_iter().collect(),
            own: Vec::new(),
        }
    }

    /// The entry of object `o` with the part it uses, and its length when it has one.
    pub fn of(doc: &Document, kind: RowKind, o: &Object) -> Entry {
        let mut e = Entry::new(kind, Some(o.id));
        e.part = part_of(o);
        e.length = match o.class.as_str() {
            hd::PATH_CLASS => Some(hr::length(doc, o)),
            pr::CLASS | pr::SHRINK_CLASS => protection_length(doc, o).map(|l| rounded(doc, l)),
            _ => None,
        };
        e
    }

    pub fn with(mut self, key: &'static str, value: impl Into<String>) -> Entry {
        self.own.push((key, value.into()));
        self
    }
}

/// The part number and variant object `o` uses, whatever it is.
pub fn part_of(o: &Object) -> (String, String) {
    let keys = match o.class.as_str() {
        hd::PLACEMENT_CLASS => (hd::PART_KEY, hd::VARIANT_KEY),
        hd::PATH_CLASS => (hpa::PART_KEY, hpa::VARIANT_KEY),
        at::CLASS => (at::PART_KEY, at::VARIANT_KEY),
        // Shrink tubing keeps its part where the other protections do.
        pr::CLASS | pr::SHRINK_CLASS => (pr::PART_KEY, pr::VARIANT_KEY),
        crate::harness_accessories::CLASS => (
            crate::harness_accessories::PART_KEY,
            crate::harness_accessories::VARIANT_KEY,
        ),
        _ => return Default::default(),
    };
    (o.text(keys.0).to_string(), o.text(keys.1).to_string())
}

/// The length of protection `o`, mm: shrink tubing's own, else the way it covers, for a
/// braided sleeve with its correction (HPRT-036).
pub fn protection_length(doc: &Document, o: &Object) -> Option<f64> {
    if o.class == pr::SHRINK_CLASS {
        return o.get(pr::LENGTH_KEY).and_then(Value::as_dec);
    }
    let covered: f64 = pr::covers(o)
        .iter()
        .filter_map(|s| Some(hr::span(doc, doc.get(s.organizer)?, s.index)))
        .sum();
    let (n, v) = part_of(o);
    Some(match crate::part_reference::stored(doc, &n, &v) {
        Some(p) if hl::item_type(p) == Some(ItemType::BraidedSleeve) => {
            let bundle = pr::bundles(o)
                .iter()
                .filter_map(|b| number(doc.get(*b)?, hpa::DIAMETER_KEY))
                .fold(0.0, f64::max);
            hs::sleeve_length(p, covered, bundle)
        }
        _ => covered,
    })
}

/// Lengths are reported in mm with one decimal.
pub fn mm(v: f64) -> String {
    format!("{v:.1}")
}

/// A number without needless zeros.
pub fn plain(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn money(v: f64) -> String {
    format!("{v:.2}")
}

fn number(o: &Object, key: &str) -> Option<f64> {
    o.get(key).and_then(|v| match v {
        Value::Quantity(q) => Some(q.base),
        Value::Dec(d) => Some(*d),
        Value::Int(i) => Some(*i as f64),
        Value::Coord(c) => Some(*c),
        Value::Text(t) => t.trim().replace(',', ".").parse().ok(),
        _ => None,
    })
}

/// A property as text, in the project's source language.
fn text(o: &Object, key: &str) -> String {
    match o.get(key) {
        Some(Value::MlText(m)) => {
            let en = crate::value::Lang::new("en");
            m.get(&en, &en).unwrap_or_default().to_string()
        }
        Some(Value::Quantity(q)) => plain(q.base),
        Some(Value::Dec(d)) => plain(*d),
        Some(Value::Int(i)) => i.to_string(),
        Some(Value::Bool(b)) => if *b { "Yes" } else { "No" }.to_string(),
        _ => o.text(key).to_string(),
    }
}

/// The value of keyword `key` for entry `e`; empty when it has none.
pub fn cell(doc: &Document, e: &Entry, key: &str) -> String {
    if let Some((_, v)) = e.own.iter().find(|(k, _)| *k == key) {
        return v.clone();
    }
    let object = e.object.and_then(|id| doc.get(id));
    let part = crate::part_reference::stored(doc, &e.part.0, &e.part.1);
    object
        .and_then(|o| object_cell(doc, o, part, key))
        .or_else(|| part_cell(doc, e, part, key))
        .or_else(|| place_cell(doc, e.host.and_then(|h| doc.get(h)).or(object)?, key))
        .or_else(|| user_cell(part?, key))
        .unwrap_or_default()
}

/// A free property (`userdef_…`) or any master data (`master_…`) of the part (HDOC-015's
/// and HDOC-058's user-defined columns).
fn user_cell(part: &Object, key: &str) -> Option<String> {
    if !key.starts_with(kw::USERDEF_PREFIX) && !key.starts_with(kw::MASTER_PREFIX) {
        return None;
    }
    kw::part_keywords(part)
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

fn object_cell(doc: &Document, o: &Object, part: Option<&Object>, key: &str) -> Option<String> {
    match o.class.as_str() {
        hd::PATH_CLASS => path_cell(doc, o, part, key),
        hd::PLACEMENT_CLASS => placement_cell(doc, o, part, key),
        hc::NODE_CLASS => node_cell(o, key),
        pr::CLASS | pr::SHRINK_CLASS => protection_cell(doc, o, part, key),
        _ => match key {
            "name" => Some(o.text(hd::NAME_KEY).to_string()),
            _ => None,
        },
    }
}

/// A name without its structure: what follows the device tag's last structure prefix
/// (`=A1+B2-X1` is `-X1`).
pub fn structureless(name: &str) -> &str {
    match name.rfind(['=', '+']) {
        Some(at) => match name[at..].find('-') {
            Some(d) => &name[at + d..],
            None => name,
        },
        None => name,
    }
}

/// A cable part's node (HDOC-056: a cable's wires and other content).
fn node_cell(n: &Object, key: &str) -> Option<String> {
    Some(match key {
        "name" => match hc::node_kind(n) {
            Some(hc::Node::Wire) | None => n.text(hc::NODE_NAME_KEY).to_string(),
            Some(k) => format!("{}: {}", k.label(), n.text(hc::NODE_NAME_KEY)),
        },
        "color" => n.text(hc::NODE_COLOR_KEY).to_string(),
        "stripe_color" => n.text(hc::NODE_STRIPE_KEY).to_string(),
        "product_color" => n.text(hc::NODE_PRODUCT_COLOR_KEY).to_string(),
        "imprint" => n.text(hc::NODE_IMPRINT_KEY).to_string(),
        "material_code" => n.text(hc::NODE_MATERIAL_KEY).to_string(),
        "insulation" => text(n, hc::NODE_INSULATION_KEY),
        "cross_section" => number(n, hc::NODE_SECTION_KEY).map(plain)?,
        "outside_diameter" => number(n, hc::NODE_DIAMETER_KEY).map(plain)?,
        _ => return None,
    })
}

/// The twist wire `o` runs in: the twist it is routed through, else the twisted group of
/// its cable, with the wires sharing it.
fn twist(doc: &Document, o: &Object) -> Option<(String, Vec<String>)> {
    let name = |x: &Object| x.text(hd::NAME_KEY).to_string();
    let others = |f: &dyn Fn(&Object) -> bool| {
        doc.children(o.parent.unwrap_or(o.id))
            .filter(|w| w.id != o.id && w.class == hd::PATH_CLASS)
            .filter(|w| w.text(hd::PATH_KIND_KEY) == "wire" && f(w))
            .map(name)
            .collect::<Vec<_>>()
    };
    let through = hr::routed(o)
        .iter()
        .filter_map(|s| doc.get(s.organizer))
        .find(|t| t.text(hd::PATH_KIND_KEY) == "twist");
    if let Some(t) = through {
        let same = others(&|w| hr::routed(w).iter().any(|s| s.organizer == t.id));
        return Some((name(t), same));
    }
    let node = |w: &Object| ObjectId::parse(w.text(cp::NODE_KEY)).and_then(|n| doc.get(n));
    let group = node(o)?
        .parent
        .and_then(|g| doc.get(g))
        .filter(|g| hc::node_kind(g) == Some(hc::Node::Twisted))?;
    let same = others(&|w| {
        w.text(cp::CABLE_KEY) == o.text(cp::CABLE_KEY)
            && node(w).is_some_and(|n| n.parent == Some(group.id))
    });
    Some((group.text(hc::NODE_NAME_KEY).to_string(), same))
}

/// The names of the organizers of kinds `kinds` path `o` runs through, each once.
fn parents(doc: &Document, o: &Object, kinds: &[&str]) -> String {
    let mut out: Vec<&str> = Vec::new();
    let own = cp::cable_of(o);
    let ids = hr::routed(o).into_iter().map(|s| s.organizer).chain(own);
    for p in ids.filter_map(|id| doc.get(id)) {
        let n = p.text(hd::NAME_KEY);
        if kinds.contains(&p.text(hd::PATH_KIND_KEY)) && !out.contains(&n) {
            out.push(n);
        }
    }
    crate::harness_prefs::list(&out)
}

/// The labels on path `o`.
fn labels<'d>(doc: &'d Document, o: &Object) -> Vec<&'d Object> {
    let id = o.id.to_string();
    doc.children(o.parent.unwrap_or(o.id))
        .filter(|l| hd::item_type(l) == Some(ItemType::Label))
        .filter(|l| l.text(crate::harness_ties::ON_PATH_KEY) == id)
        .collect()
}

fn path_cell(doc: &Document, o: &Object, part: Option<&Object>, key: &str) -> Option<String> {
    let of_part = |k: &str| part.map(|p| text(p, k));
    // A cable's wire has its data on the cable's node, a wire of its own on its part.
    let node = ObjectId::parse(o.text(cp::NODE_KEY)).and_then(|n| doc.get(n));
    let of_node = || {
        node.and_then(|n| node_cell(n, key))
            .filter(|v| !v.is_empty())
    };
    let all = |v: Vec<String>| crate::harness_prefs::list(&v);
    Some(match key {
        "name" => o.text(hd::NAME_KEY).to_string(),
        "color" => match o.text(hpa::COLOR_KEY) {
            "" => of_node().or_else(|| of_part(hs::COLOR_KEY))?,
            c => c.to_string(),
        },
        "stripe_color" => of_node().or_else(|| of_part(pn::STRIPE_COLOR_KEY))?,
        "cross_section" => hpa::end_value(doc, o, EndSide::A, EndField::CrossSection)
            .map(plain)
            .or_else(of_node)?,
        "outside_diameter" => hpa::end_value(doc, o, EndSide::A, EndField::OutsideDiameter)
            .map(plain)
            .or_else(of_node)?,
        "wire_strands" => of_part("part.harness_strands")?,
        "insulation" => of_node().or_else(|| of_part(pn::INSULATED_KEY))?,
        "imprint" => of_node().or_else(|| of_part("part.harness_imprint"))?,
        "material_code" => of_node().or_else(|| of_part("part.harness_material_code"))?,
        "raw_length" => mm(rounded(doc, hr::raw_length(doc, o))),
        "global_extra_length" => mm(hr::global_extra(doc, o)),
        "extra_length" => mm(hr::pin_extra(doc, o, EndSide::A) + hr::pin_extra(doc, o, EndSide::B)),
        "embedded_length" => mm(crate::harness_loops::embedded(doc, o)),
        "length" => mm(hr::length(doc, o)),
        "manufactured_length" => mm(crate::harness_fixed_length::fixed(doc, o)?.required),
        "twisted_group" => twist(doc, o)?.0,
        "twisted_with" => all(twist(doc, o)?.1),
        "twisted_length" => mm(hr::pieces(doc, o)
            .iter()
            .filter(|(t, _)| {
                t.and_then(|t| doc.get(t))
                    .is_some_and(|t| t.text(hd::PATH_KIND_KEY) == "twist")
            })
            .map(|(_, l)| l)
            .sum()),
        "label_name" => all(labels(doc, o)
            .iter()
            .map(|l| l.text(hd::NAME_KEY).to_string())
            .collect()),
        "label_text" => all(labels(doc, o)
            .iter()
            .map(|l| crate::harness_ties::label_text(doc, l))
            .collect()),
        "parent_bundles" => parents(doc, o, &["bundle", "duct", "tray"]),
        "parent_cables" => parents(doc, o, &["cable"]),
        "electrical_class" => all(crate::harness_route_class::classes(doc, o)),
        "separation_code" => o
            .text(crate::harness_route_class::SEPARATION_KEY)
            .to_string(),
        "displayed_device_tag" => structureless(o.text(hd::NAME_KEY)).to_string(),
        "full_device_tag" => o.text(hd::NAME_KEY).to_string(),
        _ => {
            let (side, rest, length) = if let Some(k) = key.strip_prefix("from_") {
                (EndSide::A, k, false)
            } else if let Some(k) = key.strip_prefix("to_") {
                (EndSide::B, k, false)
            } else if let Some(k) = key.strip_suffix("_from") {
                (EndSide::A, k, true)
            } else {
                (EndSide::B, key.strip_suffix("_to")?, true)
            };
            return if length {
                end_length(doc, o, side, rest)
            } else {
                end_cell(doc, o, side, rest)
            };
        }
    })
}

/// The `…_from` and `…_to` keywords.
fn end_length(doc: &Document, o: &Object, side: EndSide, key: &str) -> Option<String> {
    let l = || lt::lengths(doc, o, side);
    let coating = || crate::harness_connections::coating(o, side);
    Some(match key {
        "stripping_length" => mm(hpa::end_value(doc, o, side, EndField::StrippingLength)?),
        "residual_length" => mm(l().residual),
        "exposed_length" => mm(l().exposed),
        "untwisted_length" => mm(l().untwisted),
        "exposed_twisted_length" => mm(l().exposed_twisted),
        "residual_twisted_length" => mm(l().residual_twisted),
        "residual_insulation_length" => mm(l().residual_insulation),
        "fixed_extra_length" => mm(hr::pin_extra(doc, o, side)),
        "coating" => if coating().is_some() { "Yes" } else { "" }.to_string(),
        "coating_length" => mm(coating()?.0),
        "coating_material" => coating()?.1,
        _ => return None,
    })
}

/// What a path is connected to at one end.
struct Connected<'d> {
    object: Option<&'d Object>,
    pin: Option<&'d Object>,
}

fn end<'d>(doc: &'d Document, o: &Object, side: EndSide) -> Connected<'d> {
    let (object, pin) = match hpa::end(o, side) {
        End::Pin { placement, pin } => (doc.get(placement), doc.get(pin)),
        End::Aux(a) => (doc.get(a), None),
        End::Free(_) => (None, None),
    };
    Connected { object, pin }
}

impl Connected<'_> {
    fn name(&self) -> String {
        self.object
            .map(|o| o.text(hd::NAME_KEY).to_string())
            .unwrap_or_default()
    }

    fn pin_name(&self) -> String {
        self.pin
            .map(|p| p.text(pn::DESIGNATION_KEY).to_string())
            .unwrap_or_default()
    }
}

/// The attached part of `kind` at end `side` of wire `o`: its own, else the pin's.
fn attached(
    doc: &Document,
    kind: at::Kind,
    placement: Option<ObjectId>,
    pin: Option<ObjectId>,
    wire: Option<(ObjectId, EndSide)>,
    document: Option<ObjectId>,
) -> Option<&Object> {
    let is = |a: &Object, key: &str, id: ObjectId| a.text(key) == id.to_string();
    let all = at::all(doc, document?);
    all.iter()
        .find(|a| {
            at::Kind::of(a) == Some(kind)
                && wire.is_some_and(|(w, s)| {
                    is(a, at::WIRE_KEY, w) && a.text(at::SIDE_KEY) == at::side_text(s)
                })
        })
        .or_else(|| {
            all.iter().find(|a| {
                at::Kind::of(a) == Some(kind)
                    && placement.is_some_and(|p| is(a, at::PLACEMENT_KEY, p))
                    && pin.is_some_and(|p| is(a, at::PIN_KEY, p))
            })
        })
        .copied()
}

/// What the reports show of a terminal's crimp applicator (HPRT-034, HPRT-035).
const CRIMP: Set = &[
    ("crimp_applicator", "Crimp applicator"),
    ("crimp_applicator_variant", "Crimp applicator variant"),
    ("crimp_applicator_id", "Crimp applicator ID"),
    ("crimp_force", "Crimp force"),
    ("tool_options", "Tool options"),
];

fn applicator_cell(applicator: &Object, key: &str) -> Option<String> {
    let property = match key {
        "crimp_applicator" => crate::parts::NUMBER_KEY,
        "crimp_applicator_variant" => crate::parts::VARIANT_KEY,
        "crimp_applicator_id" => hc::APPLICATOR_ID_KEY,
        "crimp_force" => hc::CRIMP_FORCE_KEY,
        "tool_options" => hc::TOOL_OPTIONS_KEY,
        _ => return None,
    };
    Some(text(applicator, property))
}

fn end_cell(doc: &Document, o: &Object, side: EndSide, key: &str) -> Option<String> {
    let c = end(doc, o, side);
    let object_part = || {
        let (n, v) = part_of(c.object?);
        crate::part_reference::stored(doc, &n, &v)
    };
    let on = |kind| {
        attached(
            doc,
            kind,
            c.object.map(|x| x.id),
            c.pin.map(|x| x.id),
            Some((o.id, side)),
            o.parent,
        )
    };
    // The terminal on the end, or the free-standing one it ends at.
    let terminal = || on(at::Kind::Terminal).or(c.object.filter(|x| at::is_terminal(x)));
    let crimp = |k: &str| applicator_cell(at::applicator(doc, terminal()?)?, k);
    let pin = |k: &str| c.pin.map(|p| text(p, k));
    Some(match key {
        "object" => c.name(),
        "object_structureless" => structureless(&c.name()).to_string(),
        "object_part_number" => part_of(c.object?).0,
        "object_erp_number" => part_data(doc, object_part()?, "erp_number")?,
        "object_internal_number" => part_data(doc, object_part()?, "internal_number")?,
        "object_manufacturer" => part_data(doc, object_part()?, "manufacturer")?,
        "object_supplier" => part_data(doc, object_part()?, "supplier")?,
        "displayed_device_tag" => structureless(&c.name()).to_string(),
        "full_device_tag" => full_tag(doc, c.object?),
        "pin" => c.pin_name(),
        "pin_level" => pin(pn::LEVEL_KEY)?,
        // A connectable object's pins carry the plug designation (HPRT-013).
        "plug" => pin(pn::DESIGNATION_KEY)?,
        "connection_point" => pin(pn::CP_KEY)?,
        "function_text" => text(c.object?, FUNCTION_TEXT_KEY),
        "terminal" => pin(pn::TERMINAL_KEY)?,
        "wire_terminal" => part_of(terminal()?).0,
        "wire_terminal_variant" => part_of(terminal()?).1,
        "cavity_seal" => part_of(on(at::Kind::Seal)?).0,
        "contact_index" => pin(pn::INDEX_KEY)?,
        "device_position" => text(c.object?, crate::harness_terminal_strips::POSITION_KEY),
        _ => return crimp(key),
    })
}

/// The function text a placed part came with from the electrical project.
pub const FUNCTION_TEXT_KEY: &str = "harness_placement.function_text";

/// A rotation as turns about X, Y and Z, degrees (applied in that order).
/// The whole DT of placement `o`: the source's, else its name, a terminal's with its
/// strip's before it.
fn full_tag(doc: &Document, o: &Object) -> String {
    let tag = crate::harness_schematic_export::device_tag(o);
    if tag == o.text(hd::NAME_KEY) {
        crate::harness_terminal_strips::designation(doc, o)
    } else {
        tag.to_string()
    }
}

fn turns(o: &Object) -> [f64; 3] {
    let v = |k: usize| number(o, hd::TRANSFORM_KEYS[k]).unwrap_or(0.0);
    let (w, x, y, z) = (v(3), v(4), v(5), v(6));
    [
        (2.0 * (w * x + y * z)).atan2(1.0 - 2.0 * (x * x + y * y)),
        (2.0 * (w * y - z * x)).clamp(-1.0, 1.0).asin(),
        (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z)),
    ]
    .map(f64::to_degrees)
}

fn placement_cell(doc: &Document, o: &Object, part: Option<&Object>, key: &str) -> Option<String> {
    let axis = |k: &str| match k {
        "x" => 0,
        "y" => 1,
        _ => 2,
    };
    Some(match key {
        "name" => o.text(hd::NAME_KEY).to_string(),
        "type" => hd::item_type(o)?.label().to_string(),
        "displayed_device_tag" => structureless(o.text(hd::NAME_KEY)).to_string(),
        "full_device_tag" => full_tag(doc, o),
        "function_text" => o.text(FUNCTION_TEXT_KEY).to_string(),
        "pins" => pn::top_pins(doc, part?.id).len().to_string(),
        "position_x" | "position_y" | "position_z" => {
            mm(hd::position(o)[axis(key.strip_prefix("position_")?)])
        }
        "rotation_x" | "rotation_y" | "rotation_z" => {
            plain((turns(o)[axis(key.strip_prefix("rotation_")?)] * 1e3).round() / 1e3 + 0.0)
        }
        "parent_assembly" => {
            let host = ObjectId::parse(o.text("harness_placement.main_part_of"))?;
            doc.get(host)?.text(hd::NAME_KEY).to_string()
        }
        "parent_cable" => {
            let c = ObjectId::parse(o.text("harness_placement.prefab_cable"))?;
            doc.get(c)?.text(hd::NAME_KEY).to_string()
        }
        _ => return None,
    })
}

/// The pin keywords of a connectable object's or special component's pin row.
pub fn pin_cells(
    doc: &Document,
    host: &Object,
    part: &Object,
    pin: &Object,
) -> Vec<(&'static str, String)> {
    let on = |kind| attached(doc, kind, Some(host.id), Some(pin.id), None, host.parent);
    let wires = host
        .parent
        .map(|d| at::wires_on(doc, d, host.id, pin.id))
        .unwrap_or_default();
    // A terminal sits on the pin or on the wire that ends there.
    let own = Some(host).filter(|h| at::is_terminal(h));
    let terminal = own.or_else(|| on(at::Kind::Terminal)).or_else(|| {
        wires.iter().find_map(|(w, s)| {
            attached(
                doc,
                at::Kind::Terminal,
                None,
                None,
                Some((*w, *s)),
                host.parent,
            )
        })
    });
    let number_of = |a: Option<&Object>| a.map(|a| part_of(a).0).unwrap_or_default();
    let terminal_part = terminal.and_then(|t| {
        let (n, v) = part_of(t);
        crate::part_reference::stored(doc, &n, &v)
    });
    let of_terminal = |k: &str| terminal_part.map(|p| text(p, k)).unwrap_or_default();
    let range = |a: &str, b: &str| {
        let (a, b) = (of_terminal(a), of_terminal(b));
        if a.is_empty() && b.is_empty() {
            String::new()
        } else {
            format!("{a} - {b}")
        }
    };
    let applicator = terminal.and_then(|t| at::applicator(doc, t));
    let crimp = CRIMP.iter().filter_map(|(k, _)| {
        let cell = applicator.and_then(|a| applicator_cell(a, k));
        Some((*k, cell?))
    });
    let mut out = vec![
        ("pin", pin.text(pn::DESIGNATION_KEY).to_string()),
        ("pin_level", text(pin, pn::LEVEL_KEY)),
        ("connection_point", text(pin, pn::CP_KEY)),
        (
            "wire",
            wires
                .iter()
                .filter_map(|(w, _)| Some(doc.get(*w)?.text(hd::NAME_KEY).to_string()))
                .collect::<Vec<_>>()
                .join(&crate::harness_prefs::naming().values),
        ),
        (
            "cavity_size",
            pn::setting(part, pin, pn::CAVITY_SIZE_KEY)
                .map(|v| match v {
                    Value::Text(t) => t.clone(),
                    Value::Quantity(q) => plain(q.base),
                    Value::Dec(d) => plain(*d),
                    _ => String::new(),
                })
                .unwrap_or_default(),
        ),
        ("cavity_plug", number_of(on(at::Kind::Plug))),
        ("cavity_seal", number_of(on(at::Kind::Seal))),
        ("wire_terminal", number_of(terminal)),
        (
            "terminal_core_size",
            range(hc::SECTION_MIN_KEY, hc::SECTION_MAX_KEY),
        ),
        ("terminal_material", of_terminal(hc::BASE_MATERIAL_KEY)),
        (
            "terminal_outside_diameter",
            of_terminal(pn::OUTSIDE_DIAMETER_KEY),
        ),
    ];
    // HPRJ-085: the coatings of the wire ends there.
    let coatings: Vec<(f64, String)> = wires
        .iter()
        .filter_map(|(w, s)| crate::harness_connections::coating(doc.get(*w)?, *s))
        .collect();
    let listed = |of: &dyn Fn(&(f64, String)) -> String| {
        let cells: Vec<String> = coatings.iter().map(of).collect();
        cells.join(&crate::harness_prefs::naming().values)
    };
    out.extend([
        ("coating", listed(&|_| "Yes".to_string())),
        ("coating_length", listed(&|c| mm(c.0))),
        ("coating_material", listed(&|c| c.1.clone())),
    ]);
    out.extend(crimp);
    out
}

fn protection_cell(doc: &Document, o: &Object, part: Option<&Object>, key: &str) -> Option<String> {
    let of_part = |k: &str| part.map(|p| text(p, k));
    Some(match key {
        "name" => o.text(hd::NAME_KEY).to_string(),
        "length" => mm(rounded(doc, protection_length(doc, o)?)),
        "passes_through" => passes_through(doc, o)
            .into_iter()
            .filter_map(|id| Some(doc.get(id)?.text(hd::NAME_KEY).to_string()))
            .collect::<Vec<_>>()
            .join(&crate::harness_prefs::naming().values),
        "length_correction" => of_part(hs::LENGTH_CORRECTION_KEY)?,
        "crossing" => of_part(hs::CROSSINGS_KEY)?,
        "density" => of_part(hs::DENSITY_KEY)?,
        "diameter" => of_part(hs::DIAMETER_KEY)?,
        "diameter_min" => of_part(hs::DIAMETER_MIN_KEY)?,
        "diameter_max" => of_part(hs::DIAMETER_MAX_KEY)?,
        "max_bundle_diameter" => of_part(hs::MAX_BUNDLE_KEY)?,
        "fill_ratio" => of_part(hs::FILL_RATIO_KEY)?,
        "overlap_length" => of_part(hs::OVERLAP_LENGTH_KEY)?,
        "overlap_ratio" => of_part(hs::OVERLAP_RATIO_KEY)?,
        "shrink_diameter" => of_part(hs::SHRINK_DIAMETER_KEY)?,
        "thickness" => of_part(hs::THICKNESS_KEY)?,
        "width" => of_part("part.width")?,
        _ => return None,
    })
}

/// What a protection passes through (HDOC-027): the leading parts, clips and cable ties on
/// the segments it covers.
pub fn passes_through(doc: &Document, o: &Object) -> Vec<ObjectId> {
    let Some(d) = o.parent else { return Vec::new() };
    let covered = pr::covers(o);
    doc.children(d)
        .filter(|p| hd::item_type(p).is_some_and(|t| t.is_leading() || t == ItemType::CableTie))
        .filter(|p| {
            // On one of its control points …
            let point = crate::harness_path_parts::on_point(p).and_then(|c| doc.get(c));
            if let Some(c) = point {
                return c.parent.is_some_and(|path| {
                    let at = hpa::control_points(doc, path)
                        .iter()
                        .position(|x| x.id == c.id);
                    // … whose place between the path's own ends counts from its first.
                    at.is_some_and(|k| {
                        covered
                            .iter()
                            .any(|s| s.organizer == path && (s.index == k || s.index == k + 1))
                    })
                });
            }
            // … or along the path, at a length.
            let Some(path) = ObjectId::parse(p.text(crate::harness_ties::ON_PATH_KEY))
                .and_then(|id| doc.get(id))
            else {
                return false;
            };
            let along = number(p, crate::harness_ties::AT_LENGTH_KEY).unwrap_or(0.0);
            let mut from = 0.0;
            (0..hpa::points(doc, path).len().saturating_sub(1)).any(|index| {
                let start = from;
                from += hr::span(doc, path, index);
                (start..=from).contains(&along)
                    && covered.contains(&hr::Segment {
                        organizer: path.id,
                        index,
                    })
            })
        })
        .map(|p| p.id)
        .collect()
}

/// The master data a part gives, whatever uses it.
fn part_data(doc: &Document, p: &Object, key: &str) -> Option<String> {
    let external = |kind| {
        hp::external_numbers(doc, p.id)
            .into_iter()
            .find(|n| n.kind == kind)
    };
    Some(match key {
        "variant_name" => text(p, "part.part_variant_description"),
        "type" => hl::item_type(p)?.label().to_string(),
        "part_description" => text(p, "part.description"),
        "designation_1" => text(p, "part.harness_designation_1"),
        "designation_2" => text(p, "part.harness_designation_2"),
        "designation_3" => text(p, "part.harness_designation_3"),
        "erp_number" => text(p, crate::parts::ERP_KEY),
        "internal_number" => external(hp::NumberType::Internal)?.number,
        "manufacturer" => text(p, crate::parts::MANUFACTURER_KEY),
        "manufacturer_number" => external(hp::NumberType::Manufacturer)
            .map(|n| n.number)
            .unwrap_or_else(|| text(p, "part.order_number")),
        "supplier" => text(p, crate::parts::SUPPLIER_KEY),
        "supplier_number" => external(hp::NumberType::Supplier)?.number,
        "library_version" => text(p, hp::REVISION_KEY),
        "part_status" => hp::status(p).label().to_string(),
        "lead_time" => text(p, hp::LEAD_TIME_KEY),
        "temperature_min" => text(p, "part.temperature_min"),
        "temperature_max" => text(p, "part.temperature_max"),
        "quantity_per_package" => text(p, "part.quantity_packaging"),
        "product_color" => text(p, hs::COLOR_KEY),
        "fixed_length" => text(p, hc::FIXED_LENGTH_KEY),
        "currency" => text(p, hp::CURRENCY_KEY),
        "bending_radius_factor" => number(p, hc::BENDING_FACTOR_KEY)
            .or_else(|| number(p, pn::BENDING_FACTOR_KEY))
            .map(plain)?,
        "alternative_parts" => crate::harness_part_extras::links(
            doc,
            p.id,
            crate::harness_part_extras::LinkKind::Alternative,
        )
        .iter()
        .map(|l| {
            l.text(crate::harness_part_extras::LINK_NUMBER_KEY)
                .to_string()
        })
        .collect::<Vec<_>>()
        .join(&crate::harness_prefs::naming().values),
        "capacity" => text(p, hs::CAPACITY_KEY),
        "rated_current" => text(p, hs::RATED_CURRENT_KEY),
        "resistance" => text(p, hs::RESISTANCE_KEY),
        "max_voltage" => text(p, hc::MAX_VOLTAGE_KEY),
        "power_consumption" => text(p, hs::POWER_CONSUMPTION_KEY),
        "power_dissipation" => text(p, hs::POWER_DISSIPATION_KEY),
        "response_time" => text(p, hs::RESPONSE_TIME_KEY),
        _ => return None,
    })
}

/// How many units of its part an entry takes: metres of what is counted by length, else
/// pieces. Costs, weights and orders are per such unit.
fn units(e: &Entry) -> f64 {
    e.quantity * e.length.map_or(1.0, |l| l / 1000.0)
}

/// What is ordered for entry `e` (HDOC-052): whole packages, at least the minimum order
/// quantity.
fn ordered(e: &Entry, p: &Object) -> f64 {
    let need = units(e);
    let package = number(p, "part.quantity_packaging").unwrap_or(0.0);
    let least = number(p, crate::harness_prototypes::MIN_ORDER_KEY).unwrap_or(0.0);
    let n = need.max(least);
    if package > 0.0 {
        ((n / package) - 1e-9).ceil() * package
    } else {
        n
    }
}

/// An entry's weight, kg: by its length when it has one, else by the piece.
pub fn weight(e: &Entry, p: &Object) -> Option<f64> {
    use crate::enclosure_weight as w;
    let each = || {
        number(p, w::PART_WEIGHT_FULL_KEY)
            .or_else(|| number(p, w::PART_WEIGHT_KEY))
            .or_else(|| number(p, "part.weight_part"))
    };
    match e.length {
        Some(_) => number(p, w::PART_WEIGHT_LENGTH_KEY).or_else(each),
        None => each(),
    }
    .map(|one| one * units(e))
}

/// An entry's cost: what it uses, or with `order` what is ordered for it.
pub fn cost(e: &Entry, p: &Object, order: bool) -> Option<f64> {
    let n = if order { ordered(e, p) } else { units(e) };
    Some(number(p, hp::COST_KEY)? * n)
}

fn part_cell(doc: &Document, e: &Entry, p: Option<&Object>, key: &str) -> Option<String> {
    use crate::enclosure_weight as w;
    // What needs no stored part: a row stays readable when its part left the project.
    match key {
        "part_number" => return Some(e.part.0.clone()),
        "variant" => return Some(e.part.1.clone()),
        "quantity" => return Some(plain(e.quantity)),
        "count" => return Some(e.objects.len().max(1).to_string()),
        "length" => return Some(mm(e.length? * e.quantity)),
        "quantity_length" => {
            return Some(match e.length {
                Some(l) => format!("{} mm", mm(l * e.quantity)),
                None => plain(e.quantity),
            });
        }
        "object_names" => {
            return Some(
                e.objects
                    .iter()
                    .filter_map(|o| Some(doc.get(*o)?.text(hd::NAME_KEY)))
                    .filter(|n| !n.is_empty())
                    .collect::<Vec<_>>()
                    .join(&crate::harness_prefs::naming().values),
            );
        }
        "name" if e.object.is_none() => return Some(String::new()),
        "bom_id" if !crate::harness_bom::in_reports(doc) => return Some(String::new()),
        "bom_id" => return crate::harness_bom::id_of(doc, &e.part.0, &e.part.1),
        _ => {}
    }
    let p = p?;
    let by_length = e.length.is_some();
    Some(match key {
        "order_quantity" => plain(ordered(e, p)),
        "cost_per_item" if !by_length => money(number(p, hp::COST_KEY)?),
        "cost_per_unit" => money(number(p, hp::COST_KEY)?),
        "raw_total_cost" => money(cost(e, p, false)?),
        "total_cost" => money(cost(e, p, true)?),
        "weight_per_item" if !by_length => plain(weight(
            &Entry {
                quantity: 1.0,
                ..e.clone()
            },
            p,
        )?),
        "weight_per_unit" => plain(number(p, w::PART_WEIGHT_LENGTH_KEY)?),
        "total_weight" => plain(weight(e, p)?),
        _ => return part_data(doc, p, key),
    })
}

/// Where object `o` belongs: its harness, its cable unit, its document and the project.
fn place_cell(doc: &Document, o: &Object, key: &str) -> Option<String> {
    let document = || {
        std::iter::successors(Some(o), |x| x.parent.and_then(|p| doc.get(p)))
            .find(|x| x.class == hpj::DOCUMENT_CLASS)
    };
    let harness = || {
        if o.class == hg::HARNESS_CLASS {
            return Some(o);
        }
        hg::harness_of(doc, o).and_then(|h| doc.get(h))
    };
    let unit = || {
        use crate::harness_cable_units as cu;
        if o.class == cu::CLASS {
            return Some(o);
        }
        cu::unit_of(doc, document()?.id, o.id).and_then(|u| doc.get(u))
    };
    Some(match key {
        "project" => doc
            .of_class(crate::props::class::PROJECT)
            .find(|p| p.parent.is_none())?
            .text("project_name")
            .to_string(),
        "document" => document()?.text(hpj::NAME_KEY).to_string(),
        "document_description" => document()?.text(hpj::DESCRIPTION_KEY).to_string(),
        "document_revision" => text(document()?, hd::REVISION_KEY),
        "harness" => harness()?.text(hd::NAME_KEY).to_string(),
        "harness_description" => harness()?.text(hg::DESCRIPTION_KEY).to_string(),
        "harness_erp_number" => harness()?.text(hg::ERP_KEY).to_string(),
        "harness_part_number" => harness()?.text(hg::PART_KEY).to_string(),
        "cable_unit" => unit()?.text(hd::NAME_KEY).to_string(),
        "cable_unit_description" => unit()?
            .text(crate::harness_cable_units::DESCRIPTION_KEY)
            .to_string(),
        "cable_unit_erp_number" => unit()?
            .text(crate::harness_cable_units::ERP_KEY)
            .to_string(),
        "cable_unit_part_number" => unit()?
            .text(crate::harness_cable_units::PART_KEY)
            .to_string(),
        "electrical_options" => {
            crate::harness_options::object_options(o).join(&crate::harness_prefs::naming().values)
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, apply_raw};
    use crate::harness_reports::{
        self as rep, Row,
        tests::{current, retype},
    };

    fn text(v: &str) -> Value {
        Value::Text(v.into())
    }

    /// Report `r`'s cell `key` in row `row`, with only that column shown.
    fn shown(doc: &mut Document, r: ObjectId, keys: &str) -> Vec<Row> {
        apply_raw(doc, vec![Change::set(r, rep::COLUMNS_KEY, text(keys))]);
        rep::rows(&current(doc, r))
    }

    fn connector_part(doc: &Document) -> ObjectId {
        doc.of_class(crate::parts::CLASS)
            .find(|p| p.text(crate::parts::NUMBER_KEY) == "C-2")
            .unwrap()
            .id
    }

    #[test]
    fn numbers_are_told_from_words_made_of_digits() {
        for k in [
            "length",
            "stripping_length_from",
            "raw_total_cost",
            "cost_per_unit",
        ] {
            assert!(numeric(k), "{k}");
        }
        for k in [
            "part_number",
            "erp_number",
            "cable_unit",
            "from_pin",
            "coating_material_to",
        ] {
            assert!(!numeric(k), "{k}");
        }
    }

    #[test]
    fn the_sets_have_the_specified_keywords_each_once() {
        // HDOC-052: a spot check per group of the specification.
        let has = |t: ReportType, keys: &[&str]| {
            for k in keys {
                assert!(registry(t).iter().any(|c| c.key == *k), "{t:?}: {k}");
            }
        };
        for t in ReportType::ALL {
            has(
                t,
                &[
                    "harness_erp_number",
                    "designation_3",
                    "lead_time",
                    "raw_total_cost",
                ],
            );
            has(t, t.default_columns());
            let mut keys: Vec<&str> = registry(t).iter().map(|c| c.key.as_ref()).collect();
            keys.sort_unstable();
            keys.windows(2)
                .for_each(|w| assert_ne!(w[0], w[1], "{t:?}"));
        }
        for t in [ReportType::Cable, ReportType::WireList] {
            has(
                t,
                &[
                    "from_object_structureless",
                    "to_crimp_applicator_id",
                    "residual_insulation_length_to",
                    "twisted_with",
                    "label_text",
                ],
            );
        }
        has(
            ReportType::WireList,
            &["electrical_class", "separation_code"],
        );
        has(
            ReportType::SpecialComponents,
            &["response_time", "position_z"],
        );
        has(
            ReportType::ConnectableObject,
            &["rotation_z", "cavity_size"],
        );
        has(
            ReportType::SurfaceProtection,
            &["fill_ratio", "length_correction"],
        );
    }

    #[test]
    fn costs_weights_and_orders_follow_the_part_and_their_totals() {
        let (mut doc, r) = rep::tests::slice();
        let part = connector_part(&doc);
        apply_raw(
            &mut doc,
            vec![
                Change::set(part, hp::COST_KEY, Value::Dec(1.5)),
                Change::set(part, hp::CURRENCY_KEY, text("EUR")),
                Change::set(part, "part.quantity_packaging", Value::Dec(5.0)),
                Change::set(
                    part,
                    crate::enclosure_weight::PART_WEIGHT_KEY,
                    Value::Dec(0.2),
                ),
                Change::set(part, hp::LEAD_TIME_KEY, text("14")),
            ],
        );
        retype(&mut doc, r, ReportType::BomAggregated, &[]);
        let rows = shown(
            &mut doc,
            r,
            "part_number,quantity,object_names,raw_total_cost,order_quantity,total_cost,\
             total_weight,lead_time",
        );
        // Two connectors; a package holds five, so five are ordered.
        assert_eq!(
            rows[0].cells,
            ["C-2", "2", "X1, X2", "3.00", "5", "7.50", "0.4", "14"]
        );
        // HDOC-053: the totals of cost, weight and lead time.
        assert_eq!(rows[2].kind, RowKind::Totals);
        assert_eq!(
            rows[2].cells,
            ["Total", "", "", "3.00", "", "7.50", "0.4", "14"]
        );
    }

    #[test]
    fn a_wire_row_knows_both_its_ends() {
        // HDOC-052 AC: a cable report keyword is filled for each wire row.
        let (mut doc, r) = rep::tests::slice();
        let x1 = doc
            .iter()
            .find(|o| o.text(hd::NAME_KEY) == "X1")
            .unwrap()
            .id;
        let part = connector_part(&doc);
        apply_raw(
            &mut doc,
            vec![
                Change::set(x1, hd::NAME_KEY, text("=A1+B2-X1")),
                Change::set(x1, FUNCTION_TEXT_KEY, text("Head lamp")),
                Change::set(part, crate::parts::ERP_KEY, text("ERP-7")),
            ],
        );
        let rows = shown(
            &mut doc,
            r,
            "name,from_object_structureless,to_object_structureless,from_function_text,\
             from_object_erp_number,to_plug,parent_bundles,fixed_extra_length_from",
        );
        assert_eq!(
            rows[0].cells[1..],
            [
                "-X1",
                "X2",
                "Head lamp",
                "ERP-7",
                "1",
                rows[0].cells[6].as_str(),
                "3.0"
            ]
        );
        // W1 runs through the bundle, W2 beside it.
        assert!(!rows[0].cells[6].is_empty());
        assert!(rows[1].cells[6].is_empty());
    }

    #[test]
    fn a_wire_row_shows_the_crimp_applicator_chosen_for_its_terminal() {
        use crate::part_reference::{store, store_parts, stored};
        let (mut doc, r) = rep::tests::slice();
        let mut lib = Document::new();
        for (n, t) in [
            ("T", ItemType::WireTerminal),
            ("A1", ItemType::CrimpApplicator),
            ("A2", ItemType::CrimpApplicator),
        ] {
            let mut p = Object::new(crate::parts::CLASS);
            p.props.insert_raw(crate::parts::NUMBER_KEY, 0, text(n));
            p.props.insert_raw(hl::TYPE_KEY, 0, text(t.key()));
            if n == "T" {
                p.props.insert_raw(hc::APPLICATORS_KEY, 0, text("A1\nA2"));
            } else {
                p.props
                    .insert_raw(hc::TOOL_OPTIONS_KEY, 0, text(&format!("Die {n}")));
            }
            lib.insert(p);
        }
        // HPRT-034: the applicators come into the project with the terminal.
        let cs = store_parts(&doc, &lib, &[("T".into(), String::new())]).unwrap();
        apply_raw(&mut doc, cs);
        assert!(store(&doc).is_some() && stored(&doc, "A2", "").is_some());
        let wire = doc
            .iter()
            .find(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "wire")
            .unwrap();
        let (w, document) = (wire.id, wire.parent.unwrap());
        let (t, c) = at::place_terminal_on_end(&doc, document, w, EndSide::A, "T", "").unwrap();
        apply_raw(&mut doc, vec![c]);
        let columns = "from_wire_terminal,from_crimp_applicator,from_tool_options";
        let row = |doc: &mut Document| {
            shown(doc, r, columns)
                .into_iter()
                .find(|x| x.cells[0] == "T")
                .unwrap()
                .cells
        };
        // The first of the list until another is chosen.
        assert_eq!(row(&mut doc), ["T", "A1", "Die A1"]);
        let terminal = doc.get(t).unwrap();
        assert!(at::choose_applicator(&doc, terminal, "T").is_err());
        let c = at::choose_applicator(&doc, terminal, "A2").unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(row(&mut doc), ["T", "A2", "Die A2"]);
    }

    #[test]
    fn a_row_shows_free_properties_and_master_data_as_columns() {
        let (mut doc, r) = rep::tests::slice();
        let part = connector_part(&doc);
        let free = crate::harness_part_extras::set_free_properties(
            doc.get(part).unwrap(),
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
                Change::set(
                    part,
                    hl::TYPE_KEY,
                    Value::Text(hl::ItemType::Connector.key().into()),
                ),
            ],
        );
        retype(&mut doc, r, ReportType::ConnectableObject, &[]);
        let rows = shown(&mut doc, r, "userdef_Colour_x0020_code,master_part_number");
        assert_eq!(rows[0].cells, ["RD", "C-2"]);
        assert_eq!(
            rep::header(&doc, doc.get(r).unwrap(), None),
            ["Colour code", "part_number"]
        );
        // HDOC-075: the document has the object type before the name.
        let on = |k: &str, v| Change::set(r, k, v);
        use crate::harness_doc_prefs as dp;
        apply_raw(
            &mut doc,
            vec![
                on(dp::TYPE_PREFIX_KEY, Value::Bool(true)),
                on(dp::PREFIX_DELIMITER_KEY, Value::Text(": ".into())),
            ],
        );
        assert_eq!(
            rep::header(&doc, &current(&doc, r), None),
            ["Connector: Colour code", "part_number"]
        );
    }

    #[test]
    fn harnesses_group_by_their_part_number() {
        // HDOC-056.
        let (mut doc, r) = rep::tests::slice();
        let ws = rep::sources(doc.get(r).unwrap())[0].document;
        let h = rep::sources(doc.get(r).unwrap())[0].harness;
        let (h2, c) = hg::create(&doc, ws, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        // The variant the report covers: the workspace's parent.
        let variant = Object::new(hpj::VARIANT_CLASS);
        let v = variant.id;
        doc.insert(variant);
        doc.get_mut(ws).unwrap().parent = Some(v);
        doc.get_mut(r).unwrap().parent = Some(v);
        apply_raw(
            &mut doc,
            vec![
                Change::set(h, hg::PART_KEY, text("H-1")),
                Change::set(h2, hg::PART_KEY, text("H-1")),
            ],
        );
        retype(&mut doc, r, ReportType::WireHarnesses, &[]);
        assert_eq!(shown(&mut doc, r, "name,quantity").len(), 2);
        retype(&mut doc, r, ReportType::WireHarnesses, &["group_by_part"]);
        let rows = shown(&mut doc, r, "part_number,quantity,count");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cells, ["H-1", "2", "2"]);
    }

    #[test]
    fn a_turn_reads_as_angles_about_the_axes() {
        let mut o = Object::new(hd::PLACEMENT_CLASS);
        let h = std::f64::consts::FRAC_1_SQRT_2;
        for (k, v) in hd::TRANSFORM_KEYS[3..7].iter().zip([h, 0.0, 0.0, h]) {
            o.props.insert_raw(k, 0, Value::Dec(v));
        }
        let t = turns(&o);
        assert!(t[0].abs() < 1e-9 && t[1].abs() < 1e-9 && (t[2] - 90.0).abs() < 1e-9);
    }
}
