//! The device list, or planning list (T5.10; spec FUN-022…024, FUN-036): per project, the
//! parts allowed and how many of each, compared with the parts the project's devices use.
//! It plans and monitors; it defines no parts of the project, so the bill of materials,
//! part synchronization and compression leave it alone.
//!
//! Entries are `device_list_entry` objects under the project. What they show beyond their
//! own values is derived (ADR-0031): the used quantity (the part references naming the part,
//! by their quantity; parts inside a module not counted), the total allowed (every entry of
//! the same part number), the spare quantity, and the part's data from the project's store.

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::value::Value;

pub const CLASS: &str = "device_list_entry";
pub const NUMBER_KEY: &str = "part_number";
pub const VARIANT_KEY: &str = "variant";
pub const ALLOWED_KEY: &str = "number_allowed";
pub const SYSTEM_PART_KEY: &str = "system_part";
pub const DESCRIPTION_KEY: &str = "device_description";
pub const SPARE_KEY: &str = "spare_quantity";
pub const TOTAL_KEY: &str = "total_number_allowed";
pub const USED_KEY: &str = "used_unit_quantity";
/// Hand-written (FUN-024): the trade and subtrade placing copies to the component.
pub const TRADE_KEY: &str = "trade";
pub const SUBTRADE_KEY: &str = "subtrade";

/// The part number's identifying length (FUN-024: the first 96 characters identify).
pub const IDENTIFYING_CHARS: usize = 96;

/// The read-only values taken from the part (FUN-024), entry key → part key.
pub const FROM_PART: [(&str, &str); 7] = [
    ("type_number", "part.type_number"),
    ("order_number", "part.order_number"),
    ("manufacturer", crate::parts::MANUFACTURER_KEY),
    ("erp_pdm_number", crate::parts::ERP_KEY),
    ("part_designation", "part.part_designation_n"),
    ("macro", crate::part_macro::SCHEMATIC_KEY),
    ("discontinued_part", crate::parts::DISCONTINUED_KEY),
];

/// The keys an entry derives (ADR-0031).
pub fn is_derived(key: &str) -> bool {
    matches!(key, SPARE_KEY | TOTAL_KEY | USED_KEY) || FROM_PART.iter().any(|(k, _)| *k == key)
}

fn identifying(number: &str) -> String {
    number.trim().chars().take(IDENTIFYING_CHARS).collect()
}

/// The entries of the project, in list order: by system part, then device description
/// (FUN-023's default sort).
pub fn entries(doc: &Document) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.of_class(CLASS).collect();
    v.sort_by(|a, b| {
        (a.text(SYSTEM_PART_KEY), a.text(DESCRIPTION_KEY))
            .cmp(&(b.text(SYSTEM_PART_KEY), b.text(DESCRIPTION_KEY)))
    });
    v
}

/// A new entry of part `number` (`variant`) allowed `allowed` times, under the project
/// `root` (FUN-024: added through part selection, allowed once).
pub fn new_entry(root: ObjectId, number: &str, variant: &str, allowed: i64) -> (ObjectId, Change) {
    let mut o = Object::new(CLASS);
    o.parent = Some(root);
    o.props
        .insert_raw(NUMBER_KEY, 0, Value::Text(number.trim().into()));
    if !variant.is_empty() {
        o.props
            .insert_raw(VARIANT_KEY, 0, Value::Text(variant.into()));
    }
    o.props.insert_raw(ALLOWED_KEY, 0, Value::Int(allowed));
    (o.id, Change::Insert(o))
}

/// The parts an assembly `number` (`variant`) of the parts in `source` consists of, as
/// (number, variant, quantity); empty when it is no assembly (FUN-022).
pub fn assembly_parts(
    source: &Document,
    number: &str,
    variant: &str,
) -> Vec<(String, String, i64)> {
    use crate::part_structure as ps;
    let Some(part) = crate::parts::find(source, number, variant) else {
        return Vec::new();
    };
    ps::components(source, part)
        .into_iter()
        .map(|(row, p)| {
            let p = crate::parts::Part(p);
            (
                p.number().to_string(),
                p.variant().to_string(),
                row.get(ps::POS_QUANTITY_KEY)
                    .and_then(Value::as_int)
                    .unwrap_or(1)
                    .max(1),
            )
        })
        .collect()
}

/// Breaks the assembly of entry `entry` down (FUN-022): the entry gives way to one entry per
/// part of the assembly (in `source`), each allowed the entry's number times the part's
/// quantity, with the entry's description, system part and trades; the link to the
/// assembly is lost.
pub fn break_down(source: &Document, entry: &Object) -> Result<Vec<Change>, String> {
    let root = entry.parent.ok_or("The entry has no project")?;
    let number = entry.text(NUMBER_KEY);
    let parts = assembly_parts(source, number, entry.text(VARIANT_KEY));
    if parts.is_empty() {
        return Err(format!("{number} is no assembly"));
    }
    let allowed = entry.get(ALLOWED_KEY).and_then(Value::as_int).unwrap_or(1);
    let mut changes = vec![Change::Remove(entry.id)];
    for (n, v, q) in parts {
        let (_, c) = new_entry(root, &n, &v, allowed * q);
        let Change::Insert(mut o) = c else {
            unreachable!("an insert")
        };
        for key in [DESCRIPTION_KEY, SYSTEM_PART_KEY, TRADE_KEY, SUBTRADE_KEY] {
            if let Some(v) = entry.get(key) {
                o.props.insert_raw(key, 0, v.clone());
            }
        }
        changes.push(Change::Insert(o));
    }
    Ok(changes)
}

/// How many of part `number` the project uses (FUN-022, FUN-024): the quantities of the part
/// references naming it, those inside a module left out.
pub fn used(doc: &Document, number: &str) -> i64 {
    let n = identifying(number);
    doc.of_class(pr::CLASS)
        .filter(|r| identifying(r.text(pr::NUMBER_KEY)) == n)
        .filter(|r| !matches!(r.get(MODULE_KEY), Some(Value::Bool(true))))
        .map(|r| r.get(pr::COUNT_KEY).and_then(Value::as_int).unwrap_or(1))
        .sum()
}

/// A part reference inside a module (FUN-022: not counted).
const MODULE_KEY: &str = "part_ref.part_is_included_in_a_module";

/// The number allowed of part `number` over every entry naming it (FUN-024).
pub fn total_allowed(doc: &Document, number: &str) -> i64 {
    let n = identifying(number);
    doc.of_class(CLASS)
        .filter(|o| identifying(o.text(NUMBER_KEY)) == n)
        .map(|o| o.get(ALLOWED_KEY).and_then(Value::as_int).unwrap_or(0))
        .sum()
}

/// Entry `o`'s derived value `key` (FUN-024).
pub fn derived(doc: &Document, o: &Object, key: &str, slot: u16) -> Option<Value> {
    let number = o.text(NUMBER_KEY);
    match key {
        USED_KEY => Some(Value::Int(used(doc, number))),
        TOTAL_KEY => Some(Value::Int(total_allowed(doc, number))),
        SPARE_KEY => Some(Value::Int(total_allowed(doc, number) - used(doc, number))),
        _ => {
            let (_, pk) = FROM_PART.iter().find(|(k, _)| *k == key)?;
            let part = pr::stored(doc, number, o.text(VARIANT_KEY))?;
            // Indexed part values show their first entry.
            let slot = if slot == 0 && part.props.get(pk, 0).is_none() {
                1
            } else {
                slot
            };
            part.props.get(pk, slot).cloned()
        }
    }
}

/// The entries with a negative spare quantity (FUN-022: the check run reports them), each
/// part number once.
pub fn over_used(doc: &Document) -> Vec<&Object> {
    let mut seen: Vec<String> = Vec::new();
    entries(doc)
        .into_iter()
        .filter(|o| {
            let n = identifying(o.text(NUMBER_KEY));
            if seen.contains(&n) {
                return false;
            }
            seen.push(n.clone());
            total_allowed(doc, &n) < used(doc, &n)
        })
        .collect()
}

/// The list as text (FUN-023 Export): a header, then part number, number allowed and device
/// description per entry, separated by `sep` (`;` for CSV, a tab for text).
pub fn export(doc: &Document, sep: char) -> String {
    let mut rows = vec![vec![
        NUMBER_KEY.to_string(),
        ALLOWED_KEY.to_string(),
        DESCRIPTION_KEY.to_string(),
    ]];
    rows.extend(exported(doc).into_iter().map(|r| r.to_vec()));
    crate::csv::write(&rows, sep)
}

/// The exported fields of every entry (FUN-023 Export, in any format): part number,
/// number allowed and device description.
pub fn exported(doc: &Document) -> Vec<[String; 3]> {
    entries(doc)
        .into_iter()
        .map(|o| {
            [
                o.text(NUMBER_KEY).to_string(),
                o.get(ALLOWED_KEY)
                    .and_then(Value::as_int)
                    .unwrap_or(0)
                    .to_string(),
                o.text(DESCRIPTION_KEY).to_string(),
            ]
        })
        .collect()
}

/// Entries from exported rows (FUN-023 Import): part number, number allowed and device
/// description, appended; the header row and rows without a part number skipped.
pub fn import(root: ObjectId, rows: &[Vec<String>]) -> Vec<Change> {
    rows.iter()
        .filter(|r| {
            r.first()
                .is_some_and(|n| !n.trim().is_empty() && n.trim() != NUMBER_KEY)
        })
        .map(|r| {
            let allowed = r.get(1).and_then(|a| a.trim().parse().ok()).unwrap_or(1);
            let (_, c) = new_entry(root, &r[0], "", allowed);
            let Change::Insert(mut o) = c else {
                unreachable!("an insert")
            };
            if let Some(d) = r.get(2).filter(|d| !d.is_empty()) {
                o.props
                    .insert_raw(DESCRIPTION_KEY, 0, Value::Text(d.clone()));
            }
            Change::Insert(o)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn project() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let id = root.id;
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    fn reference(s: &mut Session, root: ObjectId, number: &str, count: i64) {
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(root);
        let fid = f.id;
        let mut r = Object::new(pr::CLASS);
        r.parent = Some(fid);
        r.props
            .insert_raw(pr::NUMBER_KEY, 0, Value::Text(number.into()));
        r.props.insert_raw(pr::COUNT_KEY, 0, Value::Int(count));
        s.commit_system("ref", vec![Change::Insert(f), Change::Insert(r)])
            .unwrap();
    }

    #[test]
    fn spare_quantity_compares_allowed_with_used() {
        // FUN-022 acceptance: a part allowed twice and used three times shows spare -1 and
        // is reported. FUN-024 acceptance: two entries of one part show equal totals.
        let (mut s, root) = project();
        let (a, c) = new_entry(root, "SIE.3RT", "", 1);
        s.commit("e", vec![c]).unwrap();
        let (b, c) = new_entry(root, "SIE.3RT", "", 1);
        s.commit("e", vec![c]).unwrap();
        for _ in 0..3 {
            reference(&mut s, root, "SIE.3RT", 1);
        }
        let get = |id, k| derived(&s.doc, s.doc.get(id).unwrap(), k, 0);
        assert_eq!(get(a, TOTAL_KEY), Some(Value::Int(2)));
        assert_eq!(get(b, TOTAL_KEY), get(a, TOTAL_KEY));
        assert_eq!(get(a, USED_KEY), Some(Value::Int(3)));
        assert_eq!(get(a, SPARE_KEY), Some(Value::Int(-1)));
        assert_eq!(over_used(&s.doc).len(), 1, "reported once per part");
        // Parts used but not listed are not checked.
        reference(&mut s, root, "OTHER", 5);
        assert_eq!(over_used(&s.doc).len(), 1);
    }

    #[test]
    fn an_assembly_entry_breaks_down_into_its_parts() {
        // FUN-022: an assembly in the list broken down; the entry's allowed number times
        // each part's quantity, its description kept.
        use crate::format::Choice;
        use crate::part_structure::{POS_PART_KEY, POS_QUANTITY_KEY, POSITIONS};
        use crate::parts::{self, RecordType};
        let mut db = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let r = parts::new_database("T");
        let db_root = r.id;
        db.commit_system("db", vec![Change::Insert(r)]).unwrap();
        let mut ids = Vec::new();
        for n in ["ASM", "A", "B"] {
            let (p, c) = parts::new_part(&db.doc, db_root, n, "").unwrap();
            db.commit("p", vec![c]).unwrap();
            ids.push(p);
        }
        db.commit(
            "kind",
            vec![Change::set(
                ids[0],
                parts::RECORD_TYPE_KEY,
                Value::Int(RecordType::Assembly.code()),
            )],
        )
        .unwrap();
        for (n, q) in [("A", 2), ("B", 1)] {
            let (_, c) = POSITIONS.add(
                &db.doc,
                ids[0],
                &[
                    (POS_PART_KEY, Value::Text(n.into())),
                    (POS_QUANTITY_KEY, Value::Int(q)),
                ],
            );
            db.commit("pos", vec![c]).unwrap();
        }
        let (mut s, root) = project();
        let (e, c) = new_entry(root, "ASM", "", 3);
        s.commit("e", vec![c]).unwrap();
        s.commit(
            "d",
            vec![Change::set(e, DESCRIPTION_KEY, Value::Text("Motor".into()))],
        )
        .unwrap();
        let (single, c) = new_entry(root, "A", "", 1);
        s.commit("e", vec![c]).unwrap();
        assert!(break_down(&db.doc, s.doc.get(single).unwrap()).is_err());
        let changes = break_down(&db.doc, s.doc.get(e).unwrap()).unwrap();
        s.commit("break down", changes).unwrap();
        let list: Vec<(String, i64, String)> = entries(&s.doc)
            .into_iter()
            .map(|o| {
                (
                    o.text(NUMBER_KEY).to_string(),
                    o.get(ALLOWED_KEY).and_then(Value::as_int).unwrap(),
                    o.text(DESCRIPTION_KEY).to_string(),
                )
            })
            .collect();
        assert!(list.contains(&("A".into(), 6, "Motor".into())));
        assert!(list.contains(&("B".into(), 3, "Motor".into())));
        assert!(!list.iter().any(|(n, _, _)| n == "ASM"));
    }

    #[test]
    fn export_and_import_append_the_three_fields() {
        // FUN-023 acceptance: export then import duplicates the entries at the end with
        // part number, number allowed and device description.
        let (mut s, root) = project();
        let (a, c) = new_entry(root, "X;1", "", 4);
        s.commit("e", vec![c]).unwrap();
        s.commit(
            "d",
            vec![Change::set(
                a,
                DESCRIPTION_KEY,
                Value::Text("Main switch".into()),
            )],
        )
        .unwrap();
        let text = export(&s.doc, ';');
        let rows = crate::csv::parse(&text);
        s.commit("import", import(root, &rows)).unwrap();
        let all = entries(&s.doc);
        assert_eq!(all.len(), 2);
        for o in all {
            assert_eq!(o.text(NUMBER_KEY), "X;1");
            assert_eq!(o.get(ALLOWED_KEY), Some(&Value::Int(4)));
            assert_eq!(o.text(DESCRIPTION_KEY), "Main switch");
        }
    }
}
