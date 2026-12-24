//! The import of wires into harness 3D documents (T10.57; spec HPRJ-046): stand-alone wires
//! and the wires of cables, connected by the names of parts and pins.

use crate::command::Change;
use crate::harness_attached::{self as hat, Kind};
use crate::harness_cable_place as hcp;
use crate::harness_doc as hd;
use crate::harness_doc_import::{Log, Named, Run, Settings, With, cell, length};
use crate::harness_paths::{self as hpa, Draft, End, EndSide, PathKind};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The fields of the column mapping.
pub const FIELDS: [&str; 20] = [
    "ID",
    "Part number",
    "From",
    "Pin from",
    "To",
    "Pin to",
    "Stripping length from",
    "Stripping length to",
    "Cable name",
    "Cable wire ID",
    "Option",
    "Wire harness ID",
    "Electrical class",
    "Separation code",
    "Wire terminal from",
    "Wire terminal to",
    "Assembly from",
    "Assembly to",
    "Cavity seal from",
    "Cavity seal to",
];

/// The ends with the word their columns have.
const SIDES: [(EndSide, &str); 2] = [(EndSide::A, "from"), (EndSide::B, "to")];

/// Whether `o` is a wire of no cable.
fn stand_alone(o: &Object) -> bool {
    o.class == hd::PATH_CLASS
        && o.text(hd::PATH_KIND_KEY) == "wire"
        && o.text(hcp::CABLE_KEY).is_empty()
}

/// The active wires of the document's cables that are no ribbon cables.
fn cable_wires(doc: &Document, document: ObjectId) -> Vec<ObjectId> {
    doc.children(document)
        .filter(|o| hcp::cable_of(o) == Some(o.id) && !crate::harness_ribbon::is_ribbon(doc, o))
        .flat_map(|c| hcp::content(doc, document, c.id))
        .filter(|w| hcp::deactivate(doc, w).is_ok())
        .map(|w| w.id)
        .collect()
}

/// A row's end as the file says it.
struct Aim<'r> {
    owner: &'r str,
    pin: &'r str,
    assembly: &'r str,
}

impl Run<'_> {
    /// The pin `aim` names: of any placed part of the owner's name, by its full name or its
    /// designation; also of a connectable object of that name in a placed assembly. Without
    /// a pin name, the part's grouped pin or its only pin.
    fn pin(&self, aim: &Aim) -> Option<End> {
        let parts = self.work.children(self.document);
        for o in parts.filter(|o| o.class == hd::PLACEMENT_CLASS) {
            let Some(t) = hd::item_type(o) else { continue };
            let name = o.text(hd::NAME_KEY);
            if !aim.assembly.is_empty() && !self.same(name, aim.assembly) {
                continue;
            }
            let own = self.same(name, aim.owner);
            let pins: Vec<&Object> = crate::harness_navigator::electrical_pins(&self.work, o)
                .into_iter()
                .filter(|p| own || self.same(p.text(pn::ITEM_KEY), aim.owner))
                .collect();
            let end = |pin: ObjectId| {
                Some(End::Pin {
                    placement: o.id,
                    pin,
                })
            };
            if aim.pin.is_empty() {
                let part = crate::part_reference::stored(
                    &self.work,
                    o.text(hd::PART_KEY),
                    o.text(hd::VARIANT_KEY),
                );
                let group = part.and_then(|p| pn::container(&self.work, p.id));
                match (group.filter(|_| own), &pins[..]) {
                    (Some(g), _) => return end(g.id),
                    (None, [p]) => return end(p.id),
                    _ => continue,
                }
            }
            let named = |p: &&&Object| {
                let by = Default::default();
                let full = crate::harness_navigator::placed_pin_name_by(t, o, p, &by);
                let within = pn::name_in_item(t, p, &by);
                [&full, &within, p.text(pn::DESIGNATION_KEY)]
                    .iter()
                    .any(|n| self.same(n, aim.pin))
            };
            if let Some(p) = pins.iter().find(named) {
                return end(p.id);
            }
        }
        None
    }

    /// End `side` of `wire` onto `to`, what is attached there following.
    fn connect(&mut self, wire: ObjectId, side: EndSide, to: End) {
        let Some(from) = self.work.get(wire).map(|w| hpa::end(w, side)) else {
            return;
        };
        if from == to {
            return;
        }
        // Reconnect refuses the pin the other end is still on: that end moves next.
        let cs = crate::harness_connections::reconnect(&self.work, wire, from, to)
            .unwrap_or_else(|_| hpa::end_changes(wire, side, to));
        self.apply(cs);
    }

    /// Wire terminal or cavity seal `number` at end `side` of `wire`, in place of one there.
    fn attached(
        &mut self,
        kind: Kind,
        wire: ObjectId,
        side: EndSide,
        number: &str,
    ) -> Result<(), String> {
        if number.is_empty() {
            return Ok(());
        }
        let Some(part) = self.part(number)? else {
            self.log.push(format!(
                "{}: {} {number} not found",
                self.name(wire),
                kind.item_type().label().to_lowercase()
            ));
            return Ok(());
        };
        let number = crate::parts::Part(&part).number();
        let on = self.work.get(wire).map(|w| hpa::end(w, side));
        let there = |a: &&Object| match (kind, on) {
            _ if Kind::of(a) != Some(kind) => false,
            (Kind::Terminal, _) => {
                a.text(hat::WIRE_KEY) == wire.0.to_string()
                    && a.text(hat::SIDE_KEY) == hat::side_text(side)
            }
            (_, Some(End::Pin { placement, pin })) => {
                a.text(hat::PLACEMENT_KEY) == placement.0.to_string()
                    && a.text(hat::PIN_KEY) == pin.0.to_string()
            }
            _ => false,
        };
        let old = hat::all(&self.work, self.document)
            .into_iter()
            .find(there)
            .map(|a| (a.id, a.text(hat::PART_KEY) == number));
        match old {
            Some((_, true)) => return Ok(()),
            Some((id, false)) => self.delete(&[id]),
            None => {}
        }
        let made = match (kind, on) {
            (Kind::Terminal, _) => {
                hat::place_terminal_on_end(&self.work, self.document, wire, side, number, "")
            }
            (_, Some(End::Pin { placement, pin })) => hat::place_on_pin(
                &self.work,
                self.document,
                kind,
                placement,
                Some(pin),
                number,
                "",
            ),
            _ => return Ok(()),
        };
        match made {
            Ok((_, c)) => self.apply(vec![c]),
            Err(e) => self.log.push(format!("{}: {e}", self.name(wire))),
        }
        Ok(())
    }

    /// Wires `gone` of cables off their pins, and drawn no more.
    fn deactivate(&mut self, gone: &[ObjectId]) {
        for w in gone {
            let cs = self.work.get(*w).map(|w| hcp::deactivate(&self.work, w));
            self.apply(cs.and_then(Result::ok).unwrap_or_default());
        }
    }

    /// The wire of cable `cable` a row means: that of ID `wire`, else the next inactive one.
    /// With Use rapid prototype parts a prototype cable takes a new wire instead.
    fn cable_wire(&mut self, cable: ObjectId, wire: &str) -> Result<Option<ObjectId>, String> {
        let find = |run: &Self, latent: bool| {
            hcp::content(&run.work, run.document, cable)
                .into_iter()
                .filter(|w| w.text(hd::PATH_KIND_KEY) == "wire")
                .filter(|w| hcp::shield(&run.work, w).is_none())
                .find(|w| {
                    if latent {
                        hcp::latent(w)
                    } else {
                        run.same(w.text(hd::NAME_KEY), wire)
                    }
                })
                .map(|w| w.id)
        };
        if !wire.is_empty()
            && let Some(w) = find(self, false)
        {
            return Ok(Some(w));
        }
        let prototype = self.work.get(cable).is_some_and(|c| {
            crate::part_reference::stored(&self.work, c.text(hpa::PART_KEY), "")
                .is_some_and(crate::harness_prototypes::is_prototype)
        });
        if !(self.s.rapid_prototypes && prototype) {
            return Ok(wire.is_empty().then(|| find(self, true)).flatten());
        }
        let before: Vec<ObjectId> = hcp::content(&self.work, self.document, cable)
            .iter()
            .map(|w| w.id)
            .collect();
        let cs = crate::harness_prototypes::add_wires(&self.work, self.document, cable, None, 1)?;
        self.apply(cs);
        let made = hcp::content(&self.work, self.document, cable)
            .into_iter()
            .map(|w| w.id)
            .find(|w| !before.contains(w));
        if let Some(w) = made.filter(|_| !wire.is_empty()) {
            self.apply(vec![Change::set(w, hd::NAME_KEY, Value::Text(wire.into()))]);
        }
        Ok(made)
    }
}

/// Import wires (HPRJ-046): rows of [`FIELDS`]. A stand-alone wire (no cable name) of the part
/// number connects the two pins; a cable's wire (by its wire ID, or the next inactive one)
/// is activated and connected. Harness IDs are made when missing. Delete all before import
/// and Delete objects not in list take stand-alone wires away and wires of cables off their
/// pins, those of ribbon cables excepted.
pub fn import_wires(
    doc: &Document,
    document: ObjectId,
    text: &str,
    s: &Settings,
    with: &With,
) -> Result<(Vec<Change>, Log), String> {
    let mut run = Run::new(doc, document, s, with);
    if s.delete_all_before {
        let of_cables = cable_wires(&run.work, document);
        let own = run.work.children(document).filter(|o| stand_alone(o));
        let own: Vec<ObjectId> = own.map(|o| o.id).collect();
        let count = own.len() + of_cables.len();
        run.delete(&own);
        run.deactivate(&of_cables);
        run.log.push(format!("{count} wires deleted"));
    }
    let rows = s.table.rows(text);
    let numbers = rows.iter().map(|r| cell(r, &s.mapping, "Part number"));
    run.newest(numbers.map(String::from))?;
    // The wires the file names: those there are, and the names of those it could not make.
    let mut listed: Vec<ObjectId> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    // The part of wires without a part number.
    let mut unnamed: Option<Object> = None;
    for row in &rows {
        let at = |field: &str| cell(row, &s.mapping, field);
        let of = |field: &str, side: &str| cell(row, &s.mapping, &format!("{field} {side}"));
        let (name, cable_name, number) = (at("ID"), at("Cable name"), at("Part number"));
        if name.is_empty() && cable_name.is_empty() {
            continue;
        }
        let aim = |owner: &'static str, side: &str| Aim {
            owner: at(owner),
            pin: of("Pin", side),
            assembly: of("Assembly", side),
        };
        let ends = [("From", "from"), ("To", "to")].map(|(owner, side)| aim(owner, side));
        let found = [run.pin(&ends[0]), run.pin(&ends[1])];
        let (a, b) = match found {
            [Some(a), Some(b)] => (a, b),
            _ => {
                for (aim, end) in ends.iter().zip(found) {
                    if end.is_none() {
                        let (pin, owner) = (aim.pin, aim.owner);
                        run.log
                            .push(format!("{name}: there is no pin {pin} of {owner}"));
                    }
                    // HWS-039: what the row names and the document lacks is a task.
                    let owner = if aim.assembly.is_empty() {
                        aim.owner
                    } else {
                        aim.assembly
                    };
                    let placed = run.work.children(document).any(|o| {
                        o.class == hd::PLACEMENT_CLASS && run.same(o.text(hd::NAME_KEY), owner)
                    });
                    if end.is_none() && !owner.is_empty() && !placed {
                        run.missing.push(Named::lacking(owner, "", false));
                    }
                }
                if cable_name.is_empty() {
                    names.push(name.into());
                    run.missing.push(Named::lacking(name, number, true));
                }
                continue;
            }
        };
        // The wire: a cable's, or a stand-alone one, new or existing.
        let wire: ObjectId;
        let mut prototype = false;
        if !cable_name.is_empty() {
            let cable = run
                .work
                .children(document)
                .find(|o| {
                    hcp::cable_of(o) == Some(o.id) && run.same(o.text(hd::NAME_KEY), cable_name)
                })
                .map(|o| o.id);
            let Some(cable) = cable else {
                run.log
                    .push(format!("{name}: there is no cable {cable_name}"));
                run.missing.push(Named::lacking(cable_name, "", true));
                continue;
            };
            let Some(w) = run.cable_wire(cable, at("Cable wire ID"))? else {
                run.log
                    .push(format!("{name}: {cable_name} has no free wire"));
                continue;
            };
            wire = w;
            listed.push(w);
            if !run.work.get(w).is_some_and(hcp::latent) && s.update_existing && !s.update_changed {
                run.log.push(format!("{name}: exists"));
                continue;
            }
            run.apply(vec![Change::set(w, hcp::LATENT_KEY, Value::Bool(false))]);
            run.connect(w, EndSide::A, a);
            run.connect(w, EndSide::B, b);
            run.log.push(format!("{name}: {cable_name} wire connected"));
        } else {
            names.push(name.into());
            let existing = run
                .work
                .children(document)
                .find(|o| {
                    stand_alone(o)
                        && run.same(o.text(hd::NAME_KEY), name)
                        && (run.same(o.text(hpa::PART_KEY), number) || number.is_empty())
                })
                .map(|o| o.id);
            match existing {
                Some(id) if s.update_existing && s.update_changed => {
                    run.connect(id, EndSide::A, a);
                    run.connect(id, EndSide::B, b);
                    wire = id;
                    run.log.push(format!("{name}: updated"));
                }
                Some(_) if s.update_existing => {
                    run.log.push(format!("{name}: exists"));
                    continue;
                }
                _ => {
                    let mut part = run.part_or_prototype(number, &with.wire)?;
                    if number.is_empty() && s.rapid_prototypes {
                        if unnamed.is_none() {
                            let (n, cs) = crate::harness_prototypes::make(&run.work, &with.wire)?;
                            run.apply(cs);
                            unnamed = run.part(&n)?;
                        }
                        part = unnamed.clone();
                    }
                    let Some(part) = part else {
                        run.log
                            .push(format!("{name}: part {number} not found, a task is added"));
                        run.missing.push(Named::lacking(name, number, true));
                        continue;
                    };
                    let number = crate::parts::Part(&part).number();
                    let mut d = Draft::new(PathKind::Wire, Default::default());
                    d.start = Some(a);
                    let (id, made) = hpa::finish(&run.work, document, &d, b, Some((number, "")))?;
                    run.apply(made);
                    run.apply(vec![Change::set(
                        id,
                        hd::NAME_KEY,
                        Value::Text(name.into()),
                    )]);
                    wire = id;
                    run.log.push(format!("{name}: imported"));
                    run.accessories(id, number)?;
                }
            }
            prototype = run
                .work
                .get(wire)
                .and_then(|w| crate::part_reference::stored(&run.work, w.text(hpa::PART_KEY), ""))
                .is_some_and(crate::harness_prototypes::is_prototype);
            listed.push(wire);
            // Classes and the separation code belong to stand-alone wires.
            let classes: Vec<String> = at("Electrical class")
                .split(';')
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
            if !classes.is_empty() {
                run.apply(vec![crate::harness_route_class::set_classes(
                    wire, &classes,
                )]);
            }
            let code = at("Separation code");
            if !code.is_empty() {
                run.apply(vec![Change::set(
                    wire,
                    crate::harness_route_class::SEPARATION_KEY,
                    Value::Text(code.into()),
                )]);
            }
        }
        for (side, word) in SIDES {
            let field = format!("Stripping length {word}");
            if !at(&field).is_empty() {
                let v = length(row, &s.mapping, &field, with.unit)?;
                run.apply(vec![
                    Change::set(
                        wire,
                        hpa::EndField::StrippingLength.key(side),
                        Value::Dec(v),
                    ),
                    Change::set(
                        wire,
                        hpa::USER_DEFINED_KEYS[side.index()],
                        Value::Bool(true),
                    ),
                ]);
            }
        }
        let harness = at("Wire harness ID");
        if !harness.is_empty() {
            let (h, made) = crate::harness_groups::ensure(&run.work, document, harness);
            run.apply(made);
            run.apply(vec![Change::set(
                wire,
                crate::harness_groups::MEMBER_KEY,
                Value::Text(h.0.to_string()),
            )]);
        }
        if !prototype {
            for (side, word) in SIDES {
                run.attached(Kind::Terminal, wire, side, of("Wire terminal", word))?;
                run.attached(Kind::Seal, wire, side, of("Cavity seal", word))?;
            }
        }
        run.options(wire, at("Option"))?;
    }
    if s.update_existing && s.delete_not_in_list {
        let of_cables = cable_wires(&run.work, document);
        let of_cables: Vec<ObjectId> = of_cables
            .into_iter()
            .filter(|w| !listed.contains(w))
            .collect();
        let gone: Vec<ObjectId> = run
            .work
            .children(document)
            .filter(|o| stand_alone(o) && !listed.contains(&o.id))
            .filter(|o| !names.iter().any(|n| run.same(n, o.text(hd::NAME_KEY))))
            .map(|o| o.id)
            .collect();
        for g in gone.iter().chain(&of_cables) {
            let line = format!("{}: deleted", run.name(*g));
            run.log.push(line);
        }
        run.delete(&gone);
        run.deactivate(&of_cables);
    }
    Ok(run.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_doc_import::tests::{map, project};
    use crate::harness_doc_import::unplaced_names;
    use crate::harness_library::{self as hl, ItemType};

    #[test]
    fn two_stand_alone_and_two_cable_wires_connect_with_their_harness_and_options() {
        let (mut doc, document) = project();
        // Connector part C gets a pin 2; wire part W; cable CAB of two wires a and b; option O1.
        let c = crate::part_reference::stored(&doc, "C", "").unwrap().id;
        let mut pin2 = Object::new(crate::harness_pins::PIN_CLASS);
        pin2.parent = Some(c);
        pin2.props.insert_raw(
            crate::harness_pins::DESIGNATION_KEY,
            0,
            Value::Text("2".into()),
        );
        doc.insert(pin2);
        let store = crate::part_reference::store(&doc).unwrap().id;
        for (n, t) in [("W", ItemType::Wire), ("CAB", ItemType::Cable)] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(store);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
            let pid = p.id;
            doc.insert(p);
            if t == ItemType::Cable {
                for w in ["a", "b"] {
                    let mut node = Object::new(crate::harness_cable::NODE_CLASS);
                    node.parent = Some(pid);
                    node.props.insert_raw(
                        crate::harness_cable::NODE_KIND_KEY,
                        0,
                        Value::Text(crate::harness_cable::Node::Wire.key().into()),
                    );
                    node.props.insert_raw(
                        crate::harness_cable::NODE_NAME_KEY,
                        0,
                        Value::Text(w.into()),
                    );
                    doc.insert(node);
                }
            }
        }
        let (_, c) = crate::harness_options::add_option(&doc, "O1", "").unwrap();
        apply_raw(&mut doc, vec![c]);
        for (n, x) in [("X1", 0.0), ("X2", 300.0)] {
            let (_, c) =
                hd::new_placement(document, "C", "", ItemType::Connector, n, [x, 0.0, 0.0]);
            apply_raw(&mut doc, vec![c]);
        }
        let (cable, cs) = crate::harness_cable_place::place(
            &doc,
            document,
            "CAB",
            "",
            End::Free([0.0; 3]),
            &[],
            End::Free([300.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        apply_raw(
            &mut doc,
            vec![Change::set(cable, hd::NAME_KEY, Value::Text("K1".into()))],
        );
        let fields = [
            "ID",
            "Part number",
            "From",
            "Pin from",
            "To",
            "Pin to",
            "Cable name",
            "Cable wire ID",
            "Option",
            "Wire harness ID",
            "Electrical class",
            "Separation code",
            "Stripping length from",
        ];
        let s = Settings {
            mapping: map(&fields),
            ..Settings::default()
        };
        let text = "ID;Part;From;PinFrom;To;PinTo;Cable;CableWire;Option;Harness;Class;Code;Strip\n\
                    W1;W;X1;1;X2;1;;;O1;H1;LV;S1;7\n\
                    W2;W;X1;2;X2;2;;;;H1;;;\n\
                    ;;X1;1;X2;2;K1;;;H2;;;\n\
                    ;;X1;2;X2;1;K1;b;;H2;;;\n";
        let (cs, log) = import_wires(&doc, document, text, &s, &With::plain()).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(log.len(), 4, "{log:?}");
        let by_name = |n: &str| {
            doc.children(document)
                .find(|o| o.text(hd::NAME_KEY) == n)
                .unwrap()
        };
        let w1 = by_name("W1");
        let x1 = by_name("X1").id;
        assert!(
            matches!(hpa::end(w1, hpa::EndSide::A), End::Pin { placement, .. } if placement == x1)
        );
        assert_eq!(
            crate::harness_options::object_options(w1),
            vec!["O1".to_string()]
        );
        assert_eq!(w1.text(crate::harness_route_class::SEPARATION_KEY), "S1");
        assert_eq!(
            w1.get(hpa::EndField::StrippingLength.key(hpa::EndSide::A))
                .and_then(Value::as_dec),
            Some(7.0)
        );
        // Harness IDs were made.
        let hs: Vec<&str> = crate::harness_groups::harnesses(&doc, document)
            .iter()
            .map(|h| h.text(hd::NAME_KEY))
            .collect();
        assert_eq!(hs, ["H1", "H2"]);
        // Both cable wires are active and connected.
        for w in crate::harness_cable_place::content(&doc, document, cable) {
            assert!(
                !crate::harness_cable_place::latent(w),
                "{}",
                w.text(hd::NAME_KEY)
            );
            assert!(matches!(hpa::end(w, hpa::EndSide::A), End::Pin { .. }));
        }
        // HWS-039: what a file names and the document lacks is noted, each once.
        let absent = "ID;P;F;PF;T;PT;C\nW7;NONE;X1;1;X2;1;\nW8;W;X1;1;X8;1;\n;;X1;1;X2;1;K7\nW8;W;X1;1;X8;1;\n";
        let mut other = doc.clone();
        let (cs, _) = import_wires(&other, document, absent, &s, &With::plain()).unwrap();
        apply_raw(&mut other, cs);
        let noted: Vec<(String, bool)> = unplaced_names(&other, document)
            .into_iter()
            .map(|n| (n.name, n.path))
            .collect();
        let want = [("W7", true), ("X8", false), ("W8", true), ("K7", true)];
        assert_eq!(noted, want.map(|(n, p)| (n.to_string(), p)));
        // An unknown option is refused.
        let bad = "ID;P;F;PF;T;PT;C;CW;O\nW9;W;X1;1;X2;1;;;NOPE\n";
        assert!(import_wires(&doc, document, bad, &s, &With::plain()).is_err());
    }

    /// A library: connector C with pins 1 and 2 and mandatory accessory CAP and optional one
    /// TAG, wire W, wire terminal T, cavity seals S and S2, and assembly A with C in it twice,
    /// as X1 and X2, 100 mm apart.
    fn library() -> Document {
        use crate::harness_part::test_library as tl;
        use crate::harness_part_extras as px;
        use seized_geom::primitives::Placement;
        let (mut s, root) = tl::library(&[
            ItemType::Connector,
            ItemType::Wire,
            ItemType::WireTerminal,
            ItemType::CavitySeal,
            ItemType::Part,
            ItemType::Assembly,
        ]);
        let c = tl::item(&mut s, root, ItemType::Connector, "C");
        for (n, x) in [("1", 0.0), ("2", 5.0)] {
            let (_, pin) = pn::add_pin(&s.doc, c, n, [x, 0.0, 0.0], 1.0).unwrap();
            s.commit("pin", vec![pin]).unwrap();
        }
        tl::item(&mut s, root, ItemType::Wire, "W");
        tl::item(&mut s, root, ItemType::WireTerminal, "T");
        tl::item(&mut s, root, ItemType::CavitySeal, "S");
        tl::item(&mut s, root, ItemType::CavitySeal, "S2");
        for (n, mandatory) in [("CAP", true), ("TAG", false)] {
            tl::item(&mut s, root, ItemType::Part, n);
            let (id, link) = px::add_accessory(&s.doc, c, n, "", "1").unwrap();
            let must = Change::set(id, px::LINK_MANDATORY_KEY, Value::Bool(mandatory));
            s.commit("accessory", vec![link]).unwrap();
            s.commit("accessory", vec![must]).unwrap();
        }
        let a = tl::item(&mut s, root, ItemType::Assembly, "A");
        for (n, x) in [("X1", 0.0), ("X2", 100.0)] {
            let at = Placement {
                t: seized_geom::view3d::v3(x, 0.0, 0.0),
                ..Placement::default()
            };
            let kind = crate::harness_part_logic::InsertKind::Connectable;
            let (id, cs) = crate::harness_part_logic::insert(&s.doc, a, kind, c, &at).unwrap();
            s.commit("insert", cs).unwrap();
            let name = Change::set(id, crate::harness_window3d::NAME_KEY, Value::Text(n.into()));
            s.commit("name", vec![name]).unwrap();
        }
        s.doc
    }

    fn empty() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let id = d.id;
        doc.insert(d);
        (doc, id)
    }

    fn named<'a>(doc: &'a Document, document: ObjectId, name: &str) -> &'a Object {
        doc.children(document)
            .find(|o| o.text(hd::NAME_KEY) == name)
            .unwrap()
    }

    #[test]
    fn library_parts_come_with_accessories_terminals_and_seals_and_the_rest_as_prototypes() {
        let library = library();
        let with = With {
            library: Some(&library),
            unit: crate::units::UnitGroup::Length.unit("cm").unwrap(),
            ..With::plain()
        };
        let (mut doc, document) = empty();
        let s = Settings {
            mapping: map(&["ID", "Part number", "X", "Y", "Z"]),
            mandatory_accessories: true,
            rapid_prototypes: true,
            ..Settings::default()
        };
        // Lengths are in the project's unit unless the cell names one.
        let text = "ID;Part;X;Y;Z\nX1;c;0;0;0\nX2;C;10;0;0\nX3;NEW;200 mm;0;0\n";
        let import = crate::harness_doc_import::import_positions;
        let (cs, log) = import(&doc, document, text, &s, &with).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(log, ["X1: imported", "X2: imported", "X3: imported"]);
        assert_eq!(hd::position(named(&doc, document, "X2")), [100.0, 0.0, 0.0]);
        let x3 = named(&doc, document, "X3");
        assert_eq!(hd::position(x3), [200.0, 0.0, 0.0]);
        let new = crate::part_reference::stored(&doc, "NEW", "").unwrap();
        assert!(crate::harness_prototypes::is_prototype(new));
        let on = |doc: &Document, host: &str| -> Vec<String> {
            let host = named(doc, document, host).id;
            crate::harness_accessories::of_host(doc, document, host)
                .iter()
                .map(|a| a.text(crate::harness_accessories::PART_KEY).to_string())
                .collect()
        };
        assert_eq!(on(&doc, "X1"), ["CAP"], "the mandatory one alone");
        assert!(on(&doc, "X3").is_empty());

        let s = Settings {
            mapping: map(&FIELDS),
            update_existing: true,
            update_changed: true,
            ..s
        };
        let row = |cells: &[(&str, &str)]| {
            let of = |f: &&str| cells.iter().find(|(k, _)| k == f).map_or("", |c| c.1);
            FIELDS.iter().map(of).collect::<Vec<_>>().join(";") + "\n"
        };
        let w1 = [
            ("ID", "W1"),
            ("Part number", "W"),
            ("From", "X1"),
            ("Pin from", "1"),
            ("To", "X2"),
            ("Pin to", "2"),
            ("Wire terminal from", "t"),
            ("Cavity seal to", "S"),
        ];
        // No part number, and no pin name for the prototype with its one pin.
        let w2 = [
            ("ID", "W2"),
            ("From", "X1"),
            ("Pin from", "2"),
            ("To", "X3"),
            ("Wire terminal from", "T"),
        ];
        let text = format!("header\n{}{}", row(&w1), row(&w2));
        let (cs, log) = import_wires(&doc, document, &text, &s, &with).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(log, ["W1: imported", "W2: imported"]);
        let attached = |doc: &Document| -> Vec<(Kind, String)> {
            let all = hat::all(doc, document).into_iter();
            all.map(|a| (Kind::of(a).unwrap(), a.text(hat::PART_KEY).to_string()))
                .collect()
        };
        let want = [(Kind::Terminal, "T"), (Kind::Seal, "S")];
        assert_eq!(attached(&doc), want.map(|(k, n)| (k, n.to_string())));

        // Again with another pin and seal: one wire, one terminal, the new seal.
        let mut changed = w1;
        changed[5].1 = "1";
        changed[7].1 = "S2";
        let text = format!("header\n{}{}", row(&changed), row(&w2));
        let (cs, log) = import_wires(&doc, document, &text, &s, &with).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(log, ["W1: updated", "W2: updated"]);
        let parts: Vec<String> = attached(&doc).into_iter().map(|(_, n)| n).collect();
        assert!(parts.contains(&"T".into()) && parts.contains(&"S2".into()));
        let End::Pin { pin, .. } = hpa::end(named(&doc, document, "W1"), EndSide::B) else {
            panic!("on a pin");
        };
        assert_eq!(doc.get(pin).unwrap().text(pn::DESIGNATION_KEY), "1");
    }

    #[test]
    fn a_wire_goes_onto_the_connector_it_names_in_an_assembly_holding_two_alike() {
        let library = library();
        let with = With {
            library: Some(&library),
            ..With::plain()
        };
        let (mut doc, document) = empty();
        let s = Settings {
            mapping: map(&["ID", "Part number", "X"]),
            ..Settings::default()
        };
        let text = "ID;Part;X\nA1;A;0\nA2;A;1000\n";
        let import = crate::harness_doc_import::import_positions;
        let (cs, _) = import(&doc, document, text, &s, &with).unwrap();
        apply_raw(&mut doc, cs);
        let pins = crate::harness_navigator::electrical_pins(&doc, named(&doc, document, "A1"));
        let names: Vec<String> = pins
            .iter()
            .map(|p| pn::full_name_by(ItemType::Assembly, p, &Default::default()))
            .collect();
        assert_eq!(names, ["X1/1", "X1/2", "X2/1", "X2/2"]);
        let fields = [
            "ID",
            "Part number",
            "From",
            "Pin from",
            "Assembly from",
            "To",
            "Pin to",
            "Assembly to",
        ];
        let s = Settings {
            mapping: map(&fields),
            ..Settings::default()
        };
        let text = "ID;P;F;PF;AF;T;PT;AT\nW1;W;X2;1;A1;X1;2;A2\n";
        let (cs, log) = import_wires(&doc, document, text, &s, &with).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(log, ["W1: imported"]);
        let w = named(&doc, document, "W1");
        let at = |side| hpa::end_position(&doc, hpa::end(w, side)).unwrap()[0];
        // An assembly without a main handle lies with its middle where it is placed; what
        // counts is how far apart the pins are.
        assert!((at(EndSide::B) - at(EndSide::A) - 905.0).abs() < 1e-6);
    }

    #[test]
    fn a_prototype_cable_takes_new_wires_and_deleting_spares_ribbon_cables() {
        let (mut doc, document) = project();
        for (n, x) in [("X1", 0.0), ("X2", 300.0)] {
            let at = [x, 0.0, 0.0];
            let (_, c) = hd::new_placement(document, "C", "", ItemType::Connector, n, at);
            apply_raw(&mut doc, vec![c]);
        }
        let spec = crate::harness_prototypes::Spec::Cable {
            outside_diameter: 6.0,
            color: String::new(),
            wires: 1,
            wire_cross_section: 0.5,
            wire_diameter: 1.6,
            wire_color: String::new(),
            prefix: "W".into(),
        };
        let ends = [0.0, 300.0].map(|x| End::Free([x, 0.0, 0.0]));
        let (cable, cs) =
            crate::harness_prototypes::place(&doc, document, &spec, ends[0], &[], ends[1]).unwrap();
        apply_raw(&mut doc, cs);
        let name = Change::set(cable, hd::NAME_KEY, Value::Text("K1".into()));
        apply_raw(&mut doc, vec![name]);
        let s = Settings {
            mapping: map(&[
                "ID",
                "From",
                "Pin from",
                "To",
                "Pin to",
                "Cable name",
                "Cable wire ID",
            ]),
            rapid_prototypes: true,
            update_existing: true,
            update_changed: true,
            delete_not_in_list: true,
            ..Settings::default()
        };
        let text = "ID;F;PF;T;PT;C;W\na;X1;1;X2;1;K1;red\nb;X1;1;X2;1;K1;\n";
        let plain = With::plain();
        let (cs, _) = import_wires(&doc, document, text, &s, &plain).unwrap();
        apply_raw(&mut doc, cs);
        let state = |doc: &Document| -> Vec<(String, bool)> {
            hcp::content(doc, document, cable)
                .into_iter()
                .map(|w| (w.text(hd::NAME_KEY).to_string(), hcp::latent(w)))
                .collect()
        };
        let after = state(&doc);
        assert_eq!(after.len(), 3, "{after:?}");
        assert!(after[0].1, "the wire it had stays inactive");
        assert!(after.contains(&("red".into(), false)));
        // Only the red one is in the next file.
        let text = "ID;F;PF;T;PT;C;W\na;X1;1;X2;1;K1;red\n";
        let (cs, _) = import_wires(&doc, document, text, &s, &plain).unwrap();
        apply_raw(&mut doc, cs);
        let active: Vec<String> = state(&doc)
            .into_iter()
            .filter(|w| !w.1)
            .map(|w| w.0)
            .collect();
        assert_eq!(active, ["red"]);
    }
}
