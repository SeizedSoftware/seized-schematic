//! The generic sample parts (T14.7, ADR-0234): a small parts database a new installation can
//! select from, drawn up by us with typical ratings and no manufacturer's data. They are data
//! in `content/parts.toml`; the sample projects take their parts from here too.

use std::sync::LazyLock;

use serde::Deserialize;

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::function_template as ft;
use crate::object::{Document, Object, ObjectId};
use crate::units::{Quantity, UnitGroup};
use crate::value::{Lang, MlText, Value};

/// The name of the parts database holding them.
pub const NAME: &str = "Sample parts";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    number: String,
    description: String,
    /// Generic product group, product group and subgroup, separated by slashes.
    group: String,
    /// Width, height and depth in mm.
    size: Option<[f64; 3]>,
    /// Rated current in A.
    current: Option<f64>,
    /// The function templates: definition key and connection point designations.
    functions: Vec<(String, String)>,
    /// A cable's conductors by colour; GNYE is the protective one.
    #[serde(default)]
    conductors: String,
    /// The conductors' cross-section in mm².
    #[serde(default)]
    section: String,
}

#[derive(Deserialize)]
struct Parts {
    part: Vec<Part>,
}

static PARTS: LazyLock<Vec<Part>> = LazyLock::new(|| {
    toml::from_str::<Parts>(include_str!("../content/parts.toml"))
        .expect("content/parts.toml")
        .part
});

/// The function definition whose own key is `name`: the one a starter symbol draws, since
/// several definitions may share an own key, else the first of the library.
fn definition(name: &str) -> Option<String> {
    let own = |key: &str| key.rsplit('/').next() == Some(name);
    if name == "cable_definition" {
        return crate::cable::definition_key(false);
    }
    if name == "hose_line_definition" {
        return Some(crate::cable::ConduitKind::HoseLine.definition_key());
    }
    static STARTERS: LazyLock<Vec<String>> = LazyLock::new(|| {
        crate::symbol_starter::library()
            .symbols
            .values()
            .filter_map(|s| s.function.clone())
            .collect()
    });
    STARTERS.iter().find(|k| own(k)).cloned().or_else(|| {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.deprecated && own(&d.key))
            .map(|d| d.key.clone())
    })
}

/// The changes adding every sample part `doc` lacks below parts database `root`.
pub fn add(doc: &Document, root: ObjectId) -> Result<Vec<Change>, String> {
    use crate::parts::{self, GENERIC_GROUP_KEY, GROUP_KEY, SUBGROUP_KEY};
    let mut out = Vec::new();
    for p in PARTS.iter() {
        if parts::find(doc, &p.number, "").is_some() {
            continue;
        }
        let (id, Change::Insert(mut o)) = parts::new_part(doc, root, &p.number, "")? else {
            unreachable!("a new part is inserted")
        };
        o.props.insert_raw(
            "part.description",
            0,
            Value::MlText(MlText::single(Lang::new("en"), p.description.clone())),
        );
        for (key, group) in [GENERIC_GROUP_KEY, GROUP_KEY, SUBGROUP_KEY]
            .into_iter()
            .zip(p.group.split('/'))
        {
            o.props.insert_raw(key, 0, Value::Text(group.into()));
        }
        for (key, mm) in ["part.width", "part.height", "part.depth"]
            .into_iter()
            .zip(p.size.into_iter().flatten())
        {
            o.props.insert_raw(key, 0, Value::Dec(mm));
        }
        if let Some(a) = p.current {
            let current = Quantity::in_base(UnitGroup::Current, a);
            o.props
                .insert_raw("part.current", 0, Value::Quantity(current));
        }
        out.push(Change::Insert(o));
        for (k, (name, points)) in p.functions.iter().enumerate() {
            let key =
                definition(name).ok_or_else(|| format!("{}: no definition {name}", p.number))?;
            let mut t = Object::new(ft::CLASS);
            t.parent = Some(id);
            t.props.insert_raw(ft::DEFINITION_KEY, 0, Value::Text(key));
            t.props
                .insert_raw(ft::POSITION_KEY, 0, Value::Int(k as i64 + 1));
            for (n, d) in points.split_whitespace().enumerate() {
                t.props
                    .insert_raw(ft::DESIGNATIONS_KEY, n as u16 + 1, Value::Text(d.into()));
            }
            out.push(Change::Insert(t));
        }
        for (k, color) in p.conductors.split_whitespace().enumerate() {
            let position = p.functions.len() + k + 1;
            out.push(Change::Insert(conductor(id, position, color, &p.section)?));
        }
    }
    Ok(out)
}

/// The template of a cable part's conductor.
fn conductor(
    part: ObjectId,
    position: usize,
    color: &str,
    section: &str,
) -> Result<Object, String> {
    use crate::cable_parts as cp;
    let wire = crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| {
            d.report == crate::function_definitions::ReportRole::Connection
                && !d.general
                && !d.deprecated
        })
        .ok_or("no wire definition")?;
    let mut t = Object::new(ft::CLASS);
    t.parent = Some(part);
    let mut set = |k: &str, v: Value| t.props.insert_raw(k, 0, v);
    set(ft::DEFINITION_KEY, Value::Text(wire.key.clone()));
    set(ft::POSITION_KEY, Value::Int(position as i64));
    set(cp::COLOR_KEY, Value::Text(color.into()));
    set(cp::CROSS_SECTION_KEY, Value::Text(section.into()));
    if color == "GNYE" {
        let pe = crate::point_logic::Potential::PE.code();
        set(cp::POTENTIAL_KEY, Value::Int(pe));
    }
    Ok(t)
}

/// The number of the first sample part in `central` with a template for every function of a
/// device: `functions` are its definition keys and connection point designations, the main
/// function first. A terminal's designation is its own, not its part's.
fn part_for(central: &Document, functions: &[(String, Vec<String>)]) -> Option<String> {
    crate::parts::parts(central)
        .find(|p| {
            let mut free: Vec<(String, Vec<String>)> = ft::templates(central, p.id)
                .iter()
                .map(|t| {
                    (
                        t.text(ft::DEFINITION_KEY).to_string(),
                        ft::designations(t)
                            .into_iter()
                            .map(|(_, d)| d.to_string())
                            .collect(),
                    )
                })
                .collect();
            let fits = |key: &str, template: &str| {
                let lib = crate::function_definitions::library();
                matches!((lib.get(key), lib.get(template)), (Some(k), Some(t)) if k.fits(t))
            };
            // The main function is the part's first one.
            matches!((free.first(), functions.first()), (Some(t), Some(f)) if fits(&f.0, &t.0))
                && functions.iter().all(|(key, points)| {
                    let found = free
                        .iter()
                        .position(|(t, d)| fits(key, t) && (points.is_empty() || d == points));
                    found.map(|k| free.remove(k)).is_some()
                })
        })
        .map(|p| p.text(crate::parts::NUMBER_KEY).to_string())
}

/// The changes giving every device of project `doc` its part from `central` (the sample
/// parts), and the part data into the project.
pub fn assign(doc: &Document, central: &Document, c: &Completion) -> Result<Vec<Change>, String> {
    use crate::part_reference as pr;
    let mut out = Vec::new();
    let mut wanted = Vec::new();
    for d in crate::function::devices(doc, c) {
        let Some(main) = d.main.and_then(|id| doc.get(id)) else {
            continue;
        };
        // A hose line has the parts its configuration names.
        if crate::hose::is_hose_line(main) {
            continue;
        }
        let mut members: Vec<&Object> = d.functions.iter().filter_map(|id| doc.get(*id)).collect();
        members.sort_by_key(|f| f.id != main.id);
        // Each terminal of a strip is a part of its own.
        let terminal = |f: &Object| f.get(crate::terminal::DESIGNATION_KEY).is_some();
        let devices: Vec<Vec<&Object>> = if members.iter().any(|f| terminal(f)) {
            members
                .into_iter()
                .filter(|f| terminal(f))
                .map(|f| vec![f])
                .collect()
        } else {
            vec![members]
        };
        for members in devices {
            let functions: Vec<(String, Vec<String>)> = members
                .iter()
                .map(|f| {
                    let points = if terminal(f) {
                        Vec::new()
                    } else {
                        (1..=Function(f).point_count())
                            .filter_map(|k| {
                                f.props
                                    .get(crate::symbol::POINT_DESIGNATION, k as u16)?
                                    .as_text()
                                    .map(str::to_string)
                            })
                            .filter(|d| !d.is_empty())
                            .collect()
                    };
                    (Function(f).definition_key().to_string(), points)
                })
                .collect();
            let Some(number) = part_for(central, &functions) else {
                return Err(format!(
                    "no sample part for {}",
                    crate::device_tag::shown(doc, members[0], c)
                ));
            };
            out.extend(pr::set_rows(
                doc,
                members[0].id,
                &[pr::Row::new(&number, "")],
            )?);
            wanted.push((number, String::new()));
        }
    }
    wanted.sort();
    wanted.dedup();
    let mut changes = pr::store_parts(doc, central, &wanted)?;
    changes.extend(out);
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A document of a parts database holding the sample parts.
    fn database() -> Document {
        let mut doc = Document::new();
        let root = crate::parts::new_database(NAME);
        let id = root.id;
        doc.insert(root);
        for c in add(&doc, id).unwrap() {
            let Change::Insert(o) = c else { panic!() };
            doc.insert(o);
        }
        doc
    }

    #[test]
    fn every_sample_part_passes_the_part_check() {
        let doc = database();
        for p in crate::parts::parts(&doc) {
            assert_eq!(
                crate::parts::check(&doc, p),
                [""; 0],
                "{}",
                p.text(crate::parts::NUMBER_KEY)
            );
            for t in ft::templates(&doc, p.id) {
                assert_eq!(ft::check(t), None);
            }
        }
        assert_eq!(crate::parts::parts(&doc).count(), PARTS.len());
    }
}
