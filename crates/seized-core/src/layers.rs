//! Layers (T2.14; ADR-0008; spec PDAT-014..017, GED-027).
//!
//! Standard layers are defined here and always present; a project stores a layer object
//! only for a user layer or a standard layer it changed. Elements refer to a layer by its
//! number in the property `layer`; their format falls back to it.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::format::{Choice, LineType};
use crate::object::{Document, Object, ObjectId};
use crate::value::{Lang, MlText, Value};

/// Object class of a stored layer.
pub const CLASS: &str = "layer";
/// An element's layer number.
pub const LAYER_KEY: &str = "layer";
pub const ID_KEY: &str = "layer_id";
pub const NAME_KEY: &str = "layer_name";
pub const DESCRIPTION_KEY: &str = "layer_description";
pub const VISIBLE_KEY: &str = "layer_visible";
pub const PRINT_KEY: &str = "layer_print";
pub const LOCKED_KEY: &str = "layer_locked";
pub const BACKGROUND_KEY: &str = "layer_background";
pub const SCALABLE_KEY: &str = "layer_scalable";
pub const THREE_D_KEY: &str = "layer_3d";
pub const FONT_SIZE_KEY: &str = "font_size";
/// Keys shared with texts (catalog PRPB-037), so a text and its layer use the same ones.
pub const ALIGNMENT_KEY: &str = "alignment";
pub const TEXT_ANGLE_KEY: &str = "rotation_angle_for_text";
pub const ROW_SPACING_KEY: &str = "row_spacing";
pub const PARAGRAPH_SPACING_KEY: &str = "paragraph_spacing";
pub const TEXT_BOX_KEY: &str = "text_box";

/// Properties a layer gives on to its elements and texts, with its switches: what a new layer
/// copies, export carries and import applies (PDAT-016, PDAT-017, PDAT-020).
pub const SETTINGS: [&str; 16] = [
    crate::format::COLOR_KEY,
    crate::format::LINE_TYPE_KEY,
    crate::format::PATTERN_LENGTH_KEY,
    crate::graphics::LINE_THICKNESS_KEY,
    FONT_SIZE_KEY,
    ALIGNMENT_KEY,
    TEXT_ANGLE_KEY,
    ROW_SPACING_KEY,
    PARAGRAPH_SPACING_KEY,
    TEXT_BOX_KEY,
    VISIBLE_KEY,
    PRINT_KEY,
    LOCKED_KEY,
    BACKGROUND_KEY,
    SCALABLE_KEY,
    THREE_D_KEY,
];

/// Names of standard layers start with this, followed by the number (PDAT-014).
pub const PREFIX: &str = "SEIZED";
/// The first number of user layers.
pub const FIRST_USER_ID: i64 = 1000;
/// The top nodes of the layer tree (PDAT-015).
pub const TOP_NODES: [&str; 5] = [
    "Graphic",
    "Symbol graphic",
    "Property placement",
    "Special text",
    "3D graphic",
];
/// The layer of graphical elements without one.
pub const GRAPHICS: i64 = 100;
/// The layer of 3D placements without one.
pub const GRAPHICS_3D: i64 = 500;
/// The wallpaper layer: in the background by default (PDAT-016, GED-027).
pub const WALLPAPER: i64 = 102;
/// The layer of free texts without one (T2.15).
pub const TEXTS: i64 = 105;
/// Path function texts (GED-058, ADR-0047).
pub const PATH_FUNCTION_TEXTS: i64 = 106;
/// Macro boxes by type of usage (MAC-003, ADR-0087): subordinate or not specified, defining,
/// referencing.
pub const MACRO_BOXES: i64 = 107;
pub const MACRO_BOXES_DEFINING: i64 = 108;
pub const MACRO_BOXES_REFERENCING: i64 = 109;
/// Placeholder objects' anchors (MAC-018): shown or hidden by this layer.
pub const PLACEHOLDERS: i64 = 110;
/// Review comments made in the program, and those imported from a reviewed PDF (PRJ-069):
/// each layer shows, hides and prints its own.
pub const COMMENTS: i64 = 111;
pub const PDF_COMMENTS: i64 = 112;
/// The markers of deleted objects (PDAT-049).
pub const DELETION_MARKERS: i64 = 113;
/// Dimensions (GED-061).
pub const DIMENSIONS: i64 = 101;
/// Symbol graphics of components.
pub const SYMBOL_GRAPHIC: i64 = 200;
/// Autoconnect lines (CON-001, ADR-0037).
pub const CONNECTIONS: i64 = 201;
/// Connection definition points (CON-026, ADR-0043).
pub const DEFINITION_POINTS: i64 = 202;
/// Autoconnect lines per potential type (CON-041): like the general connections layer until
/// changed; used for lines without a format of their own.
pub const POTENTIAL_LINES: [(crate::point_logic::Potential, i64, &str); 7] = {
    use crate::point_logic::Potential::*;
    [
        (L, 210, "Symbol graphic.Connections.L"),
        (N, 211, "Symbol graphic.Connections.N"),
        (PE, 212, "Symbol graphic.Connections.PE / PEN"),
        (Plus, 213, "Symbol graphic.Connections.+"),
        (M, 214, "Symbol graphic.Connections.M"),
        (Minus, 215, "Symbol graphic.Connections.-"),
        (SH, 216, "Symbol graphic.Connections.SH"),
    ]
};

/// The layer of autoconnect lines of potential type `p` (CON-041); none for undefined.
pub fn for_potential(p: crate::point_logic::Potential) -> Option<i64> {
    let p = if p == crate::point_logic::Potential::PEN {
        crate::point_logic::Potential::PE
    } else {
        p
    };
    POTENTIAL_LINES
        .iter()
        .find(|(q, ..)| *q == p)
        .map(|(_, id, _)| *id)
}
/// Placed device tags, connection point designations and function texts.
pub const DEVICE_TAG_TEXTS: i64 = 300;
pub const POINT_DESIGNATION_TEXTS: i64 = 301;
pub const FUNCTION_TEXTS: i64 = 302;
/// Placed block properties (EDT-048): read-only results, in a colour of their own so they
/// are not taken for editable texts.
pub const BLOCK_PROPERTY_TEXTS: i64 = 303;
/// The data a connection definition point shows (CON-027).
pub const CONNECTION_TEXTS: i64 = 304;
/// Cross-references and contact images (EDT-003, EDT-007, ADR-0048, ADR-0049).
pub const CROSS_REFERENCE_TEXTS: i64 = 305;
/// The texts of PCT loops and loop functions drawn from the half-size symbols (NEWS-026).
pub const PCT_LOOP_HALF_TEXTS: i64 = 306;
pub const PCT_FUNCTION_HALF_TEXTS: i64 = 307;
/// The block property layer's colour: a blue (palette hue 244°).
const BLOCK_PROPERTY_COLOR: u8 = 22;
/// Special texts showing a page or a project property (GED-009).
pub const SPECIAL_PAGE: i64 = 400;
pub const SPECIAL_PROJECT: i64 = 401;

crate::format::choice_enum!(
    /// The frame drawn around texts of a layer (PDAT-016).
    TextBox {
        None = 0 => "None",
        Rectangle = 1 => "Rectangle",
        Ellipse = 2 => "Ellipse",
        Oval = 3 => "Oval",
    }
);

/// A standard layer: number, description (its place in the tree), and what differs from
/// the defaults.
struct Standard {
    id: i64,
    description: &'static str,
    background: bool,
    three_d: bool,
    /// Text height (mm): placed properties are smaller than free texts, to suit symbols on
    /// the 4 mm grid.
    font_size: f64,
    color: u8,
}

const fn std_layer(id: i64, description: &'static str) -> Standard {
    Standard {
        id,
        description,
        background: false,
        three_d: false,
        font_size: 3.5,
        color: crate::color::INK,
    }
}

const STANDARD: [Standard; 42] = [
    std_layer(GRAPHICS, "Graphic.General"),
    std_layer(DIMENSIONS, "Graphic.Dimensions"),
    Standard {
        background: true,
        ..std_layer(WALLPAPER, "Graphic.Wallpaper")
    },
    std_layer(103, "Graphic.Plot frame"),
    std_layer(104, "Graphic.Form"),
    std_layer(TEXTS, "Graphic.Texts"),
    std_layer(PATH_FUNCTION_TEXTS, "Graphic.Path function texts"),
    std_layer(MACRO_BOXES, "Graphic.Macro boxes"),
    std_layer(MACRO_BOXES_DEFINING, "Graphic.Macro boxes.Defining"),
    std_layer(MACRO_BOXES_REFERENCING, "Graphic.Macro boxes.Referencing"),
    std_layer(PLACEHOLDERS, "Graphic.Placeholder objects"),
    std_layer(COMMENTS, "Graphic.Comments"),
    std_layer(PDF_COMMENTS, "Graphic.Comments from PDF"),
    std_layer(DELETION_MARKERS, "Graphic.Deleted objects"),
    std_layer(SYMBOL_GRAPHIC, "Symbol graphic.General"),
    std_layer(CONNECTIONS, "Symbol graphic.Connections"),
    std_layer(
        DEFINITION_POINTS,
        "Symbol graphic.Connection definition point",
    ),
    std_layer(POTENTIAL_LINES[0].1, POTENTIAL_LINES[0].2),
    std_layer(POTENTIAL_LINES[1].1, POTENTIAL_LINES[1].2),
    std_layer(POTENTIAL_LINES[2].1, POTENTIAL_LINES[2].2),
    std_layer(POTENTIAL_LINES[3].1, POTENTIAL_LINES[3].2),
    std_layer(POTENTIAL_LINES[4].1, POTENTIAL_LINES[4].2),
    std_layer(POTENTIAL_LINES[5].1, POTENTIAL_LINES[5].2),
    std_layer(POTENTIAL_LINES[6].1, POTENTIAL_LINES[6].2),
    // FLU-031: the fluid line types after ISO 1219-1.
    Standard {
        color: crate::fluid_line::PORT_LINES[0].3,
        ..std_layer(
            crate::fluid_line::PORT_LINES[0].1,
            crate::fluid_line::PORT_LINES[0].2,
        )
    },
    Standard {
        color: crate::fluid_line::PORT_LINES[1].3,
        ..std_layer(
            crate::fluid_line::PORT_LINES[1].1,
            crate::fluid_line::PORT_LINES[1].2,
        )
    },
    Standard {
        color: crate::fluid_line::PORT_LINES[2].3,
        ..std_layer(
            crate::fluid_line::PORT_LINES[2].1,
            crate::fluid_line::PORT_LINES[2].2,
        )
    },
    Standard {
        color: crate::fluid_line::PORT_LINES[3].3,
        ..std_layer(
            crate::fluid_line::PORT_LINES[3].1,
            crate::fluid_line::PORT_LINES[3].2,
        )
    },
    Standard {
        color: crate::fluid_line::PORT_LINES[4].3,
        ..std_layer(
            crate::fluid_line::PORT_LINES[4].1,
            crate::fluid_line::PORT_LINES[4].2,
        )
    },
    Standard {
        color: crate::fluid_line::PORT_LINES[5].3,
        ..std_layer(
            crate::fluid_line::PORT_LINES[5].1,
            crate::fluid_line::PORT_LINES[5].2,
        )
    },
    Standard {
        color: crate::fluid_line::PORT_LINES[6].3,
        ..std_layer(
            crate::fluid_line::PORT_LINES[6].1,
            crate::fluid_line::PORT_LINES[6].2,
        )
    },
    Standard {
        font_size: 2.5,
        ..std_layer(DEVICE_TAG_TEXTS, "Property placement.Device tag")
    },
    Standard {
        font_size: 1.8,
        ..std_layer(
            POINT_DESIGNATION_TEXTS,
            "Property placement.Connection point designation",
        )
    },
    Standard {
        font_size: 2.5,
        ..std_layer(FUNCTION_TEXTS, "Property placement.Function text")
    },
    Standard {
        font_size: 2.5,
        color: BLOCK_PROPERTY_COLOR,
        ..std_layer(BLOCK_PROPERTY_TEXTS, "Property placement.Block property")
    },
    Standard {
        font_size: 2.5,
        ..std_layer(CONNECTION_TEXTS, "Property placement.Connection data")
    },
    Standard {
        font_size: 2.0,
        ..std_layer(CROSS_REFERENCE_TEXTS, "Property placement.Cross-reference")
    },
    Standard {
        font_size: 1.8,
        ..std_layer(
            PCT_LOOP_HALF_TEXTS,
            "Property placement.PCT loop (50 percent)",
        )
    },
    Standard {
        font_size: 1.8,
        ..std_layer(
            PCT_FUNCTION_HALF_TEXTS,
            "Property placement.PCT loop function (50 percent)",
        )
    },
    std_layer(SPECIAL_PAGE, "Special text.Page"),
    std_layer(SPECIAL_PROJECT, "Special text.Project"),
    Standard {
        three_d: true,
        ..std_layer(GRAPHICS_3D, "3D graphic.General")
    },
];

/// A layer as it applies: its defaults with the project's values.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub id: i64,
    pub name: String,
    /// Translatable (PRPC-045); its dots place the layer in the tree (PDAT-015).
    pub description: MlText,
    pub standard: bool,
    /// The project's object for it, if the project stores one.
    pub object: Option<ObjectId>,
    pub color: u8,
    pub line_type: LineType,
    pub pattern_length: f64,
    pub thickness: f64,
    pub font_size: f64,
    pub alignment: i64,
    pub text_angle: f64,
    pub row_spacing: f64,
    pub paragraph_spacing: f64,
    pub text_box: TextBox,
    /// Shown on screen.
    pub visible: bool,
    pub print: bool,
    /// Locked in DXF/DWG (editable in Seized Schematic).
    pub locked: bool,
    /// Behind everything, selectable only while editing the background (GED-027).
    pub background: bool,
    pub scalable: bool,
    pub three_d: bool,
}

impl Layer {
    fn defaults(id: i64, name: String, description: MlText, standard: bool) -> Layer {
        Layer {
            id,
            name,
            description,
            standard,
            object: None,
            color: crate::color::INK,
            line_type: LineType::Solid,
            pattern_length: crate::format::DEFAULT_PATTERN_LENGTH,
            thickness: 0.0,
            font_size: 3.5,
            alignment: 0,
            text_angle: 0.0,
            row_spacing: 1.0,
            paragraph_spacing: 0.0,
            text_box: TextBox::None,
            visible: true,
            print: true,
            locked: false,
            background: false,
            scalable: false,
            three_d: false,
        }
    }

    fn standard(s: &Standard) -> Layer {
        Layer {
            background: s.background,
            three_d: s.three_d,
            font_size: s.font_size,
            color: s.color,
            ..Layer::defaults(
                s.id,
                format!("{PREFIX}{}", s.id),
                MlText::single(Lang::new("en"), s.description),
                true,
            )
        }
    }

    /// The project's values over the defaults.
    fn apply(&mut self, o: &Object) {
        self.object = Some(o.id);
        let num = |k| crate::format::number(o, k);
        let flag = |k| o.get(k).and_then(Value::as_bool);
        let int = |k| o.get(k).and_then(Value::as_int);
        if !self.standard {
            if let Some(n) = o.get(NAME_KEY).and_then(Value::as_text) {
                self.name = n.to_string();
            }
            if let Some(d) = o.get(DESCRIPTION_KEY).and_then(Value::as_ml) {
                self.description = d.clone();
            }
        }
        if let Some(c) = int(crate::format::COLOR_KEY) {
            self.color = c.clamp(0, 255) as u8;
        }
        if let Some(t) = int(crate::format::LINE_TYPE_KEY) {
            self.line_type = LineType::from_code(t);
        }
        if let Some(v) = num(crate::format::PATTERN_LENGTH_KEY).filter(|v| *v > 0.0) {
            self.pattern_length = v;
        }
        if let Some(v) = num(crate::graphics::LINE_THICKNESS_KEY) {
            self.thickness = v.max(0.0);
        }
        if let Some(v) = num(FONT_SIZE_KEY).filter(|v| *v > 0.0) {
            self.font_size = v;
        }
        if let Some(v) = int(ALIGNMENT_KEY) {
            self.alignment = v;
        }
        if let Some(v) = num(TEXT_ANGLE_KEY) {
            self.text_angle = v;
        }
        if let Some(v) = num(ROW_SPACING_KEY) {
            self.row_spacing = v;
        }
        if let Some(v) = num(PARAGRAPH_SPACING_KEY) {
            self.paragraph_spacing = v;
        }
        if let Some(v) = int(TEXT_BOX_KEY) {
            self.text_box = TextBox::from_code(v);
        }
        for (key, field) in [
            (VISIBLE_KEY, &mut self.visible),
            (PRINT_KEY, &mut self.print),
            (LOCKED_KEY, &mut self.locked),
            (BACKGROUND_KEY, &mut self.background),
            (SCALABLE_KEY, &mut self.scalable),
            (THREE_D_KEY, &mut self.three_d),
        ] {
            if let Some(v) = flag(key) {
                *field = v;
            }
        }
    }

    /// The description in `lang`, else in the first language it has.
    pub fn description_in(&self, lang: &Lang) -> &str {
        self.description
            .get_exact(lang)
            .or_else(|| self.description.0.values().next().map(String::as_str))
            .unwrap_or("")
    }

    /// Its place in the tree: the parts of the description in `lang` separated by dots
    /// (PDAT-015).
    pub fn path(&self, lang: &Lang) -> Vec<&str> {
        self.description_in(lang)
            .split('.')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect()
    }
}

/// The layers of a project: the standard ones with the project's values, then its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Layers {
    by_id: BTreeMap<i64, Layer>,
}

impl Layers {
    pub fn of(doc: &Document) -> Layers {
        let mut by_id: BTreeMap<i64, Layer> = STANDARD
            .iter()
            .map(|s| (s.id, Layer::standard(s)))
            .collect();
        for o in doc.iter().filter(|o| o.class == CLASS) {
            let Some(id) = o.get(ID_KEY).and_then(Value::as_int) else {
                continue;
            };
            let layer = by_id.entry(id).or_insert_with(|| {
                Layer::defaults(id, format!("LAYER_{id}"), MlText::new(), false)
            });
            layer.apply(o);
        }
        Layers { by_id }
    }

    pub fn get(&self, id: i64) -> Option<&Layer> {
        self.by_id.get(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Layer> {
        self.by_id.values()
    }

    pub fn by_name(&self, name: &str) -> Option<&Layer> {
        self.by_id.values().find(|l| l.name == name)
    }

    /// The layer of element `o`: its own, or the default of its kind (also for an unknown
    /// number).
    pub fn of_element(&self, o: &Object) -> &Layer {
        o.get(LAYER_KEY)
            .and_then(Value::as_int)
            .and_then(|id| self.by_id.get(&id))
            .unwrap_or(&self.by_id[&default_layer(o)])
    }

    /// The number a new user layer gets.
    pub fn next_user_id(&self) -> i64 {
        self.by_id
            .keys()
            .copied()
            .filter(|id| *id >= FIRST_USER_ID)
            .max()
            .map_or(FIRST_USER_ID, |m| m + 1)
    }

    /// The name a new layer gets: NEW_LAYER_1, NEW_LAYER_2, ... (PDAT-017).
    pub fn next_new_name(&self) -> String {
        (1..)
            .map(|n| format!("NEW_LAYER_{n}"))
            .find(|n| self.by_name(n).is_none())
            .expect("a free name")
    }
}

/// Why a layer change is refused.
#[derive(Debug, Clone, PartialEq)]
pub enum LayerError {
    Standard,
    Duplicate(String),
    BadName,
    InUse,
    Unknown,
}

impl std::fmt::Display for LayerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LayerError::Standard => {
                write!(
                    f,
                    "standard layers keep their name, description and existence"
                )
            }
            LayerError::Duplicate(n) => write!(f, "a layer named {n} exists already"),
            LayerError::BadName => {
                write!(f, "layer names are 1 to 255 characters without {FORBIDDEN}")
            }
            LayerError::InUse => write!(f, "the layer is used in the project"),
            LayerError::Unknown => write!(f, "no such layer"),
        }
    }
}

impl std::error::Error for LayerError {}

/// Characters a layer name may not contain (PDAT-015).
pub const FORBIDDEN: &str = "\\/:*?\"<>|";

/// Checks a user layer name: 1 to 255 characters, none forbidden, no control characters.
pub fn valid_name(name: &str) -> bool {
    let n = name.chars().count();
    (1..=255).contains(&n)
        && !name
            .chars()
            .any(|c| c.is_control() || FORBIDDEN.contains(c))
}

/// Whether an object of the project uses layer `id`.
pub fn in_use(doc: &Document, id: i64) -> bool {
    doc.iter()
        .any(|o| o.class != CLASS && o.get(LAYER_KEY).and_then(Value::as_int) == Some(id))
}

/// A new user layer under `project`, its values and description copied from `from`
/// (PDAT-017): its number and the changes that insert it.
pub fn create(layers: &Layers, project: ObjectId, from: &Layer) -> (i64, Vec<Change>) {
    let id = layers.next_user_id();
    let mut o = Object::new(CLASS);
    o.parent = Some(project);
    o.props.insert_raw(ID_KEY, 0, Value::Int(id));
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(layers.next_new_name()));
    o.props
        .insert_raw(DESCRIPTION_KEY, 0, Value::MlText(from.description.clone()));
    // The source's own values, standard defaults included, so the copy looks the same.
    for (key, value) in values(from) {
        o.props.insert_raw(key, 0, value);
    }
    (id, vec![Change::Insert(o)])
}

/// Every setting of `l` as a value, for copying and export.
pub fn values(l: &Layer) -> Vec<(&'static str, Value)> {
    vec![
        (crate::format::COLOR_KEY, Value::Int(i64::from(l.color))),
        (crate::format::LINE_TYPE_KEY, Value::Int(l.line_type.code())),
        (
            crate::format::PATTERN_LENGTH_KEY,
            Value::Coord(l.pattern_length),
        ),
        (
            crate::graphics::LINE_THICKNESS_KEY,
            Value::Coord(l.thickness),
        ),
        (FONT_SIZE_KEY, Value::Coord(l.font_size)),
        (ALIGNMENT_KEY, Value::Int(l.alignment)),
        (TEXT_ANGLE_KEY, Value::Dec(l.text_angle)),
        (ROW_SPACING_KEY, Value::Dec(l.row_spacing)),
        (PARAGRAPH_SPACING_KEY, Value::Coord(l.paragraph_spacing)),
        (TEXT_BOX_KEY, Value::Int(l.text_box.code())),
        (VISIBLE_KEY, Value::Bool(l.visible)),
        (PRINT_KEY, Value::Bool(l.print)),
        (LOCKED_KEY, Value::Bool(l.locked)),
        (BACKGROUND_KEY, Value::Bool(l.background)),
        (SCALABLE_KEY, Value::Bool(l.scalable)),
        (THREE_D_KEY, Value::Bool(l.three_d)),
    ]
}

/// The changes that set `key` of layer `layer` to `value`. A standard layer without an object
/// gets one (under `project`) to hold the value. Names and descriptions of standard layers
/// cannot change; a user layer's name must stay valid and unique.
pub fn set(
    layers: &Layers,
    project: ObjectId,
    layer: i64,
    key: &str,
    value: Option<Value>,
) -> Result<Vec<Change>, LayerError> {
    let l = layers.get(layer).ok_or(LayerError::Unknown)?;
    if l.standard && (key == NAME_KEY || key == DESCRIPTION_KEY || key == ID_KEY) {
        return Err(LayerError::Standard);
    }
    if key == NAME_KEY {
        let name = value.as_ref().and_then(Value::as_text).unwrap_or("");
        if !valid_name(name) {
            return Err(LayerError::BadName);
        }
        if layers.by_name(name).is_some_and(|o| o.id != layer) {
            return Err(LayerError::Duplicate(name.to_string()));
        }
    }
    Ok(match l.object {
        Some(id) => vec![Change::SetProp {
            id,
            key: key.into(),
            slot: 0,
            value,
        }],
        None => {
            let mut o = Object::new(CLASS);
            o.parent = Some(project);
            o.props.insert_raw(ID_KEY, 0, Value::Int(layer));
            if let Some(v) = value {
                o.props.insert_raw(key, 0, v);
            }
            vec![Change::Insert(o)]
        }
    })
}

/// The change that deletes user layer `layer`: refused for standard layers and layers in use
/// (PDAT-017).
pub fn delete(layers: &Layers, doc: &Document, layer: i64) -> Result<Vec<Change>, LayerError> {
    let l = layers.get(layer).ok_or(LayerError::Unknown)?;
    if l.standard {
        return Err(LayerError::Standard);
    }
    if in_use(doc, layer) {
        return Err(LayerError::InUse);
    }
    Ok(l.object.map(Change::Remove).into_iter().collect())
}

/// The layer an object is on: its own, or general graphics for page elements without one.
pub fn layer_of(o: &Object) -> Option<i64> {
    o.get(LAYER_KEY)
        .and_then(Value::as_int)
        .or_else(|| crate::graphics::is_element(o).then(|| default_layer(o)))
}

/// The layer of a page element without one: texts on the text layer (path function texts on
/// theirs), the rest on general graphics.
fn default_layer(o: &Object) -> i64 {
    use crate::text::Special;
    match Special::of(o) {
        Some(Special::Page(_)) => SPECIAL_PAGE,
        Some(Special::Project(_)) => SPECIAL_PROJECT,
        // GED-087: a functional placement's texts are the function's property texts.
        Some(Special::Function(k, _)) if k == crate::text::DEVICE_TAG => DEVICE_TAG_TEXTS,
        Some(Special::Function(k, _)) if k == crate::function::FUNCTION_TEXT_KEY => FUNCTION_TEXTS,
        Some(Special::Function(..)) => TEXTS,
        None if crate::path_text::is(o) => PATH_FUNCTION_TEXTS,
        None if o.class == crate::props::class::TEXT => TEXTS,
        None if o.class == crate::props::class::DIMENSION => DIMENSIONS,
        None if crate::placement3d::is_item(o) => GRAPHICS_3D,
        None if o.class == crate::function::CLASS => SYMBOL_GRAPHIC,
        None if o.class == crate::connection_symbol::CLASS => CONNECTIONS,
        None if o.class == crate::definition_point::CLASS => DEFINITION_POINTS,
        None if o.class == crate::interruption::CLASS => CONNECTIONS,
        None if o.class == crate::bundle::CLASS => CONNECTIONS,
        None if o.class == crate::potential::CLASS => DEFINITION_POINTS,
        None if crate::macro_box::is(o) => crate::macro_box::usage(o).layer(),
        None if crate::placeholder::is(o) => PLACEHOLDERS,
        None if o.class == crate::revision::DELETION_CLASS => DELETION_MARKERS,
        None if crate::comment::is(o) => {
            if matches!(o.get(crate::comment::FROM_PDF_KEY), Some(Value::Bool(true))) {
                PDF_COMMENTS
            } else {
                COMMENTS
            }
        }
        None => GRAPHICS,
    }
}

/// The objects of `doc` on layer `layer` (PDAT-019).
pub fn users(doc: &Document, layer: i64) -> Vec<&Object> {
    doc.iter()
        .filter(|o| o.class != CLASS && layer_of(o) == Some(layer))
        .collect()
}

/// The changes that move those of `objects` on layer `from` to layer `to` (PDAT-018).
pub fn reassign<'a>(
    objects: impl IntoIterator<Item = &'a Object>,
    from: i64,
    to: i64,
) -> Vec<Change> {
    if from == to {
        return Vec::new();
    }
    objects
        .into_iter()
        .filter(|o| o.class != CLASS && layer_of(o) == Some(from))
        .map(|o| Change::set(o.id, LAYER_KEY, Value::Int(to)))
        .collect()
}

/// One layer in an exported configuration (PDAT-020) or in project-data synchronization
/// (PRJ-013).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Entry {
    id: i64,
    name: String,
    #[serde(default)]
    description: MlText,
    settings: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Configuration {
    #[serde(rename = "layer")]
    layers: Vec<Entry>,
}

/// The layer configuration as a file: every layer with its number, name, description and
/// settings (PDAT-020; the numbers show what an id means, PDAT-014).
pub fn export(layers: &Layers) -> String {
    let config = Configuration {
        layers: layers.iter().map(|l| entry(l, l.id)).collect(),
    };
    toml::to_string_pretty(&config).expect("layers serialize")
}

fn entry(l: &Layer, id: i64) -> Entry {
    Entry {
        id,
        name: l.name.clone(),
        description: l.description.clone(),
        settings: values(l)
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    }
}

/// Every layer as project data for synchronization (PRJ-013): its name and its content as
/// canonical JSON. A user layer's number means nothing in another project, so the content
/// gives every user layer the first user number: same-named layers with the same settings
/// compare equal.
pub fn sync_items(layers: &Layers) -> Vec<(String, String)> {
    layers
        .iter()
        .map(|l| {
            let id = if l.standard { l.id } else { FIRST_USER_ID };
            let json = serde_json::to_string(&entry(l, id)).expect("layers serialize");
            (l.name.clone(), json)
        })
        .collect()
}

/// The changes that take over layers given as [`sync_items`] content from another project.
pub fn take_over(
    layers: &Layers,
    project: ObjectId,
    contents: &[&str],
) -> Result<Vec<Change>, String> {
    let entries = contents
        .iter()
        .map(|c| serde_json::from_str::<Entry>(c).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(apply(layers, project, entries))
}

/// The changes an imported configuration makes (PDAT-020): standard layers and user layers
/// of the same name take its settings; user layers the project lacks are created with a
/// free number. Unknown settings are ignored.
pub fn import(layers: &Layers, project: ObjectId, text: &str) -> Result<Vec<Change>, String> {
    let config: Configuration = toml::from_str(text).map_err(|e| e.to_string())?;
    Ok(apply(layers, project, config.layers))
}

/// Standard layers by number and user layers by name take the entries' settings; missing
/// user layers are created with free numbers.
fn apply(layers: &Layers, project: ObjectId, entries: Vec<Entry>) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut next = layers.next_user_id();
    for e in entries {
        let settings: Vec<(&'static str, Value)> = SETTINGS
            .iter()
            .filter_map(|k| e.settings.get(*k).map(|v| (*k, v.clone())))
            .collect();
        let target = if e.id < FIRST_USER_ID {
            layers.get(e.id).filter(|l| l.standard)
        } else {
            layers.by_name(&e.name).filter(|l| !l.standard)
        };
        match target {
            Some(Layer {
                object: Some(obj), ..
            }) => {
                changes.extend(settings.into_iter().map(|(k, v)| Change::set(*obj, k, v)));
                if e.id >= FIRST_USER_ID {
                    changes.push(Change::set(
                        *obj,
                        DESCRIPTION_KEY,
                        Value::MlText(e.description),
                    ));
                }
            }
            Some(l) => {
                // A standard layer the project has not changed yet: one object for all.
                let mut o = Object::new(CLASS);
                o.parent = Some(project);
                o.props.insert_raw(ID_KEY, 0, Value::Int(l.id));
                for (k, v) in settings {
                    o.props.insert_raw(k, 0, v);
                }
                changes.push(Change::Insert(o));
            }
            None if e.id >= FIRST_USER_ID && valid_name(&e.name) => {
                let mut o = Object::new(CLASS);
                o.parent = Some(project);
                o.props.insert_raw(ID_KEY, 0, Value::Int(next));
                o.props.insert_raw(NAME_KEY, 0, Value::Text(e.name.clone()));
                o.props
                    .insert_raw(DESCRIPTION_KEY, 0, Value::MlText(e.description));
                for (k, v) in settings {
                    o.props.insert_raw(k, 0, v);
                }
                next += 1;
                changes.push(Change::Insert(o));
            }
            // A standard layer this version does not know, or an invalid name.
            None => {}
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn session() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let id = root.id;
        s.commit_system("project", vec![Change::Insert(root)])
            .unwrap();
        (s, id)
    }

    #[test]
    fn new_layers_are_numbered_and_named_in_turn() {
        // PDAT-017 acceptance: two new layers are NEW_LAYER_1 and NEW_LAYER_2.
        let (mut s, project) = session();
        let general = Layers::of(&s.doc).get(GRAPHICS).unwrap().clone();
        assert_eq!(general.name, "SEIZED100");
        for (n, expected) in [(1000, "NEW_LAYER_1"), (1001, "NEW_LAYER_2")] {
            let layers = Layers::of(&s.doc);
            let (id, changes) = create(&layers, project, &general);
            s.commit("new layer", changes).unwrap();
            assert_eq!(id, n);
            assert_eq!(Layers::of(&s.doc).get(id).unwrap().name, expected);
        }
    }

    #[test]
    fn every_layer_value_can_be_changed_on_a_stored_layer() {
        // Changes to existing objects are checked against the registry: each setting must
        // be defined for the layer class.
        let (mut s, project) = session();
        let layers = Layers::of(&s.doc);
        let (id, c) = create(&layers, project, layers.get(GRAPHICS).unwrap());
        s.commit("new", c).unwrap();
        let stored = Layers::of(&s.doc).get(id).unwrap().clone();
        for (key, value) in values(&stored) {
            let c = set(&Layers::of(&s.doc), project, id, key, Some(value)).unwrap();
            s.commit("set", c).unwrap_or_else(|e| panic!("{key}: {e}"));
        }
        let c = set(
            &Layers::of(&s.doc),
            project,
            id,
            NAME_KEY,
            Some(Value::Text("Mine".into())),
        )
        .unwrap();
        s.commit("rename", c).unwrap();
        assert_eq!(Layers::of(&s.doc).get(id).unwrap().name, "Mine");
    }

    #[test]
    fn export_change_import_restores_the_settings() {
        // PDAT-020 acceptance: export, change a layer colour, import: the colour is back.
        let (mut s, project) = session();
        let layers = Layers::of(&s.doc);
        let (id, c) = create(&layers, project, layers.get(GRAPHICS).unwrap());
        s.commit("new", c).unwrap();
        let saved = export(&Layers::of(&s.doc));
        for layer in [id, GRAPHICS] {
            let c = set(
                &Layers::of(&s.doc),
                project,
                layer,
                crate::format::COLOR_KEY,
                Some(Value::Int(7)),
            )
            .unwrap();
            s.commit("colour", c).unwrap();
        }
        let c = import(&Layers::of(&s.doc), project, &saved).unwrap();
        s.commit("import", c).unwrap();
        let after = Layers::of(&s.doc);
        assert_eq!(after.get(id).unwrap().color, crate::color::INK);
        assert_eq!(
            after.get(GRAPHICS).unwrap().color,
            crate::color::INK,
            "standard too"
        );
        // Into another project: the user layer is created there.
        let (mut t, other) = session();
        let c = import(&Layers::of(&t.doc), other, &saved).unwrap();
        t.commit("import", c).unwrap();
        assert!(Layers::of(&t.doc).by_name("NEW_LAYER_1").is_some());
    }

    #[test]
    fn reassigning_moves_only_the_objects_on_the_source_layer() {
        // PDAT-018: objects on X move to Y; others stay. Elements without a layer are on
        // general graphics. PDAT-019: the objects of a layer are found.
        let (mut s, project) = session();
        let layers = Layers::of(&s.doc);
        let (x, c) = create(&layers, project, layers.get(GRAPHICS).unwrap());
        s.commit("x", c).unwrap();
        let mut on_x = Object::new(class::GRAPHICAL_ELEMENT);
        on_x.props.insert_raw(LAYER_KEY, 0, Value::Int(x));
        let plain = Object::new(class::GRAPHICAL_ELEMENT);
        let (a, b) = (on_x.id, plain.id);
        s.commit(
            "elements",
            vec![Change::Insert(on_x), Change::Insert(plain)],
        )
        .unwrap();
        assert_eq!(
            users(&s.doc, x).iter().map(|o| o.id).collect::<Vec<_>>(),
            [a]
        );
        assert_eq!(
            users(&s.doc, GRAPHICS)
                .iter()
                .map(|o| o.id)
                .collect::<Vec<_>>(),
            [b]
        );
        let c = reassign(s.doc.iter(), x, WALLPAPER);
        assert_eq!(c.len(), 1);
        s.commit("reassign", c).unwrap();
        assert!(users(&s.doc, x).is_empty());
        assert_eq!(users(&s.doc, WALLPAPER).len(), 1);
    }

    #[test]
    fn descriptions_place_layers_in_the_tree() {
        // PDAT-015 acceptance: description A.B gives nodes A > B.
        let (mut s, project) = session();
        let layers = Layers::of(&s.doc);
        let (id, changes) = create(&layers, project, layers.get(GRAPHICS).unwrap());
        s.commit("new", changes).unwrap();
        let layers = Layers::of(&s.doc);
        let set_desc = set(
            &layers,
            project,
            id,
            DESCRIPTION_KEY,
            Some(Value::MlText(MlText::single(Lang::new("en"), "A.B"))),
        )
        .unwrap();
        s.commit("describe", set_desc).unwrap();
        let en = Lang::new("en");
        assert_eq!(Layers::of(&s.doc).get(id).unwrap().path(&en), ["A", "B"]);
        assert_eq!(
            Layers::of(&s.doc).get(GRAPHICS).unwrap().path(&en),
            ["Graphic", "General"]
        );
    }

    #[test]
    fn standard_layers_take_values_but_keep_their_names_and_existence() {
        let (mut s, project) = session();
        let layers = Layers::of(&s.doc);
        assert_eq!(
            set(
                &layers,
                project,
                GRAPHICS,
                NAME_KEY,
                Some(Value::Text("X".into()))
            ),
            Err(LayerError::Standard)
        );
        assert_eq!(delete(&layers, &s.doc, GRAPHICS), Err(LayerError::Standard));
        let c = set(
            &layers,
            project,
            GRAPHICS,
            crate::format::COLOR_KEY,
            Some(Value::Int(5)),
        )
        .unwrap();
        s.commit("colour", c).unwrap();
        let l = Layers::of(&s.doc);
        assert_eq!(l.get(GRAPHICS).unwrap().color, 5);
        assert!(l.get(GRAPHICS).unwrap().object.is_some(), "stored now");
        assert!(
            l.get(WALLPAPER).unwrap().background,
            "wallpaper is background"
        );
    }

    #[test]
    fn layers_in_use_or_with_taken_names_are_refused() {
        let (mut s, project) = session();
        let layers = Layers::of(&s.doc);
        let general = layers.get(GRAPHICS).unwrap().clone();
        let (a, c) = create(&layers, project, &general);
        s.commit("a", c).unwrap();
        let layers = Layers::of(&s.doc);
        let (b, c) = create(&layers, project, &general);
        s.commit("b", c).unwrap();
        let layers = Layers::of(&s.doc);
        assert_eq!(
            set(
                &layers,
                project,
                b,
                NAME_KEY,
                Some(Value::Text("NEW_LAYER_1".into()))
            ),
            Err(LayerError::Duplicate("NEW_LAYER_1".into()))
        );
        assert_eq!(
            set(
                &layers,
                project,
                b,
                NAME_KEY,
                Some(Value::Text("a/b".into()))
            ),
            Err(LayerError::BadName)
        );
        let mut e = Object::new(class::GRAPHICAL_ELEMENT);
        e.props.insert_raw(LAYER_KEY, 0, Value::Int(a));
        s.commit("element", vec![Change::Insert(e)]).unwrap();
        assert_eq!(
            delete(&Layers::of(&s.doc), &s.doc, a),
            Err(LayerError::InUse)
        );
        let d = delete(&Layers::of(&s.doc), &s.doc, b).unwrap();
        s.commit("delete", d).unwrap();
        assert!(Layers::of(&s.doc).get(b).is_none());
    }
}
