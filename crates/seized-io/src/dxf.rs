//! DXF exchange (T2.26, T3.24; spec PAGE-027..040, PDAT-022; ADR-0017, ADR-0035): pages written
//! as CAD entities with their layers, colours, line types and fonts mapped by a scheme, placed
//! symbols optionally as CAD blocks carrying their properties as attributes.

use std::collections::{BTreeMap, HashMap};

use dxf::entities::{self as de, Entity, EntityType};
use dxf::enums::{AcadVersion, HorizontalTextJustification, Units, VerticalTextJustification};
use dxf::tables::{Layer as DLayer, LineType as DLineType, Style};
use dxf::{Color, Drawing, Point as DPoint, Vector};
use seized_core::format::{Choice, Format, LineType};
use seized_core::object::ObjectId;
use seized_geom::{Point, Shape, pt};

use crate::scene::{FrameView, Item, PageContent};

/// DXF versions offered (PAGE-033).
pub const VERSIONS: [(&str, AcadVersion); 7] = [
    ("R12", AcadVersion::R12),
    ("R2000", AcadVersion::R2000),
    ("R2004", AcadVersion::R2004),
    ("R2007", AcadVersion::R2007),
    ("R2010", AcadVersion::R2010),
    ("R2013", AcadVersion::R2013),
    ("R2018", AcadVersion::R2018),
];

/// The layer a plot frame is written on, unless mapped.
pub const FRAME_LAYER: &str = "Plot frame";

/// What a scheme maps (PAGE-035..038); what it leaves out converts by default.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Maps {
    /// Internal layer name to CAD layer name.
    pub layers: BTreeMap<String, String>,
    /// Internal colour index to CAD colour (ACI).
    pub colors: BTreeMap<u8, u8>,
    /// Internal font ("" the built-in font) to CAD font and a height scale in percent.
    pub fonts: BTreeMap<String, (String, f64)>,
    /// Internal line type key to CAD line type name.
    pub line_types: BTreeMap<String, String>,
    /// An element's property (element class, property key) to its attribute designation
    /// and command prompt (PAGE-040).
    pub attributes: BTreeMap<(String, String), (String, String)>,
}

impl Maps {
    pub fn layer(&self, name: &str) -> String {
        self.layers
            .get(name)
            .filter(|n| !n.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| cad_name(name))
    }

    pub fn color(&self, index: u8) -> u8 {
        self.colors.get(&index).copied().unwrap_or_else(|| {
            let [r, g, b] = seized_core::color::rgb(index, seized_core::color::Background::White);
            nearest_aci([r, g, b])
        })
    }

    pub fn line_type(&self, t: LineType) -> String {
        self.line_types
            .get(line_type_key(t))
            .cloned()
            .unwrap_or_else(|| default_line_type(t).to_string())
    }

    /// The internal layer a CAD layer maps back to, when the scheme maps one onto it
    /// (PAGE-035, import).
    pub fn internal_layer(&self, cad: &str) -> Option<&str> {
        self.layers
            .iter()
            .find(|(_, c)| c.trim().eq_ignore_ascii_case(cad))
            .map(|(k, _)| k.as_str())
    }

    /// The internal colour of ACI `aci` (PAGE-036, import): the scheme's, else the nearest
    /// palette colour; white (7) is the drawing ink, as CAD shows it black on white.
    pub fn internal_color(&self, aci: u8) -> u8 {
        if let Some((k, _)) = self.colors.iter().find(|(_, c)| **c == aci) {
            return *k;
        }
        if aci == 7 {
            return seized_core::color::INK;
        }
        seized_core::color::nearest_index(aci_rgb(aci))
    }

    /// The line type CAD line type `name` maps back to (PAGE-038, import): the scheme's,
    /// else the one written by default under that name; `None` for BYLAYER and unknown names.
    pub fn internal_line_type(&self, name: &str) -> Option<LineType> {
        let named = |key: &str| {
            LineType::ALL
                .iter()
                .copied()
                .find(|t| line_type_key(*t) == key)
        };
        self.line_types
            .iter()
            .find(|(_, c)| c.eq_ignore_ascii_case(name))
            .and_then(|(k, _)| named(k))
            .or_else(|| {
                LineType::ALL
                    .iter()
                    .copied()
                    .find(|t| default_line_type(*t).eq_ignore_ascii_case(name))
            })
    }

    /// The attribute tag and command prompt of `element`'s property `key` in `slot`
    /// (PAGE-040): the scheme's designation, else the key; in capitals, as CAD keeps tags,
    /// and with the slot appended for slotted properties. The prompt is the scheme's, else
    /// `name`.
    pub fn attribute(&self, element: &str, key: &str, slot: u16, name: &str) -> (String, String) {
        let mapped = self.attributes.get(&(element.to_string(), key.to_string()));
        let tag = mapped
            .map(|(t, _)| t.trim())
            .filter(|t| !t.is_empty())
            .unwrap_or(key);
        let tag = attribute_tag(tag);
        let tag = if slot > 0 {
            format!("{tag}_{slot}")
        } else {
            tag
        };
        let prompt = mapped
            .map(|(_, p)| p.trim())
            .filter(|p| !p.is_empty())
            .unwrap_or(name);
        (tag, prompt.to_string())
    }

    /// The CAD font and height factor of `font` ("" the built-in font).
    pub fn font(&self, font: &str) -> (String, f64) {
        self.fonts
            .get(font)
            .map(|(f, s)| (f.clone(), s / 100.0))
            .unwrap_or_else(|| {
                (
                    if font.is_empty() {
                        "Standard".into()
                    } else {
                        font.trim_start_matches('@').to_string()
                    },
                    1.0,
                )
            })
    }
}

/// A name CAD accepts: no characters its tables refuse.
fn cad_name(name: &str) -> String {
    let n: String = name
        .chars()
        .map(|c| {
            if matches!(
                c,
                '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | '=' | '`'
            ) {
                '_'
            } else {
                c
            }
        })
        .collect();
    if n.trim().is_empty() { "0".into() } else { n }
}

/// An attribute tag CAD accepts: capitals, no spaces and none of the characters its
/// tables refuse.
pub fn attribute_tag(name: &str) -> String {
    cad_name(name.trim())
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .collect::<String>()
        .to_uppercase()
}

/// The scheme key of a line type.
pub fn line_type_key(t: LineType) -> &'static str {
    match t {
        LineType::Solid => "solid",
        LineType::Dashed => "dashed",
        LineType::Dotted => "dotted",
        LineType::DashDot => "dash_dot",
        LineType::DashDotDot => "dash_dot_dot",
        LineType::LongDash => "long_dash",
    }
}

/// The CAD name a line type gets unless mapped.
pub fn default_line_type(t: LineType) -> &'static str {
    match t {
        LineType::Solid => "CONTINUOUS",
        LineType::Dashed => "DASHED",
        LineType::Dotted => "DOT",
        LineType::DashDot => "DASHDOT",
        LineType::DashDotDot => "DIVIDE",
        LineType::LongDash => "DASHED2",
    }
}

/// The colour of AutoCAD colour index `i` (ACI): the standard palette.
pub fn aci_rgb(i: u8) -> [u8; 3] {
    match i {
        1 => [255, 0, 0],
        2 => [255, 255, 0],
        3 => [0, 255, 0],
        4 => [0, 255, 255],
        5 => [0, 0, 255],
        6 => [255, 0, 255],
        7 => [255, 255, 255],
        8 => [128, 128, 128],
        9 => [192, 192, 192],
        250..=255 => {
            let v = [51u8, 91, 132, 173, 214, 255][usize::from(i - 250)];
            [v, v, v]
        }
        10..=249 => {
            // 24 hues of 15 degrees, each in five brightnesses, full or half saturated.
            let hue = f64::from((i - 10) / 10) * 15.0;
            let shade = (i - 10) % 10;
            let value = [1.0, 1.0, 0.8, 0.8, 0.6, 0.6, 0.5, 0.5, 0.3, 0.3][usize::from(shade)];
            let saturation = if shade.is_multiple_of(2) { 1.0 } else { 0.5 };
            let c = value * saturation;
            let h = hue / 60.0;
            let x = c * (1.0 - (h % 2.0 - 1.0).abs());
            let (r, g, b) = match h as u32 {
                0 => (c, x, 0.0),
                1 => (x, c, 0.0),
                2 => (0.0, c, x),
                3 => (0.0, x, c),
                4 => (x, 0.0, c),
                _ => (c, 0.0, x),
            };
            let m = value - c;
            [r, g, b].map(|v| ((v + m) * 255.0).round() as u8)
        }
        _ => [0, 0, 0],
    }
}

/// The ACI colour nearest `rgb`; black on white paper is 7 (black or white by background).
pub fn nearest_aci(rgb: [u8; 3]) -> u8 {
    if rgb == [0, 0, 0] {
        return 7;
    }
    (1..=255u8)
        .filter(|i| *i != 7)
        .min_by_key(|i| {
            let c = aci_rgb(*i);
            (0..3)
                .map(|k| (i32::from(c[k]) - i32::from(rgb[k])).pow(2))
                .sum::<i32>()
        })
        .unwrap_or(7)
}

/// An ellipse or a part of one as DXF has it: the major axis as a vector, the minor one as a
/// ratio, and the parameters (radians) counter-clockwise from start to end.
fn ellipse(e: &seized_geom::EllipseSpan) -> de::Ellipse {
    // With the major axis across ours, the parameter is a quarter turn behind.
    let (major, minor, turn, shift) = if e.rx >= e.ry {
        (e.rx, e.ry, e.angle, 0.0)
    } else {
        (e.ry, e.rx, e.angle + 90.0, -90.0)
    };
    let (from, to) = if e.sweep >= 0.0 {
        (e.start, e.start + e.sweep)
    } else {
        (e.start + e.sweep, e.start)
    };
    let axis = Point::ORIGIN.polar(major, turn);
    let full = (to - from).abs() >= 360.0 - 1e-9;
    de::Ellipse {
        center: dp(e.center),
        major_axis: Vector::new(axis.x, axis.y, 0.0),
        minor_axis_ratio: if major > 0.0 { minor / major } else { 1.0 },
        start_parameter: if full {
            0.0
        } else {
            (from + shift).to_radians()
        },
        end_parameter: if full {
            std::f64::consts::TAU
        } else {
            (to + shift).to_radians()
        },
        ..Default::default()
    }
}

/// An arc's start and end angles counter-clockwise, as DXF has them.
fn arc_angles(s: &seized_geom::ArcSpan) -> (f64, f64) {
    if s.sweep >= 0.0 {
        (s.start, s.start + s.sweep)
    } else {
        (s.start + s.sweep, s.start)
    }
}

/// The DXF line weight (hundredths of a mm) nearest `mm`.
fn line_weight(mm: f64) -> i16 {
    const WEIGHTS: [i16; 24] = [
        0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158,
        200, 211,
    ];
    let want = (mm * 100.0).round() as i32;
    WEIGHTS
        .into_iter()
        .min_by_key(|w| (i32::from(*w) - want).abs())
        .unwrap_or(0)
}

/// A layer of the project, for the layer table.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerInfo {
    pub id: i64,
    pub name: String,
    pub color: u8,
    pub visible: bool,
    pub print: bool,
}

/// One page to write.
pub struct ExportPage<'a> {
    pub content: &'a PageContent,
    /// The plot frame; none for a drawing without one (a library 2D window's background is
    /// not part of its drawing, HLIB-059).
    pub frame: Option<&'a FrameView>,
    pub layers: &'a [LayerInfo],
    /// The font family of each text in an installed font.
    pub fonts: HashMap<ObjectId, String>,
    /// The named block (its id and name) each element in one belongs to (GED-056).
    pub blocks: HashMap<ObjectId, (ObjectId, String)>,
    /// The placed symbols written as CAD blocks, by component (PAGE-039); empty: symbols
    /// are written as plain graphics.
    pub symbols: HashMap<ObjectId, SymbolBlock>,
    /// Whether the attributes of properties not placed on the page are written, invisible
    /// (PAGE-039).
    pub invisible_attributes: bool,
    /// The plot frame written as a block named after it (PAGE-039: block for plot frames).
    pub frame_block: bool,
}

/// The element class whose properties a symbol's attributes carry (PAGE-040).
pub const SYMBOL_ELEMENT: &str = seized_core::function::CLASS;

/// A placed symbol written as a CAD block (PAGE-039).
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolBlock {
    /// The block definition's name, before it is made unique in the file.
    pub name: String,
    /// The block's base point and the insert's location: the symbol's insertion point.
    pub base: Point,
    /// The component's properties with a value (PAGE-039: all are exported).
    pub attributes: Vec<Attribute>,
}

/// A property written as a block attribute (PAGE-040).
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub property: String,
    pub slot: u16,
    pub tag: String,
    pub prompt: String,
    pub value: String,
}

/// The CAD block of placed component `f` (PAGE-039): every property with a value as an
/// attribute named by `maps` (PAGE-040), `label` giving a property's prompt by default.
/// `None` when `f` shows no symbol.
pub fn symbol_block(
    ctx: &seized_core::derived::Context<'_>,
    f: &seized_core::object::Object,
    maps: &Maps,
    label: &dyn Fn(&seized_core::props::PropertyDef) -> String,
) -> Option<SymbolBlock> {
    use seized_core::component;
    use seized_core::props::Slots;
    let (symbol, variant) = component::placed_variant(ctx.doc, f)?;
    let r = component::SymbolRef::of(f)?;
    let base = component::insertion_point(f)?;
    // Slotted values: the stored slots and those the arrangement places (a symbol point
    // shows its function point's, FUN-009).
    let mapping =
        component::point_mapping(seized_core::function::Function(f), variant.points.len());
    let placed: Vec<(String, u16)> = component::arrangements(ctx.doc, f)
        .map(|a| a.shown.properties)
        .unwrap_or_default()
        .iter()
        .filter_map(|p| {
            component::stored_slot(&mapping, &p.property, p.slot).map(|s| (p.property.clone(), s))
        })
        .collect();
    let mut attributes = Vec::new();
    for def in ctx.registry.class(seized_core::function::CLASS) {
        if def.value_type == seized_core::value::ValueType::Shape {
            continue;
        }
        let slots: Vec<u16> = match def.slots {
            Slots::Single => vec![0],
            Slots::Fixed(_) | Slots::Open => {
                let mut s: Vec<u16> = f
                    .props
                    .iter()
                    .filter(|(k, _, _)| *k == def.key)
                    .map(|(_, s, _)| s)
                    .chain(
                        placed
                            .iter()
                            .filter(|(k, _)| *k == def.key)
                            .map(|(_, s)| *s),
                    )
                    .filter(|s| def.slots.accepts(*s))
                    .collect();
                s.sort_unstable();
                s.dedup();
                s
            }
        };
        for slot in slots {
            let Some(v) = seized_core::derived::value(ctx, f, &def.key, slot) else {
                continue;
            };
            let value = v.display(&ctx.display).replace('\n', " ");
            if value.trim().is_empty() {
                continue;
            }
            let (tag, prompt) = maps.attribute(SYMBOL_ELEMENT, &def.key, slot, &label(def));
            attributes.push(Attribute {
                property: def.key.clone(),
                slot,
                tag,
                prompt,
                value,
            });
        }
    }
    let name = if symbol.name.trim().is_empty() {
        r.number.to_string()
    } else {
        symbol.name.clone()
    };
    Some(SymbolBlock {
        name: format!("{}_{name}_{}", r.library, r.variant.label()),
        base,
        attributes,
    })
}

/// How an image is referenced: the path written into the file, and its size in pixels.
pub type ImageRef = (String, u32, u32);

/// Writes `page` as DXF of `version`; `image` gives the reference of an image file.
pub fn export(
    page: &ExportPage<'_>,
    version: AcadVersion,
    maps: &Maps,
    image: &mut dyn FnMut(&str) -> Option<ImageRef>,
) -> Result<Vec<u8>, String> {
    let mut w = Writer {
        d: Drawing::new(),
        maps,
        layer_names: page
            .layers
            .iter()
            .map(|l| (l.id, maps.layer(&l.name)))
            .collect(),
        line_types: Vec::new(),
        sink: None,
    };
    w.d.header.version = version;
    w.d.header.default_drawing_units = Units::Millimeters;
    for l in page.layers {
        w.layer(
            &maps.layer(&l.name),
            maps.color(l.color),
            l.visible,
            l.print,
        );
    }
    let frame_layer = maps.layer(FRAME_LAYER);
    w.layer(&frame_layer, 7, true, true);
    // PAGE-039: the plot frame as a block of its name, inserted at the origin.
    let frame_entities = match page.frame {
        Some(f) if page.frame_block => {
            w.sink = Some(Vec::new());
            w.frame(f, &frame_layer);
            w.sink.take().map(|e| (f, e))
        }
        Some(f) => {
            w.frame(f, &frame_layer);
            None
        }
        None => None,
    };
    // GED-056: a named block's elements go into a block definition of that name (base point
    // at the origin, so they keep their places) inserted once; images stay outside, as an
    // image entity needs its definition object at the top level. PAGE-039: a placed symbol
    // goes into a block of its own, based at its insertion point, its placed properties
    // becoming attributes; a symbol in a named block is inserted into that block.
    let mut named: Vec<(ObjectId, String, Vec<Entity>)> = Vec::new();
    let mut symbols: Vec<SymbolOut<'_>> = Vec::new();
    for it in page.content.drawn().filter(|it| it.format.print) {
        let font = page.fonts.get(&it.id).map_or("", String::as_str);
        if let Some(block) = page.symbols.get(&it.id).filter(|_| it.image.is_none()) {
            let k = match symbols.iter().position(|s| s.id == it.id) {
                Some(k) => k,
                None => {
                    symbols.push(SymbolOut {
                        id: it.id,
                        block,
                        entities: Vec::new(),
                        placed: Vec::new(),
                    });
                    symbols.len() - 1
                }
            };
            let s = &mut symbols[k];
            let attribute = it
                .placed
                .as_ref()
                .filter(|_| it.text.is_some())
                .and_then(|p| {
                    block
                        .attributes
                        .iter()
                        .position(|a| a.property == p.property && a.slot == p.slot)
                });
            match attribute {
                Some(a) => s.placed.push((a, it)),
                None => {
                    w.sink = Some(Vec::new());
                    w.item(it, font, image);
                    s.entities.extend(w.sink.take().unwrap_or_default());
                }
            }
            continue;
        }
        match page.blocks.get(&it.id).filter(|_| it.image.is_none()) {
            Some((id, name)) => {
                w.sink = Some(Vec::new());
                w.item(it, font, image);
                let made = w.sink.take().unwrap_or_default();
                named_block(&mut named, *id, name).extend(made);
            }
            None => w.item(it, font, image),
        }
    }
    // Two blocks of one name get distinct CAD names.
    let mut names: Vec<String> = Vec::new();
    let mut unique = |name: &str| {
        let base = cad_name(name);
        let name = (1..)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}_{n}")
                }
            })
            .find(|n| !names.contains(n))
            .expect("a free name");
        names.push(name.clone());
        name
    };
    for (_, name, _) in &mut named {
        *name = unique(name);
    }
    if let Some((f, entities)) = frame_entities {
        let name = unique(&f.frame.name);
        named.push((ObjectId::new(), name, entities));
    }
    for s in symbols {
        let name = unique(&s.block.name);
        let insert = w.symbol(s, &name, page);
        match page.blocks.get(&insert.0) {
            Some((id, block)) => {
                if !named.iter().any(|(b, _, _)| b == id) {
                    let n = unique(block);
                    named.push((*id, n, Vec::new()));
                }
                named_block(&mut named, *id, block).push(insert.1);
            }
            None => {
                w.d.add_entity(insert.1);
            }
        }
    }
    for (_, name, entities) in named {
        w.d.add_block(dxf::Block {
            name: name.clone(),
            layer: "0".into(),
            entities,
            ..Default::default()
        });
        let ins = de::Insert {
            name,
            ..Default::default()
        };
        w.d.add_entity(Entity::new(EntityType::Insert(ins)));
    }
    file_of(&w.d)
}

/// The code pages a DXF file is written in (MFG-014): `$DWGCODEPAGE`'s value and the
/// encoding.
pub const CODE_PAGES: [(&str, &encoding_rs::Encoding); 11] = [
    ("ANSI_1252", encoding_rs::WINDOWS_1252),
    ("ANSI_1250", encoding_rs::WINDOWS_1250),
    ("ANSI_1251", encoding_rs::WINDOWS_1251),
    ("ANSI_1253", encoding_rs::WINDOWS_1253),
    ("ANSI_1254", encoding_rs::WINDOWS_1254),
    ("ANSI_1257", encoding_rs::WINDOWS_1257),
    ("ANSI_874", encoding_rs::WINDOWS_874),
    ("ANSI_932", encoding_rs::SHIFT_JIS),
    ("ANSI_936", encoding_rs::GBK),
    ("ANSI_949", encoding_rs::EUC_KR),
    ("ANSI_950", encoding_rs::BIG5),
];

/// The DXF file of `d` with its texts in `code_page`. Files up to 2004 hold the characters
/// of their code page as such and others as `\\U+` with four digits; later ones are UTF-8
/// whatever they name, and R12 names none, so its characters stay escaped.
fn file_in(d: &mut Drawing, code_page: &str) -> Result<Vec<u8>, String> {
    let (name, encoding) = CODE_PAGES
        .into_iter()
        .find(|(n, _)| *n == code_page.trim())
        .ok_or_else(|| format!("There is no code page {code_page}"))?;
    d.header.drawing_code_page = name.into();
    let bytes = file_of(d)?;
    let named = d.header.version > AcadVersion::R12 && d.header.version < AcadVersion::R2007;
    let Some(text) = std::str::from_utf8(&bytes).ok().filter(|_| named) else {
        return Ok(bytes);
    };
    let mut parts = text.split("\\U+");
    let mut out: Vec<u8> = parts.next().unwrap_or_default().into();
    for part in parts {
        let own = part
            .get(..4)
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .and_then(char::from_u32)
            .and_then(|c| {
                let c = c.to_string();
                let (bytes, _, lost) = encoding.encode(&c);
                (!lost).then(|| bytes.into_owned())
            });
        match own {
            Some(bytes) => {
                out.extend(bytes);
                out.extend(part[4..].bytes());
            }
            None => {
                out.extend(b"\\U+");
                out.extend(part.bytes());
            }
        }
    }
    Ok(out)
}

/// The DXF file of `d`, repaired.
fn file_of(d: &Drawing) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    d.save(&mut out).map_err(|e| e.to_string())?;
    Ok(repair(&out))
}

/// Repairs what the `dxf` crate (0.6.2) writes wrongly (ADR-0035):
/// * From R13 on it marks each ATTRIB and ATTDEF as a multi-line attribute in a trailing
///   `AcDbXrecord` group and follows it with an empty MTEXT entity whose handle is 0, which
///   CAD readers refuse. Single-line attributes have neither, so both are dropped.
/// * It writes an ATTDEF's style, justification and alignment point under a first
///   `AcDbAttributeDefinition` marker where they belong to `AcDbText`; the marker is dropped.
/// * It gives each ENDBLK its BLOCK's handle, and leaves the SEQEND of a polyline or an
///   insert inside a block at handle 0. Both get handles of their own, past the header's
///   handle seed, which is raised.
/// * It writes subclass markers (code 100) into R12 files, which have none; readers then
///   miss the names of table entries. They are dropped from R12 files.
/// * From R13 on it writes table heads without a handle, which then get one, and every
///   entity's transparency as 0, which is no valid transparency; it is dropped (by layer).
/// * It writes the height of an image definition's pixels under code 12 instead of 21, for
///   which readers refuse the file, and leaves out the dictionaries that every drawing with
///   objects starts them with and that list the images. Both are added.
///
/// A file it cannot read as text code pairs passes unchanged.
fn repair(dxf: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(dxf) else {
        return dxf.to_vec();
    };
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if !lines.len().is_multiple_of(2) {
        return dxf.to_vec();
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    // (code, value) trimmed, and the code line as written (its padding kept).
    let mut pairs: Vec<(String, String, &str)> = lines
        .chunks(2)
        .map(|p| {
            (
                p[0].trim().to_string(),
                p[1].trim_end_matches(['\r', '\n']).to_string(),
                p[0],
            )
        })
        .collect();
    let seed = pairs
        .windows(2)
        .position(|w| w[0].0 == "9" && w[0].1 == "$HANDSEED")
        .map(|k| k + 1);
    let mut next = seed.and_then(|k| u64::from_str_radix(pairs[k].1.trim(), 16).ok());
    let mut keep = vec![true; pairs.len()];
    // The pairs written after the pair at its index.
    let mut after: HashMap<usize, Vec<(&str, String)>> = HashMap::new();
    // Image definitions: where their handles stand.
    let mut images: Vec<usize> = Vec::new();
    let r12 = pairs
        .windows(2)
        .any(|w| w[0].1 == "$ACADVER" && w[1].1.trim() == "AC1009");
    if r12 {
        for (k, p) in pairs.iter().enumerate() {
            if p.0 == "100" {
                keep[k] = false;
            }
        }
    }
    let mut k = 0;
    let mut block_handle: Option<String> = None;
    let mut after_attribute = false;
    while k < pairs.len() {
        let kind = pairs[k].1.clone();
        let end = (k + 1..pairs.len())
            .find(|j| pairs[*j].0 == "0")
            .unwrap_or(pairs.len());
        let handle = (k + 1..end).find(|j| pairs[*j].0 == "5");
        match kind.as_str() {
            "MTEXT" if after_attribute && handle.is_some_and(|h| pairs[h].1 == "0") => {
                keep[k..end].fill(false);
            }
            "ATTRIB" | "ATTDEF" => {
                if let Some(x) =
                    (k + 1..end).find(|j| pairs[*j].0 == "100" && pairs[*j].1 == "AcDbXrecord")
                {
                    keep[x..end].fill(false);
                }
                let markers: Vec<usize> = (k + 1..end)
                    .filter(|j| pairs[*j].0 == "100" && pairs[*j].1 == "AcDbAttributeDefinition")
                    .collect();
                if markers.len() > 1 {
                    keep[markers[0]] = false;
                }
            }
            "IMAGEDEF" => {
                images.extend(handle);
                for pair in &mut pairs[k + 1..end] {
                    if pair.0 == "12" {
                        pair.2 = if eol == "\n" { " 21\n" } else { " 21\r\n" };
                    }
                }
            }
            "BLOCK" => block_handle = handle.map(|h| pairs[h].1.clone()),
            "TABLE" if !r12 && handle.is_none() => {
                if let (Some(n), true) = (next.as_mut(), k + 1 < end && pairs[k + 1].0 == "2") {
                    after.insert(k + 1, vec![("5", format!("{n:X}"))]);
                    *n += 1;
                }
            }
            "ENDBLK" => {
                if let (Some(h), Some(n)) = (handle, next.as_mut())
                    && block_handle.as_deref() == Some(pairs[h].1.as_str())
                {
                    pairs[h].1 = format!("{n:X}");
                    *n += 1;
                }
            }
            _ => {}
        }
        for j in k + 1..end {
            if pairs[j].0 == "440" && pairs[j].1.trim() == "0" {
                keep[j] = false;
            }
        }
        if keep[k]
            && let (Some(h), Some(n)) = (handle, next.as_mut())
            && pairs[h].1.trim() == "0"
        {
            pairs[h].1 = format!("{n:X}");
            *n += 1;
        }
        if pairs[k].0 == "0" {
            after_attribute = matches!(kind.as_str(), "ATTRIB" | "ATTDEF");
        }
        k = end.max(k + 1);
    }
    let objects = pairs
        .windows(2)
        .position(|w| w[0].1 == "SECTION" && w[1].0 == "2" && w[1].1 == "OBJECTS");
    if let (false, Some(k), Some(n)) = (images.is_empty(), objects, next.as_mut()) {
        let (root, list) = (format!("{n:X}"), format!("{:X}", *n + 1));
        *n += 2;
        let dictionary = |handle: &str, owner: &str| {
            vec![
                ("0", "DICTIONARY".to_string()),
                ("5", handle.into()),
                ("330", owner.into()),
                ("100", "AcDbDictionary".into()),
                ("281", "1".into()),
            ]
        };
        let mut written = dictionary(&root, "0");
        written.extend([("3", "ACAD_IMAGE_DICT".into()), ("350", list.clone())]);
        written.extend(dictionary(&list, &root));
        for (number, at) in images.iter().enumerate() {
            let name = format!("Image {}", number + 1);
            written.extend([("3", name), ("350", pairs[*at].1.clone())]);
            after.insert(*at, vec![("330", list.clone())]);
        }
        after.insert(k + 1, written);
    }
    if let (Some(k), Some(n)) = (seed, next) {
        pairs[k].1 = format!("{n:X}");
    }
    let mut out = String::with_capacity(text.len());
    for (k, ((_, value, code), keep)) in pairs.iter().zip(keep).enumerate() {
        if keep {
            out.push_str(code);
            out.push_str(value);
            out.push_str(eol);
        }
        for (c, v) in after.get(&k).into_iter().flatten() {
            out.push_str(&format!("{c:>3}{eol}{v}{eol}"));
        }
    }
    out.into_bytes()
}

/// The entities of named block `id`, made (under `name` for now) when first asked for.
fn named_block<'v>(
    named: &'v mut Vec<(ObjectId, String, Vec<Entity>)>,
    id: ObjectId,
    name: &str,
) -> &'v mut Vec<Entity> {
    let k = match named.iter().position(|(b, _, _)| *b == id) {
        Some(k) => k,
        None => {
            named.push((id, name.to_string(), Vec::new()));
            named.len() - 1
        }
    };
    &mut named[k].2
}

/// A placed symbol being written as a block (PAGE-039): its graphics, and its placed
/// property texts with the attribute each shows.
struct SymbolOut<'a> {
    id: ObjectId,
    block: &'a SymbolBlock,
    entities: Vec<Entity>,
    placed: Vec<(usize, &'a Item)>,
}

/// The height of attributes not placed on the page (written invisible).
const HIDDEN_ATTRIBUTE_HEIGHT: f64 = 2.5;

struct Writer<'m> {
    d: Drawing,
    maps: &'m Maps,
    layer_names: HashMap<i64, String>,
    line_types: Vec<String>,
    /// Where entities go while a block is written; `None`: model space.
    sink: Option<Vec<Entity>>,
}

fn dp(p: Point) -> DPoint {
    DPoint::new(p.x, p.y, 0.0)
}

/// The horizontal justification that places a text's lines as they were placed.
fn justification(t: &seized_core::text::TextLook) -> HorizontalTextJustification {
    match t.alignment.horizontal() {
        x if x < 0.25 => HorizontalTextJustification::Left,
        x if x < 0.75 => HorizontalTextJustification::Center,
        _ => HorizontalTextJustification::Right,
    }
}

impl Writer<'_> {
    fn layer(&mut self, name: &str, color: u8, visible: bool, print: bool) {
        if self.d.layers().any(|l| l.name == name) {
            return;
        }
        self.d.add_layer(DLayer {
            name: name.to_string(),
            color: Color::from_index(color),
            is_layer_on: visible,
            is_layer_plotted: print,
            ..Default::default()
        });
    }

    /// The CAD line type of `t`, defined from its pattern (one unit long) when first used.
    fn line_type(&mut self, t: LineType) -> String {
        let name = self.maps.line_type(t);
        if t != LineType::Solid && !self.line_types.contains(&name) {
            // Drawn lengths positive, gaps negative, the pattern one unit long; elements
            // scale it by their pattern length.
            let parts: Vec<f64> = t
                .pattern()
                .iter()
                .enumerate()
                .map(|(k, f)| if k % 2 == 0 { *f } else { -*f })
                .collect();
            self.d.add_line_type(DLineType {
                name: name.clone(),
                description: line_type_key(t).to_string(),
                alignment_code: 'A' as i32,
                element_count: parts.len() as i32,
                total_pattern_length: 1.0,
                dash_dot_space_lengths: parts,
                ..Default::default()
            });
            self.line_types.push(name.clone());
        }
        name
    }

    /// The text style of `font`, defined when first used. CAD compares table names without
    /// case, so a style of the same name in other case is the one used (the built-in
    /// "Standard" is the drawing's STANDARD); the crate would add a second entry otherwise.
    fn style(&mut self, font: &str) -> (String, f64) {
        let (name, scale) = self.maps.font(font);
        if let Some(s) = self.d.styles().find(|s| s.name.eq_ignore_ascii_case(&name)) {
            return (s.name.clone(), scale);
        }
        self.d.add_style(Style {
            name: name.clone(),
            primary_font_file_name: name.clone(),
            width_factor: 1.0,
            ..Default::default()
        });
        (name, scale)
    }

    fn add(&mut self, specific: EntityType, layer: &str, color: u8, f: Option<&Format>) {
        let mut e = Entity::new(specific);
        e.common.layer = layer.to_string();
        e.common.color = Color::from_index(color);
        if let Some(f) = f {
            if f.line_type != LineType::Solid {
                e.common.line_type_name = self.line_type(f.line_type);
                e.common.line_type_scale = f.pattern_length.max(0.1);
            }
            e.common.lineweight_enum_value = line_weight(f.thickness);
        }
        match &mut self.sink {
            Some(block) => block.push(e),
            None => {
                self.d.add_entity(e);
            }
        }
    }

    fn line(&mut self, a: Point, b: Point, layer: &str, color: u8, f: Option<&Format>) {
        self.add(
            EntityType::Line(de::Line::new(dp(a), dp(b))),
            layer,
            color,
            f,
        );
    }

    fn polyline(
        &mut self,
        points: &[Point],
        bulges: &[f64],
        closed: bool,
        layer: &str,
        color: u8,
        f: Option<&Format>,
    ) {
        let bulge = |k: usize| bulges.get(k).copied().unwrap_or(0.0);
        // R12 has no light-weight polyline: the crate would leave it out, so rectangles,
        // polygons and sectors go as a POLYLINE with VERTEX entities there.
        if self.d.header.version < AcadVersion::R13 {
            let mut p = de::Polyline::default();
            p.set_is_closed(closed);
            for (k, q) in points.iter().enumerate() {
                let v = de::Vertex {
                    location: dp(*q),
                    bulge: bulge(k),
                    ..Default::default()
                };
                p.add_vertex(&mut self.d, v);
            }
            self.add(EntityType::Polyline(p), layer, color, f);
            return;
        }
        let mut p = de::LwPolyline::default();
        p.set_is_closed(closed);
        p.vertices = points
            .iter()
            .enumerate()
            .map(|(k, q)| dxf::LwPolylineVertex {
                x: q.x,
                y: q.y,
                bulge: bulge(k),
                ..Default::default()
            })
            .collect();
        self.add(EntityType::LwPolyline(p), layer, color, f);
    }

    fn solid(&mut self, tri: [Point; 3], layer: &str, color: u8) {
        let [a, b, c] = tri;
        let s = de::Solid {
            first_corner: dp(a),
            second_corner: dp(b),
            third_corner: dp(c),
            fourth_corner: dp(c),
            ..Default::default()
        };
        self.add(EntityType::Solid(s), layer, color, None);
    }

    /// A filled polygon as SOLID triangles.
    fn fill(&mut self, polygon: &[Point], layer: &str, color: u8) {
        for [a, b, c] in seized_geom::triangulate(polygon) {
            self.solid([polygon[a], polygon[b], polygon[c]], layer, color);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        value: &str,
        anchor: Point,
        height: f64,
        angle: f64,
        (h, v): (HorizontalTextJustification, VerticalTextJustification),
        font: &str,
        layer: &str,
        color: u8,
    ) {
        let (style, scale) = self.style(font);
        let t = de::Text {
            location: dp(anchor),
            second_alignment_point: dp(anchor),
            text_height: height * scale,
            value: value.to_string(),
            rotation: angle,
            text_style_name: style,
            horizontal_text_justification: h,
            vertical_text_justification: v,
            relative_x_scale_factor: 1.0,
            ..Default::default()
        };
        self.add(EntityType::Text(t), layer, color, None);
    }

    /// Writes placed symbol `s` as block `name` (PAGE-039) and returns its component and
    /// insert. Each property becomes an attribute definition in the block and an attribute
    /// of the insert (PAGE-040): a placed one where its text stands, in its look; the others
    /// invisible at the base point, when `page` asks for them.
    fn symbol(
        &mut self,
        s: SymbolOut<'_>,
        name: &str,
        page: &ExportPage<'_>,
    ) -> (ObjectId, Entity) {
        let mut entities = s.entities;
        let mut attributes = Vec::new();
        for (k, a) in s.block.attributes.iter().enumerate() {
            let placed = s
                .placed
                .iter()
                .find(|(i, _)| *i == k)
                .and_then(|(_, it)| Some((*it, it.text.as_ref()?)));
            if placed.is_none() && !page.invisible_attributes {
                continue;
            }
            let (at, height, angle, h, style, layer, color) = match placed {
                Some((it, t)) => {
                    let font = page.fonts.get(&it.id).map_or("", String::as_str);
                    let (style, scale) = self.style(font);
                    let at = t
                        .line_tops(&vec![0.0; t.lines.len()])
                        .first()
                        .copied()
                        .unwrap_or(t.at);
                    let layer = self
                        .layer_names
                        .get(&it.layer)
                        .cloned()
                        .unwrap_or_else(|| "0".into());
                    (
                        at,
                        t.size * scale,
                        t.angle,
                        justification(t),
                        style,
                        layer,
                        self.maps.color(it.format.color),
                    )
                }
                None => {
                    let (style, scale) = self.style("");
                    (
                        s.block.base,
                        HIDDEN_ATTRIBUTE_HEIGHT * scale,
                        0.0,
                        HorizontalTextJustification::Left,
                        style,
                        "0".to_string(),
                        7,
                    )
                }
            };
            let invisible = placed.is_none();
            let mut def = de::AttributeDefinition {
                location: dp(at),
                second_alignment_point: dp(at),
                text_height: height,
                rotation: angle,
                text_style_name: style.clone(),
                horizontal_text_justification: h,
                vertical_text_justification: VerticalTextJustification::Top,
                relative_x_scale_factor: 1.0,
                prompt: a.prompt.clone(),
                text_tag: a.tag.clone(),
                ..Default::default()
            };
            def.set_is_invisible(invisible);
            let mut e = Entity::new(EntityType::AttributeDefinition(def));
            e.common.layer = layer;
            e.common.color = Color::from_index(color);
            entities.push(e);
            let mut att = de::Attribute {
                location: dp(at),
                second_alignment_point: dp(at),
                text_height: height,
                value: a.value.clone(),
                attribute_tag: a.tag.clone(),
                rotation: angle,
                text_style_name: style,
                horizontal_text_justification: h,
                vertical_text_justification: VerticalTextJustification::Top,
                relative_x_scale_factor: 1.0,
                ..Default::default()
            };
            att.set_is_invisible(invisible);
            attributes.push(att);
        }
        self.d.add_block(dxf::Block {
            name: name.to_string(),
            layer: "0".into(),
            base_point: dp(s.block.base),
            entities,
            ..Default::default()
        });
        let mut ins = de::Insert {
            name: name.to_string(),
            location: dp(s.block.base),
            ..Default::default()
        };
        for att in attributes {
            ins.add_attribute(&mut self.d, att);
        }
        (s.id, Entity::new(EntityType::Insert(ins)))
    }

    /// The plot frame as lines and texts (ADR-0014).
    fn frame(&mut self, f: &FrameView, layer: &str) {
        let k = f.scale;
        let (w, h) = f.size_mm;
        let m = seized_core::coords::FRAME_MARGIN_MM * k;
        let rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
            vec![
                Point::new(x0, y0),
                Point::new(x1, y0),
                Point::new(x1, y1),
                Point::new(x0, y1),
            ]
        };
        self.polyline(&rect(0.0, 0.0, w, h), &[], true, layer, 7, None);
        self.polyline(&rect(m, m, w - m, h - m), &[], true, layer, 7, None);
        let centre = (
            HorizontalTextJustification::Center,
            VerticalTextJustification::Middle,
        );
        let cols = f.columns.len().max(1);
        let col_w = (w - 2.0 * m) / cols as f64;
        for c in 1..cols {
            let x0 = m + c as f64 * col_w;
            self.line(
                Point::new(x0, h - m),
                Point::new(x0, h - m / 2.0),
                layer,
                7,
                None,
            );
        }
        let rows = f.rows.len().max(1);
        let row_h = (h - 2.0 * m) / rows as f64;
        for r in 1..rows {
            let y0 = h - m - r as f64 * row_h;
            self.line(Point::new(m / 2.0, y0), Point::new(m, y0), layer, 7, None);
        }
        // MD-037: each designation where its column or row text stands.
        let t = &f.path_texts;
        for (label, at) in f
            .columns
            .iter()
            .zip(&t.columns)
            .chain(f.rows.iter().zip(&t.rows))
        {
            self.text(label, *at * k, t.height * k, 0.0, centre, "", layer, 7);
        }
        for (a, b) in &f.frame.lines {
            self.line(*a * k, *b * k, layer, 7, None);
        }
        let lower_left = (
            HorizontalTextJustification::Left,
            VerticalTextJustification::Baseline,
        );
        for (at, height, text) in &f.fields {
            if !text.is_empty() {
                self.text(text, *at * k, height * k, 0.0, lower_left, "", layer, 7);
            }
        }
    }

    fn item(&mut self, it: &Item, font: &str, image: &mut dyn FnMut(&str) -> Option<ImageRef>) {
        let layer = self
            .layer_names
            .get(&it.layer)
            .cloned()
            .unwrap_or_else(|| "0".into());
        let color = self.maps.color(it.format.color);
        let fill = self.maps.color(it.format.fill_color);
        let f = &it.format;
        if let Some(t) = &it.text {
            // Each line at its anchor: the justification places it as the text was placed.
            let h = justification(t);
            let anchors = t.line_tops(&vec![0.0; t.lines.len()]);
            for (line, at) in t.lines.iter().zip(anchors) {
                if !line.is_empty() {
                    self.text(
                        line,
                        at,
                        t.size,
                        t.angle,
                        (h, VerticalTextJustification::Top),
                        font,
                        &layer,
                        color,
                    );
                }
            }
            return;
        }
        if let Some(file) = &it.image
            && let Some((path, pw, ph)) = image(file)
        {
            self.image(&it.shape, &path, (pw, ph), &layer);
            return;
        }
        if let Some(content) = &it.qr {
            // Dark modules as squares on the code's square.
            let b = it.shape.bounds();
            if let Some((n, modules)) = crate::qr::modules(content, false) {
                let step = b.width().min(b.height()) / (n + 8) as f64;
                for (k, on) in modules.iter().enumerate() {
                    if !on {
                        continue;
                    }
                    let (x, y) = ((k % n + 4) as f64, (k / n + 4) as f64);
                    let x0 = b.min.x + x * step;
                    let y1 = b.max.y - y * step;
                    let sq = [
                        Point::new(x0, y1 - step),
                        Point::new(x0 + step, y1 - step),
                        Point::new(x0 + step, y1),
                        Point::new(x0, y1),
                    ];
                    self.fill(&sq, &layer, 7);
                }
            }
            return;
        }
        if let Some((d, layer_color)) = &it.dim {
            self.dimension(d, &layer, self.maps.color(*layer_color), color);
            return;
        }
        // Fill first, then the outline, as drawn.
        if it.shape.is_closed() {
            let rings = it.shape.flatten(0.05);
            if let Some(outline) = rings.first() {
                let mut poly = outline.clone();
                if poly.len() > 1 && poly[0].approx_eq(*poly.last().expect("not empty")) {
                    poly.pop();
                }
                if f.fill.solid() {
                    self.fill(&poly, &layer, fill);
                }
                if f.fill.pattern() {
                    for (angle, spacing) in f.fill_pattern.lines {
                        let gap = spacing * f.fill_scale / 100.0;
                        for (a, b) in seized_geom::hatch(&poly, angle + f.fill_angle, gap) {
                            self.line(a, b, &layer, fill, None);
                        }
                    }
                }
            }
        }
        self.shape(&it.shape, &layer, color, f);
    }

    fn shape(&mut self, shape: &Shape, layer: &str, color: u8, f: &Format) {
        match shape {
            Shape::Point { at } => self.add(
                EntityType::ModelPoint(de::ModelPoint::new(dp(*at))),
                layer,
                color,
                None,
            ),
            Shape::Line { a, b } => self.line(*a, *b, layer, color, Some(f)),
            Shape::Polyline {
                points,
                closed,
                bulges,
            } => self.polyline(points, bulges, *closed, layer, color, Some(f)),
            Shape::Rectangle { .. } => {
                self.polyline(&shape.vertices(), &[], true, layer, color, Some(f))
            }
            Shape::Circle { center, radius } => self.add(
                EntityType::Circle(de::Circle::new(dp(*center), *radius)),
                layer,
                color,
                Some(f),
            ),
            Shape::Arc(s) => {
                let (start, end) = arc_angles(s);
                self.add(
                    EntityType::Arc(de::Arc::new(dp(s.center), s.radius, start, end)),
                    layer,
                    color,
                    Some(f),
                )
            }
            Shape::Ellipse {
                center,
                rx,
                ry,
                angle,
            } => {
                let whole = seized_geom::EllipseSpan {
                    center: *center,
                    rx: *rx,
                    ry: *ry,
                    angle: *angle,
                    start: 0.0,
                    sweep: 360.0,
                };
                self.add(EntityType::Ellipse(ellipse(&whole)), layer, color, Some(f))
            }
            Shape::EllipticArc(e) => {
                self.add(EntityType::Ellipse(ellipse(e)), layer, color, Some(f))
            }
            // Sectors and splines as polylines through their outline.
            _ => {
                for ring in shape.flatten(0.05) {
                    self.polyline(&ring, &[], false, layer, color, Some(f));
                }
            }
        }
    }

    fn dimension(&mut self, d: &seized_core::dimension::DimLook, layer: &str, line: u8, value: u8) {
        use seized_core::dimension::Termination;
        use seized_geom::DimLine;
        for part in &d.parts {
            if !d.suppress_line {
                match part.line {
                    DimLine::Straight(a, b) => self.line(a, b, layer, line, None),
                    DimLine::Arc(s) => {
                        let (start, end) = arc_angles(&s);
                        self.add(
                            EntityType::Arc(de::Arc::new(dp(s.center), s.radius, start, end)),
                            layer,
                            line,
                            None,
                        );
                    }
                }
            }
            for (n, (a, b)) in part.help.iter().enumerate() {
                let suppressed = if n == 0 {
                    d.suppress_help.0
                } else {
                    d.suppress_help.1
                };
                if !suppressed {
                    self.line(*a, *b, layer, line, None);
                }
            }
            let size = d.end_size;
            for (at, dir) in &part.ends {
                let u = Point::ORIGIN.polar(1.0, *dir);
                let n = Point::new(-u.y, u.x);
                let back = *at - u * size;
                match d.termination {
                    Termination::Arrow => self.solid(
                        [*at, back + n * (size / 6.0), back - n * (size / 6.0)],
                        layer,
                        line,
                    ),
                    Termination::OpenArrow => {
                        self.line(*at, back + n * (size / 4.0), layer, line, None);
                        self.line(*at, back - n * (size / 4.0), layer, line, None);
                    }
                    Termination::Slash => {
                        let h = Point::ORIGIN.polar(size / 2.0, dir + 45.0);
                        self.line(*at - h, *at + h, layer, line, None);
                    }
                    Termination::Dot => self.add(
                        EntityType::Circle(de::Circle::new(dp(*at), size / 5.0)),
                        layer,
                        line,
                        None,
                    ),
                    Termination::None => {}
                }
            }
        }
        let centre = (
            HorizontalTextJustification::Center,
            VerticalTextJustification::Middle,
        );
        for (text, c, angle) in &d.labels {
            self.text(text, *c, d.text_size, *angle, centre, "", layer, value);
        }
    }

    /// An IMAGE entity over the frame `shape`, referring to `path` (PAGE-033).
    fn image(&mut self, shape: &Shape, path: &str, (pw, ph): (u32, u32), layer: &str) {
        let v = shape.vertices();
        let [ll, lr, _, ul] = v[..] else {
            return;
        };
        let def = dxf::objects::ImageDefinition {
            file_path: path.to_string(),
            image_width: pw as i32,
            image_height: ph as i32,
            pixel_width: 1.0,
            pixel_height: 1.0,
            ..Default::default()
        };
        let handle = self
            .d
            .add_object(dxf::objects::Object::new(
                dxf::objects::ObjectType::ImageDefinition(def),
            ))
            .common
            .handle;
        let (w, h) = (f64::from(pw.max(1)), f64::from(ph.max(1)));
        let u = (lr - ll) * (1.0 / w);
        let vv = (ul - ll) * (1.0 / h);
        let img = de::Image {
            location: dp(ll),
            u_vector: Vector::new(u.x, u.y, 0.0),
            v_vector: Vector::new(vv.x, vv.y, 0.0),
            image_size: Vector::new(w, h, 0.0),
            image_def_reference: handle.as_string(),
            display_options_flags: 1 | 2,
            ..Default::default()
        };
        self.add(EntityType::Image(img), layer, 7, None);
    }
}

/// A layer of an imported drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct CadLayer {
    pub name: String,
    /// Its ACI colour.
    pub color: u8,
    /// Shown (frozen or off layers are not).
    pub on: bool,
}

/// What an imported entity becomes.
#[derive(Debug, Clone, PartialEq)]
pub enum Drawn {
    Shape(Shape),
    /// A filled polygon (SOLID, TRACE).
    Fill(Vec<Point>),
    /// One text: its anchor, height (capitals), angle and alignment code (horizontal * 4 +
    /// vertical: lower, basis, middle, upper).
    Text {
        value: String,
        at: Point,
        height: f64,
        angle: f64,
        alignment: i64,
    },
}

/// An imported entity with what it carries.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub drawn: Drawn,
    pub layer: String,
    /// ACI colour; `None` takes the layer's.
    pub color: Option<u8>,
    /// CAD line type name; empty for the layer's.
    pub line_type: String,
    /// Line weight in mm, when set.
    pub weight: Option<f64>,
}

/// An imported drawing (PAGE-029..031).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imported {
    pub elements: Vec<Element>,
    pub layers: Vec<CadLayer>,
    /// The drawing limits its header gives, when it gives sensible ones.
    pub header: Option<(Point, Point)>,
}

impl Imported {
    /// The smallest rectangle holding every element (PAGE-034: limits from all coordinates).
    pub fn bounds(&self) -> Option<(Point, Point)> {
        let mut pts = self.elements.iter().flat_map(|e| match &e.drawn {
            Drawn::Shape(s) => {
                let b = s.bounds();
                vec![b.min, b.max]
            }
            Drawn::Fill(p) => p.clone(),
            Drawn::Text { at, .. } => vec![*at],
        });
        let first = pts.next()?;
        Some(pts.fold((first, first), |(lo, hi), p| {
            (
                Point::new(lo.x.min(p.x), lo.y.min(p.y)),
                Point::new(hi.x.max(p.x), hi.y.max(p.y)),
            )
        }))
    }

    /// The bounds of the element covering the largest area (PAGE-034: limits from the
    /// largest element, such as a drawing's own frame, so stray far-off elements do not
    /// shrink the drawing).
    pub fn largest(&self) -> Option<(Point, Point)> {
        self.elements
            .iter()
            .filter_map(|e| match &e.drawn {
                Drawn::Shape(s) => Some(s.bounds()),
                Drawn::Fill(p) => seized_geom::Rect::around(p.iter().copied()),
                Drawn::Text { .. } => None,
            })
            .max_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
            .map(|r| (r.min, r.max))
    }

    /// Every element moved and scaled: `p * scale + offset`, `scale` per axis.
    pub fn transformed(&self, scale: (f64, f64), offset: Point) -> Vec<Element> {
        let m = Affine2([scale.0, 0.0, 0.0, scale.1, offset.x, offset.y]);
        self.elements
            .iter()
            .filter_map(|e| {
                Some(Element {
                    drawn: m.drawn(&e.drawn)?,
                    ..e.clone()
                })
            })
            .collect()
    }
}

/// An affine map of the plane: x' = a x + c y + e, y' = b x + d y + f.
#[derive(Debug, Clone, Copy)]
struct Affine2([f64; 6]);

impl Affine2 {
    const ID: Affine2 = Affine2([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    fn apply(&self, p: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        Point::new(a * p.x + c * p.y + e, b * p.x + d * p.y + f)
    }

    /// First `inner`, then `self`.
    fn after(self, inner: Affine2) -> Affine2 {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = inner.0;
        Affine2([
            a * a2 + c * b2,
            b * a2 + d * b2,
            a * c2 + c * d2,
            b * c2 + d * d2,
            a * e2 + c * f2 + e,
            b * e2 + d * f2 + f,
        ])
    }

    /// Scale per axis (lengths along x, along y) and whether it mirrors.
    fn scales(&self) -> (f64, f64, bool) {
        let [a, b, c, d, _, _] = self.0;
        (
            (a * a + b * b).sqrt(),
            (c * c + d * d).sqrt(),
            a * d - b * c < 0.0,
        )
    }

    /// The map as a similarity (move, turn, mirror, uniform scale), when it is one.
    fn similarity(&self) -> Option<seized_geom::Transform> {
        let (sx, sy, mirrored) = self.scales();
        if (sx - sy).abs() > 1e-9 * sx.max(1.0) {
            return None;
        }
        let [a, b, ..] = self.0;
        let angle = b.atan2(a).to_degrees();
        let mut t = seized_geom::Transform::scale(sx, Point::ORIGIN);
        if mirrored {
            t = t.then(seized_geom::Transform::mirror(
                Point::ORIGIN,
                Point::new(1.0, 0.0),
            ));
        }
        let o = self.apply(Point::ORIGIN);
        Some(
            t.then(seized_geom::Transform::rotate(angle, Point::ORIGIN))
                .then(seized_geom::Transform::translate(o)),
        )
    }

    fn drawn(&self, d: &Drawn) -> Option<Drawn> {
        Some(match d {
            Drawn::Shape(s) => match self.similarity() {
                Some(t) => Drawn::Shape(s.transform(&t)),
                // Stretched unevenly: as polylines through its outline.
                None => {
                    let pts: Vec<Point> = s.flatten(0.05).into_iter().next()?;
                    Drawn::Shape(Shape::polyline(
                        pts.iter().map(|p| self.apply(*p)).collect(),
                        s.is_closed(),
                    ))
                }
            },
            Drawn::Fill(p) => Drawn::Fill(p.iter().map(|q| self.apply(*q)).collect()),
            Drawn::Text {
                value,
                at,
                height,
                angle,
                alignment,
            } => {
                let (_, sy, _) = self.scales();
                let [a, b, ..] = self.0;
                Drawn::Text {
                    value: value.clone(),
                    at: self.apply(*at),
                    height: height * sy,
                    angle: angle + b.atan2(a).to_degrees(),
                    alignment: *alignment,
                }
            }
        })
    }
}

/// Reads a DXF drawing (PAGE-029): model space entities, blocks and dimensions exploded.
pub fn import(bytes: &[u8]) -> Result<Imported, String> {
    let d = Drawing::load(&mut &bytes[..]).map_err(|e| e.to_string())?;
    let mut out = Imported {
        layers: d
            .layers()
            .map(|l| CadLayer {
                name: l.name.clone(),
                color: l.color.index().unwrap_or(7),
                on: l.is_layer_on,
            })
            .collect(),
        ..Default::default()
    };
    let (lo, hi) = (
        d.header.minimum_drawing_extents.clone(),
        d.header.maximum_drawing_extents.clone(),
    );
    if hi.x > lo.x && hi.y > lo.y && hi.x - lo.x < 1e9 {
        out.header = Some((Point::new(lo.x, lo.y), Point::new(hi.x, hi.y)));
    }
    let blocks: HashMap<String, &dxf::Block> = d.blocks().map(|b| (b.name.clone(), b)).collect();
    for e in d.entities().filter(|e| !e.common.is_in_paper_space) {
        read_entity(e, Affine2::ID, &blocks, 0, None, &mut out.elements);
    }
    Ok(out)
}

/// One entity, `m` applied; an INSERT or DIMENSION brings its block's entities, `layer` is
/// the inserting entity's for entities on layer "0" (CAD's rule for blocks).
fn read_entity(
    e: &Entity,
    m: Affine2,
    blocks: &HashMap<String, &dxf::Block>,
    depth: usize,
    layer: Option<&str>,
    out: &mut Vec<Element>,
) {
    let own_layer = match (e.common.layer.as_str(), layer) {
        ("0", Some(outer)) => outer.to_string(),
        (l, _) => l.to_string(),
    };
    let base = Element {
        drawn: Drawn::Fill(Vec::new()),
        layer: own_layer.clone(),
        color: e.common.color.index().filter(|c| *c > 0),
        line_type: match e.common.line_type_name.to_ascii_uppercase().as_str() {
            "BYLAYER" | "BYBLOCK" | "CONTINUOUS" => String::new(),
            _ => e.common.line_type_name.clone(),
        },
        weight: (e.common.lineweight_enum_value > 0)
            .then(|| f64::from(e.common.lineweight_enum_value) / 100.0),
    };
    let p = |q: &DPoint| Point::new(q.x, q.y);
    let mut push = |drawn: Drawn| {
        if let Some(drawn) = m.drawn(&drawn) {
            out.push(Element {
                drawn,
                ..base.clone()
            });
        }
    };
    match &e.specific {
        EntityType::Line(l) => push(Drawn::Shape(Shape::Line {
            a: p(&l.p1),
            b: p(&l.p2),
        })),
        EntityType::LwPolyline(l) => {
            let points: Vec<Point> = l.vertices.iter().map(|v| Point::new(v.x, v.y)).collect();
            let bulges: Vec<f64> = l.vertices.iter().map(|v| v.bulge).collect();
            push(Drawn::Shape(Shape::Polyline {
                points,
                closed: l.is_closed(),
                bulges: if bulges.iter().all(|b| *b == 0.0) {
                    Vec::new()
                } else {
                    bulges
                },
            }))
        }
        EntityType::Polyline(l) => {
            let vs: Vec<_> = l.vertices().collect();
            let points: Vec<Point> = vs.iter().map(|v| p(&v.location)).collect();
            let bulges: Vec<f64> = vs.iter().map(|v| v.bulge).collect();
            push(Drawn::Shape(Shape::Polyline {
                points,
                closed: l.is_closed(),
                bulges: if bulges.iter().all(|b| *b == 0.0) {
                    Vec::new()
                } else {
                    bulges
                },
            }))
        }
        EntityType::Circle(c) => push(Drawn::Shape(Shape::Circle {
            center: p(&c.center),
            radius: c.radius,
        })),
        EntityType::Arc(a) => {
            let mut sweep = a.end_angle - a.start_angle;
            if sweep <= 0.0 {
                sweep += 360.0;
            }
            push(Drawn::Shape(Shape::Arc(seized_geom::ArcSpan {
                center: p(&a.center),
                radius: a.radius,
                start: a.start_angle,
                sweep,
            })))
        }
        EntityType::Ellipse(el) => {
            let major = Point::new(el.major_axis.x, el.major_axis.y);
            let rx = major.length();
            let full = (el.end_parameter - el.start_parameter - std::f64::consts::TAU).abs() < 1e-6
                || (el.end_parameter - el.start_parameter).abs() < 1e-9;
            if full {
                push(Drawn::Shape(Shape::Ellipse {
                    center: p(&el.center),
                    rx,
                    ry: rx * el.minor_axis_ratio,
                    angle: major.angle(),
                }))
            } else {
                // DXF runs a partial ellipse counter-clockwise from start to end.
                let (s0, mut s1) = (el.start_parameter, el.end_parameter);
                if s1 <= s0 {
                    s1 += std::f64::consts::TAU;
                }
                push(Drawn::Shape(Shape::EllipticArc(seized_geom::EllipseSpan {
                    center: p(&el.center),
                    rx,
                    ry: rx * el.minor_axis_ratio,
                    angle: major.angle(),
                    start: s0.to_degrees(),
                    sweep: (s1 - s0).to_degrees(),
                })))
            }
        }
        EntityType::Spline(sp) => {
            let pts = if !sp.fit_points.is_empty() {
                sp.fit_points.iter().map(p).collect()
            } else {
                spline_points(
                    sp.degree_of_curve.max(1) as usize,
                    &sp.control_points.iter().map(p).collect::<Vec<_>>(),
                    &sp.knot_values,
                    &sp.weight_values,
                )
            };
            if pts.len() >= 2 {
                push(Drawn::Shape(Shape::polyline(pts, sp.is_closed())))
            }
        }
        EntityType::ModelPoint(pt) => push(Drawn::Shape(Shape::Point {
            at: p(&pt.location),
        })),
        EntityType::Solid(s) => push(Drawn::Fill(solid_ring(
            p(&s.first_corner),
            p(&s.second_corner),
            p(&s.third_corner),
            p(&s.fourth_corner),
        ))),
        EntityType::Trace(s) => push(Drawn::Fill(solid_ring(
            p(&s.first_corner),
            p(&s.second_corner),
            p(&s.third_corner),
            p(&s.fourth_corner),
        ))),
        EntityType::Text(t) => push(single_line(
            &t.value,
            (&t.location, &t.second_alignment_point),
            (
                t.horizontal_text_justification as i64,
                t.vertical_text_justification as i64,
            ),
            t.text_height,
            t.rotation,
        )),
        EntityType::MText(t) => {
            let a = t.attachment_point as i64;
            let hz = (a - 1) % 3;
            let vt = match (a - 1) / 3 {
                0 => 3,
                1 => 2,
                _ => 0,
            };
            let text: String = std::iter::once(t.text.as_str())
                .chain(t.extended_text.iter().map(String::as_str))
                .collect();
            let angle = if t.x_axis_direction.x != 0.0 || t.x_axis_direction.y != 0.0 {
                t.x_axis_direction
                    .y
                    .atan2(t.x_axis_direction.x)
                    .to_degrees()
            } else {
                t.rotation_angle
            };
            for (k, line) in mtext_lines(&text).into_iter().enumerate() {
                // Lines one pitch apart below the first, turned with the text.
                let down =
                    Point::ORIGIN.polar(t.initial_text_height * 1.6 * k as f64, angle - 90.0);
                push(Drawn::Text {
                    value: line,
                    at: p(&t.insertion_point) + down,
                    height: t.initial_text_height,
                    angle,
                    alignment: hz * 4 + vt,
                });
            }
        }
        EntityType::Insert(ins) => {
            let Some(block) = blocks.get(&ins.name) else {
                return;
            };
            if depth > 8 {
                return;
            }
            let (s, c) = ins.rotation.to_radians().sin_cos();
            let (sx, sy) = (ins.x_scale_factor, ins.y_scale_factor);
            let local = Affine2([
                c * sx,
                s * sx,
                -s * sy,
                c * sy,
                ins.location.x,
                ins.location.y,
            ])
            .after(Affine2([
                1.0,
                0.0,
                0.0,
                1.0,
                -block.base_point.x,
                -block.base_point.y,
            ]));
            let inner = m.after(local);
            // PAGE-039: the insert's visible attributes are texts where they stand.
            for a in ins.attributes().filter(|a| !a.is_invisible()) {
                push(single_line(
                    &a.value,
                    (&a.location, &a.second_alignment_point),
                    (
                        a.horizontal_text_justification as i64,
                        a.vertical_text_justification as i64,
                    ),
                    a.text_height,
                    a.rotation,
                ));
            }
            for be in &block.entities {
                read_entity(be, inner, blocks, depth + 1, Some(&own_layer), out);
            }
        }
        EntityType::RotatedDimension(dim) => explode(
            &dim.dimension_base.block_name,
            m,
            blocks,
            depth,
            &own_layer,
            out,
        ),
        EntityType::RadialDimension(dim) => explode(
            &dim.dimension_base.block_name,
            m,
            blocks,
            depth,
            &own_layer,
            out,
        ),
        EntityType::DiameterDimension(dim) => explode(
            &dim.dimension_base.block_name,
            m,
            blocks,
            depth,
            &own_layer,
            out,
        ),
        EntityType::AngularThreePointDimension(dim) => explode(
            &dim.dimension_base.block_name,
            m,
            blocks,
            depth,
            &own_layer,
            out,
        ),
        EntityType::OrdinateDimension(dim) => explode(
            &dim.dimension_base.block_name,
            m,
            blocks,
            depth,
            &own_layer,
            out,
        ),
        _ => {}
    }
}

/// A single-line text (TEXT, ATTRIB) at its insertion point, or at its alignment point
/// when justified, with DXF justification codes `(h, v)`.
fn single_line(
    value: &str,
    (location, aligned): (&DPoint, &DPoint),
    (h, v): (i64, i64),
    height: f64,
    angle: f64,
) -> Drawn {
    let at = if h == 0 && v == 0 { location } else { aligned };
    // Left, centre, right (aligned and fit read as left, middle as centre).
    let hz = match h {
        1 | 4 => 1,
        2 => 2,
        _ => 0,
    };
    // DXF: baseline, bottom, middle, top; ours: lower, basis, middle, upper.
    let vt = match v {
        1 => 0,
        2 => 2,
        3 => 3,
        _ => 1,
    };
    Drawn::Text {
        value: value.to_string(),
        at: Point::new(at.x, at.y),
        height,
        angle,
        alignment: hz * 4 + vt,
    }
}

/// The entities of block `name` (a dimension's drawing) as they are.
fn explode(
    name: &str,
    m: Affine2,
    blocks: &HashMap<String, &dxf::Block>,
    depth: usize,
    layer: &str,
    out: &mut Vec<Element>,
) {
    if depth > 8 {
        return;
    }
    if let Some(b) = blocks.get(name) {
        for be in &b.entities {
            read_entity(be, m, blocks, depth + 1, Some(layer), out);
        }
    }
}

/// A SOLID's corners in drawing order: CAD lists them first, second, fourth, third.
fn solid_ring(a: Point, b: Point, c: Point, d: Point) -> Vec<Point> {
    if c.approx_eq(d) {
        vec![a, b, c]
    } else {
        vec![a, b, d, c]
    }
}

/// The lines of an MTEXT, its formatting codes removed.
fn mtext_lines(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('P') | Some('n') => out.push(String::new()),
                Some('~') => out.last_mut().expect("a line").push(' '),
                Some('\\') => out.last_mut().expect("a line").push('\\'),
                Some('{') => out.last_mut().expect("a line").push('{'),
                Some('}') => out.last_mut().expect("a line").push('}'),
                // A code with a value runs to ";" (font, height, colour, ...).
                Some(code) if "fFHhCcTtQqWwAaSp".contains(code) => {
                    for ch in chars.by_ref() {
                        if ch == ';' {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '{' | '}' => {}
            c => out.last_mut().expect("a line").push(c),
        }
    }
    out
}

/// Points along a B-spline of `degree` (de Boor), 16 per span; uniform knots when missing.
fn spline_points(degree: usize, ctrl: &[Point], knots: &[f64], weights: &[f64]) -> Vec<Point> {
    let n = ctrl.len();
    if n <= degree {
        return ctrl.to_vec();
    }
    let knots: Vec<f64> = if knots.len() == n + degree + 1 {
        knots.to_vec()
    } else {
        // Clamped uniform.
        (0..n + degree + 1)
            .map(|i| i.saturating_sub(degree).min(n - degree) as f64)
            .collect()
    };
    let w = |i: usize| weights.get(i).copied().unwrap_or(1.0);
    let (t0, t1) = (knots[degree], knots[n]);
    let steps = 16 * (n - degree);
    (0..=steps)
        .map(|k| {
            let t = t0 + (t1 - t0) * k as f64 / steps as f64;
            // The span holding t.
            let mut s = degree;
            while s < n - 1 && knots[s + 1] <= t {
                s += 1;
            }
            // de Boor on homogeneous points.
            let mut d: Vec<(f64, f64, f64)> = (0..=degree)
                .map(|j| {
                    let i = j + s - degree;
                    (ctrl[i].x * w(i), ctrl[i].y * w(i), w(i))
                })
                .collect();
            for r in 1..=degree {
                for j in (r..=degree).rev() {
                    let i = j + s - degree;
                    let den = knots[i + degree + 1 - r] - knots[i];
                    let a = if den.abs() < 1e-12 {
                        0.0
                    } else {
                        (t - knots[i]) / den
                    };
                    d[j] = (
                        (1.0 - a) * d[j - 1].0 + a * d[j].0,
                        (1.0 - a) * d[j - 1].1 + a * d[j].1,
                        (1.0 - a) * d[j - 1].2 + a * d[j].2,
                    );
                }
            }
            let (x, y, wt) = d[degree];
            Point::new(x / wt, y / wt)
        })
        .collect()
}

/// A line between two points of a field.
pub type FieldLine = ((f64, f64), (f64, f64));

/// The NC-DXF file of one machining field (MFG-014, ADR-0126): the field's rectangle, the
/// `silhouettes` of what is mounted on it, drill and thread holes as circles and diameter
/// texts, and everything milled as closed polylines on the outline layer, each on its
/// scheme's layer and colour. `outline` reads a user outline by name; the outlines it does
/// not find are returned.
pub fn nc_field(
    field: &seized_core::machining::Field,
    s: &seized_core::machining::DxfScheme,
    silhouettes: &[FieldLine],
    outline: &mut seized_core::machining::OutlineResolver<'_>,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let (mut d, unresolved) = field_drawing(field, s, silhouettes, outline);
    Ok((file_in(&mut d, &s.code_page)?, unresolved))
}

fn field_drawing(
    field: &seized_core::machining::Field,
    s: &seized_core::machining::DxfScheme,
    silhouettes: &[FieldLine],
    outline: &mut seized_core::machining::OutlineResolver<'_>,
) -> (Drawing, Vec<String>) {
    use seized_core::drilling::DrillType;
    use seized_core::machining::{DxfLayer, contour};
    let maps = Maps::default();
    let mut w = Writer {
        d: Drawing::new(),
        maps: &maps,
        layer_names: HashMap::new(),
        line_types: Vec::new(),
        sink: None,
    };
    w.d.header.version = VERSIONS
        .iter()
        .find(|(n, _)| n.trim_start_matches('R') == s.version.trim().trim_start_matches('R'))
        .map_or(AcadVersion::R2013, |(_, v)| *v);
    w.d.header.default_drawing_units = Units::Millimeters;
    let on = |w: &mut Writer<'_>, l: &DxfLayer| -> Option<(String, u8)> {
        l.on.then(|| {
            let name = cad_name(&l.layer);
            w.layer(&name, l.color, true, true);
            (name, l.color)
        })
    };
    let n = |x: f64| {
        let t = format!("{x:.2}");
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let centre = (
        HorizontalTextJustification::Center,
        VerticalTextJustification::Middle,
    );
    if let Some((layer, color)) = on(&mut w, &s.field) {
        let (fw, fh) = field.size;
        let ring = [pt(0.0, 0.0), pt(fw, 0.0), pt(fw, fh), pt(0.0, fh)];
        w.polyline(&ring, &[], true, &layer, color, None);
    }
    if !silhouettes.is_empty()
        && let Some((layer, color)) = on(&mut w, &s.silhouettes)
    {
        for (a, b) in silhouettes {
            let line = de::Line::new(dp(pt(a.0, a.1)), dp(pt(b.0, b.1)));
            w.add(EntityType::Line(line), &layer, color, None);
        }
    }
    let mut unresolved = Vec::new();
    for f in &field.features {
        let c = &f.cutout;
        let at = pt(c.at.0, c.at.1);
        let round = match c.kind {
            DrillType::Drill if !s.as_outline(c) => Some((
                c.dimensions[0],
                &s.hole_circle,
                &s.hole_text,
                &s.hole_prefix,
            )),
            DrillType::Thread => Some((
                s.thread_size(c),
                &s.thread_circle,
                &s.thread_text,
                &s.thread_prefix,
            )),
            _ => None,
        };
        if let Some((d, circle, text, prefix)) = round {
            if let Some((layer, color)) = on(&mut w, circle) {
                w.add(
                    EntityType::Circle(de::Circle::new(dp(at), d / 2.0)),
                    &layer,
                    color,
                    None,
                );
            }
            if let Some((layer, color)) = on(&mut w, text) {
                let height = (d / 4.0).clamp(1.0, 2.5);
                w.text(
                    &format!("{prefix}{}", n(d)),
                    at,
                    height,
                    0.0,
                    centre,
                    "",
                    &layer,
                    color,
                );
            }
            continue;
        }
        let Some((layer, color)) = on(&mut w, &s.outlines) else {
            continue;
        };
        let resolved = if c.kind == DrillType::Outline {
            outline(&c.outline)
        } else {
            None
        };
        match contour(c, f.mirrored, resolved.as_ref()) {
            Some(v) => {
                let points: Vec<Point> = v.iter().map(|(x, y, _)| pt(*x, *y)).collect();
                let bulges: Vec<f64> = v.iter().map(|(_, _, b)| *b).collect();
                w.polyline(&points, &bulges, true, &layer, color, None);
            }
            None => unresolved.push(c.outline.clone()),
        }
    }
    (w.d, unresolved)
}

/// The copper DXF of one unfold (MFG-033, ADR-0141): the rectangle on the outline layer,
/// the cut-outs as in NC-DXF, and the bending lines, dotted extents and notes on their
/// layers, each only when switched on.
pub fn copper_unfold(
    unfold: &seized_core::bending::Unfold,
    s: &seized_core::bending_export::CopperDxfScheme,
) -> Result<Vec<u8>, String> {
    use seized_core::machining::{DxfLayer, Feature, Field};
    // The rectangle and cut-outs through the NC-DXF writer: the unfold as a field.
    let field = Field {
        size: (unfold.length, unfold.width),
        features: unfold
            .cutouts
            .iter()
            .map(|c| Feature {
                cutout: c.clone(),
                item: None,
                mirrored: false,
            })
            .collect(),
        ..Field::default()
    };
    let (mut d, _) = field_drawing(&field, &s.dxf, &[], &mut |_| None);
    let layer = |d: &mut Drawing, l: &DxfLayer| -> Option<(String, u8)> {
        l.on.then(|| {
            let name = cad_name(&l.layer);
            if !d.layers().any(|x| x.name == name) {
                d.add_layer(DLayer {
                    name: name.clone(),
                    color: Color::from_index(l.color),
                    ..Default::default()
                });
            }
            (name, l.color)
        })
    };
    let add = |d: &mut Drawing, e: EntityType, (name, color): &(String, u8)| {
        let mut e = Entity::new(e);
        e.common.layer = name.clone();
        e.common.color = Color::from_index(*color);
        d.add_entity(e);
    };
    for b in &unfold.bends {
        if let Some(l) = layer(&mut d, &s.bend_lines) {
            add(
                &mut d,
                EntityType::Line(de::Line::new(dp(pt(b.at, 0.0)), dp(pt(b.at, unfold.width)))),
                &l,
            );
        }
        if let Some(l) = layer(&mut d, &s.bend_extents) {
            for x in [b.extents.0, b.extents.1] {
                add(
                    &mut d,
                    EntityType::Line(de::Line::new(dp(pt(x, 0.0)), dp(pt(x, unfold.width)))),
                    &l,
                );
            }
        }
        if let Some(l) = layer(&mut d, &s.bend_notes) {
            let t = de::Text {
                location: dp(pt(b.at, unfold.width + 2.0)),
                second_alignment_point: dp(pt(b.at, unfold.width + 2.0)),
                text_height: 2.5,
                value: b.note.clone(),
                rotation: 90.0,
                relative_x_scale_factor: 1.0,
                ..Default::default()
            };
            add(&mut d, EntityType::Text(t), &l);
        }
    }
    file_in(&mut d, &s.dxf.code_page)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{SceneOptions, content_of, frame_view};
    use seized_core::object::{Document, Object};
    use seized_core::page::{PageRef, PageStructure};
    use seized_core::props::class;
    use seized_core::value::{DisplayFormat, Lang, MlText, Value};
    use seized_geom::pt;

    #[test]
    fn pages_become_cad_entities_with_mapped_layers_colours_and_line_types() {
        // PAGE-035: a layer mapped to "SYM" is written as SYM; PAGE-036: black mapped to 250;
        // PAGE-038: dashed lines carry the mapped line type name.
        let mut doc = Document::new();
        let page = Object::new(class::PAGE);
        let id = page.id;
        doc.insert(page);
        let shapes = vec![
            Shape::Line {
                a: pt(10.0, 10.0),
                b: pt(100.0, 10.0),
            },
            Shape::Circle {
                center: pt(50.0, 50.0),
                radius: 10.0,
            },
            Shape::rect(pt(120.0, 20.0), pt(160.0, 60.0)),
        ];
        let mut ids = Vec::new();
        for s in shapes {
            let (eid, c) = seized_core::graphics::new_element(id, s);
            ids.push(eid);
            if let seized_core::command::Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        // The line dashed.
        doc.get_mut(ids[0]).unwrap().props.insert_raw(
            seized_core::format::LINE_TYPE_KEY,
            0,
            Value::Int(1),
        );
        let (_, t) = seized_core::text::new_text(
            id,
            pt(20.0, 150.0),
            [(
                seized_core::text::CONTENT_KEY,
                Value::MlText(MlText::single(Lang::new("en"), "Pump P1")),
            )],
        );
        if let seized_core::command::Change::Insert(o) = t {
            doc.insert(o);
        }
        let settings = seized_core::settings::Settings::new(
            seized_core::settings::SettingsRegistry::standard(),
        );
        let lang = Lang::new("en");
        let display = DisplayFormat::from_settings(&settings, lang.clone());
        let content = content_of(
            &doc,
            id,
            &SceneOptions {
                settings: &settings,
                languages: &seized_core::translation::Display::single(lang.clone()),
                project: None,
                display: &display,
                show_invisible: false,
                empty_text: None,
                edit_background: false,
            },
        )
        .unwrap();
        let frame = frame_view(
            &doc,
            &PageRef(doc.get(id).unwrap()),
            &PageStructure::default(),
            None,
            &display,
            None,
            &|c| c.to_string(),
        );
        let layers: Vec<LayerInfo> = seized_core::layers::Layers::of(&doc)
            .iter()
            .map(|l| LayerInfo {
                id: l.id,
                name: l.name.clone(),
                color: l.color,
                visible: l.visible,
                print: l.print,
            })
            .collect();
        let graphics_layer = layers
            .iter()
            .find(|l| l.id == content.items[0].layer)
            .unwrap()
            .name
            .clone();
        let mut maps = Maps::default();
        maps.layers.insert(graphics_layer, "SYM".into());
        maps.colors.insert(content.items[0].format.color, 250);
        maps.line_types.insert("dashed".into(), "HIDDEN".into());
        let page = ExportPage {
            content: &content,
            frame: Some(&frame),
            layers: &layers,
            fonts: HashMap::new(),
            blocks: HashMap::new(),
            symbols: HashMap::new(),
            invisible_attributes: false,
            frame_block: false,
        };
        let bytes = export(&page, AcadVersion::R2018, &maps, &mut |_| None).unwrap();
        let d = Drawing::load(&mut bytes.as_slice()).unwrap();
        assert_eq!(d.header.default_drawing_units, Units::Millimeters);
        let mine: Vec<&Entity> = d.entities().filter(|e| e.common.layer == "SYM").collect();
        let kinds: Vec<&str> = mine
            .iter()
            .map(|e| match e.specific {
                EntityType::Line(_) => "line",
                EntityType::Circle(_) => "circle",
                EntityType::LwPolyline(_) => "polyline",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["line", "circle", "polyline"], "on the mapped layer");
        assert_eq!(mine[0].common.color.index(), Some(250));
        assert_eq!(mine[0].common.line_type_name, "HIDDEN");
        assert!(d.line_types().any(|t| t.name == "HIDDEN"), "defined");
        assert!(d.layers().any(|l| l.name == "SYM"));
        let texts: Vec<String> = d
            .entities()
            .filter_map(|e| match &e.specific {
                EntityType::Text(t) => Some(t.value.clone()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"Pump P1".to_string()), "{texts:?}");
        assert!(
            d.entities().any(|e| e.common.layer == FRAME_LAYER),
            "the frame"
        );
    }

    #[test]
    fn drawings_read_back_with_blocks_and_texts() {
        // PAGE-029: a drawing's lines, circles, polylines and texts come back, blocks and
        // their layer-0 entities on the inserting layer, MTEXT without its codes.
        let mut d = Drawing::new();
        d.header.version = AcadVersion::R2018;
        let mut line = Entity::new(EntityType::Line(de::Line::new(
            DPoint::new(0.0, 0.0, 0.0),
            DPoint::new(100.0, 0.0, 0.0),
        )));
        line.common.layer = "WALLS".into();
        d.add_entity(line);
        let mut text = de::Text {
            location: DPoint::new(10.0, 20.0, 0.0),
            second_alignment_point: DPoint::new(50.0, 20.0, 0.0),
            text_height: 3.5,
            value: "Pump".into(),
            horizontal_text_justification: HorizontalTextJustification::Center,
            vertical_text_justification: VerticalTextJustification::Top,
            ..Default::default()
        };
        text.rotation = 90.0;
        d.add_entity(Entity::new(EntityType::Text(text)));
        let mtext = de::MText {
            insertion_point: DPoint::new(0.0, 50.0, 0.0),
            initial_text_height: 2.5,
            text: "{\\fArial|b0;Motor}\\PM1".into(),
            ..Default::default()
        };
        d.add_entity(Entity::new(EntityType::MText(mtext)));
        // A block of a circle on layer 0, inserted turned and moved on layer SYM.
        let mut block = dxf::Block {
            name: "VALVE".into(),
            base_point: DPoint::new(5.0, 0.0, 0.0),
            ..Default::default()
        };
        block
            .entities
            .push(Entity::new(EntityType::Circle(de::Circle::new(
                DPoint::new(10.0, 0.0, 0.0),
                2.0,
            ))));
        d.add_block(block);
        let mut ins = de::Insert {
            name: "VALVE".into(),
            location: DPoint::new(200.0, 100.0, 0.0),
            rotation: 90.0,
            ..Default::default()
        };
        ins.x_scale_factor = 1.0;
        ins.y_scale_factor = 1.0;
        let mut ie = Entity::new(EntityType::Insert(ins));
        ie.common.layer = "SYM".into();
        d.add_entity(ie);
        let mut bytes = Vec::new();
        d.save(&mut bytes).unwrap();

        let got = import(&bytes).unwrap();
        let lines: Vec<&Element> = got
            .elements
            .iter()
            .filter(|e| matches!(e.drawn, Drawn::Shape(Shape::Line { .. })))
            .collect();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].layer, "WALLS");
        let circle = got
            .elements
            .iter()
            .find_map(|e| match &e.drawn {
                Drawn::Shape(Shape::Circle { center, radius }) => Some((e, *center, *radius)),
                _ => None,
            })
            .expect("the block's circle");
        assert_eq!(
            circle.0.layer, "SYM",
            "layer 0 entities take the insert's layer"
        );
        // (10, 0) less the base point (5, 0), turned 90 degrees, at (200, 100).
        assert!(
            circle.1.approx_eq(Point::new(200.0, 105.0)),
            "{:?}",
            circle.1
        );
        assert!((circle.2 - 2.0).abs() < 1e-9);
        let texts: Vec<(String, Point, i64, f64)> = got
            .elements
            .iter()
            .filter_map(|e| match &e.drawn {
                Drawn::Text {
                    value,
                    at,
                    alignment,
                    angle,
                    ..
                } => Some((value.clone(), *at, *alignment, *angle)),
                _ => None,
            })
            .collect();
        assert_eq!(texts[0].0, "Pump");
        assert!(
            texts[0].1.approx_eq(Point::new(50.0, 20.0)),
            "the alignment point"
        );
        assert_eq!(texts[0].2, 7, "upper centre");
        assert_eq!(texts[0].3, 90.0);
        assert_eq!(texts[1].0, "Motor");
        assert_eq!(texts[2].0, "M1", "\\P starts a line");
        let (lo, hi) = got.bounds().unwrap();
        assert!(lo.x <= 0.0 && hi.x >= 200.0);
    }

    #[test]
    fn splines_follow_their_control_points() {
        // A clamped cubic with four control points is a Bezier: it starts and ends on them.
        let ctrl = [
            Point::new(0.0, 0.0),
            Point::new(0.0, 10.0),
            Point::new(10.0, 10.0),
            Point::new(10.0, 0.0),
        ];
        let pts = spline_points(3, &ctrl, &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], &[]);
        assert!(pts[0].approx_eq(ctrl[0]) && pts.last().unwrap().approx_eq(ctrl[3]));
        let mid = pts[pts.len() / 2];
        assert!(
            (mid.x - 5.0).abs() < 1e-9 && (mid.y - 7.5).abs() < 1e-9,
            "{mid:?}"
        );
    }

    #[test]
    fn colours_convert_to_the_nearest_cad_colour() {
        assert_eq!(nearest_aci([255, 0, 0]), 1);
        assert_eq!(nearest_aci([0, 0, 255]), 5);
        assert_eq!(
            nearest_aci([0, 0, 0]),
            7,
            "black (or white on dark CAD screens)"
        );
        assert_eq!(aci_rgb(10), [255, 0, 0]);
        assert_eq!(nearest_aci([128, 128, 128]), 8);
    }

    #[test]
    fn limits_come_from_all_coordinates_or_the_largest_element() {
        // PAGE-034: a stray element far off widens the coordinates' limits, not the
        // largest element's.
        let element = |s: Shape| Element {
            drawn: Drawn::Shape(s),
            layer: "0".into(),
            color: None,
            line_type: String::new(),
            weight: None,
        };
        let d = Imported {
            elements: vec![
                element(Shape::rect(Point::new(0.0, 0.0), Point::new(400.0, 280.0))),
                element(Shape::Line {
                    a: Point::new(10.0, 10.0),
                    b: Point::new(50.0, 50.0),
                }),
                element(Shape::Point {
                    at: Point::new(9000.0, 9000.0),
                }),
            ],
            ..Default::default()
        };
        assert_eq!(d.bounds().unwrap().1, Point::new(9000.0, 9000.0));
        assert_eq!(
            d.largest().unwrap(),
            (Point::new(0.0, 0.0), Point::new(400.0, 280.0))
        );
    }

    #[test]
    fn elliptical_arcs_are_written_as_cad_ellipses_from_start_to_end() {
        // GED-015 with T2.26: DXF runs the parameter counter-clockwise along the major axis.
        use seized_geom::EllipseSpan;
        for e in [
            EllipseSpan {
                center: Point::new(5.0, 5.0),
                rx: 20.0,
                ry: 8.0,
                angle: 30.0,
                start: 20.0,
                sweep: 120.0,
            },
            EllipseSpan {
                center: Point::new(0.0, 0.0),
                rx: 6.0,
                ry: 15.0,
                angle: 0.0,
                start: 200.0,
                sweep: -90.0,
            },
        ] {
            let d = ellipse(&e);
            let major = Point::new(d.major_axis.x, d.major_axis.y);
            let minor = Point::new(-major.y, major.x) * d.minor_axis_ratio;
            let at = |t: f64| e.center + major * t.cos() + minor * t.sin();
            let (a, b) = (at(d.start_parameter), at(d.end_parameter));
            let (s, f) = (e.start_point(), e.end_point());
            assert!(
                (a.approx_eq(s) && b.approx_eq(f)) || (a.approx_eq(f) && b.approx_eq(s)),
                "{e:?}: {a:?} {b:?}"
            );
            let mid = at((d.start_parameter + d.end_parameter) / 2.0);
            assert!(mid.approx_eq(e.point_at(e.start + e.sweep / 2.0)), "{e:?}");
        }
    }

    #[test]
    fn imported_layers_colours_and_line_types_map_back_through_the_scheme() {
        let mut m = Maps::default();
        m.layers.insert("Outline".into(), "Outlines".into());
        m.colors.insert(5, 3);
        m.line_types.insert("dashed".into(), "MyDash".into());
        assert_eq!(m.internal_layer("OUTLINES"), Some("Outline"));
        assert_eq!(m.internal_layer("Walls"), None);
        assert_eq!(m.internal_color(3), 5, "the scheme's colour");
        assert_eq!(m.internal_color(7), seized_core::color::INK);
        let red =
            seized_core::color::rgb(m.internal_color(1), seized_core::color::Background::White);
        assert!(red[0] > 150 && red[1] < 80 && red[2] < 80, "{red:?}");
        assert_eq!(m.internal_line_type("mydash"), Some(LineType::Dashed));
        assert_eq!(
            m.internal_line_type(default_line_type(LineType::Dotted)),
            Some(LineType::Dotted),
            "an unmapped type by its default name"
        );
        assert_eq!(m.internal_line_type("BYLAYER"), None);
    }
}

#[cfg(test)]
mod symbol_block_tests {
    use super::*;
    use crate::scene::{SceneOptions, content_of, frame_view};
    use seized_core::command::Change;
    use seized_core::object::{Document, Object};
    use seized_core::page::{PageRef, PageStructure};
    use seized_core::props::class;
    use seized_core::symbol_starter;
    use seized_core::value::{DisplayFormat, Lang};

    /// A project with the starter library and a page holding a coil at (100, 100).
    fn coil() -> (Document, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        doc.insert(root);
        let lib = symbol_starter::library();
        let (_, c) = seized_core::project_symbols::add(&doc, root_id, &lib).unwrap();
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        for ch in c.into_iter().chain([Change::Insert(page)]) {
            if let Change::Insert(o) = ch {
                doc.insert(o);
            }
        }
        let s = seized_core::component::symbol(&doc, symbol_starter::NAME, 1).unwrap();
        let (f, changes) = seized_core::component::place(
            &doc,
            page_id,
            symbol_starter::NAME,
            &s,
            seized_core::symbol::VariantName::A,
            Point::new(100.0, 100.0),
            &Default::default(),
        )
        .unwrap();
        for c in changes {
            if let Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        (doc, page_id, f)
    }

    /// The page written with `maps`, the coil as a block when `blocks`.
    fn write(blocks: bool, invisible: bool, maps: &Maps, version: AcadVersion) -> Drawing {
        let bytes = file(blocks, invisible, maps, version);
        Drawing::load(&mut bytes.as_slice()).unwrap()
    }

    fn file(blocks: bool, invisible: bool, maps: &Maps, version: AcadVersion) -> Vec<u8> {
        file_with(blocks, invisible, maps, version, false)
    }

    fn file_with(
        blocks: bool,
        invisible: bool,
        maps: &Maps,
        version: AcadVersion,
        frame_block: bool,
    ) -> Vec<u8> {
        let (doc, page, f) = coil();
        let settings = seized_core::settings::Settings::new(
            seized_core::settings::SettingsRegistry::standard(),
        );
        let lang = Lang::new("en");
        let display = DisplayFormat::from_settings(&settings, lang.clone());
        let content = content_of(
            &doc,
            page,
            &SceneOptions {
                settings: &settings,
                languages: &seized_core::translation::Display::single(lang.clone()),
                project: None,
                display: &display,
                show_invisible: false,
                empty_text: None,
                edit_background: false,
            },
        )
        .unwrap();
        let frame = frame_view(
            &doc,
            &PageRef(doc.get(page).unwrap()),
            &PageStructure::default(),
            None,
            &display,
            None,
            &|c| c.to_string(),
        );
        let layers: Vec<LayerInfo> = seized_core::layers::Layers::of(&doc)
            .iter()
            .map(|l| LayerInfo {
                id: l.id,
                name: l.name.clone(),
                color: l.color,
                visible: l.visible,
                print: l.print,
            })
            .collect();
        let ctx = seized_core::derived::Context::new(&doc, &settings, display.clone());
        let symbols = if blocks {
            let b = symbol_block(&ctx, doc.get(f).unwrap(), maps, &|d| d.name.clone()).unwrap();
            HashMap::from([(f, b)])
        } else {
            HashMap::new()
        };
        let page = ExportPage {
            content: &content,
            frame: Some(&frame),
            layers: &layers,
            fonts: HashMap::new(),
            blocks: HashMap::new(),
            symbols,
            invisible_attributes: invisible,
            frame_block,
        };
        export(&page, version, maps, &mut |_| None).unwrap()
    }

    #[test]
    fn the_plot_frame_can_be_one_block_of_its_name() {
        // PAGE-039: "block for plot frames" puts the frame into one block, inserted once.
        let maps = Maps::default();
        let plain =
            Drawing::load(&mut file_with(false, true, &maps, AcadVersion::R2018, false).as_slice())
                .unwrap();
        assert!(inserts(&plain).is_empty());
        let d =
            Drawing::load(&mut file_with(false, true, &maps, AcadVersion::R2018, true).as_slice())
                .unwrap();
        let ins = inserts(&d);
        assert_eq!(ins.len(), 1);
        let block = d.blocks().find(|b| b.name == ins[0].name).unwrap();
        assert!(block.name.starts_with("A3"), "{}", block.name);
        assert!(
            block.entities.len() > 10,
            "border, designations and title block"
        );
        assert!(
            d.entities().count() < plain.entities().count(),
            "the frame left the top level"
        );
    }

    fn inserts(d: &Drawing) -> Vec<&de::Insert> {
        d.entities()
            .filter_map(|e| match &e.specific {
                EntityType::Insert(i) => Some(i),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn without_symbol_blocks_no_block_references_are_written() {
        // PAGE-039 acceptance: with "block per symbol" off, no block references appear.
        let d = write(false, true, &Maps::default(), AcadVersion::R2018);
        assert!(inserts(&d).is_empty());
        assert!(
            d.entities()
                .any(|e| matches!(e.specific, EntityType::Line(_))),
            "the coil as plain graphics"
        );
    }

    #[test]
    fn symbols_become_blocks_with_their_properties_as_named_attributes() {
        // PAGE-040 acceptance: designation TAG for the device tag; the attribute is named TAG.
        let mut maps = Maps::default();
        maps.attributes.insert(
            (SYMBOL_ELEMENT.into(), symbol_starter::DT_KEY.into()),
            ("Tag".into(), "Device tag?".into()),
        );
        for version in [AcadVersion::R12, AcadVersion::R2018] {
            let d = write(true, true, &maps, version);
            let ins = inserts(&d);
            assert_eq!(ins.len(), 1, "{version:?}");
            let ins = ins[0];
            assert!(ins.name.starts_with(symbol_starter::NAME), "{}", ins.name);
            assert!(ins.location.x == 100.0 && ins.location.y == 100.0);
            let tag = ins
                .attributes()
                .find(|a| a.attribute_tag == "TAG")
                .expect("the device tag as TAG");
            assert!(!tag.is_invisible(), "placed, so visible");
            assert!(tag.value.contains("K"), "{}", tag.value);
            // Every other property too, invisible, named by default.
            let lib = ins
                .attributes()
                .find(|a| a.attribute_tag == "SYMBOL_LIBRARY")
                .expect("not placed, written invisible");
            assert!(lib.is_invisible());
            assert_eq!(lib.value, symbol_starter::NAME);
            // The block: based at the insertion point, the graphics and the definitions.
            let block = d.blocks().find(|b| b.name == ins.name).expect("defined");
            assert!(block.base_point.x == 100.0 && block.base_point.y == 100.0);
            assert!(
                block
                    .entities
                    .iter()
                    .any(|e| matches!(e.specific, EntityType::Line(_) | EntityType::LwPolyline(_))),
                "the symbol graphics"
            );
            let def = block
                .entities
                .iter()
                .find_map(|e| match &e.specific {
                    EntityType::AttributeDefinition(a) if a.text_tag == "TAG" => Some(a),
                    _ => None,
                })
                .expect("its definition");
            assert_eq!(def.prompt, "Device tag?");
            // The placed text is the attribute, not a text besides it.
            assert!(
                !d.entities()
                    .any(|e| matches!(&e.specific, EntityType::Text(t) if t.value == tag.value)),
                "{version:?}"
            );
        }
    }

    #[test]
    fn invisible_attributes_can_be_left_out_and_blocks_read_back() {
        let d = write(true, false, &Maps::default(), AcadVersion::R2018);
        let ins = inserts(&d);
        assert!(
            ins[0].attributes().all(|a| !a.is_invisible()),
            "only placed properties"
        );
        let dt = ins[0]
            .attributes()
            .find(|a| a.attribute_tag == attribute_tag(symbol_starter::DT_KEY))
            .expect("the device tag by its default name")
            .value
            .clone();
        // PAGE-027: re-imported, the block's graphics and its visible attributes come back
        // as graphics and texts.
        let got = import(&file(true, false, &Maps::default(), AcadVersion::R2018)).unwrap();
        assert!(
            got.elements
                .iter()
                .any(|e| matches!(&e.drawn, Drawn::Text { value, .. } if *value == dt))
        );
        assert!(
            got.elements
                .iter()
                .any(|e| matches!(e.drawn, Drawn::Shape(_)))
        );
    }

    #[test]
    fn written_attributes_are_single_line_and_handles_unique() {
        // ADR-0035: the crate's multi-line attribute records, its empty MTEXT entities, the
        // ENDBLK handles it shares with BLOCK, the SEQEND handles it leaves at 0, the table
        // heads without handles, the transparency 0 and the subclass markers in R12 are
        // repaired.
        for version in [AcadVersion::R12, AcadVersion::R2000, AcadVersion::R2018] {
            let bytes = file(true, true, &Maps::default(), version);
            let text = String::from_utf8(bytes).unwrap();
            let pairs: Vec<(&str, &str)> = text
                .lines()
                .collect::<Vec<_>>()
                .chunks(2)
                .map(|p| (p[0].trim(), p[1]))
                .collect();
            assert!(!pairs.contains(&("100", "AcDbXrecord")), "{version:?}");
            assert!(!pairs.contains(&("0", "MTEXT")), "{version:?}");
            assert!(
                !pairs.iter().any(|p| p.0 == "440" && p.1.trim() == "0"),
                "{version:?}"
            );
            if version == AcadVersion::R12 {
                assert!(!pairs.iter().any(|p| p.0 == "100"), "no subclass markers");
            } else {
                // Every table head has a handle.
                for (k, p) in pairs.iter().enumerate() {
                    if *p == ("0", "TABLE") {
                        assert_eq!(pairs[k + 2].0, "5", "{version:?}: {:?}", pairs[k + 1]);
                    }
                }
            }
            let at_seed = pairs.iter().position(|p| *p == ("9", "$HANDSEED")).unwrap() + 1;
            let seed = u64::from_str_radix(pairs[at_seed].1.trim(), 16).unwrap();
            let mut handles: Vec<&str> = pairs
                .iter()
                .enumerate()
                .filter(|(k, p)| p.0 == "5" && *k != at_seed)
                .map(|(_, p)| p.1)
                .collect();
            assert!(!handles.iter().any(|h| h.trim() == "0"), "{version:?}");
            let all = handles.len();
            handles.sort_unstable();
            handles.dedup();
            assert_eq!(handles.len(), all, "{version:?}: unique handles");
            // The handle seed lies past every handle.
            let max = handles
                .iter()
                .map(|h| u64::from_str_radix(h, 16).unwrap())
                .max();
            assert!(max < Some(seed), "{version:?}: {max:X?} {seed:X}");
            // Every attribute reads back.
            let d = Drawing::load(&mut text.as_bytes()).unwrap();
            // Every property with a value, derived ones included (the placement, EDT-010; the
            // parts of its device tag, T14.2): as many as the block defines.
            let written = inserts(&d)[0].attributes().count();
            let defined = d
                .blocks()
                .flat_map(|b| &b.entities)
                .filter(|e| matches!(e.specific, EntityType::AttributeDefinition(_)))
                .count();
            assert_eq!(written, defined, "{version:?}");
            assert!(written > 11, "{version:?}: {written}");
        }
    }

    #[test]
    fn r12_keeps_polylines() {
        // PAGE-027: R12 has no light-weight polyline; the coil's rectangle is written as a
        // POLYLINE there and reads back.
        let bytes = file(false, false, &Maps::default(), AcadVersion::R12);
        let d = Drawing::load(&mut bytes.as_slice()).unwrap();
        let poly = d
            .entities()
            .find_map(|e| match &e.specific {
                EntityType::Polyline(p) => Some(p),
                _ => None,
            })
            .expect("a polyline");
        assert!(poly.is_closed());
        assert_eq!(poly.vertices().count(), 4);
        let got = import(&bytes).unwrap();
        assert!(got.elements.iter().any(|e| matches!(
            &e.drawn,
            Drawn::Shape(s) if s.is_closed()
        )));
    }

    #[test]
    fn attribute_names_are_cad_tags() {
        let mut maps = Maps::default();
        maps.attributes.insert(
            ("function".into(), "x".into()),
            ("my tag".into(), String::new()),
        );
        assert_eq!(
            maps.attribute("function", "x", 0, "X"),
            ("MY_TAG".into(), "X".into())
        );
        assert_eq!(
            maps.attribute("function", "point_designation", 2, "P"),
            ("POINT_DESIGNATION_2".into(), "P".into())
        );
    }
}

#[cfg(test)]
mod nc_tests {
    use super::*;
    use seized_core::drilling::{Cutout, DrillType, Subtype};
    use seized_core::machining::{DxfScheme, Feature, Field, HoleMode};

    #[test]
    fn an_image_definition_has_the_codes_readers_ask_for() {
        // What tools/validate found with ezdxf: "Missing required y coordinate".
        let maps = Maps::default();
        let mut w = Writer {
            d: Drawing::new(),
            maps: &maps,
            layer_names: HashMap::new(),
            line_types: Vec::new(),
            sink: None,
        };
        w.d.header.version = AcadVersion::R2018;
        let frame = Shape::rect(pt(0.0, 0.0), pt(40.0, 20.0));
        w.image(&frame, "logo.png", (4, 2), "0");
        let text = String::from_utf8(file_of(&w.d).unwrap()).unwrap();
        let (_, definition) = text.split_once("AcDbRasterImageDef").unwrap();
        let codes: Vec<&str> = definition
            .lines()
            .skip(1)
            .step_by(2)
            .map(str::trim)
            .take_while(|code| *code != "0")
            .collect();
        assert_eq!(codes, ["90", "1", "10", "20", "11", "21", "280", "281"]);
        // The objects start with the root dictionary; it leads to the image.
        let (_, objects) = text.split_once("OBJECTS").unwrap();
        let values: Vec<&str> = objects.lines().map(str::trim).skip(1).collect();
        let handle = |of: &str| {
            let k = values.iter().rposition(|v| *v == of).unwrap();
            values[k + 2]
        };
        assert_eq!(values[1], "DICTIONARY");
        let list = values.iter().position(|v| *v == "ACAD_IMAGE_DICT").unwrap();
        assert_eq!(values[list + 2], handle("DICTIONARY"));
        let image = values.iter().position(|v| *v == "Image 1").unwrap();
        assert_eq!(values[image + 2], handle("IMAGEDEF"));
    }

    #[test]
    fn a_field_names_its_code_page_and_shows_what_is_mounted() {
        // MFG-014: the code page of the texts, and item silhouettes on a layer of their own.
        let hole = Feature {
            cutout: Cutout {
                kind: DrillType::Drill,
                subtype: Subtype::Square,
                at: (50.0, 50.0),
                angle: 0.0,
                dimensions: [8.0, 0.0, 0.0],
                outline: String::new(),
                always: false,
            },
            item: None,
            mirrored: false,
        };
        let field = Field {
            size: (300.0, 100.0),
            features: vec![hole],
            ..Field::default()
        };
        let mut s = DxfScheme {
            version: "2000".into(),
            hole_prefix: "\u{41e}\u{e4}".into(),
            ..DxfScheme::default()
        };
        let lines = [((10.0, 10.0), (60.0, 10.0))];
        let write = |s: &DxfScheme| nc_field(&field, s, &lines, &mut |_| None).unwrap().0;
        let has = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        // Western Europe has the umlaut, not the Cyrillic letter.
        let west = write(&s);
        assert!(has(&west, b"ANSI_1252"));
        assert!(has(&west, b"\\U+041E\xe48"));
        s.code_page = "ANSI_1251".into();
        let east = write(&s);
        assert!(has(&east, b"ANSI_1251"));
        assert!(has(&east, b"\xce\\U+00E48"));
        let read = Drawing::load_with_encoding(
            &mut std::io::Cursor::new(&east),
            encoding_rs::WINDOWS_1251,
        )
        .unwrap();
        let text = read.entities().find_map(|e| match &e.specific {
            EntityType::Text(t) => Some(t.value.clone()),
            _ => None,
        });
        assert_eq!(text.as_deref(), Some("\u{41e}\\U+00E48"));
        // From 2007 on the file is UTF-8.
        s.version = "2013".into();
        assert!(has(&write(&s), "\u{41e}\u{e4}8".as_bytes()));
        s.code_page = "437".into();
        assert!(nc_field(&field, &s, &[], &mut |_| None).is_err());
        s.code_page = "ANSI_1252".into();
        let count = |s: &DxfScheme| {
            let d = Drawing::load(&mut std::io::Cursor::new(write(s))).unwrap();
            let line = |e: &&Entity| e.common.layer == "NC_SILHOUETTE";
            d.entities().filter(line).count()
        };
        assert_eq!(count(&s), 0);
        s.silhouettes.on = true;
        assert_eq!(count(&s), 1);
    }

    #[test]
    fn small_holes_as_holes_and_large_as_outlines() {
        // MFG-014 AC: "small as hole, large as outline" with limit 20 mm: a 25 mm hole is an
        // outline, a 10 mm hole a circle with its text.
        let hole = |x, d| Feature {
            cutout: Cutout {
                kind: DrillType::Drill,
                subtype: Subtype::Square,
                at: (x, 50.0),
                angle: 0.0,
                dimensions: [d, 0.0, 0.0],
                outline: String::new(),
                always: false,
            },
            item: None,
            mirrored: false,
        };
        let field = Field {
            item: ObjectId::new(),
            surface: None,
            label: "MP1".into(),
            size: (300.0, 100.0),
            features: vec![hole(50.0, 25.0), hole(150.0, 10.0)],
            ..Field::default()
        };
        let s = DxfScheme {
            hole_mode: HoleMode::SmallAsHole(20.0),
            ..DxfScheme::default()
        };
        let (bytes, unresolved) = nc_field(&field, &s, &[], &mut |_| None).unwrap();
        assert!(unresolved.is_empty());
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("\n440\r\n"), "repaired like every DXF file");
        let d = Drawing::load(&mut std::io::Cursor::new(&bytes)).unwrap();
        let circles: Vec<(f64, f64, String)> = d
            .entities()
            .filter_map(|e| match &e.specific {
                EntityType::Circle(c) => Some((c.center.x, c.radius, e.common.layer.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(circles, [(150.0, 5.0, "NC_DRILL".to_string())]);
        let texts: Vec<String> = d
            .entities()
            .filter_map(|e| match &e.specific {
                EntityType::Text(t) => Some(t.value.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["D10"]);
        let outlines: Vec<(usize, String)> = d
            .entities()
            .filter_map(|e| match &e.specific {
                EntityType::LwPolyline(p) => Some((p.vertices.len(), e.common.layer.clone())),
                _ => None,
            })
            .collect();
        // The field's rectangle and the 25 mm hole's two half circles.
        assert!(
            outlines.contains(&(2, "NC_OUTLINE".to_string())),
            "{outlines:?}"
        );
        assert!(
            outlines.contains(&(4, "NC_ITEMS".to_string())),
            "{outlines:?}"
        );
    }
}

#[cfg(test)]
mod copper_tests {
    use super::*;
    use seized_core::bending::{Unfold, UnfoldBend};
    use seized_core::bending_export::CopperDxfScheme;

    #[test]
    fn without_bending_notes_the_dxf_has_no_text() {
        // MFG-033 AC.
        let u = Unfold {
            length: 480.0,
            width: 30.0,
            bends: vec![UnfoldBend {
                at: 200.0,
                extents: (190.0, 210.0),
                note: "UP 90° R10".into(),
                angle: 90.0,
                radius: 10.0,
                edgewise: false,
            }],
            cutouts: Vec::new(),
        };
        let texts = |s: &CopperDxfScheme| {
            let bytes = copper_unfold(&u, s).unwrap();
            let d = Drawing::load(&mut std::io::Cursor::new(bytes)).unwrap();
            let t = d
                .entities()
                .filter(|e| matches!(e.specific, EntityType::Text(_)))
                .count();
            let lines = d
                .entities()
                .filter(|e| matches!(e.specific, EntityType::Line(_)))
                .count();
            (t, lines)
        };
        let mut s = CopperDxfScheme::default();
        assert_eq!(texts(&s), (1, 3));
        s.bend_notes.on = false;
        assert_eq!(texts(&s), (0, 3));
    }
}
