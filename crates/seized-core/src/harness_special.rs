//! Type-specific properties of special components, cable ducts (T10.25; spec HPRT-018,
//! HPRT-026), accessories and surface protections (T10.26; HPRT-030 … HPRT-033, HPRT-036,
//! HPRT-037): the fields of each item type, listed here once for the library editor to show
//! and the property catalogue to define, with the mandatory ones; the special components'
//! sphere (HPRT-018) and the upgrade giving older ones theirs; label texts with variables;
//! a braided sleeve's fill-dependent length; a wrap tape's overlap kept as ratio and length.

use crate::command::Change;
use crate::harness_library::{self as hl, ItemType};
use crate::object::{Document, Object};
use crate::value::Value;

/// A splice's connection type: abutting or overlapping (HPRT-018).
pub const SPLICE_CONNECTION_KEY: &str = "part.harness_splice_connection";
/// For an overlapping splice: how far the wires overlap.
pub const EMBEDDED_LENGTH_KEY: &str = "part.harness_embedded_length";
pub const RESPONSE_TIME_KEY: &str = "part.harness_response_time";
pub const RATED_CURRENT_KEY: &str = "part.harness_rated_current";
pub const POWER_CONSUMPTION_KEY: &str = "part.harness_power_consumption";
pub const CAPACITY_KEY: &str = "part.harness_capacity";
pub const RESISTANCE_KEY: &str = "part.harness_resistance";
pub const POWER_DISSIPATION_KEY: &str = "part.harness_power_dissipation";
/// The 3D colour: the catalogue's part colour, which wires use too.
pub const COLOR_KEY: &str = "part.color";
/// A special component's sphere diameter.
pub const SIZE_KEY: &str = "part.harness_size";
/// Whether a special component has its sphere (HPRT-018: older ones have none until
/// upgraded).
pub const REPRESENTATION_KEY: &str = "part.harness_representation";
/// A cable duct's delivery length (HPRT-026).
pub const DELIVERY_LENGTH_KEY: &str = "part.harness_delivery_length";
/// A solid duct has no fingers and slots.
pub const SOLID_KEY: &str = "part.harness_duct_solid";
pub const FINGER_WIDTH_KEY: &str = "part.harness_finger_width";
pub const SLOT_WIDTH_KEY: &str = "part.harness_slot_width";

/// A cable tie's largest bundle and its width (HPRT-030).
pub const MAX_BUNDLE_KEY: &str = "part.harness_max_bundle_diameter";
pub const TIE_WIDTH_KEY: &str = "part.harness_tie_width";
/// The range of diameters a seal or sleeve suits (HPRT-031, HPRT-036).
pub const DIAMETER_MIN_KEY: &str = "part.harness_diameter_min";
pub const DIAMETER_MAX_KEY: &str = "part.harness_diameter_max";
pub use crate::harness_pins::CAVITY_SIZE_KEY;
/// A label's text, with variables (HPRT-032).
pub const LABEL_TEXT_KEY: &str = "part.harness_label_text";
/// Braided sleeves (HPRT-036): knitted density and length correction in percent.
pub const DENSITY_KEY: &str = "part.harness_knitted_density";
pub const CROSSINGS_KEY: &str = "part.harness_braid_crossings";
pub const LENGTH_CORRECTION_KEY: &str = "part.harness_length_correction";
/// The surface protections' 3D material and 2D hatch, by name (HPRT-037; the style
/// library defines them).
pub const MATERIAL_KEY: &str = "part.harness_material";
pub const HATCH_KEY: &str = "part.harness_hatch";
pub const WALL_THICKNESS_KEY: &str = "part.harness_wall_thickness";
pub const INSIDE_DIAMETER_KEY: &str = "part.harness_inside_diameter";
/// Flexible tubing's fill ratio, percent of the inner space.
pub const FILL_RATIO_KEY: &str = "part.harness_fill_ratio";
/// Shrink tubing: the diameter before and the smallest inner diameter after shrinking.
pub const DIAMETER_KEY: &str = "part.harness_diameter";
pub const SHRINK_DIAMETER_KEY: &str = "part.harness_shrink_diameter";
pub const THICKNESS_KEY: &str = "part.harness_thickness";
/// A wrap tape's overlap as a percentage of its width and as a length, kept in line.
pub const OVERLAP_RATIO_KEY: &str = "part.harness_overlap_ratio";
pub const OVERLAP_LENGTH_KEY: &str = "part.harness_overlap_length";

/// The splice connection types, by key with their English names.
pub const CONNECTIONS: [(&str, &str); 2] =
    [("abutting", "Abutting"), ("overlapping", "Overlapping")];

/// A new special component's sphere: diameter, mm, and colour.
pub const DEFAULT_SIZE: f64 = 4.0;
pub const DEFAULT_COLOR: &str = "#808080";

/// The type-specific fields of item type `t`, in the order shown (HPRT-018, HPRT-026);
/// none for types without a special section of this kind.
pub fn fields(t: ItemType) -> &'static [&'static str] {
    use ItemType::*;
    const GENERAL: [&str; 2] = [COLOR_KEY, SIZE_KEY];
    match t {
        Splice => &[
            SPLICE_CONNECTION_KEY,
            EMBEDDED_LENGTH_KEY,
            GENERAL[0],
            GENERAL[1],
        ],
        Fuse => &[RESPONSE_TIME_KEY, RATED_CURRENT_KEY, GENERAL[0], GENERAL[1]],
        Light => &[
            POWER_CONSUMPTION_KEY,
            RATED_CURRENT_KEY,
            GENERAL[0],
            GENERAL[1],
        ],
        Capacitor => &[
            CAPACITY_KEY,
            crate::harness_cable::MAX_VOLTAGE_KEY,
            GENERAL[0],
            GENERAL[1],
        ],
        Resistor => &[
            RESISTANCE_KEY,
            POWER_DISSIPATION_KEY,
            GENERAL[0],
            GENERAL[1],
        ],
        CableDuct => &[
            crate::part_data::WIDTH_KEY,
            crate::part_data::HEIGHT_KEY,
            DELIVERY_LENGTH_KEY,
            SOLID_KEY,
            FINGER_WIDTH_KEY,
            SLOT_WIDTH_KEY,
            COLOR_KEY,
        ],
        CableTie => &[MAX_BUNDLE_KEY, TIE_WIDTH_KEY, COLOR_KEY],
        CavitySeal => &[DIAMETER_MIN_KEY, DIAMETER_MAX_KEY, CAVITY_SIZE_KEY],
        CavityPlug => &[CAVITY_SIZE_KEY],
        Label => &[LABEL_TEXT_KEY, crate::part_data::WIDTH_KEY, COLOR_KEY],
        BraidedSleeve => &[
            DIAMETER_MIN_KEY,
            DIAMETER_MAX_KEY,
            DENSITY_KEY,
            CROSSINGS_KEY,
            LENGTH_CORRECTION_KEY,
            MATERIAL_KEY,
            HATCH_KEY,
        ],
        Loom => &[
            WALL_THICKNESS_KEY,
            DIAMETER_MAX_KEY,
            MATERIAL_KEY,
            HATCH_KEY,
        ],
        FlexibleTubing => &[
            INSIDE_DIAMETER_KEY,
            crate::harness_pins::OUTSIDE_DIAMETER_KEY,
            crate::harness_cable::BENDING_FACTOR_KEY,
            FILL_RATIO_KEY,
            MATERIAL_KEY,
            HATCH_KEY,
        ],
        ShrinkTubing => &[
            DIAMETER_KEY,
            SHRINK_DIAMETER_KEY,
            LENGTH_CORRECTION_KEY,
            MATERIAL_KEY,
            HATCH_KEY,
        ],
        WrapTape => &[
            THICKNESS_KEY,
            crate::part_data::WIDTH_KEY,
            OVERLAP_RATIO_KEY,
            OVERLAP_LENGTH_KEY,
            MATERIAL_KEY,
            HATCH_KEY,
        ],
        SurfaceProtection => &[MATERIAL_KEY, HATCH_KEY],
        _ => &[],
    }
}

/// The fields item type `t` cannot be saved or imported without (HPRT-030; HLIB-018,
/// HLIB-020, HLIB-021). A wire terminal's ranges are `harness_cable`'s.
pub fn mandatory(t: ItemType) -> &'static [&'static str] {
    use ItemType::*;
    match t {
        Splice | Capacitor | Resistor | Fuse | Light => &[SIZE_KEY],
        CableTie => &[MAX_BUNDLE_KEY, TIE_WIDTH_KEY],
        CavitySeal => &[CAVITY_SIZE_KEY, DIAMETER_MIN_KEY, DIAMETER_MAX_KEY],
        CavityPlug => &[CAVITY_SIZE_KEY],
        Loom => &[DIAMETER_MAX_KEY, WALL_THICKNESS_KEY],
        WrapTape => &[crate::part_data::WIDTH_KEY],
        FlexibleTubing => &[
            INSIDE_DIAMETER_KEY,
            crate::harness_pins::OUTSIDE_DIAMETER_KEY,
        ],
        BraidedSleeve => &[DIAMETER_MIN_KEY, DIAMETER_MAX_KEY],
        ShrinkTubing => &[DIAMETER_KEY],
        _ => &[],
    }
}

/// Why part `o` cannot be saved for want of its type's mandatory fields (HPRT-030), one
/// text per missing field.
pub fn missing(o: &Object) -> Vec<String> {
    let Some(t) = hl::item_type(o) else {
        return Vec::new();
    };
    let reg = crate::props::PropertyRegistry::shared();
    mandatory(t)
        .iter()
        .filter(|k| o.get(k).is_none())
        .map(|k| {
            let name = reg
                .get(crate::parts::CLASS, k)
                .map_or((*k).to_string(), |d| d.name.clone());
            format!("{name} is mandatory for a {}", t.label().to_lowercase())
        })
        .collect()
}

/// What a label's variables stand for where it is placed (HPRT-032): its carrier's name
/// (a ribbon cable's tree name) and version, the from and to connectable objects and pins,
/// the cable the carrier belongs to; the label's own external numbers come from the library.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LabelPlace {
    pub name: String,
    pub version: String,
    pub connector_1: String,
    pub connector_2: String,
    pub pin_1: String,
    pub pin_2: String,
    pub parent_cable: String,
}

/// The variables a label text may hold, with what each stands for (HPRT-032).
pub const LABEL_VARIABLES: [(&str, &str); 11] = [
    ("$NAME$", "Object name"),
    ("$VERSION$", "Version of the cable"),
    ("$CROSS_REFERENCE$", "Cross-reference number"),
    ("$INTERNAL$", "Internal number"),
    ("$SUPPLIER$", "Supplier number"),
    ("$MANUFACTURER$", "Manufacturer number"),
    ("$CONNECTOR1$", "Connector 1"),
    ("$CONNECTOR2$", "Connector 2"),
    ("$PIN1$", "Pin 1"),
    ("$PIN2$", "Pin 2"),
    ("$PARENT_CABLE$", "Parent cable"),
];

/// What each of [`LABEL_VARIABLES`] is for label part `label` at `place` (HPRT-032): the
/// external numbers are the part's first of each kind; without a value it is empty.
pub fn label_values(doc: &Document, label: &Object, place: &LabelPlace) -> [String; 11] {
    use crate::harness_part::{NumberType, external_numbers};
    let numbers = external_numbers(doc, label.id);
    let number = |k: NumberType| {
        numbers
            .iter()
            .find(|n| n.kind == k)
            .map(|n| n.number.clone())
            .unwrap_or_default()
    };
    [
        place.name.clone(),
        place.version.clone(),
        number(NumberType::CrossReference),
        number(NumberType::Internal),
        number(NumberType::Supplier),
        number(NumberType::Manufacturer),
        place.connector_1.clone(),
        place.connector_2.clone(),
        place.pin_1.clone(),
        place.pin_2.clone(),
        place.parent_cable.clone(),
    ]
}

/// Label `label`'s text with its variables resolved at `place` (HPRT-032); text that is no
/// variable stays.
pub fn resolve_label(doc: &Document, label: &Object, place: &LabelPlace) -> String {
    let values = label_values(doc, label, place);
    let mut text = label.text(LABEL_TEXT_KEY).to_string();
    for ((var, _), v) in LABEL_VARIABLES.iter().zip(values) {
        text = text.replace(var, &v);
    }
    text
}

fn number(o: &Object, key: &str) -> Option<f64> {
    o.get(key)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
}

/// The length to order of braided sleeve `o` laid `length` long over a bundle of
/// `bundle` diameter (HPRT-036): the correction is nothing up to the sleeve's minimum
/// diameter and grows with the fill to the full percentage at its maximum;
/// length × (1 + fill × correction).
pub fn sleeve_length(o: &Object, length: f64, bundle: f64) -> f64 {
    let (Some(lo), Some(hi)) = (number(o, DIAMETER_MIN_KEY), number(o, DIAMETER_MAX_KEY)) else {
        return length;
    };
    let correction = number(o, LENGTH_CORRECTION_KEY).unwrap_or(0.0) / 100.0;
    let fill = if hi > lo {
        ((bundle - lo) / (hi - lo)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length * (1.0 + fill * correction)
}

/// The changes keeping wrap tapes' overlap ratio and length in line (HPRT-037), for the
/// parts database's rules: a new length sets the ratio, a new ratio or width the length.
pub fn derive(doc: &Document, applied: &[Change]) -> Vec<Change> {
    let mut out = Vec::new();
    for c in applied {
        let Change::SetProp { id, key, .. } = c else {
            continue;
        };
        let Some(o) = doc.get(*id) else { continue };
        if hl::item_type(o) != Some(ItemType::WrapTape) {
            continue;
        }
        let Some(width) = number(o, crate::part_data::WIDTH_KEY).filter(|w| *w > 0.0) else {
            continue;
        };
        let length = |mm: f64| {
            Value::Quantity(crate::units::Quantity::in_base(
                crate::units::UnitGroup::Length,
                mm,
            ))
        };
        match key.as_str() {
            OVERLAP_LENGTH_KEY => {
                if let Some(l) = number(o, OVERLAP_LENGTH_KEY) {
                    out.push(Change::set(
                        *id,
                        OVERLAP_RATIO_KEY,
                        Value::Dec(l / width * 100.0),
                    ));
                }
            }
            OVERLAP_RATIO_KEY | crate::part_data::WIDTH_KEY => {
                if let Some(r) = number(o, OVERLAP_RATIO_KEY) {
                    out.push(Change::set(
                        *id,
                        OVERLAP_LENGTH_KEY,
                        length(r / 100.0 * width),
                    ));
                }
            }
            _ => {}
        }
    }
    out
}

/// Whether field `key` of part `o` may be edited now: the embedded length only for an
/// overlapping splice, the finger and slot widths only for a slotted duct.
pub fn enabled(o: &Object, key: &str) -> bool {
    match key {
        EMBEDDED_LENGTH_KEY => o.text(SPLICE_CONNECTION_KEY) == "overlapping",
        FINGER_WIDTH_KEY | SLOT_WIDTH_KEY => {
            o.get(SOLID_KEY).and_then(Value::as_bool) != Some(true)
        }
        _ => true,
    }
}

/// Why `key` of part `o` cannot be set now, if it cannot.
pub fn check_set(o: &Object, key: &str) -> Result<(), String> {
    if enabled(o, key) {
        return Ok(());
    }
    Err(match key {
        EMBEDDED_LENGTH_KEY => "Only an overlapping splice has an embedded length".into(),
        _ => "A solid duct has no fingers or slots".into(),
    })
}

fn length(o: &Object, key: &str) -> Option<f64> {
    o.get(key)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
}

/// The setting with the size new special components of type `t` are made with (HLIB-072).
pub fn size_setting(t: ItemType) -> Option<&'static str> {
    Some(match t {
        ItemType::Capacitor => "user.harness.default_size.capacitor",
        ItemType::Fuse => "user.harness.default_size.fuse",
        ItemType::Light => "user.harness.default_size.light",
        ItemType::Resistor => "user.harness.default_size.resistor",
        ItemType::Splice => "user.harness.default_size.splice",
        _ => return None,
    })
}

/// Gives the special components `changes` create without a size the one `size` holds for their
/// type (HLIB-072): made by hand or read from schematic data alike.
pub fn with_default_sizes(changes: &mut [Change], size: impl Fn(&'static str) -> f64) {
    for c in changes {
        let Change::Insert(o) = c else { continue };
        let setting = hl::item_type(o).and_then(size_setting);
        if let Some(setting) = setting.filter(|_| length(o, SIZE_KEY).is_none()) {
            let d = crate::units::Quantity::in_base(crate::units::UnitGroup::Length, size(setting));
            o.props.insert_raw(SIZE_KEY, 0, Value::Quantity(d));
        }
    }
}

/// A special component's sphere (HPRT-018): its radius and colour, at the origin and never
/// moved from it; none for other items and for older components not yet upgraded.
pub fn representation(o: &Object) -> Option<(f64, [f32; 4])> {
    hl::item_type(o).filter(|t| t.is_special_component())?;
    if o.get(REPRESENTATION_KEY).and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let d = length(o, SIZE_KEY)
        .filter(|d| *d > 0.0)
        .unwrap_or(DEFAULT_SIZE);
    let color = crate::connection_data::part_color(o)
        .and_then(|c| crate::connection_data::rgba(&c))
        .or_else(|| crate::connection_data::rgba(DEFAULT_COLOR))
        .expect("the default colour is valid");
    Some((d / 2.0, color))
}

/// What a new part of type `t` starts with beyond its type (HPRT-018: a special component
/// gets its sphere in the default size; without a colour it is drawn in the default one).
pub fn starters(t: ItemType) -> Vec<(&'static str, Value)> {
    if !t.is_special_component() {
        return Vec::new();
    }
    // Without a size it is drawn in the default one until [`with_default_sizes`].
    vec![(REPRESENTATION_KEY, Value::Bool(true))]
}

/// The upgrade of older special components (HPRT-018): each without its sphere gets one,
/// of the size and colour it already has (the defaults where it has none).
pub fn upgrade(doc: &Document) -> Vec<Change> {
    let mut out = Vec::new();
    for o in crate::parts::parts(doc) {
        let Some(t) = hl::item_type(o).filter(|t| t.is_special_component()) else {
            continue;
        };
        if o.get(REPRESENTATION_KEY).is_some() {
            continue;
        }
        for (k, v) in starters(t) {
            if o.get(k).is_none() || k == REPRESENTATION_KEY {
                out.push(Change::set(o.id, k, v));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_part as hp;
    use crate::harness_part::test_library::{item, library};
    use crate::props::PropertyRegistry;

    const TYPES: [ItemType; 4] = [
        ItemType::Splice,
        ItemType::Fuse,
        ItemType::Resistor,
        ItemType::CableDuct,
    ];

    #[test]
    fn an_overlapping_splice_enables_the_embedded_length() {
        let (mut s, root) = library(&TYPES);
        let id = item(&mut s, root, ItemType::Splice, "SP-1");
        let o = s.doc.get(id).unwrap();
        assert!(fields(ItemType::Splice).contains(&EMBEDDED_LENGTH_KEY));
        // T10.25 AC: abutting (or unset) keeps the embedded length off.
        assert!(!enabled(o, EMBEDDED_LENGTH_KEY));
        assert!(check_set(o, EMBEDDED_LENGTH_KEY).is_err());
        s.commit_system(
            "overlap",
            vec![Change::set(
                id,
                SPLICE_CONNECTION_KEY,
                Value::Text("overlapping".into()),
            )],
        )
        .unwrap();
        let o = s.doc.get(id).unwrap();
        assert!(enabled(o, EMBEDDED_LENGTH_KEY));
        assert!(check_set(o, EMBEDDED_LENGTH_KEY).is_ok());
        // Every field is in the catalogue for the editor to parse.
        let reg = PropertyRegistry::standard();
        for t in [
            ItemType::Splice,
            ItemType::Fuse,
            ItemType::Light,
            ItemType::Capacitor,
            ItemType::Resistor,
            ItemType::CableDuct,
        ] {
            for k in fields(t) {
                assert!(reg.get(crate::parts::CLASS, k).is_some(), "{k}");
            }
        }
    }

    #[test]
    fn solid_makes_finger_and_slot_width_read_only() {
        let (mut s, root) = library(&TYPES);
        let id = item(&mut s, root, ItemType::CableDuct, "D-1");
        assert!(enabled(s.doc.get(id).unwrap(), FINGER_WIDTH_KEY));
        s.commit_system("solid", vec![Change::set(id, SOLID_KEY, Value::Bool(true))])
            .unwrap();
        let o = s.doc.get(id).unwrap();
        for k in [FINGER_WIDTH_KEY, SLOT_WIDTH_KEY] {
            assert!(!enabled(o, k));
            assert!(check_set(o, k).is_err());
        }
        assert!(enabled(o, crate::part_data::WIDTH_KEY));
        // T10.25 AC: the mechanical types have no special section.
        for t in [
            ItemType::Part,
            ItemType::ConnectorHousing,
            ItemType::Backshell,
            ItemType::HookUp,
            ItemType::LockSystem,
        ] {
            assert!(!hp::sections(t).special && fields(t).is_empty(), "{t:?}");
        }
    }

    #[test]
    fn special_components_have_a_sphere_and_older_ones_are_upgraded() {
        let (mut s, root) = library(&TYPES);
        let fuse = item(&mut s, root, ItemType::Fuse, "F-1");
        let (r, _) = representation(s.doc.get(fuse).unwrap()).unwrap();
        assert_eq!(r, DEFAULT_SIZE / 2.0);
        // A fuse is a connectable object with pin settings like the others.
        assert!(hp::sections(ItemType::Fuse).pins);
        // An older resistor: a size and colour, but no sphere.
        let old = item(&mut s, root, ItemType::Resistor, "R-1");
        s.commit_system(
            "older",
            vec![
                Change::SetProp {
                    id: old,
                    key: REPRESENTATION_KEY.into(),
                    slot: 0,
                    value: None,
                },
                Change::set(
                    old,
                    COLOR_KEY,
                    Value::MlText(crate::value::MlText::single(
                        crate::value::Lang::new("en"),
                        "RD",
                    )),
                ),
                Change::set(
                    old,
                    SIZE_KEY,
                    Value::Quantity(crate::units::Quantity::in_base(
                        crate::units::UnitGroup::Length,
                        10.0,
                    )),
                ),
            ],
        )
        .unwrap();
        assert!(representation(s.doc.get(old).unwrap()).is_none());
        let cs = upgrade(&s.doc);
        s.commit_system("upgrade", cs).unwrap();
        // Identical size and colour.
        let (r, c) = representation(s.doc.get(old).unwrap()).unwrap();
        assert_eq!(r, 5.0);
        assert_eq!(Some(c), crate::connection_data::rgba("RD"));
        assert!(upgrade(&s.doc).is_empty());
    }

    #[test]
    fn a_motor_and_a_plc_offer_the_same_pin_settings_and_accept_a_2d_window() {
        use crate::harness_pins as pn;
        use crate::harness_window2d as w2;
        // T10.25 AC (HPRT-017).
        let (mut s, root) = library(&[ItemType::Motor, ItemType::Plc, ItemType::Light]);
        let motor = item(&mut s, root, ItemType::Motor, "M-1");
        let plc = item(&mut s, root, ItemType::Plc, "PLC-1");
        assert_eq!(hp::sections(ItemType::Motor), hp::sections(ItemType::Plc));
        assert!(hp::sections(ItemType::Motor).pins);
        assert_eq!(hp::sections(ItemType::Plc).window_2d, hp::Avail::Optional);
        for part in [motor, plc] {
            let (w, c) = w2::add_window(&s.doc, part);
            s.commit("window", vec![c]).unwrap();
            assert_eq!(w2::windows(&s.doc, part)[0].id, w);
        }
        // Their pins are named by the connection point designations alone.
        let (pin, c) = pn::add_pin(&s.doc, motor, "1", [0.0, 0.0, 0.0], 0.5).unwrap();
        s.commit("pin", vec![c]).unwrap();
        s.commit(
            "cp",
            vec![Change::set(pin, pn::CP_KEY, Value::Text("U1".into()))],
        )
        .unwrap();
        assert_eq!(
            pn::full_name(ItemType::Motor, s.doc.get(pin).unwrap()),
            "U1"
        );
        // A special component's connecting point sits at the centre, pointing right.
        let light = item(&mut s, root, ItemType::Light, "H-1");
        let (w, c) = w2::add_window(&s.doc, light);
        s.commit("window", vec![c]).unwrap();
        let (at, dir) = w2::connecting_point(s.doc.get(w).unwrap());
        let ((bw, bh), _) = w2::background(s.doc.get(w).unwrap());
        assert_eq!((at.x, at.y, dir), (bw / 2.0, bh / 2.0, 0.0));
    }

    fn length(mm: f64) -> Value {
        Value::Quantity(crate::units::Quantity::in_base(
            crate::units::UnitGroup::Length,
            mm,
        ))
    }

    #[test]
    fn every_accessory_and_protection_field_is_in_the_catalogue() {
        let reg = PropertyRegistry::standard();
        for t in ItemType::ALL {
            for k in fields(*t) {
                assert!(reg.get(crate::parts::CLASS, k).is_some(), "{t:?} {k}");
            }
            for k in mandatory(*t) {
                assert!(fields(*t).contains(k));
            }
        }
    }

    #[test]
    fn a_cable_tie_without_its_maximum_bundle_diameter_is_not_saved() {
        use crate::harness_library_ops as lo;
        let (mut s, root) = library(&[ItemType::CableTie]);
        let tie = item(&mut s, root, ItemType::CableTie, "T-1");
        s.commit("width", vec![Change::set(tie, TIE_WIDTH_KEY, length(4.8))])
            .unwrap();
        // T10.25 AC (T10.26): refused on Save, naming the field.
        let is = lo::issues(&s.doc, s.doc.get(tie).unwrap());
        assert!(!lo::savable(&is, true));
        assert!(is.iter().any(|i| i.text.contains("Max. bundle diameter")));
        s.commit(
            "bundle",
            vec![Change::set(tie, MAX_BUNDLE_KEY, length(50.0))],
        )
        .unwrap();
        let is = lo::issues(&s.doc, s.doc.get(tie).unwrap());
        assert!(!is.iter().any(|i| i.error));
    }

    #[test]
    fn label_variables_resolve_where_it_is_placed() {
        use crate::harness_part as hp;
        let (mut s, root) = library(&[ItemType::Label]);
        let label = item(&mut s, root, ItemType::Label, "LBL-1");
        let (_, c) = hp::new_external_number(label, hp::NumberType::Supplier, "ACME", "S-77");
        s.commit("number", vec![c]).unwrap();
        s.commit(
            "text",
            vec![Change::set(
                label,
                LABEL_TEXT_KEY,
                Value::Text("Cable $NAME$ $VERSION$ ($SUPPLIER$) $INTERNAL$".into()),
            )],
        )
        .unwrap();
        let place = LabelPlace {
            name: "W1".into(),
            version: "B".into(),
            ..LabelPlace::default()
        };
        // T10.26 AC: "Cable $NAME$ $VERSION$" on cable W1 version B.
        assert_eq!(
            resolve_label(&s.doc, s.doc.get(label).unwrap(), &place),
            "Cable W1 B (S-77) "
        );
    }

    #[test]
    fn a_braided_sleeve_orders_its_fill_corrected_length() {
        let (mut s, root) = library(&[ItemType::BraidedSleeve]);
        let sleeve = item(&mut s, root, ItemType::BraidedSleeve, "BS-1");
        s.commit(
            "data",
            vec![
                Change::set(sleeve, DIAMETER_MIN_KEY, length(5.0)),
                Change::set(sleeve, DIAMETER_MAX_KEY, length(25.0)),
                Change::set(sleeve, LENGTH_CORRECTION_KEY, Value::Dec(10.0)),
            ],
        )
        .unwrap();
        let o = s.doc.get(sleeve).unwrap();
        // T10.26 AC: 5–25 mm, 10 %, 200 mm long and 40 % filled (a 13 mm bundle): 208 mm.
        assert!((sleeve_length(o, 200.0, 13.0) - 208.0).abs() < 1e-9);
        // No correction at or below the minimum diameter, the full one at the maximum.
        assert_eq!(sleeve_length(o, 200.0, 4.0), 200.0);
        assert!((sleeve_length(o, 200.0, 30.0) - 220.0).abs() < 1e-9);
    }

    #[test]
    fn editing_the_overlap_length_updates_the_ratio() {
        let (mut s, root) = library(&[ItemType::WrapTape]);
        let tape = item(&mut s, root, ItemType::WrapTape, "WT-1");
        s.commit(
            "width",
            vec![Change::set(
                tape,
                crate::part_data::WIDTH_KEY,
                Value::Dec(20.0),
            )],
        )
        .unwrap();
        // T10.26 AC.
        s.commit(
            "overlap",
            vec![Change::set(tape, OVERLAP_LENGTH_KEY, length(5.0))],
        )
        .unwrap();
        let o = s.doc.get(tape).unwrap();
        assert_eq!(number(o, OVERLAP_RATIO_KEY), Some(25.0));
        // And back: the ratio sets the length, a new width keeps the ratio.
        s.commit(
            "ratio",
            vec![Change::set(tape, OVERLAP_RATIO_KEY, Value::Dec(50.0))],
        )
        .unwrap();
        assert_eq!(
            number(s.doc.get(tape).unwrap(), OVERLAP_LENGTH_KEY),
            Some(10.0)
        );
        s.commit(
            "wider",
            vec![Change::set(
                tape,
                crate::part_data::WIDTH_KEY,
                Value::Dec(30.0),
            )],
        )
        .unwrap();
        assert_eq!(
            number(s.doc.get(tape).unwrap(), OVERLAP_LENGTH_KEY),
            Some(15.0)
        );
        s.undo().unwrap();
        assert_eq!(
            number(s.doc.get(tape).unwrap(), OVERLAP_LENGTH_KEY),
            Some(10.0)
        );
    }
}
