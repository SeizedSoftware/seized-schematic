//! Library actions (T10.14; spec HLIB-011, HLIB-012, HLIB-032, HLIB-033, HLIB-034): drafts
//! (new parts not saved yet) and Save with its validity tree; Copy, Delete (never an open
//! part), Change category and one value for several parts; the parts list's visible
//! properties per type and its text for the clipboard; statistics over saved parts; and the
//! batch action raising every part's revision.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_part as hp;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::{DisplayFormat, Value};

/// A part created and not saved yet (HLIB-012: statistics count saved changes only).
pub const DRAFT_KEY: &str = "part.harness_draft";
/// The visible properties of the parts list, per type: `type: key,key` per line (HLIB-033).
pub const COLUMNS_KEY: &str = "parts_db.harness_columns";

pub fn is_draft(o: &Object) -> bool {
    o.get(DRAFT_KEY).and_then(Value::as_bool) == Some(true)
}

/// The library's parts.
fn all_parts(doc: &Document) -> impl Iterator<Item = &Object> {
    doc.of_class(parts::CLASS)
}

/// A free part number from `base` with the "Copy" addition (HLIB-034): `X Copy`, `X Copy 2`.
pub fn copy_number(doc: &Document, base: &str) -> String {
    let taken = |n: &str| all_parts(doc).any(|p| parts::Part(p).number() == n);
    let first = format!("{base} Copy");
    if !taken(&first) {
        return first;
    }
    (2..)
        .map(|k| format!("{base} Copy {k}"))
        .find(|n| !taken(n))
        .expect("a free number")
}

/// Copy (HLIB-034): part `id` with everything under it, numbered with "Copy", a draft
/// opened for editing.
pub fn copy_part(doc: &Document, id: ObjectId) -> Result<(ObjectId, Vec<Change>), String> {
    let o = doc.get(id).ok_or("No such part")?;
    let number = copy_number(doc, parts::Part(o).number());
    let mut copies = doc.copy_subtree(id, o.parent);
    let top = &mut copies[0];
    top.props
        .insert_raw(parts::NUMBER_KEY, 0, Value::Text(number));
    top.props.insert_raw(DRAFT_KEY, 0, Value::Bool(true));
    let new_id = top.id;
    let out = copies.into_iter().map(Change::Insert).collect();
    Ok((new_id, out))
}

/// Delete (HLIB-034): the parts with everything under them; refused while one is open.
pub fn delete_parts(
    doc: &Document,
    ids: &[ObjectId],
    open: &[ObjectId],
) -> Result<Vec<Change>, String> {
    if let Some(o) = ids
        .iter()
        .find(|i| open.contains(i))
        .and_then(|i| doc.get(*i))
    {
        return Err(format!(
            "{} is open; close it before deleting it",
            parts::Part(o).number()
        ));
    }
    let mut out = Vec::new();
    for id in ids {
        out.extend(crate::command::remove_subtree(doc, *id));
    }
    Ok(out)
}

/// The compatibility families of HLIB-030: within one, a part keeps its type-specific data
/// when it changes type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Special,
    Connectable,
    TwoD,
    Protection,
    Assembly,
    Part,
    /// A type that is a family of its own.
    Own(ItemType),
}

/// Type `t`'s compatibility family (HLIB-030).
pub fn family(t: ItemType) -> Family {
    use ItemType::*;
    match t {
        _ if t.is_special_component() => Family::Special,
        Assembly | Device => Family::Assembly,
        _ if t.is_connectable() => Family::Connectable,
        DrawingBorder | DrawingHeader | Nail | Symbol2d | WireSymbol => Family::TwoD,
        _ if crate::harness_protection::is_protection(t) => Family::Protection,
        Part | ConnectorHousing | Backshell | HookUp | LockSystem => Family::Part,
        _ => Family::Own(t),
    }
}

/// The child objects that carry a type's own data: 2D and 3D windows, pins and a cable's
/// content. Leaving the family, a part loses them.
const TYPE_DATA: [&str; 4] = [
    crate::harness_window2d::WINDOW_CLASS,
    crate::harness_window3d::CLASS,
    crate::harness_pins::PIN_CLASS,
    crate::harness_cable::NODE_CLASS,
];

/// Change category (HLIB-033, HLIB-030): every part to category `key`. A part of another
/// type takes the category's type and its classification (HLIB-026); within its
/// compatibility family it keeps its windows, pins, content and the special properties both
/// types have, across families it loses them. Global properties, additional information
/// and accessories always stay.
pub fn change_category(doc: &Document, ids: &[ObjectId], key: &str) -> Result<Vec<Change>, String> {
    let cats = hl::categories(doc);
    let cat = cats
        .iter()
        .find(|c| c.key() == key)
        .ok_or("There is no such category")?;
    let new = cat.item_type;
    let mut out = Vec::new();
    for id in ids {
        let o = doc.get(*id).ok_or("No such part")?;
        out.push(Change::set(*id, hl::CATEGORY_KEY, Value::Text(key.into())));
        let Some(old) = hl::item_type(o).filter(|t| *t != new) else {
            continue;
        };
        let (g, p, sub) = new.default_classification();
        for (k, v) in [
            (hl::TYPE_KEY, new.key()),
            (parts::GENERIC_GROUP_KEY, g),
            (parts::GROUP_KEY, p),
            (parts::SUBGROUP_KEY, sub),
        ] {
            out.push(Change::set(*id, k, Value::Text(v.into())));
        }
        let keep = crate::harness_special::fields(new);
        for k in crate::harness_special::fields(old) {
            if !keep.contains(k) && o.get(k).is_some() {
                out.push(Change::SetProp {
                    id: *id,
                    key: (*k).to_string(),
                    slot: 0,
                    value: None,
                });
            }
        }
        if family(old) != family(new) {
            for c in doc
                .children(*id)
                .filter(|c| TYPE_DATA.contains(&c.class.as_str()))
            {
                out.extend(crate::command::remove_subtree(doc, c.id));
            }
        }
    }
    Ok(out)
}

/// Files the parts without a category under their type and supplier (HLIB-023), the
/// manufacturer where no supplier is given, else directly under their type; the categories
/// missing for that are made. How many parts were filed and the changes. A name another
/// type's category has is left alone, and so are its parts.
pub fn file_parts(doc: &Document) -> (usize, Vec<Change>) {
    use crate::harness_part::{NumberType, external_numbers};
    let Some(root) = doc.of_class(parts::DATABASE_CLASS).next() else {
        return (0, Vec::new());
    };
    let before = hl::categories(doc);
    let mut cats = before.clone();
    let mut out = Vec::new();
    for o in parts::parts(doc).filter(|o| o.text(hl::CATEGORY_KEY).is_empty()) {
        let Some(t) = hl::item_type(o) else { continue };
        let company = |k: NumberType| {
            external_numbers(doc, o.id)
                .into_iter()
                .find(|n| n.kind == k && !n.company.trim().is_empty())
                .map(|n| n.company)
        };
        let company = company(NumberType::Supplier)
            .or_else(|| company(NumberType::Manufacturer))
            .unwrap_or_else(|| o.text("part.manufacturer").to_string())
            // A slash separates the levels of a path.
            .replace('/', "-");
        let mut path = Vec::new();
        for name in [t.label(), company.trim()] {
            if name.is_empty() {
                continue;
            }
            let mut below = path.clone();
            below.push(name.to_string());
            match cats.iter().find(|c| c.path == below) {
                Some(c) if c.item_type != t => break,
                Some(_) => {}
                None => match hl::add_category(&cats, &path, name, t) {
                    Ok(c) => cats = c,
                    Err(_) => break,
                },
            }
            path = below;
        }
        if !path.is_empty() {
            let key = Value::Text(path.join("/"));
            out.push(Change::set(o.id, hl::CATEGORY_KEY, key));
        }
    }
    let n = out.len();
    if cats != before {
        // The categories first: a part is checked against the tree.
        let text = Value::Text(hl::categories_text(&cats));
        out.insert(0, Change::set(root.id, hl::CATEGORIES_KEY, text));
    }
    (n, out)
}

/// Delete category (HLIB-033): `key` and its sub-categories leave the tree. Refused while one
/// of them holds parts, naming how many.
pub fn delete_category(doc: &Document, key: &str) -> Result<Vec<Change>, String> {
    let cats = hl::categories(doc);
    let path: Vec<String> = key.split('/').map(String::from).collect();
    let (gone, kept): (Vec<_>, Vec<_>) = cats.into_iter().partition(|c| c.path.starts_with(&path));
    if gone.is_empty() {
        return Err("There is no such category".into());
    }
    let keys: Vec<String> = gone.iter().map(hl::Category::key).collect();
    let n = all_parts(doc)
        .filter(|p| keys.iter().any(|k| k == p.text(hl::CATEGORY_KEY)))
        .count();
    if n > 0 {
        return Err(format!(
            "Category {key} holds {n} parts; move or delete them first"
        ));
    }
    let root = doc
        .of_class(parts::DATABASE_CLASS)
        .next()
        .ok_or("No library")?;
    Ok(vec![Change::set(
        root.id,
        hl::CATEGORIES_KEY,
        Value::Text(hl::categories_text(&kept)),
    )])
}

/// How a part is shown in the lists, by its state (the spec's part display colours).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListState {
    Normal,
    /// Another user has it open: blue.
    Locked,
    /// It has an error and cannot be placed: red.
    Invalid,
    /// Its library is synchronized and the part was changed since: grey.
    Waiting,
    /// The harness library does not support it, so it is read-only: orange.
    Unsupported,
}

/// Part `o`'s state for the lists; `locked` and `waiting` name the parts other users hold and
/// those the synchronizer has yet to take over.
pub fn list_state(
    doc: &Document,
    o: &Object,
    locked: &[ObjectId],
    waiting: &[ObjectId],
) -> ListState {
    if locked.contains(&o.id) {
        ListState::Locked
    } else if hl::item_type(o).is_none() {
        ListState::Unsupported
    } else if issues(doc, o).iter().any(|i| i.error) {
        ListState::Invalid
    } else if waiting.contains(&o.id) {
        ListState::Waiting
    } else {
        ListState::Normal
    }
}

/// The visible properties `keys` with `key` moved one place left (`-1`) or right (`1`)
/// (HLIB-033: the Move buttons).
pub fn move_column(keys: &[String], key: &str, by: isize) -> Vec<String> {
    let mut out = keys.to_vec();
    if let Some(k) = out.iter().position(|x| x == key) {
        let to = k.saturating_add_signed(by).min(out.len() - 1);
        out.swap(k, to);
    }
    out
}

/// Accept value (HLIB-033): property `key` of every part set to `value`.
pub fn set_all(ids: &[ObjectId], key: &str, value: Value) -> Vec<Change> {
    ids.iter()
        .map(|id| Change::set(*id, key, value.clone()))
        .collect()
}

/// One issue of the Save changes dialog's validity tree (HLIB-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub error: bool,
    pub text: String,
}

/// Part `o`'s issues: the type's mandatory properties and rules (errors), and warnings.
pub fn issues(doc: &Document, o: &Object) -> Vec<Issue> {
    let mut out: Vec<Issue> = hp::problems(doc, o)
        .into_iter()
        .map(|p| Issue {
            error: p.error,
            text: p.text,
        })
        .collect();
    // HPRT-030: a cable tie is not saved without its mandatory data.
    out.extend(
        crate::harness_special::missing(o)
            .into_iter()
            .map(|text| Issue { error: true, text }),
    );
    // HPRT-009: every pin of a part with function definitions is in one of them.
    let unassigned = crate::harness_functions::unassigned(doc, o.id);
    if !unassigned.is_empty() {
        let names: Vec<String> = unassigned
            .iter()
            .map(|p| {
                let t = hl::item_type(o).unwrap_or(hl::ItemType::ConnectableObject);
                match crate::harness_pins::full_name(t, p) {
                    n if n.is_empty() => p.text(crate::harness_pins::DESIGNATION_KEY).to_string(),
                    n => n,
                }
            })
            .collect();
        out.push(Issue {
            error: true,
            text: format!(
                "Pins not assigned to a function definition: {}",
                names.join(", ")
            ),
        });
    }
    if o.get("part.description").is_none() {
        out.push(Issue {
            error: false,
            text: "The part has no description".into(),
        });
    }
    out
}

/// Whether a part with `issues` may be saved (HLIB-033): never with an error; with warnings
/// only when Save invalid parts is on.
pub fn savable(issues: &[Issue], save_invalid: bool) -> bool {
    !issues.iter().any(|i| i.error) && (save_invalid || issues.is_empty())
}

/// Save (HLIB-033): the drafts among `ids` that may be saved stop being drafts; the others
/// with their reasons.
pub fn save(
    doc: &Document,
    ids: &[ObjectId],
    save_invalid: bool,
) -> (Vec<Change>, Vec<(ObjectId, Vec<Issue>)>) {
    let mut out = Vec::new();
    let mut refused = Vec::new();
    for id in ids {
        let Some(o) = doc.get(*id) else { continue };
        let is = issues(doc, o);
        if savable(&is, save_invalid) {
            if is_draft(o) {
                out.push(Change::SetProp {
                    id: *id,
                    key: DRAFT_KEY.into(),
                    slot: 0,
                    value: None,
                });
            }
        } else {
            refused.push((*id, is));
        }
    }
    (out, refused)
}

/// Library statistics (HLIB-012): saved parts per category, and the totals.
#[derive(Debug, Clone, PartialEq)]
pub struct Statistics {
    pub per_category: Vec<(String, usize)>,
    pub total: usize,
}

pub fn statistics(doc: &Document) -> Statistics {
    let mut m: BTreeMap<String, usize> = BTreeMap::new();
    let mut total = 0;
    for p in all_parts(doc).filter(|p| !is_draft(p) && hl::item_type(p).is_some()) {
        *m.entry(p.text(hl::CATEGORY_KEY).to_string()).or_default() += 1;
        total += 1;
    }
    Statistics {
        per_category: m.into_iter().collect(),
        total,
    }
}

/// The batch action Increment part version (HLIB-032): every saved part's revision + 1.
pub fn increment_revisions(doc: &Document) -> Vec<Change> {
    all_parts(doc)
        .filter(|p| hl::item_type(p).is_some() && !is_draft(p))
        .map(|p| {
            let r = p
                .get(hp::REVISION_KEY)
                .and_then(|v| {
                    v.as_int()
                        .or_else(|| v.as_text().and_then(|t| t.trim().parse().ok()))
                })
                .unwrap_or(0);
            Change::set(p.id, hp::REVISION_KEY, Value::Int(r + 1))
        })
        .collect()
}

/// The default visible properties of a type's parts list.
pub fn default_columns(_t: ItemType) -> Vec<String> {
    [
        parts::NUMBER_KEY,
        "part.description",
        hp::STATUS_KEY,
        hl::CATEGORY_KEY,
    ]
    .map(String::from)
    .to_vec()
}

/// The visible properties of type `t` in library `doc` (HLIB-033: per type).
pub fn columns(doc: &Document, t: ItemType) -> Vec<String> {
    let root = doc.of_class(parts::DATABASE_CLASS).next();
    root.and_then(|r| {
        r.text(COLUMNS_KEY).lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            (k.trim() == t.key()).then(|| {
                v.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
        })
    })
    .unwrap_or_else(|| default_columns(t))
}

/// The change storing type `t`'s visible properties (HLIB-033: Select visible properties).
pub fn set_columns(doc: &Document, t: ItemType, keys: &[String]) -> Result<Change, String> {
    let root = doc
        .of_class(parts::DATABASE_CLASS)
        .next()
        .ok_or("No library")?;
    let mut lines: Vec<String> = root
        .text(COLUMNS_KEY)
        .lines()
        .filter(|l| l.split_once(':').is_some_and(|(k, _)| k.trim() != t.key()))
        .map(String::from)
        .collect();
    lines.push(format!("{}: {}", t.key(), keys.join(",")));
    Ok(Change::set(
        root.id,
        COLUMNS_KEY,
        Value::Text(lines.join("\n")),
    ))
}

/// A part's cell for property `key` as the list shows it; the status by its name.
pub fn cell(o: &Object, key: &str, fmt: &DisplayFormat) -> String {
    if key == crate::harness_part::STATUS_KEY {
        return crate::harness_part::status(o).label().to_string();
    }
    o.get(key).map(|v| v.display(fmt)).unwrap_or_default()
}

/// Ctrl+C (HLIB-033): the visible rows and columns as tab-separated text, the captions
/// first.
pub fn copy_text(
    doc: &Document,
    ids: &[ObjectId],
    columns: &[(String, String)],
    fmt: &DisplayFormat,
) -> String {
    let mut lines = vec![
        columns
            .iter()
            .map(|c| c.1.as_str())
            .collect::<Vec<_>>()
            .join("\t"),
    ];
    for id in ids {
        if let Some(o) = doc.get(*id) {
            lines.push(
                columns
                    .iter()
                    .map(|(k, _)| cell(o, k, fmt).replace(['\t', '\n'], " "))
                    .collect::<Vec<_>>()
                    .join("\t"),
            );
        }
    }
    lines.join("\n")
}

/// Ctrl+F (HLIB-033): the parts whose visible cells contain `text`, case ignored.
pub fn find(
    doc: &Document,
    ids: &[ObjectId],
    columns: &[String],
    text: &str,
    fmt: &DisplayFormat,
) -> Vec<ObjectId> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return ids.to_vec();
    }
    ids.iter()
        .copied()
        .filter(|id| {
            doc.get(*id).is_some_and(|o| {
                columns
                    .iter()
                    .any(|k| cell(o, k, fmt).to_lowercase().contains(&t))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::value::Lang;

    fn library() -> (Session, ObjectId) {
        crate::harness_part::test_library::library_named(&[
            ("Connectors", ItemType::Connector),
            ("Shells", ItemType::Backshell),
        ])
    }

    fn connector(s: &mut Session, root: ObjectId, n: &str) -> ObjectId {
        let data = hp::NewItem {
            number: n.into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let (id, c) = hp::new_item(&s.doc, root, ItemType::Connector, &data).unwrap();
        s.commit("new", vec![c]).unwrap();
        id
    }

    #[test]
    fn copy_delete_and_change_category() {
        let (mut s, root) = library();
        let a = connector(&mut s, root, "C-1");
        let pins = crate::harness_pins::add_group(&s.doc, a, None).unwrap().1;
        s.commit("pins", pins).unwrap();
        // T10.14 AC: a copied part is named with "Copy", with its pins.
        let (c, ch) = copy_part(&s.doc, a).unwrap();
        s.commit("copy", ch).unwrap();
        let o = s.doc.get(c).unwrap();
        assert_eq!(parts::Part(o).number(), "C-1 Copy");
        assert!(is_draft(o));
        assert_eq!(s.doc.children(c).count(), s.doc.children(a).count());
        let (c2, ch) = copy_part(&s.doc, a).unwrap();
        s.commit("copy", ch).unwrap();
        assert_eq!(parts::Part(s.doc.get(c2).unwrap()).number(), "C-1 Copy 2");
        // T10.14 AC: deleting an open part is refused.
        assert!(delete_parts(&s.doc, &[c], &[c]).is_err());
        let ch = delete_parts(&s.doc, &[c2], &[c]).unwrap();
        s.commit("del", ch).unwrap();
        assert!(s.doc.get(c2).is_none());
        assert!(change_category(&s.doc, &[a], "Connectors").is_ok());
        assert!(change_category(&s.doc, &[a], "Nowhere").is_err());
        // HLIB-030 AC: within the connectable family a part keeps its pins (a motor made a
        // PLC keeps its 3D model); into another family it loses them (to a loom).
        let mut cats = hl::categories(&s.doc);
        for (n, t) in [("PLCs", ItemType::Plc), ("Looms", ItemType::Loom)] {
            cats = hl::add_category(&cats, &[], n, t).unwrap();
        }
        let c = Change::set(
            root,
            hl::CATEGORIES_KEY,
            Value::Text(hl::categories_text(&cats)),
        );
        s.commit("cats", vec![c]).unwrap();
        let removes = |cs: &[Change]| cs.iter().filter(|c| matches!(c, Change::Remove(_))).count();
        let to_plc = change_category(&s.doc, &[a], "PLCs").unwrap();
        assert_eq!(removes(&to_plc), 0);
        assert!(to_plc.contains(&Change::set(
            a,
            hl::TYPE_KEY,
            Value::Text(ItemType::Plc.key().into())
        )));
        let to_loom = change_category(&s.doc, &[a], "Looms").unwrap();
        assert_eq!(removes(&to_loom), s.doc.subtree(a).len() - 1);
        assert_eq!(family(ItemType::Motor), family(ItemType::Plc));
        assert_ne!(family(ItemType::Motor), family(ItemType::Loom));
        assert_eq!(family(ItemType::Fuse), Family::Special);
    }

    #[test]
    fn one_value_for_three_parts_statistics_and_revisions() {
        let (mut s, root) = library();
        let ids: Vec<ObjectId> = ["A", "B", "C"]
            .iter()
            .map(|n| connector(&mut s, root, n))
            .collect();
        // T10.14 AC: the status changed once updates all three.
        let ch = set_all(&ids, hp::STATUS_KEY, Value::Text("released".into()));
        s.commit("status", ch).unwrap();
        assert!(
            ids.iter()
                .all(|i| s.doc.get(*i).unwrap().text(hp::STATUS_KEY) == "released")
        );
        // T10.14 AC: an unsaved part is not counted.
        let (d, ch) = copy_part(&s.doc, ids[0]).unwrap();
        s.commit("copy", ch).unwrap();
        let st = statistics(&s.doc);
        assert_eq!(st.total, 3);
        assert_eq!(st.per_category, vec![("Connectors".to_string(), 3)]);
        let (ch, refused) = save(&s.doc, &[d], false);
        // Without a description the copy has a warning: not saved unless allowed.
        assert!(ch.is_empty() && refused.len() == 1 && !refused[0].1[0].error);
        let (ch, refused) = save(&s.doc, &[d], true);
        assert!(refused.is_empty());
        s.commit("save", ch).unwrap();
        assert_eq!(statistics(&s.doc).total, 4);
        // T10.14 AC: the batch action raises every revision by one.
        let ch = increment_revisions(&s.doc);
        s.commit("rev", ch).unwrap();
        let ch = increment_revisions(&s.doc);
        s.commit("rev", ch).unwrap();
        assert!(ids.iter().all(|i| {
            s.doc
                .get(*i)
                .unwrap()
                .get(hp::REVISION_KEY)
                .and_then(Value::as_int)
                == Some(2)
        }));
    }

    #[test]
    fn visible_columns_copy_and_find() {
        let (mut s, root) = library();
        let a = connector(&mut s, root, "C-10");
        let b = connector(&mut s, root, "D-20");
        assert_eq!(columns(&s.doc, ItemType::Connector).len(), 4);
        let c = set_columns(
            &s.doc,
            ItemType::Connector,
            &[parts::NUMBER_KEY.to_string(), hp::STATUS_KEY.to_string()],
        )
        .unwrap();
        s.commit("cols", vec![c]).unwrap();
        let cols = columns(&s.doc, ItemType::Connector);
        assert_eq!(cols.len(), 2);
        assert_eq!(columns(&s.doc, ItemType::Backshell).len(), 4);
        let fmt = DisplayFormat::new(Lang::new("en"), Lang::new("en"));
        let named: Vec<(String, String)> = cols.iter().map(|k| (k.clone(), k.clone())).collect();
        let text = copy_text(&s.doc, &[a, b], &named, &fmt);
        assert_eq!(text.lines().count(), 3);
        assert!(text.lines().nth(1).unwrap().starts_with("C-10\t"));
        assert_eq!(find(&s.doc, &[a, b], &cols, "d-2", &fmt), vec![b]);
    }

    #[test]
    fn a_category_with_parts_stays_and_an_empty_one_goes() {
        // HLIB-033.
        let (mut s, root) = library();
        connector(&mut s, root, "C-1");
        assert!(delete_category(&s.doc, "Connectors").is_err());
        assert!(delete_category(&s.doc, "Nothing").is_err());
        let c = delete_category(&s.doc, "Shells").unwrap();
        s.commit("delete", c).unwrap();
        let keys: Vec<String> = hl::categories(&s.doc)
            .iter()
            .map(hl::Category::key)
            .collect();
        assert_eq!(keys, ["Connectors"]);
    }

    #[test]
    fn list_states_and_column_order() {
        let (mut s, root) = library();
        let c = connector(&mut s, root, "C-1");
        let o = s.doc.get(c).unwrap();
        assert_eq!(list_state(&s.doc, o, &[c], &[c]), ListState::Locked);
        assert_eq!(list_state(&s.doc, o, &[], &[c]), ListState::Waiting);
        assert_eq!(list_state(&s.doc, o, &[], &[]), ListState::Normal);
        let mut bad = o.clone();
        bad.props.remove(hl::CATEGORY_KEY, 0);
        assert_eq!(list_state(&s.doc, &bad, &[], &[c]), ListState::Invalid);
        let keys = ["a", "b", "c"].map(String::from);
        assert_eq!(move_column(&keys, "a", 1), ["b", "a", "c"]);
        assert_eq!(move_column(&keys, "a", -1), keys);
        assert_eq!(move_column(&keys, "c", 1), keys);
    }
}
