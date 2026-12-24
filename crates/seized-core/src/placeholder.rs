//! Placeholder objects and value sets (T6.9, ADR-0088; spec MAC-017…021, MAC-023).
//!
//! A placeholder object is a page element (an anchor) that binds properties of other objects
//! (and of its page and the project) to expressions over variables, `-Q<Size>` or
//! `<Power> kW`, and holds value sets: named values for the variables. Assigning a set
//! writes the evaluated expressions into the bound properties.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::value::{Lang, Value};

pub const CLASS: &str = "placeholder_object";
pub const NAME_KEY: &str = "placeholder.name";
pub const DESCRIPTION_KEY: &str = "placeholder.description";
/// Assignments, variables and value sets, as TOML (ADR-0088).
pub const DATA_KEY: &str = "placeholder.data";
/// The value set assigned last (MAC-023).
pub const LAST_SET_KEY: &str = "placeholder.last_value_set";
/// The Settings tab (MAC-022): values entered in generation modules reach the placeholder
/// (on unless switched off), and it is removed after generation.
pub const USE_IN_GENERATION_KEY: &str = "placeholder.use_in_generation";
pub const REMOVE_AFTER_GENERATION_KEY: &str = "placeholder.remove_after_generation";
/// The planning object of its macro shows the placeholder's values (on unless switched off).
pub const IN_PRE_PLANNING_KEY: &str = "placeholder.in_pre_planning";

/// The arrangement subject of placeholder objects (ADR-0103): they have no symbol, so their
/// named arrangements are bound to this fixed one.
pub const ARRANGEMENT_LIBRARY: &str = "<placeholder object>";

pub fn arrangement_subject() -> crate::component::SymbolRef {
    crate::component::SymbolRef {
        library: ARRANGEMENT_LIBRARY.into(),
        number: 0,
        variant: crate::symbol::VariantName::A,
    }
}

/// A placeholder object's "Default setting" (ADR-0103): its name beside the anchor, as
/// ADR-0088 drew it.
pub fn default_arrangement() -> crate::arrangement::Arrangement {
    use crate::format::Choice;
    let name = crate::symbol::Placeholder {
        property: NAME_KEY.into(),
        slot: 0,
        at: seized_geom::pt(2.0, -1.0),
        align: crate::text::Alignment::MiddleLeft.code(),
        angle: 0.0,
        rotated: None,
    };
    let mut p = crate::arrangement::PlacedProperty::of(&name);
    p.size = Some(2.5);
    crate::arrangement::Arrangement {
        variant: crate::symbol::VariantName::A,
        properties: vec![p],
    }
}

/// What placeholder object `o` shows of its properties (DEV-053, ADR-0103).
pub fn arrangements(doc: &Document, o: &Object) -> crate::component::Arrangements {
    crate::component::resolve(
        doc,
        o,
        arrangement_subject(),
        default_arrangement(),
        Vec::new(),
    )
}

/// Whether generation modules write their values through placeholder `o` (MAC-022); on
/// unless switched off.
pub fn used_in_generation(o: &Object) -> bool {
    !matches!(o.get(USE_IN_GENERATION_KEY), Some(Value::Bool(false)))
}

/// Whether a planning object holding placeholder `o`'s macro offers its values and carries
/// them to the detailed planning (MAC-022, PRE-015); on unless switched off.
pub fn in_pre_planning(o: &Object) -> bool {
    !matches!(o.get(IN_PRE_PLANNING_KEY), Some(Value::Bool(false)))
}

/// Whether placeholder `o` is removed after generation (MAC-022): only when it is used in
/// generation too.
pub fn removed_after_generation(o: &Object) -> bool {
    used_in_generation(o) && matches!(o.get(REMOVE_AFTER_GENERATION_KEY), Some(Value::Bool(true)))
}
/// The prefix of a value set edited at assignment (MAC-021).
pub const USER_DEFINED: &str = "user-defined";

/// A piece of an expression (MAC-017).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// A variable, optionally wrapped at `width` characters; `mode` 0 breaks at word ends,
    /// 1 at the width exactly.
    Var {
        name: String,
        width: Option<usize>,
        mode: u8,
    },
}

/// Whether `name` is a valid variable name: a letter or `_`, then letters, digits or `_`.
pub fn valid_name(name: &str) -> bool {
    let mut c = name.chars();
    c.next().is_some_and(|f| f.is_alphabetic() || f == '_')
        && c.all(|x| x.is_alphanumeric() || x == '_')
}

/// Parses expression `text` (MAC-017): literal text and `<Name>` or `<Name [w,m]>` tokens;
/// `<<` and `>>` are literal brackets. Unbalanced brackets and invalid names are refused.
pub fn parse(text: &str) -> Result<Vec<Piece>, String> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' if chars.peek() == Some(&'<') => {
                chars.next();
                lit.push('<');
            }
            '>' if chars.peek() == Some(&'>') => {
                chars.next();
                lit.push('>');
            }
            '<' => {
                let mut inner = String::new();
                loop {
                    match chars.next() {
                        Some('>') => break,
                        Some('<') | None => {
                            return Err(format!("'<{inner}' is not closed with '>'"));
                        }
                        Some(x) => inner.push(x),
                    }
                }
                if !lit.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut lit)));
                }
                out.push(variable(&inner)?);
            }
            '>' => return Err("A '>' closes no variable; write '>>' for the character".into()),
            x => lit.push(x),
        }
    }
    if !lit.is_empty() {
        out.push(Piece::Text(lit));
    }
    Ok(out)
}

fn variable(inner: &str) -> Result<Piece, String> {
    let (name, wrap) = match inner.split_once('[') {
        Some((n, rest)) => (
            n.trim(),
            Some(
                rest.strip_suffix(']')
                    .ok_or_else(|| format!("'<{inner}>': the width is not closed with ']'"))?,
            ),
        ),
        None => (inner.trim(), None),
    };
    if !valid_name(name) {
        return Err(format!("'{name}' is no valid variable name"));
    }
    let (width, mode) = match wrap {
        None => (None, 0),
        Some(w) => {
            let mut parts = w.split(',').map(str::trim);
            let width = parts
                .next()
                .and_then(|x| x.parse::<usize>().ok())
                .filter(|x| *x > 0)
                .ok_or_else(|| format!("'<{inner}>': the width is not a positive number"))?;
            let mode = match parts.next() {
                None | Some("") => 0,
                Some(m) => m
                    .parse::<u8>()
                    .ok()
                    .filter(|m| *m <= 1)
                    .ok_or_else(|| format!("'<{inner}>': the break mode is 0 or 1"))?,
            };
            (Some(width), mode)
        }
    };
    Ok(Piece::Var {
        name: name.to_string(),
        width,
        mode,
    })
}

/// `text` wrapped at `width` (MAC-017): mode 0 breaks after the word that reaches it,
/// mode 1 exactly at it.
fn wrap(text: &str, width: usize, mode: u8) -> String {
    if mode == 1 {
        let chars: Vec<char> = text.chars().collect();
        return chars
            .chunks(width)
            .map(|c| c.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
    }
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        if line.chars().count() >= width {
            lines.push(std::mem::take(&mut line));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines.join("\n")
}

/// The expression's value with `values` for its variables (MAC-017); a variable without a
/// value gives nothing.
pub fn evaluate(pieces: &[Piece], values: &HashMap<String, String>) -> String {
    let mut out = String::new();
    for p in pieces {
        match p {
            Piece::Text(t) => out.push_str(t),
            Piece::Var { name, width, mode } => {
                let v = values.get(name).map_or("", String::as_str);
                match width {
                    Some(w) => out.push_str(&wrap(v, *w, *mode)),
                    None => out.push_str(v),
                }
            }
        }
    }
    out
}

/// The variables an expression names.
pub fn names(pieces: &[Piece]) -> Vec<String> {
    pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Var { name, .. } => Some(name.clone()),
            Piece::Text(_) => None,
        })
        .collect()
}

/// One bound property (MAC-019).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub object: ObjectId,
    pub key: String,
    #[serde(default)]
    pub slot: u16,
    /// The expression, variables or a fixed value.
    pub expression: String,
}

/// A variable (MAC-019).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    /// Edited at assignment (MAC-021).
    #[serde(default)]
    pub modifiable: bool,
}

/// A value set: one value per variable, by name (MAC-019).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueSet {
    pub name: String,
    #[serde(default)]
    pub values: std::collections::BTreeMap<String, String>,
}

/// A placeholder object's data (ADR-0088).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Data {
    /// Its associated objects (MAC-018, MAC-020), those with bound properties or not.
    #[serde(default)]
    pub objects: Vec<ObjectId>,
    #[serde(default)]
    pub assignments: Vec<Assignment>,
    #[serde(default)]
    pub variables: Vec<Variable>,
    #[serde(default)]
    pub sets: Vec<ValueSet>,
}

impl Data {
    pub fn of(o: &Object) -> Data {
        toml::from_str(o.text(DATA_KEY)).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// The change storing this as placeholder `id`'s data.
    pub fn store(&self, id: ObjectId) -> Change {
        Change::set(id, DATA_KEY, Value::Text(self.to_text()))
    }

    /// Its texts in a fixed order (EDT-035): the variables' names, then each value set's
    /// name and values.
    pub fn texts(&self) -> Vec<String> {
        let variables = self.variables.iter().map(|v| v.name.clone());
        let sets = self
            .sets
            .iter()
            .flat_map(|s| std::iter::once(&s.name).chain(s.values.values()).cloned());
        variables.chain(sets).collect()
    }

    /// Sets text `index` of [`Self::texts`] in placeholder `o` to `text` (EDT-040). A value
    /// set renamed stays the one assigned last. None for a variable, whose name the
    /// expressions refer to, and for a set name already taken.
    pub fn set_text(mut self, o: &Object, index: usize, text: &str) -> Option<Vec<Change>> {
        let mut at = index.checked_sub(self.variables.len())?;
        let taken = self.set(text).is_some();
        for s in &mut self.sets {
            if at == 0 {
                if taken || text.is_empty() {
                    return None;
                }
                let old = std::mem::replace(&mut s.name, text.to_string());
                let mut out = vec![self.store(o.id)];
                if o.text(LAST_SET_KEY) == old {
                    out.push(Change::set(o.id, LAST_SET_KEY, Value::Text(text.into())));
                }
                return Some(out);
            }
            if let Some(v) = s.values.values_mut().nth(at - 1) {
                *v = text.to_string();
                return Some(vec![self.store(o.id)]);
            }
            at -= s.values.len() + 1;
        }
        None
    }

    pub fn set(&self, name: &str) -> Option<&ValueSet> {
        self.sets.iter().find(|s| s.name == name)
    }

    /// Binds `object`'s property `key`/`slot` to `expression` (MAC-018), after checking it;
    /// variables it names that do not exist yet are added. An empty expression unbinds.
    pub fn bind(
        &mut self,
        object: ObjectId,
        key: &str,
        slot: u16,
        expression: &str,
    ) -> Result<(), String> {
        let pieces = parse(expression)?;
        self.assignments
            .retain(|a| !(a.object == object && a.key == key && a.slot == slot));
        if expression.trim().is_empty() {
            return Ok(());
        }
        if !self.objects.contains(&object) {
            self.objects.push(object);
        }
        for n in names(&pieces) {
            if !self.variables.iter().any(|v| v.name == n) {
                self.variables.push(Variable {
                    name: n,
                    modifiable: false,
                });
            }
        }
        self.assignments.push(Assignment {
            object,
            key: key.to_string(),
            slot,
            expression: expression.to_string(),
        });
        Ok(())
    }

    /// Delete object (MAC-019): `object` with its bound properties goes.
    pub fn remove_object(&mut self, object: ObjectId) {
        self.objects.retain(|o| *o != object);
        self.assignments.retain(|a| a.object != object);
    }

    /// Assign objects to placeholder object (MAC-020): `objects` join the associated ones.
    pub fn add_objects(&mut self, objects: &[ObjectId]) {
        for o in objects {
            if !self.objects.contains(o) {
                self.objects.push(*o);
            }
        }
    }

    /// Delete unused variables (MAC-019): those no assignment names; returns them.
    pub fn delete_unused(&mut self) -> Vec<String> {
        let used: Vec<String> = self
            .assignments
            .iter()
            .filter_map(|a| parse(&a.expression).ok())
            .flat_map(|p| names(&p))
            .collect();
        let gone: Vec<String> = self
            .variables
            .iter()
            .filter(|v| !used.contains(&v.name))
            .map(|v| v.name.clone())
            .collect();
        self.variables.retain(|v| used.contains(&v.name));
        for s in &mut self.sets {
            s.values.retain(|k, _| used.contains(k));
        }
        gone
    }

    /// Read in current values (MAC-019): for each assignment that is one variable alone,
    /// the bound property's current value goes into set `set` (made if missing).
    pub fn read_in(&mut self, doc: &Document, set: &str, lang: &Lang) {
        let fmt = crate::value::DisplayFormat::new(lang.clone(), lang.clone());
        let mut values = Vec::new();
        for a in &self.assignments {
            let Ok(pieces) = parse(&a.expression) else {
                continue;
            };
            let [Piece::Var { name, .. }] = pieces.as_slice() else {
                continue;
            };
            let current = doc
                .get(a.object)
                .and_then(|o| o.props.get(&a.key, a.slot))
                .map(|v| match v {
                    Value::MlText(m) => m.get(lang, lang).unwrap_or("").to_string(),
                    v => v.display(&fmt),
                })
                .unwrap_or_default();
            values.push((name.clone(), current));
        }
        let s = match self.sets.iter_mut().position(|s| s.name == set) {
            Some(k) => &mut self.sets[k],
            None => {
                self.sets.push(ValueSet {
                    name: set.to_string(),
                    values: Default::default(),
                });
                self.sets.last_mut().expect("just pushed")
            }
        };
        s.values.extend(values);
    }

    /// The set `edited` as the user changed it from `original` (MAC-021): stored as
    /// "user-defined <original>", replacing an earlier one.
    pub fn user_defined(
        &mut self,
        original: &str,
        edited: std::collections::BTreeMap<String, String>,
    ) -> String {
        let name = format!("{USER_DEFINED} {original}");
        self.sets.retain(|s| s.name != name);
        self.sets.push(ValueSet {
            name: name.clone(),
            values: edited,
        });
        name
    }

    /// Selecting `original` again discards its user-defined set (MAC-021).
    pub fn discard_user_defined(&mut self, original: &str) {
        let name = format!("{USER_DEFINED} {original}");
        self.sets.retain(|s| s.name != name);
    }

    /// The assignments naming the objects `map` has, renamed to their copies (ADR-0088);
    /// those naming objects `keep` says stay (the page, the project) are kept as they are,
    /// the others go.
    pub fn remapped(
        &self,
        map: &HashMap<ObjectId, ObjectId>,
        keep: impl Fn(ObjectId) -> bool,
    ) -> Data {
        Data {
            objects: self
                .objects
                .iter()
                .filter_map(|o| match map.get(o) {
                    Some(c) => Some(*c),
                    None => keep(*o).then_some(*o),
                })
                .collect(),
            assignments: self
                .assignments
                .iter()
                .filter_map(|a| match map.get(&a.object) {
                    Some(c) => Some(Assignment {
                        object: *c,
                        ..a.clone()
                    }),
                    None => keep(a.object).then(|| a.clone()),
                })
                .collect(),
            ..self.clone()
        }
    }
}

/// The placeholder objects among `copies` of `sources`, one for one, bind the copies of what
/// theirs bound (ADR-0088). `moved` is an object outside of the copies and what takes its
/// place; bindings of `keep` stay, others to objects outside go.
pub fn follow(
    sources: &[Object],
    copies: &mut [Object],
    moved: Option<(ObjectId, ObjectId)>,
    keep: Option<ObjectId>,
) {
    let mut map: HashMap<ObjectId, ObjectId> = sources
        .iter()
        .zip(copies.iter())
        .map(|(from, to)| (from.id, to.id))
        .collect();
    map.extend(moved);
    for o in copies.iter_mut().filter(|o| is(o)) {
        let data = Data::of(o).remapped(&map, |id| Some(id) == keep);
        o.props.insert_raw(DATA_KEY, 0, Value::Text(data.to_text()));
    }
}

/// The (object, property key) pairs bound to a placeholder object with several value sets
/// (RPT-021: what "replace variable values with text" replaces).
pub fn varied(doc: &Document) -> std::collections::HashSet<(ObjectId, String)> {
    doc.of_class(CLASS)
        .map(Data::of)
        .filter(|d| d.sets.len() > 1)
        .flat_map(|d| d.assignments.into_iter().map(|a| (a.object, a.key)))
        .collect()
}

/// Whether `o` is a placeholder object.
pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// A new placeholder object named `name` on `page`, its anchor at `at` (MAC-018).
pub fn new(page: ObjectId, at: seized_geom::Point, name: &str, data: &Data) -> (ObjectId, Change) {
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(seized_geom::Shape::Point { at }),
    );
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(name.to_string()));
    o.props.insert_raw(DATA_KEY, 0, Value::Text(data.to_text()));
    (o.id, Change::Insert(o))
}

/// The changes assigning value set `set` (with `values` overriding, for a user-defined set)
/// of placeholder `p` (MAC-021): each bound property of an existing object gets its
/// expression's value, parsed by its type (a multilingual one in `lang`); keys in
/// `skip` (object, key, slot) are left alone (ADR-0088: parts data win). The set's name is
/// noted as the last assigned. A value that does not parse is refused with its property.
pub fn assign(
    doc: &Document,
    p: &Object,
    set: &str,
    reg: &crate::props::PropertyRegistry,
    lang: &Lang,
    skip: &[(ObjectId, String, u16)],
) -> Result<Vec<Change>, String> {
    let data = Data::of(p);
    let values: HashMap<String, String> = data
        .set(set)
        .ok_or_else(|| format!("There is no value set '{set}'"))?
        .values
        .clone()
        .into_iter()
        .collect();
    let mut out = write(doc, &data, &values, false, reg, lang, skip)?;
    out.push(Change::set(
        p.id,
        LAST_SET_KEY,
        Value::Text(set.to_string()),
    ));
    Ok(out)
}

/// The changes writing `values` (by variable name) into the properties placeholder `p`
/// binds (PLC-051: the values typed into the generation dialog's variable columns). An
/// assignment naming a variable without a value is left alone; no set is noted.
pub fn assign_values(
    doc: &Document,
    p: &Object,
    values: &HashMap<String, String>,
    reg: &crate::props::PropertyRegistry,
    lang: &Lang,
) -> Result<Vec<Change>, String> {
    write(doc, &Data::of(p), values, true, reg, lang, &[])
}

fn write(
    doc: &Document,
    data: &Data,
    values: &HashMap<String, String>,
    only_given: bool,
    reg: &crate::props::PropertyRegistry,
    lang: &Lang,
    skip: &[(ObjectId, String, u16)],
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for a in &data.assignments {
        if skip
            .iter()
            .any(|(o, k, s)| *o == a.object && *k == a.key && *s == a.slot)
        {
            continue;
        }
        let Some(o) = doc.get(a.object) else { continue };
        let Some(def) = reg.get(&o.class, &a.key) else {
            continue;
        };
        let pieces = parse(&a.expression)?;
        if only_given && names(&pieces).iter().any(|n| !values.contains_key(n)) {
            continue;
        }
        let text = evaluate(&pieces, values);
        // ECM-041: slot 0 stands for the designations of all connection points.
        if a.key == crate::symbol::POINT_DESIGNATION && a.slot == 0 {
            out.extend(
                text.split(';')
                    .zip(1u16..)
                    .map(|(t, slot)| Change::SetProp {
                        id: a.object,
                        key: a.key.clone(),
                        slot,
                        value: Some(Value::Text(t.trim().to_string())),
                    }),
            );
            continue;
        }
        let value = crate::props::parse_value(def, &text, o.props.get(&a.key, a.slot), lang)
            .map_err(|e| format!("{}: {e}", def.name))?;
        out.push(Change::SetProp {
            id: a.object,
            key: a.key.clone(),
            slot: a.slot,
            value,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vals(v: &[(&str, &str)]) -> HashMap<String, String> {
        v.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn expressions_evaluate_wrap_and_refuse_bad_brackets() {
        // MAC-017 AC.
        let p = parse("A<P1>:<P2>B").unwrap();
        assert_eq!(
            evaluate(&p, &vals(&[("P1", "11"), ("P2", "22")])),
            "A11:22B"
        );
        let w = parse("<Text [5,1]>").unwrap();
        assert_eq!(
            evaluate(&w, &vals(&[("Text", "abcdefgh")])),
            "abcde\nfgh",
            "exactly at the width"
        );
        let words = parse("<Text [5]>").unwrap();
        assert_eq!(
            evaluate(&words, &vals(&[("Text", "Motor starter unit")])),
            "Motor\nstarter\nunit",
            "at word ends near the width"
        );
        assert!(parse("A<P1").is_err(), "an unbalanced '<'");
        assert!(parse("a>b").is_err());
        assert!(parse("<1x>").is_err(), "an invalid name");
        assert_eq!(
            evaluate(&parse("<<x>>").unwrap(), &HashMap::new()),
            "<x>",
            "doubled brackets"
        );
        assert_eq!(names(&p), ["P1", "P2"]);
    }

    #[test]
    fn a_value_set_fills_the_bound_properties() {
        // T6.9 AC: assigning value set "5.5 kW" fills the properties; MAC-019 Delete unused
        // variables and Read in current values; MAC-021 user-defined sets.
        use crate::command::Session;
        use crate::props::PropertyRegistry;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let page = Object::new(crate::props::class::PAGE);
        let pid = page.id;
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(pid);
        let fid = f.id;
        s.commit_system("objects", vec![Change::Insert(page), Change::Insert(f)])
            .unwrap();
        let mut d = Data::default();
        d.bind(
            fid,
            crate::function::FUNCTION_TEXT_KEY,
            0,
            "Motor <Power> kW",
        )
        .unwrap();
        d.bind(
            fid,
            crate::part_reference::TECHNICAL_FUNCTION_KEY,
            0,
            "<Power>",
        )
        .unwrap();
        assert!(d.bind(fid, "remark", 0, "<bad").is_err());
        d.variables.push(Variable {
            name: "Unused".into(),
            modifiable: false,
        });
        assert_eq!(d.delete_unused(), ["Unused"]);
        d.sets.push(ValueSet {
            name: "5.5 kW".into(),
            values: [("Power".to_string(), "5.5".to_string())].into(),
        });
        let (ph, c) = new(pid, seized_geom::Point::new(0.0, 0.0), "Motor", &d);
        s.commit("placeholder", vec![c]).unwrap();
        let lang = Lang::new("en");
        let c = assign(
            &s.doc,
            s.doc.get(ph).unwrap(),
            "5.5 kW",
            PropertyRegistry::shared(),
            &lang,
            &[],
        )
        .unwrap();
        s.commit("assign", c).unwrap();
        let o = s.doc.get(fid).unwrap();
        assert_eq!(
            o.get(crate::function::FUNCTION_TEXT_KEY)
                .and_then(Value::as_ml)
                .and_then(|m| m.get_exact(&lang)),
            Some("Motor 5.5 kW")
        );
        assert_eq!(s.doc.get(ph).unwrap().text(LAST_SET_KEY), "5.5 kW");
        // RPT-021: with one value set nothing varies.
        assert!(varied(&s.doc).is_empty());
        // PLC-051: typed values write only the assignments whose variables all have one.
        let c = assign_values(
            &s.doc,
            s.doc.get(ph).unwrap(),
            &vals(&[("Power", "7.5")]),
            PropertyRegistry::shared(),
            &lang,
        )
        .unwrap();
        assert_eq!(c.len(), 2, "both bindings use Power only");
        assert!(
            assign_values(
                &s.doc,
                s.doc.get(ph).unwrap(),
                &vals(&[("Other", "1")]),
                PropertyRegistry::shared(),
                &lang
            )
            .unwrap()
            .is_empty()
        );
        // Read in current values copies the live value of a one-variable binding.
        let mut d = Data::of(s.doc.get(ph).unwrap());
        d.read_in(&s.doc, "live", &lang);
        assert_eq!(
            d.set("live")
                .unwrap()
                .values
                .get("Power")
                .map(String::as_str),
            Some("5.5")
        );
        // With a second set, its bound properties vary (RPT-021).
        s.commit("sets", vec![d.store(ph)]).unwrap();
        let v = varied(&s.doc);
        assert!(v.contains(&(fid, crate::function::FUNCTION_TEXT_KEY.to_string())));
        assert_eq!(v.len(), 2);
        let u = d.user_defined("5.5 kW", [("Power".to_string(), "7".to_string())].into());
        assert_eq!(u, "user-defined 5.5 kW");
        assert!(d.set(&u).is_some());
        d.discard_user_defined("5.5 kW");
        assert!(d.set(&u).is_none());
        // Copies: the copied object's id, the page kept.
        d.bind(pid, "page_description", 0, "<Power>").unwrap();
        let copy = ObjectId::new();
        let m = d.remapped(&HashMap::from([(fid, copy)]), |id| id == pid);
        assert!(
            m.assignments
                .iter()
                .all(|a| a.object == copy || a.object == pid)
        );
        assert_eq!(m.assignments.len(), 3);
    }

    #[test]
    fn removal_after_generation_needs_use_in_generation() {
        let mut o = Object::new(CLASS);
        assert!(used_in_generation(&o) && !removed_after_generation(&o));
        o.props
            .insert_raw(REMOVE_AFTER_GENERATION_KEY, 0, Value::Bool(true));
        assert!(removed_after_generation(&o));
        o.props
            .insert_raw(USE_IN_GENERATION_KEY, 0, Value::Bool(false));
        assert!(!used_in_generation(&o) && !removed_after_generation(&o));
        // The pre-planning flag stands on its own.
        assert!(in_pre_planning(&o));
        o.props
            .insert_raw(IN_PRE_PLANNING_KEY, 0, Value::Bool(false));
        assert!(!in_pre_planning(&o));
    }
}
