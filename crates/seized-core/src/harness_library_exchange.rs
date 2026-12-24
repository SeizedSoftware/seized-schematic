//! Library exchange (T10.16; spec HLIB-002, HLIB-009, HLIB-010): the library export file of
//! a whole library, a category or selected parts with everything under them (pins, numbers,
//! shapes), unsupported parts left out; the import with Overwrite, Keep both or Skip per
//! conflict; and the format version written into libraries and export files.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_library::{self as hl, Category};
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

/// The library format this version writes (HLIB-002). A library or export file of a later
/// format is refused; an earlier one is upgraded.
pub const FORMAT: u32 = 2;
/// The library's format, on its root.
pub const FORMAT_KEY: &str = "parts_db.harness_format";
/// A shared (synchronizable) library (HLIB-008): everyone opens it for writing and parts
/// are locked one by one.
pub const SHARED_KEY: &str = "parts_db.harness_shared";
/// The file extension of library export files.
pub const EXTENSION: &str = "shlx";

/// One object of the export file with everything under it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    /// Its id in the library it comes from, for what refers to it; files written before
    /// this was kept have none.
    #[serde(default)]
    pub id: String,
    pub class: String,
    pub props: Vec<(String, u16, Value)>,
    #[serde(default)]
    pub children: Vec<Node>,
}

/// The library export file (HLIB-010).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportFile {
    pub format: u32,
    /// The category tree of the exported parts, as the library stores it.
    pub categories: String,
    pub parts: Vec<Node>,
}

fn node(doc: &Document, o: &Object) -> Node {
    Node {
        id: o.id.to_string(),
        class: o.class.clone(),
        props: o
            .props
            .iter()
            .map(|(k, s, v)| (k.to_string(), s, v.clone()))
            .collect(),
        children: doc.children(o.id).map(|c| node(doc, c)).collect(),
    }
}

/// What to export (HLIB-010).
#[derive(Debug, Clone, PartialEq)]
pub enum Scope {
    Library,
    /// A category with its subcategories.
    Category(String),
    Parts(Vec<ObjectId>),
}

/// The export file of `scope` (HLIB-010): supported parts only, as saved (no drafts).
pub fn export(doc: &Document, scope: &Scope) -> ExportFile {
    let wanted = |o: &Object| -> bool {
        if hl::item_type(o).is_none() || crate::harness_library_ops::is_draft(o) {
            return false;
        }
        match scope {
            Scope::Library => true,
            Scope::Category(k) => {
                let c = o.text(hl::CATEGORY_KEY);
                c == k || c.starts_with(&format!("{k}/"))
            }
            Scope::Parts(ids) => ids.contains(&o.id),
        }
    };
    let parts: Vec<&Object> = doc.of_class(parts::CLASS).filter(|o| wanted(o)).collect();
    // The categories the parts use, with their parents.
    let used: Vec<&str> = parts.iter().map(|p| p.text(hl::CATEGORY_KEY)).collect();
    let cats: Vec<Category> = hl::categories(doc)
        .into_iter()
        .filter(|c| {
            let k = c.key();
            used.iter()
                .any(|u| *u == k || u.starts_with(&format!("{k}/")))
        })
        .collect();
    ExportFile {
        format: FORMAT,
        categories: hl::categories_text(&cats),
        parts: parts.iter().map(|o| node(doc, o)).collect(),
    }
}

impl ExportFile {
    pub fn write(&self) -> String {
        serde_json::to_string_pretty(self).expect("the export file serializes")
    }

    /// Reads an export file (HLIB-002): a later format is refused.
    pub fn read(text: &str) -> Result<ExportFile, String> {
        let f: ExportFile =
            serde_json::from_str(text).map_err(|e| format!("Not a library export file: {e}"))?;
        if f.format > FORMAT {
            return Err(format!(
                "The export file is of format {}, written by a newer version; this version reads up to {FORMAT}",
                f.format
            ));
        }
        Ok(f)
    }
}

/// How a conflict is resolved (HLIB-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Overwrite,
    KeepBoth,
    Skip,
}

/// The import's result (HLIB-009).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Imported {
    pub created: usize,
    pub overwritten: usize,
    pub kept_both: usize,
    pub skipped: usize,
    pub messages: Vec<String>,
}

fn number_of(n: &Node) -> String {
    prop(n, parts::NUMBER_KEY)
}

fn prop(n: &Node, key: &str) -> String {
    n.props
        .iter()
        .find(|(k, s, _)| k == key && *s == 0)
        .and_then(|(_, _, v)| v.as_text().map(String::from))
        .unwrap_or_default()
}

/// Inserts node `n` with everything under it, what refers to one of them referring to the
/// new object.
fn insert(n: &Node, parent: ObjectId, number: Option<&str>, out: &mut Vec<Change>) {
    let mut copies = HashMap::new();
    let first = out.len();
    insert_tree(n, parent, number, &mut copies, out);
    for c in &mut out[first..] {
        if let Change::Insert(o) = c {
            crate::object::follow_copies(o, &copies);
        }
    }
}

fn insert_tree(
    n: &Node,
    parent: ObjectId,
    number: Option<&str>,
    copies: &mut HashMap<ObjectId, ObjectId>,
    out: &mut Vec<Change>,
) {
    let mut o = Object::new(&n.class);
    o.parent = Some(parent);
    for (k, s, v) in &n.props {
        o.props.insert_raw(k, *s, v.clone());
    }
    if let Some(num) = number {
        o.props
            .insert_raw(parts::NUMBER_KEY, 0, Value::Text(num.to_string()));
    }
    let id = o.id;
    if let Some(old) = ObjectId::parse(&n.id) {
        copies.insert(old, id);
    }
    out.push(Change::Insert(o));
    for c in &n.children {
        insert_tree(c, id, None, copies, out);
    }
}

/// A free number for Keep both (HLIB-009): `X [1]`, `X [2]` …
pub fn indexed_number(doc: &Document, base: &str) -> String {
    let taken = |n: &str| {
        doc.of_class(parts::CLASS)
            .any(|p| parts::Part(p).number() == n)
    };
    (1..)
        .map(|k| format!("{base} [{k}]"))
        .find(|n| !taken(n))
        .expect("a free number")
}

/// Import (HLIB-009): the file's parts with their categories into library `doc`. `resolve`
/// answers each conflict (a part of the same number); Overwrite is offered only when the
/// library holds exactly one variant of the part, else it falls back to `resolve`'s next
/// answer as Keep both.
pub fn import(
    doc: &Document,
    file: &ExportFile,
    resolve: &mut dyn FnMut(&str, bool) -> Resolution,
) -> Result<(Vec<Change>, Imported), String> {
    let root = doc
        .of_class(parts::DATABASE_CLASS)
        .find(|o| o.parent.is_none())
        .ok_or("No library")?;
    let mut out = Vec::new();
    let mut r = Imported::default();
    // The categories: those missing are added; one holding another type is reported and its
    // parts come in without a category.
    let mut cats = hl::categories(doc);
    let mut refused_cats: Vec<String> = Vec::new();
    let theirs: Vec<Category> = serde_json::from_str(&file.categories).unwrap_or_default();
    for c in theirs {
        match cats.iter().find(|x| x.path == c.path) {
            Some(x) if x.item_type != c.item_type => {
                r.messages.push(format!(
                    "Category {} holds {} parts here; its parts come in without a category",
                    c.key(),
                    x.item_type.label()
                ));
                refused_cats.push(c.key());
            }
            Some(_) => {}
            None => {
                let (parent, name) = c.path.split_at(c.path.len() - 1);
                cats = hl::add_category(&cats, parent, &name[0], c.item_type)?;
            }
        }
    }
    out.push(Change::set(
        root.id,
        hl::CATEGORIES_KEY,
        Value::Text(hl::categories_text(&cats)),
    ));
    for n in &file.parts {
        let number = number_of(n);
        let mut node = n.clone();
        if refused_cats.iter().any(|k| prop(n, hl::CATEGORY_KEY) == *k) {
            node.props.retain(|(k, _, _)| k != hl::CATEGORY_KEY);
        }
        let same: Vec<&Object> = doc
            .of_class(parts::CLASS)
            .filter(|p| parts::Part(p).number() == number)
            .collect();
        if same.is_empty() {
            insert(&node, root.id, None, &mut out);
            r.created += 1;
            continue;
        }
        let one_variant = same.len() == 1;
        match resolve(&number, one_variant) {
            Resolution::Overwrite if one_variant => {
                let old = same[0];
                // The old part goes with everything under it, the new one takes its place.
                out.extend(crate::command::remove_subtree(doc, old.id));
                insert(&node, root.id, None, &mut out);
                r.overwritten += 1;
            }
            Resolution::Skip => r.skipped += 1,
            Resolution::KeepBoth | Resolution::Overwrite => {
                let num = indexed_number(doc, &number);
                r.messages.push(format!(
                    "{number} was kept and the imported part added as {num}"
                ));
                insert(&node, root.id, Some(&num), &mut out);
                r.kept_both += 1;
            }
        }
    }
    Ok((out, r))
}

/// The library's format (HLIB-002): its stamp, or the current one for libraries made
/// before formats were stamped.
pub fn format_of(doc: &Document) -> u32 {
    doc.of_class(parts::DATABASE_CLASS)
        .find(|o| o.parent.is_none())
        .and_then(|r| r.get(FORMAT_KEY))
        .and_then(Value::as_int)
        .map_or(FORMAT, |v| v as u32)
}

/// What opening a library of format `found` takes (HLIB-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatCheck {
    Current,
    /// Written by an older version: an irreversible upgrade, after a backup.
    Upgrade,
    /// Written by a newer version: refused.
    TooNew,
}

pub fn check_format(found: u32) -> FormatCheck {
    match found.cmp(&FORMAT) {
        std::cmp::Ordering::Equal => FormatCheck::Current,
        std::cmp::Ordering::Less => FormatCheck::Upgrade,
        std::cmp::Ordering::Greater => FormatCheck::TooNew,
    }
}

/// The upgrade (HLIB-002): the library stamped with the current format. Earlier formats
/// differ only by the stamp so far; later migrations go here.
pub fn upgrade(doc: &Document) -> Result<Vec<Change>, String> {
    let root = doc
        .of_class(parts::DATABASE_CLASS)
        .find(|o| o.parent.is_none())
        .ok_or("No library")?;
    Ok(vec![Change::set(
        root.id,
        FORMAT_KEY,
        Value::Int(i64::from(FORMAT)),
    )])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::harness_library::ItemType;
    use crate::harness_part as hp;

    fn library(cats: &[(&str, ItemType)]) -> (Session, ObjectId) {
        crate::harness_part::test_library::library_named(cats)
    }

    fn connector(s: &mut Session, root: ObjectId, n: &str, cat: &str) -> ObjectId {
        let data = hp::NewItem {
            number: n.into(),
            category: cat.into(),
            ..hp::NewItem::default()
        };
        let (id, c) = hp::new_item(&s.doc, root, ItemType::Connector, &data).unwrap();
        s.commit_system("new", vec![c]).unwrap();
        id
    }

    #[test]
    fn a_copied_or_imported_part_keeps_its_2d_pins_where_they_were_arranged() {
        // HPRT-041: a 2D pin names its 3D pin; a copy names the copied one, else the next
        // edit would make the pins anew where the 3D pins are.
        use crate::harness_points2d as p2;
        let (mut s, root) = library(&[("Connectors", ItemType::Connector)]);
        let c = connector(&mut s, root, "C-1", "Connectors");
        let (_, pin) = crate::harness_pins::add_pin(&s.doc, c, "1", [0.0; 3], 1.0).unwrap();
        s.commit("pin", vec![pin]).unwrap();
        s.commit(
            "window",
            vec![crate::harness_window2d::add_window(&s.doc, c).1],
        )
        .unwrap();
        let pin = p2::points(&s.doc, c)[0].id;
        let to = seized_geom::pt(7.0, 9.0);
        s.commit("move", p2::move_to(&s.doc, pin, to, 0.0).unwrap())
            .unwrap();
        let (copy, cs) = crate::harness_library_ops::copy_part(&s.doc, c).unwrap();
        s.commit("copy", cs).unwrap();
        let (mut other, _) = library(&[("Connectors", ItemType::Connector)]);
        let file = ExportFile::read(&export(&s.doc, &Scope::Library).write()).unwrap();
        let (cs, _) = import(&other.doc, &file, &mut |_, _| Resolution::Skip).unwrap();
        other.commit("import", cs).unwrap();
        let imported = parts::find(&other.doc, "C-1", "").unwrap().id;
        for (s, part) in [(&s, copy), (&other, imported)] {
            assert!(p2::sync(&s.doc, part).is_empty());
            let points = p2::points(&s.doc, part);
            assert!(points.iter().any(|p| p2::placement(p).0 == to));
        }
    }

    #[test]
    fn a_category_exported_and_imported_into_an_empty_library() {
        let (mut a, ra) = library(&[
            ("Connectors", ItemType::Connector),
            ("Other", ItemType::Connector),
        ]);
        for n in ["C-1", "C-2", "C-3"] {
            let id = connector(&mut a, ra, n, "Connectors");
            let (_, g) = crate::harness_pins::add_group(&a.doc, id, None).unwrap();
            a.commit_system("g", g).unwrap();
        }
        connector(&mut a, ra, "O-1", "Other");
        // T10.16 AC: export a category, import it into an empty library: equal counts.
        let f = export(&a.doc, &Scope::Category("Connectors".into()));
        assert_eq!(f.parts.len(), 3);
        let text = f.write();
        let back = ExportFile::read(&text).unwrap();
        let (mut b, _) = library(&[]);
        let (ch, r) = import(&b.doc, &back, &mut |_, _| Resolution::Skip).unwrap();
        b.commit_system("import", ch).unwrap();
        assert_eq!(r.created, 3);
        let count = |s: &Session| s.doc.of_class(parts::CLASS).count();
        assert_eq!(count(&b), 3);
        assert_eq!(hl::categories(&b.doc).len(), 1);
        // The pins came along.
        let pins = |s: &Session| s.doc.of_class(crate::harness_pins::PIN_CLASS).count();
        assert_eq!(pins(&b), 3);
        // T10.16 AC: Keep both adds a part with a bracketed index.
        let (ch, r) = import(&b.doc, &back, &mut |_, _| Resolution::KeepBoth).unwrap();
        b.commit_system("again", ch).unwrap();
        assert_eq!(r.kept_both, 3);
        assert!(
            b.doc
                .of_class(parts::CLASS)
                .any(|p| parts::Part(p).number() == "C-1 [1]")
        );
        // Overwrite replaces the one variant; Skip leaves it.
        let (ch, r) = import(&b.doc, &back, &mut |_, _| Resolution::Overwrite).unwrap();
        b.commit_system("over", ch).unwrap();
        assert_eq!(r.overwritten, 3);
        assert_eq!(count(&b), 6);
    }

    #[test]
    fn formats_newer_are_refused_older_upgraded() {
        assert_eq!(check_format(FORMAT), FormatCheck::Current);
        assert_eq!(check_format(FORMAT - 1), FormatCheck::Upgrade);
        assert_eq!(check_format(FORMAT + 1), FormatCheck::TooNew);
        let mut f = ExportFile {
            format: FORMAT + 1,
            categories: String::new(),
            parts: Vec::new(),
        };
        assert!(ExportFile::read(&f.write()).is_err());
        f.format = FORMAT - 1;
        assert!(ExportFile::read(&f.write()).is_ok());
        let (mut s, root) = library(&[]);
        assert_eq!(format_of(&s.doc), FORMAT);
        s.commit_system("old", vec![Change::set(root, FORMAT_KEY, Value::Int(1))])
            .unwrap();
        assert_eq!(check_format(format_of(&s.doc)), FormatCheck::Upgrade);
        let ch = upgrade(&s.doc).unwrap();
        s.commit_system("up", ch).unwrap();
        assert_eq!(format_of(&s.doc), FORMAT);
    }
}
