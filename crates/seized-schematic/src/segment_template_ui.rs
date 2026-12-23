//! The segment template navigator (T7.32, ADR-0113; spec PRE-030…032): segment templates
//! by definition, pipe classes and substances below "Other templates", the template dialog,
//! and the template commands at segments.

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::object::{Document, ObjectId};
use seized_core::segment_template::{self as st, Kind, Template};
use seized_core::segments as sg;
use seized_core::value::Value;

use crate::picker::FileKind;
use crate::state::AppState;

/// A segment template dragged from the navigator (PRE-030).
#[derive(Debug, Clone, PartialEq)]
pub struct DraggedTemplate(pub ObjectId);

/// The navigator's state (PRE-031).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TemplateNav {
    pub selected: Vec<ObjectId>,
    pub find: String,
    /// The definition "New segment template" makes a template of.
    pub definition: String,
    pub edit: Option<TemplateDialog>,
}

/// The template dialog (PRE-031 tabs, PRE-032): its data, values edited as text.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateDialog {
    /// The template edited; none for a new one.
    pub id: Option<ObjectId>,
    pub template: Template,
    /// The values as typed, by key.
    pub values: Vec<(String, String)>,
    /// A new value row: its key.
    pub new_key: String,
    /// A new part row, `number` or `number/variant`, and a new subordinate template.
    pub new_part: String,
    pub new_child: String,
    pub error: Option<String>,
}

impl AppState {
    /// New segment template / pipe class / substance (PRE-031): the dialog on an empty one.
    pub fn new_template(&mut self, kind: Kind, definition: &str) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        if kind == Kind::Segment && sg::definition(doc, definition).is_none() {
            return Err("Choose a segment definition".into());
        }
        let base = self.i18n.tr(kind.label()).to_string();
        let template = Template {
            name: st::free_name(doc, &base),
            description: String::new(),
            kind,
            definition: if kind == Kind::Segment {
                definition.to_string()
            } else {
                String::new()
            },
            values: Default::default(),
            parts: Vec::new(),
            children: Vec::new(),
        };
        self.template_nav.edit = Some(self.template_dialog(None, template));
        Ok(())
    }

    /// The dialog on template `id`.
    pub fn edit_template(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("No such template")?;
        let t = st::read(doc, o);
        self.template_nav.edit = Some(self.template_dialog(Some(id), t));
        Ok(())
    }

    fn template_dialog(&self, id: Option<ObjectId>, template: Template) -> TemplateDialog {
        let fmt = self.display_format();
        TemplateDialog {
            id,
            values: template
                .values
                .iter()
                .map(|(k, v)| (k.clone(), v.display(&fmt)))
                .collect(),
            template,
            new_key: String::new(),
            new_part: String::new(),
            new_child: String::new(),
            error: None,
        }
    }

    /// OK in the template dialog: the typed values parsed by their segment property types.
    pub fn save_segment_template(&mut self, d: &TemplateDialog) -> Result<ObjectId, String> {
        let registry = seized_core::props::PropertyRegistry::shared();
        let lang = self.lang.clone();
        let mut t = d.template.clone();
        t.values.clear();
        for (k, text) in &d.values {
            let value = match registry.get(sg::CLASS, k) {
                Some(def) => {
                    seized_core::props::parse_value(def, text, d.template.values.get(k), &lang)
                        .map_err(|e| format!("{k}: {e}"))?
                }
                // Pipe class data and other keys of no segment property stay text.
                None => (!text.trim().is_empty()).then(|| Value::Text(text.clone())),
            };
            if let Some(v) = value {
                t.values.insert(k.clone(), v);
            }
        }
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) = match d.id {
            Some(id) => (id, st::update(doc, id, &t)?),
            None => st::create(doc, root, &t)?,
        };
        self.segment_system_step("Segment template", changes)?;
        Ok(id)
    }

    pub fn delete_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = st::delete(doc, ids)?;
        self.segment_system_step("Delete", changes)?;
        self.template_nav.selected.retain(|x| !ids.contains(x));
        Ok(())
    }

    pub fn duplicate_template(&mut self, id: ObjectId) -> Result<ObjectId, String> {
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (copy, changes) = st::duplicate(doc, root, id)?;
        self.segment_system_step("Duplicate", changes)?;
        Ok(copy)
    }

    /// Assign (PRE-031): template `template` to segment `seg`.
    pub fn assign_template(&mut self, seg: ObjectId, template: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = st::assign(doc, seg, template)?;
        self.segment_system_step("Assign segment template", changes)
    }

    /// Remove segment template (PRE-030) from those of segments `ids` that have one.
    pub fn unassign_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        self.templated_step("Remove segment template", ids, st::unassign)
    }

    /// Reset to segment template (PRE-030), those of segments `ids` that have one.
    pub fn reset_to_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        self.templated_step("Reset to segment template", ids, st::reset)
    }

    fn templated_step(
        &mut self,
        label: &str,
        ids: &[ObjectId],
        of: fn(&Document, ObjectId) -> Result<Vec<Change>, String>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for id in ids {
            if doc
                .get(*id)
                .is_some_and(|o| !o.text(st::SEGMENT_KEY).is_empty())
            {
                changes.extend(of(doc, *id)?);
            }
        }
        self.segment_system_step(label, changes)
    }

    /// Update segments (PRE-031).
    pub fn update_template_segments(&mut self, template: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = st::update_segments(doc, template)?;
        self.segment_system_step("Update segments", changes)
    }

    /// A segment dragged to the navigator (PRE-030): a new template of its data.
    pub fn template_from_segment(&mut self, seg: ObjectId) -> Result<ObjectId, String> {
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc
            .get(seg)
            .filter(|o| o.class == sg::CLASS)
            .ok_or("Select a segment")?;
        let name = st::free_name(doc, o.text(sg::DESIGNATION_KEY));
        let t = st::from_segment(doc, o, &name);
        let (id, changes) = st::create(doc, root, &t)?;
        self.segment_system_step("New segment template", changes)?;
        Ok(id)
    }

    /// A template dragged into the tree (PRE-030): a new segment below `parent`, with its
    /// subordinate segments.
    pub fn segment_from_template(
        &mut self,
        parent: ObjectId,
        template: ObjectId,
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let probe = doc.get(template).ok_or("No such template")?;
        let mut o = seized_core::object::Object::new(sg::CLASS);
        o.props.insert_raw(
            sg::DEFINITION_KEY,
            0,
            probe
                .get(sg::DEFINITION_KEY)
                .cloned()
                .unwrap_or(Value::Text(String::new())),
        );
        let designation = sg::new_counter(doc, &o);
        let (id, changes) = st::instantiate(doc, parent, template, &designation)?;
        self.segment_system_step("New segment", changes)?;
        Ok(id)
    }

    /// Export (PRE-031): templates `ids`, all without any, to an XML file asked for.
    pub fn export_segment_templates(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids: Vec<ObjectId> = if ids.is_empty() {
            st::templates(doc).into_iter().map(|o| o.id).collect()
        } else {
            ids.to_vec()
        };
        let text = seized_store::segment_xml::templates_to_xml(&st::exported(doc, &ids));
        let Some(file) =
            self.picker
                .save_file(&self.projects_dir, "segment_templates.xml", FileKind::Xml)
        else {
            return Ok(());
        };
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Import (PRE-031): the templates of an XML file asked for.
    pub fn import_segment_templates(&mut self) -> Result<(), String> {
        let Some(file) = self.picker.open_file(&self.projects_dir, FileKind::Xml) else {
            return Ok(());
        };
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let list = seized_store::segment_xml::templates_from_xml(&text)?;
        let root = self.project_root()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = st::import(doc, root, list)?;
        self.segment_system_step("Import", changes)
    }
}

/// What a click in the navigator asks for.
enum Ask {
    New(Kind),
    Edit(ObjectId),
    Duplicate(ObjectId),
    Delete(Vec<ObjectId>),
    Assign(ObjectId),
    CreateSegment(ObjectId),
    UpdateSegments(ObjectId),
    Export,
    Import,
}

/// The navigator panel (PRE-031): the tree of definitions and templates.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let Some(s) = state.session() else {
        ui.label(i.tr("No project is open."));
        return;
    };
    let doc = &s.doc;
    let edit = state.can_edit();
    let mut nav = state.template_nav.clone();
    let definitions: Vec<String> = sg::definitions(doc)
        .into_iter()
        .map(|d| d.text(sg::NAME_KEY).to_string())
        .collect();
    if !definitions.contains(&nav.definition) {
        nav.definition = definitions.first().cloned().unwrap_or_default();
    }
    let mut ask: Option<Ask> = None;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("template_definition")
            .selected_text(nav.definition.clone())
            .show_ui(ui, |ui| {
                for d in &definitions {
                    ui.selectable_value(&mut nav.definition, d.clone(), d);
                }
            });
        if ui
            .add_enabled(edit, egui::Button::new(i.tr("New segment template")))
            .clicked()
        {
            ask = Some(Ask::New(Kind::Segment));
        }
    });
    ui.horizontal(|ui| {
        if ui
            .add_enabled(edit, egui::Button::new(i.tr("New pipe class")))
            .clicked()
        {
            ask = Some(Ask::New(Kind::PipeClass));
        }
        if ui
            .add_enabled(edit, egui::Button::new(i.tr("New substance")))
            .clicked()
        {
            ask = Some(Ask::New(Kind::Substance));
        }
    });
    ui.horizontal(|ui| {
        if ui.button(i.tr("Export")).clicked() {
            ask = Some(Ask::Export);
        }
        if ui
            .add_enabled(edit, egui::Button::new(i.tr("Import")))
            .clicked()
        {
            ask = Some(Ask::Import);
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut nav.find).labelled_by(l.id);
    });
    let find = nav.find.to_lowercase();
    let segment = state.selected_segment();
    let templates: Vec<(ObjectId, Kind, String, String, String, bool)> = st::templates(doc)
        .into_iter()
        .map(|o| {
            (
                o.id,
                st::kind(o),
                o.text(st::NAME_KEY).to_string(),
                o.text(st::DESCRIPTION_KEY).to_string(),
                o.text(sg::DEFINITION_KEY).to_string(),
                !st::children_names(o).is_empty(),
            )
        })
        .filter(|(_, _, n, d, _, _)| {
            find.is_empty() || n.to_lowercase().contains(&find) || d.to_lowercase().contains(&find)
        })
        .collect();
    let row = |ui: &mut egui::Ui,
               nav: &mut TemplateNav,
               ask: &mut Option<Ask>,
               (id, kind, name, description, _, nested): &(
        ObjectId,
        Kind,
        String,
        String,
        String,
        bool,
    )| {
        let on = nav.selected.contains(id);
        let mark = if *nested { " [+]" } else { "" };
        let text = if description.is_empty() {
            format!("{name}{mark}")
        } else {
            format!("{name}{mark} - {description}")
        };
        let r = ui.selectable_label(on, text);
        if r.clicked() {
            if ui.input(|inp| inp.modifiers.command) {
                if on {
                    nav.selected.retain(|x| x != id);
                } else {
                    nav.selected.push(*id);
                }
            } else {
                nav.selected = vec![*id];
            }
        }
        if r.double_clicked() {
            *ask = Some(Ask::Edit(*id));
        }
        r.context_menu(|ui| {
            let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, a: Ask| {
                if ui
                    .add_enabled(enabled, egui::Button::new(i.tr(label)))
                    .clicked()
                {
                    *ask = Some(a);
                    ui.close();
                }
            };
            item(ui, true, "Properties", Ask::Edit(*id));
            item(ui, edit, "Duplicate", Ask::Duplicate(*id));
            let selected = if nav.selected.contains(id) {
                nav.selected.clone()
            } else {
                vec![*id]
            };
            item(ui, edit, "Delete", Ask::Delete(selected));
            if *kind == Kind::Segment {
                item(
                    ui,
                    edit && segment.is_some(),
                    "Assign to the selected segment",
                    Ask::Assign(*id),
                );
                item(
                    ui,
                    edit && segment.is_some(),
                    "New segment below the selected segment",
                    Ask::CreateSegment(*id),
                );
                item(ui, edit, "Update segments", Ask::UpdateSegments(*id));
            }
        });
    };
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.strong(i.tr("Segment templates"));
        for d in &definitions {
            let mine: Vec<_> = templates
                .iter()
                .filter(|t| t.1 == Kind::Segment && t.4 == *d)
                .collect();
            if mine.is_empty() {
                continue;
            }
            egui::CollapsingHeader::new(d.as_str())
                .id_salt(("templates", d))
                .default_open(true)
                .show(ui, |ui| {
                    for t in mine {
                        row(ui, &mut nav, &mut ask, t);
                    }
                });
        }
        egui::CollapsingHeader::new(i.tr("Other templates"))
            .id_salt("other_templates")
            .default_open(true)
            .show(ui, |ui| {
                for k in [Kind::PipeClass, Kind::Substance] {
                    ui.label(i.tr(k.label()));
                    for t in templates.iter().filter(|t| t.1 == k) {
                        row(ui, &mut nav, &mut ask, t);
                    }
                }
            });
    });
    let definition = nav.definition.clone();
    let selected = nav.selected.clone();
    state.template_nav = nav;
    let r = match ask {
        Some(Ask::New(k)) => state.new_template(k, &definition),
        Some(Ask::Edit(id)) => state.edit_template(id),
        Some(Ask::Duplicate(id)) => state.duplicate_template(id).map(|_| ()),
        Some(Ask::Delete(ids)) => state.delete_templates(&ids),
        Some(Ask::Assign(t)) => match segment {
            Some(seg) => state.assign_template(seg, t),
            None => Err("Select a segment in the pre-planning navigator".into()),
        },
        Some(Ask::CreateSegment(t)) => match segment {
            Some(seg) => state.segment_from_template(seg, t).map(|_| ()),
            None => Err("Select a segment in the pre-planning navigator".into()),
        },
        Some(Ask::UpdateSegments(t)) => state.update_template_segments(t),
        Some(Ask::Export) => state.export_segment_templates(&selected),
        Some(Ask::Import) => state.import_segment_templates(),
        None => Ok(()),
    };
    if let Err(e) = r {
        state.status = e;
    }
}

/// The template dialog (PRE-031 tabs, PRE-032).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.template_nav.edit.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut cancel) = (false, false);
    let keys: Vec<(String, String)> = seized_core::props::PropertyRegistry::shared()
        .listed(sg::CLASS)
        .filter(|p| !p.read_only && st::templatable(&p.key))
        .map(|p| (p.key.clone(), p.name.clone()))
        .collect();
    let others: Vec<String> = state
        .session()
        .map(|s| {
            st::templates(&s.doc)
                .into_iter()
                .filter(|o| st::kind(o) == Kind::Segment && o.text(st::NAME_KEY) != d.template.name)
                .map(|o| o.text(st::NAME_KEY).to_string())
                .collect()
        })
        .unwrap_or_default();
    egui::Window::new(i.tr(d.template.kind.label()))
        .id(egui::Id::unique("segment_template"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("template_head")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(i.tr("Identifying name"));
                    ui.text_edit_singleline(&mut d.template.name);
                    ui.end_row();
                    ui.label(i.tr("Description"));
                    ui.text_edit_singleline(&mut d.template.description);
                    ui.end_row();
                    if d.template.kind == Kind::Segment {
                        ui.label(i.tr("Segment definition"));
                        ui.label(&d.template.definition);
                        ui.end_row();
                    }
                });
            ui.separator();
            ui.strong(i.tr("Values"));
            if d.template.kind == Kind::PipeClass {
                for (k, label) in [
                    (st::NOMINAL_PRESSURE_KEY, "Nominal pressure level"),
                    (st::MATERIAL_KEY, "Material"),
                    (st::STANDARD_KEY, "Standard"),
                ] {
                    if !d.values.iter().any(|(x, _)| x == k) {
                        d.values.push((k.to_string(), String::new()));
                    }
                    let _ = label;
                }
            }
            let mut drop: Option<usize> = None;
            egui::Grid::new("template_values")
                .num_columns(3)
                .show(ui, |ui| {
                    for (n, (k, text)) in d.values.iter_mut().enumerate() {
                        let name = keys
                            .iter()
                            .find(|(x, _)| x == k)
                            .map(|(_, n)| n.clone())
                            .unwrap_or_else(|| pipe_class_label(k).to_string());
                        ui.label(i.tr(&name));
                        ui.text_edit_singleline(text);
                        if ui.small_button("x").clicked() {
                            drop = Some(n);
                        }
                        ui.end_row();
                    }
                });
            if let Some(n) = drop {
                d.values.remove(n);
            }
            if d.template.kind == Kind::Segment {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("template_new_key")
                        .selected_text(
                            keys.iter()
                                .find(|(k, _)| *k == d.new_key)
                                .map(|(_, n)| i.tr(n).to_string())
                                .unwrap_or_default(),
                        )
                        .show_ui(ui, |ui| {
                            for (k, n) in &keys {
                                ui.selectable_value(&mut d.new_key, k.clone(), i.tr(n));
                            }
                        });
                    if ui.button(i.tr("Add")).clicked()
                        && !d.new_key.is_empty()
                        && !d.values.iter().any(|(k, _)| *k == d.new_key)
                    {
                        d.values.push((d.new_key.clone(), String::new()));
                    }
                });
            }
            if d.template.kind != Kind::Substance {
                ui.separator();
                ui.strong(i.tr("Parts"));
                let mut drop: Option<usize> = None;
                for (n, (number, variant)) in d.template.parts.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if variant.is_empty() {
                            ui.label(number);
                        } else {
                            ui.label(format!("{number} / {variant}"));
                        }
                        if ui.small_button("x").clicked() {
                            drop = Some(n);
                        }
                    });
                }
                if let Some(n) = drop {
                    d.template.parts.remove(n);
                }
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Part number"));
                    ui.text_edit_singleline(&mut d.new_part).labelled_by(l.id);
                    if ui.button(i.tr("Add")).clicked() && !d.new_part.trim().is_empty() {
                        let (n, v) = d
                            .new_part
                            .split_once('/')
                            .map(|(n, v)| (n.trim().to_string(), v.trim().to_string()))
                            .unwrap_or_else(|| (d.new_part.trim().to_string(), String::new()));
                        d.template.parts.push((n, v));
                        d.new_part.clear();
                    }
                });
            }
            if d.template.kind == Kind::Segment {
                ui.separator();
                ui.strong(i.tr("Subordinate segment templates"));
                let mut action: Option<(usize, i32)> = None;
                for (n, c) in d.template.children.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(c);
                        if ui.small_button(i.tr("Up")).clicked() {
                            action = Some((n, -1));
                        }
                        if ui.small_button(i.tr("Down")).clicked() {
                            action = Some((n, 1));
                        }
                        if ui.small_button("x").clicked() {
                            action = Some((n, 0));
                        }
                    });
                }
                match action {
                    Some((n, 0)) => {
                        d.template.children.remove(n);
                    }
                    Some((n, -1)) if n > 0 => d.template.children.swap(n, n - 1),
                    Some((n, 1)) if n + 1 < d.template.children.len() => {
                        d.template.children.swap(n, n + 1)
                    }
                    _ => {}
                }
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("template_new_child")
                        .selected_text(d.new_child.clone())
                        .show_ui(ui, |ui| {
                            for o in &others {
                                ui.selectable_value(&mut d.new_child, o.clone(), o);
                            }
                        });
                    if ui.button(i.tr("Add")).clicked() && !d.new_child.is_empty() {
                        d.template.children.push(d.new_child.clone());
                    }
                });
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if ok {
        match state.save_segment_template(&d) {
            Ok(_) => return,
            Err(e) => d.error = Some(e),
        }
    }
    if !cancel {
        state.template_nav.edit = Some(d);
    }
}

fn pipe_class_label(key: &str) -> &str {
    match key {
        st::NOMINAL_PRESSURE_KEY => "Nominal pressure level",
        st::MATERIAL_KEY => "Material",
        st::STANDARD_KEY => "Standard",
        k => k,
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.segment_template_navigator",
            "Segment templates",
            "Open the segment template navigator: segment templates, pipe classes and substances",
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(
                &mut s.dock,
                &mut s.flyouts,
                crate::dock::Tab::SegmentTemplates,
            );
            Ok(())
        },
    );
    r.enabled_when("data.segment_template_navigator", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::segment_nav_ui::NewSegment;

    #[test]
    fn templates_from_the_app() {
        // PRE-030/031 through the app: a template from a segment, assigned to another with
        // its typed values parsed, refused deletion while used, and a nested segment made.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let doc = &s.session().unwrap().doc;
        let root = s.project.as_ref().unwrap().root;
        let ch = sg::ensure_builtin(doc, root);
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("defs", ch)
            .unwrap();
        let structure = sg::Basic::StructureSegment.builtin_name();
        let object = sg::Basic::PlanningObject.builtin_name();
        let area = s
            .create_segment(&NewSegment {
                parent: None,
                definition: structure,
                designation: "A".into(),
            })
            .unwrap();
        let m1 = s
            .create_segment(&NewSegment {
                parent: Some(area),
                definition: object.clone(),
                designation: "M1".into(),
            })
            .unwrap();
        s.new_template(Kind::Segment, &object).unwrap();
        let mut d = s.template_nav.edit.clone().unwrap();
        d.template.name = "Drive".into();
        d.values.push(("measurand".into(), "Speed".into()));
        let t = s.save_segment_template(&d).unwrap();
        s.assign_template(m1, t).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(m1).unwrap().text("measurand"), "Speed");
        assert!(s.delete_templates(&[t]).is_err(), "used");
        let copy = s.template_from_segment(m1).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            st::values(doc.get(copy).unwrap()).get("measurand"),
            Some(&Value::Text("Speed".into()))
        );
        let made = s.segment_from_template(area, t).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(made).unwrap().text(st::SEGMENT_KEY), "Drive");
        s.unassign_templates(&[m1, made]).unwrap();
        s.delete_templates(&[t]).unwrap();
    }
}
