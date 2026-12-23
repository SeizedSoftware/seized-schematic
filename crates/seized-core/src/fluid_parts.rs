//! What fluid parts say of connection dimensions (ADR-0274; spec FLU-040): a fitting's or
//! device's from its function templates, a line's ends from its hose line or its own part.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::fluid_check::{SOURCE_KEY, TARGET_KEY};
use crate::function_template as ft;
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object};
use crate::units::UnitGroup;
use crate::value::Value;

/// The connection dimensions a part's line has at its source and target.
pub const PART_ENDS: [(&str, &str); 2] = [
    ("part.connection_dimension_source", SOURCE_KEY),
    ("part.connection_dimension_target", TARGET_KEY),
];
/// The outside diameter of a pipe's or hose's part.
pub const OUTSIDE_DIAMETER_KEY: &str = "part.outside_diameter";

/// The connection dimension of fitting `part` of `doc`: the first its templates give.
pub fn fitting_dimension(doc: &Document, part: &Object) -> Option<String> {
    ft::templates(doc, part.id)
        .into_iter()
        .flat_map(|t| t.text(ft::CONNECTION_DIMENSION_KEY).lines())
        .map(str::trim)
        .find(|d| !d.is_empty())
        .map(str::to_string)
}

/// What part `part` of `doc` gives a conduit, piping or hose line chosen for its type
/// (FLU-033): the type, the number of tubes (none for a single line, such as a hose), the
/// diameter and the data any selected part copies. It replaces what the line has.
pub fn conduit_data(doc: &Document, line: &Object, part: &Object) -> Vec<Change> {
    use crate::cable;
    use crate::connection_data::CrossSectionUnit;
    use crate::format::Choice;
    use crate::part_reference as pr;
    let mut out = pr::apply_transfers(line.id, &pr::transfers(doc, line, part), |_| {
        pr::Resolution::Overwrite
    });
    out.push(Change::set(
        line.id,
        cable::TYPE_KEY,
        Value::Text(part.text("part.type_number").into()),
    ));
    let tubes = crate::cable_parts::Facts::of(doc, part).conductors;
    if tubes > 0 || part.get("part.number_of_connections").is_none() {
        out.push(Change::SetProp {
            id: line.id,
            key: cable::CONNECTIONS_KEY.into(),
            slot: 0,
            value: (tubes > 1).then(|| Value::Text(tubes.to_string())),
        });
    }
    if let Some(mm) = millimetres(part, "part.connection_cross_section_diameter") {
        out.push(Change::set(
            line.id,
            cable::CROSS_SECTION_KEY,
            Value::Text(mm.trim_end_matches(" mm").into()),
        ));
        out.push(Change::set(
            line.id,
            cable::CROSS_SECTION_UNIT_KEY,
            Value::Int(CrossSectionUnit::Mm.code()),
        ));
    }
    out
}

/// Length `key` of `part` in millimetres, with the unit, unless it has none.
fn millimetres(part: &Object, key: &str) -> Option<String> {
    let Some(Value::Quantity(q)) = part.get(key) else {
        return None;
    };
    let mm = UnitGroup::Length.unit("mm")?;
    (q.base > 0.0).then(|| q.format(mm, 3))
}

/// The dimensions at the ends of a fluid connection of the resolved data `resolved` and
/// connection definition `definition` that its hose line, piping or conduit gives, else its
/// part: the part's own, else its outside diameter where the line is a pipe or a tube.
/// `points` are the connection's definition points.
pub fn line_dimensions(
    doc: &Document,
    points: &[&Object],
    resolved: &BTreeMap<&'static str, Value>,
    definition: &str,
) -> Vec<(&'static str, String)> {
    let text = |k: &str| {
        resolved
            .get(k)
            .and_then(Value::as_text)
            .unwrap_or("")
            .trim()
    };
    let line = line_of(doc, points, &text);
    let number = text(crate::connection_data::PART_NUMBER_KEY);
    let part = (!number.is_empty())
        .then(|| {
            let variant = text(crate::connection_data::PART_VARIANT_KEY);
            crate::part_reference::stored(doc, number, variant)
        })
        .flatten();
    let is_pipe = crate::fluid_line::DEFINITIONS
        .iter()
        .any(|v| crate::fluid_line::definition_key(v) == definition);
    let outside = part
        .filter(|_| is_pipe)
        .and_then(|p| millimetres(p, OUTSIDE_DIAMETER_KEY));
    PART_ENDS
        .into_iter()
        .filter_map(|(part_key, key)| {
            let own = |o: Option<&Object>, k: &str| {
                o.map(|o| o.text(k).trim().to_string())
                    .filter(|v| !v.is_empty())
            };
            let dimension = own(line, key)
                .or_else(|| own(part, part_key))
                .or_else(|| outside.clone())?;
            Some((key, dimension))
        })
        .collect()
}

/// The hose line, piping or conduit a connection belongs to: the one that placed a definition
/// point of `points`, else the one of the connection's device tag, `text` reading it.
fn line_of<'a, 'd>(
    doc: &'d Document,
    points: &[&Object],
    text: &impl Fn(&str) -> &'a str,
) -> Option<&'d Object> {
    let placed = points.iter().find_map(|p| {
        let id = crate::object::ObjectId::parse(p.text(crate::cable::DEFINED_BY_KEY))?;
        doc.get(id).filter(|o| crate::cable::is_conduit(o))
    });
    placed.or_else(|| {
        let device = text(Block::Device.key());
        if device.is_empty() {
            return None;
        }
        // A block only one of the two gives is the page's or box's at the other.
        let same = |o: &Object| {
            DEVICE_BLOCKS.iter().all(|b| {
                let (a, b) = (o.text(b.key()), text(b.key()));
                a.is_empty() || b.is_empty() || a == b
            })
        };
        doc.of_class(crate::function::CLASS).find(|o| {
            o.text(Block::Device.key()) == device && crate::cable::is_conduit(o) && same(o)
        })
    })
}
