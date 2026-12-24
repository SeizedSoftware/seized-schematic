//! 2D symbols made from other things (T10.28; spec HPRT-039, HPRT-045):
//!
//! * a symbol derived from the 3D window of a part, connector housing, backshell, leading
//!   part, clip or grommet: its bodies projected onto a view plane on
//!   the CPU (ADR-0124's projection), visible and hidden edges in their own line styles, and
//!   on request its pins, leading paths with their control points, end points and clip
//!   points; the result is merged (HPRT-047);
//! * wire symbols: elements whose visibility, colours, line thickness and text are formulas
//!   (ADR-0163) of the wire they are drawn for, evaluated where the symbol is shown.

use std::collections::BTreeMap;

use seized_geom::design::Aux;
use seized_geom::model3d::{Model, Rigid};
use seized_geom::projection::{self as pj, Basis, Instance};
use seized_geom::view3d::{Vec3, v3};
use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::formula::{Env, Formula, Type, Val};
use crate::harness_window2d as w2;
use crate::harness_window3d as w3;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A line style of derived edges: palette colour, line type code and width, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineStyle {
    pub color: i64,
    pub line_type: i64,
    pub width: f64,
}

impl LineStyle {
    /// How hidden edges are drawn at first: grey, dotted and thin.
    pub const HIDDEN: LineStyle = LineStyle {
        color: 242,
        line_type: 2,
        width: 0.18,
    };
}

/// The symbol derivation's options (HPRT-045).
#[derive(Debug, Clone, PartialEq)]
pub struct Derivation {
    /// The view: looking along -toward, right and up on the window's X and Y.
    pub basis: Basis,
    /// Visible and hidden edges, each drawn in its style when set.
    pub visible: Option<LineStyle>,
    pub hidden: Option<LineStyle>,
    /// Keep the 3D window's visibility, or show every object.
    pub respect_visibility: bool,
    pub pins: bool,
    pub control_points: bool,
    pub end_points: bool,
    pub clip_points: bool,
    pub leading_paths: bool,
}

impl Default for Derivation {
    /// Seen from above, visible edges only.
    fn default() -> Derivation {
        Derivation {
            basis: Basis::facing(v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)),
            visible: Some(LineStyle {
                color: 0,
                line_type: 0,
                width: 0.25,
            }),
            hidden: None,
            respect_visibility: true,
            pins: false,
            control_points: false,
            end_points: false,
            clip_points: false,
            leading_paths: false,
        }
    }
}

/// Marks drawn for points, mm.
const MARK: f64 = 1.0;

fn cross(p: Point) -> [Shape; 2] {
    [
        Shape::Line {
            a: pt(p.x - MARK, p.y - MARK),
            b: pt(p.x + MARK, p.y + MARK),
        },
        Shape::Line {
            a: pt(p.x - MARK, p.y + MARK),
            b: pt(p.x + MARK, p.y - MARK),
        },
    ]
}

/// What of part `part`'s 3D window a symbol is derived from: the bodies (primitives, imported
/// meshes, inserted items, a special component's sphere), not the logic objects or pins,
/// which are drawn as marks on request; those hidden there too if `hidden`.
pub fn bodies(
    doc: &Document,
    part: ObjectId,
    color: [f32; 4],
    hidden: bool,
) -> Vec<(ObjectId, seized_geom::view3d::Mesh)> {
    w3::meshes_with_hidden(doc, part, color, hidden)
        .into_iter()
        .filter(|(id, _)| {
            *id == part
                || doc
                    .get(*id)
                    .is_some_and(|o| o.class == w3::CLASS && w3::aux(o).is_none())
        })
        .collect()
}

/// Part `part`'s 3D window projected as `d` says: the shapes in view-plane millimetres, each
/// with the style it is drawn in (none: the window's default).
pub fn project(doc: &Document, part: ObjectId, d: &Derivation) -> Vec<(Shape, Option<LineStyle>)> {
    let color = [0.6, 0.6, 0.6, 1.0];
    let bodies: Vec<Model> = bodies(doc, part, color, !d.respect_visibility)
        .into_iter()
        .map(|(_, m)| Model {
            edges: seized_geom::design::edges(&m)
                .into_iter()
                .chain(seized_geom::design::silhouette(&m, d.basis.toward))
                .map(|(a, b)| vec![a, b])
                .collect(),
            positions: m.positions,
            triangles: m.triangles,
            ..Model::default()
        })
        .collect();
    let instances: Vec<Instance> = bodies
        .iter()
        .enumerate()
        .map(|(tag, model)| Instance {
            model,
            transform: Rigid::IDENTITY,
            tag,
        })
        .collect();
    let cell = pj::bounds(&instances, &d.basis).map_or(0.1, |(lo, hi)| {
        ((hi.0 - lo.0).max(hi.1 - lo.1) / 500.0).max(0.01)
    });
    let mut out = Vec::new();
    for r in pj::project(&instances, &d.basis, cell).runs {
        let style = if r.visible { d.visible } else { d.hidden };
        if let Some(s) = style {
            out.push((
                Shape::Line {
                    a: pt(r.a.0, r.a.1),
                    b: pt(r.b.0, r.b.1),
                },
                Some(s),
            ));
        }
    }
    let flat = |p: Vec3| {
        let q = d.basis.project(p);
        pt(q.0, q.1)
    };
    if d.pins {
        for p in crate::harness_pins::pins(doc, part) {
            let c = flat(w3::pin_position(p));
            out.push((
                Shape::rect(pt(c.x - MARK, c.y - MARK), pt(c.x + MARK, c.y + MARK)),
                None,
            ));
        }
    }
    for o in w3::objects(doc, part) {
        if d.respect_visibility && !w3::visible(o) {
            continue;
        }
        let world = w3::world(doc, o);
        match w3::aux(o) {
            Some(Aux::LeadingPath { points, .. }) if !points.is_empty() => {
                let p: Vec<Point> = points.iter().map(|q| flat(world.apply(*q))).collect();
                if d.leading_paths {
                    out.push((
                        Shape::Polyline {
                            points: p.clone(),
                            closed: false,
                            bulges: Vec::new(),
                        },
                        None,
                    ));
                }
                if d.control_points {
                    for c in &p {
                        out.push((
                            Shape::Circle {
                                center: *c,
                                radius: MARK / 2.0,
                            },
                            None,
                        ));
                    }
                }
                if d.end_points {
                    for c in [p[0], p[p.len() - 1]] {
                        out.extend(cross(c).map(|s| (s, None)));
                    }
                }
            }
            Some(Aux::ClipPoint { radius, .. }) if d.clip_points => {
                let c = flat(world.apply(Vec3::default()));
                out.push((Shape::Circle { center: c, radius }, None));
                out.extend(cross(c).map(|s| (s, None)));
            }
            _ => {}
        }
    }
    out
}

/// Symbol derivation (HPRT-045) into window `window` of part `part`: the projection placed
/// about the background's centre as elements in their styles, merged (HPRT-047).
pub fn derive(
    doc: &Document,
    part: ObjectId,
    window: ObjectId,
    d: &Derivation,
) -> Result<(ObjectId, Vec<Change>), String> {
    let w = doc
        .get(window)
        .filter(|o| o.class == w2::WINDOW_CLASS && o.parent == Some(part))
        .ok_or("No such 2D window of the part")?;
    use crate::harness_library::ItemType::*;
    let t = doc.get(part).and_then(crate::harness_library::item_type);
    if !matches!(
        t,
        Some(Part | ConnectorHousing | Backshell | LeadingPart | Clip | Grommet)
    ) {
        return Err(
            "Symbols are derived for parts, connector housings, backshells, leading parts, clips and grommets"
                .into(),
        );
    }
    let shapes = project(doc, part, d);
    if shapes.is_empty() {
        return Err("The 3D window shows nothing to derive".into());
    }
    let ((bw, bh), _) = w2::background(w);
    let shift = seized_geom::Transform::translate(pt(bw / 2.0, bh / 2.0));
    let mut ids = Vec::new();
    let mut out = Vec::new();
    for (s, style) in shapes {
        let (id, c) = crate::graphics::new_element(window, s.transform(&shift));
        out.push(c);
        if let Some(st) = style {
            out.extend([
                Change::set(id, crate::format::COLOR_KEY, Value::Int(st.color)),
                Change::set(id, crate::format::LINE_TYPE_KEY, Value::Int(st.line_type)),
                Change::set(
                    id,
                    crate::graphics::LINE_THICKNESS_KEY,
                    Value::Coord(st.width),
                ),
            ]);
        }
        ids.push(id);
    }
    // Merging needs the elements in the document; they are new, so the merged group is
    // made directly.
    let n = doc.children(window).filter(|o| w2::is_merged(o)).count() + 1;
    let (g, cs) = crate::groups::group(window, &ids, None);
    out.extend(cs);
    out.push(Change::set(g, w2::MERGED_KEY, Value::Bool(true)));
    out.push(Change::set(
        g,
        w2::ELEMENT_NAME_KEY,
        Value::Text(format!("Merged group: {n}")),
    ));
    Ok((g, out))
}

/// A wire symbol element's formula-driven properties (HPRT-039), as JSON on the element.
pub const STYLE_FORMULAS_KEY: &str = "harness_w2d.style_formulas";

/// The properties a wire symbol element may drive, with the type each formula yields:
/// closed objects all of them, open objects the first three, texts visible, colour and text.
pub const DRIVEN: [(&str, &str, Type); 6] = [
    ("visible", "Visible", Type::Bool),
    ("color", "Color", Type::Text),
    ("line_thickness", "Line thickness", Type::Number),
    ("fill_color", "Fill color", Type::Text),
    ("fill_background", "Fill background color", Type::Text),
    ("text", "Text", Type::Text),
];

/// The properties element `o` offers (HPRT-039): by its kind.
pub fn driven(o: &Object) -> Vec<(&'static str, &'static str, Type)> {
    let keys: &[&str] = if o.class == crate::props::class::TEXT {
        &["visible", "color", "text"]
    } else {
        match crate::graphics::shape_of(o) {
            Some(Shape::Circle { .. } | Shape::Ellipse { .. } | Shape::Rectangle { .. }) => &[
                "visible",
                "color",
                "line_thickness",
                "fill_color",
                "fill_background",
            ],
            _ => &["visible", "color", "line_thickness"],
        }
    };
    DRIVEN
        .iter()
        .filter(|(k, _, _)| keys.contains(k))
        .copied()
        .collect()
}

/// Element `o`'s formulas, by property.
pub fn formulas(o: &Object) -> BTreeMap<String, Formula> {
    serde_json::from_str(o.text(STYLE_FORMULAS_KEY)).unwrap_or_default()
}

/// The change giving element `o`'s property `key` formula `f` (none clears it, HPRT-039:
/// Clear). The formula must end in the property's type.
pub fn set_formula(o: &Object, key: &str, f: Option<Formula>) -> Result<Change, String> {
    let (_, name, ty) = driven(o)
        .into_iter()
        .find(|(k, _, _)| *k == key)
        .ok_or_else(|| format!("This element has no property {key}"))?;
    let mut all = formulas(o);
    match f {
        Some(f) if !f.complete(ty) => {
            return Err(format!("{name} needs a formula ending in {ty:?}"));
        }
        Some(f) => {
            all.insert(key.into(), f);
        }
        None => {
            all.remove(key);
        }
    }
    Ok(Change::set(
        o.id,
        STYLE_FORMULAS_KEY,
        Value::Text(serde_json::to_string(&all).expect("formulas serialize")),
    ))
}

/// Element `o` as its formulas `f` make it in `env` (HPRT-039): none where its visible
/// formula is not true; before a hatched one with a background colour, the background. A
/// colour is a colour name or code, or `#rrggbb`, drawn in the nearest page colour.
pub fn driven_look(mut o: Object, f: &BTreeMap<String, Formula>, env: &Env) -> Vec<Object> {
    use crate::format::{self as fm, Choice, Fill};
    let val = |k: &str| f.get(k).map(|x| crate::formula::evaluate(x, env));
    if val("visible").is_some_and(|v| v != Val::Bool(true)) {
        return Vec::new();
    }
    let color = |k: &str| {
        let c = crate::connection_data::rgba(&val(k)?.text(env.format)?)?;
        let rgb = [c[0], c[1], c[2]].map(|x| (x * 255.0).round() as u8);
        Some(Value::Int(crate::color::nearest_index(rgb).into()))
    };
    let mut set = |k: &str, v: Value| {
        o.props.insert_raw(k, 0, v);
    };
    if let Some(c) = color("color") {
        set(fm::COLOR_KEY, c);
    }
    if let Some(Val::Value(v)) = val("line_thickness")
        && let Some(mm) = v.as_quantity().map(|q| q.base).or_else(|| v.as_dec())
    {
        set(crate::graphics::LINE_THICKNESS_KEY, Value::Coord(mm));
    }
    if let Some(t) = val("text") {
        let t = t.text(env.format).unwrap_or_default();
        set(crate::text::CONTENT_KEY, crate::text::neutral(t));
    }
    let fill = |o: &mut Object, style: Fill, c: Value| {
        o.props
            .insert_raw(fm::FILL_KEY, 0, Value::Int(style.code()));
        o.props
            .insert_raw(fm::FILL_OWN_COLOR_KEY, 0, Value::Bool(true));
        o.props.insert_raw(fm::FILL_COLOR_KEY, 0, c);
    };
    let style = Fill::from_code(o.get(fm::FILL_KEY).and_then(Value::as_int).unwrap_or(0));
    let mut out = Vec::new();
    if style.pattern()
        && let Some(c) = color("fill_background")
    {
        let mut ground = o.clone();
        ground.id = ObjectId::new();
        fill(&mut ground, Fill::Solid, c);
        out.push(ground);
    }
    if let Some(c) = color("fill_color") {
        let style = if style == Fill::None {
            Fill::Solid
        } else {
            style
        };
        fill(&mut o, style, c);
    }
    out.push(o);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::{Scope, Step};
    use crate::harness_library::ItemType;
    use crate::harness_part::test_library::{item, library};
    use seized_geom::primitives::{Placement, Primitive};

    #[test]
    fn deriving_with_hidden_lines_on_and_off_differs() {
        let (mut s, root) = library(&[ItemType::Part]);
        let part = item(&mut s, root, ItemType::Part, "P-1");
        // A small cube on a big one: seen from the side, the big cube's back edges and the
        // small one's are partly hidden.
        for (size, at) in [(20.0, v3(0.0, 0.0, 0.0)), (5.0, v3(0.0, 0.0, 12.5))] {
            let (_, cs) = w3::add_primitive(
                part,
                &Primitive::Cuboid {
                    dx: size,
                    dy: size,
                    dz: size,
                },
                &Placement {
                    t: at,
                    ..Placement::default()
                },
                "Body",
            )
            .unwrap();
            s.commit("body", cs).unwrap();
        }
        let side = Basis::facing(v3(0.3, -1.0, 0.4), v3(1.0, 0.3, 0.0));
        let visible_only = Derivation {
            basis: side,
            ..Derivation::default()
        };
        let with_hidden = Derivation {
            hidden: Some(LineStyle::HIDDEN),
            ..visible_only.clone()
        };
        let a = project(&s.doc, part, &visible_only);
        let b = project(&s.doc, part, &with_hidden);
        // T10.28 AC: hidden lines add runs in their own style.
        assert!(b.len() > a.len(), "{} vs {}", b.len(), a.len());
        assert!(b.iter().any(|(_, st)| st.is_some_and(|x| x.line_type == 2)));
        assert!(!a.iter().any(|(_, st)| st.is_some_and(|x| x.line_type == 2)));
        // Derived into the window: one merged group.
        let w = {
            let (w, c) = w2::add_window(&s.doc, part);
            s.commit("window", vec![c]).unwrap();
            w
        };
        let (g, cs) = derive(&s.doc, part, w, &with_hidden).unwrap();
        s.commit("derive", cs).unwrap();
        assert!(w2::is_merged(s.doc.get(g).unwrap()));
        assert_eq!(
            s.doc.get(g).unwrap().text(w2::ELEMENT_NAME_KEY),
            "Merged group: 1"
        );
    }

    #[test]
    fn pins_and_paths_are_shown_on_request() {
        let (mut s, root) = library(&[ItemType::LeadingPart]);
        let lp = item(&mut s, root, ItemType::LeadingPart, "LP-1");
        let path = Aux::LeadingPath {
            points: vec![v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(10.0, 10.0, 0.0)],
            diameter: 4.0,
            min_radius: 1.0,
            max_bundle: 4.0,
            min_bundle: 0.0,
        };
        let (_, cs) = w3::add_aux(&s.doc, lp, &path, &Placement::default(), "LP1").unwrap();
        s.commit("path", cs).unwrap();
        let plain = project(&s.doc, lp, &Derivation::default());
        let all = project(
            &s.doc,
            lp,
            &Derivation {
                leading_paths: true,
                control_points: true,
                end_points: true,
                ..Derivation::default()
            },
        );
        // A path, three control points and two crosses.
        assert_eq!(all.len() - plain.len(), 1 + 3 + 4);
    }

    fn property(key: &str, name: &str, ty: Type) -> Step {
        Step::Property {
            scope: Scope::Part,
            key: key.into(),
            name: name.into(),
            ty,
        }
    }

    #[test]
    fn the_stripe_circle_is_hidden_for_a_plain_wire() {
        // HPRT-039 example 1.
        let (mut s, root) = library(&[ItemType::WireSymbol, ItemType::Wire]);
        let sym = item(&mut s, root, ItemType::WireSymbol, "WS-1");
        let w = w2::windows(&s.doc, sym)[0].id;
        let mut ids = Vec::new();
        for r in [5.0, 2.0] {
            let (id, c) = crate::graphics::new_element(
                w,
                Shape::Circle {
                    center: pt(0.0, 0.0),
                    radius: r,
                },
            );
            s.commit("circle", vec![c]).unwrap();
            ids.push(id);
        }
        let (big, small) = (ids[0], ids[1]);
        let mut fill = Formula::default();
        fill.push(property(
            crate::harness_special::COLOR_KEY,
            "Color",
            Type::Text,
        ))
        .unwrap();
        let mut stripe = Formula::default();
        stripe
            .push(property(
                crate::harness_pins::STRIPE_COLOR_KEY,
                "Stripe color",
                Type::Text,
            ))
            .unwrap();
        let mut multi = Formula::default();
        multi
            .push(property(
                crate::harness_pins::MULTI_COLOR_KEY,
                "Multi-color",
                Type::Bool,
            ))
            .unwrap();
        for (id, key, f) in [
            (big, "fill_color", fill),
            (small, "fill_color", stripe),
            (small, "visible", multi.clone()),
        ] {
            let c = set_formula(s.doc.get(id).unwrap(), key, Some(f)).unwrap();
            s.commit("formula", vec![c]).unwrap();
        }
        // A text formula on a circle, or a visible formula ending in text, is refused.
        assert!(set_formula(s.doc.get(big).unwrap(), "text", Some(multi.clone())).is_err());
        let mut text = Formula::default();
        text.push(Step::Text("x".into())).unwrap();
        assert!(set_formula(s.doc.get(big).unwrap(), "visible", Some(text)).is_err());
        let wire = item(&mut s, root, ItemType::Wire, "W-RD");
        s.commit(
            "colours",
            vec![
                Change::set(
                    wire,
                    crate::harness_special::COLOR_KEY,
                    Value::MlText(crate::value::MlText::single(
                        crate::value::Lang::new("en"),
                        "RD",
                    )),
                ),
                Change::set(
                    wire,
                    crate::harness_pins::STRIPE_COLOR_KEY,
                    Value::Text("WH".into()),
                ),
            ],
        )
        .unwrap();
        let fmt = crate::value::DisplayFormat::new(
            crate::value::Lang::new("en"),
            crate::value::Lang::new("en"),
        );
        let shown = |doc: &Document| {
            let env = Env {
                doc,
                object: None,
                part: doc.get(wire),
                document: None,
                project: None,
                format: &fmt,
            };
            let page = ObjectId::new();
            let (window, by) =
                w2::placed_window(doc, sym, w2::Use::Nailboard, pt(9.0, 9.0), 0.0).unwrap();
            w2::drawing(doc, window, page, &by, &env)
                .iter()
                .map(|(_, o)| {
                    let Some(Shape::Circle { radius, .. }) = crate::graphics::shape_of(o) else {
                        panic!("a circle")
                    };
                    let color = o.get(crate::format::FILL_COLOR_KEY).cloned();
                    (*radius, color)
                })
                .collect::<Vec<_>>()
        };
        let index = |name: &str| {
            let c = crate::connection_data::rgba(name).unwrap();
            let rgb = [c[0], c[1], c[2]].map(|x| (x * 255.0).round() as u8);
            Some(Value::Int(crate::color::nearest_index(rgb).into()))
        };
        // T10.28 AC: a plain wire shows only the big circle, in its colour.
        assert_eq!(shown(&s.doc), [(5.0, index("RD"))]);
        // A multi-colour wire shows the stripe circle too.
        s.commit(
            "multi",
            vec![Change::set(
                wire,
                crate::harness_pins::MULTI_COLOR_KEY,
                Value::Bool(true),
            )],
        )
        .unwrap();
        assert_eq!(shown(&s.doc), [(5.0, index("RD")), (2.0, index("WH"))]);
        // Clear removes a formula.
        let c = set_formula(s.doc.get(small).unwrap(), "visible", None).unwrap();
        s.commit("clear", vec![c]).unwrap();
        assert!(!formulas(s.doc.get(small).unwrap()).contains_key("visible"));
    }
}
