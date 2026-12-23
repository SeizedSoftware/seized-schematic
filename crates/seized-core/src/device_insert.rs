//! Inserting devices from parts (T5.9; spec FUN-025, FUN-026, FUN-027, FUN-019): a part's
//! device definition made into a new device, every function unplaced and carrying its
//! template's data, the main function first, ready to be placed one after another.
//!
//! The part's macro takes precedence over its templates when there is one (FUN-026), but
//! inserting macros is Phase 6's; until then a part inserts through its templates.

use crate::command::Change;
use crate::device_selection as ds;
use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::function_template as ft;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A device generated from a part: its functions in placing order (the main function first,
/// then the templates in definition order) and the changes making them.
#[derive(Debug, Clone, PartialEq)]
pub struct Generated {
    pub functions: Vec<ObjectId>,
    pub changes: Vec<Change>,
}

/// The template the device's main function comes from (FUN-026): the first whose definition
/// is a main function's, else the first.
pub fn main_template<'a>(templates: &[&'a Object]) -> Option<&'a Object> {
    let lib = crate::function_definitions::library();
    templates
        .iter()
        .find(|t| lib.get(t.text(ft::DEFINITION_KEY)).is_some_and(|d| d.main))
        .or(templates.first())
        .copied()
}

/// Generates the device of `part` (its templates in `parts_doc`) in `project` (FUN-025):
/// a DT proposed under `structure` by online numbering, the main template an unplaced
/// function marked main (FUN-026: a device without a main definition gets its first
/// function as main) and, with `all` (inserting in an editor), every other template too.
/// Without `all` (New device in a navigator, DEV-060) the other templates stay free for
/// device selection and placing. Each function carries its template's data. `from_macro`
/// stands in for the part's templates: the device its schematic macro defines
/// ([`ft::of_macro`], DEV-060). Refused for a part without templates.
pub fn generate(
    project: &Document,
    parts_doc: &Document,
    part: &Object,
    structure: &[(Block, String)],
    all: bool,
    from_macro: Option<&[Object]>,
    c: &Completion,
) -> Result<Generated, String> {
    let templates: Vec<&Object> = match from_macro {
        Some(m) => m.iter().collect(),
        None => ft::templates(parts_doc, part.id),
    };
    let main_t = main_template(&templates).ok_or_else(|| {
        format!(
            "Part {} has no function templates to insert",
            crate::parts::Part(part).label()
        )
    })?;
    let root = project
        .of_class(crate::props::class::PROJECT)
        .next()
        .ok_or("No project")?
        .id;
    let main_def = main_t.text(ft::DEFINITION_KEY);
    let tag = crate::component::proposed_unplaced(project, structure, main_def, c);
    let others = templates
        .iter()
        .copied()
        .filter(|t| all && t.id != main_t.id);
    let order = std::iter::once(main_t).chain(others);
    let mut out = Generated {
        functions: Vec::new(),
        changes: Vec::new(),
    };
    for (k, t) in order.enumerate() {
        let (id, ch) = function::create(project, root, t.text(ft::DEFINITION_KEY), &tag, c)?;
        let Some(Change::Insert(mut o)) = ch.into_iter().next() else {
            continue;
        };
        o.props
            .insert_raw(function::MAIN_KEY, 0, Value::Bool(k == 0));
        for ch in ds::overlay_one(&o.clone(), t, true) {
            if let Change::SetProp {
                key,
                slot,
                value: Some(v),
                ..
            } = ch
            {
                o.props.insert_raw(&key, slot, v);
            }
        }
        out.functions.push(id);
        out.changes.push(Change::Insert(o));
    }
    Ok(out)
}

/// What deleting the placed functions `ids` returns to their device definition (FUN-030):
/// each placed auxiliary function overlaying a template of its device's part (its row in the
/// device definition), its main function staying, becomes unplaced again with the template's
/// data alone, its extra data lost. Returns those functions and the changes resetting their
/// data; the caller unplaces them instead of deleting.
pub fn returning(doc: &Document, ids: &[ObjectId], c: &Completion) -> (Vec<ObjectId>, Vec<Change>) {
    use crate::part_reference as pr;
    let mut back = Vec::new();
    let mut changes = Vec::new();
    for id in ids {
        let Some(f) = doc.get(*id).filter(|o| o.class == function::CLASS) else {
            continue;
        };
        if Function(f).is_main() || !Function(f).is_placed(doc) {
            continue;
        }
        let Some(row) = f.get(ds::DEFINITION_POSITION_KEY).and_then(Value::as_int) else {
            continue;
        };
        let Some(main) = function::device_of(doc, *id, c)
            .into_iter()
            .find(|m| doc.get(*m).is_some_and(|o| Function(o).is_main()))
        else {
            continue;
        };
        if ids.contains(&main) {
            continue;
        }
        let template = pr::rows(doc, main).first().and_then(|r| {
            let part = pr::stored(doc, &r.number, &r.variant)?;
            ft::templates(doc, part.id).into_iter().find(|t| {
                t.get(ft::POSITION_KEY).and_then(Value::as_int) == Some(row)
                    && crate::own_definitions::same(
                        t.text(ft::DEFINITION_KEY),
                        Function(f).definition_key(),
                    )
            })
        });
        let Some(t) = template else { continue };
        // The extra data goes; identity, device tag, definition row and placement (which
        // unplacing removes) stay.
        let keep = |k: &str| {
            k == function::DEFINITION_KEY
                || k == function::MAIN_KEY
                || k == ds::DEFINITION_POSITION_KEY
                || crate::identifier::DEVICE_BLOCKS
                    .iter()
                    .any(|b| b.key() == k)
                || crate::component::PLACEMENT_KEYS.contains(&k)
        };
        let mut cleared = f.clone();
        for (k, slot, _) in f.props.iter() {
            if !keep(k) {
                cleared.props.remove(k, slot);
                changes.push(Change::SetProp {
                    id: f.id,
                    key: k.into(),
                    slot,
                    value: None,
                });
            }
        }
        changes.extend(ds::overlay_one(&cleared, t, true));
        back.push(f.id);
    }
    (back, changes)
}

/// The functions of the device of main function `main` beyond its part's device definition
/// (FUN-053): those no template of the stored first part takes, each template taking one
/// function. None when the device has no part with templates.
pub fn exceeding(doc: &Document, main: ObjectId, c: &Completion) -> Vec<ObjectId> {
    use crate::part_reference as pr;
    let Some(row) = pr::rows(doc, main).into_iter().next() else {
        return Vec::new();
    };
    let Some(part) = pr::stored(doc, &row.number, &row.variant) else {
        return Vec::new();
    };
    let templates = ft::templates(doc, part.id);
    if templates.is_empty() {
        return Vec::new();
    }
    // Any template of the function's definition will do, whatever its data.
    let any = ds::Options {
        use_function_data: false,
        ..Default::default()
    };
    let mut used = vec![false; templates.len()];
    let mut functions: Vec<&Object> = crate::terminal_devices::part_device(doc, main, c)
        .iter()
        .filter_map(|id| doc.get(*id))
        .collect();
    functions.sort_by_key(|f| !Function(f).is_main());
    let mut out = Vec::new();
    for f in functions {
        match templates
            .iter()
            .enumerate()
            .find(|(k, t)| !used[*k] && ds::template_fits(f, t, any))
        {
            Some((k, _)) => used[k] = true,
            None => out.push(f.id),
        }
    }
    out
}

/// The function group generated parts get, for filtering (FUN-046).
pub const GENERATED_GROUP: &str = "NEW";

/// Generate part (FUN-046): from the device of main function `main`, whose one part
/// reference (quantity 1) names the part, a part for `central` under `root` with a function
/// template per device function (the main one first, then by device definition order):
/// definition, designations and technical characteristics. Filed under the generic product
/// group of the main function's discipline, function group NEW, record type from the
/// reference. When `central` has the part, its templates are replaced and its other data
/// kept (the device-specific data updated). Returns the database's changes.
pub fn part_from_device(
    project: &Document,
    central: &Document,
    root: ObjectId,
    main: ObjectId,
    c: &Completion,
) -> Result<Vec<Change>, String> {
    use crate::part_reference as pr;
    let m = project.get(main).ok_or("The function is gone")?;
    if !Function(m).is_main() {
        return Err("Generate part from a main function".into());
    }
    let rows = pr::rows(project, main);
    let [row] = &rows[..] else {
        return Err("The main function needs exactly one part reference".into());
    };
    if row.count != 1 {
        return Err("The part reference needs the quantity 1".into());
    }
    let mut functions: Vec<&Object> = crate::terminal_devices::part_device(project, main, c)
        .iter()
        .filter_map(|id| project.get(*id))
        .collect();
    functions.sort_by_key(|f| {
        (
            !Function(f).is_main(),
            f.get(ds::DEFINITION_POSITION_KEY)
                .and_then(Value::as_int)
                .unwrap_or(i64::MAX),
        )
    });
    let mut out = Vec::new();
    let part_id = match crate::parts::find(central, &row.number, &row.variant) {
        Some(existing) => {
            // Device-specific data: the templates are the device's now.
            out.extend(
                ft::templates(central, existing.id)
                    .iter()
                    .map(|t| Change::Remove(t.id)),
            );
            existing.id
        }
        None => {
            let (id, ch) = crate::parts::new_part(central, root, &row.number, &row.variant)?;
            let Change::Insert(mut o) = ch else {
                unreachable!("an insert")
            };
            o.props.insert_raw(
                "part.function_group",
                0,
                Value::Text(GENERATED_GROUP.into()),
            );
            let discipline = Function(m)
                .definition()
                .map(|d| d.path[0].clone())
                .unwrap_or_default();
            if crate::product_groups::classification()
                .generic
                .contains_key(&discipline)
            {
                o.props
                    .insert_raw(crate::parts::GENERIC_GROUP_KEY, 0, Value::Text(discipline));
            }
            if let Some(t) = row.data.get("part_ref.record_type") {
                o.props
                    .insert_raw(crate::parts::RECORD_TYPE_KEY, 0, t.clone());
            }
            out.push(Change::Insert(o));
            id
        }
    };
    for (k, f) in functions.iter().enumerate() {
        let mut t = Object::new(ft::CLASS);
        t.parent = Some(part_id);
        t.props.insert_raw(
            ft::DEFINITION_KEY,
            0,
            Value::Text(Function(f).definition_key().to_string()),
        );
        t.props
            .insert_raw(ft::POSITION_KEY, 0, Value::Int(k as i64 + 1));
        for (slot, v) in f
            .props
            .iter()
            .filter(|(key, _, _)| *key == crate::symbol::POINT_DESIGNATION)
            .map(|(_, slot, v)| (slot, v.clone()))
        {
            t.props.insert_raw(ft::DESIGNATIONS_KEY, slot, v);
        }
        let technical = f.text(crate::part_reference::TECHNICAL_FUNCTION_KEY);
        if !technical.is_empty() {
            t.props
                .insert_raw(ft::TECHNICAL_KEY, 0, Value::Text(technical.into()));
        }
        out.push(Change::Insert(t));
    }
    Ok(out)
}

/// Whether `f` is still waiting to be placed: an unplaced function of `doc`.
pub fn unplaced(doc: &Document, f: ObjectId) -> bool {
    doc.get(f).is_some_and(|o| !Function(o).is_placed(doc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn key(frag: &str) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.general && !d.deprecated && d.key.contains(frag))
            .unwrap()
            .key
            .clone()
    }

    #[test]
    fn a_part_is_generated_from_a_device() {
        // FUN-046 acceptance: the generated part carries function group NEW and one
        // template per function.
        let mut project = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let proot = root.id;
        project
            .commit_system("p", vec![Change::Insert(root)])
            .unwrap();
        let comp = Completion::default();
        let tag = vec![(Block::Device, "K1".to_string())];
        let (main, c) =
            function::create(&project.doc, proot, &key("/coil/coil_2"), &tag, &comp).unwrap();
        project.commit("main", c).unwrap();
        for _ in 0..2 {
            let (_, c) = function::create(
                &project.doc,
                proot,
                &key("/no_contact/no_contact_2"),
                &tag,
                &comp,
            )
            .unwrap();
            project.commit("aux", c).unwrap();
        }
        let c = crate::part_reference::set_rows(
            &project.doc,
            main,
            &[crate::part_reference::Row::new("GEN.1", "")],
        )
        .unwrap();
        project.commit("row", c).unwrap();
        let mut parts = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(crate::parts::Rules));
        let db = crate::parts::new_database("C");
        let dbroot = db.id;
        parts.commit_system("db", vec![Change::Insert(db)]).unwrap();
        let ch = part_from_device(&project.doc, &parts.doc, dbroot, main, &comp).unwrap();
        parts.commit("generate", ch).unwrap();
        let p = crate::parts::find(&parts.doc, "GEN.1", "").unwrap();
        assert_eq!(p.text("part.function_group"), GENERATED_GROUP);
        let ts = ft::templates(&parts.doc, p.id);
        assert_eq!(ts.len(), 3, "one per function");
        assert!(
            ts[0].text(ft::DEFINITION_KEY).contains("/coil/"),
            "the main one first"
        );
        // Again: the templates are replaced, not added.
        let ch = part_from_device(&project.doc, &parts.doc, dbroot, main, &comp).unwrap();
        parts.commit("again", ch).unwrap();
        let p = crate::parts::find(&parts.doc, "GEN.1", "").unwrap();
        assert_eq!(ft::templates(&parts.doc, p.id).len(), 3);
        // Two parts at the main function: refused.
        let c = crate::part_reference::set_rows(
            &project.doc,
            main,
            &[
                crate::part_reference::Row::new("GEN.1", ""),
                crate::part_reference::Row::new("X", ""),
            ],
        )
        .unwrap();
        project.commit("rows", c).unwrap();
        assert!(part_from_device(&project.doc, &parts.doc, dbroot, main, &comp).is_err());
    }

    #[test]
    fn a_contactor_part_gives_an_unplaced_device_main_first() {
        // FUN-025: generating creates the device with all functions unplaced, the main
        // function first and marked main, the templates' data on the functions.
        let mut parts = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(crate::parts::Rules));
        let root = crate::parts::new_database("C");
        let root_id = root.id;
        parts
            .commit_system("db", vec![Change::Insert(root)])
            .unwrap();
        let (p, c) = crate::parts::new_part(&parts.doc, root_id, "K", "").unwrap();
        parts.commit("p", vec![c]).unwrap();
        // A contact first, the coil (main) second: the coil still leads.
        for def in [key("/no_contact/no_contact_2"), key("/coil/coil_2")] {
            let (_, c) = ft::add(&parts.doc, p, &def).unwrap();
            parts.commit("t", vec![c]).unwrap();
        }
        let t0 = ft::templates(&parts.doc, p)[0].id;
        let d = |slot, v: &str| Change::SetProp {
            id: t0,
            key: ft::DESIGNATIONS_KEY.into(),
            slot,
            value: Some(Value::Text(v.into())),
        };
        parts.commit("d", vec![d(1, "13"), d(2, "14")]).unwrap();
        let mut project = Session::new(Document::new(), PropertyRegistry::standard());
        project
            .commit_system("p", vec![Change::Insert(Object::new(class::PROJECT))])
            .unwrap();
        let g = generate(
            &project.doc,
            &parts.doc,
            parts.doc.get(p).unwrap(),
            &[],
            true,
            None,
            &Completion::default(),
        )
        .unwrap();
        project.commit("device", g.changes).unwrap();
        assert_eq!(g.functions.len(), 2);
        let main = project.doc.get(g.functions[0]).unwrap();
        assert!(Function(main).is_main());
        assert!(main.text(function::DEFINITION_KEY).contains("/coil/"));
        let contact = project.doc.get(g.functions[1]).unwrap();
        assert!(!Function(contact).is_main());
        assert_eq!(
            contact.props.get(crate::symbol::POINT_DESIGNATION, 1),
            Some(&Value::Text("13".into())),
            "the template's data"
        );
        assert!(g.functions.iter().all(|f| unplaced(&project.doc, *f)));
        assert_eq!(
            crate::device_tag::blocks_of(main),
            crate::device_tag::blocks_of(contact),
            "one device"
        );
        // FUN-053: with the part stored at the main function, the device holds its
        // definition; a further contact goes beyond it.
        let mut c = crate::part_reference::store_parts(
            &project.doc,
            &parts.doc,
            &[("K".to_string(), String::new())],
        )
        .unwrap();
        c.extend(
            crate::part_reference::set_rows(
                &project.doc,
                g.functions[0],
                &[crate::part_reference::Row::new("K", "")],
            )
            .unwrap(),
        );
        project.commit("part", c).unwrap();
        let comp = Completion::default();
        assert!(exceeding(&project.doc, g.functions[0], &comp).is_empty());
        let root = project.doc.of_class(class::PROJECT).next().unwrap().id;
        let tag = crate::device_tag::blocks_of(project.doc.get(g.functions[0]).unwrap());
        let (extra, c) = function::create(
            &project.doc,
            root,
            &key("/no_contact/no_contact_2"),
            &tag,
            &comp,
        )
        .unwrap();
        project.commit("extra", c).unwrap();
        assert_eq!(exceeding(&project.doc, g.functions[0], &comp), [extra]);
        // DEV-060: generated in a navigator, the main function alone.
        let main_only = generate(
            &project.doc,
            &parts.doc,
            parts.doc.get(p).unwrap(),
            &[],
            false,
            None,
            &Completion::default(),
        )
        .unwrap();
        assert_eq!(main_only.functions.len(), 1);
        let empty = crate::parts::new_part(&parts.doc, root_id, "E", "").unwrap();
        parts.commit("e", vec![empty.1]).unwrap();
        assert!(
            generate(
                &project.doc,
                &parts.doc,
                parts.doc.get(empty.0).unwrap(),
                &[],
                true,
                None,
                &Completion::default()
            )
            .is_err()
        );
    }

    #[test]
    fn a_plug_part_inserts_its_definition_then_its_pins() {
        // TRM-039: a plug inserted as a device: the plug definition first (the main
        // function), its pins after it, placed in succession.
        use crate::function_definitions::ReportRole;
        let lib = crate::function_definitions::library();
        let of = |role: ReportRole| {
            lib.definitions
                .iter()
                .find(|d| d.report == role && !d.general && !d.deprecated)
                .unwrap()
                .key
                .clone()
        };
        let mut parts = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(crate::parts::Rules));
        let root = crate::parts::new_database("C");
        let root_id = root.id;
        parts
            .commit_system("db", vec![Change::Insert(root)])
            .unwrap();
        let (p, c) = crate::parts::new_part(&parts.doc, root_id, "X", "").unwrap();
        parts.commit("p", vec![c]).unwrap();
        // The pins first in the part: the definition still leads.
        for def in [
            of(ReportRole::Pin),
            of(ReportRole::Pin),
            of(ReportRole::Plug),
        ] {
            let (_, c) = ft::add(&parts.doc, p, &def).unwrap();
            parts.commit("t", vec![c]).unwrap();
        }
        let mut project = Session::new(Document::new(), PropertyRegistry::standard());
        project
            .commit_system("p", vec![Change::Insert(Object::new(class::PROJECT))])
            .unwrap();
        let g = generate(
            &project.doc,
            &parts.doc,
            parts.doc.get(p).unwrap(),
            &[],
            true,
            None,
            &Completion::default(),
        )
        .unwrap();
        project.commit("device", g.changes).unwrap();
        let roles: Vec<ReportRole> = g
            .functions
            .iter()
            .map(|f| {
                Function(project.doc.get(*f).unwrap())
                    .definition()
                    .unwrap()
                    .report
            })
            .collect();
        assert_eq!(roles, [ReportRole::Plug, ReportRole::Pin, ReportRole::Pin]);
        assert!(Function(project.doc.get(g.functions[0]).unwrap()).is_main());
    }
}
