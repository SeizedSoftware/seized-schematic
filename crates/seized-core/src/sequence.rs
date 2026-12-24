//! Operational sequence sheets (T7.40, ADR-0116; spec GED-087, GED-089, GED-090): placing a
//! function *functionally*, as a group of its property texts and, for symbol-based
//! diagrams, its symbol's or macro's graphic, around an auxiliary function of representation
//! type functional that follows the function it shows; and the signs for drawing the
//! process.

use std::collections::BTreeSet;

use seized_geom::{Point, Shape, Transform, pt};

use crate::command::Change;
use crate::component::SymbolRef;
use crate::format::Choice;
use crate::function::{self, Function, Representation};
use crate::macro_graphic;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::settings::Settings;
use crate::symbol::{Placeholder, Symbol, SymbolLibrary, Variant, VariantName};
use crate::text::{self, Alignment, Special};
use crate::value::Value;

/// The library of the special symbol (GED-090): the delivered [`LIBRARY`], or one of the
/// project's.
pub const SYMBOL_LIBRARY_SETTING: &str = "project.sequence.symbol_library";
/// The special symbol's number in its library.
pub const SYMBOL_NUMBER_SETTING: &str = "project.sequence.symbol_number";
pub const SYMBOL_VARIANT_SETTING: &str = "project.sequence.symbol_variant";
pub const SYMBOL_GRAPHIC_SETTING: &str = "project.sequence.symbol_graphic";
pub const TARGET_WIDTH_SETTING: &str = "project.sequence.target_width";
pub const TARGET_HEIGHT_SETTING: &str = "project.sequence.target_height";
pub const POSITION_X_SETTING: &str = "project.sequence.position_x";
pub const POSITION_Y_SETTING: &str = "project.sequence.position_y";

/// The indexed function property the states are (GED-089): State 1 to 10.
pub const STATE_KEY: &str = "state";
/// The state a GRAFCET variable table shows as the variable (GED-089).
pub const VARIABLE_STATE: u16 = 10;
/// On a functional function: the function it shows, whose data it follows (GED-087).
pub const SOURCE_KEY: &str = "functional_source";
/// The texts sit this far below the row's insertion point: centred in a 6 mm row.
const ROW_MIDDLE: f64 = 3.0;

/// The delivered library of special symbols (GED-087): symbols without graphics whose
/// property placeholders say which texts functional placing places, and where.
pub const LIBRARY: &str = "Functional_Symbol";
/// Its symbols: for text-based and symbol-based functional diagrams, and for the variable
/// tables of GRAFCET.
pub const TEXT_BASED: u32 = 1;
pub const SYMBOL_BASED: u32 = 2;
pub const GRAFCET: u32 = 3;

/// The delivered special symbols (GED-087). Variants A and B place every text of the
/// symbol, C the device tag only, D the variable only (GED-089).
pub fn library() -> SymbolLibrary {
    use VariantName::*;
    let mut lib = SymbolLibrary::new(
        LIBRARY,
        "Special symbols for operational sequence sheets: which property texts functional placing places, and where",
    );
    lib.info.grid_mm = 3.0;
    let texts = |columns: &[(&str, u16, f64)]| Variant {
        texts: columns
            .iter()
            .map(|(property, slot, x)| Placeholder {
                property: property.to_string(),
                slot: *slot,
                at: pt(*x, -ROW_MIDDLE),
                align: Alignment::MiddleLeft.code(),
                angle: 0.0,
                rotated: None,
            })
            .collect(),
        ..Variant::default()
    };
    let (dt, text) = (text::DEVICE_TAG, function::FUNCTION_TEXT_KEY);
    for (number, name, columns) in [
        (
            TEXT_BASED,
            "Text-based functional diagram",
            vec![(dt, 0, 0.0), (text, 0, 24.0), (STATE_KEY, 1, 72.0)],
        ),
        (
            SYMBOL_BASED,
            "Symbol-based functional diagram",
            vec![(dt, 0, 0.0), (text, 0, 24.0)],
        ),
        (
            GRAFCET,
            "GRAFCET variable table",
            vec![
                (STATE_KEY, VARIABLE_STATE, 0.0),
                (dt, 0, 24.0),
                (text, 0, 48.0),
            ],
        ),
    ] {
        let all = texts(&columns);
        lib.insert(Symbol {
            number,
            name: name.into(),
            description: String::new(),
            function: None,
            point_descriptions: Vec::new(),
            default_variant: None,
            // Functional placing uses it; it is no component.
            prevent_placement: true,
            logic: Vec::new(),
            arrangements: Vec::new(),
            default_arrangements: Default::default(),
            block_formats: Vec::new(),
            connection: None,
            pct_type: None,
            topology: None,
            variants: [
                (A, all.clone()),
                (B, all),
                (C, texts(&[(dt, 0, 0.0)])),
                (D, texts(&[(STATE_KEY, VARIABLE_STATE, 0.0)])),
            ]
            .into_iter()
            .collect(),
        })
        .expect("the special symbols are valid");
    }
    lib
}

/// The project's functional placing settings (GED-090).
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// The special symbol: its library, number and variant.
    pub symbol: SymbolRef,
    pub symbol_graphic: bool,
    /// Target width and height of the graphic, mm; zero is no limit.
    pub target: (f64, f64),
    /// The graphic's offset from the insertion point.
    pub position: Point,
}

impl Placement {
    pub fn of(s: &Settings) -> Placement {
        Placement {
            symbol: SymbolRef {
                library: s.text(SYMBOL_LIBRARY_SETTING),
                number: u32::try_from(s.int(SYMBOL_NUMBER_SETTING)).unwrap_or(TEXT_BASED),
                variant: VariantName::parse(&s.text(SYMBOL_VARIANT_SETTING))
                    .unwrap_or(VariantName::A),
            },
            symbol_graphic: s.bool(SYMBOL_GRAPHIC_SETTING),
            target: (s.dec(TARGET_WIDTH_SETTING), s.dec(TARGET_HEIGHT_SETTING)),
            position: pt(s.dec(POSITION_X_SETTING), s.dec(POSITION_Y_SETTING)),
        }
    }

    /// The property texts of the special symbol (GED-087): the project's symbol of that
    /// library and number, else the delivered one.
    fn texts(&self, doc: &Document) -> Result<Vec<Placeholder>, String> {
        let SymbolRef {
            library,
            number,
            variant,
        } = &self.symbol;
        let symbol = crate::component::symbol(doc, library, *number)
            .map(|s| (*s).clone())
            .or_else(|| {
                (library == LIBRARY)
                    .then(self::library)?
                    .symbols
                    .remove(number)
            })
            .ok_or_else(|| format!("Special symbol {number} of {library} is not in the project"))?;
        let texts = symbol
            .variants
            .get(variant)
            .map(|v| v.texts.clone())
            .unwrap_or_default();
        if texts.is_empty() {
            return Err(format!(
                "Variant {} of special symbol {number} of {library} places no property",
                variant.label()
            ));
        }
        Ok(texts)
    }
}

/// The factor a graphic of `size` is drawn at to fit `target` (GED-089): reduced to the
/// tighter limit, never enlarged; a zero (or negative) limit is none.
pub fn scale(size: (f64, f64), target: (f64, f64)) -> f64 {
    let fit = |s: f64, t: f64| if t > 0.0 && s > t { t / s } else { 1.0 };
    fit(size.0, target.0).min(fit(size.1, target.1))
}

/// The identifying and describing properties a functional function takes from the function
/// it shows (ADR-0116); never its symbol, points, placement or main flag.
fn copied(key: &str) -> bool {
    crate::identifier::DEVICE_BLOCKS
        .iter()
        .any(|b| b.key() == key)
        || matches!(
            key,
            function::DEFINITION_KEY | function::FUNCTION_TEXT_KEY | STATE_KEY
        )
}

/// Places function `source` functionally on `page` at `at` (GED-089): a group of a
/// functional auxiliary function following `source`, the property texts of the special
/// symbol and, when given, `graphic` (a symbol's or a macro's, about its handle) reduced to
/// the target size. Returns the group.
pub fn place_functional(
    doc: &Document,
    page: ObjectId,
    source: ObjectId,
    at: Point,
    p: &Placement,
    graphic: Option<&Variant>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let src = doc
        .get(source)
        .filter(|o| o.class == function::CLASS)
        .ok_or("Choose a function to place functionally")?;
    if doc.get(page).is_none_or(|o| o.class != class::PAGE) {
        return Err("no such page".into());
    }
    let mut f = Object::new(function::CLASS);
    f.parent = Some(page);
    for (k, slot, v) in src.props.iter() {
        if copied(k) {
            f.props.insert_raw(k, slot, v.clone());
        }
    }
    // A functional placement placed again shows the same function.
    let origin = functional_source(src).unwrap_or(source);
    for (key, v) in [
        (SOURCE_KEY, Value::Text(origin.to_string())),
        (
            function::REPRESENTATION_KEY,
            Value::Int(Representation::Functional.code()),
        ),
        (function::MAIN_KEY, Value::Bool(false)),
        (
            crate::graphics::GEOMETRY_KEY,
            Value::Shape(Shape::Point { at }),
        ),
    ] {
        f.props.insert_raw(key, 0, v);
    }
    let fid = f.id;
    let mut changes = vec![Change::Insert(f)];
    let mut members = vec![fid];
    for t in p.texts(doc)? {
        // Symbols name the displayed device tag as a component's placeholder does.
        let key = if t.property == crate::symbol_starter::DT_KEY {
            text::DEVICE_TAG.to_string()
        } else {
            t.property
        };
        let (tid, c) = text::new_text(
            page,
            at + t.at,
            [
                (
                    text::SPECIAL_KEY,
                    Value::Text(Special::Function(key, t.slot).encode()),
                ),
                (text::SPECIAL_OWNER_KEY, Value::Text(fid.to_string())),
                (text::ALIGNMENT_KEY, Value::Int(t.align)),
                (text::ANGLE_KEY, Value::Dec(t.angle)),
            ],
        );
        members.push(tid);
        changes.push(c);
    }
    if let Some(g) = graphic {
        let (ids, c) =
            crate::component::variant_graphics(page, &fitted(g, at + p.position, p.target));
        members.extend(ids);
        changes.extend(c);
    }
    let (group, g) = crate::groups::group(page, &members, None);
    changes.extend(g);
    Ok((group, changes))
}

/// `graphic` with its handle at `at`, reduced to `target` (GED-089).
pub fn fitted(graphic: &Variant, at: Point, target: (f64, f64)) -> Variant {
    let size = macro_graphic::bounds(graphic).map_or((0.0, 0.0), |b| (b.width(), b.height()));
    macro_graphic::scaled(graphic, scale(size, target))
        .transformed(&Transform::translate(at), (false, false))
}

/// The symbol function `o` is drawn with, as a graphic (GED-089).
pub fn symbol_graphic(doc: &Document, r: &SymbolRef) -> Result<Variant, String> {
    let s = crate::component::symbol(doc, &r.library, r.number)
        .ok_or_else(|| format!("Symbol {} of {} is not in the project", r.number, r.library))?;
    let v = s
        .variants
        .get(&r.variant)
        .or_else(|| s.variants.values().next())
        .filter(|v| !v.shapes.is_empty())
        .ok_or("The symbol has no graphic")?;
    Ok(v.clone())
}

/// The function a functional placement shows (GED-087).
pub fn functional_source(o: &Object) -> Option<ObjectId> {
    ObjectId::parse(o.get(SOURCE_KEY)?.as_text()?)
}

/// The changes bringing the functional placements of functions `applied` edited up to date
/// (GED-087): device tag, definition, function text and states follow the function shown.
pub fn after_edit(doc: &Document, applied: &[Change]) -> Vec<Change> {
    let edited: BTreeSet<ObjectId> = applied
        .iter()
        .filter_map(|c| match c {
            Change::SetProp { id, key, .. } if copied(key) => Some(*id),
            _ => None,
        })
        .collect();
    if edited.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for f in doc.of_class(function::CLASS) {
        let Some(src) = functional_source(f)
            .filter(|s| edited.contains(s))
            .and_then(|s| doc.get(s))
        else {
            continue;
        };
        let slots: BTreeSet<(&str, u16)> = src
            .props
            .iter()
            .chain(f.props.iter())
            .filter(|(k, _, _)| copied(k))
            .map(|(k, slot, _)| (k, slot))
            .collect();
        for (k, slot) in slots {
            let want = src.props.get(k, slot);
            if f.props.get(k, slot) != want {
                out.push(Change::SetProp {
                    id: f.id,
                    key: k.into(),
                    slot,
                    value: want.cloned(),
                });
            }
        }
    }
    out
}

crate::format::choice_enum!(
    /// The signs that help drawing the process of a functional diagram (GED-089).
    Sign {
        Arrow = 0 => "Arrow",
        Signal = 1 => "Signal point",
        And = 2 => "AND condition",
        Or = 3 => "OR condition",
    }
);

impl Sign {
    /// How many variants Tab steps through.
    pub fn variants(self) -> usize {
        match self {
            // Right, up, left and down, as a head alone and with a shaft.
            Sign::Arrow => 8,
            _ => 2,
        }
    }

    /// The sign's shapes about its insertion point: an arrow by its tip, a signal point as
    /// a circle or a filled dot, the conditions as the box of IEC 60617-12 or, drawn on
    /// signal lines, as a bar (AND) and a dot (OR).
    pub fn shapes(self, variant: usize) -> Vec<Shape> {
        let line = |a: Point, b: Point| Shape::Line { a, b };
        let square = Shape::Rectangle {
            corner: pt(-3.0, -3.0),
            width: 6.0,
            height: 6.0,
            angle: 0.0,
        };
        let circle = Shape::Circle {
            center: pt(0.0, 0.0),
            radius: 1.0,
        };
        match (self, variant % self.variants()) {
            (Sign::Arrow, v) => {
                let mut shapes = vec![Shape::polyline(
                    vec![pt(-3.0, 1.0), pt(0.0, 0.0), pt(-3.0, -1.0)],
                    true,
                )];
                if v >= 4 {
                    shapes.push(line(pt(-9.0, 0.0), pt(-3.0, 0.0)));
                }
                let turn = Transform::rotate(90.0 * (v % 4) as f64, pt(0.0, 0.0));
                shapes.iter().map(|s| s.transform(&turn)).collect()
            }
            (Sign::Signal | Sign::Or, 1) | (Sign::Signal, _) => vec![circle],
            (Sign::And, 1) => vec![Shape::polyline(
                vec![pt(-3.0, -0.5), pt(3.0, -0.5), pt(3.0, 0.5), pt(-3.0, 0.5)],
                true,
            )],
            (Sign::And | Sign::Or, _) => vec![square],
        }
    }

    /// Whether variant `variant` is drawn filled.
    fn filled(self, variant: usize) -> bool {
        self == Sign::Arrow || variant % self.variants() == 1
    }

    fn text(self, variant: usize) -> Option<&'static str> {
        match (self, variant % self.variants()) {
            (Sign::And, 0) => Some("&"),
            (Sign::Or, 0) => Some("\u{2265}1"),
            _ => None,
        }
    }

    /// The changes placing the sign on `page` at `at`, several shapes grouped.
    pub fn place(self, page: ObjectId, at: Point, variant: usize) -> Vec<Change> {
        let t = Transform::translate(at);
        let mut members = Vec::new();
        let mut changes = Vec::new();
        for s in self.shapes(variant) {
            let (id, mut c) = crate::graphics::new_element(page, s.transform(&t));
            if let Change::Insert(o) = &mut c
                && self.filled(variant)
                && !matches!(s, Shape::Line { .. })
            {
                o.props.insert_raw(
                    crate::format::FILL_KEY,
                    0,
                    Value::Int(crate::format::Fill::Solid.code()),
                );
            }
            members.push(id);
            changes.push(c);
        }
        if let Some(content) = self.text(variant) {
            let (id, c) = text::new_text(
                page,
                at,
                [
                    (text::CONTENT_KEY, Value::Text(content.into())),
                    (
                        text::ALIGNMENT_KEY,
                        Value::Int(Alignment::MiddleCentre.code()),
                    ),
                ],
            );
            members.push(id);
            changes.push(c);
        }
        if members.len() > 1 {
            changes.extend(crate::groups::group(page, &members, None).1);
        }
        changes
    }
}

/// Whether `o` is a functional placement's function (GED-087).
pub fn is_functional(o: &Object) -> bool {
    o.class == function::CLASS && Function(o).representation() == Representation::Functional
}

/// The graphical report type of operational sequence sheets (RPT-015, ADR-0116).
pub const FUNCTIONAL_DIAGRAM: &str = "functional_diagram";

/// The functional diagram's records (RPT-015): one per device, its main function, by DT;
/// a device's functional placements are not devices of their own.
pub fn records<'a>(
    ctx: &crate::derived::Context<'a>,
    report_type: &str,
) -> Option<Vec<crate::report::Item<'a>>> {
    if report_type != FUNCTIONAL_DIAGRAM {
        return None;
    }
    let doc = ctx.doc;
    let items = function::devices(doc, &ctx.completion)
        .into_iter()
        .filter_map(|d| doc.get(d.main?))
        .map(|main| {
            let mut r = crate::form_fill::Record::with("record", main);
            r.objects.insert("device".into(), vec![main]);
            crate::report::plain(r)
        })
        .collect();
    Some(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;
    use crate::symbol::VariantName;
    use crate::symbol_starter;

    fn setup() -> (Session, ObjectId, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        (s, root_id, page_id)
    }

    /// Symbol 1 of the starter library, placed with DT `M1`.
    fn motor(s: &mut Session, page: ObjectId) -> ObjectId {
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let (id, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            pt(40.0, 40.0),
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        s.commit(
            "tag",
            vec![
                Change::set(
                    id,
                    crate::identifier::Block::Device.key(),
                    Value::Text("M1".into()),
                ),
                Change::set(
                    id,
                    function::FUNCTION_TEXT_KEY,
                    Value::MlText(crate::value::MlText::single(
                        crate::value::Lang::new("en"),
                        "Pump",
                    )),
                ),
            ],
        )
        .unwrap();
        id
    }

    fn symbol_based(width: f64) -> Placement {
        Placement {
            symbol: SymbolRef {
                library: LIBRARY.into(),
                number: SYMBOL_BASED,
                variant: VariantName::A,
            },
            symbol_graphic: true,
            target: (width, 0.0),
            position: pt(100.0, 0.0),
        }
    }

    #[test]
    fn a_large_symbol_is_reduced_to_the_target_and_never_enlarged() {
        // GED-090 AC: target width 10 mm places a 20 mm symbol at 10 mm.
        assert!((scale((20.0, 5.0), (10.0, 0.0)) - 0.5).abs() < 1e-12);
        assert_eq!(scale((5.0, 5.0), (10.0, 10.0)), 1.0);
        assert!((scale((20.0, 40.0), (10.0, 10.0)) - 0.25).abs() < 1e-12);
        assert_eq!(scale((20.0, 40.0), (0.0, 0.0)), 1.0);
    }

    fn graphic_width(s: &Session, group: ObjectId) -> f64 {
        let b = s
            .doc
            .iter()
            .filter(|o| {
                o.class == class::GRAPHICAL_ELEMENT && crate::groups::group_of(o) == Some(group)
            })
            .filter_map(|o| {
                o.get(crate::graphics::GEOMETRY_KEY)?
                    .as_shape()
                    .map(Shape::bounds)
            })
            .reduce(|a, b| a.union(b))
            .unwrap();
        b.max.x - b.min.x
    }

    #[test]
    fn a_symbol_based_placement_groups_texts_and_the_scaled_graphic() {
        // GED-089 AC: text plus symbol are grouped; GED-090: the graphic at the target width.
        let (mut s, _, page) = setup();
        let m = motor(&mut s, page);
        let graphic =
            symbol_graphic(&s.doc, &SymbolRef::of(s.doc.get(m).unwrap()).unwrap()).unwrap();
        let g = Some(&graphic);
        let (big, c) =
            place_functional(&s.doc, page, m, pt(20.0, 200.0), &symbol_based(0.0), g).unwrap();
        s.commit("place", c).unwrap();
        let natural = graphic_width(&s, big);
        assert!(natural > 2.0, "{natural}");
        let target = natural / 2.0;
        let (small, c) =
            place_functional(&s.doc, page, m, pt(20.0, 180.0), &symbol_based(target), g).unwrap();
        s.commit("place", c).unwrap();
        assert!((graphic_width(&s, small) - target).abs() < 1e-6);
        // Never enlarged.
        let (same, c) = place_functional(
            &s.doc,
            page,
            m,
            pt(20.0, 160.0),
            &symbol_based(natural * 3.0),
            g,
        )
        .unwrap();
        s.commit("place", c).unwrap();
        assert!((graphic_width(&s, same) - natural).abs() < 1e-6);
        // Each group: the functional function, two texts and the graphic.
        let members: Vec<&Object> = s
            .doc
            .iter()
            .filter(|o| crate::groups::group_of(o) == Some(small))
            .collect();
        assert_eq!(members.iter().filter(|o| is_functional(o)).count(), 1);
        assert_eq!(members.iter().filter(|o| o.class == class::TEXT).count(), 2);
    }

    #[test]
    fn functional_texts_follow_the_function() {
        // GED-089: the texts are the function's property texts, as they are now.
        let (mut s, root, page) = setup();
        let m = motor(&mut s, page);
        let place = Placement {
            symbol: SymbolRef {
                library: LIBRARY.into(),
                number: TEXT_BASED,
                variant: VariantName::A,
            },
            symbol_graphic: false,
            ..symbol_based(0.0)
        };
        let (_, c) = place_functional(&s.doc, page, m, pt(20.0, 200.0), &place, None).unwrap();
        s.commit("place", c).unwrap();
        let f = s.doc.iter().find(|o| is_functional(o)).unwrap().id;
        s.commit(
            "state",
            vec![Change::SetProp {
                id: f,
                key: STATE_KEY.into(),
                slot: 1,
                value: Some(Value::MlText(crate::value::MlText::single(
                    crate::value::Lang::new("en"),
                    "on",
                ))),
            }],
        )
        .unwrap();
        let fmt = crate::value::DisplayFormat {
            lang: crate::value::Lang::new("en"),
            source: crate::value::Lang::new("en"),
            date_time: Default::default(),
            unit_blank: false,
            units: Default::default(),
        };
        let shown: Vec<String> = s
            .doc
            .of_class(class::TEXT)
            .filter_map(|t| {
                Special::of(t).map(|x| x.content(&s.doc, t, root, &fmt, &Default::default()))
            })
            .collect();
        assert_eq!(shown.len(), 3, "{shown:?}");
        assert!(shown.iter().any(|x| x.contains("M1")), "{shown:?}");
        assert!(shown.iter().any(|x| x == "Pump"), "{shown:?}");
        assert!(shown.iter().any(|x| x == "on"), "{shown:?}");
        // Variant C places the device tag only, D the variable.
        let only = |variant| {
            let mut p = place.clone();
            p.symbol.variant = variant;
            let t = p.texts(&s.doc).unwrap();
            assert_eq!(t.len(), 1);
            (t[0].property.clone(), t[0].slot)
        };
        assert_eq!(only(VariantName::C), (text::DEVICE_TAG.to_string(), 0));
        assert_eq!(
            only(VariantName::D),
            (STATE_KEY.to_string(), VARIABLE_STATE)
        );
        // A symbol the project lacks is named.
        let mut p = place.clone();
        p.symbol.library = "Mine".into();
        assert!(p.texts(&s.doc).unwrap_err().contains("Mine"));
    }

    #[test]
    fn a_symbol_of_the_project_can_be_the_special_symbol() {
        // GED-087: a custom form needs texts in other places: a symbol of one's own.
        let (mut s, root, page) = setup();
        let m = motor(&mut s, page);
        let mut mine = library();
        mine.name = "Mine".into();
        let symbol = mine.symbols.get_mut(&TEXT_BASED).unwrap();
        symbol.variants.get_mut(&VariantName::A).unwrap().texts[0].at = pt(7.0, -9.0);
        let (_, c) = crate::project_symbols::add(&s.doc, root, &mine).unwrap();
        s.commit_system("library", c).unwrap();
        let mut p = symbol_based(0.0);
        p.symbol.library = "Mine".into();
        p.symbol.number = TEXT_BASED;
        let (_, c) = place_functional(&s.doc, page, m, pt(20.0, 200.0), &p, None).unwrap();
        s.commit("place", c).unwrap();
        assert!(s.doc.of_class(class::TEXT).any(|t| {
            crate::graphics::shape_of(t)
                == Some(&Shape::Point {
                    at: pt(27.0, 191.0),
                })
        }));
    }

    #[test]
    fn a_functional_placement_follows_its_function() {
        // GED-087: renaming the motor, or giving it a state, changes its functional
        // placement in the same step.
        let (mut s, _, page) = setup();
        let m = motor(&mut s, page);
        let p = symbol_based(0.0);
        let (_, c) = place_functional(&s.doc, page, m, pt(20.0, 200.0), &p, None).unwrap();
        s.commit("place", c).unwrap();
        let key = crate::identifier::Block::Device.key();
        let shown = |s: &Session| {
            let f = s.doc.iter().find(|o| is_functional(o)).unwrap();
            (f.id, f.text(key).to_string())
        };
        assert_eq!(shown(&s).1, "M1");
        s.commit(
            "rename",
            vec![Change::set(m, key, Value::Text("M7".into()))],
        )
        .unwrap();
        assert_eq!(shown(&s).1, "M7");
        s.undo().unwrap();
        assert_eq!(shown(&s).1, "M1");
        // Its geometry stays its own.
        s.commit(
            "clear",
            vec![Change::SetProp {
                id: m,
                key: function::FUNCTION_TEXT_KEY.into(),
                slot: 0,
                value: None,
            }],
        )
        .unwrap();
        let f = s.doc.get(shown(&s).0).unwrap();
        assert!(f.get(function::FUNCTION_TEXT_KEY).is_none());
        assert_eq!(
            crate::graphics::shape_of(f),
            Some(&Shape::Point {
                at: pt(20.0, 200.0)
            })
        );
    }

    #[test]
    fn signs_are_placed_in_their_variants() {
        // GED-089: arrows in four directions, signal points, AND and OR conditions.
        let (mut s, _, page) = setup();
        let tip = pt(50.0, 50.0);
        for v in 0..Sign::Arrow.variants() {
            let b = Sign::Arrow
                .shapes(v)
                .iter()
                .map(Shape::bounds)
                .reduce(|a, b| a.union(b))
                .unwrap();
            assert!(b.contains(pt(0.0, 0.0)), "the tip is the insertion point");
        }
        s.commit("and", Sign::And.place(page, tip, 0)).unwrap();
        s.commit("or", Sign::Or.place(page, tip, 1)).unwrap();
        assert!(
            s.doc
                .of_class(class::TEXT)
                .any(|t| t.text(text::CONTENT_KEY) == "&")
        );
        assert_eq!(s.doc.of_class(class::GROUP).count(), 1, "the dot is alone");
    }

    #[test]
    fn the_functional_diagram_reports_each_device_once() {
        // RPT-015: one record per device, functional placements included in it.
        let (mut s, _, page) = setup();
        let m = motor(&mut s, page);
        let place = Placement {
            symbol_graphic: false,
            ..symbol_based(0.0)
        };
        for y in [200.0, 180.0] {
            let (_, c) = place_functional(&s.doc, page, m, pt(20.0, y), &place, None).unwrap();
            s.commit("place", c).unwrap();
        }
        let settings = Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let items = records(&ctx, FUNCTIONAL_DIAGRAM).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].record.objects["device"][0].id, m);
        assert!(records(&ctx, "parts_list").is_none());
        assert!(crate::form::form_type(FUNCTIONAL_DIAGRAM).is_some());
    }

    #[test]
    fn the_symbol_based_functional_diagram_draws_each_devices_symbol() {
        // RPT-015: the delivered symbol-based form shows the device's symbol in its column,
        // in the row of the device and no larger than its cell.
        let (mut s, _, page) = setup();
        let m = motor(&mut s, page);
        let form = crate::form_starter::named("Functional diagram, symbol-based").unwrap();
        let settings = Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let request = crate::report::Request {
            report_type: FUNCTIONAL_DIAGRAM.into(),
            form,
            partial_form: None,
            own_forms: &[],
            output: Default::default(),
            start_structure: Vec::new(),
            start_name: Some("10".into()),
            use_form: false,
            settings: Default::default(),
            identical: "=".into(),
            group_offset: 0,
            part_graphics: &Default::default(),
            record_settings: Default::default(),
            replace_connections: Default::default(),
            variable_values: Default::default(),
            creator: "me".into(),
            now: 0,
            lang: crate::value::Lang::new("en"),
        };
        let (changes, blocks) =
            crate::report::generate(&s.doc, &Default::default(), &ctx, &request).unwrap();
        drop(ctx);
        s.commit("report", changes).unwrap();
        let pages = crate::report::pages_of(&s.doc, blocks[0]);
        let drawn: Vec<seized_geom::Rect> = s
            .doc
            .children(pages[0].id)
            .filter(|o| o.get(crate::report::FORM_GRAPHIC_KEY).is_none())
            .filter_map(|o| crate::graphics::shape_of(o).map(Shape::bounds))
            .filter(|b| b.width() + b.height() > 0.0)
            .collect();
        let symbol = symbol_graphic(&s.doc, &SymbolRef::of(s.doc.get(m).unwrap()).unwrap());
        assert_eq!(drawn.len(), symbol.unwrap().shapes.len());
        let all = drawn.into_iter().reduce(|a, b| a.union(b)).unwrap();
        // The Symbol column starts behind the device tag and function text columns.
        let cell = seized_geom::Rect::from_corners(pt(93.0, 243.0), pt(117.0, 261.0));
        assert!(cell.contains(all.min) && cell.contains(all.max), "{all:?}");
        assert!(all.center().distance(cell.center()) < 1e-9, "{all:?}");
    }
}
