//! Exchange rules and the export to the schematic (T10.59; spec HWS-046, HWS-048,
//! HWS-049, HWS-050): the Export to schematic flag (on for what came from the hub, off for
//! what was placed from the library unless set); library parts named with a source full
//! device tag adopted as placed; the export of the selected placed parts and the wires
//! between them to the exchange file, with the wires' lengths in mm in the schematic's
//! connection length and unit so the schematic's synchronisation pulls them back (the round trip); and the
//! save option writing each object's selection into its flag.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::connection_data as cd;
use crate::harness_doc as hd;
use crate::harness_exchange::{File, FileConnection, FileEnd, FileFunction};
use crate::harness_hub::{PATH_SOURCE_KEY, PLACEMENT_SOURCE_KEY};
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// Export to schematic (HWS-046), on placed parts, paths and wire harnesses.
pub const EXPORT_KEY: &str = "harness.export_to_schematic";

/// Object `o`'s export flag: as set, else on for what came from the hub.
pub fn exported(o: &Object) -> bool {
    match o.get(EXPORT_KEY).and_then(Value::as_bool) {
        Some(on) => on,
        None => !o.text(PLACEMENT_SOURCE_KEY).is_empty() || !o.text(PATH_SOURCE_KEY).is_empty(),
    }
}

/// The source key a placed part answers to: its hub key, else its name.
pub fn device_tag(o: &Object) -> &str {
    match o.text(PLACEMENT_SOURCE_KEY) {
        "" => o.text(hd::NAME_KEY),
        k => k,
    }
}

/// Adoption (HWS-046): placed parts without a hub key named with a full device tag of
/// `file` take it as their key (the hub shows them placed) and export.
pub fn adopt(doc: &Document, document: ObjectId, file: &File) -> Vec<Change> {
    let mut out = Vec::new();
    for o in doc
        .children(document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS && o.text(PLACEMENT_SOURCE_KEY).is_empty())
    {
        if file.functions.iter().any(|f| f.dt == o.text(hd::NAME_KEY)) {
            out.push(Change::set(
                o.id,
                PLACEMENT_SOURCE_KEY,
                Value::Text(o.text(hd::NAME_KEY).into()),
            ));
            out.push(Change::set(o.id, EXPORT_KEY, Value::Bool(true)));
        }
    }
    out
}

/// What the export offers (HWS-049): the placed parts and wires of `document`, prototypes
/// only when asked.
pub fn candidates(doc: &Document, document: ObjectId, prototypes: bool) -> Vec<ObjectId> {
    doc.children(document)
        .filter(|o| {
            o.class == hd::PLACEMENT_CLASS
                || (o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "wire")
        })
        .filter(|o| {
            prototypes || {
                let (n, v) = if o.class == hd::PLACEMENT_CLASS {
                    (o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
                } else {
                    (o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY))
                };
                !crate::part_reference::stored(doc, n, v)
                    .is_some_and(crate::harness_prototypes::is_prototype)
            }
        })
        .map(|o| o.id)
        .collect()
}

fn end(doc: &Document, e: End, selected: &[ObjectId]) -> Option<FileEnd> {
    let End::Pin { placement, pin } = e else {
        return None;
    };
    if !selected.contains(&placement) {
        return None;
    }
    Some(FileEnd {
        dt: device_tag(doc.get(placement)?).to_string(),
        point: doc
            .get(pin)?
            .text(crate::harness_pins::DESIGNATION_KEY)
            .to_string(),
    })
}

/// Export to schematic (HWS-049): the `selected` placed parts as functions (full device
/// tag, part, harness) and the selected wires between two of them as connections, each
/// with its length in mm as the schematic's connection length (HWS-046, HWS-050). With
/// `save`, every candidate's export flag becomes its selection.
pub fn export(
    doc: &Document,
    document: ObjectId,
    source: &str,
    selected: &[ObjectId],
    prototypes: bool,
    save: bool,
) -> (File, Vec<Change>) {
    let harness = |o: &Object| {
        crate::harness_groups::harness_of(doc, o)
            .and_then(|h| doc.get(h))
            .map_or(String::new(), |h| h.text(hd::NAME_KEY).to_string())
    };
    let mut functions = Vec::new();
    let mut connections = Vec::new();
    for o in selected.iter().filter_map(|i| doc.get(*i)) {
        if o.class == hd::PLACEMENT_CLASS {
            let points = crate::harness_navigator::electrical_pins(doc, o)
                .iter()
                .map(|p| p.text(crate::harness_pins::DESIGNATION_KEY).to_string())
                .collect();
            functions.push(FileFunction {
                dt: device_tag(o).to_string(),
                wire_harness_name: harness(o),
                part: o.text(hd::PART_KEY).to_string(),
                variant: o.text(hd::VARIANT_KEY).to_string(),
                points,
                ..FileFunction::default()
            });
        } else if let (Some(a), Some(b)) = (
            end(doc, hpa::end(o, EndSide::A), selected),
            end(doc, hpa::end(o, EndSide::B), selected),
        ) {
            // The schematic keeps a length as a number and its unit as a choice (CON-031),
            // and its synchronisation parses each property by its type: "600 mm" in the
            // length would not parse.
            let length = crate::harness_routing::length(doc, o);
            let properties = BTreeMap::from([
                (
                    cd::LENGTH_KEY.to_string(),
                    ((length * 10.0).round() / 10.0).to_string(),
                ),
                (
                    cd::LENGTH_UNIT_KEY.to_string(),
                    (cd::LengthUnit::Mm as i64).to_string(),
                ),
            ]);
            connections.push(FileConnection {
                source: a,
                target: b,
                wire_harness_name: harness(o),
                properties,
                ..FileConnection::default()
            });
        }
    }
    let mut out = Vec::new();
    if save {
        for c in candidates(doc, document, prototypes) {
            out.push(Change::set(
                c,
                EXPORT_KEY,
                Value::Bool(selected.contains(&c)),
            ));
        }
    }
    (
        File {
            source: source.to_string(),
            functions,
            connections,
        },
        out,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::{self as hl, ItemType};
    use crate::harness_paths::{Draft, PathKind};

    fn project() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        for (n, t) in [("C", ItemType::Connector), ("TAG", ItemType::Label)] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
            let pid = p.id;
            doc.insert(p);
            if t == ItemType::Connector {
                let mut pin = Object::new(crate::harness_pins::PIN_CLASS);
                pin.parent = Some(pid);
                pin.props.insert_raw(
                    crate::harness_pins::DESIGNATION_KEY,
                    0,
                    Value::Text("1".into()),
                );
                doc.insert(pin);
            }
        }
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn placed(doc: &mut Document, document: ObjectId, name: &str, x: f64) -> ObjectId {
        let (id, c) =
            hd::new_placement(document, "C", "", ItemType::Connector, name, [x, 0.0, 0.0]);
        apply_raw(doc, vec![c]);
        id
    }

    #[test]
    fn a_library_part_named_with_a_source_device_tag_is_placed_and_adopted() {
        let (mut doc, document) = project();
        let x = placed(&mut doc, document, "=A-X1", 0.0);
        assert!(!exported(doc.get(x).unwrap()));
        let file = File {
            functions: vec![FileFunction {
                dt: "=A-X1".into(),
                ..FileFunction::default()
            }],
            ..File::default()
        };
        let f = crate::harness_hub::Filter {
            all: true,
            unassigned: true,
            ..Default::default()
        };
        let items = crate::harness_hub::items(&file, &f, &doc, document);
        assert_eq!(items[0].state, crate::harness_hub::State::Placed);
        assert_eq!(items[0].object, Some(x));
        let cs = adopt(&doc, document, &file);
        apply_raw(&mut doc, cs);
        assert_eq!(doc.get(x).unwrap().text(PLACEMENT_SOURCE_KEY), "=A-X1");
        assert!(exported(doc.get(x).unwrap()));
    }

    #[test]
    fn a_moved_graphical_accessory_leaves_its_parent_and_deleting_the_parent_takes_both_kinds() {
        let (mut doc, document) = project();
        let x = placed(&mut doc, document, "X1", 0.0);
        let tag = crate::part_reference::stored(&doc, "TAG", "")
            .unwrap()
            .clone();
        let (g, cs) =
            crate::harness_accessories::attach_graphical(&doc, document, x, &tag).unwrap();
        apply_raw(&mut doc, cs);
        let (n, c) = crate::harness_accessories::attach(&doc, document, x, "TAG", "", "1").unwrap();
        apply_raw(&mut doc, vec![c]);
        // The parent moves it along.
        let cs =
            crate::harness_manipulate::move_objects(&doc, document, &[x], [10.0, 0.0, 0.0], false)
                .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hd::position(doc.get(g).unwrap()), [10.0, 0.0, 0.0]);
        // It moves alone.
        let cs =
            crate::harness_manipulate::move_objects(&doc, document, &[g], [0.0, 5.0, 0.0], false)
                .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hd::position(doc.get(x).unwrap()), [10.0, 0.0, 0.0]);
        let cs = crate::harness_delete::delete(&doc, document, &[x]);
        apply_raw(&mut doc, cs);
        assert!(doc.get(g).is_none() && doc.get(n).is_none());
    }

    #[test]
    fn export_writes_the_selection_with_wire_lengths_and_saves_the_flags() {
        let (mut doc, document) = project();
        let a = placed(&mut doc, document, "=A-X1", 0.0);
        let b = placed(&mut doc, document, "=A-X2", 300.0);
        let c = placed(&mut doc, document, "=A-X3", 600.0);
        let pin = crate::harness_pins::pins(
            &doc,
            crate::part_reference::stored(&doc, "C", "").unwrap().id,
        )[0]
        .id;
        let mut d = Draft::new(PathKind::Wire, Default::default());
        d.start = Some(End::Pin { placement: a, pin });
        let (w, cs) =
            hpa::finish(&doc, document, &d, End::Pin { placement: c, pin }, None).unwrap();
        apply_raw(&mut doc, cs);
        let (file, cs) = export(&doc, document, "Car", &[a, c, w], false, true);
        apply_raw(&mut doc, cs);
        let dts: Vec<&str> = file.functions.iter().map(|f| f.dt.as_str()).collect();
        assert_eq!(dts, ["=A-X1", "=A-X3"]);
        assert_eq!(file.connections.len(), 1);
        let k = &file.connections[0];
        assert_eq!(
            (k.source.dt.as_str(), k.source.point.as_str()),
            ("=A-X1", "1")
        );
        assert_eq!(
            (
                k.properties[cd::LENGTH_KEY].as_str(),
                k.properties[cd::LENGTH_UNIT_KEY].as_str()
            ),
            ("600", "1")
        );
        // Saved: A on, B off.
        assert!(exported(doc.get(a).unwrap()));
        assert!(!exported(doc.get(b).unwrap()));
        // The file reads back as the hub reads it.
        assert_eq!(File::read(&file.write()).unwrap(), file);
    }
}
