//! Terminals as devices (T5.12; spec TRM-033, TRM-005, TRM-006, TRM-007): generating
//! terminal devices from a part's function templates and a numbering pattern, and the
//! independent area a terminal's parts work in.
//!
//! A part on a main terminal describes the terminals of its area (TRM-005): from the main
//! terminal up to the next. Device selection, Generate part and the check of devices beyond
//! their definition see that area as the device, not the whole strip.

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function;
use crate::function_template as ft;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::terminal;
use crate::value::Value;

/// The functions a part at `f` describes (TRM-005): for a terminal the terminals of its
/// independent area; for a strip definition those of the first area, the definition's; for
/// any other function its device.
pub fn part_device(doc: &Document, f: ObjectId, c: &Completion) -> Vec<ObjectId> {
    let Some(o) = doc.get(f) else {
        return Vec::new();
    };
    if !terminal::is_terminal(o) && !terminal::is_strip_definition(o) {
        return function::device_of(doc, f, c);
    }
    let Some(strip) = terminal::strip_of(doc, f, c) else {
        return vec![f];
    };
    let areas = terminal::areas(doc, &strip);
    if terminal::is_strip_definition(o) {
        // The first area is the definition's only while it starts before any main terminal.
        return areas
            .into_iter()
            .next()
            .filter(|a| {
                a.first()
                    .and_then(|t| doc.get(*t))
                    .is_some_and(|t| !terminal::is_main(t) || areas_unused(doc, &strip))
            })
            .unwrap_or_default();
    }
    areas
        .into_iter()
        .find(|a| a.contains(&f))
        .unwrap_or_else(|| vec![f])
}

/// Whether the strip ignores its main terminals ("do not use main terminals").
fn areas_unused(doc: &Document, s: &terminal::Strip) -> bool {
    s.definition
        .and_then(|d| doc.get(d))
        .is_some_and(|d| matches!(d.get(terminal::NO_MAIN_KEY), Some(Value::Bool(true))))
}

/// The designations of a Generate terminals pattern (TRM-033): the numbering pattern's
/// lists and ranges, plus ranges continuing a cycle of suffixes. In `1,1+,1-,1PE,2-5PE` the
/// first four give the cycle `"" + - PE` of number 1, and `2-5PE` runs it for 2 to 5,
/// ending at the suffix named: 1, 1+, 1-, 1PE, 2, 2+, … 5PE.
pub fn designations(pattern: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for item in pattern.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(cycle) = cycle_range(item, &out) {
            out.extend(cycle);
            continue;
        }
        // A dash at either end belongs to the designation (`1-`, `-X`): no range.
        if item.starts_with('-') || item.ends_with('-') {
            out.push(item.to_string());
            continue;
        }
        out.extend(crate::numbering_pattern::expand(item)?);
    }
    Ok(out)
}

/// The leading number and the rest of `s`.
fn number_and_suffix(s: &str) -> Option<(u64, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    Some((s[..end].parse().ok()?, &s[end..]))
}

/// `from-to<suffix>` continuing the suffix cycle of the designations `before` end with.
fn cycle_range(item: &str, before: &[String]) -> Option<Vec<String>> {
    let (from, to) = item.split_once('-')?;
    let from: u64 = from.trim().parse().ok()?;
    let (to, last) = number_and_suffix(to.trim())?;
    if last.is_empty() || to < from {
        return None;
    }
    // The cycle: the suffixes of the last run of designations sharing one number.
    let (n, _) = number_and_suffix(before.last()?)?;
    let cycle: Vec<&str> = before
        .iter()
        .rev()
        .map_while(|d| {
            number_and_suffix(d)
                .filter(|(m, _)| *m == n)
                .map(|(_, s)| s)
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let end = cycle.iter().position(|s| *s == last)?;
    let mut out = Vec::new();
    for k in from..=to {
        let suffixes = if k == to { &cycle[..=end] } else { &cycle[..] };
        out.extend(suffixes.iter().map(|s| format!("{k}{s}")));
    }
    Some(out)
}

/// What Generate terminals (devices) makes (TRM-033).
#[derive(Debug, Clone, PartialEq)]
pub struct Generated {
    /// The terminals, device by device, each device's main terminal first.
    pub devices: Vec<Vec<ObjectId>>,
    pub changes: Vec<Change>,
}

/// Generated devices `g` moved below the device of terminal `after` in strip `s` (TRM-030:
/// New terminals (devices) from the strip editor go below the marked terminal without
/// breaking devices): the strip's devices numbered anew, the generated ones' positions and
/// sort codes written into their inserts.
pub fn place_after(
    doc: &Document,
    s: &terminal::Strip,
    after: ObjectId,
    g: &mut Generated,
    c: &Completion,
) {
    let mut devices = crate::strip_edit::devices(doc, s, c);
    let at = devices
        .iter()
        .position(|d| d.contains(&after))
        .map_or(devices.len(), |k| k + 1);
    for (k, d) in g.devices.iter().enumerate() {
        devices.insert(at + k, d.clone());
    }
    let mut code = 0;
    for (k, d) in devices.iter().enumerate() {
        for t in d {
            code += 1;
            let position = Value::Text((k + 1).to_string());
            let sort = Value::Text(code.to_string());
            let new = g.changes.iter_mut().find_map(|ch| match ch {
                Change::Insert(o) if o.id == *t => Some(o),
                _ => None,
            });
            match new {
                Some(o) => {
                    o.props.insert_raw(terminal::POSITION_KEY, 0, position);
                    o.props.insert_raw(terminal::SORT_KEY, 0, sort);
                }
                None => {
                    let Some(o) = doc.get(*t) else { continue };
                    if o.get(terminal::POSITION_KEY) != Some(&position) {
                        g.changes
                            .push(Change::set(*t, terminal::POSITION_KEY, position));
                    }
                    if o.get(terminal::SORT_KEY) != Some(&sort) {
                        g.changes.push(Change::set(*t, terminal::SORT_KEY, sort));
                    }
                }
            }
        }
    }
}

/// The terminal templates of part `part` in `central`, in their order.
pub fn terminal_templates(central: &Document, part: ObjectId) -> Vec<&Object> {
    let lib = crate::function_definitions::library();
    ft::templates(central, part)
        .into_iter()
        .filter(|t| {
            lib.get(t.text(ft::DEFINITION_KEY))
                .is_some_and(|d| d.report == crate::function_definitions::ReportRole::Terminal)
        })
        .collect()
}

/// Generate terminals (devices) (TRM-033): devices of part `number` (`variant`) in
/// `central` under DT `tag`, one terminal per terminal template, designated by `pattern`.
/// Numbered by levels, each terminal takes the next designation (four templates and 20
/// designations give five devices); otherwise each device takes one, shared by its levels.
/// Each device's first terminal is its main terminal and carries the part; the others are
/// auxiliary. The devices go to the end of the strip, each with its own device position;
/// the part is stored in the project.
#[allow(clippy::too_many_arguments)]
pub fn generate(
    project: &Document,
    central: &Document,
    root: ObjectId,
    tag: &[(Block, String)],
    number: &str,
    variant: &str,
    pattern: &str,
    by_levels: bool,
    c: &Completion,
) -> Result<Generated, String> {
    let part = crate::parts::find(central, number, variant)
        .ok_or_else(|| format!("No part {number} in the parts database"))?;
    let templates = terminal_templates(central, part.id);
    if templates.is_empty() {
        return Err("The part has no terminal function template".into());
    }
    let names = designations(pattern)?;
    if names.is_empty() {
        return Err("The numbering pattern gives no designations".into());
    }
    let per_device = if by_levels { templates.len() } else { 1 };
    if names.len() % per_device != 0 {
        return Err(format!(
            "The pattern gives {} designations, not a multiple of the part's {} levels",
            names.len(),
            templates.len()
        ));
    }
    // Positions after the strip's last one (TRM-004).
    let start = terminal::strips(project, c)
        .into_iter()
        .find(|s| {
            s.terminals
                .iter()
                .chain(&s.definition)
                .filter_map(|id| project.get(*id))
                .any(|o| crate::device_tag::blocks_of(o) == tag)
        })
        .map(|s| {
            s.terminals
                .iter()
                .filter_map(|id| project.get(*id))
                .map(terminal::position)
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0);
    let mut out = Generated {
        devices: Vec::new(),
        changes: pr::store_parts(project, central, &[(number.into(), variant.into())])?,
    };
    for (d, chunk) in names.chunks(per_device).enumerate() {
        let mut device = Vec::new();
        for (k, t) in templates.iter().enumerate() {
            let name = if by_levels { &chunk[k] } else { &chunk[0] };
            let (id, mut c0) = function::create(project, root, t.text(ft::DEFINITION_KEY), tag, c)?;
            let Some(Change::Insert(o)) = c0.first_mut() else {
                unreachable!("create inserts the function")
            };
            let props = &mut o.props;
            props.insert_raw(terminal::DESIGNATION_KEY, 0, Value::Text(name.clone()));
            props.insert_raw(function::MAIN_TERMINAL_KEY, 0, Value::Bool(k == 0));
            props.insert_raw(
                terminal::POSITION_KEY,
                0,
                Value::Text((start + 1 + d as i64).to_string()),
            );
            props.insert_raw(terminal::SORT_KEY, 0, Value::Text((k + 1).to_string()));
            if let Some(level) = t.get(ft::LEVEL_KEY).filter(|l| l.as_int() != Some(0)) {
                props.insert_raw(terminal::LEVEL_KEY, 0, level.clone());
            }
            let overlay = crate::device_selection::overlay_one(o, t, true);
            out.changes.extend(c0);
            out.changes.extend(overlay);
            if k == 0 {
                out.changes
                    .extend(pr::new_references(id, &[pr::Row::new(number, variant)])?);
            }
            device.push(id);
        }
        out.devices.push(device);
    }
    Ok(out)
}

/// Where an alignable accessory sits in its area (TRM-031, ADR-0073): after the area's k-th
/// terminal, 0 before the first; empty after the last.
pub const ACCESSORY_PLACE_KEY: &str = "part_ref.sorting_of_part_on_terminal_strip";

/// The product subgroups of alignable accessories (TRM-010).
pub const ALIGNABLE_SUBGROUPS: [&str; 16] = [
    "tools",
    "other_labels",
    "partition",
    "mounting_rail",
    "rails",
    "undefined",
    "general",
    "terminator",
    "end_clamp",
    "cover",
    "strip_label",
    "terminal_label",
    "cross_connector",
    "plug_housing",
    "plug_accessories",
    "test_accessories",
];

/// Whether `part` is an alignable accessory (TRM-010): flagged alignable, of one of the
/// sixteen subgroups.
pub fn is_alignable(part: &Object) -> bool {
    matches!(part.get("part.alignable"), Some(Value::Bool(true)))
        && ALIGNABLE_SUBGROUPS.contains(&part.text(crate::parts::SUBGROUP_KEY))
}

/// One part entry on a terminal or strip definition seen as an accessory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accessory {
    /// The terminal or strip definition carrying it.
    pub owner: ObjectId,
    /// Its part reference object.
    pub reference: ObjectId,
    pub alignable: bool,
    /// Its place in the area (alignable ones): after this many terminals.
    pub place: Option<usize>,
}

/// The accessories of `owner` (TRM-010, ADR-0073): its part entries besides its own part,
/// row 1 being its own part unless that is an accessory itself. Parts the project does not
/// store count as non-alignable.
pub fn accessories(project: &Document, owner: ObjectId) -> Vec<Accessory> {
    pr::references(project, owner)
        .into_iter()
        .enumerate()
        .filter_map(|(n, r)| {
            let part = pr::stored(project, r.text(pr::NUMBER_KEY), r.text(pr::VARIANT_KEY));
            let alignable = part.is_some_and(is_alignable);
            // A strip definition's entries are all accessories when alignable (TRM-031:
            // with main terminals unused they go there).
            if n == 0 && !alignable {
                return None;
            }
            Some(Accessory {
                owner,
                reference: r.id,
                alignable,
                place: r.text(ACCESSORY_PLACE_KEY).trim().parse().ok(),
            })
        })
        .collect()
}

/// A row of the strip editor and reports (TRM-029, TRM-031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripRow {
    Terminal(ObjectId),
    Accessory(Accessory),
}

/// The owner of each area of `s` with the area (TRM-005, TRM-031): the main terminal
/// heading it, or the strip definition for an area before any main terminal and for the
/// whole strip when main terminals are unused.
pub fn area_owners(doc: &Document, s: &terminal::Strip) -> Vec<(Option<ObjectId>, Vec<ObjectId>)> {
    let unused = areas_unused(doc, s);
    terminal::areas(doc, s)
        .into_iter()
        .map(|area| {
            let head = area
                .first()
                .copied()
                .filter(|t| !unused && doc.get(*t).is_some_and(terminal::is_main));
            (head.or(s.definition), area)
        })
        .collect()
}

/// The rows of strip `s` (ADR-0073): its terminals in strip order with each area's
/// alignable accessories at their places.
pub fn strip_rows(doc: &Document, s: &terminal::Strip) -> Vec<StripRow> {
    let mut out = Vec::new();
    for (owner, area) in area_owners(doc, s) {
        let acc: Vec<Accessory> = owner
            .map(|o| accessories(doc, o))
            .unwrap_or_default()
            .into_iter()
            .filter(|a| a.alignable)
            .collect();
        let len = area.len();
        let at = |k: usize| -> Vec<StripRow> {
            acc.iter()
                .filter(|a| a.place.unwrap_or(len).min(len) == k)
                .cloned()
                .map(StripRow::Accessory)
                .collect()
        };
        out.extend(at(0));
        for (k, t) in area.iter().enumerate() {
            out.push(StripRow::Terminal(*t));
            out.extend(at(k + 1));
        }
    }
    out
}

/// The changes adding alignable accessories `parts` (number, variant) to each owner of
/// `at` (owner, place) (TRM-031 Add: several marked main terminals each take them):
/// appended to its part entries at that place, stored in the project; at most 50 entries
/// per owner.
pub fn add_accessories(
    project: &Document,
    central: &Document,
    at: &[(ObjectId, usize)],
    parts: &[(String, String)],
) -> Result<Vec<Change>, String> {
    let mut out = pr::store_parts(project, central, parts)?;
    for (owner, place) in at {
        let mut rows = pr::rows(project, *owner);
        for (number, variant) in parts {
            let mut row = pr::Row::new(number, variant);
            row.data
                .insert(ACCESSORY_PLACE_KEY.into(), Value::Text(place.to_string()));
            rows.push(row);
        }
        out.extend(pr::set_rows(project, *owner, &rows)?);
    }
    Ok(out)
}

/// The changes removing the accessory entries `references` (TRM-031 Delete), their
/// owners' other entries kept in order.
pub fn delete_accessories(
    project: &Document,
    references: &[ObjectId],
) -> Result<Vec<Change>, String> {
    let mut owners: Vec<ObjectId> = references
        .iter()
        .filter_map(|r| project.get(*r)?.parent)
        .collect();
    owners.sort();
    owners.dedup();
    let mut out = Vec::new();
    for owner in owners {
        let rows: Vec<pr::Row> = pr::references(project, owner)
            .iter()
            .zip(pr::rows(project, owner))
            .filter(|(r, _)| !references.contains(&r.id))
            .map(|(_, row)| row)
            .collect();
        out.extend(pr::set_rows(project, owner, &rows)?);
    }
    Ok(out)
}

/// The change moving accessory `reference` of an area of `len` terminals by `by` places
/// (TRM-031: accessories move freely within their area).
pub fn move_accessory(project: &Document, reference: ObjectId, len: usize, by: i64) -> Vec<Change> {
    let Some(r) = project.get(reference) else {
        return Vec::new();
    };
    let now: i64 = r
        .text(ACCESSORY_PLACE_KEY)
        .trim()
        .parse()
        .unwrap_or(len as i64);
    let to = (now + by).clamp(0, len as i64);
    if to == now {
        return Vec::new();
    }
    vec![Change::set(
        reference,
        ACCESSORY_PLACE_KEY,
        Value::Text(to.to_string()),
    )]
}

/// The changes giving accessory `reference` to the main terminal of the area before its
/// own, after that area's last terminal (TRM-030 "Enter alignable accessories at upper main
/// terminal"); the topmost goes to the strip definition. `None` when there is no upper owner.
pub fn to_upper_owner(
    project: &Document,
    s: &terminal::Strip,
    reference: ObjectId,
) -> Result<Option<Vec<Change>>, String> {
    let owner = project
        .get(reference)
        .and_then(|r| r.parent)
        .ok_or("No such part entry")?;
    let owners = area_owners(project, s);
    let Some(k) = owners.iter().position(|(o, _)| *o == Some(owner)) else {
        return Ok(None);
    };
    let (target, len) = match k {
        0 => match s.definition.filter(|d| *d != owner) {
            Some(d) => (d, 0),
            None => return Ok(None),
        },
        _ => match &owners[k - 1] {
            (Some(o), area) => (*o, area.len()),
            (None, _) => return Ok(None),
        },
    };
    let moved = pr::references(project, owner)
        .iter()
        .zip(pr::rows(project, owner))
        .find(|(r, _)| r.id == reference)
        .map(|(_, row)| row)
        .ok_or("No such part entry")?;
    let mut out = delete_accessories(project, &[reference])?;
    let mut rows = pr::rows(project, target);
    let mut moved = moved;
    moved
        .data
        .insert(ACCESSORY_PLACE_KEY.into(), Value::Text(len.to_string()));
    rows.push(moved);
    out.extend(pr::set_rows(project, target, &rows)?);
    Ok(Some(out))
}

/// The non-alignable accessories of `owner` as shown in the Preview accessories column
/// (TRM-010): their part numbers.
pub fn preview_accessories(project: &Document, owner: ObjectId) -> Vec<String> {
    accessories(project, owner)
        .into_iter()
        .filter(|a| !a.alignable)
        .filter_map(|a| project.get(a.reference))
        .map(|r| r.text(pr::NUMBER_KEY).to_string())
        .collect()
}

/// A function template's terminal designation (TRM-006): the legacy structure keys its
/// templates by it; empty fits any designation.
pub const TEMPLATE_DESIGNATION_KEY: &str = "func_tpl.terminal_designation";

/// Whether strip `s` may hold the legacy structure (TRM-006): no main terminals, or
/// "do not use main terminals" set. It needs a strip definition to hold the templates.
pub fn legacy_allowed(doc: &Document, s: &terminal::Strip) -> bool {
    s.definition.is_some()
        && (areas_unused(doc, s)
            || !s
                .terminals
                .iter()
                .filter_map(|t| doc.get(*t))
                .any(terminal::is_main))
}

/// The strip's device definition (TRM-006): the function templates its strip definition
/// holds, in order.
pub fn legacy_templates<'a>(doc: &'a Document, s: &terminal::Strip) -> Vec<&'a Object> {
    s.definition
        .map(|d| ft::templates(doc, d))
        .unwrap_or_default()
}

/// Whether template `t` fits terminal `o` (TRM-006): definition and level equal, and the
/// designation where the template names one.
pub fn template_fits_terminal(t: &Object, o: &Object) -> bool {
    let level = t.get(ft::LEVEL_KEY).and_then(Value::as_int).unwrap_or(0);
    let named = t.text(TEMPLATE_DESIGNATION_KEY);
    crate::own_definitions::same(t.text(ft::DEFINITION_KEY), o.text(function::DEFINITION_KEY))
        && level == terminal::level(o)
        && (named.is_empty() || named == terminal::designation(o))
}

/// The strip's terminals paired with the legacy templates they overlay, each template once,
/// and the templates no terminal takes, the free ones (TRM-006: a deleted terminal's stays
/// and can be placed again).
pub fn legacy_pairs(
    doc: &Document,
    s: &terminal::Strip,
) -> (Vec<(ObjectId, ObjectId)>, Vec<ObjectId>) {
    let templates = legacy_templates(doc, s);
    let mut used = vec![false; templates.len()];
    let mut pairs = Vec::new();
    for t in s.terminals.iter().filter_map(|id| doc.get(*id)) {
        // A template naming the designation first, then one fitting any.
        let pick = (0..templates.len())
            .filter(|k| !used[*k] && template_fits_terminal(templates[*k], t))
            .min_by_key(|k| templates[*k].text(TEMPLATE_DESIGNATION_KEY).is_empty());
        if let Some(k) = pick {
            used[k] = true;
            pairs.push((t.id, templates[k].id));
        }
    }
    let free = templates
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(t, _)| t.id)
        .collect();
    (pairs, free)
}

/// Generate function templates (TRM-006): a template on the strip definition for each of
/// `terminals` without one, keyed by its designation, definition and level, with its
/// connection point designations. Only for the legacy structure.
pub fn generate_templates(
    doc: &Document,
    s: &terminal::Strip,
    terminals: &[ObjectId],
) -> Result<Vec<Change>, String> {
    if !legacy_allowed(doc, s) {
        return Err(
            "Function templates on the strip definition need a strip without main terminals, \
             or with \"Do not use main terminals\""
                .into(),
        );
    }
    let definition = s.definition.ok_or("The strip has no strip definition")?;
    let (pairs, _) = legacy_pairs(doc, s);
    let mut next = legacy_templates(doc, s)
        .iter()
        .filter_map(|t| t.get(ft::POSITION_KEY).and_then(Value::as_int))
        .max()
        .unwrap_or(0);
    let mut out = Vec::new();
    for t in terminals.iter().filter_map(|id| doc.get(*id)) {
        if pairs.iter().any(|(f, _)| *f == t.id) {
            continue;
        }
        let mut o = Object::new(ft::CLASS);
        o.parent = Some(definition);
        o.props.insert_raw(
            ft::DEFINITION_KEY,
            0,
            Value::Text(t.text(function::DEFINITION_KEY).into()),
        );
        // The terminal's own definition, general ones included: the structure records the
        // strip as it is (PART-021's exact definitions are for part templates).
        next += 1;
        o.props.insert_raw(ft::POSITION_KEY, 0, Value::Int(next));
        let name = terminal::designation(t);
        if !name.is_empty() {
            o.props
                .insert_raw(TEMPLATE_DESIGNATION_KEY, 0, Value::Text(name.into()));
        }
        if terminal::level(t) != 0 {
            o.props
                .insert_raw(ft::LEVEL_KEY, 0, Value::Int(terminal::level(t)));
        }
        for (key, slot, v) in t.props.iter() {
            if key == crate::symbol::POINT_DESIGNATION && slot > 0 {
                o.props.insert_raw(ft::DESIGNATIONS_KEY, slot, v.clone());
            }
        }
        out.push(Change::Insert(o));
    }
    Ok(out)
}

/// Delete function templates (TRM-006): the templates `terminals` overlay.
pub fn delete_templates(
    doc: &Document,
    s: &terminal::Strip,
    terminals: &[ObjectId],
) -> Vec<Change> {
    let (pairs, _) = legacy_pairs(doc, s);
    pairs
        .into_iter()
        .filter(|(f, _)| terminals.contains(f))
        .map(|(_, t)| Change::Remove(t))
        .collect()
}

/// The changes creating the unplaced terminal of free template `template` in strip `s`
/// (TRM-006: a deleted terminal can be placed again): its definition, designation, level
/// and connection point designations, the strip's DT.
pub fn terminal_from_template(
    doc: &Document,
    root: ObjectId,
    s: &terminal::Strip,
    template: ObjectId,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let t = doc.get(template).ok_or("No such function template")?;
    let tag = s
        .definition
        .and_then(|d| doc.get(d))
        .map(crate::device_tag::blocks_of)
        .unwrap_or_default();
    let (id, mut changes) = function::create(doc, root, t.text(ft::DEFINITION_KEY), &tag, c)?;
    let Some(Change::Insert(o)) = changes.first_mut() else {
        unreachable!("create inserts the function")
    };
    let name = t.text(TEMPLATE_DESIGNATION_KEY);
    if !name.is_empty() {
        o.props
            .insert_raw(terminal::DESIGNATION_KEY, 0, Value::Text(name.into()));
    }
    if let Some(l) = t.get(ft::LEVEL_KEY).filter(|l| l.as_int() != Some(0)) {
        o.props.insert_raw(terminal::LEVEL_KEY, 0, l.clone());
    }
    for (slot, d) in ft::designations(t) {
        o.props.insert_raw(
            crate::symbol::POINT_DESIGNATION,
            slot,
            Value::Text(d.into()),
        );
    }
    Ok((id, changes))
}

/// The designation each terminal of `s` takes from its device definition (TRM-035
/// "According to device definition"): the templates, the legacy structure's or each area
/// part's, handed to the terminals in order, matched by definition and level only (the
/// designation is what is being given). Terminals whose template names none are left out
/// (TRM-034: left unnumbered).
pub fn designations_from_definition(
    doc: &Document,
    s: &terminal::Strip,
) -> Vec<(ObjectId, String)> {
    let legacy = legacy_templates(doc, s);
    let groups: Vec<(Vec<&Object>, Vec<ObjectId>)> = if !legacy.is_empty() {
        vec![(legacy, s.terminals.clone())]
    } else {
        area_owners(doc, s)
            .into_iter()
            .filter_map(|(owner, area)| {
                let row = pr::rows(doc, owner?).into_iter().next()?;
                let part = pr::stored(doc, &row.number, &row.variant)?;
                Some((terminal_templates(doc, part.id), area))
            })
            .collect()
    };
    let mut out = Vec::new();
    for (templates, terminals) in groups {
        let mut used = vec![false; templates.len()];
        for t in terminals.iter().filter_map(|id| doc.get(*id)) {
            let level = terminal::level(t);
            let pick = (0..templates.len()).find(|k| {
                !used[*k]
                    && crate::own_definitions::same(
                        templates[*k].text(ft::DEFINITION_KEY),
                        t.text(function::DEFINITION_KEY),
                    )
                    && templates[*k]
                        .get(ft::LEVEL_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(0)
                        == level
            });
            if let Some(k) = pick {
                used[k] = true;
                let name = templates[k].text(TEMPLATE_DESIGNATION_KEY);
                if !name.is_empty() {
                    out.push((t.id, name.to_string()));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::function_definitions::ReportRole;
    use crate::props::{PropertyRegistry, class};

    fn def(role: ReportRole, points: usize) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == role && !d.deprecated && !d.general && d.point_count() == Some(points)
            })
            .unwrap()
            .key
            .clone()
    }

    fn pin_def() -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == ReportRole::Pin && !d.deprecated)
            .unwrap()
            .key
            .clone()
    }

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    fn database() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(crate::parts::Rules));
        let root = crate::parts::new_database("C");
        let id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    /// Part `number` with one terminal template per level in `levels`, in that order.
    fn terminal_part(db: &mut Session, root: ObjectId, number: &str, levels: &[i64]) -> ObjectId {
        let (p, c) = crate::parts::new_part(&db.doc, root, number, "").unwrap();
        db.commit("p", vec![c]).unwrap();
        for l in levels {
            let (t, c) = ft::add(&db.doc, p, &def(ReportRole::Terminal, 2)).unwrap();
            db.commit("t", vec![c]).unwrap();
            if *l > 0 {
                db.commit("l", vec![Change::set(t, ft::LEVEL_KEY, Value::Int(*l))])
                    .unwrap();
            }
        }
        p
    }

    fn x1() -> Vec<(Block, String)> {
        vec![(Block::Device, "X1".into())]
    }

    #[test]
    fn patterns_continue_their_suffix_cycle() {
        let d = designations("1,1+,1-,1PE,2-5PE").unwrap();
        assert_eq!(d.len(), 20);
        assert_eq!(d[..5], ["1", "1+", "1-", "1PE", "2"]);
        assert_eq!(d[19], "5PE");
        assert_eq!(designations("1-3").unwrap(), ["1", "2", "3"]);
        // A cycle may stop early: 2-3+ ends at 3+.
        assert_eq!(
            designations("1,1+,2-3+").unwrap(),
            ["1", "1+", "2", "2+", "3", "3+"]
        );
    }

    #[test]
    fn generating_five_four_level_terminals() {
        // TRM-033 acceptance: a part with four templates (levels 4, 3, 2, 1) and the
        // pattern 1,1+,1-,1PE,2-5PE give 20 terminals in five 4-level devices, each main
        // terminal first with the part; TRM-005: each device is its own area.
        let (mut db, droot) = database();
        terminal_part(&mut db, droot, "TERM4", &[4, 3, 2, 1]);
        let (mut p, root) = project();
        let c = Completion::default();
        let g = generate(
            &p.doc,
            &db.doc,
            root,
            &x1(),
            "TERM4",
            "",
            "1,1+,1-,1PE,2-5PE",
            true,
            &c,
        )
        .unwrap();
        p.commit("generate", g.changes).unwrap();
        assert_eq!(g.devices.len(), 5);
        assert!(g.devices.iter().all(|d| d.len() == 4));
        let strip = terminal::strips(&p.doc, &c).pop().unwrap();
        assert_eq!(strip.terminals.len(), 20);
        assert_eq!(terminal::multi_level(&p.doc, &strip).len(), 5);
        assert_eq!(terminal::areas(&p.doc, &strip).len(), 5);
        let get = |id: &ObjectId| p.doc.get(*id).unwrap();
        let first = &g.devices[0];
        assert_eq!(
            first
                .iter()
                .map(|id| terminal::designation(get(id)))
                .collect::<Vec<_>>(),
            ["1", "1+", "1-", "1PE"]
        );
        assert_eq!(terminal::level(get(&first[0])), 4, "the template order");
        assert!(terminal::is_main(get(&first[0])) && !terminal::is_main(get(&first[1])));
        assert_eq!(pr::rows(&p.doc, first[0])[0].number, "TERM4");
        assert!(pr::rows(&p.doc, first[1]).is_empty());
        assert!(pr::stored(&p.doc, "TERM4", "").is_some());
        assert_eq!(part_device(&p.doc, g.devices[2][1], &c), g.devices[2]);
        // Numbered per terminal, a device takes one designation for its levels; a pattern
        // not filling whole devices is refused.
        let g = generate(&p.doc, &db.doc, root, &x1(), "TERM4", "", "6-7", false, &c).unwrap();
        assert_eq!(g.devices.len(), 2);
        assert!(generate(&p.doc, &db.doc, root, &x1(), "TERM4", "", "6-8", true, &c).is_err());
    }

    #[test]
    fn device_selection_stays_in_the_area() {
        // TRM-005 acceptance: terminals 1-7 with main terminals 3 and 6: a part on 3 is
        // matched with 3-5 only. TRM-003: parts only at main terminals; TRM-038: at pins.
        let (mut p, root) = project();
        let c = Completion::default();
        let mut ids = Vec::new();
        for k in 1..=7 {
            let (id, mut ch) =
                function::create(&p.doc, root, &def(ReportRole::Terminal, 2), &x1(), &c).unwrap();
            if let Some(Change::Insert(o)) = ch.first_mut() {
                o.props
                    .insert_raw(terminal::DESIGNATION_KEY, 0, Value::Text(k.to_string()));
                o.props.insert_raw(
                    function::MAIN_TERMINAL_KEY,
                    0,
                    Value::Bool(matches!(k, 1 | 3 | 6)),
                );
            }
            p.commit("t", ch).unwrap();
            ids.push(id);
        }
        let area = part_device(&p.doc, ids[2], &c);
        assert_eq!(area, ids[2..5]);
        let (mut db, droot) = database();
        let part = terminal_part(&mut db, droot, "T3", &[0, 0, 0]);
        let functions: Vec<&Object> = area.iter().map(|id| p.doc.get(*id).unwrap()).collect();
        let fit = crate::device_selection::fit(
            &db.doc,
            &functions,
            db.doc.get(part).unwrap(),
            Default::default(),
        )
        .expect("three terminals, three templates");
        assert!(fit.unused.is_empty() && fit.pairs.len() == 3);
        let row = [pr::Row::new("T3", "")];
        assert!(
            pr::set_rows(&p.doc, ids[3], &row).is_err(),
            "auxiliary terminal"
        );
        assert!(pr::set_rows(&p.doc, ids[2], &row).is_ok());
        let (pin, ch) = function::create(&p.doc, root, &pin_def(), &x1(), &c).unwrap();
        p.commit("pin", ch).unwrap();
        assert!(pr::set_rows(&p.doc, pin, &row).is_ok(), "parts on pins");
    }

    /// An accessory part `number` of `subgroup`, alignable or not.
    fn accessory_part(
        db: &mut Session,
        root: ObjectId,
        number: &str,
        subgroup: &str,
        alignable: bool,
    ) {
        let (p, c) = crate::parts::new_part(&db.doc, root, number, "").unwrap();
        db.commit("p", vec![c]).unwrap();
        db.commit(
            "a",
            vec![
                Change::set(
                    p,
                    crate::parts::GENERIC_GROUP_KEY,
                    Value::Text("electrical_engineering".into()),
                ),
                Change::set(p, crate::parts::GROUP_KEY, Value::Text("terminals".into())),
                Change::set(p, crate::parts::SUBGROUP_KEY, Value::Text(subgroup.into())),
                Change::set(p, "part.alignable", Value::Bool(alignable)),
            ],
        )
        .unwrap();
    }

    #[test]
    fn alignable_accessories_take_rows_in_their_area() {
        // TRM-010 acceptance: a non-alignable part shows in Preview accessories only; an
        // alignable one gets its own row. TRM-031 acceptance: an end clamp added to a main
        // terminal is among its part entries and its row follows the area.
        let (mut db, droot) = database();
        terminal_part(&mut db, droot, "T2", &[0, 0]);
        accessory_part(&mut db, droot, "CLAMP", "end_clamp", true);
        accessory_part(&mut db, droot, "COVER", "cover", false);
        accessory_part(&mut db, droot, "PART", "partition", true);
        let (mut p, root) = project();
        let c = Completion::default();
        let g = generate(&p.doc, &db.doc, root, &x1(), "T2", "", "1-4", true, &c).unwrap();
        p.commit("generate", g.changes).unwrap();
        let (m1, m2) = (g.devices[0][0], g.devices[1][0]);
        let parts = |v: &[&str]| -> Vec<(String, String)> {
            v.iter().map(|n| (n.to_string(), String::new())).collect()
        };
        let ch = add_accessories(&p.doc, &db.doc, &[(m1, 2)], &parts(&["CLAMP", "COVER"])).unwrap();
        p.commit("add", ch).unwrap();
        let numbers: Vec<String> = pr::rows(&p.doc, m1).into_iter().map(|r| r.number).collect();
        assert_eq!(numbers, ["T2", "CLAMP", "COVER"]);
        assert_eq!(preview_accessories(&p.doc, m1), ["COVER"]);
        let strip = terminal::strips(&p.doc, &c).pop().unwrap();
        let shape = |p: &Session| -> Vec<String> {
            strip_rows(&p.doc, &strip)
                .iter()
                .map(|r| match r {
                    StripRow::Terminal(t) => {
                        terminal::designation(p.doc.get(*t).unwrap()).to_string()
                    }
                    StripRow::Accessory(a) => p
                        .doc
                        .get(a.reference)
                        .unwrap()
                        .text(pr::NUMBER_KEY)
                        .to_string(),
                })
                .collect()
        };
        assert_eq!(shape(&p), ["1", "2", "CLAMP", "3", "4"]);
        // Moving within the area: before the first terminal, and no further.
        let clamp = accessories(&p.doc, m1)[0].reference;
        p.commit("up", move_accessory(&p.doc, clamp, 2, -5))
            .unwrap();
        assert_eq!(shape(&p), ["CLAMP", "1", "2", "3", "4"]);
        // An accessory of the second device goes to the upper main terminal, after its area.
        let ch = add_accessories(&p.doc, &db.doc, &[(m2, 0)], &parts(&["PART"])).unwrap();
        p.commit("add", ch).unwrap();
        assert_eq!(shape(&p), ["CLAMP", "1", "2", "PART", "3", "4"]);
        let part = accessories(&p.doc, m2)[0].reference;
        let ch = to_upper_owner(&p.doc, &strip, part)
            .unwrap()
            .expect("an upper owner");
        p.commit("upper", ch).unwrap();
        assert_eq!(shape(&p), ["CLAMP", "1", "2", "PART", "3", "4"]);
        assert_eq!(pr::rows(&p.doc, m1).len(), 4);
        assert_eq!(pr::rows(&p.doc, m2).len(), 1);
        // Delete removes the entry, the others kept in order.
        let refs: Vec<ObjectId> = accessories(&p.doc, m1)
            .iter()
            .map(|a| a.reference)
            .collect();
        p.commit("delete", delete_accessories(&p.doc, &refs[..1]).unwrap())
            .unwrap();
        let numbers: Vec<String> = pr::rows(&p.doc, m1).into_iter().map(|r| r.number).collect();
        assert_eq!(numbers, ["T2", "COVER", "PART"]);
    }

    #[test]
    fn the_legacy_structure_keeps_deleted_terminals() {
        // TRM-006 acceptance: templates generated from three terminals; one terminal
        // deleted stays in the strip as a free template and can be placed again. TRM-035:
        // numbering according to device definition takes the templates' designations.
        let (mut p, root) = project();
        let c = Completion::default();
        let (strip_def, ch) =
            function::create(&p.doc, root, &def(ReportRole::TerminalStrip, 0), &x1(), &c)
                .or_else(|_| {
                    let key = crate::function_definitions::library()
                        .definitions
                        .iter()
                        .find(|d| d.report == ReportRole::TerminalStrip && !d.deprecated)
                        .unwrap()
                        .key
                        .clone();
                    function::create(&p.doc, root, &key, &x1(), &c)
                })
                .unwrap();
        p.commit("definition", ch).unwrap();
        let mut ids = Vec::new();
        for k in 1..=3 {
            let (id, mut ch) =
                function::create(&p.doc, root, &def(ReportRole::Terminal, 2), &x1(), &c).unwrap();
            if let Some(Change::Insert(o)) = ch.first_mut() {
                o.props
                    .insert_raw(terminal::DESIGNATION_KEY, 0, Value::Text(k.to_string()));
                o.props
                    .insert_raw(function::MAIN_TERMINAL_KEY, 0, Value::Bool(false));
                o.props
                    .insert_raw(terminal::SORT_KEY, 0, Value::Text(k.to_string()));
            }
            p.commit("t", ch).unwrap();
            ids.push(id);
        }
        let strip = |doc: &Document| terminal::strips(doc, &c).pop().unwrap();
        assert!(legacy_allowed(&p.doc, &strip(&p.doc)));
        p.commit(
            "templates",
            generate_templates(&p.doc, &strip(&p.doc), &ids).unwrap(),
        )
        .unwrap();
        assert_eq!(legacy_templates(&p.doc, &strip(&p.doc)).len(), 3);
        assert!(
            generate_templates(&p.doc, &strip(&p.doc), &ids)
                .unwrap()
                .is_empty(),
            "only terminals lacking one"
        );
        let _ = strip_def;
        p.commit("delete", vec![Change::Remove(ids[1])]).unwrap();
        let (pairs, free) = legacy_pairs(&p.doc, &strip(&p.doc));
        assert_eq!(pairs.len(), 2);
        assert_eq!(free.len(), 1, "the deleted terminal's template stays");
        let s = strip(&p.doc);
        let (again, ch) = terminal_from_template(&p.doc, root, &s, free[0], &c).unwrap();
        p.commit("again", ch).unwrap();
        p.commit(
            "sort",
            vec![Change::set(
                again,
                terminal::SORT_KEY,
                Value::Text("2".into()),
            )],
        )
        .unwrap();
        assert_eq!(terminal::designation(p.doc.get(again).unwrap()), "2");
        assert!(legacy_pairs(&p.doc, &strip(&p.doc)).1.is_empty());
        // Device definition numbering hands the templates' designations out in order:
        // terminal "?" takes 1 again; "Only marked" leaves the others.
        p.commit(
            "rename",
            vec![Change::set(
                ids[0],
                terminal::DESIGNATION_KEY,
                Value::Text("?".into()),
            )],
        )
        .unwrap();
        let opt = crate::terminal_numbering::Options {
            designations: crate::terminal_numbering::Designations::DeviceDefinition,
            only_marked: true,
            ..Default::default()
        };
        let changes = crate::terminal_numbering::number(
            &p.doc,
            &[strip(&p.doc)],
            &[],
            &opt,
            &c,
            &crate::page::PageStructure::default(),
        );
        assert_eq!(changes.len(), 1);
        p.commit("number", changes).unwrap();
        assert_eq!(terminal::designation(p.doc.get(ids[0]).unwrap()), "1");
        // With a main terminal the legacy structure is not allowed.
        p.commit(
            "main",
            vec![Change::set(
                ids[2],
                function::MAIN_TERMINAL_KEY,
                Value::Bool(true),
            )],
        )
        .unwrap();
        assert!(generate_templates(&p.doc, &strip(&p.doc), &[]).is_err());
    }

    #[test]
    fn new_terminal_devices_go_below_the_marked_one() {
        // TRM-030: from the strip editor, new terminal devices go below the marked
        // terminal, the devices after them moving down.
        let (mut db, droot) = database();
        terminal_part(&mut db, droot, "T1", &[0]);
        let (mut p, root) = project();
        let c = Completion::default();
        let g = generate(&p.doc, &db.doc, root, &x1(), "T1", "", "1-3", true, &c).unwrap();
        p.commit("first", g.changes).unwrap();
        let s = terminal::strips(&p.doc, &c).pop().unwrap();
        let mut g2 = generate(&p.doc, &db.doc, root, &x1(), "T1", "", "7-8", true, &c).unwrap();
        place_after(&p.doc, &s, s.terminals[0], &mut g2, &c);
        p.commit("second", g2.changes).unwrap();
        let s = terminal::strips(&p.doc, &c).pop().unwrap();
        let names: Vec<&str> = s
            .terminals
            .iter()
            .map(|t| terminal::designation(p.doc.get(*t).unwrap()))
            .collect();
        assert_eq!(names, ["1", "7", "8", "2", "3"]);
    }
}
