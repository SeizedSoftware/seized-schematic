//! Placeholder objects in the editor (T6.9, ADR-0088; spec MAC-018…021): creating one from
//! the selected objects, its Placeholder object tab (Assignment: the associated objects'
//! properties bound to expressions; Values: variables and value sets), Assign value set, and
//! the commands Select associated objects, Assign objects to placeholder object and Assign
//! all the objects of the macro.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::command::Change;
use seized_core::macro_box as mb;
use seized_core::object::{Object, ObjectId};
use seized_core::placeholder::{self as ph, Data, ValueSet, Variable};
use seized_core::props::PropertyRegistry;
use seized_core::value::{MlText, Value};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The sub-tabs of the Placeholder object tab (MAC-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaceholderTab {
    #[default]
    Assignment,
    Values,
    /// DEV-053, ADR-0103.
    Display,
    /// MAC-022.
    Settings,
}

/// The Placeholder object tab of one placeholder (MAC-018, MAC-019).
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceholderDialog {
    pub id: ObjectId,
    pub tab: PlaceholderTab,
    pub name: String,
    pub description: String,
    pub data: Data,
    /// The property chosen to add to an object, by object.
    pub adding: BTreeMap<ObjectId, String>,
    /// Hide objects without selected properties (not kept).
    pub hide_unbound: bool,
    pub new_variable: String,
    /// The value set Read in current values and Assign value set act on.
    pub set: String,
    /// The Settings tab (MAC-022).
    pub use_in_generation: bool,
    pub remove_after_generation: bool,
    pub in_pre_planning: bool,
    /// The Display tab (DEV-053, ADR-0103).
    pub display: crate::arrangement_ui::Display,
    pub error: Option<String>,
}

/// Assign value set (MAC-021) for one placeholder or every placeholder of one name
/// (MAC-023).
#[derive(Debug, Clone, PartialEq)]
pub struct AssignSetDialog {
    pub placeholders: Vec<ObjectId>,
    pub filter: String,
    pub set: String,
    /// The values as shown, edited where modifiable.
    pub values: BTreeMap<String, String>,
    /// Properties left alone: those a part's parts data just filled (ADR-0088).
    pub skip: Vec<(ObjectId, String, u16)>,
    pub error: Option<String>,
}

impl AppState {
    /// The placeholder objects of the open project that are not in `before`: those a macro
    /// placed since then brought.
    pub(crate) fn new_placeholders(
        &self,
        before: &std::collections::HashSet<ObjectId>,
    ) -> Vec<ObjectId> {
        self.session()
            .map(|s| {
                s.doc
                    .of_class(ph::CLASS)
                    .filter(|p| !before.contains(&p.id))
                    .map(|p| p.id)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `values` (by variable name) written through the placeholders among `objects`, as one
    /// step `what` (PLC-051, ADR-0175). MAC-022: a placeholder switched off for generation is
    /// left as it is; one to be removed after generation goes once its values are in. One
    /// named `#<Name>` takes the value set that value Name chooses, and loses the marks of
    /// its name (ECM-043).
    pub(crate) fn fill_placeholders(
        &mut self,
        objects: &[ObjectId],
        values: &std::collections::HashMap<String, String>,
        what: &str,
    ) -> Result<(), String> {
        let lang = self.source_lang();
        let changes = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let mut out = Vec::new();
            for p in objects
                .iter()
                .filter_map(|id| doc.get(*id))
                .filter(|p| ph::is(p) && ph::used_in_generation(p))
            {
                let set = seized_core::config_macro::value_set_parameter(p)
                    .and_then(|n| values.get(n).map(|v| (n, v)));
                if let Some((name, set)) = set {
                    out.extend(ph::assign(
                        doc,
                        p,
                        set,
                        seized_core::props::PropertyRegistry::shared(),
                        &lang,
                        &[],
                    )?);
                    out.push(seized_core::command::Change::set(
                        p.id,
                        ph::NAME_KEY,
                        seized_core::value::Value::Text(name.to_string()),
                    ));
                } else if !values.is_empty() {
                    out.extend(ph::assign_values(
                        doc,
                        p,
                        values,
                        seized_core::props::PropertyRegistry::shared(),
                        &lang,
                    )?);
                }
                if ph::removed_after_generation(p) {
                    out.push(seized_core::command::Change::Remove(p.id));
                }
            }
            out
        };
        if changes.is_empty() {
            return Ok(());
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(what, changes).map_err(|e| e.to_string())
    }

    /// The selected placeholder objects on the page shown.
    fn selected_placeholders(&self) -> Vec<ObjectId> {
        self.element_selection
            .page
            .map(|p| self.selected_elements(p))
            .unwrap_or_default()
            .into_iter()
            .filter(ph::is)
            .map(|o| o.id)
            .collect()
    }

    pub fn has_selected_placeholder(&self) -> bool {
        !self.selected_placeholders().is_empty()
    }

    /// Placeholder object (MAC-018): a new one for the selected objects, its anchor at the
    /// upper left of their area; its tab opens.
    pub fn create_placeholder(&mut self) -> Result<ObjectId, String> {
        let page = self
            .element_selection
            .page
            .ok_or("Select the objects first")?;
        let elements = self.selected_elements(page);
        if elements.is_empty() {
            return Err("Select the objects first".into());
        }
        let bounds = elements
            .iter()
            .filter_map(seized_core::graphics::shape_of)
            .map(seized_geom::Shape::bounds)
            .reduce(|a, b| a.union(b))
            .ok_or("The selection has no extent")?;
        let data = Data {
            objects: elements.iter().map(|o| o.id).collect(),
            ..Default::default()
        };
        let at = seized_geom::Point::new(bounds.min.x, bounds.max.y);
        let (id, c) = ph::new(page, at, self.i18n.tr("Placeholder"), &data);
        let label = self.i18n.tr("Placeholder object").to_string();
        self.commit_on_page(page, label, vec![c])?;
        self.open_placeholder(id);
        Ok(id)
    }

    /// A new placeholder object for items `ids` of layout space `space` and for the layout
    /// space itself, whose properties can be variable too (P3D-044); its tab opens.
    pub fn create_placeholder_3d(
        &mut self,
        space: ObjectId,
        ids: &[ObjectId],
    ) -> Result<ObjectId, String> {
        let data = Data {
            objects: std::iter::once(space).chain(ids.iter().copied()).collect(),
            ..Default::default()
        };
        let at = seized_geom::Point::new(0.0, 0.0);
        let (id, c) = ph::new(space, at, self.i18n.tr("Placeholder"), &data);
        self.commit_3d("Placeholder object", vec![c])?;
        self.open_placeholder(id);
        Ok(id)
    }

    /// Opens the Placeholder object tab of `id`.
    pub fn open_placeholder(&mut self, id: ObjectId) {
        let lang = self.source_lang();
        let Some(o) = self
            .session()
            .and_then(|s| s.doc.get(id))
            .filter(|o| ph::is(o))
        else {
            return;
        };
        let data = Data::of(o);
        let display = self.placeholder_display(o).expect("a project is open");
        self.dialog = Some(Dialog::Placeholder(PlaceholderDialog {
            id,
            tab: PlaceholderTab::Assignment,
            name: o.text(ph::NAME_KEY).to_string(),
            description: o
                .get(ph::DESCRIPTION_KEY)
                .and_then(Value::as_ml)
                .and_then(|m| m.get(&lang, &lang))
                .unwrap_or("")
                .to_string(),
            set: data
                .sets
                .first()
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            data,
            adding: BTreeMap::new(),
            hide_unbound: false,
            new_variable: String::new(),
            use_in_generation: ph::used_in_generation(o),
            remove_after_generation: ph::removed_after_generation(o),
            in_pre_planning: ph::in_pre_planning(o),
            display,
            error: None,
        }));
    }

    /// Applies the Placeholder object tab, one step.
    pub fn apply_placeholder_object(&mut self, d: &PlaceholderDialog) -> Result<(), String> {
        let lang = self.source_lang();
        let page = self
            .session()
            .and_then(|s| s.doc.get(d.id))
            .and_then(|o| o.parent)
            .ok_or("the placeholder object no longer exists")?;
        if d.name.trim().is_empty() {
            return Err("A placeholder object needs a name".into());
        }
        let mut description = MlText::default();
        if !d.description.trim().is_empty() {
            description.set(lang, d.description.trim());
        }
        let changes = vec![
            Change::set(d.id, ph::NAME_KEY, Value::Text(d.name.trim().to_string())),
            Change::SetProp {
                id: d.id,
                key: ph::DESCRIPTION_KEY.into(),
                slot: 0,
                value: (!description.is_empty()).then_some(Value::MlText(description)),
            },
            d.data.store(d.id),
            Change::set(
                d.id,
                ph::USE_IN_GENERATION_KEY,
                Value::Bool(d.use_in_generation),
            ),
            Change::set(
                d.id,
                ph::REMOVE_AFTER_GENERATION_KEY,
                Value::Bool(d.use_in_generation && d.remove_after_generation),
            ),
            Change::set(
                d.id,
                ph::IN_PRE_PLANNING_KEY,
                Value::Bool(d.in_pre_planning),
            ),
        ];
        let mut changes = changes;
        if let Some(o) = self.session().and_then(|s| s.doc.get(d.id)) {
            changes.extend(d.display.changes(o));
        }
        let label = self.i18n.tr("Placeholder object").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Assign value set (MAC-021) for `placeholders`: the dialog on the first's set last
    /// assigned (else its first set).
    pub fn ask_assign_value_set(&mut self, placeholders: Vec<ObjectId>) -> Result<(), String> {
        let first = placeholders
            .first()
            .copied()
            .ok_or("Select a placeholder object")?;
        let o = self
            .session()
            .and_then(|s| s.doc.get(first))
            .ok_or("the placeholder object no longer exists")?;
        let data = Data::of(o);
        let set = Some(o.text(ph::LAST_SET_KEY).to_string())
            .filter(|n| data.set(n).is_some())
            .or_else(|| data.sets.first().map(|s| s.name.clone()))
            .ok_or("The placeholder object has no value set")?;
        let values = data.set(&set).map(|s| s.values.clone()).unwrap_or_default();
        self.dialog = Some(Dialog::AssignValueSet(AssignSetDialog {
            placeholders,
            filter: String::new(),
            set,
            values,
            skip: Vec::new(),
            error: None,
        }));
        Ok(())
    }

    /// Assigns value set `set` (MAC-021) to `placeholders` in one step: those that hold it.
    /// `values` that differ from the set's make a user-defined set on each placeholder,
    /// which is assigned instead; when they do not, a user-defined set of it goes.
    /// `skip` names properties left alone (ADR-0088: parts data win). Returns how many
    /// placeholders were assigned.
    pub fn assign_value_set(
        &mut self,
        placeholders: &[ObjectId],
        set: &str,
        values: Option<&BTreeMap<String, String>>,
        skip: &[(ObjectId, String, u16)],
    ) -> Result<usize, String> {
        let lang = self.source_lang();
        let mut changes = Vec::new();
        let mut n = 0;
        let mut page = None;
        {
            let doc = &self.session().ok_or("no project is open")?.doc;
            for id in placeholders {
                let Some(o) = doc.get(*id).filter(|o| ph::is(o)) else {
                    continue;
                };
                let mut data = Data::of(o);
                let Some(original) = data.set(set).cloned() else {
                    continue;
                };
                page = page.or(o.parent);
                let edited = values.filter(|v| **v != original.values);
                let name = match edited {
                    Some(v) => data.user_defined(set, v.clone()),
                    None => {
                        data.discard_user_defined(set);
                        set.to_string()
                    }
                };
                // The set to assign as it will be stored.
                let mut stored = o.clone();
                stored
                    .props
                    .insert_raw(ph::DATA_KEY, 0, Value::Text(data.to_text()));
                changes.push(data.store(*id));
                changes.extend(ph::assign(
                    doc,
                    &stored,
                    &name,
                    PropertyRegistry::shared(),
                    &lang,
                    skip,
                )?);
                n += 1;
            }
        }
        let page = page.ok_or("No placeholder object holds this value set")?;
        let label = self.i18n.tr("Assign value set").to_string();
        self.commit_on_page(page, label, changes)?;
        Ok(n)
    }

    /// Select associated objects (MAC-020): the selected placeholders' objects join the
    /// selection.
    pub fn select_placeholder_objects(&mut self) -> Result<usize, String> {
        let ids = self.selected_placeholders();
        if ids.is_empty() {
            return Err("Select a placeholder object".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut found: Vec<ObjectId> = Vec::new();
        for o in ids.iter().filter_map(|id| doc.get(*id)) {
            found.extend(
                Data::of(o)
                    .objects
                    .into_iter()
                    .filter(|x| doc.get(*x).is_some()),
            );
        }
        let n = found.len();
        self.element_selection.ids.extend(found);
        Ok(n)
    }

    /// Assign objects to placeholder object (MAC-020): the other selected objects join the
    /// one selected placeholder's.
    pub fn assign_to_placeholder(&mut self) -> Result<(), String> {
        let [p] = self.selected_placeholders()[..] else {
            return Err("Select one placeholder object and the objects to assign".into());
        };
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let others: Vec<ObjectId> = self
            .selected_elements(page)
            .into_iter()
            .map(|o| o.id)
            .filter(|id| *id != p)
            .collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut data = Data::of(doc.get(p).ok_or("the placeholder object is gone")?);
        data.add_objects(&others);
        let label = self
            .i18n
            .tr("Assign objects to placeholder object")
            .to_string();
        self.commit_on_page(page, label, vec![data.store(p)])
    }

    /// Assign all the objects of the macro to the placeholder object (MAC-020, macro
    /// projects): everything of the defining box it lies in, or of its page macro's pages.
    pub fn assign_macro_to_placeholder(&mut self) -> Result<usize, String> {
        let [p] = self.selected_placeholders()[..] else {
            return Err("Select one placeholder object".into());
        };
        let (page, changes, n) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let o = doc.get(p).ok_or("the placeholder object is gone")?;
            let page = o.parent.ok_or("the placeholder object is on no page")?;
            let boxes: Vec<&Object> = mb::on_page(doc, page)
                .into_iter()
                .filter(|b| mb::usage(b) == mb::Usage::Defining && mb::members(doc, b).contains(&p))
                .collect();
            let objects: Vec<ObjectId> = if let Some(b) = boxes.first() {
                let mut v = mb::members(doc, b);
                v.retain(|x| *x != p);
                v
            } else {
                let name = doc
                    .get(page)
                    .map(|pg| {
                        pg.text(seized_core::macros::PAGE_MACRO_NAME_KEY)
                            .trim()
                            .to_string()
                    })
                    .unwrap_or_default();
                if name.is_empty() {
                    return Err(
                        "The placeholder object lies in no defining macro box or page macro".into(),
                    );
                }
                doc.iter()
                    .filter(|pg| {
                        pg.class == seized_core::props::class::PAGE
                            && pg.text(seized_core::macros::PAGE_MACRO_NAME_KEY).trim() == name
                    })
                    .flat_map(|pg| doc.children(pg.id))
                    .filter(|x| seized_core::graphics::is_element(x) && x.id != p)
                    .map(|x| x.id)
                    .collect()
            };
            let mut data = Data::of(o);
            let before = data.objects.len();
            data.add_objects(&objects);
            let n = data.objects.len() - before;
            (page, vec![data.store(p)], n)
        };
        let label = self
            .i18n
            .tr("Assign all the objects of the macro")
            .to_string();
        self.commit_on_page(page, label, changes)?;
        Ok(n)
    }
}

/// How the Assignment tab names an object.
fn object_label(doc: &seized_core::object::Document, o: &Object, i: &I18n) -> String {
    match seized_core::function::Function::of(o) {
        Some(f) => {
            let def = f.definition().map_or(f.definition_key(), |d| d.name());
            let dt = o.text(seized_core::identifier::Block::Device.key());
            if dt.is_empty() {
                def.to_string()
            } else {
                format!("-{dt}  {def}")
            }
        }
        None if o.class == seized_core::props::class::PAGE => {
            format!("{} {}", i.tr("Page"), o.text("page_name"))
        }
        None if o.class == seized_core::props::class::PROJECT => i.tr("Project").to_string(),
        None => i.tr(seized_core::graphics::kind_name(o)).to_string(),
    }
    .to_string()
        + if doc.get(o.id).is_some() { "" } else { " ?" }
}

/// The Placeholder object tab; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PlaceholderDialog,
) -> bool {
    egui::Grid::new("placeholder_header")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Description"));
            ui.text_edit_singleline(&mut d.description)
                .labelled_by(l.id);
            ui.end_row();
        });
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.tab, PlaceholderTab::Assignment, i.tr("Assignment"));
        ui.selectable_value(&mut d.tab, PlaceholderTab::Values, i.tr("Values"));
        ui.selectable_value(&mut d.tab, PlaceholderTab::Display, i.tr("Display"));
        ui.selectable_value(&mut d.tab, PlaceholderTab::Settings, i.tr("Settings"));
    });
    ui.separator();
    match d.tab {
        PlaceholderTab::Assignment => assignment_tab(state, ui, i, d),
        PlaceholderTab::Values => values_tab(state, ui, i, d),
        PlaceholderTab::Display => {
            let lang = state.lang.clone();
            if let Some(crate::arrangement_ui::Request::Save(name, default)) =
                crate::arrangement_ui::tab_ui(
                    ui,
                    i,
                    &lang,
                    &state.translation_languages(),
                    &mut d.display,
                    0,
                )
                && let Err(e) = state.save_named_arrangement(&mut d.display, &name, default)
            {
                d.error = Some(e);
            }
        }
        PlaceholderTab::Settings => {
            // MAC-022: what generation modules and the pre-planning do with it.
            ui.checkbox(
                &mut d.use_in_generation,
                i.tr("Use placeholder object in generation modules"),
            );
            ui.add_enabled(
                d.use_in_generation,
                egui::Checkbox::new(
                    &mut d.remove_after_generation,
                    i.tr("Remove placeholder object after generation"),
                ),
            );
            ui.checkbox(
                &mut d.in_pre_planning,
                i.tr("Consider placeholder object in the pre-planning"),
            );
        }
    }
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_placeholder_object(d) {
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

/// The Assignment tab (MAC-019): each associated object with its bound properties, the
/// current value and the expression; New adds a property, Delete object drops one.
fn assignment_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PlaceholderDialog) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let reg = PropertyRegistry::shared();
    let fmt = state.display_format();
    ui.checkbox(
        &mut d.hide_unbound,
        i.tr("Hide objects without selected properties"),
    );
    let mut remove = None;
    let mut error = None;
    egui::ScrollArea::vertical()
        .max_height(380.0)
        .show(ui, |ui| {
            for oid in d.data.objects.clone() {
                let bound: Vec<(String, u16, String)> = d
                    .data
                    .assignments
                    .iter()
                    .filter(|a| a.object == oid)
                    .map(|a| (a.key.clone(), a.slot, a.expression.clone()))
                    .collect();
                if d.hide_unbound && bound.is_empty() {
                    continue;
                }
                let Some(o) = doc.get(oid) else { continue };
                egui::CollapsingHeader::new(object_label(doc, o, i))
                    .id_salt(("placeholder_object", oid))
                    .default_open(true)
                    .show(ui, |ui| {
                        egui::Grid::new(("placeholder_rows", oid))
                            .num_columns(3)
                            .striped(true)
                            .show(ui, |ui| {
                                ui.strong(i.tr("Property"));
                                ui.strong(i.tr("Current value"));
                                ui.strong(i.tr("Variable"));
                                ui.end_row();
                                for (key, slot, expr) in bound {
                                    let name = reg
                                        .get(&o.class, &key)
                                        .map_or(key.as_str(), |x| x.name.as_str());
                                    ui.label(i.tr(name));
                                    ui.label(
                                        o.props
                                            .get(&key, slot)
                                            .map(|v| v.display(&fmt))
                                            .unwrap_or_default(),
                                    );
                                    let mut text = expr.clone();
                                    let r = ui.text_edit_singleline(&mut text);
                                    if r.changed() || r.lost_focus() {
                                        // Kept as typed; checked when it is complete (lost focus).
                                        if let Some(a) = d.data.assignments.iter_mut().find(|a| {
                                            a.object == oid && a.key == key && a.slot == slot
                                        }) {
                                            a.expression = text.clone();
                                        }
                                        if r.lost_focus()
                                            && let Err(e) = d.data.bind(oid, &key, slot, &text)
                                        {
                                            error = Some(e);
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                        ui.horizontal(|ui| {
                            let options = crate::parts_data_ui::assignable(reg, o, "");
                            let chosen = d.adding.entry(oid).or_default();
                            egui::ComboBox::from_id_salt(("placeholder_add", oid))
                                .selected_text(
                                    reg.get(&o.class, chosen)
                                        .map_or(String::new(), |x| i.tr(&x.name).to_string()),
                                )
                                .show_ui(ui, |ui| {
                                    for p in &options {
                                        ui.selectable_value(chosen, p.key.clone(), i.tr(&p.name));
                                    }
                                });
                            if ui
                                .add_enabled(!chosen.is_empty(), egui::Button::new(i.tr("New")))
                                .clicked()
                            {
                                let key = std::mem::take(chosen);
                                let current = o
                                    .props
                                    .get(&key, 0)
                                    .map(|v| v.display(&fmt))
                                    .unwrap_or_default()
                                    .replace('<', "<<")
                                    .replace('>', ">>");
                                if let Err(e) = d.data.bind(oid, &key, 0, &current) {
                                    error = Some(e);
                                } else if current.is_empty() {
                                    // An empty value binds nothing yet: a row to type into.
                                    d.data
                                        .assignments
                                        .push(seized_core::placeholder::Assignment {
                                            object: oid,
                                            key,
                                            slot: 0,
                                            expression: String::new(),
                                        });
                                }
                            }
                            if ui.small_button(i.tr("Delete object")).clicked() {
                                remove = Some(oid);
                            }
                        });
                    });
            }
        });
    if let Some(oid) = remove {
        d.data.remove_object(oid);
    }
    if error.is_some() {
        d.error = error;
    }
}

/// The Values tab (MAC-019): variables by value set, modifiable flags; New variable, New
/// value set, Delete unused variables, Read in current values, Assign value set.
fn values_tab(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PlaceholderDialog) {
    egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
        egui::Grid::new("placeholder_values")
            .striped(true)
            .show(ui, |ui| {
                ui.strong(i.tr("Variable"));
                for s in &mut d.data.sets {
                    ui.text_edit_singleline(&mut s.name);
                }
                ui.strong(i.tr("Modifiable"));
                ui.end_row();
                let names: Vec<String> = d.data.variables.iter().map(|v| v.name.clone()).collect();
                for (k, name) in names.iter().enumerate() {
                    ui.label(name);
                    for s in &mut d.data.sets {
                        ui.text_edit_singleline(s.values.entry(name.clone()).or_default());
                    }
                    ui.checkbox(&mut d.data.variables[k].modifiable, "");
                    ui.end_row();
                }
            });
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("New variable"));
        ui.text_edit_singleline(&mut d.new_variable)
            .labelled_by(l.id);
        let name = d.new_variable.trim().to_string();
        if ui
            .add_enabled(
                ph::valid_name(&name),
                egui::Button::new(i.tr("New variable")),
            )
            .clicked()
            && !d.data.variables.iter().any(|v| v.name == name)
        {
            d.data.variables.push(Variable {
                name,
                modifiable: false,
            });
            d.new_variable.clear();
        }
    });
    ui.horizontal(|ui| {
        if ui.button(i.tr("New value set")).clicked() {
            let n = d.data.sets.len() + 1;
            d.data.sets.push(ValueSet {
                name: n.to_string(),
                values: Default::default(),
            });
        }
        if ui.button(i.tr("Delete unused variables")).clicked() {
            d.data.delete_unused();
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Value set"));
        egui::ComboBox::from_id_salt("placeholder_set")
            .selected_text(d.set.clone())
            .show_ui(ui, |ui| {
                for s in &d.data.sets {
                    ui.selectable_value(&mut d.set, s.name.clone(), s.name.clone());
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .add_enabled(
                !d.set.is_empty(),
                egui::Button::new(i.tr("Delete value set")),
            )
            .clicked()
        {
            let gone = std::mem::take(&mut d.set);
            d.data.sets.retain(|s| s.name != gone);
        }
        if ui.button(i.tr("Read in current values")).clicked() {
            let lang = state.source_lang();
            if let Some(doc) = state.session().map(|s| &s.doc) {
                let set = if d.set.is_empty() {
                    (d.data.sets.len() + 1).to_string()
                } else {
                    d.set.clone()
                };
                d.data.read_in(doc, &set, &lang);
                d.set = set;
            }
        }
        if ui
            .add_enabled(
                !d.set.is_empty(),
                egui::Button::new(i.tr("Assign value set")),
            )
            .clicked()
        {
            d.error = state
                .apply_placeholder_object(d)
                .and_then(|_| state.assign_value_set(&[d.id], &d.set, None, &[]))
                .err();
        }
    });
}

/// Assign value set (MAC-021); true when it closes. Closing it after a page macro's pages
/// were pasted continues with the next page macro waiting (MAC-024).
pub fn assign_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut AssignSetDialog,
) -> bool {
    let closed = assign_dialog(state, ui, i, d);
    if closed && std::mem::take(&mut state.page_macro_value_sets_pending) {
        // Not while this dialog is still the one shown.
        if let Err(e) = state.next_page_macro() {
            state.status = e;
        }
    }
    closed
}

fn assign_dialog(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut AssignSetDialog,
) -> bool {
    let Some(data) = d
        .placeholders
        .first()
        .and_then(|id| state.session().and_then(|s| s.doc.get(*id)))
        .map(Data::of)
    else {
        return true;
    };
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Filter"));
        ui.text_edit_singleline(&mut d.filter).labelled_by(l.id);
        if ui
            .small_button("×")
            .on_hover_text(i.tr("Clear the filter"))
            .clicked()
        {
            d.filter.clear();
        }
    });
    let filter = d.filter.to_lowercase();
    let sets: Vec<&ValueSet> = data
        .sets
        .iter()
        .filter(|s| !s.name.starts_with(ph::USER_DEFINED))
        .filter(|s| {
            filter.is_empty()
                || s.name.to_lowercase().contains(&filter)
                || s.values
                    .values()
                    .any(|v| v.to_lowercase().contains(&filter))
        })
        .collect();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Value set"));
        let before = d.set.clone();
        egui::ComboBox::from_id_salt("assign_value_set")
            .selected_text(d.set.clone())
            .show_ui(ui, |ui| {
                for s in &sets {
                    ui.selectable_value(&mut d.set, s.name.clone(), s.name.clone());
                }
            })
            .response
            .labelled_by(l.id);
        if d.set != before {
            d.values = data
                .set(&d.set)
                .map(|s| s.values.clone())
                .unwrap_or_default();
        }
    });
    egui::Grid::new("assign_value_rows")
        .striped(true)
        .show(ui, |ui| {
            ui.strong("#");
            ui.strong(i.tr("Variable"));
            ui.strong(i.tr("Value"));
            ui.end_row();
            for (n, v) in data.variables.iter().enumerate() {
                ui.label((n + 1).to_string());
                ui.label(&v.name);
                let value = d.values.entry(v.name.clone()).or_default();
                ui.add_enabled(v.modifiable, egui::TextEdit::singleline(value));
                ui.end_row();
            }
        });
    if data.set(&d.set).is_some_and(|s| {
        data.variables.iter().any(|v| {
            s.values.get(&v.name).map_or("", String::as_str)
                != d.values.get(&v.name).map_or("", String::as_str)
        })
    }) {
        ui.weak(format!(
            "{} {} {}",
            i.tr("Saved as"),
            ph::USER_DEFINED,
            d.set
        ));
    }
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Assign") {
        Some(true) => {
            let original = data
                .set(&d.set)
                .map(|s| s.values.clone())
                .unwrap_or_default();
            // Only what differs makes a user-defined set; empty unset values are equal.
            let differs = data.variables.iter().any(|v| {
                original.get(&v.name).map_or("", String::as_str)
                    != d.values.get(&v.name).map_or("", String::as_str)
            });
            let values = differs.then(|| d.values.clone());
            let skip = d.skip.clone();
            match state.assign_value_set(
                &d.placeholders.clone(),
                &d.set.clone(),
                values.as_ref(),
                &skip,
            ) {
                Ok(_) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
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
    use seized_core::value::Lang;
    use seized_geom::Point;

    fn function_text(s: &AppState, id: ObjectId) -> String {
        s.session()
            .unwrap()
            .doc
            .get(id)
            .and_then(|o| o.get(seized_core::function::FUNCTION_TEXT_KEY))
            .and_then(Value::as_ml)
            .and_then(|m| m.get_exact(&Lang::new("en")))
            .unwrap_or("")
            .to_string()
    }

    #[test]
    fn a_placeholder_binds_assigns_and_travels_in_a_macro() {
        // MAC-018: a placeholder made from the selection, its variable bound to a text and
        // two value sets; MAC-021: assigning fills the text, editing a modifiable value makes
        // a user-defined set that reselecting the original removes; ADR-0088: in a macro the
        // placeholder binds the inserted copy.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let k = s
            .place_symbol(
                page,
                Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [k].into_iter().collect();
        reg.execute(&mut s, "insert.placeholder", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::Placeholder(mut d)) = s.dialog.take() else {
            panic!("the Placeholder object tab opens")
        };
        assert_eq!(d.data.objects, [k]);
        d.name = "Motor".into();
        d.data
            .bind(k, seized_core::function::FUNCTION_TEXT_KEY, 0, "<Power> kW")
            .unwrap();
        d.data.variables[0].modifiable = true;
        for (name, v) in [("5.5 kW", "5.5"), ("11 kW", "11")] {
            d.data.sets.push(ValueSet {
                name: name.into(),
                values: [("Power".to_string(), v.to_string())].into(),
            });
        }
        s.apply_placeholder_object(&d).unwrap();
        let p = d.id;
        s.element_selection.ids = [p].into_iter().collect();
        reg.execute(
            &mut s,
            "edit.placeholder_assign_set",
            &mut ActionContext::new(),
        )
        .unwrap();
        let Some(Dialog::AssignValueSet(mut a)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(a.set, "5.5 kW");
        assert_eq!(
            s.assign_value_set(&a.placeholders, &a.set, None, &[])
                .unwrap(),
            1
        );
        assert_eq!(function_text(&s, k), "5.5 kW");
        // Edited: a user-defined set, assigned; the original again: it goes.
        a.values.insert("Power".into(), "7.5".into());
        s.assign_value_set(&[p], "5.5 kW", Some(&a.values), &[])
            .unwrap();
        assert_eq!(function_text(&s, k), "7.5 kW");
        let data = |s: &AppState| Data::of(s.session().unwrap().doc.get(p).unwrap());
        assert!(data(&s).set("user-defined 5.5 kW").is_some());
        s.assign_value_set(&[p], "5.5 kW", None, &[]).unwrap();
        assert!(data(&s).set("user-defined 5.5 kW").is_none());
        // Select associated objects.
        s.element_selection.ids = [p].into_iter().collect();
        reg.execute(&mut s, "edit.placeholder_select", &mut ActionContext::new())
            .unwrap();
        assert!(s.element_selection.ids.contains(&k));
        // Saved in a macro and inserted: the copy binds the copied coil.
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(mut m)) = s.dialog.take() else {
            panic!()
        };
        m.name = "Motor".into();
        m.dir = tmp.path().join("macros").display().to_string();
        s.save_macro(&m, false).unwrap();
        let other = s
            .create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(other);
        s.insert_macro(&tmp.path().join("macros").join("Motor.sschwm"), 'A')
            .unwrap();
        s.pick_point(other, Point::new(100.0, 100.0), false)
            .unwrap();
        s.inserting = None;
        s.tools.cancel();
        // T6.9 AC, MAC-024: inserting the macro offers its value sets.
        let Some(Dialog::AssignValueSet(offered)) = s.dialog.take() else {
            panic!("the value set dialog opens on insertion")
        };
        assert_eq!(offered.placeholders.len(), 1);
        let (copy_p, copy_k) = {
            let doc = &s.session().unwrap().doc;
            let cp = doc.children(other).find(|o| ph::is(o)).unwrap().id;
            let ck = doc
                .children(other)
                .find(|o| o.class == seized_core::function::CLASS)
                .unwrap()
                .id;
            (cp, ck)
        };
        assert_eq!(data(&s).objects, [k], "the original keeps its own");
        let copied = Data::of(s.session().unwrap().doc.get(copy_p).unwrap());
        assert_eq!(copied.objects, [copy_k]);
        s.assign_value_set(&[copy_p], "11 kW", None, &[]).unwrap();
        assert_eq!(function_text(&s, copy_k), "11 kW");
        assert_eq!(function_text(&s, k), "5.5 kW", "the original untouched");
        // MAC-010 "Assign value sets again": an updated macro's placeholder gets the set its
        // predecessor had, and the bound property its value.
        s.macro_update_schemes
            .create(
                "Again",
                "",
                seized_core::scheme::SchemeOrigin::User,
                seized_core::macros::UpdateOptions {
                    reassign_sets: true,
                    ..Default::default()
                }
                .to_values(),
            )
            .unwrap();
        s.set_setting(
            crate::macro_ui::MACRO_UPDATE_SCHEME_SETTING,
            Value::Text("Again".into()),
        )
        .unwrap();
        s.replace_placed_macro(copy_k, None).unwrap();
        let (copy_p, copy_k) = {
            let doc = &s.session().unwrap().doc;
            let cp = doc.children(other).find(|o| ph::is(o)).unwrap();
            let ck = doc
                .children(other)
                .find(|o| o.class == seized_core::function::CLASS)
                .unwrap()
                .id;
            assert_eq!(cp.text(ph::LAST_SET_KEY), "11 kW");
            (cp.id, ck)
        };
        assert_eq!(
            Data::of(s.session().unwrap().doc.get(copy_p).unwrap()).objects,
            [copy_k]
        );
        assert_eq!(function_text(&s, copy_k), "11 kW");
        // With the window macro option off, no dialog.
        s.set_setting(mb::VALUE_SETS_WINDOW_SETTING, Value::Bool(false))
            .unwrap();
        s.insert_macro(&tmp.path().join("macros").join("Motor.sschwm"), 'A')
            .unwrap();
        s.pick_point(other, Point::new(200.0, 100.0), false)
            .unwrap();
        s.inserting = None;
        s.tools.cancel();
        assert!(s.dialog.is_none());
        // MAC-024 AC: a page macro with value sets offers them, unless its option is off.
        s.extra_selection.clear();
        s.selected_page = Some(page);
        s.ask_save_page_macro().unwrap();
        let Some(Dialog::SaveMacro(mut pm)) = s.dialog.take() else {
            panic!()
        };
        pm.name = "MotorPage".into();
        pm.dir = tmp.path().join("macros").display().to_string();
        s.save_macro(&pm, false).unwrap();
        let file = tmp.path().join("macros").join("MotorPage.sschpm");
        for (on, page_name) in [(true, "8"), (false, "9")] {
            s.set_setting(mb::VALUE_SETS_PAGE_SETTING, Value::Bool(on))
                .unwrap();
            s.insert_page_macros(vec![file.clone()]).unwrap();
            let Some(Dialog::PastePages(mut d)) = s.dialog.take() else {
                panic!()
            };
            d.rows[0].name = page_name.into();
            s.paste_pages(&d).unwrap();
            assert_eq!(
                matches!(s.dialog, Some(Dialog::AssignValueSet(_))),
                on,
                "page macro option {on}"
            );
            s.dialog = None;
            s.page_macro_value_sets_pending = false;
        }
    }

    #[test]
    fn a_placeholder_shows_its_properties_by_arrangement() {
        // DEV-053 (ADR-0103): a placeholder object's Display tab places its properties; an
        // arrangement saved as default is what the next placeholder shows. Without one, the
        // name beside the anchor as before.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let place = |s: &mut AppState, x: f64| {
            let k = s
                .place_symbol(
                    page,
                    Point::new(x, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [k].into_iter().collect();
            s.create_placeholder().unwrap()
        };
        let texts = |s: &AppState, id: ObjectId| -> Vec<String> {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| it.id == id)
                .filter_map(|it| it.text.as_ref().map(|t| t.lines.join(" ")))
                .collect()
        };
        let first = place(&mut s, 60.0);
        let Some(Dialog::Placeholder(mut d)) = s.dialog.take() else {
            panic!("the tab opens")
        };
        d.name = "Motor".into();
        d.description = "Drive".into();
        s.apply_placeholder_object(&d).unwrap();
        assert_eq!(texts(&s, first), ["Motor"], "the default setting: the name");
        // The description below the name, saved as the default arrangement.
        s.open_placeholder(first);
        let Some(Dialog::Placeholder(mut d)) = s.dialog.take() else {
            panic!()
        };
        let mut description = d.display.arrangement.properties[0].clone();
        description.property = ph::DESCRIPTION_KEY.into();
        description.at.y -= 4.0;
        d.display.arrangement.properties.push(description);
        d.display.choice = seized_core::component::ArrangementChoice::Own;
        s.save_named_arrangement(&mut d.display, "Full", true)
            .unwrap();
        s.apply_placeholder_object(&d).unwrap();
        assert_eq!(texts(&s, first), ["Motor", "Drive"]);
        // A new placeholder takes the default.
        let second = place(&mut s, 160.0);
        let Some(Dialog::Placeholder(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.name = "Pump".into();
        d.description = "Feed".into();
        s.apply_placeholder_object(&d).unwrap();
        assert_eq!(texts(&s, second), ["Pump", "Feed"]);
        let named = seized_core::project_arrangements::for_symbol(
            &s.session().unwrap().doc,
            &ph::arrangement_subject(),
        );
        assert_eq!(named.len(), 1);
        assert!(named[0].default);
    }

    #[test]
    fn arrangements_are_exported_imported_and_carried_by_macros() {
        // DEV-041 Export/Import, ADR-0103: a placeholder's named arrangement goes through a
        // container into another project, and along with a macro holding the placeholder.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let k = s
            .place_symbol(
                page,
                Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [k].into_iter().collect();
        let p = s.create_placeholder().unwrap();
        let Some(Dialog::Placeholder(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.name = "Motor".into();
        d.display.arrangement.properties[0].at.x = 6.0;
        s.save_named_arrangement(&mut d.display, "Wide", false)
            .unwrap();
        s.apply_placeholder_object(&d).unwrap();
        let named = |s: &AppState| -> Vec<seized_core::project_arrangements::Named> {
            seized_core::project_arrangements::all(&s.session().unwrap().doc)
        };
        let wide = named(&s)[0].clone();
        assert_eq!(
            s.session()
                .unwrap()
                .doc
                .get(p)
                .unwrap()
                .text(seized_core::project_arrangements::REF_KEY),
            "Wide"
        );
        // Export, then import into project Q.
        let file = tmp.path().join("arr.sscharr");
        let ids = [wide.id].into_iter().collect();
        assert_eq!(s.export_arrangements(&ids, &file).unwrap(), 1);
        // The macro of the coil and its placeholder.
        s.element_selection.ids = [k, p].into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(mut m)) = s.dialog.take() else {
            panic!()
        };
        m.name = "Drive".into();
        m.dir = tmp.path().join("macros").display().to_string();
        s.save_macro(&m, false).unwrap();
        let path = seized_store::macro_file::path_of(
            &tmp.path().join("macros"),
            "Drive",
            seized_core::macros::Kind::Window,
        );
        s.create_project(&tmp.path().join("q"), "Q").unwrap();
        assert!(named(&s).is_empty());
        assert_eq!(s.import_arrangements(&file, true).unwrap(), 1);
        assert_eq!(s.import_arrangements(&file, false).unwrap(), 0, "it stays");
        assert_eq!(named(&s)[0].properties, wide.properties);
        assert_eq!(named(&s)[0].symbol, ph::arrangement_subject());
        // Project R gets it from the macro, never as its default.
        s.create_project(&tmp.path().join("r"), "R").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        s.insert_macro(&path, 'A').unwrap();
        let got = named(&s);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "Wide");
        assert!(!got[0].default);
    }
}
