//! Pins, pin settings, connectors, terminals and wires of the harness library (T10.3,
//! ADR-0154; spec HPRT-012 … HPRT-016, HPRT-019, HPRT-020, HLIB-050). Pins are child objects of
//! the part variant; members of a grouped or ribbon grouped pin are its children. Settings live
//! once on the part and are overridden per pin; a wire's cross-section is stored in mm² and its
//! AWG derived (ASTM B258).

use crate::command::Change;
use crate::harness_library::{self as hl, ItemType};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A pin (HLIB-050).
pub const PIN_CLASS: &str = "harness_pin";
pub const PIN_KIND_KEY: &str = "harness_pin.kind";
/// The pin designation; for connectable objects the plug designation (HPRT-015).
pub const DESIGNATION_KEY: &str = "harness_pin.designation";
/// The connection point designations, linked to the 3D window (HPRT-013).
pub const CP_KEY: &str = "harness_pin.connection_points";
pub const X_KEY: &str = "harness_pin.x";
pub const Y_KEY: &str = "harness_pin.y";
pub const Z_KEY: &str = "harness_pin.z";
pub const RADIUS_KEY: &str = "harness_pin.radius";
pub const COLOR_KEY: &str = "harness_pin.color";
/// The mark at a ribbon grouped pin's first wire (HLIB-050); without a colour it has none.
pub const NOTCH_COLOR_KEY: &str = "harness_pin.notch_color";
/// A terminal pin's level and terminal designation (HPRT-016).
pub const LEVEL_KEY: &str = "harness_pin.level";
pub const TERMINAL_KEY: &str = "harness_pin.terminal_designation";
/// A relay or contactor pin's contact or coil index (HPRT-013).
pub const INDEX_KEY: &str = "harness_pin.index";
/// A pin's own wire terminal, cavity plug and cavity seal lists apply (HPRT-013).
pub const CUSTOMIZE_KEY: &str = "harness_pin.customize";
/// A grouped pin's pin count; a ribbon grouped pin's size and inline flag (HLIB-050).
pub const COUNT_KEY: &str = "harness_pin.count";
pub const WIDTH_KEY: &str = "harness_pin.width";
pub const HEIGHT_KEY: &str = "harness_pin.height";
pub const LENGTH_KEY: &str = "harness_pin.length";
pub const INLINE_KEY: &str = "harness_pin.inline";
/// A connection pin's mapped pins, their ids one per line (HLIB-050).
pub const MAPPED_KEY: &str = "harness_pin.mapped";
/// On a pin of an assembly's copy in a project: the name in the assembly of the connectable
/// object the pin is on.
pub const ITEM_KEY: &str = "harness_pin.item";

/// The kinds of pin (HLIB-050).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PinKind {
    Single,
    Grouped,
    RibbonGrouped,
    /// An auxiliary pin of assemblies and devices that contained pins map to.
    Connection,
}

impl PinKind {
    pub const ALL: [PinKind; 4] = [
        PinKind::Single,
        PinKind::Grouped,
        PinKind::RibbonGrouped,
        PinKind::Connection,
    ];

    pub fn key(self) -> &'static str {
        match self {
            PinKind::Single => "single",
            PinKind::Grouped => "grouped",
            PinKind::RibbonGrouped => "ribbon_grouped",
            PinKind::Connection => "connection",
        }
    }

    pub fn of(key: &str) -> Option<PinKind> {
        PinKind::ALL.into_iter().find(|k| k.key() == key)
    }

    /// Whether pins of this kind hold virtual pins (grouped and ribbon grouped pins).
    pub fn is_container(self) -> bool {
        matches!(self, PinKind::Grouped | PinKind::RibbonGrouped)
    }
}

pub fn kind(o: &Object) -> PinKind {
    PinKind::of(o.text(PIN_KIND_KEY)).unwrap_or(PinKind::Single)
}

/// The pins directly under part `part` (single, container and connection pins).
pub fn top_pins(doc: &Document, part: ObjectId) -> Vec<&Object> {
    doc.children(part)
        .filter(|o| o.class == PIN_CLASS)
        .collect()
}

/// Every pin a wire attaches to (HPRT-013's table): single pins, and the members of the
/// grouped or ribbon grouped pin; not the containers, not connection pins.
pub fn pins(doc: &Document, part: ObjectId) -> Vec<&Object> {
    let mut out = Vec::new();
    for p in top_pins(doc, part) {
        match kind(p) {
            PinKind::Single => out.push(p),
            PinKind::Grouped | PinKind::RibbonGrouped => {
                out.extend(doc.children(p.id).filter(|o| o.class == PIN_CLASS));
            }
            PinKind::Connection => {}
        }
    }
    out
}

/// The grouped or ribbon grouped pin of part `part`, if it has one.
pub fn container(doc: &Document, part: ObjectId) -> Option<&Object> {
    top_pins(doc, part)
        .into_iter()
        .find(|p| kind(p).is_container())
}

fn new_pin(parent: ObjectId, kind: PinKind, designation: &str) -> Object {
    let mut o = Object::new(PIN_CLASS);
    o.parent = Some(parent);
    o.props
        .insert_raw(PIN_KIND_KEY, 0, Value::Text(kind.key().into()));
    o.props
        .insert_raw(DESIGNATION_KEY, 0, Value::Text(designation.trim().into()));
    o
}

/// A single pin at `at` with `radius` on part `part` (HLIB-050: placed in the 3D window);
/// refused when the part has a grouped pin.
pub fn add_pin(
    doc: &Document,
    part: ObjectId,
    designation: &str,
    at: [f64; 3],
    radius: f64,
) -> Result<(ObjectId, Change), String> {
    if container(doc, part).is_some() {
        return Err("A part with a grouped pin cannot get single pins".into());
    }
    if radius <= 0.0 {
        return Err("A pin needs a radius".into());
    }
    let mut o = new_pin(part, PinKind::Single, designation);
    for (k, v) in [
        (X_KEY, at[0]),
        (Y_KEY, at[1]),
        (Z_KEY, at[2]),
        (RADIUS_KEY, radius),
    ] {
        o.props.insert_raw(k, 0, Value::Dec(v));
    }
    Ok((o.id, Change::Insert(o)))
}

/// A grouped pin, or a ribbon grouped pin of `size` (width, height, length) with the inline
/// flag, on part `part` (HLIB-050): one per part; the part's single pins become its members.
pub fn add_group(
    doc: &Document,
    part: ObjectId,
    ribbon: Option<([f64; 3], bool)>,
) -> Result<(ObjectId, Vec<Change>), String> {
    if container(doc, part).is_some() {
        return Err("A part has one grouped pin".into());
    }
    let kind = if ribbon.is_some() {
        PinKind::RibbonGrouped
    } else {
        PinKind::Grouped
    };
    let mut g = new_pin(part, kind, "");
    if let Some(([w, h, l], inline)) = ribbon {
        for (k, v) in [(WIDTH_KEY, w), (HEIGHT_KEY, h), (LENGTH_KEY, l)] {
            g.props.insert_raw(k, 0, Value::Dec(v));
        }
        g.props.insert_raw(INLINE_KEY, 0, Value::Bool(inline));
    }
    let id = g.id;
    let mut changes = vec![Change::Insert(g)];
    // Converting: the single pins move under the group.
    for p in top_pins(doc, part)
        .into_iter()
        .filter(|p| kind_of_single(p))
    {
        let mut moved = p.clone();
        moved.parent = Some(id);
        changes.push(Change::Remove(p.id));
        changes.push(Change::Insert(moved));
    }
    Ok((id, changes))
}

fn kind_of_single(o: &Object) -> bool {
    kind(o) == PinKind::Single
}

/// `n` new pins in the pin table of part `part`, designated after the existing ones
/// (HPRT-013: only under a grouped or ribbon grouped pin).
pub fn add_table_pins(doc: &Document, part: ObjectId, n: usize) -> Result<Vec<Change>, String> {
    let g = container(doc, part).ok_or(
        "Pins are added in the table only to a grouped pin; place single pins in the 3D window",
    )?;
    let have = doc.children(g.id).filter(|o| o.class == PIN_CLASS).count();
    Ok((0..n)
        .map(|k| Change::Insert(new_pin(g.id, PinKind::Single, &(have + k + 1).to_string())))
        .collect())
}

/// The connection pin of assembly or device `part` mapping `mapped` pins of the parts it
/// contains (HLIB-050): one per assembly or device.
pub fn add_connection_pin(
    doc: &Document,
    part: &Object,
    mapped: &[ObjectId],
) -> Result<(ObjectId, Change), String> {
    if !matches!(
        hl::item_type(part),
        Some(ItemType::Assembly | ItemType::Device)
    ) {
        return Err("Only assemblies and devices have a connection pin".into());
    }
    if top_pins(doc, part.id)
        .iter()
        .any(|p| kind(p) == PinKind::Connection)
    {
        return Err("An assembly or device has one connection pin".into());
    }
    let mut o = new_pin(part.id, PinKind::Connection, "");
    o.props
        .insert_raw(MAPPED_KEY, 0, Value::Text(ids_text(mapped)));
    Ok((o.id, Change::Insert(o)))
}

fn ids_text(ids: &[ObjectId]) -> String {
    ids.iter()
        .map(|i| i.0.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The change mapping `pins` to connection pin `c`.
pub fn set_mapped(c: ObjectId, pins: &[ObjectId]) -> Change {
    Change::set(c, MAPPED_KEY, Value::Text(ids_text(pins)))
}

/// The pins connection pin `c` maps.
pub fn mapped(c: &Object) -> Vec<ObjectId> {
    c.text(MAPPED_KEY)
        .lines()
        .filter_map(ObjectId::parse)
        .collect()
}

/// Pin `pin`'s full name by its part's kind (HPRT-013 … HPRT-016): `designation :
/// connection points` (for connectable objects the designation is the plug designation), and
/// for terminals `terminal designation : connection points - level`; for the device
/// categories and special components the connection points alone (HPRT-017, HPRT-018).
pub fn full_name(t: ItemType, pin: &Object) -> String {
    full_name_by(t, pin, &crate::harness_prefs::naming())
}

/// [`full_name`] with separators `by`: what is stored or read from files has the default
/// ones, whoever works on it.
pub fn full_name_by(t: ItemType, pin: &Object, by: &crate::harness_prefs::Naming) -> String {
    let own = name_in_item(t, pin, by);
    match pin.text(ITEM_KEY) {
        "" => own,
        item => format!("{item}/{own}"),
    }
}

/// [`full_name_by`] without the connectable object an assembly's pin is on.
pub fn name_in_item(t: ItemType, pin: &Object, by: &crate::harness_prefs::Naming) -> String {
    let cp = pin.text(CP_KEY);
    let join = |a: &str| {
        if cp.is_empty() {
            a.to_string()
        } else {
            format!("{a}{}{cp}", by.point)
        }
    };
    match t {
        ItemType::Terminal => {
            let base = join(pin.text(TERMINAL_KEY));
            match pin.text(LEVEL_KEY) {
                "" => base,
                level => format!("{base}{}{level}", by.level),
            }
        } // HPRT-017, HPRT-018: the connection point designations alone.
        t if t.is_device_category() || t.is_special_component() => cp.to_string(),
        _ => join(pin.text(DESIGNATION_KEY)),
    }
}

/// The changes giving every pin of part `part` on `level` the terminal designation `value`
/// (HPRT-016: a level's designation is the designation of all its pins).
pub fn set_level_designation(
    doc: &Document,
    part: ObjectId,
    level: &str,
    value: &str,
) -> Vec<Change> {
    pins(doc, part)
        .into_iter()
        .filter(|p| p.text(LEVEL_KEY) == level)
        .map(|p| Change::set(p.id, TERMINAL_KEY, Value::Text(value.into())))
        .collect()
}

/// The values of [`connectable_type`], in the navigator's button order (HPRT-011).
pub const CONNECTABLE_TYPES: [&str; 4] = ["Single pins", "Grouped", "Ribbon", "No pins"];

/// What part `part`'s pins make it as a connectable object (HPRT-014: derived from the pin
/// kinds, shown as a library column).
pub fn connectable_type(doc: &Document, part: ObjectId) -> &'static str {
    match container(doc, part).map(kind) {
        Some(PinKind::RibbonGrouped) => "Ribbon",
        Some(_) => "Grouped",
        None if pins(doc, part).is_empty() => "No pins",
        None => "Single pins",
    }
}

/// The five "required" flags of a connectable object (HPRT-012).
pub const REQUIRED_KEYS: [(&str, &str); 5] = [
    ("part.harness_requires_multiple_seal", "Multiple seal"),
    ("part.harness_requires_cavity_seal", "Cavity seal"),
    ("part.harness_requires_cavity_plug", "Cavity plug"),
    (
        "part.harness_requires_terminal_on_pin",
        "Wire terminal on pin",
    ),
    ("part.harness_requires_terminal", "Wire terminal"),
];
pub const MULTIPLE_SEAL_KEY: &str = "part.harness_requires_multiple_seal";

/// The pin settings with a value on the part and, overriding it, on a pin (HPRT-012,
/// HPRT-013): the part's key and the pin's key.
pub const SETTINGS: [(&str, &str, &str); 6] = [
    (
        "part.harness_extra_length",
        "harness_pin.extra_length",
        "Fixed extra length",
    ),
    (
        "part.harness_stripping_length",
        "harness_pin.stripping_length",
        "Stripping length",
    ),
    (
        "part.harness_coating",
        "harness_pin.coating",
        "Preferred coating",
    ),
    (CAVITY_SIZE_KEY, "harness_pin.cavity_size", "Cavity size"),
    ("part.harness_sealed", "harness_pin.sealed", "Sealed"),
    (
        MULTIPLE_TERMINAL_KEY,
        "harness_pin.multiple_terminal",
        "Multiple wire terminal",
    ),
];

/// Whether all the wires on a pin share one terminal (HPRJ-059); unset, the document says.
pub const MULTIPLE_TERMINAL_KEY: &str = "part.harness_multiple_terminal";

/// The cavity size, a pin setting and a seal's or plug's own size (HPRT-031).
pub const CAVITY_SIZE_KEY: &str = "part.harness_cavity_size";

/// The lists a pin takes over only when customized (HPRT-013): part numbers, one per line.
pub const LISTS: [(&str, &str, &str); 3] = [
    (
        "part.harness_wire_terminals",
        "harness_pin.wire_terminals",
        "Wire terminals",
    ),
    (
        "part.harness_cavity_plugs",
        "harness_pin.cavity_plugs",
        "Cavity plugs",
    ),
    (
        "part.harness_cavity_seals",
        "harness_pin.cavity_seals",
        "Cavity seals",
    ),
];

/// Pin `pin`'s effective value of setting `part_key` (HPRT-013): its own when it has one,
/// else part `part`'s.
pub fn setting<'a>(part: &'a Object, pin: &'a Object, part_key: &str) -> Option<&'a Value> {
    let pin_key = SETTINGS
        .iter()
        .find(|(p, _, _)| *p == part_key)
        .map(|(_, k, _)| *k)?;
    pin.get(pin_key).or_else(|| part.get(part_key))
}

/// Pin `pin`'s effective list `part_key` (HPRT-013): its own when customized, else part
/// `part`'s; part numbers, one per line.
pub fn list(part: &Object, pin: &Object, part_key: &str) -> Vec<String> {
    let pin_key = LISTS
        .iter()
        .find(|(p, _, _)| *p == part_key)
        .map(|(_, k, _)| *k)
        .unwrap_or_default();
    let customized = pin.get(CUSTOMIZE_KEY).and_then(Value::as_bool) == Some(true);
    let text = if customized {
        pin.text(pin_key)
    } else {
        part.text(part_key)
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

/// A connector's gender (HPRT-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gender {
    NotSet,
    Male,
    Female,
}

pub const GENDER_KEY: &str = "part.harness_gender";
pub const MATING_KEY: &str = "part.harness_mating_component";

impl Gender {
    pub fn key(self) -> &'static str {
        match self {
            Gender::NotSet => "",
            Gender::Male => "male",
            Gender::Female => "female",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Gender::NotSet => "Not set",
            Gender::Male => "Male",
            Gender::Female => "Female",
        }
    }
}

/// Connector `part`'s gender (HPRT-014: bound to the gender function definition): a function
/// template defined for female or male pins decides it, else the stored value.
pub fn gender(doc: &Document, part: &Object) -> Gender {
    let lib = crate::function_definitions::library();
    for t in crate::function_template::templates(doc, part.id) {
        let Some(d) = lib.get(t.text(crate::function_template::DEFINITION_KEY)) else {
            continue;
        };
        let name = d.name().to_lowercase();
        if name.contains("male / female") || name.contains("male and female") {
            continue;
        }
        if name.contains("female pin") {
            return Gender::Female;
        }
        if name.contains("male pin") {
            return Gender::Male;
        }
    }
    match part.text(GENDER_KEY) {
        "male" => Gender::Male,
        "female" => Gender::Female,
        _ => Gender::NotSet,
    }
}

// --- wires (HPRT-019, HPRT-020) ---

pub const CROSS_SECTION_KEY: &str = "part.conductor_cross_section";
/// A wire's stripe colour, shown when it is multi-coloured (HPRT-019, HPRT-021).
pub const STRIPE_COLOR_KEY: &str = "part.harness_stripe_color";
pub const MULTI_COLOR_KEY: &str = "part.harness_multi_color";
pub const AWG_KEY: &str = "part.conductor_cross_section_awg";
pub const INSULATED_KEY: &str = "part.insulation_exists";
pub const OUTSIDE_DIAMETER_KEY: &str = "part.outside_diameter";
pub const BENDING_FACTOR_KEY: &str = "part.harness_bending_radius_factor";
pub const ELECTRICAL_CLASS_KEY: &str = "part.harness_electrical_class";

/// AWG gauge `n` (0000 as −3) as diameter in mm and cross-section in mm² (ASTM B258,
/// HPRT-020).
pub fn awg(n: i32) -> (f64, f64) {
    let d = 0.127 * 92f64.powf(f64::from(36 - n) / 39.0);
    let a = 0.012668 * 92f64.powf(f64::from(36 - n) / 19.5);
    (d, a)
}

/// The AWG reference chart (HPRT-020): gauge, outside diameter in mm and cross-section in mm²
/// of every size from 40 to 4/0, the smallest wire first.
pub fn awg_chart() -> Vec<(String, f64, f64)> {
    (-3..=40)
        .rev()
        .map(|n| {
            let (d, a) = awg(n);
            (awg_text(n), d, a)
        })
        .collect()
}

/// An AWG text as its gauge number: `10`, `0000`, `4/0` (HPRT-020).
pub fn parse_awg(text: &str) -> Option<i32> {
    let t = text.trim().to_lowercase();
    let t = t.strip_prefix("awg").unwrap_or(&t).trim();
    if let Some(z) = t.strip_suffix("/0") {
        return z
            .parse::<i32>()
            .ok()
            .filter(|z| (1..=4).contains(z))
            .map(|z| 1 - z);
    }
    if !t.is_empty() && t.len() > 1 && t.chars().all(|c| c == '0') && t.len() <= 4 {
        return Some(1 - t.len() as i32);
    }
    t.parse::<i32>().ok().filter(|n| (0..=50).contains(n))
}

/// Gauge `n` as written: `4/0` for −3 … `1/0` for 0.
pub fn awg_text(n: i32) -> String {
    if n <= 0 {
        format!("{}/0", 1 - n)
    } else {
        n.to_string()
    }
}

/// What the AWG field shows for cross-section `mm2` (HPRT-019): the one gauge within 5 %,
/// else the range of the two gauges around it.
pub fn awg_for(mm2: f64) -> Option<String> {
    if mm2 <= 0.0 || !mm2.is_finite() {
        return None;
    }
    let (lo, hi) = (-3, 50);
    for n in lo..=hi {
        let a = awg(n).1;
        if (a - mm2).abs() <= 0.05 * a {
            return Some(awg_text(n));
        }
    }
    // Larger gauges are thinner: find the pair around it.
    let mut prev = lo;
    for n in lo..=hi {
        if awg(n).1 < mm2 {
            return Some(if n == lo {
                awg_text(lo)
            } else {
                format!("{}–{}", awg_text(n), awg_text(prev))
            });
        }
        prev = n;
    }
    Some(awg_text(hi))
}

/// The outside diameter of an uninsulated wire of `mm2` (HPRT-019: computed when insulation
/// is off), in mm.
pub fn bare_diameter(mm2: f64) -> f64 {
    (4.0 * mm2 / std::f64::consts::PI).sqrt()
}

fn mm(v: Option<&Value>) -> Option<f64> {
    v.and_then(|v| {
        // Lengths and areas are stored in base units, mm and mm² (ADR-0064).
        v.as_quantity().map(|q| q.base).or_else(|| v.as_dec())
    })
}

/// A wire's cross-section in mm², if set.
pub fn cross_section(o: &Object) -> Option<f64> {
    mm(o.get(CROSS_SECTION_KEY))
}

/// A wire's outside diameter in mm: entered when insulated, computed otherwise (HPRT-019).
pub fn outside_diameter(o: &Object) -> Option<f64> {
    if o.get(INSULATED_KEY).and_then(Value::as_bool) == Some(false) {
        cross_section(o).map(bare_diameter)
    } else {
        mm(o.get(OUTSIDE_DIAMETER_KEY))
    }
}

/// The minimum bending radius of wire or cable `o` in mm (HLIB-028): its outside diameter
/// times its bending radius factor, as master data keep it.
pub fn bending_radius(o: &Object, factor_key: &str) -> Option<f64> {
    let f = o.get(factor_key).and_then(Value::as_dec)?;
    Some(outside_diameter(o)? * f)
}

/// The change giving `o` minimum bending radius `r` mm (HLIB-028): stored as its factor,
/// the radius over the outside diameter; refused without an outside diameter.
pub fn set_bending_radius(o: &Object, factor_key: &str, r: f64) -> Result<Change, String> {
    if r.is_nan() || r < 0.0 {
        return Err("A bending radius is a length of 0 or more".into());
    }
    let d = outside_diameter(o)
        .filter(|d| *d > 0.0)
        .ok_or("The bending radius needs the outside diameter")?;
    Ok(Change::set(o.id, factor_key, Value::Dec(r / d)))
}

/// The IEC 60757 colour codes (HLIB-028).
pub const COLOR_CODES: [&str; 14] = [
    "WH", "BK", "RD", "GN", "YE", "BU", "BN", "OG", "VT", "GY", "PK", "GD", "TQ", "SR",
];

/// A two-colour wire's colour text as base colour and stripe (HLIB-028): `GNYE`, `GN-YE`
/// or `green-yellow` give green with a yellow stripe; none for one colour.
pub fn two_colors(text: &str) -> Option<(String, String)> {
    let t = text.trim();
    let code = |s: &str| -> Option<String> {
        let up = s.trim().to_ascii_uppercase();
        if COLOR_CODES.contains(&up.as_str()) {
            return Some(up);
        }
        let named = [
            ("WHITE", "WH"),
            ("BLACK", "BK"),
            ("RED", "RD"),
            ("GREEN", "GN"),
            ("YELLOW", "YE"),
            ("BLUE", "BU"),
            ("BROWN", "BN"),
            ("ORANGE", "OG"),
            ("VIOLET", "VT"),
            ("GREY", "GY"),
            ("GRAY", "GY"),
            ("PINK", "PK"),
            ("GOLD", "GD"),
            ("TURQUOISE", "TQ"),
            ("SILVER", "SR"),
        ];
        named
            .iter()
            .find(|(n, _)| *n == up)
            .map(|(_, c)| (*c).to_string())
    };
    if let Some((a, b)) = t.split_once('-') {
        return Some((code(a)?, code(b)?));
    }
    if t.len() == 4 && t.is_ascii() {
        return Some((code(&t[..2])?, code(&t[2..])?));
    }
    None
}

/// The changes setting wire `o`'s colour to `value` (plain or multilingual text; HLIB-028):
/// a two-colour value sets the base colour (in every language it has) and the stripe and
/// makes the wire multi-coloured; one colour is set as it is, the stripe left alone.
pub fn set_wire_color(o: &Object, value: &Value) -> Vec<Change> {
    let text = match value {
        Value::Text(t) => t.as_str(),
        Value::MlText(m) => {
            m.0.values()
                .find(|t| !t.trim().is_empty())
                .map_or("", String::as_str)
        }
        _ => "",
    };
    let Some((base, stripe)) = two_colors(text) else {
        return vec![Change::set(o.id, "part.color", value.clone())];
    };
    let color = match value {
        Value::MlText(m) => {
            let mut m = m.clone();
            for t in m.0.values_mut() {
                *t = base.clone();
            }
            Value::MlText(m)
        }
        _ => Value::Text(base),
    };
    vec![
        Change::set(o.id, "part.color", color),
        Change::set(o.id, STRIPE_COLOR_KEY, Value::Text(stripe)),
        Change::set(o.id, MULTI_COLOR_KEY, Value::Bool(true)),
    ]
}

/// The changes deriving a wire's AWG from its cross-section (HPRT-019: filled
/// automatically), for the parts rules.
pub fn derive_wire(o: &Object) -> Vec<Change> {
    if hl::item_type(o) != Some(ItemType::Wire) {
        return Vec::new();
    }
    let want = cross_section(o).and_then(awg_for).unwrap_or_default();
    if o.text(AWG_KEY) == want {
        return Vec::new();
    }
    vec![Change::set(o.id, AWG_KEY, Value::Text(want))]
}

/// What a connectable object's or wire's own data lack or break (HPRT-012 … HPRT-019).
pub fn problems(doc: &Document, o: &Object) -> Vec<String> {
    let mut out = Vec::new();
    let Some(t) = hl::item_type(o) else {
        return out;
    };
    if t == ItemType::Wire {
        if cross_section(o).is_none() {
            out.push("A wire needs its cross-section".into());
        }
        if o.get(INSULATED_KEY).and_then(Value::as_bool) != Some(false)
            && mm(o.get(OUTSIDE_DIAMETER_KEY)).is_none()
        {
            out.push("An insulated wire needs its outside diameter".into());
        }
        if let (Some(a), Some(d)) = (cross_section(o), mm(o.get(OUTSIDE_DIAMETER_KEY)))
            && d < bare_diameter(a)
        {
            out.push("The outside diameter is smaller than the conductor".into());
        }
    }
    let containers = top_pins(doc, o.id)
        .iter()
        .filter(|p| kind(p).is_container())
        .count();
    if containers > 1 {
        out.push("A part has one grouped pin".into());
    }
    if containers == 1
        && top_pins(doc, o.id)
            .iter()
            .any(|p| kind(p) == PinKind::Single)
    {
        out.push("A part with a grouped pin cannot have single pins".into());
    }
    if top_pins(doc, o.id)
        .iter()
        .filter(|p| kind(p) == PinKind::Connection)
        .count()
        > 1
    {
        out.push("An assembly or device has one connection pin".into());
    }
    // HPRT-012: with a multiple seal, pins are not sealed one by one.
    if o.get(MULTIPLE_SEAL_KEY).and_then(Value::as_bool) == Some(true) {
        let sealed = pins(doc, o.id).into_iter().any(|p| {
            p.get("harness_pin.sealed").and_then(Value::as_bool) == Some(true)
                || !list(o, p, "part.harness_cavity_seals").is_empty()
                    && p.get(CUSTOMIZE_KEY).and_then(Value::as_bool) == Some(true)
        });
        if sealed {
            out.push("With a multiple seal, pins cannot be sealed one by one".into());
        }
        for number in list(o, o, "part.harness_cavity_seals") {
            let seal = crate::parts::parts(doc).find(|p| crate::parts::Part(p).number() == number);
            if seal.is_some_and(|s| hl::item_type(s) != Some(ItemType::MultipleSeal)) {
                out.push(format!(
                    "With a multiple seal, the seal list takes only multiple seals ({number})"
                ));
            }
        }
    }
    if !o.text(MATING_KEY).is_empty() {
        let mate =
            crate::parts::parts(doc).find(|p| crate::parts::Part(p).number() == o.text(MATING_KEY));
        match mate {
            Some(m) if hl::item_type(m) == Some(ItemType::Connector) => {}
            _ => out.push(format!(
                "The mating component {} is not a connector of this library",
                o.text(MATING_KEY)
            )),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::harness_part::{self as hp, NewItem};
    use crate::parts;
    use crate::props::PropertyRegistry;

    fn area(v: f64) -> Value {
        Value::Quantity(crate::units::Quantity::in_base(
            crate::units::UnitGroup::Area,
            v,
        ))
    }

    fn length(v: f64) -> Value {
        Value::Quantity(crate::units::Quantity::in_base(
            crate::units::UnitGroup::Length,
            v,
        ))
    }

    fn library() -> (Session, ObjectId) {
        let mut doc = Document::new();
        let mut root = parts::new_database("Lib");
        let mut cats = Vec::new();
        for (n, t) in [
            ("Connectors", ItemType::Connector),
            ("Wires", ItemType::Wire),
            ("Terminals", ItemType::Terminal),
            ("Objects", ItemType::ConnectableObject),
            ("Assemblies", ItemType::Assembly),
            ("Seals", ItemType::CavitySeal),
        ] {
            cats = hl::add_category(&cats, &[], n, t).unwrap();
        }
        root.props.insert_raw(
            hl::CATEGORIES_KEY,
            0,
            Value::Text(hl::categories_text(&cats)),
        );
        let id = root.id;
        doc.insert(root);
        let s =
            Session::new(doc, PropertyRegistry::standard()).with_rules(Box::new(parts::Stamped {
                now: || 1,
                user: || "ada".into(),
            }));
        (s, id)
    }

    fn item(s: &mut Session, root: ObjectId, t: ItemType, number: &str, cat: &str) -> ObjectId {
        // A wire starts with its mandatory cross-section and diameter (HPRT-002).
        let starters = if t == ItemType::Wire {
            vec![
                (CROSS_SECTION_KEY.to_string(), area(1.0)),
                (OUTSIDE_DIAMETER_KEY.to_string(), length(2.0)),
            ]
        } else {
            Vec::new()
        };
        let data = NewItem {
            number: number.into(),
            category: cat.into(),
            starters,
            ..NewItem::default()
        };
        let (id, c) = hp::new_item(&s.doc, root, t, &data).unwrap();
        s.commit("new", vec![c]).unwrap();
        id
    }

    #[test]
    fn grouped_pins_are_one_per_part_and_convert_single_pins() {
        let (mut s, root) = library();
        let con = item(&mut s, root, ItemType::Connector, "C1", "Connectors");
        for (k, d) in ["1", "2"].iter().enumerate() {
            let (_, c) = add_pin(&s.doc, con, d, [k as f64, 0.0, 0.0], 0.5).unwrap();
            s.commit("pin", vec![c]).unwrap();
        }
        assert!(add_table_pins(&s.doc, con, 2).is_err());
        let (_, changes) = add_group(&s.doc, con, None).unwrap();
        s.commit("group", changes).unwrap();
        // HLIB-050 AC: a second grouped pin is refused; the single pins are its members now.
        assert!(add_group(&s.doc, con, None).is_err());
        assert!(add_group(&s.doc, con, Some(([5.0, 1.0, 2.0], true))).is_err());
        assert_eq!(pins(&s.doc, con).len(), 2);
        assert!(add_pin(&s.doc, con, "3", [0.0; 3], 0.5).is_err());
        s.commit("table", add_table_pins(&s.doc, con, 2).unwrap())
            .unwrap();
        let names: Vec<String> = pins(&s.doc, con)
            .iter()
            .map(|p| full_name(ItemType::Connector, p))
            .collect();
        assert_eq!(names.len(), 4);
        assert!(names.contains(&"4".to_string()));
        assert_eq!(connectable_type(&s.doc, con), "Grouped");
    }

    #[test]
    fn a_connection_pin_maps_pins_of_an_assembly() {
        let (mut s, root) = library();
        let con = item(&mut s, root, ItemType::Connector, "C1", "Connectors");
        let mut ids = Vec::new();
        for d in ["1", "2"] {
            let (id, c) = add_pin(&s.doc, con, d, [0.0; 3], 0.5).unwrap();
            s.commit("pin", vec![c]).unwrap();
            ids.push(id);
        }
        let asm = item(&mut s, root, ItemType::Assembly, "A1", "Assemblies");
        let a = s.doc.get(asm).unwrap().clone();
        // HLIB-050 AC: two connector pins mapped to one connection pin.
        let (cp, c) = add_connection_pin(&s.doc, &a, &ids).unwrap();
        s.commit("cp", vec![c]).unwrap();
        assert_eq!(mapped(s.doc.get(cp).unwrap()), ids);
        assert!(add_connection_pin(&s.doc, &a, &[]).is_err());
        let c1 = s.doc.get(con).unwrap().clone();
        assert!(add_connection_pin(&s.doc, &c1, &[]).is_err());
    }

    #[test]
    fn pin_settings_override_the_part_and_lists_need_customize() {
        // HPRT-013 AC: three pins get one extra length; one customized pin keeps its own
        // seal list, the others the part's.
        let (mut s, root) = library();
        let con = item(&mut s, root, ItemType::Connector, "C1", "Connectors");
        let mut ids = Vec::new();
        for d in ["1", "2", "3"] {
            let (id, c) = add_pin(&s.doc, con, d, [0.0; 3], 0.5).unwrap();
            s.commit("pin", vec![c]).unwrap();
            ids.push(id);
        }
        s.commit(
            "global",
            vec![
                Change::set(con, "part.harness_stripping_length", length(5.0)),
                Change::set(
                    con,
                    "part.harness_cavity_seals",
                    Value::Text("SEAL-A".into()),
                ),
            ],
        )
        .unwrap();
        s.commit(
            "extra",
            ids.iter()
                .map(|id| Change::set(*id, "harness_pin.extra_length", length(20.0)))
                .collect(),
        )
        .unwrap();
        s.commit(
            "own",
            vec![
                Change::set(ids[0], CUSTOMIZE_KEY, Value::Bool(true)),
                Change::set(
                    ids[0],
                    "harness_pin.cavity_seals",
                    Value::Text("SEAL-B".into()),
                ),
            ],
        )
        .unwrap();
        let part = s.doc.get(con).unwrap();
        let pin = |k: usize| s.doc.get(ids[k]).unwrap();
        for k in 0..3 {
            assert_eq!(
                setting(part, pin(k), "part.harness_extra_length"),
                Some(&length(20.0))
            );
            assert_eq!(
                setting(part, pin(k), "part.harness_stripping_length"),
                Some(&length(5.0))
            );
        }
        assert_eq!(
            list(part, pin(0), "part.harness_cavity_seals"),
            vec!["SEAL-B"]
        );
        assert_eq!(
            list(part, pin(1), "part.harness_cavity_seals"),
            vec!["SEAL-A"]
        );
        // HPRT-012: with a multiple seal, a pin sealed on its own is refused.
        assert!(
            s.commit(
                "multi",
                vec![Change::set(con, MULTIPLE_SEAL_KEY, Value::Bool(true))]
            )
            .is_err()
        );
    }

    #[test]
    fn names_by_kind_and_terminal_levels() {
        let (mut s, root) = library();
        let obj = item(&mut s, root, ItemType::ConnectableObject, "O1", "Objects");
        let (p, c) = add_pin(&s.doc, obj, "X1", [0.0; 3], 0.5).unwrap();
        s.commit("pin", vec![c]).unwrap();
        s.commit("cp", vec![Change::set(p, CP_KEY, Value::Text("A".into()))])
            .unwrap();
        // HPRT-015 AC: the plug designation in the full pin name.
        assert_eq!(
            full_name(ItemType::ConnectableObject, s.doc.get(p).unwrap()),
            "X1:A"
        );
        // HPRT-016: a two-level terminal; level 2's designation rewrites its pins.
        let term = item(&mut s, root, ItemType::Terminal, "T1", "Terminals");
        let mut ids = Vec::new();
        for (d, side, level) in [
            ("1", "A", "Level 1"),
            ("2", "A", "Level 2"),
            ("2", "B", "Level 2"),
            ("1", "B", "Level 1"),
        ] {
            let (id, c) = add_pin(&s.doc, term, "", [0.0; 3], 0.5).unwrap();
            s.commit("pin", vec![c]).unwrap();
            s.commit(
                "data",
                vec![
                    Change::set(id, TERMINAL_KEY, Value::Text(d.into())),
                    Change::set(id, CP_KEY, Value::Text(side.into())),
                    Change::set(id, LEVEL_KEY, Value::Text(level.into())),
                ],
            )
            .unwrap();
            ids.push(id);
        }
        assert_eq!(
            full_name(ItemType::Terminal, s.doc.get(ids[0]).unwrap()),
            "1:A - Level 1"
        );
        s.commit("level", set_level_designation(&s.doc, term, "Level 2", "7"))
            .unwrap();
        let names: Vec<String> = ids
            .iter()
            .map(|id| full_name(ItemType::Terminal, s.doc.get(*id).unwrap()))
            .collect();
        assert_eq!(names[1], "7:A - Level 2");
        assert_eq!(names[2], "7:B - Level 2");
        assert_eq!(names[3], "1:B - Level 1");
    }

    #[test]
    fn awg_follows_astm_b258() {
        // HPRT-020 AC: AWG 10 gives 2.588 mm and 5.261 mm²; the example n = 1.
        let (d, a) = awg(10);
        assert!((d - 2.588).abs() < 0.0005 && (a - 5.261).abs() < 0.0005);
        let (d, a) = awg(1);
        assert!((d - 7.348).abs() < 0.0005 && (a - 42.409).abs() < 0.0005);
        // The spec's table gives 107.16 mm² for 4/0; its own formula gives 107.22.
        let (d, a) = awg(parse_awg("4/0").unwrap());
        assert!((d - 11.684).abs() < 0.0005 && (a - 107.16).abs() < 0.1);
        assert_eq!(parse_awg("0000"), Some(-3));
        assert_eq!(parse_awg("00"), Some(-1));
        assert_eq!(parse_awg("AWG 22"), Some(22));
        assert_eq!(parse_awg("5/0"), None);
        // HPRT-019: within 5 % one gauge, else the range around it.
        assert_eq!(awg_for(5.26).as_deref(), Some("10"));
        assert_eq!(awg_for(2.5).as_deref(), Some("13"));
        assert_eq!(awg_for(4.0).as_deref(), Some("11"));
        assert_eq!(awg_for(3.6).as_deref(), Some("12–11"));
        assert_eq!(awg_for(0.0), None);
        assert!((bare_diameter(2.5) - 1.784).abs() < 0.001);
    }

    #[test]
    fn a_wire_needs_its_cross_section_and_its_diameter_when_insulated() {
        let (mut s, root) = library();
        // Without its mandatory data a wire is refused.
        let bare = NewItem {
            number: "W0".into(),
            category: "Wires".into(),
            ..NewItem::default()
        };
        let (_, c) = hp::new_item(&s.doc, root, ItemType::Wire, &bare).unwrap();
        assert!(s.commit("new", vec![c]).is_err());
        let w = item(&mut s, root, ItemType::Wire, "W1", "Wires");
        s.commit(
            "data",
            vec![
                Change::set(w, CROSS_SECTION_KEY, area(2.5)),
                Change::set(w, INSULATED_KEY, Value::Bool(false)),
                Change::SetProp {
                    id: w,
                    key: OUTSIDE_DIAMETER_KEY.into(),
                    slot: 0,
                    value: None,
                },
            ],
        )
        .unwrap();
        let o = s.doc.get(w).unwrap();
        assert!(problems(&s.doc, o).is_empty());
        assert!((outside_diameter(o).unwrap() - 1.784).abs() < 0.001);
        // HPRT-019 AC: 2.5 mm² fills the AWG field.
        assert_eq!(o.text(AWG_KEY), "13");
        // Insulation on: the outside diameter is needed again.
        assert!(
            s.commit(
                "ins",
                vec![Change::set(w, INSULATED_KEY, Value::Bool(true))]
            )
            .is_err()
        );
        // A diameter smaller than the conductor is refused.
        assert!(
            s.commit(
                "thin",
                vec![
                    Change::set(w, INSULATED_KEY, Value::Bool(true)),
                    Change::set(w, OUTSIDE_DIAMETER_KEY, length(1.0)),
                ]
            )
            .is_err()
        );
    }

    #[test]
    fn gender_follows_the_function_definition() {
        // HPRT-014 AC.
        let (mut s, root) = library();
        let con = item(&mut s, root, ItemType::Connector, "C1", "Connectors");
        let lib = crate::function_definitions::library();
        let def = |name: &str| {
            lib.definitions
                .iter()
                .find(|d| d.name() == name)
                .map(|d| d.key.clone())
                .unwrap()
        };
        let (t, c) =
            crate::function_template::add(&s.doc, con, &def("Part placement, plug (male pin)"))
                .unwrap();
        s.commit("tpl", vec![c]).unwrap();
        assert_eq!(gender(&s.doc, s.doc.get(con).unwrap()), Gender::Male);
        s.commit(
            "female",
            vec![Change::set(
                t,
                crate::function_template::DEFINITION_KEY,
                Value::Text(def("Part placement, plug (female pin)")),
            )],
        )
        .unwrap();
        assert_eq!(gender(&s.doc, s.doc.get(con).unwrap()), Gender::Female);
    }

    #[test]
    fn a_pin_out_of_every_function_definition_keeps_the_part_from_being_saved() {
        // HPRT-009 AC: four pins, one removed from its definition, cannot be saved.
        let (mut s, root) = library();
        let con = item(&mut s, root, ItemType::Connector, "C1", "Connectors");
        let (_, g) = add_group(&s.doc, con, None).unwrap();
        s.commit("group", g).unwrap();
        let p = add_table_pins(&s.doc, con, 4).unwrap();
        s.commit("pins", p).unwrap();
        assert!(
            crate::harness_functions::unassigned(&s.doc, con).is_empty(),
            "no definitions, none unassigned"
        );
        let lib = crate::function_definitions::library();
        let key = lib
            .definitions
            .iter()
            .find(|d| d.name() == "Part placement, plug (male pin)")
            .map(|d| d.key.clone())
            .unwrap();
        let mut tpls = Vec::new();
        for d in ["1", "2", "3", "4"] {
            let (t, c) = crate::function_template::add(&s.doc, con, &key).unwrap();
            s.commit("tpl", vec![c]).unwrap();
            // Connection point designations count from slot 1.
            s.commit(
                "pin",
                vec![Change::SetProp {
                    id: t,
                    key: crate::function_template::DESIGNATIONS_KEY.into(),
                    slot: 1,
                    value: Some(Value::Text(d.into())),
                }],
            )
            .unwrap();
            tpls.push(t);
        }
        let issues = |s: &crate::command::Session| {
            crate::harness_library_ops::issues(&s.doc, s.doc.get(con).unwrap())
                .into_iter()
                .filter(|i| i.error)
                .map(|i| i.text)
                .collect::<Vec<_>>()
        };
        assert!(issues(&s).is_empty(), "{:?}", issues(&s));
        s.commit(
            "unassign",
            vec![Change::SetProp {
                id: tpls[3],
                key: crate::function_template::DESIGNATIONS_KEY.into(),
                slot: 1,
                value: None,
            }],
        )
        .unwrap();
        assert_eq!(crate::harness_functions::unassigned(&s.doc, con).len(), 1);
        assert!(issues(&s).iter().any(|i| i.contains("not assigned")));
    }

    #[test]
    fn two_colour_wires_and_the_bending_radius_both_ways() {
        // HLIB-028 AC: green-yellow is green with a yellow stripe.
        assert_eq!(two_colors("green-yellow"), Some(("GN".into(), "YE".into())));
        assert_eq!(two_colors("GNYE"), Some(("GN".into(), "YE".into())));
        assert_eq!(two_colors("GN"), None);
        assert_eq!(two_colors("blue-sky"), None);
        let mut w = Object::new(crate::parts::CLASS);
        w.props.insert_raw(OUTSIDE_DIAMETER_KEY, 0, Value::Dec(2.0));
        w.props.insert_raw(BENDING_FACTOR_KEY, 0, Value::Dec(4.0));
        let cs = set_wire_color(&w, &Value::Text("green-yellow".into()));
        assert!(cs.contains(&Change::set(
            w.id,
            STRIPE_COLOR_KEY,
            Value::Text("YE".into())
        )));
        assert!(cs.contains(&Change::set(w.id, MULTI_COLOR_KEY, Value::Bool(true))));
        // The radius is the diameter times the factor, and a radius gives the factor back.
        assert_eq!(bending_radius(&w, BENDING_FACTOR_KEY), Some(8.0));
        assert_eq!(
            set_bending_radius(&w, BENDING_FACTOR_KEY, 10.0).unwrap(),
            Change::set(w.id, BENDING_FACTOR_KEY, Value::Dec(5.0))
        );
        w.props.remove(OUTSIDE_DIAMETER_KEY, 0);
        assert!(set_bending_radius(&w, BENDING_FACTOR_KEY, 10.0).is_err());
    }

    #[test]
    fn the_awg_chart_runs_from_the_smallest_wire_to_the_largest() {
        // HPRT-020 AC.
        let chart = awg_chart();
        assert_eq!(chart.len(), 44);
        assert_eq!(chart[0].0, awg_text(40));
        let (_, d, a) = chart.iter().find(|r| r.0 == awg_text(10)).unwrap();
        assert_eq!(
            (format!("{d:.3}"), format!("{a:.3}")),
            ("2.588".into(), "5.261".into())
        );
    }
}
