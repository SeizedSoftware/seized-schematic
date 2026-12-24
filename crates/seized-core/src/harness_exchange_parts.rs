//! Parts in the harness exchange (T14.23; spec HWS-046, HWS-048): the accessories of
//! functions, pins and connections, wire terminals by the end they are on, and the data of
//! wire harnesses and cable units. The first row of a function's parts is its main part unless
//! it is allocated as an accessory; every later row is an accessory. What a file says of parts
//! is set in the project by the synchronisation, and what it does not mention stays.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::format::Choice;
use crate::function;
use crate::harness::{self, Kind};
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::value::Value;
use crate::wiring3d::{ALLOCATION_KEY, Allocation};

/// What an additional part is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    #[default]
    Accessory,
    /// A wire terminal at the connection's source.
    Source,
    /// A wire terminal at its target.
    Target,
}

impl Role {
    fn allocation(self) -> Allocation {
        match self {
            Role::Accessory => Allocation::Accessory,
            Role::Source => Allocation::Source,
            Role::Target => Allocation::Target,
        }
    }

    fn of(a: Allocation) -> Role {
        match a {
            Allocation::Source => Role::Source,
            Allocation::Target => Role::Target,
            Allocation::Part | Allocation::Accessory => Role::Accessory,
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_one(n: &i64) -> bool {
    *n == 1
}

fn one() -> i64 {
    1
}

/// A part besides the main one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FilePart {
    pub part: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub variant: String,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub count: i64,
    /// Its length in mm, for what is cut to length (a surface protection).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    #[serde(default)]
    pub role: Role,
    /// Generic product group, product group and subgroup, as a function's main part has them.
    #[serde(default)]
    pub classification: [String; 3],
    /// Marked for deletion: the project's row goes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub delete: bool,
}

impl FilePart {
    pub fn new(part: impl Into<String>, variant: impl Into<String>, role: Role) -> FilePart {
        FilePart {
            part: part.into(),
            variant: variant.into(),
            count: 1,
            role,
            ..FilePart::default()
        }
    }
}

/// A wire harness or cable unit with the data of its definition.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FileGroup {
    pub cable_unit: bool,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub part: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub variant: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accessories: Vec<FilePart>,
}

impl FileGroup {
    pub fn kind(&self) -> Kind {
        if self.cable_unit {
            Kind::CableUnit
        } else {
            Kind::Harness
        }
    }
}

/// The classification of project part `number`/`variant`.
pub fn classification(doc: &Document, number: &str, variant: &str) -> [String; 3] {
    pr::stored(doc, number, variant)
        .map(|p| {
            [
                crate::parts::GENERIC_GROUP_KEY,
                crate::parts::GROUP_KEY,
                crate::parts::SUBGROUP_KEY,
            ]
            .map(|k| p.text(k).to_string())
        })
        .unwrap_or_default()
}

/// The length of row `r` in mm, for what is cut to length.
fn length_mm(r: &pr::Row) -> Option<f64> {
    use crate::connection_data::LengthUnit;
    let l = r.data.get(pr::SUBSET_KEY)?.as_dec().filter(|l| *l > 0.0)?;
    let unit = r.data.get(pr::SUBSET_UNIT_KEY).and_then(Value::as_int);
    let unit = LengthUnit::from_code(unit.unwrap_or(0));
    Some(unit.convert(l, LengthUnit::Mm, LengthUnit::Mm))
}

/// The main part and the others of object `id`.
pub type Parts = (Option<FilePart>, Vec<FilePart>);

/// The parts of object `id` as the exchange carries them (HWS-048): the first row is the main
/// part unless it is allocated as an accessory, or, of a connection, to one of its ends.
pub fn parts_of(doc: &Document, id: ObjectId) -> Parts {
    let mut main = None;
    let mut others = Vec::new();
    for (n, r) in pr::rows(doc, id).into_iter().enumerate() {
        let allocation = r
            .data
            .get(ALLOCATION_KEY)
            .and_then(Value::as_int)
            .map_or(Allocation::Part, Allocation::from_code);
        let p = FilePart {
            count: r.count,
            length: length_mm(&r),
            classification: classification(doc, &r.number, &r.variant),
            ..FilePart::new(&r.number, &r.variant, Role::of(allocation))
        };
        if n == 0 && allocation == Allocation::Part {
            main = Some(p);
        } else {
            others.push(p);
        }
    }
    (main, others)
}

/// The parts of a device box (HWS-046): with one device in it, the box's own part, else the
/// device's; with several, the parts of all of them.
fn box_parts(doc: &Document, b: &Object) -> Parts {
    let own = parts_of(doc, b.id);
    let inside: Vec<FilePart> = doc
        .of_class(function::CLASS)
        .filter(|o| o.id != b.id && o.parent == b.parent)
        .filter(|o| function::Function(o).is_main() && !crate::boxes::is_device_box(o))
        .filter(|o| crate::boxes::device_box(doc, o).map(|x| x.id) == Some(b.id))
        .filter_map(|o| parts_of(doc, o.id).0)
        .collect();
    match (own.0.is_some(), inside.len()) {
        (true, 0 | 1) | (false, 0) => own,
        _ => {
            let mut all = inside.into_iter();
            let main = all.next();
            let others = all.map(|p| FilePart {
                role: Role::Accessory,
                ..p
            });
            (main, others.chain(own.0).chain(own.1).collect())
        }
    }
}

/// The parts of function `f`: a device box has those of its devices.
pub fn function_parts(doc: &Document, f: &Object) -> Parts {
    if crate::boxes::is_device_box(f) {
        box_parts(doc, f)
    } else {
        parts_of(doc, f.id)
    }
}

/// The wire harnesses and cable units of the project that `wanted` names, with their
/// definitions' data.
pub fn groups(doc: &Document, wanted: impl Fn(Kind, &str) -> bool) -> Vec<FileGroup> {
    harness::harnesses(doc)
        .into_iter()
        .filter(|h| wanted(h.kind, &h.name))
        .filter_map(|h| {
            let def = doc.get(*h.definitions.first()?)?;
            let (main, accessories) = parts_of(doc, def.id);
            let (part, variant) = main.map(|m| (m.part, m.variant)).unwrap_or_default();
            Some(FileGroup {
                cable_unit: h.kind == Kind::CableUnit,
                name: h.name,
                part,
                variant,
                description: description(def),
                accessories,
            })
        })
        .collect()
}

/// Where a definition's description is: its function text.
const DESCRIPTION_KEY: &str = "function_text";

fn description(def: &Object) -> String {
    match def.get(DESCRIPTION_KEY) {
        Some(Value::MlText(m)) => m
            .languages()
            .next()
            .and_then(|l| m.get_exact(l))
            .unwrap_or_default()
            .to_string(),
        Some(Value::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

/// What a file says of an object's parts, as rows of the project; none when it says nothing.
fn wanted_rows(
    doc: &Document,
    id: ObjectId,
    (part, variant): (&str, &str),
    accessories: &[FilePart],
) -> Option<Vec<pr::Row>> {
    if part.is_empty() && accessories.is_empty() {
        return None;
    }
    // An auxiliary function carries no parts (FUN-001): its device's main function does.
    let carries = doc
        .get(id)
        .is_some_and(|o| o.class != function::CLASS || function::Function(o).takes_parts());
    if !carries {
        return None;
    }
    let mut rows = pr::rows(doc, id);
    let is_main = |r: &pr::Row| {
        r.data
            .get(ALLOCATION_KEY)
            .and_then(Value::as_int)
            .map_or(Allocation::Part, Allocation::from_code)
            == Allocation::Part
    };
    if !part.is_empty() {
        match rows.first_mut().filter(|r| is_main(r)) {
            Some(r) if r.number == part && r.variant == variant => {}
            // Another part: what was typed at the old one says nothing of it.
            Some(r) => *r = pr::Row::new(part, variant),
            None => rows.insert(0, pr::Row::new(part, variant)),
        }
    }
    for a in accessories {
        let code = Value::Int(a.role.allocation().code());
        let found = rows.iter().position(|r| {
            let role = r.data.get(ALLOCATION_KEY).and_then(Value::as_int);
            let role = Role::of(role.map_or(Allocation::Part, Allocation::from_code));
            r.number == a.part && r.variant == a.variant && role == a.role
        });
        // The main part is not its own accessory.
        let found = found.filter(|k| *k > 0 || !is_main(&rows[0]));
        match found {
            Some(k) if a.delete => {
                rows.remove(k);
            }
            Some(k) => {
                rows[k].count = a.count;
                if length_mm(&rows[k]) != a.length {
                    set_length(&mut rows[k], a.length);
                }
            }
            None if a.delete => {}
            None => {
                let mut r = pr::Row::new(&a.part, &a.variant);
                r.count = a.count;
                r.data.insert(ALLOCATION_KEY.into(), code);
                set_length(&mut r, a.length);
                rows.push(r);
            }
        }
    }
    Some(rows)
}

fn set_length(r: &mut pr::Row, mm: Option<f64>) {
    let Some(l) = mm else { return };
    let unit = crate::connection_data::LengthUnit::Mm.code();
    r.data.insert(pr::SUBSET_KEY.into(), Value::Dec(l));
    r.data.insert(pr::SUBSET_UNIT_KEY.into(), Value::Int(unit));
}

/// Rows as the synchronisation shows them.
fn text(rows: &[pr::Row]) -> String {
    let one = |r: &pr::Row| {
        let mut t = r.number.clone();
        if !r.variant.is_empty() {
            t = format!("{t} ({})", r.variant);
        }
        if r.count != 1 {
            t = format!("{} x {t}", r.count);
        }
        if let Some(l) = r.data.get(pr::SUBSET_KEY).and_then(Value::as_dec) {
            t = format!("{t}, {l}");
        }
        t
    };
    rows.iter().map(one).collect::<Vec<_>>().join("; ")
}

/// How the parts a file names differ from object `id`'s: the file's and the project's as text.
pub fn difference(
    doc: &Document,
    id: ObjectId,
    main: (&str, &str),
    accessories: &[FilePart],
) -> Option<(String, String)> {
    let now = pr::rows(doc, id);
    let want = wanted_rows(doc, id, main, accessories)?;
    (now != want).then(|| (text(&want), text(&now)))
}

/// The changes giving object `id` the parts a file names. An object that takes no parts of its
/// own (an auxiliary function) is left as it is.
pub fn set_parts(
    doc: &Document,
    id: ObjectId,
    main: (&str, &str),
    accessories: &[FilePart],
) -> Result<Vec<Change>, String> {
    let Some(want) = wanted_rows(doc, id, main, accessories) else {
        return Ok(Vec::new());
    };
    if pr::rows(doc, id) == want {
        return Ok(Vec::new());
    }
    if doc.get(id).is_some_and(|o| o.class == function::CLASS) {
        return pr::set_rows(doc, id, &want);
    }
    let mut out: Vec<Change> = pr::references(doc, id)
        .iter()
        .map(|r| Change::Remove(r.id))
        .collect();
    out.extend(pr::new_references(id, &want)?);
    Ok(out)
}

/// The changes giving the project's definitions the data of `groups` (HWS-046): part number,
/// description and accessories, protections with their lengths. A harness without a definition
/// has nowhere to keep them.
pub fn set_groups(
    doc: &Document,
    groups: &[FileGroup],
    lang: &crate::value::Lang,
) -> Result<Vec<Change>, String> {
    let project = harness::harnesses(doc);
    let mut out = Vec::new();
    for g in groups {
        let def = project
            .iter()
            .find(|h| h.kind == g.kind() && h.name == g.name)
            .and_then(|h| h.definitions.first())
            .and_then(|d| doc.get(*d));
        let Some(def) = def else { continue };
        out.extend(set_parts(
            doc,
            def.id,
            (&g.part, &g.variant),
            &g.accessories,
        )?);
        if !g.description.is_empty() && description(def) != g.description {
            let reg = crate::props::PropertyRegistry::shared();
            if let Some(d) = reg.get(&def.class, DESCRIPTION_KEY) {
                let value =
                    crate::props::parse_value(d, &g.description, def.get(DESCRIPTION_KEY), lang)?;
                out.push(Change::SetProp {
                    id: def.id,
                    key: DESCRIPTION_KEY.into(),
                    slot: 0,
                    value,
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::device_tag::Completion;
    use crate::object::Object;

    #[test]
    fn a_harness_takes_its_data_from_the_file_once() {
        // HWS-046: part number, description and accessories go to the definition; a harness
        // the project does not define keeps none.
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let c = Completion::default();
        let (_, cs) = harness::new_definition(&doc, Kind::Harness, "H1", "WH1", &c).unwrap();
        apply_raw(&mut doc, cs);
        let sleeve = FilePart {
            length: Some(120.0),
            ..FilePart::new("SLEEVE", "", Role::Accessory)
        };
        let group = |name: &str| FileGroup {
            name: name.into(),
            part: "KIT".into(),
            description: "Door harness".into(),
            accessories: vec![sleeve.clone()],
            ..FileGroup::default()
        };
        let wanted = [group("H1"), group("H9")];
        let en = crate::value::Lang::new("en");
        let cs = set_groups(&doc, &wanted, &en).unwrap();
        apply_raw(&mut doc, cs);
        let now = groups(&doc, |_, _| true);
        assert_eq!(now, wanted[..1]);
        assert!(set_groups(&doc, &wanted, &en).unwrap().is_empty());
    }
}
