//! PLC-data numbering in the app (T4.28; spec NUM-038…042): the run dialog, the scheme
//! editor with its format groups and elements, and the preview of the new designations and
//! DTs.

use eframe::egui;
use seized_core::numbering::Schemes;
use seized_core::object::ObjectId;
use seized_core::plc_numbering::{
    self as pn, Element, Extent, FormatGroup, Group, Look, Origin, Overwrite, Part, Proposal,
    Scheme,
};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::numbering_ui::{scheme_action, scheme_toolbar};
use crate::state::{AppState, Dialog};

/// Number using PLC data (NUM-042).
#[derive(Debug, Clone, PartialEq)]
pub struct RunDialog {
    /// The PLC connection points it numbers from.
    pub points: Vec<ObjectId>,
    pub scheme: String,
    pub overwrite: Overwrite,
    /// Flag what it numbers "numbered using PLC data".
    pub mark: bool,
    /// Show the proposals before applying them.
    pub preview: bool,
    /// The scheme editor, open over it.
    pub settings: Option<Box<SettingsDialog>>,
    pub error: Option<String>,
}

/// The scheme editor (NUM-040, NUM-041).
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsDialog {
    pub schemes: Schemes<Scheme>,
    pub scheme: Option<String>,
    pub name: String,
    pub description: String,
    /// The format group being edited, by its kind.
    pub group: Option<Group>,
    pub error: Option<String>,
}

/// The preview (NUM-042): the proposals with their new values editable.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewDialog {
    pub proposals: Vec<Proposal>,
    /// Terminals and pins (false) or devices (true).
    pub devices: bool,
    pub mark: bool,
}

impl AppState {
    /// The PLC connection points PLC-data numbering starts from (NUM-042): those selected
    /// in the editor, else on the pages selected, else in the PLC navigator, else the
    /// project's.
    pub fn plc_numbering_points(&self) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let io = |id: &ObjectId| {
            doc.get(*id)
                .and_then(seized_core::plc::kind)
                .is_some_and(seized_core::plc::Kind::is_io)
        };
        let picked: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .copied()
            .filter(io)
            .collect();
        if !picked.is_empty() {
            return picked;
        }
        let pages: Vec<ObjectId> = self
            .selection()
            .into_iter()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == seized_core::props::class::PAGE)
            })
            .collect();
        if !pages.is_empty() {
            return pages
                .iter()
                .flat_map(|p| doc.children(*p).map(|o| o.id))
                .filter(io)
                .collect();
        }
        let nav: Vec<ObjectId> = self.plc_nav.selected.iter().copied().filter(io).collect();
        if !nav.is_empty() {
            return nav;
        }
        doc.of_class(seized_core::function::CLASS)
            .map(|o| o.id)
            .filter(io)
            .filter(|id| self.in_section(*id))
            .collect()
    }

    pub fn plc_numbering_dialog(&self) -> RunDialog {
        let (scheme, _) = pn::scheme(&self.settings, None);
        RunDialog {
            points: self.plc_numbering_points(),
            scheme,
            overwrite: Overwrite::All,
            mark: true,
            preview: true,
            settings: None,
            error: None,
        }
    }

    /// The proposals of run `d` (NUM-042).
    pub fn plc_numbering_proposals(&self, d: &RunDialog) -> Result<Vec<Proposal>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (_, scheme) = pn::scheme(&self.settings, Some(&d.scheme));
        if d.points.is_empty() {
            return Err("Select PLC connection points or pages with PLC connection points".into());
        }
        Ok(pn::propose(
            doc,
            &d.points,
            &scheme,
            d.overwrite,
            &self.completion(),
        ))
    }

    /// Carries out `proposals` (NUM-042); how many functions changed.
    pub fn apply_plc_numbering(
        &mut self,
        proposals: &[Proposal],
        mark: bool,
    ) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let c = self.completion();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = pn::apply(&p.session.doc, proposals, mark, &c);
        let n = changes.len();
        if n > 0 {
            p.session
                .commit("Number using PLC data", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    fn plc_numbering_settings(&self, current: &str) -> SettingsDialog {
        let schemes = pn::schemes(&self.settings);
        SettingsDialog {
            scheme: Some(current.to_string()).filter(|k| schemes.contains_key(k)),
            schemes,
            name: String::new(),
            description: String::new(),
            group: None,
            error: None,
        }
    }

    /// Stores the schemes and makes the chosen one current (NUM-040).
    fn save_plc_numbering_settings(&mut self, d: &SettingsDialog) -> Result<(), String> {
        for (name, s) in &d.schemes {
            if let Some(e) = s.value.error() {
                return Err(format!("{name}: {e}"));
            }
        }
        self.set_setting(
            pn::SCHEMES_SETTING,
            Value::Text(seized_core::numbering::write_schemes(&d.schemes)),
        )?;
        if let Some(k) = &d.scheme {
            self.set_setting(pn::CURRENT_SETTING, Value::Text(k.clone()))?;
        }
        Ok(())
    }
}

/// The run dialog; true when it closes.
pub fn run_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RunDialog) -> bool {
    if let Some(mut s) = d.settings.take() {
        match settings_window(state, ui.ctx(), i, &mut s) {
            None => d.settings = Some(s),
            Some(saved) => {
                if saved && let Some(k) = &s.scheme {
                    d.scheme = k.clone();
                }
            }
        }
    }
    let schemes = pn::schemes(&state.settings);
    ui.label(format!(
        "{}: {}",
        i.tr("PLC connection points"),
        d.points.len()
    ));
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Scheme"));
        egui::ComboBox::from_id_salt("plc_numbering_scheme")
            .selected_text(d.scheme.clone())
            .show_ui(ui, |ui| {
                for k in schemes.keys() {
                    ui.selectable_value(&mut d.scheme, k.clone(), k);
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .button("…")
            .on_hover_text(i.tr("Edit the schemes"))
            .clicked()
        {
            d.settings = Some(Box::new(state.plc_numbering_settings(&d.scheme)));
        }
    });
    // The format groups used, read-only.
    if let Some(s) = schemes.get(&d.scheme) {
        for g in &s.value.groups {
            ui.weak(format!(
                "{}: {}",
                i.tr(g.group.label()),
                i.tr(g.extent.label())
            ));
        }
    }
    ui.separator();
    ui.label(i.tr("Overwrite"));
    for o in Overwrite::ALL {
        ui.radio_value(&mut d.overwrite, o, i.tr(o.label()));
    }
    ui.checkbox(
        &mut d.mark,
        i.tr("Mark the functions as numbered using PLC data"),
    );
    ui.checkbox(&mut d.preview, i.tr("Preview"));
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let result = state.plc_numbering_proposals(d).and_then(|proposals| {
                if d.preview {
                    state.dialog = Some(Dialog::PlcNumberingPreview(Box::new(PreviewDialog {
                        proposals,
                        devices: false,
                        mark: d.mark,
                    })));
                    Ok(())
                } else {
                    let n = state.apply_plc_numbering(&proposals, d.mark)?;
                    state.status = format!("{n} {}", i.tr("changes"));
                    Ok(())
                }
            });
            match result {
                Ok(()) => true,
                Err(e) => {
                    d.error = Some(i.tr(&e).to_string());
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// The scheme editor window; `Some(saved)` when it closes.
fn settings_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &mut SettingsDialog,
) -> Option<bool> {
    let mut answer = None;
    egui::Window::new(i.tr("PLC-data numbering schemes"))
        .collapsible(false)
        .order(egui::Order::Foreground)
        .default_width(560.0)
        .show(ctx, |ui| {
            let names: Vec<String> = d.schemes.keys().cloned().collect();
            if let Some(ask) = scheme_toolbar(
                ui,
                state,
                i,
                "plc_numbering_schemes",
                &names,
                d.scheme.as_deref(),
                &mut d.name,
                &mut d.description,
                true,
                &[pn::DEFAULT_SCHEME],
            ) {
                let current = d
                    .scheme
                    .as_ref()
                    .and_then(|k| d.schemes.get(k))
                    .map(|s| s.value.clone())
                    .unwrap_or_default();
                if let Err(e) = scheme_action(
                    state,
                    ask,
                    &mut d.schemes,
                    &mut d.scheme,
                    &mut d.name,
                    &mut d.description,
                    &current,
                    |s: &Scheme| s.error().map_or(Ok(()), Err),
                ) {
                    d.error = Some(i.tr(&e).to_string());
                }
                d.group = None;
            }
            ui.separator();
            if let Some(scheme) = d
                .scheme
                .as_ref()
                .and_then(|k| d.schemes.get_mut(k))
                .map(|s| &mut s.value)
            {
                scheme_ui(ui, i, scheme, &mut d.group);
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            match crate::app::ok_cancel(ui, i, "OK") {
                Some(true) => match state.save_plc_numbering_settings(d) {
                    Ok(()) => answer = Some(true),
                    Err(e) => d.error = Some(e),
                },
                Some(false) => answer = Some(false),
                None => {}
            }
        });
    answer
}

/// A scheme's format groups (NUM-040): the list with New and Delete; the one chosen with its
/// extent and elements.
fn scheme_ui(ui: &mut egui::Ui, i: &I18n, scheme: &mut Scheme, chosen: &mut Option<Group>) {
    ui.horizontal(|ui| {
        for fg in &scheme.groups {
            ui.selectable_value(chosen, Some(fg.group), i.tr(fg.group.label()));
        }
        // A kind defined already is not offered again.
        let free: Vec<Group> = Group::ALL
            .into_iter()
            .filter(|g| scheme.group(*g).is_none())
            .collect();
        ui.add_enabled_ui(!free.is_empty(), |ui| {
            ui.menu_button(i.tr("New…"), |ui| {
                for g in &free {
                    if ui.button(i.tr(g.label())).clicked() {
                        scheme.groups.push(FormatGroup {
                            group: *g,
                            extent: Extent::FirstTarget,
                            elements: Vec::new(),
                        });
                        *chosen = Some(*g);
                        ui.close();
                    }
                }
            });
        });
        if ui
            .add_enabled(chosen.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            scheme.groups.retain(|g| Some(g.group) != *chosen);
            *chosen = None;
        }
        // NUM-040: what the net extent passes through.
        ui.menu_button(i.tr("Net extension…"), |ui| {
            for k in pn::NetPass::ALL {
                let mut on = scheme.net_extension.contains(&k);
                if ui.checkbox(&mut on, i.tr(k.label())).changed() {
                    if on {
                        scheme.net_extension.push(k);
                    } else {
                        scheme.net_extension.retain(|x| *x != k);
                    }
                }
            }
        });
    });
    let Some(fg) = scheme.groups.iter_mut().find(|g| Some(g.group) == *chosen) else {
        ui.weak(i.tr("Choose or create a format group."));
        return;
    };
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Extent"));
        egui::ComboBox::from_id_salt("plc_numbering_extent")
            .selected_text(i.tr(fg.extent.label()))
            .show_ui(ui, |ui| {
                for x in Extent::ALL {
                    ui.selectable_value(&mut fg.extent, x, i.tr(x.label()));
                }
            })
            .response
            .labelled_by(l.id);
    });
    elements_ui(ui, i, fg);
}

/// A format group's elements with their settings (NUM-040, NUM-041): moved up, removed,
/// added.
fn elements_ui(ui: &mut egui::Ui, i: &I18n, fg: &mut FormatGroup) {
    let mut remove = None;
    let mut up = None;
    for (k, e) in fg.elements.iter_mut().enumerate() {
        ui.push_id(("plc_element", k), |ui| {
            ui.horizontal(|ui| {
                if ui.small_button(i.tr("Up")).clicked() && k > 0 {
                    up = Some(k);
                }
                if ui.small_button(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                element_ui(ui, i, e);
            });
        });
    }
    if let Some(k) = remove {
        fg.elements.remove(k);
    }
    if let Some(k) = up {
        fg.elements.swap(k - 1, k);
    }
    let devices = fg.group == Group::Devices;
    ui.menu_button(i.tr("Add element"), |ui| {
        let look = Look::default;
        let mut add = |ui: &mut egui::Ui, label: &str, e: Element| {
            if ui.button(i.tr(label)).clicked() {
                fg.elements.push(e);
                ui.close();
            }
        };
        add(
            ui,
            "Data of the PLC connection point",
            Element::Point {
                key: seized_core::plc::ADDRESS_KEY.into(),
                look: look(),
            },
        );
        add(
            ui,
            "Data of the PLC address",
            Element::Address {
                part: Part::Bit,
                look: look(),
            },
        );
        add(ui, "Separator", Element::Separator(".".into()));
        if devices {
            add(ui, "Identifier", Element::Identifier { look: look() });
            add(
                ui,
                "Page",
                Element::Page {
                    origin: Origin::PlcPoint,
                    look: look(),
                },
            );
            add(
                ui,
                "Column",
                Element::Column {
                    origin: Origin::PlcPoint,
                    look: look(),
                },
            );
            add(
                ui,
                "Row",
                Element::Row {
                    origin: Origin::PlcPoint,
                    look: look(),
                },
            );
        }
    });
}

/// One element's settings.
fn element_ui(ui: &mut egui::Ui, i: &I18n, e: &mut Element) {
    let origin_ui = |ui: &mut egui::Ui, o: &mut Origin| {
        egui::ComboBox::from_id_salt("origin")
            .selected_text(i.tr(match o {
                Origin::PlcPoint => "From the PLC connection point",
                Origin::Target => "From the target",
            }))
            .show_ui(ui, |ui| {
                ui.selectable_value(o, Origin::PlcPoint, i.tr("From the PLC connection point"));
                ui.selectable_value(o, Origin::Target, i.tr("From the target"));
            });
    };
    match e {
        Element::Separator(t) => {
            ui.label(i.tr("Separator"));
            ui.add(egui::TextEdit::singleline(t).desired_width(60.0));
        }
        Element::Point { key, look } => {
            ui.label(i.tr("PLC connection point"));
            let reg = seized_core::props::PropertyRegistry::shared();
            let name = |k: &str| {
                reg.get(seized_core::function::CLASS, k)
                    .map_or(k.to_string(), |d| i.tr(&d.name).to_string())
            };
            egui::ComboBox::from_id_salt("point_key")
                .selected_text(name(key))
                .height(320.0)
                .show_ui(ui, |ui| {
                    // The category filter: the PLC properties.
                    let mut defs: Vec<_> = reg
                        .class(seized_core::function::CLASS)
                        .filter(|d| d.category.contains("PLC") || d.key == *key)
                        .collect();
                    defs.sort_by_key(|d| i.tr(&d.name).to_lowercase());
                    for d in defs {
                        ui.selectable_value(key, d.key.clone(), i.tr(&d.name));
                    }
                });
            look_ui(ui, i, look);
        }
        Element::Address { part, look } => {
            ui.label(i.tr("PLC address"));
            egui::ComboBox::from_id_salt("address_part")
                .selected_text(i.tr(part.label()))
                .show_ui(ui, |ui| {
                    for p in Part::ALL {
                        ui.selectable_value(part, p, i.tr(p.label()));
                    }
                });
            look_ui(ui, i, look);
        }
        Element::Identifier { look } => {
            ui.label(i.tr("Identifier"));
            look_ui(ui, i, look);
        }
        Element::Page { origin, look } => {
            ui.label(i.tr("Page"));
            origin_ui(ui, origin);
            look_ui(ui, i, look);
        }
        Element::Column { origin, look } => {
            ui.label(i.tr("Column"));
            origin_ui(ui, origin);
            look_ui(ui, i, look);
        }
        Element::Row { origin, look } => {
            ui.label(i.tr("Row"));
            origin_ui(ui, origin);
            look_ui(ui, i, look);
        }
    }
}

/// Minimum digits, filler and the suppressions (NUM-041).
fn look_ui(ui: &mut egui::Ui, i: &I18n, look: &mut Look) {
    let l = ui.label(i.tr("Digits"));
    ui.add(egui::DragValue::new(&mut look.digits).range(0..=9))
        .labelled_by(l.id);
    let l = ui.label(i.tr("Filler"));
    ui.add(egui::TextEdit::singleline(&mut look.filler).desired_width(20.0))
        .labelled_by(l.id);
    ui.menu_button(i.tr("Suppress…"), |ui| {
        ui.checkbox(&mut look.suppress_empty, i.tr("Suppress empty value"));
        ui.checkbox(&mut look.suppress_zero, i.tr("Suppress zero"));
        ui.checkbox(&mut look.drop_before, i.tr("With it the separator before"));
        ui.checkbox(&mut look.drop_after, i.tr("With it the separator after"));
    });
}

/// The preview (NUM-042); true when it closes.
pub fn preview_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PreviewDialog,
) -> bool {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.devices, false, i.tr("Terminal and pin designations"));
        ui.selectable_value(&mut d.devices, true, i.tr("Devices"));
    });
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let c = state.completion();
    let lang = state.lang.clone();
    egui::ScrollArea::both().max_height(380.0).show(ui, |ui| {
        egui::Grid::new("plc_numbering_preview")
            .num_columns(6)
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "Error",
                    "Identifying name",
                    if d.devices {
                        "Current DT"
                    } else {
                        "Current designation"
                    },
                    if d.devices {
                        "New DT"
                    } else {
                        "New designation"
                    },
                    "Function text",
                    "Placement",
                ] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for p in d
                    .proposals
                    .iter_mut()
                    .filter(|p| (p.group == Group::Devices) == d.devices)
                {
                    let Some(o) = doc.get(p.id) else { continue };
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        p.error.as_deref().map(|e| i.tr(e)).unwrap_or(""),
                    );
                    ui.label(seized_core::device_tag::shown(doc, o, &c));
                    ui.label(&p.old);
                    let r = ui.add(egui::TextEdit::singleline(&mut p.new).desired_width(100.0));
                    if r.changed() {
                        p.error = None;
                    }
                    r.context_menu(|ui| {
                        if ui.button(i.tr("Restore original")).clicked() {
                            p.new = p.old.clone();
                            ui.close();
                        }
                    });
                    let text = match o.get(seized_core::function::FUNCTION_TEXT_KEY) {
                        Some(Value::MlText(m)) => m.get(&lang, &lang).unwrap_or("").to_string(),
                        _ => String::new(),
                    };
                    ui.label(text);
                    let placement = o
                        .parent
                        .and_then(|x| doc.get(x))
                        .filter(|x| x.class == seized_core::props::class::PAGE)
                        .map(|x| seized_core::page::PageRef(x).name().to_string())
                        .unwrap_or_default();
                    ui.label(placement);
                    ui.end_row();
                }
            });
    });
    ui.checkbox(
        &mut d.mark,
        i.tr("Mark the functions as numbered using PLC data"),
    );
    match crate::app::ok_cancel(ui, i, "Apply") {
        Some(true) => {
            match state.apply_plc_numbering(&d.proposals, d.mark) {
                Ok(n) => state.status = format!("{n} {}", i.tr("changes")),
                Err(e) => state.status = e,
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn schemes_are_checked_and_stored() {
        // NUM-040: a scheme with two format groups of one kind is refused; a good one
        // becomes the project's current scheme.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut d = s.plc_numbering_settings(pn::DEFAULT_SCHEME);
        let mut twice = pn::default_scheme();
        twice.groups.push(twice.groups[0].clone());
        d.schemes.insert(
            "Twice".into(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value: twice,
            },
        );
        assert!(s.save_plc_numbering_settings(&d).is_err());
        d.schemes.remove("Twice");
        let mut devices = pn::default_scheme();
        devices.groups[0].extent = Extent::Net;
        d.schemes.insert(
            "Net".into(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value: devices,
            },
        );
        d.scheme = Some("Net".into());
        s.save_plc_numbering_settings(&d).unwrap();
        let run = s.plc_numbering_dialog();
        assert_eq!(run.scheme, "Net");
        // NUM-042: without PLC connection points there is nothing to number.
        assert!(run.points.is_empty());
        assert!(s.plc_numbering_proposals(&run).is_err());
    }
}
