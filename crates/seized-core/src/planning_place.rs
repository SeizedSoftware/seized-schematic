//! Placing pre-planning in the detailed planning (T7.27, T14.22, ADR-0113, ADR-0278; spec
//! PRE-020, PRE-021, PRE-025, PRE-026, PRE-028): functions made of planning objects, their
//! templates and PLC addresses, segments assigned to existing objects, and what a macro
//! placed for a planning object takes over from it.

use crate::command::Change;
use crate::device_tag::Completion;
use crate::draft::Draft;
use crate::function::{self, Function, Representation};
use crate::function_template as ft;
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::planning::{self as pl, LINK_KEY, MACRO_ID_FUNCTION_KEY};
use crate::segments as sg;
use crate::value::Value;

/// The template or PLC address a function stands for, besides its segment.
pub const ITEM_KEY: &str = "segment.linked_item";
/// The segment a placed macro was placed for, at every object of the insertion (PRE-024).
pub const MACRO_OF_KEY: &str = "segment.macro_of";
/// A page made from a planning object's macro (PRE-025).
pub const GENERATED_PAGE_KEY: &str = "generated_by_pre_planning";

/// What is placed or assigned: a segment, or one of its templates or PLC addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub segment: ObjectId,
    pub part: Option<ObjectId>,
}

impl Item {
    pub fn segment(id: ObjectId) -> Item {
        Item {
            segment: id,
            part: None,
        }
    }
}

/// Where new functions go and how they show: the page dropped on, if known, and the
/// representation type chosen (PRE-020: whatever the page's type is).
#[derive(Debug, Clone, Copy, Default)]
pub struct Target {
    pub page: Option<ObjectId>,
    pub representation: Option<Representation>,
}

/// Sets value `key` of `id`, or takes it away when `text` is empty.
fn put(id: ObjectId, key: &str, text: String) -> Change {
    Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: (!text.is_empty()).then_some(Value::Text(text)),
    }
}

/// The structure identifiers of planning object `seg` for its functions (PRE-028): its
/// complete ones, and `page`'s where it has none.
fn structure(
    doc: &Document,
    seg: &Object,
    page: Option<&Object>,
    c: &Completion,
) -> Vec<(Block, String)> {
    DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device)
        .map(|b| {
            let own = sg::complete(doc, seg, *b, &c.syntax);
            let v = match page {
                Some(p) if own.is_empty() => p.text(b.key()).to_string(),
                _ => own,
            };
            (*b, v)
        })
        .collect()
}

/// `base`, or when one of `taken` is it, `base` with the subcounter after the highest given
/// out (PRE-028): `M1`, `M1.1`, `M1.2`.
fn unique(base: &str, sep: &str, taken: &[&str]) -> String {
    if !taken.contains(&base) {
        return base.to_string();
    }
    let counter = |s: &str| {
        (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            .then(|| s.parse::<u64>().ok())
            .flatten()
    };
    let stem = match base.rsplit_once(sep) {
        Some((stem, n)) if !sep.is_empty() && counter(n).is_some() => stem,
        _ => base,
    };
    let highest = taken
        .iter()
        .filter_map(|t| counter(t.strip_prefix(stem)?.strip_prefix(sep)?))
        .max()
        .unwrap_or(0);
    format!("{stem}{sep}{}", highest + 1)
}

/// The device identifiers in the structure `blocks` of functions not linked to `seg`.
fn taken<'a>(doc: &'a Document, seg: ObjectId, blocks: &[(Block, String)]) -> Vec<&'a str> {
    doc.of_class(function::CLASS)
        .filter(|f| pl::linked_segment(f) != Some(seg))
        .filter(|f| blocks.iter().all(|(b, v)| f.text(b.key()) == v))
        .map(|f| f.text(Block::Device.key()).trim_start_matches('?'))
        .filter(|d| !d.is_empty())
        .collect()
}

/// The DT of a function of planning object `seg` (PRE-028): the object's structure
/// identifiers and those of `page`; its product aspect, made unique by a subcounter; or,
/// where it has none or only a question mark and an identifier (`?M`), the next number the
/// online numbering gives `definition`, below the product aspects of the segments above.
/// Every function of one object has one DT.
pub fn device_tag(
    doc: &Document,
    seg: &Object,
    page: Option<&Object>,
    definition: &str,
    letters: &str,
    c: &Completion,
) -> Vec<(Block, String)> {
    let mut tag = structure(doc, seg, page, c);
    let sep = c.syntax.separator(Block::Device);
    let own = seg.text(sg::component_key(Block::Device)).trim();
    let taken = taken(doc, seg.id, &tag);
    let device = if !own.is_empty() && !own.starts_with('?') {
        let base = sg::complete(doc, seg, Block::Device, &c.syntax);
        // What its functions have already stays while it is still theirs alone.
        let current = pl::linked_functions(doc, seg.id)
            .iter()
            .filter_map(|id| doc.get(*id))
            .map(|f| f.text(Block::Device.key()))
            .find(|d| {
                !taken.contains(d)
                    && d.strip_prefix(base.as_str())
                        .and_then(|r| r.strip_prefix(sep))
                        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            });
        Some(current.map_or_else(|| unique(&base, sep, &taken), str::to_string))
    } else if let Some(same) = pl::linked_functions(doc, seg.id)
        .iter()
        .filter_map(|id| doc.get(*id))
        .map(|f| f.text(Block::Device.key()))
        .find(|d| !d.is_empty())
    {
        Some(same.to_string())
    } else {
        // The identifier the object asks for beats the definition's and the macro's.
        let wanted = own.trim_start_matches('?').trim();
        let from_symbol = || {
            crate::project_symbols::for_definition(doc, definition)
                .map(|(_, s)| s.letters().to_string())
                .unwrap_or_default()
        };
        let identifier = if !wanted.is_empty() {
            wanted.to_string()
        } else if !letters.is_empty() {
            letters.to_string()
        } else {
            match c.online.identifier(definition, "") {
                "" => from_symbol(),
                id => id.to_string(),
            }
        };
        let above = seg
            .parent
            .and_then(|p| doc.get(p))
            .filter(|p| p.class == sg::CLASS)
            .map(|p| sg::complete(doc, p, Block::Device, &c.syntax))
            .unwrap_or_default();
        let numbered = crate::numbering::device_identifier(
            doc,
            &crate::numbering::Placement {
                blocks: &tag,
                page,
                at: None,
            },
            definition,
            &identifier,
            &c.online,
            false,
        );
        match numbered {
            Some(id) if above.is_empty() => Some(id),
            // Below another product aspect: numbered among those there.
            Some(_) => (1u64..)
                .map(|n| format!("{above}{sep}{identifier}{n}"))
                .find(|d| !taken.contains(&d.as_str())),
            None if above.is_empty() => None,
            None => Some(above),
        }
    };
    tag.push((Block::Device, device.unwrap_or_default()));
    tag
}

/// The product aspect of `seg` alone, or nothing where it leaves the number to the online
/// numbering: what an update may renew (PRE-024).
pub fn fixed_device(doc: &Document, seg: &Object, c: &Completion) -> bool {
    let own = seg.text(sg::component_key(Block::Device)).trim();
    !own.is_empty()
        && !own.starts_with('?')
        && !sg::complete(doc, seg, Block::Device, &c.syntax).is_empty()
}

/// The definition a function for PLC address `row` takes (PRE-020): the I/O point with one
/// connection point of its direction and data type.
pub fn plc_definition(row: &Object) -> Option<&'static str> {
    use crate::plc::Kind;
    let kind = match pl::io_kind(row)? {
        pl::Io::BinaryInput | pl::Io::CounterInput => Kind::DigitalInput,
        pl::Io::BinaryOutput => Kind::DigitalOutput,
        pl::Io::AnalogInput => Kind::AnalogInput,
        pl::Io::AnalogOutput => Kind::AnalogOutput,
    };
    crate::function_definitions::library()
        .definitions
        .iter()
        .filter(|d| d.point_count() == Some(1) && !d.general && !d.deprecated)
        .find(|d| {
            let mut o = Object::new(function::CLASS);
            o.props
                .insert_raw(function::DEFINITION_KEY, 0, Value::Text(d.key.clone()));
            crate::plc::kind(&o) == Some(kind)
        })
        .map(|d| d.key.as_str())
}

/// What PLC address `row` gives the connection point it is placed as or assigned to
/// (PRE-021): address, symbolic address, function text and data type.
pub fn plc_data(doc: &Document, row: &Object) -> Vec<(&'static str, String)> {
    let symbolic = match row.text(pl::SYMBOLIC_KEY).trim() {
        "" => pl::symbolic_address(doc, row),
        own => own.to_string(),
    };
    [
        (
            crate::plc::ADDRESS_KEY,
            row.text(pl::ADDRESS_KEY).to_string(),
        ),
        (crate::plc::SYMBOLIC_ADDRESS_KEY, symbolic),
        (
            function::FUNCTION_TEXT_KEY,
            row.text(pl::FUNCTION_TEXT_KEY).to_string(),
        ),
        (
            crate::plc::DATA_TYPE_KEY,
            row.text(pl::DATA_TYPE_KEY).to_string(),
        ),
    ]
    .into_iter()
    .filter(|(_, v)| !v.trim().is_empty())
    .collect()
}

/// Whether `seg`'s PLC box is among its templates: its points then follow its DT (PRE-028).
fn has_plc_box(doc: &Document, seg: &Object) -> bool {
    pl::templates(doc, seg).iter().any(|(t, _)| {
        crate::function_definitions::library()
            .get(t.text(ft::DEFINITION_KEY))
            .is_some_and(|d| d.report == crate::function_definitions::ReportRole::PlcBox)
    })
}

/// The segment's parts as part rows.
fn part_rows(doc: &Document, seg: &Object) -> Vec<pr::Row> {
    pr::rows(doc, seg.id)
}

/// Placing `items` (PRE-020): new unplaced functions under `root`, in order. A planning
/// object gives one for each of its templates; a template one of its definition and
/// designations; a PLC address a connection point of its direction and data type. They are
/// linked, and have the object's DT and, at the main function, its parts.
pub fn functions(
    doc: &Document,
    root: ObjectId,
    items: &[Item],
    target: Target,
    c: &Completion,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let mut draft = Draft::new(doc);
    let page = target.page.and_then(|p| doc.get(p));
    let mut ids = Vec::new();
    for item in items {
        let seg = doc
            .get(item.segment)
            .filter(|o| o.class == sg::CLASS)
            .ok_or("No such segment")?;
        let sources: Vec<&Object> = match item.part {
            Some(id) => vec![doc.get(id).ok_or("The template no longer exists")?],
            None => pl::templates(doc, seg)
                .into_iter()
                .map(|(t, _)| t)
                .collect(),
        };
        if sources.is_empty() {
            return Err("The planning object has no function templates".into());
        }
        for source in sources {
            let point = source.class == pl::PLC_CLASS;
            let definition = if point {
                plc_definition(source).ok_or("Enter the direction of the PLC address first")?
            } else {
                source.text(ft::DEFINITION_KEY)
            };
            let mut tag = device_tag(draft.doc(), seg, page, definition, "", c);
            if point && !has_plc_box(doc, seg) {
                tag.retain(|(b, _)| *b != Block::Device);
            }
            let (id, changes) = function::create(draft.doc(), root, definition, &tag, c)?;
            draft.apply(changes);
            let mut set = vec![
                pl::link(id, seg.id),
                put(id, ITEM_KEY, source.id.to_string()),
            ];
            if let Some(r) = target.representation {
                set.push(Change::set(
                    id,
                    function::REPRESENTATION_KEY,
                    Value::Int(r.code()),
                ));
            }
            if point {
                set.extend(
                    plc_data(doc, source)
                        .into_iter()
                        .map(|(k, v)| Change::set(id, k, Value::Text(v))),
                );
                set.push(put(
                    id,
                    MACRO_ID_FUNCTION_KEY,
                    source.text(pl::MACRO_ID_KEY).to_string(),
                ));
            } else {
                set.extend(template_data(id, source));
            }
            draft.apply(set);
            let main = draft.doc().get(id).is_some_and(|f| Function(f).is_main());
            let rows = part_rows(doc, seg);
            if main && !rows.is_empty() {
                draft.apply(pr::new_references(id, &rows)?);
            }
            ids.push(id);
        }
    }
    Ok((ids, draft.changes(doc)))
}

/// The designations and macro ID function `id` takes from template `t`.
fn template_data(id: ObjectId, t: &Object) -> Vec<Change> {
    let mut out: Vec<Change> = t
        .text(ft::DESIGNATIONS_KEY)
        .split(['\n', ';', '¦'])
        .map(str::trim)
        .enumerate()
        .filter(|(_, d)| !d.is_empty())
        .map(|(n, d)| Change::SetProp {
            id,
            key: crate::symbol::POINT_DESIGNATION.into(),
            slot: n as u16 + 1,
            value: Some(Value::Text(d.into())),
        })
        .collect();
    if let Some(m) = t.get(MACRO_ID_FUNCTION_KEY) {
        out.push(Change::set(id, MACRO_ID_FUNCTION_KEY, m.clone()));
    }
    out
}

/// Whether segments go to objects like `o`: functions, structure boxes, 3D placements and
/// piping definition points.
pub fn assignable(o: &Object) -> bool {
    o.class == function::CLASS
        || o.class == crate::boxes::STRUCTURE_BOX_CLASS
        || crate::piping::is(o)
}

/// Assign (PRE-021): the changes linking `target` to `item`. Structure segments go to
/// structure boxes only, protected functions are refused. A main function takes the
/// object's parts when it has none, a cable the planned cable data, a PLC connection point
/// the PLC address's data; a 3D placement only the link.
pub fn assign(doc: &Document, item: Item, target: ObjectId) -> Result<Vec<Change>, String> {
    let s = doc.get(item.segment).ok_or("No such segment")?;
    let f = doc.get(target).ok_or("No such function")?;
    if crate::piping::is(f) {
        return crate::piping::assign(doc, target, item.segment);
    }
    let structure = sg::basic_of(doc, s) == Some(sg::Basic::StructureSegment);
    if structure != (f.class == crate::boxes::STRUCTURE_BOX_CLASS) {
        return Err(if structure {
            "A structure segment is assigned to a structure box".into()
        } else {
            "Assign a planning object to a function".into()
        });
    }
    if !assignable(f) {
        return Err("Assign a planning object to a function".into());
    }
    if crate::protection::device(f) {
        return Err("The function is protected".into());
    }
    let part = item.part.and_then(|id| doc.get(id));
    let mut out = vec![
        pl::link(target, item.segment),
        put(
            target,
            ITEM_KEY,
            part.map(|p| p.id.to_string()).unwrap_or_default(),
        ),
    ];
    if crate::placement3d::is_item(f) {
        return Ok(out);
    }
    if let Some(row) = part.filter(|p| p.class == pl::PLC_CLASS) {
        if !crate::plc::is_point(f) {
            return Err("A PLC address is assigned to a PLC connection point".into());
        }
        out.extend(
            plc_data(doc, row)
                .into_iter()
                .map(|(k, v)| Change::set(target, k, Value::Text(v))),
        );
        return Ok(out);
    }
    out.extend(cable_data(s, f));
    if f.class == function::CLASS && Function(f).is_main() && pr::references(doc, target).is_empty()
    {
        out.extend(pr::new_references(target, &part_rows(doc, s))?);
    }
    Ok(out)
}

/// Split (PRE-021): the changes removing the link of `id`.
pub fn split(id: ObjectId) -> Vec<Change> {
    vec![
        put(id, LINK_KEY, String::new()),
        put(id, ITEM_KEY, String::new()),
    ]
}

/// PRE-010: a cable planning object's cable type, length and number of conductors given
/// to the cable function it is assigned to; nothing for other segments or functions.
fn cable_data(seg: &Object, f: &Object) -> Vec<Change> {
    use crate::cable;
    if !cable::is_cable(f) || seg.get("cable_type").is_none() && seg.get("cable_length").is_none() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let text = seg.text("cable_type").trim();
    if !text.is_empty() {
        out.push(Change::set(f.id, cable::TYPE_KEY, Value::Text(text.into())));
    }
    if let Some(Value::Quantity(q)) = seg.get("cable_length")
        && let Some(m) = q.group.unit("m")
    {
        use crate::format::Choice;
        out.push(Change::set(
            f.id,
            cable::LENGTH_KEY,
            Value::Dec(q.value_in(m)),
        ));
        out.push(Change::set(
            f.id,
            cable::LENGTH_UNIT_KEY,
            Value::Int(crate::connection_data::LengthUnit::M.code()),
        ));
    }
    let conductors = seg.text("no_of_conductors").trim();
    if !conductors.is_empty() {
        out.push(Change::set(
            f.id,
            cable::CONNECTIONS_KEY,
            Value::Text(conductors.into()),
        ));
    }
    out
}

/// The pairs (template or PLC address, function) of a planning object's items and a macro's
/// functions (PRE-026): by equal macro ID where both carry one, else in order, by the
/// definition for templates and the direction for PLC addresses, each used once. Equal macro
/// IDs of a PLC address and a point count only with the same direction.
pub fn match_items(items: &[&Object], functions: &[&Object]) -> Vec<(ObjectId, ObjectId)> {
    let id = |o: &Object| {
        let key = if o.class == pl::PLC_CLASS {
            pl::MACRO_ID_KEY
        } else {
            MACRO_ID_FUNCTION_KEY
        };
        o.text(key).trim().to_string()
    };
    let fits = |item: &Object, f: &Object, by_id: bool| {
        if item.class != pl::PLC_CLASS {
            return by_id
                || crate::own_definitions::same(
                    Function(f).definition_key(),
                    item.text(ft::DEFINITION_KEY),
                );
        }
        let input = match item.get(pl::DIRECTION_KEY).and_then(Value::as_int) {
            Some(pl::DIRECTION_INPUT) => true,
            Some(pl::DIRECTION_OUTPUT) => false,
            _ => return false,
        };
        crate::plc::kind(f).is_some_and(|k| k.is_io() && k.is_input() == input)
    };
    let mut used: Vec<ObjectId> = Vec::new();
    let mut out: Vec<(ObjectId, ObjectId)> = Vec::new();
    // Macro IDs first, so a match by order never takes an object another ID names.
    for by_id in [true, false] {
        for t in items {
            if out.iter().any(|(x, _)| *x == t.id) || (by_id && id(t).is_empty()) {
                continue;
            }
            let found = functions.iter().find(|f| {
                !used.contains(&f.id)
                    && if by_id {
                        id(f) == id(t)
                    } else {
                        id(f).is_empty()
                    }
                    && fits(t, f, by_id)
            });
            if let Some(f) = found {
                used.push(f.id);
                out.push((t.id, f.id));
            }
        }
    }
    out
}

/// What a macro placed for a planning object does with the object's data (PRE-038).
#[derive(Debug, Clone, Copy, Default)]
pub struct Adoption {
    /// Only the structure segments' identifiers go to the macro's other functions.
    pub only_structure: bool,
    /// The linked functions get device protection.
    pub protect: bool,
    pub overwrites: crate::planning_update::Overwrites,
}

/// `s` and above it, the nearest structure segment.
fn structure_segment<'a>(doc: &'a Document, s: &'a Object) -> Option<&'a Object> {
    let mut at = Some(s);
    while let Some(o) = at {
        if sg::basic_of(doc, o) == Some(sg::Basic::StructureSegment) {
            return Some(o);
        }
        at = o
            .parent
            .and_then(|p| doc.get(p))
            .filter(|p| p.class == sg::CLASS);
    }
    None
}

/// The structure identifiers pages and unlinked functions made for planning object `seg`
/// take (PRE-025, PRE-038): the structure segments' alone, or the object's own as well.
pub fn page_structure(
    doc: &Document,
    seg: &Object,
    only_structure: bool,
    c: &Completion,
) -> Vec<(Block, String)> {
    let from = if only_structure {
        structure_segment(doc, seg)
    } else {
        Some(seg)
    };
    Block::ALL
        .into_iter()
        .filter(|b| *b != Block::Device)
        .map(|b| {
            let v = from.map_or_else(String::new, |s| sg::complete(doc, s, b, &c.syntax));
            (b, v)
        })
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// The changes giving the objects `placed` of a macro just inserted for planning object
/// `seg` the object's data (PRE-025, PRE-026, PRE-028): the functions matching its templates
/// and PLC addresses are linked, with every other function of their devices; without
/// either, the first main function and its device are. The linked ones take the object's DT, the main one its
/// parts, a cable the cable data; the others the structure identifiers `options` allow.
pub fn adopt(
    doc: &Document,
    seg: ObjectId,
    placed: &[ObjectId],
    options: Adoption,
    c: &Completion,
) -> Result<Vec<Change>, String> {
    let s = doc.get(seg).ok_or("No such segment")?;
    let functions: Vec<&Object> = placed
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == function::CLASS)
        .collect();
    let mut draft = Draft::new(doc);
    let templates: Vec<&Object> = pl::templates(doc, s).into_iter().map(|(t, _)| t).collect();
    let rows = pl::plc_rows(doc, seg);
    let mut linked: Vec<ObjectId> = Vec::new();
    let pairs: Vec<(ObjectId, ObjectId)> = match_items(&templates, &functions)
        .into_iter()
        .chain(match_items(&rows, &functions))
        .collect();
    for (item, f) in &pairs {
        linked.push(*f);
        draft.apply([
            pl::link(*f, seg),
            Change::set(*f, ITEM_KEY, Value::Text(item.to_string())),
        ]);
        if let Some(row) = rows.iter().find(|r| r.id == *item) {
            draft.apply(
                plc_data(doc, row)
                    .into_iter()
                    .map(|(k, v)| Change::set(*f, k, Value::Text(v))),
            );
        }
    }
    let tag_of = |f: &Object| -> Vec<String> {
        DEVICE_BLOCKS
            .iter()
            .map(|b| f.text(b.key()).to_string())
            .collect()
    };
    let is_row = |id: &ObjectId| {
        pairs
            .iter()
            .any(|(i, f)| f == id && rows.iter().any(|r| r.id == *i))
    };
    // The other functions of the devices the templates found; without templates, the
    // macro's first main function stands for the object.
    let first = functions
        .iter()
        .filter(|_| templates.is_empty() && rows.is_empty())
        .find(|f| Function(f).is_main())
        .map(|f| f.id);
    let devices: Vec<Vec<String>> = functions
        .iter()
        .filter(|f| linked.contains(&f.id) && !is_row(&f.id) || Some(f.id) == first)
        .map(|f| tag_of(f))
        .collect();
    for f in &functions {
        let same = !f.text(Block::Device.key()).is_empty() && devices.contains(&tag_of(f));
        if !linked.contains(&f.id) && (Some(f.id) == first || same) {
            linked.push(f.id);
            draft.apply([pl::link(f.id, seg)]);
        }
    }
    let others = page_structure(doc, s, options.only_structure, c);
    let main = functions
        .iter()
        .find(|f| linked.contains(&f.id) && Function(f).is_main())
        .or_else(|| functions.iter().find(|f| linked.contains(&f.id)));
    let boxed = has_plc_box(doc, s);
    let tag = main.map(|f| {
        let own = f.text(Block::Device.key()).trim_start_matches('?');
        let letters = own.trim_end_matches(|c: char| c.is_ascii_digit());
        if fixed_device(doc, s, c) || !s.text(sg::component_key(Block::Device)).trim().is_empty() {
            device_tag(
                doc,
                s,
                f.parent.and_then(|p| doc.get(p)),
                Function(f).definition_key(),
                letters,
                c,
            )
        } else {
            // The macro's own numbering holds.
            structure(doc, s, f.parent.and_then(|p| doc.get(p)), c)
        }
    });
    for f in &functions {
        let blocks: &[(Block, String)] = match &tag {
            Some(t) if linked.contains(&f.id) => t,
            _ => &others,
        };
        for (b, v) in blocks {
            let keeps = *b == Block::Device && is_row(&f.id) && !boxed;
            if !v.is_empty() && !keeps && DEVICE_BLOCKS.contains(b) && f.text(b.key()) != v {
                draft.apply([Change::set(f.id, b.key(), Value::Text(v.clone()))]);
            }
        }
        if !linked.contains(&f.id) {
            continue;
        }
        draft.apply(cable_data(s, f));
        let parts = part_rows(doc, s);
        if Function(f).is_main() && !parts.is_empty() && main.is_some_and(|m| m.id == f.id) {
            draft.apply(crate::planning_update::synchronise(
                doc,
                f.id,
                &parts,
                options.overwrites,
            )?);
        }
    }
    if options.protect {
        draft.apply(
            linked
                .iter()
                .map(|id| crate::protection::set_device(*id, true)),
        );
    }
    Ok(draft.changes(doc))
}

/// Marks the objects `changes` insert as a macro placed for segment `seg`.
pub fn mark(changes: &mut [Change], seg: ObjectId) {
    for c in changes {
        if let Change::Insert(o) = c {
            o.props
                .insert_raw(MACRO_OF_KEY, 0, Value::Text(seg.to_string()));
        }
    }
}

/// The segment the macro object `o` was inserted with was placed for.
pub fn macro_of(o: &Object) -> Option<ObjectId> {
    o.text(MACRO_OF_KEY).parse().ok().map(ObjectId)
}

/// The insertions of macros placed for segment `seg` (PRE-024): one object of each.
pub fn placed_macros(doc: &Document, seg: ObjectId) -> Vec<ObjectId> {
    let mut seen: Vec<&str> = Vec::new();
    let of = seg.to_string();
    let mut out = Vec::new();
    for o in doc.iter().filter(|o| o.text(MACRO_OF_KEY) == of) {
        let instance = o.text(crate::macros::INSTANCE_KEY);
        if !instance.is_empty() && !seen.contains(&instance) {
            seen.push(instance);
            out.push(o.id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::planning::{SEGMENT_SYMBOLIC_KEY, linked_functions, linked_segment, templates};
    use crate::props::{PropertyRegistry, class};
    use sg::Basic;

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, id);
        s.commit_system("defs", ch).unwrap();
        (s, id)
    }

    fn segment(s: &mut Session, parent: ObjectId, kind: Basic, d: &str, sym: &str) -> ObjectId {
        let (id, ch) = sg::new_segment(&s.doc, parent, &kind.builtin_name(), d).unwrap();
        s.commit("seg", vec![ch]).unwrap();
        s.commit(
            "sym",
            vec![Change::set(
                id,
                SEGMENT_SYMBOLIC_KEY,
                Value::Text(sym.into()),
            )],
        )
        .unwrap();
        id
    }

    fn coil() -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == crate::function_definitions::ReportRole::Coil
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone()
    }

    #[test]
    fn templates_become_linked_functions_numbered_uniquely() {
        // PRE-020 acceptance: an object with two templates places two linked functions;
        // PRE-028 acceptance: a second object of the same product aspect gets a subcounter.
        let (mut s, root) = project();
        let c = crate::device_tag::Completion::default();
        let b = segment(&mut s, root, Basic::StructureSegment, "B", "");
        let key = sg::component_key(crate::identifier::Block::Device);
        let mut objects = Vec::new();
        for d in ["Pump 1", "Pump 2"] {
            let m = segment(&mut s, b, Basic::PlanningObject, d, "");
            s.commit("pa", vec![Change::set(m, key, Value::Text("M1".into()))])
                .unwrap();
            for _ in 0..2 {
                let (_, ch) = crate::function_template::add(&s.doc, m, &coil()).unwrap();
                s.commit("t", vec![ch]).unwrap();
            }
            objects.push(m);
        }
        let (ids, ch) = functions(
            &s.doc,
            root,
            &[Item::segment(objects[0])],
            Target::default(),
            &c,
        )
        .unwrap();
        s.commit("place", ch).unwrap();
        assert_eq!(ids.len(), 2);
        for id in &ids {
            let f = s.doc.get(*id).unwrap();
            assert_eq!(linked_segment(f), Some(objects[0]));
            assert_eq!(f.text(crate::identifier::Block::Device.key()), "M1");
        }
        assert_eq!(linked_functions(&s.doc, objects[0]).len(), 2);
        let (ids, ch) = functions(
            &s.doc,
            root,
            &[Item::segment(objects[1])],
            Target::default(),
            &c,
        )
        .unwrap();
        s.commit("place2", ch).unwrap();
        assert_eq!(
            s.doc
                .get(ids[0])
                .unwrap()
                .text(crate::identifier::Block::Device.key()),
            "M1.1"
        );
    }

    #[test]
    fn assign_split_macro_ids_and_pre_planning_macros() {
        // PRE-021 acceptance: an object with a part assigned to a coil: the coil takes the
        // part and is linked; split removes the link. PRE-026 acceptance: two cable
        // definitions get their own templates by macro ID. PRE-019 acceptance: a subtree
        // inserted elsewhere gives the same tree.
        let (mut s, root) = project();
        let c = crate::device_tag::Completion::default();
        let b = segment(&mut s, root, Basic::StructureSegment, "B", "");
        let m = segment(&mut s, b, Basic::PlanningObject, "M", "");
        s.commit(
            "part",
            pr::new_references(m, &[pr::Row::new("K.1", "")]).unwrap(),
        )
        .unwrap();
        let (k, ch) = crate::function::create(
            &s.doc,
            root,
            &coil(),
            &[(crate::identifier::Block::Device, "K1".into())],
            &c,
        )
        .unwrap();
        s.commit("k", ch).unwrap();
        s.commit("assign", assign(&s.doc, Item::segment(m), k).unwrap())
            .unwrap();
        assert_eq!(linked_segment(s.doc.get(k).unwrap()), Some(m));
        assert_eq!(pr::rows(&s.doc, k)[0].number, "K.1");
        assert!(
            assign(&s.doc, Item::segment(b), k).is_err(),
            "a structure segment goes to a structure box"
        );
        s.commit("split", split(k)).unwrap();
        assert!(linked_segment(s.doc.get(k).unwrap()).is_none());
        // Macro IDs: two templates and two functions of one definition.
        let mut t1 = Object::new(crate::function_template::CLASS);
        let mut t2 = t1.clone();
        t2.id = ObjectId::new();
        let mut f1 = Object::new(crate::function::CLASS);
        let mut f2 = Object::new(crate::function::CLASS);
        for (o, def) in [
            (&mut t1, crate::function_template::DEFINITION_KEY),
            (&mut t2, crate::function_template::DEFINITION_KEY),
        ] {
            o.props.insert_raw(def, 0, Value::Text(coil()));
        }
        for f in [&mut f1, &mut f2] {
            f.props
                .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(coil()));
        }
        t1.props
            .insert_raw(MACRO_ID_FUNCTION_KEY, 0, Value::Text("W2".into()));
        t2.props
            .insert_raw(MACRO_ID_FUNCTION_KEY, 0, Value::Text("W1".into()));
        f1.props
            .insert_raw(MACRO_ID_FUNCTION_KEY, 0, Value::Text("W1".into()));
        f2.props
            .insert_raw(MACRO_ID_FUNCTION_KEY, 0, Value::Text("W2".into()));
        let pairs = match_items(&[&t1, &t2], &[&f1, &f2]);
        assert!(pairs.contains(&(t1.id, f2.id)) && pairs.contains(&(t2.id, f1.id)));
        // Pre-planning macro.
        let (_, ch) = crate::function_template::add(&s.doc, m, &coil()).unwrap();
        s.commit("tpl", vec![ch]).unwrap();
        let other = segment(&mut s, root, Basic::StructureSegment, "C", "");
        let objects = crate::segment_tree::contents(&s.doc, &[b]);
        let insert = |doc: &Document, below| {
            use crate::segment_tree::{Numbers, insert};
            insert(doc, below, &objects, Numbers::Keep, &Default::default()).map(|(_, ch)| ch)
        };
        let ch = insert(&s.doc, other).unwrap();
        s.commit("insert", ch).unwrap();
        let copy = sg::children(&s.doc, other);
        assert_eq!(copy.len(), 1);
        assert_eq!(copy[0].text(sg::DESIGNATION_KEY), "B");
        let inner = sg::children(&s.doc, copy[0].id);
        assert_eq!(inner[0].text(sg::DESIGNATION_KEY), "M");
        assert_eq!(templates(&s.doc, inner[0]).len(), 1);
        assert!(
            insert(&s.doc, m).is_err(),
            "structure below a planning object"
        );
    }

    #[test]
    fn a_macro_placed_for_an_object_takes_over_its_data() {
        // PRE-025, PRE-026, PRE-028, PRE-038: the coil matching the template and its device
        // take the object's DT, part and protection, the other device only the structure
        // identifiers; PLC points match by macro ID and direction.
        let (mut s, root) = project();
        let c = Completion::default();
        let area = segment(&mut s, root, Basic::StructureSegment, "A", "");
        let po = segment(&mut s, area, Basic::PlanningObject, "Pump", "");
        let set = |s: &mut Session, id, key: &str, v: &str| {
            s.commit("set", vec![put(id, key, v.to_string())]).unwrap();
        };
        let location = Block::LocationDesignation;
        set(&mut s, area, sg::component_key(location), "O1");
        set(&mut s, po, sg::component_key(location), "X");
        set(&mut s, po, sg::component_key(Block::Device), "M7");
        let (_, ch) = ft::add(&s.doc, po, &coil()).unwrap();
        s.commit("t", vec![ch]).unwrap();
        s.commit(
            "part",
            pr::new_references(po, &[pr::Row::new("P.1", "")]).unwrap(),
        )
        .unwrap();
        let mut rows = Vec::new();
        for (direction, id) in [(pl::DIRECTION_INPUT, "2"), (pl::DIRECTION_INPUT, "1")] {
            let (row, ch) = pl::new_plc_row(&s.doc, po, None).unwrap();
            s.commit("row", vec![ch]).unwrap();
            s.commit(
                "row",
                vec![Change::set(row, pl::DIRECTION_KEY, Value::Int(direction))],
            )
            .unwrap();
            set(&mut s, row, pl::MACRO_ID_KEY, id);
            set(&mut s, row, pl::ADDRESS_KEY, &format!("E{id}.0"));
            rows.push(row);
        }
        // What the macro brought: K1 as coil and a second view, K2 of another kind, points.
        let make = |s: &mut Session, definition: &str, device: &str| {
            let tag = [(Block::Device, device.to_string())];
            let (id, ch) = function::create(&s.doc, root, definition, &tag, &c).unwrap();
            s.commit("f", ch).unwrap();
            id
        };
        let main = make(&mut s, &coil(), "K1");
        let view = make(&mut s, &coil(), "K1");
        s.commit(
            "view",
            vec![Change::set(view, function::MAIN_KEY, Value::Bool(false))],
        )
        .unwrap();
        let input = plc_definition(s.doc.get(rows[0]).unwrap()).unwrap();
        let output = {
            let mut row = Object::new(pl::PLC_CLASS);
            row.props
                .insert_raw(pl::DIRECTION_KEY, 0, Value::Int(pl::DIRECTION_OUTPUT));
            plc_definition(&row).unwrap()
        };
        let other = make(&mut s, output, "K2");
        set(&mut s, other, MACRO_ID_FUNCTION_KEY, "2");
        let points = [("1", input), ("2", input)].map(|(id, definition)| {
            let p = make(&mut s, definition, "A1");
            set(&mut s, p, MACRO_ID_FUNCTION_KEY, id);
            p
        });
        let placed = [main, view, other, points[0], points[1]];
        for only_structure in [false, true] {
            let o = Adoption {
                only_structure,
                protect: true,
                ..Default::default()
            };
            let ch = adopt(&s.doc, po, &placed, o, &c).unwrap();
            let mut d = Draft::new(&s.doc);
            d.apply(ch);
            let get = |id: ObjectId, key: &str| d.doc().get(id).unwrap().text(key).to_string();
            for f in [main, view] {
                assert_eq!(get(f, Block::Device.key()), "M7");
                assert!(get(f, location.key()).contains('X'));
                assert_eq!(linked_segment(d.doc().get(f).unwrap()), Some(po));
                assert!(crate::protection::device(d.doc().get(f).unwrap()));
            }
            assert_eq!(pr::rows(d.doc(), main)[0].number, "P.1");
            assert!(pr::rows(d.doc(), view).is_empty());
            assert_eq!(get(other, Block::Device.key()), "K2");
            assert_eq!(get(other, location.key()).contains('X'), !only_structure);
            assert!(get(other, location.key()).starts_with("O1"));
            assert_eq!(linked_segment(d.doc().get(other).unwrap()), None);
            for (p, address) in points.iter().zip(["E1.0", "E2.0"]) {
                assert_eq!(get(*p, crate::plc::ADDRESS_KEY), address);
                assert_eq!(get(*p, Block::Device.key()), "A1", "numbered with its card");
            }
        }
    }
}
