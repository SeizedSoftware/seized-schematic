//! Plugs and pins (T4.19, ADR-0056; spec TRM-037…045, TRM-012): a plug is the pins and plug
//! definitions of one DT, derived like a terminal strip. A pin is male, female or both (one
//! function: female at point 1, male at point 2); a male and a female pin of one DT and
//! designation are a pair, unless a direct connection pairs them otherwise.

use std::cmp::Ordering;

use crate::connection::End;
use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::function_definitions::ReportRole;
use crate::object::{Document, Object, ObjectId};
use crate::terminal;
use crate::value::Value;

/// "Assignment to male / female pin end" (TRM-042): automatic (0), male (1), female (2).
pub const END_KEY: &str = "plug_pin_end_assignment";
/// A pin's saddle jumper (TRM-012): none (0), start (1), end (2), center (3).
pub const JUMPER_KEY: &str = "pin_saddle_jumper";
/// The counterpart's cross-reference, derived (TRM-038).
pub const COUNTERPIECE_KEY: &str = "cross_reference_to_plug_counterpiece";
/// The output suppression flags of plug definitions (TRM-041).
pub const NO_DIAGRAM_KEY: &str = "no_output_to_terminal_plug_diagram";
pub const NO_CONNECTION_DIAGRAM_KEY: &str =
    "no_output_to_terminal_connection_pin_connection_diagram";
pub const NO_OVERVIEW_KEY: &str = "no_output_to_terminal_strip_plug_overview";

/// Which end of a plug a pin or plug definition is (TRM-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PinEnd {
    /// Male and female in one function.
    Combined,
    Male,
    Female,
}

impl PinEnd {
    pub const ALL: [PinEnd; 3] = [PinEnd::Combined, PinEnd::Male, PinEnd::Female];

    /// Its value of the end assignment [`END_KEY`]; combined pins have none (0).
    pub fn assignment(self) -> i64 {
        match self {
            PinEnd::Combined => 0,
            PinEnd::Male => 1,
            PinEnd::Female => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PinEnd::Combined => "Male and female pin",
            PinEnd::Male => "Male pin",
            PinEnd::Female => "Female pin",
        }
    }

    /// The other end of a pair; none for combined pins.
    pub fn opposite(self) -> Option<PinEnd> {
        match self {
            PinEnd::Combined => None,
            PinEnd::Male => Some(PinEnd::Female),
            PinEnd::Female => Some(PinEnd::Male),
        }
    }

    /// From a definition's name: "male and female" before "female" before "male".
    fn of_name(name: &str) -> PinEnd {
        let n = name.to_lowercase();
        if n.contains("male and female") {
            PinEnd::Combined
        } else if n.contains("female") {
            PinEnd::Female
        } else if n.contains("male") {
            PinEnd::Male
        } else {
            PinEnd::Combined
        }
    }
}

/// The saddle jumper option of a pin (TRM-012).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinJumper {
    None,
    Start,
    End,
    Center,
}

impl PinJumper {
    pub const ALL: [PinJumper; 4] = [
        PinJumper::None,
        PinJumper::Start,
        PinJumper::End,
        PinJumper::Center,
    ];

    pub fn code(self) -> i64 {
        match self {
            PinJumper::None => 0,
            PinJumper::Start => 1,
            PinJumper::End => 2,
            PinJumper::Center => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PinJumper::None => "None",
            PinJumper::Start => "Manual jumper start",
            PinJumper::End => "Manual jumper end",
            PinJumper::Center => "Manual jumper center",
        }
    }

    pub fn of(o: &Object) -> PinJumper {
        match o.get(JUMPER_KEY).and_then(Value::as_int) {
            Some(1) => PinJumper::Start,
            Some(2) => PinJumper::End,
            Some(3) => PinJumper::Center,
            _ => PinJumper::None,
        }
    }
}

fn role(o: &Object) -> Option<ReportRole> {
    Function(o).definition().map(|d| d.report)
}

pub fn is_pin(o: &Object) -> bool {
    o.class == function::CLASS && role(o) == Some(ReportRole::Pin)
}

pub fn is_plug_definition(o: &Object) -> bool {
    o.class == function::CLASS && role(o) == Some(ReportRole::Plug)
}

/// The end of a plug definition, or of a pin by its definition (TRM-037).
pub fn gender(o: &Object) -> PinEnd {
    Function(o)
        .definition()
        .map_or(PinEnd::Combined, |d| PinEnd::of_name(d.name()))
}

/// The function definition key named `name` (not deprecated).
fn definition_named(name: &str) -> Option<String> {
    crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| !d.deprecated && d.name() == name)
        .map(|d| d.key.clone())
}

/// The plug definition of end `e` (TRM-040).
pub fn plug_definition_of(e: PinEnd) -> Option<String> {
    definition_named(match e {
        PinEnd::Combined => "Plug definition for male and female pins",
        PinEnd::Male => "Plug definition for male pins",
        PinEnd::Female => "Plug definition for female pins",
    })
}

/// The pin definition of end `e` (TRM-040).
pub fn pin_definition_of(e: PinEnd) -> Option<String> {
    definition_named(match e {
        PinEnd::Combined => "Male and female pin",
        PinEnd::Male => "Male pin, 2 connection points",
        PinEnd::Female => "Female pin, 2 connection points",
    })
}

/// The end a pin sits on (TRM-042): its assignment, else its gender.
pub fn end(o: &Object) -> PinEnd {
    match o.get(END_KEY).and_then(Value::as_int) {
        Some(c) if c == PinEnd::Male.assignment() => PinEnd::Male,
        Some(c) if c == PinEnd::Female.assignment() => PinEnd::Female,
        _ => gender(o),
    }
}

/// A plug: the pins and plug definitions of one DT (TRM-037).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plug {
    pub key: String,
    /// At most one of each end (TRM-043).
    pub definitions: Vec<ObjectId>,
    /// In plug order (TRM-045): sort code, then designation.
    pub pins: Vec<ObjectId>,
}

impl Plug {
    /// The plug as a strip, for the strip editor's ordering and numbering commands.
    pub fn as_strip(&self) -> terminal::Strip {
        terminal::Strip {
            key: self.key.clone(),
            definition: self.definitions.first().copied(),
            terminals: self.pins.clone(),
        }
    }
}

/// The order of pins (TRM-045): sort code (unset last), then designation by value.
pub fn compare(a: &Object, b: &Object) -> Ordering {
    let key = |v: i64| if v == 0 { i64::MAX } else { v };
    key(terminal::sort_code(a))
        .cmp(&key(terminal::sort_code(b)))
        .then_with(|| {
            crate::page::NaturalKey::new(terminal::designation(a))
                .cmp(&crate::page::NaturalKey::new(terminal::designation(b)))
        })
        .then(a.id.cmp(&b.id))
}

/// Every plug of the project by DT, placed and unplaced pins and definitions.
pub fn plugs(doc: &Document, c: &Completion) -> Vec<Plug> {
    let mut by_key: std::collections::BTreeMap<String, Plug> = Default::default();
    for o in doc.of_class(function::CLASS) {
        let pin = is_pin(o);
        if (!pin && !is_plug_definition(o)) || !Function(o).is_logical() {
            continue;
        }
        let key = Function(o).device_key(c);
        let p = by_key.entry(key.clone()).or_insert_with(|| Plug {
            key,
            definitions: Vec::new(),
            pins: Vec::new(),
        });
        if pin {
            p.pins.push(o.id);
        } else {
            p.definitions.push(o.id);
        }
    }
    let mut v: Vec<Plug> = by_key.into_values().collect();
    for p in &mut v {
        p.pins.sort_by(|a, b| match (doc.get(*a), doc.get(*b)) {
            (Some(x), Some(y)) => compare(x, y),
            _ => a.cmp(b),
        });
        p.definitions.sort_by_key(|d| doc.get(*d).map(gender));
    }
    v
}

/// The plug `f` (a pin or plug definition) belongs to.
pub fn plug_of(doc: &Document, f: ObjectId, c: &Completion) -> Option<Plug> {
    let key = Function(doc.get(f)?).device_key(c);
    plugs(doc, c).into_iter().find(|p| p.key == key)
}

/// The plug definition of end `e` of plug `p`.
pub fn definition(doc: &Document, p: &Plug, e: PinEnd) -> Option<ObjectId> {
    p.definitions
        .iter()
        .copied()
        .find(|d| doc.get(*d).is_some_and(|o| gender(o) == e))
}

/// Whether a plug definition of end `e` may be generated for `p` (TRM-043): one of each.
pub fn can_generate(doc: &Document, p: &Plug, e: PinEnd) -> bool {
    definition(doc, p, e).is_none()
}

/// The pin directly connected to `pin` (TRM-037): a direct connection between two pins
/// pairs them over their designations.
fn directly_connected(doc: &Document, pin: ObjectId) -> Option<ObjectId> {
    crate::connection::connections(doc).find_map(|c| {
        if !c
            .0
            .text(crate::connection::DEFINITION_KEY)
            .ends_with(crate::jumper::DIRECT)
        {
            return None;
        }
        let (a, b) = (c.source()?, c.target()?);
        let other = if a.function == pin {
            b.function
        } else if b.function == pin {
            a.function
        } else {
            return None;
        };
        doc.get(other).filter(|o| is_pin(o)).map(|o| o.id)
    })
}

/// The counterpart of `pin` (TRM-037): the pin it is directly connected to, else the pin of
/// the other end with the same DT and designation; none for combined pins.
pub fn counterpart(doc: &Document, pin: ObjectId, c: &Completion) -> Option<ObjectId> {
    if let Some(d) = directly_connected(doc, pin) {
        return Some(d);
    }
    let o = doc.get(pin)?;
    let other = end(o).opposite()?;
    let designation = terminal::designation(o);
    if designation.is_empty() {
        return None;
    }
    let key = Function(o).device_key(c);
    doc.of_class(function::CLASS)
        .filter(|x| x.id != pin && is_pin(x) && Function(x).is_logical())
        .find(|x| {
            end(x) == other
                && terminal::designation(x) == designation
                && Function(x).device_key(c) == key
        })
        .map(|x| x.id)
}

/// The plug definition of the other end with the same DT (TRM-038); none for a combined one.
pub fn definition_counterpart(doc: &Document, def: ObjectId, c: &Completion) -> Option<ObjectId> {
    let o = doc.get(def)?;
    let other = gender(o).opposite()?;
    let p = plug_of(doc, def, c)?;
    definition(doc, &p, other)
}

/// The counterpart `f` refers to (TRM-038): a pin's or a plug definition's.
pub fn counterpiece(doc: &Document, f: &Object, c: &Completion) -> Option<ObjectId> {
    if is_pin(f) {
        counterpart(doc, f.id, c)
    } else if is_plug_definition(f) {
        definition_counterpart(doc, f.id, c)
    } else {
        None
    }
}

/// The conditions the check run reports about plugs (TRM-038, FUN-053): a pin without
/// designation, a designation used twice on one end of a plug, and more than one plug
/// definition of an end. Each is about the later object, as with terminals.
pub fn issues(doc: &Document, c: &Completion) -> Vec<crate::check::Issue> {
    use crate::check::{Issue, numbers as n};
    let mut out = Vec::new();
    for p in plugs(doc, c) {
        let mut seen: Vec<(PinEnd, &str, ObjectId)> = Vec::new();
        for o in p.pins.iter().filter_map(|id| doc.get(*id)) {
            let d = terminal::designation(o);
            if d.is_empty() {
                out.push(Issue::new(
                    o.id,
                    n::PIN_WITHOUT_DESIGNATION,
                    [p.key.clone()],
                ));
                continue;
            }
            let e = end(o);
            if let Some((_, _, first)) = seen.iter().find(|(x, y, _)| (*x, *y) == (e, d)) {
                out.push(
                    Issue::new(o.id, n::PIN_DUPLICATE, [format!("{}:{d}", p.key)]).with([*first]),
                );
            } else {
                seen.push((e, d, o.id));
            }
        }
        for e in PinEnd::ALL {
            let of_end: Vec<ObjectId> = p
                .definitions
                .iter()
                .copied()
                .filter(|d| doc.get(*d).is_some_and(|o| gender(o) == e))
                .collect();
            if of_end.len() > 1 {
                out.push(
                    Issue::new(
                        of_end[1],
                        n::PLUG_DEFINITIONS,
                        [p.key.clone(), of_end.len().to_string()],
                    )
                    .with(of_end),
                );
            }
        }
    }
    out
}

/// The point a pin's jumpers use: a male pin's at its male end (2), else the female (1).
fn jumper_point(o: &Object) -> usize {
    if end(o) == PinEnd::Male && Function(o).point_count() >= 2 {
        2
    } else {
        1
    }
}

/// The saddle jumpers of pins (TRM-012): in each plug's order, a run from a pin marked
/// start over pins marked center to one marked end, each joined to the next. An open run
/// makes none.
pub fn jumpers(doc: &Document, c: &Completion) -> Vec<(End, End)> {
    let mut out = Vec::new();
    for p in plugs(doc, c) {
        let mut run: Vec<&Object> = Vec::new();
        for o in p.pins.iter().filter_map(|id| doc.get(*id)) {
            match PinJumper::of(o) {
                PinJumper::Start => run = vec![o],
                PinJumper::Center if !run.is_empty() => run.push(o),
                PinJumper::End if !run.is_empty() => {
                    run.push(o);
                    for w in run.windows(2) {
                        out.push((
                            End {
                                function: w[0].id,
                                point: jumper_point(w[0]),
                            },
                            End {
                                function: w[1].id,
                                point: jumper_point(w[1]),
                            },
                        ));
                    }
                    run.clear();
                }
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;

    fn def(name: &str) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.name() == name)
            .unwrap_or_else(|| panic!("{name}"))
            .key
            .clone()
    }

    fn function(s: &mut Session, definition: &str, dt: &str, designation: &str) -> ObjectId {
        let mut o = Object::new(function::CLASS);
        o.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(def(definition)));
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        if !designation.is_empty() {
            o.props.insert_raw(
                terminal::DESIGNATION_KEY,
                0,
                Value::Text(designation.into()),
            );
        }
        let id = o.id;
        s.commit("f", vec![Change::Insert(o)]).unwrap();
        id
    }

    fn session() -> Session {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        s
    }

    #[test]
    fn male_and_female_pins_of_one_dt_and_designation_pair() {
        // TRM-037 acceptance: male XS1:1 and female XS1:1 are one pair without a connection.
        let mut s = session();
        let male = function(&mut s, "Male pin, 2 connection points", "XS1", "1");
        let female = function(&mut s, "Female pin, 2 connection points", "XS1", "1");
        let other = function(&mut s, "Female pin, 2 connection points", "XS1", "2");
        let combined = function(&mut s, "Male and female pin", "XS1", "3");
        let c = Completion::default();
        assert_eq!(counterpart(&s.doc, male, &c), Some(female));
        assert_eq!(counterpart(&s.doc, female, &c), Some(male));
        assert_eq!(counterpart(&s.doc, other, &c), None);
        assert_eq!(counterpart(&s.doc, combined, &c), None);
        // TRM-042 acceptance: a male pin assigned to the female end sits there.
        s.commit("end", vec![Change::set(male, END_KEY, Value::Int(2))])
            .unwrap();
        assert_eq!(end(s.doc.get(male).unwrap()), PinEnd::Female);
        assert_eq!(counterpart(&s.doc, female, &c), None);
    }

    #[test]
    fn plugs_by_dt_with_one_definition_per_end() {
        // TRM-043 acceptance: a second male-only definition of a DT cannot be generated.
        let mut s = session();
        function(&mut s, "Male pin, 2 connection points", "X5", "2");
        function(&mut s, "Male pin, 2 connection points", "X5", "1");
        let female_def = function(&mut s, "Plug definition for female pins", "X5", "");
        let c = Completion::default();
        let p = &plugs(&s.doc, &c)[0];
        assert_eq!(p.pins.len(), 2);
        let names: Vec<_> = p
            .pins
            .iter()
            .map(|x| terminal::designation(s.doc.get(*x).unwrap()))
            .collect();
        assert_eq!(names, ["1", "2"]);
        // TRM-040 acceptance: the female-only definition is the female end.
        assert_eq!(gender(s.doc.get(female_def).unwrap()), PinEnd::Female);
        assert!(!can_generate(&s.doc, p, PinEnd::Female));
        assert!(can_generate(&s.doc, p, PinEnd::Male));
        let male_def = function(&mut s, "Plug definition for male pins", "X5", "");
        assert_eq!(
            definition_counterpart(&s.doc, male_def, &c),
            Some(female_def)
        );
        let p = &plugs(&s.doc, &c)[0];
        assert!(!can_generate(&s.doc, p, PinEnd::Male));
    }

    #[test]
    fn issues_name_missing_and_duplicate_designations_and_definitions() {
        use crate::check::numbers as n;
        let mut s = session();
        function(&mut s, "Male pin, 2 connection points", "X1", "1");
        function(&mut s, "Male pin, 2 connection points", "X1", "1");
        // The counterpart shares the designation by nature.
        function(&mut s, "Female pin, 2 connection points", "X1", "1");
        let bare = function(&mut s, "Female pin, 2 connection points", "X1", "");
        for _ in 0..2 {
            function(&mut s, "Plug definition for male pins", "X1", "");
        }
        let mut got = issues(&s.doc, &Completion::default());
        got.sort_by_key(|i| i.number);
        let numbers: Vec<u32> = got.iter().map(|i| i.number).collect();
        assert_eq!(
            numbers,
            [
                n::PIN_WITHOUT_DESIGNATION,
                n::PIN_DUPLICATE,
                n::PLUG_DEFINITIONS
            ]
        );
        assert_eq!(got[0].object, bare);
        assert_eq!(got[2].args[1], "2");
    }

    #[test]
    fn pin_jumpers_run_from_start_over_center_to_end() {
        // TRM-012: pins offer manual jumper start, center and end.
        let mut s = session();
        let ids: Vec<ObjectId> = (1..=5)
            .map(|k| {
                function(
                    &mut s,
                    "Male pin, 2 connection points",
                    "X1",
                    &k.to_string(),
                )
            })
            .collect();
        let set = |s: &mut Session, id, j: PinJumper| {
            s.commit("j", vec![Change::set(id, JUMPER_KEY, Value::Int(j.code()))])
                .unwrap();
        };
        set(&mut s, ids[0], PinJumper::Start);
        set(&mut s, ids[2], PinJumper::Center);
        set(&mut s, ids[3], PinJumper::End);
        let j = jumpers(&s.doc, &Completion::default());
        let pairs: Vec<_> = j.iter().map(|(a, b)| (a.function, b.function)).collect();
        assert_eq!(pairs, [(ids[0], ids[2]), (ids[2], ids[3])]);
        assert!(
            j.iter().all(|(a, _)| a.point == 2),
            "male pins jumper at point 2"
        );
    }
}
