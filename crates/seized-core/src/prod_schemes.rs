//! Settings and schemes of production guidance (T12.20, ADR-0213; spec BLD-044 to BLD-047):
//! the user's display settings and workflow choices, the administrator's workflow switches,
//! and the column, property and button schemes the administrator defines per work step.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::prod_order::{Order, WorkState, WorkStep};
use crate::prod_work::Filter;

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

/// The properties a connection offers to columns; "Chain" turns on the daisy-chain colours
/// (BLD-047).
pub const CONNECTION_PROPERTIES: &[&str] = &[
    "Row number",
    "Designation",
    "Source",
    "Target",
    "Colour",
    "Cross-section",
    "Type",
    "Cable",
    "Potential",
    "Holder",
    "Status",
    "Chain",
];

/// The properties step `step` offers (BLD-047).
pub fn properties(step: WorkStep) -> &'static [&'static str] {
    match step {
        WorkStep::RailsAndDucts => RAIL_PROPERTIES,
        WorkStep::Components => COMPONENT_PROPERTIES,
        WorkStep::Connections => CONNECTION_PROPERTIES,
        WorkStep::Modifications => &[],
    }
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

fn state_name(s: WorkState) -> &'static str {
    match s {
        WorkState::Open => "Open",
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
                "Type" => format!("{:?}", r.kind),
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
                "Type" => format!("{:?}", w.kind),
                "Cable" => w.cable.clone(),
                "Potential" | "Chain" => w.potential.clone(),
                "Holder" => w.holder.clone(),
                "Status" => state_name(w.state).into(),
                _ => String::new(),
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
    Search,
    WholeConnection,
    EditConnection,
    PrintLabels,
    SendToMachine,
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
                    Button::EditConnection if !workflow.edit_properties => {
                        return Err(format!(
                            "{}: editing connections needs the advanced setting",
                            b.name
                        ));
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
        let find = |name: &str| {
            self.columns
                .iter()
                .find(|s| s.step == step && s.name == name)
                .map(|s| s.columns.clone())
        };
        chosen
            .and_then(find)
            .or_else(|| find(DEFAULT_SCHEME))
            .unwrap_or_else(|| default_columns(step))
    }

    /// The names of step `step`'s column schemes, the default first.
    pub fn column_scheme_names(&self, step: WorkStep) -> Vec<String> {
        let mut names = vec![DEFAULT_SCHEME.to_string()];
        names.extend(
            self.columns
                .iter()
                .filter(|s| s.step == step && s.name != DEFAULT_SCHEME)
                .map(|s| s.name.clone()),
        );
        names
    }
}

/// What every production user reads of the administrator's settings (BLD-045, BLD-046):
/// the workflow switches and the schemes to choose from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowView {
    pub workflow: Workflow,
    pub schemes: Schemes,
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
            edit_rules: Default::default(),
            history: Vec::new(),
            instructions: Vec::new(),
            comments: Vec::new(),
            tags: BTreeMap::new(),
            activity: Vec::new(),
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
        assert_eq!(row, ["-K1", "Open"]);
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
            scheme(vec![Button::EditConnection], vec![])
                .check(&wf, &none)
                .is_err()
        );
        let advanced = Workflow {
            edit_properties: true,
            ..Workflow::default()
        };
        scheme(vec![Button::EditConnection], vec![])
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
}
