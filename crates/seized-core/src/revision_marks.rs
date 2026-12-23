//! What an edit leaves behind in a revision project (PDAT-047…049, PDAT-052, ADR-0090,
//! ADR-0259): the markers of added and changed elements and of texts new in a report, the
//! deletion markers, the deleted pages, and what the program then asks the user for.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::revision::*;
use crate::settings::Settings;
use crate::value::{DisplayFormat, Lang, MlText, Value};

/// What the commit stage needs of the program's settings to track changes; the app gives it
/// to the session and renews it when a setting changes.
#[derive(Debug, Clone)]
pub struct Tracking {
    pub settings: Settings,
    pub display: DisplayFormat,
    /// The defined working section the user works in, as deleted pages name it.
    pub section: String,
}

impl Tracking {
    fn never_marked(&self) -> Vec<String> {
        page_types(&self.settings.text(NEVER_COMPLETE_SETTING))
    }
}

/// What edits left for the user to describe (PDAT-052): the pages that became drafts and
/// the objects that got a marker, since the program last asked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Unexplained {
    pub pages: BTreeSet<ObjectId>,
    pub marked: BTreeSet<ObjectId>,
}

impl Unexplained {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.marked.is_empty()
    }

    /// Takes in what the derived changes `derived` of an edit marked, as far as the
    /// project's settings ask for it.
    pub fn note(&mut self, tracking: &Tracking, derived: &[Change]) {
        let pages = tracking.settings.bool(PROMPT_DESCRIPTION_SETTING);
        let texts = tracking.settings.bool(PROMPT_TEXT_SETTING);
        for c in derived {
            match c {
                Change::SetProp { id, key, value, .. } if pages && key == DRAFT_KEY => {
                    if matches!(value, Some(Value::Bool(true))) {
                        self.pages.insert(*id);
                    }
                }
                Change::SetProp { id, key, .. } if texts && key == MARKER_KEY => {
                    self.marked.insert(*id);
                }
                _ => {}
            }
        }
    }
}

/// A deletion marker (PDAT-049): where a placed object was deleted, with what it was. Its
/// properties are indexed: objects deleted at one place share a marker, the last deleted at
/// index 1 and the first at the highest.
pub const DELETION_CLASS: &str = "deletion_marker";
pub const DELETED_NAME_KEY: &str = "deletion.name";
pub const DELETED_CLASS_KEY: &str = "deletion.class";
pub const DELETED_BY_KEY: &str = "deletion.user";
pub const DELETED_AT_KEY: &str = "deletion.date";

/// A page deleted in the revision project (PDAT-049): the page as it was, with the revision
/// data of its deletion in slot 1 of the properties completed pages keep theirs in, so the
/// revision overview reads both alike.
pub const DELETED_PAGE_CLASS: &str = "deleted_page";
/// The defined working section it was deleted in.
pub const DELETED_SECTION_KEY: &str = "deletion.section";

/// A deleted page as listed (PDAT-049).
#[derive(Debug, Clone, PartialEq)]
pub struct DeletedPage {
    pub id: ObjectId,
    pub page: String,
    pub section: String,
    pub revision: String,
    pub user: String,
    pub date: i64,
    pub index: String,
    pub description: MlText,
    pub reason: MlText,
}

/// The project's deleted pages (PDAT-049), in the order they were deleted.
pub fn deleted_pages(doc: &Document) -> Vec<DeletedPage> {
    let mut v: Vec<DeletedPage> = doc
        .of_class(DELETED_PAGE_CLASS)
        .map(|o| {
            let at = |key: &str| {
                o.props
                    .get(key, 1)
                    .and_then(Value::as_text)
                    .unwrap_or("")
                    .to_string()
            };
            let ml = |key: &str| {
                o.props
                    .get(key, 1)
                    .and_then(Value::as_ml)
                    .cloned()
                    .unwrap_or_default()
            };
            DeletedPage {
                id: o.id,
                page: o.text(crate::derived::PAGE_NAME_FULL_KEY).to_string(),
                section: o.text(DELETED_SECTION_KEY).to_string(),
                revision: at(PAGE_REVISION_KEY),
                user: at(USER_KEY),
                date: o.props.get(DATE_KEY, 1).and_then(date_of).unwrap_or(0),
                index: at(INDEX_KEY),
                description: ml(DESCRIPTION_KEY),
                reason: ml(REASON_KEY),
            }
        })
        .collect();
    v.sort_by_key(|d| (d.date, d.id));
    v
}

/// The changes writing `rows`' index, description and reason, all the list lets a user edit
/// (PDAT-049).
pub fn set_deleted_pages(doc: &Document, rows: &[DeletedPage]) -> Vec<Change> {
    let before = deleted_pages(doc);
    let mut out = Vec::new();
    for r in rows {
        let Some(old) = before.iter().find(|o| o.id == r.id) else {
            continue;
        };
        let mut set = |key: &str, value: Option<Value>| {
            out.push(Change::SetProp {
                id: r.id,
                key: key.into(),
                slot: 1,
                value,
            });
        };
        if old.index != r.index {
            set(INDEX_KEY, Some(Value::Text(r.index.clone())));
        }
        for (key, was, now) in [
            (DESCRIPTION_KEY, &old.description, &r.description),
            (REASON_KEY, &old.reason, &r.reason),
        ] {
            if was != now {
                set(key, (!now.is_empty()).then(|| Value::MlText(now.clone())));
            }
        }
    }
    out
}

/// `page`, deleted, as the project keeps it.
fn deleted_page(
    root: ObjectId,
    page: &Object,
    revision: &str,
    author: &str,
    now: i64,
    tracking: Option<&Tracking>,
) -> Object {
    let structure = tracking
        .and_then(|t| crate::page::PageStructure::from_settings(&t.settings).ok())
        .unwrap_or_default();
    let mut o = Object::new(DELETED_PAGE_CLASS);
    o.parent = Some(root);
    // The project's own page properties may be deleted later; the entry keeps the others.
    let known = crate::props::PropertyRegistry::shared();
    for (k, slot, v) in page.props.iter() {
        if !is_bookkeeping(k) && known.get(DELETED_PAGE_CLASS, k).is_some() {
            o.props.insert_raw(k, slot, v.clone());
        }
    }
    let text = |t: &str| Value::Text(t.to_string());
    let language = tracking.map_or_else(|| Lang::new("en"), |t| t.display.source.clone());
    let name = crate::page::PageRef(page).full_name(&structure);
    let p = &mut o.props;
    p.insert_raw(crate::derived::PAGE_NAME_FULL_KEY, 0, Value::Text(name));
    if let Some(t) = tracking.filter(|t| !t.section.is_empty()) {
        p.insert_raw(DELETED_SECTION_KEY, 0, text(&t.section));
    }
    p.insert_raw(PAGE_REVISION_KEY, 1, text(revision));
    p.insert_raw(USER_KEY, 1, text(author));
    p.insert_raw(DATE_KEY, 1, Value::DateTime(now));
    p.insert_raw(INDEX_KEY, 1, text(""));
    p.insert_raw(
        DESCRIPTION_KEY,
        1,
        Value::MlText(MlText::single(language, "Page deleted")),
    );
    o
}

/// A page an edit put in the place of the page of the same name it removed: an updated
/// report's (RPT-022), whose pages are made anew.
pub(crate) struct Replaced<'a> {
    pub old: &'a Object,
    pub new: &'a Object,
    old_contents: Vec<&'a Object>,
    new_contents: Vec<&'a Object>,
}

impl Replaced<'_> {
    /// The new page prints as the old one did.
    pub fn unchanged(&self) -> bool {
        crate::report::page_signature(self.old, self.old_contents.iter().copied())
            == crate::report::page_signature(self.new, self.new_contents.iter().copied())
    }
}

/// The pages the edit `applied` (undone by `inverse`) replaced.
pub(crate) fn replaced<'a>(
    doc: &'a Document,
    applied: &[Change],
    inverse: &'a [Change],
) -> Vec<Replaced<'a>> {
    let removed: Vec<&Object> = inverse
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) if doc.get(o.id).is_none() => Some(o),
            _ => None,
        })
        .collect();
    // Every identifier of a page counts, whatever the project's structure shows of them.
    let every = crate::page::PageStructure::default();
    let name = |p: &Object| crate::page::PageRef(p).full_name(&every);
    let old: HashMap<String, &Object> = removed
        .iter()
        .filter(|o| o.class == class::PAGE)
        .map(|o| (name(o), *o))
        .collect();
    if old.is_empty() {
        return Vec::new();
    }
    applied
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) if o.class == class::PAGE => doc.get(o.id),
            _ => None,
        })
        .filter_map(|new| {
            let old = *old.get(&name(new))?;
            Some(Replaced {
                old,
                new,
                old_contents: removed
                    .iter()
                    .copied()
                    .filter(|o| o.parent == Some(old.id))
                    .collect(),
                new_contents: doc.children(new.id).collect(),
            })
        })
        .collect()
}

/// The derived changes giving a page made anew the revision data and draft mark of the page
/// it replaces (PDAT-038): updating a report forgets none of its completions.
pub fn keep_revision_data(doc: &Document, applied: &[Change], inverse: &[Change]) -> Vec<Change> {
    replaced(doc, applied, inverse)
        .into_iter()
        .flat_map(|r| {
            r.old
                .props
                .iter()
                .filter(|(k, slot, _)| is_bookkeeping(k) && r.new.props.get(k, *slot).is_none())
                .map(|(k, slot, v)| Change::SetProp {
                    id: r.new.id,
                    key: k.to_string(),
                    slot,
                    value: Some(v.clone()),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The marker an object has (PDAT-047).
pub fn marker(o: &Object) -> Option<Marker> {
    o.get(MARKER_KEY)
        .and_then(Value::as_int)
        .filter(|c| *c != 0)
        .map(Marker::from_code)
}

/// What a report prints as text element `o`: two generations of a report share it where a
/// row stayed, wherever it moved to.
fn printed(o: &Object) -> Option<String> {
    (o.class == class::TEXT).then(|| format!("{:?}", o.get(crate::text::CONTENT_KEY)))
}

/// What an edit marks: the markers found so far and the changes that write them.
struct Marks<'a> {
    doc: &'a Document,
    tracking: Option<&'a Tracking>,
    never: Vec<String>,
    template: Option<crate::block_format::BlockFormat>,
    seen: BTreeSet<ObjectId>,
    out: Vec<Change>,
}

impl Marks<'_> {
    /// Whether elements of `page` are marked at all: page types that are never completed
    /// show no markers (PDAT-038).
    fn on(&self, page: &Object) -> bool {
        page.class == class::PAGE
            && !self
                .never
                .iter()
                .any(|t| t == crate::page::PageRef(page).page_type().key())
    }

    /// Whether `o` is something markers apply to (PDAT-047): a page, or an element placed on
    /// one.
    fn markable(&self, o: &Object) -> bool {
        if o.class == class::PAGE {
            return self.on(o);
        }
        crate::graphics::ELEMENT_CLASSES.contains(&o.class.as_str())
            && o.parent
                .and_then(|p| self.doc.get(p))
                .is_some_and(|p| self.on(p))
    }

    /// Marks `id` with `m`; an added object stays added however often it changes.
    fn mark(&mut self, id: ObjectId, m: Marker) {
        let Some(o) = self.doc.get(id).filter(|o| self.markable(o)) else {
            return;
        };
        if !self.seen.insert(id) || marker(o) == Some(Marker::Added) || marker(o) == Some(m) {
            return;
        }
        self.out
            .push(Change::set(id, MARKER_KEY, Value::Int(m.code())));
        let Some(text) = self.text(o).filter(|t| o.text(MARKER_TEXT_KEY) != t) else {
            return;
        };
        self.out
            .push(Change::set(id, MARKER_TEXT_KEY, Value::Text(text)));
    }

    /// The automatic marker text of `o` (EDT-048, PDAT-052).
    fn text(&self, o: &Object) -> Option<String> {
        let (f, t) = (self.template.as_ref()?, self.tracking?);
        let ctx = crate::derived::Context::new(self.doc, &t.settings, t.display.clone());
        Some(f.evaluate(&ctx, o)).filter(|t| !t.is_empty())
    }

    /// The texts of an updated report page that no row of the report held before, marked as
    /// new in the report; the others keep the marker they had (PDAT-048).
    fn report(&mut self, pages: &[Replaced<'_>]) {
        let mut before: HashMap<String, Vec<&Object>> = HashMap::new();
        for o in pages.iter().flat_map(|r| &r.old_contents) {
            if let Some(t) = printed(o) {
                before.entry(t).or_default().push(o);
            }
        }
        for o in pages.iter().flat_map(|r| &r.new_contents) {
            let Some(t) = printed(o) else { continue };
            match before.get_mut(&t).and_then(Vec::pop) {
                None => self.mark(o.id, Marker::NewInReport),
                Some(old) if marker(old).is_some() => {
                    for key in [MARKER_KEY, MARKER_TEXT_KEY] {
                        if let Some(v) = old.get(key) {
                            self.out.push(Change::set(o.id, key, v.clone()));
                        }
                    }
                }
                Some(_) => {}
            }
        }
    }
}

/// The derived changes of an edit in a revision project (PDAT-047, PDAT-049): page
/// elements it inserted marked added, those it changed marked changed, the texts new in the
/// reports it updated marked so, and, when the project creates them, a deletion marker for
/// each placed element it deleted and an entry for each deleted page. `author` and `now`
/// name who deleted and when.
pub fn mark_changes(
    doc: &Document,
    applied: &[Change],
    inverse: &[Change],
    author: &str,
    now: i64,
    tracking: Option<&Tracking>,
) -> Vec<Change> {
    if state(doc) != State::Revision {
        return Vec::new();
    }
    let Some(root) = project(doc) else {
        return Vec::new();
    };
    let replaced = replaced(doc, applied, inverse);
    let mut marks = Marks {
        doc,
        tracking,
        never: tracking.map(Tracking::never_marked).unwrap_or_default(),
        template: crate::block_format::BlockFormat::from_text(root.text(MARKER_TEMPLATE_KEY))
            .ok()
            .filter(|f| !f.elements.is_empty()),
        seen: BTreeSet::new(),
        out: Vec::new(),
    };
    marks.report(&replaced);
    let anew = |id: Option<ObjectId>| replaced.iter().any(|r| Some(r.new.id) == id);
    let gone = |id: Option<ObjectId>| replaced.iter().any(|r| Some(r.old.id) == id);
    let mut deleted: Vec<&Object> = Vec::new();
    for c in applied {
        match c {
            // A deletion marker set down is no added object.
            Change::Insert(o) if o.class == DELETION_CLASS => {}
            Change::Insert(o) if anew(Some(o.id)) || anew(o.parent) => {}
            Change::Insert(o) => marks.mark(o.id, Marker::Added),
            Change::SetProp { id, key, .. } if !is_bookkeeping(key) => {
                // A page's own properties make it a draft; only its elements are marked.
                if doc.get(*id).is_some_and(|o| o.class != class::PAGE) {
                    marks.mark(*id, Marker::Changed);
                }
            }
            Change::SetParent { id, .. } => marks.mark(*id, Marker::Changed),
            Change::Remove(id) => deleted.extend(inverse.iter().find_map(|x| match x {
                Change::Insert(o) if o.id == *id => Some(o),
                _ => None,
            })),
            _ => {}
        }
    }
    let mut out = marks.out;
    if !matches!(root.get(DELETION_MARKERS_KEY), Some(Value::Bool(true))) {
        return out;
    }
    let latest = revisions(doc)
        .last()
        .map(|r| r.name.clone())
        .unwrap_or_default();
    for p in deleted
        .iter()
        .filter(|o| o.class == class::PAGE && !gone(Some(o.id)))
    {
        out.push(Change::Insert(deleted_page(
            root.id, p, &latest, author, now, tracking,
        )));
    }
    out.extend(deletion_markers(doc, &deleted, author, now));
    out
}

/// The deletion markers of the elements among `deleted` whose page stays (PDAT-049): one per
/// place, an earlier marker there taking the new deletions in. A marker deleted itself comes
/// back as it was: only [`crate::command::Session::commit_untracked`] deletes one for good.
fn deletion_markers(doc: &Document, deleted: &[&Object], author: &str, now: i64) -> Vec<Change> {
    let place = |o: &Object| {
        crate::graphics::shape_of(o)
            .map(|s| s.bounds().min)
            .unwrap_or_default()
    };
    // Places are compared to a thousandth of a millimetre.
    let cell = |page: ObjectId, at: seized_geom::Point| {
        let grid = |v: f64| (v * 1000.0).round() as i64;
        (page, grid(at.x), grid(at.y))
    };
    let mut out = Vec::new();
    let mut at_place: BTreeMap<_, (seized_geom::Point, Vec<&Object>)> = BTreeMap::new();
    for o in deleted {
        let Some(page) = o
            .parent
            .filter(|p| doc.get(*p).is_some_and(|p| p.class == class::PAGE))
        else {
            continue;
        };
        if o.class == DELETION_CLASS {
            out.push(Change::Insert((*o).clone()));
        } else if crate::graphics::ELEMENT_CLASSES.contains(&o.class.as_str()) {
            let at = place(o);
            let e = at_place.entry(cell(page, at)).or_insert((at, Vec::new()));
            e.1.push(o);
        }
    }
    for ((page, x, y), (at, gone)) in at_place {
        let earlier = doc
            .children(page)
            .filter(|o| o.class == DELETION_CLASS)
            .find(|o| cell(page, place(o)) == (page, x, y));
        let mut rows: Vec<[Value; 4]> = gone
            .iter()
            .rev()
            .map(|o| {
                let name: String = crate::identifier::DEVICE_BLOCKS
                    .iter()
                    .map(|b| o.text(b.key()))
                    .collect();
                [
                    Value::Text(name),
                    Value::Text(o.class.clone()),
                    Value::Text(author.to_string()),
                    Value::DateTime(now),
                ]
            })
            .collect();
        let mut d = earlier.cloned().unwrap_or_else(|| {
            let mut d = Object::new(DELETION_CLASS);
            d.parent = Some(page);
            d.props.insert_raw(
                crate::graphics::GEOMETRY_KEY,
                0,
                Value::Shape(seized_geom::Shape::Point { at }),
            );
            d
        });
        let count = (1..)
            .take_while(|s| d.props.get(DELETED_AT_KEY, *s).is_some())
            .count();
        rows.extend((1u16..).take(count).map(|slot| {
            DELETION_KEYS.map(|k| {
                d.props
                    .get(k, slot)
                    .cloned()
                    .unwrap_or_else(|| Value::Text(String::new()))
            })
        }));
        let changes = rows.into_iter().zip(1u16..).flat_map(|(row, slot)| {
            DELETION_KEYS
                .into_iter()
                .zip(row)
                .map(move |(k, v)| (k, slot, v))
        });
        if earlier.is_some() {
            let id = d.id;
            out.extend(changes.map(|(k, slot, v)| Change::SetProp {
                id,
                key: k.into(),
                slot,
                value: Some(v),
            }));
        } else {
            for (k, slot, v) in changes {
                d.props.insert_raw(k, slot, v);
            }
            out.push(Change::Insert(d));
        }
    }
    out
}

/// What a deletion marker keeps of each object deleted at its place.
const DELETION_KEYS: [&str; 4] = [
    DELETED_NAME_KEY,
    DELETED_CLASS_KEY,
    DELETED_BY_KEY,
    DELETED_AT_KEY,
];

/// Delete revision markers (PDAT-050) on `pages` (all when none): the markers and texts of
/// the pages and their objects cleared, the deletion markers removed.
pub fn clear_markers(doc: &Document, pages: Option<&[ObjectId]>) -> Vec<Change> {
    let on = |o: &Object| {
        let page = if o.class == class::PAGE {
            Some(o.id)
        } else {
            o.parent
        };
        page.is_some_and(|p| pages.is_none_or(|ps| ps.contains(&p)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_format::{BlockFormat, Element, Level, PropertyElement};
    use crate::command::Session;
    use crate::revision::tests::project;

    fn text1(t: &str) -> Value {
        Value::Text(t.into())
    }

    /// Tracking with the project settings `on` switched on and the never-complete page types
    /// `never`.
    fn tracking(on: &[&str]) -> Tracking {
        let mut settings = Settings::new(crate::settings::SettingsRegistry::standard());
        for key in on {
            settings.set(key, Value::Bool(true)).unwrap();
        }
        Tracking {
            display: DisplayFormat::from_settings(&settings, Lang::new("en")),
            settings,
            section: "Cabinet A".into(),
        }
    }

    /// The marker text template "Changed in " and the latest revision's name.
    fn template(s: &mut Session, root: ObjectId) {
        let f = BlockFormat {
            elements: vec![
                Element::Separator {
                    text: "Changed in ".into(),
                },
                Element::Property(PropertyElement {
                    path: vec![Level::Project],
                    key: LATEST_KEY.into(),
                    slot: 0,
                    options: Default::default(),
                }),
            ],
            ..Default::default()
        };
        s.commit_system(
            "template",
            vec![Change::set(root, MARKER_TEMPLATE_KEY, text1(&f.to_text()))],
        )
        .unwrap();
    }

    fn function(page: ObjectId, name: &str, at: (f64, f64)) -> Object {
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(page);
        let at = seized_geom::Point::new(at.0, at.1);
        f.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Point { at }),
        );
        f.props
            .insert_raw(crate::identifier::Block::Device.key(), 0, text1(name));
        f
    }

    fn revise(s: &mut Session, root: ObjectId) {
        let (_, c) = generate(&s.doc, root, "R1", &MlText::default(), "me", 1).unwrap();
        s.commit_system("rev", c).unwrap();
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
        assert_eq!(d.props.get(DELETED_NAME_KEY, 1), Some(&text1("K1")));
        assert_eq!(d.props.get(DELETED_BY_KEY, 1), Some(&text1("alice")));
        assert_eq!(
            crate::graphics::shape_of(d).map(|sh| sh.bounds().min),
            Some(seized_geom::Point::new(10.0, 20.0))
        );
        let c = clear_markers(&s.doc, None);
        s.commit_untracked("clear", c).unwrap();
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
        s.tracking = Some(tracking(&[]));
        template(&mut s, root);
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
        assert_eq!(list[0].section, "Cabinet A");
        assert!(list[0].date > 0);
        list[0].index = "B".into();
        list[0].reason = MlText::single(Lang::new("en"), "obsolete");
        let c = set_deleted_pages(&s.doc, &list);
        s.commit_system("edit", c).unwrap();
        let back = deleted_pages(&s.doc);
        assert_eq!(back[0].index, "B");
        assert_eq!(back[0].reason, list[0].reason);
        assert_eq!(back[0].page, "=A1/9");
    }

    #[test]
    fn deletions_at_one_place_share_a_marker_and_only_a_permanent_deletion_removes_it() {
        // PDAT-049: the first deleted object has the highest index; deleting the marker puts
        // it back as it was, deleting it permanently does not; moved, it is marked changed.
        let (mut s, root, page) = project();
        revise(&mut s, root);
        for name in ["K1", "K2"] {
            let f = function(page, name, (10.0, 20.0));
            let id = f.id;
            s.commit("new", vec![Change::Insert(f)]).unwrap();
            s.commit("delete", vec![Change::Remove(id)]).unwrap();
        }
        let markers =
            |s: &Session| -> Vec<Object> { s.doc.of_class(DELETION_CLASS).cloned().collect() };
        let one = markers(&s);
        assert_eq!(one.len(), 1);
        let name = |slot| one[0].props.get(DELETED_NAME_KEY, slot).cloned();
        assert_eq!(name(1), Some(text1("K2")));
        assert_eq!(name(2), Some(text1("K1")));
        s.commit("delete", vec![Change::Remove(one[0].id)]).unwrap();
        assert_eq!(markers(&s), one);
        let at = seized_geom::Point::new(50.0, 20.0);
        let moved = Value::Shape(seized_geom::Shape::Point { at });
        s.commit(
            "move",
            vec![Change::set(one[0].id, crate::graphics::GEOMETRY_KEY, moved)],
        )
        .unwrap();
        assert_eq!(marker(&markers(&s)[0]), Some(Marker::Changed));
        s.commit_untracked("for good", vec![Change::Remove(one[0].id)])
            .unwrap();
        assert!(markers(&s).is_empty());
        s.undo().unwrap();
        assert_eq!(markers(&s).len(), 1);
    }

    /// A report page `1` printing `rows`.
    fn report_page(root: ObjectId, block: ObjectId, rows: &[&str]) -> Vec<Change> {
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root);
        page.props.insert_raw("page_name", 0, text1("1"));
        page.props
            .insert_raw(crate::report::PAGE_BLOCK_KEY, 0, text1(&block.to_string()));
        let id = page.id;
        let mut out = vec![Change::Insert(page)];
        for (n, r) in rows.iter().enumerate() {
            let mut t = Object::new(class::TEXT);
            t.parent = Some(id);
            t.props.insert_raw(
                crate::text::CONTENT_KEY,
                0,
                Value::MlText(MlText::single(Lang::new("en"), *r)),
            );
            t.props.insert_raw(
                crate::graphics::GEOMETRY_KEY,
                0,
                Value::Shape(seized_geom::Shape::Point {
                    at: seized_geom::Point::new(10.0, 200.0 - 5.0 * n as f64),
                }),
            );
            out.push(Change::Insert(t));
        }
        out
    }

    #[test]
    fn an_updated_report_marks_what_is_new_in_it_and_keeps_its_revision_data() {
        // PDAT-048: new in report; PDAT-038: a report page that prints as before stays
        // completed, and its completions outlive the update.
        let (mut s, root, _) = project();
        let block = ObjectId::new();
        s.commit_system("report", report_page(root, block, &["K1", "K2"]))
            .unwrap();
        revise(&mut s, root);
        let report = |s: &Session| {
            s.doc
                .of_class(class::PAGE)
                .find(|p| crate::page::PageRef(p).name() == "1")
                .unwrap()
                .clone()
        };
        let scheme = IndexScheme::parse("A-Z", 0, '0').unwrap();
        let data = Completion {
            index: "A".into(),
            ..Default::default()
        };
        let c = complete_pages(&s.doc, &[report(&s).id], &data, &scheme);
        s.commit_system("complete", c).unwrap();
        let update = |s: &mut Session, rows: &[&str]| {
            let old = report(s).id;
            let mut c: Vec<Change> = s.doc.children(old).map(|o| Change::Remove(o.id)).collect();
            c.push(Change::Remove(old));
            c.extend(report_page(root, block, rows));
            s.commit_system("update", c).unwrap();
        };
        update(&mut s, &["K1", "K2"]);
        assert_eq!(index_of(&report(&s)), "A");
        assert!(drafts(&s.doc).is_empty(), "nothing changed");
        update(&mut s, &["K1", "K1.1", "K2"]);
        let marked = |s: &Session| -> Vec<(String, Marker)> {
            s.doc
                .children(report(s).id)
                .filter_map(|o| {
                    let t = o.get(crate::text::CONTENT_KEY)?.as_ml()?.clone();
                    let en = Lang::new("en");
                    Some((t.get(&en, &en)?.to_string(), marker(o)?))
                })
                .collect()
        };
        let new = vec![("K1.1".to_string(), Marker::NewInReport)];
        assert_eq!(marked(&s), new);
        assert_eq!(index_of(&report(&s)), "A");
        assert_eq!(drafts(&s.doc), [report(&s).id]);
        update(&mut s, &["K1.1", "K2"]);
        assert_eq!(marked(&s), new, "still marked after another update");
        assert!(deleted_pages(&s.doc).is_empty(), "no page went");
    }

    #[test]
    fn page_types_never_completed_show_no_markers_and_edits_ask_for_their_description() {
        // PDAT-038, PDAT-052.
        let (mut s, root, page) = project();
        revise(&mut s, root);
        let mut t = tracking(&[PROMPT_DESCRIPTION_SETTING, PROMPT_TEXT_SETTING]);
        s.tracking = Some(t.clone());
        let f = function(page, "K1", (10.0, 20.0));
        let first = f.id;
        s.commit("new", vec![Change::Insert(f)]).unwrap();
        assert_eq!(s.unexplained.pages, [page].into());
        assert_eq!(s.unexplained.marked, [first].into());
        s.unexplained = Default::default();
        t.settings
            .set(
                NEVER_COMPLETE_SETTING,
                text1(crate::page::PageType::SchematicMultiLine.key()),
            )
            .unwrap();
        s.tracking = Some(t);
        let f = function(page, "K2", (30.0, 20.0));
        let id = f.id;
        s.commit("new", vec![Change::Insert(f)]).unwrap();
        assert_eq!(marker(s.doc.get(id).unwrap()), None);
        assert!(s.unexplained.is_empty());
        // The description asked for is the completion's when the dialog has none.
        let why = Value::MlText(MlText::single(Lang::new("en"), "Relay added"));
        s.commit_system(
            "why",
            vec![Change::set(page, DRAFT_DESCRIPTION_KEY, why.clone())],
        )
        .unwrap();
        let scheme = IndexScheme::parse("A-Z", 0, '0').unwrap();
        let data = Completion {
            index: "A".into(),
            ..Default::default()
        };
        let c = complete_pages(&s.doc, &[page], &data, &scheme);
        s.commit_system("complete", c).unwrap();
        let p = s.doc.get(page).unwrap();
        assert_eq!(p.props.get(DESCRIPTION_KEY, 1), Some(&why));
        assert_eq!(p.get(DRAFT_DESCRIPTION_KEY), None);
    }
}
