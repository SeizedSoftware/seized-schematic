//! Part property groups kept by the parts database (T5.3; spec PART-013, PART-015, PART-016,
//! PART-028, PART-029): the values computed from others (space requirement, busbar data,
//! technical characteristics from the main template), connection point patterns with their
//! points, and the connection category list.

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

pub const WIDTH_KEY: &str = "part.width";
pub const HEIGHT_KEY: &str = "part.height";
pub const SPACE_KEY: &str = "part.space_requirement";
const CLEARANCES_W: [&str; 2] = [
    "part.mounting_clearance_width_left",
    "part.mounting_clearance_width_right",
];
const CLEARANCES_H: [&str; 2] = [
    "part.mounting_clearance_height_above",
    "part.mounting_clearance_height_below",
];
pub const RAIL_MATERIAL_KEY: &str = "part.rail_material";
pub const CONDUCTIVITY_KEY: &str = "part.conductivity_at_plus_20_c";
pub const COEFFICIENT_KEY: &str = "part.temperature_coefficient";
pub const TECHNICAL_KEY: &str = "part.technical_characteristics";
/// The part's connection point pattern, by name, and its offsets (PART-013).
pub const PATTERN_KEY: &str = "part.connection_point_pattern";
/// A part's documents (PART-013), at most twenty slots.
pub const DOCUMENT_KEY: &str = "part.external_document";
pub const DOCUMENT_SLOTS: u16 = 20;

/// The documents entered at `part`, in slot order (PART-013, PAGE-056).
pub fn documents(part: &Object) -> Vec<String> {
    (1..=DOCUMENT_SLOTS)
        .filter_map(|slot| part.props.get(DOCUMENT_KEY, slot).and_then(Value::as_text))
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .collect()
}

crate::format::choice_enum!(
    /// A busbar rail's material (PART-016).
    RailMaterial {
        Copper = 0 => "Cu-ETP (CW004A)",
        Aluminium = 1 => "Aluminium (EN AW-1350A)",
        Other = 2 => "Other",
    }
);

impl RailMaterial {
    /// Conductivity at 20 °C (MS/m) and temperature coefficient (1/K) of the standard
    /// materials; none for other materials, which are typed.
    pub fn data(self) -> Option<(f64, f64)> {
        match self {
            RailMaterial::Copper => Some((58.0, 0.003_93)),
            RailMaterial::Aluminium => Some((35.4, 0.004_03)),
            RailMaterial::Other => None,
        }
    }
}

fn number(o: &Object, k: &str) -> Option<f64> {
    match o.get(k)? {
        Value::Dec(d) => Some(*d),
        Value::Int(n) => Some(*n as f64),
        Value::Text(t) => t.replace(',', ".").trim().parse().ok(),
        _ => None,
    }
}

/// The space requirement of part `o` (PART-015): width and height with the clearances on
/// both sides; none without width and height.
pub fn space_requirement(o: &Object) -> Option<f64> {
    let (w, h) = (number(o, WIDTH_KEY)?, number(o, HEIGHT_KEY)?);
    let sum = |keys: &[&str]| keys.iter().filter_map(|k| number(o, k)).sum::<f64>();
    Some((w + sum(&CLEARANCES_W)) * (h + sum(&CLEARANCES_H)))
}

/// The technical characteristics the part's main template carries (PART-016), shown
/// read-only at the part.
pub fn template_technical(doc: &Document, o: &Object) -> Option<Value> {
    let t = crate::part_reference::main_template(doc, o)?;
    let text = t.text(crate::function_template::TECHNICAL_KEY).trim();
    (!text.is_empty()).then(|| Value::Text(text.to_string()))
}

/// The changes making part `id`'s computed values right (PART-015, PART-016): space
/// requirement, a standard rail material's data and the main template's technical
/// characteristics. Those of the rail material and the template are read-only: a value typed
/// over them is put back.
pub fn derive(doc: &Document, id: ObjectId) -> Vec<Change> {
    let Some(o) = doc.get(id).filter(|o| o.class == parts::CLASS) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut set = |k: &str, v: Value| {
        if o.get(k) != Some(&v) {
            out.push(Change::set(id, k, v));
        }
    };
    if let Some(s) = space_requirement(o) {
        set(SPACE_KEY, Value::Dec(s));
    }
    if let Some((c, t)) = o
        .get(RAIL_MATERIAL_KEY)
        .and_then(Value::as_int)
        .and_then(|m| RailMaterial::from_code(m).data())
    {
        set(CONDUCTIVITY_KEY, Value::Text(format!("{c}")));
        set(COEFFICIENT_KEY, Value::Text(format!("{t}")));
    }
    if let Some(v) = template_technical(doc, o) {
        set(TECHNICAL_KEY, v);
    }
    out
}

// Connection point patterns (PART-028).

pub const PATTERN_CLASS: &str = "connection_point_pattern";
pub const POINT_CLASS: &str = "connection_point_pattern_point";
pub const PATTERN_NAME_KEY: &str = "cpp.name";
pub const POINT_DESIGNATION_KEY: &str = "cpp_point.connection_point_designation";
pub const POINT_POSITION_KEY: &str = "cpp_point.position";
/// The pattern's defaults for part placements without explicit points.
pub const DEFAULT_KEYS: [&str; 4] = [
    "cpp.connection_category",
    "cpp.connection_dimension",
    "cpp.routing_direction",
    "cpp.additional_length",
];

/// The patterns part variant `part` of `doc` names, by their class and name: its connection
/// point pattern (PART-028) and its drilling patterns (PART-027).
pub fn pattern_names(doc: &Document, part: &Object) -> Vec<(&'static str, String)> {
    use crate::drilling as dr;
    let drilling = dr::REFS.of(doc, part.id);
    std::iter::once((PATTERN_CLASS, part.text(PATTERN_KEY)))
        .chain(
            drilling
                .into_iter()
                .map(|r| (dr::PATTERN_CLASS, r.text(dr::REF_NAME_KEY))),
        )
        .filter(|(_, name)| !name.is_empty())
        .map(|(class, name)| (class, name.to_string()))
        .collect()
}

/// The pattern of class `class` named `name` ([`pattern_names`]).
pub fn pattern_of<'a>(doc: &'a Document, class: &str, name: &str) -> Option<&'a Object> {
    if class == PATTERN_CLASS {
        pattern(doc, name)
    } else {
        crate::drilling::pattern(doc, name)
    }
}

/// The pattern named `name` of the database.
pub fn pattern<'a>(doc: &'a Document, name: &str) -> Option<&'a Object> {
    doc.of_class(PATTERN_CLASS)
        .find(|o| o.text(PATTERN_NAME_KEY) == name)
}

/// A pattern's points, in their order.
pub fn points(doc: &Document, pattern: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(pattern)
        .filter(|o| o.class == POINT_CLASS)
        .collect();
    v.sort_by_key(|o| {
        o.get(POINT_POSITION_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0)
    });
    v
}

/// The designations of part `part`'s pattern (PART-021: template points apply when the
/// pattern has them all); empty without a pattern.
pub fn pattern_designations(doc: &Document, part: &Object) -> Vec<String> {
    pattern(doc, part.text(PATTERN_KEY))
        .map(|p| {
            points(doc, p.id)
                .iter()
                .map(|o| o.text(POINT_DESIGNATION_KEY).to_string())
                .filter(|d| !d.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// A new pattern under database `root`, named `New(n)` (PART-008's naming).
pub fn new_pattern(doc: &Document, root: ObjectId) -> (ObjectId, Change) {
    let name = (1..)
        .map(|n| format!("New({n})"))
        .find(|n| pattern(doc, n).is_none())
        .expect("a free name");
    let mut o = Object::new(PATTERN_CLASS);
    o.parent = Some(root);
    o.props.insert_raw(PATTERN_NAME_KEY, 0, Value::Text(name));
    (o.id, Change::Insert(o))
}

/// A new point at the end of pattern `pattern`, designated `designation`.
pub fn add_point(doc: &Document, pattern: ObjectId, designation: &str) -> (ObjectId, Change) {
    let next = points(doc, pattern)
        .last()
        .and_then(|o| o.get(POINT_POSITION_KEY).and_then(Value::as_int))
        .unwrap_or(0)
        + 1;
    let mut o = Object::new(POINT_CLASS);
    o.parent = Some(pattern);
    o.props
        .insert_raw(POINT_DESIGNATION_KEY, 0, Value::Text(designation.into()));
    o.props.insert_raw(POINT_POSITION_KEY, 0, Value::Int(next));
    (o.id, Change::Insert(o))
}

/// Why pattern `o` cannot be saved: no name, a name another pattern has, or designations
/// given twice (PART-028).
pub fn check_pattern(doc: &Document, o: &Object) -> Vec<String> {
    let mut out = Vec::new();
    let name = o.text(PATTERN_NAME_KEY).trim();
    if name.is_empty() {
        out.push("A connection point pattern needs a name".into());
    } else if doc
        .of_class(PATTERN_CLASS)
        .any(|x| x.id != o.id && x.text(PATTERN_NAME_KEY).trim() == name)
    {
        out.push(format!(
            "The connection point pattern {name} exists already"
        ));
    }
    let mut seen: Vec<&str> = Vec::new();
    for p in points(doc, o.id) {
        let d = p.text(POINT_DESIGNATION_KEY);
        if d.is_empty() {
            out.push("A connection point needs a designation".into());
        } else if seen.contains(&d) {
            out.push(format!("Connection point {d} is in the pattern twice"));
        } else {
            seen.push(d);
        }
    }
    out
}

// The connection category list (PART-029).

/// The built-in connection categories: the recommended ones (ECLASS-aligned), then the
/// legacy ones flagged "do not use".
pub const CATEGORIES: [&str; 14] = [
    "Screw",
    "Spring cage",
    "Push-in",
    "Penetration",
    "Insulation-displacement",
    "Plug-in",
    "Push-wire",
    "Bolt",
    "Flat plug-in",
    "Crimp terminal",
    "Band",
    "Rail",
    "Soldering lug",
    "Wrap post",
];
pub const LEGACY_CATEGORIES: [&str; 14] = [
    "Screw clamp single",
    "Screw clamp double",
    "Cage clamp",
    "Ring lug screw type",
    "U lug screw type",
    "Ferrule / cable lug",
    "Plug",
    "Conductor plate",
    "Fluid plug-in",
    "Nipple",
    "Compression nut",
    "Compression fitting",
    "Internal thread",
    "External thread",
];
/// The user setting holding the company's own categories, one per line.
pub const CATEGORIES_SETTING: &str = "user.parts.connection_categories";

/// One entry of the list: its running number, name, whether built in and whether legacy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryEntry {
    pub number: usize,
    pub name: String,
    pub builtin: bool,
    pub legacy: bool,
}

/// The connection category list (PART-029): the built-in entries, then the company's own.
pub fn categories(own: &str) -> Vec<CategoryEntry> {
    let builtin = CATEGORIES
        .iter()
        .map(|n| (n.to_string(), true, false))
        .chain(
            LEGACY_CATEGORIES
                .iter()
                .map(|n| (n.to_string(), true, true)),
        );
    let custom = own
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|n| (n.to_string(), false, false));
    builtin
        .chain(custom)
        .enumerate()
        .map(|(k, (name, builtin, legacy))| CategoryEntry {
            number: k + 1,
            name,
            builtin,
            legacy,
        })
        .collect()
}

/// The company's own categories with `name` added (PART-029); a built-in or existing name is
/// refused.
pub fn add_category(own: &str, name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A connection category needs a name".into());
    }
    if categories(own)
        .iter()
        .any(|c| c.name.eq_ignore_ascii_case(name))
    {
        return Err(format!("The connection category {name} exists already"));
    }
    let mut lines: Vec<&str> = own.lines().filter(|l| !l.trim().is_empty()).collect();
    lines.push(name);
    Ok(lines.join("\n"))
}

/// The company's own categories without `name`; a built-in entry cannot be deleted.
pub fn remove_category(own: &str, name: &str) -> Result<String, String> {
    if CATEGORIES.contains(&name) || LEGACY_CATEGORIES.contains(&name) {
        return Err(format!("{name} is built in and cannot be deleted"));
    }
    Ok(own
        .lines()
        .filter(|l| l.trim() != name)
        .collect::<Vec<_>>()
        .join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn db() -> (Session, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let (p, c) = parts::new_part(&s.doc, root_id, "P", "").unwrap();
        s.commit("p", vec![c]).unwrap();
        (s, root_id, p)
    }

    #[test]
    fn the_space_requirement_follows_size_and_clearances() {
        // PART-015 acceptance: width 50, height 100, clearances 10/20: 7200.
        let (mut s, _, p) = db();
        let d = |k: &str, v: f64| Change::set(p, k, Value::Dec(v));
        s.commit(
            "size",
            vec![
                d(WIDTH_KEY, 50.0),
                d(HEIGHT_KEY, 100.0),
                d(CLEARANCES_W[0], 5.0),
                d(CLEARANCES_W[1], 5.0),
                d(CLEARANCES_H[0], 20.0),
            ],
        )
        .unwrap();
        assert_eq!(
            s.doc.get(p).unwrap().get(SPACE_KEY),
            Some(&Value::Dec(7200.0))
        );
    }

    #[test]
    fn a_standard_rail_material_fills_its_data_read_only() {
        // PART-016 acceptance: copper fills the conductivity, which then cannot be typed
        // over; another material is typed.
        let (mut s, _, p) = db();
        s.commit(
            "copper",
            vec![Change::set(
                p,
                RAIL_MATERIAL_KEY,
                Value::Int(RailMaterial::Copper.code()),
            )],
        )
        .unwrap();
        assert_eq!(s.doc.get(p).unwrap().text(CONDUCTIVITY_KEY), "58");
        s.commit(
            "typed",
            vec![Change::set(p, CONDUCTIVITY_KEY, Value::Text("50".into()))],
        )
        .unwrap();
        assert_eq!(s.doc.get(p).unwrap().text(CONDUCTIVITY_KEY), "58", "kept");
        s.commit(
            "other",
            vec![
                Change::set(p, RAIL_MATERIAL_KEY, Value::Int(RailMaterial::Other.code())),
                Change::set(p, CONDUCTIVITY_KEY, Value::Text("50".into())),
            ],
        )
        .unwrap();
        assert_eq!(s.doc.get(p).unwrap().text(CONDUCTIVITY_KEY), "50");
    }

    #[test]
    fn technical_characteristics_come_from_the_main_template() {
        // PART-016: the first main template's value, read-only at the part.
        let (mut s, _, p) = db();
        let coil = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.general && d.main && d.key.contains("/coil/coil_2"))
            .unwrap()
            .key
            .clone();
        let (t, c) = crate::function_template::add(&s.doc, p, &coil).unwrap();
        s.commit("t", vec![c]).unwrap();
        s.commit(
            "tech",
            vec![Change::set(
                t,
                crate::function_template::TECHNICAL_KEY,
                Value::Text("400".into()),
            )],
        )
        .unwrap();
        assert_eq!(
            s.doc.get(p).unwrap().get(TECHNICAL_KEY),
            Some(&Value::Text("400".into()))
        );
        s.commit(
            "typed",
            vec![Change::set(p, TECHNICAL_KEY, Value::Text("1".into()))],
        )
        .unwrap();
        assert_eq!(
            s.doc.get(p).unwrap().get(TECHNICAL_KEY),
            Some(&Value::Text("400".into())),
            "kept"
        );
    }

    #[test]
    fn documents_are_twenty_at_most() {
        // PART-013 acceptance: the 21st document is rejected.
        let (mut s, _, p) = db();
        let doc = |slot: u16| Change::SetProp {
            id: p,
            key: DOCUMENT_KEY.into(),
            slot,
            value: Some(Value::Text(format!("d{slot}.pdf"))),
        };
        s.commit("20", (1..=20).map(doc).collect()).unwrap();
        assert!(s.commit("21", vec![doc(21)]).is_err());
    }

    #[test]
    fn patterns_hold_unique_points_and_feed_the_templates() {
        // PART-028: a pattern's points with unique designations; PART-021: template points
        // apply when the part's pattern has them.
        let (mut s, root, p) = db();
        let (pat, c) = new_pattern(&s.doc, root);
        s.commit("pattern", vec![c]).unwrap();
        for d in ["13", "14"] {
            let (_, c) = add_point(&s.doc, pat, d);
            s.commit("point", vec![c]).unwrap();
        }
        let name = s.doc.get(pat).unwrap().text(PATTERN_NAME_KEY).to_string();
        assert_eq!(name, "New(1)");
        s.commit("use", vec![Change::set(p, PATTERN_KEY, Value::Text(name))])
            .unwrap();
        assert_eq!(
            pattern_designations(&s.doc, s.doc.get(p).unwrap()),
            ["13", "14"]
        );
        let (_, c) = add_point(&s.doc, pat, "13");
        assert!(s.commit("twice", vec![c]).is_err(), "13 twice");
        let (other, c) = new_pattern(&s.doc, root);
        s.commit("other", vec![c]).unwrap();
        assert!(
            s.commit(
                "same name",
                vec![Change::set(
                    other,
                    PATTERN_NAME_KEY,
                    Value::Text("New(1)".into())
                )]
            )
            .is_err()
        );
    }

    #[test]
    fn built_in_categories_stay_and_own_ones_come_and_go() {
        // PART-029 acceptance: a built-in entry cannot be deleted; a custom one is added and
        // deleted.
        let all = categories("");
        assert_eq!(all.len(), CATEGORIES.len() + LEGACY_CATEGORIES.len());
        assert!(all.iter().all(|c| c.builtin));
        assert!(all.iter().any(|c| c.name == "Cage clamp" && c.legacy));
        let own = add_category("", "Solder cup").unwrap();
        assert!(add_category(&own, "screw").is_err(), "exists, case aside");
        let list = categories(&own);
        let last = list.last().unwrap();
        assert_eq!(
            (last.name.as_str(), last.builtin, last.number),
            ("Solder cup", false, 29)
        );
        assert!(remove_category(&own, "Screw").is_err());
        assert_eq!(remove_category(&own, "Solder cup").unwrap(), "");
    }
}
