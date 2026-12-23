//! Device selection (T5.8; spec FUN-037, FUN-040, FUN-054, PART-021): which parts suit a
//! device, by pairing its functions with the parts' function templates, and what choosing
//! one does to the device: template data onto the paired functions, new functions for the
//! templates no function takes.
//!
//! A template's filled fields are its identity (FUN-054): its exact definition (a general
//! definition at the function stands for its group), its connection point designations and
//! its technical characteristics. Only filled fields are compared, and a field still empty
//! at the function accepts any value.

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::function_template as ft;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::symbol::POINT_DESIGNATION;
use crate::value::Value;

/// What device selection compares (FUN-040).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Only the main function must find a template; auxiliary functions may stay without
    /// (modular devices).
    pub only_main: bool,
    /// At most this many templates may stay unused ("minimize unused functions").
    pub max_unused: Option<usize>,
    /// The functions' own data (designations, technical characteristics) narrow the parts;
    /// off, only definitions count and the templates' data overwrite the functions'.
    pub use_function_data: bool,
    /// Connection point designations (a cable connection's colour among them) that are the
    /// template's in another order count as the template's and stay as they are (AUTO-053
    /// KeepSwappedConnPointInformation).
    pub keep_swapped: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            only_main: false,
            max_unused: None,
            use_function_data: true,
            keep_swapped: false,
        }
    }
}

/// How a part suits a device: the (function, template) pairs, the templates no function
/// takes and the functions without a template.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    pub part: ObjectId,
    pub pairs: Vec<(ObjectId, ObjectId)>,
    pub unused: Vec<ObjectId>,
    pub unmatched: Vec<ObjectId>,
    /// The paired functions keeping their swapped designations ([`Options::keep_swapped`]).
    pub swapped: Vec<ObjectId>,
}

/// Whether function `f` carries exactly template `t`'s designations, in another order.
fn swapped(f: &Object, t: &Object) -> bool {
    let (mut own, mut theirs): (Vec<&str>, Vec<&str>) = ft::designations(t)
        .into_iter()
        .map(|(slot, d)| {
            let own = f.props.get(POINT_DESIGNATION, slot);
            (own.and_then(Value::as_text).unwrap_or(""), d)
        })
        .unzip();
    if own == theirs {
        return false;
    }
    own.sort_unstable();
    theirs.sort_unstable();
    own == theirs
}

/// Whether function `f` can be overlaid by template `t` (FUN-054, PART-021).
pub fn template_fits(f: &Object, t: &Object, o: Options) -> bool {
    let lib = crate::function_definitions::library();
    let (Some(fd), Some(td)) = (
        Function(f).definition(),
        lib.get(t.text(ft::DEFINITION_KEY)),
    ) else {
        return false;
    };
    if !fd.fits(td) {
        return false;
    }
    if !o.use_function_data {
        return true;
    }
    let keep = o.keep_swapped && swapped(f, t);
    // Designations: a filled one at the template must be the function's, where it has one.
    for (slot, d) in ft::designations(t) {
        let own = f
            .props
            .get(POINT_DESIGNATION, slot)
            .and_then(Value::as_text)
            .unwrap_or("");
        if !keep && !own.is_empty() && own != d {
            return false;
        }
    }
    // FUN-054: a function without a level takes only templates without one; level n takes
    // templates without a level or of level n.
    let level = |o: &Object, k: &str| o.get(k).and_then(Value::as_int).unwrap_or(0);
    let (fl, tl) = (
        level(f, crate::terminal::LEVEL_KEY),
        level(t, ft::LEVEL_KEY),
    );
    if tl != 0 && tl != fl {
        return false;
    }
    let tech = t.text(ft::TECHNICAL_KEY).trim();
    let own = f.text(crate::part_reference::TECHNICAL_FUNCTION_KEY).trim();
    tech.is_empty() || own.is_empty() || own == tech
}

/// How part `part` (its templates in `parts_doc`) suits the device of `functions` (FUN-037):
/// the main function first, each function paired with the first free template that fits.
/// None when a function needed finds no template, or too many templates stay unused.
pub fn fit(parts_doc: &Document, functions: &[&Object], part: &Object, o: Options) -> Option<Fit> {
    let templates = ft::templates(parts_doc, part.id);
    if templates.is_empty() {
        return None;
    }
    let mut order: Vec<&Object> = functions.to_vec();
    order.sort_by_key(|f| !Function(f).is_main());
    let mut used = vec![false; templates.len()];
    let mut pairs = Vec::new();
    let mut unmatched = Vec::new();
    let mut swaps = Vec::new();
    for f in order {
        let free = templates
            .iter()
            .enumerate()
            .find(|(k, t)| !used[*k] && template_fits(f, t, o));
        match free {
            Some((k, t)) => {
                used[k] = true;
                pairs.push((f.id, t.id));
                if o.keep_swapped && swapped(f, t) {
                    swaps.push(f.id);
                }
            }
            None => {
                if Function(f).is_main() || !o.only_main {
                    return None;
                }
                unmatched.push(f.id);
            }
        }
    }
    let unused: Vec<ObjectId> = templates
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(t, _)| t.id)
        .collect();
    if o.max_unused.is_some_and(|m| unused.len() > m) {
        return None;
    }
    Some(Fit {
        part: part.id,
        pairs,
        unused,
        unmatched,
        swapped: swaps,
    })
}

/// The parts of `parts_doc` suiting the device of `functions` (FUN-037), the fewest unused
/// templates first, then by part number and variant. Parts without templates take part only
/// for devices of graphic definitions; accessories are offered with their main part.
pub fn candidates(parts_doc: &Document, functions: &[&Object], o: Options) -> Vec<Fit> {
    // FUN-039: the main parts list leaves out accessories; PART-026: supplemental parts too.
    let mut out: Vec<(Fit, String, String)> = parts::parts(parts_doc)
        .filter(|p| !crate::part_structure::is_accessory(p) && !parts::is_supplemental(p))
        .filter_map(|p| {
            fit(parts_doc, functions, p, o).map(|f| {
                (
                    f,
                    parts::Part(p).number().to_string(),
                    parts::Part(p).variant().to_string(),
                )
            })
        })
        .collect();
    out.sort_by(|(a, an, av), (b, bn, bv)| {
        a.unused
            .len()
            .cmp(&b.unused.len())
            .then(an.cmp(bn))
            .then(av.cmp(bv))
    });
    out.into_iter().map(|(f, _, _)| f).collect()
}

/// Template data and the function property it fills (both ways: a template fills a function,
/// a macro's function fills a template, PART-021).
pub const TEMPLATE_DATA: [(&str, &str); 7] = [
    (
        ft::TECHNICAL_KEY,
        crate::part_reference::TECHNICAL_FUNCTION_KEY,
    ),
    (ft::PLC_ADDRESS_KEY, "plc_address"),
    (ft::SYMBOLIC_ADDRESS_KEY, crate::plc::SYMBOLIC_ADDRESS_KEY),
    (ft::DATA_TYPE_KEY, crate::plc::DATA_TYPE_KEY),
    // PLC-005: a channel's signal range lives in the part's templates.
    (ft::SIGNAL_RANGE_KEY, crate::plc::SIGNAL_RANGE_KEY),
    // FLU-040: the dimensions of a fluid device's points.
    (ft::CONNECTION_DIMENSION_KEY, crate::fluid_check::ALL_KEY),
    // FUN-028: the template group places the group's functions together.
    (
        ft::TEMPLATE_GROUP_KEY,
        crate::macro_placement::TEMPLATE_GROUP_KEY,
    ),
];

/// The changes giving function `f` template `t`'s data (FUN-037, FUN-040): designations and
/// data the function lacks; with `overwrite` (function data not used as criteria) the
/// template's replace the function's.
pub fn overlay_one(doc_f: &Object, t: &Object, overwrite: bool) -> Vec<Change> {
    let mut out = Vec::new();
    for (slot, d) in ft::designations(t) {
        let own = doc_f
            .props
            .get(POINT_DESIGNATION, slot)
            .and_then(Value::as_text)
            .unwrap_or("");
        if own.is_empty() || (overwrite && own != d) {
            out.push(Change::SetProp {
                id: doc_f.id,
                key: POINT_DESIGNATION.into(),
                slot,
                value: Some(Value::Text(d.to_string())),
            });
        }
    }
    for (tk, fk) in TEMPLATE_DATA {
        let v = t.text(tk).trim();
        if v.is_empty() {
            continue;
        }
        let value = Value::Text(v.to_string());
        if doc_f.get(fk).is_none() || (overwrite && doc_f.get(fk) != Some(&value)) {
            out.push(Change::set(doc_f.id, fk, value));
        }
    }
    // The device definition's order (EDT-003, DEV-057): the template's row.
    if let Some(p) = t.get(ft::POSITION_KEY) {
        out.push(Change::set(doc_f.id, DEFINITION_POSITION_KEY, p.clone()));
    }
    out
}

/// A function's row in its part's device definition (ADR-0065): cross-references and contact
/// images list the device's functions in this order (EDT-003, EDT-017, DEV-057).
pub const DEFINITION_POSITION_KEY: &str = "device_definition_position";

/// What choosing the part of `fit` does to the device (FUN-037, FUN-034): the paired
/// functions take their templates' data; each unused template becomes an unplaced function
/// of the device with its data, so selecting a contactor part creates its coil and contacts.
/// `templates_doc` holds the part's templates (the project's copy).
pub fn apply(
    project: &Document,
    templates_doc: &Document,
    fit: &Fit,
    main: ObjectId,
    o: Options,
    c: &Completion,
) -> Result<Vec<Change>, String> {
    let overwrite = !o.use_function_data;
    let mut out = Vec::new();
    for (f, t) in &fit.pairs {
        let (Some(fo), Some(to)) = (project.get(*f), templates_doc.get(*t)) else {
            continue;
        };
        let keep = fit.swapped.contains(f);
        out.extend(overlay_one(fo, to, overwrite).into_iter().filter(
            |c| !matches!(c, Change::SetProp { key, .. } if keep && key == POINT_DESIGNATION),
        ));
    }
    let main_o = project
        .get(main)
        .ok_or("The device's main function is gone")?;
    let tag = crate::device_tag::blocks_of(main_o);
    let root = project
        .of_class(crate::props::class::PROJECT)
        .next()
        .ok_or("No project")?
        .id;
    for t in &fit.unused {
        let Some(to) = templates_doc.get(*t) else {
            continue;
        };
        let (id, ch) = function::create(project, root, to.text(ft::DEFINITION_KEY), &tag, c)?;
        let Some(Change::Insert(mut new)) = ch.into_iter().next() else {
            continue;
        };
        // It belongs to a device with a main function already.
        new.props
            .insert_raw(function::MAIN_KEY, 0, Value::Bool(false));
        for ch in overlay_one(&new.clone(), to, true) {
            if let Change::SetProp {
                key, slot, value, ..
            } = ch
                && let Some(v) = value
            {
                new.props.insert_raw(&key, slot, v);
            }
        }
        debug_assert_eq!(new.id, id);
        out.push(Change::Insert(new));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::{PropertyRegistry, class};

    fn key(frag: &str, main: Option<bool>) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                !d.general
                    && !d.deprecated
                    && d.key.contains(frag)
                    && main.is_none_or(|m| d.main == m)
            })
            .unwrap_or_else(|| panic!("{frag}"))
            .key
            .clone()
    }

    fn data(use_function_data: bool) -> Options {
        Options {
            use_function_data,
            ..Default::default()
        }
    }

    #[test]
    fn swapped_designations_stay_when_kept() {
        // AUTO-053 KeepSwappedConnPointInformation: A2/A1 is the coil's A1/A2 swapped; A1/A3
        // is not.
        let mut w = World::new();
        let coil = key("/coil/coil_2", Some(true));
        w.part("RELAY", &[(&coil, &["A1", "A2"])]);
        let k1 = w.function(&coil, "K1", &["A2", "A1"]);
        let k2 = w.function(&coil, "K2", &["A1", "A3"]);
        let part = parts::parts(&w.parts.doc).next().unwrap().clone();
        let run = |f: ObjectId, o: Options| {
            let fit = fit(&w.parts.doc, &w.objs(&[f]), &part, o)?;
            let c = Completion::default();
            let changes = apply(&w.project.doc, &w.parts.doc, &fit, f, o, &c).unwrap();
            let renamed =
                |c: &&Change| matches!(c, Change::SetProp { key, .. } if key == POINT_DESIGNATION);
            Some(changes.iter().filter(renamed).count())
        };
        for use_function_data in [true, false] {
            let kept = Options {
                keep_swapped: true,
                ..data(use_function_data)
            };
            assert_eq!(run(k1, kept), Some(0), "kept as they are");
        }
        assert_eq!(run(k1, data(true)), None);
        assert_eq!(run(k1, data(false)), Some(2), "the part's own");
        let kept = Options {
            keep_swapped: true,
            ..data(false)
        };
        assert_eq!(run(k2, kept), Some(1));
    }

    struct World {
        project: Session,
        page: ObjectId,
        parts: Session,
        root: ObjectId,
    }

    impl World {
        fn new() -> World {
            let mut project = Session::new(Document::new(), PropertyRegistry::standard());
            let r = Object::new(class::PROJECT);
            let mut page = Object::new(class::PAGE);
            page.parent = Some(r.id);
            let page_id = page.id;
            project
                .commit_system("p", vec![Change::Insert(r), Change::Insert(page)])
                .unwrap();
            let mut parts = Session::new(Document::new(), PropertyRegistry::standard())
                .with_rules(Box::new(parts::Rules));
            let db = parts::new_database("C");
            let root = db.id;
            parts.commit_system("db", vec![Change::Insert(db)]).unwrap();
            World {
                project,
                page: page_id,
                parts,
                root,
            }
        }

        fn function(&mut self, def: &str, dt: &str, designations: &[&str]) -> ObjectId {
            let tag = [(Block::Device, dt.to_string())];
            let (id, mut c) =
                function::create(&self.project.doc, self.page, def, &tag, &Default::default())
                    .unwrap();
            for (k, d) in designations.iter().enumerate() {
                c.push(Change::SetProp {
                    id,
                    key: POINT_DESIGNATION.into(),
                    slot: k as u16 + 1,
                    value: Some(Value::Text((*d).into())),
                });
            }
            self.project.commit("f", c).unwrap();
            id
        }

        fn part(&mut self, number: &str, templates: &[(&str, &[&str])]) -> ObjectId {
            let (p, c) = parts::new_part(&self.parts.doc, self.root, number, "").unwrap();
            self.parts.commit("p", vec![c]).unwrap();
            for (def, designations) in templates {
                let (t, c) = ft::add(&self.parts.doc, p, def).unwrap();
                let mut ch = vec![c];
                for (k, d) in designations.iter().enumerate() {
                    ch.push(Change::SetProp {
                        id: t,
                        key: ft::DESIGNATIONS_KEY.into(),
                        slot: k as u16 + 1,
                        value: Some(Value::Text((*d).into())),
                    });
                }
                self.parts.commit("t", ch).unwrap();
            }
            p
        }

        fn objs(&self, ids: &[ObjectId]) -> Vec<&Object> {
            ids.iter()
                .map(|id| self.project.doc.get(*id).unwrap())
                .collect()
        }
    }

    #[test]
    fn only_filled_template_fields_are_compared() {
        // PART-021: template NO contact 13/14 flags a NO contact 23/24; an empty designation
        // permits any.
        let mut w = World::new();
        let no = key("/no_contact/no_contact_2", None);
        let f23 = w.function(&no, "K1", &["23", "24"]);
        let f_empty = w.function(&no, "K2", &[]);
        let p = w.part("P", &[(&no, &["13", "14"])]);
        let t = ft::templates(&w.parts.doc, p)[0];
        assert!(!template_fits(
            w.project.doc.get(f23).unwrap(),
            t,
            data(true)
        ));
        assert!(template_fits(
            w.project.doc.get(f23).unwrap(),
            t,
            data(false)
        ));
        assert!(template_fits(
            w.project.doc.get(f_empty).unwrap(),
            t,
            data(true)
        ));
        let any = w.part("Q", &[(&no, &[])]);
        let t = ft::templates(&w.parts.doc, any)[0];
        assert!(template_fits(
            w.project.doc.get(f23).unwrap(),
            t,
            data(true)
        ));
    }

    #[test]
    fn terminal_levels_follow_the_matching_rule() {
        // FUN-054 acceptance: terminal PE level 2 matches template PE level empty but not
        // level 3; a terminal without a level only matches templates without one.
        let mut w = World::new();
        let pe = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                !d.general && !d.deprecated && d.key.contains("terminal") && d.key.contains("pe")
            })
            .unwrap()
            .key
            .clone();
        let f = w.function(&pe, "X1", &[]);
        let p = w.part("PE", &[(&pe, &[]), (&pe, &[]), (&pe, &[])]);
        let ts: Vec<ObjectId> = ft::templates(&w.parts.doc, p)
            .iter()
            .map(|t| t.id)
            .collect();
        w.parts
            .commit(
                "levels",
                vec![
                    Change::set(ts[1], ft::LEVEL_KEY, Value::Int(2)),
                    Change::set(ts[2], ft::LEVEL_KEY, Value::Int(3)),
                ],
            )
            .unwrap();
        let fits = |w: &World, k: usize| {
            template_fits(
                w.project.doc.get(f).unwrap(),
                w.parts.doc.get(ts[k]).unwrap(),
                data(true),
            )
        };
        assert!(fits(&w, 0) && !fits(&w, 1) && !fits(&w, 2), "no level");
        w.project
            .commit(
                "level 2",
                vec![Change::set(f, crate::terminal::LEVEL_KEY, Value::Int(2))],
            )
            .unwrap();
        assert!(fits(&w, 0) && fits(&w, 1) && !fits(&w, 2));
    }

    #[test]
    fn selecting_a_contactor_part_creates_its_coil_and_contacts() {
        // T5.8 AC, FUN-037: a coil alone gets the contactor part; its contact templates
        // become functions of the device, with their designations.
        let mut w = World::new();
        let coil = key("/coil/coil_2", Some(true));
        let no = key("/no_contact/no_contact_2", None);
        let k1 = w.function(&coil, "K1", &[]);
        w.part(
            "CONTACTOR",
            &[
                (&coil, &["A1", "A2"]),
                (&no, &["13", "14"]),
                (&no, &["23", "24"]),
            ],
        );
        w.part("RELAY_NC", &[(&key("/nc_contact/nc_contact_2", None), &[])]);
        let device = w.objs(&[k1]);
        let found = candidates(&w.parts.doc, &device, Options::default());
        assert_eq!(found.len(), 1, "the NC-only part has no coil");
        let fit = found[0].clone();
        assert_eq!(fit.unused.len(), 2);
        let ch = apply(
            &w.project.doc,
            &w.parts.doc,
            &fit,
            k1,
            Options::default(),
            &Default::default(),
        )
        .unwrap();
        w.project.commit("select", ch).unwrap();
        let k1o = w.project.doc.get(k1).unwrap();
        assert_eq!(
            k1o.props.get(POINT_DESIGNATION, 1),
            Some(&Value::Text("A1".into()))
        );
        let contacts: Vec<&Object> = w
            .project
            .doc
            .of_class(function::CLASS)
            .filter(|o| o.text(function::DEFINITION_KEY) == no)
            .collect();
        assert_eq!(contacts.len(), 2);
        assert!(contacts.iter().all(|c| c.text(Block::Device.key()) == "K1"));
        assert!(contacts.iter().all(|c| !Function(c).is_main()));
        let mut d: Vec<&str> = contacts
            .iter()
            .filter_map(|c| c.props.get(POINT_DESIGNATION, 1).and_then(Value::as_text))
            .collect();
        d.sort();
        assert_eq!(d, ["13", "23"]);
    }

    #[test]
    fn only_main_offers_parts_lacking_auxiliary_templates() {
        // FUN-040 acceptance: with "only consider main function" a part without the
        // auxiliary template is still offered; off, it is not. "Minimize unused" bounds the
        // templates left over.
        let mut w = World::new();
        let coil = key("/coil/coil_2", Some(true));
        let no = key("/no_contact/no_contact_2", None);
        let nc = key("/nc_contact/nc_contact_2", None);
        let k1 = w.function(&coil, "K1", &[]);
        let aux = w.function(&nc, "K1", &[]);
        w.part("COIL_NO", &[(&coil, &[]), (&no, &[])]);
        w.part(
            "COIL_NC",
            &[(&coil, &[]), (&nc, &[]), (&no, &[]), (&no, &[])],
        );
        let device = w.objs(&[k1, aux]);
        let strict = candidates(&w.parts.doc, &device, Options::default());
        assert_eq!(strict.len(), 1);
        let only_main = Options {
            only_main: true,
            ..Default::default()
        };
        let loose = candidates(&w.parts.doc, &device, only_main);
        assert_eq!(loose.len(), 2);
        assert_eq!(loose[0].unmatched, vec![aux], "the fewest unused first");
        let minimal = Options {
            max_unused: Some(1),
            ..Default::default()
        };
        assert!(candidates(&w.parts.doc, &device, minimal).is_empty());
    }

    #[test]
    fn an_empty_plc_box_gets_only_parts_with_a_box_template() {
        // FUN-037 acceptance: an empty PLC box offers only parts with a PLC box template.
        let mut w = World::new();
        let lib = crate::function_definitions::library();
        let plc_box = lib
            .definitions
            .iter()
            .find(|d| {
                !d.general
                    && !d.deprecated
                    && d.report == crate::function_definitions::ReportRole::PlcBox
            })
            .unwrap()
            .key
            .clone();
        let di = key("plc_connection_point_di", None);
        let b = w.function(&plc_box, "A1", &[]);
        w.part("CARD", &[(&plc_box, &[]), (&di, &[]), (&di, &[])]);
        w.part("POINTS", &[(&di, &[]), (&di, &[])]);
        let found = candidates(&w.parts.doc, &w.objs(&[b]), Options::default());
        assert_eq!(found.len(), 1);
        assert_eq!(
            parts::Part(w.parts.doc.get(found[0].part).unwrap()).number(),
            "CARD"
        );
    }

    #[test]
    fn a_templates_signal_range_goes_to_the_plc_point() {
        // PLC-005: the signal range lives in the part's templates and is transferred on
        // part selection.
        let f = Object::new(crate::function::CLASS);
        let mut t = Object::new(ft::CLASS);
        t.props
            .insert_raw(ft::SIGNAL_RANGE_KEY, 0, Value::Text("4-20 mA".into()));
        let ch = overlay_one(&f, &t, false);
        assert!(ch.iter().any(|c| matches!(c,
            Change::SetProp { key, value: Some(Value::Text(v)), .. }
                if key == crate::plc::SIGNAL_RANGE_KEY && v == "4-20 mA")));
    }
}
