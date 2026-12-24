//! The IO generator (T11.37, ADR-0185; spec ECC-016, ECC-017, ECC-018): the connection points
//! of controllers, bus couplers and terminals (parameters of a connection-point type on
//! `PlcCard` components), their addresses by formula or assigned, sensors and actuators
//! connected to compatible points by type, bus type and effective range, and the update,
//! overwrite, reset and regenerate actions.

use crate::command::{Change, apply_raw};
use crate::config_component::{self as cc, Datum};
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The system types of controller components and connection points (ECC-016).
pub const CARD: &str = "System.Plc.PlcCard";
pub const POINT_TYPE: &str = "System.Plc.PlcAddress";

/// The parameter names the generator reads, as the preferences give them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    /// On a connection-point type: `I` or `Q`.
    pub direction: String,
    /// On a terminal: the bus types it registers (a list or comma-separated); on a sensor or
    /// actuator: its bus type.
    pub bus_type: String,
    /// On a terminal: the locations it serves.
    pub range: String,
    /// On a sensor or actuator: where it is.
    pub location: String,
    /// The first byte of assigned addresses.
    pub start_byte: u32,
}

impl Default for Names {
    fn default() -> Self {
        Names {
            direction: "Direction".into(),
            bus_type: "BusType".into(),
            range: "Range".into(),
            location: "Location".into(),
            start_byte: 0,
        }
    }
}

/// A connection point of a controller component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point {
    pub card: ObjectId,
    pub name: String,
    /// The connection-point type's absolute name.
    pub ty: String,
    pub direction: char,
    pub address: Option<String>,
    /// Its address is a stored value (manual or generated), not a formula's.
    pub stored: bool,
}

impl Point {
    /// How a sensor or actuator names it.
    pub fn reference(&self, doc: &Document) -> String {
        format!("{}.{}", cm::absolute_name(doc, self.card), self.name)
    }
}

/// A sensor's or actuator's connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consumer {
    pub component: ObjectId,
    pub name: String,
    pub ty: String,
    pub bus: Option<String>,
    pub location: Option<String>,
    pub connection: Option<String>,
    pub stored: bool,
}

/// What the generator does (ECC-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Update,
    Overwrite,
    Reset,
    Regenerate,
}

impl Action {
    pub fn of(key: &str) -> Option<Action> {
        Some(match key.trim() {
            "update" => Action::Update,
            "overwrite" => Action::Overwrite,
            "reset" => Action::Reset,
            "regenerate" => Action::Regenerate,
            _ => return None,
        })
    }
}

fn class_of(doc: &Document, id: ObjectId) -> Option<&Object> {
    doc.get(id)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
}

/// Whether type name `ty` is a connection-point type.
fn is_point_type(doc: &Document, ty: &str) -> bool {
    cc::class_named(doc, ty).is_some_and(|c| cc::is_a(doc, c, POINT_TYPE))
}

/// Parameter `name` of component `id` as text; none when it has none or it is null.
fn text(doc: &Document, id: ObjectId, name: &str) -> Option<String> {
    if name.is_empty() || !cc::has_parameter(doc, id, name) {
        return None;
    }
    match cc::value(doc, id, name).ok()? {
        Datum::Null => None,
        d => Some(crate::config_discipline::text_of(doc, &d)).filter(|t| !t.trim().is_empty()),
    }
}

/// Parameter `name` of component `id` as a list of texts: a list's items, or a text split at
/// commas.
fn texts(doc: &Document, id: ObjectId, name: &str) -> Vec<String> {
    if name.is_empty() || !cc::has_parameter(doc, id, name) {
        return Vec::new();
    }
    match cc::value(doc, id, name) {
        Ok(Datum::List(l) | Datum::Set(l) | Datum::Bag(l)) => l
            .iter()
            .map(|x| crate::config_discipline::text_of(doc, x))
            .collect(),
        Ok(Datum::Null) | Err(_) => Vec::new(),
        Ok(d) => crate::config_discipline::text_of(doc, &d)
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
    }
}

/// The direction letter of connection-point type `ty`: its direction parameter's default,
/// `I` when it has none.
fn direction(doc: &Document, ty: &str, names: &Names) -> char {
    cc::class_named(doc, ty)
        .and_then(|c| {
            cc::parameters(doc, c)
                .into_iter()
                .find(|p| cm::name(p) == names.direction)
                .map(|p| {
                    p.text(cc::FORMULA_KEY)
                        .trim()
                        .trim_matches('\'')
                        .to_string()
                })
        })
        .and_then(|d| d.chars().next())
        .unwrap_or('I')
}

/// The connection points and the consumers among the enabled components below `root`, in
/// the configuration's order (ECC-016, ECC-017).
pub fn scan(doc: &Document, root: ObjectId, names: &Names) -> (Vec<Point>, Vec<Consumer>) {
    let mut points = Vec::new();
    let mut consumers = Vec::new();
    for id in cc::structure(doc, root) {
        let Some(c) = class_of(doc, id) else { continue };
        let card = cc::is_a(doc, c, CARD);
        for p in cc::parameters(doc, c) {
            let ty = cc::param_type(doc, p);
            if !is_point_type(doc, &ty) {
                continue;
            }
            let name = cm::name(p).to_string();
            let stored = cc::stored_value(doc, id, &name).is_some();
            let value = text(doc, id, &name);
            if card {
                points.push(Point {
                    card: id,
                    direction: direction(doc, &ty, names),
                    ty,
                    name,
                    address: value,
                    stored,
                });
            } else {
                consumers.push(Consumer {
                    component: id,
                    ty,
                    name,
                    bus: text(doc, id, &names.bus_type),
                    location: text(doc, id, &names.location),
                    connection: value,
                    stored,
                });
            }
        }
    }
    (points, consumers)
}

/// Whether consumer `c` may connect to point `p` (ECC-017): of its type (or one deriving
/// from it), on a terminal registering its bus type and serving its location.
pub fn compatible(doc: &Document, names: &Names, c: &Consumer, p: &Point) -> bool {
    let type_ok =
        p.ty == c.ty || cc::class_named(doc, &p.ty).is_some_and(|t| cc::is_a(doc, t, &c.ty));
    let buses = texts(doc, p.card, &names.bus_type);
    let bus_ok = match &c.bus {
        Some(b) => buses.is_empty() || buses.iter().any(|x| x == b),
        None => true,
    };
    let range = texts(doc, p.card, &names.range);
    let range_ok = range.is_empty()
        || c.location
            .as_ref()
            .is_some_and(|l| range.iter().any(|r| r == l));
    type_ok && bus_ok && range_ok
}

/// The stored value of parameter `name` of instance `id` removed, so a formula applies again.
fn clear(doc: &Document, id: ObjectId, name: &str) -> Option<Change> {
    doc.children(id)
        .find(|o| {
            o.class == cc::VALUE_CLASS && cm::name(o) == name && !o.text(cc::DATUM_KEY).is_empty()
        })
        .map(|o| Change::set(o.id, cc::DATUM_KEY, Value::Text(String::new())))
}

/// The next free address of direction `dir`, from byte `start`, not in `taken`.
fn next_address(dir: char, start: u32, taken: &mut Vec<String>) -> String {
    let mut k = start * 8;
    loop {
        let a = format!("{dir}{}.{}", k / 8, k % 8);
        if !taken.contains(&a) {
            taken.push(a.clone());
            return a;
        }
        k += 1;
    }
}

/// The changes action `action` makes below configuration root `root` (ECC-018).
pub fn run(
    doc: &Document,
    root: ObjectId,
    names: &Names,
    action: Action,
) -> Result<Vec<Change>, String> {
    let mut work = doc.clone();
    let mut out = Vec::new();
    let step = |work: &mut Document, cs: Vec<Change>, out: &mut Vec<Change>| {
        apply_raw(work, cs.clone());
        out.extend(cs);
    };
    if matches!(action, Action::Reset | Action::Regenerate) {
        let (points, consumers) = scan(&work, root, names);
        let cs: Vec<Change> = points
            .iter()
            .filter(|p| p.stored)
            .filter_map(|p| clear(&work, p.card, &p.name))
            .chain(
                consumers
                    .iter()
                    .filter(|c| c.stored)
                    .filter_map(|c| clear(&work, c.component, &c.name)),
            )
            .collect();
        step(&mut work, cs, &mut out);
        if action == Action::Reset {
            return Ok(out);
        }
    }
    let fresh = action == Action::Overwrite;
    // Addresses.
    let (points, _) = scan(&work, root, names);
    let mut taken: Vec<String> = if fresh {
        Vec::new()
    } else {
        points.iter().filter_map(|p| p.address.clone()).collect()
    };
    let mut cs = Vec::new();
    for p in &points {
        if p.address.is_some() && !fresh {
            continue;
        }
        let a = next_address(p.direction, names.start_byte, &mut taken);
        cs.push(cc::set_value(&work, p.card, &p.name, &Datum::Str(a))?);
    }
    step(&mut work, cs, &mut out);
    // Connections.
    let (points, consumers) = scan(&work, root, names);
    let refs: Vec<String> = points.iter().map(|p| p.reference(&work)).collect();
    let mut used: Vec<String> = if fresh {
        Vec::new()
    } else {
        consumers
            .iter()
            .filter_map(|c| c.connection.clone())
            .filter(|r| refs.contains(r))
            .collect()
    };
    let mut cs = Vec::new();
    for c in &consumers {
        let valid = c.connection.as_ref().is_some_and(|r| refs.contains(r));
        if valid && !fresh {
            continue;
        }
        let target = points
            .iter()
            .zip(&refs)
            .find(|(p, r)| !used.contains(r) && compatible(&work, names, c, p));
        match target {
            Some((_, r)) => {
                used.push(r.clone());
                cs.push(cc::set_value(
                    &work,
                    c.component,
                    &c.name,
                    &Datum::Str(r.clone()),
                )?);
            }
            // An invalid connection with no point to take goes.
            None if c.connection.is_some() => {
                if let Some(ch) = clear(&work, c.component, &c.name) {
                    cs.push(ch);
                }
            }
            None => {}
        }
    }
    step(&mut work, cs, &mut out);
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::config_model::AssemblyKind;

    struct M {
        doc: Document,
        lib: ObjectId,
    }

    impl M {
        fn apply(&mut self, cs: Vec<Change>) {
            apply_raw(&mut self.doc, cs);
        }

        fn class(&mut self, n: &str, sup: &str, permitted: &[&str], top: bool) -> ObjectId {
            let (id, c) = cc::add_class(&self.doc, self.lib, n, sup, &[]).unwrap();
            self.apply(vec![c]);
            if sup == CARD || sup == cc::MECHATRONIC {
                let p: Vec<String> = permitted.iter().map(|x| (*x).to_string()).collect();
                self.apply(cc::set_levels(id, &p, top));
            }
            id
        }

        fn param(&mut self, c: ObjectId, n: &str, ty: &str, f: &str) {
            let (_, ch) = cc::add_parameter(&self.doc, c, n, ty, "", f).unwrap();
            self.apply(vec![ch]);
        }
    }

    /// A plant with a controller holding terminals T1 (8 inputs from start address 4, by
    /// formula), T2 and T3 (one output each, bus types and ranges), and actuators.
    pub(crate) fn plant() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) = cm::add_assembly(
            &doc,
            AssemblyKind::Library,
            "L",
            &["Base".into(), "Plc".into()],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let mut m = M { doc, lib };
        let di = m.class("DI24V", POINT_TYPE, &[], false);
        m.param(di, "Direction", "String", "I");
        let dq = m.class("DQ24V", POINT_TYPE, &[], false);
        m.param(dq, "Direction", "String", "Q");
        let plant = m.class("Plant", cc::MECHATRONIC, &["Controller", "Valve"], true);
        let _ = plant;
        m.class("Controller", CARD, &["Terminal8DI", "TerminalDQ"], false);
        let t8 = m.class("Terminal8DI", CARD, &[], false);
        m.param(t8, "StartAddress", "Integer", "4");
        for k in 0..8 {
            m.param(
                t8,
                &format!("In{k}"),
                "L.DI24V",
                &format!("='I' + $StartAddress + '.{k}'"),
            );
        }
        let tq = m.class("TerminalDQ", CARD, &[], false);
        m.param(tq, "Out0", "L.DQ24V", "");
        m.param(tq, "BusType", "List", "");
        m.param(tq, "Range", "List", "");
        let valve = m.class("Valve", cc::MECHATRONIC, &[], false);
        m.param(valve, "Y", "L.DQ24V", "");
        m.param(valve, "BusType", "String", "off at emergency stop");
        m.param(valve, "Location", "String", "S1");
        let (p, cs) = cm::add_assembly(&m.doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        m.apply(cs);
        let root = cm::mechatronic_root_of(&m.doc, p).unwrap();
        let make = |m: &mut M, parent: ObjectId, of: &str, n: &str| {
            let (id, cs) = cc::instantiate(&m.doc, parent, of, n, None).unwrap();
            m.apply(cs);
            id
        };
        let pl = make(&mut m, root, "L.Plant", "Plant");
        let ctl = make(&mut m, pl, "L.Controller", "PLC");
        make(&mut m, ctl, "L.Terminal8DI", "T1");
        for (n, bus, range) in [
            ("T2", "List{'on at emergency stop'}", "List{'S1'}"),
            ("T3", "List{'off at emergency stop'}", "List{'S2'}"),
            ("T4", "List{'off at emergency stop'}", "List{'S1', 'S3'}"),
        ] {
            let t = make(&mut m, ctl, "L.TerminalDQ", n);
            for (k, v) in [("BusType", bus), ("Range", range)] {
                let c = cc::set_value(
                    &m.doc,
                    t,
                    k,
                    &crate::config_formula::evaluate(&m.doc, t, &format!("={v}")).unwrap(),
                )
                .unwrap();
                m.apply(vec![c]);
            }
        }
        make(&mut m, pl, "L.Valve", "V1");
        (m.doc, root)
    }

    fn named(doc: &Document, n: &str) -> ObjectId {
        crate::config_action::named(doc, n).unwrap().id
    }

    #[test]
    fn formula_addresses_and_disabling() {
        // ECC-016 AC: 8 inputs from start address 4 by formula; disabled, they are gone.
        let (mut doc, root) = plant();
        let (points, _) = scan(&doc, root, &Names::default());
        let t1: Vec<String> = points
            .iter()
            .filter(|p| doc.get(p.card).map(cm::name) == Some("T1"))
            .map(|p| p.address.clone().unwrap())
            .collect();
        assert_eq!(t1, (0..8).map(|k| format!("I4.{k}")).collect::<Vec<_>>());
        assert!(points.iter().all(|p| !p.stored));
        let t = named(&doc, "P.Plant.PLC.T1");
        let c = cc::set_disabler(&doc, t, "=true");
        // The disabler of an instance is set on its installed definition or the instance.
        let c = c.unwrap_or_else(|_| Change::set(t, cc::DISABLER_KEY, Value::Text("=true".into())));
        apply_raw(&mut doc, vec![c]);
        let (points, _) = scan(&doc, root, &Names::default());
        assert!(
            points
                .iter()
                .all(|p| doc.get(p.card).map(cm::name) != Some("T1"))
        );
    }

    #[test]
    fn matching_and_the_actions() {
        // ECC-017 AC: the valve (off at emergency stop, at S1) connects only to T4; ECC-018
        // AC: a manual address is kept by update, cleared by reset, reassigned by
        // regenerate.
        let (mut doc, root) = plant();
        let names = Names::default();
        let cs = run(&doc, root, &names, Action::Update).unwrap();
        apply_raw(&mut doc, cs);
        let v1 = named(&doc, "P.Plant.V1");
        assert_eq!(
            cc::value(&doc, v1, "Y"),
            Ok(Datum::Str("P.Plant.PLC.T4.Out0".into()))
        );
        let t2 = named(&doc, "P.Plant.PLC.T2");
        let addr = |doc: &Document| cc::value(doc, t2, "Out0").unwrap();
        assert!(matches!(addr(&doc), Datum::Str(ref a) if a.starts_with('Q')));
        // The formula addresses stay; the free outputs got Q addresses, none twice.
        let (points, _) = scan(&doc, root, &names);
        let mut all: Vec<String> = points.iter().filter_map(|p| p.address.clone()).collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
        // A manual address on T2.
        let c = cc::set_value(&doc, t2, "Out0", &Datum::Str("Q9.9".into())).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = run(&doc, root, &names, Action::Update).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(addr(&doc), Datum::Str("Q9.9".into()), "update keeps it");
        let cs = run(&doc, root, &names, Action::Reset).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(addr(&doc), Datum::Null, "reset clears it");
        assert_eq!(
            cc::value(&doc, v1, "Y"),
            Ok(Datum::Null),
            "and the connection"
        );
        let t1 = named(&doc, "P.Plant.PLC.T1");
        assert_eq!(
            cc::value(&doc, t1, "In0"),
            Ok(Datum::Str("I4.0".into())),
            "formulas stay"
        );
        let cs = run(&doc, root, &names, Action::Regenerate).unwrap();
        apply_raw(&mut doc, cs);
        assert!(matches!(addr(&doc), Datum::Str(ref a) if a.starts_with('Q') && a != "Q9.9"));
        assert_eq!(
            cc::value(&doc, v1, "Y"),
            Ok(Datum::Str("P.Plant.PLC.T4.Out0".into()))
        );
        // Overwrite stores addresses over the formulas too.
        let cs = run(&doc, root, &names, Action::Overwrite).unwrap();
        apply_raw(&mut doc, cs);
        assert!(cc::stored_value(&doc, t1, "In0").is_some());
    }
}
