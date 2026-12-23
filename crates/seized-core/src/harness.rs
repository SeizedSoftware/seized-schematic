//! Wire harnesses and cable units (T7.21, ADR-0111; spec CAB-070, CAB-071, CAB-075): the
//! definitions that carry their data and parts, the components that join them by name,
//! and renaming a harness with its components.

use crate::command::Change;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function};
use crate::function_definitions::ReportRole;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

crate::format::choice_enum!(
    /// What a definition defines (CAB-070).
    Kind {
        Harness = 1 => "Wire harness",
        CableUnit = 2 => "Cable unit",
    }
);

impl Kind {
    /// The property naming a component's harness or cable unit.
    pub fn name_key(self) -> &'static str {
        match self {
            Kind::Harness => "wire_harness_name",
            Kind::CableUnit => "cable_unit_name",
        }
    }

    /// Its definition's key.
    pub fn definition_key(self) -> &'static str {
        match self {
            Kind::Harness => {
                "general/general_special_functions/wire_harness/wire_harness/wire_harness_definition"
            }
            Kind::CableUnit => {
                "general/general_special_functions/cable_unit/cable_unit/cable_unit_definition"
            }
        }
    }
}

/// Whether `o` is a wire harness or cable unit definition, and which.
pub fn definition_kind(o: &Object) -> Option<Kind> {
    if o.class != function::CLASS
        || Function(o).definition().map(|d| d.report) != Some(ReportRole::Harness)
    {
        return None;
    }
    Some(
        if Function(o).definition_key() == Kind::CableUnit.definition_key() {
            Kind::CableUnit
        } else {
            Kind::Harness
        },
    )
}

/// The harness or cable unit a function or connection belongs to by name: a harness name
/// first.
pub fn membership(o: &Object) -> Option<(Kind, String)> {
    Kind::ALL.iter().find_map(|k| {
        let name = o.text(k.name_key()).trim();
        (!name.is_empty()).then(|| (*k, name.to_string()))
    })
}

/// A wire harness or cable unit (CAB-070): its definitions and its components.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Harness {
    pub kind: Kind,
    pub name: String,
    pub definitions: Vec<ObjectId>,
    /// Functions and connections of its name, not definitions.
    pub components: Vec<ObjectId>,
}

/// The harnesses and cable units of the project, by kind and name (CAB-075).
pub fn harnesses(doc: &Document) -> Vec<Harness> {
    let mut by: std::collections::BTreeMap<(i64, String), Harness> = Default::default();
    let objects = doc
        .of_class(function::CLASS)
        .chain(doc.of_class(crate::connection::CLASS));
    for o in objects {
        let def = definition_kind(o);
        let Some((kind, name)) = membership(o)
            .filter(|(k, _)| def.is_none_or(|d| d == *k))
            .or_else(|| def.map(|k| (k, String::new())))
        else {
            continue;
        };
        let h = by
            .entry((kind.code(), name.clone()))
            .or_insert_with(|| Harness {
                kind,
                name,
                definitions: Vec::new(),
                components: Vec::new(),
            });
        if def.is_some() {
            h.definitions.push(o.id);
        } else {
            h.components.push(o.id);
        }
    }
    by.into_values().collect()
}

/// Whether part reference `r` of definition `def` is its assembly part (CAB-070): the
/// first row.
pub fn is_assembly_part(doc: &Document, def: &Object, r: &Object) -> bool {
    crate::part_reference::references(doc, def.id)
        .first()
        .is_some_and(|first| first.id == r.id)
}

/// The changes renaming harness or cable unit `old` of `kind` to `new` (CAB-075): its
/// definitions and every component.
pub fn rename(doc: &Document, kind: Kind, old: &str, new: &str) -> Result<Vec<Change>, String> {
    let new = new.trim();
    if new.is_empty() {
        return Err("Enter the new name".into());
    }
    let key = kind.name_key();
    if old != new
        && harnesses(doc)
            .iter()
            .any(|h| h.kind == kind && h.name == new)
    {
        return Err(format!("{} {new} exists already", kind.name()));
    }
    Ok(doc
        .of_class(function::CLASS)
        .chain(doc.of_class(crate::connection::CLASS))
        .filter(|o| o.text(key) == old)
        .map(|o| Change::set(o.id, key, Value::Text(new.into())))
        .collect())
}

/// A new unplaced definition of `kind` named `name` with DT `dt` under the project root
/// (CAB-071: predefined in the navigator, placed later).
pub fn new_definition(
    doc: &Document,
    kind: Kind,
    name: &str,
    dt: &str,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id)
        .ok_or("no project")?;
    let tag = [(Block::Device, dt.to_string())];
    let (id, mut ch) = function::create(doc, root, kind.definition_key(), &tag, c)?;
    if let Some(Change::Insert(o)) = ch.first_mut() {
        o.props
            .insert_raw(kind.name_key(), 0, Value::Text(name.trim().into()));
        o.props.insert_raw(function::MAIN_KEY, 0, Value::Bool(true));
    }
    Ok((id, ch))
}

/// The changes placing definition `id` on `page` at `at` (CAB-071): a small rectangle the
/// scene draws with its DT, as device boxes are (ADR-0106).
pub fn place(
    doc: &Document,
    id: ObjectId,
    page: ObjectId,
    at: seized_geom::Point,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("the definition no longer exists")?;
    definition_kind(o).ok_or("Not a wire harness or cable unit definition")?;
    let shape = seized_geom::Shape::Rectangle {
        corner: at,
        width: 30.0,
        height: 8.0,
        angle: 0.0,
    };
    Ok(vec![
        Change::SetParent {
            id,
            parent: Some(page),
        },
        Change::set(id, crate::graphics::GEOMETRY_KEY, Value::Shape(shape)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        (s, page_id)
    }

    #[test]
    fn definitions_exist_and_are_no_cables() {
        for k in Kind::ALL {
            let d = crate::function_definitions::library()
                .get(k.definition_key())
                .unwrap_or_else(|| panic!("{} definition", k.name()));
            assert_eq!(d.report, ReportRole::Harness);
        }
    }

    #[test]
    fn a_placed_definition_is_a_harness_and_renaming_renames_its_components() {
        // CAB-071 acceptance: a placed definition is listed; CAB-075 acceptance: renaming
        // the harness renames its components.
        let (mut s, page) = project();
        let c = Completion::default();
        let (def, ch) = new_definition(&s.doc, Kind::Harness, "H-Door", "WH1", &c).unwrap();
        s.commit("def", ch).unwrap();
        let ch = place(&s.doc, def, page, seized_geom::Point::new(20.0, 20.0)).unwrap();
        s.commit("place", ch).unwrap();
        assert!(Function(s.doc.get(def).unwrap()).is_placed(&s.doc));
        assert!(!crate::cable::is_cable(s.doc.get(def).unwrap()));
        let (k1, ch) = function::create(
            &s.doc,
            page,
            "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general",
            &[(Block::Device, "K1".into())],
            &c,
        )
        .unwrap();
        s.commit("k", ch).unwrap();
        s.commit(
            "n",
            vec![Change::set(
                k1,
                Kind::Harness.name_key(),
                Value::Text("H-Door".into()),
            )],
        )
        .unwrap();
        let all = harnesses(&s.doc);
        assert_eq!(all.len(), 1);
        assert_eq!(
            (all[0].definitions.clone(), all[0].components.clone()),
            (vec![def], vec![k1])
        );
        let ch = rename(&s.doc, Kind::Harness, "H-Door", "H-Roof").unwrap();
        s.commit("rename", ch).unwrap();
        assert_eq!(
            s.doc.get(k1).unwrap().text(Kind::Harness.name_key()),
            "H-Roof"
        );
        assert_eq!(harnesses(&s.doc)[0].name, "H-Roof");
        assert!(rename(&s.doc, Kind::Harness, "H-Roof", " ").is_err());
    }

    fn definition_of(role: ReportRole) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == role && !d.deprecated)
            .unwrap()
            .key
            .clone()
    }

    #[test]
    fn renumbering_a_prefabricated_cable_renames_its_plugs() {
        // NEWS-014 acceptance: W5 to W6 renames its plugs tagged W5.
        let (mut s, page) = project();
        let c = Completion::default();
        let (w, ch) = crate::cable::new_line(
            &s.doc,
            page,
            seized_geom::Point::new(0.0, 0.0),
            seized_geom::Point::new(40.0, 0.0),
            false,
            &c,
        )
        .unwrap();
        s.commit("w", ch).unwrap();
        s.commit(
            "dt",
            vec![Change::set(
                w,
                Block::Device.key(),
                Value::Text("W5".into()),
            )],
        )
        .unwrap();
        let (plug, ch) = function::create(
            &s.doc,
            page,
            &definition_of(ReportRole::Plug),
            &[(Block::Device, "W5".into())],
            &c,
        )
        .unwrap();
        s.commit("plug", ch).unwrap();
        let (other, ch) = function::create(
            &s.doc,
            page,
            &definition_of(ReportRole::Plug),
            &[(Block::Device, "X9".into())],
            &c,
        )
        .unwrap();
        s.commit("other", ch).unwrap();
        let ch = crate::cable_auto::rename(&s.doc, "-W5", "W6", &c);
        s.commit("renumber", ch).unwrap();
        let dt = |id| s.doc.get(id).unwrap().text(Block::Device.key()).to_string();
        assert_eq!(
            (dt(w), dt(plug), dt(other)),
            ("W6".into(), "W6".into(), "X9".into())
        );
    }

    #[test]
    fn a_harness_cable_is_listed_with_both_options() {
        // CAB-070 acceptance: a cable with a harness name appears in the parts list with
        // the cable and the harness component options; not without either.
        let (mut s, page) = project();
        let c = Completion::default();
        let (w, ch) = crate::cable::new_line(
            &s.doc,
            page,
            seized_geom::Point::new(0.0, 0.0),
            seized_geom::Point::new(40.0, 0.0),
            false,
            &c,
        )
        .unwrap();
        s.commit("w", ch).unwrap();
        s.commit(
            "harness",
            vec![
                Change::set(w, Block::Device.key(), Value::Text("W1".into())),
                Change::set(w, Kind::Harness.name_key(), Value::Text("H1".into())),
            ],
        )
        .unwrap();
        let ch = crate::part_reference::set_rows(
            &s.doc,
            w,
            &[crate::part_reference::Row::new("CABLE.1", "")],
        )
        .unwrap();
        s.commit("part", ch).unwrap();
        // The harness definition with an assembly part and a further part.
        let (def, ch) = new_definition(&s.doc, Kind::Harness, "H1", "WH1", &c).unwrap();
        s.commit("def", ch).unwrap();
        let ch = crate::part_reference::set_rows(
            &s.doc,
            def,
            &[
                crate::part_reference::Row::new("ASSY.1", ""),
                crate::part_reference::Row::new("TIE.1", ""),
            ],
        )
        .unwrap();
        s.commit("def parts", ch).unwrap();
        let listed = |inc: crate::bom::Include| -> Vec<String> {
            crate::bom::entries(&s.doc, &c, &inc)
                .into_iter()
                .map(|e| e.number)
                .collect()
        };
        let all = listed(crate::bom::Include::default());
        for n in ["CABLE.1", "ASSY.1", "TIE.1"] {
            assert!(all.contains(&n.to_string()), "{n} in {all:?}");
        }
        let no_components = listed(crate::bom::Include {
            harness_components: false,
            ..Default::default()
        });
        assert!(!no_components.contains(&"CABLE.1".to_string()));
        assert!(!no_components.contains(&"TIE.1".to_string()));
        assert!(no_components.contains(&"ASSY.1".to_string()));
        let no_cables = listed(crate::bom::Include {
            categories: crate::bom::Category::ALL
                .into_iter()
                .filter(|c| *c != crate::bom::Category::Cable)
                .collect(),
            ..Default::default()
        });
        assert!(!no_cables.contains(&"CABLE.1".to_string()), "AND-combined");
        let no_assembly = listed(crate::bom::Include {
            harness_assembly: false,
            ..Default::default()
        });
        assert!(!no_assembly.contains(&"ASSY.1".to_string()));
    }
}
