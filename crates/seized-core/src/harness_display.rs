//! Display configuration sets for nailboards and cable drawings (T10.70, T14.24; spec HDOC-011, HDOC-012, HDOC-013,
//! HDOC-018).
//!
//! A set is a name and values for the settings of [`crate::harness_display_schema`], per kind
//! of drawn object. The project keeps its sets and which one is
//! the default; a set is exported and imported as JSON. Editing a set changes no drawing.
//! Applying one makes it the drawing's set, and Update then draws by it.
//!
//! Update tags each derived element with its role (segment, dimension, control point, pin,
//! symbol, …) so the set's values reach the right ones. An element marked Avoid display
//! configuration keeps its colour and line type through every Update and every applied
//! set.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::format::{Choice, LineType};
use crate::harness_display_schema as schema;
pub use crate::harness_display_schema::Def;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The project's sets, as JSON.
pub const SETS_KEY: &str = "project.harness_display_sets";
/// The project's default set.
pub const DEFAULT_KEY: &str = "project.harness_display_default";
/// The set a drawing was last given (HDOC-018).
pub const SET_KEY: &str = "harness_nailboard.display_set";
/// A derived element's role.
pub const ROLE_KEY: &str = "harness_board.role";
/// Avoid display configuration (HDOC-018).
pub const AVOID_KEY: &str = "harness_board.avoid_display";
/// The name of the built-in set a project starts with.
pub const STANDARD: &str = "Standard";

/// A setting's value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Setting {
    /// A colour index of the page palette.
    Color(i64),
    Bool(bool),
    Number(f64),
    Text(String),
}

/// Where a decoration sits beside its object (HDOC-016).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Orientation {
    Above,
    Below,
    Left,
    Right,
}

impl Orientation {
    pub const ALL: [Orientation; 4] = [
        Orientation::Above,
        Orientation::Below,
        Orientation::Left,
        Orientation::Right,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Orientation::Above => "Above",
            Orientation::Below => "Below",
            Orientation::Left => "Left",
            Orientation::Right => "Right",
        }
    }

    /// The unit direction away from the object.
    pub fn direction(self) -> (f64, f64) {
        match self {
            Orientation::Above => (0.0, 1.0),
            Orientation::Below => (0.0, -1.0),
            Orientation::Left => (-1.0, 0.0),
            Orientation::Right => (1.0, 0.0),
        }
    }
}

/// A decoration (HDOC-016): a text and an external value shown beside an object of a kind
/// when its condition holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decoration {
    pub name: String,
    /// A formula giving a Boolean (ADR-0163); none: always shown.
    pub condition: Option<crate::formula::Formula>,
    pub text: String,
    /// A formula giving text, shown after the text.
    pub value: Option<crate::formula::Formula>,
    pub orientation: Orientation,
    /// Higher sits nearer the object; equal priorities by name.
    pub priority: i64,
    /// Distance from the object (mm).
    pub margin: f64,
    pub color: i64,
    /// When the external value shows; none: with the text.
    #[serde(default)]
    pub value_condition: Option<crate::formula::Formula>,
    /// The part whose 2D symbol is shown; empty: none.
    #[serde(default)]
    pub symbol: String,
    /// When the symbol shows; none: with the text.
    #[serde(default)]
    pub symbol_condition: Option<crate::formula::Formula>,
    #[serde(default = "first_font")]
    pub font: i64,
    #[serde(default = "text_size")]
    pub size: f64,
    /// Degrees.
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub alignment: Alignment,
}

fn first_font() -> i64 {
    1
}

fn text_size() -> f64 {
    3.5
}

/// Which side of its place a decoration's text starts at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
}

impl Alignment {
    pub const ALL: [Alignment; 3] = [Alignment::Left, Alignment::Center, Alignment::Right];

    pub fn label(self) -> &'static str {
        match self {
            Alignment::Left => "Left",
            Alignment::Center => "Centered",
            Alignment::Right => "Right",
        }
    }
}

impl Decoration {
    /// A decoration `name` above its object, in the look a new one has.
    pub fn new(name: &str) -> Decoration {
        Decoration {
            name: name.to_string(),
            condition: None,
            text: String::new(),
            value: None,
            orientation: Orientation::Above,
            priority: 0,
            margin: 5.0,
            color: 0,
            value_condition: None,
            symbol: String::new(),
            symbol_condition: None,
            font: first_font(),
            size: text_size(),
            rotation: 0.0,
            alignment: Alignment::Left,
        }
    }
}

/// What a decoration shows of one object: its text with the value, and whether its symbol.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shown {
    pub text: String,
    pub symbol: bool,
}

/// Item numbering of a part type (HDOC-015): its own counter, a prefix and a suffix, and a
/// delimiter that turns a number into the range a part's quantity spans.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Numbering {
    pub prefix: String,
    pub suffix: String,
    /// Empty: one number per part, whatever its quantity.
    pub delimiter: String,
}

/// A display configuration set (HDOC-011).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplaySet {
    pub name: String,
    /// The values differing from the schema's defaults.
    pub values: BTreeMap<String, Setting>,
    /// Decorations by object kind (HDOC-016), a key of [`DECORATED`].
    #[serde(default)]
    pub decorations: BTreeMap<String, Vec<Decoration>>,
    /// Item numbering by part type key (HDOC-015).
    #[serde(default)]
    pub numbering: BTreeMap<String, Numbering>,
    /// The tables' defaults by table kind (HDOC-015).
    #[serde(default)]
    pub tables: BTreeMap<String, crate::harness_board_tables::Settings>,
}

impl DisplaySet {
    pub fn new(name: &str) -> DisplaySet {
        DisplaySet {
            name: name.to_string(),
            values: BTreeMap::new(),
            decorations: BTreeMap::new(),
            numbering: BTreeMap::new(),
            tables: BTreeMap::new(),
        }
    }

    /// The decorations of object kind `kind` that hold for the object `env` shows, ordered
    /// as they stack (HDOC-016): by orientation, then highest priority nearest, then name.
    /// Text, value and symbol each have their own condition.
    pub fn decorate(&self, kind: &str, env: &crate::formula::Env) -> Vec<(&Decoration, Shown)> {
        use crate::formula::{Val, evaluate};
        let holds = |f: &crate::formula::Formula| evaluate(f, env) == Val::Bool(true);
        let mut v: Vec<(&Decoration, Shown)> = self
            .decorations
            .get(kind)
            .into_iter()
            .flatten()
            .filter_map(|d| {
                let text = d.condition.as_ref().is_none_or(holds);
                let own = |c: &Option<crate::formula::Formula>| c.as_ref().map_or(text, holds);
                let value = match d.value.as_ref().filter(|_| own(&d.value_condition)) {
                    Some(f) => match evaluate(f, env) {
                        Val::Text(t) => t,
                        Val::Value(x) => x.display(env.format),
                        _ => String::new(),
                    },
                    None => String::new(),
                };
                let shown = Shown {
                    text: format!("{}{value}", if text { d.text.as_str() } else { "" }),
                    symbol: !d.symbol.is_empty() && own(&d.symbol_condition),
                };
                (shown.symbol || !shown.text.is_empty()).then_some((d, shown))
            })
            .collect();
        v.sort_by(|a, b| {
            (a.0.orientation, std::cmp::Reverse(a.0.priority), &a.0.name).cmp(&(
                b.0.orientation,
                std::cmp::Reverse(b.0.priority),
                &b.0.name,
            ))
        });
        v
    }

    /// Setting `key`: its own value, else the schema's default.
    pub fn get(&self, key: &str) -> Setting {
        self.values
            .get(key)
            .cloned()
            .unwrap_or_else(|| schema::def(key).map_or(Setting::Bool(false), |d| d.default.clone()))
    }

    pub fn flag(&self, key: &str) -> bool {
        matches!(self.get(key), Setting::Bool(true))
    }

    pub fn number(&self, key: &str) -> f64 {
        match self.get(key) {
            Setting::Number(x) => x,
            _ => 0.0,
        }
    }

    pub fn color(&self, key: &str) -> i64 {
        match self.get(key) {
            Setting::Color(c) => c,
            _ => 0,
        }
    }

    pub fn text(&self, key: &str) -> String {
        match self.get(key) {
            Setting::Text(t) => t,
            _ => String::new(),
        }
    }

    /// Setting `key` set to `v`; the default is not stored.
    pub fn set(&mut self, key: &str, v: Setting) -> Result<(), String> {
        let d = schema::def(key).ok_or_else(|| format!("There is no setting {key}"))?;
        if std::mem::discriminant(&d.default) != std::mem::discriminant(&v) {
            return Err(format!("{} takes another kind of value", d.label));
        }
        if let Setting::Text(t) = &v
            && !d.choices.is_empty()
            && !d.choices.contains(&t.as_str())
        {
            return Err(format!("{} does not take {t}", d.label));
        }
        if d.default == v {
            self.values.remove(key);
        } else {
            self.values.insert(key.to_string(), v);
        }
        Ok(())
    }

    /// The settings of a cable drawing or a nailboard shown for this set (HDOC-012): those
    /// under a switch only while it is on.
    pub fn shown(&self, cable_drawing: bool) -> Vec<&'static Def> {
        schema::SCHEMA
            .iter()
            .filter(|d| d.on.applies(cable_drawing))
            .filter(|d| d.shown_when.is_none_or(|k| self.flag(k)))
            .collect()
    }
}

fn root(doc: &Document) -> Option<&Object> {
    doc.of_class(class::PROJECT).find(|o| o.parent.is_none())
}

/// The project's sets; a project without any has the standard set.
pub fn sets(doc: &Document) -> Vec<DisplaySet> {
    let stored: Vec<DisplaySet> = root(doc)
        .and_then(|r| serde_json::from_str(r.text(SETS_KEY)).ok())
        .unwrap_or_default();
    if stored.is_empty() {
        vec![DisplaySet::new(STANDARD)]
    } else {
        stored
    }
}

/// The project's default set's name.
pub fn default_name(doc: &Document) -> String {
    let all = sets(doc);
    let d = root(doc).map_or("", |r| r.text(DEFAULT_KEY));
    if all.iter().any(|s| s.name == d) {
        d.to_string()
    } else {
        all[0].name.clone()
    }
}

/// Set `name` of the project.
pub fn named(doc: &Document, name: &str) -> Option<DisplaySet> {
    sets(doc).into_iter().find(|s| s.name == name)
}

/// The set drawing `board` draws by: its own, else the project's default.
pub fn active(doc: &Document, board: &Object) -> DisplaySet {
    named(doc, board.text(SET_KEY))
        .or_else(|| named(doc, &default_name(doc)))
        .unwrap_or_else(|| DisplaySet::new(STANDARD))
}

fn store(doc: &Document, all: &[DisplaySet]) -> Result<Change, String> {
    let r = root(doc).ok_or("No project")?;
    Ok(Change::set(
        r.id,
        SETS_KEY,
        Value::Text(serde_json::to_string(all).expect("sets serialize")),
    ))
}

/// Add (or replace) set `s` (HDOC-011): add, clone, edit and import all end here.
pub fn put(doc: &Document, s: DisplaySet) -> Result<Vec<Change>, String> {
    if s.name.trim().is_empty() {
        return Err("A set needs a name".into());
    }
    let mut all = sets(doc);
    all.retain(|x| x.name != s.name);
    all.push(s);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(vec![store(doc, &all)?])
}

/// Clone (HDOC-011): set `from` copied as `to`.
pub fn clone_set(doc: &Document, from: &str, to: &str) -> Result<Vec<Change>, String> {
    if named(doc, to).is_some() {
        return Err(format!("There is a set {to} already"));
    }
    let mut s = named(doc, from).ok_or_else(|| format!("There is no set {from}"))?;
    s.name = to.to_string();
    put(doc, s)
}

/// Rename (HDOC-011); the default follows.
pub fn rename(doc: &Document, from: &str, to: &str) -> Result<Vec<Change>, String> {
    if to.trim().is_empty() || named(doc, to).is_some() {
        return Err(format!("There is a set {to} already"));
    }
    let mut all = sets(doc);
    let s = all
        .iter_mut()
        .find(|s| s.name == from)
        .ok_or_else(|| format!("There is no set {from}"))?;
    s.name = to.to_string();
    let mut out = vec![store(doc, &all)?];
    if default_name(doc) == from {
        out.extend(set_default(doc, to)?);
    }
    Ok(out)
}

/// Delete (HDOC-011): never the last set.
pub fn delete(doc: &Document, name: &str) -> Result<Vec<Change>, String> {
    let mut all = sets(doc);
    if all.len() <= 1 {
        return Err("The last set cannot be deleted".into());
    }
    all.retain(|s| s.name != name);
    Ok(vec![store(doc, &all)?])
}

/// Set default (HDOC-011).
pub fn set_default(doc: &Document, name: &str) -> Result<Vec<Change>, String> {
    let r = root(doc).ok_or("No project")?;
    Ok(vec![Change::set(
        r.id,
        DEFAULT_KEY,
        Value::Text(name.to_string()),
    )])
}

/// Export (HDOC-011): set `name` as file text.
pub fn export(doc: &Document, name: &str) -> Result<String, String> {
    let s = named(doc, name).ok_or_else(|| format!("There is no set {name}"))?;
    Ok(serde_json::to_string_pretty(&s).expect("sets serialize"))
}

/// Import (HDOC-011): a set from file text.
pub fn import(doc: &Document, text: &str) -> Result<Vec<Change>, String> {
    let s: DisplaySet =
        serde_json::from_str(text).map_err(|e| format!("This is no display configuration: {e}"))?;
    put(doc, s)
}

/// Apply (HDOC-018): drawing `board` takes set `name`; Update then draws by it.
pub fn apply(doc: &Document, board: ObjectId, name: &str) -> Result<Change, String> {
    named(doc, name).ok_or_else(|| format!("There is no set {name}"))?;
    Ok(Change::set(board, SET_KEY, Value::Text(name.to_string())))
}

/// The object kinds a set's decorations can be for (HDOC-016): their key and label.
pub const DECORATED: [(&str, &str); 11] = [
    ("connector", "Connectable objects"),
    ("bundle", "Bundles"),
    ("cable", "Cables"),
    ("wire", "Wires"),
    ("protection", "Surface protections"),
    ("cable_tie", "Cable ties"),
    ("clip", "Clips"),
    ("label", "Labels"),
    ("special", "Special components"),
    ("part", "Parts"),
    ("loop", "Loops"),
];

/// The format a role's elements take from set `s`, as properties: the line settings of its
/// kind on lines, its text settings on texts, and a dimension's texts.
pub fn style(s: &DisplaySet, role: &str, class_of: &str) -> Vec<(&'static str, Value)> {
    // A role is its kind, or a part of one.
    let kind = match role {
        "pin_label" => "pin",
        "auto_dimension" => "dimension",
        "fan" => "fan_point",
        "symbol" => "connectable_symbol",
        "spider" => "special",
        r => ["_tag", VIEW]
            .iter()
            .find_map(|end| r.strip_suffix(end))
            .unwrap_or(r),
    };
    let key = |setting: &str| format!("{kind}.{setting}");
    let has = |setting: &str| schema::def(&key(setting)).is_some();
    let mut out = Vec::new();
    let mut size_and_font = || {
        if has("text_size") {
            out.push((
                crate::text::SIZE_KEY,
                Value::Coord(s.number(&key("text_size"))),
            ));
        }
        if has("font") {
            out.push((
                crate::text::FONT_KEY,
                Value::Int(s.number(&key("font")).round() as i64),
            ));
        }
    };
    if class_of == class::TEXT || class_of == class::DIMENSION {
        size_and_font();
    }
    if class_of == class::TEXT {
        let color = if has("text_color") {
            "text_color"
        } else {
            "color"
        };
        if has(color) {
            out.push((crate::format::COLOR_KEY, Value::Int(s.color(&key(color)))));
        }
        if has("text_angle") && s.number(&key("text_angle")) != 0.0 {
            out.push((
                crate::text::ANGLE_KEY,
                Value::Dec(s.number(&key("text_angle"))),
            ));
        }
        return out;
    }
    if role == "spider" {
        out.push((
            crate::format::COLOR_KEY,
            Value::Int(s.color("special.diagram_color")),
        ));
        return out;
    }
    if has("color") {
        out.push((crate::format::COLOR_KEY, Value::Int(s.color(&key("color")))));
    }
    if has("line_type") {
        let t = s.text(&key("line_type"));
        let code = LineType::ALL
            .iter()
            .find(|x| x.name() == t)
            .map_or(0, |x| x.code());
        if code != 0 {
            out.push((crate::format::LINE_TYPE_KEY, Value::Int(code)));
        }
    }
    if has("thickness") && s.number(&key("thickness")) > 0.0 {
        out.push((
            crate::graphics::LINE_THICKNESS_KEY,
            Value::Coord(s.number(&key("thickness"))),
        ));
    }
    if class_of == class::DIMENSION {
        out.extend([
            (
                crate::dimension::PREFIX_KEY,
                Value::Text(s.text("dimension.prefix")),
            ),
            (
                crate::dimension::SUFFIX_KEY,
                Value::Text(s.text("dimension.suffix")),
            ),
            (
                crate::dimension::DISPLAY_UNITS_KEY,
                Value::Bool(s.flag("dimension.show_units")),
            ),
            (
                crate::dimension::TEXT_DISTANCE_KEY,
                Value::Coord(s.number("dimension.text_distance")),
            ),
        ]);
    }
    out
}

/// How the role of a symbol's additional views ends (HDOC-014), after its kind.
pub const VIEW: &str = "_view";

/// Which of its source's elements of a role an element is: elements are told apart by
/// their source, their role and their place among those, in drawing order. Update makes
/// them in the same order each time, so the place holds while the harness does not change.
pub type Slot = (ObjectId, String, usize);

/// The slot of each element of `elements` that has a source, in their order.
pub fn slots<'a>(elements: impl Iterator<Item = &'a Object>) -> Vec<(ObjectId, Slot)> {
    let mut seen: BTreeMap<(ObjectId, String), usize> = BTreeMap::new();
    elements
        .filter_map(|e| {
            let src = crate::harness_board::source_of(e)?;
            let role = e.text(ROLE_KEY).to_string();
            let n = seen.entry((src, role.clone())).or_insert(0);
            let slot = (src, role, *n);
            *n += 1;
            Some((e.id, slot))
        })
        .collect()
}

/// The properties of an element's look that avoiding the configuration keeps.
const STYLED: [&str; 12] = [
    crate::format::COLOR_KEY,
    crate::format::LINE_TYPE_KEY,
    crate::graphics::LINE_THICKNESS_KEY,
    crate::text::SIZE_KEY,
    crate::text::FONT_KEY,
    crate::text::ANGLE_KEY,
    crate::format::FILL_KEY,
    crate::format::FILL_OWN_COLOR_KEY,
    crate::format::FILL_COLOR_KEY,
    crate::format::FILL_PATTERN_KEY,
    crate::format::FILL_SCALE_KEY,
    crate::format::FILL_ANGLE_KEY,
];

/// The commit's derived stage (HDOC-018, HDOC-050): an element of the harness whose look was
/// just changed by hand avoids the display configuration from now on, so Update keeps it.
pub(crate) fn avoid_edited(doc: &Document, applied: &[Change]) -> Vec<Change> {
    let new: std::collections::BTreeSet<ObjectId> = applied
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) => Some(o.id),
            _ => None,
        })
        .collect();
    let edited: std::collections::BTreeSet<ObjectId> = applied
        .iter()
        .filter_map(|c| match c {
            Change::SetProp { id, key, .. } if STYLED.contains(&&**key) => Some(*id),
            _ => None,
        })
        .filter(|id| !new.contains(id))
        .collect();
    edited
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter(|e| crate::harness_board::source_of(e).is_some())
        .filter(|e| e.get(AVOID_KEY).and_then(Value::as_bool) != Some(true))
        .map(|e| Change::set(e.id, AVOID_KEY, Value::Bool(true)))
        .collect()
}

/// What avoided elements keep through Update (HDOC-018): per slot, their look
/// and the avoid flag itself.
pub fn avoided(doc: &Document, page: ObjectId) -> BTreeMap<Slot, Vec<(&'static str, Value)>> {
    let elements = crate::graphics::elements(doc, page);
    let mut out = BTreeMap::new();
    for (id, slot) in slots(elements.iter().copied()) {
        let Some(e) = doc.get(id) else { continue };
        if e.get(AVOID_KEY).and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let mut keep = vec![(AVOID_KEY, Value::Bool(true))];
        for k in STYLED {
            if let Some(v) = e.get(k) {
                keep.push((k, v.clone()));
            }
        }
        out.insert(slot, keep);
    }
    out
}

/// Element `c` tagged as `role` of object `of`, in set `s`'s look with `own` values over it;
/// a change that inserts nothing stays as it is.
pub(crate) fn tagged(
    c: Change,
    of: ObjectId,
    role: &str,
    s: &DisplaySet,
    own: impl IntoIterator<Item = (&'static str, Value)>,
) -> Change {
    let Change::Insert(mut o) = c else { return c };
    for (k, v) in style(s, role, &o.class) {
        o.props.insert_raw(k, 0, v);
    }
    o.props.insert_raw(
        crate::harness_nailboard::OF_KEY,
        0,
        Value::Text(of.to_string()),
    );
    o.props.insert_raw(ROLE_KEY, 0, Value::Text(role.into()));
    for (k, v) in own {
        o.props.insert_raw(k, 0, v);
    }
    Change::Insert(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_board_tables::tests::{board, update};
    use crate::harness_nailboard as nb;

    #[test]
    fn a_cloned_set_with_a_changed_colour_survives_export_delete_and_import() {
        // T10.70 AC: clone, change a colour, export, delete, re-import: the change stays.
        let (mut doc, ..) = board();
        let cs = clone_set(&doc, STANDARD, "Shop").unwrap();
        apply_raw(&mut doc, cs);
        let mut s = named(&doc, "Shop").unwrap();
        s.set("pin.color", Setting::Color(3)).unwrap();
        assert!(
            s.set("pin.color", Setting::Bool(true)).is_err(),
            "a colour, not a switch"
        );
        let cs = put(&doc, s).unwrap();
        apply_raw(&mut doc, cs);
        let file = export(&doc, "Shop").unwrap();
        let cs = delete(&doc, "Shop").unwrap();
        apply_raw(&mut doc, cs);
        assert!(named(&doc, "Shop").is_none());
        let cs = import(&doc, &file).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(named(&doc, "Shop").unwrap().color("pin.color"), 3);
        assert_eq!(
            named(&doc, STANDARD).unwrap().color("pin.color"),
            0,
            "the original"
        );
        // Rename keeps the default with it; the last set stays.
        let cs = set_default(&doc, "Shop").unwrap();
        apply_raw(&mut doc, cs);
        let cs = rename(&doc, "Shop", "Workshop").unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(default_name(&doc), "Workshop");
        let cs = delete(&doc, STANDARD).unwrap();
        apply_raw(&mut doc, cs);
        assert!(delete(&doc, "Workshop").is_err());
    }

    #[test]
    fn balloon_aggregation_shows_the_quantifier_settings() {
        // T10.70 AC: aggregation on shows the quantifier settings; off hides them.
        let mut s = DisplaySet::new("A");
        let keys = |s: &DisplaySet| -> Vec<&str> {
            s.shown(false).iter().map(|d| d.key.as_str()).collect()
        };
        assert!(!keys(&s).contains(&"balloon.quantifier_position"));
        s.set("balloon.aggregate", Setting::Bool(true)).unwrap();
        assert!(keys(&s).contains(&"balloon.quantifier_position"));
        assert!(keys(&s).contains(&"balloon.quantifier_color"));
    }

    fn with_symbol(doc: &mut Document) {
        // Part C gets a 2D window with a bar, so its connectors get symbols.
        let c = crate::part_reference::stored(doc, "C", "").unwrap().id;
        let (w, ch) = crate::harness_window2d::add_window(doc, c);
        apply_raw(doc, vec![ch]);
        let (_, ch) = crate::graphics::new_element(
            w,
            seized_geom::Shape::rect(seized_geom::pt(0.0, -1.0), seized_geom::pt(10.0, 1.0)),
        );
        apply_raw(doc, vec![ch]);
    }

    fn count(doc: &Document, page: ObjectId, role: &str) -> usize {
        crate::graphics::elements(doc, page)
            .iter()
            .filter(|e| e.text(ROLE_KEY) == role)
            .count()
    }

    #[test]
    fn with_place_off_a_derived_board_has_no_connectable_symbols() {
        // T10.70 AC: with "place" off the derived nailboard has none of those symbols.
        let (mut doc, n, page, _) = board();
        with_symbol(&mut doc);
        update(&mut doc, n);
        assert!(count(&doc, page, "symbol") > 0);
        let mut s = DisplaySet::new("Bare");
        s.set("connectable_symbol.place", Setting::Bool(false))
            .unwrap();
        let cs = put(&doc, s).unwrap();
        apply_raw(&mut doc, cs);
        let c = apply(&doc, n, "Bare").unwrap();
        apply_raw(&mut doc, vec![c]);
        update(&mut doc, n);
        assert_eq!(count(&doc, page, "symbol"), 0);
    }

    #[test]
    fn an_object_avoiding_the_configuration_keeps_its_colour() {
        // T10.70 AC: an object avoiding the configuration keeps its colour when a set is
        // applied.
        let (mut doc, n, page, _) = board();
        let pins: Vec<ObjectId> = crate::graphics::elements(&doc, page)
            .iter()
            .filter(|e| e.text(ROLE_KEY) == "pin")
            .map(|e| e.id)
            .collect();
        assert!(pins.len() >= 2);
        let kept = pins[0];
        apply_raw(
            &mut doc,
            vec![
                Change::set(kept, AVOID_KEY, Value::Bool(true)),
                Change::set(kept, crate::format::COLOR_KEY, Value::Int(5)),
            ],
        );
        let mut s = DisplaySet::new("Blue");
        s.set("pin.color", Setting::Color(4)).unwrap();
        let cs = put(&doc, s).unwrap();
        apply_raw(&mut doc, cs);
        let c = apply(&doc, n, "Blue").unwrap();
        apply_raw(&mut doc, vec![c]);
        update(&mut doc, n);
        let colors: Vec<(bool, i64)> = crate::graphics::elements(&doc, page)
            .iter()
            .filter(|e| e.text(ROLE_KEY) == "pin")
            .map(|e| {
                (
                    e.get(AVOID_KEY).and_then(Value::as_bool) == Some(true),
                    e.get(crate::format::COLOR_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(-1),
                )
            })
            .collect();
        assert!(colors.contains(&(true, 5)), "{colors:?}");
        assert!(
            colors.iter().filter(|(a, _)| !a).all(|(_, c)| *c == 4),
            "{colors:?}"
        );
    }

    #[test]
    fn a_warning_decoration_shows_only_on_connectors_with_that_value() {
        // T10.71 AC: the "Warning equals Flammable!" decoration shows only on connectors
        // with that value.
        use crate::formula::{Formula, Step};
        use crate::harness_part_extras::{Free, FreeType};
        let (mut doc, n, page, [x1, x2, x3]) = board();
        let c = crate::part_reference::stored(&doc, "C", "").unwrap();
        let ch = crate::harness_part_extras::set_free_properties(
            c,
            &[Free {
                name: "Warning".into(),
                kind: FreeType::Text,
                value: "Flammable!".into(),
                unit: String::new(),
                edited: false,
            }],
        )
        .unwrap();
        apply_raw(&mut doc, vec![ch]);
        let mut set = DisplaySet::new("Warnings");
        set.decorations.insert(
            "connector".into(),
            vec![Decoration {
                condition: Some(Formula {
                    steps: vec![
                        Step::Free("Warning".into()),
                        Step::Equals("Flammable!".into()),
                    ],
                }),
                text: "Warning: ".into(),
                value: Some(Formula {
                    steps: vec![Step::Free("Warning".into())],
                }),
                priority: 1,
                margin: 6.0,
                color: 1,
                ..Decoration::new("Warning")
            }],
        );
        let cs = put(&doc, set).unwrap();
        apply_raw(&mut doc, cs);
        let c = apply(&doc, n, "Warnings").unwrap();
        apply_raw(&mut doc, vec![c]);
        update(&mut doc, n);
        let on: Vec<(ObjectId, String)> = crate::graphics::elements(&doc, page)
            .iter()
            .filter(|e| e.text(ROLE_KEY) == "decoration")
            .map(|e| {
                (
                    crate::harness_board::source_of(e).unwrap(),
                    crate::harness_board_tables::tests::content(e),
                )
            })
            .collect();
        let sources: Vec<ObjectId> = on.iter().map(|(s, _)| *s).collect();
        assert!(sources.contains(&x1) && sources.contains(&x2), "{on:?}");
        assert!(!sources.contains(&x3), "D has no warning");
        assert!(on.iter().all(|(_, t)| t == "Warning: Flammable!"));
    }

    #[test]
    fn a_prefix_and_delimiter_number_three_connectors_a_1_3_in_tables_and_balloons() {
        // T10.71 AC: prefix "A-" and delimiter "-" for connectors of quantity 3 number
        // "A-1-3" in tables and balloons.
        use crate::harness_board_tables as bt;
        let (mut doc, n, page, [x1, ..]) = board();
        // A third connector of part C in the harness.
        let ws = doc.get(x1).unwrap().parent.unwrap();
        let (x4, c) = crate::harness_doc::new_placement(
            ws,
            "C",
            "",
            crate::harness_library::ItemType::Connector,
            "X4",
            [600.0, 0.0, 0.0],
        );
        apply_raw(&mut doc, vec![c]);
        let h = nb::sources(doc.get(n).unwrap())[0].harness;
        let cs = crate::harness_groups::assign(&doc, ws, x4, Some(h), false);
        apply_raw(&mut doc, cs);
        let mut set = DisplaySet::new("Numbered");
        set.numbering.insert(
            crate::harness_library::ItemType::Connector.key().into(),
            Numbering {
                prefix: "A-".into(),
                suffix: String::new(),
                delimiter: "-".into(),
            },
        );
        let cs = put(&doc, set).unwrap();
        apply_raw(&mut doc, cs);
        let c = apply(&doc, n, "Numbered").unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = bt::place(
            &doc,
            doc.get(n).unwrap(),
            &bt::Spec::new(bt::Kind::Bom),
            seized_geom::pt(0.0, 200.0),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let g = bt::tables(&doc, page)[0].id;
        let rows = crate::harness_table::of(&doc, g).unwrap().cells;
        let c_row = rows.iter().find(|r| r[1] == "C").unwrap();
        assert_eq!(c_row[0], "A-1-3");
        assert_eq!(c_row[3], "3");
        let cs = crate::harness_board_balloons::place(&doc, doc.get(n).unwrap(), None).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(
            crate::harness_board_balloons::texts(&doc, page, x1).unwrap(),
            ["A-1-3"]
        );
    }
}
