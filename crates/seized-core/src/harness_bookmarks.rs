//! Placement history and bookmarks of harness parts (T10.39; spec HPRJ-029, HPRJ-030).
//!
//! The history is the parts placed in a document during this session, most recent first;
//! it is never saved. Bookmarks are the user's own: whole copies of the parts in a parts
//! database of the user's, so a bookmarked part is placed in any project, whatever library
//! that project uses. Rapid prototypes belong to their project and are neither.

use crate::command::Change;
use crate::harness_hub::PROTOTYPE_KEY;
use crate::harness_library as hl;
use crate::object::{Document, Object, ObjectId};
use crate::parts::{self, Part};
use crate::value::Value;

/// A part placed, bookmarked or to place: number and variant.
pub type PartKey = (String, String);

fn prototype(o: &Object) -> bool {
    o.get(PROTOTYPE_KEY).and_then(Value::as_bool) == Some(true)
}

/// The session's placement history (HPRJ-029), most recent first, each part once.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct History(pub Vec<PartKey>);

impl History {
    /// Notes `part` placed: a rapid prototype is not noted.
    pub fn record(&mut self, part: &Object) {
        if prototype(part) {
            return;
        }
        let key = (
            Part(part).number().to_string(),
            Part(part).variant().to_string(),
        );
        self.0.retain(|k| *k != key);
        self.0.insert(0, key);
    }
}

/// The bookmarked parts (HPRJ-030) of bookmarks database `bookmarks`, by number.
pub fn list(bookmarks: &Document) -> Vec<&Object> {
    let mut v: Vec<&Object> = parts::parts(bookmarks).collect();
    v.sort_by(|a, b| {
        (Part(a).number(), Part(a).variant()).cmp(&(Part(b).number(), Part(b).variant()))
    });
    v
}

/// Add to bookmarks (HPRJ-030): a copy of part `number`/`variant` of `source` (a library, or
/// a project's copy of a placed part) under bookmarks database `root`. A rapid prototype and
/// a part bookmarked already are refused.
pub fn add(
    bookmarks: &Document,
    root: ObjectId,
    source: &Document,
    number: &str,
    variant: &str,
) -> Result<Vec<Change>, String> {
    let part = parts::find(source, number, variant)
        .ok_or_else(|| format!("Part {number} is not in the library"))?;
    if prototype(part) {
        return Err("Rapid prototypes cannot be bookmarked".into());
    }
    if parts::find(bookmarks, number, variant).is_some() {
        return Err(format!("{number} is bookmarked already"));
    }
    let mut out = Vec::new();
    // The part's category comes along: a parts database holds a part only in a category of
    // its tree (HLIB-005). A project's copy has no tree, so it is made from the part.
    let category = part.text(hl::CATEGORY_KEY);
    let mut cats = hl::categories(bookmarks);
    if !category.is_empty()
        && !cats.iter().any(|c| c.key() == category)
        && let Some(item_type) = hl::item_type(part)
    {
        cats.push(hl::Category {
            path: category.split('/').map(str::to_string).collect(),
            item_type,
        });
        out.push(Change::set(
            root,
            hl::CATEGORIES_KEY,
            Value::Text(hl::categories_text(&cats)),
        ));
    }
    out.extend(crate::part_reference::copy_parts_into(
        bookmarks,
        root,
        root,
        source,
        &[(number.to_string(), variant.to_string())],
    )?);
    Ok(out)
}

/// The part a placed object `o` of a harness document is of: its number and variant.
pub fn placed_part(o: &Object) -> Option<PartKey> {
    let number = o.text(crate::harness_doc::PART_KEY);
    (!number.is_empty()).then(|| {
        (
            number.to_string(),
            o.text(crate::harness_doc::VARIANT_KEY).to_string(),
        )
    })
}

/// Delete bookmark (HPRJ-030): bookmarked part `number`/`variant` and everything under it.
pub fn remove(bookmarks: &Document, number: &str, variant: &str) -> Result<Vec<Change>, String> {
    let part = parts::find(bookmarks, number, variant).ok_or("No such bookmark")?;
    Ok(crate::command::remove_subtree(bookmarks, part.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    /// A parts database with parts `numbers`; those starting with P are rapid prototypes.
    fn library(numbers: &[&str]) -> Session {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = parts::new_database("Lib");
        let root_id = root.id;
        let mut cs = vec![Change::Insert(root)];
        for n in numbers {
            let mut p = Object::new(parts::CLASS);
            p.parent = Some(root_id);
            p.props
                .insert_raw(parts::NUMBER_KEY, 0, Value::Text(n.to_string()));
            if n.starts_with('P') {
                p.props.insert_raw(PROTOTYPE_KEY, 0, Value::Bool(true));
            }
            cs.push(Change::Insert(p));
        }
        s.commit("lib", cs).unwrap();
        s
    }

    #[test]
    fn a_bookmarked_part_is_copied_with_its_pins_and_removed_whole() {
        let mut lib = library(&["C-1", "C-2"]);
        let part = parts::find(&lib.doc, "C-1", "").unwrap().id;
        let (_, pin) = crate::harness_pins::add_pin(&lib.doc, part, "1", [0.0; 3], 1.0).unwrap();
        lib.commit("pin", vec![pin]).unwrap();
        let mut marks = library(&[]);
        let root = marks.doc.of_class(parts::DATABASE_CLASS).next().unwrap().id;
        let cs = add(&marks.doc, root, &lib.doc, "C-1", "").unwrap();
        marks.commit("add", cs).unwrap();
        let copy = parts::find(&marks.doc, "C-1", "").unwrap().id;
        assert_eq!(crate::harness_pins::pins(&marks.doc, copy).len(), 1);
        assert!(add(&marks.doc, root, &lib.doc, "C-1", "").is_err());
        assert_eq!(list(&marks.doc).len(), 1);
        let cs = remove(&marks.doc, "C-1", "").unwrap();
        marks.commit("del", cs).unwrap();
        assert!(list(&marks.doc).is_empty());
        assert_eq!(marks.doc.iter().count(), 1);
    }

    #[test]
    fn rapid_prototypes_are_neither_bookmarked_nor_recorded() {
        let lib = library(&["P-1", "C-1"]);
        let marks = library(&[]);
        let root = marks.doc.of_class(parts::DATABASE_CLASS).next().unwrap().id;
        assert!(add(&marks.doc, root, &lib.doc, "P-1", "").is_err());
        let mut h = History::default();
        h.record(parts::find(&lib.doc, "P-1", "").unwrap());
        h.record(parts::find(&lib.doc, "C-1", "").unwrap());
        h.record(parts::find(&lib.doc, "C-1", "").unwrap());
        assert_eq!(h.0, vec![("C-1".to_string(), String::new())]);
    }
}
