//! Functions and devices (T3.3; spec FUN-001, FUN-002, DEV-030, DEV-031, DEV-037, DEV-038;
//! ADR-0018).
//!
//! A function is one object of class `function` with the key of its function definition.
//! Placed, it is a component: its parent is its page. Unplaced, its parent is the project.
//! A device has no object of its own: the logical functions with the same device tag (DT)
//! form it, and one of them is flagged as the main function.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function_definitions::{self, Definition, ReportRole};
use crate::identifier::{Block, DEVICE_BLOCKS, Syntax};
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::{
    Field, FormPosition, PointKind, PointLogic, Port, Potential, Signal, SourceTarget,
};
use crate::value::Value;

pub const CLASS: &str = "function";
/// The function definition's library key.
pub const DEFINITION_KEY: &str = "function_definition_key";
/// The main function of its device (catalog key).
pub const MAIN_KEY: &str = "main_function";
/// [`Representation`] code (catalog key).
pub const REPRESENTATION_KEY: &str = "representation_type";
/// Connection point count of a function whose definition has a variable count.
pub const POINT_COUNT_KEY: &str = "connection_point_count";
/// One description per connection point, slot = point number (FUN-006).
pub const POINT_DESCRIPTION: &str = "connection_point_description";
/// Main terminal: only main terminals carry parts (catalog key).
pub const MAIN_TERMINAL_KEY: &str = "main_terminal";

/// How a function is represented (DEV-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Representation {
    MultiLine,
    SingleLine,
    Overview,
    PairCrossReference,
    /// Drawn only: no logic, no reports.
    Graphical,
    /// Outside the scope: drawn in its own colour, not evaluated.
    External,
    PAndI,
    FluidPower,
    Topology,
    Functional,
    /// A part placed on a mounting panel (GED-074, ADR-0106).
    PanelLayout,
    /// The same part shown again on a panel layout, never counted (GED-074).
    DetailedPanelLayout,
    /// A simplified fluid function on a function overview (fluid power) page (FLU-015).
    FluidFunctionOverview,
    /// EDT-006: a function placed again on a page of another type, referring to its
    /// exact counterpart there.
    AdditionalMultiLine,
    AdditionalFluidPower,
    AdditionalPAndI,
    /// A device placed in a layout space (ADR-0119); last, so stored codes keep.
    MountingLayout3d,
    /// Segments drawn on pre-planning pages (PRE-029).
    PrePlanning,
}

impl Representation {
    pub const ALL: [Representation; 18] = [
        Representation::MultiLine,
        Representation::SingleLine,
        Representation::Overview,
        Representation::PairCrossReference,
        Representation::Graphical,
        Representation::External,
        Representation::PAndI,
        Representation::FluidPower,
        Representation::Topology,
        Representation::Functional,
        Representation::PanelLayout,
        Representation::DetailedPanelLayout,
        Representation::FluidFunctionOverview,
        Representation::AdditionalMultiLine,
        Representation::AdditionalFluidPower,
        Representation::AdditionalPAndI,
        Representation::MountingLayout3d,
        Representation::PrePlanning,
    ];

    /// The representation types a function can have: pre-planning is one of macros only
    /// (PRE-029).
    pub fn of_functions() -> impl Iterator<Item = Representation> {
        Representation::ALL
            .into_iter()
            .filter(|r| *r != Representation::PrePlanning)
    }

    /// The additional representation types (EDT-006).
    pub const ADDITIONAL: [Representation; 3] = [
        Representation::AdditionalMultiLine,
        Representation::AdditionalFluidPower,
        Representation::AdditionalPAndI,
    ];

    pub fn code(self) -> i64 {
        Representation::ALL
            .iter()
            .position(|r| *r == self)
            .unwrap_or(0) as i64
            + 1
    }

    pub fn from_code(code: i64) -> Option<Representation> {
        usize::try_from(code - 1)
            .ok()
            .and_then(|i| Representation::ALL.get(i).copied())
    }

    pub fn label(self) -> &'static str {
        match self {
            Representation::MultiLine => "Multi-line",
            Representation::SingleLine => "Single-line",
            Representation::Overview => "Overview",
            Representation::PairCrossReference => "Pair cross-reference",
            Representation::Graphical => "Graphical",
            Representation::External => "External",
            Representation::PAndI => "P&I diagram",
            Representation::FluidPower => "Fluid power",
            Representation::Topology => "Topology",
            Representation::Functional => "Functional",
            Representation::PanelLayout => "Panel layout",
            Representation::DetailedPanelLayout => "Detailed panel layout",
            Representation::FluidFunctionOverview => "Function overview (fluid power)",
            Representation::AdditionalMultiLine => "Additional representation: multi-line",
            Representation::AdditionalFluidPower => "Additional representation: fluid power",
            Representation::AdditionalPAndI => "Additional representation: P&I diagram",
            Representation::MountingLayout3d => "3D mounting layout",
            Representation::PrePlanning => "Pre-planning",
        }
    }

    /// Logical representations take part in devices, navigators, cross-references, checks
    /// and reports; graphical and external ones do not (DEV-037, DEV-038).
    pub fn is_logical(self) -> bool {
        !matches!(self, Representation::Graphical | Representation::External)
    }
}

/// The identifying properties of a function (DEV-031): its DT, connection point
/// designations, definition and representation. Everything else describes it.
pub fn is_identifying(key: &str) -> bool {
    DEVICE_BLOCKS.iter().any(|b| b.key() == key)
        || matches!(
            key,
            DEFINITION_KEY | REPRESENTATION_KEY | crate::symbol::POINT_DESIGNATION
        )
}

/// The per-function override of a point's form position (TRM-027); not in the spec's
/// property catalog, which has no such row.
pub const FORM_POSITION_KEY: &str = "connection_point_logic_form_position";

/// The per-function override of each logic row (FUN-002, FUN-007), slot = point number.
pub fn override_key(f: Field) -> &'static str {
    match f {
        Field::SymbolPoint => "connection_point_logic_symbol_connection_point",
        Field::SourceTarget => "connection_point_logic_source_target",
        Field::Kind => "connection_point_logic_connection_point_type",
        Field::Cable => "connection_point_logic_cable_connection_point",
        Field::Potential => "connection_point_logic_potential_type",
        Field::TransferTo => "connection_point_logic_transfer_potential_to",
        Field::ConsumerSourceTo => "connection_point_logic_consumer_source_to",
        Field::TrackingTo => "connection_point_logic_target_tracking_plc_to",
        Field::Signal => "connection_point_logic_type_of_signal",
        Field::Port => "connection_point_logic_pressure_control_port",
        Field::Targets => "connection_point_logic_number_of_targets_allowed",
        Field::SaddleJumpers => "connection_point_logic_number_of_saddle_jumpers_allowed",
        Field::Internal => "connection_point_logic_external",
        Field::IntrinsicSafety => "connection_point_logic_intrinsic_safety_possible",
        Field::SameDesignations => "connection_point_logic_allow_identical_connection_point",
        Field::FormPosition => FORM_POSITION_KEY,
    }
}

/// The value of row `f` of `p` as stored in its override property.
pub fn override_value(p: &PointLogic, f: Field) -> Value {
    match f {
        Field::SymbolPoint => Value::Int(p.symbol_point.map_or(0, i64::from)),
        Field::SourceTarget => Value::Int(p.source_target.code()),
        Field::Kind => Value::Int(p.kind.code()),
        Field::Cable => Value::Bool(p.cable),
        Field::Potential => Value::Int(p.potential.code()),
        Field::TransferTo => Value::Text(p.transfer_to.clone()),
        Field::ConsumerSourceTo => Value::Text(p.consumer_source_to.clone()),
        Field::TrackingTo => Value::Text(p.tracking_to.clone()),
        Field::Signal => Value::Int(p.signal.code()),
        Field::Port => Value::Int(p.port.code()),
        Field::Targets => Value::Int(i64::from(p.targets)),
        Field::SaddleJumpers => Value::Int(i64::from(p.saddle_jumpers)),
        // Stored as "external", the opposite of internal.
        Field::Internal => Value::Bool(!p.internal),
        Field::IntrinsicSafety => Value::Bool(p.intrinsic_safety),
        Field::SameDesignations => Value::Bool(p.same_designations),
        Field::FormPosition => Value::Int(p.form_position.code()),
    }
}

/// Apply a stored override to row `f` of `p`; values that do not fit are ignored.
fn apply_override(p: &mut PointLogic, f: Field, v: &Value) {
    let int = |v: &Value| match v {
        Value::Int(i) => Some(*i),
        _ => None,
    };
    let flag = |v: &Value| matches!(v, Value::Bool(true));
    let text = |v: &Value| v.as_text().unwrap_or("").to_string();
    let small = |v: &Value| int(v).and_then(|i| u16::try_from(i).ok());
    match f {
        Field::SymbolPoint => p.symbol_point = small(v).filter(|n| *n > 0),
        Field::SourceTarget => {
            if let Some(x) = int(v).and_then(SourceTarget::from_code) {
                p.source_target = x;
            }
        }
        Field::Kind => {
            if let Some(x) = int(v).and_then(PointKind::from_code) {
                p.kind = x;
            }
        }
        Field::Cable => p.cable = flag(v),
        Field::Potential => {
            if let Some(x) = int(v).and_then(Potential::from_code) {
                p.potential = x;
            }
        }
        Field::TransferTo => p.transfer_to = text(v),
        Field::ConsumerSourceTo => p.consumer_source_to = text(v),
        Field::TrackingTo => p.tracking_to = text(v),
        Field::Signal => {
            if let Some(x) = int(v).and_then(Signal::from_code) {
                p.signal = x;
            }
        }
        Field::Port => {
            if let Some(x) = int(v).and_then(Port::from_code) {
                p.port = x;
            }
        }
        Field::Targets => p.targets = small(v).unwrap_or(p.targets),
        Field::SaddleJumpers => p.saddle_jumpers = small(v).unwrap_or(p.saddle_jumpers),
        Field::Internal => p.internal = !flag(v),
        Field::IntrinsicSafety => p.intrinsic_safety = flag(v),
        Field::SameDesignations => p.same_designations = flag(v),
        Field::FormPosition => {
            if let Some(x) = int(v).and_then(FormPosition::from_code) {
                p.form_position = x;
            }
        }
    }
}

/// A function object seen as a function.
#[derive(Debug, Clone, Copy)]
pub struct Function<'a>(pub &'a Object);

/// A function's logic flags (DEV-051, FUN-002): the definition's value unless the function
/// overrides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    /// Takes or triggers a safety signal; marked in navigators.
    Safety,
    /// Signals end here; bounds connection numbering. Implies net isolation.
    SignalIsolation,
    /// Nets pass through instead of ending.
    NetConnecting,
}

impl Flag {
    pub const ALL: [Flag; 3] = [Flag::Safety, Flag::SignalIsolation, Flag::NetConnecting];

    /// The catalog key of the function's own value.
    pub const fn key(self) -> &'static str {
        match self {
            Flag::Safety => "safety_function",
            Flag::SignalIsolation => "with_signal_isolation",
            Flag::NetConnecting => "net_connecting",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Flag::Safety => "Safety function",
            Flag::SignalIsolation => "With signal isolation",
            Flag::NetConnecting => "Net-connecting",
        }
    }

    /// The definition's default.
    pub fn default_of(self, def: &Definition) -> bool {
        match self {
            Flag::Safety => def.safety,
            Flag::SignalIsolation => def.signal_isolation,
            Flag::NetConnecting => def.net_connecting,
        }
    }
}

impl<'a> Function<'a> {
    /// `o` as a function, if it is one.
    pub fn of(o: &'a Object) -> Option<Function<'a>> {
        (o.class == CLASS).then_some(Function(o))
    }

    pub fn definition_key(&self) -> &'a str {
        self.0.text(DEFINITION_KEY)
    }

    /// Its definition; none for a key the library does not know.
    pub fn definition(&self) -> Option<&'static Definition> {
        function_definitions::library().get(self.definition_key())
    }

    /// Flag `flag` as it applies: the function's own value, else its definition's. Signal
    /// isolation implies net isolation, so such a function is never net-connecting.
    pub fn flag(&self, flag: Flag) -> bool {
        if flag == Flag::NetConnecting && self.flag(Flag::SignalIsolation) {
            return false;
        }
        match self.0.get(flag.key()) {
            Some(Value::Bool(b)) => *b,
            _ => self.definition().is_some_and(|d| flag.default_of(d)),
        }
    }

    pub fn is_main(&self) -> bool {
        matches!(self.0.get(MAIN_KEY), Some(Value::Bool(true)))
    }

    pub fn representation(&self) -> Representation {
        match self.0.get(REPRESENTATION_KEY) {
            Some(Value::Int(c)) => {
                Representation::from_code(*c).unwrap_or(Representation::MultiLine)
            }
            _ => Representation::MultiLine,
        }
    }

    /// Whether this is a part definition point (FUN-048): parts without a device.
    pub fn is_part_definition(&self) -> bool {
        self.definition()
            .is_some_and(|d| d.report == ReportRole::PartDefinition)
    }

    pub fn is_logical(&self) -> bool {
        self.representation().is_logical()
    }

    /// Placed functions are components: their parent is a page.
    pub fn is_placed(&self, doc: &Document) -> bool {
        self.0
            .parent
            .and_then(|p| doc.get(p))
            .is_some_and(|p| p.class == crate::props::class::PAGE)
    }

    /// Whether only its placement can be removed, leaving an unplaced function: graphical
    /// and external functions cannot (DEV-037).
    pub fn can_unplace(&self, doc: &Document) -> bool {
        self.is_placed(doc) && self.is_logical()
    }

    /// The value of DT block `b`.
    pub fn block(&self, b: Block) -> &'a str {
        self.0.text(b.key())
    }

    /// The DT: its blocks with their signs, e.g. `=A1+K1-K3`; empty without a DT.
    pub fn device_tag(&self, syntax: &Syntax) -> String {
        syntax.format_blocks(DEVICE_BLOCKS.iter().map(|b| (*b, self.block(*b))))
    }

    /// Its device's identity (ADR-0023): the DT's identifying blocks in its category's
    /// device structure and the device identifier; describing blocks are left out, so
    /// `+A1-K1` and `+A2-K1` are one device when the location describes. Empty without a DT.
    pub fn device_key(&self, c: &Completion) -> String {
        c.structures
            .for_function(self.0)
            .key(&crate::device_tag::blocks_of(self.0), &c.syntax)
    }

    /// Number of connection points: the definition's, or the function's own for a variable
    /// count.
    pub fn point_count(&self) -> usize {
        match self.definition().and_then(Definition::point_count) {
            Some(n) => n,
            None => match self.0.get(POINT_COUNT_KEY) {
                Some(Value::Int(n)) => usize::try_from(*n).unwrap_or(0),
                _ => 0,
            },
        }
    }

    /// The definition's logic of every point (FUN-002: defaults).
    pub fn default_logic(&self) -> Vec<PointLogic> {
        let n = self.point_count();
        self.definition()
            .map(|d| d.logic(n))
            .unwrap_or_else(|| vec![PointLogic::default(); n])
    }

    /// The pairs of its connection points that are one mechanical feedthrough (CON-014), from
    /// 1: each takes one target and transfers to the other.
    pub fn feedthroughs(&self) -> Vec<(usize, usize)> {
        use crate::point_logic::PointKind;
        let logic = self.logic();
        let target = |k: usize| -> Option<usize> {
            let p = logic.get(k - 1)?;
            if p.kind != PointKind::MechanicalFeedthrough || p.targets != 1 {
                return None;
            }
            let refs = crate::point_logic::parse_refs(&p.transfer_to, false).ok()?;
            let [r] = &refs[..] else {
                return None;
            };
            if r.plug.as_deref().is_some_and(|p| !p.is_empty()) {
                return None;
            }
            (1..=logic.len()).find(|k| crate::routing::designation(self.0, *k) == r.designation)
        };
        (1..=logic.len())
            .filter_map(|k| Some((k, target(k)?)))
            .filter(|(a, b)| a < b && target(*b) == Some(*a))
            .collect()
    }

    /// Its connection points a "target tracking (PLC) to" entry names, from 1 (FUN-008):
    /// the designations of its references to this function (`"4"`, `B`; several separated
    /// by semicolons), or the entry itself as a designation when it is no valid reference.
    pub fn points_named(&self, entry: &str) -> Vec<usize> {
        let terminal = crate::terminal::is_terminal(self.0);
        let designations: Vec<String> = match crate::point_logic::parse_refs(entry, terminal) {
            Ok(refs) => refs
                .into_iter()
                .filter(|r| r.from.is_none() && r.plug.as_deref().is_none_or(str::is_empty))
                .map(|r| r.designation)
                .collect(),
            Err(_) => vec![entry.trim().to_string()],
        };
        (1..=self.point_count())
            .filter(|p| {
                self.0
                    .props
                    .get(crate::symbol::POINT_DESIGNATION, *p as u16)
                    .and_then(Value::as_text)
                    .is_some_and(|d| designations.iter().any(|x| x == d))
            })
            .collect()
    }

    /// The effective logic: the defaults with this function's overrides.
    pub fn logic(&self) -> Vec<PointLogic> {
        let mut v = self.default_logic();
        for (k, p) in v.iter_mut().enumerate() {
            for f in Field::ALL {
                if let Some(val) = self.0.props.get(override_key(f), k as u16 + 1) {
                    apply_override(p, f, val);
                }
            }
        }
        v
    }

    /// Whether parts may be entered at this function (FUN-001): at main functions, never at
    /// connections; at terminals only at main terminals; at pins (TRM-038); at a busbar's
    /// main connection point (CON-012); at part definition points (FUN-048).
    pub fn takes_parts(&self) -> bool {
        let Some(d) = self.definition() else {
            return false;
        };
        match d.report {
            ReportRole::Connection | ReportRole::Graphic => false,
            // CON-012: a busbar's parts sit at its main connection point (FUN-001 names
            // busbar points among the functions without parts; the specific CON-012 wins).
            ReportRole::BusbarConnectionPoint => self.is_main(),
            // TRM-038: freely configurable plugs carry their pins' parts on the pins.
            ReportRole::Pin => true,
            // FUN-048: a part definition point holds up to 50 parts of no device.
            ReportRole::PartDefinition => true,
            // FLU-005: a single-line terminal is a designation only.
            ReportRole::Terminal if self.representation() == Representation::SingleLine => false,
            // TRM-003, TRM-005: every main terminal heads an area and may carry parts.
            ReportRole::Terminal => crate::terminal::is_main(self.0),
            // PDAT-025: a part placement carries the part it places, though never main.
            ReportRole::Placement if crate::panel_layout::is_placement(self.0) => true,
            _ => self.is_main(),
        }
    }

    /// Properties kept on the function that its definition does not use: category
    /// properties of another kind of function (a PLC address on a coil). They are hidden,
    /// not deleted, and show again when a definition using them is chosen (FUN-002).
    pub fn hidden_properties(&self) -> Vec<&'a str> {
        let own = self
            .definition()
            .map_or(&[][..], |d| d.report.extra_properties());
        self.0
            .props
            .iter()
            .map(|(k, _, _)| k)
            .filter(|k| !own.contains(k) && ReportRole::category_property(k))
            .collect()
    }
}

/// The changes that store `logic` on function `f` as overrides of its defaults: rows equal
/// to the default are removed, the others written.
pub fn logic_changes(f: Function<'_>, logic: &[PointLogic]) -> Vec<Change> {
    let defaults = f.default_logic();
    let mut changes = Vec::new();
    for (k, (p, d)) in logic.iter().zip(&defaults).enumerate() {
        for field in Field::ALL {
            let key = override_key(field);
            let slot = k as u16 + 1;
            let value = (p.differs(d, field)).then(|| override_value(p, field));
            if f.0.props.get(key, slot) != value.as_ref() {
                changes.push(Change::SetProp {
                    id: f.0.id,
                    key: key.into(),
                    slot,
                    value,
                });
            }
        }
    }
    changes
}

/// Swap the function definition (FUN-002, FUN-004): user data stays; the connection point
/// logic becomes the new definition's unless `keep_logic`.
pub fn swap_definition(
    f: Function<'_>,
    key: &str,
    keep_logic: bool,
) -> Result<Vec<Change>, String> {
    if function_definitions::library().get(key).is_none() {
        return Err(format!("Unknown function definition {key}"));
    }
    let mut changes = vec![Change::set(f.0.id, DEFINITION_KEY, Value::Text(key.into()))];
    if !keep_logic {
        for (k, slot, _) in f.0.props.iter() {
            if k.starts_with("connection_point_logic_") {
                changes.push(Change::SetProp {
                    id: f.0.id,
                    key: k.into(),
                    slot,
                    value: None,
                });
            }
        }
    }
    Ok(changes)
}

/// A new function of definition `key` under `parent` (a page for a component, the project
/// for an unplaced function) with DT blocks `tag`. It becomes its device's main function
/// when its definition may head a device and the device has none yet.
pub fn create(
    doc: &Document,
    parent: ObjectId,
    key: &str,
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    // FLU-025, FLU-026: boxes, device connection points and PLC functions created on a fluid
    // page take their fluid definitions.
    let fluid_page = doc
        .get(parent)
        .filter(|p| p.class == crate::props::class::PAGE)
        .is_some_and(|p| crate::trade::is_fluid_page(crate::page::PageRef(p).page_type()));
    let counterpart = fluid_page
        .then(|| crate::trade::fluid_counterpart(key))
        .flatten();
    let key = counterpart.as_deref().unwrap_or(key);
    let def = function_definitions::library()
        .get(key)
        .ok_or_else(|| format!("Unknown function definition {key}"))?;
    let mut o = Object::new(CLASS);
    o.parent = Some(parent);
    o.props
        .insert_raw(DEFINITION_KEY, 0, Value::Text(key.into()));
    for (b, v) in tag {
        o.props.insert_raw(b.key(), 0, Value::Text(v.clone()));
    }
    let key = Function(&o).device_key(c);
    let has_main = !key.is_empty()
        && devices(doc, c)
            .iter()
            .any(|d| d.tag == key && d.main.is_some());
    o.props
        .insert_raw(MAIN_KEY, 0, Value::Bool(def.main && !has_main));
    // FLU-016: a fluid function takes its page's fluid trade, else fluid power (undefined).
    let page = doc
        .get(parent)
        .filter(|p| p.class == crate::props::class::PAGE)
        .map(|p| p.id);
    if let Some(t) = crate::trade::for_new(doc, Function(&o).definition_key(), page, c.online.trade)
    {
        use crate::format::Choice;
        o.props
            .insert_raw(crate::trade::KEY, 0, Value::Int(t.code()));
    }
    let id = o.id;
    Ok((id, vec![Change::Insert(o)]))
}

/// A main function's property: its device's unplaced auxiliary functions go with it
/// (DEV-065).
pub const MANAGE_AUXILIARIES_KEY: &str = "manage_unplaced_auxiliary_functions_at_the_main_function";

/// `ids` with what deleting them takes along (DEV-065): the unplaced auxiliary functions of
/// each main function among them that manages its auxiliaries.
pub fn with_managed_auxiliaries(doc: &Document, ids: &[ObjectId], c: &Completion) -> Vec<ObjectId> {
    let mut out = ids.to_vec();
    for id in ids {
        let Some(o) = doc.get(*id) else {
            continue;
        };
        let f = Function(o);
        if o.class != CLASS
            || !f.is_main()
            || !matches!(o.get(MANAGE_AUXILIARIES_KEY), Some(Value::Bool(true)))
        {
            continue;
        }
        for aux in device_of(doc, *id, c) {
            let Some(a) = doc.get(aux) else {
                continue;
            };
            if !out.contains(&aux) && !Function(a).is_main() && !Function(a).is_placed(doc) {
                out.push(aux);
            }
        }
    }
    out
}

/// The main functions among copied `objects` that manage their auxiliaries, each with the
/// unplaced auxiliary functions among `objects` of its device (DEV-065, ADR-0022), by their
/// ids as copied. A component carries geometry; an unplaced function does not.
pub fn managed_groups(objects: &[Object]) -> Vec<(ObjectId, Vec<ObjectId>)> {
    let placed = |o: &Object| o.get(crate::graphics::GEOMETRY_KEY).is_some();
    let tag = |o: &Object| crate::device_tag::blocks_of(o);
    objects
        .iter()
        .filter(|o| {
            o.class == CLASS
                && Function(o).is_main()
                && matches!(o.get(MANAGE_AUXILIARIES_KEY), Some(Value::Bool(true)))
                && !o.text(Block::Device.key()).is_empty()
        })
        .map(|main| {
            let auxiliaries = objects
                .iter()
                .filter(|a| {
                    a.class == CLASS
                        && a.id != main.id
                        && !Function(a).is_main()
                        && !placed(a)
                        && tag(a) == tag(main)
                })
                .map(|a| a.id)
                .collect();
            (main.id, auxiliaries)
        })
        .filter(|(_, a): &(ObjectId, Vec<ObjectId>)| !a.is_empty())
        .collect()
}

/// After pasting (ADR-0022): the changes giving each group's auxiliary functions the DT
/// its main function ends up with in `doc` once `derived` (the edit's own consequences) is
/// applied, so they are renamed with it (DEV-065).
pub fn follow_mains(
    doc: &Document,
    derived: &[Change],
    groups: &[(ObjectId, Vec<ObjectId>)],
) -> Vec<Change> {
    groups
        .iter()
        .filter_map(|(main, auxiliaries)| {
            let o = doc.get(*main)?;
            let blocks: Vec<(Block, String)> = crate::device_tag::blocks_of(o)
                .into_iter()
                .map(|(b, v)| {
                    let set = derived.iter().rev().find_map(|c| match c {
                        Change::SetProp {
                            id,
                            key,
                            value: Some(Value::Text(t)),
                            ..
                        } if id == main && key == b.key() => Some(t.clone()),
                        _ => None,
                    });
                    (b, set.unwrap_or(v))
                })
                .collect();
            Some(rename_device(doc, auxiliaries, &blocks))
        })
        .flatten()
        .collect()
}

/// Unplaced functions of definition `key` under `parent`, one per designation in
/// `designations` (FUN-017 New functions, from a numbering pattern), each designation its
/// first connection point's; `points` sets the count of a definition with a variable one.
/// At most the first becomes the device's main function.
pub fn generate(
    doc: &Document,
    parent: ObjectId,
    key: &str,
    tag: &[(Block, String)],
    points: Option<usize>,
    designations: &[String],
    completion: &Completion,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let mut ids = Vec::new();
    let mut changes = Vec::new();
    for (k, d) in designations.iter().enumerate() {
        let (id, mut c) = create(doc, parent, key, tag, completion)?;
        if let Some(Change::Insert(o)) = c.first_mut() {
            if k > 0 {
                o.props.insert_raw(MAIN_KEY, 0, Value::Bool(false));
            }
            if let Some(n) = points.filter(|_| {
                Function(o)
                    .definition()
                    .is_some_and(|d| d.point_count().is_none())
            }) {
                o.props.insert_raw(POINT_COUNT_KEY, 0, Value::Int(n as i64));
            }
            if !d.is_empty() {
                // TRM-023: a terminal's pattern value is its designation within the strip.
                if crate::terminal::is_terminal(o) {
                    o.props
                        .insert_raw(crate::terminal::DESIGNATION_KEY, 0, Value::Text(d.clone()));
                } else {
                    o.props
                        .insert_raw(crate::symbol::POINT_DESIGNATION, 1, Value::Text(d.clone()));
                }
            }
        }
        ids.push(id);
        changes.extend(c);
    }
    Ok((ids, changes))
}

/// The changes exchanging the DTs of the devices of functions `a` and `b` (DEV-045): every
/// function of each device takes the other's DT.
pub fn exchange_devices(
    doc: &Document,
    a: ObjectId,
    b: ObjectId,
    c: &Completion,
) -> Result<Vec<Change>, String> {
    let (da, db) = (device_of(doc, a, c), device_of(doc, b, c));
    if da.contains(&b) {
        return Err("Select functions of two devices".into());
    }
    let tag = |id: ObjectId| {
        doc.get(id)
            .map(crate::device_tag::blocks_of)
            .unwrap_or_default()
    };
    let (ta, tb) = (tag(a), tag(b));
    let mut changes = rename_device(doc, &da, &tb);
    changes.extend(rename_device(doc, &db, &ta));
    Ok(crate::cable::carry_connections(doc, changes))
}

/// The changes giving every function of `functions` the DT `blocks` (FUN-014 Rename).
pub fn rename_device(
    doc: &Document,
    functions: &[ObjectId],
    blocks: &[(Block, String)],
) -> Vec<Change> {
    functions
        .iter()
        .filter_map(|id| doc.get(*id))
        .flat_map(|o| {
            blocks
                .iter()
                .filter(|(b, v)| o.text(b.key()) != v)
                .map(|(b, v)| Change::set(o.id, b.key(), Value::Text(v.clone())))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The properties the properties dialog's table shows, per kind of function: one line
/// `kind=key,key,…` each (DEV-039).
pub const TABLE_SETTING: &str = "user.properties.function_table";
/// The scheme group of user-defined table configurations (DEV-039): each holds its keys
/// under [`TABLE_SCHEME_KEYS`]. The shipped Default stands for the per-kind configuration
/// of [`TABLE_SETTING`].
pub const TABLE_SCHEME_GROUP: &str = "properties.function_table";
/// The scheme value holding a configuration's keys, separated by `;`.
pub const TABLE_SCHEME_KEYS: &str = "keys";
/// The user setting naming the table configuration in use.
pub const TABLE_SCHEME_SETTING: &str = "user.properties.function_table_scheme";
/// The kinds' default tables.
pub const DEFAULT_TABLE: &str = "general=technical_characteristics,engraving_text,manual_cross_reference,trade,subtrade\nterminals=main_terminal,terminal_category,technical_characteristics\nplugs=plug_designation,technical_characteristics\nplc=technical_characteristics,engraving_text,trade,subtrade\nplacement=legend_item,technical_characteristics\nmounting_panel=suppress_generation_of_the_enclosure_legend,mounting_site_describing";

/// The kind of function a table configuration applies to (DEV-039: general devices,
/// terminals, plugs, PLC connection points; GED-080: part placements, mounting panels).
pub fn table_kind(f: Function<'_>) -> &'static str {
    if crate::panel_layout::is_placement(f.0) {
        return "placement";
    }
    if crate::panel_layout::is_panel(f.0) {
        return "mounting_panel";
    }
    match f.definition().map(|d| d.report) {
        Some(ReportRole::Terminal) => "terminals",
        Some(ReportRole::Pin) => "plugs",
        Some(ReportRole::PlcPoint) => "plc",
        _ => "general",
    }
}

/// The keys configured for `kind` in the setting's text; the default ones for a kind the
/// text does not name, as one stored before the kind existed.
pub fn table_keys(setting: &str, kind: &str) -> Vec<String> {
    setting
        .lines()
        .chain(DEFAULT_TABLE.lines())
        .find_map(|l| l.strip_prefix(kind)?.strip_prefix('='))
        .map(|keys| {
            keys.split(',')
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The setting's text with `kind`'s keys replaced by `keys`.
pub fn with_table_keys(setting: &str, kind: &str, keys: &[String]) -> String {
    let line = format!("{kind}={}", keys.join(","));
    let mut lines: Vec<String> = setting
        .lines()
        .filter(|l| !l.starts_with(&format!("{kind}=")))
        .map(str::to_string)
        .collect();
    lines.push(line);
    lines.sort();
    lines.join("\n")
}

/// The function text property (catalog key).
pub const FUNCTION_TEXT_KEY: &str = "function_text";

/// The functions by device identifier, of the document revision they were collected from.
#[derive(Default)]
struct ByIdentifier {
    revision: u64,
    /// None until the revision is asked a second time: a caller that edits in between would
    /// collect them for a single answer.
    functions: Option<HashMap<String, Vec<ObjectId>>>,
}

thread_local! {
    static BY_IDENTIFIER: RefCell<ByIdentifier> = RefCell::default();
}

/// The functions whose device identifier is `identifier`, in id order. Drawing a page asks
/// this for each of its components; scanning all functions each time took 0.3 s a page in a
/// project of 500 (SYS-003).
pub(crate) fn with_identifier<'a>(doc: &'a Document, identifier: &str) -> Vec<&'a Object> {
    BY_IDENTIFIER.with_borrow_mut(|by| {
        if by.revision != doc.revision() {
            *by = ByIdentifier {
                revision: doc.revision(),
                functions: None,
            };
            return doc
                .of_class(CLASS)
                .filter(|g| g.text(Block::Device.key()) == identifier)
                .collect();
        }
        let functions = by.functions.get_or_insert_with(|| {
            let mut m: HashMap<String, Vec<ObjectId>> = HashMap::new();
            for g in doc.of_class(CLASS) {
                m.entry(g.text(Block::Device.key()).to_string())
                    .or_default()
                    .push(g.id);
            }
            m
        });
        let ids = functions.get(identifier).into_iter().flatten();
        ids.filter_map(|id| doc.get(*id)).collect()
    })
}

/// The functions of the device `f` belongs to: the logical functions with its DT, placed
/// and unplaced; just `f` without a DT.
pub fn device_of(doc: &Document, f: ObjectId, c: &Completion) -> Vec<ObjectId> {
    let Some(o) = doc.get(f) else {
        return Vec::new();
    };
    let key = Function(o).device_key(c);
    // FUN-048: a part definition point is no device, whatever DT it has.
    if key.is_empty() || Function(o).is_part_definition() {
        return vec![f];
    }
    // The device identifier is part of the key: comparing it first spares building the
    // other functions' keys (measured: 50 cross-references among 10,000 functions).
    let mut out: Vec<ObjectId> = with_identifier(doc, o.text(Block::Device.key()))
        .into_iter()
        .filter(|g| {
            Function(g).is_logical()
                && !Function(g).is_part_definition()
                && Function(g).device_key(c) == key
        })
        .map(|g| g.id)
        .collect();
    if out.is_empty() {
        return vec![f];
    }
    out.sort();
    out
}

/// Transfer the function text of `from` (with its translations) onto every other function
/// of its device, overwriting theirs (DEV-046).
pub fn transfer_function_text(doc: &Document, from: ObjectId, c: &Completion) -> Vec<Change> {
    let text = doc
        .get(from)
        .and_then(|o| o.get(FUNCTION_TEXT_KEY))
        .cloned();
    device_of(doc, from, c)
        .into_iter()
        .filter(|id| *id != from)
        .filter(|id| doc.get(*id).and_then(|o| o.get(FUNCTION_TEXT_KEY)) != text.as_ref())
        .map(|id| Change::SetProp {
            id,
            key: FUNCTION_TEXT_KEY.into(),
            slot: 0,
            value: text.clone(),
        })
        .collect()
}

/// Project setting (DEV-060): an empty value of the source clears the others' when
/// synchronising a device.
pub const EMPTY_OVERWRITES_SETTING: &str = "project.devices.empty_overwrites";
/// Project setting (DEV-060): a filled value of the source fills the others' empty ones.
pub const FILLED_OVERWRITES_SETTING: &str = "project.devices.filled_overwrites";
/// Project setting (DEV-060): reports output a device's parts by their position, gaps
/// included; off, in order without gaps.
pub const PARTS_BY_POSITION_SETTING: &str = "project.devices.output_parts_by_position";
/// User setting (DEV-061): placing keeps the variant chosen last per function category.
pub const RETAIN_VARIANT_SETTING: &str = "user.devices.retain_variant";
/// User setting (DEV-061): assigning functions to a device from a macro, and updating
/// macros, also require identical connection point designations, where a macro box leaves
/// it to the user.
pub const CONSIDER_DESIGNATIONS_SETTING: &str = "user.devices.consider_designations";
/// User setting (DEV-061): copied terminals lose their manual saddle jumpers.
pub const DROP_JUMPERS_SETTING: &str = "user.devices.delete_manual_jumpers";

/// The properties a device's functions share and synchronising a device harmonises
/// (DEV-060); the function text has its own command (DEV-046).
pub const DEVICE_KEYS: [&str; 3] = [
    "engraving_text",
    "technical_characteristics",
    "object_description",
];

/// The manual saddle jumpers of a terminal (DEV-061).
pub const MANUAL_JUMPER_KEYS: [&str; 2] = [
    "manual_saddle_jumpers_internal",
    "manual_saddle_jumpers_external",
];

/// The changes synchronising the device of `from` (DEV-060): each other function takes the
/// source's device properties. A filled source value wins over a filled target value; it
/// fills an empty target only with `filled_overwrites`, and an empty source value clears a
/// filled target only with `empty_overwrites`.
pub fn synchronize_device(
    doc: &Document,
    from: ObjectId,
    c: &Completion,
    empty_overwrites: bool,
    filled_overwrites: bool,
) -> Vec<Change> {
    let Some(src) = doc.get(from) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for id in device_of(doc, from, c).into_iter().filter(|id| *id != from) {
        let Some(t) = doc.get(id) else {
            continue;
        };
        for key in DEVICE_KEYS {
            let (s, v) = (src.get(key), t.get(key));
            let value = match (s, v) {
                (None, Some(_)) if empty_overwrites => None,
                (Some(s), None) if filled_overwrites => Some(s.clone()),
                (Some(s), Some(v)) if s != v => Some(s.clone()),
                _ => continue,
            };
            out.push(Change::SetProp {
                id,
                key: key.into(),
                slot: 0,
                value,
            });
        }
    }
    out
}

/// The function category of definition `key` (DEV-061: variants are kept per category):
/// its discipline, area and category.
pub fn category_key(key: &str) -> String {
    key.split('/').take(3).collect::<Vec<_>>().join("/")
}

/// What is wrong with a device (FUN: devices without a main function are flagged but
/// handled like any other).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceProblem {
    NoMainFunction,
    SeveralMainFunctions,
}

/// A device: the logical functions with one DT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Its identity, [`Function::device_key`]: the DT less describing blocks; empty for a
    /// function without a DT, which is a device of its own.
    pub tag: String,
    pub functions: Vec<ObjectId>,
    pub main: Option<ObjectId>,
    pub problems: Vec<DeviceProblem>,
}

/// The project's devices, by DT (FUN-001), describing blocks aside (ADR-0023). Graphical and
/// external functions belong to none (DEV-038).
pub fn devices(doc: &Document, c: &Completion) -> Vec<Device> {
    let mut by_tag: std::collections::BTreeMap<String, Vec<&Object>> = Default::default();
    let mut untagged = Vec::new();
    // ADR-0089: functions of switched-off project options belong to no device shown.
    let hidden = crate::options::Hidden::of(doc);
    for o in doc.of_class(CLASS) {
        let f = Function(o);
        if !f.is_logical() || f.is_part_definition() || hidden.hides(doc, o) {
            continue;
        }
        let tag = f.device_key(c);
        if tag.is_empty() {
            untagged.push(o);
        } else {
            by_tag.entry(tag).or_default().push(o);
        }
    }
    let device = |tag: String, mut fs: Vec<&Object>| {
        fs.sort_by_key(|o| o.id);
        let mains: Vec<ObjectId> = fs
            .iter()
            .filter(|o| Function(o).is_main())
            .map(|o| o.id)
            .collect();
        // PDAT-025: part placements define a device even without a main function.
        let placed_only = fs.iter().any(|o| crate::panel_layout::is_placement(o));
        let problems = match mains.len() {
            0 if placed_only => vec![],
            0 => vec![DeviceProblem::NoMainFunction],
            1 => vec![],
            _ => vec![DeviceProblem::SeveralMainFunctions],
        };
        Device {
            tag,
            functions: fs.iter().map(|o| o.id).collect(),
            main: mains.first().copied(),
            problems,
        }
    };
    let mut out: Vec<Device> = by_tag.into_iter().map(|(t, fs)| device(t, fs)).collect();
    out.extend(untagged.into_iter().map(|o| device(String::new(), vec![o])));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
    const NO: &str = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_auxiliary_contact";
    const PLC_DI: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/plc_connection_point_di";
    const MOTOR_VAR: &str = "electrical_engineering/power_consumers_motor_heater_light/motor/motor_variable/motor_with_pe_variable";
    const PIN: &str = "electrical_engineering/terminals_and_plugs/pin/pin_2_connection_points/male_and_female_pin";

    #[test]
    fn a_device_is_found_again_after_each_edit() {
        // The answer comes from a scan, then from the functions collected, then from new ones.
        let mut doc = Document::new();
        let function = |doc: &mut Document, tag: &str| {
            let mut o = Object::new(CLASS);
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text(tag.into()));
            let id = o.id;
            doc.insert(o);
            id
        };
        let c = Completion::default();
        let a = function(&mut doc, "K1");
        let b = function(&mut doc, "K1");
        let other = function(&mut doc, "K2");
        for _ in 0..3 {
            assert_eq!(device_of(&doc, a, &c), [a, b]);
            assert_eq!(device_of(&doc, other, &c), [other]);
        }
        doc.get_mut(b)
            .unwrap()
            .props
            .insert_raw(Block::Device.key(), 0, Value::Text("K2".into()));
        for _ in 0..3 {
            assert_eq!(device_of(&doc, a, &c), [a]);
            assert_eq!(device_of(&doc, other, &c), [b, other]);
        }
        let copy = doc.clone();
        doc.remove(other);
        for _ in 0..3 {
            assert_eq!(device_of(&copy, b, &c), [b, other]);
            assert_eq!(device_of(&doc, b, &c), [b]);
        }
    }

    struct Project {
        doc: Document,
        root: ObjectId,
        page: ObjectId,
        c: Completion,
    }

    impl Project {
        fn new() -> Project {
            let mut doc = Document::new();
            let root = Object::new(crate::props::class::PROJECT);
            let root_id = root.id;
            doc.insert(root);
            let mut page = Object::new(crate::props::class::PAGE);
            page.parent = Some(root_id);
            let page_id = page.id;
            doc.insert(page);
            Project {
                doc,
                root: root_id,
                page: page_id,
                c: Completion::default(),
            }
        }

        fn apply(&mut self, changes: Vec<Change>) {
            for c in changes {
                match c {
                    Change::Insert(o) => {
                        self.doc.insert(o);
                    }
                    Change::SetProp {
                        id,
                        key,
                        slot,
                        value,
                    } => {
                        let o = self.doc.get_mut(id).unwrap();
                        match value {
                            Some(v) => o.props.insert_raw(&key, slot, v),
                            None => o.props.remove(&key, slot),
                        };
                    }
                    other => panic!("{other:?}"),
                }
            }
        }

        fn add(&mut self, placed: bool, key: &str, dt: &str) -> ObjectId {
            let parent = if placed { self.page } else { self.root };
            let tag = vec![
                (Block::LocationDesignation, "S1".to_string()),
                (Block::Device, dt.to_string()),
            ];
            let (id, c) = create(&self.doc, parent, key, &tag, &self.c).unwrap();
            self.apply(c);
            id
        }

        fn f(&self, id: ObjectId) -> Function<'_> {
            Function(self.doc.get(id).unwrap())
        }
    }

    #[test]
    fn functions_with_one_dt_form_one_device_with_one_main_function() {
        // FUN-001: contactor K1 with a coil, two placed contacts and an unplaced one.
        let mut p = Project::new();
        let coil = p.add(true, COIL, "K1");
        let c1 = p.add(true, NO, "K1");
        let c2 = p.add(true, NO, "K1");
        let c3 = p.add(false, NO, "K1");
        let other = p.add(true, COIL, "K2");
        let devices = devices(&p.doc, &p.c);
        assert_eq!(devices.len(), 2);
        let k1 = &devices[0];
        assert_eq!(k1.tag, "+S1-K1");
        assert_eq!(k1.functions.len(), 4);
        assert_eq!(k1.main, Some(coil));
        assert!(k1.problems.is_empty());
        assert_eq!(devices[1].functions, vec![other]);
        assert!(p.f(c1).is_placed(&p.doc) && p.f(c2).is_placed(&p.doc));
        assert!(
            !p.f(c3).is_placed(&p.doc),
            "unplaced functions belong to the device too"
        );
        // Parts go to the main function only.
        assert!(p.f(coil).takes_parts());
        assert!(!p.f(c1).takes_parts());
    }

    #[test]
    fn a_device_of_contacts_has_no_main_function() {
        let mut p = Project::new();
        p.add(true, NO, "K5");
        let d = &devices(&p.doc, &p.c)[0];
        assert_eq!(d.main, None);
        assert_eq!(d.problems, vec![DeviceProblem::NoMainFunction]);
        // A second coil of a device that has a main function is auxiliary.
        let mut p = Project::new();
        p.add(true, COIL, "K1");
        let second = p.add(true, COIL, "K1");
        assert!(!p.f(second).is_main());
    }

    #[test]
    fn graphical_and_external_functions_are_no_devices() {
        // DEV-037, DEV-038.
        let mut p = Project::new();
        let g = p.add(true, COIL, "K1");
        p.apply(vec![Change::set(
            g,
            REPRESENTATION_KEY,
            Value::Int(Representation::Graphical.code()),
        )]);
        assert!(devices(&p.doc, &p.c).is_empty());
        assert!(!p.f(g).can_unplace(&p.doc));
        p.apply(vec![Change::set(
            g,
            REPRESENTATION_KEY,
            Value::Int(Representation::MultiLine.code()),
        )]);
        assert_eq!(devices(&p.doc, &p.c).len(), 1, "functional again");
        assert!(p.f(g).can_unplace(&p.doc));
    }

    #[test]
    fn overrides_change_the_logic_and_a_swap_replaces_them() {
        // FUN-002, FUN-004.
        let mut p = Project::new();
        let c = p.add(true, NO, "K1");
        let mut logic = p.f(c).logic();
        assert_eq!(logic.len(), 2);
        logic[1].potential = Potential::PE;
        logic[0].internal = true;
        let changes = logic_changes(p.f(c), &logic);
        assert_eq!(changes.len(), 2, "only the changed rows are stored");
        p.apply(changes);
        assert_eq!(p.f(c).logic(), logic);
        // Setting back to the default removes the override.
        let defaults = p.f(c).default_logic();
        p.apply(logic_changes(p.f(c), &defaults));
        assert!(
            p.f(c)
                .0
                .props
                .iter()
                .all(|(k, _, _)| !k.starts_with("connection_point_logic_"))
        );

        p.apply(logic_changes(p.f(c), &logic));
        let kept = swap_definition(p.f(c), NO, true).unwrap();
        p.apply(kept);
        assert_eq!(p.f(c).logic(), logic, "keep the logic");
        let swapped = swap_definition(p.f(c), COIL, false).unwrap();
        p.apply(swapped);
        assert_eq!(p.f(c).logic(), p.f(c).default_logic());
        assert!(swap_definition(p.f(c), "nonsense", false).is_err());
    }

    #[test]
    fn properties_of_other_kinds_are_hidden_and_come_back() {
        // FUN-002 acceptance: swap from a definition with a special property to one
        // without and back; the property value reappears.
        let mut p = Project::new();
        let f = p.add(true, PLC_DI, "A1");
        p.apply(vec![
            Change::set(f, "plc_address", Value::Text("%I0.0".into())),
            Change::set(f, "function_text", Value::Text("Start".into())),
        ]);
        assert!(p.f(f).hidden_properties().is_empty());
        let c = swap_definition(p.f(f), COIL, false).unwrap();
        p.apply(c);
        assert_eq!(p.f(f).hidden_properties(), vec!["plc_address"]);
        let c = swap_definition(p.f(f), PLC_DI, false).unwrap();
        p.apply(c);
        assert!(p.f(f).hidden_properties().is_empty());
        assert_eq!(p.f(f).0.text("plc_address"), "%I0.0");
        assert_eq!(p.f(f).0.text("function_text"), "Start");
    }

    #[test]
    fn function_texts_are_transferred_across_the_device() {
        // DEV-046 acceptance: transfer from one contact of K1; all K1 functions show it.
        let mut p = Project::new();
        let coil = p.add(true, COIL, "K1");
        let c1 = p.add(true, NO, "K1");
        let c2 = p.add(false, NO, "K1");
        let other = p.add(true, COIL, "K2");
        let mut text = crate::value::MlText::default();
        text.set(crate::value::Lang::new("en"), "Pump");
        text.set(crate::value::Lang::new("de"), "Pumpe");
        p.apply(vec![Change::set(
            c1,
            FUNCTION_TEXT_KEY,
            Value::MlText(text.clone()),
        )]);
        let changes = transfer_function_text(&p.doc, c1, &p.c);
        assert_eq!(changes.len(), 2);
        p.apply(changes);
        for id in [coil, c1, c2] {
            assert_eq!(
                p.doc.get(id).unwrap().get(FUNCTION_TEXT_KEY),
                Some(&Value::MlText(text.clone()))
            );
        }
        assert_eq!(p.doc.get(other).unwrap().get(FUNCTION_TEXT_KEY), None);
        assert_eq!(device_of(&p.doc, c2, &p.c).len(), 3);
    }

    #[test]
    fn table_configurations_are_kept_per_kind() {
        // DEV-039: the table's properties per kind of function.
        // PLC points edit their address, symbolic address and channel in their tab's own
        // fields (PLC-037), so the table does not repeat them.
        assert_eq!(
            table_keys(DEFAULT_TABLE, "plc"),
            [
                "technical_characteristics",
                "engraving_text",
                "trade",
                "subtrade"
            ]
        );
        let s = with_table_keys(
            DEFAULT_TABLE,
            "general",
            &["remark_x".into(), "engraving_text".into()],
        );
        assert_eq!(table_keys(&s, "general"), ["remark_x", "engraving_text"]);
        assert_eq!(table_keys(&s, "plc"), table_keys(DEFAULT_TABLE, "plc"));
        assert_eq!(
            table_keys("general=remark_x", "placement"),
            table_keys(DEFAULT_TABLE, "placement"),
            "a text stored before the kind existed"
        );
        let mut p = Project::new();
        let di = p.add(true, PLC_DI, "A1");
        let coil = p.add(true, COIL, "K1");
        assert_eq!(table_kind(p.f(di)), "plc");
        assert_eq!(table_kind(p.f(coil)), "general");
    }

    #[test]
    fn variable_definitions_take_the_functions_count() {
        let mut p = Project::new();
        let m = p.add(false, MOTOR_VAR, "M1");
        assert_eq!(p.f(m).point_count(), 0);
        p.apply(vec![Change::set(m, POINT_COUNT_KEY, Value::Int(5))]);
        let logic = p.f(m).logic();
        assert_eq!(logic.len(), 5);
        assert_eq!(logic[4].potential, Potential::PE);
    }

    #[test]
    fn identifying_properties_and_parts_at_pins() {
        // DEV-031: the remark-like texts describe; the DT and definition identify.
        assert!(is_identifying("device_identifier"));
        assert!(is_identifying(DEFINITION_KEY));
        assert!(is_identifying("connection_point_designation"));
        assert!(!is_identifying("function_text"));
        assert!(!is_identifying("manual_cross_reference"));
        let mut p = Project::new();
        // FUN-001 names pins among the functions without parts; TRM-038, the specific
        // requirement, puts the pin parts of freely configurable plugs on the pins.
        let pin = p.add(true, PIN, "X1");
        assert!(p.f(pin).takes_parts(), "pins take their own parts");
    }

    #[test]
    fn busbars_and_splicers_carry_parts_at_their_main_function() {
        // CON-012: a busbar's parts sit at its main connection point; CON-013: of several
        // splicers in one device the main function holds the parts.
        let lib = crate::function_definitions::library();
        let of = |pred: &dyn Fn(&crate::function_definitions::Definition) -> bool| {
            lib.definitions
                .iter()
                .find(|d| !d.deprecated && pred(d))
                .unwrap()
                .key
                .clone()
        };
        let busbar = of(&|d| d.report == ReportRole::BusbarConnectionPoint);
        let splicer = of(&|d| d.key.contains("splicer"));
        let mut p = Project::new();
        let main = p.add(true, &busbar, "W1");
        let aux = p.add(true, &busbar, "W1");
        // Busbar points are auxiliary by default; one is made the main function.
        p.apply(vec![Change::set(main, MAIN_KEY, Value::Bool(true))]);
        assert!(p.f(main).takes_parts());
        assert!(!p.f(aux).takes_parts());
        let s1 = p.add(true, &splicer, "X9");
        let s2 = p.add(true, &splicer, "X9");
        p.apply(vec![
            Change::set(s1, MAIN_KEY, Value::Bool(true)),
            Change::set(s2, MAIN_KEY, Value::Bool(false)),
        ]);
        assert!(p.f(s1).takes_parts() && !p.f(s2).takes_parts());
    }

    #[test]
    fn a_numbering_pattern_generates_unplaced_functions() {
        // FUN-017 acceptance: 1a,1b,2a-8b creates 16, the first the main function.
        let mut p = Project::new();
        let names = crate::numbering_pattern::expand("1a,1b,2a-8b").unwrap();
        let tag = vec![(Block::Device, "X1".to_string())];
        let (ids, changes) = generate(&p.doc, p.root, PIN, &tag, None, &names, &p.c).unwrap();
        p.apply(changes);
        assert_eq!(ids.len(), 16);
        let d = devices(&p.doc, &p.c);
        let x1 = d.iter().find(|d| d.tag == "-X1").unwrap();
        assert_eq!(x1.functions.len(), 16);
        let mains = ids
            .iter()
            .filter(|id| Function(p.doc.get(**id).unwrap()).is_main())
            .count();
        assert!(mains <= 1);
        let first = p.doc.get(ids[0]).unwrap();
        assert_eq!(
            first.props.get(crate::symbol::POINT_DESIGNATION, 1),
            Some(&Value::Text("1a".into()))
        );
        assert!(!Function(first).is_placed(&p.doc));
        // Renaming the device renames all of them.
        let renamed = rename_device(&p.doc, &ids, &[(Block::Device, "X2".to_string())]);
        assert_eq!(renamed.len(), 16);
        p.apply(renamed);
        assert!(
            devices(&p.doc, &p.c)
                .iter()
                .any(|d| d.tag == "-X2" && d.functions.len() == 16)
        );
    }

    #[test]
    fn a_main_function_managing_its_auxiliaries_takes_them_when_deleted() {
        // DEV-065: deleting the main function deletes its device's unplaced auxiliaries
        // when it manages them; placed ones and other devices stay.
        let mut p = Project::new();
        let tag = vec![(Block::Device, "K1".to_string())];
        let (main, c) = create(&p.doc, p.page, COIL, &tag, &p.c).unwrap();
        p.apply(c);
        let (aux, c) = generate(
            &p.doc,
            p.root,
            NO,
            &tag,
            None,
            &["13".into(), "23".into()],
            &p.c,
        )
        .unwrap();
        p.apply(c);
        let (placed, c) = create(&p.doc, p.page, NO, &tag, &p.c).unwrap();
        p.apply(c);
        assert_eq!(with_managed_auxiliaries(&p.doc, &[main], &p.c), [main]);
        p.apply(vec![Change::set(
            main,
            MANAGE_AUXILIARIES_KEY,
            Value::Bool(true),
        )]);
        let mut all = with_managed_auxiliaries(&p.doc, &[main], &p.c);
        all.sort();
        let mut want = vec![main, aux[0], aux[1]];
        want.sort();
        assert_eq!(all, want);
        assert!(!all.contains(&placed));
    }

    #[test]
    fn copied_auxiliaries_follow_their_managing_main_function() {
        // DEV-065, ADR-0022: among copies, a managing main function's unplaced auxiliaries
        // are grouped with it; once the main copy's DT is settled they take it.
        let mut p = Project::new();
        let tag = vec![(Block::Device, "K1".to_string())];
        let (main, c) = create(&p.doc, p.page, COIL, &tag, &p.c).unwrap();
        p.apply(c);
        p.apply(vec![
            Change::set(main, MANAGE_AUXILIARIES_KEY, Value::Bool(true)),
            Change::set(
                main,
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(seized_geom::Shape::Point {
                    at: seized_geom::pt(0.0, 0.0),
                }),
            ),
        ]);
        let (aux, c) = generate(&p.doc, p.root, NO, &tag, None, &["13".into()], &p.c).unwrap();
        p.apply(c);
        let objects: Vec<Object> = [main, aux[0]]
            .iter()
            .map(|id| p.doc.get(*id).unwrap().clone())
            .collect();
        assert_eq!(managed_groups(&objects), [(main, vec![aux[0]])]);
        let unmanaged: Vec<Object> = objects
            .iter()
            .cloned()
            .map(|mut o| {
                o.props.remove(MANAGE_AUXILIARIES_KEY, 0);
                o
            })
            .collect();
        assert!(managed_groups(&unmanaged).is_empty());
        // The main copy ends up as K7: its auxiliary follows.
        let derived = vec![Change::set(
            main,
            Block::Device.key(),
            Value::Text("K7".into()),
        )];
        let follow = follow_mains(&p.doc, &derived, &[(main, vec![aux[0]])]);
        p.apply(follow);
        assert_eq!(p.doc.get(aux[0]).unwrap().text(Block::Device.key()), "K7");
    }

    #[test]
    fn flags_default_to_the_definition_and_signal_isolation_ends_nets() {
        // DEV-051, FUN-002: a function's flags are its definition's until it sets its own;
        // with signal isolation it is never net-connecting.
        let mut p = Project::new();
        let (a, c) = create(&p.doc, p.page, COIL, &[], &p.c).unwrap();
        p.apply(c);
        let def = Function(p.doc.get(a).unwrap()).definition().unwrap();
        let flag = |p: &Project, k| Function(p.doc.get(a).unwrap()).flag(k);
        for k in Flag::ALL {
            assert_eq!(
                flag(&p, k),
                k.default_of(def) && !(k == Flag::NetConnecting && def.signal_isolation)
            );
        }
        p.apply(vec![
            Change::set(a, Flag::Safety.key(), Value::Bool(true)),
            Change::set(a, Flag::NetConnecting.key(), Value::Bool(true)),
            Change::set(a, Flag::SignalIsolation.key(), Value::Bool(false)),
        ]);
        assert!(flag(&p, Flag::Safety));
        assert!(flag(&p, Flag::NetConnecting));
        p.apply(vec![Change::set(
            a,
            Flag::SignalIsolation.key(),
            Value::Bool(true),
        )]);
        assert!(
            !flag(&p, Flag::NetConnecting),
            "signal isolation implies net isolation"
        );
    }

    #[test]
    fn exchanging_devices_swaps_their_dts() {
        // DEV-045 acceptance: swap M1 and M2: all functions formerly -M1 become -M2 and
        // vice versa.
        let mut p = Project::new();
        let m1 = vec![(Block::Device, "M1".to_string())];
        let m2 = vec![(Block::Device, "M2".to_string())];
        let (a, c) = create(&p.doc, p.page, COIL, &m1, &p.c).unwrap();
        p.apply(c);
        let (a2, c) = create(&p.doc, p.page, NO, &m1, &p.c).unwrap();
        p.apply(c);
        let (b, c) = create(&p.doc, p.page, COIL, &m2, &p.c).unwrap();
        p.apply(c);
        let c = exchange_devices(&p.doc, a2, b, &p.c).unwrap();
        p.apply(c);
        let dt = |id| p.doc.get(id).unwrap().text(Block::Device.key()).to_string();
        assert_eq!(
            (dt(a), dt(a2), dt(b)),
            ("M2".into(), "M2".into(), "M1".into())
        );
        assert!(exchange_devices(&p.doc, a, a2, &p.c).is_err(), "one device");
    }
}

#[cfg(test)]
mod sync_tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};
    use crate::value::{Lang, MlText};

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
    const NO: &str = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_auxiliary_contact";

    #[test]
    fn synchronising_a_device_follows_the_overwrite_settings() {
        // DEV-060 acceptance: with empty-overwrites on, synchronising clears the target's
        // remark (here the object description) when the source has none.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        let c = Completion::default();
        let mut ids = Vec::new();
        for def in [COIL, NO] {
            let (id, ch) =
                create(&s.doc, root_id, def, &[(Block::Device, "K1".into())], &c).unwrap();
            s.commit_system("f", ch).unwrap();
            ids.push(id);
        }
        let (coil, contact) = (ids[0], ids[1]);
        let text = |t: &str| Value::MlText(MlText::single(Lang::new("en"), t));
        s.commit_system(
            "values",
            vec![
                Change::set(contact, "object_description", Value::Text("remark".into())),
                Change::set(coil, "engraving_text", text("Pump")),
            ],
        )
        .unwrap();
        let get = |s: &Session, id, k| s.doc.get(id).unwrap().get(k).cloned();
        // Off: the target's remark stays; filled-overwrites (on) fills its engraving text.
        let ch = synchronize_device(&s.doc, coil, &c, false, true);
        s.commit_system("sync", ch).unwrap();
        assert!(get(&s, contact, "object_description").is_some());
        assert_eq!(get(&s, contact, "engraving_text"), Some(text("Pump")));
        // On: the empty source clears it.
        let ch = synchronize_device(&s.doc, coil, &c, true, true);
        s.commit_system("sync", ch).unwrap();
        assert_eq!(get(&s, contact, "object_description"), None);
        // Filled-overwrites off: an empty target stays empty; two filled values: the source
        // wins.
        s.commit_system(
            "more",
            vec![Change::set(
                coil,
                "object_description",
                Value::Text("A".into()),
            )],
        )
        .unwrap();
        assert!(synchronize_device(&s.doc, coil, &c, false, false).is_empty());
        s.commit_system(
            "b",
            vec![Change::set(
                contact,
                "object_description",
                Value::Text("B".into()),
            )],
        )
        .unwrap();
        let ch = synchronize_device(&s.doc, coil, &c, false, false);
        s.commit_system("sync", ch).unwrap();
        assert_eq!(
            get(&s, contact, "object_description"),
            Some(Value::Text("A".into()))
        );
        assert_eq!(
            category_key(COIL),
            "electrical_engineering/coils_contacts_and_protective_circuits/coil"
        );
    }
}
