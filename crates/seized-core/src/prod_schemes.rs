//! Settings and schemes of production guidance (T12.20, ADR-0213; spec BLD-044 to BLD-047):
//! the user's display settings and workflow choices, the administrator's workflow switches,
//! and the column, property and button schemes the administrator defines per work step.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::prod_order::{ConnectionKind, Order, RailKind, WorkState, WorkStep};
use crate::prod_work::{ConnectionFilter, Filter};

/// The name of each step's default scheme: editable, but never renamed or removed (BLD-047).
pub const DEFAULT_SCHEME: &str = "Default";

/// The properties a rail or duct offers to columns and property lists (BLD-047).
pub const RAIL_PROPERTIES: &[&str] = &[
    "Row number",
    "Device tag",
    "Mounted on",
    "Type",
    "Length",
    "Location",
    "Status",
    "Part number",
    "Manufacturer",
    "Alignment",
    "Left position",
    "Bottom position",
    "Product type",
    "Designation",
    "Description",
    "ERP number",
    "Order number",
];

/// The properties a component offers to columns and property lists (BLD-047).
pub const COMPONENT_PROPERTIES: &[&str] = &[
    "Row number",
    "Device tag",
    "Mounted on",
    "Mounting type",
    "Location",
    "Status",
    "Part number",
    "Manufacturer",
    "Product type",
    "Alignment",
    "Designation",
    "Description",
    "ERP number",
    "Order number",
    "Weight",
    "External documents",
];

/// The properties a connection offers to columns (BLD-037, BLD-047); "Chain" turns on the
/// daisy-chain colours (BLD-040).
pub const CONNECTION_PROPERTIES: &[&str] = &[
    "Row number",
    "Designation",
    "Source",
    "Target",
    "Colour",
    "Cross-section",
    "Type",
    "Length",
    "Bundle",
    "Holder",
    "Status",
    "Chain",
    "Type number",
    "Material",
    "Potential",
    "Potential type",
    "Stripping length source",
    "Stripping length target",
    "Wiring direction source",
    "Wiring direction target",
    "Tightening torque source",
    "Tightening torque target",
    "Wire termination source",
    "Wire termination target",
    "Tool source",
    "Tool target",
    "Cable",
    "Cable type",
    "Cable length",
];

/// The connection properties the simplified details show (BLD-045).
pub const SIMPLIFIED_CONNECTION: &[&str] = &[
    "Source",
    "Target",
    "Colour",
    "Cross-section",
    "Length",
    "Status",
];

/// The fixed columns of a list of cables (BLD-037: no column scheme there).
pub const CABLE_COLUMNS: &[&str] = &["Source", "Target", "Cable", "Cable type", "Cable length"];

/// The properties step `step` offers (BLD-047).
pub fn properties(step: WorkStep) -> &'static [&'static str] {
    match step {
        WorkStep::RailsAndDucts => RAIL_PROPERTIES,
        WorkStep::Components => COMPONENT_PROPERTIES,
        WorkStep::Connections => CONNECTION_PROPERTIES,
        WorkStep::Modifications => &[],
    }
}

/// The properties of `step` a person gives (BLD-038): not those that name an item in the order
/// or that the program derives.
pub fn settable_properties(step: WorkStep) -> impl Iterator<Item = &'static str> {
    let derived: &[&str] = match step {
        WorkStep::RailsAndDucts => &["Row number", "Status", "Device tag", "Designation", "Type"],
        WorkStep::Components => &["Row number", "Status", "Device tag"],
        WorkStep::Connections => &[
            "Row number",
            "Status",
            "Source",
            "Target",
            "Type",
            "Chain",
            "Holder",
        ],
        WorkStep::Modifications => &[],
    };
    properties(step)
        .iter()
        .copied()
        .filter(move |p| !derived.contains(p))
}

/// The columns of step `step` when no scheme is defined.
fn default_columns(step: WorkStep) -> Vec<String> {
    let c: &[&str] = match step {
        WorkStep::RailsAndDucts => &["Designation", "Type", "Length", "Location", "Status"],
        WorkStep::Components => &["Device tag", "Part number", "Location", "Status"],
        WorkStep::Connections => &[
            "Designation",
            "Source",
            "Target",
            "Colour",
            "Cross-section",
            "Status",
        ],
        WorkStep::Modifications => &[],
    };
    c.iter().map(|s| s.to_string()).collect()
}

/// The name of state `s` as the lists show it.
pub fn state_name(s: WorkState) -> &'static str {
    match s {
        WorkState::Open => "To do",
        WorkState::Done => "Installed",
        WorkState::Checked => "Checked",
        WorkState::Faulty => "Faulty",
        WorkState::ToBeChecked => "To be checked",
        WorkState::Removed => "Removed",
        WorkState::MustUninstall => "Must be uninstalled",
        WorkState::Partial => "Partially installed",
    }
}

/// Item `index`'s value of `property` in step `step` (BLD-047): the order's own fields, else
/// the extra columns of the order data under the property's name; empty when it has none.
pub fn value(o: &Order, step: WorkStep, index: usize, property: &str) -> String {
    let extra = |m: &BTreeMap<String, String>| m.get(property).cloned().unwrap_or_default();
    if property == "Row number" {
        return (index + 1).to_string();
    }
    match step {
        WorkStep::RailsAndDucts => {
            let Some(r) = o.data.rails.get(index) else {
                return String::new();
            };
            match property {
                "Device tag" | "Designation" => r.designation.clone(),
                "Type" => match r.kind {
                    RailKind::Rail => "Rail".into(),
                    RailKind::Duct => "Duct".into(),
                },
                "Length" => format!("{}", r.length),
                "Location" => r.enclosure.clone(),
                "Status" => state_name(r.state).into(),
                _ => extra(&r.extra),
            }
        }
        WorkStep::Components => {
            let Some(c) = o.data.components.get(index) else {
                return String::new();
            };
            match property {
                "Device tag" => c.device_tag.clone(),
                "Mounted on" => c.rail.clone(),
                "Location" => c.enclosure.clone(),
                "Part number" => c.part.clone(),
                "Description" => c.description.clone(),
                "Status" => state_name(c.state).into(),
                _ => extra(&c.extra),
            }
        }
        WorkStep::Connections => {
            let Some(w) = o.data.connections.get(index) else {
                return String::new();
            };
            match property {
                "Designation" => w.designation.clone(),
                "Source" => w.from.clone(),
                "Target" => w.to.clone(),
                "Colour" => w.color.clone(),
                "Cross-section" => w.cross_section.clone(),
                "Type" => match w.kind {
                    ConnectionKind::Wire => "Wire".into(),
                    ConnectionKind::WireJumper => "Wire jumper".into(),
                    ConnectionKind::Cable => "Cable".into(),
                    ConnectionKind::Tube => "Tube".into(),
                },
                "Cable" => w.cable.clone(),
                "Potential" => w.potential.clone(),
                "Chain" => crate::prod_work::chain_colors(o)
                    .get(index)
                    .copied()
                    .flatten()
                    .map(|c| (c + 1).to_string())
                    .unwrap_or_default(),
                "Holder" => w.holder.clone(),
                "Status" => state_name(w.state).into(),
                _ => extra(&w.extra),
            }
        }
        WorkStep::Modifications => String::new(),
    }
}

/// A column scheme of a work step (BLD-047): its columns in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnScheme {
    pub step: WorkStep,
    pub name: String,
    pub columns: Vec<String>,
}

/// A property list (BLD-047): exactly four properties shown for the selected rail, duct or
/// component.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropertyList {
    pub step: WorkStep,
    pub name: String,
    pub properties: Vec<String>,
}

/// An action a button scheme places (BLD-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Install,
    Lock,
    Annotations,
    Tags,
    /// All of the item's properties in a dialog.
    Properties,
    Edit,
    PrintLabels,
    SendToMachine,
    /// The item's part in the parts portal.
    PartsPortal,
    /// The schematic page the item is drawn on.
    ShowPage,
}

/// The actions step `step` offers to button schemes (BLD-035 to BLD-037, BLD-047), in the
/// order a new scheme shows them.
pub fn buttons(step: WorkStep) -> &'static [Button] {
    match step {
        WorkStep::RailsAndDucts | WorkStep::Components => &[
            Button::Install,
            Button::Lock,
            Button::Annotations,
            Button::Tags,
            Button::Properties,
            Button::Edit,
            Button::PrintLabels,
            Button::PartsPortal,
            Button::ShowPage,
        ],
        WorkStep::Connections => &[
            Button::Install,
            Button::Lock,
            Button::Annotations,
            Button::Tags,
            Button::Properties,
            Button::Edit,
            Button::PrintLabels,
            Button::SendToMachine,
            Button::PartsPortal,
            Button::ShowPage,
        ],
        WorkStep::Modifications => &[],
    }
}

/// A button scheme of a work step (BLD-047): the actions shown in order and those behind the
/// "more actions" button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonScheme {
    pub step: WorkStep,
    pub name: String,
    pub actions: Vec<Button>,
    #[serde(default)]
    pub more: Vec<Button>,
}

/// The administrator's schemes (BLD-047).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schemes {
    #[serde(default)]
    pub columns: Vec<ColumnScheme>,
    #[serde(default)]
    pub properties: Vec<PropertyList>,
    #[serde(default)]
    pub buttons: Vec<ButtonScheme>,
}

/// The messages the administrator switches on (BLD-046).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Messages {
    /// Asks before resetting an installed item.
    pub already_installed: bool,
    /// Says when a connection type is finished and the next one opens.
    pub type_finished: bool,
}

impl Default for Messages {
    fn default() -> Self {
        Messages {
            already_installed: true,
            type_finished: true,
        }
    }
}

/// The administrator's workflow switches (BLD-046); modification mode, check mode and tags
/// are the order's and the settings' own switches.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    /// Filter choices limited to the previous filter's result.
    #[serde(default)]
    pub smart_filter: bool,
    #[serde(default)]
    pub column_resizing: bool,
    /// Signs an idle user out after this many minutes.
    #[serde(default)]
    pub auto_logout_minutes: Option<u32>,
    #[serde(default)]
    pub order_information: bool,
    #[serde(default)]
    pub messages: Messages,
    /// Advanced: edit element properties.
    #[serde(default)]
    pub edit_properties: bool,
    /// Advanced: add new elements.
    #[serde(default)]
    pub add_elements: bool,
    /// What may be typed into properties, by step (BLD-038).
    #[serde(default)]
    pub edit_rules: BTreeMap<WorkStep, EditRules>,
}

/// The administrator's rules for editing the properties of one work step (BLD-038): the
/// values a property offers, and the properties nobody edits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditRules {
    #[serde(default)]
    pub ranges: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub locked: Vec<String>,
}

impl Workflow {
    pub fn rules(&self, step: WorkStep) -> Option<&EditRules> {
        self.edit_rules.get(&step)
    }

    /// Whether `new` edits elements by other rules, which waits until nobody works on an
    /// order (BLD-038).
    pub fn edits_differently(&self, new: &Workflow) -> bool {
        self.edit_properties != new.edit_properties
            || self.add_elements != new.add_elements
            || self.edit_rules != new.edit_rules
    }
}

/// The values of a property from a text file (BLD-038): one per line, empty lines skipped,
/// each once.
pub fn range_from_text(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if !line.is_empty() && !out.iter().any(|x| x == line) {
            out.push(line.to_string());
        }
    }
    out
}

impl Schemes {
    /// Refuses schemes breaking BLD-047: unknown or empty columns, names twice per step, a
    /// renamed-away default, property lists of other than four known properties, button
    /// schemes with one action behind "more actions", an action twice, or a printer, machine
    /// or edit action whose interface or advanced setting is off.
    pub fn check(
        &self,
        workflow: &Workflow,
        workplaces: &crate::prod_devices::Workplaces,
    ) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for s in &self.columns {
            if s.name.trim().is_empty() {
                return Err("Name the column scheme".into());
            }
            if !names.insert((s.step, s.name.clone())) {
                return Err(format!("Two column schemes are named {}", s.name));
            }
            if s.columns.is_empty() {
                return Err(format!("{}: choose its columns", s.name));
            }
            if let Some(c) = s
                .columns
                .iter()
                .find(|c| !properties(s.step).contains(&c.as_str()))
            {
                return Err(format!("{}: {c} is no column of this step", s.name));
            }
        }
        let mut names = BTreeSet::new();
        for p in &self.properties {
            if !matches!(p.step, WorkStep::RailsAndDucts | WorkStep::Components) {
                return Err("Property lists are for rails, ducts and components".into());
            }
            if p.name.trim().is_empty() {
                return Err("Name the property list".into());
            }
            if !names.insert((p.step, p.name.clone())) {
                return Err(format!("Two property lists are named {}", p.name));
            }
            if p.properties.len() != 4 {
                return Err(format!(
                    "{}: a property list has exactly four properties",
                    p.name
                ));
            }
            if let Some(c) = p
                .properties
                .iter()
                .find(|c| !properties(p.step).contains(&c.as_str()))
            {
                return Err(format!("{}: {c} is no property of this step", p.name));
            }
        }
        let has = |i| {
            workplaces.enabled
                && workplaces
                    .list
                    .iter()
                    .any(|w| w.devices.iter().any(|d| d.interface == i))
        };
        let mut names = BTreeSet::new();
        for b in &self.buttons {
            if b.name.trim().is_empty() {
                return Err("Name the button scheme".into());
            }
            if !names.insert((b.step, b.name.clone())) {
                return Err(format!("Two button schemes are named {}", b.name));
            }
            if b.more.len() == 1 {
                return Err(format!(
                    "{}: put at least two actions behind \"more actions\", or none",
                    b.name
                ));
            }
            let mut seen = BTreeSet::new();
            for a in b.actions.iter().chain(&b.more) {
                if !seen.insert(*a) {
                    return Err(format!("{}: {a:?} is placed twice", b.name));
                }
                if !buttons(b.step).contains(a) {
                    return Err(format!("{}: {a:?} is no action of this step", b.name));
                }
                match a {
                    Button::PrintLabels if !has(crate::prod_devices::Interface::Printer) => {
                        return Err(format!("{}: no workplace has a label printer", b.name));
                    }
                    Button::SendToMachine
                        if !has(crate::prod_devices::Interface::WireFabrication) =>
                    {
                        return Err(format!(
                            "{}: no workplace has a wire-fabrication machine",
                            b.name
                        ));
                    }
                    Button::Edit if !workflow.edit_properties => {
                        return Err(format!("{}: editing needs the advanced setting", b.name));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// The columns of step `step` under the scheme the user chose (BLD-045 AC): that scheme's,
    /// else the step's default scheme's, else the built-in columns.
    pub fn columns(&self, step: WorkStep, chosen: Option<&str>) -> Vec<String> {
        let mine = self.columns.iter().filter(|s| s.step == step);
        pick(mine, chosen, |s| &s.name)
            .map(|s| s.columns.clone())
            .unwrap_or_else(|| default_columns(step))
    }

    /// The four properties shown for the selected item of `step` (BLD-035), under the list the
    /// user chose.
    pub fn property_list(&self, step: WorkStep, chosen: Option<&str>) -> Vec<String> {
        let mine = self.properties.iter().filter(|s| s.step == step);
        pick(mine, chosen, |s| &s.name)
            .map(|s| s.properties.clone())
            .unwrap_or_else(|| {
                let p: &[&str] = match step {
                    WorkStep::RailsAndDucts => &["Designation", "Type", "Length", "Location"],
                    WorkStep::Components => {
                        &["Device tag", "Part number", "Mounted on", "Location"]
                    }
                    WorkStep::Connections | WorkStep::Modifications => &[],
                };
                p.iter().map(|s| s.to_string()).collect()
            })
    }

    /// The actions shown for the selected item of `step` and those behind "more actions"
    /// (BLD-047), under the scheme the user chose. Without a scheme every action shows that the
    /// advanced settings and the devices `has` answers for allow.
    pub fn button_scheme(
        &self,
        step: WorkStep,
        chosen: Option<&str>,
        workflow: &Workflow,
        has: impl Fn(crate::prod_devices::Interface) -> bool,
    ) -> (Vec<Button>, Vec<Button>) {
        let mine = self.buttons.iter().filter(|s| s.step == step);
        pick(mine, chosen, |s| &s.name)
            .map(|s| (s.actions.clone(), s.more.clone()))
            .unwrap_or_else(|| {
                let shown = buttons(step)
                    .iter()
                    .copied()
                    .filter(|b| match b {
                        Button::PrintLabels => has(crate::prod_devices::Interface::Printer),
                        Button::SendToMachine => {
                            has(crate::prod_devices::Interface::WireFabrication)
                        }
                        Button::Edit => workflow.edit_properties,
                        _ => true,
                    })
                    .collect();
                (shown, Vec::new())
            })
    }

    /// The names of step `step`'s column schemes, the default first.
    pub fn column_scheme_names(&self, step: WorkStep) -> Vec<String> {
        names(
            self.columns
                .iter()
                .filter(|s| s.step == step)
                .map(|s| &s.name),
        )
    }

    /// The names of step `step`'s property lists, the default first.
    pub fn property_list_names(&self, step: WorkStep) -> Vec<String> {
        names(
            self.properties
                .iter()
                .filter(|s| s.step == step)
                .map(|s| &s.name),
        )
    }

    /// The names of step `step`'s button schemes, the default first.
    pub fn button_scheme_names(&self, step: WorkStep) -> Vec<String> {
        names(
            self.buttons
                .iter()
                .filter(|s| s.step == step)
                .map(|s| &s.name),
        )
    }
}

/// The scheme named `chosen`, else the default one.
fn pick<'a, T>(
    schemes: impl Iterator<Item = &'a T> + Clone,
    chosen: Option<&str>,
    name: impl Fn(&T) -> &String,
) -> Option<&'a T> {
    chosen
        .and_then(|c| schemes.clone().find(|s| name(s) == c))
        .or_else(|| schemes.clone().find(|s| name(s) == DEFAULT_SCHEME))
}

fn names<'a>(own: impl Iterator<Item = &'a String>) -> Vec<String> {
    std::iter::once(DEFAULT_SCHEME.to_string())
        .chain(own.filter(|n| *n != DEFAULT_SCHEME).cloned())
        .collect()
}

/// What every production user reads of the administrator's settings (BLD-045, BLD-046):
/// the workflow switches and the schemes to choose from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowView {
    pub workflow: Workflow,
    pub schemes: Schemes,
    /// The tags to put on items, none while they are switched off (BLD-034).
    #[serde(default)]
    pub tags: Vec<crate::prod_notes::Tag>,
    /// Whether people sign in at a workplace (BLD-048).
    #[serde(default)]
    pub workplaces: bool,
    /// The page of a part in the parts portal, `{part}` standing for its number; empty
    /// without a portal.
    #[serde(default)]
    pub parts_url: String,
}

impl WorkflowView {
    /// The page of part `number` in the parts portal (BLD-035).
    pub fn part_page(&self, number: &str) -> Option<String> {
        let (url, number) = (self.parts_url.trim(), number.trim());
        (!url.is_empty() && !number.is_empty())
            .then(|| url.replace("{part}", &crate::prod_order::link_escape(number)))
    }
}

/// A filter of the work list (BLD-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterField {
    Enclosure,
    MountingSite,
}

/// The values filter `field` offers in step `step` (BLD-046 AC): with smart filter on, only
/// those of the items the other filters leave; with it off, every value of the step.
pub fn filter_choices(
    o: &Order,
    step: WorkStep,
    filter: &Filter,
    field: FilterField,
    smart: bool,
) -> Vec<String> {
    let mut others = if smart {
        filter.clone()
    } else {
        Filter::default()
    };
    match field {
        FilterField::Enclosure => others.enclosure = None,
        FilterField::MountingSite => others.mounting_site = None,
    }
    let keep = crate::prod_work::rows(o, step, &others);
    let values: BTreeSet<String> = keep
        .into_iter()
        .filter_map(|k| match (step, field) {
            (WorkStep::RailsAndDucts, FilterField::Enclosure) => {
                Some(o.data.rails[k].enclosure.clone())
            }
            (WorkStep::Components, FilterField::Enclosure) => {
                Some(o.data.components[k].enclosure.clone())
            }
            (WorkStep::Components, FilterField::MountingSite) => {
                Some(o.data.components[k].mounting_site.clone())
            }
            _ => None,
        })
        .filter(|v| !v.is_empty())
        .collect();
    values.into_iter().collect()
}

/// The values the connections list's filters offer (BLD-037, BLD-046): potentials, potential
/// types and enclosures, with smart filter on only those the other filters leave.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectionChoices {
    pub kinds: Vec<ConnectionKind>,
    pub potentials: Vec<String>,
    pub enclosures: Vec<String>,
    /// The daisy chains' numbers.
    pub chains: Vec<usize>,
}

/// See [`ConnectionChoices`].
pub fn connection_choices(o: &Order, f: &ConnectionFilter, smart: bool) -> ConnectionChoices {
    let others = |without: fn(&mut ConnectionFilter)| {
        let mut x = if smart { f.clone() } else { Default::default() };
        without(&mut x);
        crate::prod_work::connection_rows(o, &x)
    };
    let wires = &o.data.connections;
    let texts = |v: BTreeSet<&String>| -> Vec<String> {
        v.into_iter().filter(|x| !x.is_empty()).cloned().collect()
    };
    let chains = crate::prod_work::chain_colors(o);
    ConnectionChoices {
        // The types a list can show are the order's, whatever else is filtered.
        kinds: [
            ConnectionKind::Wire,
            ConnectionKind::WireJumper,
            ConnectionKind::Cable,
            ConnectionKind::Tube,
        ]
        .into_iter()
        .filter(|k| wires.iter().any(|w| w.kind == *k))
        .collect(),
        potentials: texts(
            others(|x| x.potential = None)
                .into_iter()
                .map(|k| &wires[k].potential)
                .collect(),
        ),
        enclosures: texts(
            others(|x| x.enclosure = None)
                .into_iter()
                .flat_map(|k| [&wires[k].from_enclosure, &wires[k].to_enclosure])
                .collect(),
        ),
        chains: others(|x| x.chain = None)
            .into_iter()
            .filter_map(|k| chains[k])
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    }
}

/// The user's display settings (BLD-044), kept on the workshop computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserSettings {
    pub dark: bool,
    /// Blue or red.
    pub red: bool,
    pub row_height: RowHeight,
    /// Draws lines only while the 3D view rotates, for weak hardware.
    pub reduced_rotation: bool,
    /// Shows the overview and clipping areas beside the main 3D view.
    pub overview_areas: bool,
    pub undock: bool,
    pub compact_buttons: bool,
    /// The language's code; empty follows the application.
    pub language: String,
    /// Shortcut keys (opt-in): install, full screen, dimensions, close dialog.
    pub shortcuts: bool,
    /// View and connection type switches with text beside the icon.
    pub button_text: bool,
    /// The other set of status icons (BLD-035).
    #[serde(default)]
    pub alternative_icons: bool,
    /// What the labels carry (BLD-039).
    #[serde(default)]
    pub labels: crate::prod_devices::LabelSettings,
    /// Column widths per step and column, when the administrator allows resizing.
    #[serde(default)]
    pub column_widths: BTreeMap<String, f32>,
    /// The user's workflow choices (BLD-045).
    #[serde(default)]
    pub workflow: UserWorkflow,
}

impl Default for UserSettings {
    fn default() -> Self {
        UserSettings {
            dark: false,
            red: false,
            row_height: RowHeight::Medium,
            reduced_rotation: false,
            overview_areas: false,
            undock: true,
            compact_buttons: false,
            language: String::new(),
            shortcuts: false,
            button_text: true,
            alternative_icons: false,
            labels: Default::default(),
            column_widths: BTreeMap::new(),
            workflow: UserWorkflow::default(),
        }
    }
}

/// The work list's row height (BLD-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowHeight {
    Large,
    Medium,
    Small,
}

impl RowHeight {
    pub fn points(self) -> f32 {
        match self {
            RowHeight::Large => 32.0,
            RowHeight::Medium => 24.0,
            RowHeight::Small => 18.0,
        }
    }
}

/// The schemes and presentation the user chose (BLD-045).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserWorkflow {
    /// The column scheme per step; none is the default scheme.
    #[serde(default)]
    pub column_scheme: BTreeMap<WorkStep, String>,
    #[serde(default)]
    pub property_list: BTreeMap<WorkStep, String>,
    #[serde(default)]
    pub button_scheme: BTreeMap<WorkStep, String>,
    /// Simplified connection details.
    #[serde(default)]
    pub simplified_connections: bool,
    /// The colour field shown beside the colour code.
    #[serde(default)]
    pub colour_field: bool,
    /// The parts of device tags left out, by their prefix (`=`, `+`, `-`, `:`).
    #[serde(default)]
    pub hidden_tag_parts: BTreeSet<String>,
}

/// Device tag `tag` without the parts whose prefix is in `hidden` (BLD-045). A tag of which
/// nothing would be left stays whole.
pub fn shown_tag(tag: &str, hidden: &BTreeSet<String>) -> String {
    const PREFIXES: [char; 6] = ['=', '+', '-', ':', '#', '&'];
    if hidden.is_empty() {
        return tag.to_string();
    }
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut at_prefix = false;
    for c in tag.chars() {
        if PREFIXES.contains(&c) {
            if at_prefix && let Some((prefix, _)) = parts.last_mut() {
                prefix.push(c);
            } else {
                parts.push((c.to_string(), String::new()));
            }
            at_prefix = true;
        } else {
            if parts.is_empty() {
                parts.push((String::new(), String::new()));
            }
            if let Some((_, text)) = parts.last_mut() {
                text.push(c);
            }
            at_prefix = false;
        }
    }
    let left: String = parts
        .iter()
        .filter(|(prefix, _)| !hidden.contains(prefix))
        .map(|(prefix, text)| format!("{prefix}{text}"))
        .collect();
    if left.is_empty() {
        tag.to_string()
    } else {
        left
    }
}

impl UserSettings {
    /// Whether the 3D view draws lines only (BLD-044 AC): while rotating with reduced
    /// rotation on.
    pub fn lines_only(&self, rotating: bool) -> bool {
        rotating && self.reduced_rotation
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prod_devices::{Device, Interface, Workplace, Workplaces};
    use crate::prod_order::{from_rows, template};

    fn order() -> Order {
        // Components in +A (sites P1, P2) and +B (site P3).
        let mut rows = template();
        let base = rows[3].clone();
        rows.truncate(3);
        for (tag, enclosure, site) in [
            ("-K1", "+A", "P1"),
            ("-K2", "+A", "P2"),
            ("-K3", "+B", "P3"),
        ] {
            let mut r = base.clone();
            r[1] = tag.into();
            r[4] = enclosure.into();
            r[5] = site.into();
            rows.push(r);
        }
        Order {
            id: "o".into(),
            name: "Cabinet 1".into(),
            workplaces: Vec::new(),
            created: 0,
            edited: 0,
            in_use_by: None,
            check_mode: false,
            data: from_rows(&rows).unwrap(),
            modification_mode: false,
            modifications: Vec::new(),
            steps: BTreeMap::new(),
            locks: BTreeMap::new(),
            groups: Default::default(),
            history: Vec::new(),
            instructions: Vec::new(),
            comments: Vec::new(),
            tags: BTreeMap::new(),
            activity: Vec::new(),
            people: BTreeMap::new(),
        }
    }

    #[test]
    fn selecting_a_scheme_changes_the_columns() {
        // BLD-045 AC, BLD-047.
        let s = Schemes {
            columns: vec![ColumnScheme {
                step: WorkStep::Components,
                name: "Short".into(),
                columns: vec!["Device tag".into(), "Status".into()],
            }],
            ..Schemes::default()
        };
        s.check(&Workflow::default(), &Workplaces::default())
            .unwrap();
        let o = order();
        let default = s.columns(WorkStep::Components, None);
        assert_eq!(default, ["Device tag", "Part number", "Location", "Status"]);
        let short = s.columns(WorkStep::Components, Some("Short"));
        assert_eq!(short, ["Device tag", "Status"]);
        let row: Vec<String> = short
            .iter()
            .map(|c| value(&o, WorkStep::Components, 0, c))
            .collect();
        assert_eq!(row, ["-K1", "To do"]);
        assert_eq!(
            s.column_scheme_names(WorkStep::Components),
            ["Default", "Short"]
        );
        let bad = Schemes {
            columns: vec![ColumnScheme {
                step: WorkStep::Components,
                name: "Bad".into(),
                columns: vec!["Holder".into()],
            }],
            ..Schemes::default()
        };
        assert!(
            bad.check(&Workflow::default(), &Workplaces::default())
                .is_err()
        );
    }

    #[test]
    fn the_smart_filter_offers_only_the_first_results_values() {
        // BLD-046 AC: with the enclosure filter on +A, the mounting-site filter offers only
        // +A's sites when smart; every site when not.
        let o = order();
        let f = Filter {
            enclosure: Some("+A".into()),
            mounting_site: None,
        };
        let sites = |smart| {
            filter_choices(
                &o,
                WorkStep::Components,
                &f,
                FilterField::MountingSite,
                smart,
            )
        };
        assert_eq!(sites(true), ["P1", "P2"]);
        assert_eq!(sites(false), ["P1", "P2", "P3"]);
        // A field's own value never narrows its choices.
        let enclosures = filter_choices(&o, WorkStep::Components, &f, FilterField::Enclosure, true);
        assert_eq!(enclosures, ["+A", "+B"]);
    }

    #[test]
    fn a_button_scheme_with_one_overflow_action_is_refused() {
        // BLD-047 AC; printer actions need a printer, edit the advanced setting.
        let scheme = |actions: Vec<Button>, more: Vec<Button>| Schemes {
            buttons: vec![ButtonScheme {
                step: WorkStep::Connections,
                name: "Mine".into(),
                actions,
                more,
            }],
            ..Schemes::default()
        };
        let none = Workplaces::default();
        let wf = Workflow::default();
        assert!(
            scheme(vec![Button::Install], vec![Button::Lock])
                .check(&wf, &none)
                .unwrap_err()
                .contains("at least two")
        );
        scheme(
            vec![Button::Install],
            vec![Button::Lock, Button::Annotations],
        )
        .check(&wf, &none)
        .unwrap();
        scheme(vec![Button::Install], vec![])
            .check(&wf, &none)
            .unwrap();
        assert!(
            scheme(vec![Button::Install, Button::Install], vec![])
                .check(&wf, &none)
                .is_err()
        );
        assert!(
            scheme(vec![Button::PrintLabels], vec![])
                .check(&wf, &none)
                .is_err()
        );
        let printer = Workplaces {
            enabled: true,
            pin_protection: false,
            list: vec![Workplace {
                id: 1,
                name: "Bench".into(),
                pin: String::new(),
                devices: vec![Device {
                    interface: Interface::Printer,
                    name: "P".into(),
                    address: "p".into(),
                }],
            }],
        };
        scheme(vec![Button::PrintLabels], vec![])
            .check(&wf, &printer)
            .unwrap();
        assert!(
            scheme(vec![Button::Edit], vec![])
                .check(&wf, &none)
                .is_err()
        );
        let advanced = Workflow {
            edit_properties: true,
            ..Workflow::default()
        };
        scheme(vec![Button::Edit], vec![])
            .check(&advanced, &none)
            .unwrap();
    }

    #[test]
    fn property_lists_hold_exactly_four_properties() {
        let list = |p: &[&str]| Schemes {
            properties: vec![PropertyList {
                step: WorkStep::Components,
                name: "Four".into(),
                properties: p.iter().map(|s| s.to_string()).collect(),
            }],
            ..Schemes::default()
        };
        let (wf, wp) = (Workflow::default(), Workplaces::default());
        list(&["Device tag", "Location", "Status", "Weight"])
            .check(&wf, &wp)
            .unwrap();
        assert!(
            list(&["Device tag", "Location", "Status"])
                .check(&wf, &wp)
                .is_err()
        );
        assert!(
            list(&["Device tag", "Location", "Status", "Length"])
                .check(&wf, &wp)
                .is_err()
        );
    }

    #[test]
    fn reduced_rotation_draws_lines_while_rotating() {
        // BLD-044 AC.
        let mut u = UserSettings::default();
        assert!(!u.lines_only(true));
        u.reduced_rotation = true;
        assert!(u.lines_only(true));
        assert!(!u.lines_only(false));
    }

    #[test]
    fn a_tag_shows_without_the_parts_left_out() {
        // BLD-045: which parts of the device tag are shown.
        let hide = |p: &[&str]| p.iter().map(|x| x.to_string()).collect::<BTreeSet<_>>();
        assert_eq!(shown_tag("=A1+CAB-K1:13", &hide(&[])), "=A1+CAB-K1:13");
        assert_eq!(shown_tag("=A1+CAB-K1:13", &hide(&["=", "+"])), "-K1:13");
        assert_eq!(shown_tag("==P=A1+CAB-K1", &hide(&["=="])), "=A1+CAB-K1");
        assert_eq!(shown_tag("+CAB", &hide(&["+"])), "+CAB", "never nothing");
        assert_eq!(shown_tag("K1:13", &hide(&[":"])), "K1");
    }

    #[test]
    fn the_chosen_list_and_buttons_apply_else_the_default_ones() {
        // BLD-045, BLD-047.
        const C: WorkStep = WorkStep::Components;
        let mut s = Schemes::default();
        assert_eq!(s.property_list(C, None).len(), 4);
        let (shown, more) = s.button_scheme(C, None, &Workflow::default(), |_| false);
        assert!(shown.contains(&Button::Install) && !shown.contains(&Button::Edit));
        assert!(more.is_empty());
        s.properties = vec![PropertyList {
            step: C,
            name: "Weights".into(),
            properties: ["Device tag", "Weight", "Status", "Location"]
                .map(String::from)
                .to_vec(),
        }];
        s.buttons = vec![ButtonScheme {
            step: C,
            name: DEFAULT_SCHEME.into(),
            actions: vec![Button::Lock],
            more: vec![Button::Install, Button::Tags],
        }];
        assert_eq!(s.property_list(C, Some("Weights"))[1], "Weight");
        assert_eq!(s.property_list_names(C), ["Default", "Weights"]);
        let (shown, more) = s.button_scheme(C, Some("Gone"), &Workflow::default(), |_| false);
        assert_eq!((shown.len(), more.len()), (1, 2));
        let foreign = Schemes {
            buttons: vec![ButtonScheme {
                step: C,
                name: "Print".into(),
                actions: vec![Button::PrintLabels],
                more: vec![],
            }],
            ..Schemes::default()
        };
        assert!(
            foreign
                .check(&Workflow::default(), &Workplaces::default())
                .is_err()
        );
    }

    #[test]
    fn a_text_file_gives_a_value_range() {
        // BLD-038: one value per line.
        assert_eq!(range_from_text("BK\r\n\r\nBU \nBK\n"), ["BK", "BU"]);
    }
}
