//! Macros (T6.1, ADR-0086; spec MAC-001, MAC-013): window, symbol and page macros as files
//! of the project database format, each name holding up to 26 variants A–Z.
//!
//! A macro file's document holds one [`FILE_CLASS`] object (name and kind) and below it one
//! [`VARIANT_CLASS`] object per variant: its letter, representation type, description,
//! version, source project, "to page scale", the DTs its components showed when saved
//! (ADR-0022) and the data of the page it came from. The variant's elements sit below it,
//! their coordinates relative to the handle. This module reads and builds those objects;
//! `seized_store::macro_file` reads and writes the files.

use serde::{Deserialize, Serialize};

use crate::adoption::{OwnDt, Snapshot};
use crate::command::Change;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The object naming a macro file's macro.
pub const FILE_CLASS: &str = "macro_file";
/// One variant of the macro.
pub const VARIANT_CLASS: &str = "macro_variant";

const NAME_KEY: &str = "macro.name";
const KIND_KEY: &str = "macro.kind";
const LETTER_KEY: &str = "macro.variant";
const REPRESENTATION_KEY: &str = "macro.representation_type";
const DESCRIPTION_KEY: &str = "macro.description";
const VERSION_KEY: &str = "macro.version";
const SOURCE_KEY: &str = "macro.source_project";
const TO_PAGE_SCALE_KEY: &str = "macro.to_page_scale";
const DTS_KEY: &str = "macro.dts";
/// The symbol libraries of the source project, in its order (DEV-019), one per line.
const LIBRARIES_KEY: &str = "macro.libraries";
/// The standard a generated schematic macro was generated for (MD-012).
const COMPANY_STANDARD_KEY: &str = "macro.company_standard";
const STANDARD_KEY: &str = "macro.standard";
/// The CAD format a macro was converted from (MAC-016): `DXF` or `DWG`.
const SOURCE_FORMAT_KEY: &str = "macro.source_format";
/// The named property arrangements its objects reference (ADR-0103), an arrangement
/// container's text.
const ARRANGEMENTS_KEY: &str = "macro.arrangements";
/// Where the handle lay on the page the variant was saved from (BLD-011: a generator places
/// a macro "as stored" there).
const ORIGIN_KEY: &str = "macro.origin";
/// The variant's parts data assignment (MAC-014), as TOML.
const PARTS_DATA_KEY: &str = "macro.parts_data_assignment";
/// On every inserted object (ADR-0086): the insertion, its macro file and variant, and where
/// its handle went, so exchanging the variant or updating the macro finds and replaces it.
pub const INSTANCE_KEY: &str = "macro.instance";
pub const SOURCE_FILE_KEY: &str = "macro.file";
pub const HANDLE_KEY: &str = "macro.handle";
/// On inserted objects: the macro file's object each is a copy of (MAC-010: its Macro ID),
/// so updating from the same variant pairs old and new objects exactly.
pub const OBJECT_KEY: &str = "macro.object";
/// On a page object below a variant: the data of the page the macro came from.
const PAGE_DATA_KEY: &str = "macro.page_data";

/// On an inserted function: the insertion it came from (`macro_id`, ADR-0086).
pub const FUNCTION_MACRO_KEY: &str = "macro_id";
/// On an inserted connection: the macro and variant it came from.
pub const CONNECTION_MACRO_KEY: &str = "macro";

/// The kinds of macro (MAC-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Window,
    Symbol,
    Page,
    /// A 3D macro (P3D-044, ADR-0131): items of a layout space.
    Layout3d,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Window, Kind::Symbol, Kind::Page, Kind::Layout3d];

    /// The file extension (ADR-0086: the spec's `.op*m` carry the retired product name).
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Window => "sschwm",
            Kind::Symbol => "sschsm",
            Kind::Page => "sschpm",
            Kind::Layout3d => "sschlm",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Kind::Window => "window",
            Kind::Symbol => "symbol",
            Kind::Page => "page",
            Kind::Layout3d => "layout3d",
        }
    }

    pub fn from_key(k: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|x| x.key() == k)
    }

    /// The kind of a macro file, by its extension.
    pub fn of_path(path: &std::path::Path) -> Option<Kind> {
        let ext = path.extension()?.to_str()?;
        Kind::ALL
            .into_iter()
            .find(|k| k.extension().eq_ignore_ascii_case(ext))
    }

    /// English name for people.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Window => "Window macro",
            Kind::Symbol => "Symbol macro",
            Kind::Page => "Page macro",
            Kind::Layout3d => "3D macro",
        }
    }
}

/// The variant inserted on a page of type `t` without asking (FLU-036): of variants that
/// include a fluid power one and a multi-line one, the fluid variant on fluid pages and the
/// multi-line one elsewhere. None when the variants do not differ that way.
pub fn variant_for_page(variants: &[Variant], t: crate::PageType) -> Option<char> {
    use crate::function::Representation as R;
    let of = |r: R| {
        variants
            .iter()
            .find(|v| v.representation == Some(r.code()))
            .map(|v| v.letter)
    };
    let (fluid, ml) = (of(R::FluidPower)?, of(R::MultiLine)?);
    Some(if crate::trade::is_fluid_page(t) {
        fluid
    } else {
        ml
    })
}

/// The variant letters (MAC-001).
pub const LETTERS: std::ops::RangeInclusive<char> = 'A'..='Z';

/// What describes a variant (MAC-001, MAC-013).
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub letter: char,
    /// The representation type of its functions, as a code of
    /// [`crate::function::REPRESENTATION_KEY`]'s values; page macros have none.
    pub representation: Option<i64>,
    pub description: String,
    pub version: String,
    pub source_project: String,
    /// The macro keeps its apparent size on pages of any scale.
    pub to_page_scale: bool,
    /// The symbol libraries of the project it was saved from, in that project's order
    /// (DEV-019: a missing library is taken from the same position in the target).
    pub libraries: Vec<String>,
    /// Properties of its objects bound to the data of the part it is inserted for
    /// (MAC-014), keyed by the stored objects' ids.
    pub parts_data: crate::parts_data::Assignments,
    /// The company standard or standard it was generated for (MD-012); empty: none.
    pub company_standard: String,
    pub standard: String,
    /// The CAD format it was converted from (MAC-016), `DXF` or `DWG`; empty: drawn here.
    pub source_format: String,
    /// The named property arrangements its objects reference, as an arrangement container
    /// (ADR-0103); empty: none.
    pub arrangements: String,
    /// Where its handle lay on the page it was saved from; none for macros saved before it
    /// was recorded.
    pub origin: Option<seized_geom::Point>,
}

impl Variant {
    pub fn new(letter: char) -> Variant {
        Variant {
            letter,
            representation: None,
            description: String::new(),
            version: String::new(),
            source_project: String::new(),
            to_page_scale: true,
            libraries: Vec::new(),
            parts_data: Default::default(),
            company_standard: String::new(),
            standard: String::new(),
            source_format: String::new(),
            arrangements: String::new(),
            origin: None,
        }
    }

    fn of(o: &Object) -> Option<Variant> {
        let letter = o.text(LETTER_KEY).chars().next()?;
        Some(Variant {
            letter,
            representation: o.get(REPRESENTATION_KEY).and_then(Value::as_int),
            description: o.text(DESCRIPTION_KEY).to_string(),
            version: o.text(VERSION_KEY).to_string(),
            source_project: o.text(SOURCE_KEY).to_string(),
            to_page_scale: !matches!(o.get(TO_PAGE_SCALE_KEY), Some(Value::Bool(false))),
            libraries: o
                .text(LIBRARIES_KEY)
                .lines()
                .map(str::to_string)
                .filter(|l| !l.is_empty())
                .collect(),
            parts_data: crate::parts_data::Assignments::from_text(o.text(PARTS_DATA_KEY)),
            company_standard: o.text(COMPANY_STANDARD_KEY).to_string(),
            standard: o.text(STANDARD_KEY).to_string(),
            source_format: o.text(SOURCE_FORMAT_KEY).to_string(),
            arrangements: o.text(ARRANGEMENTS_KEY).to_string(),
            origin: match o.get(ORIGIN_KEY) {
                Some(Value::Shape(seized_geom::Shape::Point { at })) => Some(*at),
                _ => None,
            },
        })
    }

    fn write(&self, o: &mut Object) {
        let p = &mut o.props;
        p.insert_raw(LETTER_KEY, 0, Value::Text(self.letter.to_string()));
        if let Some(r) = self.representation {
            p.insert_raw(REPRESENTATION_KEY, 0, Value::Int(r));
        }
        for (k, v) in [
            (DESCRIPTION_KEY, &self.description),
            (VERSION_KEY, &self.version),
            (SOURCE_KEY, &self.source_project),
            (COMPANY_STANDARD_KEY, &self.company_standard),
            (STANDARD_KEY, &self.standard),
            (SOURCE_FORMAT_KEY, &self.source_format),
            (ARRANGEMENTS_KEY, &self.arrangements),
        ] {
            if !v.is_empty() {
                p.insert_raw(k, 0, Value::Text(v.clone()));
            }
        }
        p.insert_raw(TO_PAGE_SCALE_KEY, 0, Value::Bool(self.to_page_scale));
        if let Some(at) = self.origin {
            p.insert_raw(
                ORIGIN_KEY,
                0,
                Value::Shape(seized_geom::Shape::Point { at }),
            );
        }
        if !self.libraries.is_empty() {
            p.insert_raw(LIBRARIES_KEY, 0, Value::Text(self.libraries.join("\n")));
        }
        if !self.parts_data.is_empty() {
            p.insert_raw(PARTS_DATA_KEY, 0, Value::Text(self.parts_data.to_text()));
        }
    }
}

/// The macro a file's document holds: its name and kind.
pub fn header(doc: &Document) -> Option<(String, Kind)> {
    let o = doc.of_class(FILE_CLASS).next()?;
    Some((
        o.text(NAME_KEY).to_string(),
        Kind::from_key(o.text(KIND_KEY))?,
    ))
}

/// The variants of a macro file's document, by letter.
pub fn variants(doc: &Document) -> Vec<Variant> {
    let mut v: Vec<Variant> = doc
        .of_class(VARIANT_CLASS)
        .filter_map(Variant::of)
        .collect();
    v.sort_by_key(|x| x.letter);
    v
}

fn variant_object(doc: &Document, letter: char) -> Option<&Object> {
    doc.of_class(VARIANT_CLASS)
        .find(|o| o.text(LETTER_KEY).starts_with(letter))
}

/// The changes making `doc` (a new macro file's, or an existing one's) hold variant
/// `variant` of macro `name` of `kind`: the file object when it has none, the variant
/// replacing one of the same letter, with `elements` (the copies to store, already relative
/// to the handle, ADR-0086), the DTs noted for them and the source page's data. Refused for
/// another macro's file, or another kind's.
pub fn store_variant(
    doc: &Document,
    name: &str,
    kind: Kind,
    variant: &Variant,
    elements: Vec<Object>,
    dts: &Snapshot,
    page: Option<&Object>,
) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    let file = match doc.of_class(FILE_CLASS).next() {
        Some(f) => {
            if Kind::from_key(f.text(KIND_KEY)) != Some(kind) {
                return Err(format!("The file holds a {}", f.text(KIND_KEY)));
            }
            f.id
        }
        None => {
            let mut f = Object::new(FILE_CLASS);
            f.props
                .insert_raw(NAME_KEY, 0, Value::Text(name.to_string()));
            f.props
                .insert_raw(KIND_KEY, 0, Value::Text(kind.key().into()));
            let id = f.id;
            changes.push(Change::Insert(f));
            id
        }
    };
    if let Some(old) = variant_object(doc, variant.letter) {
        changes.extend(remove_tree(doc, old.id));
    }
    let mut v = Object::new(VARIANT_CLASS);
    v.parent = Some(file);
    variant.write(&mut v);
    v.props
        .insert_raw(DTS_KEY, 0, Value::Text(snapshot_to_text(dts)));
    let vid = v.id;
    changes.push(Change::Insert(v));
    if let Some(page) = page {
        let mut p = Object::new(class::PAGE);
        p.props = page.props.clone();
        p.parent = Some(vid);
        p.props.insert_raw(PAGE_DATA_KEY, 0, Value::Bool(true));
        changes.push(Change::Insert(p));
    }
    changes.extend(crate::own_definitions::companions(
        doc,
        &elements,
        Some(file),
    ));
    let ids: std::collections::HashSet<ObjectId> = elements.iter().map(|o| o.id).collect();
    for mut o in elements {
        // Top-level elements below the variant; deeper objects keep their parents.
        if o.parent.is_none_or(|p| !ids.contains(&p)) {
            o.parent = Some(vid);
        }
        changes.push(Change::Insert(o));
    }
    Ok(changes)
}

/// The changes removing variant `letter`; the last one stays, as a macro file holds at least
/// one.
pub fn delete_variant(doc: &Document, letter: char) -> Result<Vec<Change>, String> {
    let v =
        variant_object(doc, letter).ok_or_else(|| format!("The macro has no variant {letter}"))?;
    if variants(doc).len() < 2 {
        return Err("The macro has only this variant: delete its file instead".into());
    }
    Ok(remove_tree(doc, v.id))
}

/// The changes removing the variants of representation type `representation` (a code), and
/// whether any variant stays (AUTO-044).
pub fn without_representation(doc: &Document, representation: i64) -> (Vec<Change>, bool) {
    let mut changes = Vec::new();
    let mut stays = false;
    for v in variants(doc) {
        if v.representation == Some(representation) {
            changes.extend(
                variant_object(doc, v.letter)
                    .into_iter()
                    .flat_map(|o| remove_tree(doc, o.id)),
            );
        } else {
            stays = true;
        }
    }
    (changes, stays)
}

/// The changes removing the variants `letters`.
pub fn without_letters(doc: &Document, letters: &[char]) -> Vec<Change> {
    letters
        .iter()
        .filter_map(|l| variant_object(doc, *l))
        .flat_map(|o| remove_tree(doc, o.id))
        .collect()
}

/// Removing `id` and everything below it, deepest first.
fn remove_tree(doc: &Document, id: ObjectId) -> Vec<Change> {
    let mut out = Vec::new();
    for c in doc.children(id).map(|c| c.id).collect::<Vec<_>>() {
        out.extend(remove_tree(doc, c));
    }
    out.push(Change::Remove(id));
    out
}

/// One variant as stored: what describes it, its elements (relative to the handle), the
/// DTs noted for them and the data of the page it came from.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub variant: Variant,
    pub objects: Vec<Object>,
    pub dts: Snapshot,
    pub page: Option<Object>,
}

/// Variant `letter` of a macro file's document.
pub fn load_variant(doc: &Document, letter: char) -> Option<Loaded> {
    let v = variant_object(doc, letter)?;
    let mut objects = Vec::new();
    let mut page = None;
    let mut stack: Vec<ObjectId> = vec![v.id];
    while let Some(id) = stack.pop() {
        for c in doc.children(id) {
            if c.class == class::PAGE && c.parent == Some(v.id) && c.get(PAGE_DATA_KEY).is_some() {
                let mut p = c.clone();
                p.props.remove(PAGE_DATA_KEY, 0);
                page = Some(p);
                continue;
            }
            objects.push(c.clone());
            stack.push(c.id);
        }
    }
    Some(Loaded {
        variant: Variant::of(v)?,
        dts: snapshot_from_text(v.text(DTS_KEY)),
        objects,
        page,
    })
}

/// Identifier blocks by key, as stored.
type StoredBlocks = Vec<(String, String)>;

#[derive(Serialize, Deserialize)]
struct StoredSnapshot {
    empty: Vec<(String, StoredBlocks)>,
    own: Vec<(String, StoredBlocks, String)>,
}

fn blocks_out(b: &[(Block, String)]) -> StoredBlocks {
    b.iter()
        .map(|(k, v)| (k.key().to_string(), v.clone()))
        .collect()
}

fn blocks_in(b: StoredBlocks) -> Vec<(Block, String)> {
    b.into_iter()
        .filter_map(|(k, v)| Some((Block::from_key(&k)?, v)))
        .collect()
}

/// The DTs noted with a variant as text (ADR-0022, ADR-0086).
pub fn snapshot_to_text(s: &Snapshot) -> String {
    let stored = StoredSnapshot {
        empty: s
            .empty
            .iter()
            .map(|(id, b)| (id.to_string(), blocks_out(b)))
            .collect(),
        own: s
            .own
            .iter()
            .map(|o| (o.id.to_string(), blocks_out(&o.blocks), o.shown.clone()))
            .collect(),
    };
    serde_json::to_string(&stored).expect("a snapshot serializes")
}

/// [`snapshot_to_text`] read back; nothing noted for text that does not parse.
pub fn snapshot_from_text(text: &str) -> Snapshot {
    let Ok(s) = serde_json::from_str::<StoredSnapshot>(text) else {
        return Snapshot::default();
    };
    Snapshot {
        empty: s
            .empty
            .into_iter()
            .filter_map(|(id, b)| Some((ObjectId::parse(&id)?, blocks_in(b))))
            .collect(),
        own: s
            .own
            .into_iter()
            .filter_map(|(id, b, shown)| {
                Some(OwnDt {
                    id: ObjectId::parse(&id)?,
                    blocks: blocks_in(b),
                    shown,
                })
            })
            .collect(),
    }
}

/// On a page of a page macro: its place among the macro's pages, and the DTs noted for it.
const PAGE_INDEX_KEY: &str = "macro.page_index";
const PAGE_DTS_KEY: &str = "macro.page_dts";
/// The page properties naming the macro a page came from (MAC-015).
pub const PAGE_MACRO_NAME_KEY: &str = "macro_name";
pub const PAGE_MACRO_SOURCE_KEY: &str = "macro_source_project";
/// Who inserted the page from its macro (MAC-015).
pub const PAGE_MACRO_INSERTED_BY_KEY: &str = "macro_inserted_by";

/// The objects storing copied pages as a page macro's variant (MAC-013, ADR-0086): each page
/// with everything on it, the page marked with its place, the DTs noted for it and the
/// macro it now comes from.
pub fn page_elements(
    copies: &[crate::page_copy::PageCopy],
    name: &str,
    source_project: &str,
) -> Vec<Object> {
    let mut out = Vec::new();
    for (k, c) in copies.iter().enumerate() {
        for (n, o) in c.objects.iter().enumerate() {
            let mut o = o.clone();
            if n == 0 {
                let p = &mut o.props;
                p.insert_raw(PAGE_INDEX_KEY, 0, Value::Int(k as i64));
                p.insert_raw(PAGE_DTS_KEY, 0, Value::Text(snapshot_to_text(&c.dts)));
                p.insert_raw(PAGE_MACRO_NAME_KEY, 0, Value::Text(name.to_string()));
                if !source_project.is_empty() {
                    p.insert_raw(
                        PAGE_MACRO_SOURCE_KEY,
                        0,
                        Value::Text(source_project.to_string()),
                    );
                }
            }
            out.push(o);
        }
    }
    let mut segments: Vec<Object> = Vec::new();
    for o in copies.iter().flat_map(|c| &c.segments) {
        if !segments.iter().any(|s| s.id == o.id) {
            segments.push(o.clone());
        }
    }
    crate::segment_carry::detached(out, &segments)
}

/// The pages a page macro's variant stores (MAC-015), in their order, as copies to paste.
pub fn page_copies(objects: &[Object]) -> Vec<crate::page_copy::PageCopy> {
    let ids: std::collections::HashSet<ObjectId> = objects.iter().map(|o| o.id).collect();
    let mut pages: Vec<&Object> = objects
        .iter()
        .filter(|o| o.class == class::PAGE && o.parent.is_none_or(|p| !ids.contains(&p)))
        .collect();
    pages.sort_by_key(|p| p.get(PAGE_INDEX_KEY).and_then(Value::as_int).unwrap_or(0));
    // The segments drawn on them (PRE-022) go with the first.
    let mut segments: Vec<Object> = objects
        .iter()
        .filter(|o| crate::segment_carry::is_carried(o, objects))
        .cloned()
        .collect();
    pages
        .into_iter()
        .map(|page| {
            let mut first = page.clone();
            let dts = snapshot_from_text(first.text(PAGE_DTS_KEY));
            first.props.remove(PAGE_INDEX_KEY, 0);
            first.props.remove(PAGE_DTS_KEY, 0);
            let mut out = vec![first];
            let mut at = 0;
            while at < out.len() {
                let id = out[at].id;
                out.extend(objects.iter().filter(|o| o.parent == Some(id)).cloned());
                at += 1;
            }
            crate::page_copy::PageCopy {
                objects: out,
                dts,
                embedded: Vec::new(),
                segments: std::mem::take(&mut segments),
            }
        })
        .collect()
}

/// Marks inserted objects with their insertion (ADR-0086): every object gets the insertion,
/// the macro file and variant and where the handle went; functions get `instance` as their
/// macro ID, connections the macro's name and variant (with `keep_nested`, MAC-024, a
/// connection of an inner macro keeps its own).
pub fn mark_inserted(
    changes: &mut [Change],
    name: &str,
    file: &str,
    letter: char,
    instance: &str,
    handle: seized_geom::Point,
    keep_nested: bool,
) {
    for c in changes {
        let Change::Insert(o) = c else { continue };
        let p = &mut o.props;
        p.insert_raw(INSTANCE_KEY, 0, Value::Text(instance.to_string()));
        p.insert_raw(SOURCE_FILE_KEY, 0, Value::Text(format!("{file}\n{letter}")));
        p.insert_raw(
            HANDLE_KEY,
            0,
            Value::Shape(seized_geom::Shape::Point { at: handle }),
        );
        if o.class == crate::function::CLASS {
            o.props
                .insert_raw(FUNCTION_MACRO_KEY, 0, Value::Text(instance.to_string()));
        } else if o.class == crate::connection::CLASS
            // MAC-024: with nested macro boxes included, an inner macro's connections keep
            // the macro they came from.
            && !(keep_nested && !o.text(CONNECTION_MACRO_KEY).is_empty())
        {
            o.props.insert_raw(
                CONNECTION_MACRO_KEY,
                0,
                Value::Text(format!("{name}/{letter}")),
            );
        }
    }
}

/// Marks each inserted copy among `changes` with the macro object it copies (`map`: macro
/// object to copy), its Macro ID (MAC-010).
pub fn mark_objects(changes: &mut [Change], map: &std::collections::HashMap<ObjectId, ObjectId>) {
    let source: std::collections::HashMap<ObjectId, ObjectId> =
        map.iter().map(|(from, to)| (*to, *from)).collect();
    for c in changes {
        if let Change::Insert(o) = c
            && let Some(from) = source.get(&o.id)
        {
            o.props
                .insert_raw(OBJECT_KEY, 0, Value::Text(from.to_string()));
        }
    }
}

/// How Update macros and Exchange macro variant carry a placed macro's data over (MAC-010,
/// the settings scheme).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UpdateOptions {
    /// Perform assignment preferably graphically: old and new functions paired by position.
    pub graphical: bool,
    /// Keep DT only: the new functions keep nothing of the old ones but their DT; else
    /// they keep the old ones' logical data and take only graphics from the macro.
    pub keep_dt_only: bool,
    /// Assign value sets again: placeholders of the updated macro get the value set last
    /// selected on their same-named predecessors (MAC-010).
    pub reassign_sets: bool,
}

impl UpdateOptions {
    pub fn to_values(self) -> std::collections::BTreeMap<String, Value> {
        [
            ("graphical".to_string(), Value::Bool(self.graphical)),
            ("keep_dt_only".to_string(), Value::Bool(self.keep_dt_only)),
            ("reassign_sets".to_string(), Value::Bool(self.reassign_sets)),
        ]
        .into_iter()
        .collect()
    }

    pub fn from_values(v: &std::collections::BTreeMap<String, Value>) -> UpdateOptions {
        let flag = |k: &str| matches!(v.get(k), Some(Value::Bool(true)));
        UpdateOptions {
            graphical: flag("graphical"),
            keep_dt_only: flag("keep_dt_only"),
            reassign_sets: flag("reassign_sets"),
        }
    }
}

/// Whether property `key` of a function is graphical (MAC-010): placement, geometry,
/// format and arrangement, its insertion's marks, what it is (definition and
/// representation type) and its grouping: what an update takes from the macro.
fn graphical_key(key: &str) -> bool {
    crate::component::PLACEMENT_KEYS.contains(&key)
        || [
            crate::graphics::GEOMETRY_KEY,
            crate::graphics::LINE_THICKNESS_KEY,
            crate::graphics::STACK_KEY,
            crate::layers::LAYER_KEY,
            crate::format::COLOR_KEY,
            crate::format::LINE_TYPE_KEY,
            crate::format::VISIBILITY_KEY,
            crate::format::FILL_KEY,
            crate::block_format::FORMAT_KEY,
            crate::groups::GROUP_KEY,
            crate::function::DEFINITION_KEY,
            crate::function::REPRESENTATION_KEY,
            INSTANCE_KEY,
            SOURCE_FILE_KEY,
            HANDLE_KEY,
            OBJECT_KEY,
            FUNCTION_MACRO_KEY,
        ]
        .contains(&key)
}

/// Pairs a placed macro's old functions with the new ones replacing them (MAC-010): the
/// same macro object first (Macro ID); then, graphically, the nearest of the same definition,
/// else the nearest; else the same definition in graphical order. Returns (new, old) index
/// pairs.
pub fn pair_for_update(old: &[Object], new: &[&Object], o: UpdateOptions) -> Vec<(usize, usize)> {
    let at = |x: &Object| crate::component::insertion_point(x).unwrap_or_default();
    let def = |x: &Object| crate::function::Function(x).definition_key().to_string();
    let mut used = vec![false; old.len()];
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (n, x) in new.iter().enumerate() {
        let id = x.text(OBJECT_KEY);
        if id.is_empty() {
            continue;
        }
        if let Some(k) = (0..old.len()).find(|k| !used[*k] && old[*k].text(OBJECT_KEY) == id) {
            used[k] = true;
            out.push((n, k));
        }
    }
    let mut rest: Vec<usize> = (0..new.len())
        .filter(|n| !out.iter().any(|(m, _)| m == n))
        .collect();
    let order = |p: seized_geom::Point| ((-p.y * 1000.0) as i64, (p.x * 1000.0) as i64);
    rest.sort_by_key(|n| order(at(new[*n])));
    for n in rest {
        let x = new[n];
        let free = |k: &usize| !used[*k];
        let pick = if o.graphical {
            let near = |same: bool| {
                (0..old.len())
                    .filter(free)
                    .filter(|k| !same || def(&old[*k]) == def(x))
                    .min_by(|a, b| {
                        at(&old[*a])
                            .distance(at(x))
                            .total_cmp(&at(&old[*b]).distance(at(x)))
                    })
            };
            near(true).or_else(|| near(false))
        } else {
            let mut same: Vec<usize> = (0..old.len())
                .filter(free)
                .filter(|k| def(&old[*k]) == def(x))
                .collect();
            same.sort_by_key(|k| order(at(&old[*k])));
            same.first().copied()
        };
        if let Some(k) = pick {
            used[k] = true;
            out.push((n, k));
        }
    }
    out
}

/// What new function `new` keeps of old function `old` it replaces (MAC-010): its DT; and,
/// unless only the DT is kept, its logical data as well (every property but the graphical
/// ones), the connection point designations only when `macro_designations` is off (MAC-006:
/// "take connection point designations into account" yes takes the macro's).
pub fn transfer(old: &Object, new: &mut Object, o: UpdateOptions, macro_designations: bool) {
    for b in crate::identifier::Block::ALL {
        match old.get(b.key()) {
            Some(v) => {
                new.props.insert_raw(b.key(), 0, v.clone());
            }
            None => {
                new.props.remove(b.key(), 0);
            }
        }
    }
    if o.keep_dt_only {
        return;
    }
    for (k, slot, v) in old.props.iter() {
        if graphical_key(k)
            || (macro_designations && k == crate::symbol::POINT_DESIGNATION)
            || crate::identifier::Block::ALL.iter().any(|b| b.key() == k)
        {
            continue;
        }
        new.props.insert_raw(k, slot, v.clone());
    }
}

/// A placed macro (MAC-010): its insertion's objects, the file and variant it came from and
/// where its handle lies.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub instance: String,
    pub file: String,
    pub letter: char,
    pub handle: seized_geom::Point,
    pub objects: Vec<ObjectId>,
}

/// The placed macro object `o` belongs to (MAC-010), with every object of that insertion.
pub fn placed_of(doc: &Document, o: &Object) -> Option<Placed> {
    let instance = o.text(INSTANCE_KEY);
    if instance.is_empty() {
        return None;
    }
    let mut source = o.text(SOURCE_FILE_KEY).lines();
    let file = source.next()?.to_string();
    let letter = source.next()?.chars().next()?;
    let handle = match o.get(HANDLE_KEY).and_then(Value::as_shape) {
        Some(seized_geom::Shape::Point { at }) => *at,
        _ => seized_geom::Point::new(0.0, 0.0),
    };
    let objects = doc
        .iter()
        .filter(|x| x.text(INSTANCE_KEY) == instance)
        .map(|x| x.id)
        .collect();
    Some(Placed {
        instance: instance.to_string(),
        file,
        letter,
        handle,
        objects,
    })
}

/// Points the components of `objects` at the project's libraries (DEV-019): a library the
/// project lacks by name is taken from the same position of `project` as it had in
/// `stored` (the source project's order). The libraries that could not be resolved, with
/// their positions at creation.
pub fn remap_libraries(
    objects: &mut [Object],
    stored: &[String],
    project: &[String],
) -> Vec<String> {
    let has = |l: &str| project.iter().any(|p| p.eq_ignore_ascii_case(l));
    let mut missing: Vec<String> = Vec::new();
    for o in objects {
        let lib = o.text(crate::component::LIBRARY_KEY).to_string();
        if lib.is_empty() || has(&lib) {
            continue;
        }
        let at = stored.iter().position(|s| s.eq_ignore_ascii_case(&lib));
        match at.and_then(|k| project.get(k)) {
            Some(target) => {
                o.props.insert_raw(
                    crate::component::LIBRARY_KEY,
                    0,
                    Value::Text(target.clone()),
                );
            }
            None => {
                let note = match at {
                    Some(k) => format!("{lib} ({})", k + 1),
                    None => lib,
                };
                if !missing.contains(&note) {
                    missing.push(note);
                }
            }
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn function(def: &str, dt: &str, x: f64, points: &[&str]) -> Object {
        let mut o = Object::new(crate::function::CLASS);
        o.props
            .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(def.into()));
        o.props.insert_raw(
            crate::identifier::Block::Device.key(),
            0,
            Value::Text(dt.into()),
        );
        o.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Point {
                at: seized_geom::Point::new(x, 0.0),
            }),
        );
        for (n, d) in points.iter().enumerate() {
            o.props.insert_raw(
                crate::symbol::POINT_DESIGNATION,
                n as u16 + 1,
                Value::Text((*d).into()),
            );
        }
        o
    }

    #[test]
    fn an_update_pairs_by_macro_id_then_as_the_scheme_says() {
        // MAC-010: the Macro ID pairs exactly; graphically the nearest wins over the
        // definition order; the default keeps the old logical data, Keep DT only the DT;
        // the designations come from the macro file when the box says so.
        let mut old_a = function("no", "K1", 0.0, &["13", "14"]);
        old_a
            .props
            .insert_raw("function_text", 0, Value::Text("Pump".into()));
        old_a
            .props
            .insert_raw(OBJECT_KEY, 0, Value::Text("m2".into()));
        let old_b = function("no", "K2", 50.0, &["23", "24"]);
        let old = vec![old_a, old_b];
        let mut new_1 = function("no", "", 49.0, &["33", "34"]);
        new_1
            .props
            .insert_raw(OBJECT_KEY, 0, Value::Text("m1".into()));
        let mut new_2 = function("no", "", 1.0, &["43", "44"]);
        new_2
            .props
            .insert_raw(OBJECT_KEY, 0, Value::Text("m2".into()));
        let new = [&new_1, &new_2];
        let by_def = UpdateOptions::default();
        let graphical = UpdateOptions {
            graphical: true,
            ..by_def
        };
        assert_eq!(
            pair_for_update(&old, &new, by_def),
            vec![(1, 0), (0, 1)],
            "the Macro ID first, then the rest"
        );
        // Other definitions (a terminal swapped for a plug): only graphical assignment pairs
        // them, the nearest to each.
        let swapped = [
            function("plug", "", 49.0, &[]),
            function("plug", "", 1.0, &[]),
        ];
        let swapped_refs = [&swapped[0], &swapped[1]];
        assert!(pair_for_update(&old, &swapped_refs, by_def).is_empty());
        assert_eq!(
            pair_for_update(&old, &swapped_refs, graphical),
            vec![(1, 0), (0, 1)],
            "nearest by position"
        );
        let mut kept = new_2.clone();
        transfer(&old[0], &mut kept, by_def, false);
        assert_eq!(kept.text(crate::identifier::Block::Device.key()), "K1");
        assert_eq!(kept.text("function_text"), "Pump");
        assert_eq!(
            kept.props.get(crate::symbol::POINT_DESIGNATION, 1),
            Some(&Value::Text("13".into())),
            "the schematic's designations"
        );
        assert!(
            crate::component::insertion_point(&kept).unwrap().x < 2.0,
            "the macro's place"
        );
        let mut from_file = new_2.clone();
        transfer(&old[0], &mut from_file, by_def, true);
        assert_eq!(
            from_file.props.get(crate::symbol::POINT_DESIGNATION, 1),
            Some(&Value::Text("43".into()))
        );
        let mut dt_only = new_2.clone();
        transfer(
            &old[0],
            &mut dt_only,
            UpdateOptions {
                keep_dt_only: true,
                ..by_def
            },
            false,
        );
        assert_eq!(dt_only.text(crate::identifier::Block::Device.key()), "K1");
        assert!(dt_only.text("function_text").is_empty());
        let back = UpdateOptions::from_values(&graphical.to_values());
        assert_eq!(back, graphical);
    }

    #[test]
    fn variants_are_stored_replaced_and_read_back() {
        // MAC-001: variants A and B under one name; storing A again replaces it.
        let mut doc = Document::new();
        let element = |x: f64| {
            let mut o = Object::new(crate::props::class::TEXT);
            o.props.insert_raw(
                crate::graphics::GEOMETRY_KEY,
                0,
                Value::Shape(seized_geom::Shape::Point {
                    at: seized_geom::pt(x, 0.0),
                }),
            );
            o
        };
        let mut dts = Snapshot::default();
        dts.own.push(OwnDt {
            id: ObjectId::new(),
            blocks: vec![(Block::Device, "K1".into())],
            shown: "-K1".into(),
        });
        for (letter, x) in [('A', 1.0), ('B', 2.0)] {
            let mut v = Variant::new(letter);
            v.description = format!("variant {letter}");
            v.representation = Some(0);
            let c = store_variant(
                &doc,
                "Motor",
                Kind::Window,
                &v,
                vec![element(x)],
                &dts,
                None,
            )
            .unwrap();
            for ch in c {
                if let Change::Insert(o) = ch {
                    doc.insert(o);
                }
            }
        }
        assert_eq!(header(&doc), Some(("Motor".into(), Kind::Window)));
        let letters: Vec<char> = variants(&doc).iter().map(|v| v.letter).collect();
        assert_eq!(letters, ['A', 'B']);
        let b = load_variant(&doc, 'B').unwrap();
        assert_eq!(b.variant.description, "variant B");
        assert_eq!(b.objects.len(), 1);
        assert_eq!(b.dts, dts, "the noted DTs round-trip");
        // Storing A again replaces its objects; another kind's file is refused.
        let mut v = Variant::new('A');
        v.description = "new A".into();
        let c = store_variant(&doc, "Motor", Kind::Window, &v, Vec::new(), &dts, None).unwrap();
        assert!(c.iter().any(|c| matches!(c, Change::Remove(_))));
        assert!(store_variant(&doc, "Motor", Kind::Symbol, &v, Vec::new(), &dts, None).is_err());
        assert_eq!(
            Kind::of_path(std::path::Path::new("x/M.SSCHWM")),
            Some(Kind::Window)
        );
    }
}
