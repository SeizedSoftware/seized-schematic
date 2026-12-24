//! Property overview: view and edit properties of one or many selected objects
//! (T1.9; spec UI-021, UI-035).

use eframe::egui::{self, RichText};
use seized_core::object::ObjectId;
use seized_core::props::{Editor, PropertyDef, Slots};
use seized_core::value::{DisplayFormat, Value, ValueType};

use crate::i18n::I18n;
use crate::state::AppState;

/// A translation item of a multilingual field's pop-up menu (TRN-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextAction {
    /// Multilingual input / Translate: the dialog with the found words.
    Input,
    /// Remove translation: the value language-neutral again.
    Remove,
    /// This part of the text kept out of translation, or let in again (TRN-004).
    Exclude(String),
}

/// The document a property grid shows and edits: the open project's, the central parts
/// database's (T5.2, PART-010: the parts editor's Properties tab is the same grid), or the
/// open harness library's (HLIB-022: its own user-defined properties).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridDoc {
    #[default]
    Project,
    Parts,
    Library,
}

impl AppState {
    pub fn grid_session(&self, src: GridDoc) -> Option<&seized_core::command::Session> {
        match src {
            GridDoc::Project => self.session(),
            GridDoc::Parts => self.parts.as_ref().map(|p| &p.session),
            GridDoc::Library => self.harness_library.as_ref().map(|l| &l.db.session),
        }
    }

    /// What computing derived properties of `src` needs (ADR-0031).
    pub fn grid_derived(&self, src: GridDoc) -> Option<seized_core::derived::Context<'_>> {
        match src {
            GridDoc::Project => self.derived(),
            GridDoc::Parts | GridDoc::Library => {
                let s = self.grid_session(src)?;
                Some(
                    seized_core::derived::Context::new(
                        &s.doc,
                        &self.settings,
                        self.display_format(),
                    )
                    .with_registry(&s.registry),
                )
            }
        }
    }
}

/// At most this many objects are loaded until the user asks for all (UI-021).
pub const LOAD_LIMIT: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Every property the object class defines.
    All,
    /// Only properties that have a value.
    #[default]
    Filled,
    /// The properties listed in the selected property-configuration scheme (UI-035).
    Scheme,
}

/// Identifies an edited field: the objects it applies to, the property key and the slot.
pub type EditKey = (Vec<ObjectId>, String, u16);

/// The one field being typed into, in whichever grid it is: the panel, a dialog and parts
/// management show theirs at the same time. Its text exists only while that field has keyboard
/// focus; every other field shows the model value, so changes made elsewhere (undo, rename,
/// dialogs, another page) are never overwritten by stale text.
#[derive(Debug, Clone, Default)]
pub struct Editing {
    field: Option<(EditKey, String)>,
    /// The field had the focus when last drawn.
    held: bool,
}

impl Editing {
    /// The text typed so far, when `key` is the field being edited.
    pub fn text(&self, key: &EditKey) -> Option<&str> {
        self.field
            .as_ref()
            .filter(|(k, _)| k == key)
            .map(|(_, t)| t.as_str())
    }

    /// Field `key` has the focus and shows `text`.
    fn hold(&mut self, key: EditKey, text: String) {
        self.field = Some((key, text));
        self.held = true;
    }

    /// The edit ends: its field was left, or its objects are no longer the selected ones.
    pub fn end(&mut self) {
        *self = Editing::default();
    }

    /// Before a frame is drawn: a field that vanished during the last one (selection changed,
    /// row filtered) drops its unfinished text. No grid can decide this from its own fields.
    pub fn start_frame(&mut self) {
        if !std::mem::take(&mut self.held) {
            self.field = None;
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PropUi {
    pub mode: Mode,
    pub find: String,
    pub editing: Editing,
    pub info: Option<(String, String)>,
    pub load_all: bool,
    pub message: Option<String>,
    /// The chosen segments of a chained dimension (GED-068), numbered from 1, with the
    /// dimension they belong to; none chosen: the dimension as a whole.
    pub segments: (Option<ObjectId>, Vec<u16>),
    /// The object type edited when the selection mixes types (EDT-042).
    pub object_type: Option<String>,
}

/// How differing values of several objects show (EDT-042); a value typed over it unifies
/// them.
pub const DIFFERENT: &str = "<<...>>";

/// The type of all components together (EDT-042: function-independent block editing).
pub const ALL_COMPONENTS: &str = "function:*";

/// The type of bus ports (NEWS-015).
pub const BUS_PORT_TYPE: &str = "function:Bus port";

/// The type of normal PLC connection points (NEWS-015).
pub const PLC_POINT_TYPE: &str = "function:PLC connection point";

/// The properties every kind of component has, which function-independent block editing
/// offers (EDT-042).
pub const COMMON_COMPONENT_KEYS: [&str; 3] = [
    seized_core::function::FUNCTION_TEXT_KEY,
    "engraving_text",
    "technical_characteristics",
];

/// One type of a selection (EDT-042): its key, its name, the class its properties come from
/// and its objects.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectType {
    pub key: String,
    pub label: String,
    pub class: String,
    pub objs: Vec<ObjectId>,
}

/// The type object `o` is block-edited and selected as (EDT-042, EDT-043): a function by
/// its definition's category (coil, terminal, cable…), a graphical element by its kind
/// (line, circle…), anything else by its class.
pub fn object_type(o: &seized_core::object::Object) -> (String, String) {
    if o.class == seized_core::function::CLASS
        && let Some(d) = seized_core::function::Function(o).definition()
    {
        // NEWS-015: bus ports and normal PLC connection points share a category, but are
        // object types of their own.
        if seized_core::plc::is_bus_port_definition(d) {
            return (BUS_PORT_TYPE.into(), "Bus port".into());
        }
        let category = d.path[2].clone();
        return (format!("function:{category}"), category);
    }
    if o.class == seized_core::props::class::GRAPHICAL_ELEMENT {
        let kind = seized_core::graphics::kind_name(o);
        return (format!("{}:{kind}", o.class), kind.to_string());
    }
    (o.class.clone(), class_label(&o.class))
}

/// The types among `ids`, in order of first appearance; with components of two kinds or
/// more, "All components" follows them (EDT-042).
pub fn object_types(doc: &seized_core::object::Document, ids: &[ObjectId]) -> Vec<ObjectType> {
    let mut out: Vec<ObjectType> = Vec::new();
    for o in ids.iter().filter_map(|id| doc.get(*id)) {
        let (key, label) = object_type(o);
        match out.iter_mut().find(|t| t.key == key) {
            Some(t) => t.objs.push(o.id),
            None => out.push(ObjectType {
                key,
                label,
                class: o.class.clone(),
                objs: vec![o.id],
            }),
        }
    }
    let functions: Vec<&ObjectType> = out
        .iter()
        .filter(|t| t.class == seized_core::function::CLASS)
        .collect();
    if functions.len() > 1 {
        let objs = functions.iter().flat_map(|t| t.objs.clone()).collect();
        out.push(ObjectType {
            key: ALL_COMPONENTS.to_string(),
            label: "All components".to_string(),
            class: seized_core::function::CLASS.to_string(),
            objs,
        });
    }
    out
}

/// The type edited among `types` (EDT-042): `current` while the selection has it, else the
/// first.
pub fn chosen_type(types: &[ObjectType], current: Option<&str>) -> String {
    current
        .filter(|k| types.iter().any(|t| t.key == *k))
        .or_else(|| types.first().map(|t| t.key.as_str()))
        .unwrap_or_default()
        .to_string()
}

/// The object type selection of a selection mixing types (EDT-042); nothing with one type.
/// Returns the type picked.
pub fn type_picker(
    ui: &mut egui::Ui,
    i: &I18n,
    id_salt: &str,
    types: &[ObjectType],
    chosen: &str,
) -> Option<String> {
    if types.len() < 2 {
        return None;
    }
    let mut picked = None;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Object type"));
        let text = |t: &ObjectType| format!("{} ({})", i.tr(&t.label), t.objs.len());
        let shown = types
            .iter()
            .find(|t| t.key == chosen)
            .map(text)
            .unwrap_or_default();
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for t in types {
                    if ui.selectable_label(t.key == chosen, text(t)).clicked() {
                        picked = Some(t.key.clone());
                    }
                }
            })
            .response
            .labelled_by(l.id);
    });
    picked
}

/// Rows shown for one object class in a mode.
pub fn rows_for(
    state: &AppState,
    src: GridDoc,
    class: &str,
    objs: &[ObjectId],
    mode: Mode,
) -> Vec<(PropertyDef, u16)> {
    let (Some(sess), Some(ctx)) = (state.grid_session(src), state.grid_derived(src)) else {
        return Vec::new();
    };
    let reg = &sess.registry;
    // Derived properties (block properties, ADR-0031) count as filled when they compute. A
    // part's selection list on its default (first) entry is not filled, even when chosen
    // explicitly (NEWS-006).
    let filled = |d: &PropertyDef, slot: u16| {
        let default = match &d.editor {
            seized_core::props::Editor::Choice(list) if class == seized_core::parts::CLASS => {
                list.first().map(|(v, _)| v)
            }
            _ => None,
        };
        objs.iter().any(|id| {
            sess.doc
                .get(*id)
                .and_then(|o| seized_core::derived::value(&ctx, o, &d.key, slot))
                .is_some_and(|v| Some(&v) != default)
        })
    };
    let mut rows: Vec<(PropertyDef, u16)> = Vec::new();
    let mut push_def = |d: &PropertyDef, all: bool| match d.slots {
        Slots::Single => {
            if all || filled(d, 0) {
                rows.push((d.clone(), 0));
            }
        }
        Slots::Fixed(_) | Slots::Open => {
            let mut slots: Vec<u16> = objs
                .iter()
                .filter_map(|id| sess.doc.get(*id))
                .flat_map(|o| seized_core::derived::slots(&ctx, o, &d.key))
                .collect();
            slots.sort_unstable();
            slots.dedup();
            if slots.is_empty() && all {
                slots.push(1);
            }
            for s in slots {
                rows.push((d.clone(), s));
            }
        }
    };
    match mode {
        Mode::All | Mode::Filled => {
            let all = mode == Mode::All;
            let mut defs: Vec<&PropertyDef> = reg.listed(class).collect();
            // NEWS-008: the layer first in its group, as it sets the other display
            // properties.
            let rest = |d: &PropertyDef| d.key != seized_core::layers::LAYER_KEY;
            defs.sort_by(|a, b| {
                a.category
                    .cmp(&b.category)
                    .then(rest(a).cmp(&rest(b)))
                    .then(a.name.cmp(&b.name))
            });
            for d in defs {
                push_def(d, all);
            }
        }
        Mode::Scheme => {
            for key in scheme_keys(state, class) {
                if let Some(d) = reg.get(class, &key) {
                    push_def(d, true);
                }
            }
        }
    }
    rows
}

/// The rows of function-independent block editing (EDT-042).
pub fn common_component_rows(state: &AppState) -> Vec<(PropertyDef, u16)> {
    let Some(sess) = state.session() else {
        return Vec::new();
    };
    COMMON_COMPONENT_KEYS
        .iter()
        .filter_map(|k| sess.registry.get(seized_core::function::CLASS, k))
        .map(|d| (d.clone(), 0))
        .collect()
}

/// Property keys of the active property-configuration scheme for a class.
pub fn scheme_keys(state: &AppState, class: &str) -> Vec<String> {
    state
        .prop_schemes
        .get(&state.prop_scheme)
        .and_then(|s| s.values.get(class))
        .and_then(Value::as_text)
        .map(|t| {
            t.split(',')
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// Shared value of `key[slot]` across objects: `Ok(Some(v))` if all equal, `Ok(None)` if all
/// empty, `Err(())` if they differ.
pub(crate) type CommonValue = Result<Option<Value>, ()>;

/// The shared value of one property; [`common_values`] for more than one.
pub(crate) fn common_value(
    state: &AppState,
    src: GridDoc,
    objs: &[ObjectId],
    key: &str,
    slot: u16,
) -> CommonValue {
    common_values(state, src, objs, [(key, slot)])
        .pop()
        .unwrap_or(Ok(None))
}

/// The shared value of each of `properties` across objects. They are read in one derivation
/// context: building it reads the project's settings, too much to repeat per grid cell.
pub(crate) fn common_values<'k>(
    state: &AppState,
    src: GridDoc,
    objs: &[ObjectId],
    properties: impl IntoIterator<Item = (&'k str, u16)>,
) -> Vec<CommonValue> {
    let context = state.grid_session(src).zip(state.grid_derived(src));
    properties
        .into_iter()
        .map(|(key, slot)| {
            let Some((sess, ctx)) = &context else {
                return Ok(None);
            };
            let mut values = objs.iter().map(|id| {
                sess.doc
                    .get(*id)
                    .and_then(|o| seized_core::derived::value(ctx, o, key, slot))
            });
            let first = values.next().flatten();
            if values.all(|v| v == first) {
                Ok(first)
            } else {
                Err(())
            }
        })
        .collect()
}

/// Whether `text` is a web address and nothing else.
fn is_web_address(text: &str) -> bool {
    ["http://", "https://"].iter().any(|s| {
        text.get(..s.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(s))
    }) && !text.contains(char::is_whitespace)
}

/// Text shown in an editor for a value (multilingual: the UI language only). Units always
/// follow a blank here, whatever the display setting, and no digit is left out, so the text
/// parses back to the value.
pub(crate) fn edit_text(v: Option<&Value>, fmt: &DisplayFormat) -> String {
    match v {
        None => String::new(),
        Some(Value::MlText(m)) => m.get_exact(&fmt.lang).unwrap_or("").to_string(),
        Some(other) => other.display(&DisplayFormat {
            unit_blank: true,
            units: fmt.units.clone().with_decimals(8),
            ..fmt.clone()
        }),
    }
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Properties"));
    let Some(sess) = state.session() else {
        ui.weak(i.tr("No project open."));
        return;
    };
    // Elements selected in the editor come first (GED-023); otherwise the pages.
    let mut selection: Vec<ObjectId> = if state.element_selection.is_empty() {
        state.selection()
    } else {
        state.element_selection.ids.iter().copied().collect()
    }
    .into_iter()
    .filter(|id| sess.doc.get(*id).is_some())
    .collect();
    // Toolbar: mode, find.
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.prop_ui.mode, Mode::All, i.tr("All"));
        ui.selectable_value(&mut state.prop_ui.mode, Mode::Filled, i.tr("Filled"));
        ui.selectable_value(&mut state.prop_ui.mode, Mode::Scheme, i.tr("Scheme"));
    });
    if state.prop_ui.mode == Mode::Scheme {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Configuration"));
            egui::ComboBox::from_id_salt("prop_scheme")
                .selected_text(state.prop_scheme.clone())
                .show_ui(ui, |ui| {
                    for n in state
                        .prop_schemes
                        .names()
                        .map(String::from)
                        .collect::<Vec<_>>()
                    {
                        ui.selectable_value(&mut state.prop_scheme, n.clone(), n);
                    }
                })
                .response
                .labelled_by(l.id);
            if ui.button(i.tr("Configure…")).clicked() {
                state.prop_config_open = true;
            }
        });
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.prop_ui.find)
            .labelled_by(l.id);
    });
    ui.separator();
    if selection.is_empty() {
        ui.weak(i.tr("Nothing selected"));
        return;
    }
    let total = selection.len();
    if total > LOAD_LIMIT && !state.prop_ui.load_all {
        selection.truncate(LOAD_LIMIT);
        ui.horizontal(|ui| {
            ui.label(format!(
                "{} {LOAD_LIMIT} {} {total} {}",
                i.tr("Showing"),
                i.tr("of"),
                i.tr("objects.")
            ));
            if ui.button(i.tr("Load all objects")).clicked() {
                state.prop_ui.load_all = true;
            }
        });
    }
    // EDT-042: a selection of several types edits one of them, chosen here; identical
    // property names exist across classes.
    let sess = state.session().expect("session");
    let types = object_types(&sess.doc, &selection);
    let chosen = chosen_type(&types, state.prop_ui.object_type.as_deref());
    if let Some(k) = type_picker(ui, &i, "prop_object_type", &types, &chosen) {
        state.prop_ui.object_type = Some(k);
    }
    let groups: Vec<ObjectType> = types.into_iter().filter(|t| t.key == chosen).collect();
    let fmt = state.display_format();
    let find = state.prop_ui.find.to_lowercase();
    let mode = state.prop_ui.mode;
    let mut edit = None;
    egui::ScrollArea::vertical()
        .id_salt("props")
        .max_height(ui.available_height() - 90.0)
        .show(ui, |ui| {
            for t in &groups {
                let (class, objs) = (&t.class, &t.objs);
                ui.label(RichText::new(format!("{} ({})", i.tr(&t.label), objs.len())).strong());
                let mut rows = if t.key == ALL_COMPONENTS {
                    common_component_rows(state)
                } else {
                    rows_for(state, GridDoc::Project, class, objs, mode)
                };
                // GED-068: a chain's segments; the chosen ones get the Dimensioning values.
                let chosen = segments_ui(state, ui, objs);
                if let Some(&first) = chosen.first() {
                    rows = segment_rows(state, class, rows, first);
                }
                let out = property_grid(
                    state,
                    GridDoc::Project,
                    ui,
                    ("prop_grid", class),
                    class,
                    objs,
                    &rows,
                    &find,
                );
                if edit.is_none() {
                    // An edit of a segment's value goes to every chosen segment.
                    edit = out.map(|(o, def, slot, text)| {
                        let slots = if chosen.contains(&slot)
                            && seized_core::dimension::SEGMENT_KEYS
                                .iter()
                                .any(|(_, k)| *k == def.key)
                        {
                            chosen.clone()
                        } else {
                            vec![slot]
                        };
                        (o, def, slots, text)
                    });
                }
                // One element: its geometry as numbers (GED-054, GED-036).
                if let [id] = objs[..]
                    && seized_core::graphics::ELEMENT_CLASSES.contains(&class.as_str())
                {
                    geometry_fields(state, ui, id);
                }
                ui.add_space(6.0);
            }
        });
    if let Some((objs, def, slots, text)) = edit {
        for slot in slots {
            apply_edit(
                state,
                GridDoc::Project,
                (objs.clone(), def.clone(), slot, text.clone()),
                &fmt,
            );
        }
    }
    ui.separator();
    if let Some(m) = &state.prop_ui.message {
        ui.colored_label(ui.visuals().error_fg_color, m.as_str());
    }
    if let Some((class, key)) = &state.prop_ui.info
        && let Some(d) = state.session().and_then(|s| s.registry.get(class, key))
    {
        ui.label(RichText::new(&d.name).strong());
        ui.label(format!(
            "{}: {}   {}: {:?}",
            i.tr("Key"),
            d.key,
            i.tr("Type"),
            d.value_type
        ));
        if !d.description.is_empty() {
            ui.label(&d.description);
        }
        if d.read_only {
            ui.weak(i.tr("Read-only: maintained by Seized Schematic."));
        }
    }
}

/// The segments list of a single chained dimension (GED-068): a click chooses a segment,
/// Ctrl+click adds or removes one; the chosen ones, numbered from 1.
fn segments_ui(state: &mut AppState, ui: &mut egui::Ui, objs: &[ObjectId]) -> Vec<u16> {
    let count = match objs {
        [id] => state
            .session()
            .and_then(|s| s.doc.get(*id))
            .map_or(0, seized_core::dimension::segments),
        _ => 0,
    };
    if count < 2 {
        return Vec::new();
    }
    let id = objs[0];
    if state.prop_ui.segments.0 != Some(id) {
        state.prop_ui.segments = (Some(id), Vec::new());
    }
    let i = state.i18n.clone();
    let chosen = &mut state.prop_ui.segments.1;
    chosen.retain(|n| usize::from(*n) <= count);
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Segments"));
        for n in 1..=u16::try_from(count).unwrap_or(u16::MAX) {
            let on = chosen.contains(&n);
            let r = ui
                .selectable_label(on, n.to_string())
                .on_hover_text(i.tr("Ctrl+click chooses several"));
            if r.clicked() {
                if ui.input(|inp| inp.modifiers.command) {
                    if on {
                        chosen.retain(|c| *c != n);
                    } else {
                        chosen.push(n);
                        chosen.sort_unstable();
                    }
                } else if on && chosen.len() == 1 {
                    chosen.clear();
                } else {
                    *chosen = vec![n];
                }
            }
        }
    });
    if chosen.is_empty() {
        ui.weak(i.tr("No segment chosen: the values apply to the whole dimension"));
    }
    chosen.clone()
}

/// `rows` with the Dimensioning values a segment may have of its own replaced by that
/// segment's (`slot`).
fn segment_rows(
    state: &AppState,
    class: &str,
    rows: Vec<(PropertyDef, u16)>,
    slot: u16,
) -> Vec<(PropertyDef, u16)> {
    let Some(reg) = state.session().map(|s| &s.registry) else {
        return rows;
    };
    let own: Vec<&str> = seized_core::dimension::SEGMENT_KEYS
        .iter()
        .map(|(_, k)| *k)
        .collect();
    let mut out: Vec<(PropertyDef, u16)> = seized_core::dimension::SEGMENT_KEYS
        .iter()
        .filter_map(|(_, k)| reg.get(class, k).map(|d| (d.clone(), slot)))
        .collect();
    out.extend(rows.into_iter().filter(|(d, _)| {
        !own.contains(&d.key.as_str()) && seized_core::dimension::segment_key(&d.key).is_none()
    }));
    out
}

/// The geometry of element `id` as fields (GED-054: coordinates and lengths per element
/// type; GED-036: a spline's four points). A typed value reshapes the element when the field
/// is left.
fn geometry_fields(state: &mut AppState, ui: &mut egui::Ui, id: ObjectId) {
    let Some(shape) = state
        .session()
        .and_then(|s| s.doc.get(id))
        .and_then(seized_core::graphics::shape_of)
        .cloned()
    else {
        return;
    };
    let i = state.i18n.clone();
    let unit = state.length_unit();
    let decimals = state.settings.int("user.display.decimals").clamp(0, 8) as usize;
    let can_edit = state.can_edit();
    let mut commit = None;
    ui.label(RichText::new(i.tr("Geometry")).strong());
    egui::Grid::new(("geometry", id))
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (n, f) in shape.fields().into_iter().enumerate() {
                let name = match f.point {
                    Some(p) => format!("{} {p}", i.tr(f.name)),
                    None => i.tr(f.name).to_string(),
                };
                let label = ui.label(&name);
                let shown = if f.length {
                    format!("{:.decimals$}", unit.from_base(f.value))
                } else {
                    format!("{:.2}", f.value)
                };
                if !f.editable || !can_edit {
                    let suffix = if f.length { unit.symbol } else { "°" };
                    ui.label(RichText::new(format!("{shown} {suffix}")).weak())
                        .labelled_by(label.id);
                    ui.end_row();
                    continue;
                }
                let key: EditKey = (vec![id], format!("geometry#{n}"), 0);
                let typed = state.prop_ui.editing.text(&key).map(str::to_string);
                let editing = typed.is_some();
                let mut text = typed.unwrap_or_else(|| shown.clone());
                let r = ui
                    .add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY))
                    .labelled_by(label.id);
                if r.has_focus() {
                    state.prop_ui.editing.hold(key, text);
                } else if editing {
                    if text != shown {
                        commit = Some((n, f.length, text));
                    }
                    state.prop_ui.editing.end();
                }
                ui.end_row();
            }
        });
    if let Some((n, length, text)) = commit {
        let result = text
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| format!("'{}' is not a number", text.trim()))
            .and_then(|v| {
                let v = if length { unit.to_base(v) } else { v };
                shape
                    .with_field(n, v)
                    .ok_or_else(|| "that value does not make the element".to_string())
            })
            .and_then(|new| {
                state.set_property(
                    &[id],
                    seized_core::graphics::GEOMETRY_KEY,
                    0,
                    Some(Value::Shape(new)),
                )
            });
        state.prop_ui.message = result.err();
    }
}

/// An edit made in a property grid: the objects, the property, the slot and the typed text.
pub type GridEdit = (Vec<ObjectId>, PropertyDef, u16, String);

/// Name and value of each row for objects of one class: values are edited in place, read-only
/// and automatic values are shown, not edited. Clicking a name selects it (`prop_ui.info`).
/// Used by the property overview and the project's Properties tab (UI-021, PRJ-022). Returns
/// the edit to apply.
#[allow(clippy::too_many_arguments)]
pub fn property_grid(
    state: &mut AppState,
    src: GridDoc,
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    class: &str,
    objs: &[ObjectId],
    rows: &[(PropertyDef, u16)],
    find: &str,
) -> Option<GridEdit> {
    let i = state.i18n.clone();
    let fmt = state.display_format();
    // DEV-062: change-protected objects show their fields greyed.
    let protected = state.grid_session(src).is_some_and(|s| {
        objs.iter()
            .filter_map(|id| s.doc.get(*id))
            .any(|o| seized_core::protection::protected(&s.doc, o))
    });
    // PRJ-054: so do objects another user is editing.
    let held = src == GridDoc::Project && state.held_by_others(objs);
    let mut text_action: Option<(Vec<ObjectId>, String, u16, TextAction)> = None;
    // API-032: the custom editor to run once the grid is drawn.
    let mut editor_request: Option<GridEdit> = None;
    // UI-032: the table's properties to copy, or the copied ones to paste.
    let mut clipboard: Option<ClipboardAction> = None;
    // The user-defined property whose selection list to update (UI-032).
    let mut list_update: Option<String> = None;
    let read_only_project = match src {
        GridDoc::Project => !state.can_edit(),
        GridDoc::Parts | GridDoc::Library => state.grid_session(src).is_none_or(|s| s.read_only),
    } || protected
        || held;
    let mut edit = None;
    let translation = state.part_translation();
    let values = common_values(
        state,
        src,
        objs,
        rows.iter().map(|(def, slot)| (def.key.as_str(), *slot)),
    );
    // One long name must not push every value out of a narrow panel: it is cut, and
    // pointing at it shows it whole.
    let name_width = (ui.available_width() * 0.55).max(120.0);
    egui::Grid::new(salt)
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for ((def, slot), value) in rows.iter().zip(values) {
                let slot = *slot;
                let of_project;
                let def = if def.editor == Editor::Segment {
                    of_project = PropertyDef {
                        editor: Editor::Choice(state.structure_segment_choices()),
                        ..def.clone()
                    };
                    &of_project
                } else {
                    def
                };
                let shown = match &value {
                    Ok(Some(v)) => v.display(&fmt),
                    Ok(None) => String::new(),
                    Err(()) => DIFFERENT.to_string(),
                };
                let name = if slot > 0 {
                    format!("{} [{slot}]", def.name)
                } else {
                    def.name.clone()
                };
                // PART-035: translated part texts mark language-dependent values (•, in the
                // bundled fonts); language-neutral ones go unmarked.
                let name = match (&value, src) {
                    (Ok(v), GridDoc::Parts)
                        if def.value_type == ValueType::MlText
                            && translation.translatable(&def.key) =>
                    {
                        let dependent = matches!(v, Some(Value::MlText(m))
                            if seized_core::part_translation::dependent(m));
                        if dependent {
                            format!("• {name}")
                        } else {
                            name
                        }
                    }
                    _ => name,
                };
                if !find.is_empty()
                    && !name.to_lowercase().contains(find)
                    && !def.key.contains(find)
                    && !shown.to_lowercase().contains(find)
                {
                    continue;
                }
                let chosen =
                    state.prop_ui.info.as_ref() == Some(&(class.to_string(), def.key.clone()));
                let label = ui
                    .scope(|ui| {
                        ui.set_max_width(name_width);
                        ui.add(egui::Button::selectable(chosen, &name).truncate())
                    })
                    .inner
                    .on_hover_ui(|ui| {
                        ui.strong(&name);
                        ui.label(&def.description);
                    });
                clipboard_menu(state, &label, &i, !read_only_project, &mut clipboard);
                if label.clicked() {
                    state.prop_ui.info = Some((class.to_string(), def.key.clone()));
                }
                // PART-033: write-protected part properties, greyed.
                let configured = src == GridDoc::Parts
                    && class == seized_core::parts::CLASS
                    && state.part_property_protected(&def.key);
                let editable = !def.read_only
                    && !read_only_project
                    && !configured
                    && (def.value_type.is_typed() || def.editor == Editor::Date);
                let key: EditKey = (objs.to_vec(), def.key.clone(), slot);
                if configured {
                    ui.label(RichText::new(shown).weak())
                        .on_hover_text(i.tr("Configured read-only"))
                        .labelled_by(label.id);
                } else if !editable {
                    // Automatic and read-only values: shown, not edited (PRJ-022: gray).
                    ui.add(egui::Label::new(RichText::new(shown).weak()).truncate())
                        .labelled_by(label.id);
                } else if let Editor::Choice(choices) = &def.editor {
                    // Named choices (GED-054: line type, fill, ...).
                    let current = value.clone().ok().flatten();
                    // PRE-053: fill patterns only where every selected element may have one.
                    let restricted: Vec<(Value, String)>;
                    let choices = if def.key == seized_core::format::FILL_KEY
                        && let Some(s) = state.grid_session(src)
                    {
                        use seized_core::format::Choice as _;
                        restricted = choices
                            .iter()
                            .filter(|(v, _)| {
                                objs.iter().filter_map(|id| s.doc.get(*id)).all(|o| {
                                    seized_core::format::fill_choices(&s.doc, o)
                                        .iter()
                                        .any(|f| Some(f.code()) == v.as_int())
                                })
                            })
                            .cloned()
                            .collect();
                        &restricted
                    } else {
                        choices
                    };
                    let shown = match &value {
                        Err(()) => DIFFERENT.to_string(),
                        Ok(_) => choices
                            .iter()
                            .find(|(v, _)| Some(v) == current.as_ref())
                            .or(choices.first().filter(|_| current.is_none()))
                            .map(|(_, n)| i.tr(n).to_string())
                            // A code no list entry has is shown as it is.
                            .unwrap_or_else(|| edit_text(current.as_ref(), &fmt)),
                    };
                    egui::ComboBox::from_id_salt((&key, "choice"))
                        .selected_text(shown)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for (v, n) in choices {
                                if ui
                                    .selectable_label(current.as_ref() == Some(v), i.tr(n))
                                    .clicked()
                                {
                                    edit = Some((
                                        objs.to_vec(),
                                        def.clone(),
                                        slot,
                                        edit_text(Some(v), &fmt),
                                    ));
                                }
                            }
                        })
                        .response
                        .labelled_by(label.id);
                } else if def.editor == Editor::Layer {
                    // The element's layer, by name (ADR-0008); absent is general graphics.
                    let layers = state
                        .session()
                        .map(|s| seized_core::layers::Layers::of(&s.doc));
                    let current = match &value {
                        Ok(Some(Value::Int(id))) => Some(*id),
                        Ok(None) => Some(seized_core::layers::GRAPHICS),
                        _ => None,
                    };
                    let name_of = |id: i64| {
                        layers
                            .as_ref()
                            .and_then(|l| l.get(id))
                            .map_or_else(|| id.to_string(), |l| l.name.clone())
                    };
                    let shown = match current {
                        Some(id) => name_of(id),
                        None => DIFFERENT.to_string(),
                    };
                    // PDAT-021: the selection dialog picks it.
                    if ui
                        .add(egui::Button::new(shown))
                        .labelled_by(label.id)
                        .clicked()
                    {
                        state.dialog = Some(crate::state::Dialog::LayerPick(
                            crate::layer_ui::PickDialog {
                                objs: objs.to_vec(),
                                chosen: current.unwrap_or(seized_core::layers::GRAPHICS),
                                find: String::new(),
                                filter: String::new(),
                            },
                        ));
                    }
                } else if def.editor == Editor::Color {
                    // A colour of the palette (UI-039): the dialog picks it.
                    let bg = seized_core::color::Background::from_key(
                        &state.settings.text("user.graphics.background"),
                    );
                    let index = match &value {
                        Ok(Some(Value::Int(c))) => (*c).clamp(0, 255) as u8,
                        _ => seized_core::color::INK,
                    };
                    ui.horizontal(|ui| {
                        let name = format!("{}: {index}", i.tr(&def.name));
                        let r = crate::color_ui::swatch(ui, index, bg, false, &name);
                        let shown = match &value {
                            Err(()) => DIFFERENT.to_string(),
                            Ok(_) => index.to_string(),
                        };
                        if r.clicked() || ui.button(shown).clicked() {
                            state.dialog =
                                Some(crate::state::Dialog::Color(crate::color_ui::ColorDialog {
                                    target: crate::color_ui::ColorTarget::Objects {
                                        src,
                                        objs: objs.to_vec(),
                                        def: def.clone(),
                                    },
                                    chosen: index,
                                    expanded: false,
                                }));
                        }
                    });
                } else if crate::format_editor::is_format_key(&def.key)
                    || def.key == seized_core::block_format::REPLACEMENT_KEY
                {
                    // EDT-050: formats and replacement tables are made in their editors; the
                    // cell shows what they hold.
                    let table = def.key == seized_core::block_format::REPLACEMENT_KEY;
                    let shown = match &value {
                        Err(()) => DIFFERENT.to_string(),
                        Ok(None) => String::new(),
                        Ok(Some(v)) => {
                            let text = v.as_text().unwrap_or("");
                            if table {
                                seized_core::block_format::Table::from_text(text).map_or_else(
                                    |_| text.to_string(),
                                    |t| format!("{} {}", t.rows.len(), i.tr("rows")),
                                )
                            } else {
                                seized_core::block_format::BlockFormat::from_text(text).map_or_else(
                                    |_| text.to_string(),
                                    |f| {
                                        let c =
                                            crate::format_editor::formatted_class(class, &def.key);
                                        crate::format_editor::summary(&f, &c, &i)
                                    },
                                )
                            }
                        }
                    };
                    ui.horizontal(|ui| {
                        let open = ui
                            .button("…")
                            .labelled_by(label.id)
                            .on_hover_text(i.tr(if table {
                                "Edit the replacement texts"
                            } else {
                                "Edit the format"
                            }))
                            .clicked();
                        ui.label(shown);
                        if open {
                            let result = if table {
                                state.open_replacement_table(objs[0], slot)
                            } else {
                                state.open_format_editor(crate::format_editor::Target::Objects {
                                    ids: objs.to_vec(),
                                    key: def.key.clone(),
                                    slot,
                                })
                            };
                            state.prop_ui.message = result.err();
                        }
                    });
                } else if def.value_type == ValueType::Bool {
                    let mut b = matches!(value, Ok(Some(Value::Bool(true))));
                    if ui.checkbox(&mut b, "").labelled_by(label.id).changed() {
                        edit = Some((
                            objs.to_vec(),
                            def.clone(),
                            slot,
                            if b { "yes" } else { "no" }.into(),
                        ));
                    }
                } else {
                    let current = value.clone().ok().flatten();
                    let model_text = match (&def.editor, &current) {
                        (Editor::Date, Some(Value::DateTime(t))) => {
                            seized_core::datetime::iso_date(*t)
                        }
                        _ => edit_text(current.as_ref(), &fmt),
                    };
                    let typed = state.prop_ui.editing.text(&key).map(str::to_string);
                    let is_editing = typed.is_some();
                    let mut text = typed.unwrap_or_else(|| model_text.clone());
                    // EDT-057: a free input with a list offers its values beside the field.
                    let list = match &def.editor {
                        Editor::Suggest(values) => Some(values.clone()),
                        // FLU-016: the subtrades in use for the first element's trade.
                        _ if def.key == seized_core::trade::SUBTRADE_KEY => state
                            .grid_session(src)
                            .and_then(|s| Some((&s.doc, s.doc.get(*objs.first()?)?)))
                            .map(|(doc, o)| {
                                seized_core::trade::subtrades(
                                    doc,
                                    seized_core::trade::of(o),
                                    &state.lang,
                                )
                            })
                            .filter(|v| !v.is_empty()),
                        _ => None,
                    };
                    // API-032: an add-in's editor opens from a button beside the value; the
                    // value is typed too only when it allows that.
                    let custom = state.property_editor(&def.key, slot).cloned();
                    let r = ui
                        .horizontal(|ui| {
                            let width = if list.is_some() || custom.is_some() {
                                ui.available_width() - 32.0
                            } else {
                                f32::INFINITY
                            };
                            let typed = custom.as_ref().is_none_or(|c| c.in_cell);
                            let r = ui
                                .add_enabled(
                                    typed,
                                    egui::TextEdit::singleline(&mut text).desired_width(width),
                                )
                                .labelled_by(label.id);
                            if custom.is_some()
                                && ui
                                    .button("…")
                                    .on_hover_text(i.tr("Edit with the registered editor"))
                                    .clicked()
                            {
                                editor_request =
                                    Some((objs.to_vec(), def.clone(), slot, model_text.clone()));
                            }
                            if let Some(values) = &list {
                                ui.menu_button("…", |ui| {
                                    for v in values {
                                        if ui.button(v).clicked() {
                                            edit =
                                                Some((objs.to_vec(), def.clone(), slot, v.clone()));
                                            ui.close();
                                        }
                                    }
                                })
                                .response
                                .on_hover_text(i.tr("Choose from the list"));
                            }
                            r
                        })
                        .inner;
                    // NEWS-004: Ctrl+click opens a value that is an address, such as the
                    // global asset ID.
                    if is_web_address(&model_text) {
                        let r = r
                            .clone()
                            .on_hover_text(i.tr("Ctrl+click opens the address"));
                        if r.clicked() && ui.input(|inp| inp.modifiers.command) {
                            state.open_document(&model_text);
                        }
                    }
                    // UI-032: the value-editing pop-up; the edit stays open while it is. A
                    // multilingual value adds the translation items (TRN-016).
                    // UI-032: a field with a stored selection list offers to update it.
                    let mut update_list = |ui: &mut egui::Ui| {
                        if list.is_some()
                            && src == GridDoc::Project
                            && ui.button(i.tr("Update selection list")).clicked()
                        {
                            list_update = Some(def.key.clone());
                            ui.close();
                        }
                    };
                    if def.value_type == ValueType::MlText {
                        let dependent =
                            matches!(&value, Ok(Some(Value::MlText(m))) if m.0.len() > 1);
                        let marked = crate::widgets::marked_text(ui.ctx(), &r, &text);
                        crate::widgets::text_menu_with(&r, &mut text, &i, |ui| {
                            update_list(ui);
                            ui.separator();
                            // TRN-004: the marked part of the text keeps out of translation.
                            let excluded = objs
                                .first()
                                .and_then(|id| state.grid_session(src)?.doc.get(*id))
                                .map(|o| seized_core::dictionary::fragments(o, &def.key, slot))
                                .unwrap_or_default();
                            if crate::translation_ui::exclude_item(ui, &i, &marked, &excluded) {
                                let a = TextAction::Exclude(marked.clone());
                                text_action = Some((objs.to_vec(), def.key.clone(), slot, a));
                                ui.close();
                            }
                            for (label, a, enabled) in [
                                ("Multilingual input…", TextAction::Input, true),
                                ("Translate…", TextAction::Input, true),
                                ("Remove translation", TextAction::Remove, dependent),
                            ] {
                                if ui
                                    .add_enabled(enabled, egui::Button::new(i.tr(label)))
                                    .clicked()
                                {
                                    text_action = Some((objs.to_vec(), def.key.clone(), slot, a));
                                    ui.close();
                                }
                            }
                        });
                    } else {
                        crate::widgets::text_menu_with(&r, &mut text, &i, update_list);
                    }
                    let menu_open = egui::Popup::is_any_open(ui.ctx());
                    if r.has_focus() || (is_editing && menu_open) {
                        state.prop_ui.editing.hold(key, text);
                    } else if is_editing {
                        if text != model_text {
                            edit = Some((objs.to_vec(), def.clone(), slot, text));
                        }
                        state.prop_ui.editing.end();
                    }
                }
                ui.end_row();
            }
        });
    if let Some((objs, key, slot, a)) = text_action
        && let Err(e) = state.text_action(src, &objs, &key, slot, a)
    {
        state.prop_ui.message = Some(e);
    }
    match clipboard {
        Some(ClipboardAction::Copy) => state.copy_properties(src, objs, rows),
        Some(ClipboardAction::Paste) => {
            state.prop_ui.message = state.paste_properties(src, class, objs).err();
        }
        None => {}
    }
    if let Some(key) = list_update {
        state.update_user_list(&key);
    }
    if let Some((objs, def, slot, shown)) = editor_request {
        match state.run_property_editor(&objs, &def, slot, &shown) {
            Ok(Some(value)) => edit = Some((objs, def, slot, value)),
            Ok(None) => {}
            Err(e) => state.prop_ui.message = Some(e),
        }
    }
    edit
}

/// What the pop-up menu of a property's name does (UI-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipboardAction {
    Copy,
    Paste,
}

/// The pop-up menu of a property table's names (UI-032).
fn clipboard_menu(
    state: &AppState,
    name: &egui::Response,
    i: &I18n,
    editable: bool,
    action: &mut Option<ClipboardAction>,
) {
    name.context_menu(|ui| {
        if ui
            .button(i.tr("Copy properties"))
            .on_hover_text(i.tr("Copy the table's properties with their values"))
            .clicked()
        {
            *action = Some(ClipboardAction::Copy);
            ui.close();
        }
        if ui
            .add_enabled(
                editable && !state.property_clipboard.is_empty(),
                egui::Button::new(i.tr("Paste properties / values")),
            )
            .on_hover_text(
                i.tr("Shown properties take the copied values, the others are added to the table"),
            )
            .clicked()
        {
            *action = Some(ClipboardAction::Paste);
            ui.close();
        }
    });
}

/// Whether property `key` says which object it is: copied to another object it would make
/// the two one.
fn identifies(class: &str, key: &str) -> bool {
    seized_core::page::is_identity_key(key)
        || seized_core::identifier::Block::from_key(key).is_some()
        || (class == seized_core::parts::CLASS
            && [
                seized_core::parts::NUMBER_KEY,
                seized_core::parts::VARIANT_KEY,
            ]
            .contains(&key))
}

impl AppState {
    /// Copies the filled, changeable properties of a table with their values (UI-032); what
    /// several objects differ in, and what identifies one, is left out.
    fn copy_properties(&mut self, src: GridDoc, objs: &[ObjectId], rows: &[(PropertyDef, u16)]) {
        let Some(class) = self
            .grid_session(src)
            .and_then(|s| s.doc.get(*objs.first()?))
            .map(|o| o.class.clone())
        else {
            return;
        };
        self.property_clipboard = rows
            .iter()
            .filter(|(d, slot)| {
                *slot == 0
                    && seized_core::external_edit::changeable(d)
                    && !identifies(&class, &d.key)
            })
            .filter_map(|(d, slot)| {
                let v = common_value(self, src, objs, &d.key, *slot).ok()??;
                let text = seized_core::external_edit::cell(Some(&v), &self.lang);
                Some((d.key.clone(), text))
            })
            .collect();
    }

    /// Gives `objs` of `class` the copied properties the class has (UI-032), as one step:
    /// all of them, or none when one is refused.
    fn paste_properties(
        &mut self,
        src: GridDoc,
        class: &str,
        objs: &[ObjectId],
    ) -> Result<(), String> {
        let copied = self.property_clipboard.clone();
        let session = self.grid_session(src).ok_or("no project is open")?;
        let mark = session.history.mark();
        let edits: Vec<(PropertyDef, String)> = copied
            .into_iter()
            .filter_map(|(k, text)| Some((session.registry.get(class, &k)?.clone(), text)))
            .filter(|(d, _)| {
                seized_core::external_edit::changeable(d)
                    && !identifies(class, &d.key)
                    && !(src == GridDoc::Parts && self.part_property_protected(&d.key))
            })
            .collect();
        let fmt = self.display_format();
        let label = self.i18n.tr("Paste properties / values").to_string();
        let result = edits.into_iter().try_for_each(|(def, text)| {
            let current = common_value(self, src, objs, &def.key, 0).ok().flatten();
            let value = seized_core::props::parse_typed(&def, &text, current.as_ref(), &fmt)
                .map_err(|e| format!("{}: {e}", def.name))?;
            store_property(self, src, objs, &def, 0, value)
        });
        let session = match src {
            GridDoc::Project => self.project.as_mut().map(|p| &mut p.session),
            GridDoc::Parts => self.parts.as_mut().map(|p| &mut p.session),
            GridDoc::Library => self.harness_library.as_mut().map(|l| &mut l.db.session),
        }
        .ok_or("no project is open")?;
        if result.is_ok() {
            session.history.squash_since(mark, &label);
        } else {
            session.roll_back_since(mark).map_err(|e| e.to_string())?;
        }
        result
    }
}

/// Parses and stores an edit made in a property grid; errors go to `prop_ui.message`.
pub fn apply_edit(
    state: &mut AppState,
    src: GridDoc,
    (objs, def, slot, text): GridEdit,
    fmt: &DisplayFormat,
) {
    let current = common_value(state, src, &objs, &def.key, slot)
        .ok()
        .flatten();
    let result = seized_core::props::parse_typed(&def, &text, current.as_ref(), fmt)
        .and_then(|v| store_property(state, src, &objs, &def, slot, v));
    // EDT-057: a typed value joins a self-extending list.
    if result.is_ok() && matches!(def.editor, Editor::Suggest(_)) {
        state.extend_user_list(&def.key, &text);
    }
    state.prop_ui.message = result.err();
}

/// Gives property `def` of `objs` value `v` in the document they are from.
pub fn store_property(
    state: &mut AppState,
    src: GridDoc,
    objs: &[ObjectId],
    def: &PropertyDef,
    slot: u16,
    v: Option<Value>,
) -> Result<(), String> {
    match src {
        GridDoc::Project => state.set_property(objs, &def.key, slot, v),
        GridDoc::Parts => state.set_part_property(objs, &def.key, slot, v),
        GridDoc::Library => state.library_commit(
            &def.name,
            objs.iter()
                .map(|id| seized_core::command::Change::SetProp {
                    id: *id,
                    key: def.key.clone(),
                    slot,
                    value: v.clone(),
                })
                .collect(),
        ),
    }
}

/// Configure-properties dialog (UI-035): pick and order the properties of each object class
/// shown in "Scheme" mode. Configurations are saved with the project.
pub fn config_window(state: &mut AppState, ctx: &egui::Context, name_buf: &mut String) {
    if !state.prop_config_open {
        return;
    }
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Configure properties"))
        .open(&mut open)
        .default_width(460.0)
        .show(ctx, |ui| {
            use crate::widgets::{KeyList, SchemeTarget, run_scheme_cmd};
            use seized_core::scheme::SchemeOrigin;
            let selected = state.prop_scheme.clone();
            let cmd =
                crate::widgets::scheme_bar(ui, &i, "prop_cfg", &state.prop_schemes, &selected);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(name_buf).labelled_by(l.id);
            });
            // Property configurations belong to the project (UI-035).
            let current = state
                .prop_schemes
                .get(&selected)
                .map(|s| s.values.clone())
                .unwrap_or_default();
            let mut changed = false;
            if let Some(cmd) = cmd {
                match run_scheme_cmd(
                    cmd,
                    SchemeTarget {
                        set: &mut state.prop_schemes,
                        selected: &selected,
                        origin: SchemeOrigin::Project,
                        config_root: &state.config.root,
                    },
                    name_buf,
                    || current,
                    &i,
                ) {
                    Ok(out) => {
                        if let Some(n) = out.selected {
                            state.prop_scheme = n;
                        }
                        if let Some(m) = out.status {
                            state.status = m;
                        }
                        changed = out.changed;
                    }
                    Err(e) => state.prop_ui.message = Some(e),
                }
            }
            let editable = state
                .prop_schemes
                .get(&state.prop_scheme)
                .is_some_and(|s| !s.origin.read_only());
            ui.separator();
            for class in ["page", "project"] {
                ui.label(RichText::new(i.tr(&class_label(class))).strong());
                let mut keys = scheme_keys(state, class);
                let candidates: Vec<(String, String)> = state
                    .session()
                    .map(|s| {
                        s.registry
                            .listed(class)
                            .map(|d| (d.key.clone(), d.name.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                let list = KeyList {
                    id_salt: class,
                    candidates: &candidates,
                    fixed: &[],
                    editable,
                };
                if list.show(ui, &i, &mut keys) {
                    let mut values = state
                        .prop_schemes
                        .get(&state.prop_scheme)
                        .map(|s| s.values.clone())
                        .unwrap_or_default();
                    values.insert(class.to_string(), Value::Text(keys.join(",")));
                    let name = state.prop_scheme.clone();
                    if let Err(e) = state.prop_schemes.save(&name, values) {
                        state.prop_ui.message = Some(e.to_string());
                    }
                    changed = true;
                }
            }
            if !editable {
                ui.weak(i.tr("The shipped configuration cannot be changed; copy it first."));
            }
            if changed && let Err(e) = state.save_prop_schemes() {
                state.prop_ui.message = Some(e);
            }
        });
    state.prop_config_open = open;
}

/// Display name of an object class key (`part_reference` → `Part reference`).
pub(crate) fn class_label(class: &str) -> String {
    let s = class.replace('_', " ");
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}
