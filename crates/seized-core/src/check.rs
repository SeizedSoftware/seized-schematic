//! Check runs (T5.29, ADR-0070; spec RPT-001…005, PRJ-036): rules that find inconsistencies,
//! the schemes that switch and categorize their messages, the offline run over a scope, the
//! stored messages and the status per message class.

use std::collections::BTreeMap;

use seized_geom::Point;

use crate::command::Change;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function};
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The message classes (RPT-001), numbered in the order of the spec's data model.
pub const CLASSES: [&str; 28] = [
    "Terminals",
    "Plugs",
    "Cables",
    "PLC / bus",
    "Connections",
    "Devices",
    "Foreign languages",
    "Cross-references",
    "Interruption points",
    "2D panel layout",
    "Parts data",
    "Macro",
    "Reports",
    "Device boxes",
    "Device tag",
    "Project comparison",
    "Placeholder objects",
    "Other",
    "Fluid power",
    "Project settings",
    "3D mounting layout",
    "Topology",
    "Pre-planning",
    "Pre-planning depth",
    "Subprojects",
    "Drilling pattern",
    "Wire harness",
    "Part master data",
];

/// The class of message `number` (its first three digits), and its name.
pub fn class_of(number: u32) -> (u32, &'static str) {
    let c = number / 1000;
    let name = usize::try_from(c)
        .ok()
        .and_then(|k| k.checked_sub(1))
        .and_then(|k| CLASSES.get(k))
        .copied()
        .unwrap_or("Other");
    (c, name)
}

crate::format::choice_enum!(
    /// How serious a message is (RPT-001).
    Category {
        Error = 0 => "Error",
        Warning = 1 => "Warning",
        Note = 2 => "Note",
    }
);

crate::format::choice_enum!(
    /// When a message's check runs (RPT-004).
    CheckType {
        No = 0 => "No",
        Offline = 1 => "Offline",
        OnlineOffline = 2 => "Online / offline",
        PreventErrors = 3 => "Prevent errors",
        ModuleSpecific = 4 => "Module-specific",
    }
);

impl CheckType {
    /// Whether an offline project check runs it.
    pub fn offline(self) -> bool {
        matches!(
            self,
            CheckType::Offline | CheckType::OnlineOffline | CheckType::PreventErrors
        )
    }
}

/// What a rule found: the object concerned, its page and position, and the message's
/// arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub object: Option<ObjectId>,
    pub page: Option<ObjectId>,
    pub at: Option<Point>,
    pub args: Vec<String>,
    /// The other objects the condition involves (MCP-007: both devices sharing a tag).
    pub related: Vec<ObjectId>,
}

/// What a check runs over (RPT-005).
pub struct CheckContext<'a> {
    pub doc: &'a Document,
    pub completion: &'a Completion,
    /// The project's settings, for checks that depend on them (connection update options,
    /// PLC address schemes, distributed terminals, automatic function texts).
    pub settings: &'a crate::settings::Settings,
    /// The pages in scope; none: the whole project (which also checks unplaced functions).
    pub pages: Option<Vec<ObjectId>>,
    /// The objects in scope besides; none: all (PART-019: the parts selected).
    pub objects: Option<Vec<ObjectId>>,
}

/// A condition a module found (ADR-0070): the object concerned, the number of the message
/// that reports it and the message's arguments. Modules compute conditions; the rules
/// here give them their texts, categories and help.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub object: ObjectId,
    pub number: u32,
    pub args: Vec<String>,
    /// The other objects the condition involves (MCP-007).
    pub related: Vec<ObjectId>,
}

impl Issue {
    pub fn new<A: Into<String>>(
        object: ObjectId,
        number: u32,
        args: impl IntoIterator<Item = A>,
    ) -> Issue {
        Issue {
            object,
            number,
            args: args.into_iter().map(Into::into).collect(),
            related: Vec::new(),
        }
    }

    /// With the objects the condition is about; the one it is reported at may be among them.
    pub fn with(mut self, related: impl IntoIterator<Item = ObjectId>) -> Issue {
        for id in related {
            if id != self.object && !self.related.contains(&id) {
                self.related.push(id);
            }
        }
        self
    }
}

/// The numbers of the messages modules report as [`Issue`]s: class (RPT-001) and sequence.
pub mod numbers {
    pub const TERMINAL_POINT_TARGETS: u32 = 1001;
    pub const TERMINAL_TARGETS: u32 = 1002;
    pub const TERMINAL_POINT_DESIGNATIONS: u32 = 1003;
    pub const TERMINAL_DUPLICATE: u32 = 1004;
    pub const TERMINAL_MAIN_COUNT: u32 = 1005;
    pub const DISTRIBUTED_UNCONNECTED: u32 = 1006;
    pub const PIN_WITHOUT_DESIGNATION: u32 = 2001;
    pub const PIN_DUPLICATE: u32 = 2002;
    pub const PLUG_DEFINITIONS: u32 = 2003;
    pub const CABLE_DIAGONAL: u32 = 3001;
    pub const CABLE_MAIN_FUNCTIONS: u32 = 3002;
    pub const PLC_CPU_WITHOUT_NAME: u32 = 4001;
    pub const PLC_CPU_NAME_DOT: u32 = 4002;
    pub const PLC_CPU_NAME_SHARED: u32 = 4003;
    pub const PLC_POINT_SHARED: u32 = 4004;
    pub const PLC_CHANNEL_SHARED: u32 = 4005;
    pub const PLC_ADDRESS_TWICE: u32 = 4006;
    pub const PLC_NETWORK_MASTERS: u32 = 4007;
    pub const PLC_INPUT_RANGES_OVERLAP: u32 = 4008;
    pub const PLC_OUTPUT_RANGES_OVERLAP: u32 = 4009;
    pub const PLC_ADDRESS_OUTSIDE_CARD: u32 = 4010;
    // PLC-040, PLC-045: the export preconditions of the PLC configuration exchange.
    pub const PLC_EXPORT_NO_PROJECT: u32 = 4011;
    pub const PLC_EXPORT_UNIDENTIFIED: u32 = 4012;
    pub const PLC_EXPORT_NO_RACK: u32 = 4013;
    pub const PLC_EXPORT_NO_POSITION: u32 = 4014;
    pub const PLC_EXPORT_PORT_FIELDS: u32 = 4015;
    pub const PLC_EXPORT_LOGICAL_SPLIT: u32 = 4016;
    pub const PLC_EXPORT_NETWORK_SPLIT: u32 = 4017;
    pub const PLC_EXPORT_NO_SYMBOLIC: u32 = 4018;
    pub const PLC_EXPORT_SYMBOLIC_TWICE: u32 = 4019;
    pub const PLC_EXPORT_NO_DATA_TYPE: u32 = 4020;
    pub const PLC_EXPORT_CPU_MISSING: u32 = 4021;
    /// PLC-044: a function the last PLC data import did not find in the file.
    pub const PLC_MARKED_FOR_DELETION: u32 = 4022;
    /// PLC-040: the representations of a bus port hold different bus data.
    pub const PLC_BUS_DATA_CONFLICT: u32 = 4023;
    /// PLC-024: a point in the name or data type of a structured symbolic address.
    pub const PLC_EXPORT_UDT_POINT: u32 = 4024;
    pub const POTENTIAL_CONFLICT: u32 = 5003;
    pub const POINT_TYPE_CONFLICT: u32 = 5004;
    pub const UNKNOWN_POTENTIAL: u32 = 5005;
    pub const SIGNAL_AS_POTENTIAL: u32 = 5006;
    /// FLU-007: a bundle connection point designation without its partner, or with more.
    pub const BUNDLE_UNPAIRED: u32 = 5007;
    /// FLU-012: a further definition point with multi-line connections on one single-line
    /// connection.
    pub const MULTI_LINE_IGNORED: u32 = 5008;
    /// FLU-027: a connection between fluid ports that cannot meet (drain to control).
    pub const PORT_MISMATCH: u32 = 5009;
    /// FLU-040: a fluid connection's dimension at an end differs from the function's.
    pub const DIMENSION_MISMATCH: u32 = 5010;
    /// FLU-040: a direct connection between function points of different dimensions.
    pub const DIRECT_DIMENSION_MISMATCH: u32 = 5011;
    /// FLU-012: a multi-line connection made otherwise at a point a single-line definition
    /// point defines one for.
    pub const MULTI_LINE_CONFLICT: u32 = 5012;
    /// FLU-040: a function of a fluid definition whose trade is not fluid.
    pub const FLUID_TRADE: u32 = 19001;
    /// FLU-040: functions of one device with different fluid trades or subtrades.
    pub const MIXED_TRADES: u32 = 19002;
    /// FLU-040: a fluid function's point whose logic is not of the fluid kind.
    pub const FLUID_POINT_KIND: u32 = 19003;
    /// FLU-028: an ISO 1219-2 line ID that contradicts the line's size or kind.
    pub const LINE_ID: u32 = 19005;
    /// PRE-009: a piping or cable planning object without source or target segment.
    pub const CONNECTION_OBJECT_ENDS: u32 = 23001;
    /// PRE-032: a pipe class or substance naming no template.
    pub const UNKNOWN_PIPE_TEMPLATE: u32 = 23002;
    /// PRE-032: a part outside the object's pipe class.
    pub const PART_OUTSIDE_PIPE_CLASS: u32 = 23003;
    /// PRE-041: a segment lacking a mandatory property of a depth rule.
    pub const PRE_PLANNING_DEPTH: u32 = 23004;
    /// PRE-041: a segment of a definition marked "do not use anymore".
    pub const DEPRECATED_SEGMENT_DEFINITION: u32 = 23005;
    /// PRE-040: two PCT loops of one designation where the uniqueness level forbids it.
    pub const DUPLICATE_PCT_LOOP: u32 = 23006;
    /// PRE-040: two PCT loop functions of one designation.
    pub const DUPLICATE_PCT_LOOP_FUNCTION: u32 = 23007;
    /// NEWS-013: pumps on one piping pointing against each other.
    pub const PIPING_DIRECTION: u32 = 23008;
    /// PRE-041: a segment without a definition, or below one that may not hold it.
    pub const INVALID_SEGMENT: u32 = 23009;
    /// PRE-041: a segment definition without a name of its own.
    pub const INVALID_SEGMENT_DEFINITION: u32 = 23010;
    /// PRE-030, PRE-041: a segment lacks one its template has below it.
    pub const NESTED_SEGMENT_MISSING: u32 = 23011;
    /// PRE-030, PRE-041: a nested segment whose template the one above does not list.
    pub const NESTED_SEGMENT_SUPERFLUOUS: u32 = 23012;
    /// PRE-041: a segment's macro data are not its template's.
    pub const TEMPLATE_MACRO_DATA: u32 = 23013;
    /// PRE-041: a segment not everything planned for is placed.
    pub const DETAILED_PLANNING_INCOMPLETE: u32 = 23014;
    /// PRE-041, PRE-047: a piping starts or ends elsewhere than its planning object.
    pub const PIPING_ENDS: u32 = 23015;
    /// PRE-041, PRE-048: a connection of a piping with another pipe class.
    pub const PIPING_OTHER_CLASS: u32 = 23016;
    /// PRE-049: a definition point turns a connection round against its piping's flow.
    pub const EXCHANGED_AGAINST_FLOW: u32 = 23017;
    /// P3D-037, ADR-0123: two 3D items overlap in a layout space.
    pub const PLACEMENT_COLLISION: u32 = 24001;
    /// RTE-007, ADR-0133: a tie's or protection's bundle outside its diameter limits.
    pub const BUNDLE_DIAMETER: u32 = 24002;
    /// RTE-016, ADR-0133: an item lying in a routing range.
    pub const RANGE_INTRUSION: u32 = 24003;
    /// RTE-022, ADR-0134: a routing connection inserted in 3D with no schematic counterpart.
    pub const ROUTING_WITHOUT_SCHEMATIC: u32 = 24004;
    /// CON-014, ADR-0134: a mechanical feedthrough point without a valid counterpart.
    pub const FEEDTHROUGH_COUNTERPART: u32 = 24005;
    /// RTE-004, ADR-0241: a routed wire not fitting one of its connection points.
    pub const TERMINATION_CROSS_SECTION: u32 = 24006;
    pub const TERMINATION_CONDUCTOR_CLASS: u32 = 24007;
    pub const TERMINATION_WIRES: u32 = 24008;
    /// RTE-004, ADR-0241: a crimp or cable lug without a termination part.
    pub const TERMINATION_PART: u32 = 24009;
    /// RTE-006, ADR-0241: a connection routing found no way for.
    pub const NO_ROUTING_TRACK: u32 = 24010;
    /// CON-014: a connection's mechanical feedthrough that is not placed beside its ends,
    /// lacks a pattern point or finds no way into the network, and a connection that finds
    /// no way through its feedthroughs.
    pub const FEEDTHROUGH_NOT_PLACED: u32 = 24011;
    pub const FEEDTHROUGH_PATTERN: u32 = 24012;
    pub const FEEDTHROUGH_ENTRY: u32 = 24013;
    pub const NO_TRACK_THROUGH: u32 = 24014;
    /// P3D-042: a placement whose mounting surface the exchanged enclosure lacks.
    pub const PLACEMENT_WITHOUT_SURFACE: u32 = 24015;
    /// NEWS-013: an electrical valve or sensor on a fluid page not in pair cross-reference.
    pub const FLUID_CHARACTER: u32 = 19004;
    /// PDAT-025: a part placement's part its device's main function lacks.
    pub const PLACEMENT_PART_MISSING: u32 = 10001;
    /// GED-081: a placed device whose structure identifiers contradict its panel's.
    pub const PLACEMENT_WRONG_PANEL: u32 = 10002;
    /// Project verification (PRJ-066…068): raised by a verification, never by a check run.
    pub const VERIFY_SETTING: u32 = 16101;
    pub const VERIFY_PROPERTY: u32 = 16102;
    pub const VERIFY_STRUCTURE: u32 = 16103;
    pub const VERIFY_LAYER: u32 = 16104;
    /// PRJ-081: raised by storing a subproject back, never by a check run.
    pub const SUBPROJECT_ORIGINAL_CHANGED: u32 = 25001;
    pub const SUBPROJECT_OUTSIDE_SECTION: u32 = 25002;
    pub const SUBPROJECT_KEPT: u32 = 25003;
    /// API-002, ADR-0220: what a plugin's verification found.
    pub const PLUGIN: u32 = 18101;
}

impl CheckContext<'_> {
    /// The findings message `number` reports of `issues`, those in scope.
    fn findings_of(
        &self,
        number: u32,
        issues: impl IntoIterator<Item = Issue>,
    ) -> impl Iterator<Item = Finding> {
        issues
            .into_iter()
            .filter(move |i| i.number == number)
            .filter_map(|i| {
                let o = self.doc.get(i.object)?;
                self.in_scope(o).then(|| Finding {
                    related: i.related,
                    ..self.finding(o, i.args)
                })
            })
    }

    /// Whether object `o` lies in scope: on a page in scope, or anywhere for the project;
    /// never in a switched-off project option (ADR-0089).
    pub fn in_scope(&self, o: &Object) -> bool {
        if crate::options::Hidden::of(self.doc).hides(self.doc, o) {
            return false;
        }
        if self
            .objects
            .as_ref()
            .is_some_and(|ids| !ids.contains(&o.id))
        {
            return false;
        }
        match &self.pages {
            None => true,
            Some(pages) => crate::find::page_of(self.doc, o).is_some_and(|p| pages.contains(&p)),
        }
    }

    /// How a message names function `o`: the DT it shows, and for a terminal or a pin its
    /// designation after a colon (`-X1:3`). The terminals of a strip share their DT, so
    /// without it three unconnected terminals gave the same message three times.
    fn tag(&self, o: &Object) -> String {
        let dt = crate::device_tag::shown(self.doc, o, self.completion);
        match crate::terminal::designation(o) {
            "" => dt,
            d => format!("{dt}:{d}"),
        }
    }

    fn finding(&self, o: &Object, args: Vec<String>) -> Finding {
        Finding {
            object: Some(o.id),
            page: crate::find::page_of(self.doc, o),
            at: crate::component::insertion_point(o),
            args,
            related: Vec::new(),
        }
    }
}

/// A check (ADR-0070): one message number, its text with `{1}`… for its arguments, help,
/// defaults and the finding.
pub trait Rule: Send + Sync {
    fn number(&self) -> u32;
    /// English; rendered in the dialog language when shown (RPT-001).
    fn text(&self) -> &'static str;
    fn help(&self) -> &'static str;
    fn category(&self) -> Category;
    fn allowed(&self) -> &'static [CheckType] {
        &[
            CheckType::No,
            CheckType::Offline,
            CheckType::OnlineOffline,
            CheckType::PreventErrors,
        ]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding>;
}

/// A message's text: `text` with its arguments put in (RPT-001).
pub fn render(text: &str, args: &[String]) -> String {
    let mut out = text.to_string();
    for (k, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{}}}", k + 1), a);
    }
    out
}

/// 021001: a macro box whose type of usage does not fit where it is (MAC-003): a defining
/// box in a schematic project, or a subordinate box inside no other box.
struct MacroBoxUsage;

impl Rule for MacroBoxUsage {
    fn number(&self) -> u32 {
        21001
    }
    fn text(&self) -> &'static str {
        "Macro box {1}: {2}"
    }
    fn help(&self) -> &'static str {
        "A defining box marks a macro's original and belongs in a macro project; inserted macros are referencing. A subordinate box is nested inside another box. Set the type of usage that fits the box."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        use crate::macro_box::{self as mb, Usage};
        let schematic = !mb::is_macro_project(ctx.settings);
        ctx.doc
            .iter()
            .filter(|o| mb::is(o) && ctx.in_scope(o))
            .filter_map(|b| {
                let name = if b.text(mb::NAME_KEY).is_empty() {
                    "-".to_string()
                } else {
                    b.text(mb::NAME_KEY).to_string()
                };
                let why = match mb::usage(b) {
                    Usage::Defining if schematic => "a defining box in a schematic project",
                    Usage::Subordinate => {
                        let page = b.parent?;
                        let nested = mb::on_page(ctx.doc, page)
                            .into_iter()
                            .any(|o| o.id != b.id && mb::members(ctx.doc, o).contains(&b.id));
                        if nested {
                            return None;
                        }
                        "a subordinate box inside no other box"
                    }
                    _ => return None,
                };
                let mut f = ctx.finding(b, vec![name, why.to_string()]);
                f.at = crate::boxes::anchor(b);
                Some(f)
            })
            .collect()
    }
}

/// 015001: a device with several main functions, that is a DT given twice.
struct DuplicateDt;

impl Rule for DuplicateDt {
    fn number(&self) -> u32 {
        15001
    }
    fn text(&self) -> &'static str {
        "Device tag {1} is used by several devices"
    }
    fn help(&self) -> &'static str {
        "Two main functions carry the same device tag, so two devices share it. Give one of them another device tag, or make one an auxiliary function."
    }
    fn category(&self) -> Category {
        Category::Error
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        function::devices(ctx.doc, ctx.completion)
            .into_iter()
            .filter(|d| {
                d.problems
                    .contains(&function::DeviceProblem::SeveralMainFunctions)
            })
            .flat_map(|d| {
                // Every main function after the first is a duplicate.
                let mains: Vec<&Object> = d
                    .functions
                    .iter()
                    .filter_map(|id| ctx.doc.get(*id))
                    .filter(|o| Function(o).is_main())
                    .collect();
                let ids: Vec<ObjectId> = mains.iter().map(|o| o.id).collect();
                mains
                    .into_iter()
                    .skip(1)
                    .filter(|o| ctx.in_scope(o))
                    .map(|o| {
                        let dt = ctx.tag(o);
                        let mut f = ctx.finding(o, vec![dt]);
                        f.related = ids.iter().copied().filter(|id| *id != o.id).collect();
                        f
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

/// 015002: a device with more functions than its part's device definition (FUN-053).
struct BeyondDefinition;

impl Rule for BeyondDefinition {
    fn number(&self) -> u32 {
        15002
    }
    fn text(&self) -> &'static str {
        "Function {2} of device {1} is not in its part's device definition"
    }
    fn help(&self) -> &'static str {
        "The device has more functions than the function templates of its part provide, for example a coil drawn with more contacts than the contactor has. Delete the function, choose a part that has it, or add it to the part's device definition."
    }
    fn category(&self) -> Category {
        Category::Error
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        function::devices(ctx.doc, ctx.completion)
            .into_iter()
            .filter_map(|d| d.main)
            .flat_map(|main| crate::device_insert::exceeding(ctx.doc, main, ctx.completion))
            .filter_map(|id| ctx.doc.get(id))
            .filter(|o| ctx.in_scope(o))
            .map(|o| {
                let dt = ctx.tag(o);
                let def = Function(o)
                    .definition()
                    .map(|d| d.name().to_string())
                    .unwrap_or_default();
                ctx.finding(o, vec![dt, def])
            })
            .collect()
    }
}

/// 015003: a part of the device list used more often than allowed (FUN-022).
struct OverAllowed;

impl Rule for OverAllowed {
    fn number(&self) -> u32 {
        15003
    }
    fn text(&self) -> &'static str {
        "Part {1} is used {2} times; the device list allows {3}"
    }
    fn help(&self) -> &'static str {
        "The device list's spare quantity of this part is negative: its devices use it more often than the list allows. Raise the number allowed, or use another part."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        use crate::device_list as dl;
        dl::over_used(ctx.doc)
            .into_iter()
            .map(|o| {
                let n = o.text(dl::NUMBER_KEY);
                ctx.finding(
                    o,
                    vec![
                        n.to_string(),
                        dl::used(ctx.doc, n).to_string(),
                        dl::total_allowed(ctx.doc, n).to_string(),
                    ],
                )
            })
            .collect()
    }
}

/// 005001: a connection point of a placed component without a connection.
struct OpenPoint;

impl Rule for OpenPoint {
    fn number(&self) -> u32 {
        5001
    }
    fn text(&self) -> &'static str {
        "Connection point {2} of {1} is not connected"
    }
    fn help(&self) -> &'static str {
        "No connection reaches this connection point. Connect it, or check whether the component is placed where it belongs."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        let mut connected: std::collections::HashSet<(ObjectId, usize)> = Default::default();
        for c in crate::connection::connections(ctx.doc) {
            for e in [c.source(), c.target()].into_iter().flatten() {
                connected.insert((e.function, e.point));
            }
        }
        // CON-049: a line ending at a potential connection point comes from outside the
        // project, so it makes no connection.
        let options = crate::connection::Options::from_settings(ctx.settings);
        let fed: std::collections::BTreeSet<ObjectId> = ctx
            .doc
            .of_class(crate::potential::CLASS)
            .filter(|o| crate::potential::is_connection_point(o))
            .filter_map(|o| o.parent)
            .collect();
        for page in fed {
            for h in crate::connection::page_halves(ctx.doc, page, &options) {
                let open_end = ctx.doc.get(h.open_end);
                if open_end.is_some_and(crate::potential::is_connection_point) {
                    connected.insert((h.end.function, h.end.point));
                }
            }
        }
        let mut out = Vec::new();
        for o in ctx.doc.of_class(function::CLASS) {
            let f = Function(o);
            if !f.is_placed(ctx.doc) || !ctx.in_scope(o) {
                continue;
            }
            let on_logical = crate::find::page_of(ctx.doc, o)
                .and_then(|p| ctx.doc.get(p))
                .is_some_and(|p| crate::page::PageRef(p).page_type().is_logical());
            if !on_logical {
                continue;
            }
            for point in 1..=f.point_count() {
                if !connected.contains(&(o.id, point)) {
                    let dt = ctx.tag(o);
                    let designation = o
                        .props
                        .get(crate::symbol::POINT_DESIGNATION, point as u16)
                        .and_then(Value::as_text)
                        .filter(|d| !d.is_empty())
                        .map_or_else(|| point.to_string(), str::to_string);
                    out.push(ctx.finding(o, vec![dt, designation]));
                }
            }
        }
        out
    }
}

/// 011001: a main function that takes parts and has none.
struct NoPart;

impl Rule for NoPart {
    fn number(&self) -> u32 {
        11001
    }
    fn text(&self) -> &'static str {
        "Device {1} has no part"
    }
    fn help(&self) -> &'static str {
        "The device's main function carries no part number. Choose its part on the Parts tab of its properties, or by device selection."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        ctx.doc
            .of_class(function::CLASS)
            .filter(|o| Function(o).takes_parts() && ctx.in_scope(o))
            .filter(|o| crate::part_reference::references(ctx.doc, o.id).is_empty())
            .map(|o| {
                let dt = ctx.tag(o);
                ctx.finding(o, vec![dt])
            })
            .collect()
    }
}

/// 011002: a device with a discontinued part (PDAT-028: the check run flags them, so the
/// bill of materials navigator's filter finds them for Exchange part).
struct DiscontinuedPart;

impl Rule for DiscontinuedPart {
    fn number(&self) -> u32 {
        11002
    }
    fn text(&self) -> &'static str {
        "Device {1} uses discontinued part {2}"
    }
    fn help(&self) -> &'static str {
        "The manufacturer has withdrawn the part. Exchange it in the bill of materials navigator; a replacement part number in the part's data is offered there."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        let mut out = Vec::new();
        for o in ctx.doc.of_class(function::CLASS) {
            if !ctx.in_scope(o) {
                continue;
            }
            for r in crate::part_reference::references(ctx.doc, o.id) {
                let (n, v) = (
                    r.text(crate::part_reference::NUMBER_KEY),
                    r.text(crate::part_reference::VARIANT_KEY),
                );
                if crate::part_reference::stored(ctx.doc, n, v)
                    .is_some_and(crate::bom::discontinued)
                {
                    let dt = ctx.tag(o);
                    out.push(ctx.finding(o, vec![dt, n.to_string()]));
                }
            }
        }
        out
    }
}

/// 009001: an interruption point without its counterpart (CON-016).
struct MissingCounterpart;

impl Rule for MissingCounterpart {
    fn number(&self) -> u32 {
        9001
    }
    fn text(&self) -> &'static str {
        "Interruption point {1} has no counterpart"
    }
    fn help(&self) -> &'static str {
        "Every interruption point needs a counterpart of the same name; a connection ends at a point without one (CON-016). Place the counterpart, or rename the point."
    }
    fn category(&self) -> Category {
        Category::Error
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        crate::interruption::missing_counterparts(ctx.doc)
            .into_iter()
            .filter_map(|id| ctx.doc.get(id))
            .filter(|o| ctx.in_scope(o))
            .map(|o| {
                let name = ctx.tag(o);
                ctx.finding(o, vec![name])
            })
            .collect()
    }
}

/// 005002: connection definition points of one connection that contradict each other
/// (CON-026).
struct ContradictingDefinitionPoints;

impl Rule for ContradictingDefinitionPoints {
    fn number(&self) -> u32 {
        5002
    }
    fn text(&self) -> &'static str {
        "A connection definition point contradicts another of the same connection in {1}"
    }
    fn help(&self) -> &'static str {
        "Several connection definition points may lie on one connection. They may complement each other, but where they give different values the graphically first wins (CON-026). Make them agree or remove one."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        let options = crate::connection::Options::from_settings(ctx.settings);
        let pages: std::collections::BTreeSet<ObjectId> = match &ctx.pages {
            Some(p) => p.iter().copied().collect(),
            None => ctx.doc.of_class(class::PAGE).map(|p| p.id).collect(),
        };
        let mut out = Vec::new();
        for w in crate::connection::assembled(ctx.doc, &pages, &options) {
            let points: Vec<&Object> = w
                .definition_points
                .iter()
                .filter_map(|id| ctx.doc.get(*id))
                .collect();
            for (id, key) in crate::connection_data::contradictions(&points) {
                if let Some(o) = ctx.doc.get(id).filter(|o| ctx.in_scope(o)) {
                    let mut f = ctx.finding(o, vec![key.to_string()]);
                    f.related = points.iter().map(|p| p.id).filter(|p| *p != id).collect();
                    out.push(f);
                }
            }
        }
        out
    }
}

/// 006001: a device mixing protected and unprotected functions (DEV-064).
struct MixedProtection;

impl Rule for MixedProtection {
    fn number(&self) -> u32 {
        6001
    }
    fn text(&self) -> &'static str {
        "Device {1} mixes protected and unprotected functions"
    }
    fn help(&self) -> &'static str {
        "A device is fully protected only when all its functions are (DEV-064). Protect or release all of its functions."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        let all: Vec<ObjectId> = ctx.doc.of_class(function::CLASS).map(|o| o.id).collect();
        crate::protection::mixed_devices(ctx.doc, &all, ctx.completion)
            .into_iter()
            .filter_map(|id| ctx.doc.get(id))
            .filter(|o| ctx.in_scope(o))
            .map(|o| {
                let dt = ctx.tag(o);
                let mut f = ctx.finding(o, vec![dt]);
                f.related = function::device_of(ctx.doc, o.id, ctx.completion)
                    .into_iter()
                    .filter(|id| *id != o.id)
                    .collect();
                f
            })
            .collect()
    }
}

/// 015005: functions of one device with the same connection point designations in one
/// representation, as a paste that keeps its device tags leaves them (NUM-028).
struct DuplicateDesignation;

impl Rule for DuplicateDesignation {
    fn number(&self) -> u32 {
        15005
    }
    fn text(&self) -> &'static str {
        "Device tag {1}: connection point designation {2} is used twice"
    }
    fn help(&self) -> &'static str {
        "Two functions of one device carry the same connection point designations, so the device has the same contact twice, for example after copies were inserted without numbering (NUM-028). Number one of them, or change its designations."
    }
    fn category(&self) -> Category {
        Category::Error
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        let mut seen: std::collections::BTreeMap<(String, i64, String), ObjectId> =
            Default::default();
        let mut functions: Vec<&Object> = ctx
            .doc
            .of_class(function::CLASS)
            .filter(|o| Function(o).is_logical() && !Function(o).is_part_definition())
            // GED-087: functional placements show a device again; they are never a
            // second contact.
            .filter(|o| !crate::sequence::is_functional(o))
            .collect();
        functions.sort_by_key(|o| o.id);
        let mut out = Vec::new();
        for o in functions {
            let f = Function(o);
            let key = f.device_key(ctx.completion);
            let designation = (1..=f.point_count())
                .map(|k| {
                    o.props
                        .get(crate::symbol::POINT_DESIGNATION, k as u16)
                        .and_then(Value::as_text)
                        .unwrap_or("")
                })
                .collect::<Vec<_>>()
                .join("¦");
            if key.is_empty() || designation.chars().all(|c| c == '¦') {
                continue;
            }
            // Terminals and pins of one strip or plug are told apart by their own
            // designation; each has the same connection points (1 and 2) by nature.
            let key = format!("{key}:{}", crate::terminal::designation(o));
            let entry = (key, f.representation().code(), designation.clone());
            let first = *seen.entry(entry).or_insert(o.id);
            if first == o.id || !ctx.in_scope(o) {
                continue;
            }
            let dt = ctx.tag(o);
            let mut f = ctx.finding(o, vec![dt, designation]);
            f.related = vec![first];
            out.push(f);
        }
        out
    }
}

/// The duplicates a paste that kept its device tags made (NUM-028): duplicate main
/// functions and functions with equal DT and connection point designations among
/// `ctx.objects`, as messages, those already stored left out.
pub fn insertion_duplicates(ctx: &CheckContext<'_>) -> Vec<Change> {
    let Some(root) = ctx.doc.of_class(class::PROJECT).next().map(|p| p.id) else {
        return Vec::new();
    };
    let stored: Vec<Message> = messages(ctx.doc);
    let scheme = BTreeMap::new();
    let mut out = Vec::new();
    for rule in [&DuplicateDt as &dyn Rule, &DuplicateDesignation] {
        let s = settings_of(&scheme, rule);
        for f in rule.check(ctx) {
            if stored
                .iter()
                .any(|m| m.number == rule.number() && m.object == f.object)
            {
                continue;
            }
            out.push(Change::Insert(message(root, ctx, rule, s, &f)));
        }
    }
    out
}

/// 015004: lower-case characters where the project writes upper case (DEV-059): device
/// tags, connection designations and terminal designations.
struct LowerCase;

impl Rule for LowerCase {
    fn number(&self) -> u32 {
        15004
    }
    fn text(&self) -> &'static str {
        "{1} contains lower-case characters"
    }
    fn help(&self) -> &'static str {
        "The project converts new identifiers to upper case, but existing values are not converted (DEV-059). Correct the value, or turn the upper-case setting off."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        if !ctx.completion.dt.uppercase {
            return Vec::new();
        }
        let lower = |t: &str| t.chars().any(char::is_lowercase);
        let mut out = Vec::new();
        for o in ctx.doc.iter().filter(|o| ctx.in_scope(o)) {
            let text = if o.class == function::CLASS {
                let dt = ctx.tag(o);
                let designation = if crate::terminal::is_terminal(o) {
                    crate::terminal::designation(o)
                } else {
                    ""
                };
                if lower(&dt) {
                    dt
                } else if lower(designation) {
                    format!("{dt}:{designation}")
                } else {
                    continue;
                }
            } else if o.class == crate::connection::CLASS {
                let d = o.text(crate::connection_data::DESIGNATION_KEY);
                if !lower(d) {
                    continue;
                }
                d.to_string()
            } else {
                continue;
            };
            out.push(ctx.finding(o, vec![text]));
        }
        out
    }
}

/// 014001: an element whose device box is ambiguous, two overlapping boxes containing it
/// (EDT-022).
struct AmbiguousBox;

impl Rule for AmbiguousBox {
    fn number(&self) -> u32 {
        14001
    }
    fn text(&self) -> &'static str {
        "{1} lies in overlapping device boxes {2} and {3}; {2} is used"
    }
    fn help(&self) -> &'static str {
        "The nearest containing device box gives the element its DT, but the boxes overlap without one lying inside the other (EDT-022). Resize the boxes so that one contains the element alone, or nest them."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        let dt = |o: &Object| ctx.tag(o);
        ctx.doc
            .of_class(function::CLASS)
            .filter(|o| ctx.in_scope(o) && !crate::boxes::is_device_box(o))
            .filter_map(|o| {
                let (near, next) = crate::boxes::ambiguous_boxes(ctx.doc, o)?;
                let mut f = ctx.finding(o, vec![dt(o), dt(near), dt(next)]);
                f.related = vec![near.id, next.id];
                Some(f)
            })
            .collect()
    }
}

/// 006002: a function with a manual function text and an automatic one from a block
/// format (EDT-048).
struct ManualAndAutomaticText;

impl Rule for ManualAndAutomaticText {
    fn number(&self) -> u32 {
        6002
    }
    fn text(&self) -> &'static str {
        "{1} has a manual function text besides its automatic one"
    }
    fn help(&self) -> &'static str {
        "The function's block format gives it an automatic function text from its path, and it also carries a manual one (EDT-048). Keep one of them."
    }
    fn category(&self) -> Category {
        Category::Note
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        let texts = crate::path_text::Settings::from_settings(ctx.settings);
        ctx.doc
            .of_class(function::CLASS)
            .filter(|o| ctx.in_scope(o))
            .filter(|o| crate::path_text::manual_and_path_text(ctx.doc, o, &texts))
            .map(|o| {
                let dt = ctx.tag(o);
                ctx.finding(o, vec![dt])
            })
            .collect()
    }
}

/// 006003: a device without a main function.
struct NoMainFunction;

impl Rule for NoMainFunction {
    fn number(&self) -> u32 {
        6003
    }
    fn text(&self) -> &'static str {
        "Device {1} has no main function"
    }
    fn help(&self) -> &'static str {
        "A device's main function carries its parts and its data; this device's functions are all auxiliary. Make one of them the main function."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        function::devices(ctx.doc, ctx.completion)
            .into_iter()
            .filter(|d| {
                d.problems
                    .contains(&function::DeviceProblem::NoMainFunction)
            })
            .filter_map(|d| {
                let o = ctx.doc.get(*d.functions.first()?)?;
                let mut f = ctx.finding(o, vec![ctx.tag(o)]);
                f.related = d.functions[1..].to_vec();
                ctx.in_scope(o).then_some(f)
            })
            .collect()
    }
}

/// A message whose condition a module computes as [`Issue`]s: the issues of its number,
/// at their objects in scope.
struct Reported {
    number: u32,
    text: &'static str,
    help: &'static str,
    category: Category,
    issues: fn(&CheckContext<'_>) -> Vec<Issue>,
}

impl Rule for Reported {
    fn number(&self) -> u32 {
        self.number
    }
    fn text(&self) -> &'static str {
        self.text
    }
    fn help(&self) -> &'static str {
        self.help
    }
    fn category(&self) -> Category {
        self.category
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        ctx.findings_of(self.number, (self.issues)(ctx)).collect()
    }
}

fn terminal_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    crate::terminal::issues(ctx.doc, ctx.completion)
}

fn distributed_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let s = crate::connection::Options::from_settings(ctx.settings).distributed;
    crate::distributed::issues(ctx.doc, s)
}

fn plug_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    crate::plug::issues(ctx.doc, ctx.completion)
}

fn cable_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    crate::cable::issues(ctx.doc, ctx.completion)
}

fn plc_import_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    crate::plc_import::issues(ctx.doc, ctx.completion)
}

fn plc_exchange_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    crate::plc_exchange::issues(
        ctx.doc,
        ctx.completion,
        &crate::plc_exchange::Determination::from_settings(ctx.settings),
    )
}

fn plc_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let mut v = crate::plc::issues(ctx.doc, ctx.completion);
    v.extend(crate::plc_address::range_issues(
        ctx.doc,
        ctx.completion,
        ctx.settings,
    ));
    v
}

fn potential_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let options = crate::connection::Options::from_settings(ctx.settings);
    crate::potential::assign(ctx.doc, &options).conflicts
}

const fn reported(
    number: u32,
    text: &'static str,
    help: &'static str,
    category: Category,
    issues: fn(&CheckContext<'_>) -> Vec<Issue>,
) -> Reported {
    Reported {
        number,
        text,
        help,
        category,
        issues,
    }
}

static REPORTED: &[Reported] = &[
    reported(
        numbers::SUBPROJECT_ORIGINAL_CHANGED,
        "Subproject {1}: {2} was changed in the original after the subproject was filed off",
        "Storing the subproject back replaces this object, so what was changed here is lost (PRJ-081). Note the change before storing, or stop.",
        Category::Warning,
        raised_elsewhere,
    ),
    reported(
        numbers::SUBPROJECT_OUTSIDE_SECTION,
        "Subproject {1}: {2} is outside the working section",
        "The subproject holds an object the criteria of its working section do not cover (PRJ-081). It comes into the original as it is; correct its structure identifiers in the subproject to keep it in the section.",
        Category::Warning,
        raised_elsewhere,
    ),
    reported(
        numbers::SUBPROJECT_KEPT,
        "Subproject {1}: {2} was deleted in the subproject but holds objects of other working sections",
        "The original keeps the object, because segments outside the subproject's working section lie below it (PRJ-081). Delete or move those first.",
        Category::Warning,
        raised_elsewhere,
    ),
    reported(
        numbers::TERMINAL_POINT_TARGETS,
        "Terminal {1}: point {2} has {3} targets, at most {4}",
        "More connections reach the terminal's connection point than its function definition allows (TRM-001). Move connections to another terminal or use a terminal with more targets.",
        Category::Error,
        terminal_issues,
    ),
    reported(
        numbers::TERMINAL_TARGETS,
        "Terminal {1}: {2} targets, at most {3}",
        "A terminal carries more connections than any terminal may (TRM-001). Spread them over several terminals.",
        Category::Error,
        terminal_issues,
    ),
    reported(
        numbers::TERMINAL_POINT_DESIGNATIONS,
        "Terminal {1}: the connection points of a potential terminal need designations",
        "A terminal of more than two connection points distributes a potential; its points are told apart by their designations (TRM-009). Designate every connection point.",
        Category::Warning,
        terminal_issues,
    ),
    reported(
        numbers::TERMINAL_DUPLICATE,
        "Terminal {1} exists more than once",
        "Two terminals of one strip share a designation (TRM-003). Renumber them, or set \"Allow same designations\" where the duplicate is wanted.",
        Category::Error,
        terminal_issues,
    ),
    reported(
        numbers::TERMINAL_MAIN_COUNT,
        "Multi-level terminal {1} of {2} has {3} main terminals",
        "Each multi-level terminal has exactly one main terminal, which carries the part (TRM-007). Set the main terminal flag on one level only.",
        Category::Error,
        terminal_issues,
    ),
    reported(
        numbers::DISTRIBUTED_UNCONNECTED,
        "Distributed terminal {1} is not connected to its associated terminals",
        "Associated distributed terminals are connected automatically only with that project setting on (TRM-019). Connect them, or turn the automatic connection on.",
        Category::Warning,
        distributed_issues,
    ),
    reported(
        numbers::PIN_WITHOUT_DESIGNATION,
        "Plug {1}: a pin has no designation",
        "The designation tells a pin apart from the others of its plug, and pairs it with its counterpart (TRM-038). Enter one in the pin's properties.",
        Category::Error,
        plug_issues,
    ),
    reported(
        numbers::PIN_DUPLICATE,
        "Pin {1} exists more than once on one end of its plug",
        "Two pins on one end of a plug share a designation, so neither the counterpart nor the pin of the part can be told (TRM-038). Rename or renumber one of them.",
        Category::Error,
        plug_issues,
    ),
    reported(
        numbers::PLUG_DEFINITIONS,
        "Plug {1} has {2} plug definitions of one kind",
        "One plug definition describes each end of a plug and carries its part (TRM-038). Delete the others, or give them the device tag of their own plug.",
        Category::Error,
        plug_issues,
    ),
    reported(
        numbers::CABLE_DIAGONAL,
        "Cable definition line {1} runs diagonally",
        "A cable definition line crosses the connections it defines; a diagonal one cannot (CAB-003). Draw it horizontally or vertically.",
        Category::Warning,
        cable_issues,
    ),
    reported(
        numbers::CABLE_MAIN_FUNCTIONS,
        "Cable {1}: {2} main functions",
        "A cable has one main function; the first graphical one is used (CAB-004). Clear the main function flag of the others.",
        Category::Error,
        cable_issues,
    ),
    reported(
        numbers::PLC_CPU_WITHOUT_NAME,
        "PLC box {1}: a CPU needs a name",
        "Addresses are unique per CPU, so every CPU is named (PLC-038). Enter the CPU name in the PLC box's properties.",
        Category::Error,
        plc_issues,
    ),
    reported(
        numbers::PLC_CPU_NAME_DOT,
        "PLC box {1}: the configuration project, station and CPU name may not contain a dot",
        "The full CPU name joins its parts with dots (PLC-038). Remove the dots from its parts.",
        Category::Error,
        plc_issues,
    ),
    reported(
        numbers::PLC_CPU_NAME_SHARED,
        "CPU name {1} is used by {2} CPUs",
        "Two CPUs with one full name would share their addresses (PLC-038). Give each CPU its own name.",
        Category::Error,
        plc_issues,
    ),
    reported(
        numbers::PLC_POINT_SHARED,
        "PLC card {1}: connection point {2} is used by {3} I/O points",
        "A card's connection point belongs to one I/O point per representation (PLC-005). Designate the points differently.",
        Category::Error,
        plc_issues,
    ),
    reported(
        numbers::PLC_CHANNEL_SHARED,
        "PLC card {1}: channel {2} has {3} active I/O points",
        "Only one I/O point of a channel is active (PLC-008). Deactivate the others or give them their own channels.",
        Category::Warning,
        plc_issues,
    ),
    reported(
        numbers::PLC_ADDRESS_TWICE,
        "CPU {1}: address {2} is used {3} times",
        "An address belongs to one I/O point per CPU (PLC-001). Readdress the duplicates.",
        Category::Error,
        plc_issues,
    ),
    reported(
        numbers::PLC_NETWORK_MASTERS,
        "Logical network {1} has {2} masters",
        "A logical network has one master (PLC-038). Clear the master flag of the others.",
        Category::Error,
        plc_issues,
    ),
    reported(
        numbers::PLC_INPUT_RANGES_OVERLAP,
        "PLC cards {1} and {2}: their input address ranges overlap",
        "Each card occupies its start address plus its data length (PLC-017). Move one card's start address.",
        Category::Error,
        plc_issues,
    ),
    reported(
        numbers::PLC_OUTPUT_RANGES_OVERLAP,
        "PLC cards {1} and {2}: their output address ranges overlap",
        "Each card occupies its start address plus its data length (PLC-017). Move one card's start address.",
        Category::Error,
        plc_issues,
    ),
    reported(
        numbers::PLC_ADDRESS_OUTSIDE_CARD,
        "{1}: address {2} lies outside the range of its PLC card",
        "The address's byte lies outside its card's start address plus data length (PLC-017). Readdress the point or correct the card's range.",
        Category::Error,
        plc_issues,
    ),
    reported(
        numbers::PLC_EXPORT_NO_PROJECT,
        "PLC box of {1}: the configuration project {2} is missing",
        "Every box of an exported device carries its configuration project (PLC-040). Enter it in the box's properties.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_UNIDENTIFIED,
        "PLC card {1}: neither a PLC type designation nor a device description file",
        "The receiving tool identifies a card by one of the two (PLC-039). Select a part that has one, or enter it at the card.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_NO_RACK,
        "PLC card {1}: on no rack",
        "A module names the rack it sits on, a rack or head station fills Rack (PLC-040). Fill one of them.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_NO_POSITION,
        "PLC card {1}: on a rack without a position",
        "A module on a rack needs its position (slot/module) (PLC-040). Enter the position.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_PORT_FIELDS,
        "Bus port {1} {2}: {3} missing",
        "The bus system decides which port fields the exchange requires (PLC-045). Fill the named fields.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_LOGICAL_SPLIT,
        "Logical network {1} lies on several physical networks ({2})",
        "A logical network is part of one physical network (PLC-040). Copy the master's physical network name to the slaves.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_NETWORK_SPLIT,
        "Physical network {1} falls into {2} unconnected parts",
        "All ports of a physical network are shown and connected to each other (PLC-040). Connect the ports or correct the network name.",
        Category::Warning,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_NO_SYMBOLIC,
        "{1}: I/O point {2} has no symbolic address",
        "The symbol table pairs every exchanged point with a symbolic address unique in its CPU (PLC-040). Enter one.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_SYMBOLIC_TWICE,
        "Symbolic address {1} is used {3} times in CPU {2}",
        "A symbolic address is unique in its CPU (PLC-040). Rename all but one.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_NO_DATA_TYPE,
        "{1}: I/O point {2} has no data type",
        "Every exchanged point has a data type (PLC-040). Enter it, or fill empty data types from the points' kinds.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_CPU_MISSING,
        "PLC card {1}: CPU {2} is not in the configuration project",
        "The CPU processing a card's signals exists in its configuration project (PLC-040). Name an existing CPU or add the CPU box.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_MARKED_FOR_DELETION,
        "{1}: marked for deletion by the PLC data import",
        "The imported configuration file no longer has this device or point (PLC-044). Delete it, or clear Marked for deletion if it stays.",
        Category::Warning,
        plc_import_issues,
    ),
    reported(
        numbers::PLC_BUS_DATA_CONFLICT,
        "{1}: bus port {2} has different data in its representations ({3})",
        "The export takes the bus data of the single-line representation (PLC-040). Make the representations agree, or compress the project with \"Bus data at bus ports not in single-line representation\".",
        Category::Warning,
        plc_exchange_issues,
    ),
    reported(
        numbers::PLC_EXPORT_UDT_POINT,
        "{1}: the user-defined type of I/O point {2} contains a decimal point",
        "The decimal point separates the parts of a structured symbolic address (PLC-024). Leave it out of the type's name and data type.",
        Category::Error,
        plc_exchange_issues,
    ),
    reported(
        numbers::POTENTIAL_CONFLICT,
        "Potential {1}: definitions differ in {2} ({3})",
        "Two potential definition points of one potential give different data; the graphically first wins (CON-048). Make the definitions agree.",
        Category::Error,
        potential_issues,
    ),
    reported(
        numbers::POINT_TYPE_CONFLICT,
        "{1}: connection point {2} has potential type {3}, its potential {4} has {5}",
        "A connection point's potential type contradicts the type of the potential it is connected to, or of the point at the connection's other end (CON-048). The potential's type wins; \"undefined\" matches every type. Correct the point's or the potential's type.",
        Category::Error,
        potential_issues,
    ),
    reported(
        numbers::UNKNOWN_POTENTIAL,
        "Signal {1}: potential {2} does not exist",
        "A potential definition point gives a signal of a potential no point defines (CON-049); the project's connection defaults apply instead. Define the potential, or correct its name.",
        Category::Error,
        potential_issues,
    ),
    reported(
        numbers::SIGNAL_AS_POTENTIAL,
        "{1} is a signal and cannot be a potential",
        "A potential definition point names a signal as its potential (CON-049); the project's connection defaults apply instead. Name a potential, or leave the potential name empty for the signal to be a potential itself.",
        Category::Error,
        potential_issues,
    ),
    reported(
        numbers::BUNDLE_UNPAIRED,
        "Bundle connection point designation {1} occurs {2} times in its bundle",
        "A bundle connection point designation names one connection inside a bundle and occurs exactly twice in it: at the point where the connection enters the bundle and where it leaves (FLU-007). Enter the missing designation at the other end, or remove the extra ones.",
        Category::Error,
        bundle_issues,
    ),
    reported(
        numbers::MULTI_LINE_IGNORED,
        "Definition point of {1}: its multi-line connections are ignored",
        "Only the graphically first connection definition point with multi-line connections on a single-line connection defines them (FLU-012). Move the multi-line connections to that point, or remove them from this one.",
        Category::Warning,
        multi_line_issues,
    ),
    reported(
        numbers::PORT_MISMATCH,
        "Connection {1}: port {2} is connected to port {3}",
        "A control or drain line connects only to a port of its kind (FLU-027): the pressure / control ports of a connection's ends do not fit each other, or the port its definition point gives the connection. Correct the connection point logic, or the connection.",
        Category::Error,
        port_issues,
    ),
    reported(
        numbers::DIMENSION_MISMATCH,
        "Connection {1}: dimension {2} at {3}, which has {4}",
        "The connection dimension at an end of a fluid connection or hose line must be the dimension of the function point it connects to (FLU-040). Blanks are ignored, case is not. Correct the connection's source or target dimension, or the function's connection dimension.",
        Category::Error,
        dimension_issues,
    ),
    reported(
        numbers::DIRECT_DIMENSION_MISMATCH,
        "Direct connection {1}: dimension {2} at the source, {3} at the target",
        "A direct connection joins two function points without a line between them, as a silencer screwed into a valve (FLU-040): both must have the same connection dimension.",
        Category::Error,
        dimension_issues,
    ),
    reported(
        numbers::MULTI_LINE_CONFLICT,
        "Connection {1} differs from the multi-line connection defined at a single-line connection",
        "A connection definition point on a single-line connection defines a multi-line connection to the same connection point (FLU-012), with another target, designation or colour. Define the connection in one place: remove it here or at the definition point.",
        Category::Error,
        multi_line_conflicts,
    ),
    reported(
        numbers::FLUID_TRADE,
        "Function {1} of a fluid definition has trade {2}",
        "A function of a fluid power definition belongs to a fluid trade (FLU-040, FLU-016). Set its trade to the fluid trade it belongs to.",
        Category::Warning,
        fluid_issues,
    ),
    reported(
        numbers::MIXED_TRADES,
        "Device {1}: its fluid functions differ in trade or subtrade",
        "The fluid functions of one device belong to one trade and subtrade (FLU-040, FLU-016). Set the same trade and subtrade on all of them.",
        Category::Warning,
        fluid_issues,
    ),
    reported(
        numbers::FLUID_POINT_KIND,
        "Function {1}: connection point {2} is not a fluid point",
        "The connection points of a fluid power function are fluid points (FLU-040, FUN-007). Set the point's connection point logic to the fluid kind.",
        Category::Warning,
        fluid_issues,
    ),
    reported(
        numbers::LINE_ID,
        "Connection {1}: the line ID {2} does not fit the line {3}",
        "The technical information of an ISO 1219-2 line ID is the size of the line (FLU-028): the nominal size of a tube (2-Ø20), the outside diameter with the wall thickness or the inner diameter of a pipe (1-Ø30x5, 3-Ø10/6). Number the connection again, or correct its cross-section / diameter or its function definition.",
        Category::Warning,
        fluid_issues,
    ),
    reported(
        numbers::CONNECTION_OBJECT_ENDS,
        "Connection planning object {1} has no source or target segment",
        "A piping or cable planning object runs from a source segment to a target segment (PRE-009). Enter both, or draw its polyline from one segment box to another.",
        Category::Error,
        connection_object_issues,
    ),
    reported(
        numbers::UNKNOWN_PIPE_TEMPLATE,
        "{1} names {2} {3}, which does not exist",
        "A pipe class or substance names a template in the segment template navigator's other templates (PRE-032). Create it there, or choose an existing one.",
        Category::Error,
        pipe_template_issues,
    ),
    reported(
        numbers::PRE_PLANNING_DEPTH,
        "{1}: {2} lacks {3}",
        "A pre-planning depth rule (PRE-041) makes this property mandatory for segments of its definition: it is empty, not enabled or undefined. Enter it, or mark the segment as not checked for pre-planning depth.",
        Category::Warning,
        depth_issues,
    ),
    reported(
        numbers::INVALID_SEGMENT,
        "Segment {1}: {2}",
        "Every segment is of a segment definition of the project and lies where that definition may lie (PRE-002, PRE-006). Import the definition, or move the segment.",
        Category::Error,
        crate::segment_checks::validity,
    ),
    reported(
        numbers::INVALID_SEGMENT_DEFINITION,
        "Segment definition {1}: {2}",
        "Segments name their segment definition, so each has a name of its own (PRE-006). Rename or delete the definition.",
        Category::Error,
        crate::segment_checks::validity,
    ),
    reported(
        numbers::NESTED_SEGMENT_MISSING,
        "Segment {1}: the nested segment of template {2} is missing, which template {3} has below it",
        "The segment was generated from a segment template with subordinate templates (PRE-030). Update the segments of the template to generate what is missing.",
        Category::Warning,
        crate::segment_checks::templates,
    ),
    reported(
        numbers::NESTED_SEGMENT_SUPERFLUOUS,
        "Nested segment {1}: template {2} no longer has its template below it",
        "The segment was generated with the segment above it, whose template has changed since (PRE-030). Delete the segment, or add its template to the subordinate templates again.",
        Category::Warning,
        crate::segment_checks::templates,
    ),
    reported(
        numbers::TEMPLATE_MACRO_DATA,
        "Segment {1}: its macro data differ from those of template {2}",
        "The macro, its variant or its placeholder values were changed at the segment or at its segment template (PRE-030). Reset them to the template's, or update the segments of the template.",
        Category::Note,
        crate::segment_checks::templates,
    ),
    reported(
        numbers::DETAILED_PLANNING_INCOMPLETE,
        "Segment {1}: not yet placed: {2}",
        "Not everything planned for the segment is in the detailed planning (PRE-020). Place it, or assign it to existing functions. The delivered check run leaves this check out; switch it on in a check scheme of your own.",
        Category::Note,
        crate::segment_checks::completeness,
    ),
    reported(
        numbers::PIPING_ENDS,
        "Piping {1}: its {2} is {3}, its planning object says {4}",
        "The piping's flow starts or ends at a device planned as another segment than the source or target of the piping planning object assigned to it (PRE-009, PRE-047). Exchange the ends of one of them, or correct the course of the piping.",
        Category::Warning,
        crate::segment_checks::pipings,
    ),
    reported(
        numbers::PIPING_OTHER_CLASS,
        "Piping {1}: a connection has pipe class {2} instead of {3}",
        "A connection definition point gives connections of the piping another pipe class than its piping definition point (PRE-048). Remove it there, or start a new piping.",
        Category::Warning,
        crate::segment_checks::pipings,
    ),
    reported(
        numbers::EXCHANGED_AGAINST_FLOW,
        "{1}: a connection definition point exchanges source and target against the flow of the piping",
        "With the piping-oriented logic the connections of a piping follow its flow direction (PRE-049). Switch \"Exchange source and target\" off at the connection definition point, or exchange it at the piping definition point.",
        Category::Warning,
        exchanged_flow_issues,
    ),
    reported(
        numbers::PLACEMENT_COLLISION,
        "3D graphic of the placement {1} collides with {2}",
        "Two 3D items overlap in their layout space (P3D-037). Items mounted on one another and members of one group are not collisions; touching is not one either. Move one of them.",
        Category::Error,
        crate::collision3d::collision_issues,
    ),
    reported(
        numbers::BUNDLE_DIAMETER,
        "Bundle diameter {1} mm outside the routing accessory's range {2}…{3} mm",
        "The connections routed through a tie or protection make a bundle of the diameter of a circle with their total cross-section (RTE-007); it must lie between the accessory's minimum and maximum bundle diameter. Choose another accessory or route some connections elsewhere. Connections without an outside diameter on their part are not counted.",
        Category::Warning,
        crate::routing_aids3d::bundle_issues,
    ),
    reported(
        numbers::RANGE_INTRUSION,
        "{1} lies in a routing range",
        "No item may lie in or protrude into a routing range (RTE-016): routing goes straight through ranges and ignores what is inside. Move the item or the range.",
        Category::Error,
        crate::routing_aids3d::range_issues,
    ),
    reported(
        numbers::ROUTING_WITHOUT_SCHEMATIC,
        "Routing connection {1} - {2} has no counterpart in the schematic",
        "The connection was inserted between two connection points in a layout space (RTE-022). Draw it in the multi-line schematic, adding missing source or target devices with their part data.",
        Category::Warning,
        crate::route_control3d::inserted_issues,
    ),
    reported(
        numbers::FEEDTHROUGH_COUNTERPART,
        "{1}: mechanical feedthrough {2} has no valid counterpart",
        "A mechanical feedthrough point (CON-014) takes exactly one target and transfers to the other feedthrough point of its function, which names it back. Correct the point logic.",
        Category::Error,
        crate::route_control3d::feedthrough_issues,
    ),
    reported(
        numbers::TERMINATION_CROSS_SECTION,
        "The cross-section {1} mm² does not fit the {2} connection point {3} ({4}…{5} mm²)",
        "The connection point pattern of the device gives the cross-sections, in mm² or AWG, each connection point takes (RTE-004). Choose another wire, or correct the pattern.",
        Category::Warning,
        crate::termination3d::cross_section_issues,
    ),
    reported(
        numbers::TERMINATION_CONDUCTOR_CLASS,
        "Conductor class {1} is not permitted at the {2} connection point {3} (permitted: {4})",
        "The connection point pattern names the conductor classes a connection point takes (1 solid, 2 stranded, 5 flexible, 6 extra flexible), and the wire's part is of another one (RTE-004). Choose another wire part, or correct the pattern.",
        Category::Warning,
        crate::termination3d::conductor_class_issues,
    ),
    reported(
        numbers::TERMINATION_WIRES,
        "{1} wires at the {2} connection point {3}, which takes {4}",
        "More connections end at the connection point than its pattern allows (RTE-004). Lead some of them to another point, or correct the pattern.",
        Category::Warning,
        crate::termination3d::wires_issues,
    ),
    reported(
        numbers::TERMINATION_PART,
        "No termination part for {1} mm² at the {2} connection point {3}",
        "The connection point pattern asks for a crimp or a cable lug, but names no part for the wire's cross-section, and none in the parts database fits by its technical data: a sleeve by cross-section and sleeve length, a cable lug by its cross-section range, a crimp contact by contact type, version and plug diameter (RTE-004). Add such a part and route again.",
        Category::Warning,
        crate::termination3d::part_issues,
    ),
    reported(
        numbers::NO_ROUTING_TRACK,
        "No routing track joins the connection's ends",
        "Both ends of the connection are placed in one layout space, but the routing path network does not join them (RTE-006). Add a duct or a routing path, or route the connection freely.",
        Category::Warning,
        crate::termination3d::unrouted_issues,
    ),
    reported(
        numbers::FEEDTHROUGH_NOT_PLACED,
        "Mechanical feedthrough {1} is not placed in the layout space",
        "A connection passes this device in the multi-line schematic, and both its ends are placed in one layout space, but the device is not (CON-014). Routing leads the connection past it. Place the device there.",
        Category::Warning,
        crate::route_control3d::passage_issues,
    ),
    reported(
        numbers::FEEDTHROUGH_PATTERN,
        "Mechanical feedthrough {1} has no suitable connection point pattern: point {2} is missing",
        "Routing leads a connection through a device from one feedthrough point to the other (CON-014), and takes their places from the connection point pattern of the placed part. Add both points to the pattern.",
        Category::Warning,
        crate::route_control3d::passage_issues,
    ),
    reported(
        numbers::FEEDTHROUGH_ENTRY,
        "Mechanical feedthrough {1} has no entry point into the routing path network",
        "Nothing leads from the device's feedthrough points to a duct or routing path (CON-014). Add a duct or a routing path near it.",
        Category::Warning,
        crate::route_control3d::passage_issues,
    ),
    reported(
        numbers::NO_TRACK_THROUGH,
        "No routing track joins the connection's ends through mechanical feedthrough {1}",
        "The ends and the device the connection passes are placed in one layout space, but the routing path network does not join them (CON-014, RTE-006). Add a duct or a routing path on both sides of the device.",
        Category::Warning,
        crate::termination3d::unrouted_through_issues,
    ),
    reported(
        numbers::PLACEMENT_WITHOUT_SURFACE,
        "The 3D placement {1} has no mounting surface in the new enclosure",
        "Its enclosure was exchanged for one without the mounting surface it stood on (P3D-042). It is listed below \"Incorrectly placed\" in the layout space navigator. Move it to a mounting surface.",
        Category::Error,
        crate::exchange3d::misplaced_issues,
    ),
    reported(
        numbers::PIPING_DIRECTION,
        "{1} and {2} point against each other on one piping",
        "Pumps, compressors and fans define a piping's flow direction (PRE-049, NEWS-013). Two of them reaching each other at their outlets, or at their inlets, contradict each other. Turn one round, or take the line between them out of the piping.",
        Category::Error,
        piping_direction_issues,
    ),
    reported(
        numbers::FLUID_CHARACTER,
        "{1}: an electrical function on a fluid power page is not a pair cross-reference",
        "Valves and analog or digital sensors of the electrical trade placed on fluid power schematics show their electrical twin: their representation type is pair cross-reference (FLU-024, NEWS-013).",
        Category::Warning,
        fluid_character_issues,
    ),
    reported(
        numbers::DUPLICATE_PCT_LOOP,
        "PCT loop {1} exists more than once",
        "PCT loop designations are unique project-wide, or below each segment of the level the PCT loop settings allow duplicates at (PRE-040). Renumber one of them.",
        Category::Error,
        pct_issues,
    ),
    reported(
        numbers::DUPLICATE_PCT_LOOP_FUNCTION,
        "PCT loop function {1} exists more than once",
        "PCT loop function designations are unique project-wide unless the PCT loop settings allow identical ones (PRE-040). Renumber one of them.",
        Category::Error,
        pct_issues,
    ),
    reported(
        numbers::DEPRECATED_SEGMENT_DEFINITION,
        "Segment {1} uses segment definition {2}, which is not to be used anymore",
        "Its segment definition is marked \"do not use anymore\" (PRE-006, PRE-041). Move the segment's data to a segment of a current definition.",
        Category::Warning,
        depth_issues,
    ),
    reported(
        numbers::PART_OUTSIDE_PIPE_CLASS,
        "{1}: part {2} is not a part of pipe class {3}",
        "An object with a pipe class takes only the parts its class lists (PRE-032). Choose one of them, or add the part to the class.",
        Category::Warning,
        pipe_template_issues,
    ),
    reported(
        numbers::VERIFY_SETTING,
        "Setting {1}: {2} in the comparison project, {3} here",
        "Project verification (PRJ-066) found a project setting the settings comparison scheme compares that differs from the comparison project. Set it back, or agree on the change.",
        Category::Warning,
        raised_elsewhere,
    ),
    reported(
        numbers::PLACEMENT_PART_MISSING,
        "Device {1}: the placed part {2} is missing at the main function",
        "A part placement places a part of its device (PDAT-025). Its main function has parts, but not this one, so the bill of materials lists it in addition. Enter the part at the main function, or place one of its parts.",
        Category::Error,
        placement_issues,
    ),
    reported(
        numbers::PLACEMENT_WRONG_PANEL,
        "Device {1} does not belong to mounting panel {2}",
        "A part placement inherits the structure of the mounting panel it lies on (GED-081): a structure identifier the panel names, such as its location, must be the device's too, and so must its mounting site (describing) when the device names one. Move the placement to its own panel, or correct the device.",
        Category::Error,
        placement_issues,
    ),
    reported(
        numbers::VERIFY_PROPERTY,
        "{1} {2}: {3}",
        "Project verification (PRJ-066) found an object whose properties, as the properties comparison scheme compares them, differ from the comparison project, or an object only one of them has.",
        Category::Warning,
        raised_elsewhere,
    ),
    reported(
        numbers::VERIFY_STRUCTURE,
        "Project structure: {1}",
        "Project verification (PRJ-067) found a difference in the project structure: a structure setting or a structure identifier of the comparison project.",
        Category::Warning,
        raised_elsewhere,
    ),
    reported(
        numbers::VERIFY_LAYER,
        "Layer {1}: {2}",
        "Project verification (PRJ-067) found a layer that differs from the comparison project's, is missing, or is new.",
        Category::Warning,
        raised_elsewhere,
    ),
    reported(
        numbers::PLUGIN,
        "{1}: {2}",
        "A plug-in's verification found this (API-002). The first part names the verification; the plug-in's documentation tells what it checks.",
        Category::Warning,
        // The plug-ins run before the check does: `Run::contributed`.
        |_| Vec::new(),
    ),
];

fn piping_direction_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let options = crate::connection::Options::default();
    let against = crate::piping::flows(ctx.doc, &options).against;
    let name = |id: ObjectId| {
        ctx.doc
            .get(id)
            .map(|f| crate::device_tag::shown(ctx.doc, f, ctx.completion))
            .unwrap_or_default()
    };
    against
        .into_iter()
        .filter(|(a, _)| ctx.doc.get(*a).is_some_and(|o| ctx.in_scope(o)))
        .map(|(a, b)| Issue::new(a, numbers::PIPING_DIRECTION, [name(a), name(b)]).with([b]))
        .collect()
}

fn exchanged_flow_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let options = crate::connection::Options::from_settings(ctx.settings);
    if !options.piping_logic {
        return Vec::new();
    }
    crate::piping::exchanged_against_flow(ctx.doc, &options)
        .into_iter()
        .filter_map(|id| ctx.doc.get(id))
        .filter(|o| ctx.in_scope(o))
        .map(|o| {
            Issue::new(
                o.id,
                numbers::EXCHANGED_AGAINST_FLOW,
                [o.text(crate::piping::NAME_KEY).to_string()],
            )
        })
        .collect()
}

fn fluid_character_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    use crate::function::{Function, Representation};
    ctx.doc
        .of_class(crate::function::CLASS)
        .filter(|f| ctx.in_scope(f))
        .filter(|f| {
            let fluid_page = f
                .parent
                .and_then(|p| ctx.doc.get(p))
                .filter(|p| p.class == crate::props::class::PAGE)
                .is_some_and(|p| {
                    crate::page::PageRef(p).page_type() == crate::PageType::FluidSchematic
                });
            let key = Function(f).definition_key();
            let character = key.starts_with("electrical_engineering/")
                && ["valve", "analog_sensor", "digital_sensor"]
                    .iter()
                    .any(|c| key.split('/').nth(2).is_some_and(|x| x.contains(c)));
            fluid_page
                && character
                && crate::trade::of(f) == crate::trade::Trade::ElectricalEngineering
                && Function(f).representation() != Representation::PairCrossReference
        })
        .map(|f| {
            Issue::new(
                f.id,
                numbers::FLUID_CHARACTER,
                [crate::device_tag::shown(ctx.doc, f, ctx.completion)],
            )
        })
        .collect()
}

fn pct_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    use crate::pct;
    let n = pct::Numbering::from_settings(ctx.settings);
    [
        (false, numbers::DUPLICATE_PCT_LOOP),
        (true, numbers::DUPLICATE_PCT_LOOP_FUNCTION),
    ]
    .into_iter()
    .flat_map(|(functions, number)| {
        pct::duplicates(ctx.doc, &n, functions)
            .into_iter()
            .filter(|(o, _)| ctx.in_scope(o))
            .map(move |(o, first)| {
                Issue::new(
                    o.id,
                    number,
                    [crate::segments::full_designation(ctx.doc, o)],
                )
                .with([first])
            })
    })
    .collect()
}

fn depth_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    use crate::planning_depth as pd;
    let rules = pd::rules(&ctx.settings.text(pd::SETTING));
    let derived = crate::derived::Context::new(
        ctx.doc,
        ctx.settings,
        // Only emptiness is read: the display language does not matter.
        crate::value::DisplayFormat::new(
            crate::value::Lang::new("en"),
            crate::value::Lang::new("en"),
        ),
    );
    let registry = crate::props::PropertyRegistry::shared();
    let mut out: Vec<Issue> = pd::failures(ctx.doc, &derived, &rules)
        .into_iter()
        .filter(|(o, _, _)| ctx.in_scope(o))
        .map(|(o, r, key)| {
            let property = registry
                .get(crate::segments::CLASS, key)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| key.to_string());
            Issue::new(
                o.id,
                numbers::PRE_PLANNING_DEPTH,
                [
                    r.name.clone(),
                    crate::segments::full_designation(ctx.doc, o),
                    property,
                ],
            )
        })
        .collect();
    out.extend(
        pd::deprecated(ctx.doc)
            .into_iter()
            .filter(|o| ctx.in_scope(o))
            .map(|o| {
                Issue::new(
                    o.id,
                    numbers::DEPRECATED_SEGMENT_DEFINITION,
                    [
                        crate::segments::full_designation(ctx.doc, o),
                        o.text(crate::segments::DEFINITION_KEY).to_string(),
                    ],
                )
            }),
    );
    out
}

fn pipe_template_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    use crate::segment_template as st;
    let name = |o: &Object| {
        if o.class == crate::segments::CLASS {
            format!("Segment {}", crate::segments::full_designation(ctx.doc, o))
        } else if o.class == crate::function::CLASS {
            format!("Function {}", ctx.tag(o))
        } else {
            "The connection".into()
        }
    };
    let mut out: Vec<Issue> = st::unknown_references(ctx.doc)
        .into_iter()
        .filter(|(o, _, _)| ctx.in_scope(o))
        .map(|(o, k, n)| {
            Issue::new(
                o.id,
                numbers::UNKNOWN_PIPE_TEMPLATE,
                [name(o), k.label().to_lowercase(), n],
            )
        })
        .collect();
    out.extend(
        st::parts_outside_class(ctx.doc)
            .into_iter()
            .filter(|(o, _)| ctx.in_scope(o))
            .map(|(o, part)| {
                Issue::new(
                    o.id,
                    numbers::PART_OUTSIDE_PIPE_CLASS,
                    [name(o), part, o.text(st::PIPE_CLASS_KEY).to_string()],
                )
            }),
    );
    out
}

fn connection_object_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    crate::segment_graphics::without_ends(ctx.doc)
        .into_iter()
        .map(|o| {
            Issue::new(
                o.id,
                numbers::CONNECTION_OBJECT_ENDS,
                [crate::segments::full_designation(ctx.doc, o)],
            )
        })
        .collect()
}

fn shown(ctx: &CheckContext<'_>, id: ObjectId) -> String {
    ctx.doc
        .get(id)
        .map(|f| crate::device_tag::shown(ctx.doc, f, ctx.completion))
        .unwrap_or_default()
}

/// A connection by the tags at its ends.
fn connection_name(ctx: &CheckContext<'_>, id: ObjectId) -> String {
    ctx.doc
        .get(id)
        .and_then(crate::connection::ConnectionRef::of)
        .map(|k| {
            let end = |e: Option<crate::connection::End>| {
                e.map(|e| shown(ctx, e.function)).unwrap_or_default()
            };
            format!("{} - {}", end(k.source()), end(k.target()))
        })
        .unwrap_or_default()
}

/// The functions at the ends of a connection.
fn ends(ctx: &CheckContext<'_>, id: ObjectId) -> Vec<ObjectId> {
    ctx.doc
        .get(id)
        .and_then(crate::connection::ConnectionRef::of)
        .map(|k| [k.source(), k.target()])
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.function)
        .collect()
}

fn dimension_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    use crate::fluid_check as fc;
    let in_scope = || {
        crate::connection::connections(ctx.doc)
            .map(|k| k.0)
            .filter(|o| ctx.in_scope(o))
    };
    let name = |id: ObjectId| connection_name(ctx, id);
    let mut out: Vec<Issue> = fc::end_mismatches(ctx.doc, in_scope())
        .into_iter()
        .map(|m| {
            Issue::new(
                m.connection,
                numbers::DIMENSION_MISMATCH,
                [name(m.connection), m.line, shown(ctx, m.function), m.device],
            )
            .with([m.function])
        })
        .collect();
    out.extend(
        fc::direct_mismatches(ctx.doc, in_scope())
            .into_iter()
            .map(|(id, a, b)| {
                Issue::new(id, numbers::DIRECT_DIMENSION_MISMATCH, [name(id), a, b])
                    .with(ends(ctx, id))
            }),
    );
    out
}

fn fluid_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    use crate::fluid_check as fc;
    use crate::format::Choice;
    let functions = || {
        ctx.doc
            .of_class(crate::function::CLASS)
            .filter(|o| ctx.in_scope(o))
    };
    let mut out: Vec<Issue> = fc::non_fluid_trades(functions())
        .into_iter()
        .map(|(id, t)| {
            Issue::new(
                id,
                numbers::FLUID_TRADE,
                [shown(ctx, id), t.name().to_string()],
            )
        })
        .collect();
    out.extend(
        fc::mixed_devices(ctx.doc, ctx.completion)
            .into_iter()
            .filter(|(_, id)| ctx.doc.get(*id).is_some_and(|o| ctx.in_scope(o)))
            .map(|(tag, id)| {
                Issue::new(id, numbers::MIXED_TRADES, [tag]).with(function::device_of(
                    ctx.doc,
                    id,
                    ctx.completion,
                ))
            }),
    );
    out.extend(
        fc::non_fluid_points(functions())
            .into_iter()
            .map(|(id, p)| {
                Issue::new(
                    id,
                    numbers::FLUID_POINT_KIND,
                    [shown(ctx, id), p.to_string()],
                )
            }),
    );
    out.extend(
        crate::connection::connections(ctx.doc)
            .map(|k| k.0)
            .filter(|o| ctx.in_scope(o))
            .filter_map(|o| {
                let line = crate::line_id::contradiction(o)?;
                let id = o.text(crate::connection_data::DESIGNATION_KEY).to_string();
                Some(Issue::new(
                    o.id,
                    numbers::LINE_ID,
                    [connection_name(ctx, o.id), id, line],
                ))
            }),
    );
    out
}

fn port_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    use crate::format::Choice;
    use crate::point_logic::Port;
    let port = |e: crate::connection::End| {
        ctx.doc
            .get(e.function)
            .and_then(|f| Function(f).logic().get(e.point - 1).map(|l| l.port))
            .unwrap_or_default()
    };
    // FLU-027: control and drain lines connect only to their own kind; undefined fits all.
    // A definition point's own port must fit both ends too.
    let clash = |a: Port, b: Port| {
        a != b
            && a != Port::Undefined
            && b != Port::Undefined
            && [a, b]
                .iter()
                .any(|p| matches!(p, Port::Control | Port::Drain))
    };
    crate::connection::connections(ctx.doc)
        .filter(|k| ctx.in_scope(k.0))
        .filter_map(|k| {
            let (s, t) = (k.source()?, k.target()?);
            let own = crate::fluid_line::port_in(k.0.get(crate::fluid_line::PORT_KEY))
                .unwrap_or_default();
            let ends = (port(s), port(t));
            let (a, b) = [ends, (ends.0, own), (own, ends.1)]
                .into_iter()
                .find(|(a, b)| clash(*a, *b))?;
            Some({
                let name = |e: crate::connection::End| {
                    ctx.doc
                        .get(e.function)
                        .map(|f| crate::device_tag::shown(ctx.doc, f, ctx.completion))
                        .unwrap_or_default()
                };
                Issue::new(
                    k.0.id,
                    numbers::PORT_MISMATCH,
                    [
                        format!("{} - {}", name(s), name(t)),
                        a.name().to_string(),
                        b.name().to_string(),
                    ],
                )
                .with([s.function, t.function])
            })
        })
        .collect()
}

fn multi_line_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    crate::multi_line::defining_points(ctx.doc)
        .1
        .into_iter()
        .filter_map(|(p, k)| {
            let k = ctx.doc.get(k)?;
            let name = crate::connection::ConnectionRef::of(k)?
                .source()
                .and_then(|e| ctx.doc.get(e.function))
                .map(|f| crate::device_tag::shown(ctx.doc, f, ctx.completion))
                .unwrap_or_default();
            Some(Issue::new(p, numbers::MULTI_LINE_IGNORED, [name]).with([k.id]))
        })
        .collect()
}

fn multi_line_conflicts(ctx: &CheckContext<'_>) -> Vec<Issue> {
    crate::multi_line::conflicts(ctx.doc, ctx.completion)
        .into_iter()
        .filter_map(|(point, k)| {
            let c = crate::connection::ConnectionRef::of(ctx.doc.get(k)?)?;
            let name = |e: Option<crate::connection::End>| {
                e.and_then(|e| ctx.doc.get(e.function))
                    .map(|f| crate::device_tag::shown(ctx.doc, f, ctx.completion))
                    .unwrap_or_default()
            };
            let ends = format!("{} - {}", name(c.source()), name(c.target()));
            Some(
                Issue::new(k, numbers::MULTI_LINE_CONFLICT, [ends])
                    .with([point])
                    .with(
                        [c.source(), c.target()]
                            .into_iter()
                            .flatten()
                            .map(|e| e.function),
                    ),
            )
        })
        .collect()
}

fn bundle_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let pages: Vec<ObjectId> = match &ctx.pages {
        Some(p) => p.clone(),
        None => ctx.doc.of_class(class::PAGE).map(|p| p.id).collect(),
    };
    // Once over all pages: a bundle continued through interruption points spans several.
    crate::bundle::unpaired(ctx.doc, &pages.into_iter().collect())
        .into_iter()
        .map(|(id, d, n)| Issue::new(id, numbers::BUNDLE_UNPAIRED, [d, n.to_string()]))
        .collect()
}

fn placement_issues(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let full = |o: &Object| Function(o).device_tag(&ctx.completion.syntax);
    let mut out: Vec<Issue> = crate::panel_layout::part_conflicts(ctx.doc, ctx.completion)
        .into_iter()
        .filter_map(|(id, number)| {
            let o = ctx.doc.get(id)?;
            let dt = ctx.tag(o);
            let main = function::device_of(ctx.doc, id, ctx.completion)
                .into_iter()
                .filter(|f| ctx.doc.get(*f).is_some_and(|o| Function(o).is_main()));
            Some(Issue::new(id, numbers::PLACEMENT_PART_MISSING, [dt, number]).with(main))
        })
        .collect();
    out.extend(
        crate::panel_layout::location_conflicts(ctx.doc, ctx.completion)
            .into_iter()
            .filter_map(|(id, panel)| {
                let (o, p) = (ctx.doc.get(id)?, ctx.doc.get(panel)?);
                Some(
                    Issue::new(id, numbers::PLACEMENT_WRONG_PANEL, [full(o), full(p)])
                        .with([panel]),
                )
            }),
    );
    out
}

/// Messages raised by project verification (`crate::verification`) or by storing a
/// subproject, never by a check run.
fn raised_elsewhere(_: &CheckContext<'_>) -> Vec<Issue> {
    Vec::new()
}

/// A stored message raised outside a check run by `generator` ("Project verification"):
/// `number` of `category` with `args`, about `object` on `page` where given.
pub fn raised_message(
    root: ObjectId,
    generator: &str,
    number: u32,
    category: Category,
    args: &[String],
    object: Option<ObjectId>,
    page: Option<ObjectId>,
) -> Object {
    let mut o = Object::new(MESSAGE_CLASS);
    o.parent = Some(root);
    let p = &mut o.props;
    p.insert_raw(NUMBER_KEY, 0, Value::Int(i64::from(number)));
    p.insert_raw(CATEGORY_KEY, 0, Value::Int(category.code()));
    p.insert_raw(TYPE_KEY, 0, Value::Int(CheckType::Offline.code()));
    p.insert_raw(ARGS_KEY, 0, Value::Text(args.join("\u{1f}")));
    p.insert_raw(COMPLETED_KEY, 0, Value::Bool(false));
    p.insert_raw(GENERATOR_KEY, 0, Value::Text(generator.into()));
    if let Some(id) = object {
        p.insert_raw(OBJECT_KEY, 0, Value::Text(id.to_string()));
    }
    if let Some(id) = page {
        p.insert_raw(PAGE_KEY, 0, Value::Text(id.to_string()));
    }
    o
}

/// Every built-in rule, by number.
pub fn rules() -> &'static [&'static dyn Rule] {
    static RULES: std::sync::OnceLock<Vec<&'static dyn Rule>> = std::sync::OnceLock::new();
    RULES.get_or_init(|| {
        let mut v: Vec<&'static dyn Rule> = vec![
            &OpenPoint,
            &NoPart,
            &DiscontinuedPart,
            &DuplicateDt,
            &BeyondDefinition,
            &OverAllowed,
            &MissingCounterpart,
            &ContradictingDefinitionPoints,
            &MixedProtection,
            &LowerCase,
            &AmbiguousBox,
            &ManualAndAutomaticText,
            &NoMainFunction,
            &DuplicateDesignation,
            &MacroBoxUsage,
        ];
        v.extend(REPORTED.iter().map(|r| r as &dyn Rule));
        v.extend(crate::part_check::rules());
        v.sort_by_key(|r| r.number());
        v
    })
}

/// RPT-012: a function's property showing its message text beside it, and the flag of
/// messages about it.
pub const MESSAGE_TEXT_KEY: &str = "message_text";
pub const MESSAGES_AVAILABLE_KEY: &str = "check_run_messages_available";

/// The text of the most serious open message about object `id` (RPT-012), none without one.
pub fn message_text(doc: &Document, id: ObjectId) -> Option<String> {
    messages(doc)
        .into_iter()
        .filter(|m| m.object == Some(id) && !m.completed)
        .min_by_key(|m| m.category.code())
        .and_then(|m| rule(m.number).map(|r| render(r.text(), &m.args)))
}

pub fn rule(number: u32) -> Option<&'static dyn Rule> {
    rules().iter().copied().find(|r| r.number() == number)
}

/// The scheme group of check schemes (ADR-0070), project schemes.
pub const SCHEME_GROUP: &str = "check.schemes";
pub const SCHEME_SETTING: &str = "project.check.scheme";
pub const LIMIT_SETTING: &str = "project.check.message_limit";
/// The hard upper bound of stored messages (RPT-003).
pub const MAX_MESSAGES: usize = 10_000;

/// How a scheme sets one message: category, type of check and the trades it reports for
/// (RPT-002: the trade filter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting {
    pub category: Category,
    pub check_type: CheckType,
    /// The trades reported, a bit per [`Trade::ALL`] entry; 0: every trade.
    pub trades: u8,
}

impl Setting {
    /// Whether the setting reports messages of `t`.
    pub fn reports(&self, t: Trade) -> bool {
        self.trades == 0 || self.trades & trade_bit(t) != 0
    }
}

/// The bit of trade `t` in [`Setting::trades`].
pub fn trade_bit(t: Trade) -> u8 {
    1 << Trade::ALL.iter().position(|x| *x == t).unwrap_or(0)
}

/// The trade of object `id`: its function definition's, else general (RPT-010).
pub fn trade_of(doc: &Document, id: Option<ObjectId>) -> Trade {
    id.and_then(|id| doc.get(id))
        .filter(|f| f.class == function::CLASS)
        .map_or(Trade::General, |f| {
            Trade::of_definition(f.text(function::DEFINITION_KEY))
        })
}

/// When the delivered scheme runs the check `number`: offline. What is planned and not yet
/// placed (PRE-041) is reported once a scheme asks for it, as every project that is still
/// being planned has some.
fn default_type(number: u32) -> CheckType {
    match number {
        numbers::DETAILED_PLANNING_INCOMPLETE => CheckType::No,
        _ => CheckType::Offline,
    }
}

/// A scheme's settings of each message (ADR-0070): `number` keys with `category,type` codes;
/// a message it does not name takes its rule's defaults.
pub fn settings_of(values: &BTreeMap<String, Value>, r: &dyn Rule) -> Setting {
    let parsed = values
        .get(&format!("{:06}", r.number()))
        .and_then(Value::as_text)
        .and_then(|t| {
            let mut parts = t.split(',');
            let c = parts.next()?;
            let k = parts.next()?;
            Some(Setting {
                category: Category::from_code(c.trim().parse().ok()?),
                check_type: CheckType::from_code(k.trim().parse().ok()?),
                trades: parts
                    .next()
                    .and_then(|m| m.trim().parse().ok())
                    .unwrap_or(0),
            })
        });
    let s = parsed.unwrap_or(Setting {
        category: r.category(),
        check_type: default_type(r.number()),
        trades: 0,
    });
    // A type the rule does not allow is no check (RPT-004).
    if r.allowed().contains(&s.check_type) {
        s
    } else {
        Setting {
            check_type: CheckType::No,
            ..s
        }
    }
}

/// A scheme's value for `number`.
pub fn scheme_value(s: Setting) -> Value {
    if s.trades == 0 {
        Value::Text(format!("{},{}", s.category.code(), s.check_type.code()))
    } else {
        Value::Text(format!(
            "{},{},{}",
            s.category.code(),
            s.check_type.code(),
            s.trades
        ))
    }
}

/// The scheme set with the delivered Default: every rule with its category, run as
/// [`default_type`] says.
pub fn default_schemes() -> crate::scheme::SchemeSet {
    let values = rules()
        .iter()
        .map(|r| {
            (
                format!("{:06}", r.number()),
                scheme_value(Setting {
                    category: r.category(),
                    check_type: default_type(r.number()),
                    trades: 0,
                }),
            )
        })
        .collect();
    crate::scheme::SchemeSet::new(SCHEME_GROUP, values)
}

pub const MESSAGE_CLASS: &str = "check_message";
pub const NUMBER_KEY: &str = "check.number";
pub const CATEGORY_KEY: &str = "check.category";
pub const TYPE_KEY: &str = "check.type";
pub const OBJECT_KEY: &str = "check.object";
pub const PAGE_KEY: &str = "check.page";
pub const DT_KEY: &str = "check.device_tag";
pub const ARGS_KEY: &str = "check.arguments";
/// The other objects a message involves, by id, separated by spaces (MCP-007).
pub const RELATED_KEY: &str = "check.related";
pub const COMPLETED_KEY: &str = "check.completed";
pub const GENERATOR_KEY: &str = "check.generated_by";
pub const X_KEY: &str = "check.x";
pub const Y_KEY: &str = "check.y";

pub const STATUS_CLASS: &str = "check_status";
pub const STATUS_CLASS_KEY: &str = "check.class";
pub const STATUS_DATE_KEY: &str = "check.date";
pub const STATUS_VERSION_KEY: &str = "check.version";
pub const STATUS_SCHEME_KEY: &str = "check.scheme";
pub const STATUS_COUNTS_KEY: &str = "check.counts";
pub const STATUS_DURATION_KEY: &str = "check.duration_ms";

/// A run's request: the scheme's values and name, the message limit, when, by which program.
pub struct Run<'a> {
    pub scheme_name: &'a str,
    pub scheme: &'a BTreeMap<String, Value>,
    pub limit: usize,
    pub now: i64,
    pub version: &'a str,
    /// Milliseconds since some start, to time each class (PRJ-036); none times nothing.
    pub clock: Option<&'a dyn Fn() -> u64>,
    /// What checks outside this crate found (plug-ins', ADR-0220), reported by the rules
    /// of their numbers.
    pub contributed: &'a [Issue],
}

/// What a check run did (RPT-005): its changes, and the messages whose checks could not
/// run (a rule that failed), for the system message log.
#[derive(Debug, Default)]
pub struct Ran {
    pub changes: Vec<Change>,
    pub failed: Vec<u32>,
}

/// An offline check run (RPT-005): the previous messages removed, the offline rules of the
/// scheme run over the context's scope, the findings stored as messages up to the limit
/// (RPT-003), the status of each class recorded (PRJ-036). One step of changes. A rule that
/// fails is skipped and named in [`Ran::failed`]; the others still run.
pub fn run(ctx: &CheckContext<'_>, r: &Run<'_>) -> Result<Ran, String> {
    static PROJECT: std::sync::OnceLock<Vec<&'static dyn Rule>> = std::sync::OnceLock::new();
    let project = PROJECT.get_or_init(|| {
        rules()
            .iter()
            .copied()
            .filter(|r| class_of(r.number()).0 != crate::part_check::CLASS)
            .collect()
    });
    run_rules(ctx, r, project)
}

/// What the check `number` finds in all of `doc` with the default settings.
#[cfg(test)]
pub(crate) fn found(doc: &Document, number: u32) -> Vec<Finding> {
    let ctx = CheckContext {
        doc,
        completion: &Completion::default(),
        settings: &crate::settings::Settings::new(crate::settings::SettingsRegistry::standard()),
        pages: None,
        objects: None,
    };
    rules()
        .iter()
        .filter(|r| r.number() == number)
        .flat_map(|r| r.check(&ctx))
        .collect()
}

/// [`run`] with `rules` (PART-019: the part master data checks over a parts database, whose
/// messages it keeps under its root).
pub fn run_rules(
    ctx: &CheckContext<'_>,
    r: &Run<'_>,
    rules: &[&'static dyn Rule],
) -> Result<Ran, String> {
    let root = ctx
        .doc
        .of_class(class::PROJECT)
        .chain(ctx.doc.of_class(crate::parts::DATABASE_CLASS))
        .next()
        .ok_or("No project")?
        .id;
    // The previous messages of the scope: all, or those of the objects checked (PART-019:
    // a check of selected parts keeps the others' messages).
    let mut out: Vec<Change> = ctx
        .doc
        .of_class(MESSAGE_CLASS)
        .filter(|m| {
            ctx.objects.as_ref().is_none_or(|ids| {
                m.text(OBJECT_KEY)
                    .parse()
                    .is_ok_and(|id| ids.contains(&ObjectId(id)))
            })
        })
        .map(|o| Change::Remove(o.id))
        .collect();
    let limit = r.limit.clamp(1, MAX_MESSAGES);
    let mut stored = 0usize;
    let mut failed = Vec::new();
    // Per class: counts by category and the time taken.
    let mut status: BTreeMap<u32, ([usize; 3], u64)> = BTreeMap::new();
    for rule in rules {
        let s = settings_of(r.scheme, *rule);
        if !s.check_type.offline() {
            continue;
        }
        let started = r.clock.map(|c| c());
        let Ok(mut findings) =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rule.check(ctx)))
        else {
            failed.push(rule.number());
            continue;
        };
        findings.extend(ctx.findings_of(rule.number(), r.contributed.iter().cloned()));
        let took = match (r.clock, started) {
            (Some(c), Some(t)) => c().saturating_sub(t),
            _ => 0,
        };
        let entry = status.entry(class_of(rule.number()).0).or_default();
        entry.1 += took;
        for f in findings {
            if stored >= limit {
                break;
            }
            // RPT-002: the message's trade filter.
            if !s.reports(trade_of(ctx.doc, f.object)) {
                continue;
            }
            stored += 1;
            entry.0[s.category.code() as usize] += 1;
            out.push(Change::Insert(message(root, ctx, *rule, s, &f)));
        }
    }
    // The status of each class run.
    for (class_number, (counts, ms)) in status {
        out.extend(
            ctx.doc
                .of_class(STATUS_CLASS)
                .filter(|o| {
                    o.get(STATUS_CLASS_KEY).and_then(Value::as_int) == Some(i64::from(class_number))
                })
                .map(|o| Change::Remove(o.id)),
        );
        let mut o = Object::new(STATUS_CLASS);
        o.parent = Some(root);
        let p = &mut o.props;
        p.insert_raw(STATUS_CLASS_KEY, 0, Value::Int(i64::from(class_number)));
        p.insert_raw(STATUS_DATE_KEY, 0, Value::DateTime(r.now));
        p.insert_raw(STATUS_VERSION_KEY, 0, Value::Text(r.version.into()));
        p.insert_raw(STATUS_SCHEME_KEY, 0, Value::Text(r.scheme_name.into()));
        p.insert_raw(
            STATUS_COUNTS_KEY,
            0,
            Value::Text(format!("{},{},{}", counts[0], counts[1], counts[2])),
        );
        p.insert_raw(STATUS_DURATION_KEY, 0, Value::Int(ms as i64));
        out.push(Change::Insert(o));
    }
    Ok(Ran {
        changes: out,
        failed,
    })
}

fn message(
    root: ObjectId,
    ctx: &CheckContext<'_>,
    rule: &dyn Rule,
    s: Setting,
    f: &Finding,
) -> Object {
    let mut o = Object::new(MESSAGE_CLASS);
    o.parent = Some(root);
    let p = &mut o.props;
    p.insert_raw(NUMBER_KEY, 0, Value::Int(i64::from(rule.number())));
    p.insert_raw(CATEGORY_KEY, 0, Value::Int(s.category.code()));
    p.insert_raw(TYPE_KEY, 0, Value::Int(CheckType::Offline.code()));
    p.insert_raw(ARGS_KEY, 0, Value::Text(f.args.join("\u{1f}")));
    p.insert_raw(COMPLETED_KEY, 0, Value::Bool(false));
    p.insert_raw(GENERATOR_KEY, 0, Value::Text("Seized Schematic".into()));
    if let Some(id) = f.object {
        p.insert_raw(OBJECT_KEY, 0, Value::Text(id.to_string()));
        if let Some(obj) = ctx.doc.get(id) {
            p.insert_raw(
                DT_KEY,
                0,
                Value::Text(crate::device_tag::shown(ctx.doc, obj, ctx.completion)),
            );
        }
    }
    if let Some(page) = f.page {
        p.insert_raw(PAGE_KEY, 0, Value::Text(page.to_string()));
    }
    if !f.related.is_empty() {
        let ids: Vec<String> = f.related.iter().map(ObjectId::to_string).collect();
        p.insert_raw(RELATED_KEY, 0, Value::Text(ids.join(" ")));
    }
    if let Some(at) = f.at {
        p.insert_raw(X_KEY, 0, Value::Int(at.x.round() as i64));
        p.insert_raw(Y_KEY, 0, Value::Int(at.y.round() as i64));
    }
    o
}

/// A stored message's number, category and arguments.
pub fn message_of(o: &Object) -> (u32, Category, Vec<String>) {
    let n = o.get(NUMBER_KEY).and_then(Value::as_int).unwrap_or(0) as u32;
    let c = Category::from_code(o.get(CATEGORY_KEY).and_then(Value::as_int).unwrap_or(0));
    let args = o
        .text(ARGS_KEY)
        .split('\u{1f}')
        .map(str::to_string)
        .collect();
    (n, c, args)
}

/// A stored message's text in `translate`'s language (RPT-001): the rule's text, translated,
/// with the arguments.
pub fn text_of(o: &Object, translate: impl Fn(&str) -> String) -> String {
    let (n, _, args) = message_of(o);
    rule(n).map_or_else(String::new, |r| render(&translate(r.text()), &args))
}

/// The online checks of a project (RPT-004, RPT-006): after each edit, the findings of the
/// scheme's online/offline messages not yet stored are stored at once, in the same step as
/// the edit; an edit giving an object it touched a finding of a "prevent errors" message is
/// refused with the message, its page, device tag and position.
pub struct OnlineChecks {
    pub scheme: BTreeMap<String, Value>,
    pub completion: Completion,
    pub settings: crate::settings::Settings,
    /// The message limit (RPT-003).
    pub limit: usize,
}

impl OnlineChecks {
    fn context<'a>(&'a self, doc: &'a Document) -> CheckContext<'a> {
        CheckContext {
            doc,
            completion: &self.completion,
            settings: &self.settings,
            pages: None,
            objects: None,
        }
    }

    /// The rules the scheme sets to `t`, with their settings.
    fn of_type(&self, t: CheckType) -> Vec<(&'static dyn Rule, Setting)> {
        rules()
            .iter()
            .map(|r| (*r, settings_of(&self.scheme, *r)))
            .filter(|(_, s)| s.check_type == t)
            .collect()
    }

    /// Whether any message runs online, so that edits need checking at all.
    pub fn any(&self) -> bool {
        rules().iter().any(|r| {
            matches!(
                settings_of(&self.scheme, *r).check_type,
                CheckType::OnlineOffline | CheckType::PreventErrors
            )
        })
    }
}

/// The objects edit `applied` inserted or changed.
fn touched(applied: &[Change]) -> std::collections::BTreeSet<ObjectId> {
    applied
        .iter()
        .filter(|c| !matches!(c, Change::Remove(_)))
        .map(Change::target)
        .collect()
}

impl crate::command::Rules for OnlineChecks {
    fn derive(&self, doc: &Document, applied: &[Change]) -> Vec<Change> {
        // Online messages, and the messages themselves, raise no further checks.
        if applied.iter().all(|c| match c {
            Change::Insert(o) => o.class == MESSAGE_CLASS || o.class == STATUS_CLASS,
            other => doc
                .get(other.target())
                .is_none_or(|o| o.class == MESSAGE_CLASS || o.class == STATUS_CLASS),
        }) {
            return Vec::new();
        }
        let online = self.of_type(CheckType::OnlineOffline);
        if online.is_empty() {
            return Vec::new();
        }
        let Some(root) = doc.of_class(class::PROJECT).next().map(|p| p.id) else {
            return Vec::new();
        };
        let stored: Vec<Message> = messages(doc);
        let mut room = self
            .limit
            .clamp(1, MAX_MESSAGES)
            .saturating_sub(stored.len());
        let ctx = self.context(doc);
        let mut out = Vec::new();
        for (rule, s) in online {
            for f in rule.check(&ctx) {
                if room == 0 {
                    return out;
                }
                if !s.reports(trade_of(doc, f.object)) {
                    continue;
                }
                let known = stored
                    .iter()
                    .any(|m| m.number == rule.number() && m.args == f.args && m.object == f.object);
                if known {
                    continue;
                }
                let mut o = message(root, &ctx, rule, s, &f);
                o.props
                    .insert_raw(TYPE_KEY, 0, Value::Int(CheckType::OnlineOffline.code()));
                out.push(Change::Insert(o));
                room -= 1;
            }
        }
        out
    }

    fn check(&self, doc: &Document, applied: &[Change]) -> Result<(), String> {
        let prevent = self.of_type(CheckType::PreventErrors);
        if prevent.is_empty() {
            return Ok(());
        }
        let touched = touched(applied);
        let ctx = self.context(doc);
        for (rule, _) in prevent {
            for f in rule.check(&ctx) {
                if !f.object.is_some_and(|o| touched.contains(&o)) {
                    continue;
                }
                let text = render(rule.text(), &f.args);
                let page = f
                    .page
                    .and_then(|p| doc.get(p))
                    .map(|p| crate::page::PageRef(p).name().to_string())
                    .unwrap_or_default();
                let dt = f
                    .object
                    .and_then(|o| doc.get(o))
                    .map(|o| crate::device_tag::shown(doc, o, &self.completion))
                    .unwrap_or_default();
                let at =
                    f.at.map(|p| format!("{:.0}/{:.0}", p.x, p.y))
                        .unwrap_or_default();
                return Err(format!(
                    "{:06} {text} (page {page}, {dt}, position {at})",
                    rule.number()
                ));
            }
        }
        Ok(())
    }
}

/// Above this many stored messages the message list's Selection box does not narrow the
/// list (RPT-011).
pub const SYNC_LIMIT: usize = 1000;

/// The trade a message belongs to (RPT-010): its object's function definition's, else
/// general (messages of no object of a trade, e.g. parts data).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum Trade {
    ElectricalEngineering,
    ProcessEngineering,
    FluidPower,
    Mechanics,
    General,
}

impl Trade {
    pub const ALL: [Trade; 5] = [
        Trade::ElectricalEngineering,
        Trade::ProcessEngineering,
        Trade::FluidPower,
        Trade::Mechanics,
        Trade::General,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Trade::ElectricalEngineering => "Electrical engineering",
            Trade::ProcessEngineering => "Process engineering",
            Trade::FluidPower => "Fluid power",
            Trade::Mechanics => "Mechanics",
            Trade::General => "General",
        }
    }

    /// The trade of function definition `key` by its library folder.
    fn of_definition(key: &str) -> Trade {
        match key.split('/').next().unwrap_or("") {
            "electrical_engineering" => Trade::ElectricalEngineering,
            "process_engineering" => Trade::ProcessEngineering,
            "fluid_power" => Trade::FluidPower,
            "mechanics" => Trade::Mechanics,
            _ => Trade::General,
        }
    }
}

/// A stored message as the message list shows it (RPT-007).
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: ObjectId,
    pub number: u32,
    pub category: Category,
    pub check_type: CheckType,
    pub args: Vec<String>,
    /// The object it is about, while it exists.
    pub object: Option<ObjectId>,
    pub page: Option<ObjectId>,
    /// The other objects it involves, while they exist (MCP-007).
    pub related: Vec<ObjectId>,
    /// The device tag stored when the message was raised.
    pub dt: String,
    pub at: Option<(i64, i64)>,
    pub completed: bool,
    pub generator: String,
    pub trade: Trade,
}

impl Message {
    /// Message object `o`, stored in `doc` or answered by a check run.
    pub fn of(doc: &Document, o: &Object) -> Message {
        let (number, category, args) = message_of(o);
        let id_of = |key: &str| {
            o.text(key)
                .parse()
                .ok()
                .map(ObjectId)
                .filter(|id| doc.get(*id).is_some())
        };
        let object = id_of(OBJECT_KEY);
        let int = |key: &str| o.get(key).and_then(Value::as_int);
        Message {
            id: o.id,
            number,
            category,
            check_type: CheckType::from_code(int(TYPE_KEY).unwrap_or(0)),
            args,
            object,
            page: id_of(PAGE_KEY),
            related: o
                .text(RELATED_KEY)
                .split_whitespace()
                .filter_map(|t| t.parse().ok().map(ObjectId))
                .filter(|id| doc.get(*id).is_some())
                .collect(),
            dt: o.text(DT_KEY).to_string(),
            at: int(X_KEY).zip(int(Y_KEY)),
            completed: matches!(o.get(COMPLETED_KEY), Some(Value::Bool(true))),
            generator: o.text(GENERATOR_KEY).to_string(),
            trade: trade_of(doc, object),
        }
    }
}

/// The project's stored messages, in the order they were raised (RPT-007).
pub fn messages(doc: &Document) -> Vec<Message> {
    doc.of_class(MESSAGE_CLASS)
        .map(|o| Message::of(doc, o))
        .collect()
}

/// The message filter (RPT-010): classes, trades and categories hidden, and whether
/// completed messages show. Remembered by the user; applied only while active.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct MessageFilter {
    pub hidden_classes: Vec<u32>,
    pub hidden_trades: Vec<Trade>,
    /// By category code: errors, warnings, notes.
    pub hidden_categories: Vec<i64>,
    pub show_completed: bool,
}

impl MessageFilter {
    pub fn passes(&self, m: &Message) -> bool {
        !self.hidden_classes.contains(&class_of(m.number).0)
            && !self.hidden_trades.contains(&m.trade)
            && !self.hidden_categories.contains(&m.category.code())
            && (self.show_completed || !m.completed)
    }
}

/// The changes flagging messages `ids` completed or not (RPT-009).
pub fn set_completed(ids: &[ObjectId], completed: bool) -> Vec<Change> {
    ids.iter()
        .map(|id| Change::set(*id, COMPLETED_KEY, Value::Bool(completed)))
        .collect()
}

/// Check only completed messages (RPT-009): each completed message's rule runs again over
/// the whole project; a message whose finding (same object and arguments) is gone is
/// removed, every other message stays as it is. Settings and scope are ignored.
pub fn check_only_completed(ctx: &CheckContext<'_>) -> Vec<Change> {
    let whole = CheckContext {
        doc: ctx.doc,
        completion: ctx.completion,
        settings: ctx.settings,
        pages: None,
        objects: None,
    };
    let completed: Vec<Message> = messages(ctx.doc)
        .into_iter()
        .filter(|m| m.completed)
        .collect();
    let mut findings: BTreeMap<u32, Vec<Finding>> = BTreeMap::new();
    let mut out = Vec::new();
    for m in completed {
        let Some(r) = rule(m.number) else {
            continue;
        };
        let found = findings.entry(m.number).or_insert_with(|| r.check(&whole));
        let still = found
            .iter()
            .any(|f| f.args == m.args && (m.object.is_none() || f.object == m.object));
        if !still {
            out.push(Change::Remove(m.id));
        }
    }
    out
}

/// The pages a check of `selection` covers (RPT-005): the selected pages; none with the
/// project selected (the whole project).
pub fn scope_pages(doc: &Document, selection: &[ObjectId], whole: bool) -> Option<Vec<ObjectId>> {
    if whole || selection.is_empty() {
        return None;
    }
    Some(
        selection
            .iter()
            .copied()
            .filter(|id| doc.get(*id).is_some_and(|o| o.class == class::PAGE))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    struct P {
        s: Session,
        pages: Vec<ObjectId>,
    }

    fn project() -> P {
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut changes = vec![Change::Insert(root)];
        let mut pages = Vec::new();
        for n in ["1", "2"] {
            let mut page = Object::new(class::PAGE);
            page.parent = Some(root_id);
            page.props.insert_raw("page_name", 0, Value::Text(n.into()));
            page.props
                .insert_raw("page_type", 0, Value::Text("schematic".into()));
            pages.push(page.id);
            changes.push(Change::Insert(page));
        }
        s.commit_system("p", changes).unwrap();
        P { s, pages }
    }

    /// A coil on page `page`, placed main (the first of its DT) or not.
    fn coil(p: &mut P, page: usize, dt: &str, main: bool) -> ObjectId {
        let tag = [(Block::Device, dt.to_string())];
        let (id, mut c) =
            function::create(&p.s.doc, p.pages[page], COIL, &tag, &Default::default()).unwrap();
        if let Some(Change::Insert(o)) = c.first_mut() {
            o.props.insert_raw(function::MAIN_KEY, 0, Value::Bool(main));
            o.props.insert_raw(
                crate::graphics::GEOMETRY_KEY,
                0,
                Value::Shape(seized_geom::Shape::Point {
                    at: seized_geom::pt(10.0, 20.0),
                }),
            );
        }
        p.s.commit("coil", c).unwrap();
        id
    }

    fn run_with(
        p: &P,
        scheme: &BTreeMap<String, Value>,
        pages: Option<Vec<ObjectId>>,
        limit: usize,
    ) -> Vec<Change> {
        let c = Completion::default();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let ctx = CheckContext {
            doc: &p.s.doc,
            completion: &c,
            settings: &settings,
            pages,
            objects: None,
        };
        run(
            &ctx,
            &Run {
                scheme_name: "Default",
                scheme,
                limit,
                now: 0,
                version: "1",
                clock: None,
                contributed: &[],
            },
        )
        .unwrap()
        .changes
    }

    fn numbers(doc: &Document) -> Vec<u32> {
        let mut v: Vec<u32> = doc
            .of_class(MESSAGE_CLASS)
            .map(|o| message_of(o).0)
            .collect();
        v.sort_unstable();
        v
    }

    #[test]
    fn a_device_placed_functionally_twice_raises_no_duplicate_message() {
        // GED-087 AC: two functional placements of K1 are auxiliary functions of its
        // device; neither the duplicate DT nor the duplicate designation check fires.
        let mut p = project();
        let k1 = coil(&mut p, 0, "K1", true);
        p.s.commit(
            "designations",
            vec![Change::SetProp {
                id: k1,
                key: crate::symbol::POINT_DESIGNATION.into(),
                slot: 1,
                value: Some(Value::Text("A1".into())),
            }],
        )
        .unwrap();
        let place = crate::sequence::Placement {
            symbol: crate::component::SymbolRef {
                library: crate::sequence::LIBRARY.into(),
                number: crate::sequence::TEXT_BASED,
                variant: crate::symbol::VariantName::A,
            },
            symbol_graphic: false,
            target: (0.0, 0.0),
            position: seized_geom::pt(0.0, 0.0),
        };
        for y in [200.0, 180.0] {
            let (_, c) = crate::sequence::place_functional(
                &p.s.doc,
                p.pages[1],
                k1,
                seized_geom::pt(20.0, y),
                &place,
                None,
            )
            .unwrap();
            p.s.commit("functional", c).unwrap();
        }
        assert_eq!(
            p.s.doc
                .iter()
                .filter(|o| crate::sequence::is_functional(o))
                .count(),
            2
        );
        let defaults = default_schemes().get("Default").unwrap().values.clone();
        let c = run_with(&p, &defaults, None, MAX_MESSAGES);
        p.s.commit("check", c).unwrap();
        let n = numbers(&p.s.doc);
        assert!(!n.iter().any(|x| matches!(x, 15001 | 15005)), "{n:?}");
    }

    #[test]
    fn a_terminal_fed_by_a_potential_connection_point_is_not_open() {
        // CON-049: the infeed's line comes from outside, so no connection reaches the
        // terminal; the main switch's lines end at unpaired interruption points.
        let mut p = project();
        let lib = crate::symbol_starter::library();
        let root =
            p.s.doc
                .of_class(crate::props::class::PROJECT)
                .next()
                .unwrap()
                .id;
        let (_, c) = crate::project_symbols::add(&p.s.doc, root, &lib).unwrap();
        p.s.commit("library", c).unwrap();
        let none = BTreeMap::new();
        crate::delivered_circuits::Drawing {
            circuit: crate::delivered_circuits::circuit("Incoming supply").unwrap(),
            library: crate::symbol_starter::NAME,
            offset: seized_geom::pt(0.0, 0.0),
            names: &none,
            letters: &none,
        }
        .draw(&mut p.s, p.pages[0], &Default::default())
        .unwrap();
        let options = crate::connection::Options::default();
        let c = crate::connection::regenerate(&p.s.doc, &options);
        p.s.commit_system("connections", c).unwrap();
        let defaults = default_schemes().get("Default").unwrap().values.clone();
        let c = run_with(&p, &defaults, None, MAX_MESSAGES);
        p.s.commit("check", c).unwrap();
        let open: Vec<String> =
            p.s.doc
                .of_class(MESSAGE_CLASS)
                .filter(|o| message_of(o).0 == 5001)
                .map(|o| text_of(o, |t| t.to_string()))
                .collect();
        assert!(!open.is_empty());
        assert!(
            !open.iter().any(|t| t.contains("point 1 of -X0")),
            "{open:?}"
        );
    }

    #[test]
    fn a_check_reports_a_device_without_part_and_a_duplicate_dt() {
        // T5.8 slice AC: a check reports a device without a part and a duplicate DT.
        let mut p = project();
        coil(&mut p, 0, "K1", true);
        coil(&mut p, 1, "K1", true);
        let defaults = default_schemes().get("Default").unwrap().values.clone();
        let c = run_with(&p, &defaults, None, MAX_MESSAGES);
        p.s.commit("check", c).unwrap();
        let n = numbers(&p.s.doc);
        assert_eq!(n.iter().filter(|x| **x == 15001).count(), 1, "{n:?}");
        assert_eq!(n.iter().filter(|x| **x == 11001).count(), 2);
        assert_eq!(
            n.iter().filter(|x| **x == 5001).count(),
            4,
            "two open points each"
        );
        // The text in the dialog language, the arguments put in.
        let dup =
            p.s.doc
                .of_class(MESSAGE_CLASS)
                .find(|o| message_of(o).0 == 15001)
                .unwrap();
        let shown = text_of(dup, |t| t.replace("Device tag", "BMK"));
        assert!(shown.starts_with("BMK ") && shown.contains("K1"), "{shown}");
        assert_eq!(message_of(dup).1, Category::Error);
        // RPT-012: the component shows its most serious open message's text.
        let dup_object = messages(&p.s.doc)
            .into_iter()
            .find(|m| m.number == 15001)
            .and_then(|m| m.object)
            .unwrap();
        let text = message_text(&p.s.doc, dup_object).unwrap();
        assert!(text.contains("K1"), "{text}");
        // MCP-007: the message also names the other device carrying the tag.
        let m = messages(&p.s.doc)
            .into_iter()
            .find(|m| m.number == 15001)
            .unwrap();
        assert_eq!(m.related.len(), 1);
        assert_ne!(m.related[0], dup_object);
        assert_eq!(
            p.s.doc.get(m.related[0]).unwrap().class,
            crate::function::CLASS
        );
        // The status of each class: date, version and counts by category.
        let status: Vec<(i64, String)> =
            p.s.doc
                .of_class(STATUS_CLASS)
                .map(|o| {
                    (
                        o.get(STATUS_CLASS_KEY).and_then(Value::as_int).unwrap(),
                        o.text(STATUS_COUNTS_KEY).to_string(),
                    )
                })
                .collect();
        assert!(status.contains(&(15, "1,0,0".into())), "{status:?}");
        assert!(status.contains(&(11, "0,2,0".into())));
    }

    #[test]
    fn schemes_switch_and_categorize_messages_and_runs_replace_results() {
        // RPT-002 acceptance: a message set to "no" is never produced; RPT-001: a category
        // set to note shows as note. RPT-005: a page's check finds that page's messages; a
        // new run replaces the previous results. RPT-003: the limit bounds what is stored.
        let mut p = project();
        coil(&mut p, 0, "K1", true);
        coil(&mut p, 1, "K2", true);
        let mut scheme = default_schemes().get("Default").unwrap().values.clone();
        scheme.insert(
            "005001".into(),
            scheme_value(Setting {
                category: Category::Warning,
                check_type: CheckType::No,
                trades: 0,
            }),
        );
        scheme.insert(
            "011001".into(),
            scheme_value(Setting {
                category: Category::Note,
                check_type: CheckType::Offline,
                trades: 0,
            }),
        );
        let c = run_with(&p, &scheme, Some(vec![p.pages[0]]), MAX_MESSAGES);
        p.s.commit("check", c).unwrap();
        assert_eq!(numbers(&p.s.doc), [11001], "page 1 only, no open points");
        let m = p.s.doc.of_class(MESSAGE_CLASS).next().unwrap();
        assert_eq!(message_of(m).1, Category::Note);
        let c = run_with(&p, &scheme, None, MAX_MESSAGES);
        p.s.commit("check", c).unwrap();
        assert_eq!(
            numbers(&p.s.doc),
            [11001, 11001],
            "replaced, the whole project"
        );
        let c = run_with(&p, &scheme, None, 1);
        p.s.commit("check", c).unwrap();
        assert_eq!(numbers(&p.s.doc).len(), 1, "the limit");
        // A type a rule does not allow is no check.
        scheme.insert(
            "011001".into(),
            scheme_value(Setting {
                category: Category::Note,
                check_type: CheckType::ModuleSpecific,
                trades: 0,
            }),
        );
        assert_eq!(
            settings_of(&scheme, rule(11001).unwrap()).check_type,
            CheckType::No
        );
    }

    #[test]
    fn message_numbers_name_their_class() {
        // RPT-001: the first three digits are the class.
        assert_eq!(class_of(15001), (15, "Device tag"));
        assert_eq!(class_of(5001), (5, "Connections"));
        assert_eq!(class_of(28001), (28, "Part master data"));
        let mut n: Vec<u32> = rules().iter().map(|r| r.number()).collect();
        let len = n.len();
        n.sort_unstable();
        n.dedup();
        assert_eq!(n.len(), len, "unique numbers");
        assert!(
            rules()
                .iter()
                .all(|r| r.number() >= 1001 && r.number() <= 999_999)
        );
        // T5.30: at least 20 rules, each with its text and help.
        assert!(rules().len() >= 20, "{}", rules().len());
        assert!(
            rules()
                .iter()
                .all(|r| !r.text().is_empty() && !r.help().is_empty())
        );
    }

    #[test]
    fn only_completed_messages_are_rechecked_and_filters_hide_them() {
        // RPT-009 acceptance: two messages flagged completed, one cause fixed: only that one
        // goes, the other stays. RPT-010: class, category and completion filters.
        let mut p = project();
        let k1 = coil(&mut p, 0, "K1", true);
        coil(&mut p, 0, "K2", true);
        coil(&mut p, 0, "K3", true);
        let mut scheme = default_schemes().get("Default").unwrap().values.clone();
        // Only "device without part" runs.
        for r in rules() {
            if r.number() != 11001 {
                scheme.insert(
                    format!("{:06}", r.number()),
                    scheme_value(Setting {
                        category: r.category(),
                        check_type: CheckType::No,
                        trades: 0,
                    }),
                );
            }
        }
        let run = run_with(&p, &scheme, None, 100);
        p.s.commit("run", run).unwrap();
        let all = messages(&p.s.doc);
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|m| m.trade == Trade::ElectricalEngineering));
        let done: Vec<ObjectId> = all.iter().filter(|m| m.dt != "-K3").map(|m| m.id).collect();
        p.s.commit("done", set_completed(&done, true)).unwrap();
        // The filter hides completed messages unless asked, and a class or category.
        let mut f = MessageFilter::default();
        let shown =
            |f: &MessageFilter, p: &P| messages(&p.s.doc).iter().filter(|m| f.passes(m)).count();
        assert_eq!(shown(&f, &p), 1);
        f.show_completed = true;
        assert_eq!(shown(&f, &p), 3);
        f.hidden_classes.push(11);
        assert_eq!(shown(&f, &p), 0);
        f.hidden_classes.clear();
        f.hidden_categories.push(Category::Warning.code());
        assert_eq!(shown(&f, &p), 0);
        // K1 gets a part: only its completed message goes.
        let refs = crate::part_reference::new_references(
            k1,
            &[crate::part_reference::Row::new("0815", "")],
        )
        .unwrap();
        p.s.commit("part", refs).unwrap();
        let c = Completion::default();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let ctx = CheckContext {
            doc: &p.s.doc,
            completion: &c,
            settings: &settings,
            pages: Some(vec![p.pages[1]]),
            objects: None,
        };
        let ch = check_only_completed(&ctx);
        assert_eq!(ch.len(), 1, "scope is ignored, one message goes");
        p.s.commit("recheck", ch).unwrap();
        let left: Vec<String> = messages(&p.s.doc).into_iter().map(|m| m.dt).collect();
        assert_eq!(left.len(), 2);
        assert!(!left.contains(&"-K1".to_string()));
    }

    #[test]
    fn a_message_reports_only_the_trades_of_its_filter() {
        // RPT-002: a message filtered to fluid power reports no electrical coil.
        let mut p = project();
        coil(&mut p, 0, "K1", true);
        let mut scheme = default_schemes().get("Default").unwrap().values.clone();
        let set = |scheme: &mut BTreeMap<String, Value>, trades: u8| {
            scheme.insert(
                "011001".into(),
                scheme_value(Setting {
                    category: Category::Warning,
                    check_type: CheckType::Offline,
                    trades,
                }),
            );
        };
        let count = |p: &P, scheme: &BTreeMap<String, Value>| {
            let changes = run_with(p, scheme, None, 100);
            changes
                .iter()
                .filter(|c| {
                    matches!(c, Change::Insert(o) if o.class == MESSAGE_CLASS
                    && message_of(o).0 == 11001)
                })
                .count()
        };
        set(&mut scheme, trade_bit(Trade::FluidPower));
        assert_eq!(count(&p, &scheme), 0);
        set(&mut scheme, trade_bit(Trade::ElectricalEngineering));
        assert_eq!(count(&p, &scheme), 1);
        set(&mut scheme, 0);
        assert_eq!(count(&p, &scheme), 1, "no filter: every trade");
        assert_eq!(
            settings_of(&scheme, rule(11001).unwrap()).trades,
            0,
            "the value round-trips"
        );
    }

    #[test]
    fn online_messages_come_with_the_edit_and_prevent_errors_refuses_it() {
        // RPT-006 acceptance: with an online check, the edit raises its message at once;
        // RPT-004 acceptance: a "prevent errors" message refuses the violating edit, naming
        // page, DT and position.
        let mut p = project();
        let mut scheme = default_schemes().get("Default").unwrap().values.clone();
        let set = |scheme: &mut BTreeMap<String, Value>, n: &str, t: CheckType| {
            scheme.insert(
                n.into(),
                scheme_value(Setting {
                    category: Category::Error,
                    check_type: t,
                    trades: 0,
                }),
            );
        };
        for r in rules() {
            set(
                &mut scheme,
                &format!("{:06}", r.number()),
                CheckType::Offline,
            );
        }
        set(&mut scheme, "011001", CheckType::OnlineOffline);
        set(&mut scheme, "015001", CheckType::PreventErrors);
        let online = OnlineChecks {
            scheme,
            completion: Completion::default(),
            settings: crate::settings::Settings::new(crate::settings::SettingsRegistry::standard()),
            limit: 100,
        };
        assert!(online.any());
        p.s.set_rules(Some(Box::new(online)));
        coil(&mut p, 0, "K1", true);
        let raised = messages(&p.s.doc);
        assert_eq!(raised.len(), 1, "the coil without a part, at once");
        assert_eq!(raised[0].number, 11001);
        assert_eq!(raised[0].check_type, CheckType::OnlineOffline);
        // Undoing the edit takes its message with it.
        p.s.undo().unwrap();
        assert!(messages(&p.s.doc).is_empty());
        p.s.redo().unwrap();
        // A second main function K1 is refused.
        let tag = [(Block::Device, "K1".to_string())];
        let (_, mut c) =
            function::create(&p.s.doc, p.pages[1], COIL, &tag, &Default::default()).unwrap();
        if let Some(Change::Insert(o)) = c.first_mut() {
            o.props.insert_raw(function::MAIN_KEY, 0, Value::Bool(true));
        }
        let err = p.s.commit("second K1", c).unwrap_err().to_string();
        assert!(err.contains("015001"), "{err}");
        assert!(err.contains("page 2"), "{err}");
        assert!(err.contains("-K1"), "{err}");
        assert_eq!(function::devices(&p.s.doc, &Completion::default()).len(), 1);
    }

    #[test]
    fn lower_case_tags_and_devices_without_main_function_are_reported() {
        // DEV-059: lower case reported only where the project writes upper case; a device of
        // auxiliary functions only has no main function.
        let mut p = project();
        coil(&mut p, 0, "k1", false);
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let mut c = Completion::default();
        let found = |c: &Completion, number: u32| {
            let ctx = CheckContext {
                doc: &p.s.doc,
                completion: c,
                settings: &settings,
                pages: None,
                objects: None,
            };
            rule(number).unwrap().check(&ctx)
        };
        assert!(found(&c, 15004).is_empty(), "upper case is off");
        c.dt.uppercase = true;
        let lower = found(&c, 15004);
        assert_eq!(lower.len(), 1);
        assert_eq!(lower[0].args, ["-k1"]);
        assert_eq!(found(&c, 6003).len(), 1, "no main function");
    }
}
