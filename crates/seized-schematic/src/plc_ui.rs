//! The PLC model in the app (T4.22, ADR-0040; spec PLC-035…038): the PLC box, PLC
//! connection point and Bus port fields of the component properties' main tab, the PLC
//! structure data tab, and the CPU name rules checked on OK.

use eframe::egui;
use seized_core::format::Choice;
use seized_core::function::Function;
use seized_core::plc as p;

use crate::component_ui::ComponentDialog;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::terminal_ui::{checkbox, get, set, text};

/// Whether the dialog's function is a bus port by its (possibly just chosen) definition.
pub fn is_bus_port(d: &ComponentDialog) -> bool {
    seized_core::function_definitions::library()
        .get(&d.definition)
        .is_some_and(p::is_bus_port_definition)
}

/// What a derived PLC property of the edited function gives, after its last edit.
fn derived(state: &AppState, d: &ComponentDialog, key: &str) -> String {
    state
        .session()
        .and_then(|s| {
            let o = s.doc.get(d.id)?;
            Some(p::derived(&s.doc, o, key, &state.completion()))
        })
        .unwrap_or_default()
}

/// The determined symbolic address of the edited point (PLC-024).
fn symbolic(state: &AppState, d: &ComponentDialog) -> String {
    state
        .session()
        .and_then(|s| {
            let o = s.doc.get(d.id)?;
            let opts = seized_core::plc_symbolic::Options::from_settings(&state.settings);
            Some(seized_core::plc_symbolic::determined(
                &s.doc,
                o,
                &state.completion(),
                &opts,
            ))
        })
        .unwrap_or_default()
}

/// A read-only row.
fn shown(ui: &mut egui::Ui, i: &I18n, label: &str, value: &str) {
    ui.label(i.tr(label));
    ui.weak(if value.is_empty() { "-" } else { value });
    ui.end_row();
}

fn row(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog, key: &str, label: &str) {
    text(ui, i, d, key, label);
    ui.end_row();
}

fn flag(d: &ComponentDialog, key: &str) -> bool {
    matches!(get(d, key).as_str(), "true" | "yes" | "1")
}

/// The PLC box tab's own fields (PLC-035): the card's data at its main function. Technical
/// characteristics and engraving text are in the properties table below.
pub fn box_fields(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    egui::Grid::new("plc_box_tab")
        .num_columns(2)
        .show(ui, |ui| {
            row(ui, i, d, p::OBJECT_DESCRIPTION_KEY, "Object description");
            shown(ui, i, "CPU: Name", &derived(state, d, p::CPU_INDIRECT_KEY));
            row(ui, i, d, p::START_ADDRESS_KEY, "Start address of PLC card");
            row(
                ui,
                i,
                d,
                p::START_ADDRESS_2_KEY,
                "Start address 2 of PLC card",
            );
            row(
                ui,
                i,
                d,
                p::LENGTH_INPUTS_KEY,
                "PLC device: Data length inputs",
            );
            row(
                ui,
                i,
                d,
                p::LENGTH_OUTPUTS_KEY,
                "PLC device: Data length outputs",
            );
        });
}

/// The PLC structure data tab (PLC-036): where the card sits and which CPUs process it.
pub fn structure_tab(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    egui::Grid::new("plc_structure_tab")
        .num_columns(2)
        .show(ui, |ui| {
            row(
                ui,
                i,
                d,
                p::CONFIGURATION_PROJECT_KEY,
                "Configuration project",
            );
            row(ui, i, d, p::STATION_KEY, "Station ID");
            row(ui, i, d, p::RACK_KEY, "Rack ID");
            row(ui, i, d, p::ON_RACK_KEY, "PLC card is placed on rack ID");
            row(ui, i, d, p::POSITION_KEY, "Position (slot / module)");
        });
    checkbox(ui, i, d, p::CPU_KEY, "CPU", false);
    let cpu = flag(d, p::CPU_KEY);
    ui.add_enabled_ui(cpu, |ui| {
        ui.horizontal(|ui| {
            text(ui, i, d, p::SCHEME_KEY, "PLC-specific settings");
            ui.weak(i.tr("empty: from settings"));
        });
    });
    // A CPU has one name; other cards list the full names of the CPUs processing them.
    ui.label(i.tr(if cpu {
        "CPU: Name"
    } else {
        "CPU: Names (full names, one per line)"
    }));
    if cpu {
        let mut first = d.cpu_names.lines().next().unwrap_or("").to_string();
        if ui
            .add(egui::TextEdit::singleline(&mut first).desired_width(200.0))
            .changed()
        {
            d.cpu_names = first;
        }
    } else {
        ui.add(
            crate::widgets::multiline(&mut d.cpu_names)
                .desired_rows(3)
                .desired_width(260.0),
        );
    }
    for (key, label) in [
        (p::HEAD_STATION_KEY, "Bus coupler / head station"),
        (p::POWER_SUPPLY_KEY, "Power supply"),
        (p::BUS_DISTRIBUTION_KEY, "Bus distribution device"),
        (p::ON_HEAD_STATION_KEY, "PLC card is placed on head station"),
        (
            p::MANAGE_PORTS_KEY,
            "Manage bus ports at the superior device",
        ),
    ] {
        checkbox(ui, i, d, key, label, false);
    }
}

/// A plug designation field with the adopted value beside it and the suppress flag
/// (PLC-037, PLC-038).
fn plug(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    text(ui, i, d, p::PLUG_KEY, "Plug designation");
    ui.horizontal(|ui| {
        if get(d, p::PLUG_KEY).is_empty() {
            ui.weak(derived(state, d, p::PLUG_AUTOMATIC_KEY));
        }
        checkbox(ui, i, d, p::PLUG_SUPPRESS_KEY, "Suppress search", false);
    });
    ui.end_row();
}

/// The PLC connection point tab's own fields (PLC-037).
pub fn point_fields(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    egui::Grid::new("plc_point_tab")
        .num_columns(3)
        .show(ui, |ui| {
            plug(state, ui, i, d);
            text(ui, i, d, p::ADDRESS_KEY, "Address");
            ui.end_row();
            text(ui, i, d, p::SYMBOLIC_ADDRESS_KEY, "Symbolic address");
            // PLC-024: what target tracking determines, shown while there is no manual one.
            if get(d, p::SYMBOLIC_ADDRESS_KEY).is_empty() {
                ui.weak(symbolic(state, d));
            }
            ui.end_row();
            // PLC-017: the structured variable the symbolic address is an element of.
            text(
                ui,
                i,
                d,
                seized_core::plc_symbolic::UDT_NAME_KEY,
                "UDT name",
            );
            ui.end_row();
            text(
                ui,
                i,
                d,
                seized_core::plc_symbolic::UDT_TYPE_KEY,
                "UDT type",
            );
            ui.end_row();
            text(ui, i, d, p::CHANNEL_KEY, "Channel designation");
            ui.horizontal(|ui| {
                if get(d, p::CHANNEL_KEY).is_empty() {
                    ui.weak(derived(state, d, p::CHANNEL_AUTOMATIC_KEY));
                }
                checkbox(ui, i, d, p::CHANNEL_SUPPRESS_KEY, "Suppress search", false);
            });
            ui.end_row();
            text(ui, i, d, p::DATA_TYPE_KEY, "Data type");
            ui.end_row();
            text(ui, i, d, p::SIGNAL_RANGE_KEY, "Signal range");
            ui.end_row();
        });
    checkbox(
        ui,
        i,
        d,
        p::DEACTIVATED_KEY,
        "Deactivated I/O connection point",
        false,
    );
    // PLC-026: re-use the next unplaced PLC point of this kind.
    if ui
        .button(i.tr("Next unplaced point"))
        .on_hover_text(i.tr("Take over the data of the next unplaced PLC connection point"))
        .clicked()
    {
        crate::component_ui::adopt_next_plc(state, d);
    }
    // PLC-027: return the address, or use a free one.
    crate::plc_list_ui::point_address_ui(state, ui, i, d.id);
    checkbox(
        ui,
        i,
        d,
        seized_core::plc_address::EXCLUDE_KEY,
        "Do not include in addressing",
        false,
    );
    checkbox(
        ui,
        i,
        d,
        seized_core::plc_symbolic::NO_SEARCH_KEY,
        "Without sensor/actuator search for symbolic address",
        false,
    );
    ui.separator();
    egui::Grid::new("plc_point_card")
        .num_columns(2)
        .show(ui, |ui| {
            shown(
                ui,
                i,
                "Configuration project",
                &derived(state, d, p::CONFIGURATION_PROJECT_INDIRECT_KEY),
            );
            shown(
                ui,
                i,
                "Station ID",
                &derived(state, d, p::STATION_INDIRECT_KEY),
            );
            shown(ui, i, "CPU", &derived(state, d, p::CPU_INDIRECT_KEY));
        });
}

/// The Bus port tab's own fields (PLC-038).
pub fn bus_port_fields(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    egui::Grid::new("plc_bus_tab")
        .num_columns(3)
        .show(ui, |ui| {
            text(ui, i, d, p::PHYSICAL_NETWORK_KEY, "Physical network: Name");
            ui.end_row();
            text(
                ui,
                i,
                d,
                p::BUS_ID_KEY,
                "Physical network: Bus ID / item number",
            );
            ui.end_row();
            text(ui, i, d, p::BUS_ID_2_KEY, "Second bus ID");
            ui.end_row();
            text(ui, i, d, p::SUBNET_KEY, "Subnet mask");
            ui.end_row();
            plug(state, ui, i, d);
            let l = ui.label(i.tr("Bus system"));
            let code: i64 = get(d, p::BUS_SYSTEM_KEY).parse().unwrap_or(0);
            let current = p::BusSystem::ALL
                .iter()
                .copied()
                .find(|b| b.code() == code)
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("plc_bus_system")
                .selected_text(current.name())
                .show_ui(ui, |ui| {
                    for b in p::BusSystem::ALL {
                        if ui.selectable_label(*b == current, b.name()).clicked() {
                            set(d, p::BUS_SYSTEM_KEY, b.code().to_string());
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            // What the system implies (PLC-038's info area).
            ui.weak(i.tr(match current {
                b if b.is_ethernet() => "Ethernet family: ports join by bus interface name",
                b if !b.forms_network() => "No network: port-to-port connections only",
                _ => "",
            }));
            ui.end_row();
            if current == p::BusSystem::Other {
                text(ui, i, d, p::OTHER_BUS_SYSTEM_KEY, "Bus system name");
                ui.end_row();
            }
            text(ui, i, d, p::INTERFACE_KEY, "Bus interface: Name");
            ui.end_row();
            text(
                ui,
                i,
                d,
                p::CONFIGURATION_PROJECT_KEY,
                "Configuration project",
            );
            if get(d, p::CONFIGURATION_PROJECT_KEY).is_empty() {
                ui.weak(derived(state, d, p::CONFIGURATION_PROJECT_AUTOMATIC_KEY));
            }
            ui.end_row();
            text(ui, i, d, p::LOGICAL_NETWORK_KEY, "Logical network: Name");
            ui.end_row();
        });
    for (key, label) in [
        (p::MAIN_PORT_KEY, "Bus interface main bus port"),
        (p::IGNORE_BUS_ID_KEY, "Ignore missing bus ID"),
        (p::MASTER_KEY, "Logical network: bus port is master"),
    ] {
        checkbox(ui, i, d, key, label, false);
    }
}

impl AppState {
    /// A PLC exchange correction (PLC-040), `data.plc_copy_network_names` or
    /// `data.plc_fill_data_types`, as one undo step; returns the objects changed.
    pub fn plc_correction(&mut self, id: &str) -> Result<usize, String> {
        use seized_core::plc_exchange as ex;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = match id {
            "data.plc_copy_network_names" => ex::copy_network_names(doc, &self.completion()),
            "data.plc_fill_data_types" => ex::fill_data_types(
                doc,
                &self.completion(),
                &ex::Determination::from_settings(&self.settings),
            ),
            _ => return Err(format!("Unknown PLC correction {id}")),
        };
        let n = changes.len();
        if n > 0 {
            let label = self.i18n.tr("PLC correction").to_string();
            self.project
                .as_mut()
                .ok_or("no project is open")?
                .session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }
    /// The CPU names entered for PLC box `d`, checked (PLC-001, PLC-036): a CPU needs one
    /// name, no part of its full name may contain a dot, and no other CPU may have the same
    /// full name. Gaps between names are closed. Returns the names to store.
    pub fn checked_cpu_names(&self, d: &ComponentDialog) -> Result<Vec<String>, String> {
        let names: Vec<String> = d
            .cpu_names
            .lines()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect();
        if names.len() > usize::from(p::CPU_NAMES) {
            return Err(format!("A card lists at most {} CPUs", p::CPU_NAMES));
        }
        if !flag(d, p::CPU_KEY) {
            return Ok(names);
        }
        let Some(name) = names.first() else {
            return Err("A CPU needs a name".into());
        };
        let project = get(d, p::CONFIGURATION_PROJECT_KEY);
        let station = get(d, p::STATION_KEY);
        if let Some(e) = p::cpu_name_error(&project, &station, name) {
            return Err(e);
        }
        let full = p::full_cpu_name(&project, &station, name);
        let s = self.session().ok_or("no project is open")?;
        let c = self.completion();
        let own = s
            .doc
            .get(d.id)
            .map(|o| Function(o).device_key(&c))
            .unwrap_or_default();
        let taken = s
            .doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| o.id != d.id)
            .filter(|o| own.is_empty() || Function(o).device_key(&c) != own)
            .any(|o| p::cpu_of_box(o).as_deref() == Some(full.as_str()));
        if taken {
            return Err(format!("Another CPU is named {full}"));
        }
        Ok(vec![name.clone()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::state::Dialog;
    use crate::tools::BoxKind;
    use seized_core::command::Change;
    use seized_core::object::ObjectId;
    use seized_core::symbol::VariantName;
    use seized_core::value::Value;
    use seized_geom::{Shape, pt};

    fn page(
        s: &mut AppState,
        dir: &std::path::Path,
        page_type: seized_core::page::PageType,
    ) -> ObjectId {
        s.create_project(dir, "P").unwrap();
        s.create_page("1", page_type, "", "A1", "").unwrap();
        s.open_pages()[0]
    }

    fn rect(x: f64, y: f64) -> Shape {
        Shape::Rectangle {
            corner: pt(x, y),
            width: 100.0,
            height: 60.0,
            angle: 0.0,
        }
    }

    /// The PLC box on the page with its DT.
    fn plc_box(s: &AppState) -> (ObjectId, String) {
        let doc = &s.session().unwrap().doc;
        let b = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| p::is_box(o))
            .max_by_key(|o| o.id)
            .expect("a PLC box");
        (b.id, Function(b).device_key(&s.completion()))
    }

    fn dialog(s: &mut AppState, id: ObjectId) -> ComponentDialog {
        s.dialog = None;
        s.open_component(id);
        let Some(Dialog::Component(d)) = s.dialog.take() else {
            panic!("the dialog opens");
        };
        *d
    }

    #[test]
    fn a_point_placed_in_a_plc_box_takes_its_dt() {
        // PLC-011 acceptance (the address follows with T4.24): Insert > PLC box, then a
        // PLC connection point inside it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = page(
            &mut s,
            tmp.path(),
            seized_core::page::PageType::SchematicMultiLine,
        );
        s.insert_box(page, BoxKind::Plc, rect(40.0, 140.0)).unwrap();
        assert!(
            matches!(s.dialog, Some(Dialog::Component(_))),
            "its properties open"
        );
        let (b, key) = plc_box(&s);
        let d = dialog(&mut s, b);
        assert_eq!(d.tab, crate::component_ui::Tab::Function);
        // Every point command starts placing its starter symbol.
        let reg = crate::actions::build_registry();
        for (id, ..) in crate::actions::PLC_POINTS {
            reg.execute(&mut s, id, &mut Default::default()).unwrap();
            assert!(matches!(
                s.tools.active,
                crate::tools::Tool::PlaceSymbol { .. }
            ));
        }
        let x = s
            .place_symbol(page, pt(80.0, 170.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(x).unwrap();
        assert_eq!(p::kind(o), Some(p::Kind::DigitalInput));
        assert_eq!(Function(o).device_key(&s.completion()), key, "the box's DT");
        assert_eq!(p::card(doc, o, &s.completion()).unwrap().id, b);
    }

    #[test]
    fn a_cpu_needs_a_unique_name_without_dots() {
        // PLC-001 acceptance, through the PLC structure data tab.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = page(
            &mut s,
            tmp.path(),
            seized_core::page::PageType::SchematicMultiLine,
        );
        s.insert_box(page, BoxKind::Plc, rect(40.0, 140.0)).unwrap();
        let (a, _) = plc_box(&s);
        let mut d = dialog(&mut s, a);
        set(&mut d, p::CPU_KEY, "true".into());
        assert_eq!(s.apply_component(&d).unwrap_err(), "A CPU needs a name");
        set(&mut d, p::CONFIGURATION_PROJECT_KEY, "Siemens.S7".into());
        set(&mut d, p::STATION_KEY, "Station 300".into());
        d.cpu_names = "1".into();
        assert!(s.apply_component(&d).unwrap_err().contains("dot"));
        set(
            &mut d,
            p::CONFIGURATION_PROJECT_KEY,
            "Siemens SIMATIC S7".into(),
        );
        assert!(s.apply_component(&d).unwrap());
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            p::cpu_of_box(doc.get(a).unwrap()).unwrap(),
            "Siemens SIMATIC S7.Station 300.1"
        );
        // A second CPU of that full name is refused; another configuration project is not.
        s.insert_box(page, BoxKind::Plc, rect(200.0, 140.0))
            .unwrap();
        let (b, _) = plc_box(&s);
        let mut d = dialog(&mut s, b);
        set(&mut d, p::CPU_KEY, "true".into());
        set(
            &mut d,
            p::CONFIGURATION_PROJECT_KEY,
            "Siemens SIMATIC S7".into(),
        );
        set(&mut d, p::STATION_KEY, "Station 300".into());
        d.cpu_names = "1".into();
        assert!(
            s.apply_component(&d)
                .unwrap_err()
                .starts_with("Another CPU")
        );
        set(&mut d, p::CONFIGURATION_PROJECT_KEY, "Line 2".into());
        assert!(s.apply_component(&d).unwrap());
        // A card lists the CPUs processing it; editing the CPU again keeps its name.
        let mut d = dialog(&mut s, a);
        assert_eq!(d.cpu_names, "1");
        set(&mut d, p::POSITION_KEY, "2".into());
        assert!(s.apply_component(&d).unwrap());
    }

    #[test]
    fn bus_ports_of_a_box_are_connected_by_the_update() {
        // PLC-007 acceptance in the app: two ports of one box, bus system and interface.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = page(
            &mut s,
            tmp.path(),
            seized_core::page::PageType::SchematicSingleLine,
        );
        s.insert_box(page, BoxKind::Plc, rect(40.0, 140.0)).unwrap();
        s.dialog = None;
        let ports: Vec<ObjectId> = [60.0, 120.0]
            .into_iter()
            .map(|x| {
                s.place_symbol(page, pt(x, 170.0), "IEC_Symbol", 52, VariantName::A)
                    .unwrap()
            })
            .collect();
        let mut changes = Vec::new();
        for id in &ports {
            changes.push(Change::set(
                *id,
                p::BUS_SYSTEM_KEY,
                Value::Int(p::BusSystem::Profinet.code()),
            ));
            changes.push(Change::set(
                *id,
                p::INTERFACE_KEY,
                Value::Text("PN-IO".into()),
            ));
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("bus", changes)
            .unwrap();
        s.update_connections(false).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::connection::between(doc, ports[0], ports[1]).len(),
            1
        );
        // The tab shown is the Bus port tab.
        let d = dialog(&mut s, ports[0]);
        assert!(is_bus_port(&d));
    }

    /// The same starter point on a page of `a` and one of `b`, with DT A1 and designation 1.
    fn twins(
        s: &mut AppState,
        dir: &std::path::Path,
        a: seized_core::page::PageType,
        b: seized_core::page::PageType,
        number: u32,
    ) -> (ObjectId, ObjectId) {
        let first = page(s, dir, a);
        // These tests are about synchronising, not about addressing new points.
        s.set_setting(
            seized_core::numbering::PLC_ADDRESSES_SETTING,
            Value::Bool(false),
        )
        .unwrap();
        let second = s.create_page("2", b, "", "A1", "").unwrap();
        assert_ne!(first, second);
        let x = s
            .place_symbol(first, pt(80.0, 160.0), "IEC_Symbol", number, VariantName::A)
            .unwrap();
        let y = s
            .place_symbol(
                second,
                pt(80.0, 160.0),
                "IEC_Symbol",
                number,
                VariantName::A,
            )
            .unwrap();
        s.dialog = None;
        let mut c = Vec::new();
        for id in [x, y] {
            c.push(Change::set(
                id,
                "device_identifier",
                Value::Text("A1".into()),
            ));
            c.push(Change::SetProp {
                id,
                key: seized_core::symbol::POINT_DESIGNATION.into(),
                slot: 1,
                value: Some(Value::Text("1".into())),
            });
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("twins", c)
            .unwrap();
        (x, y)
    }

    #[test]
    fn plc_data_goes_to_the_overview_and_back() {
        // PLC-010 acceptance: a card drawn on an overview page and a schematic point with
        // the same designation share their data.
        use seized_core::page::PageType;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (sch, ov) = twins(
            &mut s,
            tmp.path(),
            PageType::SchematicMultiLine,
            PageType::Overview,
            35,
        );
        let mut d = dialog(&mut s, sch);
        set(&mut d, p::ADDRESS_KEY, "I0.0".into());
        set(&mut d, p::SYMBOLIC_ADDRESS_KEY, "Level_low".into());
        d.function_text = "Tank level low".into();
        assert!(s.apply_component(&d).unwrap());
        let get = |s: &AppState, id: ObjectId, k: &str| {
            let doc = &s.session().unwrap().doc;
            let o = doc.get(id).unwrap();
            match o.get(k) {
                Some(Value::MlText(m)) => m.get(&s.lang, &s.lang).unwrap_or("").to_string(),
                _ => o.text(k).to_string(),
            }
        };
        assert_eq!(get(&s, ov, p::ADDRESS_KEY), "I0.0");
        assert_eq!(get(&s, ov, p::SYMBOLIC_ADDRESS_KEY), "Level_low");
        assert_eq!(
            get(&s, ov, seized_core::function::FUNCTION_TEXT_KEY),
            "Tank level low"
        );
        // From the overview the symbolic address always overwrites.
        let mut d = dialog(&mut s, ov);
        set(&mut d, p::SYMBOLIC_ADDRESS_KEY, "Level_min".into());
        assert!(s.apply_component(&d).unwrap());
        assert_eq!(get(&s, sch, p::SYMBOLIC_ADDRESS_KEY), "Level_min");
        // One undo takes both back.
        s.undo(1).unwrap();
        assert_eq!(get(&s, sch, p::SYMBOLIC_ADDRESS_KEY), "Level_low");
        assert_eq!(get(&s, ov, p::SYMBOLIC_ADDRESS_KEY), "Level_low");
    }

    #[test]
    fn a_multi_line_bus_port_follows_its_single_line_port() {
        // PLC-013 acceptance: bus data entered at the single-line port reaches the
        // multi-line one with the same interface and plug.
        use seized_core::page::PageType;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (single, multi) = twins(
            &mut s,
            tmp.path(),
            PageType::SchematicSingleLine,
            PageType::SchematicMultiLine,
            52,
        );
        let mut d = dialog(&mut s, single);
        assert!(is_bus_port(&d));
        set(
            &mut d,
            p::BUS_SYSTEM_KEY,
            p::BusSystem::Profinet.code().to_string(),
        );
        set(&mut d, p::PHYSICAL_NETWORK_KEY, "PN1".into());
        set(&mut d, p::BUS_ID_KEY, "192.168.0.10".into());
        assert!(s.apply_component(&d).unwrap());
        let doc = &s.session().unwrap().doc;
        let m = doc.get(multi).unwrap();
        assert_eq!(p::BusSystem::of(m), p::BusSystem::Profinet);
        assert_eq!(m.text(p::PHYSICAL_NETWORK_KEY), "PN1");
        assert_eq!(m.text(p::BUS_ID_KEY), "192.168.0.10");
    }

    #[test]
    fn a_shift_move_keeps_the_adopted_plug_designation() {
        // DEV-033: plug designations are adopted with the DT and kept on Shift moves.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = page(
            &mut s,
            tmp.path(),
            seized_core::page::PageType::SchematicMultiLine,
        );
        let first = s
            .place_symbol(page, pt(40.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        let next = s
            .place_symbol(page, pt(80.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        s.dialog = None;
        let session = &mut s.project.as_mut().unwrap().session;
        let dt = session
            .doc
            .get(first)
            .unwrap()
            .text("device_identifier")
            .to_string();
        session
            .commit(
                "plug",
                vec![
                    Change::set(first, p::PLUG_KEY, Value::Text("X1".into())),
                    Change::set(next, "device_identifier", Value::Text(dt)),
                ],
            )
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(p::plug_designation(doc, doc.get(next).unwrap()), "X1");
        s.element_selection.page = Some(page);
        s.element_selection.ids = [next].into_iter().collect();
        s.shift_held = true;
        let down = seized_geom::Transform::translate(pt(0.0, -40.0));
        s.transform_elements(page, &down, false).unwrap();
        s.shift_held = false;
        let o = s.session().unwrap().doc.get(next).cloned().unwrap();
        assert_eq!(o.text(p::PLUG_KEY), "X1", "kept as its own");
    }
}

#[cfg(test)]
mod exchange_correction_tests {
    use crate::actions::tests::test_state;
    use seized_core::action::{ActionContext, Channel};
    use seized_core::command::Change;
    use seized_core::object::Object;
    use seized_core::value::Value;

    #[test]
    fn filling_data_types_runs_as_a_command() {
        // PLC-040: the correction fills an active input's empty data type.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let root = s.project.as_ref().unwrap().root;
        let mut o = Object::new(seized_core::function::CLASS);
        o.parent = Some(root);
        o.props.insert_raw(
            seized_core::function::DEFINITION_KEY,
            0,
            Value::Text("electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/plc_connection_point_di".into()),
        );
        let id = o.id;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("di", vec![Change::Insert(o)])
            .unwrap();
        s.run_action(
            Some(Channel::CommandLine),
            "data.plc_fill_data_types",
            &mut ActionContext::new(),
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.get(id).unwrap().text(seized_core::plc::DATA_TYPE_KEY),
            "BOOL"
        );
        assert!(
            s.run_action(
                Some(Channel::CommandLine),
                "data.plc_copy_network_names",
                &mut ActionContext::new(),
            )
            .is_ok()
        );
    }
}

#[cfg(test)]
mod reuse_one_tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::state::Dialog;
    use seized_core::command::Change;
    use seized_core::object::Object;
    use seized_core::symbol::VariantName;
    use seized_core::value::Value;
    use seized_geom::pt;

    #[test]
    fn the_next_button_takes_over_an_unplaced_point() {
        // PLC-026: single re-use with the next-button.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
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
        s.set_setting(
            seized_core::numbering::PLC_ADDRESSES_SETTING,
            Value::Bool(false),
        )
        .unwrap();
        let x = s
            .place_symbol(page, pt(40.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        s.dialog = None;
        let root = s.project.as_ref().unwrap().root;
        let mut u = Object::new(seized_core::function::CLASS);
        u.parent = Some(root);
        let def = s
            .session()
            .unwrap()
            .doc
            .get(x)
            .unwrap()
            .text(seized_core::function::DEFINITION_KEY)
            .to_string();
        u.props
            .insert_raw(seized_core::function::DEFINITION_KEY, 0, Value::Text(def));
        u.props
            .insert_raw("device_identifier", 0, Value::Text("A7".into()));
        u.props
            .insert_raw(p::ADDRESS_KEY, 0, Value::Text("I3.3".into()));
        let uid = u.id;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("unplaced", vec![Change::Insert(u)])
            .unwrap();
        s.open_component(x);
        let Some(Dialog::Component(mut d)) = s.dialog.take() else {
            panic!();
        };
        crate::component_ui::adopt_next_plc(&s, &mut d);
        assert_eq!(d.adopted, Some(uid));
        assert_eq!(get(&d, p::ADDRESS_KEY), "I3.3");
        assert!(s.apply_component(&d).unwrap());
        let doc = &s.session().unwrap().doc;
        let o = doc.get(x).unwrap();
        assert_eq!(o.text(p::ADDRESS_KEY), "I3.3");
        assert_eq!(o.text("device_identifier"), "A7");
        assert!(doc.get(uid).is_none(), "taken over");
    }
}
