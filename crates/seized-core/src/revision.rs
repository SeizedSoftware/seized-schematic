//! Revisions (T6.13, ADR-0090; spec PDAT-035…039, PDAT-051, PDAT-052, PDAT-054, PDAT-055):
//! the project state and its write protection, revisions and their page entries, drafts
//! marked as changes happen, completing pages and the project, and the revision index
//! numbering scheme.

use std::collections::{BTreeSet, HashMap};

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::{MlText, Value};

/// The project's revision state ([`State`] code).
pub const STATE_KEY: &str = "revision.state";
/// The project is write-protected (a completed project, PDAT-051).
pub const PROTECTED_KEY: &str = "revision.write_protected";
/// Catalogue: the project tracks changes.
pub const TRACKING_KEY: &str = "revision_change_tracking_started";
/// Catalogue, one slot per revision (1…): its name, creating user and date.
pub const PROJECT_REVISION_KEY: &str = "revision_name_change_tracking";
pub const PROJECT_REVISION_USER_KEY: &str = "revision_created_by_change_tracking";
pub const PROJECT_REVISION_DATE_KEY: &str = "revision_date_change_tracking";
/// Catalogue: the highest revision index of the pages (PDAT-038).
pub const HIGHEST_INDEX_KEY: &str = "highest_revision_index_change_tracking";

/// Page properties (catalogue): the draft mark, and the revision data of each completion,
/// one slot per completion (1…): its index, description, reason, user, date and revision.
pub const DRAFT_KEY: &str = "page_in_draft_mode";
pub const INDEX_KEY: &str = "revision_index_change_tracking";
pub const DESCRIPTION_KEY: &str = "revision_description_change_tracking";
pub const REASON_KEY: &str = "reason_for_revision_change_change_tracking";
pub const USER_KEY: &str = "revision_created_by_change_tracking";
pub const DATE_KEY: &str = "revision_date_change_tracking";
pub const PAGE_REVISION_KEY: &str = "associated_revision_name_change_tracking";

/// A revision (PDAT-037).
pub const CLASS: &str = "revision";
pub const NAME_KEY: &str = "revision.name";
pub const COMMENT_KEY: &str = "revision.comment";
pub const CREATED_BY_KEY: &str = "revision.user";
pub const CREATED_KEY: &str = "revision.date";

/// The original's list of its reference projects (PDAT-041): one per line, `temporary` or
/// `kept`, a tab, the path.
pub const REFERENCES_KEY: &str = "revision.references";
/// Catalogue: on a reference project, whether it is temporary.
pub const TEMPORARY_REFERENCE_KEY: &str = "revision_temporary_reference_project";
/// Catalogue: on a reference project, the name of the project it was made from.
pub const ORIGINAL_KEY: &str = "revision_original_project_name";
/// On a reference project: who made it and when (PDAT-041). The project's own creator and
/// date stay the original's, so comparing them reports nothing.
pub const REFERENCE_CREATOR_KEY: &str = "reference.created_by";
pub const REFERENCE_DATE_KEY: &str = "reference.created";

/// A reference project the original lists (PDAT-041).
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub path: String,
    pub temporary: bool,
}

/// The reference projects project `doc` lists.
pub fn references(doc: &Document) -> Vec<Reference> {
    project(doc)
        .map(|p| {
            p.text(REFERENCES_KEY)
                .lines()
                .filter_map(|l| {
                    let (kind, path) = l.split_once('\t')?;
                    Some(Reference {
                        path: path.to_string(),
                        temporary: kind == "temporary",
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The change adding reference `r` to the project's list.
pub fn add_reference(doc: &Document, r: &Reference) -> Option<Change> {
    let p = project(doc)?;
    let mut text = p.text(REFERENCES_KEY).to_string();
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&format!(
        "{}\t{}",
        if r.temporary { "temporary" } else { "kept" },
        r.path
    ));
    Some(Change::set(p.id, REFERENCES_KEY, Value::Text(text)))
}

/// An object's revision marker ([`Marker`] code, PDAT-047) and its text.
pub const MARKER_KEY: &str = "revision.marker";
pub const MARKER_TEXT_KEY: &str = "revision.marker_text";
/// The project creates deletion markers (PDAT-049, PDAT-052): a project property, so the
/// session's derived stage can read it; on when a revision is generated.
pub const DELETION_MARKERS_KEY: &str = "revision.deletion_markers";

/// The template of the automatic marker text (EDT-048, PDAT-052): a project property, so the
/// session's derived stage can read it; `<revision>` stands for the latest revision's name.
pub const MARKER_TEMPLATE_KEY: &str = "revision.marker_template";
/// The pages deleted in the revision project (PDAT-049): one per line, tab-separated: page,
/// revision, user, date (seconds), index, description, reason.
pub const DELETED_PAGES_KEY: &str = "revision.deleted_pages";

/// A deleted page as listed (PDAT-049).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeletedPage {
    pub page: String,
    pub revision: String,
    pub user: String,
    pub date: i64,
    pub index: String,
    pub description: String,
    pub reason: String,
}

/// The project's deleted pages (PDAT-049).
pub fn deleted_pages(doc: &Document) -> Vec<DeletedPage> {
    project(doc)
        .map(|p| {
            p.text(DELETED_PAGES_KEY)
                .lines()
                .map(|l| {
                    let f: Vec<&str> = l.split('\t').collect();
                    let at = |k: usize| f.get(k).copied().unwrap_or("").to_string();
                    DeletedPage {
                        page: at(0),
                        revision: at(1),
                        user: at(2),
                        date: at(3).parse().unwrap_or(0),
                        index: at(4),
                        description: at(5),
                        reason: at(6),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The change writing `pages` as the project's deleted pages (PDAT-049: index, description
/// and reason edited).
pub fn set_deleted_pages(doc: &Document, pages: &[DeletedPage]) -> Option<Change> {
    let clean = |t: &str| t.replace(['\t', '\n'], " ");
    let text = pages
        .iter()
        .map(|d| {
            [
                clean(&d.page),
                clean(&d.revision),
                clean(&d.user),
                d.date.to_string(),
                clean(&d.index),
                clean(&d.description),
                clean(&d.reason),
            ]
            .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n");
    project(doc).map(|p| Change::set(p.id, DELETED_PAGES_KEY, Value::Text(text)))
}

/// A deletion marker (PDAT-049): where a placed object was deleted, with what it was.
pub const DELETION_CLASS: &str = "deletion_marker";
pub const DELETED_NAME_KEY: &str = "deletion.name";
pub const DELETED_CLASS_KEY: &str = "deletion.class";
pub const DELETED_BY_KEY: &str = "deletion.user";
pub const DELETED_AT_KEY: &str = "deletion.date";

crate::format::choice_enum!(
    /// What happened to an object since the last completed state (PDAT-047).
    Marker {
        Added = 1 => "Added",
        Changed = 2 => "Changed",
    }
);

/// User settings (PDAT-047, PDAT-048): markers shown, and their colours.
pub const SHOW_MARKERS_SETTING: &str = "user.revision.show_markers";
pub const ADDED_COLOR_SETTING: &str = "user.revision.added_color";
pub const CHANGED_COLOR_SETTING: &str = "user.revision.changed_color";
pub const DELETED_COLOR_SETTING: &str = "user.revision.deleted_color";
/// User settings (PDAT-048): markers keep a fixed size instead of adjusting to the object,
/// and that size (or, adjusting, the minimum size) in mm.
pub const FIXED_SIZE_SETTING: &str = "user.revision.fixed_size";
pub const SIZE_SETTING: &str = "user.revision.marker_size";

/// The rectangle a revision cloud encloses (PDAT-048): the object's bounds `r` grown to
/// `size` on each side when smaller, or, `fixed`, a `size` square on the object's centre.
pub fn marker_rect(r: seized_geom::Rect, fixed: bool, size: f64) -> seized_geom::Rect {
    let c = r.center();
    let half = |extent: f64| {
        if fixed {
            size / 2.0
        } else {
            extent.max(size) / 2.0
        }
    };
    let (hx, hy) = (half(r.width()), half(r.height()));
    seized_geom::Rect::from_corners(
        seized_geom::Point::new(c.x - hx, c.y - hy),
        seized_geom::Point::new(c.x + hx, c.y + hy),
    )
}

/// Project settings (PDAT-036, PDAT-052, PDAT-054).
pub const WATERMARK_SETTING: &str = "project.revision.watermark";
pub const SCHEME_SETTING: &str = "project.revision.index_scheme";
pub const WIDTH_SETTING: &str = "project.revision.index_width";
pub const FILLER_SETTING: &str = "project.revision.index_filler";
pub const ALWAYS_COMPLETE_SETTING: &str = "project.revision.always_complete";
pub const NEVER_COMPLETE_SETTING: &str = "project.revision.never_complete";
/// Project setting (PDAT-039): completing the project writes a PDF of it.
pub const PDF_ON_COMPLETION_SETTING: &str = "project.revision.pdf_on_completion";
/// User setting (MAC-025, PDAT-036): pasted pages and inserted page macros keep their
/// revision data; else they arrive without it.
pub const KEEP_ON_INSERT_SETTING: &str = "user.revision.keep_on_insert";

crate::format::choice_enum!(
    /// The project's change documentation state (PDAT-035).
    State {
        Standard = 0 => "Standard project",
        Revision = 1 => "Revision project",
        Completed = 2 => "Completed project",
    }
);

/// A stored date: seconds since the epoch.
fn date_of(v: &Value) -> Option<i64> {
    match v {
        Value::DateTime(d) => Some(*d),
        _ => None,
    }
}

fn project(doc: &Document) -> Option<&Object> {
    doc.of_class(class::PROJECT).next()
}

/// Whether `doc` is a reference project (PDAT-041): it names the project it was made from.
pub fn is_reference_project(doc: &Document) -> bool {
    project(doc).is_some_and(|p| !p.text(ORIGINAL_KEY).is_empty())
}

/// The project's state.
pub fn state(doc: &Document) -> State {
    project(doc)
        .and_then(|p| p.get(STATE_KEY))
        .and_then(Value::as_int)
        .map(State::from_code)
        .unwrap_or(State::Standard)
}

/// Whether the project is write-protected (PDAT-039, PDAT-051).
pub fn is_protected(doc: &Document) -> bool {
    project(doc).is_some_and(|p| matches!(p.get(PROTECTED_KEY), Some(Value::Bool(true))))
}

/// The revision data a completion writes (PDAT-038, PDAT-039).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Completion {
    pub index: String,
    pub description: MlText,
    pub reason: MlText,
    pub user: String,
    /// Seconds since the epoch.
    pub date: i64,
}

/// A revision as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Revision {
    pub id: ObjectId,
    pub name: String,
    pub user: String,
    pub date: i64,
}

/// The project's revisions, oldest first.
pub fn revisions(doc: &Document) -> Vec<Revision> {
    let mut v: Vec<Revision> = doc
        .of_class(CLASS)
        .map(|o| Revision {
            id: o.id,
            name: o.text(NAME_KEY).to_string(),
            user: o.text(CREATED_BY_KEY).to_string(),
            date: o.get(CREATED_KEY).and_then(date_of).unwrap_or(0),
        })
        .collect();
    v.sort_by_key(|r| (r.date, r.id));
    v
}

/// The draft pages, in no particular order.
pub fn drafts(doc: &Document) -> Vec<ObjectId> {
    doc.of_class(class::PAGE)
        .filter(|p| matches!(p.get(DRAFT_KEY), Some(Value::Bool(true))))
        .map(|p| p.id)
        .collect()
}

/// The suggested name of the next revision (PDAT-037): the project's name and the count.
pub fn suggested_name(doc: &Document, project_name: &str) -> String {
    format!("{project_name}_{}", revisions(doc).len() + 1)
}

/// Generating revision `name` (PDAT-037): refused while a page of a revision project is a
/// draft, or when a revision of that name exists. The project becomes a revision project.
pub fn generate(
    doc: &Document,
    root: ObjectId,
    name: &str,
    comment: &MlText,
    user: &str,
    date: i64,
) -> Result<(ObjectId, Vec<Change>), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter the revision's name".into());
    }
    if state(doc) == State::Revision && !drafts(doc).is_empty() {
        return Err("Complete all pages of the revision project first".into());
    }
    if revisions(doc).iter().any(|r| r.name == name) {
        return Err(format!("A revision '{name}' exists"));
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(root);
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(name.to_string()));
    if !comment.is_empty() {
        o.props
            .insert_raw(COMMENT_KEY, 0, Value::MlText(comment.clone()));
    }
    o.props
        .insert_raw(CREATED_BY_KEY, 0, Value::Text(user.to_string()));
    o.props.insert_raw(CREATED_KEY, 0, Value::DateTime(date));
    let id = o.id;
    let slot = u16::try_from(revisions(doc).len() + 1).map_err(|_| "Too many revisions")?;
    let at = |key: &str, value: Value| Change::SetProp {
        id: root,
        key: key.into(),
        slot,
        value: Some(value),
    };
    let changes = vec![
        Change::Insert(o),
        Change::set(root, STATE_KEY, Value::Int(State::Revision.code())),
        Change::set(root, PROTECTED_KEY, Value::Bool(false)),
        Change::set(root, TRACKING_KEY, Value::Bool(true)),
        Change::set(root, DELETION_MARKERS_KEY, Value::Bool(true)),
        at(PROJECT_REVISION_KEY, Value::Text(name.to_string())),
        at(PROJECT_REVISION_USER_KEY, Value::Text(user.to_string())),
        at(PROJECT_REVISION_DATE_KEY, Value::DateTime(date)),
    ];
    Ok((id, changes))
}

/// The revision bookkeeping (ADR-0090): changing it makes no page a draft, and property
/// comparison never compares it.
pub fn is_bookkeeping(key: &str) -> bool {
    matches!(
        key,
        STATE_KEY
            | PROTECTED_KEY
            | MARKER_KEY
            | MARKER_TEXT_KEY
            | DELETION_MARKERS_KEY
            | MARKER_TEMPLATE_KEY
            | DELETED_PAGES_KEY
            | REFERENCES_KEY
            | TEMPORARY_REFERENCE_KEY
            | ORIGINAL_KEY
            | REFERENCE_CREATOR_KEY
            | REFERENCE_DATE_KEY
            | TRACKING_KEY
            | PROJECT_REVISION_KEY
            // The page's user and date keys are the project's, slotted alike.
            | PROJECT_REVISION_USER_KEY
            | PROJECT_REVISION_DATE_KEY
            | HIGHEST_INDEX_KEY
            | DRAFT_KEY
            | INDEX_KEY
            | DESCRIPTION_KEY
            | REASON_KEY
            | PAGE_REVISION_KEY
            | "revision_time_change_tracking"
            | "revision_approved_by_change_tracking"
            | "revision_approved_date_change_tracking"
    )
}

/// The derived changes marking the pages an edit touched as drafts (PDAT-036): in a
/// revision project, every page an object of the edit lies (or lay) on, or whose own
/// properties changed, other than through the revision bookkeeping. `applied` and `inverse`
/// are the edit and what undoes it (the removed objects as they were).
pub fn mark_drafts(doc: &Document, applied: &[Change], inverse: &[Change]) -> Vec<Change> {
    if state(doc) != State::Revision {
        return Vec::new();
    }
    edited_pages(doc, applied, inverse)
        .into_iter()
        .filter(|p| {
            doc.get(*p)
                .is_some_and(|o| !matches!(o.get(DRAFT_KEY), Some(Value::Bool(true))))
        })
        .map(|p| Change::set(p, DRAFT_KEY, Value::Bool(true)))
        .collect()
}

/// Keys a page's modification stamp itself writes (PAGE-004): no edit of their own.
fn stamp_key(key: &str) -> bool {
    matches!(
        key,
        "modification_date_automatic" | "last_editor_sign_in_name"
    ) || key == crate::page::PRINT_DATE_KEY
}

/// The pages an edit touched (ADR-0090): every page an object of the edit lies (or lay) on,
/// or whose own properties changed, other than through the revision bookkeeping or the
/// pages' modification and print stamps. `applied` and `inverse` are the edit and what
/// undoes it (the removed objects as they were).
pub fn edited_pages(doc: &Document, applied: &[Change], inverse: &[Change]) -> BTreeSet<ObjectId> {
    let removed: HashMap<ObjectId, &Object> = inverse
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) => Some((o.id, o)),
            _ => None,
        })
        .collect();
    let object = |id: ObjectId| doc.get(id).or_else(|| removed.get(&id).copied());
    let page_of = |id: ObjectId| -> Option<ObjectId> {
        let mut cur = object(id);
        for _ in 0..8 {
            let o = cur?;
            if o.class == class::PAGE {
                return Some(o.id);
            }
            cur = o.parent.and_then(object);
        }
        None
    };
    let mut pages: BTreeSet<ObjectId> = BTreeSet::new();
    for c in applied {
        let ids: Vec<ObjectId> = match c {
            Change::Insert(o) => vec![o.id],
            Change::Remove(id) => vec![*id],
            Change::SetProp { id, key, .. } => {
                if is_bookkeeping(key) || stamp_key(key) {
                    continue;
                }
                vec![*id]
            }
            Change::SetParent { id, parent } => {
                // The page it left as well as the one it joined.
                let mut v = vec![*id];
                v.extend(*parent);
                if let Some(old) = inverse.iter().find_map(|x| match x {
                    Change::SetParent { id: i, parent } if i == id => *parent,
                    _ => None,
                }) {
                    v.push(old);
                }
                v
            }
        };
        pages.extend(ids.into_iter().filter_map(page_of));
    }
    pages
}

/// Pages inserted by `changes` (pasted, from page macros) without their revision data and
/// draft mark (MAC-025: when the user setting does not keep them).
pub fn strip_inserted(changes: &mut [Change]) {
    for c in changes {
        let Change::Insert(o) = c else { continue };
        if o.class != class::PAGE {
            continue;
        }
        let doomed: Vec<(String, u16)> = o
            .props
            .iter()
            .filter(|(k, _, _)| is_bookkeeping(k))
            .map(|(k, slot, _)| (k.to_string(), slot))
            .collect();
        for (k, slot) in doomed {
            o.props.remove(&k, slot);
        }
    }
}

/// The marker an object has (PDAT-047).
pub fn marker(o: &Object) -> Option<Marker> {
    o.get(MARKER_KEY)
        .and_then(Value::as_int)
        .filter(|c| *c != 0)
        .map(Marker::from_code)
}

/// Whether `o` is a page element markers apply to (PDAT-047): placed, not a marker itself.
fn markable(doc: &Document, o: &Object) -> bool {
    o.class != DELETION_CLASS
        && crate::graphics::ELEMENT_CLASSES.contains(&o.class.as_str())
        && o.parent
            .and_then(|p| doc.get(p))
            .is_some_and(|p| p.class == class::PAGE)
}

/// The derived changes of an edit in a revision project (PDAT-047, PDAT-049): page
/// elements it inserted marked added, those it changed marked changed (an added one stays
/// added), and for each placed one it deleted a deletion marker at its place, when the
/// project creates them. `author` and `now` name who deleted and when.
pub fn mark_changes(
    doc: &Document,
    applied: &[Change],
    inverse: &[Change],
    author: &str,
    now: i64,
) -> Vec<Change> {
    if state(doc) != State::Revision {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut marked: BTreeSet<ObjectId> = BTreeSet::new();
    // EDT-048: the automatic marker text from the project's template.
    let latest = revisions(doc)
        .last()
        .map(|r| r.name.clone())
        .unwrap_or_default();
    let text = project(doc)
        .map(|p| p.text(MARKER_TEMPLATE_KEY).replace("<revision>", &latest))
        .unwrap_or_default();
    let mut mark = |o: &Object, m: Marker, out: &mut Vec<Change>| {
        if marked.insert(o.id) && marker(o) != Some(Marker::Added) && marker(o) != Some(m) {
            out.push(Change::set(o.id, MARKER_KEY, Value::Int(m.code())));
            if !text.is_empty() && o.text(MARKER_TEXT_KEY) != text {
                out.push(Change::set(
                    o.id,
                    MARKER_TEXT_KEY,
                    Value::Text(text.clone()),
                ));
            }
        }
    };
    let mut gone_pages: Vec<DeletedPage> = Vec::new();
    let deletions = project(doc)
        .is_some_and(|p| matches!(p.get(DELETION_MARKERS_KEY), Some(Value::Bool(true))));
    for c in applied {
        match c {
            Change::Insert(o) => {
                if let Some(o) = doc.get(o.id).filter(|o| markable(doc, o)) {
                    mark(o, Marker::Added, &mut out);
                }
            }
            Change::SetProp { id, key, .. } if !is_bookkeeping(key) => {
                if let Some(o) = doc.get(*id).filter(|o| markable(doc, o)) {
                    mark(o, Marker::Changed, &mut out);
                }
            }
            Change::SetParent { id, .. } => {
                if let Some(o) = doc.get(*id).filter(|o| markable(doc, o)) {
                    mark(o, Marker::Changed, &mut out);
                }
            }
            Change::Remove(id) => {
                let Some(o) = inverse.iter().find_map(|x| match x {
                    Change::Insert(o) if o.id == *id => Some(o),
                    _ => None,
                }) else {
                    continue;
                };
                // PDAT-049: a deleted page is listed.
                if o.class == class::PAGE {
                    gone_pages.push(DeletedPage {
                        // The project's page structure is a setting the commit stage does not
                        // see: every page block counts, so the name keeps all of its
                        // identifiers.
                        page: crate::page::PageRef(o)
                            .full_name(&crate::page::PageStructure::default()),
                        revision: latest.clone(),
                        user: author.to_string(),
                        date: now,
                        description: "Page deleted".into(),
                        ..Default::default()
                    });
                    continue;
                }
                if !deletions {
                    continue;
                }
                let Some(page) = o
                    .parent
                    .filter(|p| doc.get(*p).is_some_and(|p| p.class == class::PAGE))
                else {
                    continue;
                };
                if o.class == DELETION_CLASS
                    || !crate::graphics::ELEMENT_CLASSES.contains(&o.class.as_str())
                {
                    continue;
                }
                let at = crate::graphics::shape_of(o)
                    .map(|s| s.bounds().min)
                    .unwrap_or_default();
                let name = crate::identifier::DEVICE_BLOCKS
                    .iter()
                    .map(|b| o.text(b.key()))
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join("");
                let mut d = Object::new(DELETION_CLASS);
                d.parent = Some(page);
                d.props.insert_raw(
                    crate::graphics::GEOMETRY_KEY,
                    0,
                    Value::Shape(seized_geom::Shape::Point { at }),
                );
                d.props.insert_raw(DELETED_NAME_KEY, 0, Value::Text(name));
                d.props
                    .insert_raw(DELETED_CLASS_KEY, 0, Value::Text(o.class.clone()));
                d.props
                    .insert_raw(DELETED_BY_KEY, 0, Value::Text(author.to_string()));
                d.props.insert_raw(DELETED_AT_KEY, 0, Value::DateTime(now));
                out.push(Change::Insert(d));
            }
            _ => {}
        }
    }
    if !gone_pages.is_empty() {
        let mut all = deleted_pages(doc);
        all.extend(gone_pages);
        out.extend(set_deleted_pages(doc, &all));
    }
    out
}

/// Delete revision markers (PDAT-050) on `pages` (all when none): the objects' markers and
/// texts cleared, the deletion markers removed.
pub fn clear_markers(doc: &Document, pages: Option<&[ObjectId]>) -> Vec<Change> {
    let on = |o: &Object| {
        o.parent
            .is_some_and(|p| pages.is_none_or(|ps| ps.contains(&p)))
    };
    let mut out = Vec::new();
    for o in doc.iter().filter(|o| on(o)) {
        if o.class == DELETION_CLASS {
            out.push(Change::Remove(o.id));
        } else {
            unmark(o, &mut out);
        }
    }
    out
}

/// Delete the revision markers of `objects` (MAC-030: of a project option's or section's
/// objects).
pub fn clear_object_markers(doc: &Document, objects: &[ObjectId]) -> Vec<Change> {
    let mut out = Vec::new();
    for o in objects.iter().filter_map(|id| doc.get(*id)) {
        unmark(o, &mut out);
    }
    out
}

/// Give `objects` revision marker `m` with note `text` (CON-051, CAB-075: Edit revision
/// marker), or delete theirs without one.
pub fn set_object_markers(
    doc: &Document,
    objects: &[ObjectId],
    m: Option<Marker>,
    text: &str,
) -> Vec<Change> {
    let Some(m) = m else {
        return clear_object_markers(doc, objects);
    };
    let text = text.trim();
    objects
        .iter()
        .filter(|id| doc.get(**id).is_some())
        .flat_map(|id| {
            [
                Change::set(*id, MARKER_KEY, Value::Int(m.code())),
                Change::SetProp {
                    id: *id,
                    key: MARKER_TEXT_KEY.into(),
                    slot: 0,
                    value: (!text.is_empty()).then(|| Value::Text(text.into())),
                },
            ]
        })
        .collect()
}

fn unmark(o: &Object, out: &mut Vec<Change>) {
    for key in [MARKER_KEY, MARKER_TEXT_KEY] {
        if o.get(key).is_some() {
            out.push(Change::SetProp {
                id: o.id,
                key: key.into(),
                slot: 0,
                value: None,
            });
        }
    }
}

/// Delete revision data (PDAT-050) of `pages`: their completions erased and their draft
/// marks cleared.
pub fn clear_data(doc: &Document, pages: &[ObjectId]) -> Vec<Change> {
    let mut out = Vec::new();
    for p in pages.iter().filter_map(|p| doc.get(*p)) {
        for slot in completions(p) {
            for key in [
                INDEX_KEY,
                DESCRIPTION_KEY,
                REASON_KEY,
                USER_KEY,
                DATE_KEY,
                PAGE_REVISION_KEY,
            ] {
                out.push(Change::SetProp {
                    id: p.id,
                    key: key.into(),
                    slot,
                    value: None,
                });
            }
        }
        if p.get(DRAFT_KEY).is_some() {
            out.push(Change::set(p.id, DRAFT_KEY, Value::Bool(false)));
        }
    }
    out
}

/// Page-type keys from a list setting's text (comma or line separated).
pub fn page_types(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// The pages a completion of `pages` covers (PDAT-038, PDAT-052): the drafts among them, and
/// unchanged ones of a type on the always-complete list; types on the never-complete list
/// are left out.
pub fn to_complete(
    doc: &Document,
    pages: &[ObjectId],
    always: &[String],
    never: &[String],
) -> Vec<ObjectId> {
    pages
        .iter()
        .copied()
        .filter(|id| {
            let Some(p) = doc.get(*id) else { return false };
            let kind = crate::page::PageRef(p).page_type().key().to_string();
            if never.contains(&kind) {
                return false;
            }
            matches!(p.get(DRAFT_KEY), Some(Value::Bool(true))) || always.contains(&kind)
        })
        .collect()
}

/// The completions page `p` has had: the slots its revision index fills, in order.
pub fn completions(p: &Object) -> Vec<u16> {
    let mut v: Vec<u16> = p
        .props
        .iter()
        .filter(|(k, slot, _)| *k == INDEX_KEY && *slot > 0)
        .map(|(_, slot, _)| slot)
        .collect();
    v.sort_unstable();
    v
}

/// Page `p`'s current revision index: its last completion's.
pub fn index_of(p: &Object) -> &str {
    completions(p)
        .last()
        .and_then(|s| p.props.get(INDEX_KEY, *s))
        .and_then(Value::as_text)
        .unwrap_or("")
}

/// Completing `pages` with `data` (PDAT-038): each page's next completion slot gets the
/// revision data (and, in a revision project, the latest revision's name), the draft mark
/// cleared. The project's highest index follows.
pub fn complete_pages(
    doc: &Document,
    pages: &[ObjectId],
    data: &Completion,
    scheme: &IndexScheme,
) -> Vec<Change> {
    let mut out = Vec::new();
    let revision = (state(doc) == State::Revision)
        .then(|| revisions(doc).last().map(|r| r.name.clone()))
        .flatten();
    for p in pages {
        let Some(page) = doc.get(*p) else { continue };
        let slot = completions(page).last().copied().unwrap_or(0) + 1;
        let at = |key: &str, value: Option<Value>| Change::SetProp {
            id: *p,
            key: key.into(),
            slot,
            value,
        };
        out.push(Change::set(*p, DRAFT_KEY, Value::Bool(false)));
        out.push(at(INDEX_KEY, Some(Value::Text(data.index.clone()))));
        for (k, v) in [
            (DESCRIPTION_KEY, &data.description),
            (REASON_KEY, &data.reason),
        ] {
            out.push(at(k, (!v.is_empty()).then(|| Value::MlText(v.clone()))));
        }
        out.push(at(USER_KEY, Some(Value::Text(data.user.clone()))));
        out.push(at(DATE_KEY, Some(Value::DateTime(data.date))));
        if let Some(name) = &revision {
            out.push(at(PAGE_REVISION_KEY, Some(Value::Text(name.clone()))));
        }
    }
    if let Some(root) = project(doc).map(|p| p.id)
        && !pages.is_empty()
    {
        let mut all = indices(doc);
        all.push(&data.index);
        out.push(Change::set(
            root,
            HIGHEST_INDEX_KEY,
            Value::Text(scheme.highest(all).unwrap_or(&data.index).to_string()),
        ));
    }
    out
}

/// Completing the project (PDAT-039): `pages` (in a revision project its drafts, as
/// [`to_complete`] chooses them) completed with `data`; the project completed and
/// write-protected.
pub fn complete_project(
    doc: &Document,
    pages: &[ObjectId],
    data: &Completion,
    scheme: &IndexScheme,
) -> Vec<Change> {
    let mut out = complete_pages(doc, pages, data, scheme);
    if let Some(root) = project(doc).map(|p| p.id) {
        out.push(Change::set(
            root,
            STATE_KEY,
            Value::Int(State::Completed.code()),
        ));
        out.push(Change::set(root, PROTECTED_KEY, Value::Bool(true)));
    }
    out
}

/// ADR-0090: a write-protected project refuses every change but one that lifts the
/// protection (removing it, or the undo of the completion that set it).
pub fn guard(doc: &Document, changes: &[Change]) -> Result<(), String> {
    if !is_protected(doc) {
        return Ok(());
    }
    let lifts = changes.iter().any(|c| {
        matches!(c, Change::SetProp { key, value, .. }
            if key == PROTECTED_KEY && !matches!(value, Some(Value::Bool(true))))
    });
    if lifts {
        Ok(())
    } else {
        Err("The project is write-protected: remove the protection first".into())
    }
}

/// Removing the write protection (PDAT-051).
pub fn remove_protection(doc: &Document) -> Vec<Change> {
    project(doc)
        .map(|p| vec![Change::set(p.id, PROTECTED_KEY, Value::Bool(false))])
        .unwrap_or_default()
}

/// One page completed in a revision (PDAT-055): the page, the slot of its revision data
/// and that data.
#[derive(Debug, Clone, PartialEq)]
pub struct PageRevision {
    pub page: ObjectId,
    pub slot: u16,
    pub index: String,
    pub description: MlText,
    pub reason: MlText,
    pub user: String,
    pub date: i64,
}

/// The pages completed in revision `name`, by page order of the document.
pub fn pages_of(doc: &Document, name: &str) -> Vec<PageRevision> {
    let ml = |p: &Object, key: &str, slot: u16| {
        p.props
            .get(key, slot)
            .and_then(Value::as_ml)
            .cloned()
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for p in doc.of_class(class::PAGE) {
        for slot in completions(p) {
            if p.props
                .get(PAGE_REVISION_KEY, slot)
                .and_then(Value::as_text)
                != Some(name)
            {
                continue;
            }
            out.push(PageRevision {
                page: p.id,
                slot,
                index: p
                    .props
                    .get(INDEX_KEY, slot)
                    .and_then(Value::as_text)
                    .unwrap_or("")
                    .to_string(),
                description: ml(p, DESCRIPTION_KEY, slot),
                reason: ml(p, REASON_KEY, slot),
                user: p
                    .props
                    .get(USER_KEY, slot)
                    .and_then(Value::as_text)
                    .unwrap_or("")
                    .to_string(),
                date: p.props.get(DATE_KEY, slot).and_then(date_of).unwrap_or(0),
            });
        }
    }
    out
}

/// The project's revision slots (name, user, date) rewritten from `revisions` in order, the
/// slots past them cleared (PDAT-055: after renaming, merging or deleting).
fn project_slots(doc: &Document, revisions: &[(String, String, i64)]) -> Vec<Change> {
    let Some(root) = project(doc) else {
        return Vec::new();
    };
    let used = root
        .props
        .iter()
        .filter(|(k, slot, _)| *k == PROJECT_REVISION_KEY && *slot > 0)
        .map(|(_, slot, _)| slot)
        .max()
        .unwrap_or(0);
    let mut out = Vec::new();
    let n = revisions.len().max(usize::from(used));
    for k in 0..n {
        let slot = u16::try_from(k + 1).unwrap_or(u16::MAX);
        let r = revisions.get(k);
        for (key, value) in [
            (PROJECT_REVISION_KEY, r.map(|r| Value::Text(r.0.clone()))),
            (
                PROJECT_REVISION_USER_KEY,
                r.map(|r| Value::Text(r.1.clone())),
            ),
            (PROJECT_REVISION_DATE_KEY, r.map(|r| Value::DateTime(r.2))),
        ] {
            out.push(Change::SetProp {
                id: root.id,
                key: key.into(),
                slot,
                value,
            });
        }
    }
    out
}

/// Renaming revision `id` to `name` with `comment` (PDAT-055): its pages name it anew.
pub fn edit_revision(
    doc: &Document,
    id: ObjectId,
    name: &str,
    comment: &MlText,
) -> Result<Vec<Change>, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter the revision's name".into());
    }
    let all = revisions(doc);
    let old = all
        .iter()
        .find(|r| r.id == id)
        .ok_or("Not a revision")?
        .name
        .clone();
    if all.iter().any(|r| r.id != id && r.name == name) {
        return Err(format!("A revision '{name}' exists"));
    }
    let mut out = vec![
        Change::set(id, NAME_KEY, Value::Text(name.to_string())),
        Change::SetProp {
            id,
            key: COMMENT_KEY.into(),
            slot: 0,
            value: (!comment.is_empty()).then(|| Value::MlText(comment.clone())),
        },
    ];
    out.extend(rename_pages(doc, &old, name));
    let list: Vec<(String, String, i64)> = all
        .iter()
        .map(|r| {
            let n = if r.id == id {
                name.to_string()
            } else {
                r.name.clone()
            };
            (n, r.user.clone(), r.date)
        })
        .collect();
    out.extend(project_slots(doc, &list));
    Ok(out)
}

/// The changes making the pages completed in revision `old` name `new`.
fn rename_pages(doc: &Document, old: &str, new: &str) -> Vec<Change> {
    pages_of(doc, old)
        .into_iter()
        .map(|p| Change::SetProp {
            id: p.page,
            key: PAGE_REVISION_KEY.into(),
            slot: p.slot,
            value: Some(Value::Text(new.to_string())),
        })
        .collect()
}

/// Editing a page's revision data of one completion (PDAT-055: description and reason).
pub fn edit_page_revision(
    page: ObjectId,
    slot: u16,
    description: &MlText,
    reason: &MlText,
) -> Vec<Change> {
    [(DESCRIPTION_KEY, description), (REASON_KEY, reason)]
        .into_iter()
        .map(|(key, v)| Change::SetProp {
            id: page,
            key: key.into(),
            slot,
            value: (!v.is_empty()).then(|| Value::MlText(v.clone())),
        })
        .collect()
}

/// Deleting the latest revision (PDAT-055): its revision data leaves the pages' slots, the
/// changes themselves and the draft marks stay.
pub fn delete_latest(doc: &Document) -> Result<Vec<Change>, String> {
    let all = revisions(doc);
    let last = all.last().ok_or("There is no revision")?;
    let mut out = Vec::new();
    for p in pages_of(doc, &last.name) {
        for key in [
            INDEX_KEY,
            DESCRIPTION_KEY,
            REASON_KEY,
            USER_KEY,
            DATE_KEY,
            PAGE_REVISION_KEY,
        ] {
            out.push(Change::SetProp {
                id: p.page,
                key: key.into(),
                slot: p.slot,
                value: None,
            });
        }
    }
    out.push(Change::Remove(last.id));
    let list: Vec<(String, String, i64)> = all[..all.len() - 1]
        .iter()
        .map(|r| (r.name.clone(), r.user.clone(), r.date))
        .collect();
    out.extend(project_slots(doc, &list));
    Ok(out)
}

/// Merging revisions `ids` (PDAT-055) into one named `name` with `comment`: the oldest of
/// them stays, with the oldest date, and their pages name it; the others go.
pub fn merge(
    doc: &Document,
    ids: &[ObjectId],
    name: &str,
    comment: &MlText,
) -> Result<Vec<Change>, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter the revision's name".into());
    }
    let all = revisions(doc);
    let merged: Vec<&Revision> = all.iter().filter(|r| ids.contains(&r.id)).collect();
    if merged.len() < 2 {
        return Err("Select at least two revisions to merge".into());
    }
    if all.iter().any(|r| r.name == name && !ids.contains(&r.id)) {
        return Err(format!("A revision '{name}' exists"));
    }
    // Oldest first: `revisions` sorts by date.
    let keep = merged[0];
    let mut out = vec![
        Change::set(keep.id, NAME_KEY, Value::Text(name.to_string())),
        Change::SetProp {
            id: keep.id,
            key: COMMENT_KEY.into(),
            slot: 0,
            value: (!comment.is_empty()).then(|| Value::MlText(comment.clone())),
        },
    ];
    for r in &merged {
        out.extend(rename_pages(doc, &r.name, name));
        if r.id != keep.id {
            out.push(Change::Remove(r.id));
        }
    }
    let list: Vec<(String, String, i64)> = all
        .iter()
        .filter(|r| r.id == keep.id || !ids.contains(&r.id))
        .map(|r| {
            let n = if r.id == keep.id {
                name.to_string()
            } else {
                r.name.clone()
            };
            (n, r.user.clone(), r.date)
        })
        .collect();
    out.extend(project_slots(doc, &list));
    Ok(out)
}

/// A revision index numbering scheme (PDAT-054): a prefix, a counter and a suffix. The
/// counter counts over `set` like spreadsheet columns (A, K, S, AA, AK, …), or in decimal
/// when the set is the ten digits; `width` pads it on the left with `filler`.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexScheme {
    pub prefix: String,
    pub set: Vec<char>,
    pub suffix: String,
    pub width: usize,
    pub filler: char,
}

impl IndexScheme {
    /// From the scheme text `prefix[set]suffix`, the set as `A-Z`, `0-9` or `A,K,S`; no
    /// brackets: the whole text is the set.
    pub fn parse(text: &str, width: usize, filler: char) -> Result<IndexScheme, String> {
        let (prefix, set, suffix) = match (text.find('['), text.rfind(']')) {
            (Some(a), Some(b)) if a < b => (&text[..a], &text[a + 1..b], &text[b + 1..]),
            _ => ("", text, ""),
        };
        let mut chars = Vec::new();
        for part in set.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let cs: Vec<char> = part.chars().collect();
            match cs.as_slice() {
                [a, '-', b] if a <= b => chars.extend(*a..=*b),
                [c] => chars.push(*c),
                _ => return Err(format!("'{part}' is no character or range")),
            }
        }
        chars.dedup();
        if chars.is_empty() {
            return Err("The counter needs characters".into());
        }
        if chars.iter().any(|c| matches!(c, '#' | '<' | '>')) {
            return Err("# < and > cannot count".into());
        }
        Ok(IndexScheme {
            prefix: prefix.to_string(),
            set: chars,
            suffix: suffix.to_string(),
            width,
            filler,
        })
    }

    fn decimal(&self) -> bool {
        self.set == ('0'..='9').collect::<Vec<_>>()
    }

    /// The index of counter value `n` (from 1).
    pub fn format(&self, n: u64) -> String {
        let counter = if self.decimal() {
            n.to_string()
        } else {
            // Bijective base: 1 = first character, len + 1 = two of the first.
            let base = self.set.len() as u64;
            let mut n = n.max(1);
            let mut out = Vec::new();
            while n > 0 {
                n -= 1;
                out.push(self.set[(n % base) as usize]);
                n /= base;
            }
            out.iter().rev().collect()
        };
        let pad = self.width.saturating_sub(counter.chars().count());
        format!(
            "{}{}{counter}{}",
            self.prefix,
            std::iter::repeat_n(self.filler, pad).collect::<String>(),
            self.suffix
        )
    }

    /// The counter value of `index`, when the scheme can read it.
    pub fn value(&self, index: &str) -> Option<u64> {
        let rest = index
            .strip_prefix(&self.prefix)?
            .strip_suffix(&self.suffix)?;
        let rest = if self.set.contains(&self.filler) {
            rest
        } else {
            rest.trim_start_matches(self.filler)
        };
        if rest.is_empty() {
            return None;
        }
        if self.decimal() {
            return rest.parse().ok().filter(|n| *n > 0);
        }
        let base = self.set.len() as u64;
        let mut n: u64 = 0;
        for c in rest.chars() {
            let k = self.set.iter().position(|x| *x == c)? as u64;
            n = n.checked_mul(base)?.checked_add(k + 1)?;
        }
        Some(n)
    }

    /// The highest of `indices` the scheme reads (PDAT-038: indices entered by hand count
    /// only when they match it).
    pub fn highest<'a>(&self, indices: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
        indices
            .into_iter()
            .filter_map(|i| self.value(i).map(|v| (v, i)))
            .max_by_key(|(v, _)| *v)
            .map(|(_, i)| i)
    }

    /// The index after the highest of `existing` the scheme reads; the first without any.
    pub fn next<'a>(&self, existing: impl IntoIterator<Item = &'a str>) -> String {
        let max = existing
            .into_iter()
            .filter_map(|i| self.value(i))
            .max()
            .unwrap_or(0);
        self.format(max + 1)
    }
}

/// Every revision index the project's pages carry, of every completion.
pub fn indices(doc: &Document) -> Vec<&str> {
    doc.of_class(class::PAGE)
        .flat_map(|p| {
            p.props
                .iter()
                .filter(|(k, slot, _)| *k == INDEX_KEY && *slot > 0)
                .filter_map(|(_, _, v)| v.as_text())
        })
        .filter(|i| !i.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn project() -> (Session, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let r = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(r);
        page.props.insert_raw(
            "page_type",
            0,
            Value::Text(crate::page::PageType::SchematicMultiLine.key().into()),
        );
        let p = page.id;
        s.commit_system("root", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        (s, r, p)
    }

    fn draft(s: &Session, p: ObjectId) -> bool {
        drafts(&s.doc).contains(&p)
    }

    #[test]
    fn a_revision_turns_the_project_into_a_revision_project_and_marks_changed_pages() {
        // PDAT-035/037 AC: generating "R1" makes a standard project a revision project;
        // PDAT-036: an edit on a page makes it a draft, in the same undo step; PDAT-038 AC:
        // completing it with index A clears the mark and stores the index.
        let (mut s, root, page) = project();
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(page);
        let fid = f.id;
        s.commit("f", vec![Change::Insert(f)]).unwrap();
        assert!(!draft(&s, page), "a standard project tracks nothing");
        let (_, c) = generate(&s.doc, root, "R1", &MlText::default(), "me", 10).unwrap();
        s.commit_system("rev", c).unwrap();
        assert_eq!(state(&s.doc), State::Revision);
        s.commit(
            "edit",
            vec![Change::set(
                fid,
                crate::function::FUNCTION_TEXT_KEY,
                Value::MlText(MlText::default()),
            )],
        )
        .unwrap();
        assert!(draft(&s, page));
        s.undo().unwrap();
        assert!(!draft(&s, page), "the undo takes the mark back");
        s.commit("remove", vec![Change::Remove(fid)]).unwrap();
        assert!(draft(&s, page), "a deletion marks the page too");
        assert!(
            generate(&s.doc, root, "R2", &MlText::default(), "me", 11).is_err(),
            "a draft page blocks the next revision"
        );
        let data = Completion {
            index: "A".into(),
            user: "me".into(),
            date: 20,
            ..Default::default()
        };
        let pages = to_complete(&s.doc, &[page], &[], &[]);
        assert_eq!(pages, [page]);
        let scheme = IndexScheme::parse("A-Z", 0, '0').unwrap();
        let c = complete_pages(&s.doc, &pages, &data, &scheme);
        s.commit_system("complete", c).unwrap();
        assert!(!draft(&s, page), "completing does not mark again");
        let pg = s.doc.get(page).unwrap();
        assert_eq!(index_of(pg), "A");
        assert_eq!(completions(pg), [1]);
        assert_eq!(
            pg.props.get(PAGE_REVISION_KEY, 1).and_then(Value::as_text),
            Some("R1")
        );
        assert_eq!(indices(&s.doc), ["A"]);
        assert_eq!(
            s.doc
                .of_class(class::PROJECT)
                .next()
                .unwrap()
                .text(HIGHEST_INDEX_KEY),
            "A"
        );
        // PDAT-039: completing the project protects it.
        let c = complete_project(&s.doc, &[], &data, &scheme);
        s.commit_system("done", c).unwrap();
        assert_eq!(state(&s.doc), State::Completed);
        assert!(is_protected(&s.doc));
        assert!(
            s.commit(
                "edit",
                vec![Change::set(page, "page_name", Value::Text("9".into()))]
            )
            .is_err(),
            "a protected project refuses changes"
        );
        let c = remove_protection(&s.doc);
        s.commit_system("unprotect", c).unwrap();
        assert!(!is_protected(&s.doc));
        s.commit(
            "edit",
            vec![Change::set(page, "page_name", Value::Text("9".into()))],
        )
        .unwrap();
    }

    #[test]
    fn merged_revisions_keep_the_oldest_date_and_the_latest_can_be_deleted() {
        // PDAT-055 AC: merging two revisions gives the older one's date; the pages of both
        // name the merged revision; deleting the latest erases its pages' data only.
        let (mut s, root, page) = project();
        let scheme = IndexScheme::parse("A-Z", 0, '0').unwrap();
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(page);
        let fid = f.id;
        s.commit("f", vec![Change::Insert(f)]).unwrap();
        for (k, (name, date)) in [("R1", 10), ("R2", 20), ("R3", 30)].into_iter().enumerate() {
            let (_, c) = generate(&s.doc, root, name, &MlText::default(), "me", date).unwrap();
            s.commit_system("rev", c).unwrap();
            s.commit(
                "edit",
                vec![Change::set(
                    fid,
                    crate::function::FUNCTION_TEXT_KEY,
                    Value::MlText(MlText::single(crate::value::Lang::new("en"), k.to_string())),
                )],
            )
            .unwrap();
            let data = Completion {
                index: scheme.next(indices(&s.doc)),
                user: "me".into(),
                date,
                ..Default::default()
            };
            let c = complete_pages(&s.doc, &[page], &data, &scheme);
            s.commit_system("complete", c).unwrap();
        }
        assert_eq!(pages_of(&s.doc, "R2").len(), 1);
        let ids: Vec<ObjectId> = revisions(&s.doc)[..2].iter().map(|r| r.id).collect();
        let c = merge(&s.doc, &ids, "R1+2", &MlText::default()).unwrap();
        s.commit_system("merge", c).unwrap();
        let revs = revisions(&s.doc);
        assert_eq!(
            revs.iter()
                .map(|r| (r.name.as_str(), r.date))
                .collect::<Vec<_>>(),
            [("R1+2", 10), ("R3", 30)],
            "the oldest date"
        );
        assert_eq!(pages_of(&s.doc, "R1+2").len(), 2);
        assert_eq!(
            pages_of(&s.doc, "R1+2")
                .iter()
                .map(|p| p.date)
                .collect::<Vec<_>>(),
            [10, 20]
        );
        let proj = s.doc.get(root).unwrap();
        assert_eq!(
            proj.props
                .get(PROJECT_REVISION_KEY, 1)
                .and_then(Value::as_text),
            Some("R1+2")
        );
        assert_eq!(
            proj.props
                .get(PROJECT_REVISION_KEY, 2)
                .and_then(Value::as_text),
            Some("R3")
        );
        assert!(proj.props.get(PROJECT_REVISION_KEY, 3).is_none());
        let c = delete_latest(&s.doc).unwrap();
        s.commit_system("delete", c).unwrap();
        assert_eq!(revisions(&s.doc).len(), 1);
        assert!(pages_of(&s.doc, "R3").is_empty());
        assert_eq!(
            completions(s.doc.get(page).unwrap()),
            [1, 2],
            "R3's slot erased"
        );
        assert_eq!(
            s.doc
                .get(fid)
                .unwrap()
                .get(crate::function::FUNCTION_TEXT_KEY)
                .and_then(Value::as_ml)
                .and_then(|m| m.get_exact(&crate::value::Lang::new("en"))),
            Some("2"),
            "the change stays"
        );
        let c = edit_revision(&s.doc, revisions(&s.doc)[0].id, "Base", &MlText::default()).unwrap();
        s.commit_system("rename", c).unwrap();
        assert_eq!(pages_of(&s.doc, "Base").len(), 2);
    }

    #[test]
    fn edits_leave_revision_markers_and_deletions_a_deletion_marker() {
        // PDAT-047: an inserted element is marked added (and stays so when changed), an
        // older one changed; PDAT-049 AC: deleting a function in a revision project leaves a
        // marker with its tag and user; PDAT-050: deleting the markers clears them.
        let (mut s, root, page) = project();
        s.author = "alice".into();
        let mut old = Object::new(crate::function::CLASS);
        old.parent = Some(page);
        old.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Point {
                at: seized_geom::Point::new(10.0, 20.0),
            }),
        );
        old.props.insert_raw(
            crate::identifier::Block::Device.key(),
            0,
            Value::Text("K1".into()),
        );
        let old_id = old.id;
        s.commit("old", vec![Change::Insert(old)]).unwrap();
        let (_, c) = generate(&s.doc, root, "R1", &MlText::default(), "me", 1).unwrap();
        s.commit_system("rev", c).unwrap();
        assert!(
            marker(s.doc.get(old_id).unwrap()).is_none(),
            "before the revision: none"
        );
        let mut new = Object::new(crate::function::CLASS);
        new.parent = Some(page);
        let new_id = new.id;
        s.commit("new", vec![Change::Insert(new)]).unwrap();
        let text = |t: &str| Value::MlText(MlText::single(crate::value::Lang::new("en"), t));
        s.commit(
            "edit",
            vec![
                Change::set(new_id, crate::function::FUNCTION_TEXT_KEY, text("a")),
                Change::set(old_id, crate::function::FUNCTION_TEXT_KEY, text("b")),
            ],
        )
        .unwrap();
        assert_eq!(marker(s.doc.get(new_id).unwrap()), Some(Marker::Added));
        assert_eq!(marker(s.doc.get(old_id).unwrap()), Some(Marker::Changed));
        s.commit("delete", vec![Change::Remove(old_id)]).unwrap();
        let d = s
            .doc
            .of_class(DELETION_CLASS)
            .next()
            .expect("a deletion marker");
        assert_eq!(d.parent, Some(page));
        assert_eq!(d.text(DELETED_NAME_KEY), "K1");
        assert_eq!(d.text(DELETED_BY_KEY), "alice");
        assert_eq!(
            crate::graphics::shape_of(d).map(|sh| sh.bounds().min),
            Some(seized_geom::Point::new(10.0, 20.0))
        );
        let c = clear_markers(&s.doc, None);
        s.commit_system("clear", c).unwrap();
        assert!(s.doc.of_class(DELETION_CLASS).next().is_none());
        assert!(marker(s.doc.get(new_id).unwrap()).is_none());
    }

    #[test]
    fn markers_take_the_template_text_and_deleted_pages_are_listed() {
        // EDT-048, PDAT-052: the marker text comes from the project's template; PDAT-049: a
        // page deleted in a revision project is listed with its revision, user and date,
        // and the list's index, description and reason are edited.
        let (mut s, root, page) = project();
        s.author = "bob".into();
        let (_, c) = generate(&s.doc, root, "R1", &MlText::default(), "me", 1).unwrap();
        s.commit_system("rev", c).unwrap();
        s.commit_system(
            "template",
            vec![Change::set(
                root,
                MARKER_TEMPLATE_KEY,
                Value::Text("Changed in <revision>".into()),
            )],
        )
        .unwrap();
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(page);
        let fid = f.id;
        s.commit("new", vec![Change::Insert(f)]).unwrap();
        assert_eq!(
            s.doc.get(fid).unwrap().text(MARKER_TEXT_KEY),
            "Changed in R1"
        );
        let mut gone = Object::new(class::PAGE);
        gone.parent = Some(root);
        gone.props
            .insert_raw("page_name", 0, Value::Text("9".into()));
        gone.props.insert_raw(
            crate::identifier::Block::FunctionDesignation.key(),
            0,
            Value::Text("A1".into()),
        );
        let gid = gone.id;
        s.commit("page", vec![Change::Insert(gone)]).unwrap();
        assert!(deleted_pages(&s.doc).is_empty());
        s.commit("delete", vec![Change::Remove(gid)]).unwrap();
        let mut list = deleted_pages(&s.doc);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].page, "=A1/9", "the full name");
        assert_eq!(list[0].revision, "R1");
        assert_eq!(list[0].user, "bob");
        assert!(list[0].date > 0);
        list[0].index = "B".into();
        list[0].reason = "obsolete\tpage".into();
        let c: Vec<_> = set_deleted_pages(&s.doc, &list).into_iter().collect();
        s.commit_system("edit", c).unwrap();
        let back = deleted_pages(&s.doc);
        assert_eq!(back[0].index, "B");
        assert_eq!(back[0].reason, "obsolete page", "separators are cleaned");
        assert_eq!(back[0].page, "=A1/9");
    }

    #[test]
    fn markers_adjust_to_the_object_or_keep_a_fixed_size() {
        // PDAT-048 AC: switched to a fixed size, markers stop scaling with objects.
        use seized_geom::{Point, Rect};
        let small = Rect::from_corners(Point::new(0.0, 0.0), Point::new(2.0, 2.0));
        let big = Rect::from_corners(Point::new(0.0, 0.0), Point::new(40.0, 10.0));
        assert_eq!(marker_rect(big, false, 5.0), big, "adjusted");
        let m = marker_rect(small, false, 5.0);
        assert_eq!((m.width(), m.height()), (5.0, 5.0), "the minimum size");
        assert_eq!(m.center(), small.center());
        let f = marker_rect(big, true, 5.0);
        assert_eq!((f.width(), f.height()), (5.0, 5.0), "fixed");
        assert_eq!(f.center(), big.center());
    }

    #[test]
    fn inserted_pages_lose_their_revision_data() {
        // MAC-025: without "keep", a pasted page arrives without draft mark and data.
        let mut page = Object::new(class::PAGE);
        page.props.insert_raw(DRAFT_KEY, 0, Value::Bool(true));
        page.props.insert_raw(INDEX_KEY, 1, Value::Text("A".into()));
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let mut c = vec![Change::Insert(page)];
        strip_inserted(&mut c);
        let Change::Insert(p) = &c[0] else { panic!() };
        assert!(p.get(DRAFT_KEY).is_none() && completions(p).is_empty());
        assert_eq!(p.text("page_name"), "1");
    }

    #[test]
    fn never_complete_types_are_skipped_and_always_complete_ones_taken() {
        // PDAT-052.
        let (s, _, page) = project();
        let kind = crate::page::PageType::SchematicMultiLine.key().to_string();
        assert!(
            to_complete(&s.doc, &[page], &[], &[]).is_empty(),
            "unchanged"
        );
        assert_eq!(
            to_complete(&s.doc, &[page], std::slice::from_ref(&kind), &[]),
            [page]
        );
        assert!(
            to_complete(
                &s.doc,
                &[page],
                std::slice::from_ref(&kind),
                std::slice::from_ref(&kind)
            )
            .is_empty()
        );
    }

    #[test]
    fn index_schemes_count_like_spreadsheet_columns() {
        // PDAT-054 AC: the set A, K, S gives AA after S.
        let s = IndexScheme::parse("A,K,S", 0, '0').unwrap();
        let seq: Vec<String> = (1..=7).map(|n| s.format(n)).collect();
        assert_eq!(seq, ["A", "K", "S", "AA", "AK", "AS", "KA"]);
        assert_eq!(s.next(["S"]), "AA");
        assert_eq!(
            s.next(["K", "A", "x"]),
            "S",
            "unreadable indices are passed over"
        );
        let d = IndexScheme::parse("Rev[0-9]", 2, '0').unwrap();
        assert_eq!(d.next(["Rev01", "Rev09"]), "Rev10");
        assert_eq!(d.next([]), "Rev01");
        let z = IndexScheme::parse("A-Z", 0, '0').unwrap();
        assert_eq!(z.next(["Z"]), "AA");
        assert!(IndexScheme::parse("[#]", 0, '0').is_err());
    }
}
