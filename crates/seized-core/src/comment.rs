//! Review comments (spec PRJ-069…075): texts, rectangles and polygons on pages, or text
//! comments not yet placed, with a status, replies and a history of their changes.
//!
//! A comment is an object of [`CLASS`]. On a page it is an element there, with its geometry:
//! an insertion point for a text comment, a closed polyline for a rectangle or polygon.
//! Unplaced text comments lie under the project root, without geometry. Replies and the
//! history rows are its children. The history is written by the session's commit stage
//! ([`record_history`]): every change of a comment's text, status or replies adds a row
//! naming who changed what, and when.

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::{MlText, Value};
use seized_geom::{Point, Shape};

pub const CLASS: &str = "comment";
pub const REPLY_CLASS: &str = "comment_reply";
pub const HISTORY_CLASS: &str = "comment_change";

pub const KIND_KEY: &str = "comment_kind";
/// The comment or reply text: multilingual and translated with free texts (PRJ-069).
pub const TEXT_KEY: &str = "comment_text";
pub const AUTHOR_KEY: &str = "comment_author";
pub const CREATED_KEY: &str = "comment_created";
pub const MODIFIED_KEY: &str = "comment_modified";
pub const STATUS_KEY: &str = "comment_status";
/// Imported from a reviewed PDF (PRJ-072): on the layer of PDF comments.
pub const FROM_PDF_KEY: &str = "comment_from_pdf";
/// A rectangle or polygon drawn with a cloud line (PRJ-070).
pub const CLOUD_KEY: &str = "comment_cloud";
/// The annotation an imported comment came from (PRJ-072): importing it again overwrites it.
pub const PDF_ID_KEY: &str = "comment_pdf_id";

/// History rows (PRJ-075): what happened, by whom, when, to which property, from and to.
pub const CHANGE_KIND_KEY: &str = "change_kind";
pub const CHANGE_USER_KEY: &str = "change_user";
pub const CHANGE_DATE_KEY: &str = "change_date";
pub const CHANGE_PROPERTY_KEY: &str = "change_property";
pub const CHANGE_OLD_KEY: &str = "change_old";
pub const CHANGE_NEW_KEY: &str = "change_new";

crate::format::choice_enum!(
    /// The form of a comment (PRJ-070).
    Kind {
        Text = 0 => "Text",
        Rectangle = 1 => "Rectangle",
        Polygon = 2 => "Polygon",
    }
);

crate::format::choice_enum!(
    /// What a history row records (PRJ-075).
    ChangeKind {
        New = 1 => "New",
        Deleted = 2 => "Deleted",
        Changed = 3 => "Changed",
    }
);

/// The review states (PRJ-075), as PDF viewers name them.
pub const STATUSES: [&str; 5] = ["None", "Accepted", "Rejected", "Cancelled", "Completed"];

pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

pub fn kind(o: &Object) -> Kind {
    o.get(KIND_KEY)
        .and_then(Value::as_int)
        .map_or(Kind::Text, Kind::from_code)
}

/// The page a comment is placed on; `None` while it is unplaced (PRJ-071).
pub fn page_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    o.parent
        .filter(|p| doc.get(*p).is_some_and(|p| p.class == class::PAGE))
}

/// A new comment under `parent` (a page, or the project root while unplaced) written by
/// `author` at `now`; `shape` is its geometry on a page.
pub fn new(
    parent: ObjectId,
    kind: Kind,
    text: MlText,
    author: &str,
    now: i64,
    shape: Option<Shape>,
) -> (ObjectId, Change) {
    let mut o = Object::new(CLASS);
    o.parent = Some(parent);
    o.props.insert_raw(KIND_KEY, 0, Value::Int(kind.code()));
    o.props.insert_raw(TEXT_KEY, 0, Value::MlText(text));
    o.props
        .insert_raw(AUTHOR_KEY, 0, Value::Text(author.into()));
    o.props.insert_raw(CREATED_KEY, 0, Value::DateTime(now));
    o.props.insert_raw(MODIFIED_KEY, 0, Value::DateTime(now));
    if let Some(s) = shape {
        o.props
            .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(s));
    }
    (o.id, Change::Insert(o))
}

/// A new reply to comment `comment` (PRJ-075).
pub fn new_reply(comment: ObjectId, text: MlText, author: &str, now: i64) -> (ObjectId, Change) {
    let mut o = Object::new(REPLY_CLASS);
    o.parent = Some(comment);
    o.props.insert_raw(TEXT_KEY, 0, Value::MlText(text));
    o.props
        .insert_raw(AUTHOR_KEY, 0, Value::Text(author.into()));
    o.props.insert_raw(MODIFIED_KEY, 0, Value::DateTime(now));
    (o.id, Change::Insert(o))
}

/// The closed polyline of a rectangle comment from `a` to `b` (PRJ-070).
pub fn rectangle(a: Point, b: Point) -> Shape {
    Shape::Polyline {
        points: vec![
            Point::new(a.x, a.y),
            Point::new(b.x, a.y),
            Point::new(b.x, b.y),
            Point::new(a.x, b.y),
        ],
        bulges: Vec::new(),
        closed: true,
    }
}

/// Places unplaced text comment `id` on `page` at `at` (PRJ-071).
pub fn place(id: ObjectId, page: ObjectId, at: Point) -> Vec<Change> {
    vec![
        Change::SetParent {
            id,
            parent: Some(page),
        },
        Change::set(
            id,
            crate::graphics::GEOMETRY_KEY,
            Value::Shape(Shape::Point { at }),
        ),
    ]
}

/// Deletes the placement of text comment `o` (PRJ-071): it returns under the project `root`.
/// Rectangles and polygons only exist placed: refused.
pub fn unplace(o: &Object, root: ObjectId) -> Result<Vec<Change>, String> {
    if kind(o) != Kind::Text {
        return Err("A rectangle or polygon comment cannot be unplaced".into());
    }
    Ok(vec![
        Change::SetParent {
            id: o.id,
            parent: Some(root),
        },
        Change::SetProp {
            id: o.id,
            key: crate::graphics::GEOMETRY_KEY.into(),
            slot: 0,
            value: None,
        },
    ])
}

/// Every comment of `doc`, placed and unplaced.
pub fn comments(doc: &Document) -> Vec<&Object> {
    doc.of_class(CLASS).collect()
}

/// The replies of comment `id`, oldest first.
pub fn replies(doc: &Document, id: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(id)
        .filter(|o| o.class == REPLY_CLASS)
        .collect();
    v.sort_by_key(|o| (date(o, MODIFIED_KEY), o.id));
    v
}

/// The history of comment `id`, newest first (PRJ-075).
pub fn history(doc: &Document, id: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(id)
        .filter(|o| o.class == HISTORY_CLASS)
        .collect();
    v.sort_by_key(|o| {
        (
            std::cmp::Reverse(date(o, CHANGE_DATE_KEY)),
            std::cmp::Reverse(o.id),
        )
    });
    v
}

/// The date `key` of `o` (seconds), 0 without one.
pub fn date(o: &Object, key: &str) -> i64 {
    match o.get(key) {
        Some(Value::DateTime(d)) => *d,
        _ => 0,
    }
}

/// The changes deleting `ids` with their replies and history (PRJ-073).
pub fn delete(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    let mut out = Vec::new();
    for id in ids {
        if !doc.get(*id).is_some_and(is) {
            continue;
        }
        out.extend(crate::command::remove_subtree(doc, *id));
    }
    out
}

/// The text of `v` for the history: a multilingual text in its first language.
fn shown(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::MlText(m) => m.0.values().next().cloned(),
        Value::Text(t) => Some(t.clone()),
        other => Some(format!("{other:?}")),
    }
}

/// The history rows and modification dates an edit makes (PRJ-075): a row for each change
/// of a comment's text or status and each reply added, changed or removed, by `user` at
/// `now`. The rows themselves and the dates they set make none.
pub fn record_history(
    doc: &Document,
    applied: &[Change],
    inverse: &[Change],
    user: &str,
    now: i64,
) -> Vec<Change> {
    let mut out = Vec::new();
    let mut touched = std::collections::BTreeSet::new();
    let row = |comment: ObjectId,
               kind: ChangeKind,
               property: &str,
               old: Option<String>,
               new: Option<String>,
               out: &mut Vec<Change>| {
        let mut h = Object::new(HISTORY_CLASS);
        h.parent = Some(comment);
        h.props
            .insert_raw(CHANGE_KIND_KEY, 0, Value::Int(kind.code()));
        h.props
            .insert_raw(CHANGE_USER_KEY, 0, Value::Text(user.into()));
        h.props.insert_raw(CHANGE_DATE_KEY, 0, Value::DateTime(now));
        h.props
            .insert_raw(CHANGE_PROPERTY_KEY, 0, Value::Text(property.into()));
        if let Some(o) = old {
            h.props.insert_raw(CHANGE_OLD_KEY, 0, Value::Text(o));
        }
        if let Some(n) = new {
            h.props.insert_raw(CHANGE_NEW_KEY, 0, Value::Text(n));
        }
        out.push(Change::Insert(h));
    };
    let old_value = |id: ObjectId, key: &str| {
        inverse.iter().find_map(|c| match c {
            Change::SetProp {
                id: i,
                key: k,
                value,
                ..
            } if *i == id && k == key => Some(value.clone()),
            _ => None,
        })
    };
    let removed = |id: ObjectId| {
        inverse.iter().find_map(|c| match c {
            Change::Insert(o) if o.id == id => Some(o),
            _ => None,
        })
    };
    for c in applied {
        match c {
            Change::SetProp { id, key, value, .. } if key == TEXT_KEY || key == STATUS_KEY => {
                let Some(o) = doc.get(*id) else { continue };
                let comment = if is(o) {
                    o.id
                } else if o.class == REPLY_CLASS {
                    match o.parent {
                        Some(p) => p,
                        None => continue,
                    }
                } else {
                    continue;
                };
                let old = old_value(*id, key).flatten();
                let (old, new) = (shown(old.as_ref()), shown(value.as_ref()));
                if old == new {
                    continue;
                }
                let kind = match (&old, &new) {
                    (None, _) => ChangeKind::New,
                    (_, None) => ChangeKind::Deleted,
                    _ => ChangeKind::Changed,
                };
                let property = if o.class == REPLY_CLASS {
                    "Reply"
                } else if key == TEXT_KEY {
                    "Comment text"
                } else {
                    "Status"
                };
                row(comment, kind, property, old, new, &mut out);
                touched.insert(comment);
            }
            Change::Insert(o) if o.class == REPLY_CLASS => {
                let Some(comment) = o.parent.filter(|p| doc.get(*p).is_some_and(is)) else {
                    continue;
                };
                row(
                    comment,
                    ChangeKind::New,
                    "Reply",
                    None,
                    shown(o.get(TEXT_KEY)),
                    &mut out,
                );
                touched.insert(comment);
            }
            Change::Remove(id) => {
                let Some(o) = removed(*id).filter(|o| o.class == REPLY_CLASS) else {
                    continue;
                };
                let Some(comment) = o.parent.filter(|p| doc.get(*p).is_some_and(is)) else {
                    continue;
                };
                row(
                    comment,
                    ChangeKind::Deleted,
                    "Reply",
                    shown(o.get(TEXT_KEY)),
                    None,
                    &mut out,
                );
                touched.insert(comment);
            }
            _ => {}
        }
    }
    for c in touched {
        out.push(Change::set(c, MODIFIED_KEY, Value::DateTime(now)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;
    use crate::value::Lang;

    fn project() -> (Session, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let r = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(r);
        let p = page.id;
        s.commit_system("root", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        s.author = "alice".into();
        (s, r, p)
    }

    fn text(t: &str) -> MlText {
        MlText::single(Lang::new("en"), t)
    }

    #[test]
    fn comments_are_placed_unplaced_and_deleted() {
        // PRJ-071 AC: a text comment's placement is deleted and it is unplaced; a rectangle
        // has no such option. PRJ-073 AC: deleting every comment removes them all.
        let (mut s, root, page) = project();
        let (t, c) = new(root, Kind::Text, text("Check"), "alice", 1, None);
        s.commit("new", vec![c]).unwrap();
        assert_eq!(page_of(&s.doc, s.doc.get(t).unwrap()), None, "unplaced");
        s.commit("place", place(t, page, Point::new(10.0, 20.0)))
            .unwrap();
        assert_eq!(page_of(&s.doc, s.doc.get(t).unwrap()), Some(page));
        assert!(crate::graphics::is_element(s.doc.get(t).unwrap()));
        let c = unplace(s.doc.get(t).unwrap(), root).unwrap();
        s.commit("unplace", c).unwrap();
        assert_eq!(page_of(&s.doc, s.doc.get(t).unwrap()), None);
        let shape = rectangle(Point::new(0.0, 0.0), Point::new(10.0, 5.0));
        let (r, c) = new(page, Kind::Rectangle, text("Here"), "alice", 1, Some(shape));
        s.commit("rect", vec![c]).unwrap();
        assert!(unplace(s.doc.get(r).unwrap(), root).is_err());
        let (_, c) = new_reply(r, text("Done"), "bob", 2);
        s.commit("reply", vec![c]).unwrap();
        let all: Vec<ObjectId> = comments(&s.doc).iter().map(|o| o.id).collect();
        let c = delete(&s.doc, &all);
        s.commit("delete", c).unwrap();
        assert!(comments(&s.doc).is_empty());
        assert!(
            s.doc.of_class(REPLY_CLASS).next().is_none(),
            "replies go too"
        );
    }

    #[test]
    fn changes_are_recorded_in_the_history() {
        // PRJ-075 AC: changing the comment text adds a "changed" row with the old and new
        // text; a reply adds a "new" row.
        let (mut s, _, page) = project();
        let (id, c) = new(page, Kind::Text, text("Check"), "alice", 1, None);
        s.commit("new", vec![c]).unwrap();
        assert!(history(&s.doc, id).is_empty(), "creating records nothing");
        s.commit(
            "edit",
            vec![Change::set(id, TEXT_KEY, Value::MlText(text("Check K1")))],
        )
        .unwrap();
        let h = history(&s.doc, id);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].text(CHANGE_OLD_KEY), "Check");
        assert_eq!(h[0].text(CHANGE_NEW_KEY), "Check K1");
        assert_eq!(h[0].text(CHANGE_USER_KEY), "alice");
        assert_eq!(h[0].get(CHANGE_KIND_KEY), Some(&Value::Int(3)));
        assert!(date(s.doc.get(id).unwrap(), MODIFIED_KEY) > 1);
        let (_, c) = new_reply(id, text("Done"), "alice", 5);
        s.commit("reply", vec![c]).unwrap();
        let h = history(&s.doc, id);
        assert_eq!(h.len(), 2);
        assert!(
            h.iter()
                .any(|r| r.get(CHANGE_KIND_KEY) == Some(&Value::Int(1)))
        );
        // One undo takes the reply and its row back.
        s.undo().unwrap();
        assert_eq!(history(&s.doc, id).len(), 1);
    }
}
