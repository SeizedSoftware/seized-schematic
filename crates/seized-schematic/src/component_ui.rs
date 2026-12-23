//! The properties dialog of functions (T3.6; spec DEV-039, DEV-050, DEV-051, DEV-042,
//! FUN-006, FUN-007, FUN-012): a tab named after the function's category with the device
//! tag, connection point designations, function text and main function, and the Symbol /
//! function data tab with the definition, representation type, the definition's flags and
//! the connection point logic. OK applies everything as one step, after the DT syntax check.

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use eframe::egui;
use seized_core::component::SymbolRef;
use seized_core::device_tag::{self, DtSettings, SyntaxCheck};
use seized_core::function::{self, Function, Representation};
use seized_core::function_definitions::ReportRole;
use seized_core::identifier::Block;
use seized_core::object::ObjectId;
use seized_core::point_logic::{
    Field, FormPosition, PointKind, PointLogic, Port, Potential, Signal, SourceTarget,
};
use seized_core::symbol::POINT_DESIGNATION;
use seized_core::value::{MlText, Value};

/// The Full DT dialog (DEV-042): the structure identifiers by block, the superior DTs a
/// nested device identifier lies in (one row per aspect, PRJ-032), and the device
/// identifier's parts.
#[derive(Debug, Clone, PartialEq)]
pub struct FullDt {
    pub blocks: Vec<(Block, String)>,
    /// The device identifiers above it, outermost first (`A1`, `U2` of `A1-U2-H3`).
    pub superiors: Vec<String>,
    pub id: device_tag::DeviceIdentifier,
    /// Tagged after ISO 1219-2: media code, circuit and item (FLU-017).
    pub iso_1219: bool,
}

impl FullDt {
    /// The dialog over a DT's blocks.
    pub fn new(blocks: &[(Block, String)], syntax: &seized_core::identifier::Syntax) -> FullDt {
        let device = blocks
            .iter()
            .find(|(b, _)| *b == Block::Device)
            .map_or("", |(_, v)| v.as_str());
        let mut parts: Vec<String> = device
            .split(syntax.sign(Block::Device))
            .map(str::to_string)
            .collect();
        let last = parts.pop().unwrap_or_default();
        FullDt {
            blocks: blocks
                .iter()
                .filter(|(b, _)| *b != Block::Device)
                .cloned()
                .collect(),
            superiors: parts,
            id: device_tag::DeviceIdentifier::parse(&last),
            iso_1219: false,
        }
    }

    /// The DT's blocks as edited.
    pub fn dt(&self, syntax: &seized_core::identifier::Syntax) -> Vec<(Block, String)> {
        let mut parts: Vec<String> = self
            .superiors
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect();
        parts.push(self.id.to_string());
        let mut out = self.blocks.clone();
        out.push((Block::Device, parts.join(syntax.sign(Block::Device))));
        out
    }
}

/// The parts of the Display tab (DEV-053).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayPart {
    #[default]
    Components,
    ConnectionPoints,
    ContactImage,
}

/// The tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Function,
    /// A 3D item's placement (P3D-045).
    Placement3d,
    SymbolData,
    Display,
    Format,
    /// A terminal's own data (TRM-026).
    Terminal,
    /// A terminal strip definition's (TRM-025).
    Strip,
    /// A terminal's or pin's connection points (TRM-027).
    Connections,
    /// A pin's own data (TRM-042).
    Pin,
    /// A plug definition's (TRM-041).
    Plug,
    /// A cable's (CAB-030).
    Cable,
    /// A shield's (CAB-030).
    Shield,
    /// A PLC box's structure data (PLC-036).
    PlcStructure,
    /// The device of an auxiliary function in global mode (DEV-050).
    Device,
    /// A main function's parts (FUN-051).
    Parts,
    /// A routing path's or routing point's data (CAB-059).
    Topology,
    /// A structure routing point's connected structures (CAB-042).
    ConnectedStructures,
    /// A topology function's connection point pattern (CAB-060).
    Pattern,
    /// A 3D placement's connection points (P3D-035).
    Points3d,
    /// A wire harness or cable unit definition's name (CAB-075).
    Harness,
}

/// What the dialog edits: part placements and mounting panels have a main tab of their own
/// and no symbol (GED-080).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Function,
    Placement,
    MountingPanel,
}

impl Subject {
    fn of(o: &seized_core::object::Object) -> Subject {
        use seized_core::panel_layout as pl;
        if seized_core::placement3d::is_item(o) {
            // An item in 3D has its own tab beside its function's, whatever its definition.
            Subject::Function
        } else if pl::is_placement(o) {
            Subject::Placement
        } else if pl::is_panel(o) {
            Subject::MountingPanel
        } else {
            Subject::Function
        }
    }

    /// The dialog's title.
    pub fn title(self) -> &'static str {
        match self {
            Subject::Function => "Properties (components)",
            Subject::Placement => "Properties (part placement)",
            Subject::MountingPanel => "Properties (mounting panel)",
        }
    }
}

/// The connection point pattern tab as edited (CAB-060).
#[derive(Debug, Clone, PartialEq)]
pub struct PatternEdit {
    /// A local pattern, stored on the function and editable.
    pub local: bool,
    pub rows: Vec<(
        seized_core::topology::PatternPoint,
        seized_core::topology::Status,
    )>,
}

/// The dialog's state: the function's values as edited.
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentDialog {
    pub id: ObjectId,
    pub subject: Subject,
    pub tab: Tab,
    /// The displayed DT as typed (DEV-042).
    pub displayed: String,
    /// One designation per line, in connection point order (FUN-006).
    pub designations: String,
    /// One description per line, in connection point order.
    pub descriptions: String,
    pub function_text: String,
    /// The manual cross-reference, lines and all (EDT-013).
    pub manual_xref: String,
    /// When the cross-reference shows (EDT-002).
    pub xref_display: seized_core::xref::Display,
    /// Its contact image (DEV-057), as edited.
    pub contact_image: Option<seized_core::contact_image::ContactImage>,
    /// The Display tab's part shown (DEV-053).
    pub display_part: DisplayPart,
    pub main: bool,
    pub definition: String,
    pub keep_logic: bool,
    /// FLU-005: a single-line terminal standing for its strip, without a designation.
    pub strip_only: bool,
    pub representation: Representation,
    /// The function's own logic flags, by [`function::Flag::ALL`] (DEV-051); none takes
    /// the definition's, so a definition chosen here shows its own defaults.
    pub flags: [Option<bool>; 3],
    /// The connection point logic as edited (FUN-007); applied when it differs.
    pub logic: Vec<PointLogic>,
    /// The logic dialog is open, with its selected cells (row, point).
    pub logic_open: Option<Vec<(Field, usize)>>,
    /// The Full DT dialog, open (DEV-042).
    pub full_dt: Option<FullDt>,
    /// The DT selection of a fluid device after ISO 1219-2, while open (FLU-021).
    pub fluid_dt: Option<crate::fluid_ui::DtSelection>,
    /// The subclass selection, open (DEV-043).
    pub subclass_pick: Option<crate::subclass_ui::SubclassPick>,
    /// A function text in all languages, from a subclass's task (DEV-043); it replaces the
    /// function text on OK.
    pub function_text_all: Option<MlText>,
    /// Format (DEV-052): its own layer, colour and visibility; none takes the default.
    pub layer: Option<i64>,
    pub color: Option<i64>,
    pub visibility: i64,
    /// A device box filled in its line colour (DEV-052); none for other functions.
    pub fill: Option<bool>,
    /// The properties table (DEV-039): key and value as text, configured ones first.
    pub table: Vec<(String, String)>,
    /// The properties deleted from the table: OK removes their values (GED-080).
    pub deleted: Vec<String>,
    /// The property selection adding rows to the table, open (GED-080).
    pub property_pick: Option<PropertyPick>,
    /// A PLC box's CPU names, one per line (PLC-036).
    pub cpu_names: String,
    /// A routing path's or point's manual routing length in mm, as typed; empty: computed
    /// (CAB-059).
    pub routing_length: String,
    /// CAB-061: a structure routing point's connected-structures filter.
    pub structures_filter: Option<seized_core::filter::Filter>,
    /// CAB-075: a wire harness or cable unit definition's kind and name.
    pub harness: Option<(seized_core::harness::Kind, String)>,
    /// A routing path's type in the dialog's language (CAB-048).
    pub path_type: String,
    /// A topology function's connection point pattern (CAB-060); none for others.
    pub pattern: Option<PatternEdit>,
    /// A 3D placement's connection points (P3D-035); none for others.
    pub points3d: Option<crate::connection_points3d_ui::PointsTab>,
    /// The configure-properties window, open.
    pub configure: Option<ConfigureDialog>,
    /// The Display tab (DEV-053); none without a symbol.
    pub display: Option<crate::arrangement_ui::Display>,
    pub choosing: Option<crate::function_definitions_ui::DefinitionsDialog>,
    /// The symbol selection exchanging the symbol (DEV-024, FUN-011).
    pub swapping: Option<crate::symbol_select_ui::SymbolDialog>,
    /// Global editing (DEV-047): a new DT goes to every function of the device.
    pub global: bool,
    /// Global editing would change this many other functions; asked before applying.
    pub global_question: Option<usize>,
    /// The change to the other functions is confirmed.
    pub global_confirmed: bool,
    /// The unplaced PLC point adopted last (PLC-026), for the next-button.
    pub adopted: Option<ObjectId>,
    /// The DT was edited on the device tab: it renames the whole device; else, for an
    /// auxiliary function in global mode, only its representations (DEV-050, EDT-059).
    pub device_scope: bool,
    /// The Parts tab; none for a function that takes no parts (FUN-001).
    pub parts: Option<crate::parts_tab::PartsTab>,
    /// The Cable tab's Type "…" (CAB-030) or a placement's Part "…" (GED-080): the part
    /// chooser, open.
    pub type_chooser: Option<Box<crate::parts_editor::PartsEditor>>,
    pub error: Option<String>,
}

impl AppState {
    /// Opens the properties of function `id` (DEV-039).
    pub fn open_component(&mut self, id: ObjectId) {
        let Some(s) = self.session() else {
            return;
        };
        let Some(o) = s.doc.get(id) else {
            return;
        };
        let f = Function(o);
        let dt = DtSettings::from_settings(&self.settings).for_object(o);
        // DEV-033: a component adopting its DT shows none, here too.
        let mut displayed =
            if seized_core::adoption::adopts(&s.doc, o, &self.completion().inheritance) {
                String::new()
            } else {
                device_tag::displayed(
                    &device_tag::blocks_of(o),
                    &seized_core::boxes::context(&s.doc, o, &self.completion()),
                    &self.page_structure.syntax,
                    &dt,
                )
            };
        // EDT-023: a device connection point shows its designation after its DT.
        if seized_core::boxes::is_device_connection_point(o)
            && let Some(designation) = o
                .props
                .get(POINT_DESIGNATION, 1)
                .and_then(Value::as_text)
                .filter(|t| !t.is_empty())
        {
            displayed = format!("{displayed}:{designation}");
        }
        let designations = point_lines(o, POINT_DESIGNATION, f.point_count());
        let descriptions = point_lines(o, function::POINT_DESCRIPTION, f.point_count());
        let function_text = match o.get(function::FUNCTION_TEXT_KEY) {
            Some(Value::MlText(m)) => m.get(&self.lang, &self.lang).unwrap_or("").to_string(),
            _ => String::new(),
        };
        self.dialog = Some(crate::state::Dialog::Component(Box::new(ComponentDialog {
            id,
            subject: Subject::of(o),
            tab: if seized_core::placement3d::is_item(o) {
                Tab::Placement3d
            } else {
                Tab::Function
            },
            displayed,
            designations,
            descriptions,
            function_text,
            manual_xref: o.text(seized_core::xref::MANUAL_KEY).to_string(),
            xref_display: seized_core::xref::Display::of(o),
            contact_image: seized_core::contact_image::of(&s.doc, o),
            display_part: DisplayPart::Components,
            main: f.is_main(),
            definition: f.definition_key().to_string(),
            keep_logic: false,
            strip_only: seized_core::terminal::stands_for_strip(o),
            representation: f.representation(),
            flags: function::Flag::ALL.map(|k| match o.get(k.key()) {
                Some(Value::Bool(b)) => Some(*b),
                _ => None,
            }),
            logic: f.logic(),
            logic_open: None,
            full_dt: None,
            fluid_dt: None,
            subclass_pick: None,
            function_text_all: None,
            table: self.component_table(o),
            deleted: Vec::new(),
            property_pick: None,
            cpu_names: seized_core::plc::cpu_names(o).join("\n"),
            routing_length: o
                .get(seized_core::topology::LENGTH_KEY)
                .and_then(Value::as_dec)
                .map(|l| l.to_string())
                .unwrap_or_default(),
            path_type: seized_core::topology::path_type(o, &self.lang, &self.lang).to_string(),
            structures_filter: seized_core::topology::is_structure_routing_point(o)
                .then(|| seized_core::topology_structures::filter_of(o)),
            harness: seized_core::harness::definition_kind(o)
                .map(|k| (k, o.text(k.name_key()).to_string())),
            pattern: seized_core::topology::is_topology_function(o).then(|| PatternEdit {
                local: seized_core::topology::local_pattern(o).is_some(),
                rows: seized_core::topology::pattern(&s.doc, o, &self.completion()),
            }),
            points3d: self.points_tab(o),
            configure: None,
            display: self.component_display(o),
            layer: o
                .get(seized_core::layers::LAYER_KEY)
                .and_then(Value::as_int),
            color: o
                .get(seized_core::format::COLOR_KEY)
                .and_then(Value::as_int),
            visibility: o
                .get(seized_core::format::VISIBILITY_KEY)
                .and_then(Value::as_int)
                .unwrap_or(0),
            fill: seized_core::boxes::is_device_box(o).then(|| {
                o.get(seized_core::format::FILL_KEY)
                    .and_then(Value::as_int)
                    .is_some_and(|c| c != 0)
            }),
            choosing: None,
            swapping: None,
            global: self.settings.bool(GLOBAL_EDITING_SETTING),
            global_question: None,
            global_confirmed: false,
            device_scope: false,
            adopted: None,
            parts: self.parts_tab(id),
            type_chooser: None,
            error: None,
        })));
        self.fill_global();
    }

    /// In global mode the dialog shows the global values (EDT-060): per property the first
    /// non-empty one of the function's representations in the fixed order.
    fn fill_global(&mut self) {
        let Some(Dialog::Component(d)) = &self.dialog else {
            return;
        };
        if !d.global {
            return;
        }
        let Some(s) = self.session() else {
            return;
        };
        let Some(o) = s.doc.get(d.id) else {
            return;
        };
        let reps = seized_core::global::representations(&s.doc, o, &self.completion());
        if reps.len() < 2 {
            return;
        }
        let table: Vec<(String, String)> = d
            .table
            .iter()
            .map(|(k, v)| {
                let text = if seized_core::global::is_local(k) {
                    v.clone()
                } else {
                    cell_text(seized_core::global::value(&reps, k).as_ref(), &self.lang)
                };
                (k.clone(), text)
            })
            .collect();
        let text = cell_text(
            seized_core::global::value(&reps, function::FUNCTION_TEXT_KEY).as_ref(),
            &self.lang,
        );
        if let Some(Dialog::Component(d)) = &mut self.dialog {
            d.table = table;
            d.function_text = text;
        }
    }

    /// Opens component `id` in global editing whatever the mode (DEV-047: Properties
    /// (global)).
    pub fn open_component_global(&mut self, id: ObjectId) {
        self.open_component(id);
        if let Some(Dialog::Component(d)) = &mut self.dialog {
            d.global = true;
        }
        self.fill_global();
    }

    /// The DT blocks and connection point designations the dialog enters.
    fn entered_dt(&self, d: &ComponentDialog) -> Result<(Vec<(Block, String)>, String), String> {
        let syntax = &self.page_structure.syntax;
        let dt = DtSettings::from_settings(&self.settings);
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(d.id).ok_or("the function no longer exists")?;
        // DEV-033: an empty displayed DT adopts the DT of the component in the search
        // direction, when there is one; ADR-0021: completed by its page and boxes.
        let ctx = seized_core::boxes::context(&s.doc, o, &self.completion());
        // EDT-023: what follows a device connection point's DT is its designation.
        let mut designations = d.designations.clone();
        let entered = if crate::terminal_ui::role(d) == Some(ReportRole::Terminal) {
            // TRM-026: "X1:5" is DT X1 with designation 5 (applied with the table).
            seized_core::terminal::split_designation(&d.displayed)
                .0
                .to_string()
        } else if seized_core::boxes::is_device_connection_point(o) {
            let (dt_text, designation) = seized_core::boxes::split_point_entry(&d.displayed);
            if let Some(designation) = designation {
                let mut lines: Vec<&str> = designations.lines().collect();
                match lines.first_mut() {
                    Some(first) => *first = designation,
                    None => lines.push(designation),
                }
                designations = lines.join("\n");
            }
            dt_text.to_string()
        } else {
            d.displayed.clone()
        };
        let blocks = match seized_core::adoption::source(&s.doc, o, &self.completion().inheritance)
        {
            Some(src) if entered.trim().is_empty() => device_tag::blocks_of(src),
            _ => device_tag::from_displayed(&entered, &ctx, syntax, &dt)
                .map_err(|e| e.to_string())?,
        };
        Ok((blocks, designations))
    }

    /// The other functions of the device whose DT the dialog changes in global mode
    /// (DEV-047); none outside it or when the DT stays.
    pub fn global_others(&self, d: &ComponentDialog) -> Vec<ObjectId> {
        let (Some(s), true) = (self.session(), d.global) else {
            return Vec::new();
        };
        let Some(o) = s.doc.get(d.id) else {
            return Vec::new();
        };
        let c = self.completion();
        let key = Function(o).device_key(&c);
        // DEV-050: an auxiliary function's new DT moves its representations, unless it was
        // entered on the device tab.
        if !Function(o).is_main() && !d.device_scope {
            return match self.entered_dt(d) {
                Ok((blocks, _)) if blocks != device_tag::blocks_of(o) => {
                    seized_core::global::representations(&s.doc, o, &c)
                        .into_iter()
                        .map(|x| x.id)
                        .filter(|x| *x != d.id)
                        .collect()
                }
                _ => Vec::new(),
            };
        }
        match self.entered_dt(d) {
            Ok((blocks, _)) if !key.is_empty() && blocks != device_tag::blocks_of(o) => {
                function::devices(&s.doc, &c)
                    .into_iter()
                    .find(|dev| dev.tag == key)
                    .map(|dev| dev.functions.into_iter().filter(|f| *f != d.id).collect())
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        }
    }

    /// Applies the dialog to its function: one step, after the DT syntax check (DEV-068).
    /// In global mode a new DT goes to the whole device (DEV-047). `Ok(false)`: the syntax
    /// check dialog opened instead.
    pub fn apply_component(&mut self, d: &ComponentDialog) -> Result<bool, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let syntax = self.page_structure.syntax.clone();
        let placement = self.page_structure.placement;
        let (blocks, designations) = self.entered_dt(d)?;
        let others = self.global_others(d);
        let violations = SyntaxCheck::from_settings(&self.settings).check_dt(
            self.session().and_then(|s| s.doc.get(d.id)),
            &blocks,
            &syntax,
        );
        if !self.syntax_gate_with(violations, true) {
            return Ok(false);
        }
        // EDT-012: the project keeps a copy of the image's embedded form.
        if let Some(c) = d.contact_image.as_ref().filter(|c| c.user_defined) {
            self.adopt_form(&c.options.embedded_form)?;
        }
        let placed = match &d.parts {
            Some(t) if t.changed && d.subject == Subject::Placement => match t.rows.first() {
                Some(row) => self.placed_as(&row.number, &row.variant),
                None => None,
            },
            _ => None,
        };
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(d.id).ok_or("the function no longer exists")?;
        let f = Function(o);
        // DEV-036 (compatibility): a component that adopts its DT and still has its
        // definition's preset designations takes the device's next free ones.
        let c = self.completion();
        let preset = f
            .definition()
            .and_then(|def| def.designations.first())
            .map(|set| set.join("\n"))
            .unwrap_or_default();
        let designations =
            match seized_core::adoption::source(&s.doc, o, &self.completion().inheritance) {
                Some(src)
                    if designations.trim() == preset.trim()
                        && seized_core::device_tag::blocks_of(src) == blocks =>
                {
                    let definition = o.text(function::DEFINITION_KEY);
                    seized_core::adoption::adopted_designations(&s.doc, src, definition, &c)
                        .map_or(designations, |set| set.join("\n"))
                }
                _ => designations,
            };
        let mut changes = function::rename_device(&s.doc, &others, &blocks);
        for (b, v) in &blocks {
            if o.text(b.key()) != v {
                changes.push(seized_core::command::Change::set(
                    d.id,
                    b.key(),
                    Value::Text(v.clone()),
                ));
            }
        }
        // FUN-006: one designation and description per connection point; DEV-036: those
        // past the first component's points go to the components adopting its DT.
        let followers = chain(&s.doc, o, &self.completion().inheritance);
        if followers.is_empty() {
            // CAB-005: a shield's name is its (only) connection point designation.
            let n = if seized_core::cable::is_shield(o) {
                1
            } else {
                f.point_count()
            };
            changes.extend(point_changes(o, POINT_DESIGNATION, &designations, n));
        } else {
            let members: Vec<&seized_core::object::Object> =
                std::iter::once(o).chain(followers).collect();
            let counts: Vec<usize> = members.iter().map(|m| Function(m).point_count()).collect();
            let entered: Vec<String> = designations.lines().map(str::to_string).collect();
            let shares = seized_core::adoption::distribute(&entered, &counts);
            for ((m, n), share) in members.iter().zip(&counts).zip(shares) {
                if let Some(share) = share {
                    let text = share
                        .into_iter()
                        .map(Option::unwrap_or_default)
                        .collect::<Vec<_>>()
                        .join("\n");
                    changes.extend(point_changes(m, POINT_DESIGNATION, &text, *n));
                }
            }
        }
        changes.extend(point_changes(
            o,
            function::POINT_DESCRIPTION,
            &d.descriptions,
            f.point_count(),
        ));
        let mut text = match o.get(function::FUNCTION_TEXT_KEY) {
            Some(Value::MlText(m)) => m.clone(),
            _ => MlText::default(),
        };
        // DEV-043: a subclass's task replaces the function text in all its languages,
        // unless the text was edited after.
        if let Some(all) = d
            .function_text_all
            .as_ref()
            .filter(|m| m.get_exact(&self.lang).unwrap_or("") == d.function_text)
        {
            if *all != text {
                changes.push(seized_core::command::Change::set(
                    d.id,
                    function::FUNCTION_TEXT_KEY,
                    Value::MlText(all.clone()),
                ));
            }
        } else if text.get_exact(&self.lang).unwrap_or("") != d.function_text {
            text.set(self.lang.clone(), d.function_text.clone());
            changes.push(seized_core::command::Change::set(
                d.id,
                function::FUNCTION_TEXT_KEY,
                Value::MlText(text),
            ));
        }
        // EDT-002, EDT-013: the cross-reference's display mode and manual text.
        if o.text(seized_core::xref::MANUAL_KEY) != d.manual_xref {
            changes.push(seized_core::command::Change::SetProp {
                id: d.id,
                key: seized_core::xref::MANUAL_KEY.into(),
                slot: 0,
                value: (!d.manual_xref.is_empty()).then(|| Value::Text(d.manual_xref.clone())),
            });
        }
        if seized_core::xref::Display::of(o) != d.xref_display {
            changes.push(seized_core::command::Change::set(
                d.id,
                seized_core::xref::DISPLAY_KEY,
                Value::Int(d.xref_display.code()),
            ));
        }
        // EDT-027: a DT whose device has a main function already makes this one auxiliary.
        let c = self.completion();
        let key = c.structures.for_function(o).key(&blocks, &syntax);
        let taken = d.main
            && blocks != device_tag::blocks_of(o)
            && function::devices(&s.doc, &c)
                .iter()
                .any(|dev| dev.tag == key && dev.main.is_some_and(|m| m != d.id));
        let main = d.main && !taken;
        if f.is_main() != main {
            changes.push(seized_core::command::Change::set(
                d.id,
                function::MAIN_KEY,
                Value::Bool(main),
            ));
        }
        // DEV-039: the table's edited values, by their property types; TRM-026: a terminal's
        // designation typed after a colon in its displayed DT.
        let reg = seized_core::props::PropertyRegistry::shared();
        let mut table = d.table.clone();
        let role = crate::terminal_ui::role(d);
        if matches!(role, Some(ReportRole::Terminal | ReportRole::Pin))
            && let (_, Some(designation)) = seized_core::terminal::split_designation(&d.displayed)
        {
            match table
                .iter_mut()
                .find(|(k, _)| k == seized_core::terminal::DESIGNATION_KEY)
            {
                Some((_, v)) => *v = designation.to_string(),
                None => table.push((
                    seized_core::terminal::DESIGNATION_KEY.to_string(),
                    designation.to_string(),
                )),
            }
        }
        // TRM-038: a pin's designation identifies it in its plug; it cannot be left empty.
        if role == Some(ReportRole::Pin) {
            let designation = table
                .iter()
                .find(|(k, _)| k == seized_core::terminal::DESIGNATION_KEY)
                .map_or_else(
                    || seized_core::terminal::designation(o).to_string(),
                    |(_, v)| v.clone(),
                );
            if designation.trim().is_empty() {
                return Err("A pin needs a designation".into());
            }
        }
        // PLC-001, PLC-036: a box's CPU names, checked; slots 1… without gaps.
        if role == Some(ReportRole::PlcBox) {
            let names = self.checked_cpu_names(d)?.join("\n");
            changes.extend(point_changes(
                o,
                seized_core::plc::CPU_NAME_KEY,
                &names,
                usize::from(seized_core::plc::CPU_NAMES),
            ));
        }
        if let Some(t) = &d.points3d {
            changes.extend(self.point_table_changes(o, t)?);
        }
        // CAB-060: a topology function's local pattern, stored or removed.
        if let Some(p) = &d.pattern {
            use seized_core::topology as tp;
            let rows: Vec<tp::PatternPoint> = p
                .rows
                .iter()
                .filter(|(_, s)| *s != tp::Status::PartOnly)
                .map(|(r, _)| r.clone())
                .collect();
            let stored = tp::local_pattern(o);
            if p.local && stored.as_ref() != Some(&rows) {
                changes.push(tp::set_local_pattern(d.id, Some(&rows)));
            } else if !p.local && stored.is_some() {
                changes.push(tp::set_local_pattern(d.id, None));
            }
        }
        // CAB-075: a definition's harness or cable unit name.
        if let Some((k, name)) = &d.harness
            && o.text(k.name_key()) != name.trim()
        {
            changes.push(seized_core::command::Change::set(
                d.id,
                k.name_key(),
                Value::Text(name.trim().to_string()),
            ));
        }
        // CAB-061: a structure routing point's connected-structures filter.
        if let Some(f) = &d.structures_filter
            && seized_core::topology_structures::filter_of(o) != *f
        {
            changes.push(seized_core::topology_structures::set_filter(d.id, f));
        }
        // CAB-059: a routing path's or point's routing length; CAB-048: a path's type.
        if role == Some(ReportRole::Topology) {
            use seized_core::topology as tp;
            let typed = d.routing_length.trim().replace(',', ".");
            let length = if typed.is_empty() {
                None
            } else {
                Some(
                    typed
                        .parse::<f64>()
                        .ok()
                        .filter(|l| *l >= 0.0)
                        .ok_or("The routing length is a length in mm")?,
                )
            };
            if o.get(tp::LENGTH_KEY).and_then(Value::as_dec) != length {
                changes.push(match length {
                    Some(l) => {
                        seized_core::command::Change::set(d.id, tp::LENGTH_KEY, Value::Dec(l))
                    }
                    None => seized_core::command::Change::SetProp {
                        id: d.id,
                        key: tp::LENGTH_KEY.into(),
                        slot: 0,
                        value: None,
                    },
                });
            }
            if tp::is_path(o) && tp::path_type(o, &self.lang, &self.lang) != d.path_type.trim() {
                let mut ml = match o.get(tp::PATH_TYPE_KEY) {
                    Some(Value::MlText(m)) => m.clone(),
                    _ => MlText::new(),
                };
                ml.set(self.lang.clone(), d.path_type.trim());
                changes.push(seized_core::command::Change::set(
                    d.id,
                    tp::PATH_TYPE_KEY,
                    Value::MlText(ml),
                ));
            }
        }
        for (key, text) in &table {
            let Some(def) = reg.get(function::CLASS, key) else {
                continue;
            };
            if def.read_only || cell_text(o.get(key), &self.lang) == *text {
                continue;
            }
            let value = seized_core::props::parse_value(def, text, o.get(key), &self.lang)
                .map_err(|e| format!("{}: {e}", def.name))?;
            changes.push(seized_core::command::Change::SetProp {
                id: d.id,
                key: key.clone(),
                slot: 0,
                value,
            });
        }
        // GED-080: the values of the deleted properties go.
        for key in &d.deleted {
            if o.get(key).is_some() && !table.iter().any(|(k, _)| k == key) {
                changes.push(seized_core::command::Change::SetProp {
                    id: d.id,
                    key: key.clone(),
                    slot: 0,
                    value: None,
                });
            }
        }
        // GED-080: a placement of another part is drawn as that part.
        if let Some((part, graphic)) = &placed {
            changes.extend(seized_core::panel_layout::redrawn(
                o,
                part,
                graphic.as_ref(),
            ));
        }
        // DEV-052: the format, written or removed.
        for (key, want) in [
            (seized_core::layers::LAYER_KEY, d.layer),
            (seized_core::format::COLOR_KEY, d.color),
            (
                seized_core::format::VISIBILITY_KEY,
                (d.visibility != 0).then_some(d.visibility),
            ),
        ] {
            let have = o.get(key).and_then(Value::as_int);
            if have != want {
                changes.push(seized_core::command::Change::SetProp {
                    id: d.id,
                    key: key.into(),
                    slot: 0,
                    value: want.map(Value::Int),
                });
            }
        }
        // DEV-052: a box's fill, single colour or none.
        if let Some(fill) = d.fill {
            use seized_core::format::Choice;
            let want = fill.then(|| Value::Int(seized_core::format::Fill::Solid.code()));
            if o.get(seized_core::format::FILL_KEY) != want.as_ref() {
                changes.push(seized_core::command::Change::SetProp {
                    id: d.id,
                    key: seized_core::format::FILL_KEY.into(),
                    slot: 0,
                    value: want,
                });
            }
        }
        if f.representation() != d.representation {
            changes.push(seized_core::command::Change::set(
                d.id,
                function::REPRESENTATION_KEY,
                Value::Int(d.representation.code()),
            ));
        }
        for (flag, want) in function::Flag::ALL.into_iter().zip(d.flags) {
            let have = match o.get(flag.key()) {
                Some(Value::Bool(b)) => Some(*b),
                _ => None,
            };
            if have != want {
                changes.push(seized_core::command::Change::SetProp {
                    id: d.id,
                    key: flag.key().into(),
                    slot: 0,
                    value: want.map(Value::Bool),
                });
            }
        }
        // DEV-040: the arrangement as edited; the default is not stored.
        if let Some(disp) = &d.display {
            changes.extend(disp.changes(o));
        }
        // DEV-057: the contact image as edited. Without one a coil stores "none", else the
        // property goes; one equal to the default is not stored.
        if seized_core::contact_image::of(&s.doc, o) != d.contact_image {
            use seized_core::contact_image as ci;
            let mut bare = o.clone();
            bare.props.remove(ci::KEY, 0);
            let value = match &d.contact_image {
                Some(c) if ci::of(&s.doc, &bare).as_ref() == Some(c) => None,
                Some(c) => Some(Value::Text(c.to_text())),
                None if ci::of(&s.doc, &bare).is_some() => Some(Value::Text(ci::NONE.into())),
                None => None,
            };
            changes.push(seized_core::command::Change::SetProp {
                id: d.id,
                key: ci::KEY.into(),
                slot: 0,
                value,
            });
        }
        // FUN-009: a symbol with fewer points needs every one assigned.
        if let Some(r) = SymbolRef::of(o)
            && let Some(sym) = seized_core::component::symbol(&s.doc, &r.library, r.number)
        {
            seized_core::component::check_assignment(&d.logic, sym.point_count())?;
        }
        if f.definition_key() != d.definition {
            // The swap first, then the logic as edited against the new definition.
            let swap = function::swap_definition(f, &d.definition, d.keep_logic)?;
            let mut swapped = o.clone();
            for c in &swap {
                if let seized_core::command::Change::SetProp {
                    key, slot, value, ..
                } = c
                {
                    match value {
                        Some(v) => swapped.props.insert_raw(key, *slot, v.clone()),
                        None => swapped.props.remove(key, *slot),
                    };
                }
            }
            changes.extend(swap);
            changes.extend(seized_core::trade::on_new_definition(
                &s.doc,
                o,
                &d.definition,
            ));
            changes.extend(function::logic_changes(Function(&swapped), &d.logic));
        } else if d.logic != f.logic() {
            changes.extend(function::logic_changes(f, &d.logic));
        }
        // PLC-026: an unplaced PLC point re-used here is taken over: its data is now this
        // point's.
        // PLC-026, CAB-015: an unplaced PLC point or cable definition used is consumed.
        if let Some(a) = d.adopted
            && s.doc.get(a).is_some_and(|x| {
                (seized_core::plc::is_point(x) || seized_core::cable::is_cable(x))
                    && !Function(x).is_placed(&s.doc)
            })
        {
            changes.push(seized_core::command::Change::Remove(a));
        }
        // EDT-059, EDT-060: in global mode the function's data goes to its representations
        // that have a value (all of them when none has); its display, format and placement
        // stay its own.
        if d.global {
            let reps = seized_core::global::representations(&s.doc, o, &self.completion());
            if reps.len() > 1 {
                changes = changes
                    .into_iter()
                    .flat_map(|c| match c {
                        seized_core::command::Change::SetProp {
                            id,
                            key,
                            slot: 0,
                            value,
                        } if id == d.id => seized_core::global::write(&reps, id, &key, value),
                        c => vec![c],
                    })
                    .collect();
            }
        }
        // PDAT-005: identifiers typed into the DT join their tables.
        let values: Vec<(Block, &str)> = blocks
            .iter()
            .filter(|(b, v)| *b != Block::Device && !v.is_empty())
            .map(|(b, v)| (*b, v.as_str()))
            .collect();
        // ADR-0065: the Parts tab's rows, the project's copies and the first part's data.
        let mut system = Vec::new();
        if let Some(tab) = &d.parts {
            let edit = self.parts_changes(d.id, tab)?;
            changes.extend(edit.user);
            system = edit.system;
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        changes.extend(seized_core::identifier_db::register(
            &p.session.doc,
            p.root,
            &values,
            placement,
        ));
        if changes.is_empty() {
            return Ok(true);
        }
        let edited: Vec<String> = changes
            .iter()
            .filter_map(|c| match c {
                seized_core::command::Change::SetProp { id, key, .. } if *id == d.id => {
                    Some(key.clone())
                }
                _ => None,
            })
            .collect();
        let path_settings = seized_core::path_text::Settings::from_settings(&self.settings);
        let label = self.i18n.tr("Function properties").to_string();
        let page = self
            .session()
            .and_then(|s| s.doc.get(d.id))
            .and_then(|o| o.parent);
        let completion = self.completion();
        let p = self.project.as_mut().ok_or("no project is open")?;
        // ADR-0020: the components adopting this one's DT follow a new DT; ADR-0021: those
        // in a renamed box nest under its new DT.
        let before = page.map_or_else(Default::default, |page| {
            seized_core::adoption::snapshot(&p.session.doc, page, &completion)
        });
        p.session
            .commit_edit_then(
                &label,
                seized_core::command::Edit {
                    user: changes,
                    system,
                },
                |doc| {
                    let mut derived = seized_core::adoption::refresh(doc, &before, &completion);
                    // PLC-010, PLC-013: a PLC point's data goes to its other representations.
                    if let Some(o) = doc.get(d.id) {
                        let edited: Vec<&str> = edited.iter().map(String::as_str).collect();
                        derived.extend(seized_core::plc::sync(
                            doc,
                            o,
                            &edited,
                            &completion,
                            &|f| seized_core::path_text::automatic(doc, f, &path_settings),
                        ));
                    }
                    derived
                },
            )
            .map_err(|e| e.to_string())?;
        Ok(true)
    }
}

/// The device tab (DEV-050): the device's DT, whose change renames every function of the
/// device, and its main function's function text.
/// The routing path / routing point tab (CAB-059): the routing length, empty for the one
/// computed from the drawing and the page scale; a path's type (CAB-048).
fn topology_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    use seized_core::topology as tp;
    let o = state
        .session()
        .and_then(|s| s.doc.get(d.id).map(|o| (s, o)));
    let path = o.is_some_and(|(_, o)| tp::is_path(o));
    egui::Grid::new("component_topology")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Routing length (mm)"));
            ui.text_edit_singleline(&mut d.routing_length)
                .labelled_by(l.id);
            ui.end_row();
            if let Some((s, o)) = o.filter(|_| path) {
                ui.label(i.tr("Routing length (automatic)"));
                ui.label(
                    tp::automatic_length(&s.doc, o)
                        .map(|l| format!("{l:.1}"))
                        .unwrap_or_default(),
                );
                ui.end_row();
                let l = ui.label(i.tr("Routing path type"));
                ui.text_edit_singleline(&mut d.path_type).labelled_by(l.id);
                ui.end_row();
                let end = |id: Option<ObjectId>| {
                    id.and_then(|id| s.doc.get(id))
                        .map(|e| device_tag::shown(&s.doc, e, &state.completion()))
                        .unwrap_or_default()
                };
                let ends = tp::ends(o);
                ui.label(i.tr("Source"));
                ui.label(end(ends.map(|e| e.0)));
                ui.end_row();
                ui.label(i.tr("Target"));
                ui.label(end(ends.map(|e| e.1)));
                ui.end_row();
            }
        });
}

impl AppState {
    /// "Update connection point pattern" (CAB-060): the part's pattern with the points of
    /// the device's functions becomes the dialog's local pattern.
    pub fn update_dialog_pattern(&self, d: &mut ComponentDialog) {
        use seized_core::topology as tp;
        let Some(s) = self.session() else {
            return;
        };
        let Some(o) = s.doc.get(d.id) else {
            return;
        };
        let rows = tp::updated_pattern(&s.doc, o, &self.completion());
        d.pattern = Some(PatternEdit {
            local: true,
            rows: rows
                .into_iter()
                .map(|r| (r, tp::Status::Unchanged))
                .collect(),
        });
    }
}

/// The connection point pattern tab (CAB-060): local or the part's; a local pattern's rows
/// are edited, with their status against the part's.
fn pattern_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    use seized_core::topology::Status;
    let mut update = false;
    ui.horizontal(|ui| {
        if let Some(p) = d.pattern.as_mut() {
            ui.checkbox(&mut p.local, i.tr("Local connection point pattern"));
        }
        update = ui.button(i.tr("Update connection point pattern")).clicked();
    });
    if update {
        state.update_dialog_pattern(d);
    }
    let Some(p) = d.pattern.as_mut() else {
        return;
    };
    let local = p.local;
    let mut remove = None;
    egui::ScrollArea::both()
        .vscroll(crate::multi_user_ui::scrolls(ui))
        .show(ui, |ui| {
            egui::Grid::new("component_pattern")
                .striped(true)
                .num_columns(10)
                .show(ui, |ui| {
                    for h in [
                        "Status",
                        "Connection point designation",
                        "Plug designation",
                        "Level",
                        "Internal / external index",
                        "X",
                        "Y",
                        "Z",
                        "Additional length",
                        "",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, (row, status)) in p.rows.iter_mut().enumerate() {
                        ui.label(i.tr(match status {
                            Status::Unchanged => "As the part",
                            Status::PartOnly => "On the part only",
                            Status::FunctionOnly => "On the function only",
                        }));
                        ui.add_enabled_ui(local, |ui| {
                            ui.text_edit_singleline(&mut row.designation);
                        });
                        ui.add_enabled_ui(local, |ui| {
                            ui.text_edit_singleline(&mut row.plug);
                        });
                        ui.add_enabled(local, egui::DragValue::new(&mut row.level));
                        ui.add_enabled(local, egui::DragValue::new(&mut row.index));
                        for v in [&mut row.x, &mut row.y, &mut row.z, &mut row.extra] {
                            ui.add_enabled(local, egui::DragValue::new(v).speed(1.0));
                        }
                        if ui
                            .add_enabled(local, egui::Button::new(i.tr("Remove")))
                            .clicked()
                        {
                            remove = Some(k);
                        }
                        ui.end_row();
                    }
                });
        });
    if let Some(k) = remove {
        p.rows.remove(k);
    }
    if local && ui.button(i.tr("Add point")).clicked() {
        p.rows.push((Default::default(), Status::FunctionOnly));
    }
}

/// CAB-075: the Wire harness / Cable unit tab: the name, offered from the names in use.
fn harness_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    let Some((kind, name)) = d.harness.as_mut() else {
        return;
    };
    let used: Vec<String> = state
        .session()
        .map(|s| {
            seized_core::harness::harnesses(&s.doc)
                .into_iter()
                .filter(|h| h.kind == *kind && !h.name.is_empty())
                .map(|h| h.name)
                .collect()
        })
        .unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(i.tr(match kind {
            seized_core::harness::Kind::Harness => "Wire harness name",
            seized_core::harness::Kind::CableUnit => "Cable unit name",
        }));
        ui.text_edit_singleline(name);
        egui::ComboBox::from_id_salt("harness_names")
            .selected_text("")
            .show_ui(ui, |ui| {
                for n in used {
                    if ui.selectable_label(false, &n).clicked() {
                        *name = n;
                    }
                }
            });
    });
}

/// CAB-061: the connected-structures filter: criteria AND-combined, each active or not,
/// negated or not, a property, an operator and a value.
fn structures_filter_ui(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    use seized_core::filter::{Criterion, Operator, Row};
    let Some(f) = d.structures_filter.as_mut() else {
        return;
    };
    ui.strong(i.tr("Connected structures"));
    let mut remove = None;
    egui::Grid::new("structures_filter")
        .striped(true)
        .show(ui, |ui| {
            for h in ["Active", "Negated", "Criterion", "Operator", "Value"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, row) in f.rows.iter_mut().enumerate() {
                let Row::Criterion(c) = row else { continue };
                ui.checkbox(&mut c.active, "");
                ui.checkbox(&mut c.negated, "");
                ui.text_edit_singleline(&mut c.key);
                egui::ComboBox::from_id_salt(("structures_op", k))
                    .selected_text(format!("{:?}", c.op))
                    .show_ui(ui, |ui| {
                        for op in Operator::ALL {
                            ui.selectable_value(&mut c.op, op, format!("{op:?}"));
                        }
                    });
                ui.text_edit_singleline(&mut c.value);
                if ui.button(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        f.rows.remove(k);
    }
    if ui.button(i.tr("Add criterion")).clicked() {
        f.rows.push(Row::Criterion(Criterion::new(
            seized_core::identifier::Block::LocationDesignation.key(),
            Operator::Equal,
            "",
        )));
    }
    ui.separator();
}

/// A structure routing point's connected structures (CAB-042): its structure and the
/// topology functions of that structure.
fn connected_structures_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
) {
    structures_filter_ui(ui, i, d);
    use seized_core::identifier::{Block, DEVICE_BLOCKS};
    let Some(s) = state.session() else {
        return;
    };
    let Some(o) = s.doc.get(d.id) else {
        return;
    };
    let structure = |f: &seized_core::object::Object| -> Vec<String> {
        DEVICE_BLOCKS
            .iter()
            .filter(|b| **b != Block::Device)
            .map(|b| Function(f).block(*b).to_string())
            .collect()
    };
    let mine = structure(o);
    let c = state.completion();
    let functions: Vec<String> = s
        .doc
        .of_class(function::CLASS)
        .filter(|f| f.id != o.id && seized_core::topology::is_topology_function(f))
        .filter(|f| structure(f) == mine)
        .map(|f| device_tag::shown(&s.doc, f, &c))
        .collect();
    ui.label(i.tr("Topology functions of this structure"));
    if functions.is_empty() {
        ui.weak(i.tr("None"));
    }
    for f in functions {
        ui.label(f);
    }
}

fn device_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    let main = state.session().and_then(|s| {
        let o = s.doc.get(d.id)?;
        let c = state.completion();
        let key = Function(o).device_key(&c);
        let dev = function::devices(&s.doc, &c)
            .into_iter()
            .find(|x| x.tag == key)?;
        s.doc.get(dev.main?).cloned()
    });
    egui::Grid::new("device_tab").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Displayed DT"));
        if ui
            .text_edit_singleline(&mut d.displayed)
            .labelled_by(l.id)
            .changed()
        {
            d.device_scope = true;
        }
        ui.end_row();
        ui.label(i.tr("Main function"));
        ui.weak(main.as_ref().map_or_else(
            || i.tr("none").to_string(),
            |m| {
                Function(m)
                    .definition()
                    .map_or(String::new(), |x| x.name().to_string())
            },
        ));
        ui.end_row();
        ui.label(i.tr("Function text"));
        ui.weak(
            main.as_ref()
                .and_then(|m| m.get(function::FUNCTION_TEXT_KEY))
                .and_then(Value::as_ml)
                .and_then(|t| t.get(&state.lang, &state.lang))
                .unwrap_or(""),
        );
        ui.end_row();
    });
    ui.weak(i.tr("A new DT here renames every function of the device"));
}

/// Global editing mode (DEV-047): the properties dialog's DT changes the whole device.
pub const GLOBAL_EDITING_SETTING: &str = "user.editing.global";

/// Keys shown by the dialog's own fields or not meant for the table.
const NOT_IN_TABLE: [&str; 15] = [
    seized_core::arrangement::KEY,
    function::DEFINITION_KEY,
    function::MAIN_KEY,
    function::REPRESENTATION_KEY,
    function::FUNCTION_TEXT_KEY,
    function::POINT_COUNT_KEY,
    function::Flag::Safety.key(),
    function::Flag::SignalIsolation.key(),
    function::Flag::NetConnecting.key(),
    seized_core::graphics::GEOMETRY_KEY,
    seized_core::component::LIBRARY_KEY,
    seized_core::component::NUMBER_KEY,
    seized_core::component::VARIANT_KEY,
    seized_core::layers::LAYER_KEY,
    seized_core::format::COLOR_KEY,
];

/// Whether the table can show and edit property `def`.
fn editable(def: &seized_core::props::PropertyDef) -> bool {
    use seized_core::value::ValueType as T;
    !def.read_only
        && !def.internal
        && def.slots == seized_core::props::Slots::Single
        && matches!(
            def.value_type,
            T::Text | T::MlText | T::Int | T::Dec | T::Bool
        )
        && !NOT_IN_TABLE.contains(&def.key.as_str())
        && !seized_core::identifier::DEVICE_BLOCKS
            .iter()
            .any(|b| b.key() == def.key)
        && def.key != seized_core::format::VISIBILITY_KEY
}

/// A table cell's text for `v`.
fn cell_text(v: Option<&Value>, lang: &seized_core::value::Lang) -> String {
    match v {
        Some(Value::MlText(m)) => m.get(lang, lang).unwrap_or("").to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Int(n)) => n.to_string(),
        Some(Value::Dec(x)) => x.to_string(),
        Some(v) => v.as_text().unwrap_or("").to_string(),
        None => String::new(),
    }
}

/// The configure-properties window (DEV-039): the configuration being edited, Default
/// being the per-kind one, and its keys.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigureDialog {
    pub scheme: String,
    /// Name typed for New, Copy and Import.
    pub name: String,
    pub keys: Vec<String>,
    /// The kind of function Default configures.
    pub kind: &'static str,
    pub error: Option<String>,
}

impl AppState {
    /// The table configuration in use (DEV-039): Default or a user's scheme.
    pub fn component_table_scheme(&self) -> String {
        let name = self.settings.text(function::TABLE_SCHEME_SETTING);
        if self.component_table_schemes.get(&name).is_some() {
            name.to_string()
        } else {
            seized_core::scheme::DEFAULT_SCHEME.to_string()
        }
    }

    /// The keys configuration `scheme` shows for a function of `kind`: Default's are the
    /// kind's, a user scheme's its own.
    fn configured_keys(&self, scheme: &str, kind: &str) -> Vec<String> {
        match self.component_table_schemes.get(scheme) {
            Some(s) if !s.origin.read_only() => s
                .values
                .get(function::TABLE_SCHEME_KEYS)
                .and_then(Value::as_text)
                .unwrap_or("")
                .split(';')
                .filter(|k| !k.is_empty())
                .map(str::to_string)
                .collect(),
            _ => function::table_keys(&self.settings.text(function::TABLE_SETTING), kind),
        }
    }

    /// The table of `o` (DEV-039): the properties the configuration in use shows. With the
    /// Default configuration the editable ones `o` holds values for follow, as they cannot
    /// be left out; a user-defined configuration shows only its own.
    pub fn component_table(&self, o: &seized_core::object::Object) -> Vec<(String, String)> {
        let reg = seized_core::props::PropertyRegistry::shared();
        let scheme = self.component_table_scheme();
        let kind = function::table_kind(Function(o));
        let mut keys: Vec<String> = self
            .configured_keys(&scheme, kind)
            .into_iter()
            .filter(|k| reg.get(function::CLASS, k).is_some_and(editable))
            .collect();
        if scheme == seized_core::scheme::DEFAULT_SCHEME {
            let mut filled: Vec<String> = o
                .props
                .iter()
                .filter(|(k, slot, _)| *slot == 0 && !keys.iter().any(|x| x == k))
                .filter(|(k, _, _)| reg.get(function::CLASS, k).is_some_and(editable))
                .map(|(k, _, _)| k.to_string())
                .collect();
            filled.sort();
            keys.extend(filled);
        }
        // P3D-045: what the placement tab shows is held here whatever the configuration.
        if seized_core::placement3d::is_item(o) {
            for k in crate::devices3d_ui::PLACEMENT_TAB_KEYS {
                if o.get(k).is_some() && !keys.iter().any(|x| x == k) {
                    keys.push(k.to_string());
                }
            }
        }
        keys.into_iter()
            .map(|k| {
                let text = cell_text(o.get(&k), &self.lang);
                (k, text)
            })
            .collect()
    }
}

/// Pastes copied properties into a table (DEV-039, "Paste properties / values"): those it
/// shows take the values, the others are added.
pub fn paste_properties(table: &mut Vec<(String, String)>, copied: &[(String, String)]) {
    for (k, v) in copied {
        match table.iter_mut().find(|(x, _)| x == k) {
            Some((_, t)) => *t = v.clone(),
            None => table.push((k.clone(), v.clone())),
        }
    }
}

/// The properties table with its configuration, Configure, and copying and pasting
/// properties with their values (DEV-039).
pub(crate) fn table_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
    kind: &'static str,
) {
    let reg = seized_core::props::PropertyRegistry::shared();
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(i.tr("Properties"));
        let current = state.component_table_scheme();
        let mut chosen = None;
        let l = ui.label(i.tr("Configuration"));
        egui::ComboBox::from_id_salt("component_table_scheme")
            .selected_text(&current)
            .show_ui(ui, |ui| {
                for n in state.component_table_schemes.names() {
                    if ui.selectable_label(n == current, n).clicked() {
                        chosen = Some(n.to_string());
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if let Some(n) = chosen {
            match state.set_setting(function::TABLE_SCHEME_SETTING, Value::Text(n)) {
                Ok(()) => refresh_table(state, d),
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Configure…")).clicked() {
            let scheme = state.component_table_scheme();
            d.configure = Some(ConfigureDialog {
                keys: state.configured_keys(&scheme, kind),
                scheme,
                name: String::new(),
                kind,
                error: None,
            });
        }
        if ui
            .button(i.tr("Copy properties"))
            .on_hover_text(i.tr("Copy the table's properties with their values"))
            .clicked()
        {
            state.property_clipboard = d.table.clone();
        }
        if ui
            .add_enabled(
                !state.property_clipboard.is_empty(),
                egui::Button::new(i.tr("Paste properties / values")),
            )
            .on_hover_text(
                i.tr("Shown properties take the copied values, the others are added to the table"),
            )
            .clicked()
        {
            paste_properties(&mut d.table, &state.property_clipboard);
        }
        if ui.button(i.tr("Add properties…")).clicked() {
            d.property_pick = Some(PropertyPick::default());
        }
    });
    let subtrades = subtrades_offered(state, d);
    let own = own_fields(d);
    let mut delete = None;
    egui::Grid::new("component_table")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for (key, text) in &mut d.table {
                let Some(def) = reg.get(function::CLASS, key) else {
                    continue;
                };
                if own.contains(&key.as_str()) {
                    continue;
                }
                let l = ui.label(i.tr(&def.name));
                if def.value_type == seized_core::value::ValueType::Bool {
                    let mut on = text == "true";
                    if ui.checkbox(&mut on, "").labelled_by(l.id).changed() {
                        *text = on.to_string();
                    }
                } else if let seized_core::props::Editor::Choice(choices) = &def.editor {
                    let name = |v: &Value| choices.iter().find(|(c, _)| c == v).map(|(_, n)| n);
                    let current = choices
                        .iter()
                        .map(|(v, _)| v)
                        .find(|v| cell_text(Some(v), &state.lang) == *text);
                    egui::ComboBox::from_id_salt(("component_table", key.as_str()))
                        .selected_text(current.and_then(name).map_or("", |n| i.tr(n)))
                        .show_ui(ui, |ui| {
                            for (v, n) in choices {
                                if ui.selectable_label(current == Some(v), i.tr(n)).clicked() {
                                    *text = cell_text(Some(v), &state.lang);
                                }
                            }
                        })
                        .response
                        .labelled_by(l.id);
                } else if key == seized_core::trade::SUBTRADE_KEY {
                    // FLU-016: free text, with the subtrades in use beside it.
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(text).min_size(egui::vec2(280.0, 0.0)))
                            .labelled_by(l.id);
                        ui.add_enabled_ui(!subtrades.is_empty(), |ui| {
                            ui.menu_button("…", |ui| {
                                for v in &subtrades {
                                    if ui.button(v).clicked() {
                                        text.clone_from(v);
                                        ui.close();
                                    }
                                }
                            })
                            .response
                            .on_hover_text(i.tr("Choose from the list"));
                        });
                    });
                } else {
                    // Not the last column: without a width the grid squeezes it.
                    ui.add(egui::TextEdit::singleline(text).min_size(egui::vec2(280.0, 0.0)))
                        .labelled_by(l.id);
                }
                if ui
                    .small_button("✖")
                    .on_hover_text(i.tr("Delete the property and its value"))
                    .clicked()
                {
                    delete = Some(key.clone());
                }
                ui.end_row();
            }
        });
    if let Some(key) = delete {
        d.table.retain(|(k, _)| *k != key);
        d.deleted.push(key);
    }
}

/// The properties of the table that have a field of their own beside it.
fn own_fields(d: &ComponentDialog) -> &'static [&'static str] {
    if d.subject == Subject::Placement
        && seized_core::panel_layout::is_terminal_placement(&d.definition)
    {
        &[seized_core::terminal::DESIGNATION_KEY]
    } else {
        &[]
    }
}

/// The property selection (GED-080): the properties found and those ticked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PropertyPick {
    pub find: String,
    pub chosen: std::collections::BTreeSet<String>,
}

/// The property selection window: `Some(true)` on OK, which adds the ticked properties.
fn property_pick_window(
    ctx: &egui::Context,
    i: &I18n,
    p: &mut PropertyPick,
    table: &[(String, String)],
) -> Option<bool> {
    let mut answer = None;
    let mut open = true;
    egui::Window::new(i.tr("Property selection"))
        .collapsible(false)
        .default_size([420.0, 420.0])
        .order(egui::Order::Foreground)
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Panel::bottom("property_pick_answer").show(ui, |ui| {
                answer = crate::app::ok_cancel(ui, i, "OK");
            });
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Find"));
                ui.text_edit_singleline(&mut p.find).labelled_by(l.id);
            });
            let find = p.find.trim().to_lowercase();
            let mut rows: Vec<(&str, &str)> = seized_core::props::PropertyRegistry::shared()
                .class(function::CLASS)
                .filter(|def| editable(def) && !table.iter().any(|(k, _)| *k == def.key))
                .map(|def| (i.tr(&def.name), def.key.as_str()))
                .filter(|(name, _)| name.to_lowercase().contains(&find))
                .collect();
            rows.sort_unstable();
            let height = ui.spacing().interact_size.y;
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(
                ui,
                height,
                rows.len(),
                |ui, shown| {
                    for (name, key) in &rows[shown] {
                        let mut on = p.chosen.contains(*key);
                        if ui.checkbox(&mut on, *name).on_hover_text(*key).changed() {
                            if on {
                                p.chosen.insert(key.to_string());
                            } else {
                                p.chosen.remove(*key);
                            }
                        }
                    }
                },
            );
        });
    if open { answer } else { Some(false) }
}

/// The subtrades the table offers (FLU-016): those in use for the trade chosen in it, else
/// for the function's own.
fn subtrades_offered(state: &AppState, d: &ComponentDialog) -> Vec<String> {
    use seized_core::format::Choice;
    use seized_core::trade::{self, Trade};
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return Vec::new();
    };
    let chosen = crate::terminal_ui::get(d, trade::KEY)
        .parse()
        .ok()
        .map(Trade::from_code);
    chosen
        .or_else(|| doc.get(d.id).map(trade::of))
        .map(|t| trade::subtrades(doc, t, &state.lang))
        .unwrap_or_default()
}

/// Puts into the dialog's table what a command changed of its function, `before` being the
/// function as it was: rows typed into stay as they are, unless the command wrote them.
pub(crate) fn take_over(
    state: &AppState,
    d: &mut ComponentDialog,
    before: &seized_core::object::Object,
) {
    let Some(o) = state.session().and_then(|s| s.doc.get(d.id)) else {
        return;
    };
    let reg = seized_core::props::PropertyRegistry::shared();
    let keys: std::collections::BTreeSet<&str> = before
        .props
        .iter()
        .chain(o.props.iter())
        .filter(|(_, slot, _)| *slot == 0)
        .map(|(k, ..)| k)
        .filter(|k| before.get(k) != o.get(k))
        .filter(|k| reg.get(function::CLASS, k).is_some_and(editable))
        .collect();
    for key in keys {
        crate::terminal_ui::set(d, key, cell_text(o.get(key), &state.lang));
    }
}

/// The table of the dialog's function again, keeping what was typed into rows that stay.
fn refresh_table(state: &AppState, d: &mut ComponentDialog) {
    let Some(o) = state.session().and_then(|s| s.doc.get(d.id)).cloned() else {
        return;
    };
    let edited: Vec<(String, String)> = std::mem::take(&mut d.table);
    d.table = state.component_table(&o);
    for (k, t) in &mut d.table {
        if let Some((_, old)) = edited.iter().find(|(x, _)| x == k) {
            *t = old.clone();
        }
    }
}

/// The configure-properties window (DEV-039): the scheme toolbar over the configurations,
/// Default being the kind's, and the chosen one's properties in order. OK stores them (the
/// kind's for Default, the scheme's otherwise) and uses the configuration. `Some(true)` on
/// OK.
fn configure_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    c: &mut ConfigureDialog,
) -> Option<bool> {
    use crate::widgets::{KeyList, SchemeTarget, run_scheme_cmd, scheme_bar};
    use seized_core::scheme::SchemeOrigin;
    let mut answer = None;
    egui::Window::new(i.tr("Configure properties"))
        .collapsible(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            if let Some(cmd) = scheme_bar(
                ui,
                i,
                "component_table_schemes",
                &state.component_table_schemes,
                &c.scheme,
            ) {
                let current = std::collections::BTreeMap::from([(
                    function::TABLE_SCHEME_KEYS.to_string(),
                    Value::Text(c.keys.join(";")),
                )]);
                let config_root = state.config.root.clone();
                let result = run_scheme_cmd(
                    cmd,
                    SchemeTarget {
                        set: &mut state.component_table_schemes,
                        selected: &c.scheme,
                        origin: SchemeOrigin::User,
                        config_root: &config_root,
                    },
                    &mut c.name,
                    || current,
                    i,
                )
                .and_then(|out| {
                    if let Some(n) = out.selected {
                        c.keys = state.configured_keys(&n, c.kind);
                        c.scheme = n;
                    }
                    if let Some(m) = out.status {
                        state.status = m;
                    }
                    if out.changed {
                        state.save_user_schemes(&state.component_table_schemes)?;
                    }
                    Ok(())
                });
                c.error = result.err();
            }
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut c.name).labelled_by(l.id);
            });
            ui.separator();
            let reg = seized_core::props::PropertyRegistry::shared();
            let mut candidates: Vec<(String, String)> = reg
                .class(function::CLASS)
                .filter(|d| editable(d))
                .map(|d| (d.key.clone(), d.name.clone()))
                .collect();
            candidates.sort_by(|a, b| a.1.cmp(&b.1));
            KeyList {
                id_salt: "configure_properties",
                candidates: &candidates,
                fixed: &[],
                editable: true,
            }
            .show(ui, i, &mut c.keys);
            crate::backstage::show_error(ui, &c.error);
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    answer
}

/// What "use existing" picked (FUN-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Existing {
    /// A device: only its DT is adopted.
    Device(ObjectId),
    /// A function: its DT and its editable properties.
    Function(ObjectId),
}

/// The menu of the project's devices and their functions, other than `own`.
fn existing_menu(state: &AppState, ui: &mut egui::Ui, i: &I18n, own: ObjectId) -> Option<Existing> {
    let s = state.session()?;
    // CAB-015: a cable definition or shield takes only cables' DTs and functions.
    let cable_part = |o: &seized_core::object::Object| {
        seized_core::cable::is_cable(o) || seized_core::cable::is_shield(o)
    };
    let cable_own = s.doc.get(own).is_some_and(cable_part);
    let fits = |id: &ObjectId| !cable_own || s.doc.get(*id).is_some_and(cable_part);
    let devices: Vec<_> = function::devices(&s.doc, &state.completion())
        .into_iter()
        .filter(|d| !d.tag.is_empty() && d.functions.iter().any(fits))
        .collect();
    let mut picked = None;
    ui.add_enabled_ui(!devices.is_empty(), |ui| {
        ui.menu_button(i.tr("Existing"), |ui| {
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    for dev in &devices {
                        ui.menu_button(&dev.tag, |ui| {
                            if ui.button(i.tr("Device tag only")).clicked() {
                                picked = Some(Existing::Device(dev.functions[0]));
                                ui.close();
                            }
                            for fid in dev.functions.iter().filter(|f| **f != own && fits(f)) {
                                let Some(o) = s.doc.get(*fid) else {
                                    continue;
                                };
                                let f = Function(o);
                                let label = format!(
                                    "{} {}",
                                    f.definition().map_or("?", |d| d.name()),
                                    point_lines(o, POINT_DESIGNATION, f.point_count())
                                        .replace('\n', ":")
                                );
                                // DEV-064: a protected function cannot be used.
                                let free = !seized_core::protection::device(o);
                                if ui
                                    .add_enabled(free, egui::Button::new(label))
                                    .on_disabled_hover_text(i.tr("Device-protected"))
                                    .clicked()
                                {
                                    picked = Some(Existing::Function(*fid));
                                    ui.close();
                                }
                            }
                        });
                    }
                });
        })
        .response
        .on_hover_text(i.tr("Use an existing device or function"));
    });
    picked
}

/// Adopt what "use existing" picked (FUN-003): a device gives only its DT; a function also
/// its function text and connection point designations and descriptions. The main
/// function stays with the device's main function.
fn adopt(state: &AppState, d: &mut ComponentDialog, ctx: &device_tag::Context, pick: Existing) {
    let Some(s) = state.session() else {
        return;
    };
    let (Existing::Device(id) | Existing::Function(id)) = pick;
    let Some(o) = s.doc.get(id) else {
        return;
    };
    let dt = DtSettings::from_settings(&state.settings).for_object(o);
    d.displayed = device_tag::displayed(
        &device_tag::blocks_of(o),
        ctx,
        &state.page_structure.syntax,
        &dt,
    );
    d.main = false;
    if let Existing::Function(_) = pick {
        let points = Function(o).point_count();
        d.designations = point_lines(o, POINT_DESIGNATION, points);
        d.descriptions = point_lines(o, function::POINT_DESCRIPTION, points);
        d.function_text = match o.get(function::FUNCTION_TEXT_KEY) {
            Some(Value::MlText(m)) => m.get(&state.lang, &state.lang).unwrap_or("").to_string(),
            _ => String::new(),
        };
        // PLC-026: a PLC point re-used takes its PLC data too.
        if seized_core::plc::is_point(o) {
            use seized_core::plc as p;
            for k in [
                p::ADDRESS_KEY,
                p::SYMBOLIC_ADDRESS_KEY,
                p::CHANNEL_KEY,
                p::PLUG_KEY,
                p::DATA_TYPE_KEY,
                p::SIGNAL_RANGE_KEY,
            ] {
                crate::terminal_ui::set(d, k, o.text(k).to_string());
            }
            d.adopted = Some(o.id);
        }
        // CAB-015: an unplaced cable definition used moves its data onto this one and goes.
        if seized_core::cable::is_cable(o) && !Function(o).is_placed(&s.doc) {
            for (k, _) in crate::cable_ui::DATA {
                crate::terminal_ui::set(d, k, o.text(k).to_string());
            }
            d.adopted = Some(o.id);
        }
    }
}

/// PLC-026: the next unplaced PLC point of the function's definition group after the one
/// adopted last, adopted (the Displayed DT chooser's next-button).
pub(crate) fn adopt_next_plc(state: &AppState, d: &mut ComponentDialog) {
    let Some(s) = state.session() else {
        return;
    };
    let Some(o) = s.doc.get(d.id) else {
        return;
    };
    let group = |x: &seized_core::object::Object| {
        Function(x)
            .definition()
            .map(|def| def.group_key().to_string())
    };
    let mine = group(o);
    let candidates: Vec<ObjectId> = seized_core::plc_views::list(&s.doc, &state.completion())
        .into_iter()
        .filter(|id| {
            *id != d.id
                && s.doc.get(*id).is_some_and(|x| {
                    seized_core::plc::is_point(x)
                        && !Function(x).is_placed(&s.doc)
                        && group(x) == mine
                })
        })
        .collect();
    let next = match d
        .adopted
        .and_then(|a| candidates.iter().position(|x| *x == a))
    {
        Some(k) => candidates.get((k + 1) % candidates.len()).copied(),
        None => candidates.first().copied(),
    };
    if let Some(n) = next {
        let ctx = seized_core::boxes::context(&s.doc, o, &state.completion());
        adopt(state, d, &ctx, Existing::Function(n));
    }
}

/// The Contact image part of the Display tab (DEV-057): New with its alignment, or the
/// image's position, alignment and, user-defined, its own options.
fn contact_image_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    image: &mut Option<seized_core::contact_image::ContactImage>,
    forms: &[String],
) {
    use seized_core::contact_image::{Alignment, ContactImage};
    use seized_core::format::Choice;
    let Some(c) = image.as_mut() else {
        ui.label(i.tr("The component shows its cross-references as a list."));
        for a in Alignment::ALL {
            if ui
                .button(format!("{} ({})", i.tr("New"), i.tr(a.name())))
                .clicked()
            {
                *image = Some(ContactImage {
                    alignment: a.code(),
                    ..ContactImage::default()
                });
            }
        }
        return;
    };
    let mut delete = false;
    egui::Grid::new("contact_image")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Alignment"));
            let mut a = c.alignment();
            egui::ComboBox::from_id_salt("contact_image_alignment")
                .selected_text(i.tr(a.name()))
                .show_ui(ui, |ui| {
                    for x in Alignment::ALL {
                        ui.selectable_value(&mut a, *x, i.tr(x.name()));
                    }
                })
                .response
                .labelled_by(l.id);
            c.alignment = a.code();
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut c.auto, i.tr("Align automatically"));
            ui.end_row();
            for (k, label) in ["X", "Y"].into_iter().enumerate() {
                let l = ui.label(label);
                let v = if k == 0 {
                    &mut c.offset.0
                } else {
                    &mut c.offset.1
                };
                ui.add_enabled(!c.auto, egui::DragValue::new(v).speed(1.0).suffix(" mm"))
                    .labelled_by(l.id);
                ui.end_row();
            }
            ui.label("");
            ui.checkbox(&mut c.user_defined, i.tr("User-defined"));
            ui.end_row();
        });
    // EDT-019: only a user-defined image takes its own options.
    ui.add_enabled_ui(c.user_defined, |ui| {
        let o = &mut c.options;
        // EDT-017: an embedded form (EDT-012) greys the individual options out.
        ui.horizontal(|ui| {
            ui.label(i.tr("Embedded form"));
            crate::widgets::form_combo(ui, i, "contact_image_form", forms, &mut o.embedded_form);
        });
        let individual = o.embedded_form.trim().is_empty();
        ui.add_enabled_ui(individual, |ui| contact_image_options_ui(ui, i, o));
    });
    if ui.button(i.tr("Delete contact image")).clicked() {
        delete = true;
    }
    if delete {
        *image = None;
    }
}

/// The individual options of a user-defined contact image (EDT-017).
fn contact_image_options_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    o: &mut seized_core::contact_image::Options,
) {
    use seized_core::contact_image as ci;
    {
        let flags: [&mut bool; 14] = [
            &mut o.own_reference,
            &mut o.symbols,
            &mut o.vertical,
            &mut o.vertical_texts,
            &mut o.underline_nc,
            &mut o.shrink,
            &mut o.left,
            &mut o.hide_left,
            &mut o.hide_right,
            &mut o.tabular,
            &mut o.variable_cross,
            &mut o.part_number_1,
            &mut o.part_number_2,
            &mut o.part_type,
        ];
        for (flag, (_, label, _)) in flags.into_iter().zip(ci::FLAGS) {
            ui.checkbox(flag, i.tr(label));
        }
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Rotation angle"));
            ui.add(egui::DragValue::new(&mut o.rotation).speed(1.0).suffix("°"))
                .labelled_by(l.id);
        });
    }
}

/// The values of per-point property `key` of `o`, one line per connection point.
fn point_lines(o: &seized_core::object::Object, key: &str, points: usize) -> String {
    (1..=points.max(1))
        .map(|n| {
            o.props
                .get(key, n as u16)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end_matches('\n')
        .to_string()
}

/// The changes that store `text`, one line per connection point, in per-point property
/// `key` of `o`; slots past the lines are cleared.
fn point_changes(
    o: &seized_core::object::Object,
    key: &str,
    text: &str,
    points: usize,
) -> Vec<seized_core::command::Change> {
    let lines: Vec<&str> = text.lines().collect();
    let mut changes = Vec::new();
    for n in 1..=points.max(lines.len()) {
        let want = lines.get(n - 1).map(|t| t.trim()).filter(|t| !t.is_empty());
        let have = o.props.get(key, n as u16).and_then(Value::as_text);
        if want != have {
            changes.push(seized_core::command::Change::SetProp {
                id: o.id,
                key: key.into(),
                slot: n as u16,
                value: want.map(|t| Value::Text(t.into())),
            });
        }
    }
    changes
}

/// The components that take connection point designations entered at `o` (DEV-036): those
/// adopting its DT, unless it is a terminal or pin, which keep their own.
fn chain<'a>(
    doc: &'a seized_core::object::Document,
    o: &seized_core::object::Object,
    inh: &seized_core::boxes::Inheritance,
) -> Vec<&'a seized_core::object::Object> {
    match function::table_kind(Function(o)) {
        "terminals" | "plugs" => Vec::new(),
        _ => seized_core::adoption::followers(doc, o, inh),
    }
}

/// The designation sets offered at `o` (DEV-036): the definition's, less those other
/// functions of its device use, and one serving its whole chain.
fn designation_sets(state: &AppState, id: ObjectId, sets: &[Vec<String>]) -> Vec<Vec<String>> {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return sets.to_vec();
    };
    let Some(o) = doc.get(id) else {
        return sets.to_vec();
    };
    let followers = chain(doc, o, &state.completion().inheritance);
    if followers.is_empty() {
        return sets.to_vec();
    }
    let mine: Vec<ObjectId> = std::iter::once(id)
        .chain(followers.iter().map(|f| f.id))
        .collect();
    let used: Vec<Vec<String>> = function::device_of(doc, id, &state.completion())
        .into_iter()
        .filter(|f| !mine.contains(f))
        .filter_map(|f| doc.get(f))
        .map(|f| {
            (1..=Function(f).point_count())
                .filter_map(|n| f.props.get(POINT_DESIGNATION, n as u16))
                .filter_map(Value::as_text)
                .map(str::to_string)
                .collect()
        })
        .collect();
    seized_core::adoption::chain_sets(sets, &used, mine.len())
}

/// What object `id` of a subproject refers to in the original project (PRJ-079), as a row
/// of a properties grid; no row for any other object.
pub fn external_reference_row(state: &AppState, ui: &mut egui::Ui, i: &I18n, id: ObjectId) {
    let text = state
        .session()
        .and_then(|s| s.doc.get(id))
        .map(|o| o.text(seized_core::xref::EXTERNAL_KEY))
        .unwrap_or_default();
    if !text.is_empty() {
        ui.label(i.tr("External cross-reference"));
        ui.label(text).on_hover_text(i.tr(
            "In the project this one is a subproject of; @ stands for a reference of this project",
        ));
        ui.end_row();
    }
}

/// A field of one line per connection point, with a menu of the definition's recommended
/// sets (FUN-006).
fn per_point_field(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    text: &mut String,
    sets: &[Vec<String>],
) {
    let l = ui.label(i.tr(label));
    ui.horizontal(|ui| {
        ui.add(
            crate::widgets::multiline(text)
                .desired_rows(2)
                .desired_width(160.0),
        )
        .labelled_by(l.id)
        .on_hover_text(i.tr("One entry per line, in connection point order"));
        ui.add_enabled_ui(!sets.is_empty(), |ui| {
            ui.menu_button("…", |ui| {
                for set in sets {
                    if ui.button(set.join(" / ")).clicked() {
                        *text = set.join("\n");
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(i.tr("Recommended sets of the function definition"));
        });
    });
    ui.end_row();
}

/// The rows of a two-column grid for the displayed and the full DT, with the ways to choose
/// one (FUN-003, DEV-042); `now` is the function's stored DT.
pub(crate) fn dt_rows(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
    ctx: &device_tag::Context,
    now: &[(Block, String)],
) {
    let l = ui.label(i.tr("Displayed DT"));
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut d.displayed).labelled_by(l.id);
        // FUN-003: use an existing device or function.
        if let Some(pick) = existing_menu(state, ui, i, d.id) {
            adopt(state, d, ctx, pick);
        }
        // DEV-042: the next free counter for these letters here.
        if ui
            .button(i.tr("Find new DT"))
            .on_hover_text("Ctrl+N")
            .clicked()
            && let Some(dt) = new_dt(state, d, ctx, None)
        {
            d.displayed = dt;
        }
        // FLU-021: the circuits and items of ISO 1219-2 tags.
        if state.iso_1219_tagged(d.id)
            && ui
                .button(i.tr("Select DT…"))
                .on_hover_text(
                    i.tr("The circuits and items in use, and the next free number of either"),
                )
                .clicked()
        {
            d.fluid_dt = Some(crate::fluid_ui::DtSelection::default());
        }
        // NUM-032, DEV-043: the identifier's subclasses.
        crate::subclass_ui::dt_menu(state, ui, i, d, ctx);
    });
    ui.end_row();
    ui.label(i.tr("Full DT"));
    let syntax = &state.page_structure.syntax;
    let dt = DtSettings::from_settings(&state.settings);
    let typed =
        device_tag::from_displayed(&d.displayed, ctx, syntax, &dt).unwrap_or_else(|_| now.to_vec());
    ui.horizontal(|ui| {
        ui.weak(device_tag::full(&typed, syntax));
        if ui
            .button("…")
            .on_hover_text(i.tr("Edit the full device tag"))
            .clicked()
        {
            d.full_dt = Some(FullDt {
                iso_1219: state.iso_1219_tagged(d.id),
                ..FullDt::new(&typed, syntax)
            });
        }
    });
    ui.end_row();
}

/// The function definition, with its selection (FUN-010).
fn definition_row(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
    symbol: Option<&SymbolRef>,
) {
    let def = seized_core::function_definitions::library().get(&d.definition);
    let l = ui.label(i.tr("Function definition"));
    ui.horizontal(|ui| {
        ui.label(def.map_or("?", |d| d.name()));
        if ui
            .button("…")
            .labelled_by(l.id)
            .on_hover_text(i.tr("Choose the function definition"))
            .clicked()
        {
            // FUN-010: no definition with fewer points than the symbol.
            let min_points = symbol.and_then(|r| {
                let doc = &state.session()?.doc;
                seized_core::component::symbol(doc, &r.library, r.number).map(|s| s.point_count())
            });
            d.choosing = Some(crate::function_definitions_ui::DefinitionsDialog {
                choosing: true,
                offer: crate::function_definitions_ui::Offer {
                    min_points,
                    point_type: def.and_then(seized_core::plc::point_type),
                    ..Default::default()
                },
                keep_logic: d.keep_logic,
                selected: Some(d.definition.clone()),
                ..Default::default()
            });
        }
    });
    ui.end_row();
}

/// Show the dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
) -> bool {
    // What the frame shows of the function, read once; the document is not held.
    let Some((symbol, ctx, blocks_now, defaults, placement)) = state.session().and_then(|s| {
        let o = s.doc.get(d.id)?;
        Some((
            SymbolRef::of(o),
            seized_core::boxes::context(&s.doc, o, &state.completion()),
            device_tag::blocks_of(o),
            Function(o).default_logic(),
            seized_core::placement3d::is_item(o),
        ))
    }) else {
        return true;
    };
    let def = seized_core::function_definitions::library().get(&d.definition);
    // PLC-038: the main tab of a bus port is its Bus port tab.
    let category = match d.subject {
        Subject::Placement => "Part placement",
        Subject::MountingPanel => "Mounting panel",
        Subject::Function if crate::plc_ui::is_bus_port(d) => "Bus port",
        Subject::Function => def.map_or("Function", |d| d.path[2].as_str()),
    }
    .to_string();
    ui.horizontal(|ui| {
        if placement {
            ui.selectable_value(&mut d.tab, Tab::Placement3d, i.tr("Part placement (3D)"));
        }
        ui.selectable_value(&mut d.tab, Tab::Function, i.tr(&category));
        // GED-080: a placement has no symbol and one part, on its main tab; a mounting
        // panel's parts are its main function's.
        if d.subject != Subject::Function {
            if d.subject == Subject::MountingPanel && d.main && d.parts.is_some() {
                ui.selectable_value(&mut d.tab, Tab::Parts, i.tr("Parts"));
            }
            ui.selectable_value(&mut d.tab, Tab::Display, i.tr("Display"));
            ui.selectable_value(&mut d.tab, Tab::Format, i.tr("Format"));
            return;
        }
        // DEV-050: in global mode an auxiliary function's device has a tab of its own.
        if d.global && !d.main {
            ui.selectable_value(
                &mut d.tab,
                Tab::Device,
                format!("{} ({})", i.tr(&category), i.tr("device")),
            );
        }
        match crate::terminal_ui::role(d) {
            Some(ReportRole::Terminal) => {
                ui.selectable_value(&mut d.tab, Tab::Terminal, i.tr("Terminal data"));
                // FLU-005: a single-line terminal has no connection data.
                if d.representation != Representation::SingleLine {
                    ui.selectable_value(&mut d.tab, Tab::Connections, i.tr("Connections"));
                }
            }
            Some(ReportRole::Pin) => {
                ui.selectable_value(&mut d.tab, Tab::Pin, i.tr("Pin data"));
                ui.selectable_value(&mut d.tab, Tab::Connections, i.tr("Connections"));
            }
            Some(ReportRole::Plug) => {
                ui.selectable_value(&mut d.tab, Tab::Plug, i.tr("Plug definition"));
            }
            Some(ReportRole::Cable) => {
                // FLU-033: a conduit's or line's tab, "(Device)" in global mode.
                let title = if d.definition.starts_with(seized_core::cable::CONDUIT_GROUP) {
                    let t = i.tr("Conduit / line data");
                    if d.global {
                        format!("{t} ({})", i.tr("Device"))
                    } else {
                        t.to_string()
                    }
                } else {
                    i.tr("Cable data").to_string()
                };
                ui.selectable_value(&mut d.tab, Tab::Cable, title);
            }
            Some(ReportRole::Shield) => {
                ui.selectable_value(&mut d.tab, Tab::Shield, i.tr("Shield data"));
            }
            Some(ReportRole::Harness) => {
                use seized_core::format::Choice;
                let title = d.harness.as_ref().map_or("Wire harness", |(k, _)| k.name());
                ui.selectable_value(&mut d.tab, Tab::Harness, i.tr(title));
            }
            Some(ReportRole::TerminalStrip) => {
                ui.selectable_value(&mut d.tab, Tab::Strip, i.tr("Terminal strip definition"));
            }
            Some(ReportRole::PlcBox) => {
                ui.selectable_value(&mut d.tab, Tab::PlcStructure, i.tr("PLC structure data"));
            }
            // CAB-059: the routing path / routing point tab; CAB-042: a structure routing
            // point's connected structures.
            Some(ReportRole::Topology) => {
                let (path, structure) =
                    state
                        .session()
                        .and_then(|s| s.doc.get(d.id))
                        .map_or((false, false), |o| {
                            (
                                seized_core::topology::is_path(o),
                                seized_core::topology::is_structure_routing_point(o),
                            )
                        });
                let label = if path {
                    "Routing path"
                } else {
                    "Routing point"
                };
                ui.selectable_value(&mut d.tab, Tab::Topology, i.tr(label));
                if structure {
                    ui.selectable_value(
                        &mut d.tab,
                        Tab::ConnectedStructures,
                        i.tr("Connected structures"),
                    );
                }
            }
            _ => {}
        }
        if d.parts.is_some() {
            ui.selectable_value(&mut d.tab, Tab::Parts, i.tr("Parts"));
        }
        if d.pattern.is_some() {
            ui.selectable_value(&mut d.tab, Tab::Pattern, i.tr("Connection point pattern"));
        }
        if d.points3d.is_some() {
            ui.selectable_value(&mut d.tab, Tab::Points3d, i.tr("Connection point pattern"));
        }
        ui.selectable_value(&mut d.tab, Tab::SymbolData, i.tr("Symbol / function data"));
        if d.display.is_some() {
            ui.selectable_value(&mut d.tab, Tab::Display, i.tr("Display"));
        }
        ui.selectable_value(&mut d.tab, Tab::Format, i.tr("Format"));
    });
    ui.separator();
    crate::multi_user_ui::fields(ui, i, |ui| match d.tab {
        Tab::Terminal => crate::terminal_ui::terminal_tab(ui, i, d),
        Tab::Strip => crate::terminal_ui::strip_tab(ui, i, d),
        Tab::Pin => crate::plug_ui::pin_tab(ui, i, d),
        Tab::Plug => crate::plug_ui::plug_tab(ui, i, d),
        Tab::Cable => {
            crate::cable_ui::cable_tab(state, ui, i, d);
            crate::cable_ui::type_chooser(state, ui.ctx(), i, d);
        }
        Tab::Shield => crate::cable_ui::shield_tab(ui, i, d),
        Tab::PlcStructure => crate::plc_ui::structure_tab(ui, i, d),
        Tab::Topology => topology_tab(state, ui, i, d),
        Tab::ConnectedStructures => connected_structures_tab(state, ui, i, d),
        Tab::Harness => harness_tab(state, ui, i, d),
        Tab::Pattern => pattern_tab(state, ui, i, d),
        Tab::Points3d => {
            if let Some(t) = d.points3d.as_mut() {
                crate::connection_points3d_ui::tab_ui(state, ui, i, d.id, t);
            }
        }
        Tab::Device => device_tab(state, ui, i, d),
        Tab::Parts => {
            if let Some(mut tab) = d.parts.take() {
                crate::parts_tab::tab_ui(state, ui, i, d.id, &mut tab);
                d.parts = Some(tab);
            }
        }
        Tab::Connections => {
            let defaults = state
                .session()
                .and_then(|s| s.doc.get(d.id))
                .map(|o| Function(o).default_logic())
                .unwrap_or_default();
            let targets = state.point_targets(d.id);
            crate::terminal_ui::connections_tab(ui, i, d, &defaults, &targets);
        }
        Tab::Function if d.subject == Subject::Placement => {
            crate::placement_ui::placement_tab(state, ui, i, d, &ctx, &blocks_now);
        }
        Tab::Function if d.subject == Subject::MountingPanel => {
            crate::placement_ui::panel_tab(state, ui, i, d, &ctx, &blocks_now);
        }
        Tab::Placement3d => {
            egui::Grid::new("placement3d")
                .num_columns(2)
                .show(ui, |ui| {
                    dt_rows(state, ui, i, d, &ctx, &blocks_now);
                    definition_row(state, ui, i, d, symbol.as_ref());
                });
            crate::devices3d_ui::placement_tab(state, ui, i, d);
        }
        Tab::Function => {
            egui::Grid::new("component_function")
                .num_columns(2)
                .show(ui, |ui| {
                    dt_rows(state, ui, i, d, &ctx, &blocks_now);
                    // NUM-030: the project's sets, else the definition's.
                    let online = state.completion().online;
                    let (des, desc) = def.map_or((&[][..], &[][..]), |d| {
                        (online.designations(d), &d.descriptions[..])
                    });
                    let des = designation_sets(state, d.id, des);
                    per_point_field(
                        ui,
                        i,
                        "Connection point designation",
                        &mut d.designations,
                        &des,
                    );
                    per_point_field(
                        ui,
                        i,
                        "Connection point description",
                        &mut d.descriptions,
                        desc,
                    );
                    let l = ui.label(i.tr("Function text"));
                    ui.text_edit_singleline(&mut d.function_text)
                        .labelled_by(l.id);
                    ui.end_row();
                    // EDT-013: free lines above the automatic cross-reference.
                    let l = ui.label(i.tr("Manual cross-reference"));
                    ui.add(
                        crate::widgets::multiline(&mut d.manual_xref)
                            .desired_rows(2)
                            .desired_width(160.0),
                    )
                    .labelled_by(l.id);
                    ui.end_row();
                    external_reference_row(state, ui, i, d.id);
                    let l = ui.label(i.tr("Cross-reference display"));
                    egui::ComboBox::from_id_salt("xref_display")
                        .selected_text(i.tr(d.xref_display.label()))
                        .show_ui(ui, |ui| {
                            for m in seized_core::xref::Display::ALL {
                                ui.selectable_value(&mut d.xref_display, m, i.tr(m.label()));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut d.main, i.tr("Main function"));
                    ui.end_row();
                });
            // PLC-035, PLC-037, PLC-038: the PLC tabs are the category tab, extended.
            match crate::terminal_ui::role(d) {
                Some(ReportRole::PlcBox) => {
                    ui.separator();
                    crate::plc_ui::box_fields(state, ui, i, d);
                }
                Some(ReportRole::PlcPoint) if crate::plc_ui::is_bus_port(d) => {
                    ui.separator();
                    crate::plc_ui::bus_port_fields(state, ui, i, d);
                }
                Some(ReportRole::PlcPoint) => {
                    ui.separator();
                    crate::plc_ui::point_fields(state, ui, i, d);
                    // NUM-039: nothing connected to it is numbered from it.
                    crate::terminal_ui::checkbox(
                        ui,
                        i,
                        d,
                        seized_core::plc_numbering::PREVENT_KEY,
                        "Prevent numbering with PLC data",
                        false,
                    );
                }
                // NUM-039: what PLC-data numbering numbers.
                Some(
                    ReportRole::Terminal
                    | ReportRole::Pin
                    | ReportRole::Device
                    | ReportRole::Coil
                    | ReportRole::Contact,
                ) => {
                    ui.separator();
                    for (key, label) in [
                        (
                            seized_core::plc_numbering::NUMBERED_KEY,
                            "Numbered using PLC data",
                        ),
                        (
                            seized_core::plc_numbering::CONTINUE_KEY,
                            "Continue numbering with PLC data beyond this function",
                        ),
                    ] {
                        crate::terminal_ui::checkbox(ui, i, d, key, label, false);
                    }
                }
                _ => {}
            }
            let kind = state
                .session()
                .and_then(|s| s.doc.get(d.id))
                .map_or("general", |o| function::table_kind(Function(o)));
            table_ui(state, ui, i, d, kind);
        }
        Tab::Display => {
            // Placed point properties name the symbol's points (FUN-009).
            let points = state
                .session()
                .zip(symbol.as_ref())
                .and_then(|(s, r)| seized_core::component::symbol(&s.doc, &r.library, r.number))
                .map_or(0, |sym| sym.point_count());
            let lang = state.lang.clone();
            // DEV-053: the Components and Contact image parts; symbols without connection
            // points have no contact image.
            if points > 0 {
                ui.horizontal(|ui| {
                    for (part, label) in [
                        (DisplayPart::Components, "Components"),
                        (DisplayPart::ConnectionPoints, "Connection points"),
                        (DisplayPart::ContactImage, "Contact image"),
                    ] {
                        ui.selectable_value(&mut d.display_part, part, i.tr(label));
                    }
                });
            } else {
                d.display_part = DisplayPart::Components;
            }
            if let Some(disp) = d.display.as_mut() {
                disp.points_only = d.display_part == DisplayPart::ConnectionPoints;
            }
            if d.display_part == DisplayPart::ContactImage {
                let forms = state.forms_named(seized_core::contact_image::FORM_TYPE);
                contact_image_ui(ui, i, &mut d.contact_image, &forms);
            } else if let Some(disp) = d.display.as_mut()
                && let Some(crate::arrangement_ui::Request::Save(name, default)) =
                    crate::arrangement_ui::tab_ui(
                        ui,
                        i,
                        &lang,
                        &state.translation_languages(),
                        disp,
                        points,
                    )
                && let Err(e) = state.save_named_arrangement(disp, &name, default)
            {
                d.error = Some(e);
            }
        }
        Tab::Format => {
            use seized_core::format::{Choice, Visibility};
            let layers = state.layers();
            egui::Grid::new("component_format")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Layer"));
                    let name = |id: Option<i64>| match (id, &layers) {
                        (Some(id), Some(ls)) => {
                            ls.get(id).map_or(id.to_string(), |l| l.name.clone())
                        }
                        _ => i.tr("Symbol graphic (default)").to_string(),
                    };
                    egui::ComboBox::from_id_salt("component_layer")
                        .selected_text(name(d.layer))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut d.layer, None, name(None));
                            if let Some(ls) = &layers {
                                for layer in ls.iter() {
                                    ui.selectable_value(&mut d.layer, Some(layer.id), &layer.name);
                                }
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Colour"));
                    let shown = d
                        .color
                        .map_or_else(|| i.tr("From layer").to_string(), |c| c.to_string());
                    egui::ComboBox::from_id_salt("component_color")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut d.color, None, i.tr("From layer"));
                            for c in 0..32 {
                                ui.selectable_value(&mut d.color, Some(c), c.to_string());
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Visibility"));
                    let current = Visibility::from_code(d.visibility);
                    egui::ComboBox::from_id_salt("component_visibility")
                        .selected_text(i.tr(current.name()))
                        .show_ui(ui, |ui| {
                            for v in Visibility::ALL {
                                ui.selectable_value(&mut d.visibility, v.code(), i.tr(v.name()));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    if let Some(fill) = d.fill.as_mut() {
                        ui.label("");
                        ui.checkbox(fill, i.tr("Fill in the line colour"));
                        ui.end_row();
                    }
                });
        }
        Tab::SymbolData => {
            egui::Grid::new("component_symbol")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Symbol"));
                    ui.horizontal(|ui| {
                        ui.label(match &symbol {
                            Some(r) => {
                                format!("{}: {} ({})", r.library, r.number, r.variant.label())
                            }
                            None => "-".into(),
                        });
                        if symbol.is_some()
                            && ui
                                .button("…")
                                .labelled_by(l.id)
                                .on_hover_text(i.tr("Exchange the symbol"))
                                .clicked()
                        {
                            d.swapping = Some(crate::symbol_select_ui::SymbolDialog {
                                swap_for: Some(d.id),
                                selected: symbol.as_ref().map(|r| (r.library.clone(), r.number)),
                                // FLU-002: what has the function's representation type.
                                form: (d.representation == Representation::SingleLine)
                                    .then_some(crate::symbol_select_ui::Form::SingleLine)
                                    .or(Some(crate::symbol_select_ui::Form::MultiLine)),
                                ..Default::default()
                            });
                        }
                    });
                    ui.end_row();
                    definition_row(state, ui, i, d, symbol.as_ref());
                    ui.label(i.tr("Number of connection points"));
                    ui.label(d.logic.len().to_string());
                    ui.end_row();
                    let l = ui.label(i.tr("Representation type"));
                    egui::ComboBox::from_id_salt("representation")
                        .selected_text(i.tr(d.representation.label()))
                        .show_ui(ui, |ui| {
                            for r in Representation::ALL {
                                ui.selectable_value(&mut d.representation, r, i.tr(r.label()));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut d.main, i.tr("Main function"));
                    ui.end_row();
                    // DEV-051: the definition's flags, overridable per function. Signal
                    // isolation implies net isolation, so Net-connecting is then off.
                    if let Some(def) = def {
                        let shown: Vec<bool> = function::Flag::ALL
                            .iter()
                            .zip(d.flags)
                            .map(|(flag, own)| own.unwrap_or_else(|| flag.default_of(def)))
                            .collect();
                        let isolated = function::Flag::ALL
                            .iter()
                            .zip(&shown)
                            .any(|(f, v)| *f == function::Flag::SignalIsolation && *v);
                        for (k, flag) in function::Flag::ALL.into_iter().enumerate() {
                            let enabled = flag != function::Flag::NetConnecting || !isolated;
                            let mut v = shown[k] && enabled;
                            ui.label("");
                            let r = ui.add_enabled(
                                enabled,
                                egui::Checkbox::new(&mut v, i.tr(flag.label())),
                            );
                            if r.changed() {
                                d.flags[k] = Some(v);
                            }
                            ui.end_row();
                        }
                    }
                });
            if ui.button(i.tr("Logic…")).clicked() {
                d.logic_open = Some(Vec::new());
            }
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    // The symbol selection, exchanging the symbol (DEV-024): applied at once; the dialog
    // then shows the function as it now is.
    if let Some(mut c) = d.swapping.take() {
        let mut closed = false;
        egui::Window::new(i.tr("Symbol selection"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                closed = crate::symbol_select_ui::dialog_ui(state, ui, i, &mut c);
            });
        if closed {
            if let Some(o) = state.session().and_then(|s| s.doc.get(d.id)) {
                let f = Function(o);
                d.definition = f.definition_key().to_string();
                d.logic = f.logic();
            }
        } else {
            d.swapping = Some(c);
        }
        return false;
    }
    // The function definitions dialog, choosing (FUN-012).
    if let Some(mut c) = d.choosing.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Function definitions"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .show(
                ui.ctx(),
                |ui| match crate::function_definitions_ui::dialog_ui(state, ui, i, &mut c) {
                    crate::function_definitions_ui::Answer::Open => {}
                    crate::function_definitions_ui::Answer::Closed => keep = false,
                    crate::function_definitions_ui::Answer::Chosen(key) => {
                        if key != d.definition {
                            // The logic dialog then shows the new definition's points.
                            if !c.keep_logic
                                && let Some(def) =
                                    seized_core::function_definitions::library().get(&key)
                            {
                                d.logic = def.logic(d.logic.len());
                            }
                            d.definition = key;
                            d.keep_logic = c.keep_logic;
                        }
                        keep = false;
                    }
                },
            );
        if keep {
            d.choosing = Some(c);
        }
        return false;
    }
    if let Some(mut c) = d.configure.take() {
        match configure_window(state, ui.ctx(), i, &mut c) {
            None => d.configure = Some(c),
            Some(false) => {}
            Some(true) => {
                // Default is stored per user for every function of the kind; a user's
                // configuration in its scheme. Either is then in use.
                let result = if c.scheme == seized_core::scheme::DEFAULT_SCHEME {
                    let text = function::with_table_keys(
                        &state.settings.text(function::TABLE_SETTING),
                        c.kind,
                        &c.keys,
                    );
                    state.set_setting(function::TABLE_SETTING, Value::Text(text))
                } else {
                    let values = std::collections::BTreeMap::from([(
                        function::TABLE_SCHEME_KEYS.to_string(),
                        Value::Text(c.keys.join(";")),
                    )]);
                    state
                        .component_table_schemes
                        .save(&c.scheme, values)
                        .map_err(|e| e.to_string())
                        .and_then(|_| state.save_user_schemes(&state.component_table_schemes))
                };
                let result = result.and_then(|_| {
                    state.set_setting(
                        function::TABLE_SCHEME_SETTING,
                        Value::Text(c.scheme.clone()),
                    )
                });
                match result {
                    Ok(()) => refresh_table(state, d),
                    Err(e) => d.error = Some(e),
                }
            }
        }
        return false;
    }
    // GED-080: the property selection adds rows, whose values are then typed.
    if let Some(mut p) = d.property_pick.take() {
        match property_pick_window(ui.ctx(), i, &mut p, &d.table) {
            None => d.property_pick = Some(p),
            Some(false) => {}
            Some(true) => d
                .table
                .extend(p.chosen.into_iter().map(|k| (k, String::new()))),
        }
        return false;
    }
    // DEV-043: the subclass selection over the dialog.
    if let Some(mut p) = d.subclass_pick.take() {
        match crate::subclass_ui::pick_window(state, ui.ctx(), i, &mut p) {
            None => d.subclass_pick = Some(p),
            Some(None) => {}
            Some(Some(s)) => crate::subclass_ui::apply(state, d, &ctx, &s, p.transfer),
        }
        return false;
    }
    if let Some(mut f) = d.full_dt.take() {
        let syntax = state.page_structure.syntax.clone();
        let dt = DtSettings::from_settings(&state.settings);
        let known = state.known_identifiers();
        match full_dt_window(ui.ctx(), i, &mut f, &syntax, &known) {
            None => d.full_dt = Some(f),
            Some(false) => {}
            Some(true) => {
                d.displayed = device_tag::displayed(&f.dt(&syntax), &ctx, &syntax, &dt);
            }
        }
        return false;
    }
    if let Some(mut f) = d.fluid_dt.take() {
        let syntax = state.page_structure.syntax.clone();
        let dt = DtSettings::from_settings(&state.settings);
        let mut blocks = device_tag::from_displayed(&d.displayed, &ctx, &syntax, &dt)
            .unwrap_or_else(|_| blocks_now.clone());
        if let Some(id) = blocks.iter_mut().find(|(b, _)| *b == Block::Device) {
            match crate::fluid_ui::dt_selection_window(state, ui.ctx(), i, &mut f, &id.1) {
                None => d.fluid_dt = Some(f),
                Some(None) => {}
                Some(Some(chosen)) => {
                    id.1 = chosen;
                    d.displayed = device_tag::displayed(&blocks, &ctx, &syntax, &dt);
                    d.device_scope = true;
                }
            }
        }
        return false;
    }
    if let Some(mut selected) = d.logic_open.take() {
        let keep = logic_window(
            ui.ctx(),
            i,
            &mut d.logic,
            &defaults,
            &mut selected,
            &Field::ALL,
            None,
        );
        if keep {
            d.logic_open = Some(selected);
        }
        return false;
    }
    // DEV-047: changing the DT of non-selected functions is confirmed first.
    if let Some(n) = d.global_question {
        ui.separator();
        ui.label(format!(
            "{} ({n})",
            i.tr("Save the change to the DT? It changes the other functions of the device")
        ));
        ui.horizontal(|ui| {
            if ui.button(i.tr("Yes")).clicked() {
                d.global_question = None;
                d.global_confirmed = true;
            }
            if ui.button(i.tr("No")).clicked() {
                d.global_question = None;
            }
        });
        return false;
    }
    let answer = if std::mem::take(&mut d.global_confirmed) {
        Some(true)
    } else {
        match crate::app::ok_cancel(ui, i, "OK") {
            Some(true) => match state.global_others(d).len() {
                0 => Some(true),
                n => {
                    d.global_question = Some(n);
                    None
                }
            },
            other => other,
        }
    };
    match answer {
        Some(true) => match state.apply_component(d) {
            Ok(done) => done,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => {
            // Ignoring syntax errors applies again (DEV-069).
            if state.syntax_ignored.is_some() {
                match state.apply_component(d) {
                    Ok(done) => return done,
                    Err(e) => d.error = Some(e),
                }
            }
            false
        }
    }
}

impl AppState {
    /// The project's structure identifiers per device block, for the Full DT dialog's
    /// pickers (CAB-030).
    pub fn known_identifiers(&self) -> Vec<(Block, Vec<String>)> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        seized_core::identifier::DEVICE_BLOCKS
            .iter()
            .filter(|b| **b != Block::Device)
            .map(|b| {
                let ids = seized_core::identifier_db::identifiers(&s.doc, *b)
                    .into_iter()
                    .map(|r| r.identifier().to_string())
                    .filter(|x| !x.is_empty())
                    .collect();
                (*b, ids)
            })
            .collect()
    }
}

/// The displayed DT `d` gets from "Find new DT" (DEV-042): the next free counter of the
/// online numbering format for its identifier letters, or for `letters` (a subclass chosen,
/// DEV-043) instead. None when the displayed DT does not read.
pub(crate) fn new_dt(
    state: &AppState,
    d: &ComponentDialog,
    ctx: &device_tag::Context,
    letters: Option<&str>,
) -> Option<String> {
    let doc = &state.session()?.doc;
    let syntax = &state.page_structure.syntax;
    let dt = DtSettings::from_settings(&state.settings);
    let dt = doc.get(d.id).map_or(dt.clone(), |o| dt.for_object(o));
    let blocks = device_tag::from_displayed(&d.displayed, ctx, syntax, &dt).ok()?;
    let id = match letters {
        Some(l) => l.to_string(),
        None => blocks
            .iter()
            .find(|(b, _)| *b == Block::Device)
            .map(|(_, v)| device_tag::DeviceIdentifier::parse(v.trim_start_matches('?')).letters)
            .unwrap_or_default(),
    };
    let mut new = blocks.clone();
    // "Find new DT": the next free one of the online numbering format (ADR-0038), even in
    // the empty-field mode.
    let next = seized_core::numbering::device_identifier(
        doc,
        &seized_core::numbering::Placement {
            blocks: &blocks,
            page: None,
            at: None,
        },
        &d.definition,
        &id,
        &state.completion().online,
        true,
    )
    .unwrap_or_default();
    match new.iter_mut().find(|(b, _)| *b == Block::Device) {
        Some(slot) => slot.1 = next,
        None => new.push((Block::Device, next)),
    }
    Some(device_tag::displayed(&new, ctx, syntax, &dt))
}

/// The Full DT dialog (DEV-042): one row per structure block with its sign and value, and
/// the device identifier's prefix, identifier, counter and subcounter (the separator as
/// the project writes it), of a fluid device after ISO 1219-2 its media code, circuit and
/// item. `Some(true)` on OK, `Some(false)` on Cancel.
pub(crate) fn full_dt_window(
    ctx: &egui::Context,
    i: &I18n,
    f: &mut FullDt,
    syntax: &seized_core::identifier::Syntax,
    known: &[(Block, Vec<String>)],
) -> Option<bool> {
    let mut answer = None;
    egui::Window::new(i.tr("Full DT"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.weak(device_tag::full(&f.dt(syntax), syntax));
            egui::Grid::new("full_dt_blocks")
                .num_columns(3)
                .show(ui, |ui| {
                    ui.strong(i.tr("Structure"));
                    ui.strong(i.tr("Prefix"));
                    ui.strong(i.tr("Value"));
                    ui.end_row();
                    for (b, v) in &mut f.blocks {
                        let l = ui.label(i.tr(b.label()));
                        ui.label(syntax.sign(*b));
                        ui.horizontal(|ui| {
                            ui.text_edit_singleline(v).labelled_by(l.id);
                            // CAB-030: pick another of the project's identifiers (e.g.
                            // another mounting location).
                            let list = known
                                .iter()
                                .find(|(k, _)| k == b)
                                .map(|(_, l)| l.as_slice())
                                .unwrap_or_default();
                            ui.add_enabled_ui(!list.is_empty(), |ui| {
                                ui.menu_button("…", |ui| {
                                    egui::ScrollArea::vertical()
                                        .max_height(240.0)
                                        .show(ui, |ui| {
                                            for x in list {
                                                if ui.selectable_label(v == x, x).clicked() {
                                                    *v = x.clone();
                                                    ui.close();
                                                }
                                            }
                                        });
                                })
                                .response
                                .on_hover_text(i.tr("Choose from the project's identifiers"));
                            });
                        });
                        ui.end_row();
                    }
                });
            // PRJ-032: one row per aspect, the DT's superior device identifiers first.
            if !f.superiors.is_empty() {
                ui.separator();
                egui::Grid::new("full_dt_aspects")
                    .num_columns(3)
                    .show(ui, |ui| {
                        for (k, v) in f.superiors.iter_mut().enumerate() {
                            let l = ui.label(format!("{} {}", i.tr("Superior DT"), k + 1));
                            ui.label(syntax.sign(Block::Device));
                            ui.text_edit_singleline(v).labelled_by(l.id);
                            ui.end_row();
                        }
                    });
            }
            ui.separator();
            egui::Grid::new("full_dt_device")
                .num_columns(2)
                .show(ui, |ui| {
                    let [letters, counter, subcounter] = if f.iso_1219 {
                        ["Media code", "Circuit number", "Item number"]
                    } else {
                        ["Identifier", "Counter", "Subcounter"]
                    };
                    for (label, value) in [
                        ("Prefix digits", &mut f.id.prefix),
                        (letters, &mut f.id.letters),
                        (counter, &mut f.id.counter),
                        (subcounter, &mut f.id.subcounter),
                    ] {
                        let l = ui.label(i.tr(label));
                        ui.text_edit_singleline(value).labelled_by(l.id);
                        ui.end_row();
                    }
                });
            if !f.id.subcounter.is_empty() && f.id.separator.is_empty() {
                f.id.separator = ".".into();
            }
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    answer
}

/// The connection point logic dialog (FUN-007): one column per point, one row per field;
/// cells that differ from the definition's default are highlighted, and "Restore default"
/// resets the selected cells (or every cell when none is selected). `fields` are the rows;
/// `columns` name the points when they are not simply counted. True while open.
pub(crate) fn logic_window(
    ctx: &egui::Context,
    i: &I18n,
    logic: &mut [PointLogic],
    defaults: &[PointLogic],
    selected: &mut Vec<(Field, usize)>,
    fields: &[Field],
    columns: Option<&[&str]>,
) -> bool {
    let mut open = true;
    let mut done = false;
    egui::Window::new(i.tr("Connection point logic"))
        .collapsible(false)
        // Wide enough for the common two to four points beside the field names; more
        // scroll sideways.
        .default_width(640.0)
        .order(egui::Order::Foreground)
        .open(&mut open)
        .show(ctx, |ui| {
            egui::ScrollArea::both().max_height(420.0).show(ui, |ui| {
                egui::Grid::new("logic_grid").striped(true).show(ui, |ui| {
                    ui.label("");
                    for k in 0..logic.len() {
                        match columns.and_then(|c| c.get(k)) {
                            Some(name) => ui.strong(*name),
                            None => ui.strong((k + 1).to_string()),
                        };
                    }
                    ui.end_row();
                    for &f in fields {
                        let row = ui.label(i.tr(f.title()));
                        for (k, p) in logic.iter_mut().enumerate() {
                            let differs = defaults.get(k).is_some_and(|d| p.differs(d, f));
                            let is_sel = selected.contains(&(f, k));
                            let frame = egui::Frame::NONE.fill(if differs {
                                egui::Color32::from_rgb(120, 110, 30)
                            } else if is_sel {
                                ui.visuals().selection.bg_fill
                            } else {
                                egui::Color32::TRANSPARENT
                            });
                            frame.show(ui, |ui| {
                                let r = cell(ui, i, p, f, k).labelled_by(row.id);
                                if r.secondary_clicked()
                                    || (r.clicked() && ui.input(|x| x.modifiers.command))
                                {
                                    if is_sel {
                                        selected.retain(|c| *c != (f, k));
                                    } else {
                                        selected.push((f, k));
                                    }
                                }
                            });
                        }
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Restore default")).clicked() {
                    for (k, (p, d)) in logic.iter_mut().zip(defaults).enumerate() {
                        for &f in fields {
                            if selected.is_empty() || selected.contains(&(f, k)) {
                                p.restore(d, f);
                            }
                        }
                    }
                    selected.clear();
                }
                if ui.button(i.tr("OK")).clicked() {
                    done = true;
                }
            });
        });
    open && !done
}

/// One editable cell of the logic table.
fn cell(ui: &mut egui::Ui, i: &I18n, p: &mut PointLogic, f: Field, k: usize) -> egui::Response {
    fn choice<T: Copy + PartialEq>(
        ui: &mut egui::Ui,
        i: &I18n,
        id: (Field, usize),
        value: &mut T,
        all: &[T],
        name: impl Fn(T) -> String,
    ) -> egui::Response {
        egui::ComboBox::from_id_salt(("logic", id.0 as u8, id.1))
            .selected_text(i.tr(&name(*value)))
            .show_ui(ui, |ui| {
                for v in all {
                    ui.selectable_value(value, *v, i.tr(&name(*v)));
                }
            })
            .response
    }
    let text_of = |f: Field, p: &PointLogic| p.text(f);
    match f {
        Field::SymbolPoint => {
            let mut n = p.symbol_point.unwrap_or(0);
            let r = ui.add(egui::DragValue::new(&mut n).range(0..=999));
            p.symbol_point = (n > 0).then_some(n);
            r
        }
        Field::SourceTarget => {
            let mut v = p.source_target;
            let r = choice(ui, i, (f, k), &mut v, SourceTarget::ALL, |x| {
                text_of(
                    f,
                    &PointLogic {
                        source_target: x,
                        ..Default::default()
                    },
                )
            });
            p.source_target = v;
            r
        }
        Field::Kind => {
            let mut v = p.kind;
            let r = choice(ui, i, (f, k), &mut v, PointKind::ALL, |x| {
                text_of(
                    f,
                    &PointLogic {
                        kind: x,
                        ..Default::default()
                    },
                )
            });
            p.kind = v;
            r
        }
        Field::Potential => {
            let mut v = p.potential;
            let r = choice(ui, i, (f, k), &mut v, Potential::ALL, |x| {
                text_of(
                    f,
                    &PointLogic {
                        potential: x,
                        ..Default::default()
                    },
                )
            });
            p.potential = v;
            r
        }
        Field::Signal => {
            let mut v = p.signal;
            let r = choice(ui, i, (f, k), &mut v, Signal::ALL, |x| {
                text_of(
                    f,
                    &PointLogic {
                        signal: x,
                        ..Default::default()
                    },
                )
            });
            p.signal = v;
            r
        }
        Field::FormPosition => {
            let mut v = p.form_position;
            let r = choice(ui, i, (f, k), &mut v, FormPosition::ALL, |x| {
                text_of(
                    f,
                    &PointLogic {
                        form_position: x,
                        ..Default::default()
                    },
                )
            });
            p.form_position = v;
            r
        }
        Field::Port => {
            let mut v = p.port;
            let r = choice(ui, i, (f, k), &mut v, Port::ALL, |x| {
                text_of(
                    f,
                    &PointLogic {
                        port: x,
                        ..Default::default()
                    },
                )
            });
            p.port = v;
            r
        }
        Field::TransferTo => {
            ui.add(egui::TextEdit::singleline(&mut p.transfer_to).desired_width(70.0))
        }
        Field::ConsumerSourceTo => {
            ui.add(egui::TextEdit::singleline(&mut p.consumer_source_to).desired_width(70.0))
        }
        Field::TrackingTo => {
            ui.add(egui::TextEdit::singleline(&mut p.tracking_to).desired_width(70.0))
        }
        Field::Targets => ui.add(egui::DragValue::new(&mut p.targets).range(0..=99)),
        Field::SaddleJumpers => ui.add(egui::DragValue::new(&mut p.saddle_jumpers).range(0..=99)),
        Field::Cable => ui.checkbox(&mut p.cable, ""),
        Field::Internal => ui.checkbox(&mut p.internal, ""),
        Field::IntrinsicSafety => ui.checkbox(&mut p.intrinsic_safety, ""),
        Field::SameDesignations => ui.checkbox(&mut p.same_designations, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_geom::pt;

    #[test]
    fn pasted_properties_fill_and_extend_the_table() {
        // DEV-039: existing properties only receive values, missing ones are added.
        let mut table = vec![
            ("engraving_text".to_string(), String::new()),
            ("function_text".to_string(), "old".to_string()),
        ];
        paste_properties(
            &mut table,
            &[
                ("function_text".into(), "new".into()),
                ("technical_characteristics".into(), "4".into()),
            ],
        );
        assert_eq!(
            table,
            [
                ("engraving_text".to_string(), String::new()),
                ("function_text".to_string(), "new".to_string()),
                ("technical_characteristics".to_string(), "4".to_string()),
            ]
        );
    }

    #[test]
    fn a_user_configuration_shows_only_its_properties() {
        // DEV-039: a user-defined configuration is a scheme showing only its own properties;
        // Default adds the filled editable ones it does not list.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let id = s
            .place_symbol(
                page,
                pt(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let text = Value::MlText(MlText::single(s.lang.clone(), "E"));
        s.set_property(&[id], "engraving_text", 0, Some(text))
            .unwrap();
        let o = s.session().unwrap().doc.get(id).unwrap().clone();
        let keys = |t: Vec<(String, String)>| t.into_iter().map(|(k, _)| k).collect::<Vec<_>>();
        assert!(keys(s.component_table(&o)).contains(&"engraving_text".to_string()));
        s.component_table_schemes
            .create(
                "Mine",
                "",
                seized_core::scheme::SchemeOrigin::User,
                std::collections::BTreeMap::from([(
                    function::TABLE_SCHEME_KEYS.to_string(),
                    Value::Text("technical_characteristics".into()),
                )]),
            )
            .unwrap();
        s.set_setting(function::TABLE_SCHEME_SETTING, Value::Text("Mine".into()))
            .unwrap();
        assert_eq!(keys(s.component_table(&o)), ["technical_characteristics"]);
    }

    #[test]
    fn reusing_an_unplaced_cable_definition_moves_its_data() {
        // CAB-015: a cable definition line takes an unplaced cable definition's DT and data;
        // the unplaced one goes. Only cables are offered.
        use seized_core::cable as cb;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            seized_geom::pt(40.0, 100.0),
            seized_geom::pt(80.0, 100.0),
        )
        .unwrap();
        s.dialog = None;
        let line = s
            .session()
            .unwrap()
            .doc
            .of_class(function::CLASS)
            .find(|o| cb::is_cable(o))
            .unwrap()
            .id;
        let root = s.project.as_ref().unwrap().root;
        let mut u = seized_core::object::Object::new(function::CLASS);
        u.parent = Some(root);
        u.props.insert_raw(
            function::DEFINITION_KEY,
            0,
            Value::Text(cb::definition_key(false).unwrap()),
        );
        u.props
            .insert_raw(Block::Device.key(), 0, Value::Text("W7".into()));
        u.props
            .insert_raw(cb::TYPE_KEY, 0, Value::Text("LIYY".into()));
        let uid = u.id;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("unplaced", vec![seized_core::command::Change::Insert(u)])
            .unwrap();
        s.open_component(line);
        let Some(Dialog::Component(mut d)) = s.dialog.take() else {
            panic!("the properties open");
        };
        let ctx = {
            let doc = &s.session().unwrap().doc;
            seized_core::boxes::context(doc, doc.get(line).unwrap(), &s.completion())
        };
        adopt(&s, &mut d, &ctx, Existing::Function(uid));
        assert_eq!(d.adopted, Some(uid));
        assert!(s.apply_component(&d).unwrap());
        let doc = &s.session().unwrap().doc;
        let o = doc.get(line).unwrap();
        assert_eq!(o.text(cb::TYPE_KEY), "LIYY");
        assert_eq!(o.text(Block::Device.key()), "W7");
        assert!(
            doc.get(uid).is_none(),
            "the unplaced definition is taken over"
        );
    }
}
