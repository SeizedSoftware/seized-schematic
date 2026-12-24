//! Settings kept in a harness document (spec HDOC-073, HDOC-074, HDOC-075): one table of
//! what a document can be told, its choices and its defaults. The settings page and the
//! property registry read the table, so a setting is declared once; whoever acts on one
//! asks here for its value. Settings that are no single value (extra lengths by ranges,
//! name templates, translation) keep their own editors.

use crate::command::Change;
use crate::harness_hub as hh;
use crate::harness_library::ItemType;
use crate::harness_paths::{self as hpa, PathKind};
use crate::harness_project::DocKind;
use crate::harness_routing as hr;
use crate::object::{Document, Object, ObjectId};
use crate::value::{Value, ValueType};

/// Which documents have a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Docs {
    /// Workspaces and workdesks.
    Space,
    Workdesk,
    Nailboard,
    /// Nailboards, cable drawings and reports.
    Output,
}

impl Docs {
    pub fn has(self, k: DocKind) -> bool {
        match self {
            Docs::Space => k.is_3d(),
            Docs::Workdesk => k == DocKind::Workdesk,
            Docs::Nailboard => k == DocKind::Nailboard,
            Docs::Output => matches!(
                k,
                DocKind::Nailboard | DocKind::CableDrawing | DocKind::Report
            ),
        }
    }
}

/// What a setting holds, with its default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Bool(bool),
    Dec {
        min: f64,
        max: f64,
        default: f64,
        unit: &'static str,
    },
    /// `#rrggbb` or a colour code; empty is the program's own colour.
    Color,
    Text(&'static str),
    /// Keys and labels; the first is the default.
    Choice(&'static [(&'static str, &'static str)]),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pref {
    pub key: &'static str,
    pub docs: Docs,
    pub section: &'static str,
    pub label: &'static str,
    /// Why one would change it, shown as the field's tooltip.
    pub help: &'static str,
    pub kind: Kind,
}

impl Pref {
    pub fn value_type(&self) -> ValueType {
        match self.kind {
            Kind::Bool(_) => ValueType::Bool,
            Kind::Dec { .. } => ValueType::Dec,
            _ => ValueType::Text,
        }
    }
}

pub const BUNDLE_COLOR_KEY: &str = "harness_document.bundle_color";
pub const TWIST_COLOR_KEY: &str = "harness_document.twist_color";
pub const TRAY_COLOR_KEY: &str = "harness_document.tray_color";
pub const DUCT_COLOR_KEY: &str = "harness_document.duct_color";
pub const TWIST_FACTOR_KEY: &str = "harness_document.twist_factor";
pub const TRUE_CONTENT_KEY: &str = "harness_document.true_bundle_content";
pub const HEIGHT_PIN_KEY: &str = "harness_document.height_pin";
pub const PIN_CENTRE: &str = "centre";
pub const PIN_TOP: &str = "top";

pub const PREVIEW_KEY: &str = "harness_document.preview_view";
pub const PREVIEW_CURRENT: &str = "current";
pub const PREVIEW_BACKGROUND: &str = "background";

pub const WIRE_DIMENSIONS_KEY: &str = "harness_document.dimension_wires";
pub const BUNDLE_DIMENSIONS_KEY: &str = "harness_document.dimension_bundles";
pub const CABLE_DIMENSIONS_KEY: &str = "harness_document.dimension_cables";
pub const RIBBON_DIMENSIONS_KEY: &str = "harness_document.dimension_ribbon_cables";

pub const PROPAGATE_OPTIONS_KEY: &str = "harness_document.auto_propagate_options";
pub const ROUTE_VISIBLE_KEY: &str = "harness_document.auto_route_visible";
pub const BRANCH_POINTS_KEY: &str = "harness_document.auto_route_branch_points";
pub const ONE_TERMINAL_KEY: &str = "harness_document.one_terminal_for_wires";

pub const POINT_RATIO_KEY: &str = "harness_document.point_ratio";
pub const PARENT_COLOR_KEY: &str = "harness_document.point_parent_color";
pub const AUX_COLOR_KEY: &str = "harness_document.aux_pin_color";
pub const AUX_RADIUS_KEY: &str = "harness_document.aux_pin_radius";
pub const CABLE_OFFSET_KEY: &str = "harness_document.cable_end_offset";

/// A template of the document keeps its free properties (HPRJ-033).
pub const TEMPLATE_FREE_KEY: &str = "harness_document.template_free_properties";
pub const NAIL_SIZE_KEY: &str = "harness_document.nail_size";
pub const NAIL_SYMBOL_KEY: &str = "harness_document.nail_symbol";
pub const TYPE_PREFIX_KEY: &str = "harness_document.type_prefix";
pub const PREFIX_DELIMITER_KEY: &str = "harness_document.type_prefix_delimiter";

const ORGANIZERS: &str = "Organizers";
const AUTOMATISMS: &str = "Automatisms";
const LENGTHS: &str = "Lengths";
const POINTS: &str = "Control points";
const DIMENSIONS: &str = "Active dimensions of new objects";

const fn pref(
    key: &'static str,
    docs: Docs,
    section: &'static str,
    label: &'static str,
    help: &'static str,
    kind: Kind,
) -> Pref {
    Pref {
        key,
        docs,
        section,
        label,
        help,
        kind,
    }
}

const fn mm(max: f64, default: f64) -> Kind {
    Kind::Dec {
        min: 0.0,
        max,
        default,
        unit: "mm",
    }
}

/// Every setting, in the order the page shows them.
pub const ALL: &[Pref] = &[
    pref(
        hr::DIAMETER_METHOD_KEY,
        Docs::Space,
        ORGANIZERS,
        "Diameter calculation",
        "Virtual placing lays the content out circle by circle: closer to the real bundle, slower",
        Kind::Choice(&[("", "By the table"), (hr::VIRTUAL, "By virtual placing")]),
    ),
    pref(
        BUNDLE_COLOR_KEY,
        Docs::Space,
        ORGANIZERS,
        "Colour of new bundles",
        "Bundles that exist keep their colour",
        Kind::Color,
    ),
    pref(
        TWIST_COLOR_KEY,
        Docs::Space,
        ORGANIZERS,
        "Colour of new twists",
        "Twists that exist keep their colour",
        Kind::Color,
    ),
    pref(
        TRAY_COLOR_KEY,
        Docs::Space,
        ORGANIZERS,
        "Colour of new cable trays",
        "Cable trays that exist keep their colour",
        Kind::Color,
    ),
    pref(
        DUCT_COLOR_KEY,
        Docs::Space,
        ORGANIZERS,
        "Colour of new cable ducts",
        "Cable ducts that exist keep their colour",
        Kind::Color,
    ),
    pref(
        TWIST_FACTOR_KEY,
        Docs::Space,
        ORGANIZERS,
        "Twist factor of new twists",
        "How much longer the content of a twist is than the twist itself",
        Kind::Dec {
            min: 1.0,
            max: 10.0,
            default: 1.0,
            unit: "",
        },
    ),
    pref(
        TRUE_CONTENT_KEY,
        Docs::Space,
        ORGANIZERS,
        "New bundles show their true content",
        "The wires and cables inside are drawn instead of one tube",
        Kind::Bool(false),
    ),
    pref(
        HEIGHT_PIN_KEY,
        Docs::Space,
        ORGANIZERS,
        "What stays when a cable tray's height changes",
        "The other sides of the tray move",
        Kind::Choice(&[
            ("", "The bottom"),
            (PIN_CENTRE, "The middle"),
            (PIN_TOP, "The top"),
        ]),
    ),
    pref(
        PREVIEW_KEY,
        Docs::Space,
        "Preview",
        "View of the preview",
        "The current view is the one the document was last seen in",
        Kind::Choice(&[
            ("", "All objects, in the project's preview layout"),
            (PREVIEW_CURRENT, "The current view"),
            (PREVIEW_BACKGROUND, "Fitted to the background"),
        ]),
    ),
    pref(
        WIRE_DIMENSIONS_KEY,
        Docs::Workdesk,
        DIMENSIONS,
        "Wires",
        "",
        Kind::Bool(true),
    ),
    pref(
        BUNDLE_DIMENSIONS_KEY,
        Docs::Workdesk,
        DIMENSIONS,
        "Bundles",
        "",
        Kind::Bool(true),
    ),
    pref(
        CABLE_DIMENSIONS_KEY,
        Docs::Workdesk,
        DIMENSIONS,
        "Cables",
        "",
        Kind::Bool(true),
    ),
    pref(
        RIBBON_DIMENSIONS_KEY,
        Docs::Workdesk,
        DIMENSIONS,
        "Ribbon cables",
        "",
        Kind::Bool(true),
    ),
    pref(
        hh::AUTO_PLACE_KEY,
        Docs::Space,
        AUTOMATISMS,
        "Auto place connections",
        "Connections of the hub are placed as soon as both their ends are; those of cables stay for you to place",
        Kind::Bool(false),
    ),
    pref(
        crate::harness_groups::AUTO_PROPAGATE_KEY,
        Docs::Space,
        AUTOMATISMS,
        "Auto propagate wire harness affiliation",
        "An object put into a wire harness takes along what is connected to it",
        Kind::Bool(true),
    ),
    pref(
        PROPAGATE_OPTIONS_KEY,
        Docs::Space,
        AUTOMATISMS,
        "Auto propagate electrical options through bundles",
        "What runs through a bundle takes the electrical options the bundle is given",
        Kind::Bool(false),
    ),
    pref(
        hr::THRESHOLD_KEY,
        Docs::Space,
        AUTOMATISMS,
        "Connection threshold",
        "Auto routing bridges gaps up to this; 0 bridges none",
        mm(10_000.0, hr::DEFAULT_THRESHOLD),
    ),
    pref(
        ROUTE_VISIBLE_KEY,
        Docs::Space,
        AUTOMATISMS,
        "Auto route through visible organizers only",
        "Hidden bundles, cables, trays and ducts are passed by",
        Kind::Bool(false),
    ),
    pref(
        BRANCH_POINTS_KEY,
        Docs::Space,
        AUTOMATISMS,
        "Auto routing enters and leaves at control points",
        "Off, a path enters and leaves an organizer at its two ends only",
        Kind::Bool(true),
    ),
    pref(
        ONE_TERMINAL_KEY,
        Docs::Space,
        AUTOMATISMS,
        "One wire terminal for all wires on a pin",
        "It counts once in the bill of materials; off, each wire end gets its own",
        Kind::Bool(false),
    ),
    pref(
        hr::EXTRA_LENGTH_KEY,
        Docs::Space,
        LENGTHS,
        "Extra length",
        "Added to every wire and cable",
        mm(100_000.0, 0.0),
    ),
    pref(
        hh::END_DISTANCE_KEY,
        Docs::Space,
        LENGTHS,
        "End-point distance",
        "How far wires placed from the hub run straight out of their pins",
        mm(10_000.0, hh::DEFAULT_END_DISTANCE),
    ),
    pref(
        CABLE_OFFSET_KEY,
        Docs::Space,
        LENGTHS,
        "Cable end offset",
        "A cable's sheath is drawn ending this far before the pin it is on",
        mm(10_000.0, 0.0),
    ),
    pref(
        POINT_RATIO_KEY,
        Docs::Space,
        POINTS,
        "Control point size",
        "Compared with the diameter of the path",
        Kind::Dec {
            min: 10.0,
            max: 1000.0,
            default: 120.0,
            unit: "%",
        },
    ),
    pref(
        PARENT_COLOR_KEY,
        Docs::Space,
        POINTS,
        "Control points in their path's colour",
        "Off, they take the end point colour of your settings",
        Kind::Bool(false),
    ),
    pref(
        crate::harness_organizers::SHARED_COLOR_KEY,
        Docs::Space,
        POINTS,
        "Shared point colour",
        "Points two organizers have in common",
        Kind::Color,
    ),
    pref(
        AUX_COLOR_KEY,
        Docs::Space,
        POINTS,
        "Auxiliary pin colour",
        "",
        Kind::Color,
    ),
    pref(
        AUX_RADIUS_KEY,
        Docs::Space,
        POINTS,
        "Smallest auxiliary pin radius",
        "An auxiliary pin grows with the wires on it",
        mm(1000.0, 2.0),
    ),
    pref(
        TEMPLATE_FREE_KEY,
        Docs::Space,
        "Template",
        "Save with free properties",
        "A template made of this document keeps its free properties",
        Kind::Bool(false),
    ),
    pref(
        NAIL_SIZE_KEY,
        Docs::Nailboard,
        "Nails",
        "Size of new nails",
        "",
        mm(1000.0, crate::harness_board_bound::NAIL_SIZE),
    ),
    pref(
        NAIL_SYMBOL_KEY,
        Docs::Nailboard,
        "Nails",
        "Symbol of new nails",
        "Empty draws a circle of the size",
        Kind::Text(""),
    ),
    pref(
        TYPE_PREFIX_KEY,
        Docs::Output,
        "Texts",
        "Object type before the names of free properties",
        "Tells free properties of the same name on wires and connectors apart",
        Kind::Bool(false),
    ),
    pref(
        PREFIX_DELIMITER_KEY,
        Docs::Output,
        "Texts",
        "Between type and name",
        "",
        Kind::Text("."),
    ),
];

/// The setting stored under `key`.
pub fn of(key: &str) -> &'static Pref {
    ALL.iter()
        .find(|p| p.key == key)
        .unwrap_or_else(|| panic!("{key} is no document setting"))
}

/// Whether the switch `key` of document `d` is on.
pub fn on(d: &Object, key: &str) -> bool {
    let Kind::Bool(default) = of(key).kind else {
        panic!("{key} is no switch")
    };
    d.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// The number `key` of document `d`, within its bounds.
pub fn dec(d: &Object, key: &str) -> f64 {
    let Kind::Dec {
        min, max, default, ..
    } = of(key).kind
    else {
        panic!("{key} is no number")
    };
    d.get(key)
        .and_then(Value::as_dec)
        .map_or(default, |v| v.clamp(min, max))
}

/// The text, choice or colour `key` of document `d`.
pub fn text(d: &Object, key: &str) -> String {
    match (d.get(key), of(key).kind) {
        (Some(_), _) => d.text(key).to_string(),
        (None, Kind::Text(default)) => default.into(),
        _ => String::new(),
    }
}

/// The colour `key` of document `d`; none for the program's own.
pub fn color(d: &Object, key: &str) -> Option<[f32; 4]> {
    crate::connection_data::rgba(d.text(key))
}

/// The change setting `p` of document `document` to `value`; a value `p` cannot take is
/// refused, its default stored as nothing so that a later default reaches the document.
pub fn set(document: ObjectId, p: &Pref, value: Value) -> Result<Change, String> {
    let default = match (p.kind, &value) {
        (Kind::Bool(d), Value::Bool(v)) => d == *v,
        (Kind::Dec { min, max, .. }, Value::Dec(v)) if !(min..=max).contains(v) => {
            return Err(format!("{} goes from {min} to {max}", p.label));
        }
        (Kind::Dec { default, .. }, Value::Dec(v)) => default == *v,
        (Kind::Color, Value::Text(t)) => {
            if !t.is_empty() && crate::connection_data::rgba(t).is_none() {
                return Err(format!("{t} is no colour"));
            }
            t.is_empty()
        }
        (Kind::Text(d), Value::Text(t)) => d == t,
        (Kind::Choice(all), Value::Text(t)) => {
            if !all.iter().any(|(k, _)| k == t) {
                return Err(format!("{t} is no choice of {}", p.label));
            }
            all[0].0 == t
        }
        _ => return Err(format!("{} cannot hold this", p.label)),
    };
    Ok(Change::SetProp {
        id: document,
        key: p.key.into(),
        slot: 0,
        value: (!default).then_some(value),
    })
}

/// What a new path of `kind` made of `part` gets from its document's settings: its colour,
/// a bundle's drawing, and, where the document shows none, no active dimensions on its
/// `segments`.
pub fn new_path(
    doc: &Document,
    document: ObjectId,
    kind: PathKind,
    part: Option<(&str, &str)>,
) -> Vec<(&'static str, Value)> {
    let Some(d) = doc.get(document) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let color = match kind {
        PathKind::Bundle => Some(BUNDLE_COLOR_KEY),
        PathKind::Twist => Some(TWIST_COLOR_KEY),
        PathKind::Tray => Some(TRAY_COLOR_KEY),
        PathKind::Duct => Some(DUCT_COLOR_KEY),
        PathKind::Wire | PathKind::Cable => None,
    };
    if let Some(c) = color.map(|k| text(d, k)).filter(|c| !c.is_empty()) {
        out.push((hpa::COLOR_KEY, Value::Text(c)));
    }
    if kind == PathKind::Bundle && on(d, TRUE_CONTENT_KEY) {
        out.push((hpa::TRUE_CONTENT_KEY, Value::Bool(true)));
    }
    if kind == PathKind::Twist {
        out.push((hpa::TWIST_FACTOR_KEY, Value::Dec(dec(d, TWIST_FACTOR_KEY))));
    }
    let ribbon = || {
        part.and_then(|(n, v)| crate::part_reference::stored(doc, n, v))
            .and_then(crate::harness_library::item_type)
            == Some(ItemType::RibbonCable)
    };
    let shown = match kind {
        PathKind::Wire => on(d, WIRE_DIMENSIONS_KEY),
        PathKind::Cable if ribbon() => on(d, RIBBON_DIMENSIONS_KEY),
        PathKind::Cable => on(d, CABLE_DIMENSIONS_KEY),
        _ => on(d, BUNDLE_DIMENSIONS_KEY),
    };
    if !shown {
        use crate::harness_workdesk::{ALL_SEGMENTS, DIM_DELETED_KEY};
        out.push((DIM_DELETED_KEY, Value::Text(ALL_SEGMENTS.into())));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_paths::{Draft, End, EndSide};
    use crate::harness_project as hpj;
    use crate::harness_trays as ct;
    use seized_geom::harness_path::Interpolation;

    fn space(kind: DocKind) -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let mut d = Object::new(hpj::DOCUMENT_CLASS);
        d.props
            .insert_raw(hpj::KIND_KEY, 0, Value::Text(kind.key().into()));
        let id = d.id;
        doc.insert(d);
        (doc, id)
    }

    fn change(doc: &mut Document, d: ObjectId, key: &str, v: Value) {
        let c = set(d, of(key), v).unwrap();
        apply_raw(doc, vec![c]);
    }

    fn path(doc: &mut Document, d: ObjectId, kind: PathKind, pts: &[[f64; 3]]) -> ObjectId {
        let mut x = Draft::new(kind, Interpolation::RoundedCorners);
        x.start = Some(End::Free(pts[0]));
        x.points = pts[1..pts.len() - 1].to_vec();
        let end = End::Free(pts[pts.len() - 1]);
        let (id, cs) = hpa::finish(doc, d, &x, end, None).unwrap();
        apply_raw(doc, cs);
        id
    }

    #[test]
    fn every_setting_is_declared_once_and_starts_at_its_default() {
        let (doc, d) = space(DocKind::Workdesk);
        let d = doc.get(d).unwrap();
        for (k, p) in ALL.iter().enumerate() {
            assert!(ALL[..k].iter().all(|q| q.key != p.key), "{}", p.key);
            let def = crate::props::PropertyRegistry::shared()
                .get(hpj::DOCUMENT_CLASS, p.key)
                .unwrap_or_else(|| panic!("{} is not declared", p.key));
            assert_eq!(def.value_type, p.value_type(), "{}", p.key);
            let v = match p.kind {
                Kind::Bool(b) => {
                    assert_eq!(on(d, p.key), b);
                    Value::Bool(b)
                }
                Kind::Dec { default, .. } => {
                    assert_eq!(dec(d, p.key), default);
                    Value::Dec(default)
                }
                _ => Value::Text(text(d, p.key)),
            };
            // A default is stored as nothing.
            let c = set(d.id, p, v).unwrap();
            assert!(matches!(c, Change::SetProp { value: None, .. }), "{c:?}");
        }
        let ratio = of(POINT_RATIO_KEY);
        assert!(set(d.id, ratio, Value::Dec(5.0)).is_err());
        assert!(set(d.id, of(BUNDLE_COLOR_KEY), Value::Text("mud".into())).is_err());
        assert!(set(d.id, of(HEIGHT_PIN_KEY), Value::Text("side".into())).is_err());
    }

    #[test]
    fn new_organizers_take_what_the_document_says() {
        // HDOC-073.
        let (mut doc, d) = space(DocKind::Workdesk);
        let pts = [[0.0; 3], [50.0, 0.0, 0.0], [100.0, 0.0, 0.0]];
        let plain = path(&mut doc, d, PathKind::Bundle, &pts);
        change(&mut doc, d, BUNDLE_COLOR_KEY, Value::Text("#102030".into()));
        change(&mut doc, d, TWIST_FACTOR_KEY, Value::Dec(1.2));
        change(&mut doc, d, TRUE_CONTENT_KEY, Value::Bool(true));
        change(&mut doc, d, BUNDLE_DIMENSIONS_KEY, Value::Bool(false));
        let b = path(&mut doc, d, PathKind::Bundle, &pts);
        let t = path(&mut doc, d, PathKind::Twist, &pts);
        let get = |id| doc.get(id).unwrap();
        assert_eq!(get(plain).text(hpa::COLOR_KEY), hpa::DEFAULT_BUNDLE_COLOR);
        assert_eq!(get(b).text(hpa::COLOR_KEY), "#102030");
        assert_eq!(get(b).get(hpa::TRUE_CONTENT_KEY), Some(&Value::Bool(true)));
        assert_eq!(hpa::twist_factor(get(t)), 1.2);
        use crate::harness_workdesk as wd;
        assert_eq!(wd::dimensions(&doc, get(plain)).len(), 2);
        assert!(wd::dimensions(&doc, get(b)).is_empty());
    }

    #[test]
    fn a_trays_height_grows_from_the_side_the_document_holds() {
        // HDOC-073: the path runs along the tray's bottom.
        for (pin, z) in [("", 0.0), (PIN_CENTRE, -20.0), (PIN_TOP, -40.0)] {
            let (mut doc, d) = space(DocKind::Workspace);
            change(&mut doc, d, HEIGHT_PIN_KEY, Value::Text(pin.into()));
            let tray = ct::Tray {
                height: 60.0,
                ..Default::default()
            };
            let pts = [[0.0; 3], [500.0, 0.0, 0.0], [500.0, 500.0, 0.0]];
            let (id, cs) = ct::place(&doc, d, tray, &pts).unwrap();
            apply_raw(&mut doc, cs);
            let cs = ct::set_height(&doc, id, 100.0).unwrap();
            apply_raw(&mut doc, cs);
            let o = doc.get(id).unwrap();
            assert_eq!(ct::dimensions(o).height, 100.0);
            for p in hpa::points(&doc, o) {
                assert!((p.at.z - z).abs() < 1e-9, "{pin}: {:?}", p.at);
            }
            assert!(ct::set_height(&doc, id, 0.0).is_err());
        }
    }

    /// Two bundles, the lower one shorter, and a wire beside them.
    fn two_ways(doc: &mut Document, d: ObjectId) -> (ObjectId, ObjectId, ObjectId) {
        let near = [[0.0; 3], [100.0, 0.0, 0.0], [200.0, 0.0, 0.0]];
        let far = near.map(|p| [p[0], 300.0, 0.0]);
        let near = path(doc, d, PathKind::Bundle, &near);
        let far = path(doc, d, PathKind::Bundle, &far);
        let mut x = Draft::new(PathKind::Wire, Interpolation::RoundedCorners);
        let (a, c) = hpa::add_aux_pin(doc, d, [100.0, 10.0, 0.0]);
        apply_raw(doc, vec![c]);
        let (b, c) = hpa::add_aux_pin(doc, d, [200.0, 10.0, 0.0]);
        apply_raw(doc, vec![c]);
        x.start = Some(End::Aux(a));
        let (w, cs) = hpa::finish(doc, d, &x, End::Aux(b), None).unwrap();
        apply_raw(doc, cs);
        (near, far, w)
    }

    fn route(doc: &Document, d: ObjectId, w: ObjectId) -> Option<Vec<ObjectId>> {
        let t = hr::Targets {
            into_bundles: true,
            ..Default::default()
        };
        let cs = hr::auto_route(doc, d, w, &t).ok()?;
        let mut doc = doc.clone();
        apply_raw(&mut doc, cs);
        let through = hr::routed(doc.get(w).unwrap());
        Some(through.iter().map(|s| s.organizer).collect())
    }

    #[test]
    fn auto_routing_honours_visible_only_and_the_branch_points() {
        // HDOC-074.
        let (mut doc, d) = space(DocKind::Workspace);
        let (near, far, w) = two_ways(&mut doc, d);
        // From the middle of the near bundle to its end: one segment.
        assert_eq!(route(&doc, d, w), Some(vec![near]));
        apply_raw(
            &mut doc,
            vec![Change::set(
                near,
                crate::harness_doc::HIDDEN_KEY,
                Value::Bool(true),
            )],
        );
        assert_eq!(route(&doc, d, w), Some(vec![near]));
        change(&mut doc, d, ROUTE_VISIBLE_KEY, Value::Bool(true));
        assert_eq!(route(&doc, d, w), Some(vec![far]));
        // Entering at ends only, both ends of the wire find the same one: no way.
        change(&mut doc, d, ROUTE_VISIBLE_KEY, Value::Bool(false));
        change(&mut doc, d, BRANCH_POINTS_KEY, Value::Bool(false));
        let through = route(&doc, d, w);
        assert_ne!(through, Some(vec![near]), "entered at a control point");
    }

    #[test]
    fn electrical_options_run_through_a_bundle_and_its_content_is_drawn() {
        // HDOC-073, HDOC-074.
        use crate::harness_course::{Drawn, drawn as all};
        use crate::harness_options as op;
        let (mut doc, d) = space(DocKind::Workspace);
        let (near, _, w) = two_ways(&mut doc, d);
        let t = hr::Targets {
            into_bundles: true,
            ..Default::default()
        };
        let cs = hr::auto_route(&doc, d, w, &t).unwrap();
        apply_raw(&mut doc, cs);
        let (_, c) = op::add_option(&doc, "Winch", "").unwrap();
        apply_raw(&mut doc, vec![c]);
        let names = ["Winch".to_string()];
        assert_eq!(op::set_object_options(&doc, near, &names).unwrap().len(), 1);
        change(&mut doc, d, PROPAGATE_OPTIONS_KEY, Value::Bool(true));
        let cs = op::set_object_options(&doc, near, &names).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(op::object_options(doc.get(w).unwrap()), names);

        let drawn = |doc: &Document| {
            let mut v = all(doc, d, &|_| true);
            v.retain(|x| x.within == Some(near));
            v
        };
        assert!(drawn(&doc).is_empty());
        apply_raw(
            &mut doc,
            vec![Change::set(near, hpa::TRUE_CONTENT_KEY, Value::Bool(true))],
        );
        let content = drawn(&doc);
        assert_eq!(content.len(), 1);
        assert_eq!(content[0].path, w);
        // The wire is in the second half of the bundle only.
        let least = |d: &Drawn| d.line.iter().map(|p| p.x).fold(f64::MAX, f64::min);
        assert!((least(&content[0]) - 100.0).abs() < 1.0);
    }

    #[test]
    fn a_cables_sheath_ends_before_the_pins_it_is_on() {
        // HDOC-074: only where it is on a pin.
        use crate::harness_doc_exchange as hx;
        use seized_geom::view3d::v3;
        let (mut doc, d) = space(DocKind::Workspace);
        let pts = [[0.0; 3], [100.0, 0.0, 0.0]];
        let id = path(&mut doc, d, PathKind::Cable, &pts);
        let on = End::Pin {
            placement: ObjectId::new(),
            pin: ObjectId::new(),
        };
        apply_raw(&mut doc, hpa::end_changes(id, EndSide::A, on));
        change(&mut doc, d, CABLE_OFFSET_KEY, Value::Dec(15.0));
        let line = |doc: &Document, l: f64| {
            let line = vec![v3(0.0, 0.0, 0.0), v3(l, 0.0, 0.0)];
            hx::sheath_line(doc, doc.get(id).unwrap(), line)
        };
        assert_eq!(line(&doc, 100.0), [v3(15.0, 0.0, 0.0), v3(100.0, 0.0, 0.0)]);
        // Too short to be cut: drawn whole.
        assert_eq!(line(&doc, 10.0).len(), 2);
        assert_eq!(line(&doc, 10.0)[0], v3(0.0, 0.0, 0.0));
    }
}
