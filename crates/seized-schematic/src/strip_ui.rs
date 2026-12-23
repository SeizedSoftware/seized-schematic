//! The terminal strips navigator and the Edit terminal strip dialog (T4.17, ADR-0054; spec
//! TRM-028…030, TRM-032, TRM-036): the strips with their definitions and terminals, as a tree
//! or a list, by DT or by device; and a strip's terminals as a table of configurable columns
//! with the commands that order, group and jumper them.

use eframe::egui;
use seized_core::function::{self, Function};
use seized_core::jumper as j;
use seized_core::numbering::{Scheme, Schemes};
use seized_core::object::{Object, ObjectId};
use seized_core::strip_edit::{self as se, Sort};
use seized_core::terminal::{self as t, Strip};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The navigator's state (TRM-028).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StripNav {
    pub selected: Vec<ObjectId>,
    /// Tree or list, with the list's preselection.
    pub mode: crate::nav_commands::ListMode,
    /// Device-oriented: terminals grouped by device (TRM-028).
    pub by_device: bool,
    pub find: String,
}

/// The function property a form's assignments replace by graphics in reports (TRM-029,
/// MD-041), 10 slots.
pub const GRAPHICAL_DISPLAY_KEY: &str = "graphical_display_in_reports";

/// Value `n` of a terminal's "graphical display in reports".
fn graphical_display(o: &seized_core::object::Object, n: u8) -> String {
    o.props
        .get(GRAPHICAL_DISPLAY_KEY, u16::from(n))
        .and_then(Value::as_text)
        .unwrap_or("")
        .to_string()
}

/// A column of the Edit terminal strip dialog (TRM-029).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Status,
    Row,
    TargetExternal,
    TargetInternal,
    SaddleExternal,
    SaddleInternal,
    Definition,
    Placement,
    MainTerminal,
    Designation,
    Level,
    PointDesignations,
    FunctionText,
    PotentialType,
    Category,
    Opened,
    SwitchingExternal,
    SwitchingInternal,
    SwitchingLock,
    Distributed,
    CableExternal,
    CableInternal,
    ConnectionDesignation,
    ConnectionColor,
    CrossSection,
    SaddleSlot,
    /// TRM-029, TRM-021: the PLC address the terminal leads to.
    PlcAddress,
    /// TRM-029: the connection point descriptions, editable.
    PointDescriptions,
    /// TRM-029: block property n (1…10).
    BlockProperty(u8),
    /// TRM-010, TRM-029: the non-alignable accessories of a main terminal.
    PreviewAccessories,
    /// TRM-029: the part number of part entry n (1…10); parts only at main terminals.
    PartNumber(u8),
    /// TRM-029: the variant of part entry 1.
    PartVariant,
    /// TRM-029: Terminal with LED.
    Led,
    /// TRM-029, MD-041: "graphical display in reports" n (1…10), editable: values a form's
    /// property assignments replace by graphics.
    GraphicalDisplay(u8),
    /// TRM-029, RPT-007: whether check messages are about the terminal.
    CheckMessages,
    /// TRM-029: the icon of its messages' highest severity.
    CheckStatus,
    /// TRM-029: the text of its first message of the highest severity.
    CheckText,
}

impl Column {
    pub const ALL: [Column; 64] = [
        Column::Status,
        Column::Row,
        Column::TargetExternal,
        Column::SaddleExternal,
        Column::Designation,
        Column::Level,
        Column::MainTerminal,
        Column::SaddleInternal,
        Column::TargetInternal,
        Column::Definition,
        Column::Placement,
        Column::PointDesignations,
        Column::FunctionText,
        Column::PotentialType,
        Column::Category,
        Column::Opened,
        Column::SwitchingExternal,
        Column::SwitchingInternal,
        Column::SwitchingLock,
        Column::Distributed,
        Column::CableExternal,
        Column::CableInternal,
        Column::ConnectionDesignation,
        Column::ConnectionColor,
        Column::CrossSection,
        Column::SaddleSlot,
        Column::PlcAddress,
        Column::PointDescriptions,
        Column::BlockProperty(1),
        Column::BlockProperty(2),
        Column::BlockProperty(3),
        Column::BlockProperty(4),
        Column::BlockProperty(5),
        Column::BlockProperty(6),
        Column::BlockProperty(7),
        Column::BlockProperty(8),
        Column::BlockProperty(9),
        Column::BlockProperty(10),
        Column::PreviewAccessories,
        Column::PartNumber(1),
        Column::PartNumber(2),
        Column::PartNumber(3),
        Column::PartNumber(4),
        Column::PartNumber(5),
        Column::PartNumber(6),
        Column::PartNumber(7),
        Column::PartNumber(8),
        Column::PartNumber(9),
        Column::PartNumber(10),
        Column::PartVariant,
        Column::Led,
        Column::GraphicalDisplay(1),
        Column::GraphicalDisplay(2),
        Column::GraphicalDisplay(3),
        Column::GraphicalDisplay(4),
        Column::GraphicalDisplay(5),
        Column::GraphicalDisplay(6),
        Column::GraphicalDisplay(7),
        Column::GraphicalDisplay(8),
        Column::GraphicalDisplay(9),
        Column::GraphicalDisplay(10),
        Column::CheckMessages,
        Column::CheckStatus,
        Column::CheckText,
    ];

    /// Whether its cells are edited in the dialog (TRM-029: the others are greyed).
    pub fn editable(self) -> bool {
        matches!(
            self,
            Column::Designation | Column::PointDescriptions | Column::GraphicalDisplay(_)
        )
    }

    pub fn key(self) -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed(match self {
            Column::PointDescriptions => "point_descriptions",
            Column::BlockProperty(n) => {
                return std::borrow::Cow::Owned(format!("block_property_{n}"));
            }
            Column::PartNumber(n) => {
                return std::borrow::Cow::Owned(format!("part_number_{n}"));
            }
            Column::GraphicalDisplay(n) => {
                return std::borrow::Cow::Owned(format!("graphical_display_{n}"));
            }
            Column::PreviewAccessories => "preview_accessories",
            Column::PartVariant => "part_variant",
            Column::Led => "terminal_with_led",
            Column::CheckMessages => "check_messages",
            Column::CheckStatus => "check_status",
            Column::CheckText => "check_text",
            Column::Status => "status",
            Column::Row => "row",
            Column::TargetExternal => "target_external",
            Column::TargetInternal => "target_internal",
            Column::SaddleExternal => "saddle_external",
            Column::SaddleInternal => "saddle_internal",
            Column::Definition => "definition",
            Column::Placement => "placement",
            Column::MainTerminal => "main_terminal",
            Column::Designation => "designation",
            Column::Level => "level",
            Column::PointDesignations => "point_designations",
            Column::FunctionText => "function_text",
            Column::PotentialType => "potential_type",
            Column::Category => "category",
            Column::Opened => "terminal_opened",
            Column::SwitchingExternal => "switching_external",
            Column::SwitchingInternal => "switching_internal",
            Column::SwitchingLock => "switching_lock",
            Column::Distributed => "distributed",
            Column::CableExternal => "cable_external",
            Column::CableInternal => "cable_internal",
            Column::ConnectionDesignation => "connection_designation",
            Column::ConnectionColor => "connection_color",
            Column::CrossSection => "cross_section",
            Column::SaddleSlot => "saddle_slot",
            Column::PlcAddress => "plc_address",
        })
    }

    pub fn label(self) -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed(match self {
            Column::PointDescriptions => "Connection point descriptions (all)",
            Column::BlockProperty(n) => {
                return std::borrow::Cow::Owned(format!("Block property {n}"));
            }
            Column::PartNumber(n) => {
                return std::borrow::Cow::Owned(format!("Part number [{n}]"));
            }
            Column::GraphicalDisplay(n) => {
                return std::borrow::Cow::Owned(format!("Graphical display in reports {n}"));
            }
            Column::PreviewAccessories => "Preview accessories",
            Column::PartVariant => "Part variant [1]",
            Column::Led => "Terminal with LED",
            Column::CheckMessages => "Check run messages available",
            Column::CheckStatus => "Check run status",
            Column::CheckText => "Check run message text",
            Column::Status => "Status",
            Column::Row => "Row",
            Column::TargetExternal => "Target (external)",
            Column::TargetInternal => "Target (internal)",
            Column::SaddleExternal => "Saddle jumpers (external)",
            Column::SaddleInternal => "Saddle jumpers (internal)",
            Column::Definition => "Function definition",
            Column::Placement => "Placement",
            Column::MainTerminal => "Main terminal",
            Column::Designation => "Terminal designation",
            Column::Level => "Level",
            Column::PointDesignations => "Connection point designations (all)",
            Column::FunctionText => "Function text",
            Column::PotentialType => "Potential type of connection points",
            Column::Category => "Terminal category",
            Column::Opened => "Terminal opened",
            Column::SwitchingExternal => "Switching jumper (external)",
            Column::SwitchingInternal => "Switching jumper (internal)",
            Column::SwitchingLock => "Switching lock",
            Column::Distributed => "Distributed terminal",
            Column::CableExternal => "Cable (external)",
            Column::CableInternal => "Cable (internal)",
            Column::ConnectionDesignation => "Connection designation",
            Column::ConnectionColor => "Connection color / number",
            Column::CrossSection => "Connection cross-section / diameter",
            Column::SaddleSlot => "Saddle jumper slot",
            Column::PlcAddress => "Connected PLC address",
        })
    }

    fn of(key: &str) -> Option<Column> {
        Column::ALL.into_iter().find(|c| c.key() == key)
    }
}

/// The column schemes of the dialog (TRM-036), per user.
use se::{COLUMN_SCHEME_SETTING as CURRENT_SETTING, COLUMN_SCHEMES_SETTING as SCHEMES_SETTING};
pub const DEFAULT_SCHEME: &str = "Default";

fn default_columns() -> Vec<String> {
    [
        Column::Status,
        Column::Row,
        Column::TargetExternal,
        Column::SaddleExternal,
        Column::Designation,
        Column::Level,
        Column::MainTerminal,
        Column::SaddleInternal,
        Column::TargetInternal,
        Column::Definition,
        Column::Placement,
    ]
    .iter()
    .map(|c| c.key().to_string())
    .collect()
}

/// The user's column schemes with the default one.
pub fn column_schemes(s: &seized_core::settings::Settings) -> Schemes<Vec<String>> {
    let mut v: Schemes<Vec<String>> =
        seized_core::numbering::read_schemes(&s.text(SCHEMES_SETTING));
    v.entry(DEFAULT_SCHEME.to_string()).or_insert(Scheme {
        description: String::new(),
        value: default_columns(),
    });
    v
}

/// The column configuration (TRM-036): the schemes, the one edited, and its columns.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnsDialog {
    pub schemes: Schemes<Vec<String>>,
    pub scheme: Option<String>,
    pub selected: Option<usize>,
    pub name: String,
    pub description: String,
}

/// The Edit terminal strip dialog (TRM-029, TRM-030).
#[derive(Debug, Clone, PartialEq)]
pub struct StripEditor {
    /// The strip's DT key.
    pub strip: String,
    /// Designations as edited, written on Apply.
    pub designations: std::collections::BTreeMap<ObjectId, String>,
    /// Connection point descriptions as edited, one per line, written on Apply (TRM-029).
    pub descriptions: std::collections::BTreeMap<ObjectId, String>,
    /// "Graphical display in reports" values as edited, by terminal and index (TRM-029).
    pub graphics: std::collections::BTreeMap<(ObjectId, u8), String>,
    pub selected: Vec<ObjectId>,
    pub columns: Vec<Column>,
    pub configure: Option<ColumnsDialog>,
    /// Number terminals over the dialog's selection (TRM-030).
    pub numbering: Option<crate::terminal_numbering_ui::NumberDialog>,
    /// New terminals (devices) for this strip, open (TRM-030, TRM-033).
    pub new_terminals: Option<Box<crate::terminal_devices_ui::NewTerminals>>,
    /// Add alignable accessories: the part chooser, open (TRM-031).
    pub accessory_chooser: Option<Box<crate::parts_editor::PartsEditor>>,
    /// "Move" by how many (TRM-032).
    pub shift: i64,
    /// Levels for "Generate multi-level terminals".
    pub levels: usize,
    /// TRM-030: the connection-point-oriented view, and its selected points (terminal,
    /// point from 1).
    pub by_point: bool,
    pub points: Vec<(ObjectId, usize)>,
    /// TRM-030 Customize row: the height of every row; 0 follows the font.
    pub row_height: f32,
    pub error: Option<String>,
}

/// A command of the Edit terminal strip dialog's toolbar (TRM-030, TRM-032) on its selected
/// terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Rows up (negative) or down.
    Move(i64),
    Sort(Sort),
    /// One multi-level terminal, or as many of a number of levels as there are terminals.
    MultiLevel(Option<usize>),
    DisconnectMultiLevel,
    Jumper {
        internal: bool,
    },
    DeleteJumpers {
        internal: bool,
    },
    Swap,
    /// Connection point: Swap internal/external, on the points selected in the
    /// connection-point-oriented view.
    SwapPoints,
    /// Designations from the first selected on, by how many.
    Shift(i64),
    /// To the first selected terminal's placement; the dialog closes.
    GoTo,
    /// The Number terminals dialog over the selection, else the strip.
    Number,
    /// TRM-031: the part chooser adding alignable accessories at the selection.
    AddAccessories,
    /// TRM-031: the selected accessory rows' part entries removed.
    DeleteAccessories,
    /// TRM-030: the selected accessories to the main terminal above their area.
    UpperMainTerminal,
    /// TRM-030: New terminals (devices) below the selected terminal, the DT fixed.
    NewTerminals,
    /// TRM-006: templates on the strip definition from the selected terminals.
    GenerateTemplates,
    /// TRM-006: the selected terminals' templates removed.
    DeleteTemplates,
    /// TRM-006: the selected free templates as unplaced terminals again.
    TerminalsFromTemplates,
}

impl AppState {
    /// Runs `cmd` on the dialog's strip after writing its edited designations, so the
    /// command sees them.
    pub fn strip_command(&mut self, d: &mut StripEditor, cmd: Command) -> Result<(), String> {
        self.apply_strip_editor(d)?;
        let sel = d.selected.clone();
        // Accessory rows are selected by their part entries.
        let (refs, sel): (Vec<ObjectId>, Vec<ObjectId>) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            sel.into_iter().partition(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == seized_core::part_reference::CLASS)
            })
        };
        match cmd {
            Command::Move(by) if !refs.is_empty() => {
                self.move_strip_accessories(&d.strip, &refs, by)
            }
            Command::AddAccessories => {
                if sel.is_empty() {
                    return Err("Select a terminal".into());
                }
                self.parts_database()?;
                d.accessory_chooser = Some(Box::new(crate::parts_editor::PartsEditor {
                    read_only: true,
                    choosing: true,
                    prop_tree: true,
                    ..Default::default()
                }));
                Ok(())
            }
            Command::DeleteAccessories => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let changes = seized_core::terminal_devices::delete_accessories(doc, &refs)?;
                d.selected.clear();
                self.strip_step("Delete alignable accessories", changes)
            }
            Command::UpperMainTerminal => self.accessories_to_upper(&d.strip, &refs),
            Command::NewTerminals => {
                let strip = self
                    .strip_named(&d.strip)
                    .ok_or("The strip no longer exists")?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let syntax = self.page_structure.syntax.clone();
                let full = strip
                    .definition
                    .or(strip.terminals.first().copied())
                    .and_then(|f| doc.get(f))
                    .map(|o| {
                        seized_core::device_tag::full(
                            &seized_core::device_tag::blocks_of(o),
                            &syntax,
                        )
                    })
                    .unwrap_or_default();
                let mut n = crate::terminal_devices_ui::NewTerminals::for_strip(full, true);
                n.after = sel.last().copied();
                d.new_terminals = Some(Box::new(n));
                Ok(())
            }
            Command::GenerateTemplates | Command::DeleteTemplates => {
                let strip = self
                    .strip_named(&d.strip)
                    .ok_or("The strip no longer exists")?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let (changes, label) = if cmd == Command::GenerateTemplates {
                    (
                        seized_core::terminal_devices::generate_templates(doc, &strip, &sel)?,
                        "Generate function templates",
                    )
                } else {
                    (
                        seized_core::terminal_devices::delete_templates(doc, &strip, &sel),
                        "Delete function templates",
                    )
                };
                self.strip_step(label, changes)
            }
            Command::TerminalsFromTemplates => {
                let templates: Vec<ObjectId> = {
                    let doc = &self.session().ok_or("no project is open")?.doc;
                    refs.iter()
                        .copied()
                        .chain(sel.iter().copied())
                        .filter(|id| {
                            doc.get(*id)
                                .is_some_and(|o| o.class == seized_core::function_template::CLASS)
                        })
                        .collect()
                };
                if templates.is_empty() {
                    return Err("Select a free function template".into());
                }
                let mut changes = Vec::new();
                let c = self.completion();
                let p = self.project.as_ref().ok_or("no project is open")?;
                let strip = self
                    .strip_named(&d.strip)
                    .ok_or("The strip no longer exists")?;
                for t in templates {
                    let (_, ch) = seized_core::terminal_devices::terminal_from_template(
                        &p.session.doc,
                        p.root,
                        &strip,
                        t,
                        &c,
                    )?;
                    changes.extend(ch);
                }
                d.selected.clear();
                self.strip_step("Generate terminal", changes)
            }
            Command::Move(by) => self.move_strip_rows(&d.strip, &sel, by),
            Command::Sort(how) => self.sort_strip(&d.strip, how),
            Command::MultiLevel(levels) => self.generate_multi_level(&sel, levels),
            Command::DisconnectMultiLevel => self.disconnect_multi_level(&sel),
            Command::Jumper { internal } => self.manual_saddle_jumper(&sel, internal),
            Command::DeleteJumpers { internal } => {
                self.delete_manual_saddle_jumpers(&sel, internal)
            }
            Command::Swap => self.swap_strip_sides(&sel),
            Command::SwapPoints => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let changes = se::swap_points(doc, &d.points);
                self.strip_step("Swap internal and external", changes)
            }
            Command::Shift(by) => self.shift_strip(&d.strip, &sel, by),
            Command::Number => {
                let sel = if sel.is_empty() {
                    self.strip_named(&d.strip)
                        .map(|s| s.terminals)
                        .unwrap_or_default()
                } else {
                    sel
                };
                let mut n = self.number_dialog(sel);
                if !d.selected.is_empty() {
                    n.options.extent = seized_core::terminal_numbering::Extent::Selected;
                }
                d.numbering = Some(n);
                Ok(())
            }
            Command::GoTo => {
                let first = sel.first().copied().ok_or("Select a terminal")?;
                self.go_to_function(first)
            }
        }
    }
}

impl AppState {
    /// The columns of the current scheme.
    fn strip_columns(&self) -> Vec<Column> {
        let schemes = column_schemes(&self.settings);
        let current = self.settings.text(CURRENT_SETTING);
        let keys = schemes
            .get(&current)
            .or_else(|| schemes.get(DEFAULT_SCHEME))
            .map(|s| s.value.clone())
            .unwrap_or_default();
        keys.iter().filter_map(|k| Column::of(k)).collect()
    }

    /// The strip of `id` (a terminal or strip definition), else of the first selected
    /// terminal.
    pub fn strip_editor_for(&self, id: Option<ObjectId>) -> Result<StripEditor, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let id = id
            .or_else(|| self.selected_terminals().first().copied())
            .ok_or("Select a terminal or a terminal strip")?;
        let strip = t::strip_of(doc, id, &c).ok_or("Select a terminal or a terminal strip")?;
        Ok(StripEditor {
            strip: strip.key,
            designations: Default::default(),
            descriptions: Default::default(),
            graphics: Default::default(),
            by_point: false,
            points: Vec::new(),
            row_height: 0.0,
            selected: self
                .selected_terminals()
                .into_iter()
                .filter(|x| strip.terminals.contains(x))
                .collect(),
            columns: self.strip_columns(),
            configure: None,
            numbering: None,
            accessory_chooser: None,
            new_terminals: None,
            shift: 1,
            levels: 2,
            error: None,
        })
    }

    fn strip_named(&self, key: &str) -> Option<Strip> {
        let doc = &self.session()?.doc;
        t::strips(doc, &self.completion())
            .into_iter()
            .find(|s| s.key == key)
    }

    /// Adds the alignable accessories `parts` to the areas of the selected terminals
    /// `selected` of strip `key`, each after the last selected terminal of its area
    /// (TRM-031: several marked terminals each take them).
    pub fn add_strip_accessories(
        &mut self,
        key: &str,
        selected: &[ObjectId],
        parts: &[(String, String)],
    ) -> Result<(), String> {
        use seized_core::terminal_devices as td;
        let strip = self.strip_named(key).ok_or("The strip no longer exists")?;
        let db = self.parts_database()?;
        let central = db.session.doc.clone();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut at = Vec::new();
        for (owner, area) in td::area_owners(doc, &strip) {
            let Some(last) = area.iter().rposition(|t| selected.contains(t)) else {
                continue;
            };
            let owner = owner.ok_or("The area has no main terminal or strip definition")?;
            at.push((owner, last + 1));
        }
        if at.is_empty() {
            return Err("Select a terminal".into());
        }
        let changes = td::add_accessories(doc, &central, &at, parts)?;
        self.strip_step("Add alignable accessories", changes)
    }

    /// Moves the accessory rows `refs` by `by` places within their areas (TRM-031).
    fn move_strip_accessories(
        &mut self,
        key: &str,
        refs: &[ObjectId],
        by: i64,
    ) -> Result<(), String> {
        use seized_core::terminal_devices as td;
        let strip = self.strip_named(key).ok_or("The strip no longer exists")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let owners = td::area_owners(doc, &strip);
        let changes = refs
            .iter()
            .flat_map(|r| {
                let owner = doc.get(*r).and_then(|o| o.parent);
                let len = owners
                    .iter()
                    .find(|(o, _)| *o == owner)
                    .map_or(0, |(_, a)| a.len());
                td::move_accessory(doc, *r, len, by)
            })
            .collect();
        self.strip_step("Move", changes)
    }

    /// The accessories `refs` to the main terminal above their areas (TRM-030).
    fn accessories_to_upper(&mut self, key: &str, refs: &[ObjectId]) -> Result<(), String> {
        // One accessory at a time: each reads the part entries the last one left.
        for r in refs {
            let strip = self.strip_named(key).ok_or("The strip no longer exists")?;
            let doc = &self.session().ok_or("no project is open")?.doc;
            let changes = seized_core::terminal_devices::to_upper_owner(doc, &strip, *r)?
                .ok_or("There is no main terminal above")?;
            self.strip_step(
                "Enter alignable accessories at upper main terminal",
                changes,
            )?;
        }
        Ok(())
    }

    /// Runs a strip command's changes as one step.
    fn strip_step(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        // The update (CON-036) derives the jumpers of the new order.
        self.commit_connections(label, changes)
    }

    /// Writes the dialog's edited designations (TRM-029).
    pub fn apply_strip_editor(&mut self, d: &mut StripEditor) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        // A distributed terminal's row stands for its associated ones: they all take it.
        let changes: Vec<_> = d
            .designations
            .iter()
            .filter_map(|(id, v)| doc.get(*id).map(|o| (o, v)))
            .filter(|(o, v)| t::designation(o) != v.as_str())
            .flat_map(|(o, v)| {
                seized_core::distributed::group_of(doc, o)
                    .into_iter()
                    .map(move |id| {
                        seized_core::command::Change::set(
                            id,
                            t::DESIGNATION_KEY,
                            Value::Text(v.clone()),
                        )
                    })
            })
            .collect();
        let mut changes = changes;
        // TRM-029: descriptions, one per connection point.
        for (id, text) in &d.descriptions {
            let Some(o) = doc.get(*id) else { continue };
            let lines: Vec<&str> = text.split('¶').collect();
            for k in 1..=Function(o).point_count() {
                let new = lines.get(k - 1).map(|l| l.trim()).unwrap_or("");
                let old = o
                    .props
                    .get(function::POINT_DESCRIPTION, k as u16)
                    .and_then(Value::as_text)
                    .unwrap_or("");
                if old != new {
                    changes.push(seized_core::command::Change::SetProp {
                        id: *id,
                        key: function::POINT_DESCRIPTION.into(),
                        slot: k as u16,
                        value: (!new.is_empty()).then(|| Value::Text(new.to_string())),
                    });
                }
            }
        }
        // TRM-029: the values a form's assignments replace by graphics (MD-041).
        for ((id, n), text) in &d.graphics {
            let Some(o) = doc.get(*id) else { continue };
            let new = text.trim();
            if graphical_display(o, *n) != new {
                changes.push(seized_core::command::Change::SetProp {
                    id: *id,
                    key: GRAPHICAL_DISPLAY_KEY.into(),
                    slot: u16::from(*n),
                    value: (!new.is_empty()).then(|| Value::Text(new.to_string())),
                });
            }
        }
        d.designations.clear();
        d.descriptions.clear();
        d.graphics.clear();
        self.strip_step("Edit terminal strip", changes)
    }

    pub fn sort_strip(&mut self, key: &str, how: Sort) -> Result<(), String> {
        let s = self.strip_named(key).ok_or("The strip no longer exists")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = se::sort(doc, &s, how, &self.completion(), &self.page_structure);
        self.strip_step("Sort terminal strip", changes)
    }

    pub fn move_strip_rows(
        &mut self,
        key: &str,
        selected: &[ObjectId],
        by: i64,
    ) -> Result<(), String> {
        let s = self.strip_named(key).ok_or("The strip no longer exists")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = se::move_rows(doc, &s, selected, by, &self.completion());
        self.strip_step("Move terminals", changes)
    }

    pub fn shift_strip(&mut self, key: &str, selected: &[ObjectId], by: i64) -> Result<(), String> {
        let s = self.strip_named(key).ok_or("The strip no longer exists")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = se::shift(doc, &s, selected, by);
        self.strip_step("Move terminal designations", changes)
    }

    pub fn swap_strip_sides(&mut self, selected: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = se::swap_sides(doc, selected);
        self.strip_step("Swap internal and external", changes)
    }

    /// The text of `column` for terminal `o` of strip row `row`; `members`: the associated
    /// distributed terminals the row stands for, if any.
    fn cell(
        &self,
        o: &Object,
        column: Column,
        row: usize,
        manual: &[j::Manual],
        members: &[ObjectId],
    ) -> (String, Option<egui::Color32>) {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Default::default();
        };
        let f = Function(o);
        let logic = f.logic();
        let side = |internal: bool| -> Vec<usize> {
            (0..logic.len())
                .filter(|k| logic[*k].internal == internal)
                .map(|k| k + 1)
                .collect()
        };
        let targets = |internal: bool| {
            let points = side(internal);
            seized_core::connection::connections(doc)
                .filter_map(|c| {
                    let (s, e) = (c.source()?, c.target()?);
                    let other = if s.function == o.id && points.contains(&s.point) {
                        e
                    } else if e.function == o.id && points.contains(&e.point) {
                        s
                    } else {
                        return None;
                    };
                    (!c.0
                        .text(seized_core::connection::DEFINITION_KEY)
                        .contains("jumper"))
                    .then(|| crate::definition_point_ui::end_label(self, Some(other)))
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let jumpers = |internal: bool| -> (String, Option<egui::Color32>) {
            let points = side(internal);
            let mut parts: Vec<String> = Vec::new();
            let mut automatic = false;
            if j::is_capable(o) {
                parts.push("•".into());
            }
            for c in seized_core::connection::connections(doc) {
                let def = c.0.text(seized_core::connection::DEFINITION_KEY);
                let (Some(s), Some(e)) = (c.source(), c.target()) else {
                    continue;
                };
                let other = if s.function == o.id && points.contains(&s.point) {
                    e
                } else if e.function == o.id && points.contains(&e.point) {
                    s
                } else {
                    continue;
                };
                let mark = if def.ends_with(j::DIRECT) {
                    "=".to_string()
                } else if def.ends_with(j::SADDLE) || def.ends_with(j::SWITCHING) {
                    automatic = true;
                    "-".to_string()
                } else {
                    continue;
                };
                let name = doc.get(other.function).map_or("", t::designation);
                parts.push(format!("{mark}{name}"));
            }
            for m in manual
                .iter()
                .filter(|m| m.from == o.id && m.internal == internal)
            {
                let name =
                    m.to.and_then(|x| doc.get(x))
                        .map_or("?".to_string(), |x| t::designation(x).to_string());
                parts.push(format!("+{name}"));
            }
            (
                parts.join(" "),
                automatic.then_some(egui::Color32::from_rgb(200, 40, 40)),
            )
        };
        let flag = |key: &str| matches!(o.get(key), Some(Value::Bool(true)));
        let text = match column {
            Column::Status => if f.is_placed(doc) {
                "placed"
            } else {
                "unplaced"
            }
            .to_string(),
            Column::Row => (row + 1).to_string(),
            Column::TargetExternal => targets(false),
            Column::TargetInternal => targets(true),
            Column::SaddleExternal => return jumpers(false),
            Column::SaddleInternal => return jumpers(true),
            Column::Definition => f
                .definition()
                .map(|d| d.name().to_string())
                .unwrap_or_default(),
            Column::Placement => o
                .parent
                .and_then(|p| doc.get(p))
                .filter(|p| p.class == seized_core::props::class::PAGE)
                .map(|p| seized_core::page::PageRef(p).name().to_string())
                .unwrap_or_default(),
            Column::MainTerminal => if t::is_main(o) { "x" } else { "" }.to_string(),
            Column::PreviewAccessories => {
                seized_core::terminal_devices::preview_accessories(doc, o.id).join(", ")
            }
            Column::PartVariant => seized_core::part_reference::rows(doc, o.id)
                .first()
                .map(|r| r.variant.clone())
                .unwrap_or_default(),
            Column::Led => if flag("terminal_with_led") { "x" } else { "" }.to_string(),
            Column::CheckMessages | Column::CheckStatus | Column::CheckText => {
                // The terminal's messages, the most severe first (TRM-029).
                let mut own: Vec<seized_core::check::Message> = seized_core::check::messages(doc)
                    .into_iter()
                    .filter(|m| m.object == Some(o.id))
                    .collect();
                own.sort_by_key(|m| seized_core::format::Choice::code(m.category));
                match (column, own.first()) {
                    (_, None) => String::new(),
                    (Column::CheckMessages, Some(_)) => "x".to_string(),
                    (Column::CheckStatus, Some(m)) => {
                        crate::messages_ui::icon(m.category).to_string()
                    }
                    (_, Some(m)) => seized_core::check::rule(m.number)
                        .map_or_else(String::new, |r| {
                            seized_core::check::render(self.i18n.tr(r.text()), &m.args)
                        }),
                }
            }
            Column::PartNumber(n) => seized_core::part_reference::rows(doc, o.id)
                .get(usize::from(n).saturating_sub(1))
                .map(|r| r.number.clone())
                .unwrap_or_default(),
            Column::Designation => t::designation(o).to_string(),
            Column::Level => t::level(o).to_string(),
            Column::PointDesignations => {
                let own = [o.id];
                let all = if members.is_empty() {
                    &own[..]
                } else {
                    members
                };
                all.iter()
                    .filter_map(|m| doc.get(*m))
                    .flat_map(|m| {
                        (1..=Function(m).point_count()).filter_map(|k| {
                            m.props
                                .get(seized_core::symbol::POINT_DESIGNATION, k as u16)
                                .and_then(Value::as_text)
                                .filter(|x| !x.is_empty())
                                .map(str::to_string)
                        })
                    })
                    .collect::<Vec<_>>()
                    .join("¶")
            }
            Column::FunctionText => match o.get(function::FUNCTION_TEXT_KEY) {
                Some(Value::MlText(m)) => m.get(&self.lang, &self.lang).unwrap_or("").to_string(),
                Some(v) => v.as_text().unwrap_or("").to_string(),
                None => String::new(),
            },
            Column::PotentialType => {
                let mut kinds: Vec<_> = logic.iter().map(|l| l.potential).collect();
                kinds.dedup();
                match kinds.as_slice() {
                    [one] => format!("{one:?}"),
                    _ => "Undefined".into(),
                }
            }
            Column::Category => {
                let k = o.get(t::CATEGORY_KEY).and_then(Value::as_int).unwrap_or(0);
                t::CATEGORIES
                    .get(k as usize)
                    .copied()
                    .unwrap_or("")
                    .to_string()
            }
            Column::Opened => if flag(j::OPENED_KEY) { "x" } else { "" }.to_string(),
            Column::SwitchingExternal => if j::closed(o, false) {
                "Closed"
            } else {
                "Open"
            }
            .to_string(),
            Column::SwitchingInternal => {
                if j::closed(o, true) { "Closed" } else { "Open" }.to_string()
            }
            Column::SwitchingLock => if flag(j::SWITCHING_LOCK_KEY) { "x" } else { "" }.to_string(),
            Column::Distributed => if seized_core::distributed::is_distributed(o) {
                "x"
            } else {
                ""
            }
            .to_string(),
            // TRM-029: the cable (DT and colour/number) of a side's connections.
            Column::CableExternal | Column::CableInternal => {
                let internal = column == Column::CableInternal;
                se::connections_at(doc, o, Some(internal))
                    .iter()
                    .filter(|k| {
                        !k.0.text(seized_core::identifier::Block::Device.key())
                            .is_empty()
                    })
                    .map(|k| {
                        let dt = seized_core::device_tag::full(
                            &seized_core::device_tag::blocks_of(k.0),
                            &self.completion().syntax,
                        );
                        let color = k.0.text(seized_core::connection_data::COLOR_KEY);
                        if color.is_empty() {
                            dt
                        } else {
                            format!("{dt} {color}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            }
            Column::ConnectionDesignation | Column::ConnectionColor | Column::CrossSection => {
                let text = |k: &seized_core::connection::ConnectionRef<'_>| match column {
                    Column::ConnectionDesignation => {
                        k.0.text(seized_core::connection_data::DESIGNATION_KEY)
                            .to_string()
                    }
                    Column::ConnectionColor => {
                        k.0.text(seized_core::connection_data::COLOR_KEY)
                            .to_string()
                    }
                    _ => seized_core::connection_data::cross_section_text(k.0),
                };
                se::connections_at(doc, o, None)
                    .iter()
                    .map(text)
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ")
            }
            // TRM-013: the slot of its saddle jumpers.
            Column::SaddleSlot => se::connections_at(doc, o, None)
                .iter()
                .filter(|k| {
                    k.0.text(seized_core::connection::DEFINITION_KEY)
                        .ends_with(j::SADDLE)
                })
                .map(|k| match j::slot(k.0) {
                    0 => "Automatic".to_string(),
                    n => n.to_string(),
                })
                .collect::<Vec<_>>()
                .join(", "),
            Column::PlcAddress => seized_core::plc_symbolic::connected_address(doc, o),
            Column::PointDescriptions => point_descriptions(o),
            Column::GraphicalDisplay(n) => graphical_display(o, n),
            Column::BlockProperty(n) => self
                .derived()
                .and_then(|ctx| {
                    seized_core::derived::value(
                        &ctx,
                        o,
                        seized_core::block_format::VALUE_KEY,
                        u16::from(n),
                    )
                    .map(|v| v.display(&ctx.display))
                })
                .unwrap_or_default(),
        };
        (text, None)
    }
}

/// The connection-point-oriented view (TRM-030): a row per connection point of each
/// terminal, the unconnected ones included, with its side and targets; selecting rows marks
/// the points Swap acts on.
fn point_table(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut StripEditor,
    devices: &[Vec<ObjectId>],
) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let c = state.completion();
    let designation_of = |g: &Object, point: usize| {
        g.props
            .get(seized_core::symbol::POINT_DESIGNATION, point as u16)
            .and_then(Value::as_text)
            .unwrap_or("")
            .to_string()
    };
    egui::ScrollArea::both()
        .id_salt("strip_points")
        .max_height(420.0)
        .show(ui, |ui| {
            egui::Grid::new("strip_point_rows")
                .num_columns(4)
                .striped(true)
                .min_row_height(d.row_height)
                .show(ui, |ui| {
                    for h in ["Terminal designation", "Connection point", "Side", "Target"] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for id in devices.iter().flatten() {
                        let Some(o) = doc.get(*id) else { continue };
                        for (k, l) in Function(o).logic().iter().enumerate() {
                            let point = k + 1;
                            let on = d.points.contains(&(*id, point));
                            if ui.selectable_label(on, t::designation(o)).clicked() {
                                if on {
                                    d.points.retain(|p| *p != (*id, point));
                                } else {
                                    d.points.push((*id, point));
                                }
                            }
                            let designation = designation_of(o, point);
                            ui.weak(if designation.is_empty() {
                                point.to_string()
                            } else {
                                designation
                            });
                            ui.weak(i.tr(if l.internal { "Internal" } else { "External" }));
                            let end = seized_core::connection::End {
                                function: *id,
                                point,
                            };
                            let targets: Vec<String> = seized_core::connection::connections(doc)
                                .filter_map(|x| {
                                    let other = if x.source() == Some(end) {
                                        x.target()
                                    } else if x.target() == Some(end) {
                                        x.source()
                                    } else {
                                        None
                                    }?;
                                    let g = doc.get(other.function)?;
                                    let dt = seized_core::device_tag::full(
                                        &seized_core::device_tag::blocks_of(g),
                                        &c.syntax,
                                    );
                                    Some(format!("{dt}:{}", designation_of(g, other.point)))
                                })
                                .collect();
                            ui.weak(targets.join(", "));
                            ui.end_row();
                        }
                    }
                });
        });
}

/// A function's connection point descriptions, separated by ¶ as the designations column
/// shows them.
fn point_descriptions(o: &Object) -> String {
    (1..=Function(o).point_count())
        .map(|k| {
            o.props
                .get(function::POINT_DESCRIPTION, k as u16)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("¶")
}

/// The Edit terminal strip dialog; true when it closes.
/// The alignable accessories of `strip` by the terminal row they follow, and those before
/// the first terminal of an area by that terminal (TRM-031, ADR-0073).
type AccessoryRows =
    std::collections::HashMap<ObjectId, Vec<seized_core::terminal_devices::Accessory>>;

fn accessory_rows(
    doc: &seized_core::object::Document,
    strip: &Strip,
) -> (AccessoryRows, AccessoryRows) {
    use seized_core::terminal_devices::StripRow;
    let (mut before, mut after) = (AccessoryRows::new(), AccessoryRows::new());
    let mut pending = Vec::new();
    let mut last: Option<ObjectId> = None;
    for r in seized_core::terminal_devices::strip_rows(doc, strip) {
        match r {
            StripRow::Terminal(t) => {
                if !pending.is_empty() {
                    before.insert(t, std::mem::take(&mut pending));
                }
                last = Some(t);
            }
            // Accessories ahead of an area's first terminal wait for it.
            StripRow::Accessory(a) if a.place == Some(0) => pending.push(a),
            StripRow::Accessory(a) => match last {
                Some(t) => after.entry(t).or_default().push(a),
                None => pending.push(a),
            },
        }
    }
    (before, after)
}

/// Add alignable accessories' part chooser (TRM-031): OK adds the chosen parts.
fn accessory_chooser(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut StripEditor) {
    let Some(mut ed) = d.accessory_chooser.take() else {
        return;
    };
    let mut keep = true;
    let mut chosen = None;
    egui::Window::new(i.tr("Add alignable accessories"))
        .id(egui::Id::unique("strip_accessory_chooser"))
        .default_size([520.0, 520.0])
        .show(ctx, |ui| {
            crate::parts_editor::toolbar(state, ui, i, &mut ed);
            ui.separator();
            crate::parts_editor::navigation(state, ui, i, &mut ed);
            ui.separator();
            match crate::parts_editor::chooser_ok_cancel(ui, i, &mut ed) {
                Some(true) => {
                    chosen = Some(state.parts_chosen(&ed));
                    keep = false;
                }
                Some(false) => keep = false,
                None => {}
            }
        });
    if let Some(ids) = chosen {
        let parts: Vec<(String, String)> = state.parts.as_ref().map_or_else(Vec::new, |db| {
            ids.iter()
                .filter_map(|id| db.session.doc.get(*id))
                .map(|o| {
                    let p = seized_core::parts::Part(o);
                    (p.number().to_string(), p.variant().to_string())
                })
                .collect()
        });
        let selected: Vec<ObjectId> = d.selected.clone();
        if let Err(e) = state.add_strip_accessories(&d.strip, &selected, &parts) {
            d.error = Some(i.tr(&e).to_string());
        }
    }
    if keep {
        d.accessory_chooser = Some(ed);
    }
}

pub fn editor_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut StripEditor) -> bool {
    // A wide table: as wide as the window allows, the columns scrolling beyond.
    ui.set_width((ui.ctx().content_rect().width() - 120.0).clamp(480.0, 1200.0));
    if let Some(n) = &mut d.numbering {
        if crate::terminal_numbering_ui::number_ui(state, ui, i, n) {
            d.numbering = None;
            d.designations.clear();
        }
        return false;
    }
    if let Some(n) = &mut d.new_terminals {
        if crate::terminal_devices_ui::dialog_ui(state, ui, i, n) {
            d.new_terminals = None;
        }
        return false;
    }
    if let Some(cfg) = &mut d.configure {
        if columns_ui(state, ui, i, cfg) {
            d.configure = None;
            d.columns = state.strip_columns();
        }
        return false;
    }
    let Some(strip) = state.strip_named(&d.strip) else {
        ui.weak(i.tr("The strip no longer exists"));
        return crate::app::ok_cancel(ui, i, "OK").is_some();
    };
    let c = state.completion();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let devices = se::devices(doc, &strip, &c);
    let index = j::Index::of(doc, &c);
    let manual = j::manual(doc, &index);
    let mut ask: Option<Command> = None;
    // The toolbar (TRM-030).
    ui.horizontal_wrapped(|ui| {
        let any = !d.selected.is_empty();
        if ui.add_enabled(any, egui::Button::new(i.tr("Up"))).clicked() {
            ask = Some(Command::Move(-1));
        }
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Down")))
            .clicked()
        {
            ask = Some(Command::Move(1));
        }
        ui.menu_button(i.tr("Sort"), |ui| {
            for how in Sort::ALL {
                if ui.button(i.tr(how.label())).clicked() {
                    ask = Some(Command::Sort(how));
                    ui.close();
                }
            }
        });
        crate::widgets::form_menu_button(ui, i.tr("Multi-level terminals"), |ui| {
            if ui
                .add_enabled(
                    any,
                    egui::Button::new(i.tr("Generate multi-level terminal")),
                )
                .clicked()
            {
                ask = Some(Command::MultiLevel(None));
                ui.close();
            }
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Number of levels"));
                ui.add(egui::DragValue::new(&mut d.levels).range(2..=9))
                    .labelled_by(l.id);
            });
            if ui
                .add_enabled(
                    any,
                    egui::Button::new(i.tr("Generate multi-level terminals")),
                )
                .clicked()
            {
                ask = Some(Command::MultiLevel(Some(d.levels)));
                ui.close();
            }
            if ui
                .add_enabled(
                    any,
                    egui::Button::new(i.tr("Disconnect multi-level terminals")),
                )
                .clicked()
            {
                ask = Some(Command::DisconnectMultiLevel);
                ui.close();
            }
        });
        ui.menu_button(i.tr("Manual saddle jumpers"), |ui| {
            for (label, internal, delete) in [
                ("Create (external)", false, false),
                ("Create (internal)", true, false),
                ("Delete (external)", false, true),
                ("Delete (internal)", true, true),
            ] {
                if ui
                    .add_enabled(any, egui::Button::new(i.tr(label)))
                    .clicked()
                {
                    ask = Some(if delete {
                        Command::DeleteJumpers { internal }
                    } else {
                        Command::Jumper { internal }
                    });
                    ui.close();
                }
            }
        });
        if ui
            .add_enabled(
                any,
                egui::Button::new(i.tr("Terminal: Swap internal/external")),
            )
            .clicked()
        {
            ask = Some(Command::Swap);
        }
        let l = ui.label(i.tr("By how many"));
        ui.add(egui::DragValue::new(&mut d.shift).range(-999..=999))
            .labelled_by(l.id);
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Move")))
            .clicked()
        {
            ask = Some(Command::Shift(d.shift));
        }
        // Go to (graphic) closes the dialog.
        let placed = d
            .selected
            .first()
            .and_then(|x| doc.get(*x))
            .is_some_and(|o| Function(o).is_placed(doc));
        if ui
            .add_enabled(placed, egui::Button::new(i.tr("Go to (graphic)")))
            .clicked()
        {
            ask = Some(Command::GoTo);
        }
        if ui.button(i.tr("Number terminals…")).clicked() {
            ask = Some(Command::Number);
        }
        if ui.button(i.tr("New terminals (devices)…")).clicked() {
            ask = Some(Command::NewTerminals);
        }
        // TRM-030, TRM-031: alignable accessories, selected as rows of their own.
        let accessory_selected = d.selected.iter().any(|x| {
            doc.get(*x)
                .is_some_and(|o| o.class == seized_core::part_reference::CLASS)
        });
        ui.menu_button(i.tr("Alignable accessories"), |ui| {
            if ui
                .add_enabled(any, egui::Button::new(i.tr("Add alignable accessories…")))
                .clicked()
            {
                ask = Some(Command::AddAccessories);
                ui.close();
            }
            if ui
                .add_enabled(
                    accessory_selected,
                    egui::Button::new(i.tr("Delete alignable accessories")),
                )
                .clicked()
            {
                ask = Some(Command::DeleteAccessories);
                ui.close();
            }
            if ui
                .add_enabled(
                    accessory_selected,
                    egui::Button::new(i.tr("Enter alignable accessories at upper main terminal")),
                )
                .clicked()
            {
                ask = Some(Command::UpperMainTerminal);
                ui.close();
            }
        });
        // TRM-006: the legacy structure's function templates on the strip definition.
        ui.menu_button(i.tr("Function templates"), |ui| {
            for (label, cmd) in [
                ("Generate function templates", Command::GenerateTemplates),
                ("Delete function templates", Command::DeleteTemplates),
                ("Generate terminal", Command::TerminalsFromTemplates),
            ] {
                if ui
                    .add_enabled(any, egui::Button::new(i.tr(label)))
                    .clicked()
                {
                    ask = Some(cmd);
                    ui.close();
                }
            }
        });
        ui.checkbox(&mut d.by_point, i.tr("Connection-point-oriented"));
        if ui
            .add_enabled(
                d.by_point && !d.points.is_empty(),
                egui::Button::new(i.tr("Connection point: Swap internal/external")),
            )
            .clicked()
        {
            ask = Some(Command::SwapPoints);
        }
        let l = ui.label(i.tr("Row height"));
        ui.add(egui::DragValue::new(&mut d.row_height).range(0.0..=80.0))
            .labelled_by(l.id)
            .on_hover_text(i.tr("0 follows the font"));
        if ui.button(i.tr("Columns…")).clicked() {
            d.configure = Some(ColumnsDialog {
                schemes: column_schemes(&state.settings),
                scheme: Some(state.settings.text(CURRENT_SETTING)).filter(|x| !x.is_empty()),
                selected: None,
                name: String::new(),
                description: String::new(),
            });
        }
    });
    ui.separator();
    // TRM-030: the connection-point-oriented view, a row per connection point.
    if d.by_point {
        point_table(state, ui, i, d, &devices);
    } else {
        // The table (TRM-029): a row per terminal, devices together.
        egui::ScrollArea::both()
            .id_salt("strip_editor")
            .max_height(420.0)
            .show(ui, |ui| {
                if d.row_height > 0.0 {
                    ui.spacing_mut().interact_size.y = d.row_height;
                }
                egui::Grid::new("strip_rows")
                    .num_columns(d.columns.len())
                    .striped(true)
                    .min_row_height(d.row_height)
                    .show(ui, |ui| {
                        // The header labels the column's edit fields.
                        let mut header = egui::Id::NULL;
                        for col in &d.columns {
                            let r = ui.strong(i.tr(&col.label()));
                            if *col == Column::Designation {
                                header = r.id;
                            }
                        }
                        ui.end_row();
                        // TRM-031: alignable accessories as rows of their own, shaded, before
                        // or after the terminals of their areas.
                        let (before, after) = accessory_rows(doc, &strip);
                        let accessory_row = |ui: &mut egui::Ui,
                                             d: &mut StripEditor,
                                             a: &seized_core::terminal_devices::Accessory| {
                            let on = d.selected.contains(&a.reference);
                            let number = doc
                                .get(a.reference)
                                .map(|r| r.text(seized_core::part_reference::NUMBER_KEY))
                                .unwrap_or_default()
                                .to_string();
                            let fill = ui.visuals().faint_bg_color;
                            for col in &d.columns {
                                let text = match col {
                                    Column::Designation => number.clone(),
                                    Column::PartNumber(1) => number.clone(),
                                    Column::Row => {
                                        if a.place == Some(0) { "⏷" } else { "⏶" }.to_string()
                                    }
                                    _ => String::new(),
                                };
                                let r = egui::Frame::new()
                                    .fill(fill)
                                    .show(ui, |ui| {
                                        ui.selectable_label(on, egui::RichText::new(text).italics())
                                    })
                                    .inner;
                                if r.clicked() {
                                    if !ui.input(|inp| inp.modifiers.command) {
                                        d.selected.clear();
                                    }
                                    if on {
                                        d.selected.retain(|x| *x != a.reference);
                                    } else {
                                        d.selected.push(a.reference);
                                    }
                                }
                            }
                            ui.end_row();
                        };
                        for (row, device) in devices.iter().enumerate() {
                            // TRM-017: associated distributed terminals are one row.
                            let distributed = device.len() > 1
                                && doc
                                    .get(device[0])
                                    .is_some_and(seized_core::distributed::is_distributed);
                            let shown = if distributed {
                                &device[..1]
                            } else {
                                &device[..]
                            };
                            for id in shown {
                                for a in before.get(id).into_iter().flatten() {
                                    accessory_row(ui, d, a);
                                }
                                let Some(o) = doc.get(*id) else { continue };
                                for col in &d.columns {
                                    if *col == Column::PointDescriptions {
                                        let v = d
                                            .descriptions
                                            .entry(*id)
                                            .or_insert_with(|| point_descriptions(o));
                                        ui.add(egui::TextEdit::singleline(v).desired_width(120.0))
                                            .labelled_by(header)
                                            .on_hover_text(i.tr("One description per connection point, separated by ¶"));
                                        continue;
                                    }
                                    if let Column::GraphicalDisplay(n) = *col {
                                        let v = d
                                            .graphics
                                            .entry((*id, n))
                                            .or_insert_with(|| graphical_display(o, n));
                                        ui.add(egui::TextEdit::singleline(v).desired_width(60.0))
                                            .labelled_by(header);
                                        continue;
                                    }
                                    if *col == Column::Designation {
                                        let v = d
                                            .designations
                                            .entry(*id)
                                            .or_insert_with(|| t::designation(o).to_string());
                                        ui.add(egui::TextEdit::singleline(v).desired_width(60.0))
                                            .labelled_by(header);
                                        continue;
                                    }
                                    let (text, color) = state.cell(
                                        o,
                                        *col,
                                        row,
                                        &manual,
                                        if distributed { device } else { &[] },
                                    );
                                    let empty = text.is_empty();
                                    let mut rich = egui::RichText::new(text);
                                    rich = match color {
                                        Some(c) => rich.color(c),
                                        // TRM-029: cells that cannot be edited are greyed.
                                        None if !col.editable() => rich.weak(),
                                        None => rich,
                                    };
                                    let on = d.selected.contains(id);
                                    let r = ui.selectable_label(on, rich);
                                    // An empty cell is named by its column.
                                    if empty {
                                        let name = i.tr(&col.label()).to_string();
                                        r.widget_info(|| {
                                            egui::WidgetInfo::selected(
                                                egui::Role::Button,
                                                true,
                                                on,
                                                &name,
                                            )
                                        });
                                    }
                                    if r.clicked() {
                                        let add = ui.input(|inp| inp.modifiers.command);
                                        if !add {
                                            d.selected.clear();
                                        }
                                        if on && add {
                                            d.selected.retain(|x| x != id);
                                        } else if !d.selected.contains(id) {
                                            d.selected.push(*id);
                                        }
                                    }
                                }
                                ui.end_row();
                                for a in after.get(id).into_iter().flatten() {
                                    accessory_row(ui, d, a);
                                }
                            }
                        }
                        // TRM-006: the device definition's free templates, placeable again.
                        let free = state
                            .strip_named(&d.strip)
                            .map(|s| seized_core::terminal_devices::legacy_pairs(doc, &s).1)
                            .unwrap_or_default();
                        for tid in free {
                            let Some(tpl) = doc.get(tid) else { continue };
                            let on = d.selected.contains(&tid);
                            for col in &d.columns {
                                let text = match col {
                                    Column::Status => i.tr("Free function template").to_string(),
                                    Column::Designation => tpl
                                        .text(seized_core::terminal_devices::TEMPLATE_DESIGNATION_KEY)
                                        .to_string(),
                                    Column::Definition => seized_core::function_definitions::library()
                                        .get(tpl.text(seized_core::function_template::DEFINITION_KEY))
                                        .map(|x| x.name().to_string())
                                        .unwrap_or_default(),
                                    _ => String::new(),
                                };
                                if ui.selectable_label(on, egui::RichText::new(text).weak()).clicked() {
                                    if !ui.input(|inp| inp.modifiers.command) {
                                        d.selected.clear();
                                    }
                                    if on {
                                        d.selected.retain(|x| *x != tid);
                                    } else {
                                        d.selected.push(tid);
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
    }
    // TRM-029: the graphical preview shows the marked terminals' placements.
    if !d.selected.is_empty() && state.preview_ids != d.selected {
        state.preview_ids = d.selected.clone();
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    accessory_chooser(state, ui.ctx(), i, d);
    if let Some(cmd) = ask {
        let result = state.strip_command(d, cmd);
        if cmd == Command::GoTo && result.is_ok() {
            return true;
        }
        d.error = result.err().map(|e| i.tr(&e).to_string());
    }
    ui.separator();
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("OK")).clicked() {
            match state.apply_strip_editor(d) {
                Ok(()) => close = true,
                Err(e) => d.error = Some(i.tr(&e).to_string()),
            }
        }
        if ui.button(i.tr("Apply")).clicked()
            && let Err(e) = state.apply_strip_editor(d)
        {
            d.error = Some(i.tr(&e).to_string());
        }
        if ui.button(i.tr("Cancel")).clicked() {
            close = true;
        }
    });
    close
}

/// The column configuration (TRM-036); true when it closes.
fn columns_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ColumnsDialog) -> bool {
    let names: Vec<String> = d.schemes.keys().cloned().collect();
    if let Some(ask) = crate::numbering_ui::scheme_toolbar(
        ui,
        state,
        i,
        "strip_columns",
        &names,
        d.scheme.as_deref(),
        &mut d.name,
        &mut d.description,
        // TRM-036: per user; shared by exporting them.
        true,
        &[DEFAULT_SCHEME],
    ) {
        let current = d
            .scheme
            .as_ref()
            .and_then(|k| d.schemes.get(k))
            .map(|s| s.value.clone())
            .unwrap_or_else(default_columns);
        if let Err(e) = crate::numbering_ui::scheme_action(
            state,
            ask,
            &mut d.schemes,
            &mut d.scheme,
            &mut d.name,
            &mut d.description,
            &current,
            |_| Ok(()),
        ) {
            state.status = e;
        }
    }
    ui.separator();
    if let Some(s) = d.scheme.as_ref().and_then(|k| d.schemes.get_mut(k)) {
        let keys = &mut s.value;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    d.selected.is_some_and(|k| k > 0),
                    egui::Button::new(i.tr("Up")),
                )
                .clicked()
                && let Some(k) = d.selected
            {
                keys.swap(k, k - 1);
                d.selected = Some(k - 1);
            }
            if ui
                .add_enabled(
                    d.selected.is_some_and(|k| k + 1 < keys.len()),
                    egui::Button::new(i.tr("Down")),
                )
                .clicked()
                && let Some(k) = d.selected
            {
                keys.swap(k, k + 1);
                d.selected = Some(k + 1);
            }
        });
        // The chosen columns in order, then the others.
        let mut all: Vec<Column> = keys.iter().filter_map(|k| Column::of(k)).collect();
        all.extend(
            Column::ALL
                .into_iter()
                .filter(|c| !keys.iter().any(|k| *k == c.key())),
        );
        for col in all {
            let at = keys.iter().position(|k| *k == col.key());
            let mut on = at.is_some();
            ui.horizontal(|ui| {
                if ui.checkbox(&mut on, "").changed() {
                    if on {
                        keys.push(col.key().to_string());
                    } else {
                        keys.retain(|k| *k != col.key());
                    }
                }
                if ui
                    .selectable_label(at.is_some() && d.selected == at, i.tr(&col.label()))
                    .clicked()
                {
                    d.selected = at;
                }
            });
        }
    } else {
        ui.weak(i.tr("Choose a scheme"));
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let text = seized_core::numbering::write_schemes(&d.schemes);
            let result = state
                .set_setting(SCHEMES_SETTING, Value::Text(text))
                .and_then(|()| {
                    state.set_setting(
                        CURRENT_SETTING,
                        Value::Text(d.scheme.clone().unwrap_or_default()),
                    )
                });
            if let Err(e) = result {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// What the navigator asks for.
enum Ask {
    Select(ObjectId, bool),
    /// A command the navigators share.
    Common(crate::nav_commands::Common),
    Edit(ObjectId),
    /// New terminals (devices) for the strip of this full DT (TRM-033).
    NewTerminals(String),
    Sort(String, Sort),
    GoTo(ObjectId),
    Properties(Vec<ObjectId>),
    /// EDT-059: the function and its representations at once.
    PropertiesGlobal(ObjectId),
    Place(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
    Number(Vec<ObjectId>),
    New(String, String, bool),
}

/// The navigator panel (TRM-028).
/// The list view: the terminal and its function definition (TRM-028), then the configured
/// columns.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "strip_nav_list",
    class: seized_core::function::CLASS,
    titles: &["Function", "Function definition"],
};

/// The navigator's view and selection, for the shared commands.
fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
    (&mut s.strip_nav.mode, &mut s.strip_nav.selected)
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let before = state.strip_nav.selected.clone();
    show_navigator(state, ui);
    // UI-040: the graphical preview shows what a navigator selected last.
    if state.strip_nav.selected != before {
        state.preview_ids = state.strip_nav.selected.clone();
    }
}

fn show_navigator(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Terminal strips"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    ui.horizontal(|ui| {
        state.strip_nav.mode.bar(ui, &i);
        ui.separator();
        ui.selectable_value(&mut state.strip_nav.by_device, false, i.tr("DT-oriented"));
        ui.selectable_value(
            &mut state.strip_nav.by_device,
            true,
            i.tr("Device-oriented"),
        );
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.strip_nav.find)
            .labelled_by(l.id);
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Strips);
    let c = state.completion();
    let doc = &state.session().expect("checked above").doc;
    let find = state.strip_nav.find.to_lowercase();
    let strips: Vec<Strip> = t::strips(doc, &c)
        .into_iter()
        .filter(|s| find.is_empty() || s.key.to_lowercase().contains(&find))
        .filter_map(|mut s| {
            // A strip shows with its terminals passing the filter, when any does.
            s.terminals.retain(|id| {
                doc.get(*id)
                    .is_some_and(|o| state.nav_passes(crate::filter_ui::NavList::Strips, o))
            });
            (!s.terminals.is_empty() || !state.nav_filtered(crate::filter_ui::NavList::Strips))
                .then_some(s)
        })
        .collect();
    let mut ask: Option<Ask> = None;
    let nav = &state.strip_nav;
    let label = |o: &Object| {
        let mut s = format!(
            "{}:{}",
            seized_core::device_tag::shown(doc, o, &c),
            t::designation(o)
        );
        if t::level(o) > 0 {
            s.push_str(&format!(" ({})", t::level(o)));
        }
        if seized_core::distributed::is_distributed(o) {
            s.push_str(&format!(" [{}]", i.tr("distributed")));
        }
        s
    };
    let lib = seized_core::function_definitions::library();
    let row = |ui: &mut egui::Ui, o: &Object, ask: &mut Option<Ask>, text: String| {
        let on = nav.selected.contains(&o.id);
        let placed = Function(o).is_placed(doc);
        let r = ui
            .selectable_label(on, if placed { text } else { format!("({text})") })
            .interact(egui::Sense::drag());
        if r.clicked() {
            *ask = Some(Ask::Select(o.id, ui.input(|inp| inp.modifiers.command)));
        }
        if r.double_clicked() && placed {
            *ask = Some(Ask::GoTo(o.id));
        }
        // TRM-023: terminals dragged onto a page are placed, placed ones as copies.
        if r.drag_started() {
            let ids = if on { nav.selected.clone() } else { vec![o.id] };
            r.dnd_set_drag_payload(crate::device_nav::DraggedFunctions(ids));
        }
        let these = if on { nav.selected.clone() } else { vec![o.id] };
        r.context_menu(|ui| {
            for (text, a) in [
                ("Edit terminal strip…", Ask::Edit(o.id)),
                ("Properties", Ask::Properties(these.clone())),
                ("Properties (global)", Ask::PropertiesGlobal(o.id)),
                ("Number terminals…", Ask::Number(these.clone())),
            ] {
                if ui.button(i.tr(text)).clicked() {
                    *ask = Some(a);
                    ui.close();
                }
            }
            if ui
                .add_enabled(placed, egui::Button::new(i.tr("Go to (graphic)")))
                .clicked()
            {
                *ask = Some(Ask::GoTo(o.id));
                ui.close();
            }
            if ui
                .add_enabled(!placed, egui::Button::new(i.tr("Place")))
                .clicked()
            {
                *ask = Some(Ask::Place(these.clone()));
                ui.close();
            }
            if ui.button(i.tr("Delete")).clicked() {
                *ask = Some(Ask::Delete(these.clone()));
                ui.close();
            }
            if let Some(c) = crate::nav_commands::menu(
                ui,
                &i,
                &these,
                crate::nav_commands::Rows::Functions,
                Some(&nav.mode),
            ) {
                *ask = Some(Ask::Common(c));
            }
        });
    };
    let mut list_out = None;
    if nav.mode.list {
        let ids: Vec<ObjectId> = strips
            .iter()
            .flat_map(|s| s.definition.iter().chain(&s.terminals).copied())
            .filter(|id| nav.mode.shows(*id))
            .collect();
        let own = |id: ObjectId, c: usize| {
            let Some(o) = doc.get(id) else {
                return String::new();
            };
            match c {
                0 => label(o),
                _ => Function(o)
                    .definition()
                    .map(|d| d.name().to_string())
                    .unwrap_or_default(),
            }
        };
        list_out = Some(
            LIST.show(state, ui, &i, &nav.mode, &ids, own, |ui, id, text| {
                if let Some(o) = doc.get(id) {
                    row(ui, o, &mut ask, text);
                }
            }),
        );
    } else {
        egui::ScrollArea::vertical()
            .id_salt("strip_nav")
            .show(ui, |ui| {
                for s in &strips {
                    let first = s.definition.or(s.terminals.first().copied());
                    let title = first
                        .and_then(|f| doc.get(f))
                        .map(|o| seized_core::device_tag::shown(doc, o, &c))
                        .unwrap_or_else(|| s.key.clone());
                    let header = egui::CollapsingHeader::new(title)
                        .id_salt(("strip", &s.key))
                        .default_open(true)
                        .show(ui, |ui| {
                            if let Some(o) = s.definition.and_then(|d| doc.get(d)) {
                                row(
                                    ui,
                                    o,
                                    &mut ask,
                                    i.tr("Terminal strip definition").to_string(),
                                );
                            }
                            if nav.by_device {
                                for (k, device) in se::devices(doc, s, &c).iter().enumerate() {
                                    if device.len() == 1 {
                                        if let Some(o) = doc.get(device[0]) {
                                            row(ui, o, &mut ask, label(o));
                                        }
                                        continue;
                                    }
                                    let main = doc.get(device[0]).map(label).unwrap_or_default();
                                    egui::CollapsingHeader::new(main)
                                        .id_salt(("strip_device", &s.key, k))
                                        .show(ui, |ui| {
                                            for id in device {
                                                if let Some(o) = doc.get(*id) {
                                                    row(ui, o, &mut ask, label(o));
                                                }
                                            }
                                        });
                                }
                            } else {
                                for id in &s.terminals {
                                    if let Some(o) = doc.get(*id) {
                                        row(ui, o, &mut ask, label(o));
                                    }
                                }
                            }
                        });
                    let terminal_def = s
                        .terminals
                        .first()
                        .and_then(|x| doc.get(*x))
                        .map(|o| Function(o).definition_key().to_string());
                    header.header_response.context_menu(|ui| {
                        if let Some(f) = first
                            && ui.button(i.tr("Edit terminal strip…")).clicked()
                        {
                            ask = Some(Ask::Edit(f));
                            ui.close();
                        }
                        if ui.button(i.tr("Number terminals…")).clicked() {
                            ask = Some(Ask::Number(s.terminals.clone()));
                            ui.close();
                        }
                        ui.menu_button(i.tr("Sort terminal strip"), |ui| {
                            for how in Sort::ALL {
                                if ui.button(i.tr(how.label())).clicked() {
                                    ask = Some(Ask::Sort(s.key.clone(), how));
                                    ui.close();
                                }
                            }
                        });
                        if ui
                        .add_enabled(
                            s.definition.is_none(),
                            egui::Button::new(i.tr("Generate terminal strip definition")),
                        )
                        .clicked()
                        && let Some(def) = lib.definitions.iter().find(|x| {
                            x.report == seized_core::function_definitions::ReportRole::TerminalStrip
                        })
                    {
                        ask = Some(Ask::New(title_key(doc, s, &c), def.key.clone(), false));
                        ui.close();
                    }
                        // New: one terminal; New functions: a pattern of them (FUN-017).
                        for (text, several) in [("New…", false), ("New functions…", true)] {
                            if ui.button(i.tr(text)).clicked()
                                && let Some(def) = terminal_def.clone()
                            {
                                ask = Some(Ask::New(title_key(doc, s, &c), def, several));
                                ui.close();
                            }
                        }
                        // TRM-033: terminal devices from a part.
                        if ui.button(i.tr("New terminals (devices)…")).clicked() {
                            ask = Some(Ask::NewTerminals(title_key(doc, s, &c)));
                            ui.close();
                        }
                        if let Some(f) = first
                            && ui.button(i.tr("Properties")).clicked()
                        {
                            ask = Some(Ask::Properties(vec![f]));
                            ui.close();
                        }
                    });
                }
                if strips.is_empty() {
                    ui.weak(i.tr("No terminal strips"));
                }
            });
    }
    if let Some(out) = list_out {
        out.apply(state, &LIST, |s| &mut s.strip_nav.mode);
    }
    match ask {
        Some(Ask::Select(id, add)) => {
            let nav = &mut state.strip_nav;
            if !add {
                nav.selected.clear();
            }
            if let Some(k) = nav.selected.iter().position(|x| *x == id) {
                nav.selected.remove(k);
            } else {
                nav.selected.push(id);
            }
        }
        Some(Ask::Edit(id)) => match state.strip_editor_for(Some(id)) {
            Ok(d) => state.dialog = Some(Dialog::StripEditor(d)),
            Err(e) => state.status = e,
        },
        Some(Ask::Sort(key, how)) => {
            if let Err(e) = state.sort_strip(&key, how) {
                state.status = e;
            }
        }
        Some(Ask::GoTo(id)) => {
            if let Err(e) = state.go_to_function(id) {
                state.status = e;
            }
        }
        Some(Ask::Common(c)) => crate::nav_commands::run(state, c, Some(view)),
        Some(Ask::Properties(ids)) => {
            if let Err(e) = state.edit_properties(ids) {
                state.status = e;
            }
        }
        Some(Ask::PropertiesGlobal(id)) => state.open_component_global(id),
        Some(Ask::Place(ids)) => {
            if state.open_pages().is_empty() {
                state.status = state
                    .i18n
                    .tr("Open a page to place functions on")
                    .to_string();
            } else {
                state.dialog = Some(Dialog::PlaceDevice(state.place_device_dialog(ids)));
            }
        }
        Some(Ask::Delete(ids)) => state.dialog = Some(Dialog::ConfirmDeleteFunctions { ids }),
        Some(Ask::Number(ids)) => {
            state.dialog = Some(Dialog::NumberTerminals(state.number_dialog(ids)));
        }
        Some(Ask::NewTerminals(full_dt)) => {
            state.dialog = Some(Dialog::NewTerminals(
                crate::terminal_devices_ui::NewTerminals::for_strip(full_dt, false),
            ));
        }
        Some(Ask::New(full_dt, definition, several)) => {
            state.dialog = Some(Dialog::GenerateFunctions(
                crate::device_nav::GenerateDialog {
                    full_dt,
                    definition,
                    points: 1,
                    several,
                    ..Default::default()
                },
            ))
        }
        None => {}
    }
}

/// The full DT a strip's new functions take.
fn title_key(
    doc: &seized_core::object::Document,
    s: &Strip,
    c: &seized_core::device_tag::Completion,
) -> String {
    s.definition
        .or(s.terminals.first().copied())
        .and_then(|f| doc.get(f))
        .map(|o| seized_core::device_tag::full(&seized_core::device_tag::blocks_of(o), &c.syntax))
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::symbol::VariantName;
    use seized_geom::pt;

    /// A project with page 1 and `n` terminals placed in a row: strip X1, designations 1…n.
    pub(crate) fn strip(s: &mut AppState, dir: &std::path::Path, n: usize) -> Vec<ObjectId> {
        s.create_project(dir, "P").unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        let page = s.open_pages()[0];
        (0..n)
            .map(|k| {
                s.place_symbol(
                    page,
                    pt(40.0 + 20.0 * k as f64, 200.0),
                    seized_core::symbol_starter::NAME,
                    23,
                    VariantName::A,
                )
                .unwrap()
            })
            .collect()
    }

    fn names(s: &AppState) -> Vec<String> {
        let doc = &s.session().unwrap().doc;
        t::strips(doc, &s.completion())[0]
            .terminals
            .iter()
            .map(|x| t::designation(doc.get(*x).unwrap()).to_string())
            .collect()
    }

    #[test]
    fn the_editor_edits_designations_and_orders_rows() {
        // TRM-029: a designation typed in the table is written on Apply; TRM-030: rows move
        // and sort; TRM-032: Move shifts designations from the first selected on.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 4);
        assert_eq!(names(&s), ["1", "2", "3", "4"]);
        let mut d = s.strip_editor_for(Some(ids[0])).unwrap();
        assert_eq!(d.columns, s.strip_columns());
        d.designations.insert(ids[0], "9".into());
        s.apply_strip_editor(&mut d).unwrap();
        assert_eq!(names(&s), ["2", "3", "4", "9"]);
        d.selected = vec![ids[0]];
        s.strip_command(&mut d, Command::Move(-2)).unwrap();
        assert_eq!(names(&s), ["2", "9", "3", "4"]);
        s.strip_command(&mut d, Command::Sort(Sort::Alphanumeric))
            .unwrap();
        assert_eq!(names(&s), ["2", "3", "4", "9"]);
        d.selected = vec![ids[2]];
        s.strip_command(&mut d, Command::Shift(2)).unwrap();
        assert_eq!(names(&s), ["2", "5", "6", "11"]);
        // One undo step per command.
        s.undo(1).unwrap();
        assert_eq!(names(&s), ["2", "3", "4", "9"]);
    }

    #[test]
    fn the_editor_writes_descriptions_and_swaps_single_points() {
        // TRM-029: connection point descriptions are edited and written back; TRM-030: a
        // point marked in the connection-point-oriented view swaps sides alone.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 2);
        let mut d = s.strip_editor_for(Some(ids[0])).unwrap();
        d.descriptions.insert(ids[0], "in¶out".into());
        d.graphics.insert((ids[0], 3), "PE".into());
        s.apply_strip_editor(&mut d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(point_descriptions(doc.get(ids[0]).unwrap()), "in¶out");
        // TRM-029: "graphical display in reports" 3, written to the property's slot 3.
        assert_eq!(graphical_display(doc.get(ids[0]).unwrap(), 3), "PE");
        assert!(Column::GraphicalDisplay(3).editable());
        assert!(!Column::BlockProperty(1).editable() && Column::PointDescriptions.editable());
        let sides = |s: &AppState| -> Vec<bool> {
            Function(s.session().unwrap().doc.get(ids[0]).unwrap())
                .logic()
                .iter()
                .map(|l| l.internal)
                .collect()
        };
        let before = sides(&s);
        d.by_point = true;
        d.points = vec![(ids[0], 2)];
        s.strip_command(&mut d, Command::SwapPoints).unwrap();
        let after = sides(&s);
        assert_eq!(after[0], before[0]);
        assert_eq!(after[1], !before[1]);
    }

    #[test]
    fn the_editor_jumper_and_multi_level_commands_use_its_selection() {
        // TRM-030: the dialog's commands act on the rows selected in it, not the editor's
        // selection.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 3);
        s.element_selection.ids.clear();
        let mut d = s.strip_editor_for(Some(ids[0])).unwrap();
        d.selected = vec![ids[0], ids[1]];
        s.strip_command(&mut d, Command::Jumper { internal: false })
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let index = j::Index::of(doc, &s.completion());
        let manual = j::manual(doc, &index);
        assert_eq!(manual.len(), 1);
        assert_eq!(manual[0].to, Some(ids[1]));
        let (text, _) = s.cell(
            doc.get(ids[0]).unwrap(),
            Column::SaddleExternal,
            0,
            &manual,
            &[],
        );
        assert!(text.contains("+2"), "{text}");
        s.strip_command(&mut d, Command::MultiLevel(None)).unwrap();
        let doc = &s.session().unwrap().doc;
        let strip = &t::strips(doc, &s.completion())[0];
        assert_eq!(t::multi_level(doc, strip).len(), 1);
    }

    #[test]
    fn a_distributed_terminals_row_stands_for_its_associated_ones() {
        // TRM-017: associated distributed terminals are one row; its designation renames
        // them all.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 3);
        let changes = ids[..2]
            .iter()
            .flat_map(|id| {
                [
                    seized_core::command::Change::set(
                        *id,
                        seized_core::distributed::FLAG_KEY,
                        Value::Bool(true),
                    ),
                    seized_core::command::Change::set(
                        *id,
                        t::DESIGNATION_KEY,
                        Value::Text("5".into()),
                    ),
                ]
            })
            .collect();
        s.commit_connections("distribute", changes).unwrap();
        let doc = &s.session().unwrap().doc;
        let strip = &t::strips(doc, &s.completion())[0];
        let devices = se::devices(doc, strip, &s.completion());
        assert_eq!(devices.len(), 2, "{devices:?}");
        let group = devices.iter().find(|d| d.len() == 2).unwrap().clone();
        let mut d = s.strip_editor_for(Some(group[0])).unwrap();
        d.designations.insert(group[0], "6".into());
        s.apply_strip_editor(&mut d).unwrap();
        let doc = &s.session().unwrap().doc;
        for id in &ids[..2] {
            assert_eq!(t::designation(doc.get(*id).unwrap()), "6");
        }
    }

    #[test]
    fn column_schemes_keep_a_default() {
        // TRM-036: the default scheme exists without settings; a saved scheme's columns are
        // the dialog's.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let schemes = column_schemes(&s.settings);
        assert!(schemes.contains_key(DEFAULT_SCHEME));
        assert_eq!(s.strip_columns()[0], Column::Status);
        let mut mine = schemes.clone();
        mine.insert(
            "Short".into(),
            Scheme {
                description: String::new(),
                value: vec!["designation".into(), "level".into(), "unknown".into()],
            },
        );
        s.set_setting(
            SCHEMES_SETTING,
            Value::Text(seized_core::numbering::write_schemes(&mine)),
        )
        .unwrap();
        s.set_setting(CURRENT_SETTING, Value::Text("Short".into()))
            .unwrap();
        assert_eq!(s.strip_columns(), [Column::Designation, Column::Level]);
    }

    #[test]
    fn the_editor_adds_moves_and_deletes_alignable_accessories() {
        // TRM-031 acceptance: an end clamp added at a main terminal is among its part entries
        // and gets a row of its own; the row moves and is deleted from the dialog.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 3);
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (clamp, c) =
            seized_core::parts::new_part(&db.session.doc, db.root, "CLAMP", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let set =
            |k: &str, v: &str| seized_core::command::Change::set(clamp, k, Value::Text(v.into()));
        db.session
            .commit(
                "a",
                vec![
                    set(
                        seized_core::parts::GENERIC_GROUP_KEY,
                        "electrical_engineering",
                    ),
                    set(seized_core::parts::GROUP_KEY, "terminals"),
                    set(seized_core::parts::SUBGROUP_KEY, "end_clamp"),
                    seized_core::command::Change::set(clamp, "part.alignable", Value::Bool(true)),
                ],
            )
            .unwrap();
        let mut d = s.strip_editor_for(Some(ids[0])).unwrap();
        d.selected = vec![ids[1]];
        s.strip_command(&mut d, Command::AddAccessories).unwrap();
        assert!(d.accessory_chooser.is_some(), "the part chooser opens");
        d.accessory_chooser = None;
        s.add_strip_accessories(&d.strip, &[ids[1]], &[("CLAMP".into(), String::new())])
            .unwrap();
        let key = d.strip.clone();
        let rows = |s: &AppState| -> Vec<String> {
            let doc = &s.session().unwrap().doc;
            let strip = s.strip_named(&key).unwrap();
            seized_core::terminal_devices::strip_rows(doc, &strip)
                .iter()
                .map(|r| match r {
                    seized_core::terminal_devices::StripRow::Terminal(x) => {
                        t::designation(doc.get(*x).unwrap()).to_string()
                    }
                    seized_core::terminal_devices::StripRow::Accessory(a) => doc
                        .get(a.reference)
                        .unwrap()
                        .text(seized_core::part_reference::NUMBER_KEY)
                        .to_string(),
                })
                .collect()
        };
        // Each placed terminal is its own area: the clamp follows terminal 2.
        assert_eq!(rows(&s), ["1", "2", "CLAMP", "3"]);
        let owner_rows = seized_core::part_reference::rows(&s.session().unwrap().doc, ids[1]);
        assert_eq!(owner_rows[0].number, "CLAMP");
        let reference =
            seized_core::part_reference::references(&s.session().unwrap().doc, ids[1])[0].id;
        d.selected = vec![reference];
        s.strip_command(&mut d, Command::Move(-1)).unwrap();
        assert_eq!(rows(&s), ["1", "CLAMP", "2", "3"]);
        s.strip_command(&mut d, Command::UpperMainTerminal).unwrap();
        assert_eq!(
            rows(&s),
            ["1", "CLAMP", "2", "3"],
            "after the upper area's last terminal"
        );
        let reference =
            seized_core::part_reference::references(&s.session().unwrap().doc, ids[0])[0].id;
        d.selected = vec![reference];
        s.strip_command(&mut d, Command::DeleteAccessories).unwrap();
        assert_eq!(rows(&s), ["1", "2", "3"]);
    }

    #[test]
    fn the_editor_keeps_a_deleted_terminal_of_the_device_definition() {
        // TRM-006 acceptance through the dialog: templates from three terminals; one
        // terminal deleted is a free template, and Generate terminal brings it back.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 3);
        s.set_property(
            &ids,
            seized_core::function::MAIN_TERMINAL_KEY,
            0,
            Some(Value::Bool(false)),
        )
        .unwrap();
        let c = s.completion();
        let key = seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|x| {
                x.report == seized_core::function_definitions::ReportRole::TerminalStrip
                    && !x.deprecated
            })
            .unwrap()
            .key
            .clone();
        let p = s.project.as_mut().unwrap();
        let tag = seized_core::device_tag::blocks_of(p.session.doc.get(ids[0]).unwrap());
        let (_, ch) =
            seized_core::function::create(&p.session.doc, p.root, &key, &tag, &c).unwrap();
        p.session.commit("definition", ch).unwrap();
        let mut d = s.strip_editor_for(Some(ids[0])).unwrap();
        d.selected = ids.clone();
        s.strip_command(&mut d, Command::GenerateTemplates).unwrap();
        let p = s.project.as_mut().unwrap();
        p.session
            .commit("delete", vec![seized_core::command::Change::Remove(ids[1])])
            .unwrap();
        let strip = s.strip_named(&d.strip).unwrap();
        let (_, free) =
            seized_core::terminal_devices::legacy_pairs(&s.session().unwrap().doc, &strip);
        assert_eq!(free.len(), 1);
        d.selected = free.clone();
        s.strip_command(&mut d, Command::TerminalsFromTemplates)
            .unwrap();
        let strip = s.strip_named(&d.strip).unwrap();
        assert_eq!(strip.terminals.len(), 3);
        assert!(
            seized_core::terminal_devices::legacy_pairs(&s.session().unwrap().doc, &strip)
                .1
                .is_empty()
        );
        d.selected = strip.terminals.clone();
        s.strip_command(&mut d, Command::DeleteTemplates).unwrap();
        let strip = s.strip_named(&d.strip).unwrap();
        assert!(
            seized_core::terminal_devices::legacy_templates(&s.session().unwrap().doc, &strip)
                .is_empty()
        );
    }
}
