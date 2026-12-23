//! Device structures (ADR-0023; spec PRJ-026, PRJ-027, PRJ-030): per device category, the
//! state of each structure block of a DT. Identifying blocks make a device's unique name,
//! describing ones are stored and shown, not-available ones are never part of a DT.

use crate::function_definitions::{Definition, ReportRole};
use crate::identifier::{Block, BlockState, DEVICE_BLOCKS};
use crate::object::Object;

/// The structure blocks of a DT: every device block but the device identifier itself.
pub const STRUCTURE_BLOCKS: [Block; 5] = [
    Block::FunctionalAssignment,
    Block::FunctionDesignation,
    Block::InstallationSite,
    Block::LocationDesignation,
    Block::UserDefined,
];

const _: () = assert!(DEVICE_BLOCKS.len() == STRUCTURE_BLOCKS.len() + 1);

/// The device categories with a structure scheme each (PRJ-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceCategory {
    General,
    TerminalStrips,
    Plugs,
    BlackBoxes,
    Plc,
    Cables,
    InterruptionPoints,
    Busbars,
    Mechanical,
}

impl DeviceCategory {
    pub const ALL: [DeviceCategory; 9] = [
        DeviceCategory::General,
        DeviceCategory::TerminalStrips,
        DeviceCategory::Plugs,
        DeviceCategory::BlackBoxes,
        DeviceCategory::Plc,
        DeviceCategory::Cables,
        DeviceCategory::InterruptionPoints,
        DeviceCategory::Busbars,
        DeviceCategory::Mechanical,
    ];

    pub fn key(self) -> &'static str {
        match self {
            DeviceCategory::General => "general",
            DeviceCategory::TerminalStrips => "terminal_strips",
            DeviceCategory::Plugs => "plugs",
            DeviceCategory::BlackBoxes => "black_boxes",
            DeviceCategory::Plc => "plc",
            DeviceCategory::Cables => "cables",
            DeviceCategory::InterruptionPoints => "interruption_points",
            DeviceCategory::Busbars => "busbars",
            DeviceCategory::Mechanical => "mechanical",
        }
    }

    /// English name for people (translated by the caller).
    pub fn label(self) -> &'static str {
        match self {
            DeviceCategory::General => "General devices",
            DeviceCategory::TerminalStrips => "Terminal strips",
            DeviceCategory::Plugs => "Plugs",
            DeviceCategory::BlackBoxes => "Black boxes",
            DeviceCategory::Plc => "PLC",
            DeviceCategory::Cables => "Cables",
            DeviceCategory::InterruptionPoints => "Interruption points",
            DeviceCategory::Busbars => "Busbars",
            DeviceCategory::Mechanical => "Mechanical devices",
        }
    }

    /// The project setting holding this category's scheme.
    pub fn setting(self) -> &'static str {
        match self {
            DeviceCategory::General => "project.structure.devices.general",
            DeviceCategory::TerminalStrips => "project.structure.devices.terminal_strips",
            DeviceCategory::Plugs => "project.structure.devices.plugs",
            DeviceCategory::BlackBoxes => "project.structure.devices.black_boxes",
            DeviceCategory::Plc => "project.structure.devices.plc",
            DeviceCategory::Cables => "project.structure.devices.cables",
            DeviceCategory::InterruptionPoints => "project.structure.devices.interruption_points",
            DeviceCategory::Busbars => "project.structure.devices.busbars",
            DeviceCategory::Mechanical => "project.structure.devices.mechanical",
        }
    }

    /// The setting of the deprecated "superior" option (PRJ-026), for the categories that
    /// have it: terminal strips, plugs, cables and interruption points.
    pub fn superior_setting(self) -> Option<&'static str> {
        match self {
            DeviceCategory::TerminalStrips => {
                Some("project.structure.devices.terminal_strips.superior")
            }
            DeviceCategory::Plugs => Some("project.structure.devices.plugs.superior"),
            DeviceCategory::Cables => Some("project.structure.devices.cables.superior"),
            DeviceCategory::InterruptionPoints => {
                Some("project.structure.devices.interruption_points.superior")
            }
            _ => None,
        }
    }

    /// The category of functions of definition `def`.
    pub fn of(def: &Definition) -> DeviceCategory {
        if def.path[0] == "Mechanics" {
            return DeviceCategory::Mechanical;
        }
        match def.report {
            ReportRole::Terminal | ReportRole::TerminalStrip | ReportRole::Accessory => {
                DeviceCategory::TerminalStrips
            }
            ReportRole::Pin | ReportRole::Plug => DeviceCategory::Plugs,
            ReportRole::PlcPoint | ReportRole::PlcBox => DeviceCategory::Plc,
            ReportRole::Cable | ReportRole::Shield => DeviceCategory::Cables,
            ReportRole::DeviceBox => DeviceCategory::BlackBoxes,
            ReportRole::Busbar | ReportRole::BusbarConnectionPoint => DeviceCategory::Busbars,
            _ => DeviceCategory::General,
        }
    }

    /// The category of function `o`; general without a known definition.
    pub fn of_function(o: &Object) -> DeviceCategory {
        crate::function::Function(o)
            .definition()
            .map_or(DeviceCategory::General, DeviceCategory::of)
    }
}

/// The state of each structure block of a category's DTs (PRJ-030). The device block always
/// identifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceScheme {
    pub blocks: [(Block, BlockState); 5],
}

impl DeviceScheme {
    /// Every block identifying: no restriction.
    pub fn all_identifying() -> Self {
        Self {
            blocks: STRUCTURE_BLOCKS.map(|b| (b, BlockState::Identifying)),
        }
    }

    /// The given blocks identifying, the others not available.
    pub fn identifying(blocks: &[Block]) -> Self {
        Self {
            blocks: STRUCTURE_BLOCKS.map(|b| {
                (
                    b,
                    if blocks.contains(&b) {
                        BlockState::Identifying
                    } else {
                        BlockState::NotAvailable
                    },
                )
            }),
        }
    }

    pub fn state(&self, block: Block) -> BlockState {
        if block == Block::Device {
            return BlockState::Identifying;
        }
        self.blocks
            .iter()
            .find(|(b, _)| *b == block)
            .map_or(BlockState::NotAvailable, |(_, s)| *s)
    }

    /// Whether DTs of this scheme hold `block` (identifying or describing).
    pub fn uses(&self, block: Block) -> bool {
        self.state(block) != BlockState::NotAvailable
    }

    pub fn identifies(&self, block: Block) -> bool {
        self.state(block) == BlockState::Identifying
    }

    /// The device key of DT `blocks` (ADR-0023): the identifying blocks and the device
    /// identifier, written with `syntax`.
    pub fn key(&self, blocks: &[(Block, String)], syntax: &crate::identifier::Syntax) -> String {
        syntax.format_blocks(
            blocks
                .iter()
                .filter(|(b, _)| self.identifies(*b))
                .map(|(b, v)| (*b, v.as_str())),
        )
    }

    /// The structure blocks this scheme does not use.
    pub fn unused(&self) -> Vec<Block> {
        STRUCTURE_BLOCKS
            .into_iter()
            .filter(|b| !self.uses(*b))
            .collect()
    }

    /// `block:state` pairs, comma-separated, as the project setting stores them.
    pub fn to_text(&self) -> String {
        self.blocks
            .iter()
            .map(|(b, s)| format!("{}:{}", b.key(), s.key()))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Parses [`DeviceScheme::to_text`]. Blocks missing from the text are not available.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut scheme = Self::identifying(&[]);
        let mut seen = Vec::new();
        for item in text.split(',').map(str::trim).filter(|i| !i.is_empty()) {
            let (b, st) = item
                .split_once(':')
                .ok_or_else(|| format!("'{item}' is not block:state"))?;
            let block = Block::from_key(b.trim())
                .filter(|b| STRUCTURE_BLOCKS.contains(b))
                .ok_or_else(|| format!("'{b}' is not a structure block of a DT"))?;
            let state = BlockState::from_key(st.trim())
                .ok_or_else(|| format!("'{st}' is not a block state"))?;
            if seen.contains(&block) {
                return Err(format!("'{b}' appears twice"));
            }
            seen.push(block);
            for (x, s) in scheme.blocks.iter_mut() {
                if *x == block {
                    *s = state;
                }
            }
        }
        Ok(scheme)
    }
}

/// The scheme new projects give every category: function and location designation, both
/// identifying.
pub const DEFAULT_SCHEME_TEXT: &str = "functional_assignment:not_available,function_designation:identifying,installation_site:not_available,location_designation:identifying,user_defined_structure:not_available";

/// A project's device structures, one scheme per category (ADR-0023), and the categories
/// with the deprecated "superior" option on (PRJ-026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStructures {
    schemes: [DeviceScheme; 9],
    superior: [bool; 9],
}

impl Default for DeviceStructures {
    /// No restriction: every block identifying in every category.
    fn default() -> Self {
        Self {
            schemes: DeviceCategory::ALL.map(|_| DeviceScheme::all_identifying()),
            superior: [false; 9],
        }
    }
}

impl DeviceStructures {
    /// The schemes the project settings give; one that does not parse is the default's.
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        Self {
            schemes: DeviceCategory::ALL.map(|c| {
                DeviceScheme::parse(&s.text(c.setting()))
                    .or_else(|_| DeviceScheme::parse(DEFAULT_SCHEME_TEXT))
                    .expect("the default device scheme parses")
            }),
            superior: DeviceCategory::ALL.map(|c| c.superior_setting().is_some_and(|k| s.bool(k))),
        }
    }

    /// Whether the "superior" option is on for category `c` (PRJ-026): its devices typed
    /// without the device sign have no structure, like sequentially numbered ones.
    pub fn superior(&self, c: DeviceCategory) -> bool {
        self.superior[Self::index(c)]
    }

    pub fn set_superior(&mut self, c: DeviceCategory, on: bool) {
        if c.superior_setting().is_some() {
            self.superior[Self::index(c)] = on;
        }
    }

    /// Whether any category uses the "superior" option.
    pub fn any_superior(&self) -> bool {
        self.superior.iter().any(|s| *s)
    }

    fn index(c: DeviceCategory) -> usize {
        DeviceCategory::ALL
            .iter()
            .position(|x| *x == c)
            .expect("every category is listed")
    }

    pub fn of(&self, c: DeviceCategory) -> &DeviceScheme {
        &self.schemes[Self::index(c)]
    }

    pub fn set(&mut self, c: DeviceCategory, scheme: DeviceScheme) {
        self.schemes[Self::index(c)] = scheme;
    }

    /// The scheme of function `o`'s category.
    pub fn for_function(&self, o: &Object) -> &DeviceScheme {
        self.of(DeviceCategory::of_function(o))
    }
}

/// The changes giving every function its DT under the device structures and inheritance of
/// `new`, from those of `old` (ADR-0023, ADR-0024): components keep their displayed DT,
/// completed in their context with the blocks `new` uses; unplaced functions lose the
/// blocks `new` does not use. Case is kept (DEV-059 converts new input only).
pub fn restructure(
    doc: &crate::object::Document,
    old: &crate::device_tag::Completion,
    new: &crate::device_tag::Completion,
) -> Vec<crate::command::Change> {
    let mut new = new.clone();
    new.dt.uppercase = false;
    let new = &new;
    let mut pages: Vec<crate::object::ObjectId> = Vec::new();
    let mut changes = Vec::new();
    for o in doc.of_class(crate::function::CLASS) {
        if crate::function::Function(o).is_placed(doc) {
            if let Some(p) = o.parent.filter(|p| !pages.contains(p)) {
                pages.push(p);
            }
        } else {
            changes.extend(
                new.structures
                    .for_function(o)
                    .unused()
                    .into_iter()
                    .filter(|b| !o.text(b.key()).is_empty())
                    .map(|b| crate::command::Change::SetProp {
                        id: o.id,
                        key: b.key().into(),
                        slot: 0,
                        value: None,
                    }),
            );
        }
    }
    for page in pages {
        let before = crate::adoption::snapshot(doc, page, old);
        changes.extend(crate::adoption::refresh(doc, &before, new));
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemes_round_trip_and_categories_follow_definitions() {
        let s = DeviceScheme::parse(DEFAULT_SCHEME_TEXT).unwrap();
        assert!(
            s.identifies(Block::FunctionDesignation) && s.identifies(Block::LocationDesignation)
        );
        assert!(!s.uses(Block::FunctionalAssignment));
        assert!(
            s.identifies(Block::Device),
            "the device block always identifies"
        );
        assert_eq!(DeviceScheme::parse(&s.to_text()).unwrap(), s);
        assert!(
            DeviceScheme::parse("document_type:identifying").is_err(),
            "a page block"
        );
        let lib = crate::function_definitions::library();
        let cat = |role: ReportRole| {
            lib.definitions
                .iter()
                .find(|d| d.report == role)
                .map(DeviceCategory::of)
        };
        assert_eq!(
            cat(ReportRole::Terminal),
            Some(DeviceCategory::TerminalStrips)
        );
        assert_eq!(cat(ReportRole::Pin), Some(DeviceCategory::Plugs));
        assert_eq!(cat(ReportRole::Coil), Some(DeviceCategory::General));
    }

    #[test]
    fn a_new_structure_keeps_displayed_dts_and_merges_devices_by_identifying_blocks() {
        // ADR-0023, PRJ-026 acceptance: -K1 on page =A1+L1 and -K1 on page =A1+L2 are two
        // devices while the location identifies; with it describing they are one, and with it
        // not available the location goes from the DTs while both still show -K1.
        use crate::command::{Change, Session};
        use crate::device_tag::Completion;
        use crate::object::{Document, ObjectId};
        use crate::value::Value;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::builtin());
        let page = |s: &mut Session, loc: &str| {
            let mut p = Object::new(crate::props::class::PAGE);
            p.props.insert_raw(
                Block::FunctionDesignation.key(),
                0,
                Value::Text("A1".into()),
            );
            p.props
                .insert_raw(Block::LocationDesignation.key(), 0, Value::Text(loc.into()));
            let id = p.id;
            s.commit("page", vec![Change::Insert(p)]).unwrap();
            id
        };
        let (p1, p2) = (page(&mut s, "L1"), page(&mut s, "L2"));
        let k1 = |s: &mut Session, page: ObjectId, loc: &str| {
            let mut o = Object::new(crate::function::CLASS);
            o.parent = Some(page);
            o.props.insert_raw(
                crate::graphics::GEOMETRY_KEY,
                0,
                Value::Shape(seized_geom::Shape::Point {
                    at: seized_geom::pt(0.0, 0.0),
                }),
            );
            for (b, v) in [
                (Block::FunctionDesignation, "A1"),
                (Block::LocationDesignation, loc),
                (Block::Device, "K1"),
            ] {
                o.props.insert_raw(b.key(), 0, Value::Text(v.into()));
            }
            let id = o.id;
            s.commit("k1", vec![Change::Insert(o)]).unwrap();
            id
        };
        let (a, b) = (k1(&mut s, p1, "L1"), k1(&mut s, p2, "L2"));
        let with = |scheme: DeviceScheme| {
            let mut c = Completion::default();
            for cat in DeviceCategory::ALL {
                c.structures.set(cat, scheme.clone());
            }
            c
        };
        let identifying = with(DeviceScheme::parse(DEFAULT_SCHEME_TEXT).unwrap());
        assert_eq!(crate::function::devices(&s.doc, &identifying).len(), 2);
        let mut describing = DeviceScheme::parse(DEFAULT_SCHEME_TEXT).unwrap();
        for (bl, st) in describing.blocks.iter_mut() {
            if *bl == Block::LocationDesignation {
                *st = BlockState::Describing;
            }
        }
        let describing = with(describing);
        assert_eq!(
            crate::function::devices(&s.doc, &describing).len(),
            1,
            "one device"
        );
        // Restructured without locations: no change in what is shown.
        let without = with(DeviceScheme::identifying(&[Block::FunctionDesignation]));
        let changes = restructure(&s.doc, &identifying, &without);
        s.commit_permanent(changes).unwrap();
        for id in [a, b] {
            let o = s.doc.get(id).unwrap();
            assert_eq!(o.text(Block::LocationDesignation.key()), "");
            let ctx = crate::boxes::context(&s.doc, o, &without);
            assert_eq!(
                crate::device_tag::displayed(
                    &crate::device_tag::blocks_of(o),
                    &ctx,
                    &without.syntax,
                    &without.dt
                ),
                "-K1"
            );
        }
        assert_eq!(crate::function::devices(&s.doc, &without).len(), 1);
        // Back with locations: completed from the pages.
        let changes = restructure(&s.doc, &without, &identifying);
        s.commit_permanent(changes).unwrap();
        assert_eq!(
            s.doc.get(b).unwrap().text(Block::LocationDesignation.key()),
            "L2"
        );
    }
}
