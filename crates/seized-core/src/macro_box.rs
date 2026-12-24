//! Macro projects and macro boxes (T6.7, ADR-0087; spec MAC-002…007, MAC-009).
//!
//! A macro project is a project whose `project.type` setting says so. A macro box is a
//! closed outline on a page that delimits one macro and carries what its file is told:
//! name, variant, representation type, version, source and description, and a type of
//! usage that decides what generation and update take into account. Its content is derived:
//! every element of its page whose anchor its outline encloses, or, with manual object
//! assignment, the elements assigned to it.

use std::collections::HashSet;

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::Shape;

/// The project setting naming the project type (MAC-002).
pub const PROJECT_TYPE_SETTING: &str = "project.type";
/// Its value for a macro project; anything else is a schematic project.
pub const MACRO_PROJECT: &str = "macro";
pub const SCHEMATIC_PROJECT: &str = "schematic";

/// Whether the settings `s` make a macro project (MAC-002).
pub fn is_macro_project(s: &crate::settings::Settings) -> bool {
    s.text(PROJECT_TYPE_SETTING) == MACRO_PROJECT
}

/// How block properties and cross-references show in a macro project (UI-047).
pub const DISPLAY_BLOCK_SETTING: &str = "project.macros.display_block_properties";
pub const DISPLAY_XREF_SETTING: &str = "project.macros.display_cross_references";

/// How a property group shows in a macro project (UI-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Value,
    Name,
    Hide,
}

/// How property `key` shows by the settings `s` (UI-047): block properties and
/// cross-references by their macro-project modes in a macro project; everything else, and
/// everything in a schematic project, as its value.
pub fn display_of(s: &crate::settings::Settings, key: &str) -> Display {
    if !is_macro_project(s) {
        return Display::Value;
    }
    let setting = if key == crate::block_format::VALUE_KEY {
        DISPLAY_BLOCK_SETTING
    } else if key == crate::xref::KEY {
        DISPLAY_XREF_SETTING
    } else {
        return Display::Value;
    };
    match s.text(setting).as_str() {
        "name" => Display::Name,
        "hide" => Display::Hide,
        _ => Display::Value,
    }
}

/// The text `value` of property `key` as the editor and the navigators show it (UI-047):
/// itself, the property's name in angle brackets, or nothing.
pub fn shown(
    s: &crate::settings::Settings,
    registry: &crate::props::PropertyRegistry,
    key: &str,
    value: String,
) -> String {
    match display_of(s, key) {
        Display::Value => value,
        Display::Hide => String::new(),
        Display::Name => {
            let name = registry
                .get(crate::function::CLASS, key)
                .map_or(key, |d| d.name.as_str());
            format!("<{name}>")
        }
    }
}

pub const CLASS: &str = "macro_box";
pub const USAGE_KEY: &str = "macro_box.type_of_usage";
pub const NAME_KEY: &str = "macro_box.name";
pub const REPRESENTATION_KEY: &str = "macro_box.representation_type";
pub const VARIANT_KEY: &str = "macro_box.variant";
pub const VERSION_KEY: &str = "macro_box.version";
pub const SOURCE_PROJECT_KEY: &str = "macro_box.source_project";
pub const SOURCE_REFERENCE_KEY: &str = "macro_box.source_reference";
pub const DESCRIPTION_KEY: &str = "macro_box.description";
/// Manual object assignment (MAC-005, MAC-009): the content is the assigned objects.
pub const MANUAL_KEY: &str = "macro_box.manual_object_assignment";
/// The assigned objects' ids, one per line.
pub const MEMBERS_KEY: &str = "macro_box.assigned_objects";

crate::format::choice_enum!(
    /// A macro box's type of usage (MAC-003).
    Usage {
        NotSpecified = 0 => "Not specified",
        Defining = 1 => "Defining",
        Referencing = 2 => "Referencing",
        Subordinate = 3 => "Subordinate",
    }
);

impl Usage {
    /// Whether a box of this usage has its macro data edited (MAC-005: defining or not
    /// specified, in a macro project).
    pub fn editable(self) -> bool {
        matches!(self, Usage::NotSpecified | Usage::Defining)
    }

    /// The standard layer a box of this usage lies on (MAC-003).
    pub fn layer(self) -> i64 {
        match self {
            Usage::Defining => crate::layers::MACRO_BOXES_DEFINING,
            Usage::Referencing => crate::layers::MACRO_BOXES_REFERENCING,
            Usage::NotSpecified | Usage::Subordinate => crate::layers::MACRO_BOXES,
        }
    }
}

/// The usage of box `o`.
pub fn usage(o: &Object) -> Usage {
    Usage::from_code(o.get(USAGE_KEY).and_then(Value::as_int).unwrap_or(0))
}

/// Whether `o` is a macro box.
pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// A new macro box on `page` with outline `shape` (MAC-003): defining in a macro project,
/// variant A, its outline dash-dotted on its usage's layer.
pub fn new(page: ObjectId, shape: Shape, usage: Usage) -> (ObjectId, Change) {
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(shape));
    o.props.insert_raw(
        crate::format::LINE_TYPE_KEY,
        0,
        Value::Int(crate::format::LineType::DashDot.code()),
    );
    o.props.insert_raw(USAGE_KEY, 0, Value::Int(usage.code()));
    o.props.insert_raw(VARIANT_KEY, 0, Value::Text("A".into()));
    o.props
        .insert_raw(crate::layers::LAYER_KEY, 0, Value::Int(usage.layer()));
    (o.id, Change::Insert(o))
}

/// The box's parts data assignment (MAC-014), as TOML, keyed by its objects' ids.
pub const PARTS_DATA_KEY: &str = "macro_box.parts_data_assignment";

/// The parts data assignment of box `o` (MAC-014).
pub fn parts_data(o: &Object) -> crate::parts_data::Assignments {
    crate::parts_data::Assignments::from_text(o.text(PARTS_DATA_KEY))
}

/// The change storing `a` as box `id`'s parts data assignment.
pub fn set_parts_data(id: ObjectId, a: &crate::parts_data::Assignments) -> Change {
    Change::SetProp {
        id,
        key: PARTS_DATA_KEY.into(),
        slot: 0,
        value: (!a.is_empty()).then(|| Value::Text(a.to_text())),
    }
}

/// The box's Settings tab (MAC-006), as TOML.
pub const SETTINGS_KEY: &str = "macro_box.settings";
/// The Macro definition tab's rows after the first (MAC-007), as TOML: the first row is the
/// box's own name and description, so the two never differ.
pub const DEFINITION_KEY: &str = "macro_box.macro_definition";

/// A box setting that may defer to a project or user setting (MAC-004, MAC-006).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice3 {
    #[default]
    FromSettings,
    Yes,
    No,
}

impl Choice3 {
    pub const ALL: [Choice3; 3] = [Choice3::Yes, Choice3::No, Choice3::FromSettings];

    pub fn label(self) -> &'static str {
        match self {
            Choice3::Yes => "Yes",
            Choice3::No => "No",
            Choice3::FromSettings => "From settings",
        }
    }

    /// The value, `fallback` deciding "from settings".
    pub fn or(self, fallback: bool) -> bool {
        match self {
            Choice3::Yes => true,
            Choice3::No => false,
            Choice3::FromSettings => fallback,
        }
    }
}

/// A macro box's Settings tab (MAC-006).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    /// Generate protected group during insertion (MAC-004).
    #[serde(default)]
    pub protected_group: bool,
    /// Also insert macro box (MAC-004): falls back to the project's "Also insert macro boxes".
    #[serde(default)]
    pub insert_box: Choice3,
    /// Take connection point designations into account (MAC-006, DEV-061): falls back to
    /// the user setting.
    #[serde(default)]
    pub designations: Choice3,
    /// The active handle on the page, where the macro is held when inserted (MAC-006); none
    /// when inactive.
    #[serde(default)]
    pub handle: Option<(f64, f64)>,
}

/// The Settings tab of box `o`.
pub fn settings(o: &Object) -> Settings {
    toml::from_str(o.text(SETTINGS_KEY)).unwrap_or_default()
}

/// The change storing `s` as box `id`'s settings.
pub fn set_settings(id: ObjectId, s: &Settings) -> Change {
    Change::set(
        id,
        SETTINGS_KEY,
        Value::Text(toml::to_string(s).unwrap_or_default()),
    )
}

/// The default handle of box `o` (MAC-006): its upper left corner.
pub fn default_handle(o: &Object) -> Option<seized_geom::Point> {
    crate::graphics::shape_of(o).map(|s| {
        let b = s.bounds();
        seized_geom::Point::new(b.min.x, b.max.y)
    })
}

/// One row of the Macro definition tab (MAC-007).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MacroName {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct StoredNames {
    #[serde(default)]
    rows: Vec<MacroName>,
}

/// The macro names box `o` is stored under (MAC-007): its own name and description first,
/// then the further rows; rows without a name are left out.
pub fn macro_names(o: &Object) -> Vec<MacroName> {
    names_from(
        o.text(NAME_KEY),
        o.text(DESCRIPTION_KEY),
        o.text(DEFINITION_KEY),
    )
}

/// Name and description `name` and `description` and the rows of Macro definition `stored`;
/// rows without a name are left out.
pub(crate) fn names_from(name: &str, description: &str, stored: &str) -> Vec<MacroName> {
    let more: StoredNames = toml::from_str(stored).unwrap_or_default();
    std::iter::once(MacroName {
        name: name.to_string(),
        description: description.to_string(),
    })
    .chain(more.rows)
    .filter(|r| !r.name.trim().is_empty())
    .collect()
}

/// The changes storing `rows` as box `id`'s Macro definition tab (MAC-007): the first row
/// is the box's name and description.
pub fn set_macro_names(id: ObjectId, rows: &[MacroName]) -> Vec<Change> {
    names_to(id, [NAME_KEY, DESCRIPTION_KEY, DEFINITION_KEY], rows)
}

/// The changes storing `rows` on object `id` under the keys of the name, of the description
/// and of the further rows.
pub(crate) fn names_to(
    id: ObjectId,
    [name, description, definition]: [&str; 3],
    rows: &[MacroName],
) -> Vec<Change> {
    let text = |key: &str, v: &str| Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: (!v.trim().is_empty()).then(|| Value::Text(v.trim().to_string())),
    };
    let first = rows.first().cloned().unwrap_or_default();
    let more = StoredNames {
        rows: rows.iter().skip(1).cloned().collect(),
    };
    vec![
        text(name, &first.name),
        text(description, &first.description),
        Change::SetProp {
            id,
            key: definition.into(),
            slot: 0,
            value: (!more.rows.is_empty())
                .then(|| Value::Text(toml::to_string(&more).unwrap_or_default())),
        },
    ]
}

/// User settings for macros (MAC-024): nested macro boxes keep their macro names; the value
/// set dialog opens when inserting window macros (and pasting placeholders) and page macros.
pub const NESTED_BOXES_SETTING: &str = "user.macros.include_nested_boxes";
pub const VALUE_SETS_WINDOW_SETTING: &str = "user.macros.value_sets_window";
pub const VALUE_SETS_PAGE_SETTING: &str = "user.macros.value_sets_page";

/// The project setting "Also insert macro boxes" (GED-048, schematic projects).
pub const INSERT_BOXES_SETTING: &str = "project.macros.insert_macro_boxes";
/// The project setting "Insert macros referencing" (MAC-002, GED-048, macro projects).
pub const INSERT_REFERENCING_SETTING: &str = "project.macros.insert_referencing";

/// What inserting a macro does with box `o` among its objects (MAC-002, MAC-003, MAC-004):
/// None drops it (its "Also insert macro box", else the project's `insert_boxes`, says
/// no); else the box as inserted. Into a schematic project, or a macro project inserting
/// referencing, it is referencing with its source project entered (`source`, unless it
/// names one); a macro project inserting unchanged makes it defining again, without a
/// source, to be edited freely. Subordinate boxes stay subordinate.
pub fn on_insertion(
    o: &Object,
    macro_project: bool,
    insert_boxes: bool,
    insert_referencing: bool,
    source: &str,
) -> Option<Object> {
    if !macro_project && !settings(o).insert_box.or(insert_boxes) {
        return None;
    }
    let mut b = o.clone();
    if usage(&b) == Usage::Subordinate {
        return Some(b);
    }
    if !macro_project || insert_referencing {
        b.props
            .insert_raw(USAGE_KEY, 0, Value::Int(Usage::Referencing.code()));
        b.props.insert_raw(
            crate::layers::LAYER_KEY,
            0,
            Value::Int(Usage::Referencing.layer()),
        );
        if b.text(SOURCE_PROJECT_KEY).is_empty() && !source.is_empty() {
            b.props
                .insert_raw(SOURCE_PROJECT_KEY, 0, Value::Text(source.to_string()));
        }
    } else {
        b.props
            .insert_raw(USAGE_KEY, 0, Value::Int(Usage::Defining.code()));
        b.props.insert_raw(
            crate::layers::LAYER_KEY,
            0,
            Value::Int(Usage::Defining.layer()),
        );
        b.props.remove(SOURCE_PROJECT_KEY, 0);
    }
    Some(b)
}

/// The changes giving box `id` usage `usage`, and the layer that goes with it.
pub fn set_usage(id: ObjectId, usage: Usage) -> Vec<Change> {
    vec![
        Change::set(id, USAGE_KEY, Value::Int(usage.code())),
        Change::set(id, crate::layers::LAYER_KEY, Value::Int(usage.layer())),
    ]
}

/// Whether box `o` has its objects assigned by hand (MAC-009).
pub fn manual(o: &Object) -> bool {
    matches!(o.get(MANUAL_KEY), Some(Value::Bool(true)))
}

fn assigned(o: &Object) -> Vec<ObjectId> {
    o.text(MEMBERS_KEY)
        .lines()
        .filter_map(ObjectId::parse)
        .collect()
}

/// The content of box `b` (MAC-003, MAC-009): with manual assignment its assigned objects
/// that still exist; else every element of its page whose anchor its outline encloses,
/// nested boxes and their content included. The box itself is not part of it.
pub fn members(doc: &Document, b: &Object) -> Vec<ObjectId> {
    if manual(b) {
        return assigned(b)
            .into_iter()
            .filter(|id| doc.get(*id).is_some())
            .collect();
    }
    crate::boxes::enclosed(doc, b)
}

/// Assign objects to macro box (MAC-009): `ids` become box `b`'s content, assigned by hand.
pub fn assign(b: ObjectId, ids: &[ObjectId]) -> Vec<Change> {
    let mut seen = HashSet::new();
    let text: Vec<String> = ids
        .iter()
        .filter(|id| **id != b && seen.insert(**id))
        .map(ObjectId::to_string)
        .collect();
    vec![
        Change::set(b, MANUAL_KEY, Value::Bool(true)),
        Change::set(b, MEMBERS_KEY, Value::Text(text.join("\n"))),
    ]
}

/// Box `o` copied (ADR-0087): its assigned objects named by their copies in `map`; those
/// not copied along drop out.
pub fn remap_members(o: &mut Object, map: &std::collections::HashMap<ObjectId, ObjectId>) {
    if !is(o) {
        return;
    }
    // MAC-014: the parts data assignment names the copies too.
    if !o.text(PARTS_DATA_KEY).is_empty() {
        let a = parts_data(o).remapped(map);
        o.props
            .insert_raw(PARTS_DATA_KEY, 0, Value::Text(a.to_text()));
    }
    if o.text(MEMBERS_KEY).is_empty() {
        return;
    }
    let text: Vec<String> = assigned(o)
        .into_iter()
        .filter_map(|id| map.get(&id).map(ObjectId::to_string))
        .collect();
    o.props
        .insert_raw(MEMBERS_KEY, 0, Value::Text(text.join("\n")));
}

/// Discard manual assignment (MAC-009): box `b`'s content is what lies inside it again.
pub fn discard(b: ObjectId) -> Vec<Change> {
    vec![
        Change::SetProp {
            id: b,
            key: MANUAL_KEY.into(),
            slot: 0,
            value: None,
        },
        Change::SetProp {
            id: b,
            key: MEMBERS_KEY.into(),
            slot: 0,
            value: None,
        },
    ]
}

/// What inserting a macro on `page` does with the macro boxes among the inserted objects
/// `changes` (MAC-002…004): each box is kept as [`on_insertion`] has it or dropped; a box
/// asking for a protected group (not subordinate) gets its content
/// grouped in a new protected group, nested groups as they are. Returns the dropped boxes.
pub fn apply_on_insertion(
    changes: &mut Vec<Change>,
    page: ObjectId,
    macro_project: bool,
    insert_boxes: bool,
    insert_referencing: bool,
    source: &str,
) -> Vec<ObjectId> {
    let inserted: Vec<Object> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) => Some(o.clone()),
            _ => None,
        })
        .collect();
    let mut dropped = Vec::new();
    let mut groups = Vec::new();
    for b in inserted.iter().filter(|o| is(o)) {
        // The option is set only on defining boxes (MAC-004); a macro carries its box as
        // referencing, which keeps it.
        if settings(b).protected_group && usage(b) != Usage::Subordinate {
            let units = top_units(&content_of(b, &inserted), &inserted);
            if !units.is_empty() {
                let (gid, mut made) = crate::groups::group(page, &units, None);
                if let Some(Change::Insert(g)) = made.first_mut() {
                    g.props
                        .insert_raw(crate::groups::PROTECTED_KEY, 0, Value::Bool(true));
                }
                let _ = gid;
                groups.push(made);
            }
        }
        match on_insertion(b, macro_project, insert_boxes, insert_referencing, source) {
            Some(kept) => {
                if let Some(Change::Insert(o)) = changes
                    .iter_mut()
                    .find(|c| matches!(c, Change::Insert(o) if o.id == b.id))
                {
                    *o = kept;
                }
            }
            None => dropped.push(b.id),
        }
    }
    changes.retain(|c| !matches!(c, Change::Insert(o) if dropped.contains(&o.id)));
    // The members' group property set on the inserted objects themselves.
    for made in groups {
        for c in made {
            match c {
                Change::SetProp {
                    id,
                    key,
                    slot,
                    value: Some(v),
                } => {
                    if let Some(Change::Insert(o)) = changes
                        .iter_mut()
                        .find(|c| matches!(c, Change::Insert(o) if o.id == id))
                    {
                        o.props.insert_raw(&key, slot, v);
                    }
                }
                other => changes.push(other),
            }
        }
    }
    dropped
}

/// The content of box `b` among `objects` (inserted together, before they are in a document):
/// its assigned objects, or the elements beside it whose anchor its outline encloses.
fn content_of(b: &Object, objects: &[Object]) -> Vec<ObjectId> {
    if manual(b) {
        let ids = assigned(b);
        return objects
            .iter()
            .filter(|o| ids.contains(&o.id))
            .map(|o| o.id)
            .collect();
    }
    let Some(area) = crate::boxes::area(b) else {
        return Vec::new();
    };
    objects
        .iter()
        .filter(|o| o.id != b.id && o.parent == b.parent && crate::graphics::is_element(o))
        .filter(|o| crate::boxes::anchor(o).is_some_and(|at| area.encloses(at)))
        .map(|o| o.id)
        .collect()
}

/// The outermost groups among `objects` holding `ids` (or the elements themselves): what a
/// new group around them takes in.
fn top_units(ids: &[ObjectId], objects: &[Object]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for id in ids {
        let mut at = *id;
        let mut seen = HashSet::new();
        while let Some(g) = objects
            .iter()
            .find(|o| o.id == at)
            .and_then(crate::groups::group_of)
            .filter(|g| objects.iter().any(|o| o.id == *g))
        {
            if !seen.insert(g) {
                break;
            }
            at = g;
        }
        if !out.contains(&at) {
            out.push(at);
        }
    }
    out
}

/// One macro file automatic generation writes (MAC-008).
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// The macro's name as entered, possibly with a path and an extension.
    pub name: String,
    pub description: String,
    pub kind: crate::macros::Kind,
    pub letter: char,
    pub representation: Option<i64>,
    /// The box's active handle (MAC-006); none: the content's lower left corner.
    pub handle: Option<seized_geom::Point>,
    /// Window and symbol macros: the box's page and its content with the box; page macros:
    /// the pages sharing the name, in page order.
    pub page: Option<ObjectId>,
    pub objects: Vec<ObjectId>,
}

/// What automatic generation writes (MAC-008): for every defining box (or one whose usage is
/// not specified) taking part in generation (not subordinate or inside a subordinate box),
/// one window or symbol macro per name of its Macro definition tab, the name's extension
/// choosing a symbol macro; for every page macro name, the pages carrying it in `pages`'
/// order. With `only`, the boxes and pages among it. Boxes without a name are listed as
/// problems. Each layout space with items in it is a 3D macro (P3D-044), its only object.
pub fn jobs(
    doc: &Document,
    pages: &[ObjectId],
    only: Option<&[ObjectId]>,
) -> (Vec<Job>, Vec<String>) {
    use crate::macros::Kind;
    let wanted = |id: ObjectId| only.is_none_or(|o| o.contains(&id));
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for page in pages {
        for b in on_page(doc, *page) {
            if !wanted(b.id) || !usage(b).editable() || !generated(doc, b) {
                continue;
            }
            let names = macro_names(b);
            if names.is_empty() {
                problems.push("A macro box without a name is not generated".to_string());
                continue;
            }
            let mut objects = members(doc, b);
            objects.push(b.id);
            for n in names {
                let kind = Kind::of_path(std::path::Path::new(&n.name))
                    .filter(|k| *k != Kind::Page)
                    .unwrap_or(Kind::Window);
                out.push(Job {
                    name: n.name,
                    description: n.description,
                    kind,
                    letter: b.text(VARIANT_KEY).chars().next().unwrap_or('A'),
                    representation: b.get(REPRESENTATION_KEY).and_then(Value::as_int),
                    handle: settings(b)
                        .handle
                        .map(|(x, y)| seized_geom::Point::new(x, y)),
                    page: Some(*page),
                    objects: objects.clone(),
                });
            }
        }
    }
    // Page macros: the pages sharing a macro name, in page order.
    let mut by_name: Vec<(String, Vec<ObjectId>)> = Vec::new();
    for page in pages.iter().filter(|p| wanted(**p)) {
        let Some(p) = doc.get(*page) else { continue };
        let name = p.text(crate::macros::PAGE_MACRO_NAME_KEY).trim();
        if name.is_empty() {
            continue;
        }
        match by_name.iter_mut().find(|(n, _)| n == name) {
            Some((_, v)) => v.push(*page),
            None => by_name.push((name.to_string(), vec![*page])),
        }
    }
    for (name, ids) in by_name {
        out.push(Job {
            name,
            description: String::new(),
            kind: Kind::Page,
            letter: 'A',
            representation: None,
            handle: None,
            page: None,
            objects: ids,
        });
    }
    for o in spaces(doc).filter(|o| wanted(o.id)) {
        use crate::macro3d::{representation, space};
        // P3D-002: one prepared layout gives a macro for each of its names.
        out.extend(space::names(o).into_iter().map(|n| Job {
            name: n.name,
            description: n.description,
            kind: Kind::Layout3d,
            letter: space::letter(o),
            representation: Some(representation()),
            handle: None,
            page: None,
            objects: vec![o.id],
        }));
    }
    (out, problems)
}

/// The layout spaces that are 3D macros (P3D-044): those with something in them.
fn spaces(doc: &Document) -> impl Iterator<Item = &Object> {
    let spaces = crate::layout_space::layout_spaces(doc).into_iter();
    spaces.filter(|o| doc.children(o.id).any(crate::placement3d::is_item))
}

/// Prepare for automatic generation (MAC-008): the changes activating the default handle
/// (upper left corner) of the boxes among `boxes` without an active one, so later changes to
/// their graphics do not shift their macros.
pub fn activate_handles(doc: &Document, boxes: &[ObjectId]) -> Vec<Change> {
    boxes
        .iter()
        .filter_map(|id| doc.get(*id).filter(|o| is(o)))
        .filter(|b| settings(b).handle.is_none())
        .filter_map(|b| {
            let at = default_handle(b)?;
            let s = Settings {
                handle: Some((at.x, at.y)),
                ..settings(b)
            };
            Some(set_settings(b.id, &s))
        })
        .collect()
}

/// One macro as the macro navigator lists it (MAC-011): a name of a box, or a page macro.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The type-of-usage group; page macros are defining in a macro project.
    pub usage: Usage,
    /// The folder part of the name ("" for none), with "/" between levels.
    pub dir: String,
    /// The macro's name without folder and extension; empty: "Without name".
    pub name: String,
    pub kind: crate::macros::Kind,
    /// A representation type code; none for page macros.
    pub representation: Option<i64>,
    pub variant: char,
    pub description: String,
    /// The file name it is written to, with its extension.
    pub file: String,
    /// The box, the pages, or the layout space.
    pub source: Vec<ObjectId>,
    /// Its placeholder objects (MAC-011), in graphical order.
    pub placeholders: Vec<ObjectId>,
}

/// The macro name `full` in folder `dir` (MAC-011: the editable "Macro: Directory"): its
/// file name kept, the folder replaced; an empty `dir` leaves it without one.
pub fn in_directory(full: &str, dir: &str) -> String {
    let file = std::path::Path::new(full.trim())
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    let dir = dir.trim().trim_end_matches(['/', '\\']);
    if dir.is_empty() {
        file
    } else {
        format!("{dir}/{file}")
    }
}

/// The changes moving navigator entry `e` into folder `dir` (MAC-011): the matching macro
/// name of its box, or the page macro name of its pages.
pub fn move_to_directory(doc: &Document, e: &Entry, dir: &str) -> Vec<Change> {
    let matches = |full: &str| {
        let p = std::path::Path::new(full.trim());
        let d = p
            .parent()
            .map(|d| d.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let n = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        d == e.dir && n == e.name
    };
    let mut out = Vec::new();
    for o in e.source.iter().filter_map(|id| doc.get(*id)) {
        if is(o) {
            let mut names = macro_names(o);
            for n in names.iter_mut().filter(|n| matches(&n.name)) {
                n.name = in_directory(&n.name, dir);
            }
            out.extend(set_macro_names(o.id, &names));
        } else if o.class == crate::layout_space::CLASS {
            use crate::macro3d::space;
            let mut names = space::names(o);
            for n in names.iter_mut().filter(|n| matches(&n.name)) {
                n.name = in_directory(&n.name, dir);
            }
            out.extend(space::set_names(o.id, &names));
        } else {
            let full = o.text(crate::macros::PAGE_MACRO_NAME_KEY);
            if matches(full) {
                out.push(Change::set(
                    o.id,
                    crate::macros::PAGE_MACRO_NAME_KEY,
                    Value::Text(in_directory(full, dir)),
                ));
            }
        }
    }
    out
}

/// The macros of `pages` (in page order) for the macro navigator (MAC-011): in a macro
/// project every name of every box, every page macro name and every layout space with items
/// (P3D-044); in a schematic project only
/// the inserted macros' boxes (the boxes are what makes them visible).
pub fn entries(doc: &Document, pages: &[ObjectId], macro_project: bool) -> Vec<Entry> {
    use crate::macros::Kind;
    let split = |full: &str, kind: Kind| {
        let p = std::path::Path::new(full.trim());
        let dir = p
            .parent()
            .map(|d| d.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let name = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let file = if name.is_empty() {
            String::new()
        } else {
            format!("{name}.{}", kind.extension())
        };
        (dir, name, file)
    };
    let mut out = Vec::new();
    for page in pages {
        for b in on_page(doc, *page) {
            if !macro_project && b.get(crate::macros::INSTANCE_KEY).is_none() {
                continue;
            }
            let at = |o: &Object| crate::boxes::anchor(o).unwrap_or_default();
            let mut placeholders: Vec<&Object> = members(doc, b)
                .into_iter()
                .filter_map(|id| doc.get(id))
                .filter(|o| crate::placeholder::is(o))
                .collect();
            placeholders.sort_by(|p, q| {
                at(q)
                    .y
                    .total_cmp(&at(p).y)
                    .then(at(p).x.total_cmp(&at(q).x))
            });
            let placeholders: Vec<ObjectId> = placeholders.into_iter().map(|o| o.id).collect();
            let mut names = macro_names(b);
            if names.is_empty() {
                names.push(MacroName::default());
            }
            if !macro_project {
                names.truncate(1);
            }
            for n in names {
                let kind = Kind::of_path(std::path::Path::new(&n.name))
                    .filter(|k| *k != Kind::Page)
                    .unwrap_or(Kind::Window);
                let (dir, name, file) = split(&n.name, kind);
                out.push(Entry {
                    usage: usage(b),
                    dir,
                    name,
                    kind,
                    representation: b.get(REPRESENTATION_KEY).and_then(Value::as_int),
                    variant: b.text(VARIANT_KEY).chars().next().unwrap_or('A'),
                    description: n.description,
                    file,
                    source: vec![b.id],
                    placeholders: placeholders.clone(),
                });
            }
        }
    }
    if macro_project {
        let mut by_name: Vec<Entry> = Vec::new();
        for page in pages {
            let Some(p) = doc.get(*page) else { continue };
            let full = p.text(crate::macros::PAGE_MACRO_NAME_KEY).trim();
            if full.is_empty() {
                continue;
            }
            let (dir, name, file) = split(full, Kind::Page);
            let here: Vec<ObjectId> = doc
                .children(*page)
                .filter(|o| crate::placeholder::is(o))
                .map(|o| o.id)
                .collect();
            match by_name.iter_mut().find(|e| e.dir == dir && e.name == name) {
                Some(e) => {
                    e.source.push(*page);
                    e.placeholders.extend(here);
                }
                None => by_name.push(Entry {
                    usage: Usage::Defining,
                    dir,
                    name,
                    kind: Kind::Page,
                    representation: None,
                    variant: 'A',
                    description: String::new(),
                    file,
                    source: vec![*page],
                    placeholders: here,
                }),
            }
        }
        out.extend(by_name);
        for o in spaces(doc) {
            use crate::macro3d::{representation, space};
            let mut placeholders: Vec<&Object> = doc
                .children(o.id)
                .filter(|o| crate::placeholder::is(o))
                .collect();
            placeholders.sort_by_key(|o| o.text(crate::placeholder::NAME_KEY));
            let placeholders: Vec<ObjectId> = placeholders.into_iter().map(|o| o.id).collect();
            for n in space::names(o) {
                let (dir, name, file) = split(&n.name, Kind::Layout3d);
                out.push(Entry {
                    usage: Usage::Defining,
                    dir,
                    name,
                    kind: Kind::Layout3d,
                    representation: Some(representation()),
                    variant: space::letter(o),
                    description: n.description,
                    file,
                    source: vec![o.id],
                    placeholders: placeholders.clone(),
                });
            }
        }
    }
    out
}

/// The boxes on `page`.
pub fn on_page(doc: &Document, page: ObjectId) -> Vec<&Object> {
    doc.children(page).filter(|o| is(o)).collect()
}

/// Whether box `b` takes part in automatic generation and "update all" (MAC-003): not
/// subordinate, and inside no subordinate box.
pub fn generated(doc: &Document, b: &Object) -> bool {
    if usage(b) == Usage::Subordinate {
        return false;
    }
    let Some(page) = b.parent else { return true };
    !on_page(doc, page)
        .into_iter()
        .filter(|o| o.id != b.id && usage(o) == Usage::Subordinate)
        .any(|s| members(doc, s).contains(&b.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;
    use seized_geom::Point;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
        Shape::Rectangle {
            corner: Point::new(x, y),
            width: w,
            height: h,
            angle: 0.0,
        }
    }

    fn page() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let p = Object::new(crate::props::class::PAGE);
        let id = p.id;
        s.commit_system("page", vec![Change::Insert(p)]).unwrap();
        (s, id)
    }

    fn element(page: ObjectId, at: Point) -> (ObjectId, Change) {
        crate::graphics::new_element(page, Shape::Point { at })
    }

    #[test]
    fn content_is_what_lies_inside_or_what_is_assigned() {
        // MAC-009 AC: an outside object assigned to a box is part of it; discarding the
        // assignment restores the earlier set.
        let (mut s, page) = page();
        let (b, c) = new(page, rect(0.0, 0.0, 100.0, 100.0), Usage::Defining);
        let (inside, i) = element(page, Point::new(50.0, 50.0));
        let (outside, o) = element(page, Point::new(150.0, 50.0));
        s.commit("box", vec![c, i, o]).unwrap();
        let box_of = |s: &Session| s.doc.get(b).unwrap().clone();
        assert_eq!(members(&s.doc, &box_of(&s)), [inside]);
        assert_eq!(
            s.doc.get(b).unwrap().get(crate::layers::LAYER_KEY),
            Some(&Value::Int(crate::layers::MACRO_BOXES_DEFINING))
        );
        s.commit("assign", assign(b, &[inside, outside])).unwrap();
        let mut m = members(&s.doc, &box_of(&s));
        m.sort();
        let mut want = vec![inside, outside];
        want.sort();
        assert_eq!(m, want);
        s.commit("discard", discard(b)).unwrap();
        assert_eq!(members(&s.doc, &box_of(&s)), [inside]);
    }

    #[test]
    fn settings_and_names_are_stored_with_the_box() {
        // MAC-006, MAC-007 AC: two rows store the content under two names; the first row is
        // the box's name and description.
        let (mut s, page) = page();
        let (b, c) = new(page, rect(0.0, 0.0, 100.0, 50.0), Usage::Defining);
        s.commit("box", vec![c]).unwrap();
        let rows = vec![
            MacroName {
                name: "Starter".into(),
                description: "Direct".into(),
            },
            MacroName {
                name: "Starter_copy".into(),
                description: String::new(),
            },
        ];
        s.commit("names", set_macro_names(b, &rows)).unwrap();
        let o = s.doc.get(b).unwrap();
        assert_eq!(o.text(NAME_KEY), "Starter");
        assert_eq!(macro_names(o), rows);
        let st = Settings {
            protected_group: true,
            insert_box: Choice3::No,
            designations: Choice3::Yes,
            handle: default_handle(o).map(|p| (p.x, p.y)),
        };
        s.commit("settings", vec![set_settings(b, &st)]).unwrap();
        let o = s.doc.get(b).unwrap();
        assert_eq!(settings(o), st);
        assert_eq!(st.handle, Some((0.0, 50.0)), "the upper left corner");
        // MAC-004: the box's own choice wins over the project's.
        assert!(on_insertion(o, false, true, false, "P").is_none());
        let mut yes = o.clone();
        yes.props.insert_raw(
            SETTINGS_KEY,
            0,
            Value::Text(
                toml::to_string(&Settings {
                    insert_box: Choice3::FromSettings,
                    ..st.clone()
                })
                .unwrap(),
            ),
        );
        assert!(on_insertion(&yes, false, false, false, "P").is_none());
        let inserted = on_insertion(&yes, false, true, false, "P").unwrap();
        assert_eq!(usage(&inserted), Usage::Referencing);
        assert_eq!(inserted.text(SOURCE_PROJECT_KEY), "P");
        // A macro project inserting unchanged makes it defining, without a source.
        let kept = on_insertion(&inserted, true, false, false, "Q").unwrap();
        assert_eq!(usage(&kept), Usage::Defining);
        assert!(kept.text(SOURCE_PROJECT_KEY).is_empty());
    }

    #[test]
    fn an_inserted_protected_macro_moves_only_as_a_whole() {
        // MAC-004 AC: a macro prepared with a protected group: moving one symbol is
        // refused; the group moves whole; lifting the protection (compression) ungroups it
        // and the symbols stay.
        let (mut s, page) = page();
        let (b, c) = new(page, rect(0.0, 0.0, 100.0, 100.0), Usage::Defining);
        let Change::Insert(mut bo) = c else { panic!() };
        bo.props.insert_raw(
            SETTINGS_KEY,
            0,
            Value::Text(
                toml::to_string(&Settings {
                    protected_group: true,
                    insert_box: Choice3::No,
                    ..Default::default()
                })
                .unwrap(),
            ),
        );
        let (k1, e1) = element(page, Point::new(10.0, 10.0));
        let (k2, e2) = element(page, Point::new(20.0, 20.0));
        let (out, e3) = element(page, Point::new(200.0, 20.0));
        let mut changes = vec![Change::Insert(bo), e1, e2, e3];
        let dropped = apply_on_insertion(&mut changes, page, false, true, false, "P");
        assert_eq!(dropped, [b], "the box says no");
        s.commit("insert", changes).unwrap();
        let g = crate::groups::unit_of(&s.doc, k1, false);
        assert_ne!(g, k1, "picked as its group even with grouping off");
        assert!(crate::groups::is_protected(s.doc.get(g).unwrap()));
        assert_eq!(crate::groups::unit_of(&s.doc, out, false), out);
        let moved = |id| {
            Change::set(
                id,
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(Shape::Point {
                    at: Point::new(50.0, 50.0),
                }),
            )
        };
        assert!(s.commit("move one", vec![moved(k1)]).is_err());
        assert!(
            s.commit("ungroup", crate::groups::dissolve(&s.doc, g))
                .is_err()
        );
        assert!(s.commit("delete one", vec![Change::Remove(k2)]).is_err());
        s.commit("move all", vec![moved(k1), moved(k2)]).unwrap();
        // Compression: the protection goes first, then the grouping; the symbols stay.
        let mut lift = vec![Change::SetProp {
            id: g,
            key: crate::groups::PROTECTED_KEY.into(),
            slot: 0,
            value: None,
        }];
        lift.extend(crate::groups::dissolve(&s.doc, g));
        s.commit_system("compress", lift).unwrap();
        assert!(s.doc.get(g).is_none());
        assert!(s.doc.get(k1).is_some() && s.doc.get(k2).is_some());
    }

    #[test]
    fn macro_projects_show_block_properties_and_cross_references_as_set() {
        // UI-047 AC: block properties set to hidden in a macro project are not displayed; a
        // schematic project has no such setting and always shows the values.
        let mut s = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let block = crate::block_format::VALUE_KEY;
        assert_eq!(display_of(&s, block), Display::Value);
        s.set(DISPLAY_BLOCK_SETTING, Value::Text("hide".into()))
            .unwrap();
        assert_eq!(display_of(&s, block), Display::Value, "a schematic project");
        s.set(PROJECT_TYPE_SETTING, Value::Text(MACRO_PROJECT.into()))
            .unwrap();
        assert_eq!(display_of(&s, block), Display::Hide);
        assert_eq!(
            display_of(&s, crate::xref::KEY),
            Display::Hide,
            "the default"
        );
        s.set(DISPLAY_XREF_SETTING, Value::Text("name".into()))
            .unwrap();
        assert_eq!(display_of(&s, crate::xref::KEY), Display::Name);
        let registry = crate::props::PropertyRegistry::shared();
        let text = |key: &str| shown(&s, registry, key, "/1.2".into());
        assert_eq!(text(block), "");
        assert_eq!(text(crate::xref::KEY), "<Cross-reference>");
        assert_eq!(text("function_text"), "/1.2");
        assert_eq!(display_of(&s, "function_text"), Display::Value);
    }

    #[test]
    fn the_check_run_reports_a_misused_type_of_usage() {
        // MAC-003: a check-run message verifies the type of usage.
        let (mut s, page) = page();
        let (outer, a) = new(page, rect(0.0, 0.0, 200.0, 200.0), Usage::Defining);
        let (_, b) = new(page, rect(10.0, 10.0, 50.0, 50.0), Usage::Subordinate);
        let (lone, c) = new(page, rect(300.0, 0.0, 50.0, 50.0), Usage::Subordinate);
        s.commit("boxes", vec![a, b, c]).unwrap();
        let mut settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let found = |settings: &crate::settings::Settings| {
            let ctx = crate::check::CheckContext {
                doc: &s.doc,
                completion: &Default::default(),
                settings,
                pages: None,
                objects: None,
            };
            let mut v: Vec<ObjectId> = crate::check::rule(21001)
                .unwrap()
                .check(&ctx)
                .into_iter()
                .filter_map(|f| f.object)
                .collect();
            v.sort();
            v
        };
        let mut want = vec![outer, lone];
        want.sort();
        assert_eq!(found(&settings), want, "schematic project");
        settings
            .set(PROJECT_TYPE_SETTING, Value::Text(MACRO_PROJECT.into()))
            .unwrap();
        assert_eq!(found(&settings), vec![lone]);
    }

    #[test]
    fn generation_writes_one_macro_per_box_name_and_page_name() {
        // MAC-008 AC: box "a" gives a window macro, box "b.sschsm" a symbol macro; a
        // subordinate box and a box without name are left out; pages sharing a macro name
        // form one page macro.
        use crate::macros::Kind;
        let (mut s, page) = page();
        let (a, c1) = new(page, rect(0.0, 0.0, 50.0, 50.0), Usage::Defining);
        let (b, c2) = new(page, rect(100.0, 0.0, 50.0, 50.0), Usage::Defining);
        let (sub, c3) = new(page, rect(200.0, 0.0, 50.0, 50.0), Usage::Subordinate);
        let (_, c4) = new(page, rect(300.0, 0.0, 50.0, 50.0), Usage::Defining);
        let (inside, c5) = element(page, Point::new(10.0, 10.0));
        s.commit("boxes", vec![c1, c2, c3, c4, c5]).unwrap();
        let named = |id, n: &str| {
            set_macro_names(
                id,
                &[MacroName {
                    name: n.into(),
                    description: String::new(),
                }],
            )
        };
        let mut c = named(a, "a");
        c.extend(named(b, "sub/b.sschsm"));
        c.extend(named(sub, "s"));
        s.commit("names", c).unwrap();
        let mut p2 = Object::new(crate::props::class::PAGE);
        p2.props.insert_raw(
            crate::macros::PAGE_MACRO_NAME_KEY,
            0,
            Value::Text("pm".into()),
        );
        let mut p3 = p2.clone();
        p3.id = ObjectId::new();
        let (i2, i3) = (p2.id, p3.id);
        s.commit_system("pages", vec![Change::Insert(p2), Change::Insert(p3)])
            .unwrap();
        let (jobs, problems) = jobs(&s.doc, &[page, i2, i3], None);
        let kinds: Vec<(String, Kind)> = jobs.iter().map(|j| (j.name.clone(), j.kind)).collect();
        assert_eq!(
            kinds,
            [
                ("a".to_string(), Kind::Window),
                ("sub/b.sschsm".to_string(), Kind::Symbol),
                ("pm".to_string(), Kind::Page)
            ]
        );
        assert_eq!(problems.len(), 1, "the box without a name");
        assert!(jobs[0].objects.contains(&inside) && jobs[0].objects.contains(&a));
        assert_eq!(jobs[2].objects, [i2, i3]);
        let (only, _) = super::jobs(&s.doc, &[page], Some(&[b]));
        assert_eq!(only.len(), 1);
        let c = activate_handles(&s.doc, &[a, b]);
        assert_eq!(c.len(), 2);
        s.commit("handles", c).unwrap();
        assert!(activate_handles(&s.doc, &[a]).is_empty(), "active already");
    }

    #[test]
    fn the_navigator_lists_each_name_variant_and_page_macro() {
        // MAC-011 AC: a macro with variants A and B shows two entries (variant nodes);
        // a schematic project lists only inserted macros' boxes.
        let (mut s, page) = page();
        let (a, c1) = new(page, rect(0.0, 0.0, 50.0, 50.0), Usage::Defining);
        let (b, c2) = new(page, rect(100.0, 0.0, 50.0, 50.0), Usage::Defining);
        s.commit("boxes", vec![c1, c2]).unwrap();
        let mut c = set_macro_names(
            a,
            &[MacroName {
                name: "motors/Starter".into(),
                description: "DOL".into(),
            }],
        );
        c.extend(set_macro_names(
            b,
            &[MacroName {
                name: "motors/Starter".into(),
                description: String::new(),
            }],
        ));
        c.push(Change::set(b, VARIANT_KEY, Value::Text("B".into())));
        s.commit("names", c).unwrap();
        let e = entries(&s.doc, &[page], true);
        assert_eq!(e.len(), 2);
        assert!(e.iter().all(|x| x.dir == "motors" && x.name == "Starter"));
        assert_eq!(e[0].file, "Starter.sschwm");
        let mut letters: Vec<char> = e.iter().map(|x| x.variant).collect();
        letters.sort();
        assert_eq!(letters, ['A', 'B']);
        assert!(
            entries(&s.doc, &[page], false).is_empty(),
            "nothing inserted"
        );
    }

    #[test]
    fn a_subordinate_box_and_what_it_holds_are_left_out() {
        // MAC-003 AC: an outer defining box around a referencing inner one is generated with
        // it; a subordinate inner box is left out of generation and update-all, and so is a
        // box inside it.
        let (mut s, page) = page();
        let (outer, a) = new(page, rect(0.0, 0.0, 200.0, 200.0), Usage::Defining);
        let (inner, b) = new(page, rect(10.0, 10.0, 100.0, 100.0), Usage::Referencing);
        let (deep, c) = new(page, rect(20.0, 20.0, 30.0, 30.0), Usage::Defining);
        s.commit("boxes", vec![a, b, c]).unwrap();
        let get = |s: &Session, id| s.doc.get(id).unwrap().clone();
        assert!(members(&s.doc, &get(&s, outer)).contains(&inner));
        assert!(generated(&s.doc, &get(&s, inner)));
        s.commit("sub", set_usage(inner, Usage::Subordinate))
            .unwrap();
        assert!(generated(&s.doc, &get(&s, outer)));
        assert!(!generated(&s.doc, &get(&s, inner)));
        assert!(!generated(&s.doc, &get(&s, deep)));
        assert_eq!(
            s.doc.get(inner).unwrap().get(crate::layers::LAYER_KEY),
            Some(&Value::Int(crate::layers::MACRO_BOXES))
        );
    }

    #[test]
    fn macros_move_to_another_directory() {
        // MAC-011: the editable "Macro: Directory" keeps the file name.
        assert_eq!(
            in_directory("motors/Starter.sschwm", "drives/ac"),
            "drives/ac/Starter.sschwm"
        );
        assert_eq!(in_directory("motors/Starter.sschwm", ""), "Starter.sschwm");
        assert_eq!(in_directory("Starter", "x/"), "x/Starter");
    }
}
