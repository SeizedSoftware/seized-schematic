//! Cables and shields (T4.20, ADR-0057; spec CAB-001…010, CAB-014, CAB-015, CAB-030).
//!
//! A cable is the functions of one DT whose definition reports a cable: cable definition
//! lines placed on pages (a function whose geometry is a line), and unplaced ones. A shield
//! is drawn the same way. A connection belongs to a cable when it carries the cable's DT,
//! which reaches it from connection definition points (ADR-0043): those the update places
//! where a definition line crosses a connection, or those placed by hand with the DT.

use std::collections::BTreeSet;

use seized_geom::{Point, Shape};

use crate::command::Change;
use crate::connection::{self, End};
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function};
use crate::function_definitions::ReportRole;
use crate::graphics::GEOMETRY_KEY;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A connection definition point's association (CAB-002): the cable or conduit its DT
/// names, an individual connection, which takes no DT from it,
/// or to a conduit, or a piping or hose line (FLU-032). A connection has its points'.
pub const ASSOCIATION_KEY: &str = "connection_association";
pub const ASSOCIATION_CABLE: i64 = 0;
pub const ASSOCIATION_INDIVIDUAL: i64 = 1;
pub const ASSOCIATION_CONDUIT: i64 = 2;
pub const ASSOCIATION_LINE: i64 = 3;

crate::format::choice_enum!(
    /// The values of [`ASSOCIATION_KEY`].
    Association {
        Cable = 0 => "Cable",
        Individual = 1 => "Individual connection",
        Conduit = 2 => "Conduit",
        Line = 3 => "Line",
    }
);

/// The association that definition points `points` give their connection: the first's that
/// says one.
pub fn association(points: &[&Object]) -> Option<Association> {
    let code = points
        .iter()
        .find_map(|p| p.get(ASSOCIATION_KEY).and_then(Value::as_int))?;
    Some(Association::from_code(code))
}
/// The definition line or shield that placed a definition point (CAB-002), internal.
pub const DEFINED_BY_KEY: &str = "cable_defined_by";
/// What a connection's shield is called (CAB-005).
pub const SHIELDED_BY_KEY: &str = "shielded_by";
/// The cable flags of CAB-007.
pub const USE_CONNECTED_KEY: &str = "use_connected_devices_as_source_and_target";
pub const EXCHANGE_KEY: &str = "cables_exchange_source_and_target";
/// The cable's source and target, derived (CAB-007).
pub const SOURCE_KEY: &str = "cables_source";
pub const TARGET_KEY: &str = "cables_target";
/// CAB-030 fields.
pub const TYPE_KEY: &str = "cable_conduit_type";
pub const CONNECTIONS_KEY: &str = "cable_conduit_number_of_connections";
pub const LENGTH_KEY: &str = "cable_conduit_length";
pub const LENGTH_UNIT_KEY: &str = "cable_conduit_unit_of_length";
pub const CROSS_SECTION_KEY: &str = "cable_conduit_cross_section_diameter";
pub const CROSS_SECTION_UNIT_KEY: &str = "cable_conduit_unit_for_cross_section_diameter";
pub const ALTERNATIVE_KEY: &str = "cable_conduit_alternative_cross_section_diameter";
pub const ALTERNATIVE_UNIT_KEY: &str = "cable_conduit_unit_for_alternative_cross_section_diameter";
pub const VOLTAGE_KEY: &str = "cables_voltage";
/// CAB-030 formatted properties for reports, derived from the fields above: the
/// cross-section with its unit ("1.5 mm²"), the alternative with its unit ("14 AWG"), the
/// number of connections and the cross-section ("4x1.5"), the same with the unit
/// ("4x1.5 mm²"), the type before it ("NYY-J 4x1.5 mm²") and that with the length
/// ("NYY-J 4x1.5 mm² 20 m").
pub const CROSS_SECTION_WITH_UNIT_KEY: &str = "cable_conduit_cross_section_diameter_with_unit";
pub const ALTERNATIVE_WITH_UNIT_KEY: &str =
    "cable_conduit_alternative_cross_section_diameter_with_unit";
pub const CONNECTIONS_CROSS_SECTION_KEY: &str =
    "cable_conduit_number_of_connections_and_cross_section";
pub const CONNECTIONS_CROSS_SECTION_UNIT_KEY: &str =
    "cable_conduit_number_of_connections_cross_section_diameter";
pub const TYPE_CONNECTIONS_KEY: &str = "cable_conduit_type_number_of_connections_cross_section";
pub const TYPE_CONNECTIONS_LENGTH_KEY: &str =
    "cable_conduit_type_number_of_connections_cross_section_computed";
pub const FORMATTED_KEYS: [&str; 6] = [
    CROSS_SECTION_WITH_UNIT_KEY,
    ALTERNATIVE_WITH_UNIT_KEY,
    CONNECTIONS_CROSS_SECTION_KEY,
    CONNECTIONS_CROSS_SECTION_UNIT_KEY,
    TYPE_CONNECTIONS_KEY,
    TYPE_CONNECTIONS_LENGTH_KEY,
];

/// CAB-019 project settings: the symbols of the definition points placed by cable
/// definition lines (and automatic generation) and by shields, on multi-line and on
/// single-line pages, written `library:number`.
/// The last is FLU-033's: the symbol of the points conduit definition lines place.
pub const POINT_SYMBOL_SETTINGS: [&str; 5] = [
    "project.cables.point_symbol_multi_line",
    "project.cables.point_symbol_single_line",
    "project.cables.shield_point_symbol_multi_line",
    "project.cables.shield_point_symbol_single_line",
    "project.devices.conduit.point_symbol",
];

/// The symbols of definition points placed for cables and shields (CAB-019), as (library,
/// number): for cables multi-line and single-line, then for shields, then for conduits
/// (FLU-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointSymbols(pub [(String, u32); 5]);

impl Default for PointSymbols {
    fn default() -> Self {
        let standard = || {
            (
                crate::connection_symbol::LIBRARY.to_string(),
                crate::connection_symbol::DEFINITION_POINT,
            )
        };
        PointSymbols([standard(), standard(), standard(), standard(), standard()])
    }
}

impl PointSymbols {
    /// From the settings; a value that does not read keeps the standard symbol.
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        let mut out = PointSymbols::default();
        for (k, key) in POINT_SYMBOL_SETTINGS.iter().enumerate() {
            if let Some((library, number)) = s.text(key).rsplit_once(':')
                && let Ok(number) = number.trim().parse()
                && !library.trim().is_empty()
            {
                out.0[k] = (library.trim().to_string(), number);
            }
        }
        out
    }

    /// The symbol for a point placed by definition line or shield `line` on `page`: a
    /// conduit's whatever the page (FLU-033).
    pub fn for_line(&self, line: &Object, page: &Object) -> (&str, u32) {
        if is_conduit(line) {
            let (library, number) = &self.0[4];
            return (library, *number);
        }
        self.for_page(is_shield(line), page)
    }

    /// The symbol for a point placed by a cable (`shield` false) or shield on `page`.
    pub fn for_page(&self, shield: bool, page: &Object) -> (&str, u32) {
        let single =
            crate::page::PageRef(page).page_type() == crate::page::PageType::SchematicSingleLine;
        let (library, number) = &self.0[usize::from(shield) * 2 + usize::from(single)];
        (library, *number)
    }
}

/// CAB-019 project settings: a blank between a cross-section or a length and its unit in
/// the combined properties.
pub const CROSS_SECTION_BLANK_SETTING: &str = "project.cables.cross_section_blank";
/// CAB-019: the measuring unit of cable lengths entered without one ("as in project"),
/// used where lengths are added up or reported; the schematic's entries stay as they are.
pub const LENGTH_UNIT_SETTING: &str = "project.cables.length_unit";
/// The units [`LENGTH_UNIT_SETTING`] offers.
pub const LENGTH_UNITS: [&str; 9] = ["mm", "cm", "dm", "m", "km", "ft", "yd", "inch", "mil"];

/// The project's measuring unit for cable lengths (CAB-019); metres when unset.
pub fn project_length_unit(s: &crate::settings::Settings) -> crate::connection_data::LengthUnit {
    crate::connection_data::LengthUnit::parse(&s.text(LENGTH_UNIT_SETTING))
        .unwrap_or(crate::connection_data::LengthUnit::M)
}

/// Cable `o`'s length unit: its own, or the project's for "as in project" (CAB-019).
pub fn length_unit_of(
    o: &Object,
    project: crate::connection_data::LengthUnit,
) -> crate::connection_data::LengthUnit {
    use crate::format::Choice;
    match crate::connection_data::LengthUnit::from_code(
        o.get(LENGTH_UNIT_KEY).and_then(Value::as_int).unwrap_or(0),
    ) {
        crate::connection_data::LengthUnit::AsInProject => project,
        u => u,
    }
}
pub const LENGTH_BLANK_SETTING: &str = "project.cables.length_blank";

/// How the formatted cable properties are written (CAB-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatOptions {
    pub cross_section_blank: bool,
    pub length_blank: bool,
    /// The unit written after a length entered "as in project" (CAB-019: in reports); none
    /// writes no unit.
    pub length_unit: Option<crate::connection_data::LengthUnit>,
}

impl Default for FormatOptions {
    fn default() -> Self {
        FormatOptions {
            cross_section_blank: true,
            length_blank: true,
            length_unit: None,
        }
    }
}

impl FormatOptions {
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        FormatOptions {
            cross_section_blank: s.bool(CROSS_SECTION_BLANK_SETTING),
            length_blank: s.bool(LENGTH_BLANK_SETTING),
            length_unit: None,
        }
    }
}

/// Formatted property `key` (one of [`FORMATTED_KEYS`]) of cable or shield function `o`
/// (CAB-030), its numbers shown as `f` says and units after them as `options` say; empty
/// when the values it joins are missing. A unit "as in project" or "undefined" is left out,
/// as on connections (CON-031).
pub fn formatted(
    o: &Object,
    key: &str,
    f: &crate::value::DisplayFormat,
    options: FormatOptions,
) -> String {
    use crate::connection_data::{CrossSectionUnit, LengthUnit};
    use crate::format::Choice;
    let get = |k: &str| {
        o.get(k)
            .map(|v| v.display(f).trim().to_string())
            .unwrap_or_default()
    };
    let code = |k: &str| o.get(k).and_then(Value::as_int).unwrap_or(0);
    let section_unit = |k: &str| match CrossSectionUnit::from_code(code(k)) {
        CrossSectionUnit::AsInProject | CrossSectionUnit::Undefined => String::new(),
        u => u.name().to_string(),
    };
    let length_unit = match LengthUnit::from_code(code(LENGTH_UNIT_KEY)) {
        LengthUnit::AsInProject => options
            .length_unit
            .map_or_else(String::new, |u| u.name().to_string()),
        u => u.name().to_string(),
    };
    let join = |parts: &[String]| {
        parts
            .iter()
            .filter(|p| !p.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    };
    // A value with its unit, a blank between or not; nothing without the value.
    let with_unit = |value: String, unit: String, blank: bool| {
        if value.is_empty() || unit.is_empty() {
            value
        } else if blank {
            format!("{value} {unit}")
        } else {
            format!("{value}{unit}")
        }
    };
    let cs = options.cross_section_blank;
    // "4x1.5": both or nothing.
    let count_section = {
        let (n, cs) = (get(CONNECTIONS_KEY), get(CROSS_SECTION_KEY));
        if n.is_empty() || cs.is_empty() {
            String::new()
        } else {
            format!("{n}x{cs}")
        }
    };
    let count_section_unit = with_unit(
        count_section.clone(),
        section_unit(CROSS_SECTION_UNIT_KEY),
        cs,
    );
    let typed = if count_section_unit.is_empty() {
        String::new()
    } else {
        join(&[get(TYPE_KEY), count_section_unit.clone()])
    };
    match key {
        CROSS_SECTION_WITH_UNIT_KEY => with_unit(
            get(CROSS_SECTION_KEY),
            section_unit(CROSS_SECTION_UNIT_KEY),
            cs,
        ),
        ALTERNATIVE_WITH_UNIT_KEY => {
            with_unit(get(ALTERNATIVE_KEY), section_unit(ALTERNATIVE_UNIT_KEY), cs)
        }
        CONNECTIONS_CROSS_SECTION_KEY => count_section,
        CONNECTIONS_CROSS_SECTION_UNIT_KEY => count_section_unit,
        TYPE_CONNECTIONS_KEY => typed,
        TYPE_CONNECTIONS_LENGTH_KEY if !typed.is_empty() => join(&[
            typed,
            with_unit(get(LENGTH_KEY), length_unit, options.length_blank),
        ]),
        _ => String::new(),
    }
}

crate::format::choice_enum!(
    /// Where a cable definition line or shield shows its DT (CAB-006): predefined
    /// arrangements worked out from the line as it is, so they follow when it is resized;
    /// the text extends away from the line's end it is placed at.
    Arrangement {
        AboveStart = 0 => "Above the start",
        UpperLeft = 1 => "Upper left",
        UpperRight = 2 => "Upper right",
        LowerLeft = 3 => "Lower left",
        LowerRight = 4 => "Lower right",
        NoDisplay = 5 => "No display",
        /// DEV-056: the line's centre as the base point.
        AboveMiddle = 6 => "Above the centre",
        /// Its own place: [`OFFSET_X_KEY`] and [`OFFSET_Y_KEY`] from the line's start (its
        /// insertion point), so it moves with it.
        UserDefined = 7 => "User defined",
    }
);

crate::format::choice_enum!(
    /// The angle of a cable's or shield's shown DT (CAB-006).
    LabelAngle {
        Deg0 = 0 => "0°",
        Deg90 = 90 => "90°",
        Deg180 = 180 => "180°",
        Deg270 = 270 => "270°",
    }
);

/// The arrangement of a cable's or shield's DT (CAB-006), an [`Arrangement`] code.
pub const ARRANGEMENT_KEY: &str = "cable_property_arrangement";
/// Its angle, a [`LabelAngle`] code.
pub const ANGLE_KEY: &str = "cable_property_angle";
/// The user-defined arrangement's offset from the line's start, mm.
pub const OFFSET_X_KEY: &str = "cable_property_offset_x";
pub const OFFSET_Y_KEY: &str = "cable_property_offset_y";

/// Where cable definition line or shield `o` shows its DT (CAB-006): the anchor, the text's
/// alignment there and its angle; none with "no display".
pub fn label_place(o: &Object) -> Option<(Point, crate::text::Alignment, f64)> {
    use crate::text::Alignment as A;
    let (a, b) = line_of(o)?;
    let code = |k: &str| o.get(k).and_then(Value::as_int).unwrap_or(0);
    let (at, alignment) = match Arrangement::from_code(code(ARRANGEMENT_KEY)) {
        Arrangement::NoDisplay => return None,
        Arrangement::AboveStart => (Point::new(a.x, a.y + 1.0), A::LowerLeft),
        Arrangement::UpperLeft => (Point::new(a.x, a.y + 1.0), A::LowerRight),
        Arrangement::UpperRight => (Point::new(b.x, b.y + 1.0), A::LowerLeft),
        Arrangement::LowerLeft => (Point::new(a.x, a.y - 1.0), A::UpperRight),
        Arrangement::LowerRight => (Point::new(b.x, b.y - 1.0), A::UpperLeft),
        Arrangement::UserDefined => {
            let offset = |k: &str| crate::format::number(o, k).unwrap_or(0.0);
            (
                Point::new(a.x + offset(OFFSET_X_KEY), a.y + offset(OFFSET_Y_KEY)),
                A::LowerLeft,
            )
        }
        Arrangement::AboveMiddle => (
            Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0 + 1.0),
            A::LowerCentre,
        ),
    };
    Some((
        at,
        alignment,
        LabelAngle::from_code(code(ANGLE_KEY)).code() as f64,
    ))
}

/// Whether definition point `o` is set to association Cable itself and placed by hand
/// (CAB-002): only such points hand a cable DT on along a row or take one.
fn explicit_cable(o: &Object) -> bool {
    o.class == crate::definition_point::CLASS
        && o.get(ASSOCIATION_KEY).and_then(Value::as_int) == Some(ASSOCIATION_CABLE)
        && o.text(DEFINED_BY_KEY).is_empty()
}

fn has_dt(o: &Object) -> bool {
    crate::identifier::DEVICE_BLOCKS
        .iter()
        .any(|b| !o.text(b.key()).is_empty())
}

/// The definition point whose cable DT point `p` inherits (CAB-002): with association
/// Cable and no DT of its own, the nearest such point lined up in the plot frame's search
/// direction (to the left or above), through points inheriting too, to one with a DT. The
/// DT is not written into `p`: its connection takes it at the update.
pub fn dt_source<'a>(doc: &'a Document, p: &Object) -> Option<&'a Object> {
    if !explicit_cable(p) || has_dt(p) {
        return None;
    }
    let page = p.parent?;
    let mut seen = vec![p.id];
    let mut current = doc.get(p.id)?;
    loop {
        let candidates = doc.children(page).filter(|o| explicit_cable(o));
        let next = crate::adoption::nearest_along(doc, current, candidates)?;
        if seen.contains(&next.id) {
            return None;
        }
        if has_dt(next) {
            return Some(next);
        }
        seen.push(next.id);
        current = next;
    }
}

/// The changes passing point `p`'s cable DT on when it stops giving it (CAB-002: set to
/// association Individual): the nearest point inheriting it takes it as its own, so the
/// points after it keep it.
pub fn release_dt(doc: &Document, p: &Object) -> Vec<Change> {
    if !explicit_cable(p) || !has_dt(p) {
        return Vec::new();
    }
    let Some(page) = p.parent else {
        return Vec::new();
    };
    let at = crate::component::insertion_point;
    let Some(from) = at(p) else {
        return Vec::new();
    };
    let heir = doc
        .children(page)
        .filter(|o| o.id != p.id && dt_source(doc, o).is_some_and(|s| s.id == p.id))
        .filter_map(|o| Some((o, at(o)?.distance(from))))
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.id.cmp(&b.0.id)));
    let Some((heir, _)) = heir else {
        return Vec::new();
    };
    crate::identifier::DEVICE_BLOCKS
        .iter()
        .filter(|b| !p.text(b.key()).is_empty())
        .map(|b| Change::set(heir.id, b.key(), Value::Text(p.text(b.key()).to_string())))
        .collect()
}

/// Project settings (CAB-008, CAB-010).
pub const FROM_CONNECTIONS_SETTING: &str = "project.cables.source_target_from_connections";
pub const PLUG_SEQUENCE_SETTING: &str = "project.cables.sort_by_plug_sequence";

fn role(o: &Object) -> Option<ReportRole> {
    if o.class != function::CLASS {
        return None;
    }
    Function(o).definition().map(|d| d.report)
}

pub fn is_cable(o: &Object) -> bool {
    role(o) == Some(ReportRole::Cable)
}

/// `changes`, which rename devices, with the connections of the cables among them (CAB-022):
/// a definition point or an unplaced connection holds its cable's DT itself and takes the
/// new one, else it would drop out of the cable. A cable of which only some definition
/// lines are renamed keeps its connections.
pub fn carry_connections(doc: &Document, mut changes: Vec<Change>) -> Vec<Change> {
    type Tag = Vec<(Block, String)>;
    let mut renamed: std::collections::BTreeMap<ObjectId, Tag> = Default::default();
    for c in &changes {
        let Change::SetProp { id, key, value, .. } = c else {
            continue;
        };
        let Some(o) = doc.get(*id).filter(|o| is_cable(o)) else {
            continue;
        };
        let tag = renamed
            .entry(*id)
            .or_insert_with(|| crate::device_tag::blocks_of(o));
        if let Some((_, v)) = tag.iter_mut().find(|(b, _)| b.key() == key) {
            *v = value
                .as_ref()
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string();
        }
    }
    let mut tags: std::collections::HashMap<Tag, Tag> = renamed
        .iter()
        .filter_map(|(id, new)| Some((crate::device_tag::blocks_of(doc.get(*id)?), new.clone())))
        .filter(|(old, new)| old != new)
        .collect();
    if tags.is_empty() {
        return changes;
    }
    for o in doc.of_class(function::CLASS) {
        if is_cable(o) && !renamed.contains_key(&o.id) {
            tags.remove(&crate::device_tag::blocks_of(o));
        }
    }
    let unplaced = connection::connections(doc)
        .map(|k| k.0)
        .filter(|k| crate::unplaced::is_unplaced(k));
    for o in doc.of_class(crate::definition_point::CLASS).chain(unplaced) {
        let old = crate::device_tag::blocks_of(o);
        let Some(new) = tags.get(&old) else { continue };
        for ((b, v), (_, was)) in new.iter().zip(&old) {
            if v != was {
                changes.push(Change::set(o.id, b.key(), Value::Text(v.clone())));
            }
        }
    }
    changes
}

pub fn is_shield(o: &Object) -> bool {
    role(o) == Some(ReportRole::Shield)
}

/// The definition of cable definition lines on topology pages (CAB-043): a cable like the
/// others, its line without a topology connection point.
pub const TOPOLOGY_CABLE: &str = "electrical_engineering/cable_antenna/cable/cable/topology_cable";

/// The group of the conduit, piping and hose line definitions (FLU-032).
pub const CONDUIT_GROUP: &str = "fluid_power/conduit_line/conduit_line/conduit_line";

crate::format::choice_enum!(
    /// The definitions of [`CONDUIT_GROUP`] (FLU-032).
    ConduitKind {
        Conduit = 1 => "Conduit definition",
        HoseLine = 2 => "Hose line definition",
        Piping = 3 => "Piping definition",
    }
);

impl ConduitKind {
    /// Its definition key.
    pub fn definition_key(self) -> String {
        let name = match self {
            ConduitKind::Conduit => "conduit_definition",
            ConduitKind::HoseLine => "hose_line_definition",
            ConduitKind::Piping => "piping_definition",
        };
        format!("{CONDUIT_GROUP}/{name}")
    }
}

/// Whether `o` is a conduit, piping or hose line (FLU-032): a cable of the fluid
/// "Conduit / line" definitions, which cable-specific navigators and reports leave out.
pub fn is_conduit(o: &Object) -> bool {
    o.class == function::CLASS && Function(o).definition_key().starts_with(CONDUIT_GROUP)
}

/// The definition key of cables, or of shields.
pub fn definition_key(shield: bool) -> Option<String> {
    let want = if shield {
        ReportRole::Shield
    } else {
        ReportRole::Cable
    };
    crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| d.report == want && !d.deprecated)
        .map(|d| d.key.clone())
}

/// The ends of a placed definition line or shield, left (or lower) end first.
/// RTE-010: a phase busbar drawn as a definition line is one too.
pub fn line_of(o: &Object) -> Option<(Point, Point)> {
    if !is_cable(o) && !is_shield(o) && !crate::phase_busbar::is_busbar(o) {
        return None;
    }
    match o.get(GEOMETRY_KEY)? {
        Value::Shape(Shape::Line { a, b }) => Some(if (a.x, a.y) <= (b.x, b.y) {
            (*a, *b)
        } else {
            (*b, *a)
        }),
        _ => None,
    }
}

/// How a conduit definition line is drawn (FLU-032): the hull round the hoses it bundles,
/// 2 mm wide with round ends, so that it reads as no cable. None for every other line.
pub fn conduit_outline(o: &Object) -> Option<Shape> {
    if Function(o).definition_key() != ConduitKind::Conduit.definition_key() {
        return None;
    }
    let (a, b) = line_of(o)?;
    let length = a.distance(b);
    if length < 1e-6 {
        return None;
    }
    let side = Point::new(-(b.y - a.y) / length, (b.x - a.x) / length);
    let beside = |p: Point, s: f64| Point::new(p.x + s * side.x, p.y + s * side.y);
    Some(Shape::Polyline {
        points: vec![
            beside(a, -1.0),
            beside(b, -1.0),
            beside(b, 1.0),
            beside(a, 1.0),
        ],
        closed: true,
        bulges: vec![0.0, 1.0, 0.0, 1.0],
    })
}

/// Whether a definition line runs neither horizontally nor vertically (CAB-003: allowed,
/// with a warning).
pub fn diagonal(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() > 1e-6 && (a.y - b.y).abs() > 1e-6
}

/// Whether the shield named `name` of cable `dt` (its device identifier) is external and
/// connected on both sides (CAB-005): a shield of that name and DT with representation
/// External, its shields of that name together taking two connections or more. The
/// connections it shields are then external connections.
pub fn external_shield(doc: &Document, dt: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let shields: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|o| is_shield(o) && shield_name(o) == name && o.text(Block::Device.key()) == dt)
        .collect();
    if !shields
        .iter()
        .any(|o| Function(o).representation() == function::Representation::External)
    {
        return false;
    }
    // One side each: two connections at the shields' point (a T-node at one shield, or
    // one at each of two same-named shields).
    connection::connections(doc)
        .filter(|c| {
            [c.source(), c.target()]
                .into_iter()
                .flatten()
                .any(|e| shields.iter().any(|o| o.id == e.function))
        })
        .count()
        >= 2
}

/// Whether connection `c` is shielded by an external shield connected on both sides
/// (CAB-005).
pub fn externally_shielded(doc: &Document, c: &Object) -> bool {
    external_shield(doc, c.text(Block::Device.key()), c.text(SHIELDED_BY_KEY))
}

/// A shield's name (CAB-005): its connection point designation.
pub fn shield_name(o: &Object) -> &str {
    o.props
        .get(crate::symbol::POINT_DESIGNATION, 1)
        .and_then(Value::as_text)
        .unwrap_or("")
}

/// A new cable definition line or shield from `a` to `b` on `page` (CAB-001, CAB-003,
/// CAB-005): a cable gets the next DT of online numbering, a shield none.
pub fn new_line(
    doc: &Document,
    page: ObjectId,
    a: Point,
    b: Point,
    shield: bool,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let page_obj = doc.get(page).ok_or("no such page")?;
    // FLU-032: on a fluid page the cable command draws a conduit definition line.
    let fluid = crate::trade::is_fluid_page(crate::page::PageRef(page_obj).page_type());
    let topology = crate::page::PageRef(page_obj).page_type() == crate::page::PageType::Topology;
    let key = if fluid && !shield {
        ConduitKind::Conduit.definition_key()
    } else if topology && !shield {
        TOPOLOGY_CABLE.into()
    } else {
        definition_key(shield).ok_or("no cable definition")?
    };
    place_line(doc, page, a, b, &key, shield, c)
}

/// A new phase busbar drawn from `a` to `b` on `page` (RTE-010): a definition line with
/// the next DT of online numbering, whose crossed connections become phase busbar
/// connections.
pub fn new_phase_busbar_line(
    doc: &Document,
    page: ObjectId,
    a: Point,
    b: Point,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let key = crate::phase_busbar::busbar_definition().ok_or("no phase busbar definition")?;
    place_line(doc, page, a, b, &key, false, c)
}

/// A definition line function of definition `key` from `a` to `b` on `page`: a shield is
/// dashed and takes no DT, any other line the next DT of online numbering.
fn place_line(
    doc: &Document,
    page: ObjectId,
    a: Point,
    b: Point,
    key: &str,
    shield: bool,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let page_obj = doc.get(page).ok_or("no such page")?;
    let fluid = crate::trade::is_fluid_page(crate::page::PageRef(page_obj).page_type());
    let mut tag: Vec<(Block, String)> = crate::identifier::DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device)
        .map(|b| (*b, page_obj.text(b.key()).to_string()))
        .collect();
    if !shield {
        let place = crate::numbering::Placement {
            blocks: &tag,
            page: Some(page_obj),
            at: Some(if (a.x, a.y) <= (b.x, b.y) { a } else { b }),
        };
        let identifier = c.online.identifier(key, "W").to_string();
        let id =
            crate::numbering::device_identifier(doc, &place, key, &identifier, &c.online, false)
                .unwrap_or_default();
        tag.push((Block::Device, id));
    }
    let (id, mut changes) = function::create(doc, page, key, &tag, c)?;
    if let Some(Change::Insert(o)) = changes.first_mut() {
        o.props
            .insert_raw(GEOMETRY_KEY, 0, Value::Shape(Shape::Line { a, b }));
        // FLU-006, CAB-043: the cable's representation is its page's.
        let r = match crate::page::PageRef(page_obj).page_type() {
            crate::page::PageType::SchematicSingleLine => function::Representation::SingleLine,
            crate::page::PageType::Topology => function::Representation::Topology,
            _ if fluid => function::Representation::FluidPower,
            _ => function::Representation::MultiLine,
        };
        o.props
            .insert_raw(function::REPRESENTATION_KEY, 0, Value::Int(r.code()));
        if shield {
            use crate::format::Choice;
            o.props.insert_raw(
                crate::format::LINE_TYPE_KEY,
                0,
                Value::Int(crate::format::LineType::Dashed.code()),
            );
        }
    }
    Ok((id, changes))
}

/// The cable a new definition line from `a` to `b` on `page` meets first (CAB-013): of the
/// connections the line crosses, in order from `a`, the first that already belongs to a
/// cable; its DT blocks. None when every crossed connection is free.
pub fn crossed_cable(
    doc: &Document,
    page: ObjectId,
    a: Point,
    b: Point,
    options: &connection::Options,
    c: &Completion,
) -> Option<Vec<(Block, String)>> {
    let pages = BTreeSet::from([page]);
    let mut hits: Vec<(f64, (connection::End, connection::End))> =
        connection::derive(doc, &pages, options)
            .into_iter()
            .filter_map(|w| {
                let at = w
                    .lines
                    .iter()
                    .filter_map(|(p, q)| crossing(a, b, *p, *q))
                    .map(|x| (x.x - a.x).hypot(x.y - a.y))
                    .reduce(f64::min)?;
                let key = if w.source <= w.target {
                    (w.source, w.target)
                } else {
                    (w.target, w.source)
                };
                Some((at, key))
            })
            .collect();
    hits.sort_by(|x, y| x.0.total_cmp(&y.0));
    let all = cables(doc, c);
    hits.into_iter().find_map(|(_, key)| {
        let k = connection::connections(doc).find(|k| k.key() == Some(key))?;
        let cable = all.iter().find(|x| x.connections.contains(&k.0.id))?;
        let main = cable.main(doc).and_then(|m| doc.get(m))?;
        Some(crate::device_tag::blocks_of(main))
    })
}

/// Where segment a–b crosses segment c–d.
fn crossing(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let r = (b.x - a.x, b.y - a.y);
    let s = (d.x - c.x, d.y - c.y);
    let den = r.0 * s.1 - r.1 * s.0;
    if den.abs() < 1e-12 {
        return None;
    }
    let t = ((c.x - a.x) * s.1 - (c.y - a.y) * s.0) / den;
    let u = ((c.x - a.x) * r.1 - (c.y - a.y) * r.0) / den;
    let eps = 1e-9;
    ((-eps..=1.0 + eps).contains(&t) && (-eps..=1.0 + eps).contains(&u))
        .then(|| Point::new(a.x + t * r.0, a.y + t * r.1))
}

/// Where the line a–b crosses the autoconnect lines of `page`, in order from `a`.
pub fn crossings(doc: &Document, page: ObjectId, a: Point, b: Point) -> Vec<(Point, Point, Point)> {
    let mut hits: Vec<(Point, Point, Point)> = connection::page_lines(doc, page)
        .into_iter()
        .filter(|(p, q)| p.distance(*q) > 1e-6)
        .filter_map(|(p, q)| Some((crossing(a, b, p, q)?, p, q)))
        .collect();
    hits.sort_by(|x, y| x.0.distance(a).total_cmp(&y.0.distance(a)));
    hits.dedup_by(|x, y| x.0.distance(y.0) < 1e-6);
    hits
}

/// The DT blocks a definition line passes on: its own; a shield without a DT none.
fn line_blocks(o: &Object) -> Vec<(Block, String)> {
    crate::device_tag::blocks_of(o)
}

/// The data a definition line gives the points it places (CAB-002): DT, length, cross-section
/// and units; never over a value the point has.
/// The dimensions of a conduit's ends are not among them: the connections read those from the
/// conduit (`fluid_parts::line_dimensions`), so that they follow it.
const PASSED: [(&str, &str); 4] = [
    (LENGTH_KEY, crate::connection_data::LENGTH_KEY),
    (LENGTH_UNIT_KEY, crate::connection_data::LENGTH_UNIT_KEY),
    (CROSS_SECTION_KEY, crate::connection_data::CROSS_SECTION_KEY),
    (
        CROSS_SECTION_UNIT_KEY,
        crate::connection_data::CROSS_SECTION_UNIT_KEY,
    ),
];

/// The changes keeping the definition points of the cable definition lines and shields on
/// `pages` in step (CAB-002, CAB-003, CAB-005): a hidden point wherever a line crosses a
/// connection, with the line's DT and data (a shield's its name as "shielded by"); existing
/// points there, or inside a diagonal line's rectangle, take the DT when they have none;
/// points a line placed and no longer crosses are removed.
pub fn sync(doc: &Document, pages: &BTreeSet<ObjectId>, symbols: &PointSymbols) -> Vec<Change> {
    use crate::format::Choice;
    let mut out = Vec::new();
    let tol = 0.05;
    for page in pages {
        let lines: Vec<&Object> = doc
            .children(*page)
            .filter(|o| line_of(o).is_some())
            .collect();
        let points: Vec<&Object> = crate::definition_point::on_page(doc, *page).collect();
        let mut kept: BTreeSet<ObjectId> = BTreeSet::new();
        for line in &lines {
            let Some((a, b)) = line_of(line) else {
                continue;
            };
            let blocks = line_blocks(line);
            let has_dt = blocks
                .iter()
                .any(|(b, v)| *b == Block::Device && !v.is_empty());
            let shield = is_shield(line).then(|| shield_name(line).to_string());
            // RTE-010: the connections a phase busbar crosses become phase busbar
            // connections.
            let busbar = crate::phase_busbar::is_busbar(line)
                .then(crate::phase_busbar::connection_definition);
            let give = |o: &Object, out: &mut Vec<Change>, generated: bool| {
                if let Some(d) = busbar.as_ref()
                    && o.text(connection::DEFINITION_KEY) != d
                {
                    out.push(Change::set(
                        o.id,
                        connection::DEFINITION_KEY,
                        Value::Text(d.clone()),
                    ));
                }
                let no_dt = o.text(Block::Device.key()).is_empty();
                if has_dt && (generated || no_dt) {
                    for (bl, v) in &blocks {
                        if o.text(bl.key()) != v {
                            out.push(Change::set(o.id, bl.key(), Value::Text(v.clone())));
                        }
                    }
                }
                if let Some(name) = shield.as_ref().filter(|n| !n.is_empty())
                    && o.text(SHIELDED_BY_KEY) != name
                {
                    out.push(Change::set(
                        o.id,
                        SHIELDED_BY_KEY,
                        Value::Text(name.clone()),
                    ));
                }
                for (from, to) in PASSED {
                    if let Some(v) = line
                        .get(from)
                        .filter(|v| !crate::connection_data::is_empty(v))
                        && o.get(to).is_none_or(crate::connection_data::is_empty)
                    {
                        out.push(Change::set(o.id, to, v.clone()));
                    }
                }
            };
            for (at, p, q) in crossings(doc, *page, a, b) {
                let near = |o: &&&Object| {
                    crate::definition_point::insertion_point(o)
                        .is_some_and(|x| x.distance(at) < tol)
                };
                let mine = points
                    .iter()
                    .find(|o| near(o) && o.text(DEFINED_BY_KEY) == line.id.to_string());
                if let Some(o) = mine {
                    kept.insert(o.id);
                    give(o, &mut out, true);
                } else if let Some(o) = points.iter().find(|o| near(o)) {
                    // A point already there takes the line's data where it has none.
                    give(o, &mut out, false);
                } else {
                    let v = crate::definition_point::variant_for(p, q);
                    let mut o = crate::definition_point::new_object(*page, at, v, &[]);
                    if let Some(p) = doc.get(*page) {
                        let (library, number) = symbols.for_line(line, p);
                        crate::definition_point::set_symbol(&mut o, library, number);
                    }
                    o.props
                        .insert_raw(DEFINED_BY_KEY, 0, Value::Text(line.id.to_string()));
                    // FLU-032: a conduit's points and a hose line's are hoses, a piping's
                    // a pipe.
                    let kind = Function(line).definition_key();
                    let (association, definition) = if !is_conduit(line) {
                        (ASSOCIATION_CABLE, None)
                    } else if kind == ConduitKind::Conduit.definition_key() {
                        (ASSOCIATION_CONDUIT, Some("hose"))
                    } else if kind == ConduitKind::Piping.definition_key() {
                        (ASSOCIATION_LINE, Some("pipe"))
                    } else {
                        (ASSOCIATION_LINE, Some("hose"))
                    };
                    if let Some(d) = definition {
                        o.props.insert_raw(
                            connection::DEFINITION_KEY,
                            0,
                            Value::Text(crate::fluid_line::definition_key(d)),
                        );
                    }
                    o.props
                        .insert_raw(ASSOCIATION_KEY, 0, Value::Int(association));
                    o.props.insert_raw(
                        crate::format::VISIBILITY_KEY,
                        0,
                        Value::Int(crate::format::Visibility::Invisible.code()),
                    );
                    let mut ch = Vec::new();
                    give(&o, &mut ch, true);
                    for c in ch {
                        if let Change::SetProp {
                            key,
                            value: Some(v),
                            ..
                        } = c
                        {
                            o.props.insert_raw(&key, 0, v);
                        }
                    }
                    out.push(Change::Insert(o));
                }
            }
            // CAB-003: a diagonal line passes its DT to points inside its rectangle.
            if diagonal(a, b) {
                let (lo, hi) = (
                    Point::new(a.x.min(b.x), a.y.min(b.y)),
                    Point::new(a.x.max(b.x), a.y.max(b.y)),
                );
                for o in &points {
                    if o.text(DEFINED_BY_KEY).is_empty()
                        && crate::definition_point::insertion_point(o).is_some_and(|x| {
                            (lo.x..=hi.x).contains(&x.x) && (lo.y..=hi.y).contains(&x.y)
                        })
                    {
                        give(o, &mut out, false);
                    }
                }
            }
        }
        // Points a line placed that it no longer crosses, or whose line is gone.
        for o in &points {
            if !o.text(DEFINED_BY_KEY).is_empty() && !kept.contains(&o.id) {
                out.push(Change::Remove(o.id));
            }
        }
    }
    out
}

/// Whether definition point `o` gives its DT to its connections (CAB-002): not as an
/// individual connection, unless a definition line placed it.
/// Whether definition point `o` belongs to a cable (CAB-019): placed by a cable definition
/// line or shield, or giving a cable DT.
pub fn is_cable_point(o: &Object) -> bool {
    !o.text(DEFINED_BY_KEY).is_empty()
        || (passes_dt(o) && !o.text(crate::identifier::Block::Device.key()).is_empty())
}

pub fn passes_dt(o: &Object) -> bool {
    !o.text(DEFINED_BY_KEY).is_empty()
        || o.get(ASSOCIATION_KEY).and_then(Value::as_int) != Some(ASSOCIATION_INDIVIDUAL)
}

/// A cable (CAB-001): its functions (definition lines, shields, unplaced definitions) and
/// its connections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cable {
    pub dt: String,
    pub functions: Vec<ObjectId>,
    pub shields: Vec<ObjectId>,
    pub connections: Vec<ObjectId>,
}

impl Cable {
    /// Its shields as logical shields (CAB-005): shields of one name are one shield (drawn
    /// at both ends, say); each unnamed one is a shield of its own. By name, unnamed last.
    pub fn logical_shields(&self, doc: &Document) -> Vec<(String, Vec<ObjectId>)> {
        let mut out: Vec<(String, Vec<ObjectId>)> = Vec::new();
        for id in &self.shields {
            let Some(o) = doc.get(*id) else { continue };
            let name = shield_name(o).to_string();
            match out.iter_mut().find(|(n, _)| !name.is_empty() && *n == name) {
                Some((_, v)) => v.push(*id),
                None => out.push((name, vec![*id])),
            }
        }
        out.sort_by_key(|(n, _)| (n.is_empty(), n.clone()));
        out
    }

    /// Its main function (CAB-004): the one flagged main, else the first. Of several
    /// flagged main, the one carrying a part (a part is entered at the main function only,
    /// so it tells which is meant), else the first of them.
    pub fn main(&self, doc: &Document) -> Option<ObjectId> {
        let flagged: Vec<ObjectId> = self
            .functions
            .iter()
            .copied()
            .filter(|f| doc.get(*f).is_some_and(|o| Function(o).is_main()))
            .collect();
        flagged
            .iter()
            .copied()
            .find(|f| !crate::part_reference::references(doc, *f).is_empty())
            .or(flagged.first().copied())
            .or(self.functions.first().copied())
    }
}

fn full(o: &Object, c: &Completion) -> String {
    crate::device_tag::full(&crate::device_tag::blocks_of(o), &c.syntax)
}

/// A function's engraving text (API-053).
pub const ENGRAVING_KEY: &str = "engraving_text";

/// The engraving text of `cable` (API-053): the full DTs of its source and target devices
/// joined by " / ", without the leading structure identifiers they share, from the left.
/// With `complete`, a shared mounting location is kept. None when the cable has no
/// connection with both ends.
pub fn engraving_text(
    doc: &Document,
    cable: &Cable,
    complete: bool,
    c: &Completion,
) -> Option<String> {
    let k = cable
        .connections
        .iter()
        .filter_map(|id| doc.get(*id))
        .find_map(|o| {
            let r = connection::ConnectionRef::of(o)?;
            Some((
                doc.get(r.source()?.function)?,
                doc.get(r.target()?.function)?,
            ))
        })?;
    let (a, b) = (
        crate::device_tag::blocks_of(k.0),
        crate::device_tag::blocks_of(k.1),
    );
    let value = |v: &[(Block, String)], blk: Block| {
        v.iter()
            .find(|(x, _)| *x == blk)
            .map(|(_, s)| s.clone())
            .unwrap_or_default()
    };
    let mut drop: Vec<Block> = Vec::new();
    for blk in crate::identifier::DEVICE_BLOCKS
        .iter()
        .copied()
        .filter(|b| *b != Block::Device)
    {
        if value(&a, blk) != value(&b, blk) {
            break;
        }
        if !(complete && blk == Block::LocationDesignation) {
            drop.push(blk);
        }
    }
    let keep = |v: &[(Block, String)]| -> Vec<(Block, String)> {
        v.iter()
            .filter(|(b, _)| !drop.contains(b))
            .cloned()
            .collect()
    };
    Some(format!(
        "{} / {}",
        crate::device_tag::full(&keep(&a), &c.syntax),
        crate::device_tag::full(&keep(&b), &c.syntax)
    ))
}

/// The cables of the project by DT (CAB-001, CAB-002, CAB-004).
pub fn cables(doc: &Document, c: &Completion) -> Vec<Cable> {
    let mut by: std::collections::BTreeMap<String, Cable> = Default::default();
    for o in doc.of_class(function::CLASS) {
        let (cable, shield) = (is_cable(o), is_shield(o));
        if !cable && !shield {
            continue;
        }
        let dt = full(o, c);
        if o.text(Block::Device.key()).is_empty() {
            continue;
        }
        let e = by.entry(dt.clone()).or_insert_with(|| Cable {
            dt,
            functions: Vec::new(),
            shields: Vec::new(),
            connections: Vec::new(),
        });
        if cable {
            e.functions.push(o.id);
        } else {
            e.shields.push(o.id);
        }
    }
    // A connection belongs to the cable of its DT: exactly, else the one whose DT has all
    // the blocks the connection's has (a point's DT without the page's structure).
    let blocks: Vec<(String, Vec<(Block, String)>)> = doc
        .of_class(function::CLASS)
        .filter(|o| is_cable(o) || is_shield(o))
        .map(|o| (full(o, c), crate::device_tag::blocks_of(o)))
        .collect();
    // FLU-012: a single-line connection that defines its multi-line connections is in the
    // cable through those, not as a conductor of its own.
    let defining: std::collections::HashSet<ObjectId> = connection::connections(doc)
        .filter_map(|k| ObjectId::parse(k.0.text(crate::multi_line::DEFINED_AT_KEY)))
        .collect();
    for k in connection::connections(doc) {
        if k.0.text(Block::Device.key()).is_empty()
            || (!defining.is_empty()
                && k.administration() == connection::Administration::Placed
                && connection::stored_definition_points(k.0)
                    .iter()
                    .any(|p| defining.contains(p)))
        {
            continue;
        }
        let own = full(k.0, c);
        let mine = crate::device_tag::blocks_of(k.0);
        let key = if by.contains_key(&own) {
            Some(own)
        } else {
            blocks
                .iter()
                .find(|(_, b)| {
                    mine.iter()
                        .filter(|(_, v)| !v.is_empty())
                        .all(|x| b.contains(x))
                })
                .map(|(dt, _)| dt.clone())
        };
        if let Some(e) = key.and_then(|k| by.get_mut(&k)) {
            e.connections.push(k.0.id);
        }
    }
    let mut v: Vec<Cable> = by.into_values().collect();
    for cable in &mut v {
        cable
            .functions
            .sort_by_key(|f| (doc.get(*f).is_none_or(|o| o.parent.is_none()), *f));
    }
    v
}

/// How many conductors a single-line cable uses (FLU-006).
pub const CONDUCTORS_USED_KEY: &str = "number_of_connections_used_single_line_cables";

/// The conductors a "number of functions" text counts (FLU-006): the terms joined by `+`,
/// each a number, a number with letters (`3PE`) or a lone conductor's name (`PE`). None for
/// any other text.
pub fn conductor_count(text: &str) -> Option<u32> {
    text.split('+')
        .map(|t| {
            let t = t.trim();
            let named = !t.is_empty() && t.chars().all(char::is_alphabetic);
            if named {
                Some(1)
            } else {
                crate::cable_parts::connections_of(t).map(|(n, _)| n)
            }
        })
        .sum()
}

/// The conductors `cable` uses on single-line pages (FLU-006): of each of its single-line
/// connections its "number of functions" (one when it says none), or the multi-line
/// connections defined there. None for a cable without a single-line connection.
pub fn conductors_used(doc: &Document, cable: &Cable) -> Option<u32> {
    let mut single = false;
    let mut n = 0;
    for k in cable.connections.iter().filter_map(|k| doc.get(*k)) {
        let k = connection::ConnectionRef(k);
        if k.administration() == connection::Administration::MultiLine {
            single = true;
            n += 1;
        } else if crate::multi_line::is_single_line(doc, k) {
            single = true;
            n += conductor_count(k.0.text(crate::connection_data::NUMBER_OF_FUNCTIONS_KEY))
                .unwrap_or(1);
        }
    }
    single.then_some(n)
}

/// The cable `f` (a definition line, shield or connection) belongs to.
pub fn cable_of(doc: &Document, f: ObjectId, c: &Completion) -> Option<Cable> {
    let dt = full(doc.get(f)?, c);
    cables(doc, c)
        .into_iter()
        .find(|x| x.dt == dt || x.connections.contains(&f))
}

/// The check messages of cables (CAB-003, CAB-004): diagonal definition lines; cables with
/// more than one main function.
pub fn issues(doc: &Document, c: &Completion) -> Vec<crate::check::Issue> {
    use crate::check::{Issue, numbers as n};
    let mut out = Vec::new();
    for o in doc.of_class(function::CLASS) {
        if let Some((a, b)) = line_of(o)
            && diagonal(a, b)
        {
            out.push(Issue::new(
                o.id,
                n::CABLE_DIAGONAL,
                [crate::device_tag::shown(doc, o, c)],
            ));
        }
    }
    for cable in cables(doc, c) {
        let mains: Vec<ObjectId> = cable
            .functions
            .iter()
            .filter(|f| doc.get(**f).is_some_and(|o| Function(o).is_main()))
            .copied()
            .collect();
        // The second main function is the one to correct (the first graphical one stays).
        if let [_, second, ..] = mains[..] {
            out.push(
                Issue::new(
                    second,
                    n::CABLE_MAIN_FUNCTIONS,
                    [cable.dt.clone(), mains.len().to_string()],
                )
                .with(mains),
            );
        }
    }
    out
}

/// Whether `o` is a terminal or pin (CAB-007: the ends the rules prefer as source).
fn is_terminal_or_pin(o: &Object) -> bool {
    crate::terminal::is_terminal(o) || crate::plug::is_pin(o)
}

/// The identifier and number of a device block (X33 → X, 33).
fn identifier(o: &Object) -> (String, u64) {
    let d = o.text(Block::Device.key());
    let letters: String = d.chars().take_while(|c| !c.is_ascii_digit()).collect();
    let digits: String = d
        .chars()
        .skip(letters.chars().count())
        .take_while(char::is_ascii_digit)
        .collect();
    (
        letters.trim_start_matches(['-', '+', '=']).to_string(),
        digits.parse().unwrap_or(0),
    )
}

/// Whether `a` is the source of a cable between `a` and `b` (CAB-007's rules).
pub fn a_is_source(doc: &Document, a: &Object, b: &Object, c: &Completion) -> bool {
    let (ta, tb) = (is_terminal_or_pin(a), is_terminal_or_pin(b));
    match (ta, tb) {
        // Only one end a terminal or plug: it is the source.
        (true, false) => true,
        (false, true) => false,
        (true, true) => {
            let ((ia, na), (ib, nb)) = (identifier(a), identifier(b));
            if ia == ib {
                na <= nb
            } else if ia == "X" || ib == "X" {
                // The X identifier is always the target.
                ib == "X"
            } else {
                ia <= ib
            }
        }
        // Neither: the alphabetically first DT.
        (false, false) => {
            crate::device_tag::shown(doc, a, c) <= crate::device_tag::shown(doc, b, c)
        }
    }
}

/// The far end of a pin: the function at the other end of a connection at its other point
/// (CAB-007: "use connected devices as source and target").
fn through_pin(doc: &Document, e: End, connection: ObjectId) -> End {
    if !doc.get(e.function).is_some_and(crate::plug::is_pin) {
        return e;
    }
    let other_point = if e.point == 1 { 2 } else { 1 };
    connection::connections(doc)
        .filter(|k| k.0.id != connection)
        .find_map(|k| {
            let (s, t) = (k.source()?, k.target()?);
            if s.function == e.function && s.point == other_point {
                Some(t)
            } else if t.function == e.function && t.point == other_point {
                Some(s)
            } else {
                None
            }
        })
        .unwrap_or(e)
}

/// The source and target of cable connection `k` in the context of its cable (CAB-009):
/// with the cable's "use connected devices", pins are skipped for the functions behind
/// them; unless `as_drawn` (the report setting), an end that is the cable's source
/// (`cable_source`) is the connection's source.
pub fn connection_ends(
    doc: &Document,
    main: Option<&Object>,
    cable_source: Option<ObjectId>,
    k: &Object,
    as_drawn: bool,
) -> (Option<End>, Option<End>) {
    let r = connection::ConnectionRef(k);
    let (mut s, mut t) = (r.source(), r.target());
    if main.is_some_and(|m| matches!(m.get(USE_CONNECTED_KEY), Some(Value::Bool(true)))) {
        s = s.map(|e| through_pin(doc, e, k.id));
        t = t.map(|e| through_pin(doc, e, k.id));
    }
    // The cable's source is a device, the end a function of it: the conductors of a cable
    // from a terminal strip each end in another terminal of that strip, all with its DT.
    // Compared by function alone, only the conductor at the cable's first terminal was
    // turned and the others ran the other way.
    let of_source = |e: End| {
        cable_source.is_some_and(|cs| {
            e.function == cs
                || match (doc.get(e.function), doc.get(cs)) {
                    (Some(a), Some(b)) => {
                        let tag = crate::device_tag::blocks_of(a);
                        tag.iter().any(|(_, v)| !v.is_empty())
                            && tag == crate::device_tag::blocks_of(b)
                    }
                    _ => false,
                }
        })
    };
    if !as_drawn
        && let (Some(a), Some(b)) = (s, t)
        && of_source(b)
        && !of_source(a)
    {
        std::mem::swap(&mut s, &mut t);
    }
    (s, t)
}

/// The graphically first connection of a cable (CAB-007): by the plot frame's order of
/// its source's placement.
fn first_connection(
    doc: &Document,
    cable: &Cable,
    st: &crate::page::PageStructure,
) -> Option<ObjectId> {
    let pages: Vec<ObjectId> = crate::page::pages(doc, st)
        .iter()
        .map(crate::page::PageRef::id)
        .collect();
    cable.connections.iter().copied().min_by_key(|k| {
        doc.get(*k)
            .and_then(|o| connection::ConnectionRef(o).source())
            .and_then(|e| doc.get(e.function))
            .map(|f| crate::terminal_numbering::graphic_key(doc, &pages, f, false))
            .unwrap_or((usize::MAX, 0, 0))
    })
}

/// How a cable's ends are found (CAB-007, CAB-008, CAB-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ends {
    /// Taken as the first connection has them, not by the rules.
    pub from_connections: bool,
    /// The first connection is the first in the navigator's order, not graphically.
    pub by_navigator: bool,
}

impl Ends {
    pub fn from_settings(s: &crate::settings::Settings) -> Ends {
        Ends {
            from_connections: s.bool(FROM_CONNECTIONS_SETTING),
            by_navigator: s.bool(crate::cable_auto::BY_NAVIGATOR_SETTING),
        }
    }
}

/// The source and target functions of a cable (CAB-007, CAB-008): from its first connection,
/// through pins with "use connected devices", taken as they are with the project setting,
/// else by the rules; exchanged with the cable's flag.
pub fn source_target(
    doc: &Document,
    cable: &Cable,
    c: &Completion,
    st: &crate::page::PageStructure,
    ends: Ends,
) -> Option<(ObjectId, ObjectId)> {
    let main = cable.main(doc).and_then(|m| doc.get(m));
    let flag = |k: &str| main.is_some_and(|m| matches!(m.get(k), Some(Value::Bool(true))));
    // CAB-007: the navigator lists a cable's connections in their sorted order.
    let first = if ends.by_navigator {
        sorted_connections(doc, cable, c, st, false)
            .first()
            .copied()?
    } else {
        first_connection(doc, cable, st)?
    };
    let k = connection::ConnectionRef(doc.get(first)?);
    let (mut s, mut t) = (k.source()?, k.target()?);
    if flag(USE_CONNECTED_KEY) {
        s = through_pin(doc, s, first);
        t = through_pin(doc, t, first);
    }
    let (a, b) = (doc.get(s.function)?, doc.get(t.function)?);
    let (src, tgt) = if ends.from_connections || a_is_source(doc, a, b, c) {
        (a.id, b.id)
    } else {
        (b.id, a.id)
    };
    Some(if flag(EXCHANGE_KEY) {
        (tgt, src)
    } else {
        (src, tgt)
    })
}

/// The ends of a cable without connections in a plant overview (FLU-004): the structure
/// boxes its first placed definition line starts and ends in, as their structure
/// identifiers. None when the cable has connections, or a line end lies in no box.
pub fn structure_ends(
    doc: &Document,
    cable: &Cable,
    syntax: &crate::identifier::Syntax,
) -> Option<(String, String)> {
    if !cable.connections.is_empty() {
        return None;
    }
    cable
        .functions
        .iter()
        .filter_map(|f| doc.get(*f))
        .find_map(|o| {
            let (a, b) = line_of(o)?;
            let page = o.parent?;
            let in_box = |p: Point| {
                doc.children(page)
                    .filter(|x| x.class == crate::boxes::STRUCTURE_BOX_CLASS)
                    .filter(|x| {
                        crate::graphics::shape_of(x).is_some_and(|s| s.bounds().contains(p))
                    })
                    // The innermost box: the smallest holding the point.
                    .min_by(|x, y| {
                        let area = |o: &Object| {
                            crate::graphics::shape_of(o)
                                .map_or(f64::MAX, |s| s.bounds().width() * s.bounds().height())
                        };
                        area(x).total_cmp(&area(y))
                    })
                    .map(|x| {
                        let blocks = crate::boxes::structure_blocks(x);
                        syntax.format_blocks(blocks.iter().map(|(b, v)| (*b, v.as_str())))
                    })
                    .filter(|t| !t.is_empty())
            };
            Some((in_box(a)?, in_box(b)?))
        })
}

/// A cable's connections in order (CAB-010): grouped by the function at the source end, in
/// strip or plug order for terminals and pins, else graphically; with `plug_sequence` and a
/// plug at the target of a cable whose source is no plug, by the target's pin order.
pub fn sorted_connections(
    doc: &Document,
    cable: &Cable,
    c: &Completion,
    st: &crate::page::PageStructure,
    plug_sequence: bool,
) -> Vec<ObjectId> {
    let ends = |k: ObjectId| -> Option<(&Object, &Object)> {
        let r = connection::ConnectionRef(doc.get(k)?);
        let (s, t) = (
            doc.get(r.source()?.function)?,
            doc.get(r.target()?.function)?,
        );
        // The end on the source side by the rules.
        Some(if a_is_source(doc, s, t, c) {
            (s, t)
        } else {
            (t, s)
        })
    };
    let pages: Vec<ObjectId> = crate::page::pages(doc, st)
        .iter()
        .map(crate::page::PageRef::id)
        .collect();
    let strips = crate::terminal::strips(doc, c);
    let plugs = crate::plug::plugs(doc, c);
    let rank = |o: &Object| -> (String, usize) {
        let key = Function(o).device_key(c);
        let index = strips
            .iter()
            .find_map(|s| s.terminals.iter().position(|x| *x == o.id))
            .or_else(|| {
                plugs
                    .iter()
                    .find_map(|p| p.pins.iter().position(|x| *x == o.id))
            })
            .unwrap_or_else(|| {
                let (p, x, y) = crate::terminal_numbering::graphic_key(doc, &pages, o, false);
                p * 1_000_000 + (x.max(0) as usize) * 1000 + y.max(0) as usize
            });
        (key, index)
    };
    let mut v: Vec<(String, usize, ObjectId)> = cable
        .connections
        .iter()
        .filter_map(|k| {
            let (s, t) = ends(*k)?;
            let by_target = plug_sequence && crate::plug::is_pin(t) && !crate::plug::is_pin(s);
            let (key, index) = if by_target { rank(t) } else { rank(s) };
            Some((key, index, *k))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, _, k)| k).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn def(report: ReportRole) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == report && !d.deprecated)
            .unwrap()
            .key
            .clone()
    }

    fn function(s: &mut Session, report: ReportRole, dt: &str) -> ObjectId {
        let mut o = Object::new(function::CLASS);
        o.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(def(report)));
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        let id = o.id;
        s.commit("f", vec![Change::Insert(o)]).unwrap();
        id
    }

    #[test]
    fn a_cable_between_structure_boxes_ends_at_their_structures() {
        // FLU-004 acceptance: on a single-line page, a cable definition line between two
        // structure boxes has the structures as its ends.
        let root = Object::new(crate::props::class::PROJECT);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root.id);
        page.props.insert_raw(
            "page_type",
            0,
            Value::Text(crate::page::PageType::SchematicSingleLine.key().into()),
        );
        let page_id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let rect = |x: f64| Shape::Rectangle {
            corner: Point::new(x, 50.0),
            width: 60.0,
            height: 60.0,
            angle: 0.0,
        };
        for (x, loc) in [(20.0, "PLANT1"), (200.0, "PLANT2")] {
            let (id, ch) = crate::boxes::new_structure_box(page_id, rect(x));
            s.commit("b", vec![ch]).unwrap();
            s.commit(
                "l",
                vec![Change::set(
                    id,
                    Block::LocationDesignation.key(),
                    Value::Text(loc.into()),
                )],
            )
            .unwrap();
        }
        let c = Completion::default();
        let (w1, mut ch) = new_line(
            &s.doc,
            page_id,
            Point::new(50.0, 80.0),
            Point::new(230.0, 80.0),
            false,
            &c,
        )
        .unwrap();
        ch.push(Change::set(
            w1,
            Block::Device.key(),
            Value::Text("W1".into()),
        ));
        s.commit("w", ch).unwrap();
        let cable = cable_of(&s.doc, w1, &c).unwrap();
        assert_eq!(
            structure_ends(&s.doc, &cable, &c.syntax),
            Some(("+PLANT1".to_string(), "+PLANT2".to_string()))
        );
    }

    #[test]
    fn an_external_shield_connected_on_both_sides() {
        // CAB-005: a shield with representation External connected on both sides makes
        // the connections it shields external; on one side, or not external, it does not.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let sh = function(&mut s, ReportRole::Shield, "W1");
        let (a, b) = (
            function(&mut s, ReportRole::Terminal, "X1"),
            function(&mut s, ReportRole::Terminal, "X2"),
        );
        s.commit(
            "name",
            vec![Change::SetProp {
                id: sh,
                key: crate::symbol::POINT_DESIGNATION.into(),
                slot: 1,
                value: Some(Value::Text("SH".into())),
            }],
        )
        .unwrap();
        let options = crate::connection::Options::default();
        let wire = |s: &mut Session, point: usize, to: ObjectId| {
            let o = crate::unplaced::new_object(
                &s.doc,
                Some(End {
                    function: sh,
                    point,
                }),
                Some(End {
                    function: to,
                    point: 1,
                }),
                None,
                &options,
            )
            .unwrap();
            s.commit("wire", vec![Change::Insert(o)]).unwrap();
        };
        wire(&mut s, 1, a);
        let external = |s: &Session| external_shield(&s.doc, "W1", "SH");
        s.commit(
            "external",
            vec![Change::set(
                sh,
                function::REPRESENTATION_KEY,
                Value::Int(function::Representation::External.code()),
            )],
        )
        .unwrap();
        assert!(!external(&s), "one side");
        wire(&mut s, 1, b);
        assert!(external(&s));
        assert!(!external_shield(&s.doc, "W2", "SH"), "another cable's");
        assert!(!external_shield(&s.doc, "W1", ""), "unnamed");
        s.commit(
            "multi-line",
            vec![Change::set(
                sh,
                function::REPRESENTATION_KEY,
                Value::Int(function::Representation::MultiLine.code()),
            )],
        )
        .unwrap();
        assert!(!external(&s));
    }

    #[test]
    fn the_dt_arrangement_follows_the_line() {
        // CAB-006 acceptance: a predefined arrangement is worked out again when the line is
        // resized; "no display" shows nothing.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let w1 = function(&mut s, ReportRole::Cable, "W1");
        let line = |s: &mut Session, b: Point| {
            let c = Change::set(
                w1,
                GEOMETRY_KEY,
                Value::Shape(Shape::Line {
                    a: Point::new(10.0, 50.0),
                    b,
                }),
            );
            s.commit("line", vec![c]).unwrap();
        };
        line(&mut s, Point::new(40.0, 50.0));
        let place = |s: &Session| label_place(s.doc.get(w1).unwrap());
        let (at, alignment, angle) = place(&s).unwrap();
        assert_eq!(
            (at, alignment, angle),
            (
                Point::new(10.0, 51.0),
                crate::text::Alignment::LowerLeft,
                0.0
            )
        );
        let set = |s: &mut Session, k: &str, v: i64| {
            s.commit("set", vec![Change::set(w1, k, Value::Int(v))])
                .unwrap();
        };
        set(&mut s, ARRANGEMENT_KEY, Arrangement::LowerRight.code());
        set(&mut s, ANGLE_KEY, LabelAngle::Deg90.code());
        assert_eq!(place(&s).unwrap().0, Point::new(40.0, 49.0));
        assert_eq!(place(&s).unwrap().2, 90.0);
        line(&mut s, Point::new(70.0, 50.0));
        assert_eq!(place(&s).unwrap().0, Point::new(70.0, 49.0), "resized");
        set(&mut s, ARRANGEMENT_KEY, Arrangement::AboveMiddle.code());
        assert_eq!(place(&s).unwrap().0, Point::new(40.0, 51.0), "the centre");
        // User defined: relative to the start, moving with it.
        set(&mut s, ARRANGEMENT_KEY, Arrangement::UserDefined.code());
        s.commit(
            "offset",
            vec![
                Change::set(w1, OFFSET_X_KEY, Value::Coord(5.0)),
                Change::set(w1, OFFSET_Y_KEY, Value::Coord(-3.0)),
            ],
        )
        .unwrap();
        assert_eq!(place(&s).unwrap().0, Point::new(15.0, 47.0));
        set(&mut s, ARRANGEMENT_KEY, Arrangement::NoDisplay.code());
        assert_eq!(place(&s), None);
    }

    #[test]
    fn formatted_cable_properties() {
        // CAB-030: "NYY-J 4x1.5 mm² 20 m" and its parts, derived for reports; missing parts
        // leave a format empty rather than half-filled.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let w1 = function(&mut s, ReportRole::Cable, "W1");
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let shown = |s: &Session, key: &str| {
            let ctx = crate::derived::Context::new(&s.doc, &settings, fmt.clone());
            crate::derived::value(&ctx, s.doc.get(w1).unwrap(), key, 0)
                .and_then(|v| v.as_text().map(str::to_string))
        };
        assert_eq!(shown(&s, TYPE_CONNECTIONS_KEY), None);
        use crate::connection_data::{CrossSectionUnit, LengthUnit};
        use crate::format::Choice;
        let text = |v: &str| Value::Text(v.into());
        let values = [
            (TYPE_KEY, text("NYY-J")),
            (CONNECTIONS_KEY, text("4")),
            (CROSS_SECTION_KEY, text("1.5")),
            (
                CROSS_SECTION_UNIT_KEY,
                Value::Int(CrossSectionUnit::Mm2.code()),
            ),
            (LENGTH_KEY, Value::Dec(20.0)),
            (LENGTH_UNIT_KEY, Value::Int(LengthUnit::M.code())),
            (ALTERNATIVE_KEY, text("14")),
            (
                ALTERNATIVE_UNIT_KEY,
                Value::Int(CrossSectionUnit::Awg.code()),
            ),
        ];
        let changes = values
            .into_iter()
            .map(|(k, v)| Change::SetProp {
                id: w1,
                key: k.into(),
                slot: 0,
                value: Some(v),
            })
            .collect();
        s.commit("data", changes).unwrap();
        for (key, want) in [
            (CROSS_SECTION_WITH_UNIT_KEY, "1.5 mm²"),
            (ALTERNATIVE_WITH_UNIT_KEY, "14 AWG"),
            (CONNECTIONS_CROSS_SECTION_KEY, "4x1.5"),
            (CONNECTIONS_CROSS_SECTION_UNIT_KEY, "4x1.5 mm²"),
            (TYPE_CONNECTIONS_KEY, "NYY-J 4x1.5 mm²"),
            (TYPE_CONNECTIONS_LENGTH_KEY, "NYY-J 4x1.5 mm² 20 m"),
        ] {
            assert_eq!(shown(&s, key).as_deref(), Some(want), "{key}");
        }
        // CAB-019: without the blanks.
        let o = s.doc.get(w1).unwrap();
        let tight = FormatOptions {
            cross_section_blank: false,
            length_blank: false,
            length_unit: None,
        };
        assert_eq!(
            formatted(o, TYPE_CONNECTIONS_LENGTH_KEY, &fmt, tight),
            "NYY-J 4x1.5mm² 20m"
        );
        assert_eq!(
            formatted(o, ALTERNATIVE_WITH_UNIT_KEY, &fmt, tight),
            "14AWG"
        );
        // CAB-019: "as in project" writes no unit, except where reports give the project's.
        s.commit(
            "as in project",
            vec![Change::set(
                w1,
                LENGTH_UNIT_KEY,
                Value::Int(LengthUnit::AsInProject.code()),
            )],
        )
        .unwrap();
        let o = s.doc.get(w1).unwrap();
        let plain = FormatOptions::default();
        assert_eq!(
            formatted(o, TYPE_CONNECTIONS_LENGTH_KEY, &fmt, plain),
            "NYY-J 4x1.5 mm² 20"
        );
        let reports = FormatOptions {
            length_unit: Some(LengthUnit::Ft),
            ..plain
        };
        assert_eq!(
            formatted(o, TYPE_CONNECTIONS_LENGTH_KEY, &fmt, reports),
            "NYY-J 4x1.5 mm² 20 ft"
        );
    }

    #[test]
    fn source_and_target_rules() {
        // CAB-007: a cable between strip X3 and device M1 has source X3; terminals of one
        // identifier by number; X is always the target; neither: alphabetical.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        let x3 = function(&mut s, ReportRole::Terminal, "X3");
        let x33 = function(&mut s, ReportRole::Terminal, "X33");
        let a4 = function(&mut s, ReportRole::Terminal, "A4");
        let b34 = function(&mut s, ReportRole::Terminal, "B34");
        let m1 = function(&mut s, ReportRole::Terminal, "M1");
        let c = Completion::default();
        let d = &s.doc;
        let g = |id| d.get(id).unwrap();
        // M1 here is a terminal; make a device for the one-terminal rule.
        let mut s2 = Session::new(Document::new(), PropertyRegistry::standard());
        s2.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        let motor = {
            let mut o = Object::new(function::CLASS);
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text("M1".into()));
            let id = o.id;
            s2.commit("m", vec![Change::Insert(o)]).unwrap();
            id
        };
        let strip = function(&mut s2, ReportRole::Terminal, "X3");
        let d2 = &s2.doc;
        assert!(a_is_source(
            d2,
            d2.get(strip).unwrap(),
            d2.get(motor).unwrap(),
            &c
        ));
        assert!(!a_is_source(
            d2,
            d2.get(motor).unwrap(),
            d2.get(strip).unwrap(),
            &c
        ));
        assert!(a_is_source(d, g(x3), g(x33), &c), "X3 before X33");
        assert!(a_is_source(d, g(a4), g(x33), &c), "X is the target");
        assert!(a_is_source(d, g(a4), g(b34), &c), "A44 before B34");
        assert!(
            !a_is_source(d, g(x3), g(m1), &c),
            "M1 before X3: X is the target"
        );
    }

    #[test]
    fn identifiers_split_into_letters_and_number() {
        let mut o = Object::new(function::CLASS);
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text("X33".into()));
        assert_eq!(identifier(&o), ("X".to_string(), 33));
    }

    #[test]
    fn same_named_shields_are_one_shield() {
        // CAB-005 acceptance: two shields named S1 of one cable are one logical shield;
        // renaming one makes them two.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        function(&mut s, ReportRole::Cable, "W1");
        let name = |s: &mut Session, id: ObjectId, n: &str| {
            s.commit(
                "name",
                vec![Change::SetProp {
                    id,
                    key: crate::symbol::POINT_DESIGNATION.into(),
                    slot: 1,
                    value: Some(Value::Text(n.into())),
                }],
            )
            .unwrap();
        };
        let shields: Vec<ObjectId> = (0..2)
            .map(|_| function(&mut s, ReportRole::Shield, "W1"))
            .collect();
        for id in &shields {
            name(&mut s, *id, "S1");
        }
        let c = Completion::default();
        assert_eq!(cables(&s.doc, &c)[0].logical_shields(&s.doc).len(), 1);
        name(&mut s, shields[1], "S2");
        assert_eq!(cables(&s.doc, &c)[0].logical_shields(&s.doc).len(), 2);
    }

    #[test]
    fn diagonal_lines() {
        assert!(!diagonal(Point::new(0.0, 0.0), Point::new(10.0, 0.0)));
        assert!(diagonal(Point::new(0.0, 0.0), Point::new(10.0, 5.0)));
    }

    #[test]
    fn a_number_of_functions_counts_its_conductors() {
        // FLU-006: free text such as "3+PE".
        for (text, n) in [
            ("3+PE", Some(4)),
            ("3+N+PE", Some(5)),
            ("4PE", Some(4)),
            ("2x2+SH", Some(5)),
            ("5", Some(5)),
            ("", None),
            ("3 wires, thin", Some(3)),
            ("some wires", None),
        ] {
            assert_eq!(conductor_count(text), n, "{text:?}");
        }
    }
}
