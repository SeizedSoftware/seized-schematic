//! Symbolic addresses and connected PLC addresses (T4.24 part 2, ADR-0060; spec PLC-024,
//! PLC-025, PLC-062, TRM-021, CON-013).
//!
//! * The *determined* symbolic address of a PLC input or output comes from target tracking:
//!   along its connections to the sensor (from an input) or actuator (from an output) it is
//!   wired to, whose DT it takes in the scheme's symbolic address format.
//! * The *automatic* symbolic address is the manual one, else the determined one.
//! * A terminal's or pin's *connected PLC address* is the address of the first PLC point its
//!   connections lead to, internal side first, through other terminals and pins.

use std::collections::{BTreeSet, HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::connection::End;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::function_definitions::ReportRole;
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object, ObjectId};
use crate::plc;
use crate::point_logic::Signal;
use crate::value::Value;

/// The symbolic address determined by target tracking (derived).
pub const DETERMINED_KEY: &str = "symbolic_address_determined";
/// The manual symbolic address, else the determined one (derived).
pub const AUTOMATIC_KEY: &str = "symbolic_address_automatic";
/// The user-defined type a symbolic address lies in (PLC-024): the variable's name and its
/// data type. The type's structure lives in the PLC tool only.
pub const UDT_NAME_KEY: &str = "symbolic_address_udt_name";
pub const UDT_TYPE_KEY: &str = "symbolic_address_udt_data_type";

/// The full symbolic address (PLC-024): the name of the user-defined type's variable, a point
/// and the symbolic address; the symbolic address alone outside such a type.
pub fn full(udt_name: &str, symbolic: &str) -> String {
    if udt_name.is_empty() || symbolic.is_empty() {
        symbolic.to_string()
    } else {
        format!("{udt_name}.{symbolic}")
    }
}

/// A point's flag: no target tracking (PLC-038).
pub const NO_SEARCH_KEY: &str = "without_sensor_actuator_search_for_symbolic_address";
/// The connected PLC address of a terminal or pin, manual and derived (TRM-021).
pub const CONNECTED_KEY: &str = "connected_plc_address";
pub const CONNECTED_AUTOMATIC_KEY: &str = "connected_plc_address_automatic";
/// Project settings (PLC-025).
pub const USE_ADDRESS_SETTING: &str = "project.plc.use_address_if_search_unsuccessful";
pub const TREAT_EQUALLY_SETTING: &str = "project.plc.treat_sensors_and_actuators_equally";

/// The Format of symbolic address tab (PLC-062).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SymbolicFormat {
    /// "Generate symbolic addresses automatically using".
    pub automatic: bool,
    /// The structure blocks in output order: whether each is part of the address and the
    /// preceding sign written for it (empty: the project's).
    pub blocks: Vec<SymbolicBlock>,
    /// The device tag is always included; its preceding sign may be replaced.
    pub dt_sign: Option<String>,
    pub plug: bool,
    pub plug_sign: String,
    pub designation: bool,
    pub designation_sign: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolicBlock {
    /// The block's key ([`Block::key`]).
    pub block: String,
    pub active: bool,
    pub sign: Option<String>,
}

impl Default for SymbolicFormat {
    /// The device tag alone, as the project writes it.
    fn default() -> Self {
        SymbolicFormat {
            automatic: true,
            blocks: DEVICE_BLOCKS
                .iter()
                .filter(|b| **b != Block::Device)
                .map(|b| SymbolicBlock {
                    block: b.key().to_string(),
                    active: false,
                    sign: None,
                })
                .collect(),
            dt_sign: None,
            plug: false,
            plug_sign: ":".into(),
            designation: false,
            designation_sign: ":".into(),
        }
    }
}

impl SymbolicFormat {
    /// The symbolic address of target function `t` reached at point `point` (PLC-062).
    pub fn write(&self, doc: &Document, t: &Object, point: usize, c: &Completion) -> String {
        let mut out = String::new();
        for b in self.blocks.iter().filter(|b| b.active) {
            let Some(block) = Block::from_key(&b.block) else {
                continue;
            };
            let v = t.text(block.key());
            if v.is_empty() {
                continue;
            }
            let sign = b
                .sign
                .clone()
                .unwrap_or_else(|| c.syntax.sign(block).to_string());
            out.push_str(&sign);
            out.push_str(v);
        }
        let dt = t.text(Block::Device.key());
        let sign = self
            .dt_sign
            .clone()
            .unwrap_or_else(|| c.syntax.sign(Block::Device).to_string());
        out.push_str(&sign);
        out.push_str(dt);
        if self.plug {
            let plug = plc::plug_designation(doc, t);
            if !plug.is_empty() {
                out.push_str(&self.plug_sign);
                out.push_str(&plug);
            }
        }
        if self.designation
            && let Some(d) = t
                .props
                .get(crate::symbol::POINT_DESIGNATION, point as u16)
                .and_then(Value::as_text)
                .filter(|d| !d.is_empty())
        {
            out.push_str(&self.designation_sign);
            out.push_str(d);
        }
        out
    }
}

/// What target tracking needs (PLC-025).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Options {
    pub use_address: bool,
    pub treat_equally: bool,
    pub schemes: crate::numbering::Schemes<crate::plc_address::PlcScheme>,
    pub project_scheme: String,
}

impl Options {
    pub fn from_settings(s: &crate::settings::Settings) -> Options {
        Options {
            use_address: s.bool(USE_ADDRESS_SETTING),
            treat_equally: s.bool(TREAT_EQUALLY_SETTING),
            schemes: crate::plc_address::schemes(s),
            project_scheme: s.text(crate::plc_address::PROJECT_SCHEME_SETTING),
        }
    }

    /// The addressing scheme of point `o`'s CPU, else the project's.
    pub fn scheme(
        &self,
        doc: &Document,
        o: &Object,
        c: &Completion,
    ) -> crate::plc_address::PlcScheme {
        let cpu = plc::cpu(doc, o, c)
            .and_then(|n| crate::plc_address::cpu_box(doc, &n))
            .map(|b| b.text(plc::SCHEME_KEY).to_string())
            .unwrap_or_default();
        for name in [
            cpu.as_str(),
            self.project_scheme.as_str(),
            crate::plc_address::DEFAULT_SCHEME,
        ] {
            if let Some(s) = self.schemes.get(name) {
                return s.value.clone();
            }
        }
        crate::plc_address::PlcScheme::default()
    }
}

/// The connections at each connection point.
pub(crate) fn adjacency(doc: &Document) -> HashMap<End, Vec<End>> {
    let mut m: HashMap<End, Vec<End>> = HashMap::new();
    for c in crate::connection::connections(doc) {
        if let (Some(a), Some(b)) = (c.source(), c.target()) {
            m.entry(a).or_default().push(b);
            m.entry(b).or_default().push(a);
        }
    }
    m
}

/// How target tracking ended (PLC-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracked {
    /// A sensor (from an input) or actuator (from an output): the function and the point
    /// reached.
    Target(ObjectId, usize),
    /// No sensor or actuator: the last function reached.
    Last(ObjectId, usize),
    /// Not connected, or stopped at a continuing splicer.
    Nothing,
}

/// Target tracking from PLC point `o` (PLC-024, PLC-025, CON-013): along its connections,
/// through functions without a signal type of their own on their other points (or, where the
/// connection point logic names one, to the point "target tracking (PLC) to"), up to a sensor
/// (from an input) or actuator (from an output); with `treat_equally` the first of either.
/// An input reaching an actuator (an output a sensor) goes on through it. Continuing
/// splicers end the search.
pub fn track(doc: &Document, o: &Object, treat_equally: bool) -> Tracked {
    track_along(doc, &adjacency(doc), o, treat_equally)
}

fn track_along(
    doc: &Document,
    adj: &HashMap<End, Vec<End>>,
    o: &Object,
    treat_equally: bool,
) -> Tracked {
    let Some(kind) = plc::kind(o) else {
        return Tracked::Nothing;
    };
    if !kind.is_io() {
        return Tracked::Nothing;
    }
    let wanted = if kind.is_input() {
        Signal::Sensor
    } else {
        Signal::Actuator
    };
    let logic = Function(o).logic();
    let starts: Vec<End> = (1..=logic.len())
        .map(|p| End {
            function: o.id,
            point: p,
        })
        .collect();
    let mut seen: BTreeSet<End> = starts.iter().copied().collect();
    let mut queue: VecDeque<End> = starts.into();
    let mut last = Tracked::Nothing;
    while let Some(e) = queue.pop_front() {
        for &r in adj.get(&e).into_iter().flatten() {
            if !seen.insert(r) {
                continue;
            }
            let Some(f) = doc.get(r.function) else {
                continue;
            };
            if f.id == o.id {
                continue;
            }
            // CON-013: tracking does not pass continuing splicers.
            if !f.text(crate::connection::CONTINUOUS_KEY).is_empty() {
                continue;
            }
            let fl = Function(f).logic();
            let Some(l) = fl.get(r.point.wrapping_sub(1)) else {
                continue;
            };
            last = Tracked::Last(f.id, r.point);
            let is_end = l.signal == wanted
                || (treat_equally && matches!(l.signal, Signal::Sensor | Signal::Actuator));
            if is_end && l.tracking_to.trim().is_empty() {
                return Tracked::Target(f.id, r.point);
            }
            // Where tracking goes on: the point named, else every other point.
            let named = l.tracking_to.trim();
            let next: Vec<usize> = if !named.is_empty() {
                Function(f).points_named(named)
            } else {
                (1..=fl.len()).filter(|p| *p != r.point).collect()
            };
            for p in next {
                let n = End {
                    function: f.id,
                    point: p,
                };
                if seen.insert(n) {
                    queue.push_back(n);
                }
            }
        }
    }
    last
}

/// Target tracking for many points of one document: the connections are gathered once.
pub struct Tracking<'a> {
    doc: &'a Document,
    c: &'a Completion,
    opts: &'a Options,
    adj: HashMap<End, Vec<End>>,
}

impl<'a> Tracking<'a> {
    pub fn new(doc: &'a Document, c: &'a Completion, opts: &'a Options) -> Self {
        Tracking {
            doc,
            c,
            opts,
            adj: adjacency(doc),
        }
    }

    /// The determined symbolic address of PLC point `o` (PLC-024, PLC-025): the DT of the
    /// target tracking finds in the scheme's format; with "use address if unsuccessful" the
    /// address when tracking finds nothing. Overview points take their multi-line twin's.
    pub fn determined(&self, o: &Object) -> String {
        let (doc, c, opts) = (self.doc, self.c, self.opts);
        if !plc::kind(o).is_some_and(plc::Kind::is_io) {
            return String::new();
        }
        if Function(o).representation() == crate::function::Representation::Overview {
            return plc::multi_line_twin(doc, o, c)
                .map(|t| self.determined(t))
                .unwrap_or_default();
        }
        let format = opts.scheme(doc, o, c).symbolic;
        if !format.automatic || matches!(o.get(NO_SEARCH_KEY), Some(Value::Bool(true))) {
            return String::new();
        }
        let reached = match track_along(doc, &self.adj, o, opts.treat_equally) {
            Tracked::Target(f, p) | Tracked::Last(f, p) => Some((f, p)),
            Tracked::Nothing => None,
        };
        match reached.and_then(|(f, p)| Some((doc.get(f)?, p))) {
            Some((t, p)) if !t.text(Block::Device.key()).is_empty() => format.write(doc, t, p, c),
            _ if opts.use_address => o.text(plc::ADDRESS_KEY).to_string(),
            _ => String::new(),
        }
    }

    /// The automatic symbolic address (PLC-024): the manual one, else the determined one.
    pub fn automatic(&self, o: &Object) -> String {
        let own = o.text(plc::SYMBOLIC_ADDRESS_KEY);
        if !own.is_empty() {
            return own.to_string();
        }
        self.determined(o)
    }
}

/// [`Tracking::determined`] of one point.
pub fn determined(doc: &Document, o: &Object, c: &Completion, opts: &Options) -> String {
    Tracking::new(doc, c, opts).determined(o)
}

/// [`Tracking::automatic`] of one point.
pub fn automatic(doc: &Document, o: &Object, c: &Completion, opts: &Options) -> String {
    let own = o.text(plc::SYMBOLIC_ADDRESS_KEY);
    if !own.is_empty() {
        return own.to_string();
    }
    determined(doc, o, c, opts)
}

fn is_terminal_or_pin(o: &Object) -> bool {
    Function(o)
        .definition()
        .is_some_and(|d| matches!(d.report, ReportRole::Terminal | ReportRole::Pin))
}

/// The connected PLC address of terminal or pin `o` (TRM-021): its manual one, else the
/// address of the first PLC point its connections reach, searching from its internal points
/// first, then its external ones, on through other terminals and pins (and the jumpers
/// between them, which are connections too). A terminal with a manual address stops the
/// search there.
pub fn connected_address(doc: &Document, o: &Object) -> String {
    let own = o.text(CONNECTED_KEY);
    if !own.is_empty() || !is_terminal_or_pin(o) {
        return own.to_string();
    }
    let adj = adjacency(doc);
    let logic = Function(o).logic();
    let mut starts: Vec<usize> = (1..=logic.len()).collect();
    starts.sort_by_key(|p| !logic[p - 1].internal);
    let mut seen: BTreeSet<End> = BTreeSet::new();
    let mut queue: VecDeque<End> = starts
        .into_iter()
        .map(|p| End {
            function: o.id,
            point: p,
        })
        .collect();
    seen.extend(queue.iter().copied());
    while let Some(e) = queue.pop_front() {
        for &r in adj.get(&e).into_iter().flatten() {
            if !seen.insert(r) {
                continue;
            }
            let Some(f) = doc.get(r.function) else {
                continue;
            };
            if plc::is_point(f) {
                let a = f.text(plc::ADDRESS_KEY);
                if !a.is_empty() {
                    return a.to_string();
                }
                continue;
            }
            if is_terminal_or_pin(f) {
                let manual = f.text(CONNECTED_KEY);
                if !manual.is_empty() {
                    return manual.to_string();
                }
                for p in 1..=Function(f).point_count() {
                    let n = End {
                        function: f.id,
                        point: p,
                    };
                    if seen.insert(n) {
                        queue.push_back(n);
                    }
                }
            }
        }
    }
    String::new()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Change;
    use crate::connection as cn;
    use crate::page::PageType;
    use crate::plc::tests::{DI, P, c, t};
    use crate::point_logic::PointLogic;
    use seized_geom::pt;

    pub(crate) const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
    pub(crate) const TERMINAL: &str = "electrical_engineering/terminals_and_plugs/terminal/terminals_2_connection_points/terminal_general_2_connection_points";

    /// A connection from `a` to `b`.
    pub(crate) fn wire(p: &mut P, a: (ObjectId, usize), b: (ObjectId, usize)) {
        let mut o = Object::new(cn::CLASS);
        o.parent = Some(p.page);
        for (k, v) in [
            (cn::SOURCE_FUNCTION_KEY, Value::Text(a.0.to_string())),
            (cn::SOURCE_POINT_KEY, Value::Int(a.1 as i64)),
            (cn::TARGET_FUNCTION_KEY, Value::Text(b.0.to_string())),
            (cn::TARGET_POINT_KEY, Value::Int(b.1 as i64)),
        ] {
            o.props.insert_raw(k, 0, v);
        }
        p.s.commit("wire", vec![Change::Insert(o)]).unwrap();
    }

    /// Sets the type of signal of every point of `id`.
    pub(crate) fn signal(p: &mut P, id: ObjectId, s: Signal) {
        let f = Function(p.o(id));
        let logic: Vec<PointLogic> = f
            .logic()
            .into_iter()
            .map(|mut l| {
                l.signal = s;
                l
            })
            .collect();
        let changes = crate::function::logic_changes(f, &logic);
        p.s.commit("signal", changes).unwrap();
    }

    fn opts() -> Options {
        Options {
            schemes: Default::default(),
            ..Options::default()
        }
    }

    #[test]
    fn an_input_wired_to_a_sensor_takes_its_dt() {
        // PLC-024 acceptance, through a terminal.
        let mut p = P::new(PageType::SchematicMultiLine);
        let di = p.point(
            DI,
            "A1",
            pt(0.0, 0.0),
            "1",
            &[(plc::ADDRESS_KEY, t("I0.0"))],
        );
        let x = p.add(TERMINAL, "X1", Some(pt(0.0, 20.0)), &[]);
        let b = p.add(COIL, "B1", Some(pt(0.0, 40.0)), &[]);
        signal(&mut p, b, Signal::Sensor);
        wire(&mut p, (di, 1), (x, 1));
        wire(&mut p, (x, 2), (b, 1));
        assert_eq!(track(&p.s.doc, p.o(di), false), Tracked::Target(b, 1));
        assert_eq!(determined(&p.s.doc, p.o(di), &c(), &opts()), "-B1");
        assert_eq!(automatic(&p.s.doc, p.o(di), &c(), &opts()), "-B1");
        // The manual one wins in the automatic value.
        p.s.commit(
            "m",
            vec![Change::set(di, plc::SYMBOLIC_ADDRESS_KEY, t("Level"))],
        )
        .unwrap();
        assert_eq!(automatic(&p.s.doc, p.o(di), &c(), &opts()), "Level");
        // PLC-062 acceptance: "_" instead of "-".
        let mut o = opts();
        let mut scheme = crate::plc_address::PlcScheme::default();
        scheme.symbolic.dt_sign = Some("_".into());
        o.schemes.insert(
            crate::plc_address::DEFAULT_SCHEME.into(),
            crate::numbering::Scheme {
                description: String::new(),
                value: scheme,
            },
        );
        assert_eq!(determined(&p.s.doc, p.o(di), &c(), &o), "_B1");
        // TRM-021 acceptance: the terminal shows the input's address; a manual one wins.
        assert_eq!(connected_address(&p.s.doc, p.o(x)), "I0.0");
        p.s.commit("m", vec![Change::set(x, CONNECTED_KEY, t("E1.1"))])
            .unwrap();
        assert_eq!(connected_address(&p.s.doc, p.o(x)), "E1.1");
    }

    #[test]
    fn an_input_reaching_an_actuator_goes_on_unless_treated_equally() {
        // PLC-025 acceptance.
        let mut p = P::new(PageType::SchematicMultiLine);
        let di = p.point(
            DI,
            "A1",
            pt(0.0, 0.0),
            "1",
            &[(plc::ADDRESS_KEY, t("I0.0"))],
        );
        let k = p.add(COIL, "K1", Some(pt(0.0, 20.0)), &[]);
        let b = p.add(COIL, "B1", Some(pt(0.0, 40.0)), &[]);
        signal(&mut p, k, Signal::Actuator);
        signal(&mut p, b, Signal::Sensor);
        wire(&mut p, (di, 1), (k, 1));
        wire(&mut p, (k, 2), (b, 1));
        assert_eq!(track(&p.s.doc, p.o(di), false), Tracked::Target(b, 1));
        assert_eq!(track(&p.s.doc, p.o(di), true), Tracked::Target(k, 1));
        // Not connected: nothing, or the address with the project setting.
        let lone = p.point(
            DI,
            "A1",
            pt(40.0, 0.0),
            "2",
            &[(plc::ADDRESS_KEY, t("I0.1"))],
        );
        assert_eq!(determined(&p.s.doc, p.o(lone), &c(), &opts()), "");
        let with_address = Options {
            use_address: true,
            ..opts()
        };
        assert_eq!(determined(&p.s.doc, p.o(lone), &c(), &with_address), "I0.1");
    }

    #[test]
    fn tracking_stops_at_continuing_splicers() {
        // CON-013.
        let mut p = P::new(PageType::SchematicMultiLine);
        let di = p.point(DI, "A1", pt(0.0, 0.0), "1", &[]);
        let x = p.add(
            TERMINAL,
            "X1",
            Some(pt(0.0, 20.0)),
            &[(cn::CONTINUOUS_KEY, t("1-2"))],
        );
        let b = p.add(COIL, "B1", Some(pt(0.0, 40.0)), &[]);
        signal(&mut p, b, Signal::Sensor);
        wire(&mut p, (di, 1), (x, 1));
        wire(&mut p, (x, 2), (b, 1));
        assert_eq!(track(&p.s.doc, p.o(di), false), Tracked::Nothing);
    }
}
