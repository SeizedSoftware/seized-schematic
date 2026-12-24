//! Model views (T8.15, ADR-0124; spec P3D-049…053): framed 2D views of a layout space on a
//! page, generated on the CPU as ordinary page elements that carry their view, out of date
//! when what they were generated from changed, frozen on request and numbered project-wide.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use seized_geom::model3d::{Model, Rigid};
use seized_geom::projection::{self as pj, Basis, Instance};
use seized_geom::view3d::Viewpoint;
use seized_geom::{Point, Rect, Shape, pt};

use crate::arrangement::{self, Arrangement, PlacedProperty};
use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::{DisplayFormat, Lang, MlText, Value};
use crate::view_dimensions as vd;
use crate::view_schemes::{self, ViewSchemes};

pub const CLASS: &str = "model_view";
pub const NAME_KEY: &str = "model_view_name";
pub const DESCRIPTION_KEY: &str = "model_view_description";
pub const SPACE_KEY: &str = "model_view_layout_space";
/// The basic items' ids, comma-separated; none: the whole layout space.
pub const ITEMS_KEY: &str = "model_view_basic_items";
pub const VIEWPOINT_KEY: &str = "model_view_viewpoint";
pub const STYLE_KEY: &str = "model_view_style";
pub const SCALE_MODE_KEY: &str = "model_view_scale_mode";
/// The n of 1:n.
pub const SCALE_KEY: &str = "model_view_scale";
/// Quarter turns counter-clockwise, 0…3.
pub const ROTATION_KEY: &str = "model_view_rotation";
/// Texts are not rotated with the view (P3D-050).
pub const UPRIGHT_KEY: &str = "model_view_do_not_automatically_rotate_texts_from";
/// The view direction follows the first basic item's mounting surface (P3D-049).
pub const ALIGN_KEY: &str = "model_view_apply_viewpoint_to_mounting_surface";
pub const FROZEN_KEY: &str = "model_view_frozen";
/// The content offset from the frame centre, "x,y" in paper millimetres (Move contents).
pub const OFFSET_KEY: &str = "model_view_offset";
pub const SIGNATURE_KEY: &str = "model_view_signature";
/// The item labeling scheme (P3D-057); empty: no labels.
pub const LABELING_KEY: &str = "model_view_item_labeling";
/// The item selection scheme (P3D-057); empty: user-defined, the hidden items are chosen by
/// hand.
pub const SELECTION_KEY: &str = "model_view_selection_scheme";
/// The width of the edges (mm on paper; P3D-050).
pub const EDGE_WIDTH_KEY: &str = "model_view_edge_width";
/// The edges in black instead of the project's colour (P3D-050).
pub const BLACK_EDGES_KEY: &str = "model_view_display_item_edges_in_black";
/// Show/hide 3D objects (P3D-057): the items the view leaves out, comma-separated. With a
/// selection scheme, those it left out at the last update.
pub const HIDDEN_KEY: &str = "model_view_hidden_items";
/// Moved property texts (P3D-058): per item, its label block's offset in paper mm, one
/// `item,dx,dy` per line.
pub const MOVED_KEY: &str = "model_view_moved_labels";
/// The scheme that dimensions the view by itself (P3D-056); empty: none.
pub const DIMENSIONING_KEY: &str = "model_view_scheme_for_automatic_dimensioning";
/// The gap between an item and its automatic dimension line (paper mm).
/// Suppress generation of enclosure legend (P3D-055).
pub const SUPPRESS_LEGEND_KEY: &str = "model_view_suppress_legend";
/// A 2D drilling view (MFG-017, ADR-0126): the view draws its basic items' machining fields
/// instead of projecting the layout space.
pub const DRILLING_KEY: &str = "model_view_drilling_view";
/// Display item silhouettes (MFG-017): a drilling view draws the mounted items with their
/// edges, else as rectangles.
pub const SILHOUETTES_KEY: &str = "model_view_display_item_silhouettes";
/// The form of the view's legend (MFG-017); empty: the one of the report's output settings.
pub const LEGEND_FORM_KEY: &str = "model_view_legend_form";
/// A copper unfold (MFG-030, ADR-0141): what it shows (`pattern,lines,extents,notes`); absent
/// on other views.
pub const UNFOLD_KEY: &str = "model_view_copper_unfold";
/// On a generated element: the view it belongs to.
pub const OF_KEY: &str = "model_view_of";
/// On a generated line or label: the item it shows.
pub const ITEM_KEY: &str = "model_view_item";

/// The model view colours (GED-048): project settings, `#rrggbb`.
pub const LINE_COLOR_SETTING: &str = "project.graphics.model_view_line_color";
pub const HIDDEN_COLOR_SETTING: &str = "project.graphics.model_view_hidden_line_color";

/// How generated lines look (GED-048): colours of the palette, the nearest to those set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub line: i64,
    pub hidden: i64,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            line: i64::from(crate::color::INK),
            hidden: i64::from(crate::color::nearest_index([0x80; 3])),
        }
    }
}

impl Look {
    /// From the project settings' `#rrggbb` texts; unreadable ones keep the default.
    pub fn of(settings: &crate::settings::Settings) -> Look {
        let hex = |k: &str, d: i64| {
            let text = settings.text(k);
            u32::from_str_radix(text.trim().trim_start_matches('#'), 16).map_or(d, |v| {
                let [_, r, g, b] = v.to_be_bytes();
                i64::from(crate::color::nearest_index([r, g, b]))
            })
        };
        let d = Look::default();
        Look {
            line: hex(LINE_COLOR_SETTING, d.line),
            hidden: hex(HIDDEN_COLOR_SETTING, d.hidden),
        }
    }
}

/// Center contents (P3D-052): the content back in the middle of the frame.
pub fn center(id: ObjectId) -> Change {
    Change::set(id, OFFSET_KEY, Value::Text(String::new()))
}

/// Move contents (P3D-052): the content's centre `(dx, dy)` paper millimetres from the frame
/// centre.
pub fn move_contents(id: ObjectId, (dx, dy): (f64, f64)) -> Change {
    Change::set(id, OFFSET_KEY, Value::Text(format!("{dx},{dy}")))
}

/// The depth buffer's cell on paper (ADR-0124).
pub(crate) const PAPER_CELL: f64 = 0.1;

/// The styles (P3D-050).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    WireFrame,
    HiddenLines,
    HiddenLinesSimplified,
    Shading,
    ShadingSimplified,
}

impl Style {
    pub const ALL: [Style; 5] = [
        Style::WireFrame,
        Style::HiddenLines,
        Style::HiddenLinesSimplified,
        Style::Shading,
        Style::ShadingSimplified,
    ];

    /// The code AUTO-045 gives the style: 0 wire frame, 1 hidden lines, 2 shaded, 3 hidden
    /// lines simplified, 4 shaded simplified.
    pub fn code(self) -> i64 {
        match self {
            Style::WireFrame => 0,
            Style::HiddenLines => 1,
            Style::Shading => 2,
            Style::HiddenLinesSimplified => 3,
            Style::ShadingSimplified => 4,
        }
    }

    pub fn from_code(c: i64) -> Option<Style> {
        Style::ALL.into_iter().find(|s| s.code() == c)
    }

    pub fn label(self) -> &'static str {
        match self {
            Style::WireFrame => "Wire frame",
            Style::HiddenLines => "Hidden lines",
            Style::HiddenLinesSimplified => "Hidden lines / simplified",
            Style::Shading => "Shading",
            Style::ShadingSimplified => "Shading / simplified",
        }
    }

    pub fn simplified(self) -> bool {
        matches!(
            self,
            Style::HiddenLinesSimplified | Style::ShadingSimplified
        )
    }

    pub fn shaded(self) -> bool {
        matches!(self, Style::Shading | Style::ShadingSimplified)
    }
}

/// How the scale is chosen (P3D-050).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleMode {
    Automatic,
    Fit,
    Manual,
}

impl ScaleMode {
    pub const ALL: [ScaleMode; 3] = [ScaleMode::Automatic, ScaleMode::Fit, ScaleMode::Manual];

    pub fn code(self) -> i64 {
        ScaleMode::ALL.iter().position(|s| *s == self).unwrap_or(0) as i64
    }

    pub fn from_code(c: i64) -> ScaleMode {
        usize::try_from(c)
            .ok()
            .and_then(|k| ScaleMode::ALL.get(k).copied())
            .unwrap_or(ScaleMode::Automatic)
    }

    pub fn label(self) -> &'static str {
        match self {
            ScaleMode::Automatic => "Automatic",
            ScaleMode::Fit => "Fit",
            ScaleMode::Manual => "Manually defined",
        }
    }
}

/// What a model view shows (the View tab, P3D-050).
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub name: String,
    pub space: ObjectId,
    pub items: Vec<ObjectId>,
    pub viewpoint: Viewpoint,
    pub style: Style,
    pub scale_mode: ScaleMode,
    pub scale: f64,
    pub rotation: u8,
    pub upright: bool,
    pub align: bool,
    pub description: String,
    /// Shown when the item labeling scheme takes the view's own arrangement (P3D-051): how
    /// each item's properties are placed around its middle.
    pub display: DisplayChoice,
    pub labeling: String,
    pub selection: String,
    pub hidden: Vec<ObjectId>,
    pub edge_width: f64,
    pub black_edges: bool,
    pub moved: Vec<(ObjectId, (f64, f64))>,
    /// Not updated, moved or relabelled (P3D-057).
    pub frozen: bool,
    pub suppress_legend: bool,
    /// The scheme dimensioning the view (P3D-056); empty: none.
    pub dimensioning: String,
    pub drilling: bool,
    pub silhouettes: bool,
    pub legend_form: String,
    /// A copper unfold view and what it shows.
    pub unfold: Option<crate::copper_unfold::Show>,
}

/// The Display tab's choice (P3D-051): the view's own arrangement, or one of the project by
/// name; the default without either.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayChoice {
    pub named: String,
    pub own: Option<Arrangement>,
}

/// The standard edge width (mm; P3D-050).
pub const EDGE_WIDTH: f64 = 0.25;

/// Stands for the symbol a named arrangement of the project is bound to.
pub fn arrangement_subject() -> crate::component::SymbolRef {
    crate::component::SymbolRef {
        library: "<model view>".into(),
        number: 0,
        variant: crate::symbol::VariantName::A,
    }
}

/// The Display tab of view `o` (P3D-051): what it shows and what can be chosen. The default
/// is the item's designation in its middle.
pub fn arrangements(doc: &Document, o: &Object) -> crate::component::Arrangements {
    let default = crate::view_schemes::block(&[crate::symbol_starter::DT_KEY]);
    crate::component::resolve(doc, o, arrangement_subject(), default, Vec::new())
}

impl Settings {
    pub fn set_kind(&mut self, kind: Kind) {
        self.drilling = kind == Kind::DrillingView;
        self.unfold = (kind == Kind::CopperUnfold).then(crate::copper_unfold::Show::default);
    }

    /// The Display tab these settings give.
    pub fn arrangements(&self, doc: &Document) -> crate::component::Arrangements {
        let mut o = Object::new(CLASS);
        self.write(&mut o);
        arrangements(doc, &o)
    }

    pub fn new(space: ObjectId) -> Settings {
        Settings {
            name: String::new(),
            space,
            items: Vec::new(),
            viewpoint: Viewpoint::Front,
            style: Style::HiddenLines,
            scale_mode: ScaleMode::Automatic,
            scale: 1.0,
            rotation: 0,
            upright: false,
            align: false,
            description: String::new(),
            display: DisplayChoice::default(),
            labeling: String::new(),
            selection: view_schemes::DEFAULT.into(),
            hidden: Vec::new(),
            edge_width: EDGE_WIDTH,
            black_edges: false,
            moved: Vec::new(),
            frozen: false,
            suppress_legend: false,
            dimensioning: String::new(),
            drilling: false,
            silhouettes: true,
            legend_form: String::new(),
            unfold: None,
        }
    }

    /// Stores the settings on view `o`.
    pub fn write(&self, o: &mut Object) {
        let ids = |v: &[ObjectId]| {
            v.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let p = &mut o.props;
        p.insert_raw(NAME_KEY, 0, Value::Text(self.name.clone()));
        p.insert_raw(SPACE_KEY, 0, Value::Text(self.space.to_string()));
        p.insert_raw(ITEMS_KEY, 0, Value::Text(ids(&self.items)));
        let vp = Viewpoint::ALL
            .iter()
            .position(|v| *v == self.viewpoint)
            .unwrap_or(4);
        p.insert_raw(VIEWPOINT_KEY, 0, Value::Int(vp as i64));
        p.insert_raw(STYLE_KEY, 0, Value::Int(self.style.code()));
        p.insert_raw(SCALE_MODE_KEY, 0, Value::Int(self.scale_mode.code()));
        p.insert_raw(SCALE_KEY, 0, Value::Dec(self.scale));
        p.insert_raw(ROTATION_KEY, 0, Value::Int(i64::from(self.rotation % 4)));
        p.insert_raw(UPRIGHT_KEY, 0, Value::Bool(self.upright));
        p.insert_raw(ALIGN_KEY, 0, Value::Bool(self.align));
        p.insert_raw(DESCRIPTION_KEY, 0, Value::Text(self.description.clone()));
        let own = self.display.own.as_ref().map(Arrangement::to_text);
        p.insert_raw(arrangement::KEY, 0, Value::Text(own.unwrap_or_default()));
        let named = Value::Text(self.display.named.clone());
        p.insert_raw(crate::project_arrangements::REF_KEY, 0, named);
        p.insert_raw(LABELING_KEY, 0, Value::Text(self.labeling.clone()));
        p.insert_raw(SELECTION_KEY, 0, Value::Text(self.selection.clone()));
        p.insert_raw(HIDDEN_KEY, 0, Value::Text(ids(&self.hidden)));
        p.insert_raw(EDGE_WIDTH_KEY, 0, Value::Coord(self.edge_width));
        p.insert_raw(BLACK_EDGES_KEY, 0, Value::Bool(self.black_edges));
        let moved: Vec<String> = self
            .moved
            .iter()
            .map(|(id, (x, y))| format!("{id},{x},{y}"))
            .collect();
        p.insert_raw(MOVED_KEY, 0, Value::Text(moved.join("\n")));
        p.insert_raw(FROZEN_KEY, 0, Value::Bool(self.frozen));
        p.insert_raw(SUPPRESS_LEGEND_KEY, 0, Value::Bool(self.suppress_legend));
        p.insert_raw(DIMENSIONING_KEY, 0, Value::Text(self.dimensioning.clone()));
        p.insert_raw(DRILLING_KEY, 0, Value::Bool(self.drilling));
        p.insert_raw(SILHOUETTES_KEY, 0, Value::Bool(self.silhouettes));
        p.insert_raw(LEGEND_FORM_KEY, 0, Value::Text(self.legend_form.clone()));
        if let Some(show) = self.unfold {
            p.insert_raw(UNFOLD_KEY, 0, Value::Text(show.to_text()));
        }
    }

    /// The settings stored on view `o`.
    pub fn of(o: &Object) -> Option<Settings> {
        let id = |t: &str| ObjectId::parse(t);
        let int = |k: &str| o.get(k).and_then(Value::as_int).unwrap_or(0);
        let flag = |k: &str| matches!(o.get(k), Some(Value::Bool(true)));
        Some(Settings {
            name: o.text(NAME_KEY).to_string(),
            space: id(o.text(SPACE_KEY))?,
            items: o.text(ITEMS_KEY).split(',').filter_map(id).collect(),
            viewpoint: usize::try_from(int(VIEWPOINT_KEY))
                .ok()
                .and_then(|k| Viewpoint::ALL.get(k).copied())
                .unwrap_or(Viewpoint::Front),
            style: Style::from_code(int(STYLE_KEY)).unwrap_or(Style::HiddenLines),
            scale_mode: ScaleMode::from_code(int(SCALE_MODE_KEY)),
            scale: match o.get(SCALE_KEY) {
                Some(Value::Dec(d)) if *d > 0.0 => *d,
                _ => 1.0,
            },
            rotation: (int(ROTATION_KEY).rem_euclid(4)) as u8,
            upright: flag(UPRIGHT_KEY),
            align: flag(ALIGN_KEY),
            description: o.text(DESCRIPTION_KEY).to_string(),
            display: DisplayChoice {
                named: o.text(crate::project_arrangements::REF_KEY).to_string(),
                own: Arrangement::from_text(o.text(arrangement::KEY)),
            },
            labeling: o.text(LABELING_KEY).to_string(),
            selection: o.text(SELECTION_KEY).to_string(),
            hidden: o.text(HIDDEN_KEY).split(',').filter_map(id).collect(),
            edge_width: match o.get(EDGE_WIDTH_KEY) {
                Some(Value::Coord(d)) if *d >= 0.0 => *d,
                _ => EDGE_WIDTH,
            },
            black_edges: flag(BLACK_EDGES_KEY),
            moved: o
                .text(MOVED_KEY)
                .lines()
                .filter_map(|l| {
                    let mut it = l.split(',');
                    let item = id(it.next()?)?;
                    let x = it.next()?.trim().parse().ok()?;
                    let y = it.next()?.trim().parse().ok()?;
                    Some((item, (x, y)))
                })
                .collect(),
            frozen: frozen(o),
            suppress_legend: flag(SUPPRESS_LEGEND_KEY),
            dimensioning: o.text(DIMENSIONING_KEY).to_string(),
            drilling: flag(DRILLING_KEY),
            silhouettes: !matches!(o.get(SILHOUETTES_KEY), Some(Value::Bool(false))),
            legend_form: o.text(LEGEND_FORM_KEY).to_string(),
            unfold: o
                .get(UNFOLD_KEY)
                .and_then(Value::as_text)
                .map(crate::copper_unfold::Show::of),
        })
    }
}

/// A new model view on `page` in `frame` (P3D-050), named after the highest numeric view
/// name plus one when `settings.name` is empty.
pub fn new(doc: &Document, page: ObjectId, frame: Rect, settings: &Settings) -> (ObjectId, Change) {
    let mut s = settings.clone();
    if s.name.trim().is_empty() {
        let highest = views(doc)
            .iter()
            .filter_map(|v| v.text(NAME_KEY).trim().parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        s.name = (highest + 1).to_string();
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(rectangle(frame)),
    );
    s.write(&mut o);
    (o.id, Change::Insert(o))
}

/// The changes storing `settings` on view `id`.
pub fn set(doc: &Document, id: ObjectId, settings: &Settings) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("no such model view")?;
    let mut n = o.clone();
    settings.write(&mut n);
    Ok(n.props
        .iter()
        .filter(|(k, slot, v)| o.props.get(k, *slot) != Some(*v))
        .map(|(k, _, v)| Change::set(id, k, v.clone()))
        .collect())
}

/// Whether view `id` (none: a new one) may be called `name`: names are unique in the project
/// (P3D-050). An empty name is the next number.
pub fn check_name(doc: &Document, id: Option<ObjectId>, name: &str) -> Result<(), String> {
    let name = name.trim();
    match views(doc)
        .into_iter()
        .any(|v| Some(v.id) != id && v.text(NAME_KEY) == name)
    {
        true => Err("There is already a model view of this name".into()),
        false => Ok(()),
    }
}

/// The view `o` is or was generated by.
pub fn view_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    let id = if o.class == CLASS {
        o.id
    } else {
        ObjectId::parse(o.text(OF_KEY))?
    };
    doc.get(id).filter(|v| v.class == CLASS).map(|v| v.id)
}

/// The 3D item generated element `o` shows.
pub fn item_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    let id = ObjectId::parse(o.text(ITEM_KEY))?;
    doc.get(id).map(|x| x.id)
}

/// The views showing any of `items` (P3D-049), by name.
pub fn showing(doc: &Document, items: &[ObjectId]) -> Vec<ObjectId> {
    views(doc)
        .into_iter()
        .filter(|v| shown(doc, v).iter().any(|o| items.contains(&o.id)))
        .map(|v| v.id)
        .collect()
}

/// What of view `id` shows `items` (P3D-049: Go to (graphic)): their lines and texts; the
/// view as a whole where it has none of their own, as when shaded or a drilling view.
pub fn representation(doc: &Document, id: ObjectId, items: &[ObjectId]) -> Vec<ObjectId> {
    let own: Vec<ObjectId> = generated(doc, id)
        .into_iter()
        .filter(|o| item_of(doc, o).is_some_and(|i| items.contains(&i)))
        .map(|o| o.id)
        .collect();
    if own.is_empty() { vec![id] } else { own }
}

/// The project's model views, by name (P3D-053).
pub fn views(doc: &Document) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.of_class(CLASS).collect();
    v.sort_by(|a, b| {
        crate::page::NaturalKey::new(a.text(NAME_KEY))
            .cmp(&crate::page::NaturalKey::new(b.text(NAME_KEY)))
    });
    v
}

pub fn frozen(o: &Object) -> bool {
    matches!(o.get(FROZEN_KEY), Some(Value::Bool(true)))
}

/// View `id` given the frame `r`.
pub fn set_frame(id: ObjectId, r: Rect) -> Change {
    Change::set(
        id,
        crate::graphics::GEOMETRY_KEY,
        Value::Shape(rectangle(r)),
    )
}

fn rectangle(r: Rect) -> Shape {
    Shape::Rectangle {
        corner: r.min,
        width: r.width(),
        height: r.height(),
        angle: 0.0,
    }
}

/// The frame of view `o`.
pub fn frame(o: &Object) -> Option<Rect> {
    crate::graphics::shape_of(o).map(Shape::bounds)
}

fn offset(o: &Object) -> (f64, f64) {
    let v: Vec<f64> = o
        .text(OFFSET_KEY)
        .split(',')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    match v[..] {
        [x, y] => (x, y),
        _ => (0.0, 0.0),
    }
}

/// The form chosen for the legend of view `o` (MFG-017), if any.
pub fn legend_form(o: &Object) -> Option<String> {
    let form = o.text(LEGEND_FORM_KEY).trim();
    (!form.is_empty()).then(|| form.to_string())
}

/// The elements generated for view `id`.
pub fn generated(doc: &Document, id: ObjectId) -> Vec<&Object> {
    let key = id.to_string();
    let Some(page) = doc.get(id).and_then(|o| o.parent) else {
        return Vec::new();
    };
    doc.children(page)
        .filter(|o| o.text(OF_KEY) == key)
        .collect()
}

/// A model's source: the loaded model of an item, if any.
pub type Models<'a> = dyn Fn(&Object) -> Option<Arc<Model>> + 'a;

/// What a view is generated with.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub models: &'a Models<'a>,
    /// A user outline by name, for the cut-outs of drilling views and unfolds (MFG-017).
    pub outline: &'a dyn Fn(&str) -> Option<crate::outline::Outline>,
    pub fmt: &'a DisplayFormat,
    pub lang: &'a Lang,
    pub look: Look,
    pub schemes: &'a ViewSchemes,
}

/// The items basic item `id` stands for (P3D-050): itself; those on it for a mounting
/// surface, with the item it belongs to; else the next item above that has graphics.
fn basis_items(doc: &Document, id: ObjectId) -> Vec<ObjectId> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    if p3::is_item(o) {
        return vec![id];
    }
    let mut at = o.parent.and_then(|p| doc.get(p));
    while let Some(p) = at.filter(|p| !p3::is_item(p)) {
        at = p.parent.and_then(|q| doc.get(q));
    }
    let Some(owner) = at else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface) {
        let to_surface = crate::logic3d::world(doc, o).inverse();
        out.extend(
            doc.children(owner.id)
                .filter(|c| p3::is_item(c))
                .filter(|c| {
                    let at = p3::world(doc, c).translation;
                    to_surface.apply(at).z.abs() < SURFACE_TOLERANCE
                })
                .map(|c| c.id),
        );
    }
    out.push(owner.id);
    out
}

/// How far the origin of an item mounted on a surface may lie off it (mm).
const SURFACE_TOLERANCE: f64 = 1.0;

/// The items below view `s`'s basic items, or of its whole layout space, whether shown or
/// not.
pub fn selectable<'a>(doc: &'a Document, s: &Settings) -> Vec<&'a Object> {
    let all = p3::items_in(doc, s.space);
    if s.items.is_empty() {
        return all;
    }
    // A surface's owner is drawn without what is mounted on its other sides.
    let mut with_all: HashSet<ObjectId> = HashSet::new();
    let mut alone: HashSet<ObjectId> = HashSet::new();
    for id in &s.items {
        let whole = doc.get(*id).is_some_and(p3::is_item);
        let mut found = basis_items(doc, *id);
        if !whole {
            alone.extend(found.pop());
        }
        with_all.extend(found);
    }
    all.into_iter()
        .filter(|o| {
            let mut at = Some(*o);
            let mut depth = 0;
            while let Some(x) = at.filter(|_| depth < 256) {
                if with_all.contains(&x.id) {
                    return true;
                }
                at = x.parent.and_then(|p| doc.get(p));
                depth += 1;
            }
            alone.contains(&o.id)
        })
        .collect()
}

/// The items view `s` leaves out: by its selection scheme, else those hidden by hand.
pub fn hidden(doc: &Document, s: &Settings, schemes: &ViewSchemes) -> Vec<ObjectId> {
    match schemes.selection.get(&s.selection) {
        Some(scheme) => selectable(doc, s)
            .into_iter()
            .filter(|o| !scheme.value.shows(o))
            .map(|o| o.id)
            .collect(),
        None => s.hidden.clone(),
    }
}

/// The items view `s` draws: its basic items with everything mounted below them, or every
/// item of its layout space; hidden ones left out (P3D-004).
fn drawn<'a>(doc: &'a Document, s: &Settings) -> Vec<&'a Object> {
    let hidden: HashSet<ObjectId> = s.hidden.iter().copied().collect();
    selectable(doc, s)
        .into_iter()
        .filter(|o| !hidden.contains(&o.id) && !crate::devices3d::hidden(doc, o))
        .collect()
}

/// The auxiliary lines view `s` draws (P3D-039), projected: those of its layout space, and
/// with basic items only the ones beside them, inside the bounds `of` of what is drawn.
fn auxiliary_lines(
    doc: &Document,
    s: &Settings,
    basis: &Basis,
    of: Option<(pj::P2, pj::P2)>,
) -> Vec<(pj::P2, pj::P2)> {
    let flat = |p| {
        let (x, y, _) = basis.project(p);
        (x, y)
    };
    let beside = |p: pj::P2| {
        s.items.is_empty()
            || of.is_some_and(|(lo, hi)| {
                p.0 > lo.0 - 1e-6 && p.0 < hi.0 + 1e-6 && p.1 > lo.1 - 1e-6 && p.1 < hi.1 + 1e-6
            })
    };
    doc.children(s.space)
        .filter(|o| o.class == crate::edit3d::AUX_CLASS && !s.hidden.contains(&o.id))
        .map(|o| {
            let (a, b) = crate::edit3d::aux_ends(o);
            (flat(a), flat(b))
        })
        .filter(|(a, b)| beside(*a) && beside(*b))
        // Seen end on there is nothing to draw.
        .filter(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1) > 1e-6)
        .collect()
}

/// The items view `o` shows (P3D-055: what its enclosure legend lists).
pub fn shown<'a>(doc: &'a Document, o: &Object) -> Vec<&'a Object> {
    Settings::of(o).map(|s| drawn(doc, &s)).unwrap_or_default()
}

/// The arrangement labelling each of `items` in view `s` (P3D-051, P3D-057).
fn labels(
    doc: &Document,
    s: &Settings,
    items: &[&Object],
    schemes: &ViewSchemes,
) -> Vec<Option<Arrangement>> {
    let own = s.arrangements(doc).shown;
    let Some(space) = doc.get(s.space).filter(|_| !s.labeling.is_empty()) else {
        return vec![None; items.len()];
    };
    items
        .iter()
        .map(|o| schemes.arrangement(doc, &s.labeling, &own, space, o))
        .collect()
}

/// Move property text (P3D-058): the label block of `item` in view `id` moved by `delta`
/// paper millimetres, kept across updates.
pub fn move_label(
    doc: &Document,
    id: ObjectId,
    item: ObjectId,
    delta: (f64, f64),
) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("no such model view")?;
    if frozen(o) {
        return Err("The model view is frozen".into());
    }
    let mut s = Settings::of(o).ok_or("the model view names no layout space")?;
    let before = s
        .moved
        .iter()
        .find(|(i, _)| *i == item)
        .map(|(_, d)| *d)
        .unwrap_or((0.0, 0.0));
    s.moved.retain(|(i, _)| *i != item);
    s.moved
        .push((item, (before.0 + delta.0, before.1 + delta.1)));
    set(doc, id, &s)
}

/// Reset moved property text (P3D-058): `items`' labels back at their default places.
pub fn reset_labels(
    doc: &Document,
    id: ObjectId,
    items: &[ObjectId],
) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("no such model view")?;
    let mut s = Settings::of(o).ok_or("the model view names no layout space")?;
    s.moved.retain(|(i, _)| !items.contains(i));
    set(doc, id, &s)
}

/// An item's model in its own coordinates: the loaded one, else the cuboid of its stored
/// dimensions.
pub(crate) fn model_of(doc: &Document, o: &Object, models: &Models<'_>) -> Option<Arc<Model>> {
    models(o).or_else(|| {
        crate::collision3d::stored_bounds(doc, o).map(|(lo, hi)| Arc::new(Model::cuboid(lo, hi)))
    })
}

/// What is projected: per drawn item (or 3D macro insertion when simplified) a model and
/// its world transform, tagged by the index of the item it labels.
fn instances(
    doc: &Document,
    s: &Settings,
    items: &[&Object],
    models: &Models<'_>,
) -> Vec<(Arc<Model>, Rigid, usize)> {
    let mut out = Vec::new();
    let mut macros: BTreeMap<
        String,
        (seized_geom::view3d::Vec3, seized_geom::view3d::Vec3, usize),
    > = BTreeMap::new();
    for (k, o) in items.iter().enumerate() {
        let Some(m) = model_of(doc, o, models) else {
            continue;
        };
        let world = p3::world(doc, o);
        let instance = o.text(crate::macros::INSTANCE_KEY);
        if s.style.simplified() && !instance.is_empty() {
            // P3D-050: a 3D macro insertion drawn as the cuboid of its bounds.
            if let Some((lo, hi)) = m.bounds() {
                let corners = [
                    (lo.x, lo.y, lo.z),
                    (hi.x, lo.y, lo.z),
                    (lo.x, hi.y, lo.z),
                    (lo.x, lo.y, hi.z),
                    (hi.x, hi.y, lo.z),
                    (hi.x, lo.y, hi.z),
                    (lo.x, hi.y, hi.z),
                    (hi.x, hi.y, hi.z),
                ]
                .map(|(x, y, z)| world.apply(seized_geom::view3d::v3(x, y, z)));
                let e = macros
                    .entry(instance.to_string())
                    .or_insert((corners[0], corners[0], k));
                for c in corners {
                    e.0 = seized_geom::view3d::v3(e.0.x.min(c.x), e.0.y.min(c.y), e.0.z.min(c.z));
                    e.1 = seized_geom::view3d::v3(e.1.x.max(c.x), e.1.y.max(c.y), e.1.z.max(c.z));
                }
            }
            continue;
        }
        out.push((m, world, k));
    }
    for (lo, hi, k) in macros.into_values() {
        out.push((Arc::new(Model::cuboid(lo, hi)), Rigid::IDENTITY, k));
    }
    out
}

/// The view direction of `s` (P3D-049): the viewpoint's, or facing the first basic item's
/// mounting surface when aligned.
fn basis(doc: &Document, s: &Settings) -> Basis {
    if s.align
        && let Some(surface) = s.items.first().and_then(|id| {
            crate::logic3d::of_item(doc, *id)
                .into_iter()
                .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
        })
    {
        let w = crate::logic3d::world(doc, surface);
        return Basis::facing(
            w.apply_direction(seized_geom::view3d::v3(0.0, 0.0, 1.0)),
            w.apply_direction(seized_geom::view3d::v3(1.0, 0.0, 0.0)),
        );
    }
    Basis::from_view(s.viewpoint.view())
}

/// The text a label shows for item `o`: its navigator label for the device tag, else the
/// property's displayed value.
fn label_text(doc: &Document, o: &Object, p: &PlacedProperty, fmt: &DisplayFormat) -> String {
    let key = p.property.as_str();
    if key == crate::symbol_starter::DT_KEY
        || key == crate::identifier::Block::Device.key()
        || key == p3::NAME_KEY
    {
        return p.shown(&crate::devices3d::label(doc, o));
    }
    // An item placed for a device leaves the device's data with the function that has its
    // parts.
    let of = |o: &Object| o.props.get(key, p.slot).map(|v| v.display(fmt));
    let value = of(o)
        .filter(|v| !v.is_empty())
        .or_else(|| of(p3::part_holder(doc, o)))
        .or_else(|| {
            let part = p3::part_of(doc, o)?;
            of(part)
        });
    p.shown(&value.unwrap_or_default())
}

/// The texts labelling `item` in view `s` about a point on `page`, turned by an angle; where
/// they were moved to when they were (P3D-058).
pub(crate) fn label(
    doc: &Document,
    s: &Settings,
    item: &Object,
    (page, at, angle): (ObjectId, Point, f64),
    ctx: &Context<'_>,
) -> Vec<Change> {
    let moved = s.moved.iter().find(|(i, _)| *i == item.id);
    let (dx, dy) = moved.map_or((0.0, 0.0), |(_, d)| *d);
    let place = (page, pt(at.x + dx, at.y + dy), angle);
    match labels(doc, s, &[item], ctx.schemes).remove(0) {
        Some(a) => texts(doc, item, &a, place, ctx),
        None => Vec::new(),
    }
}

/// What the labels of `items` in view `s` say and how they are arranged, for its signature.
pub(crate) fn label_signature(
    doc: &Document,
    s: &Settings,
    items: &[&Object],
    ctx: &Context<'_>,
) -> String {
    let mut out = String::new();
    for (item, a) in items.iter().zip(labels(doc, s, items, ctx.schemes)) {
        let Some(a) = a else { continue };
        out.push_str(&a.to_text());
        for p in &a.properties {
            out.push_str(&label_text(doc, item, p, ctx.fmt));
            out.push('\n');
        }
    }
    out
}

/// The signature of what view `o` would be generated from (ADR-0124).
pub fn signature(doc: &Document, o: &Object, ctx: &Context<'_>) -> String {
    use std::hash::{Hash, Hasher};
    let Some(mut s) = Settings::of(o) else {
        return String::new();
    };
    s.hidden = hidden(doc, &s, ctx.schemes);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{s:?}").hash(&mut h);
    format!("{:?}", frame(o)).hash(&mut h);
    o.text(OFFSET_KEY).hash(&mut h);
    let dimensioning = ctx.schemes.dimensions(&s.dimensioning);
    format!("{dimensioning:?}").hash(&mut h);
    if s.drilling {
        crate::drilling_view::signature_text(doc, &s, ctx).hash(&mut h);
        return format!("{:016x}", h.finish());
    }
    if s.unfold.is_some() {
        crate::copper_unfold::signature_text(doc, &s, ctx).hash(&mut h);
        return format!("{:016x}", h.finish());
    }
    format!("{:?}", ctx.look).hash(&mut h);
    let items = drawn(doc, &s);
    label_signature(doc, &s, &items, ctx).hash(&mut h);
    if dimensioning.is_some_and(|d| d.cutouts) {
        format!("{:?}", vd::cutouts(doc, &items)).hash(&mut h);
    }
    for item in &items {
        item.id.hash(&mut h);
        item.text(p3::MODEL_KEY).hash(&mut h);
        format!("{:?}", p3::world(doc, item)).hash(&mut h);
        format!("{:?}", crate::collision3d::stored_bounds(doc, item)).hash(&mut h);
        (ctx.models)(item).is_some().hash(&mut h);
    }
    for o in doc.children(s.space) {
        if o.class == crate::edit3d::AUX_CLASS {
            format!("{:?}", crate::edit3d::aux_ends(o)).hash(&mut h);
        }
    }
    format!("{:016x}", h.finish())
}

/// Whether view `o` no longer shows its layout space as it is (P3D-052).
pub fn outdated(doc: &Document, o: &Object, ctx: &Context<'_>) -> bool {
    o.text(SIGNATURE_KEY) != signature(doc, o, ctx)
}

/// The scale (n of 1:n) view `s` takes for content of `size` in `frame` (P3D-050).
pub fn scale_for(s: &Settings, size: (f64, f64), frame: (f64, f64)) -> f64 {
    let size = if s.rotation % 2 == 1 {
        (size.1, size.0)
    } else {
        size
    };
    match s.scale_mode {
        ScaleMode::Automatic => pj::fitting_scale(size, frame, false),
        ScaleMode::Fit => pj::fitting_scale(size, frame, true),
        ScaleMode::Manual => s.scale.max(1e-6),
    }
}

/// Update (P3D-052): the changes replacing view `id`'s generated elements with new ones from
/// its layout space as it is now. Refused for frozen views.
pub fn update(doc: &Document, id: ObjectId, ctx: &Context<'_>) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("no such model view")?;
    if frozen(o) {
        return Err(format!(
            "Model view {} is frozen: unfreeze it first",
            o.text(NAME_KEY)
        ));
    }
    let mut s = Settings::of(o).ok_or("the model view names no layout space")?;
    let page = o.parent.ok_or("the model view lies on no page")?;
    let frame = frame(o).ok_or("the model view has no frame")?;
    let mut changes: Vec<Change> = generated(doc, id)
        .iter()
        .map(|g| Change::Remove(g.id))
        .collect();
    // With a selection scheme the view keeps what it leaves out, for its legend.
    let left_out = hidden(doc, &s, ctx.schemes);
    if s.hidden != left_out {
        s.hidden = left_out;
        let ids: Vec<String> = s.hidden.iter().map(ToString::to_string).collect();
        changes.push(Change::set(id, HIDDEN_KEY, Value::Text(ids.join(","))));
    }
    let done = Change::set(id, SIGNATURE_KEY, Value::Text(signature(doc, o, ctx)));
    let look = &ctx.look;
    if let Some(show) = s.unfold {
        changes.extend(crate::copper_unfold::generate(
            doc,
            id,
            &s,
            show,
            page,
            frame,
            offset(o),
            ctx,
        ));
        changes.push(done);
        return Ok(changes);
    }
    if s.drilling {
        changes.extend(crate::drilling_view::generate(
            doc,
            id,
            &s,
            page,
            frame,
            offset(o),
            ctx,
        ));
        changes.push(done);
        return Ok(changes);
    }
    let items = drawn(doc, &s);
    let inst = instances(doc, &s, &items, ctx.models);
    let basis = basis(doc, &s);
    let refs: Vec<Instance<'_>> = inst
        .iter()
        .map(|(m, t, k)| Instance {
            model: m,
            transform: *t,
            tag: *k,
        })
        .collect();
    let drawn_bounds = pj::bounds(&refs, &basis);
    let auxiliary = auxiliary_lines(doc, &s, &basis, drawn_bounds);
    let bounds = auxiliary
        .iter()
        .flat_map(|(a, b)| [*a, *b])
        .fold(drawn_bounds, |all, p| {
            let (lo, hi) = all.unwrap_or((p, p));
            Some((
                (lo.0.min(p.0), lo.1.min(p.1)),
                (hi.0.max(p.0), hi.1.max(p.1)),
            ))
        });
    let Some((lo, hi)) = bounds else {
        changes.push(done);
        return Ok(changes);
    };
    let fw = frame.max.x - frame.min.x;
    let fh = frame.max.y - frame.min.y;
    let n = scale_for(&s, (hi.0 - lo.0, hi.1 - lo.1), (fw, fh));
    let projected = pj::project(&refs, &basis, PAPER_CELL * n);
    let centre = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
    let (ox, oy) = offset(o);
    let mid = (
        (frame.min.x + frame.max.x) / 2.0 + ox,
        (frame.min.y + frame.max.y) / 2.0 + oy,
    );
    let to_paper = |p: pj::P2| -> Point {
        let local = ((p.0 - centre.0) / n, (p.1 - centre.1) / n);
        let (x, y) = pj::turn(local, s.rotation);
        pt(mid.0 + x, mid.1 + y)
    };
    let tag = |mut c: Change| {
        if let Change::Insert(o) = &mut c {
            o.props.insert_raw(OF_KEY, 0, Value::Text(id.to_string()));
        }
        c
    };
    if s.style.shaded() {
        for f in &projected.facets {
            let points: Vec<Point> = f.corners.iter().map(|c| to_paper(*c)).collect();
            let (_, mut c) = crate::graphics::new_element(
                page,
                Shape::Polyline {
                    points,
                    closed: true,
                    bulges: Vec::new(),
                },
            );
            if let Change::Insert(o) = &mut c {
                // Flat light: a grey from the facing cosine.
                let g = (90.0 + 150.0 * f.light).round().clamp(0.0, 255.0) as u8;
                o.props.insert_raw(
                    crate::format::FILL_KEY,
                    0,
                    Value::Int(crate::format::Fill::Solid.code()),
                );
                o.props
                    .insert_raw(crate::format::FILL_OWN_COLOR_KEY, 0, Value::Bool(true));
                o.props.insert_raw(
                    crate::format::FILL_COLOR_KEY,
                    0,
                    Value::Int(i64::from(crate::color::nearest_index([g; 3]))),
                );
                o.props.insert_raw(
                    crate::format::LINE_TYPE_KEY,
                    0,
                    Value::Int(crate::format::LineType::Solid.code()),
                );
            }
            changes.push(tag(c));
        }
    }
    for r in &projected.runs {
        // Hidden runs only in wire frame (P3D-050: hidden edges visible there).
        if !r.visible && s.style != Style::WireFrame {
            continue;
        }
        let (_, mut c) = crate::graphics::new_element(
            page,
            Shape::Line {
                a: to_paper(r.a),
                b: to_paper(r.b),
            },
        );
        if let Change::Insert(o) = &mut c {
            let color = match (r.visible, s.black_edges && !s.style.shaded()) {
                (_, true) => i64::from(crate::color::INK),
                (true, _) => look.line,
                (false, _) => look.hidden,
            };
            o.props
                .insert_raw(crate::format::COLOR_KEY, 0, Value::Int(color));
            if s.edge_width > 0.0 {
                let key = crate::graphics::LINE_THICKNESS_KEY;
                o.props.insert_raw(key, 0, Value::Coord(s.edge_width));
            }
            let item = items[r.tag].id.to_string();
            o.props.insert_raw(ITEM_KEY, 0, Value::Text(item));
        }
        changes.push(tag(c));
    }
    for (a, b) in auxiliary {
        let (a, b) = (to_paper(a), to_paper(b));
        let (_, mut c) = crate::graphics::new_element(page, Shape::Line { a, b });
        if let Change::Insert(o) = &mut c {
            use crate::format::{COLOR_KEY, LINE_TYPE_KEY, LineType};
            o.props.insert_raw(COLOR_KEY, 0, Value::Int(look.hidden));
            let dashed = Value::Int(LineType::Dashed.code());
            o.props.insert_raw(LINE_TYPE_KEY, 0, dashed);
        }
        changes.push(tag(c));
    }
    // Labels (P3D-051): not in isometric views; an item's texts around its middle.
    if s.viewpoint.is_orthogonal() {
        let turned = f64::from(s.rotation % 4) * 90.0;
        for (k, a) in labels(doc, &s, &items, ctx.schemes).into_iter().enumerate() {
            let points = projected
                .runs
                .iter()
                .filter(|r| r.tag == k)
                .flat_map(|r| [to_paper(r.a), to_paper(r.b)]);
            let (Some(a), Some(bounds)) = (a, Rect::around(points)) else {
                continue;
            };
            let from_space = ctx.schemes.takes_space(&s.labeling, items[k]);
            // P3D-050: only texts taken from the layout space can be kept upright.
            let angle = if s.upright && from_space { 0.0 } else { turned };
            let (dx, dy) = s
                .moved
                .iter()
                .find(|(i, _)| *i == items[k].id)
                .map(|(_, d)| *d)
                .unwrap_or((0.0, 0.0));
            let at = pt(
                (bounds.min.x + bounds.max.x) / 2.0 + dx,
                (bounds.min.y + bounds.max.y) / 2.0 + dy,
            );
            for c in texts(doc, items[k], &a, (page, at, angle), ctx) {
                changes.push(tag(c));
            }
        }
    }
    if let Some(scheme) = ctx.schemes.dimensions(&s.dimensioning)
        && s.viewpoint.is_orthogonal()
    {
        let bounds: Vec<Option<Rect>> = (0..items.len())
            .map(|k| {
                let runs = projected.runs.iter().filter(|r| r.tag == k);
                Rect::around(runs.flat_map(|r| [to_paper(r.a), to_paper(r.b)]))
            })
            .collect();
        let shown = vd::Shown {
            items: &items,
            bounds: &bounds,
            to_paper: &|p| {
                let (x, y, _) = basis.project(p);
                to_paper((x, y))
            },
            toward: basis.toward,
            scale: n,
        };
        for d in vd::dimensions(doc, scheme, &shown) {
            changes.push(tag(Change::Insert(vd::element(page, d, n))));
        }
    }
    changes.push(done);
    Ok(changes)
}

/// Whether view `o` leaves items without their dimensions because it does not face their
/// mounting surface (P3D-056); [`vd::MISSED`] says so.
pub fn undimensioned(doc: &Document, o: &Object, schemes: &ViewSchemes) -> bool {
    let Some(s) = Settings::of(o).filter(|s| Kind::of(s) == Kind::ModelView) else {
        return false;
    };
    schemes.dimensions(&s.dimensioning).is_some_and(|scheme| {
        s.viewpoint.is_orthogonal()
            && vd::misses(doc, scheme, &drawn(doc, &s), basis(doc, &s).toward)
    })
}

/// The texts labelling `item` by arrangement `a` about `origin` on `page`, turned by
/// `angle`. The block is laid out as a component's (DEV-056), so its texts do not overlap.
fn texts(
    doc: &Document,
    item: &Object,
    a: &Arrangement,
    (page, origin, angle): (ObjectId, Point, f64),
    ctx: &Context<'_>,
) -> Vec<Change> {
    use crate::text;
    let turn = seized_geom::Transform::rotate(angle, origin);
    let values: Vec<String> = a
        .properties
        .iter()
        .map(|p| label_text(doc, item, p, ctx.fmt))
        .collect();
    let shown: Vec<bool> = a
        .properties
        .iter()
        .zip(&values)
        .map(|(p, v)| p.visible && !v.is_empty())
        .collect();
    let mut looks: Vec<text::TextLook> = a
        .properties
        .iter()
        .zip(&values)
        .map(|(p, v)| {
            let size = p.size.unwrap_or(LABEL_SIZE);
            text::TextLook {
                lines: match &p.align_box {
                    Some(r) => r.layout(v, size),
                    None => v.split('\n').map(String::from).collect(),
                },
                at: turn.apply(pt(origin.x + p.at.x, origin.y + p.at.y)),
                size,
                font: 1,
                bold: false,
                italic: false,
                underline: false,
                alignment: text::Alignment::from_code(p.align),
                angle: p.angle + angle,
                row_spacing: p.row_spacing.unwrap_or(1.0),
                text_box: crate::layers::TextBox::from_code(p.text_box.unwrap_or(0)),
                align_box: p.align_box.map(|r| (r.width, r.height)),
            }
        })
        .collect();
    arrangement::dock(&a.properties, &mut looks, &shown);
    looks
        .into_iter()
        .zip(&a.properties)
        .zip(shown)
        .filter(|(_, shown)| *shown)
        .map(|((look, p), _)| {
            // Lines as laid out: a box has wrapped them already.
            let content = MlText::single(ctx.lang.clone(), look.lines.join("\n"));
            let mut props = vec![
                (text::CONTENT_KEY, Value::MlText(content)),
                (text::ANGLE_KEY, Value::Dec(look.angle)),
                (text::SIZE_KEY, Value::Dec(look.size)),
                (text::ALIGNMENT_KEY, Value::Int(look.alignment.code())),
                (text::ROW_SPACING_KEY, Value::Dec(look.row_spacing)),
                (text::TEXT_BOX_KEY, Value::Int(look.text_box.code())),
            ];
            if let Some(b) = &p.align_box {
                props.extend([
                    (text::BOX_ACTIVE_KEY, Value::Bool(true)),
                    (text::BOX_WIDTH_KEY, Value::Dec(b.width)),
                    (text::BOX_HEIGHT_KEY, Value::Dec(b.height)),
                ]);
            }
            let (_, mut c) = text::new_text(page, look.at, props);
            if let Change::Insert(o) = &mut c {
                let id = Value::Text(item.id.to_string());
                o.props.insert_raw(ITEM_KEY, 0, id);
            }
            c
        })
        .collect()
}

/// The height of label texts without a size of their own (mm).
const LABEL_SIZE: f64 = 2.5;

/// The view page templates (P3D-054): a project setting of named templates.
pub const TEMPLATES_SETTING: &str = "project.model_view.templates";

/// What a view page template generates (P3D-054, AUTO-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    ModelView,
    DrillingView,
    CopperUnfold,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::ModelView, Kind::DrillingView, Kind::CopperUnfold];

    pub fn label(self) -> &'static str {
        match self {
            Kind::ModelView => "Model view",
            Kind::DrillingView => "2D drilling view",
            Kind::CopperUnfold => "Copper unfold",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            Kind::ModelView => "Model views",
            Kind::DrillingView => "2D drilling views",
            Kind::CopperUnfold => "Copper unfolds",
        }
    }

    /// The kind of a view with `settings`.
    pub fn of(settings: &Settings) -> Kind {
        if settings.drilling {
            Kind::DrillingView
        } else if settings.unfold.is_some() {
            Kind::CopperUnfold
        } else {
            Kind::ModelView
        }
    }
}

/// A template generating view pages (P3D-054): one page per basic item matching its filter,
/// or one per layout space without a filter, each with a view of these settings.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Template {
    #[serde(default)]
    pub kind: Kind,
    /// The number of the first page generated.
    pub start_page: u32,
    /// Basic items are the items whose function definition contains this text; empty: one
    /// view per layout space.
    #[serde(default)]
    pub filter: String,
    /// The viewpoint's code (top, front, …).
    pub viewpoint: String,
    /// The style code (AUTO-045).
    pub style: i64,
    /// The view's frame on the page: lower left corner and size, mm.
    pub frame: (f64, f64, f64, f64),
    #[serde(default)]
    pub labeling: String,
    /// The page description.
    #[serde(default)]
    pub description: String,
}

impl Default for Template {
    fn default() -> Self {
        Template {
            kind: Kind::ModelView,
            start_page: 1,
            filter: String::new(),
            viewpoint: "front".into(),
            style: Style::HiddenLines.code(),
            frame: (20.0, 20.0, 380.0, 250.0),
            labeling: String::new(),
            description: String::new(),
        }
    }
}

impl Template {
    /// What the template generates (P3D-054): per page its layout space and basic item, in
    /// layout space and item order.
    pub fn matches(&self, doc: &Document) -> Vec<(ObjectId, Option<ObjectId>)> {
        let mut out = Vec::new();
        for space in crate::layout_space::layout_spaces(doc) {
            if self.filter.trim().is_empty() {
                out.push((space.id, None));
                continue;
            }
            for item in p3::items_in(doc, space.id) {
                if item
                    .text(crate::function::DEFINITION_KEY)
                    .contains(self.filter.trim())
                {
                    out.push((space.id, Some(item.id)));
                }
            }
        }
        out
    }

    /// The view settings for one generated page.
    pub fn settings(&self, space: ObjectId, item: Option<ObjectId>) -> Settings {
        let mut s = Settings::new(space);
        s.items = item.into_iter().collect();
        s.viewpoint = Viewpoint::from_code(&self.viewpoint).unwrap_or(Viewpoint::Front);
        s.style = Style::from_code(self.style).unwrap_or(Style::HiddenLines);
        s.labeling = self.labeling.clone();
        s.set_kind(self.kind);
        s
    }

    /// The views the project already has of what [`Self::settings`] shows for `space` and
    /// `item`: the same kind, viewpoint, layout space and basic item (AUTO-038:
    /// REPLACEEXISTING). A frozen view is left out: it must not change.
    pub fn existing<'a>(
        &self,
        doc: &'a Document,
        space: ObjectId,
        item: Option<ObjectId>,
    ) -> Vec<&'a Object> {
        let wanted = self.settings(space, item);
        views(doc)
            .into_iter()
            .filter(|o| !frozen(o))
            .filter(|o| {
                Settings::of(o).is_some_and(|s| {
                    Kind::of(&s) == self.kind
                        && s.viewpoint == wanted.viewpoint
                        && s.space == space
                        && s.items == wanted.items
                })
            })
            .collect()
    }

    pub fn frame(&self) -> Rect {
        let (x, y, dx, dy) = self.frame;
        Rect {
            min: pt(x, y),
            max: pt(x + dx.max(1.0), y + dy.max(1.0)),
        }
    }
}

/// Number views (P3D-053): every view of the project renamed from `start` in its current
/// order, padded to `digits` (0: no padding).
pub fn number(doc: &Document, start: u64, digits: usize) -> Vec<Change> {
    views(doc)
        .into_iter()
        .enumerate()
        .map(|(k, o)| {
            let n = start + k as u64;
            Change::set(o.id, NAME_KEY, Value::Text(format!("{n:0digits$}")))
        })
        .collect()
}

/// Deleting view `id` with what it generated.
pub fn delete(doc: &Document, id: ObjectId) -> Vec<Change> {
    let mut out: Vec<Change> = generated(doc, id)
        .iter()
        .map(|g| Change::Remove(g.id))
        .collect();
    out.push(Change::Remove(id));
    out
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// `f` with what a view is generated with in a new project without stored models.
    pub(crate) fn with<R>(f: impl FnOnce(&Context<'_>) -> R) -> R {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let lang = Lang::new("en");
        f(&Context {
            models: &|_| None,
            outline: &|_| None,
            fmt: &DisplayFormat::from_settings(&settings, lang.clone()),
            lang: &lang,
            look: Look::default(),
            schemes: &ViewSchemes::of(&settings),
        })
    }

    pub(crate) fn updated(doc: &Document, view: ObjectId) -> Result<Vec<Change>, String> {
        with(|c| update(doc, view, c))
    }

    pub(crate) fn is_outdated(doc: &Document, o: &Object) -> bool {
        with(|c| outdated(doc, o, c))
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{is_outdated, updated, with};
    use super::*;
    use crate::command::Session;
    use crate::mechanics3d as m3;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::Quat;
    use seized_geom::view3d::v3;

    /// A project with a page and a layout space holding a 600 × 800 panel.
    fn project() -> (Session, ObjectId, ObjectId, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut store = |_m: &Model| Ok("0".repeat(64));
        let (panel, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (600.0, 800.0, 3.0),
            &mut store,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        (s, page_id, space, panel)
    }

    fn frame() -> Rect {
        Rect {
            min: pt(10.0, 10.0),
            max: pt(210.0, 210.0),
        }
    }

    fn lines(s: &Session, view: ObjectId) -> Vec<(Point, Point)> {
        generated(&s.doc, view)
            .into_iter()
            .filter_map(|o| match crate::graphics::shape_of(o)? {
                Shape::Line { a, b } => Some((*a, *b)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn colours_are_those_of_the_palette() {
        // GED-048: hidden lines and shades can be told from the paper.
        use crate::color::{BACKGROUND, INK, rgb};
        let d = Look::default();
        assert_eq!(d.line, i64::from(INK));
        let hidden = u8::try_from(d.hidden).unwrap();
        assert_ne!(hidden, BACKGROUND);
        let [r, g, b] = rgb(hidden, crate::color::Background::White);
        assert!(r == g && g == b && (100..=160).contains(&r), "{r} {g} {b}");
    }

    #[test]
    fn a_front_view_is_generated_scaled_and_updated_after_a_deletion() {
        // P3D-050 (insert, automatic scale) and P3D-052 AC.
        let (mut s, page, space, panel) = project();
        let mut set_ = Settings::new(space);
        // The panel's face (X width, Y height) is seen from the top viewpoint here.
        set_.viewpoint = Viewpoint::Top;
        let (view, c) = new(&s.doc, page, frame(), &set_);
        s.commit("view", vec![c]).unwrap();
        assert_eq!(s.doc.get(view).unwrap().text(NAME_KEY), "1");
        assert!(is_outdated(&s.doc, s.doc.get(view).unwrap()));
        let c = updated(&s.doc, view).unwrap();
        s.commit("update", c).unwrap();
        assert!(!is_outdated(&s.doc, s.doc.get(view).unwrap()));
        // 600 × 800 in a 200 × 200 frame: 1:5 (1:4 is no standard scale), 120 × 160 mm.
        let ls = lines(&s, view);
        let xs = ls.iter().flat_map(|(a, b)| [a.x, b.x]);
        let ys = ls.iter().flat_map(|(a, b)| [a.y, b.y]);
        let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |m, x| (m.0.min(x), m.1.max(x)));
        let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |m, y| (m.0.min(y), m.1.max(y)));
        assert!((x1 - x0 - 120.0).abs() < 1e-6, "{x0} {x1}");
        assert!((y1 - y0 - 160.0).abs() < 1e-6, "{y0} {y1}");
        assert!((x0 + x1 - 220.0).abs() < 1e-6, "centred");
        // A device placed: out of date; deleted again and updated: gone.
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        let mut store = |_m: &Model| Ok("0".repeat(64));
        let (rail, c) = m3::length_item(
            &surface,
            m3::LengthKind::MountingRail,
            (35.0, 7.5),
            ((0.0, 100.0), (400.0, 100.0)),
            m3::LengthHandle::Center,
            &mut store,
        )
        .unwrap();
        s.commit("rail", c).unwrap();
        assert!(is_outdated(&s.doc, s.doc.get(view).unwrap()));
        let c = updated(&s.doc, view).unwrap();
        s.commit("update", c).unwrap();
        let with_rail = lines(&s, view).len();
        s.commit(
            "del",
            crate::devices3d::delete_with_subordinates(&s.doc, rail),
        )
        .unwrap();
        assert!(is_outdated(&s.doc, s.doc.get(view).unwrap()));
        let c = updated(&s.doc, view).unwrap();
        s.commit("update", c).unwrap();
        assert!(lines(&s, view).len() < with_rail);
        // Move contents shifts every line; Center contents brings them back.
        let before = lines(&s, view);
        s.commit("move", vec![move_contents(view, (10.0, -5.0))])
            .unwrap();
        assert!(is_outdated(&s.doc, s.doc.get(view).unwrap()));
        let c = updated(&s.doc, view).unwrap();
        s.commit("update", c).unwrap();
        let moved = lines(&s, view);
        assert!((moved[0].0.x - before[0].0.x - 10.0).abs() < 1e-6);
        assert!((moved[0].0.y - before[0].0.y + 5.0).abs() < 1e-6);
        s.commit("center", vec![center(view)]).unwrap();
        let c = updated(&s.doc, view).unwrap();
        s.commit("update", c).unwrap();
        assert!((lines(&s, view)[0].0.x - before[0].0.x).abs() < 1e-6);
        // Frozen: refused.
        s.commit(
            "freeze",
            vec![Change::set(view, FROZEN_KEY, Value::Bool(true))],
        )
        .unwrap();
        assert!(updated(&s.doc, view).is_err());
    }

    #[test]
    fn auxiliary_lines_show_in_model_views() {
        // P3D-039. The panel is 600 x 800 seen from the top viewpoint.
        let (mut s, page, space, panel) = project();
        let mut set_ = Settings::new(space);
        set_.viewpoint = Viewpoint::Top;
        set_.scale_mode = ScaleMode::Manual;
        set_.scale = 5.0;
        let draw = |s: &mut Session, view| {
            let c = updated(&s.doc, view).unwrap();
            s.commit("update", c).unwrap();
            lines(s, view).len()
        };
        let (whole, c) = new(&s.doc, page, frame(), &set_);
        s.commit("view", vec![c]).unwrap();
        set_.items = vec![panel];
        let (of_panel, c) = new(&s.doc, page, frame(), &set_);
        s.commit("view", vec![c]).unwrap();
        let (all, one) = (draw(&mut s, whole), draw(&mut s, of_panel));
        let line = |a, b| Change::Insert(crate::edit3d::auxiliary_line(space, a, b));
        let c = vec![
            line(v3(100.0, 100.0, 10.0), v3(500.0, 100.0, 10.0)),
            // Beside the panel, and one seen end on.
            line(v3(700.0, 0.0, 0.0), v3(700.0, 800.0, 0.0)),
            line(v3(300.0, 300.0, 0.0), v3(300.0, 300.0, 50.0)),
        ];
        s.commit("lines", c).unwrap();
        assert!(is_outdated(&s.doc, s.doc.get(whole).unwrap()));
        assert_eq!(draw(&mut s, whole), all + 2);
        assert_eq!(draw(&mut s, of_panel), one + 1);
        let xs: Vec<f64> = lines(&s, whole)
            .iter()
            .flat_map(|(a, b)| [a.x, b.x])
            .collect();
        let (lo, hi) = xs
            .iter()
            .fold((f64::MAX, f64::MIN), |m, x| (m.0.min(*x), m.1.max(*x)));
        assert!((hi - lo - 140.0).abs() < 1e-6, "700 mm at 1:5: {lo} {hi}");
    }

    #[test]
    fn rotated_views_turn_their_texts_unless_upright_and_wire_frames_keep_hidden_edges() {
        // P3D-050 AC: a hidden-lines view at 1:5 rotated 90° rotates its texts unless the
        // option is set.
        let (mut s, page, space, _) = project();
        let mut set_ = Settings::new(space);
        set_.viewpoint = Viewpoint::Top;
        set_.scale_mode = ScaleMode::Manual;
        set_.scale = 5.0;
        set_.rotation = 1;
        set_.labeling = view_schemes::DEFAULT.into();
        set_.display.own = Some(view_schemes::block(&[p3::NAME_KEY, m3::GROUPING_KEY]));
        let (view, c) = new(&s.doc, page, frame(), &set_);
        s.commit("view", vec![c]).unwrap();
        let c = updated(&s.doc, view).unwrap();
        s.commit("update", c).unwrap();
        let texts: Vec<&Object> = generated(&s.doc, view)
            .into_iter()
            .filter(|o| o.class == class::TEXT)
            .collect();
        assert_eq!(texts.len(), 2);
        assert!(
            texts
                .iter()
                .all(|t| t.get(crate::text::ANGLE_KEY) == Some(&Value::Dec(90.0)))
        );
        // Docked: the second text stands beside the first, in the turned block (P3D-051).
        let at = |t: &Object| match crate::graphics::shape_of(t) {
            Some(Shape::Point { at }) => *at,
            _ => panic!("a text has a place"),
        };
        let (a, b) = (at(texts[0]), at(texts[1]));
        assert!(
            (a.x - b.x).abs() > 2.0 && (a.y - b.y).abs() < 1e-6,
            "{a:?} {b:?}"
        );
        // Rotated 90°: 800 × 600 on paper at 1:5.
        let ls = lines(&s, view);
        let xs: Vec<f64> = ls.iter().flat_map(|(a, b)| [a.x, b.x]).collect();
        let w = xs.iter().cloned().fold(f64::MIN, f64::max)
            - xs.iter().cloned().fold(f64::MAX, f64::min);
        assert!((w - 160.0).abs() < 1e-6, "{w}");
        // Only the layout space's texts can be kept upright.
        let mut upright = set_.clone();
        upright.upright = true;
        upright.labeling = view_schemes::FROM_SPACE.into();
        let mut c = set(&s.doc, view, &upright).unwrap();
        c.push(Change::set(
            space,
            crate::layout_space::LABELS_KEY,
            Value::Text(p3::NAME_KEY.into()),
        ));
        s.commit("upright", c).unwrap();
        let c = updated(&s.doc, view).unwrap();
        s.commit("update", c).unwrap();
        assert!(
            generated(&s.doc, view)
                .into_iter()
                .filter(|o| o.class == class::TEXT)
                .all(|t| t.get(crate::text::ANGLE_KEY) == Some(&Value::Dec(0.0)))
        );
        // Wire frame seen from a corner: the panel's back edges show as well.
        let mut wire = Settings::new(space);
        wire.viewpoint = Viewpoint::SouthWest;
        wire.style = Style::WireFrame;
        let (w2, c) = new(&s.doc, page, frame(), &wire);
        s.commit("view", vec![c]).unwrap();
        let c = updated(&s.doc, w2).unwrap();
        s.commit("update", c).unwrap();
        let mut hidden = wire.clone();
        hidden.style = Style::HiddenLines;
        let c = set(&s.doc, w2, &hidden).unwrap();
        s.commit("hidden", c).unwrap();
        let n_wire = lines(&s, w2).len();
        let c = updated(&s.doc, w2).unwrap();
        s.commit("update", c).unwrap();
        assert!(lines(&s, w2).len() < n_wire);
    }

    #[test]
    fn a_tilted_panel_shows_true_lengths_only_when_aligned() {
        // P3D-049 AC: a panel tilted 45° about X is foreshortened in the front view, and
        // shows its full 800 mm height aligned to its mounting surface.
        let (mut s, page, space, panel) = project();
        let c = std::f64::consts::FRAC_1_SQRT_2;
        s.commit(
            "tilt",
            p3::set_placement(
                panel,
                &Rigid {
                    translation: v3(0.0, 0.0, 0.0),
                    rotation: Quat::from_axes(v3(1.0, 0.0, 0.0), v3(0.0, c, c), v3(0.0, -c, c)),
                },
            ),
        )
        .unwrap();
        let height = |s: &mut Session, align: bool| {
            let mut set_ = Settings::new(space);
            set_.viewpoint = Viewpoint::Front;
            set_.items = vec![panel];
            set_.align = align;
            set_.scale_mode = ScaleMode::Manual;
            set_.scale = 10.0;
            let (view, ch) = new(&s.doc, page, frame(), &set_);
            s.commit("view", vec![ch]).unwrap();
            let ch = updated(&s.doc, view).unwrap();
            s.commit("update", ch).unwrap();
            let ys: Vec<f64> = lines(s, view)
                .iter()
                .flat_map(|(a, b)| [a.y, b.y])
                .collect();
            (ys.iter().cloned().fold(f64::MIN, f64::max)
                - ys.iter().cloned().fold(f64::MAX, f64::min))
                * 10.0
        };
        let tilted = height(&mut s, false);
        let true_ = height(&mut s, true);
        assert!(tilted < 600.0, "foreshortened: {tilted}");
        assert!((true_ - 800.0).abs() < 1.0, "true length: {true_}");
    }

    #[test]
    fn cut_outs_are_dimensioned_and_a_tilted_panel_tells_that_it_is_not() {
        // P3D-056: from the panel's corner to the middle of its cut-outs.
        use crate::drilling::{self as dr, Cutout, DrillType, Subtype};
        let (mut s, page, space, panel) = project();
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        for x in [100.0, 250.0] {
            let c = Cutout {
                kind: DrillType::Rectangle,
                subtype: Subtype::Square,
                at: (x, 300.0),
                angle: 0.0,
                dimensions: [40.0, 20.0, 0.0],
                outline: String::new(),
                always: false,
            };
            let o = dr::insert(&s.doc, &surface, &c).unwrap();
            s.commit("cut", vec![Change::Insert(o)]).unwrap();
        }
        let mut schemes = ViewSchemes::default();
        let value = vd::Dimensioning {
            from: vd::Start::Surface,
            cutouts: true,
            ..vd::Dimensioning::default()
        };
        view_schemes::predefine(&mut schemes.dimensioning, "Cut-outs", value);
        let mut set_ = Settings::new(space);
        set_.viewpoint = Viewpoint::Top;
        set_.dimensioning = "Cut-outs".into();
        let (view, c) = new(&s.doc, page, frame(), &set_);
        s.commit("view", vec![c]).unwrap();
        let update_with = |s: &mut Session| {
            let c = testing::with(|c| {
                let own = Context {
                    schemes: &schemes,
                    ..*c
                };
                update(&s.doc, view, &own).unwrap()
            });
            s.commit("update", c).unwrap();
        };
        update_with(&mut s);
        let chains = |s: &Session| -> Vec<Vec<f64>> {
            let mut all = Vec::new();
            for o in generated(&s.doc, view) {
                let Some(Shape::Dimension(d)) = crate::graphics::shape_of(o) else {
                    continue;
                };
                let Some(Value::Dec(n)) = o.get(crate::dimension::VALUE_FACTOR_KEY) else {
                    panic!("a factor");
                };
                let at = |p: &Point| if d.angle == 0.0 { p.x } else { p.y };
                let from = at(&d.points[0]);
                let far = d.points[1..].iter();
                all.push(far.map(|p| ((at(p) - from) * n).round()).collect());
            }
            all
        };
        assert_eq!(chains(&s), [vec![100.0, 250.0], vec![300.0]]);
        assert!(!undimensioned(&s.doc, s.doc.get(view).unwrap(), &schemes));

        let half = std::f64::consts::FRAC_1_SQRT_2;
        let tilted = Rigid {
            translation: v3(0.0, 0.0, 0.0),
            rotation: Quat::from_axes(v3(1.0, 0.0, 0.0), v3(0.0, half, half), v3(0.0, -half, half)),
        };
        s.commit("tilt", p3::set_placement(panel, &tilted)).unwrap();
        update_with(&mut s);
        assert!(chains(&s).is_empty());
        assert!(undimensioned(&s.doc, s.doc.get(view).unwrap(), &schemes));
        // The remedy: seen straight on.
        set_.align = true;
        set_.items = vec![panel];
        let c = set(&s.doc, view, &set_).unwrap();
        s.commit("align", c).unwrap();
        assert!(!undimensioned(&s.doc, s.doc.get(view).unwrap(), &schemes));
        update_with(&mut s);
        assert_eq!(chains(&s).len(), 2);
    }

    #[test]
    fn numbering_from_one_with_three_digits_after_a_deletion() {
        // P3D-053 AC.
        let (mut s, page, space, _) = project();
        let mut ids = Vec::new();
        for _ in 0..4 {
            let (v, c) = new(&s.doc, page, frame(), &Settings::new(space));
            s.commit("view", vec![c]).unwrap();
            ids.push(v);
        }
        s.commit("del", delete(&s.doc, ids[1])).unwrap();
        s.commit("number", number(&s.doc, 1, 3)).unwrap();
        let names: Vec<&str> = views(&s.doc).iter().map(|o| o.text(NAME_KEY)).collect();
        assert_eq!(names, ["001", "002", "003"]);
        assert_eq!(s.doc.get(ids[3]).unwrap().text(NAME_KEY), "003");
    }

    #[test]
    fn hiding_all_but_a_rail_labelling_from_the_layout_space_and_moving_a_label() {
        // P3D-057 and P3D-058 ACs.
        let (mut s, page, space, panel) = project();
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        let mut store = |_m: &Model| Ok("0".repeat(64));
        let (rail, c) = m3::length_item(
            &surface,
            m3::LengthKind::MountingRail,
            (35.0, 7.5),
            ((0.0, 100.0), (400.0, 100.0)),
            m3::LengthHandle::Center,
            &mut store,
        )
        .unwrap();
        s.commit("rail", c).unwrap();
        let mut set_ = Settings::new(space);
        set_.viewpoint = Viewpoint::Top;
        set_.labeling = view_schemes::DEFAULT.into();
        let (view, c) = new(&s.doc, page, frame(), &set_);
        s.commit("view", vec![c]).unwrap();
        let regen = |s: &mut Session| {
            let c = updated(&s.doc, view).unwrap();
            s.commit("update", c).unwrap();
        };
        regen(&mut s);
        assert_eq!(shown(&s.doc, s.doc.get(view).unwrap()).len(), 2);
        // Hide all, show the rail: only the rail is drawn and labelled.
        let mut only_rail = Settings::of(s.doc.get(view).unwrap()).unwrap();
        only_rail.selection = String::new();
        only_rail.hidden = vec![panel];
        let c = set(&s.doc, view, &only_rail).unwrap();
        s.commit("hide", c).unwrap();
        regen(&mut s);
        let shown_ids: Vec<ObjectId> = shown(&s.doc, s.doc.get(view).unwrap())
            .iter()
            .map(|o| o.id)
            .collect();
        assert_eq!(shown_ids, [rail]);
        let texts = |s: &Session| -> Vec<(String, Point)> {
            generated(&s.doc, view)
                .into_iter()
                .filter(|o| o.class == class::TEXT)
                .map(|o| {
                    let t = match o.get(crate::text::CONTENT_KEY) {
                        Some(Value::MlText(m)) => m
                            .get(&Lang::new("en"), &Lang::new("en"))
                            .unwrap_or_default()
                            .to_string(),
                        _ => String::new(),
                    };
                    let at = match crate::graphics::shape_of(o) {
                        Some(Shape::Point { at }) => *at,
                        _ => pt(0.0, 0.0),
                    };
                    (t, at)
                })
                .collect()
        };
        assert_eq!(texts(&s).len(), 1);
        // From the layout space: its own list (name and length) labels instead.
        s.commit(
            "ls labels",
            vec![Change::set(
                space,
                crate::layout_space::LABELS_KEY,
                Value::Text(format!("{}\n{}", p3::NAME_KEY, m3::LENGTH_KEY)),
            )],
        )
        .unwrap();
        let mut from_space = Settings::of(s.doc.get(view).unwrap()).unwrap();
        from_space.labeling = view_schemes::FROM_SPACE.into();
        let c = set(&s.doc, view, &from_space).unwrap();
        s.commit("from space", c).unwrap();
        regen(&mut s);
        assert_eq!(texts(&s).len(), 2, "{:?}", texts(&s));
        // Moved by (5, 3): kept across an update; reset brings it back.
        let home = texts(&s)[0].1;
        let c = move_label(&s.doc, view, rail, (5.0, 3.0)).unwrap();
        s.commit("move", c).unwrap();
        regen(&mut s);
        let moved = texts(&s)[0].1;
        assert!((moved.x - home.x - 5.0).abs() < 1e-9 && (moved.y - home.y - 3.0).abs() < 1e-9);
        let c = reset_labels(&s.doc, view, &[rail]).unwrap();
        s.commit("reset", c).unwrap();
        regen(&mut s);
        assert_eq!(texts(&s)[0].1, home);
    }

    #[test]
    fn three_rails_get_one_incremental_dimension_each_and_a_manual_one_stays() {
        // P3D-056 AC.
        let (mut s, page, space, panel) = project();
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        let mut store = |_m: &Model| Ok("0".repeat(64));
        for y in [100.0, 300.0, 500.0] {
            let (_, c) = m3::length_item(
                &surface,
                m3::LengthKind::MountingRail,
                (35.0, 7.5),
                ((50.0, y), (450.0, y)),
                m3::LengthHandle::Center,
                &mut store,
            )
            .unwrap();
            s.commit("rail", c).unwrap();
        }
        let mut set_ = Settings::new(space);
        set_.viewpoint = Viewpoint::Top;
        set_.dimensioning = view_schemes::DEFAULT.into();
        let (view, c) = new(&s.doc, page, frame(), &set_);
        s.commit("view", vec![c]).unwrap();
        let regen = |s: &mut Session| {
            let c = updated(&s.doc, view).unwrap();
            s.commit("update", c).unwrap();
        };
        regen(&mut s);
        let dims = |s: &Session| -> Vec<(seized_geom::Dim, f64)> {
            generated(&s.doc, view)
                .into_iter()
                .filter_map(|o| match crate::graphics::shape_of(o)? {
                    Shape::Dimension(d) => Some((
                        d.clone(),
                        match o.get(crate::dimension::VALUE_FACTOR_KEY) {
                            Some(Value::Dec(x)) => *x,
                            _ => 1.0,
                        },
                    )),
                    _ => None,
                })
                .collect()
        };
        let d = dims(&s);
        assert_eq!(d.len(), 3, "one per rail");
        for (dim, factor) in &d {
            assert_eq!(dim.chain, seized_geom::Chain::Incremental);
            let len = (dim.points[1].x - dim.points[0].x).abs() * factor;
            assert!((len - 400.0).abs() < 1e-6, "true length: {len}");
        }
        // A manual dimension on the page survives a rerun; the automatic ones are renewed.
        let (manual, c) = crate::dimension::new_dimension(
            page,
            seized_geom::Dim {
                kind: seized_geom::DimKind::Linear,
                chain: seized_geom::Chain::Single,
                points: vec![pt(0.0, 0.0), pt(50.0, 0.0)],
                angle: 0.0,
                offset: 5.0,
                radius: 0.0,
                value_at: None,
            },
            &crate::settings::Settings::new(crate::settings::SettingsRegistry::standard()),
        );
        s.commit("manual", vec![c]).unwrap();
        s.commit("move", vec![move_contents(view, (1.0, 0.0))])
            .unwrap();
        regen(&mut s);
        assert!(s.doc.get(manual).is_some());
        assert_eq!(dims(&s).len(), 3);
    }

    #[test]
    fn a_template_filtering_panels_matches_each_panel() {
        // P3D-054 AC (the core part): three panels, three pages.
        let (mut s, _, space, _) = project();
        let mut store = |_m: &Model| Ok("0".repeat(64));
        for x in [1000.0, 2000.0] {
            let (_, c) = m3::mounting_panel(
                &s.doc,
                &[],
                space,
                &Rigid {
                    translation: v3(x, 0.0, 0.0),
                    rotation: Quat::IDENTITY,
                },
                (600.0, 800.0, 3.0),
                &mut store,
            )
            .unwrap();
            s.commit("panel", c).unwrap();
        }
        let t = Template {
            filter: "mounting_panel".into(),
            ..Template::default()
        };
        let m = t.matches(&s.doc);
        assert_eq!(m.len(), 3);
        assert!(m.iter().all(|(sp, item)| *sp == space && item.is_some()));
        assert_eq!(Template::default().matches(&s.doc), [(space, None)]);
        assert_eq!(t.settings(space, m[0].1).items, [m[0].1.unwrap()]);
        // Templates round-trip through the schemes' TOML.
        let mut all: crate::numbering::Schemes<Template> = Default::default();
        all.insert(
            "Panels".into(),
            crate::numbering::Scheme {
                description: String::new(),
                value: t.clone(),
            },
        );
        let back: crate::numbering::Schemes<Template> =
            crate::numbering::read_schemes(&crate::numbering::write_schemes(&all));
        assert_eq!(back["Panels"].value, t);
    }

    #[test]
    fn a_selection_scheme_picks_the_items_and_a_mounting_surface_brings_what_is_on_it() {
        // P3D-057, P3D-050.
        let (mut s, page, space, panel) = project();
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        let mut store = |_m: &Model| Ok("0".repeat(64));
        let (rail, c) = m3::length_item(
            &surface,
            m3::LengthKind::MountingRail,
            (35.0, 7.5),
            ((0.0, 100.0), (400.0, 100.0)),
            m3::LengthHandle::Center,
            &mut store,
        )
        .unwrap();
        s.commit("rail", c).unwrap();
        let mut set_ = Settings::new(space);
        set_.items = vec![surface.id];
        let ids = |s: &Session, set_: &Settings| -> Vec<ObjectId> {
            let mut v: Vec<ObjectId> = selectable(&s.doc, set_).iter().map(|o| o.id).collect();
            v.sort();
            v
        };
        let mut both = vec![panel, rail];
        both.sort();
        assert_eq!(ids(&s, &set_), both);

        set_.items.clear();
        set_.selection = "Rails".into();
        set_.edge_width = 0.5;
        set_.black_edges = true;
        let (view, c) = new(&s.doc, page, frame(), &set_);
        s.commit("view", vec![c]).unwrap();
        let mut settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let mut schemes = crate::numbering::Schemes::new();
        schemes.insert(
            "Rails".to_string(),
            crate::numbering::Scheme {
                description: String::new(),
                value: view_schemes::Selection {
                    rows: vec![view_schemes::Items::of_kind(crate::devices3d::Entry::Rail)],
                },
            },
        );
        settings
            .set(
                view_schemes::SELECTION_SETTING,
                Value::Text(crate::numbering::write_schemes(&schemes)),
            )
            .unwrap();
        let schemes = ViewSchemes::of(&settings);
        let c = with(|c| {
            let c = Context {
                schemes: &schemes,
                ..*c
            };
            update(&s.doc, view, &c)
        })
        .unwrap();
        s.commit("update", c).unwrap();
        let left: Vec<ObjectId> = shown(&s.doc, s.doc.get(view).unwrap())
            .iter()
            .map(|o| o.id)
            .collect();
        assert_eq!(left, [rail]);
        let edges = generated(&s.doc, view);
        assert!(!edges.is_empty());
        assert!(edges.iter().all(|e| {
            e.get(crate::graphics::LINE_THICKNESS_KEY) == Some(&Value::Coord(0.5))
                && e.get(crate::format::COLOR_KEY) == Some(&Value::Int(0))
        }));
    }
}
