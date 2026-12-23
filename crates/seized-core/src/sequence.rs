//! Operational sequence sheets (T7.40, ADR-0116; spec GED-087, GED-089, GED-090): placing a
//! function *functionally*, as a group of its property texts and, for symbol-based
//! diagrams, its symbol graphic, around an auxiliary function of representation type
//! functional.

use seized_geom::{Point, Shape, Transform, pt};

use crate::command::Change;
use crate::function::{self, Function, Representation};
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::settings::Settings;
use crate::text::{self, Special};
use crate::value::Value;

pub const SPECIAL_SYMBOL_SETTING: &str = "project.sequence.special_symbol";
pub const SPECIAL_VARIANT_SETTING: &str = "project.sequence.special_variant";
pub const SYMBOL_GRAPHIC_SETTING: &str = "project.sequence.symbol_graphic";
pub const TARGET_WIDTH_SETTING: &str = "project.sequence.target_width";
pub const TARGET_HEIGHT_SETTING: &str = "project.sequence.target_height";
pub const POSITION_X_SETTING: &str = "project.sequence.position_x";
pub const POSITION_Y_SETTING: &str = "project.sequence.position_y";

/// The indexed function property the states are (GED-089): State 1 to 10.
pub const STATE_KEY: &str = "state";
/// The state a GRAFCET variable table shows as the variable (GED-089).
pub const VARIABLE_STATE: u16 = 10;
/// The texts sit this far below the row's insertion point: centred in a 6 mm row.
const ROW_MIDDLE: f64 = 3.0;

/// The special symbol's type (GED-087): which property texts are placed and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    TextBased,
    SymbolBased,
    Grafcet,
}

impl Kind {
    pub fn of_setting(s: &str) -> Kind {
        match s {
            "symbol_based" => Kind::SymbolBased,
            "grafcet" => Kind::Grafcet,
            _ => Kind::TextBased,
        }
    }

    /// The property texts of variant A or B (ADR-0116): property, slot and column (mm).
    fn columns(self) -> &'static [(&'static str, u16, f64)] {
        match self {
            Kind::TextBased => &[
                (text::DEVICE_TAG, 0, 0.0),
                (function::FUNCTION_TEXT_KEY, 0, 24.0),
                (STATE_KEY, 1, 72.0),
            ],
            Kind::SymbolBased => &[
                (text::DEVICE_TAG, 0, 0.0),
                (function::FUNCTION_TEXT_KEY, 0, 24.0),
            ],
            Kind::Grafcet => &[
                (STATE_KEY, VARIABLE_STATE, 0.0),
                (text::DEVICE_TAG, 0, 24.0),
                (function::FUNCTION_TEXT_KEY, 0, 48.0),
            ],
        }
    }
}

/// The project's functional placing settings (GED-090).
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub kind: Kind,
    /// The special symbol's variant: A, B, C (device tag only) or D (variable only).
    pub variant: char,
    pub symbol_graphic: bool,
    /// Target width and height of the symbol graphic, mm; zero is no limit.
    pub target: (f64, f64),
    /// The graphic's offset from the insertion point.
    pub position: Point,
}

impl Placement {
    pub fn of(s: &Settings) -> Placement {
        Placement {
            kind: Kind::of_setting(&s.text(SPECIAL_SYMBOL_SETTING)),
            variant: s
                .text(SPECIAL_VARIANT_SETTING)
                .chars()
                .next()
                .unwrap_or('A'),
            symbol_graphic: s.bool(SYMBOL_GRAPHIC_SETTING),
            target: (s.dec(TARGET_WIDTH_SETTING), s.dec(TARGET_HEIGHT_SETTING)),
            position: pt(s.dec(POSITION_X_SETTING), s.dec(POSITION_Y_SETTING)),
        }
    }

    /// The texts placed: the type's columns, narrowed by variants C and D (GED-089).
    fn texts(&self) -> Vec<(&'static str, u16, f64)> {
        let all = self.kind.columns();
        match self.variant {
            'C' => vec![(text::DEVICE_TAG, 0, 0.0)],
            'D' => vec![(STATE_KEY, VARIABLE_STATE, 0.0)],
            _ => all.to_vec(),
        }
    }

    /// Whether the symbol graphic is placed (GED-087): symbol-based with the setting on.
    pub fn with_graphic(&self) -> bool {
        self.kind == Kind::SymbolBased && self.symbol_graphic && !matches!(self.variant, 'C' | 'D')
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
/// functional auxiliary function, its property texts and, when `p` says so, the symbol
/// graphic of `source` scaled to the target size. Returns the group.
pub fn place_functional(
    doc: &Document,
    page: ObjectId,
    source: ObjectId,
    at: Point,
    p: &Placement,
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
    f.props.insert_raw(
        function::REPRESENTATION_KEY,
        0,
        Value::Int(Representation::Functional.code()),
    );
    f.props
        .insert_raw(function::MAIN_KEY, 0, Value::Bool(false));
    f.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Point { at }),
    );
    let fid = f.id;
    let mut changes = vec![Change::Insert(f)];
    let mut members = vec![fid];
    for (key, slot, x) in p.texts() {
        let (tid, c) = text::new_text(
            page,
            pt(at.x + x, at.y - ROW_MIDDLE),
            [
                (
                    text::SPECIAL_KEY,
                    Value::Text(Special::Function(key.to_string(), slot).encode()),
                ),
                (text::SPECIAL_OWNER_KEY, Value::Text(fid.to_string())),
                // Left aligned, vertically centred on the row's middle.
                (text::ALIGNMENT_KEY, Value::Int(4)),
            ],
        );
        members.push(tid);
        changes.push(c);
    }
    if p.with_graphic() {
        let (ids, c) = symbol_graphic(doc, page, src, pt(at.x, at.y) + p.position, p.target)?;
        members.extend(ids);
        changes.extend(c);
    }
    let (group, g) = crate::groups::group(page, &members, None);
    changes.extend(g);
    Ok((group, changes))
}

/// The symbol graphic of `src` at `at`, scaled to `target` (GED-089).
fn symbol_graphic(
    doc: &Document,
    page: ObjectId,
    src: &Object,
    at: Point,
    target: (f64, f64),
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let r = crate::component::SymbolRef::of(src)
        .ok_or("The function has no symbol: choose one to place its graphic")?;
    let s = crate::component::symbol(doc, &r.library, r.number)
        .ok_or_else(|| format!("Symbol {} of {} is not in the project", r.number, r.library))?;
    let v = s
        .variants
        .get(&r.variant)
        .or_else(|| s.variants.values().next())
        .ok_or("The symbol has no variant")?;
    let bounds = v
        .shapes
        .iter()
        .map(Shape::bounds)
        .reduce(|a, b| a.union(b))
        .ok_or("The symbol has no graphic")?;
    let k = scale(
        (bounds.max.x - bounds.min.x, bounds.max.y - bounds.min.y),
        target,
    );
    let t = Transform::scale(k, pt(0.0, 0.0)).then(Transform::translate(at));
    Ok(crate::component::variant_graphics(
        page,
        &v.transformed(&t, (false, false)),
    ))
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
            kind: Kind::SymbolBased,
            variant: 'A',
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
        let (big, c) =
            place_functional(&s.doc, page, m, pt(20.0, 200.0), &symbol_based(0.0)).unwrap();
        s.commit("place", c).unwrap();
        let natural = graphic_width(&s, big);
        assert!(natural > 2.0, "{natural}");
        let target = natural / 2.0;
        let (small, c) =
            place_functional(&s.doc, page, m, pt(20.0, 180.0), &symbol_based(target)).unwrap();
        s.commit("place", c).unwrap();
        assert!((graphic_width(&s, small) - target).abs() < 1e-6);
        // Never enlarged.
        let (same, c) = place_functional(
            &s.doc,
            page,
            m,
            pt(20.0, 160.0),
            &symbol_based(natural * 3.0),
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
            kind: Kind::TextBased,
            symbol_graphic: false,
            ..symbol_based(0.0)
        };
        let (_, c) = place_functional(&s.doc, page, m, pt(20.0, 200.0), &place).unwrap();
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
            Placement {
                variant,
                ..place.clone()
            }
            .texts()
        };
        assert_eq!(only('C'), vec![(text::DEVICE_TAG, 0, 0.0)]);
        assert_eq!(only('D'), vec![(STATE_KEY, VARIABLE_STATE, 0.0)]);
    }

    #[test]
    fn the_functional_diagram_reports_each_device_once() {
        // RPT-015: one record per device, functional placements included in it.
        let (mut s, _, page) = setup();
        let m = motor(&mut s, page);
        let place = Placement {
            kind: Kind::TextBased,
            ..symbol_based(0.0)
        };
        for y in [200.0, 180.0] {
            let (_, c) = place_functional(&s.doc, page, m, pt(20.0, y), &place).unwrap();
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
}
