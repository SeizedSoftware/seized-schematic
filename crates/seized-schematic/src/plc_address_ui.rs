//! PLC addressing in the app (T4.24, ADR-0060; spec PLC-017…022, PLC-056…060): the Address
//! dialog with its preview, the Start addresses dialog and the scheme editor with the address
//! format editor.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::plc;
use seized_core::plc_address::{
    self as pa, AddressType, Config, Counter, Element, Format, Io, PlcScheme, Sort, System, Width,
};

use crate::i18n::I18n;
use crate::state::AppState;

/// The Address dialog (PLC-019) and, once computed, its preview (PLC-021).
#[derive(Debug, Clone, PartialEq)]
pub struct AddressDialog {
    /// The selected points of the chosen CPU.
    pub points: Vec<ObjectId>,
    /// The CPUs the selection spans, the chosen one first (empty name: points without CPU).
    pub cpus: Vec<String>,
    pub cpu: String,
    pub scheme: String,
    pub digital: bool,
    pub analog: bool,
    pub starts: BTreeMap<Io, String>,
    pub sort: Sort,
    pub entire_cpu: bool,
    pub show_preview: bool,
    /// The new addresses, editable, with the old ones.
    pub preview: Option<Vec<(ObjectId, String)>>,
    pub error: Option<String>,
}

/// The Start addresses dialog (PLC-022).
#[derive(Debug, Clone, PartialEq)]
pub struct StartsDialog {
    pub cards: Vec<ObjectId>,
    pub inputs: u64,
    pub outputs: u64,
    pub entire_cpu: bool,
    pub preview: Option<Vec<pa::CardStart>>,
}

/// The scheme editor (PLC-058…060).
#[derive(Debug, Clone, PartialEq)]
pub struct SchemeDialog {
    pub name: String,
    pub description: String,
    pub value: PlcScheme,
    pub tab: SchemeTab,
    /// The format being edited, with the element selected.
    pub editing: Option<(Io, Option<usize>)>,
    /// The list format element selected: of the row (true) or the address, and which.
    pub list_selected: Option<(bool, usize)>,
    pub new_name: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SchemeTab {
    #[default]
    Addresses,
    Formats,
    Symbolic,
    List,
}

impl AppState {
    /// The selected PLC points: the editor's selection, else the navigator's.
    fn selected_plc(&self) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let mut ids: Vec<ObjectId> = self.element_selection.ids.iter().copied().collect();
        if ids.is_empty() {
            ids = self.plc_nav.selected.clone();
        }
        ids.into_iter()
            .filter(|id| s.doc.get(*id).is_some_and(|o| plc::kind(o).is_some()))
            .collect()
    }

    /// The Address dialog for the selected points (PLC-019): the CPUs they span, the first
    /// chosen; the CPU's (else the project's) scheme.
    pub fn address_dialog(&self) -> Result<AddressDialog, String> {
        let s = self.session().ok_or("no project is open")?;
        let c = self.completion();
        let points: Vec<ObjectId> = self
            .selected_plc()
            .into_iter()
            .filter(|id| s.doc.get(*id).is_some_and(plc::is_point))
            .collect();
        if points.is_empty() {
            return Err("Select PLC connection points first".into());
        }
        let mut cpus: Vec<String> = Vec::new();
        for id in &points {
            let cpu = s
                .doc
                .get(*id)
                .and_then(|o| plc::cpu(&s.doc, o, &c))
                .unwrap_or_default();
            if !cpus.contains(&cpu) {
                cpus.push(cpu);
            }
        }
        let cpu = cpus[0].clone();
        let mut d = AddressDialog {
            points,
            cpus,
            cpu: cpu.clone(),
            scheme: String::new(),
            digital: true,
            analog: true,
            starts: Io::ALL.into_iter().map(|io| (io, String::new())).collect(),
            sort: Sort::Graphical,
            entire_cpu: false,
            show_preview: true,
            preview: None,
            error: None,
        };
        d.scheme = pa::scheme_for(&self.settings, pa::cpu_box(&s.doc, &cpu)).0;
        Ok(d)
    }

    /// The points the Address dialog addresses: the selected ones of its CPU, or with "Apply
    /// to entire CPU" every point of it.
    pub fn addressed_points(&self, d: &AddressDialog) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let c = self.completion();
        let of_cpu =
            |o: &seized_core::object::Object| plc::cpu(&s.doc, o, &c).unwrap_or_default() == d.cpu;
        if d.entire_cpu {
            s.doc
                .of_class(seized_core::function::CLASS)
                .filter(|o| plc::is_point(o) && of_cpu(o))
                .map(|o| o.id)
                .collect()
        } else {
            d.points
                .iter()
                .copied()
                .filter(|id| s.doc.get(*id).is_some_and(of_cpu))
                .collect()
        }
    }

    /// The new addresses of the Address dialog (PLC-019).
    pub fn address_proposals(&self, d: &AddressDialog) -> Result<Vec<(ObjectId, String)>, String> {
        let s = self.session().ok_or("no project is open")?;
        let scheme = pa::schemes(&self.settings)
            .get(&d.scheme)
            .map(|x| x.value.clone())
            .ok_or_else(|| format!("There is no scheme {}", d.scheme))?;
        let starts = d
            .starts
            .iter()
            .filter(|(io, _)| if io.is_digital() { d.digital } else { d.analog })
            .map(|(io, v)| (*io, v.clone()))
            .collect();
        let r = pa::Request {
            starts,
            sort: d.sort,
        };
        pa::address(
            &s.doc,
            &self.completion(),
            &self.page_structure,
            &scheme,
            &self.addressed_points(d),
            &r,
        )
    }

    /// Writes addresses, one step (PLC-019, PLC-021).
    pub fn apply_addresses(&mut self, proposals: &[(ObjectId, String)]) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let s = self.session().ok_or("no project is open")?;
        let changes = pa::apply(&s.doc, proposals);
        let n = changes.len();
        if n > 0 {
            let label = self.i18n.tr("Address PLC connection points").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// The Start addresses dialog for the selected cards (PLC-022).
    pub fn starts_dialog(&self) -> Result<StartsDialog, String> {
        let s = self.session().ok_or("no project is open")?;
        let c = self.completion();
        let mut cards: Vec<ObjectId> = Vec::new();
        for id in self.selected_plc() {
            if let Some(b) = s.doc.get(id).and_then(|o| plc::card(&s.doc, o, &c))
                && !cards.contains(&b.id)
            {
                cards.push(b.id);
            }
        }
        if cards.is_empty() {
            return Err("Select PLC cards first".into());
        }
        Ok(StartsDialog {
            cards,
            inputs: 0,
            outputs: 0,
            entire_cpu: false,
            preview: None,
        })
    }

    /// The cards the Start addresses dialog numbers: the chosen ones, or with "Apply to entire
    /// CPU" every card of their CPUs.
    pub fn start_cards(&self, d: &StartsDialog) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        if !d.entire_cpu {
            return d.cards.clone();
        }
        let c = self.completion();
        let cpus: Vec<Option<String>> = d
            .cards
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .map(|o| plc::cpu(&s.doc, o, &c))
            .collect();
        plc::structure(&s.doc, &c)
            .into_iter()
            .flat_map(|st| st.racks)
            .flat_map(|r| r.cards)
            .filter(|id| {
                s.doc
                    .get(*id)
                    .is_some_and(|o| cpus.contains(&plc::cpu(&s.doc, o, &c)))
            })
            .collect()
    }

    pub fn apply_starts(&mut self, starts: &[pa::CardStart]) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let changes = pa::apply_starts(starts);
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Start addresses").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// The scheme editor on scheme `name` (else the project's).
    pub fn scheme_dialog(&self, name: Option<&str>) -> SchemeDialog {
        let all = pa::schemes(&self.settings);
        let name = name
            .filter(|n| all.contains_key(*n))
            .map(str::to_string)
            .unwrap_or_else(|| pa::scheme_for(&self.settings, None).0);
        let s = all
            .get(&name)
            .cloned()
            .unwrap_or(seized_core::numbering::Scheme {
                description: String::new(),
                value: PlcScheme::default(),
            });
        SchemeDialog {
            name,
            description: s.description,
            value: s.value,
            tab: SchemeTab::Addresses,
            editing: None,
            list_selected: None,
            new_name: String::new(),
            error: None,
        }
    }

    /// Stores scheme `name` with `value` (PLC-058); refused while the scheme has an error.
    pub fn save_plc_scheme(
        &mut self,
        name: &str,
        description: &str,
        value: &PlcScheme,
    ) -> Result<(), String> {
        if let Some(e) = value.error() {
            return Err(e);
        }
        let mut all = pa::schemes(&self.settings);
        all.insert(
            name.to_string(),
            seized_core::numbering::Scheme {
                description: description.to_string(),
                value: value.clone(),
            },
        );
        let text = seized_core::numbering::write_schemes(&all);
        self.set_setting(pa::SCHEMES_SETTING, seized_core::value::Value::Text(text))
    }

    pub fn delete_plc_scheme(&mut self, name: &str) -> Result<(), String> {
        if name == pa::DEFAULT_SCHEME {
            return Err("The default scheme cannot be deleted".into());
        }
        let mut all = pa::schemes(&self.settings);
        all.remove(name);
        let text = seized_core::numbering::write_schemes(&all);
        self.set_setting(pa::SCHEMES_SETTING, seized_core::value::Value::Text(text))
    }
}

/// The Address dialog (PLC-019, PLC-021). Returns true when it closes.
pub fn address_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut AddressDialog,
) -> bool {
    if d.preview.is_some() {
        return preview_ui(state, ui, i, d);
    }
    let schemes: Vec<String> = pa::schemes(&state.settings).keys().cloned().collect();
    egui::Grid::new("plc_address")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("CPU"));
            if d.cpus.len() > 1 {
                egui::ComboBox::from_id_salt("plc_address_cpu")
                    .selected_text(if d.cpu.is_empty() { "-" } else { &d.cpu })
                    .show_ui(ui, |ui| {
                        for c in &d.cpus {
                            ui.selectable_value(
                                &mut d.cpu,
                                c.clone(),
                                if c.is_empty() { "-" } else { c },
                            );
                        }
                    });
            } else {
                ui.label(if d.cpu.is_empty() { "-" } else { &d.cpu });
            }
            ui.end_row();
            ui.label(i.tr("Scheme"));
            egui::ComboBox::from_id_salt("plc_address_scheme")
                .selected_text(&d.scheme)
                .show_ui(ui, |ui| {
                    for n in &schemes {
                        ui.selectable_value(&mut d.scheme, n.clone(), n);
                    }
                });
            ui.end_row();
        });
    let scheme = pa::schemes(&state.settings)
        .get(&d.scheme)
        .map(|x| x.value.clone())
        .unwrap_or_default();
    for (on, ios) in [
        (&mut d.digital, [Io::DigitalInput, Io::DigitalOutput]),
        (&mut d.analog, [Io::AnalogInput, Io::AnalogOutput]),
    ] {
        let label = if ios[0].is_digital() {
            "Digital"
        } else {
            "Analog"
        };
        ui.checkbox(on, i.tr(label));
        ui.add_enabled_ui(*on, |ui| {
            egui::Grid::new(("plc_address_starts", label))
                .num_columns(3)
                .show(ui, |ui| {
                    for io in ios {
                        ui.label(i.tr(if io.is_input() { "Inputs" } else { "Outputs" }));
                        let v = d.starts.entry(io).or_default();
                        ui.add_sized(
                            [100.0, ui.spacing().interact_size.y],
                            egui::TextEdit::singleline(v),
                        );
                        // An example: the identifier with the format's first address.
                        let f = scheme.format(io);
                        let code = scheme.row(io, "").map_or("", |r| r.code.as_str());
                        let first = f
                            .read("", v.trim())
                            .or_else(|| f.read(code, v.trim()))
                            .unwrap_or_else(|| f.first());
                        ui.weak(f.render(code, &first));
                        ui.end_row();
                    }
                });
        });
    }
    ui.horizontal(|ui| {
        ui.label(i.tr("Sorting"));
        egui::ComboBox::from_id_salt("plc_address_sort")
            .selected_text(i.tr(d.sort.label()))
            .show_ui(ui, |ui| {
                for s in Sort::ALL {
                    ui.selectable_value(&mut d.sort, s, i.tr(s.label()));
                }
            });
    });
    ui.checkbox(&mut d.entire_cpu, i.tr("Apply to entire CPU"));
    ui.checkbox(&mut d.show_preview, i.tr("Preview of result"));
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.address_proposals(d) {
            Ok(p) if d.show_preview => {
                d.preview = Some(p);
                d.error = None;
                false
            }
            Ok(p) => match state.apply_addresses(&p) {
                Ok(_) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            },
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The preview (PLC-021): DT, connection point, symbolic address, function text, old and
/// editable new address; a new address used twice in the CPU is red but may be kept.
fn preview_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut AddressDialog) -> bool {
    let c = state.completion();
    let scheme = pa::schemes(&state.settings)
        .get(&d.scheme)
        .map(|x| x.value.clone())
        .unwrap_or_default();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let rows = d.preview.as_mut().expect("checked");
    let dup = pa::duplicates(doc, &c, &scheme, rows);
    egui::ScrollArea::vertical()
        .max_height(420.0)
        .show(ui, |ui| {
            egui::Grid::new("plc_address_preview")
                .num_columns(6)
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "DT",
                        "Connection point",
                        "Symbolic address",
                        "Function text",
                        "Old address",
                        "New address",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (id, new) in rows.iter_mut() {
                        let Some(o) = doc.get(*id) else {
                            continue;
                        };
                        ui.label(seized_core::device_tag::shown(doc, o, &c));
                        ui.label(seized_core::plc_views::label(doc, o));
                        ui.label(o.text(plc::SYMBOLIC_ADDRESS_KEY));
                        ui.label(match o.get(seized_core::function::FUNCTION_TEXT_KEY) {
                            Some(seized_core::value::Value::MlText(m)) => {
                                m.get(&state.lang, &state.lang).unwrap_or("").to_string()
                            }
                            _ => String::new(),
                        });
                        ui.label(o.text(plc::ADDRESS_KEY));
                        let mut edit = egui::TextEdit::singleline(new);
                        if dup.contains(id) {
                            edit = edit.text_color(ui.visuals().error_fg_color);
                        }
                        ui.add_sized([100.0, ui.spacing().interact_size.y], edit);
                        ui.end_row();
                    }
                });
        });
    if !dup.is_empty() {
        ui.colored_label(
            ui.visuals().error_fg_color,
            i.tr("Red addresses are used more than once in the CPU"),
        );
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let rows = d.preview.clone().unwrap_or_default();
            match state.apply_addresses(&rows) {
                Ok(_) => true,
                Err(e) => {
                    d.error = Some(e);
                    d.preview = None;
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// The Start addresses dialog (PLC-022). Returns true when it closes.
pub fn starts_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut StartsDialog) -> bool {
    let c = state.completion();
    if let Some(rows) = &mut d.preview {
        let Some(doc) = state.session().map(|s| &s.doc) else {
            return true;
        };
        egui::Grid::new("plc_starts_preview")
            .num_columns(3)
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "DT",
                    "Start address of PLC card",
                    "Start address 2 of PLC card",
                ] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for (id, a, b) in rows.iter_mut() {
                    ui.label(
                        doc.get(*id)
                            .map(|o| seized_core::device_tag::shown(doc, o, &c))
                            .unwrap_or_default(),
                    );
                    for v in [a, b] {
                        let mut n = v.unwrap_or(0);
                        let mut on = v.is_some();
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut on, "");
                            ui.add_enabled(on, egui::DragValue::new(&mut n));
                        });
                        *v = on.then_some(n);
                    }
                    ui.end_row();
                }
            });
        ui.separator();
        return match crate::app::ok_cancel(ui, i, "OK") {
            Some(true) => {
                let rows = rows.clone();
                if let Err(e) = state.apply_starts(&rows) {
                    state.status = e;
                }
                true
            }
            Some(false) => true,
            None => false,
        };
    }
    egui::Grid::new("plc_starts").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Start value for inputs"));
        ui.add(egui::DragValue::new(&mut d.inputs))
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Start value for outputs"));
        ui.add(egui::DragValue::new(&mut d.outputs))
            .labelled_by(l.id);
        ui.end_row();
    });
    ui.checkbox(&mut d.entire_cpu, i.tr("Apply to entire CPU"));
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let cards = state.start_cards(d);
            if let Some(doc) = state.session().map(|s| &s.doc) {
                d.preview = Some(pa::card_starts(doc, &c, &cards, d.inputs, d.outputs));
            }
            false
        }
        Some(false) => true,
        None => false,
    }
}

fn system_combo(ui: &mut egui::Ui, i: &I18n, id: impl egui::AsIdSalt, v: &mut System) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(i.tr(v.label()))
        .show_ui(ui, |ui| {
            for s in System::ALL {
                ui.selectable_value(v, s, i.tr(s.label()));
            }
        });
}

/// The Format of PLC address dialog (PLC-057): the elements, the selected one's values, a
/// preview.
fn format_ui(ui: &mut egui::Ui, i: &I18n, f: &mut Format, selected: &mut Option<usize>) {
    ui.horizontal(|ui| {
        if ui.button(i.tr("Counter")).clicked() {
            f.0.push(Element::Counter(Counter::default()));
            *selected = Some(f.0.len() - 1);
        }
        if ui.button(i.tr("Separator")).clicked() {
            f.0.push(Element::Separator(".".into()));
            *selected = Some(f.0.len() - 1);
        }
        if let Some(k) = *selected {
            if ui.button(i.tr("Up")).clicked() && k > 0 {
                f.0.swap(k, k - 1);
                *selected = Some(k - 1);
            }
            if ui.button(i.tr("Down")).clicked() && k + 1 < f.0.len() {
                f.0.swap(k, k + 1);
                *selected = Some(k + 1);
            }
            if ui.button(i.tr("Delete")).clicked() {
                f.0.remove(k);
                *selected = None;
            }
        }
    });
    for (k, e) in f.0.iter().enumerate() {
        let text = match e {
            Element::Counter(c) => format!(
                "{} {}…{} ({})",
                i.tr("Counter"),
                c.system.write(c.start, 0),
                c.system.write(c.end, 0),
                i.tr(c.config.label())
            ),
            Element::Separator(s) => format!("{} \"{s}\"", i.tr("Separator")),
        };
        if ui.selectable_label(*selected == Some(k), text).clicked() {
            *selected = Some(k);
        }
    }
    if let Some(e) = selected.and_then(|k| f.0.get_mut(k)) {
        ui.separator();
        match e {
            Element::Separator(s) => {
                ui.horizontal(|ui| {
                    ui.label(i.tr("Separator"));
                    ui.text_edit_singleline(s);
                });
            }
            Element::Counter(c) => {
                egui::Grid::new("plc_counter")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(i.tr("Number system"));
                        system_combo(ui, i, "plc_counter_system", &mut c.system);
                        ui.end_row();
                        for (label, v) in [("Start value", &mut c.start), ("End value", &mut c.end)]
                        {
                            ui.label(i.tr(label));
                            let mut text = c.system.write(*v, 0);
                            if ui.text_edit_singleline(&mut text).changed()
                                && let Some(n) = c.system.read(text.trim())
                            {
                                *v = n;
                            }
                            ui.end_row();
                        }
                        ui.label(i.tr("Number of digits"));
                        ui.add(egui::DragValue::new(&mut c.digits).range(0..=16));
                        ui.end_row();
                        ui.label(i.tr("Configuration value from property"));
                        egui::ComboBox::from_id_salt("plc_counter_config")
                            .selected_text(i.tr(c.config.label()))
                            .show_ui(ui, |ui| {
                                for x in Config::ALL {
                                    ui.selectable_value(&mut c.config, x, i.tr(x.label()));
                                }
                            });
                        ui.end_row();
                    });
                if let Some(e) = c.error() {
                    ui.colored_label(ui.visuals().error_fg_color, i.tr(&e));
                }
            }
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(i.tr("Preview"));
        ui.weak(f.render("", &f.first()));
        ui.weak(f.to_text());
    });
}

/// The scheme editor (PLC-058…060). Returns true when it closes.
pub fn scheme_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SchemeDialog) -> bool {
    let names: Vec<String> = pa::schemes(&state.settings).keys().cloned().collect();
    let mut switch: Option<String> = None;
    ui.horizontal(|ui| {
        ui.label(i.tr("Scheme"));
        egui::ComboBox::from_id_salt("plc_scheme")
            .selected_text(&d.name)
            .show_ui(ui, |ui| {
                for n in &names {
                    if ui.selectable_label(*n == d.name, n).clicked() {
                        switch = Some(n.clone());
                    }
                }
            });
        if ui.button(i.tr("Save")).clicked() {
            d.error = state
                .save_plc_scheme(&d.name, &d.description, &d.value)
                .err();
        }
        if ui.button(i.tr("Delete")).clicked() {
            match state.delete_plc_scheme(&d.name) {
                Ok(()) => switch = Some(pa::DEFAULT_SCHEME.into()),
                Err(e) => d.error = Some(e),
            }
        }
    });
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut d.new_name);
        // New starts from the default, Copy from the scheme shown (PLC-058).
        for (label, copy) in [("New", false), ("Copy", true)] {
            if ui.button(i.tr(label)).clicked() {
                let name = d.new_name.trim().to_string();
                if name.is_empty() || names.contains(&name) {
                    d.error = Some(i.tr("Enter a new scheme name").to_string());
                } else {
                    let value = if copy {
                        d.value.clone()
                    } else {
                        PlcScheme::default()
                    };
                    match state.save_plc_scheme(&name, &d.description, &value) {
                        Ok(()) => switch = Some(name),
                        Err(e) => d.error = Some(e),
                    }
                }
            }
        }
    });
    if let Some(n) = switch {
        *d = state.scheme_dialog(Some(&n));
        return false;
    }
    ui.horizontal(|ui| {
        ui.label(i.tr("Description"));
        ui.text_edit_singleline(&mut d.description);
    });
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.tab, SchemeTab::Addresses, i.tr("Addresses"));
        ui.selectable_value(&mut d.tab, SchemeTab::Formats, i.tr("Address formats"));
        ui.selectable_value(
            &mut d.tab,
            SchemeTab::Symbolic,
            i.tr("Format of symbolic address"),
        );
        ui.selectable_value(
            &mut d.tab,
            SchemeTab::List,
            i.tr("Format of assignment list"),
        );
    });
    ui.separator();
    match d.tab {
        SchemeTab::Addresses => {
            let mut remove = None;
            egui::Grid::new("plc_scheme_types")
                .num_columns(6)
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "Addressing type",
                        "Code",
                        "Data type",
                        "Type of signal",
                        "Increment",
                        "",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, t) in d.value.types.iter_mut().enumerate() {
                        width_combo(ui, i, ("w", k), &mut t.width);
                        ui.add_sized(
                            [60.0, ui.spacing().interact_size.y],
                            egui::TextEdit::singleline(&mut t.code),
                        );
                        egui::ComboBox::from_id_salt(("dt", k))
                            .selected_text(&t.data_type)
                            .show_ui(ui, |ui| {
                                for x in pa::DATA_TYPES {
                                    ui.selectable_value(&mut t.data_type, x.to_string(), x);
                                }
                            });
                        egui::ComboBox::from_id_salt(("io", k))
                            .selected_text(i.tr(t.io.label()))
                            .show_ui(ui, |ui| {
                                for x in Io::ALL {
                                    ui.selectable_value(&mut t.io, x, i.tr(x.label()));
                                }
                            });
                        let mut inc = t
                            .increment
                            .iter()
                            .map(u64::to_string)
                            .collect::<Vec<_>>()
                            .join(".");
                        if ui
                            .add_sized(
                                [60.0, ui.spacing().interact_size.y],
                                egui::TextEdit::singleline(&mut inc),
                            )
                            .changed()
                        {
                            t.increment = inc
                                .split(|c: char| !c.is_ascii_digit())
                                .filter_map(|p| p.parse().ok())
                                .collect();
                        }
                        if ui.button(i.tr("Delete")).clicked() {
                            remove = Some(k);
                        }
                        ui.end_row();
                    }
                });
            if let Some(k) = remove {
                d.value.types.remove(k);
            }
            if ui.button(i.tr("New")).clicked() {
                d.value.types.push(AddressType {
                    width: Width::Bit,
                    io: Io::DigitalInput,
                    code: String::new(),
                    data_type: "BOOL".into(),
                    increment: vec![1],
                });
            }
        }
        SchemeTab::Symbolic => symbolic_ui(ui, i, &mut d.value.symbolic),
        SchemeTab::List => {
            let scheme = d.value.clone();
            list_ui(ui, i, &scheme, &mut d.value.list, &mut d.list_selected);
        }
        SchemeTab::Formats => {
            egui::Grid::new("plc_scheme_formats")
                .num_columns(3)
                .show(ui, |ui| {
                    for io in Io::ALL {
                        ui.label(i.tr(io.label()));
                        ui.monospace(d.value.format(io).to_text());
                        if ui.button(i.tr("Edit…")).clicked() {
                            d.editing = Some((io, None));
                        }
                        ui.end_row();
                    }
                });
            let can = d.value.can_separate();
            if !can {
                d.value.separate_ranges = false;
            }
            ui.add_enabled(
                can,
                egui::Checkbox::new(
                    &mut d.value.separate_ranges,
                    i.tr("Separate address range for inputs and outputs"),
                ),
            );
            if let Some((io, sel)) = &mut d.editing {
                let io = *io;
                ui.separator();
                ui.strong(format!(
                    "{}: {}",
                    i.tr("Format of PLC address"),
                    i.tr(io.label())
                ));
                format_ui(ui, i, d.value.format_mut(io), sel);
                if ui.button(i.tr("Close")).clicked() {
                    d.editing = None;
                }
            }
        }
    }
    if let Some(e) = d.value.error().or_else(|| d.error.clone()) {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.save_plc_scheme(&d.name, &d.description, &d.value) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// A length mode's editor (PLC-063).
fn length_ui(ui: &mut egui::Ui, i: &I18n, l: &mut seized_core::plc_list_format::Length) {
    use seized_core::plc_list_format::Length;
    ui.horizontal(|ui| {
        let mut mode = match l {
            Length::Variable => 0,
            Length::Limited(_) => 1,
            Length::Fixed { .. } => 2,
        };
        let before = mode;
        ui.selectable_value(&mut mode, 0, i.tr("Infinitely variable"));
        ui.selectable_value(&mut mode, 1, i.tr("Limited variable"));
        ui.selectable_value(&mut mode, 2, i.tr("Fixed"));
        if mode != before {
            *l = match mode {
                0 => Length::Variable,
                1 => Length::Limited(8),
                _ => Length::Fixed {
                    width: 8,
                    right: false,
                },
            };
        }
        match l {
            Length::Variable => {}
            Length::Limited(n) => {
                ui.add(egui::DragValue::new(n).range(1..=255));
            }
            Length::Fixed { width, right } => {
                ui.add(egui::DragValue::new(width).range(1..=255));
                ui.checkbox(right, i.tr("Output right-aligned"));
            }
        }
    });
}

/// The Format of assignment list tab (PLC-061, PLC-063): file settings, the row's and the
/// address's elements, a preview.
fn list_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    scheme: &PlcScheme,
    f: &mut seized_core::plc_list_format::ListFormat,
    sel: &mut Option<(bool, usize)>,
) {
    use seized_core::plc_list_format::{AddressElement, Charset, Length, RowElement};
    egui::Grid::new("plc_list_format")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("Character set"));
            ui.horizontal(|ui| {
                for c in Charset::ALL {
                    ui.selectable_value(&mut f.charset, c, c.label());
                }
            });
            ui.end_row();
            ui.label("");
            ui.horizontal(|ui| {
                ui.checkbox(&mut f.umlauts, i.tr("Allow umlauts"));
                ui.checkbox(
                    &mut f.header_row,
                    i.tr("Output format elements as data header area"),
                );
            });
            ui.end_row();
            for (label, v) in [
                ("File name", &mut f.file_name),
                ("Header", &mut f.header),
                ("Footer", &mut f.footer),
            ] {
                ui.label(i.tr(label));
                ui.text_edit_singleline(v);
                ui.end_row();
            }
        });
    ui.separator();
    ui.strong(i.tr("Format of assignment list row"));
    ui.horizontal_wrapped(|ui| {
        let add: [(&str, RowElement); 8] = [
            ("Address", RowElement::Address(Length::Variable)),
            ("Function text", RowElement::FunctionText(Length::Variable)),
            ("Symbolic address", RowElement::Symbolic(Length::Variable)),
            (
                "Symbolic address (determined)",
                RowElement::SymbolicDetermined(Length::Variable),
            ),
            (
                "Symbolic address group",
                RowElement::Group(Length::Variable),
            ),
            ("Data type", RowElement::DataType(Length::Variable)),
            ("Separator", RowElement::Separator(";".into())),
            ("Ignored text", RowElement::Ignored),
        ];
        for (label, e) in add {
            if ui.small_button(i.tr(label)).clicked() {
                f.row.push(e);
                *sel = Some((true, f.row.len() - 1));
            }
        }
    });
    for (k, e) in f.row.iter().enumerate() {
        let text = match e {
            RowElement::Separator(s) => {
                format!("{} \"{}\"", i.tr(e.label()), s.replace('\t', "\\t"))
            }
            e => i.tr(e.label()).to_string(),
        };
        if ui.selectable_label(*sel == Some((true, k)), text).clicked() {
            *sel = Some((true, k));
        }
    }
    ui.strong(i.tr("Format of assignment list address"));
    ui.horizontal(|ui| {
        let add: [(&str, AddressElement); 4] = [
            ("Identifier", AddressElement::Identifier(Length::Variable)),
            ("Byte address", AddressElement::Byte(Length::Variable)),
            ("Bit address", AddressElement::Bit(Length::Variable)),
            ("Separator", AddressElement::Separator(".".into())),
        ];
        for (label, e) in add {
            if ui.small_button(i.tr(label)).clicked() {
                f.address.push(e);
                *sel = Some((false, f.address.len() - 1));
            }
        }
    });
    if f.address.is_empty() {
        ui.weak(i.tr("Empty: addresses as the project writes them"));
    }
    for (k, e) in f.address.iter().enumerate() {
        let text = match e {
            AddressElement::Identifier(_) => i.tr("Identifier").to_string(),
            AddressElement::Byte(_) => i.tr("Byte address").to_string(),
            AddressElement::Bit(_) => i.tr("Bit address").to_string(),
            AddressElement::Separator(s) => format!("{} \"{s}\"", i.tr("Separator")),
        };
        if ui
            .selectable_label(*sel == Some((false, k)), text)
            .clicked()
        {
            *sel = Some((false, k));
        }
    }
    // The selected element: its length or text, moved or deleted.
    if let Some((row, k)) = *sel {
        ui.separator();
        let len = if row { f.row.len() } else { f.address.len() };
        if k >= len {
            *sel = None;
        } else {
            if row {
                match &mut f.row[k] {
                    RowElement::Separator(s) => {
                        let mut t = s.replace('\t', "\\t");
                        if ui.text_edit_singleline(&mut t).changed() {
                            *s = t.replace("\\t", "\t");
                        }
                    }
                    RowElement::Ignored => {}
                    RowElement::Address(l)
                    | RowElement::FunctionText(l)
                    | RowElement::Symbolic(l)
                    | RowElement::SymbolicDetermined(l)
                    | RowElement::Group(l)
                    | RowElement::DataType(l) => length_ui(ui, i, l),
                }
            } else {
                match &mut f.address[k] {
                    AddressElement::Separator(s) => {
                        ui.text_edit_singleline(s);
                    }
                    AddressElement::Identifier(l)
                    | AddressElement::Byte(l)
                    | AddressElement::Bit(l) => length_ui(ui, i, l),
                }
            }
            ui.horizontal(|ui| {
                let mut to = None;
                if ui.button(i.tr("Up")).clicked() && k > 0 {
                    to = Some(k - 1);
                }
                if ui.button(i.tr("Down")).clicked() && k + 1 < len {
                    to = Some(k + 1);
                }
                if let Some(t) = to {
                    if row {
                        f.row.swap(k, t);
                    } else {
                        f.address.swap(k, t);
                    }
                    *sel = Some((row, t));
                }
                if ui.button(i.tr("Delete")).clicked() {
                    if row {
                        f.row.remove(k);
                    } else {
                        f.address.remove(k);
                    }
                    *sel = None;
                }
            });
        }
    }
    ui.separator();
    // A preview row in the format.
    let sample = seized_core::plc_list_format::ExportRow {
        address: scheme.format(Io::DigitalInput).render(
            scheme
                .row(Io::DigitalInput, "")
                .map_or("", |r| r.code.as_str()),
            &scheme.format(Io::DigitalInput).first(),
        ),
        symbolic: "Start".into(),
        determined: "-S1".into(),
        group: "Group".into(),
        data_type: "BOOL".into(),
        texts: Box::new(|_| "Start button".into()),
    };
    let preview = seized_core::plc_list_format::text(
        f,
        scheme,
        &[sample],
        &[seized_core::value::Lang::new("en")],
    );
    ui.horizontal(|ui| {
        ui.label(i.tr("Preview"));
        ui.monospace(preview.replace('\t', "\\t").trim_end());
    });
    if let Some(e) = f.error() {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(&e));
    }
}

/// The Format of symbolic address tab (PLC-062): the structure blocks with whether they are
/// part of it and their preceding sign, in order; then the device tag, plug and connection
/// point designation, fixed at the end.
fn symbolic_ui(ui: &mut egui::Ui, i: &I18n, f: &mut seized_core::plc_symbolic::SymbolicFormat) {
    ui.checkbox(
        &mut f.automatic,
        i.tr("Generate symbolic addresses automatically using"),
    );
    let mut swap = None;
    ui.add_enabled_ui(f.automatic, |ui| {
        egui::Grid::new("plc_symbolic")
            .num_columns(4)
            .striped(true)
            .show(ui, |ui| {
                for h in ["Active", "Structure", "Preceding sign", ""] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                let n = f.blocks.len();
                for (k, b) in f.blocks.iter_mut().enumerate() {
                    ui.checkbox(&mut b.active, "");
                    let label = seized_core::identifier::Block::from_key(&b.block)
                        .map_or(b.block.clone(), |x| x.label().to_string());
                    ui.label(i.tr(&label));
                    let mut sign = b.sign.clone().unwrap_or_default();
                    if ui
                        .add_sized(
                            [40.0, ui.spacing().interact_size.y],
                            egui::TextEdit::singleline(&mut sign),
                        )
                        .on_hover_text(i.tr("Empty: the project's preceding sign"))
                        .changed()
                    {
                        b.sign = (!sign.is_empty()).then_some(sign);
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button(i.tr("Up")).clicked() && k > 0 {
                            swap = Some((k, k - 1));
                        }
                        if ui.small_button(i.tr("Down")).clicked() && k + 1 < n {
                            swap = Some((k, k + 1));
                        }
                    });
                    ui.end_row();
                }
                // Fixed at the end.
                ui.add_enabled(false, egui::Checkbox::new(&mut true, ""));
                ui.label(i.tr("Device tag"));
                let mut sign = f.dt_sign.clone().unwrap_or_default();
                if ui
                    .add_sized(
                        [40.0, ui.spacing().interact_size.y],
                        egui::TextEdit::singleline(&mut sign),
                    )
                    .changed()
                {
                    f.dt_sign = (!sign.is_empty()).then_some(sign);
                }
                ui.label("");
                ui.end_row();
                for (on, label, sign) in [
                    (&mut f.plug, "Plug designation", &mut f.plug_sign),
                    (
                        &mut f.designation,
                        "Connection point designation",
                        &mut f.designation_sign,
                    ),
                ] {
                    ui.checkbox(on, "");
                    ui.label(i.tr(label));
                    ui.add_sized(
                        [40.0, ui.spacing().interact_size.y],
                        egui::TextEdit::singleline(sign),
                    );
                    ui.label("");
                    ui.end_row();
                }
            });
    });
    if let Some((a, b)) = swap {
        f.blocks.swap(a, b);
    }
}

fn width_combo(ui: &mut egui::Ui, i: &I18n, id: impl egui::AsIdSalt, v: &mut Width) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(i.tr(v.label()))
        .show_ui(ui, |ui| {
            for w in Width::ALL {
                ui.selectable_value(v, w, i.tr(w.label()));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::symbol::VariantName;
    use seized_core::value::Value;
    use seized_geom::pt;

    fn project(s: &mut AppState, dir: &std::path::Path) -> ObjectId {
        s.create_project(dir, "P").unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap()
    }

    #[test]
    fn new_points_are_addressed_only_with_the_option() {
        // PLC-018 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = project(&mut s, tmp.path());
        let a = s
            .place_symbol(page, pt(40.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        let b = s
            .place_symbol(page, pt(80.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        let addr = |s: &AppState, id| {
            s.session()
                .unwrap()
                .doc
                .get(id)
                .unwrap()
                .text(plc::ADDRESS_KEY)
                .to_string()
        };
        assert_eq!(addr(&s, a), "I0.0");
        assert_eq!(addr(&s, b), "I0.1");
        s.set_setting(
            seized_core::numbering::PLC_ADDRESSES_SETTING,
            Value::Bool(false),
        )
        .unwrap();
        let c = s
            .place_symbol(page, pt(120.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        assert_eq!(addr(&s, c), "");
    }

    #[test]
    fn the_address_dialog_previews_and_writes() {
        // PLC-019, PLC-021 acceptance: a duplicate new address is marked but may be written.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = project(&mut s, tmp.path());
        s.set_setting(
            seized_core::numbering::PLC_ADDRESSES_SETTING,
            Value::Bool(false),
        )
        .unwrap();
        let ids: Vec<ObjectId> = [40.0, 80.0]
            .into_iter()
            .map(|x| {
                s.place_symbol(page, pt(x, 160.0), "IEC_Symbol", 35, VariantName::A)
                    .unwrap()
            })
            .collect();
        // One card.
        let dt = |id| {
            seized_core::command::Change::set(id, "device_identifier", Value::Text("A1".into()))
        };
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "card",
                vec![
                    dt(ids[0]),
                    dt(ids[1]),
                    seized_core::command::Change::SetProp {
                        id: ids[1],
                        key: seized_core::symbol::POINT_DESIGNATION.into(),
                        slot: 1,
                        value: Some(Value::Text("2".into())),
                    },
                ],
            )
            .unwrap();
        s.element_selection.ids = ids.iter().copied().collect();
        let mut d = s.address_dialog().unwrap();
        d.starts.insert(Io::DigitalInput, "4.0".into());
        let mut p = s.address_proposals(&d).unwrap();
        let get =
            |p: &[(ObjectId, String)], id| p.iter().find(|(x, _)| *x == id).unwrap().1.clone();
        assert_eq!(get(&p, ids[0]), "I4.0");
        assert_eq!(get(&p, ids[1]), "I4.1");
        p[1].1 = p[0].1.clone();
        let scheme = PlcScheme::default();
        let doc = &s.session().unwrap().doc;
        assert_eq!(pa::duplicates(doc, &s.completion(), &scheme, &p).len(), 2);
        assert_eq!(s.apply_addresses(&p).unwrap(), 2);
    }

    #[test]
    fn a_copied_scheme_changes_alone() {
        // PLC-058 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        project(&mut s, tmp.path());
        let mut d = s.scheme_dialog(None);
        assert_eq!(d.name, pa::DEFAULT_SCHEME);
        let mut copy = d.value.clone();
        copy.types[0].code = "E".into();
        s.save_plc_scheme("Copy", "", &copy).unwrap();
        d = s.scheme_dialog(Some("Copy"));
        assert_eq!(d.value.types[0].code, "E");
        assert_eq!(s.scheme_dialog(None).value.types[0].code, "I");
        assert!(s.delete_plc_scheme(pa::DEFAULT_SCHEME).is_err());
        s.delete_plc_scheme("Copy").unwrap();
        assert!(!pa::schemes(&s.settings).contains_key("Copy"));
    }
}
