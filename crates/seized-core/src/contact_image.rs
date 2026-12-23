//! Contact images (T4.10, ADR-0049; spec EDT-007, EDT-015, EDT-017, EDT-019, DEV-057).
//!
//! A device's main function may show a *contact image* instead of its cross-reference list:
//! every other function of the device (placed or not) with its connection point designations
//! and location, the normally open contacts left of a cross, the normally closed and
//! change-over contacts right of it. Coils have one in their path unless their own setting
//! says otherwise; the look comes from the project's defaults for images on components and in
//! paths, unless the component's settings are user-defined. Like cross-references, the image
//! is derived: it is laid out when the page is drawn ([`layout`]).

use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function, Representation};
use crate::object::{Document, Object, ObjectId};
use crate::page::PageStructure;
use crate::value::Value;
use seized_geom::{Point, pt};
use serde::{Deserialize, Serialize};

/// A function's own contact image settings (TOML), or [`NONE`] for none at all.
pub const KEY: &str = "contact_image";
/// Stored under [`KEY`]: the function shows no contact image (a coil's deleted one).
pub const NONE: &str = "none";

crate::format::choice_enum!(
    /// Where a contact image goes (EDT-007, DEV-053).
    Alignment {
        InPath = 0 => "In path",
        OnComponent = 1 => "On component",
    }
);

/// How a contact image looks (EDT-017, DEV-057).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// The main function's own location heads the image.
    pub own_reference: bool,
    /// Entries drawn as their symbols instead of their designations.
    pub symbols: bool,
    /// Normally closed contacts below the open ones instead of beside them.
    pub vertical: bool,
    /// References and designations written upwards.
    pub vertical_texts: bool,
    /// Normally closed and change-over entries underlined.
    pub underline_nc: bool,
    /// Smaller texts.
    pub shrink: bool,
    /// The reference before the designations instead of after them.
    pub left: bool,
    pub hide_left: bool,
    pub hide_right: bool,
    /// Headed by the normally open and closed labels (EDT-015).
    pub tabular: bool,
    /// The cross as long as its entries need, not the project's width and height.
    pub variable_cross: bool,
    /// Turned by this many degrees about its anchor.
    pub rotation: f64,
    /// The device's first and second part numbers and its part type below the image, centred
    /// (DEV-057).
    pub part_number_1: bool,
    pub part_number_2: bool,
    pub part_type: bool,
    /// EDT-012: a form of the distributed device list type drawn instead, by name; empty:
    /// the options above.
    pub embedded_form: String,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            own_reference: false,
            symbols: false,
            vertical: false,
            vertical_texts: false,
            underline_nc: false,
            shrink: false,
            left: false,
            hide_left: false,
            hide_right: false,
            tabular: false,
            variable_cross: true,
            rotation: 0.0,
            part_number_1: false,
            part_number_2: false,
            part_type: false,
            embedded_form: String::new(),
        }
    }
}

/// A component's contact image (DEV-057).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactImage {
    pub alignment: i64,
    /// Below the component (on component) or at the foot of its path (in path); else at
    /// `offset` from the insertion point.
    pub auto: bool,
    pub offset: (f64, f64),
    /// Its own options instead of the project's defaults.
    pub user_defined: bool,
    pub options: Options,
}

impl Default for ContactImage {
    fn default() -> Self {
        ContactImage {
            alignment: Alignment::InPath.code(),
            auto: true,
            offset: (0.0, -10.0),
            user_defined: false,
            options: Options::default(),
        }
    }
}

impl ContactImage {
    pub fn alignment(&self) -> Alignment {
        Alignment::from_code(self.alignment)
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).expect("a contact image serialises")
    }
}

/// The contact image of function `f`: its own, else its symbol variant's (MD-021), else a
/// coil's default one in its path; or none (EDT-007: coils get theirs on insertion).
pub fn of(doc: &Document, f: &Object) -> Option<ContactImage> {
    match f.get(KEY).and_then(Value::as_text) {
        Some(NONE) => None,
        Some(text) => toml::from_str(text).ok(),
        None => default_of(doc, f),
    }
}

/// What `f` shows without a contact image of its own.
fn default_of(doc: &Document, f: &Object) -> Option<ContactImage> {
    if f.class != function::CLASS || !Function(f).is_main() {
        return None;
    }
    crate::component::placed_variant(doc, f)
        .and_then(|(_, v)| v.contact_image)
        .or_else(|| {
            Function(f)
                .definition()
                .is_some_and(|d| d.contact_image)
                .then(ContactImage::default)
        })
}

/// The labels and size of the cross (EDT-015).
pub const NO_LABEL_SETTING: &str = "project.contact_image.no_label";
pub const NC_LABEL_SETTING: &str = "project.contact_image.nc_label";
pub const WIDTH_SETTING: &str = "project.contact_image.width";
pub const HEIGHT_SETTING: &str = "project.contact_image.height";

/// The boolean options of [`Options`] with their setting names, labels and descriptions.
pub const FLAGS: [(&str, &str, &str); 14] = [
    (
        "own_reference",
        "Display own cross-reference",
        "The main function's own location heads the image",
    ),
    (
        "symbols",
        "Show symbols",
        "Entries are drawn as their symbols instead of their designations",
    ),
    (
        "vertical",
        "Arrange vertically",
        "Normally closed contacts go below the open ones instead of beside them",
    ),
    (
        "vertical_texts",
        "Display cross-references vertically",
        "References and designations are written upwards",
    ),
    (
        "underline_nc",
        "Underline cross-references of NC and change-over contacts",
        "Normally closed and change-over entries are underlined",
    ),
    (
        "shrink",
        "Reduce size of cross-references and designations",
        "The image's texts are smaller",
    ),
    (
        "left",
        "Cross-references on the left",
        "The reference goes before the designations",
    ),
    (
        "hide_left",
        "Hide left connection point designation",
        "The first designation is left out",
    ),
    (
        "hide_right",
        "Hide right connection point designation",
        "The last designation is left out",
    ),
    (
        "tabular",
        "Show in tabular form",
        "The image is headed by the normally open and closed labels",
    ),
    (
        "variable_cross",
        "Table cross with variable length",
        "The cross is as long as its entries need, not the project's width and height",
    ),
    (
        "part_number_1",
        "Display 1st part number",
        "The device's first part number is written below the image",
    ),
    (
        "part_number_2",
        "Display 2nd part number",
        "The device's second part number is written below the image",
    ),
    (
        "part_type",
        "Display part type",
        "The type number of the device's first part is written below the image",
    ),
];

macro_rules! paths {
    ($group:literal) => {
        [
            concat!("project.contact_image.", $group, ".own_reference"),
            concat!("project.contact_image.", $group, ".symbols"),
            concat!("project.contact_image.", $group, ".vertical"),
            concat!("project.contact_image.", $group, ".vertical_texts"),
            concat!("project.contact_image.", $group, ".underline_nc"),
            concat!("project.contact_image.", $group, ".shrink"),
            concat!("project.contact_image.", $group, ".left"),
            concat!("project.contact_image.", $group, ".hide_left"),
            concat!("project.contact_image.", $group, ".hide_right"),
            concat!("project.contact_image.", $group, ".tabular"),
            concat!("project.contact_image.", $group, ".variable_cross"),
            concat!("project.contact_image.", $group, ".part_number_1"),
            concat!("project.contact_image.", $group, ".part_number_2"),
            concat!("project.contact_image.", $group, ".part_type"),
        ]
    };
}

/// The setting paths of [`FLAGS`] for images in paths and on components (EDT-017).
pub const IN_PATH_SETTINGS: [&str; 14] = paths!("in_path");
pub const ON_COMPONENT_SETTINGS: [&str; 14] = paths!("on_component");
pub const IN_PATH_ROTATION_SETTING: &str = "project.contact_image.in_path.rotation";
pub const ON_COMPONENT_ROTATION_SETTING: &str = "project.contact_image.on_component.rotation";
/// EDT-012: the embedded form of the defaults, by name; empty for the default image.
pub const IN_PATH_FORM_SETTING: &str = "project.contact_image.in_path.embedded_form";
pub const ON_COMPONENT_FORM_SETTING: &str = "project.contact_image.on_component.embedded_form";
/// The form type an embedded contact image form has.
pub const FORM_TYPE: &str = "distributed_device_list";

/// The setting path of option `flag` of the defaults for `a`.
pub fn setting(a: Alignment, flag: &str) -> &'static str {
    let (paths, rotation) = match a {
        Alignment::InPath => (IN_PATH_SETTINGS, IN_PATH_ROTATION_SETTING),
        Alignment::OnComponent => (ON_COMPONENT_SETTINGS, ON_COMPONENT_ROTATION_SETTING),
    };
    if flag == "rotation" {
        return rotation;
    }
    if flag == "embedded_form" {
        return match a {
            Alignment::InPath => IN_PATH_FORM_SETTING,
            Alignment::OnComponent => ON_COMPONENT_FORM_SETTING,
        };
    }
    let k = FLAGS
        .iter()
        .position(|(name, _, _)| *name == flag)
        .expect("a contact image option");
    paths[k]
}

/// The project's contact image settings (EDT-015, EDT-017).
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub in_path: Options,
    pub on_component: Options,
    pub no_label: String,
    pub nc_label: String,
    /// The cross's fixed size (mm) without a variable length.
    pub width: f64,
    pub height: f64,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            in_path: Options::default(),
            on_component: Options::default(),
            no_label: "NO".into(),
            nc_label: "NC".into(),
            width: 20.0,
            height: 16.0,
        }
    }
}

impl Project {
    pub fn from_settings(s: &crate::settings::Settings) -> Project {
        let options = |a: Alignment| {
            let flag = |name: &str| s.bool(setting(a, name));
            Options {
                own_reference: flag("own_reference"),
                symbols: flag("symbols"),
                vertical: flag("vertical"),
                vertical_texts: flag("vertical_texts"),
                underline_nc: flag("underline_nc"),
                shrink: flag("shrink"),
                left: flag("left"),
                hide_left: flag("hide_left"),
                hide_right: flag("hide_right"),
                tabular: flag("tabular"),
                variable_cross: flag("variable_cross"),
                rotation: s.dec(setting(a, "rotation")),
                part_number_1: flag("part_number_1"),
                part_number_2: flag("part_number_2"),
                part_type: flag("part_type"),
                embedded_form: s.text(setting(a, "embedded_form")),
            }
        };
        Project {
            in_path: options(Alignment::InPath),
            on_component: options(Alignment::OnComponent),
            no_label: s.text(NO_LABEL_SETTING),
            nc_label: s.text(NC_LABEL_SETTING),
            width: s.dec(WIDTH_SETTING),
            height: s.dec(HEIGHT_SETTING),
        }
    }

    /// The options image `ci` is drawn with (EDT-019: user-defined beats the project's).
    pub fn options<'a>(&'a self, ci: &'a ContactImage) -> &'a Options {
        if ci.user_defined {
            &ci.options
        } else {
            match ci.alignment() {
                Alignment::InPath => &self.in_path,
                Alignment::OnComponent => &self.on_component,
            }
        }
    }
}

/// Which side of the cross an entry goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Normally open, and anything else: left.
    Open,
    /// Normally closed and change-over: right.
    Closed,
}

/// One function in a contact image.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: ObjectId,
    pub designations: Vec<String>,
    /// Its location; empty while unplaced.
    pub location: String,
    pub kind: Kind,
    /// Its function lies in the project this one is a subproject of (PRJ-079).
    pub external: bool,
}

/// How an entry's side is written in an external cross-reference (PRJ-079).
const SIDES: [(Kind, &str); 2] = [(Kind::Open, "NO"), (Kind::Closed, "NC")];

impl Entry {
    /// The entry as a line of a main function's external cross-reference (PRJ-079): the
    /// contact's side, its connection point designations and its location.
    pub fn to_external(&self, prefix: &str) -> String {
        let side = SIDES
            .iter()
            .find(|(k, _)| *k == self.kind)
            .map_or("", |(_, s)| *s);
        let d: Vec<&str> = self
            .designations
            .iter()
            .map(|d| d.trim())
            .filter(|d| !d.is_empty())
            .collect();
        format!("{side} {} {prefix}{}", d.join("/"), self.location)
    }

    /// Reads what [`Self::to_external`] writes; any other line, typed by hand, is a location.
    fn from_external(line: &str) -> Entry {
        let entry = |kind, designations: &str, location: &str| Entry {
            id: ObjectId(uuid::Uuid::nil()),
            designations: designations
                .split('/')
                .filter(|d| !d.is_empty())
                .map(String::from)
                .collect(),
            location: location.trim().to_string(),
            kind,
            external: true,
        };
        SIDES
            .iter()
            .find_map(|(kind, side)| {
                let (d, at) = line
                    .strip_prefix(side)?
                    .strip_prefix(' ')?
                    .split_once(' ')?;
                Some(entry(*kind, d, at))
            })
            .unwrap_or_else(|| entry(Kind::Open, "", line))
    }
}

fn kind_of(o: &Object) -> Kind {
    let key = o.text(function::DEFINITION_KEY);
    if key.contains("/nc_contact/") || key.contains("/change_over_contact/") {
        Kind::Closed
    } else {
        Kind::Open
    }
}

/// The entries of main function `main`'s contact image (EDT-007): the other multi-line
/// functions of its device, placed and unplaced, numeric designations first, then
/// alphanumeric, empty last; equal ones in graphical order, the unplaced last.
pub fn entries(
    doc: &Document,
    main: &Object,
    c: &Completion,
    x: &crate::xref::Settings,
    st: &PageStructure,
) -> Vec<Entry> {
    let mut functions: Vec<&Object> = function::device_of(doc, main.id, c)
        .into_iter()
        .filter(|id| *id != main.id)
        .filter_map(|id| doc.get(id))
        .filter(|o| Function(o).representation() == Representation::MultiLine)
        .collect();
    crate::xref::sort_for_list(doc, st, &mut functions);
    let mut own = functions.into_iter().map(|o| Entry {
        id: o.id,
        designations: crate::xref::designations(o),
        location: crate::xref::location(doc, o, main.parent, st, &x.format),
        kind: kind_of(o),
        external: false,
    });
    // PRJ-079: a subproject's contacts left in the original project, in their places.
    let mut out: Vec<Entry> = Vec::new();
    for line in main.text(crate::xref::EXTERNAL_KEY).lines() {
        match line.trim() {
            "" => {}
            crate::xref::OWN_MARK => out.extend(own.next()),
            line => out.push(Entry::from_external(line)),
        }
    }
    out.extend(own);
    out
}

/// A text of a laid-out contact image.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub text: String,
    pub at: Point,
    /// Its alignment code ([`crate::text::Alignment`]).
    pub align: i64,
    pub angle: f64,
    pub underline: bool,
    /// Its own height, else the layout's.
    pub size: Option<f64>,
    /// The counterpart a reference leads to (EDT-012).
    pub target: Option<ObjectId>,
}

/// A contact image laid out about its anchor (0, 0), turned already.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    pub texts: Vec<Text>,
    pub lines: Vec<(Point, Point)>,
    /// An embedded form's graphics (EDT-012).
    pub shapes: Vec<seized_geom::Shape>,
    /// Entries drawn as their symbols: the function and where its insertion point goes.
    pub symbols: Vec<(ObjectId, Point)>,
    /// The text height used.
    pub size: f64,
}

/// What a contact image can write about the device's parts (DEV-057): the part numbers of
/// its first two rows and the first part's type number.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PartLines {
    pub numbers: [String; 2],
    pub part_type: String,
}

impl PartLines {
    /// Those of main function `f` (ADR-0065: its rows, the type from the project's copy).
    pub fn of(doc: &Document, f: &Object) -> PartLines {
        let rows = crate::part_reference::rows(doc, f.id);
        let number = |k: usize| rows.get(k).map(|r| r.number.clone()).unwrap_or_default();
        let part_type = rows
            .first()
            .and_then(|r| crate::part_reference::stored(doc, &r.number, &r.variant))
            .map(|p| p.text("part.type_number").to_string())
            .unwrap_or_default();
        PartLines {
            numbers: [number(0), number(1)],
            part_type,
        }
    }
}

/// Lays out `entries` with options `o` (EDT-017): the open entries left of the cross's
/// vertical line, the closed ones right of it (with `vertical` below its horizontal line),
/// each `designations reference` (with `left` the reference first), headed by the labels
/// in tabular form and by `own` with the own reference shown.
pub fn layout(
    entries: &[Entry],
    o: &Options,
    p: &Project,
    own: &str,
    parts: &PartLines,
    size: f64,
) -> Layout {
    use crate::text::Alignment as A;
    let size = if o.shrink { size * 0.75 } else { size };
    // A row is a text block (the text height times the line pitch) and a little space, the
    // text standing on its foot a fifth of its height up: it stays clear of the cross's head
    // line above it.
    let block = size * crate::text::LINE_PITCH;
    let row = if o.symbols { 10.0 } else { block + size * 0.4 };
    let gap = 1.0;
    let text_of = |e: &Entry| {
        let mut d = e.designations.clone();
        if o.hide_right {
            d.pop();
        }
        if o.hide_left && !d.is_empty() {
            d.remove(0);
        }
        let designations = if o.symbols && !e.external {
            String::new()
        } else {
            d.join(" ")
        };
        let parts = if o.left {
            [e.location.as_str(), designations.as_str()]
        } else {
            [designations.as_str(), e.location.as_str()]
        };
        parts
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let open: Vec<&Entry> = entries.iter().filter(|e| e.kind == Kind::Open).collect();
    let closed: Vec<&Entry> = entries.iter().filter(|e| e.kind == Kind::Closed).collect();
    let mut out = Layout {
        size,
        ..Layout::default()
    };
    let angle = if o.vertical_texts { 90.0 } else { 0.0 };
    let mut top = 0.0;
    if o.own_reference && !own.is_empty() {
        out.texts.push(Text {
            text: own.to_string(),
            at: pt(0.0, top),
            align: A::LowerCentre.code(),
            angle: 0.0,
            underline: false,
            size: None,
            target: None,
        });
        top -= row * 0.25;
    }
    if o.tabular {
        for (label, x, align) in [
            (&p.no_label, -gap, A::LowerRight),
            (&p.nc_label, gap, A::LowerLeft),
        ] {
            out.texts.push(Text {
                text: label.clone(),
                at: pt(x, top - size),
                align: align.code(),
                angle: 0.0,
                underline: false,
                size: None,
                target: None,
            });
        }
        top -= size * 1.3;
    }
    let mut place = |list: &[&Entry], x: f64, y0: f64, align: A, closed: bool| -> f64 {
        let mut y = y0;
        for e in list {
            y -= row;
            let text = text_of(e);
            if o.symbols && !e.external {
                let sx = if closed { x + 4.0 } else { x - 4.0 };
                out.symbols.push((e.id, pt(sx, y + row / 2.0)));
            }
            if !text.is_empty() {
                let tx = match (o.symbols, closed) {
                    (true, false) => x - 8.0,
                    (true, true) => x + 8.0,
                    _ => x,
                };
                out.texts.push(Text {
                    text,
                    at: pt(tx, y + size * 0.2),
                    align: align.code(),
                    angle,
                    underline: closed && o.underline_nc,
                    size: None,
                    target: None,
                });
            }
        }
        y
    };
    let (bottom, width) = if o.vertical {
        let mid = place(&open, -gap, top, A::LowerRight, false);
        let end = place(&closed, -gap, mid - gap, A::LowerRight, true);
        out.lines.push((
            pt(-p.width / 2.0, mid - gap / 2.0),
            pt(p.width / 2.0, mid - gap / 2.0),
        ));
        (end, p.width)
    } else {
        let a = place(&open, -gap, top, A::LowerRight, false);
        let b = place(&closed, gap, top, A::LowerLeft, true);
        (a.min(b), p.width)
    };
    // The cross: a vertical line down the middle and a short horizontal one at its head.
    let length = if o.variable_cross {
        top - bottom
    } else {
        p.height.max(top - bottom)
    };
    if !o.vertical {
        out.lines.push((pt(0.0, top), pt(0.0, top - length)));
    }
    let half = if o.variable_cross {
        size * 2.0
    } else {
        width / 2.0
    };
    out.lines.push((pt(-half, top), pt(half, top)));
    // DEV-057: the part numbers and type, centred below the cross.
    let mut y = top - length;
    for (on, text) in [
        (o.part_number_1, &parts.numbers[0]),
        (o.part_number_2, &parts.numbers[1]),
        (o.part_type, &parts.part_type),
    ] {
        if on && !text.is_empty() {
            y -= row;
            out.texts.push(Text {
                text: text.clone(),
                at: pt(0.0, y + size * 0.2),
                align: A::LowerCentre.code(),
                angle: 0.0,
                underline: false,
                size: None,
                target: None,
            });
        }
    }
    // The whole image turned about its anchor.
    if o.rotation != 0.0 {
        let t = seized_geom::Transform::rotate(o.rotation, pt(0.0, 0.0));
        for text in &mut out.texts {
            text.at = t.apply(text.at);
            text.angle += o.rotation;
        }
        for (a, b) in &mut out.lines {
            *a = t.apply(*a);
            *b = t.apply(*b);
        }
        for (_, at) in &mut out.symbols {
            *at = t.apply(*at);
        }
    }
    out
}

/// The contact image of main function `main` as embedded form `form` (EDT-012): the form
/// filled with a row per entry (its function as the record, the device tag and its parts
/// as the header), its first page laid out about the form's top left. A text read from an
/// entry leads to it.
pub fn embedded(
    ctx: &crate::derived::Context<'_>,
    main: &Object,
    entries: &[Entry],
    form: &crate::form::Form,
) -> Layout {
    use crate::form_fill::{Options as Fill, Record};
    let doc = ctx.doc;
    let (refs, parts) = crate::report::parts_of(doc, main);
    let records: Vec<Record<'_>> = entries
        .iter()
        .filter_map(|e| doc.get(e.id))
        .map(|f| {
            let mut r = Record::with("record", f);
            r.objects.insert("function".into(), vec![f]);
            r.objects.insert("device_tag".into(), vec![main]);
            r.objects.insert("part_reference".into(), refs.clone());
            r.objects
                .insert("part".into(), parts.iter().map(|(_, p)| *p).collect());
            r.header = Some(main);
            r
        })
        .collect();
    let opts = Fill {
        ctx,
        identical: String::new(),
        min_rows: 0,
        hide_identical: Default::default(),
        replace_connections: Default::default(),
        variable_values: Default::default(),
    };
    let mut form = form.clone();
    form.next_forms.clear();
    let pages = crate::form_fill::fill(&form, &records, &opts, |_, _| String::new());
    let origin = form.top_left();
    let at = |p: Point| pt(p.x - origin.x, p.y - origin.y);
    let mut out = Layout::default();
    let t = seized_geom::Transform::translate(pt(-origin.x, -origin.y));
    out.shapes = form
        .graphics
        .shapes
        .iter()
        .map(|s| s.transform(&t))
        .collect();
    for l in &form.graphics.labels {
        out.texts.push(Text {
            text: l.text.clone(),
            at: at(l.at),
            align: l.align,
            angle: 0.0,
            underline: false,
            size: Some(l.size),
            target: None,
        });
    }
    let Some(page) = pages.into_iter().next() else {
        return out;
    };
    out.lines = page.lines.iter().map(|(a, b)| (at(*a), at(*b))).collect();
    let ids: Vec<ObjectId> = entries.iter().map(|e| e.id).collect();
    for p in page.texts.into_iter().filter(|p| !p.text.is_empty()) {
        out.texts.push(Text {
            target: p.source.filter(|s| ids.contains(s)),
            text: p.text,
            at: at(p.at),
            align: p.align,
            angle: p.angle,
            underline: false,
            size: Some(p.size),
        });
    }
    out
}

/// Where the image of main function `f` on page `page` is anchored: below the component, or
/// at the foot of its path (the plot frame's automatic text height, DEV-056), or at its
/// offset from the insertion point.
pub fn anchor(
    doc: &crate::object::Document,
    page: &Object,
    f: &Object,
    ci: &ContactImage,
) -> Option<Point> {
    let at = crate::component::insertion_point(f)?;
    Some(if !ci.auto {
        pt(at.x + ci.offset.0, at.y + ci.offset.1)
    } else {
        match ci.alignment() {
            Alignment::OnComponent => pt(at.x, at.y - 8.0),
            Alignment::InPath => {
                let (_, auto_y) = crate::plot_frame::auto_coordinates(doc, page);
                pt(at.x, auto_y.unwrap_or(at.y - 20.0))
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(designations: &[&str], location: &str, kind: Kind) -> Entry {
        Entry {
            id: ObjectId::new(),
            designations: designations.iter().map(|d| d.to_string()).collect(),
            location: location.into(),
            kind,
            external: false,
        }
    }

    fn texts(l: &Layout) -> Vec<&str> {
        l.texts.iter().map(|t| t.text.as_str()).collect()
    }

    #[test]
    fn an_external_entry_reads_what_it_writes() {
        // PRJ-079: contact image references keep the contact's side and designations.
        let e = Entry {
            id: ObjectId(uuid::Uuid::nil()),
            designations: vec!["11".into(), "12".into()],
            location: "=B1/2.3".into(),
            kind: Kind::Closed,
            external: true,
        };
        let line = e.to_external("");
        assert_eq!(line, "NC 11/12 =B1/2.3");
        assert_eq!(Entry::from_external(&line), e);
        // One typed by hand is a location.
        let typed = Entry::from_external("other project /4.1");
        assert_eq!(typed.location, "other project /4.1");
        assert!(typed.designations.is_empty());
    }

    #[test]
    fn open_contacts_left_and_closed_right_of_the_cross() {
        // EDT-007: the cross with the normally open entries on its left, the closed ones on
        // its right; EDT-017: tabular form is headed by the labels (acceptance).
        let e = [
            entry(&["13", "14"], "/2.3", Kind::Open),
            entry(&["21", "22"], "/2.4", Kind::Closed),
        ];
        let p = Project::default();
        let mut o = Options::default();
        let l = layout(&e, &o, &p, "/1.1", &PartLines::default(), 2.0);
        assert_eq!(texts(&l), ["13 14 /2.3", "21 22 /2.4"]);
        assert!(l.texts[0].at.x < 0.0 && l.texts[1].at.x > 0.0);
        assert_eq!(l.lines.len(), 2, "the cross");
        o.tabular = true;
        o.own_reference = true;
        o.left = true;
        o.hide_right = true;
        o.underline_nc = true;
        let l = layout(&e, &o, &p, "/1.1", &PartLines::default(), 2.0);
        assert_eq!(texts(&l), ["/1.1", "NO", "NC", "/2.3 13", "/2.4 21"]);
        assert!(l.texts[4].underline && !l.texts[3].underline);
        // Turned by 90°: the right entry goes up.
        o = Options {
            rotation: 90.0,
            ..Options::default()
        };
        let l = layout(&e, &o, &p, "", &PartLines::default(), 2.0);
        assert!(l.texts[1].at.y > 0.0);
        assert_eq!(l.texts[1].angle, 90.0);
    }

    #[test]
    fn part_numbers_and_type_go_below_the_cross() {
        // DEV-057: the 1st and 2nd part numbers and the part type, centred below the image,
        // each when asked for.
        let e = [entry(&["13", "14"], "/2.3", Kind::Open)];
        let parts = PartLines {
            numbers: ["SIE.3RT".into(), "SIE.AUX".into()],
            part_type: "3RT2015".into(),
        };
        let o = Options {
            part_number_1: true,
            part_type: true,
            ..Options::default()
        };
        let l = layout(&e, &o, &Project::default(), "", &parts, 2.0);
        assert_eq!(texts(&l), ["13 14 /2.3", "SIE.3RT", "3RT2015"]);
        let foot = l
            .lines
            .iter()
            .map(|(a, b)| a.y.min(b.y))
            .fold(f64::MAX, f64::min);
        assert!(l.texts[1].at.y < foot && l.texts[2].at.y < l.texts[1].at.y);
        assert_eq!(l.texts[1].at.x, 0.0);
    }

    #[test]
    fn the_project_defaults_apply_unless_user_defined() {
        // EDT-019 acceptance: ticking user-defined ignores the project defaults.
        let p = Project {
            in_path: Options {
                tabular: true,
                ..Options::default()
            },
            ..Project::default()
        };
        let mut ci = ContactImage::default();
        assert!(p.options(&ci).tabular);
        ci.user_defined = true;
        assert!(!p.options(&ci).tabular);
        ci.alignment = Alignment::OnComponent.code();
        ci.user_defined = false;
        assert!(!p.options(&ci).tabular, "the defaults on components");
        // Stored as text and read back; "none" removes a coil's default image.
        let mut f = Object::new(function::CLASS);
        f.props.insert_raw(KEY, 0, Value::Text(ci.to_text()));
        let doc = Document::new();
        assert_eq!(of(&doc, &f), Some(ci));
        f.props.insert_raw(KEY, 0, Value::Text(NONE.into()));
        assert_eq!(of(&doc, &f), None);
    }

    #[test]
    fn coils_and_motor_protection_switches_have_an_image_by_default() {
        // EDT-007: coils and motor protection circuit breakers get theirs on insertion;
        // other devices do not.
        let lib = crate::function_definitions::library();
        let with = |name: &str| {
            let d = lib
                .definitions
                .iter()
                .find(|d| d.name() == name)
                .unwrap_or_else(|| panic!("{name}"));
            let mut f = Object::new(function::CLASS);
            f.props
                .insert_raw(function::DEFINITION_KEY, 0, Value::Text(d.key.clone()));
            f.props.insert_raw(function::MAIN_KEY, 0, Value::Bool(true));
            of(&Document::new(), &f).is_some()
        };
        assert!(with("Motor overload switch three-pole"));
        assert!(with("Motor overload switch one-pole"));
        assert!(!with("Circuit breaker, variable"));
        assert!(
            lib.definitions
                .iter()
                .filter(|d| d.report == crate::function_definitions::ReportRole::Coil)
                .all(|d| d.contact_image)
        );
    }

    #[test]
    fn entries_are_ordered_numeric_alphanumeric_empty() {
        // EDT-007 acceptance: 13, 14 before A1, the empty one last; the coil itself and
        // other representations are left out; unplaced functions are listed without location.
        use crate::command::{Change, Session};
        use crate::identifier::Block;
        use crate::symbol::POINT_DESIGNATION;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let mut page = Object::new(crate::props::class::PAGE);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        let mut changes = vec![Change::Insert(page)];
        let coil_key = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let no_key = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_contact_general";
        let function = |key: &str, first: &str, placed: bool, main: bool| {
            let mut o = Object::new(function::CLASS);
            if placed {
                o.parent = Some(page_id);
                o.props.insert_raw(
                    crate::graphics::GEOMETRY_KEY,
                    0,
                    Value::Shape(seized_geom::Shape::Point {
                        at: pt(100.0, 100.0),
                    }),
                );
            }
            o.props
                .insert_raw(function::DEFINITION_KEY, 0, Value::Text(key.into()));
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text("K1".into()));
            o.props.insert_raw(function::MAIN_KEY, 0, Value::Bool(main));
            o.props
                .insert_raw(POINT_DESIGNATION, 1, Value::Text(first.into()));
            o
        };
        let coil = function(coil_key, "A1", true, true);
        let coil_id = coil.id;
        for o in [
            coil,
            function(no_key, "A1", true, false),
            function(no_key, "", true, false),
            function(no_key, "14", true, false),
            function(no_key, "13", false, false),
        ] {
            changes.push(Change::Insert(o));
        }
        s.commit_system("setup", changes).unwrap();
        let coil = s.doc.get(coil_id).unwrap();
        assert!(of(&s.doc, coil).is_some(), "a coil has one by default");
        let e = entries(
            &s.doc,
            coil,
            &Completion::default(),
            &crate::xref::Settings::default(),
            &PageStructure::default(),
        );
        let first: Vec<&str> = e.iter().map(|e| e.designations[0].as_str()).collect();
        assert_eq!(first, ["13", "14", "A1", ""]);
        assert_eq!(e[0].location, "", "unplaced");
        assert_eq!(e[1].location, "/1.2");
        // T5.8 (EDT-003, DEV-057): the functions of the part's device definition come first,
        // in its order.
        let defined: Vec<ObjectId> = s
            .doc
            .of_class(function::CLASS)
            .filter(|o| {
                !function::Function(o).is_main()
                    && matches!(
                        o.props.get(POINT_DESIGNATION, 1).and_then(Value::as_text),
                        Some("" | "A1")
                    )
            })
            .map(|o| o.id)
            .collect();
        let pos = |id: ObjectId, n: i64| {
            let d = s.doc.get(id).unwrap();
            let p = if d.props.get(POINT_DESIGNATION, 1).and_then(Value::as_text) == Some("") {
                1
            } else {
                n
            };
            Change::set(
                id,
                crate::device_selection::DEFINITION_POSITION_KEY,
                Value::Int(p),
            )
        };
        let ch: Vec<Change> = defined.iter().map(|id| pos(*id, 2)).collect();
        s.commit_system("defined", ch).unwrap();
        let coil = s.doc.get(coil_id).unwrap();
        let e = entries(
            &s.doc,
            coil,
            &Completion::default(),
            &crate::xref::Settings::default(),
            &PageStructure::default(),
        );
        let first: Vec<&str> = e.iter().map(|e| e.designations[0].as_str()).collect();
        assert_eq!(first, ["", "A1", "13", "14"]);
    }

    #[test]
    fn an_embedded_form_draws_the_image_and_its_references_lead_to_the_contacts() {
        // EDT-012 AC: an embedded form turns the contact image into the form's table, and a
        // reference leads to its counterpart.
        use crate::block_format::{BlockFormat, Element, PropertyElement};
        use crate::command::{Change, Session};
        use crate::form::{Display, Form, PlaceholderText, Summation};
        use crate::identifier::Block;
        use crate::symbol::POINT_DESIGNATION;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let coil_key = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let no_key = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_contact_general";
        let function = |key: &str, first: &str, main: bool| {
            let mut o = Object::new(function::CLASS);
            o.props
                .insert_raw(function::DEFINITION_KEY, 0, Value::Text(key.into()));
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text("K1".into()));
            o.props.insert_raw(function::MAIN_KEY, 0, Value::Bool(main));
            o.props
                .insert_raw(POINT_DESIGNATION, 1, Value::Text(first.into()));
            o
        };
        let coil = function(coil_key, "A1", true);
        let (coil_id, contact) = (coil.id, function(no_key, "13", false));
        let contact_id = contact.id;
        s.commit_system("setup", vec![Change::Insert(coil), Change::Insert(contact)])
            .unwrap();
        let placeholder = |element: &str, key: &str, slot: u16, x: f64| {
            use crate::format::Choice;
            PlaceholderText {
                at: pt(x, 50.0),
                element: element.into(),
                index: 0,
                format: BlockFormat {
                    elements: vec![Element::Property(PropertyElement {
                        path: Vec::new(),
                        key: key.into(),
                        slot,
                        options: Default::default(),
                    })],
                    ..Default::default()
                },
                size: 2.0,
                align: 0,
                angle: 0.0,
                summation: Summation::None.code(),
                add_up_in_row: false,
                replace_identical: false,
                all_connections: false,
                form_positions: 0,
                alignment_box: None,
                display: Display::Text.code(),
                graphic: None,
            }
        };
        let mut form = Form::new("Image", FORM_TYPE);
        form.graphics.shapes.push(seized_geom::Shape::Line {
            a: pt(10.0, 60.0),
            b: pt(40.0, 60.0),
        });
        form.placeholders = vec![
            placeholder("function", POINT_DESIGNATION, 1, 12.0),
            placeholder("device_tag", Block::Device.key(), 0, 30.0),
        ];
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let coil = s.doc.get(coil_id).unwrap();
        let e = entries(
            &s.doc,
            coil,
            &Completion::default(),
            &crate::xref::Settings::default(),
            &PageStructure::default(),
        );
        let image = embedded(&ctx, coil, &e, &form);
        // Laid out about the form's top left: its line at the anchor's height.
        assert_eq!(
            image.shapes,
            [seized_geom::Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(30.0, 0.0),
            }]
        );
        let entry = image.texts.iter().find(|t| t.text == "13").unwrap();
        assert_eq!(entry.target, Some(contact_id));
        assert_eq!(entry.at, pt(2.0, -10.0));
        let tag = image.texts.iter().find(|t| t.text == "K1").unwrap();
        assert_eq!(tag.target, None, "the device itself leads nowhere");
    }

    #[test]
    fn a_symbol_variants_contact_image_is_its_components_default() {
        // MD-021: a variant with a contact image on component gives it to its components;
        // their own setting beats it.
        use crate::command::{Change, Session};
        let mut lib = crate::symbol_starter::library();
        let coil = lib.symbols.get_mut(&1).unwrap();
        coil.variants
            .get_mut(&crate::symbol::VariantName::A)
            .unwrap()
            .contact_image = Some(ContactImage {
            alignment: Alignment::OnComponent.code(),
            ..ContactImage::default()
        });
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        changes.extend(crate::project_symbols::add(&doc, root_id, &lib).unwrap().1);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let sym = crate::component::symbol(&s.doc, crate::symbol_starter::NAME, 1).unwrap();
        let (id, c) = crate::component::place(
            &s.doc,
            page_id,
            crate::symbol_starter::NAME,
            &sym,
            crate::symbol::VariantName::A,
            pt(100.0, 200.0),
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        s.commit(
            "main",
            vec![Change::set(id, function::MAIN_KEY, Value::Bool(true))],
        )
        .unwrap();
        let o = s.doc.get(id).unwrap();
        assert_eq!(
            of(&s.doc, o).map(|c| c.alignment()),
            Some(Alignment::OnComponent)
        );
        s.commit("none", vec![Change::set(id, KEY, Value::Text(NONE.into()))])
            .unwrap();
        assert_eq!(of(&s.doc, s.doc.get(id).unwrap()), None);
    }
}
