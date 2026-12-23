//! Project options (T6.11, ADR-0089; spec MAC-026…029): the Project options dialog listing
//! groups, options and their sections with their switches, the Section dialog making a
//! section from the selection (new group and option names create them), assigning the
//! selection to a section, deleting, and switching with the connection update after.

use eframe::egui;
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::options as po;
use seized_core::value::MlText;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The Project options dialog (MAC-027…029).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OptionsDialog {
    /// The group, option or section selected in the list.
    pub selected: Option<ObjectId>,
    /// A new option's name and group (an existing group's name, a new one's, or empty).
    pub new_option: String,
    pub new_group: String,
    /// Assigning the selection to the selected section asks replace or extend (MAC-028).
    pub assigning: bool,
    /// Delete asks first (MAC-027).
    pub confirm_delete: bool,
    /// The selected object's properties as edited: name, description and, for a section,
    /// its option (MAC-028: moving it).
    pub edit_for: Option<ObjectId>,
    pub edit_name: String,
    pub edit_description: String,
    pub edit_option: Option<ObjectId>,
    pub error: Option<String>,
}

/// The Section dialog (MAC-028): a section of the selection, in an option of a group; new
/// names create the group and the option.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SectionDialog {
    pub group: String,
    pub group_description: String,
    pub option: String,
    pub option_description: String,
    pub name: String,
    pub description: String,
    pub members: Vec<ObjectId>,
    pub error: Option<String>,
}

impl AppState {
    /// The objects a section is made of or assigned (MAC-028): the selected elements of the
    /// page shown, else the pages selected in the page navigator, else the functions
    /// selected in the device navigator.
    pub fn option_selection(&self) -> Vec<ObjectId> {
        if let Some(page) = self.element_selection.page {
            let ids: Vec<ObjectId> = self.selected_elements(page).iter().map(|o| o.id).collect();
            if !ids.is_empty() {
                return ids;
            }
        }
        if !self.device_nav.selected.is_empty() {
            return self.device_nav.selected.clone();
        }
        self.selection()
    }

    /// Opens the Project options dialog.
    pub fn open_project_options(&mut self) {
        self.dialog = Some(Dialog::ProjectOptions(OptionsDialog::default()));
    }

    /// Opens the Section dialog for the selection (MAC-028).
    pub fn ask_new_section(&mut self) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let members = self.option_selection();
        let doc = &self.session().ok_or("no project is open")?.doc;
        po::kind_of(doc, &members)?;
        self.dialog = Some(Dialog::ProjectSection(SectionDialog {
            members,
            ..Default::default()
        }));
        Ok(())
    }

    /// Commits project option `changes` as `label`, then updates the connections of the
    /// whole project when anything was switched (MAC-026).
    fn commit_options(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.update_connections(true)?;
        Ok(())
    }

    /// Makes section `d` (MAC-028): its group and option found by name or created, the
    /// option switched on, the others of its group off.
    pub fn create_section(&mut self, d: &SectionDialog) -> Result<ObjectId, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let (group_desc, option_desc, desc) = (
            self.source_text(&d.group_description),
            self.source_text(&d.option_description),
            self.source_text(&d.description),
        );
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        // A new group and option go in first, in the same step as the section.
        let group = if d.group.trim().is_empty() {
            None
        } else if let Some(g) = po::groups(doc)
            .into_iter()
            .find(|g| g.name == d.group.trim())
        {
            Some(g.id)
        } else {
            let (id, c) = po::new_group(doc, root, &d.group, &group_desc)?;
            changes.push(c);
            Some(id)
        };
        let option = match po::options(doc)
            .into_iter()
            .find(|o| o.name == d.option.trim() && o.group == group)
        {
            Some(o) => o.id,
            None => {
                let (id, c) = po::new_option(doc, root, &d.option, &option_desc, group)?;
                changes.extend(c);
                id
            }
        };
        // The section's option is switched on, the others of its group off.
        let (section, c) = po::new_section(doc, root, option, &d.name, &desc, &d.members)?;
        changes.extend(c);
        self.commit_options("New section", changes)?;
        Ok(section)
    }

    /// Switches option `id` on or off (MAC-029), the connections updated after.
    pub fn switch_project_option(&mut self, id: ObjectId, on: bool) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = po::switch(doc, id, on)?;
        self.commit_options("Switch project option", changes)
    }

    /// Assign objects to the section (MAC-028): the selection replaces or extends section
    /// `section`'s members.
    pub fn assign_to_section(&mut self, section: ObjectId, replace: bool) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let ids = self.option_selection();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = po::assign(doc, section, &ids, replace)?;
        self.commit_options("Assign objects to the section", changes)
    }

    /// A new option of the dialog (MAC-027): a typed group name that does not exist is
    /// created; the option is switched on.
    pub fn create_project_option(&mut self, name: &str, group: &str) -> Result<ObjectId, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        let g = if group.trim().is_empty() {
            None
        } else if let Some(g) = po::groups(doc).into_iter().find(|g| g.name == group.trim()) {
            Some(g.id)
        } else {
            let (id, c) = po::new_group(doc, root, group, &MlText::default())?;
            changes.push(c);
            Some(id)
        };
        let (id, c) = po::new_option(doc, root, name, &MlText::default(), g)?;
        changes.extend(c);
        self.commit_options("New project option", changes)?;
        Ok(id)
    }

    /// Edits group, option or section `id` (MAC-027, MAC-028): name and description; a
    /// section given another `option` moves there, that option switched on.
    pub fn edit_project_option(
        &mut self,
        id: ObjectId,
        name: &str,
        description: &str,
        option: Option<ObjectId>,
    ) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let desc = self.source_text(description);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = po::edit(doc, id, name, &desc)?;
        if let Some(o) = option
            && po::sections(doc)
                .iter()
                .any(|s| s.id == id && s.option != Some(o))
        {
            changes.extend(po::move_section(doc, id, o));
        }
        self.commit_options("Properties", changes)
    }

    /// Deletes group, option or section `id` (MAC-026, MAC-027).
    pub fn delete_project_option(&mut self, id: ObjectId) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = po::delete(doc, id)?;
        self.commit_options("Delete", changes)
    }
}

fn row(ui: &mut egui::Ui, d: &mut OptionsDialog, id: ObjectId, label: String) {
    if ui.selectable_label(d.selected == Some(id), label).clicked() {
        d.selected = Some(id);
        d.assigning = false;
        d.confirm_delete = false;
    }
}

/// The Project options dialog; returns true when it closes.
pub fn options_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut OptionsDialog,
) -> bool {
    let Some(doc) = state.session().map(|s| s.doc.clone()) else {
        return true;
    };
    let groups = po::groups(&doc);
    let options = po::options(&doc);
    let sections = po::sections(&doc);
    let mut switch: Option<(ObjectId, bool)> = None;
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            let mut option_rows = |ui: &mut egui::Ui,
                                   d: &mut OptionsDialog,
                                   group: Option<ObjectId>| {
                for o in options.iter().filter(|o| o.group == group) {
                    ui.horizontal(|ui| {
                        let mut on = o.on;
                        if ui.checkbox(&mut on, "").changed() {
                            switch = Some((o.id, on));
                        }
                        row(ui, d, o.id, o.name.clone());
                    });
                    ui.indent(("section", o.id), |ui| {
                        for s in sections.iter().filter(|s| s.option == Some(o.id)) {
                            row(
                                ui,
                                d,
                                s.id,
                                format!("{} ({} {})", s.name, s.members.len(), i.tr(s.kind.name())),
                            );
                        }
                    });
                }
            };
            for g in &groups {
                row(ui, d, g.id, g.name.clone());
                ui.indent(("group", g.id), |ui| option_rows(ui, d, Some(g.id)));
            }
            option_rows(ui, d, None);
        });
    if let Some((id, on)) = switch {
        d.error = state.switch_project_option(id, on).err();
    }
    ui.separator();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Project option"));
        ui.text_edit_singleline(&mut d.new_option).labelled_by(l.id);
        let l = ui.label(i.tr("Project options group"));
        ui.text_edit_singleline(&mut d.new_group).labelled_by(l.id);
        if ui.button(i.tr("New project option")).clicked() {
            match state.create_project_option(&d.new_option, &d.new_group) {
                Ok(id) => {
                    d.selected = Some(id);
                    d.new_option.clear();
                    d.error = None;
                }
                Err(e) => d.error = Some(e),
            }
        }
    });
    let selected_section = d.selected.filter(|id| sections.iter().any(|s| s.id == *id));
    // The selected object's properties (MAC-027, MAC-028).
    if let Some(id) = d.selected
        && let Some(o) = doc.get(id)
    {
        if d.edit_for != Some(id) {
            let lang = state.source_lang();
            d.edit_for = Some(id);
            d.edit_name = o.text(po::NAME_KEY).to_string();
            d.edit_description = o
                .get(po::DESCRIPTION_KEY)
                .and_then(seized_core::value::Value::as_ml)
                .and_then(|m| m.get(&lang, &lang))
                .unwrap_or("")
                .to_string();
            d.edit_option = sections.iter().find(|s| s.id == id).and_then(|s| s.option);
        }
        ui.separator();
        egui::Grid::new("project_option_properties")
            .num_columns(2)
            .show(ui, |ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut d.edit_name).labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Description"));
                ui.text_edit_singleline(&mut d.edit_description)
                    .labelled_by(l.id);
                ui.end_row();
                if selected_section.is_some() {
                    ui.label(i.tr("Project option"));
                    let current = options
                        .iter()
                        .find(|o| Some(o.id) == d.edit_option)
                        .map(|o| o.name.clone())
                        .unwrap_or_default();
                    egui::ComboBox::from_id_salt("section_option")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for o in &options {
                                ui.selectable_value(&mut d.edit_option, Some(o.id), &o.name);
                            }
                        });
                    ui.end_row();
                }
            });
        if ui.button(i.tr("Apply")).clicked() {
            d.error = state
                .edit_project_option(id, &d.edit_name, &d.edit_description, d.edit_option)
                .err();
        }
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("New section…")).clicked() {
            match state.ask_new_section() {
                Ok(()) => {
                    // The Section dialog replaces this one.
                }
                Err(e) => d.error = Some(e),
            }
        }
        if ui
            .add_enabled(
                selected_section.is_some(),
                egui::Button::new(i.tr("Assign objects to the section")),
            )
            .clicked()
        {
            d.assigning = true;
        }
        if ui
            .add_enabled(d.selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            d.confirm_delete = true;
        }
    });
    if d.assigning
        && let Some(s) = selected_section
    {
        ui.label(i.tr("Remove the section's objects that are not selected?"));
        ui.horizontal(|ui| {
            for (label, replace) in [("Yes", true), ("No", false)] {
                if ui.button(i.tr(label)).clicked() {
                    d.error = state.assign_to_section(s, replace).err();
                    d.assigning = false;
                }
            }
        });
    }
    if d.confirm_delete
        && let Some(id) = d.selected
    {
        ui.label(i.tr("Delete it? The objects of a switched-off option are deleted with it."));
        ui.horizontal(|ui| {
            if ui.button(i.tr("Delete")).clicked() {
                d.error = state.delete_project_option(id).err();
                d.selected = None;
                d.confirm_delete = false;
            }
            if ui.button(i.tr("Cancel")).clicked() {
                d.confirm_delete = false;
            }
        });
    }
    crate::backstage::show_error(ui, &d.error);
    if matches!(state.dialog, Some(Dialog::ProjectSection(_))) {
        return true;
    }
    ui.button(i.tr("Close")).clicked()
}

/// The Section dialog; returns true when it closes.
pub fn section_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SectionDialog,
) -> bool {
    let groups: Vec<String> = state
        .session()
        .map(|s| po::groups(&s.doc).into_iter().map(|g| g.name).collect())
        .unwrap_or_default();
    egui::Grid::new("project_section")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, text) in [
                ("Project options group", &mut d.group),
                ("Group description", &mut d.group_description),
                ("Project option", &mut d.option),
                ("Option description", &mut d.option_description),
                ("Section", &mut d.name),
                ("Description", &mut d.description),
            ] {
                let l = ui.label(i.tr(label));
                ui.text_edit_singleline(text).labelled_by(l.id);
                ui.end_row();
            }
        });
    if !groups.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.weak(i.tr("Groups:"));
            for g in groups {
                if ui.small_button(&g).clicked() {
                    d.group = g;
                }
            }
        });
    }
    ui.weak(format!("{} {}", d.members.len(), i.tr("objects")));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.create_section(d) {
            Ok(_) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_geom::Point;

    fn bom_devices(s: &AppState) -> Vec<ObjectId> {
        let doc = &s.session().unwrap().doc;
        seized_core::bom::entries(doc, &s.completion(), &Default::default())
            .into_iter()
            .filter_map(|e| e.device)
            .collect()
    }

    #[test]
    fn switching_an_option_hides_its_devices_and_turns_its_peer_off() {
        // T6.11 AC (MAC-026): toggling an option hides its devices from the bill of
        // materials; switching O2 on turns O1 off. MAC-027: a typed group is created.
        // MAC-028: functions are refused for a section of pages.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let place = |s: &mut AppState, x: f64| {
            s.place_symbol(
                page,
                Point::new(x, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap()
        };
        let (k1, k2) = (place(&mut s, 60.0), place(&mut s, 160.0));
        let before = bom_devices(&s);
        assert!(before.contains(&k1) && before.contains(&k2));
        s.element_selection.page = Some(page);
        s.element_selection.ids = [k1].into_iter().collect();
        reg.execute(
            &mut s,
            "data.project_option_section",
            &mut ActionContext::new(),
        )
        .unwrap();
        let Some(Dialog::ProjectSection(mut d)) = s.dialog.take() else {
            panic!("the Section dialog opens")
        };
        assert_eq!(d.members, [k1]);
        d.group = "Voltage".into();
        d.option = "O1".into();
        d.name = "Motor".into();
        let section = s.create_section(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(po::groups(doc).len(), 1, "the typed group is created");
        let o1 = po::options(doc)[0].id;
        assert!(po::options(doc)[0].on, "the section's option is on");
        let o2 = s.create_project_option("O2", "Voltage").unwrap();
        let on = |s: &AppState, id: ObjectId| {
            po::options(&s.session().unwrap().doc)
                .iter()
                .find(|o| o.id == id)
                .unwrap()
                .on
        };
        assert!(on(&s, o2) && !on(&s, o1), "O2 on turns O1 off");
        let now = bom_devices(&s);
        assert!(!now.contains(&k1), "O1's device leaves the BOM");
        assert!(now.contains(&k2));
        // Drawing (ADR-0089): hidden, or with transparency on (MAC-029) lighter.
        let drawn = |s: &AppState, id: ObjectId| -> Vec<u8> {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| it.id == id)
                .map(|it| it.format.color)
                .collect()
        };
        assert!(
            drawn(&s, k1).is_empty(),
            "the switched-off device is not drawn"
        );
        assert!(!drawn(&s, k2).is_empty());
        s.set_setting(
            po::TRANSPARENT_SETTING,
            seized_core::value::Value::Bool(true),
        )
        .unwrap();
        let faded = drawn(&s, k1);
        assert!(
            !faded.is_empty() && faded.iter().all(|c| *c == 244),
            "{faded:?}"
        );
        assert!(drawn(&s, k2).iter().all(|c| *c != 244));
        assert!(
            !bom_devices(&s).contains(&k1),
            "transparency changes drawing only"
        );
        s.set_setting(
            po::TRANSPARENT_SETTING,
            seized_core::value::Value::Bool(false),
        )
        .unwrap();
        s.switch_project_option(o1, true).unwrap();
        assert!(on(&s, o1) && !on(&s, o2));
        assert!(bom_devices(&s).contains(&k1), "and comes back");
        // A page section refuses functions; an object section takes them.
        s.extra_selection.clear();
        s.element_selection.ids = [k2].into_iter().collect();
        s.assign_to_section(section, false).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(po::sections(doc)[0].members, [k1, k2]);
        // Properties (MAC-028): renamed and moved to O2, which goes on.
        s.edit_project_option(section, "Drives", "", Some(o2))
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(po::sections(doc)[0].name, "Drives");
        assert_eq!(po::sections(doc)[0].option, Some(o2));
        assert!(on(&s, o2) && !on(&s, o1));
        s.edit_project_option(section, "Drives", "", Some(o1))
            .unwrap();
        s.element_selection.clear();
        s.selected_page = Some(page);
        s.device_nav.selected.clear();
        let err = s.assign_to_section(section, true).unwrap_err();
        assert!(err.contains("no pages"), "{err}");
        // Searching: hidden content is found only with the location ticked (MAC-029).
        let lang = s.source_lang();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "text",
                vec![seized_core::command::Change::set(
                    k1,
                    seized_core::function::FUNCTION_TEXT_KEY,
                    seized_core::value::Value::MlText(MlText::single(lang, "Hydraulic pump")),
                )],
            )
            .unwrap();
        s.switch_project_option(o2, true).unwrap();
        let doc = &s.session().unwrap().doc;
        let dt = "Hydraulic".to_string();
        let find = |hidden: bool| {
            let scope = seized_core::find::Scope {
                hidden_options: hidden,
                ..Default::default()
            };
            seized_core::find::search(doc, &dt, false, false, &scope, &s.completion(), &[])
                .into_iter()
                .any(|h| h.id == k1)
        };
        assert!(!find(false));
        assert!(find(true));
    }
}
