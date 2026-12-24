//! Layer management (T2.14; spec PDAT-015, PDAT-016, PDAT-017): a dockable panel with the
//! layer tree, the layer table and a toolbar. Edits apply at once, each one undoable.

use eframe::egui;
use seized_core::format::{Choice, LineType};
use seized_core::layers::{self, Layer, Layers, TextBox};
use seized_core::value::{MlText, Value};

use crate::state::AppState;

/// What the panel remembers between frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayerUi {
    /// The tree node chosen: the table shows the layers below it (PDAT-016).
    pub node: Vec<String>,
    /// Layers chosen in the table.
    pub selected: Vec<i64>,
    /// A cell being typed into: layer, column, text.
    pub editing: Option<(i64, usize, String)>,
    pub sort: crate::table::Sort,
    /// Where "Find objects" looks (PDAT-019): the project, the page or the selection.
    pub find_range: Scope,
}

/// Where "Change layer assignment" works (PDAT-018) and "Find objects" looks (PDAT-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    /// The entries of the search results.
    Found,
    #[default]
    Project,
    /// The page open in the editor.
    Page,
    /// The elements selected in the editor.
    Selection,
    /// The layout space in the 3D view.
    Space,
    /// The items selected there.
    SpaceSelection,
}

impl Scope {
    pub const ALL: [Scope; 6] = [
        Scope::Found,
        Scope::Project,
        Scope::Page,
        Scope::Selection,
        Scope::Space,
        Scope::SpaceSelection,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Scope::Found => "Objects in the search results",
            Scope::Project => "Entire project",
            Scope::Page => "Entire page",
            Scope::Selection => "Selected objects on the page",
            Scope::Space => "Entire layout space",
            Scope::SpaceSelection => "Selected objects in the layout space",
        }
    }
}

/// The "Change layer assignment" dialog (PDAT-018).
#[derive(Debug, Clone, PartialEq)]
pub struct AssignDialog {
    pub scope: Scope,
    pub from: i64,
    pub to: i64,
    /// What the last assignment did.
    pub done: Option<String>,
}

/// The layer selection dialog (PDAT-021): a layer for the layer property of `objs`.
#[derive(Debug, Clone, PartialEq)]
pub struct PickDialog {
    pub objs: Vec<seized_core::object::ObjectId>,
    pub chosen: i64,
    /// Typed text, applied on Enter.
    pub find: String,
    pub filter: String,
}

/// A column of the layer table.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Name,
    Description,
    Number,
    LineType,
    TextBox,
    Color,
    Flag,
}

/// Columns: title, property key, kind (PDAT-016).
const COLUMNS: [(&str, &str, Kind); 17] = [
    ("Layer", layers::NAME_KEY, Kind::Name),
    ("Description", layers::DESCRIPTION_KEY, Kind::Description),
    (
        "Line type",
        seized_core::format::LINE_TYPE_KEY,
        Kind::LineType,
    ),
    (
        "Pattern length",
        seized_core::format::PATTERN_LENGTH_KEY,
        Kind::Number,
    ),
    (
        "Line thickness",
        seized_core::graphics::LINE_THICKNESS_KEY,
        Kind::Number,
    ),
    ("Colour", seized_core::format::COLOR_KEY, Kind::Color),
    ("Font size", layers::FONT_SIZE_KEY, Kind::Number),
    ("Angle", layers::TEXT_ANGLE_KEY, Kind::Number),
    ("Row spacing", layers::ROW_SPACING_KEY, Kind::Number),
    (
        "Paragraph spacing",
        layers::PARAGRAPH_SPACING_KEY,
        Kind::Number,
    ),
    ("Text box", layers::TEXT_BOX_KEY, Kind::TextBox),
    ("Visible", layers::VISIBLE_KEY, Kind::Flag),
    ("Print", layers::PRINT_KEY, Kind::Flag),
    ("Locked", layers::LOCKED_KEY, Kind::Flag),
    ("Background", layers::BACKGROUND_KEY, Kind::Flag),
    ("Scalable", layers::SCALABLE_KEY, Kind::Flag),
    ("3D layer", layers::THREE_D_KEY, Kind::Flag),
];

/// The shown text of a numeric column.
fn number(l: &Layer, key: &str) -> f64 {
    match key {
        seized_core::format::PATTERN_LENGTH_KEY => l.pattern_length,
        seized_core::graphics::LINE_THICKNESS_KEY => l.thickness,
        layers::FONT_SIZE_KEY => l.font_size,
        layers::TEXT_ANGLE_KEY => l.text_angle,
        layers::ROW_SPACING_KEY => l.row_spacing,
        _ => l.paragraph_spacing,
    }
}

fn flag(l: &Layer, key: &str) -> bool {
    match key {
        layers::VISIBLE_KEY => l.visible,
        layers::PRINT_KEY => l.print,
        layers::LOCKED_KEY => l.locked,
        layers::BACKGROUND_KEY => l.background,
        layers::SCALABLE_KEY => l.scalable,
        _ => l.three_d,
    }
}

impl AppState {
    /// The layers of the current project.
    pub fn layers(&self) -> Option<Layers> {
        self.session().map(|s| Layers::of(&s.doc))
    }

    /// Sets `key` of layer `id` as one undoable step (PDAT-016: edits save at once).
    pub fn set_layer(&mut self, id: i64, key: &str, value: Option<Value>) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let layers = self.layers().ok_or("no project is open")?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = layers::set(&layers, p.root, id, key, value).map_err(|e| e.to_string())?;
        p.session
            .commit("Change layer", changes)
            .map_err(|e| e.to_string())
    }

    /// New layer (PDAT-017): its values and description from the chosen layer, or the first
    /// layer under the chosen node, or general graphics. Returns its number.
    pub fn new_layer(&mut self) -> Result<i64, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let layers = self.layers().ok_or("no project is open")?;
        let lang = self.lang.clone();
        let from = self
            .layer_ui
            .selected
            .first()
            .and_then(|id| layers.get(*id))
            .or_else(|| {
                layers.iter().find(|l| {
                    let path = l.path(&lang);
                    !self.layer_ui.node.is_empty()
                        && path.len() >= self.layer_ui.node.len()
                        && path.iter().zip(&self.layer_ui.node).all(|(a, b)| a == b)
                })
            })
            .or_else(|| layers.get(layers::GRAPHICS))
            .cloned()
            .ok_or("no layer to start from")?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let (id, changes) = layers::create(&layers, p.root, &from);
        p.session
            .commit("New layer", changes)
            .map_err(|e| e.to_string())?;
        // Show it: its node in the tree, itself chosen in the table.
        self.layer_ui.node = from.path(&lang).iter().map(|s| s.to_string()).collect();
        self.layer_ui.selected = vec![id];
        Ok(id)
    }

    /// Deletes the chosen user layers not in use (PDAT-017), as one step.
    pub fn delete_layers(&mut self, ids: &[i64]) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let layers = self.layers().ok_or("no project is open")?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let mut changes = Vec::new();
        for id in ids {
            let name = layers.get(*id).map_or_else(String::new, |l| l.name.clone());
            changes.extend(
                layers::delete(&layers, &p.session.doc, *id).map_err(|e| format!("{name}: {e}"))?,
            );
        }
        p.session
            .commit("Delete layers", changes)
            .map_err(|e| e.to_string())?;
        self.layer_ui.selected.retain(|id| !ids.contains(id));
        Ok(())
    }
}

impl AppState {
    /// Change layer assignment (PDAT-018): objects in `scope` on `from` go to `to`, as one
    /// step. Returns how many moved.
    pub fn reassign_layer(&mut self, scope: Scope, from: i64, to: i64) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let ids = self.scope_ids(scope)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = layers::reassign(ids.iter().filter_map(|id| doc.get(*id)), from, to);
        let n = changes.len();
        let p = self.project.as_mut().ok_or("no project is open")?;
        if n > 0 {
            p.session
                .commit("Change layer assignment", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// The objects `scope` takes.
    fn scope_ids(&self, scope: Scope) -> Result<Vec<seized_core::object::ObjectId>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        Ok(match scope {
            Scope::Found => self.results.hits.iter().map(|h| h.id).collect(),
            Scope::Project => doc.iter().map(|o| o.id).collect(),
            Scope::Page => {
                let page = self.selected_page.ok_or("no page is open")?;
                doc.children(page).map(|o| o.id).collect()
            }
            Scope::Selection => self.element_selection.ids.iter().copied().collect(),
            Scope::Space => {
                let space = self.mouse_space().ok_or("no layout space is open")?;
                doc.subtree(space)
            }
            Scope::SpaceSelection => self.selected_items_3d(),
        })
    }

    /// Find objects by layer (PDAT-019): the objects on `layer` in the find range go to the
    /// search results; how many were new there.
    pub fn find_by_layer(&mut self, layer: i64) -> Result<usize, String> {
        let range = self.scope_ids(self.layer_ui.find_range)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let on: Vec<seized_core::object::ObjectId> = layers::users(doc, layer)
            .into_iter()
            .map(|o| o.id)
            .filter(|id| range.contains(id))
            .collect();
        let n = self.insert_into_results(&on)?;
        self.status = format!("{} {}", on.len(), self.i18n.tr("objects found"));
        Ok(n)
    }

    /// Whether an entry of the search results is on `layer`.
    pub fn results_on_layer(&self, layer: i64) -> bool {
        self.session().is_some_and(|s| {
            self.results
                .hits
                .iter()
                .filter_map(|h| s.doc.get(h.id))
                .any(|o| layers::layer_of(o) == Some(layer))
        })
    }

    /// Exports the layer configuration to `path` (PDAT-020).
    pub fn export_layers(&mut self, path: &std::path::Path) -> Result<(), String> {
        let layers = self.layers().ok_or("no project is open")?;
        std::fs::write(path, layers::export(&layers)).map_err(|e| e.to_string())?;
        self.status = format!("{} {}", self.i18n.tr("Layers exported to"), path.display());
        Ok(())
    }

    /// Imports a layer configuration from `path` as one step (PDAT-020).
    pub fn import_layers(&mut self, path: &std::path::Path) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let layers = self.layers().ok_or("no project is open")?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = layers::import(&layers, p.root, &text)?;
        p.session
            .commit("Import layers", changes)
            .map_err(|e| e.to_string())
    }
}

/// The panel (PDAT-016 "Layer management").
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let Some(layers) = state.layers() else {
        ui.weak(i.tr("No project open."));
        return;
    };
    let editable = state.can_edit();
    let mut result = Ok(());
    ui.horizontal(|ui| {
        if ui
            .add_enabled(editable, egui::Button::new(i.tr("New layer")))
            .on_hover_text(i.tr("A new layer like the chosen one"))
            .clicked()
        {
            result = state.new_layer().map(|_| ());
        }
        let deletable = editable && !state.layer_ui.selected.is_empty();
        if ui
            .add_enabled(deletable, egui::Button::new(i.tr("Delete layers")))
            .on_hover_text(i.tr("Delete the chosen user layers that nothing uses"))
            .clicked()
        {
            let ids = state.layer_ui.selected.clone();
            result = state.delete_layers(&ids);
        }
        ui.separator();
        let one = state.layer_ui.selected.first().copied();
        if ui
            .add_enabled(one.is_some(), egui::Button::new(i.tr("Find objects")))
            .on_hover_text(i.tr("List the objects on the chosen layer in the search results"))
            .clicked()
            && let Some(id) = one
            && let Err(e) = state.find_by_layer(id)
        {
            state.status = e;
        }
        egui::ComboBox::from_id_salt("layer_find_range")
            .selected_text(i.tr(state.layer_ui.find_range.label()))
            .show_ui(ui, |ui| {
                // PDAT-019: everywhere but in the results themselves.
                for s in Scope::ALL.into_iter().filter(|s| *s != Scope::Found) {
                    ui.selectable_value(&mut state.layer_ui.find_range, s, i.tr(s.label()));
                }
            })
            .response
            .on_hover_text(i.tr("Where Find objects looks"));
        if ui
            .add_enabled(
                editable,
                egui::Button::new(i.tr("Change layer assignment…")),
            )
            .clicked()
        {
            let from = one.unwrap_or(layers::GRAPHICS);
            state.dialog = Some(crate::state::Dialog::LayerAssign(AssignDialog {
                scope: if state.results_on_layer(from) {
                    Scope::Found
                } else {
                    Scope::Project
                },
                from,
                to: layers::GRAPHICS,
                done: None,
            }));
        }
        ui.separator();
        if ui.button(i.tr("Export…")).clicked() {
            let name = state
                .project
                .as_ref()
                .map(|p| {
                    format!(
                        "{}.layers.toml",
                        seized_store::project_file::project_name(p)
                    )
                })
                .unwrap_or_default();
            if let Some(path) =
                state
                    .picker
                    .save_file(&state.projects_dir, &name, crate::picker::FileKind::Layers)
            {
                result = state.export_layers(&path);
            }
        }
        if ui
            .add_enabled(editable, egui::Button::new(i.tr("Import…")))
            .clicked()
            && let Some(path) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::Layers)
        {
            result = state.import_layers(&path);
        }
    });
    ui.separator();
    egui::Panel::left(("layer_tree", "panel"))
        .resizable(true)
        .default_size(180.0)
        .show(ui, |ui| tree(state, ui, &layers));
    egui::CentralPanel::no_frame().show(ui, |ui| {
        if let Err(e) = table(state, ui, &layers, editable) {
            result = Err(e);
        }
    });
    if let Err(e) = result {
        state.status = e;
    }
}

/// The tree: the five top nodes, then the nodes the descriptions make (PDAT-015).
fn tree(state: &mut AppState, ui: &mut egui::Ui, layers: &Layers) {
    let i = state.i18n.clone();
    let lang = state.lang.clone();
    // Every node path, in order, the top nodes first.
    let mut nodes: Vec<Vec<String>> = layers::TOP_NODES
        .iter()
        .map(|n| vec![n.to_string()])
        .collect();
    let mut more: Vec<Vec<String>> = Vec::new();
    for l in layers.iter() {
        let path = l.path(&lang);
        for depth in 1..=path.len() {
            let node: Vec<String> = path[..depth].iter().map(|s| s.to_string()).collect();
            if !nodes.contains(&node) && !more.contains(&node) {
                more.push(node);
            }
        }
    }
    more.sort();
    nodes.extend(more);
    nodes.sort_by(|a, b| {
        let top = |n: &Vec<String>| {
            layers::TOP_NODES
                .iter()
                .position(|t| *t == n[0])
                .unwrap_or(layers::TOP_NODES.len())
        };
        (top(a), a).cmp(&(top(b), b))
    });
    egui::ScrollArea::vertical()
        .id_salt("layer_tree")
        .show(ui, |ui| {
            if ui
                .selectable_label(state.layer_ui.node.is_empty(), i.tr("All layers"))
                .clicked()
            {
                state.layer_ui.node.clear();
            }
            for node in nodes {
                let depth = node.len();
                ui.horizontal(|ui| {
                    ui.add_space(14.0 * depth as f32);
                    let name = node.last().cloned().unwrap_or_default();
                    let shown = if depth == 1 {
                        i.tr(&name).to_string()
                    } else {
                        name
                    };
                    if ui
                        .selectable_label(state.layer_ui.node == node, shown)
                        .clicked()
                    {
                        state.layer_ui.node = node.clone();
                    }
                });
            }
        });
}

/// The layer table of the chosen node (PDAT-016). Returns an edit's error.
fn table(
    state: &mut AppState,
    ui: &mut egui::Ui,
    layers: &Layers,
    editable: bool,
) -> Result<(), String> {
    let i = state.i18n.clone();
    let lang = state.lang.clone();
    let node = state.layer_ui.node.clone();
    let mut rows: Vec<&Layer> = layers
        .iter()
        .filter(|l| {
            let path = l.path(&lang);
            path.len() >= node.len() && path.iter().zip(&node).all(|(a, b)| a == b)
        })
        .collect();
    if let Some((col, descending)) = state.layer_ui.sort {
        let key = |l: &Layer| match COLUMNS[col].2 {
            Kind::Name => l.name.clone(),
            Kind::Description => l.description_in(&lang).to_string(),
            Kind::Flag => flag(l, COLUMNS[col].1).to_string(),
            Kind::Number => format!("{:020.6}", number(l, COLUMNS[col].1)),
            Kind::Color => format!("{:03}", l.color),
            Kind::LineType => format!("{:03}", l.line_type.code()),
            Kind::TextBox => format!("{:03}", l.text_box.code()),
        };
        rows.sort_by_key(|l| key(l));
        if descending {
            rows.reverse();
        }
    }
    let titles: Vec<String> = COLUMNS.iter().map(|c| i.tr(c.0).to_string()).collect();
    let bg =
        seized_core::color::Background::from_key(&state.settings.text("user.graphics.background"));
    let mut memory = state.table_memory("layer_management");
    let selected_row = rows
        .iter()
        .position(|l| state.layer_ui.selected.first() == Some(&l.id));
    let mut edits: Vec<(i64, &'static str, Option<Value>)> = Vec::new();
    let mut choose: Option<i64> = None;
    let mut color_for: Option<(i64, u8)> = None;
    let mut editing = state.layer_ui.editing.clone();
    let chosen_ids = state.layer_ui.selected.clone();
    let mut bad_number: Option<String> = None;
    let out = crate::table::show(
        ui,
        &i,
        "layer_management",
        &titles,
        state.layer_ui.sort,
        &mut memory,
        rows.len(),
        selected_row,
        crate::table::Features {
            configurable: true,
            keyboard: false,
            ..Default::default()
        },
        |ui, r, c| {
            let l = rows[r];
            let (title, key, kind) = COLUMNS[c];
            let can = editable && !(l.standard && matches!(kind, Kind::Name | Kind::Description));
            let typed = |ui: &mut egui::Ui,
                         shown: String,
                         editing: &mut Option<(i64, usize, String)>| {
                let mine = matches!(editing, Some((id, col, _)) if *id == l.id && *col == c);
                let mut text = match editing {
                    Some((_, _, t)) if mine => t.clone(),
                    _ => shown.clone(),
                };
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY));
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::TextInput,
                        true,
                        format!("{title} {}", l.name),
                    )
                });
                if r.has_focus() {
                    *editing = Some((l.id, c, text));
                    None
                } else if mine {
                    *editing = None;
                    (text != shown).then_some(text)
                } else {
                    None
                }
            };
            match kind {
                Kind::Name | Kind::Description => {
                    let shown = match kind {
                        Kind::Name => l.name.clone(),
                        _ => l.description_in(&lang).to_string(),
                    };
                    if !can {
                        if ui
                            .selectable_label(chosen_ids.contains(&l.id), shown)
                            .clicked()
                        {
                            choose = Some(l.id);
                        }
                    } else if let Some(t) = typed(ui, shown, &mut editing) {
                        let value = match kind {
                            Kind::Name => Value::Text(t.trim().to_string()),
                            _ => {
                                let mut ml: MlText = l.description.clone();
                                ml.set(lang.clone(), t.trim());
                                Value::MlText(ml)
                            }
                        };
                        edits.push((l.id, key, Some(value)));
                    }
                    if kind == Kind::Name
                        && can
                        && ui.ui_contains_pointer()
                        && ui.input(|i| i.pointer.any_pressed())
                    {
                        choose = Some(l.id);
                    }
                }
                Kind::Number => {
                    let shown = format!("{:.2}", number(l, key));
                    if !can {
                        ui.label(shown);
                    } else if let Some(t) = typed(ui, shown, &mut editing) {
                        match t.trim().replace(',', ".").parse::<f64>() {
                            Ok(v) => {
                                let value = if key == layers::TEXT_ANGLE_KEY
                                    || key == layers::ROW_SPACING_KEY
                                {
                                    Value::Dec(v)
                                } else {
                                    Value::Coord(v)
                                };
                                edits.push((l.id, key, Some(value)));
                            }
                            Err(_) => bad_number = Some(format!("'{}' is not a number", t.trim())),
                        }
                    }
                }
                Kind::Flag => {
                    let mut b = flag(l, key);
                    let r = ui.add_enabled(can, egui::Checkbox::without_text(&mut b));
                    r.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::CheckBox,
                            can,
                            b,
                            format!("{title} {}", l.name),
                        )
                    });
                    if r.changed() {
                        edits.push((l.id, key, Some(Value::Bool(b))));
                    }
                }
                Kind::LineType | Kind::TextBox => {
                    let (code, choices) = match kind {
                        Kind::LineType => (l.line_type.code(), LineType::choices()),
                        _ => (l.text_box.code(), TextBox::choices()),
                    };
                    let shown = choices
                        .iter()
                        .find(|(v, _)| *v == code)
                        .map(|(_, n)| i.tr(n).to_string())
                        .unwrap_or_default();
                    ui.add_enabled_ui(can, |ui| {
                        egui::ComboBox::from_id_salt(("layer_choice", l.id, c))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for (v, n) in &choices {
                                    if ui.selectable_label(*v == code, i.tr(n)).clicked() {
                                        edits.push((l.id, key, Some(Value::Int(*v))));
                                    }
                                }
                            })
                            .response
                            .widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::ComboBox,
                                    can,
                                    format!("{title} {}", l.name),
                                )
                            });
                    });
                }
                Kind::Color => {
                    let name = format!("{title} {}: {}", l.name, l.color);
                    if crate::color_ui::swatch(ui, l.color, bg, false, &name).clicked() && can {
                        color_for = Some((l.id, l.color));
                    }
                }
            }
        },
    );
    if out.memory_changed {
        state.set_table_memory("layer_management", memory);
    }
    if let Some(sort) = out.sort_changed {
        state.layer_ui.sort = sort;
    }
    state.layer_ui.editing = editing;
    if let Some(m) = bad_number {
        state.status = m;
    }
    if let Some(id) = choose {
        // Ctrl+click adds a layer to the choice or takes it out (PDAT-016 multi-selection).
        let sel = &mut state.layer_ui.selected;
        if ui.input(|inp| inp.modifiers.command) {
            match sel.iter().position(|s| *s == id) {
                Some(n) => {
                    sel.remove(n);
                }
                None => sel.push(id),
            }
        } else {
            *sel = vec![id];
        }
    }
    if let Some((id, current)) = color_for {
        state.dialog = Some(crate::state::Dialog::Color(crate::color_ui::ColorDialog {
            target: crate::color_ui::ColorTarget::Layer(id),
            chosen: current,
            expanded: false,
        }));
    }
    for (id, key, value) in edits {
        state.set_layer(id, key, value)?;
        // A new description moves the layer to another node (PDAT-015): follow it.
        if key == layers::DESCRIPTION_KEY
            && let Some(l) = state.layers().and_then(|ls| ls.get(id).cloned())
        {
            state.layer_ui.node = l.path(&lang).iter().map(|s| s.to_string()).collect();
            state.layer_ui.selected = vec![id];
        }
    }
    Ok(())
}

/// A layer chooser: name and description of each layer.
pub(crate) fn layer_combo(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    layers: &Layers,
    lang: &seized_core::value::Lang,
    value: &mut i64,
) {
    let l = ui.label(label);
    let shown = layers
        .get(*value)
        .map_or_else(|| value.to_string(), |l| l.name.clone());
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for layer in layers.iter() {
                let text = format!("{}  {}", layer.name, layer.description_in(lang));
                ui.selectable_value(value, layer.id, text);
            }
        })
        .response
        .labelled_by(l.id);
}

/// "Change layer assignment" (PDAT-018); true when it closes. Pairs can be done one after
/// another: the dialog stays until closed.
pub fn assign_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut AssignDialog,
) -> bool {
    let Some(layers) = state.layers() else {
        return true;
    };
    let lang = state.lang.clone();
    ui.label(egui::RichText::new(i.tr("Objects")).strong());
    for scope in Scope::ALL {
        ui.radio_value(&mut d.scope, scope, i.tr(scope.label()));
    }
    egui::Grid::new("layer_assign")
        .num_columns(2)
        .show(ui, |ui| {
            layer_combo(
                ui,
                "assign_from",
                i.tr("Source layer"),
                &layers,
                &lang,
                &mut d.from,
            );
            ui.end_row();
            layer_combo(
                ui,
                "assign_to",
                i.tr("Target layer"),
                &layers,
                &lang,
                &mut d.to,
            );
            ui.end_row();
        });
    if let Some(done) = &d.done {
        ui.weak(done);
    }
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Apply")).clicked() {
            d.done = Some(match state.reassign_layer(d.scope, d.from, d.to) {
                Ok(n) => format!("{n} {}", i.tr("object(s) moved")),
                Err(e) => e,
            });
        }
        if ui.button(i.tr("Close")).clicked() || ui.input(|inp| inp.key_pressed(egui::Key::Escape))
        {
            close = true;
        }
    });
    close
}

/// The layer selection dialog (PDAT-021); true when it closes. Enter in the find field
/// keeps the layers whose name or description contains the text; the layers are shown,
/// not edited.
pub fn pick_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut PickDialog,
) -> bool {
    let Some(layers) = state.layers() else {
        return true;
    };
    let lang = state.lang.clone();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find layer"));
        let r = ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        if r.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
            d.filter = d.find.trim().to_lowercase();
            // This Enter filters; it must not also confirm the dialog.
            ui.input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }
    });
    let shown: Vec<&Layer> = layers
        .iter()
        .filter(|l| {
            d.filter.is_empty()
                || l.name.to_lowercase().contains(&d.filter)
                || l.description_in(&lang).to_lowercase().contains(&d.filter)
        })
        .collect();
    egui::ScrollArea::vertical()
        .id_salt("layer_pick")
        .max_height(300.0)
        .show(ui, |ui| {
            egui::Grid::new("layer_pick_grid")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    for l in &shown {
                        if ui.selectable_label(d.chosen == l.id, &l.name).clicked() {
                            d.chosen = l.id;
                        }
                        ui.label(l.description_in(&lang));
                        ui.label(format!("{}: {}", i.tr("Colour"), l.color));
                        ui.end_row();
                    }
                });
        });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let r = state.set_property(&d.objs, layers::LAYER_KEY, 0, Some(Value::Int(d.chosen)));
            if let Err(e) = r {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}
