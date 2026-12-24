//! Accessories in harness 3D documents (T10.46; spec HWS-017, HWS-019): the Accessories
//! dialog's choices when a part is placed (its library accessories, mandatory ones ticked);
//! non-graphical accessories, report-only objects on a host (a part, a pin, a path), and
//! graphical ones, placed parts belonging to a host; both of the host's wire harness and
//! counted in bills of materials and in their type's report.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_navigator as hn;
use crate::harness_part_extras as px;
use crate::object::{Document, Object, ObjectId};
use crate::parts::Part;
use crate::value::Value;

/// A non-graphical accessory, under the document.
pub const CLASS: &str = "harness_accessory";
/// The object it serves (on accessories and graphical accessories' placements).
pub const HOST_KEY: &str = "harness_accessory.host";
pub const PART_KEY: &str = "harness_accessory.part";
pub const VARIANT_KEY: &str = "harness_accessory.variant";
/// A count ("2") or a length ("150 mm").
pub const AMOUNT_KEY: &str = "harness_accessory.amount";

/// An accessory the Accessories dialog offers (HWS-017).
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub number: String,
    pub variant: String,
    pub amount: String,
    pub mandatory: bool,
    pub graphical: bool,
}

/// The accessories placing library part `part` offers (HWS-017): its own and its accessory
/// lists' members, mandatory ones to be ticked.
pub fn choices(library: &Document, part: ObjectId) -> Vec<Choice> {
    px::placed_accessories(library, part)
        .into_iter()
        .map(|l| Choice {
            number: l.text(px::LINK_NUMBER_KEY).to_string(),
            variant: l.text(px::LINK_VARIANT_KEY).to_string(),
            amount: l.text(px::LINK_AMOUNT_KEY).to_string(),
            mandatory: l.get(px::LINK_MANDATORY_KEY).and_then(Value::as_bool) == Some(true),
            graphical: l.get(px::LINK_GRAPHICAL_KEY).and_then(Value::as_bool) == Some(true),
        })
        .collect()
}

/// The wire harness object `host` belongs to: its own, a pin's part's, a placement's.
fn harness_of(doc: &Document, host: &Object) -> Option<Value> {
    host.get(hg::MEMBER_KEY).cloned().or_else(|| {
        host.parent
            .and_then(|p| doc.get(p))
            .and_then(|p| p.get(hg::MEMBER_KEY).cloned())
    })
}

/// Item types never an accessory (HWS-019).
fn never(t: Option<ItemType>) -> bool {
    matches!(t, Some(ItemType::DrawingHeader | ItemType::DrawingBorder))
}

/// Attach a non-graphical accessory (HWS-017, HWS-019): part `number`/`variant` (stored in
/// the project) on `host`, of its wire harness.
pub fn attach(
    doc: &Document,
    document: ObjectId,
    host: ObjectId,
    number: &str,
    variant: &str,
    amount: &str,
) -> Result<(ObjectId, Change), String> {
    let h = doc.get(host).ok_or("Choose what the accessory serves")?;
    let part = crate::part_reference::stored(doc, number, variant)
        .ok_or_else(|| format!("{number} is not in the project"))?;
    if never(hl::item_type(part)) {
        return Err(format!("{number} cannot be an accessory"));
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(document);
    for (k, v) in [
        (HOST_KEY, host.0.to_string()),
        (PART_KEY, number.to_string()),
        (VARIANT_KEY, variant.to_string()),
        (AMOUNT_KEY, amount.trim().to_string()),
    ] {
        o.props.insert_raw(k, 0, Value::Text(v));
    }
    if let Some(m) = harness_of(doc, h) {
        o.props.insert_raw(hg::MEMBER_KEY, 0, m);
    }
    Ok((o.id, Change::Insert(o)))
}

/// Attach a graphical accessory (HWS-019): part `part` (the project's copy, with 3D
/// graphics) placed at placement `host`, belonging to it and its wire harness.
pub fn attach_graphical(
    doc: &Document,
    document: ObjectId,
    host: ObjectId,
    part: &Object,
) -> Result<(ObjectId, Vec<Change>), String> {
    let h = doc
        .get(host)
        .filter(|o| o.class == hd::PLACEMENT_CLASS)
        .ok_or("A graphical accessory goes on a placed part")?;
    let t = hl::item_type(part).ok_or("The part has no harness type")?;
    if never(Some(t)) {
        return Err(format!("{} cannot be an accessory", Part(part).number()));
    }
    let (name, counter) = hn::next_designation(doc, document, t);
    let (id, c) = hd::new_placement(
        document,
        Part(part).number(),
        Part(part).variant(),
        t,
        &name,
        hd::position(h),
    );
    let mut out = vec![
        c,
        Change::set(id, HOST_KEY, Value::Text(host.0.to_string())),
    ];
    out.extend(counter);
    if let Some(m) = harness_of(doc, h) {
        out.push(Change::set(id, hg::MEMBER_KEY, m));
    }
    Ok((id, out))
}

/// The accessories (non-graphical and graphical) of `host`.
pub fn of_host(doc: &Document, document: ObjectId, host: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| ObjectId::parse(o.text(HOST_KEY)) == Some(host))
        .collect()
}

/// The objects of type `t` in `document` (HWS-019: the category reports): placed parts and
/// non-graphical accessories whose part is of that type.
pub fn of_type(doc: &Document, document: ObjectId, t: ItemType) -> Vec<ObjectId> {
    doc.children(document)
        .filter(|o| {
            let (n, v) = match o.class.as_str() {
                c if c == hd::PLACEMENT_CLASS => (o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY)),
                c if c == CLASS => (o.text(PART_KEY), o.text(VARIANT_KEY)),
                _ => return false,
            };
            crate::part_reference::stored(doc, n, v)
                .and_then(hl::item_type)
                .or_else(|| {
                    (o.class == hd::PLACEMENT_CLASS)
                        .then(|| hd::item_type(o))
                        .flatten()
                })
                == Some(t)
        })
        .map(|o| o.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Session, apply_raw};
    use crate::harness_part as hp;
    use crate::parts;

    #[test]
    fn of_two_manuals_only_the_mandatory_one_is_ticked() {
        let (mut s, _) = crate::harness_part::test_library::library_named(&[
            ("Connectors", ItemType::Connector),
            ("Manuals", ItemType::Part),
        ]);
        let item = |s: &mut Session, n: &str, t: ItemType, c: &str| {
            let root = s.doc.of_class(parts::DATABASE_CLASS).next().unwrap().id;
            let data = hp::NewItem {
                number: n.into(),
                category: c.into(),
                ..Default::default()
            };
            let (id, ch) = hp::new_item(&s.doc, root, t, &data).unwrap();
            s.commit("new", vec![ch]).unwrap();
            id
        };
        let x = item(&mut s, "X-1", ItemType::Connector, "Connectors");
        item(&mut s, "M-1", ItemType::Part, "Manuals");
        item(&mut s, "M-2", ItemType::Part, "Manuals");
        let (_, c) = px::add_accessory(&s.doc, x, "M-1", "", "1").unwrap();
        s.commit("acc", vec![c]).unwrap();
        let (m2, c) = px::add_accessory(&s.doc, x, "M-2", "", "1").unwrap();
        s.commit("acc", vec![c]).unwrap();
        s.commit(
            "optional",
            vec![Change::set(m2, px::LINK_MANDATORY_KEY, Value::Bool(false))],
        )
        .unwrap();
        // HWS-017 AC.
        let ticked: Vec<(String, bool)> = choices(&s.doc, x)
            .into_iter()
            .map(|c| (c.number, c.mandatory))
            .collect();
        assert_eq!(
            ticked,
            vec![("M-1".to_string(), true), ("M-2".to_string(), false)]
        );
    }

    #[test]
    fn a_non_graphical_special_component_on_a_pin_is_in_its_report() {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut ids = Vec::new();
        for (n, t) in [
            ("C", ItemType::Connector),
            ("SP", ItemType::Splice),
            ("HDR", ItemType::DrawingHeader),
        ] {
            let mut p = Object::new(parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
            ids.push(p.id);
            doc.insert(p);
        }
        let mut pin = Object::new(crate::harness_pins::PIN_CLASS);
        pin.parent = Some(ids[0]);
        let pin_id = pin.id;
        doc.insert(pin);
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let (x1, c) = hd::new_placement(document, "C", "", ItemType::Connector, "X1", [0.0; 3]);
        apply_raw(
            &mut doc,
            vec![c, Change::set(x1, hg::MEMBER_KEY, Value::Text("WH".into()))],
        );
        // HWS-019 AC: a splice on a pin is in the special components' (splices') report.
        let (a, c) = attach(&doc, document, pin_id, "SP", "", "1").unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(of_type(&doc, document, ItemType::Splice), vec![a]);
        assert_eq!(of_host(&doc, document, pin_id).len(), 1);
        assert!(attach(&doc, document, pin_id, "HDR", "", "").is_err());
        // On the placement it takes the harness; it counts in the bill of materials.
        let (b, c) = attach(&doc, document, x1, "SP", "", "1").unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(doc.get(b).unwrap().text(hg::MEMBER_KEY), "WH");
        let bom = crate::harness_path_parts::bill_of_materials(&doc, document);
        assert!(bom.iter().any(|l| l.number == "SP" && l.quantity == 2.0));
        // A graphical one is placed with its host.
        let sp = crate::part_reference::stored(&doc, "SP", "").unwrap();
        let (g, cs) = attach_graphical(&doc, document, x1, sp).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(of_host(&doc, document, x1).len(), 2);
        assert_eq!(doc.get(g).unwrap().text(hg::MEMBER_KEY), "WH");
    }
}
