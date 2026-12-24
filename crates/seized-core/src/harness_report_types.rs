//! The rows of the harness report types (T10.74, T14.24; ADR-0159, ADR-0284; spec HDOC-055,
//! HDOC-056): which entries each type has for the harnesses it covers, and which sub-rows
//! its settings add. What stands in their cells is `harness_report_cells`'s. The tables on
//! nailboards and cable drawings show the same entries.

use crate::harness_accessories as ha;
use crate::harness_attached as at;
use crate::harness_cable as hc;
use crate::harness_cable_place as cp;
use crate::harness_cable_units as cu;
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_nailboard::{Source, source_members, source_objects};
use crate::harness_pins as pn;
use crate::harness_project::{self as hpj, DocKind};
use crate::harness_protection as pr;
use crate::harness_report_cells::{self as cells, Entry, cell, part_of};
use crate::harness_reports::{ReportType, RowKind, natural};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// HDOC-068: whether the aggregated bill of materials merges the variants of a part, on
/// the project root.
pub const GROUP_VARIANTS_KEY: &str = "project.harness_group_variants";

/// What a report or a drawing table asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    pub kind: ReportType,
    /// The harnesses and cable units covered.
    pub sources: Vec<Source>,
    /// The electrical configuration the harnesses are taken in, none for all of them.
    pub config: Option<ObjectId>,
    /// The switched-on settings (HDOC-056).
    pub settings: Vec<String>,
}

impl Query {
    fn on(&self, key: &str) -> bool {
        self.settings.iter().any(|k| k == key)
    }
}

/// Every harness, or with `units` every cable unit, of the 3D documents of `variant`
/// (HDOC-054: the wire harnesses and cable units reports cover all of them).
pub fn whole_variant(doc: &Document, variant: ObjectId, units: bool) -> Vec<Source> {
    [DocKind::Workspace, DocKind::Workdesk, DocKind::Cablespace]
        .into_iter()
        .flat_map(|k| hpj::documents(doc, variant, k))
        .flat_map(|d| {
            let of = if units {
                cu::units(doc, d.id)
            } else {
                hg::harnesses(doc, d.id)
            };
            of.into_iter().map(move |h| Source {
                document: d.id,
                harness: h.id,
            })
        })
        .collect()
}

fn stored<'d>(doc: &'d Document, o: &Object) -> Option<&'d Object> {
    let (n, v) = part_of(o);
    crate::part_reference::stored(doc, &n, &v)
}

fn is_path(o: &Object, kind: &str) -> bool {
    o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == kind
}

/// An accessory's amount (HPRT-010): a count, or a length in mm.
fn amount(text: &str) -> (f64, Option<f64>) {
    let t = text.trim();
    let digits = t
        .trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace())
        .replace(',', ".");
    let Ok(n) = digits.trim().parse::<f64>() else {
        return (1.0, None);
    };
    match t[digits.len().min(t.len())..].trim() {
        "" => (n, None),
        "m" => (1.0, Some(n * 1000.0)),
        "cm" => (1.0, Some(n * 10.0)),
        _ => (1.0, Some(n)),
    }
}

/// The entry of accessory `a`: its host and its amount.
pub fn accessory(doc: &Document, kind: RowKind, a: &Object) -> Entry {
    let host = ObjectId::parse(a.text(ha::HOST_KEY)).and_then(|h| doc.get(h));
    let text = a.text(ha::AMOUNT_KEY);
    let mut e = Entry::of(doc, kind, a)
        .with("host", host.map_or("", |h| h.text(hd::NAME_KEY)))
        .with("amount", if text.is_empty() { "1" } else { text });
    if a.class == ha::CLASS {
        // HDOC-061: an accessory without graphics is named after what it is on.
        let host = host.map_or("", |h| h.text(hd::NAME_KEY));
        let part = a.text(ha::PART_KEY);
        let by = crate::harness_prefs::naming().accessory;
        if !host.is_empty() && !part.is_empty() {
            e = e.with("name", format!("{host}{by}{part}"));
        }
        (e.quantity, e.length) = amount(text);
    }
    e
}

/// The accessories among `objects`: those no graphics have, and the attached seals, plugs
/// and terminals; graphical ones are placed parts.
fn is_accessory(o: &Object) -> bool {
    // HPRJ-059: a terminal several wires share is one.
    let counted = || o.text(at::SHOWN_KEY).is_empty() && o.text(at::SHARED_KEY).is_empty();
    o.class == ha::CLASS || o.class == at::CLASS && counted()
}

/// Every piece the bills of materials count (HDOC-026, HDOC-055): placed parts (an assembly
/// or device broken up by its parts), accessories, wires, cables, ducts and protections;
/// parts kept out of bills of materials left out.
pub fn bill(doc: &Document, objects: &[&Object]) -> Vec<Entry> {
    let counted = |p: Option<&Object>| p.is_none_or(crate::harness_part::in_bill_of_materials);
    let mut out = Vec::new();
    for o in objects {
        let part = stored(doc, o);
        if o.class == hd::PLACEMENT_CLASS {
            if let Some(p) = part.filter(|p| breaks_up(p)) {
                out.extend(
                    contents(doc, p, o, RowKind::Main)
                        .into_iter()
                        .map(|(_, e)| e)
                        .filter(|e| {
                            counted(crate::part_reference::stored(doc, &e.part.0, &e.part.1))
                        }),
                );
            } else if counted(part) {
                out.push(Entry::of(doc, RowKind::Main, o));
            }
        } else if is_accessory(o) {
            if counted(part) {
                out.push(accessory(doc, RowKind::Main, o));
            }
        } else if (o.class == pr::CLASS
            || o.class == pr::SHRINK_CLASS
            // A cable's wires are the cable's.
            || o.class == hd::PATH_CLASS && cp::cable_of(o).is_none())
            && !part_of(o).0.is_empty()
            && counted(part)
        {
            out.push(Entry::of(doc, RowKind::Main, o));
        }
    }
    out
}

/// Whether part `p` is made of other parts.
pub fn is_assembly(p: &Object) -> bool {
    matches!(
        hl::item_type(p),
        Some(ItemType::Assembly | ItemType::Device)
    )
}

/// The accessories the parts of assembly or device `p` have inside it: the non-graphical
/// items of its content.
pub fn accessories_inside(doc: &Document, p: &Object) -> Vec<Entry> {
    stored(doc, p)
        .filter(|part| is_assembly(part))
        .map(|part| contents(doc, part, p, RowKind::Main))
        .unwrap_or_default()
        .into_iter()
        .filter(|(i, _)| !i.graphical)
        .map(|(_, e)| {
            let n = cell(doc, &e, "quantity_length");
            e.with("amount", n)
        })
        .collect()
}

/// The category of the accessories of an assembly or device its parts replace (HWS-011,
/// HDOC-026).
pub const OTHERS: &str = "Others";

/// The accessories among `objects`, each under the part it serves; the own ones of an assembly
/// or device its parts replace under Others, and its parts' accessories under it either way.
fn accessories(doc: &Document, objects: &[&Object]) -> Vec<Entry> {
    let graphical = |o: &Object| o.class == hd::PLACEMENT_CLASS && !o.text(ha::HOST_KEY).is_empty();
    let name = |o: &Object| o.text(hd::NAME_KEY).to_string();
    let own = objects.iter().filter(|o| is_accessory(o) || graphical(o));
    let mut out: Vec<Entry> = own
        .map(|a| {
            let host = ObjectId::parse(a.text(ha::HOST_KEY)).and_then(|h| doc.get(h));
            let replaced = host.and_then(|h| stored(doc, h)).is_some_and(breaks_up);
            let category = if replaced {
                OTHERS.to_string()
            } else {
                host.map_or(String::new(), name)
            };
            accessory(doc, RowKind::Main, a).with("category", category)
        })
        .collect();
    let placed = objects.iter().filter(|o| o.class == hd::PLACEMENT_CLASS);
    out.extend(placed.flat_map(|p| {
        accessories_inside(doc, p)
            .into_iter()
            .map(|e| e.with("category", name(p)).with("host", name(p)))
    }));
    out
}

/// Whether part `p` is an assembly or device whose parts replace it in bills (HWS-011).
pub fn breaks_up(p: &Object) -> bool {
    is_assembly(p)
        && p.get(crate::harness_path_parts::BREAK_UP_KEY)
            .and_then(Value::as_bool)
            == Some(true)
}

/// The parts of assembly or device part `part`, placed as `p` (HPRT-029), each with its item
/// in the part. Their entries are the parts, not the placement.
pub fn contents(
    doc: &Document,
    part: &Object,
    p: &Object,
    kind: RowKind,
) -> Vec<(crate::harness_part_logic::Insert, Entry)> {
    crate::harness_part_logic::contents(doc, part.id)
        .into_iter()
        .map(|(_, i)| {
            let mut e = Entry::new(kind, None);
            e.host = Some(p.id);
            e.part = (i.number.clone(), i.variant.clone());
            e.length = i.length;
            e.objects = vec![p.id];
            (i, e.with("name", p.text(hd::NAME_KEY)))
        })
        .collect()
}

/// The aggregated bill: a row per part, by number and variant; variants merge when the
/// project groups them and suppliers stay apart when asked. Merged rows show "-" where
/// they differ.
fn aggregated(doc: &Document, objects: &[&Object], separately: bool) -> Vec<Entry> {
    let grouped = doc
        .of_class(crate::props::class::PROJECT)
        .find(|o| o.parent.is_none())
        .and_then(|r| r.get(GROUP_VARIANTS_KEY))
        .and_then(Value::as_bool)
        == Some(true);
    let mut out: Vec<Entry> = Vec::new();
    for e in bill(doc, objects) {
        let same = |x: &Entry| {
            x.part.0 == e.part.0
                && (grouped || x.part.1 == e.part.1)
                && x.length.is_some() == e.length.is_some()
                && (!separately || cell(doc, x, "supplier") == cell(doc, &e, "supplier"))
        };
        match out.iter_mut().find(|x| same(x)) {
            Some(x) => {
                if x.part.1 != e.part.1 {
                    x.own.retain(|(k, _)| *k != "variant");
                    x.own.push(("variant", "-".into()));
                }
                if cell(doc, x, "supplier") != cell(doc, &e, "supplier") {
                    x.own.push(("supplier", "-".into()));
                }
                let n = x.quantity + e.quantity;
                x.length = x
                    .length
                    .zip(e.length)
                    .map(|(a, b)| (a * x.quantity + b * e.quantity) / n);
                x.quantity = n;
                x.objects.extend(e.objects);
            }
            // A row of many objects is none of them: only the part speaks for it.
            None => out.push(Entry { object: None, ..e }),
        }
    }
    out.sort_by(|a, b| a.part.cmp(&b.part));
    out
}

/// The rows below cable `cable`: its wires and its other content, in the order of its
/// part's tree. A wire laid in the document is that wire, with its ends and lengths.
fn cable_content(doc: &Document, cable: &Object, wires: bool, other: bool) -> Vec<Entry> {
    let Some(part) = stored(doc, cable) else {
        return Vec::new();
    };
    let laid = cable
        .parent
        .map(|d| cp::content(doc, d, cable.id))
        .unwrap_or_default();
    let mut out = Vec::new();
    let mut stack: Vec<&Object> = hc::children(doc, part.id).into_iter().rev().collect();
    while let Some(n) = stack.pop() {
        let is_wire = hc::node_kind(n) == Some(hc::Node::Wire);
        if is_wire && wires || !is_wire && other {
            let path = laid
                .iter()
                .find(|p| p.text(cp::NODE_KEY) == n.id.to_string())
                .filter(|_| is_wire);
            let mut e = match path {
                Some(p) => Entry::of(doc, RowKind::Sub, p),
                None => Entry::new(RowKind::Sub, Some(n.id)),
            };
            e.host = Some(cable.id);
            out.push(e);
        }
        stack.extend(hc::children(doc, n.id).into_iter().rev());
    }
    out
}

/// Placed part `p` with a row per pin after it when `pins`.
fn with_pins(doc: &Document, p: &Object, pins: bool) -> Vec<Entry> {
    let mut out = vec![Entry::of(doc, RowKind::Main, p)];
    if let Some(part) = stored(doc, p).filter(|_| pins) {
        for pin in pn::top_pins(doc, part.id) {
            let mut e = Entry::new(RowKind::Sub, Some(pin.id));
            e.host = Some(p.id);
            e.own = cells::pin_cells(doc, p, part, pin);
            e.own.push(("name", p.text(hd::NAME_KEY).to_string()));
            out.push(e);
        }
    }
    out
}

/// Assembly or device `p` (HDOC-026): its composition and, over all its parts and
/// accessories, its total weight; the parts and accessories below it when asked.
fn assembly(doc: &Document, p: &Object, parts: bool, accessories: bool) -> Vec<Entry> {
    let name = p.text(hd::NAME_KEY);
    let below = |mut e: Entry| {
        e.host = Some(p.id);
        e.with("assembly_name", name).with("part_of", name)
    };
    let contents: Vec<Entry> = stored(doc, p)
        .map(|part| contents(doc, part, p, RowKind::Sub))
        .unwrap_or_default()
        .into_iter()
        .map(|(_, e)| below(e))
        .collect();
    let extra: Vec<Entry> = p
        .parent
        .map(|d| ha::of_host(doc, d, p.id))
        .unwrap_or_default()
        .into_iter()
        .map(|a| below(accessory(doc, RowKind::Sub, a)).with("type", "Accessory"))
        .collect();
    let mut main = Entry::of(doc, RowKind::Main, p).with("assembly_name", name);
    let composition: Vec<&str> = contents.iter().map(|e| e.part.0.as_str()).collect();
    main = main.with("composition", crate::harness_prefs::list(&composition));
    let weights: Vec<f64> = contents
        .iter()
        .chain(&extra)
        .filter_map(|e| {
            let part = crate::part_reference::stored(doc, &e.part.0, &e.part.1)?;
            cells::weight(e, part)
        })
        .collect();
    if !contents.is_empty() && !weights.is_empty() {
        main = main.with("total_weight", cells::plain(weights.iter().sum()));
    }
    let mut out = vec![main];
    if parts {
        out.extend(contents);
    }
    if accessories {
        out.extend(extra);
    }
    out
}

/// The harnesses or cable units `sources` themselves, a row each, or with `by_part` one
/// per part number whatever else differs (HDOC-027, HDOC-056).
fn containers(doc: &Document, sources: &[Source], by_part: bool) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for s in sources {
        let Some(h) = doc.get(s.harness) else {
            continue;
        };
        let n = source_members(doc, s).len().to_string();
        let part = if h.class == cu::CLASS {
            h.text(cu::PART_KEY)
        } else {
            h.text(hg::PART_KEY)
        };
        let mut e = Entry::new(RowKind::Main, Some(h.id));
        e.part.0 = part.to_string();
        e.own = vec![("members", n.clone()), ("content", n)];
        // Without a part number a harness is one of its own.
        let same = |x: &&mut Entry| by_part && !part.is_empty() && x.part.0 == part;
        match out.iter_mut().find(same) {
            Some(x) => {
                let name = format!("{}, {}", cell(doc, x, "name"), h.text(hd::NAME_KEY));
                x.quantity += 1.0;
                x.objects.push(h.id);
                x.object = None;
                x.own = vec![("name", name)];
            }
            None => out.push(e),
        }
    }
    if by_part {
        out.sort_by(|a, b| a.part.cmp(&b.part));
    } else {
        out.sort_by_key(|e| natural(&cell(doc, e, "name")));
    }
    out
}

/// The entries of `q`, main rows each followed by the sub-rows its settings ask for.
pub fn entries(doc: &Document, q: &Query) -> Vec<Entry> {
    let mut objects = source_objects(doc, &q.sources, q.config.and_then(|c| doc.get(c)));
    if q.kind != ReportType::BomAggregated {
        objects.sort_by_key(|o| natural(o.text(hd::NAME_KEY)));
    }
    let main = |o: &&Object| Entry::of(doc, RowKind::Main, o);
    let placements = |want: &dyn Fn(ItemType, &Object) -> bool| -> Vec<&Object> {
        objects
            .iter()
            .copied()
            .filter(|p| p.class == hd::PLACEMENT_CLASS)
            .filter(|p| hd::item_type(p).is_some_and(|t| want(t, p)))
            .collect()
    };
    match q.kind {
        ReportType::Accessory => accessories(doc, &objects),
        ReportType::AssemblyDevice => {
            placements(&|t, _| matches!(t, ItemType::Assembly | ItemType::Device))
                .into_iter()
                .flat_map(|p| assembly(doc, p, q.on("show_sub_parts"), q.on("show_accessories")))
                .collect()
        }
        ReportType::BomAggregated => aggregated(doc, &objects, q.on("suppliers_separately")),
        ReportType::BomSingleLine => bill(doc, &objects),
        ReportType::Cable => cables(
            doc,
            &objects,
            q.on("show_wires"),
            q.on("show_other_content"),
        ),
        ReportType::CableUnits | ReportType::WireHarnesses => {
            containers(doc, &q.sources, q.on("group_by_part"))
        }
        ReportType::ConnectableObject => placements(&|t, p| {
            // HWS-004: what a prefabricated cable carries is a part of the cable.
            !t.is_special_component()
                && p.text(crate::harness_cable_map::PREFAB_KEY).is_empty()
                && stored(doc, p).is_some_and(|part| !pn::top_pins(doc, part.id).is_empty())
        })
        .into_iter()
        .flat_map(|p| with_pins(doc, p, q.on("show_pins")))
        .collect(),
        ReportType::SpecialComponents => placements(&|t, _| t.is_special_component())
            .into_iter()
            .flat_map(|p| with_pins(doc, p, q.on("show_pins")))
            .collect(),
        ReportType::SurfaceProtection => objects
            .iter()
            .filter(|p| p.class == pr::CLASS || p.class == pr::SHRINK_CLASS)
            .map(main)
            .collect(),
        ReportType::WireList => {
            // HDOC-056: the cables first, each followed by its content when asked.
            let content = q.on("show_cable_content");
            let mut out = if q.on("show_cables") {
                cables(doc, &objects, content, content)
            } else {
                Vec::new()
            };
            // A wire shown below its cable is not shown again.
            let shown: Vec<Option<ObjectId>> = out.iter().map(|e| e.object).collect();
            out.extend(
                objects
                    .iter()
                    .filter(|w| is_path(w, "wire") && !shown.contains(&Some(w.id)))
                    .map(main),
            );
            out
        }
    }
}

fn cables(doc: &Document, objects: &[&Object], wires: bool, other: bool) -> Vec<Entry> {
    objects
        .iter()
        .filter(|c| is_path(c, "cable"))
        .flat_map(|c| {
            std::iter::once(Entry::of(doc, RowKind::Main, c))
                .chain(cable_content(doc, c, wires, other))
        })
        .collect()
}
