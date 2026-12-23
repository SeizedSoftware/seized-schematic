//! Assign parts data (T6.6; spec MAC-014): Save as > Extras > Assign parts data binds
//! properties of the macro's objects to data of the part it is later inserted for. The
//! dialog lists the objects being saved, each with its properties: current value and
//! assignment, typed in the column (`{key}` for a part property, `{key:digits:filler}`
//! padded) or built in the Format dialog ("…"). A category narrows the properties; "Only
//! display properties with value in Assignment column" hides the rest; Delete object
//! drops an object's assignments after confirmation.

use eframe::egui;
use seized_core::object::{Object, ObjectId};
use seized_core::parts_data::{self as pd, Assignments, Element};
use seized_core::props::{PropertyDef, PropertyRegistry};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// A property of an object: (object, key, slot).
pub type Target = (ObjectId, String, u16);

/// The Assign parts data dialog, open over Save as.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PartsDataDialog {
    /// The property category shown; empty: all.
    pub category: String,
    pub only_assigned: bool,
    /// The assignment being typed, and its text.
    pub editing: Option<(Target, String)>,
    pub format: Option<FormatDialog>,
    /// Delete object asking for confirmation.
    pub delete: Option<ObjectId>,
    pub error: Option<String>,
}

/// The Format dialog of one assignment (MAC-014): its elements, and the part property
/// element being added.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatDialog {
    pub target: Target,
    pub elements: Vec<Element>,
    pub text: String,
    pub key: String,
    pub digits: u32,
    pub filler: String,
}

/// The properties of `o` an assignment may set: typed, writable and listed ones, of
/// `category` (empty: any), by name.
pub fn assignable<'a>(
    reg: &'a PropertyRegistry,
    o: &Object,
    category: &str,
) -> Vec<&'a PropertyDef> {
    let mut v: Vec<&PropertyDef> = reg
        .listed(&o.class)
        .filter(|d| d.value_type.is_typed() && !d.read_only)
        .filter(|d| category.is_empty() || d.category == category)
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// How the tree names object `o`.
fn object_label(o: &Object, i: &I18n) -> String {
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
        None => i.tr(&o.class).to_string(),
    }
}

impl AppState {
    /// The objects a macro saved from the selection holds, for its parts data assignment.
    pub fn parts_data_objects(&self) -> Vec<Object> {
        self.element_selection
            .page
            .map(|p| self.selected_elements(p))
            .unwrap_or_default()
    }
}

/// Sets the assignment of `t` in `a` from its typed text; a parse error is returned.
pub fn set_from_text(a: &mut Assignments, t: &Target, text: &str) -> Result<(), String> {
    let elements = pd::parse(text)?;
    a.set(t.0, &t.1, t.2, elements);
    Ok(())
}

/// The Assign parts data window over the assignments `a` of the objects being saved; false
/// when it closes.
pub fn window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &mut PartsDataDialog,
    a: &mut Assignments,
    objects: &[Object],
) -> bool {
    let reg = PropertyRegistry::shared();
    let fmt = state.display_format();
    let mut open = true;
    egui::Window::new(i.tr("Assign parts data"))
        .collapsible(false)
        .default_width(640.0)
        .show(ctx, |ui| {
            let mut categories: Vec<&str> = objects
                .iter()
                .flat_map(|o| assignable(reg, o, ""))
                .map(|d| d.category.as_str())
                .collect();
            categories.sort_unstable();
            categories.dedup();
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Category"));
                egui::ComboBox::from_id_salt("parts_data_category")
                    .selected_text(if d.category.is_empty() {
                        i.tr("All").to_string()
                    } else {
                        i.tr(&d.category).to_string()
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.category, String::new(), i.tr("All"));
                        for c in &categories {
                            ui.selectable_value(&mut d.category, (*c).to_string(), i.tr(c));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            ui.checkbox(
                &mut d.only_assigned,
                i.tr("Only display properties with value in Assignment column"),
            );
            crate::backstage::show_error(ui, &d.error);
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    for o in objects {
                        egui::CollapsingHeader::new(object_label(o, i))
                            .id_salt(("parts_data_object", o.id))
                            .default_open(true)
                            .show(ui, |ui| {
                                if ui.small_button(i.tr("Delete object")).clicked() {
                                    d.delete = Some(o.id);
                                }
                                object_rows(ui, i, d, a, reg, o, &fmt);
                            });
                    }
                    if objects.is_empty() {
                        ui.weak(i.tr("Select the objects of the macro first."));
                    }
                });
            if ui.button(i.tr("Close")).clicked() {
                open = false;
            }
        });
    if let Some(id) = d.delete {
        egui::Window::new(i.tr("Delete object"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(i.tr("Delete the object's parts data assignments?"));
                ui.horizontal(|ui| {
                    if ui.button(i.tr("Yes")).clicked() {
                        a.remove_object(id);
                        d.delete = None;
                    }
                    if ui.button(i.tr("No")).clicked() {
                        d.delete = None;
                    }
                });
            });
    }
    if let Some(mut f) = d.format.take() {
        match format_window(ctx, i, reg, &mut f) {
            Some(true) => a.set(f.target.0, &f.target.1, f.target.2, f.elements),
            Some(false) => {}
            None => d.format = Some(f),
        }
    }
    open
}

/// One object's property rows: name, current value, assignment, "…" and Delete.
fn object_rows(
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PartsDataDialog,
    a: &mut Assignments,
    reg: &PropertyRegistry,
    o: &Object,
    fmt: &seized_core::value::DisplayFormat,
) {
    egui::Grid::new(("parts_data_rows", o.id))
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Property"));
            ui.strong(i.tr("Current value"));
            ui.strong(i.tr("Assignment"));
            ui.label("");
            ui.end_row();
            for def in assignable(reg, o, &d.category) {
                let t: Target = (o.id, def.key.clone(), 0);
                let assigned = a.get(o.id, &def.key, 0).map(|x| pd::to_text(&x.elements));
                if d.only_assigned && assigned.is_none() {
                    continue;
                }
                ui.label(i.tr(&def.name));
                ui.label(
                    o.get(&def.key)
                        .map(|v: &Value| v.display(fmt))
                        .unwrap_or_default(),
                );
                match d.editing.as_mut().filter(|(e, _)| *e == t) {
                    Some((_, text)) => {
                        let r = ui.text_edit_singleline(text);
                        if r.lost_focus() {
                            let text = text.clone();
                            d.error = set_from_text(a, &t, &text).err();
                            d.editing = None;
                        }
                    }
                    None => {
                        let shown = assigned.clone().unwrap_or_default();
                        if ui
                            .add(
                                egui::Button::new(if shown.is_empty() {
                                    "—".to_string()
                                } else {
                                    shown.clone()
                                })
                                .frame(false),
                            )
                            .on_hover_text(
                                i.tr("Click to type the assignment: {key} for a part property"),
                            )
                            .clicked()
                        {
                            d.editing = Some((t.clone(), shown));
                        }
                    }
                }
                ui.horizontal(|ui| {
                    if ui.small_button("…").on_hover_text(i.tr("Format")).clicked() {
                        let elements = a
                            .get(o.id, &def.key, 0)
                            .map(|x| x.elements.clone())
                            .unwrap_or_default();
                        d.format = Some(FormatDialog {
                            target: t.clone(),
                            elements,
                            text: String::new(),
                            key: String::new(),
                            digits: 0,
                            filler: "0".into(),
                        });
                    }
                    if assigned.is_some() && ui.small_button(i.tr("Delete")).clicked() {
                        a.set(o.id, &def.key, 0, Vec::new());
                    }
                });
                ui.end_row();
            }
        });
}

/// The part properties a Format dialog may add (MAC-014: those not yet formatted).
pub fn unformatted<'a>(reg: &'a PropertyRegistry, elements: &[Element]) -> Vec<&'a PropertyDef> {
    let mut v: Vec<&PropertyDef> = reg
        .listed(seized_core::parts::CLASS)
        .filter(|d| {
            !elements
                .iter()
                .any(|e| matches!(e, Element::Part { key, .. } if *key == d.key))
        })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// The Format window: Some(true) on OK, Some(false) on Cancel.
fn format_window(
    ctx: &egui::Context,
    i: &I18n,
    reg: &PropertyRegistry,
    f: &mut FormatDialog,
) -> Option<bool> {
    let mut out = None;
    egui::Window::new(i.tr("Format"))
        .collapsible(false)
        .show(ctx, |ui| {
            let mut remove = None;
            let mut up = None;
            for (n, e) in f.elements.iter().enumerate() {
                ui.horizontal(|ui| {
                    let label = match e {
                        Element::Text { text } => format!("\"{text}\""),
                        Element::Part {
                            key,
                            digits,
                            filler,
                            ..
                        } => {
                            let name = reg
                                .get(seized_core::parts::CLASS, key)
                                .map_or(key.as_str(), |d| d.name.as_str());
                            if *digits == 0 {
                                i.tr(name).to_string()
                            } else {
                                format!("{} ({digits}, '{filler}')", i.tr(name))
                            }
                        }
                    };
                    ui.label(label);
                    if n > 0 && ui.small_button(i.tr("Up")).clicked() {
                        up = Some(n);
                    }
                    if ui.small_button(i.tr("Delete")).clicked() {
                        remove = Some(n);
                    }
                });
            }
            if let Some(n) = up {
                f.elements.swap(n - 1, n);
            }
            if let Some(n) = remove {
                f.elements.remove(n);
            }
            ui.separator();
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Text"));
                ui.text_edit_singleline(&mut f.text).labelled_by(l.id);
                if ui
                    .add_enabled(!f.text.is_empty(), egui::Button::new(i.tr("Add")))
                    .clicked()
                {
                    f.elements.push(Element::Text {
                        text: std::mem::take(&mut f.text),
                    });
                }
            });
            let options = unformatted(reg, &f.elements);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Category"));
                egui::ComboBox::from_id_salt("parts_data_part_key")
                    .selected_text(
                        reg.get(seized_core::parts::CLASS, &f.key)
                            .map_or(String::new(), |d| i.tr(&d.name).to_string()),
                    )
                    .show_ui(ui, |ui| {
                        for d in &options {
                            ui.selectable_value(&mut f.key, d.key.clone(), i.tr(&d.name));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Minimum number of digits"));
                ui.add(egui::DragValue::new(&mut f.digits).range(0..=64))
                    .labelled_by(l.id);
                let l = ui.label(i.tr("Filler character"));
                ui.add(
                    egui::TextEdit::singleline(&mut f.filler)
                        .char_limit(1)
                        .desired_width(24.0),
                )
                .labelled_by(l.id);
                let ok = options.iter().any(|d| d.key == f.key);
                if ui.add_enabled(ok, egui::Button::new(i.tr("Add"))).clicked() {
                    f.elements.push(Element::Part {
                        key: std::mem::take(&mut f.key),
                        slot: 0,
                        digits: f.digits,
                        filler: f.filler.chars().next().unwrap_or('0'),
                    });
                }
            });
            ui.weak(pd::to_text(&f.elements));
            out = crate::app::ok_cancel(ui, i, "OK");
        });
    out
}
