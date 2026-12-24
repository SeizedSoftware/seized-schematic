//! The text dialog (T2.15; spec GED-041, GED-042, GED-055): a Text tab for the content in
//! the input language and a Format tab; opened to insert a text (then placed with a click)
//! and to edit one (double-click).

use eframe::egui;
use seized_core::command::Change;
use seized_core::dictionary;
use seized_core::format::Choice;
use seized_core::layers::{Layers, TextBox};
use seized_core::object::ObjectId;
use seized_core::props::class;
use seized_core::text::{self, Alignment};
use seized_core::value::{Lang, MlText, Value};

use crate::i18n::I18n;
use crate::state::AppState;

/// What the dialog's OK does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextTarget {
    /// Insert a new text: placed with a click after OK.
    Insert,
    /// Change this text.
    Edit(ObjectId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Text,
    Format,
}

/// The text dialog's state.
#[derive(Debug, Clone, PartialEq)]
pub struct TextDialog {
    pub target: TextTarget,
    pub tab: Tab,
    /// All languages of the text; the Text tab edits the input language's entry.
    pub content: MlText,
    /// A special text shows a property instead of content of its own (GED-009).
    pub special: Option<text::Special>,
    pub lang: Lang,
    pub no_translate: bool,
    /// The text shows one language, the project's variable one (TRN-018).
    pub one_language: bool,
    /// The text supplies its schematic path's function text (GED-058, GED-060).
    pub path_function_text: bool,
    pub size: f64,
    pub font: i64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub alignment: Alignment,
    pub angle: f64,
    pub row_spacing: f64,
    /// `None`: from the layer.
    pub text_box: Option<TextBox>,
    /// The alignment box (GED-010): whether it is active, and its settings.
    pub box_active: bool,
    pub align_box: text::BoxRules,
    /// Asked whether to remove the translations (GED-042), waiting for the answer.
    pub asking: bool,
    /// The text field takes the keyboard when the dialog opens.
    pub focus_text: bool,
    /// Its layer (ADR-0008); none: the default layer of its kind (NEWS-008: first in
    /// Format, as the layer sets the other display properties).
    pub layer: Option<i64>,
    /// The Translate / multilingual input panel is open (TRN-027, TRN-028).
    pub translating: bool,
    /// The parts of the text excluded from translation (TRN-004).
    pub excluded: Vec<String>,
}

impl TextDialog {
    /// A dialog for a new text in `lang`.
    pub fn insert(lang: Lang) -> Self {
        TextDialog {
            target: TextTarget::Insert,
            tab: Tab::Text,
            content: MlText::new(),
            special: None,
            lang,
            no_translate: false,
            one_language: false,
            path_function_text: false,
            size: 3.5,
            font: 1,
            bold: false,
            italic: false,
            underline: false,
            alignment: Alignment::LowerLeft,
            angle: 0.0,
            row_spacing: 1.0,
            text_box: None,
            box_active: false,
            align_box: text::BoxRules::default(),
            asking: false,
            focus_text: true,
            translating: false,
            excluded: Vec::new(),
            layer: None,
        }
    }

    /// A dialog for text `o` as it is.
    pub fn edit(o: &seized_core::object::Object, look: &text::TextLook, lang: Lang) -> Self {
        let content = match o.get(text::CONTENT_KEY) {
            Some(Value::MlText(ml)) => ml.clone(),
            Some(Value::Text(t)) => MlText::single(lang.clone(), t.clone()),
            _ => MlText::new(),
        };
        TextDialog {
            target: TextTarget::Edit(o.id),
            tab: Tab::Text,
            content,
            special: text::Special::of(o),
            lang,
            no_translate: matches!(o.get(text::NO_TRANSLATE_KEY), Some(Value::Bool(true))),
            one_language: matches!(o.get(text::ONE_LANGUAGE_KEY), Some(Value::Bool(true))),
            path_function_text: seized_core::path_text::is(o),
            size: look.size,
            font: look.font,
            bold: look.bold,
            italic: look.italic,
            underline: look.underline,
            alignment: look.alignment,
            angle: look.angle,
            row_spacing: look.row_spacing,
            text_box: o
                .get(text::TEXT_BOX_KEY)
                .and_then(Value::as_int)
                .map(TextBox::from_code),
            box_active: text::BoxRules::of(o).is_some(),
            align_box: text::BoxRules::of(o).unwrap_or_default(),
            asking: false,
            focus_text: true,
            translating: false,
            excluded: dictionary::fragments(o, text::CONTENT_KEY, 0),
            layer: o
                .get(seized_core::layers::LAYER_KEY)
                .and_then(Value::as_int),
        }
    }

    /// The text's properties as the dialog sets them.
    pub fn props(&self) -> Vec<(&'static str, Option<Value>)> {
        let mut props = if self.special.is_some() {
            Vec::new()
        } else {
            vec![
                (text::CONTENT_KEY, Some(Value::MlText(self.content.clone()))),
                (text::NO_TRANSLATE_KEY, Some(Value::Bool(self.no_translate))),
                (
                    dictionary::EXCLUDED_FRAGMENTS_KEY,
                    dictionary::fragments_value(
                        &seized_core::object::Object::new(class::TEXT),
                        text::CONTENT_KEY,
                        0,
                        &self.excluded,
                    ),
                ),
                (
                    text::ONE_LANGUAGE_KEY,
                    self.one_language.then_some(Value::Bool(true)),
                ),
                // Cleared, the key goes: the text is an ordinary one again (GED-060).
                (
                    seized_core::path_text::KEY,
                    self.path_function_text.then_some(Value::Bool(true)),
                ),
            ]
        };
        props.extend([
            (seized_core::layers::LAYER_KEY, self.layer.map(Value::Int)),
            (text::SIZE_KEY, Some(Value::Coord(self.size))),
            (text::FONT_KEY, Some(Value::Int(self.font))),
            (text::BOLD_KEY, Some(Value::Bool(self.bold))),
            (text::ITALIC_KEY, Some(Value::Bool(self.italic))),
            (text::UNDERLINE_KEY, Some(Value::Bool(self.underline))),
            (text::ALIGNMENT_KEY, Some(Value::Int(self.alignment.code()))),
            (text::ANGLE_KEY, Some(Value::Dec(self.angle))),
            (text::ROW_SPACING_KEY, Some(Value::Dec(self.row_spacing))),
            (
                text::TEXT_BOX_KEY,
                self.text_box.map(|b| Value::Int(b.code())),
            ),
            (text::BOX_ACTIVE_KEY, Some(Value::Bool(self.box_active))),
            (
                text::BOX_WIDTH_KEY,
                Some(Value::Coord(self.align_box.width)),
            ),
            (
                text::BOX_HEIGHT_KEY,
                Some(Value::Coord(self.align_box.height)),
            ),
            (
                text::WIDTH_FIXED_KEY,
                Some(Value::Bool(self.align_box.width_fixed)),
            ),
            (
                text::HEIGHT_FIXED_KEY,
                Some(Value::Bool(self.align_box.height_fixed)),
            ),
            (text::FITTING_KEY, Some(Value::Bool(self.align_box.fitting))),
        ]);
        props
    }

    /// Whether the text has translations besides the input language.
    fn translated(&self) -> bool {
        self.content.0.keys().any(|l| *l != self.lang)
    }
}

impl AppState {
    /// The dialog for a new text: on nailboards and cable drawings in their project's font
    /// (HDOC-072).
    pub fn new_text_dialog(&self) -> TextDialog {
        let mut d = TextDialog::insert(self.lang.clone());
        if let (Some(p), Some(s)) = (self.selected_page, self.session())
            && seized_core::harness_board::document_of_page(&s.doc, p).is_some()
        {
            d.font = self
                .settings
                .int(seized_core::harness_project_prefs::FONT_SETTING);
        }
        d
    }
}

/// The dialog's contents; true when it closes.
pub fn text_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut TextDialog,
) -> bool {
    if d.asking {
        ui.label(i.tr("This text has translations. Remove them and make it language-neutral?"));
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(i.tr("Yes")).clicked() {
                let text = d.content.get_exact(&d.lang).unwrap_or("").to_string();
                d.content = MlText::single(Lang::new(""), text);
                close = finish(state, d);
            }
            if ui.button(i.tr("No")).clicked() {
                close = finish(state, d);
            }
        });
        return close;
    }
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.tab, Tab::Text, i.tr("Text"));
        ui.selectable_value(&mut d.tab, Tab::Format, i.tr("Format"));
    });
    ui.separator();
    crate::multi_user_ui::fields(ui, i, |ui| match d.tab {
        Tab::Text if d.special.is_some() => {
            let s = d.special.as_ref().expect("special");
            let (class, what) = match s {
                text::Special::Page(_) => (class::PAGE, "Page property"),
                text::Special::Project(_) => (class::PROJECT, "Project property"),
                text::Special::Function(..) => (seized_core::function::CLASS, "Function property"),
            };
            let name = state
                .session()
                .and_then(|x| x.registry.get(class, s.key()))
                .map_or_else(|| s.key().to_string(), |def| i.tr(&def.name).to_string());
            ui.label(format!("{}: {name}", i.tr(what)));
        }
        Tab::Text => {
            // GED-042: the status line of the dialog shows the input language.
            ui.weak(format!("{}: {}", i.tr("Input language"), d.lang.0));
            let before = d.content.get_exact(&d.lang).unwrap_or("").to_string();
            let mut entry = before.clone();
            let l = ui.label(i.tr("Text"));
            let r = ui
                .add(
                    crate::widgets::multiline(&mut entry)
                        .desired_rows(4)
                        .desired_width(320.0),
                )
                .labelled_by(l.id);
            if std::mem::take(&mut d.focus_text) {
                r.request_focus();
            }
            // GED-041: the field's menu has special characters and line breaks (UI-032).
            let marked = crate::widgets::marked_text(ui.ctx(), &r, &entry);
            crate::widgets::text_menu_with(&r, &mut entry, i, |ui| {
                if crate::translation_ui::exclude_item(ui, i, &marked, &d.excluded) {
                    crate::translation_ui::toggle_excluded(&mut d.excluded, &marked);
                    ui.close();
                }
            });
            crate::translation_ui::excluded_ui(ui, i, &mut d.excluded);
            // TRN-021: AutoComplete from the dictionary.
            if let Some(c) = crate::translation_ui::autocomplete(state, ui, &d.lang, &entry) {
                entry = c;
            }
            if entry != before {
                d.content.set(d.lang.clone(), entry);
            }
            ui.toggle_value(&mut d.translating, i.tr("Translate…"));
            if d.translating {
                let langs = state.translation_languages();
                crate::translation_ui::multilingual_panel(
                    state,
                    ui,
                    i,
                    &d.lang,
                    &langs,
                    &mut d.content,
                    &mut d.excluded,
                );
            }
            ui.checkbox(&mut d.no_translate, i.tr("Do not translate automatically"));
            ui.checkbox(&mut d.one_language, i.tr("One language (variable)"));
            ui.checkbox(&mut d.path_function_text, i.tr("Path function text"));
        }
        Tab::Format => {
            let slots: Vec<String> = (1..=text::FONT_SLOTS)
                .map(|n| {
                    state
                        .slot_family(n)
                        .unwrap_or_else(|| i.tr("Built-in font").to_string())
                })
                .collect();
            let layers = state
                .session()
                .map(|s| seized_core::layers::Layers::of(&s.doc));
            egui::Grid::new("text_format")
                .num_columns(2)
                .show(ui, |ui| {
                    // NEWS-008: the layer first, as it sets the other display properties.
                    let l = ui.label(i.tr("Layer"));
                    let name = |id: Option<i64>| match (id, &layers) {
                        (None, _) => i.tr("Default layer").to_string(),
                        (Some(id), Some(ls)) => ls
                            .get(id)
                            .map_or_else(|| id.to_string(), |l| l.name.clone()),
                        (Some(id), None) => id.to_string(),
                    };
                    egui::ComboBox::from_id_salt("text_layer")
                        .selected_text(name(d.layer))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut d.layer, None, name(None));
                            for l in layers.iter().flat_map(|ls| ls.iter()) {
                                ui.selectable_value(&mut d.layer, Some(l.id), &l.name);
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Font size"));
                    ui.add(
                        egui::DragValue::new(&mut d.size)
                            .speed(0.1)
                            .range(0.1..=1000.0)
                            .suffix(" mm"),
                    )
                    .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Font"));
                    // The slots in order, each with its font (GED-053).
                    let slot = |n: i64| {
                        let k = usize::try_from(n.clamp(1, text::FONT_SLOTS) - 1).unwrap_or(0);
                        format!("{}: {}", i.tr(text::FONT_LABELS[k]), slots[k])
                    };
                    egui::ComboBox::from_id_salt("text_font")
                        .selected_text(slot(d.font))
                        .show_ui(ui, |ui| {
                            for n in 1..=text::FONT_SLOTS {
                                ui.selectable_value(&mut d.font, n, slot(n));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut d.bold, i.tr("Bold"));
                        ui.checkbox(&mut d.italic, i.tr("Italic"));
                        ui.checkbox(&mut d.underline, i.tr("Underline"));
                    });
                    ui.end_row();
                    let l = ui.label(i.tr("Alignment"));
                    egui::ComboBox::from_id_salt("text_alignment")
                        .selected_text(i.tr(d.alignment.name()))
                        .show_ui(ui, |ui| {
                            for a in Alignment::ALL {
                                ui.selectable_value(&mut d.alignment, *a, i.tr(a.name()));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Angle"));
                    ui.add(egui::DragValue::new(&mut d.angle).speed(1.0).suffix("°"))
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Row spacing"));
                    ui.add(
                        egui::DragValue::new(&mut d.row_spacing)
                            .speed(0.1)
                            .range(0.1..=10.0),
                    )
                    .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Text box"));
                    let shown = d.text_box.map_or(i.tr("From layer"), |b| i.tr(b.name()));
                    egui::ComboBox::from_id_salt("text_box")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut d.text_box, None, i.tr("From layer"));
                            for b in TextBox::ALL {
                                ui.selectable_value(&mut d.text_box, Some(*b), i.tr(b.name()));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                });
            // GED-010, GED-055: the alignment box.
            ui.separator();
            ui.checkbox(&mut d.box_active, i.tr("Alignment box"));
            ui.add_enabled_ui(d.box_active, |ui| {
                let b = &mut d.align_box;
                egui::Grid::new("text_align_box")
                    .num_columns(2)
                    .show(ui, |ui| {
                        for (name, v) in [("Width", &mut b.width), ("Height", &mut b.height)] {
                            let l = ui.label(i.tr(name));
                            ui.add(
                                egui::DragValue::new(v)
                                    .speed(0.5)
                                    .range(0.0..=10000.0)
                                    .suffix(" mm"),
                            )
                            .labelled_by(l.id);
                            ui.end_row();
                        }
                    });
                ui.checkbox(&mut b.width_fixed, i.tr("Text width fixed"));
                ui.checkbox(&mut b.height_fixed, i.tr("Text height fixed"));
                ui.checkbox(&mut b.fitting, i.tr("Text fitting permitted"));
            });
        }
    });
    match crate::app::ok_cancel(ui, i, "OK") {
        // GED-042: excluding a translated text from translation asks first.
        Some(true) if d.no_translate && d.translated() => {
            d.asking = true;
            false
        }
        Some(true) => finish(state, d),
        Some(false) => true,
        None => false,
    }
}

/// An in-place editing frame on a text (GED-070): the content in the input language.
#[derive(Debug, Clone, PartialEq)]
pub struct DirectEdit {
    pub id: ObjectId,
    pub page: ObjectId,
    pub text: String,
    /// The frame takes the keyboard when it opens.
    pub focus: bool,
    /// The field has had the keyboard: losing it now (to a click elsewhere) ends editing.
    pub focused: bool,
    /// On a component, the placed property edited (GED-071).
    pub property: Option<seized_io::scene::PlacedRef>,
}

impl AppState {
    /// Opens the editing frame on text `id` (GED-070), or on the placed property `property`
    /// of component `id` when it is directly editable (GED-071); not on special texts,
    /// which show a property, nor in a read-only project. False when it does not open.
    pub fn start_direct_edit(
        &mut self,
        id: ObjectId,
        property: Option<seized_io::scene::PlacedRef>,
    ) -> bool {
        if !self.can_edit() {
            return false;
        }
        let Some(o) = self.session().and_then(|s| s.doc.get(id)) else {
            return false;
        };
        let Some(page) = o.parent else {
            return false;
        };
        let content = match &property {
            Some(seized_io::scene::PlacedRef {
                property: key,
                slot,
                ..
            }) if o.class == seized_core::function::CLASS => {
                if !seized_core::arrangement::directly_editable(key) {
                    return false;
                }
                if key == seized_core::symbol_starter::DT_KEY {
                    let doc = &self.session().expect("a project is open").doc;
                    seized_core::device_tag::displayed(
                        &seized_core::device_tag::blocks_of(o),
                        &seized_core::boxes::context(doc, o, &self.completion()),
                        &self.page_structure.syntax,
                        &seized_core::device_tag::DtSettings::from_settings(&self.settings),
                    )
                } else {
                    crate::property_panel::edit_text(
                        o.props.get(key, *slot),
                        &self.display_format(),
                    )
                }
            }
            // GED-071: the connection data a definition point gives.
            Some(seized_io::scene::PlacedRef {
                property: key,
                slot,
                ..
            }) if o.class == seized_core::definition_point::CLASS => {
                if !seized_core::connection_data::directly_editable(o, key) {
                    return false;
                }
                crate::property_panel::edit_text(o.props.get(key, *slot), &self.display_format())
            }
            Some(_) => return false,
            None if o.class != class::TEXT || text::Special::of(o).is_some() => return false,
            None => match o.get(text::CONTENT_KEY) {
                Some(Value::MlText(ml)) => text::in_language(ml, &self.lang),
                Some(Value::Text(t)) => t.clone(),
                _ => String::new(),
            },
        };
        self.direct_edit = Some(DirectEdit {
            id,
            page,
            text: content,
            focus: true,
            focused: false,
            property,
        });
        self.pending_direct_edit = None;
        true
    }

    /// The one selected text when the editor has the keys: what F2 edits in place (GED-070,
    /// like a spreadsheet cell).
    pub fn selected_text_for_direct_edit(&self) -> Option<ObjectId> {
        if !self.editor_has_keys() || !self.has_element_selection() {
            return None;
        }
        let [id] = self
            .element_selection
            .ids
            .iter()
            .copied()
            .collect::<Vec<_>>()[..]
        else {
            return None;
        };
        let o = self.session()?.doc.get(id)?;
        (o.class == class::TEXT && text::Special::of(o).is_none()).then_some(id)
    }

    /// Closes the editing frame, saving its text as the input language's entry of the
    /// content (other languages stay) or discarding it.
    pub fn finish_direct_edit(&mut self, save: bool) -> Result<(), String> {
        let Some(d) = self.direct_edit.take() else {
            return Ok(());
        };
        if !save {
            return Ok(());
        }
        if let Some(r) = &d.property {
            return self.finish_property_edit(&d, &r.property, r.slot);
        }
        let o = self
            .session()
            .and_then(|s| s.doc.get(d.id))
            .ok_or("the text no longer exists")?;
        let mut ml = match o.get(text::CONTENT_KEY) {
            Some(Value::MlText(ml)) => ml.clone(),
            _ => MlText::new(),
        };
        if text::in_language(&ml, &self.lang) == d.text {
            return Ok(());
        }
        ml.set(self.lang.clone(), d.text);
        let change = Change::set(d.id, text::CONTENT_KEY, Value::MlText(ml));
        let label = self.i18n.tr("Edit text").to_string();
        self.commit_on_page(d.page, label, vec![change])
    }
}

impl AppState {
    /// Writes a directly edited placed property (GED-071): the displayed DT by its blocks,
    /// after the DT syntax check (DEV-068), any other by its property type.
    fn finish_property_edit(&mut self, d: &DirectEdit, key: &str, slot: u16) -> Result<(), String> {
        use seized_core::device_tag::{self, DtSettings, SyntaxCheck};
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(d.id).ok_or("the function no longer exists")?;
        let changes = if key == seized_core::symbol_starter::DT_KEY {
            let syntax = self.page_structure.syntax.clone();
            let blocks = device_tag::from_displayed(
                &d.text,
                &seized_core::boxes::context(&s.doc, o, &self.completion()),
                &syntax,
                &DtSettings::from_settings(&self.settings),
            )
            .map_err(|e| e.to_string())?;
            let mut changes: Vec<Change> = blocks
                .iter()
                .filter(|(b, v)| o.text(b.key()) != v)
                .map(|(b, v)| Change::set(d.id, b.key(), Value::Text(v.clone())))
                .collect();
            if changes.is_empty() {
                return Ok(());
            }
            // As in the properties dialog: the syntax check, then identifiers typed into
            // the DT join their tables (PDAT-005).
            let values: Vec<(seized_core::identifier::Block, &str)> = blocks
                .iter()
                .filter(|(b, v)| *b != seized_core::identifier::Block::Device && !v.is_empty())
                .map(|(b, v)| (*b, v.as_str()))
                .collect();
            let p = self.project.as_ref().ok_or("no project is open")?;
            changes.extend(seized_core::identifier_db::register(
                &p.session.doc,
                p.root,
                &values,
                self.page_structure.placement,
            ));
            let violations =
                SyntaxCheck::from_settings(&self.settings).check_dt(Some(o), &blocks, &syntax);
            if !self.syntax_gate_with(violations, true) {
                return Ok(());
            }
            changes
        } else {
            let reg = seized_core::props::PropertyRegistry::shared();
            let def = reg
                .get(&o.class, key)
                .ok_or("not a property of this object")?;
            let current = o.props.get(key, slot);
            let fmt = self.display_format();
            if crate::property_panel::edit_text(current, &fmt) == d.text {
                return Ok(());
            }
            let value = seized_core::props::parse_typed(def, &d.text, current, &fmt)?;
            vec![Change::SetProp {
                id: d.id,
                key: key.to_string(),
                slot,
                value,
            }]
        };
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Edit property").to_string();
        self.commit_on_page(d.page, label, changes)
    }
}

/// The editing frame over its text in the editor of `page` (GED-070): Enter saves and
/// closes, Ctrl+Enter breaks the line, Esc discards, a click elsewhere saves.
pub fn direct_edit_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    view: &crate::canvas::CanvasView,
    page: ObjectId,
) {
    let Some((id, property)) = state
        .direct_edit
        .as_ref()
        .filter(|d| d.page == page)
        .map(|d| (d.id, d.property.clone()))
    else {
        return;
    };
    let Some(look) = state.page_content(page).and_then(|c| {
        c.items
            .iter()
            .find(|it| it.id == id && it.placed == property)
            .and_then(|it| it.text.clone())
    }) else {
        state.direct_edit = None;
        return;
    };
    let corners = look
        .corners()
        .map(|p| view.screen_of(egui::pos2(p.x as f32, p.y as f32)));
    let screen = egui::Rect::from_points(&corners);
    let i = state.i18n.clone();
    let Some(d) = state.direct_edit.as_mut() else {
        return;
    };
    let mut done = None;
    egui::Area::new(egui::Id::unique(("direct_edit", page)))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.left_top())
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let rows = d.text.lines().count().max(1);
                let r = ui.add(
                    crate::widgets::multiline(&mut d.text)
                        .desired_rows(rows)
                        .desired_width(screen.width().max(160.0)),
                );
                if std::mem::take(&mut d.focus) {
                    r.request_focus();
                }
                let name = i.tr("Edit text").to_string();
                ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
                // Special characters and line breaks (UI-032, GED-070).
                crate::widgets::text_menu(&r, &mut d.text, &i);
                let (enter, esc) = ui.input(|inp| {
                    let enter = inp.events.iter().any(|e| {
                        matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. }
                            if modifiers.is_none())
                    });
                    (enter, inp.key_pressed(egui::Key::Escape))
                });
                if r.has_focus() {
                    d.focused = true;
                    if enter {
                        // The frame's Enter: the editor must not also start editing the
                        // text's points (GED-005).
                        ui.input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                        done = Some(true);
                        ui.memory_mut(|m| m.surrender_focus(r.id));
                    }
                } else if d.focused && !egui::Popup::is_any_open(ui.ctx()) {
                    // The field let go of the keyboard, not to its own menu: Esc discards
                    // (and is the frame's, not the editor's), anything else saves.
                    if esc {
                        ui.input_mut(|inp| {
                            inp.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                        });
                    }
                    done = Some(!esc);
                }
            });
        });
    if let Some(save) = done
        && let Err(e) = state.finish_direct_edit(save)
    {
        state.status = e;
    }
}

/// The special text dialog (GED-009): which page or project property the text shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpecialDialog {
    /// A project property, else a page property.
    pub project: bool,
    pub key: Option<String>,
    pub find: String,
}

/// The special text dialog's contents; true when it closes. OK places the text.
pub fn special_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SpecialDialog,
) -> bool {
    ui.horizontal(|ui| {
        if ui
            .radio_value(&mut d.project, false, i.tr("Page property"))
            .changed()
            | ui.radio_value(&mut d.project, true, i.tr("Project property"))
                .changed()
        {
            d.key = None;
        }
    });
    let l = ui.label(i.tr("Find property"));
    ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
    let class = if d.project {
        class::PROJECT
    } else {
        class::PAGE
    };
    let find = d.find.to_lowercase();
    let mut defs: Vec<(String, String)> = state
        .session()
        .map(|s| {
            s.registry
                .listed(class)
                .filter(|def| def.value_type != seized_core::value::ValueType::Shape)
                .map(|def| (i.tr(&def.name).to_string(), def.key.clone()))
                .filter(|(name, _)| find.is_empty() || name.to_lowercase().contains(&find))
                .collect()
        })
        .unwrap_or_default();
    defs.sort();
    egui::ScrollArea::vertical()
        .max_height(280.0)
        .show(ui, |ui| {
            for (name, key) in defs {
                let on = d.key.as_ref() == Some(&key);
                if ui.selectable_label(on, name).clicked() {
                    d.key = Some(key);
                }
            }
        });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let Some(key) = d.key.clone() else {
                state.status = i.tr("Choose a property").to_string();
                return false;
            };
            let special = if d.project {
                text::Special::Project(key)
            } else {
                text::Special::Page(key)
            };
            state.start_tool(crate::tools::Tool::PlaceText {
                props: vec![(text::SPECIAL_KEY, Value::Text(special.encode()))],
            });
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// OK: insert (placement follows) or change the text. True: the dialog closes.
fn finish(state: &mut AppState, d: &TextDialog) -> bool {
    match d.target {
        TextTarget::Insert => {
            let props = d
                .props()
                .into_iter()
                .filter_map(|(k, v)| v.map(|v| (k, v)))
                .collect();
            state.start_tool(crate::tools::Tool::PlaceText { props });
        }
        TextTarget::Edit(id) => {
            if let Err(e) = state.change_text(id, d.props()) {
                state.status = e;
                return false;
            }
        }
    }
    true
}

impl AppState {
    /// Opens the text dialog on text `id` (double-click, GED-042); a hyperlink's dialog on
    /// a hyperlink (GED-046).
    pub fn open_text(&mut self, id: ObjectId) {
        if self.open_hyperlink_dialog(id) {
            return;
        }
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return;
        };
        let Some(o) = doc.get(id).filter(|o| o.class == class::TEXT) else {
            return;
        };
        let layers = Layers::of(doc);
        let Some(look) = text::TextLook::of(o, layers.of_element(o), &self.lang) else {
            return;
        };
        let d = TextDialog::edit(o, &look, self.lang.clone());
        self.dialog = Some(crate::state::Dialog::Text(d));
    }

    /// Fits texts in their alignment boxes (GED-010): the selected texts, or with no
    /// element selected every text on the pages selected in the navigator. Eligible texts
    /// too large for their box get the font size that fits, as one undoable step. Returns
    /// how many changed, and how many of those are now smaller than the project's minimum
    /// font size (GED-048).
    pub fn fit_texts(&mut self) -> Result<(usize, usize), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let texts: Vec<&seized_core::object::Object> = if self.has_element_selection() {
            self.element_selection
                .ids
                .iter()
                .filter_map(|id| doc.get(*id))
                .collect()
        } else {
            self.selection()
                .into_iter()
                .flat_map(|page| seized_core::graphics::elements(doc, page))
                .collect()
        };
        let layers = Layers::of(doc);
        let min = self.settings.dec("project.graphics.min_font_size");
        let mut small = 0;
        let mut pages = Vec::new();
        let mut changes = Vec::new();
        // DEV-054: components only when placed on a page.
        let components: Vec<&seized_core::object::Object> = texts
            .iter()
            .copied()
            .filter(|o| {
                o.class == seized_core::function::CLASS
                    && o.parent
                        .and_then(|p| doc.get(p))
                        .is_some_and(|p| p.class == class::PAGE)
            })
            .collect();
        for o in texts.into_iter().filter(|o| o.class == class::TEXT) {
            let Some(size) = text::fitted_size(o, layers.of_element(o), &self.lang) else {
                continue;
            };
            small += usize::from(size < min);
            changes.push(Change::SetProp {
                id: o.id,
                key: text::SIZE_KEY.into(),
                slot: 0,
                value: Some(Value::Coord(size)),
            });
            if let Some(page) = o.parent.filter(|p| !pages.contains(p)) {
                pages.push(page);
            }
        }
        // DEV-054: placed property texts of placed components with the fitting settings.
        let derived = self.derived().ok_or("no project is open")?;
        let fmt = self.display_format();
        let property_layer = layers.get(seized_core::layers::FUNCTION_TEXTS);
        for o in components {
            let Some(a) = o
                .get(seized_core::arrangement::KEY)
                .and_then(Value::as_text)
                .and_then(seized_core::arrangement::Arrangement::from_text)
            else {
                continue;
            };
            let fitted = seized_core::arrangement::fitted(
                &a,
                |p| {
                    seized_core::derived::value(&derived, o, &p.property, p.slot)
                        .map(|v| v.display(&fmt))
                        .unwrap_or_default()
                },
                |p| {
                    p.size
                        .unwrap_or(property_layer.map_or(2.5, |l| l.font_size))
                },
            );
            let Some(fitted) = fitted else { continue };
            for (before, after) in a.properties.iter().zip(&fitted.properties) {
                if let Some(size) = after.size.filter(|_| after.size != before.size) {
                    small += usize::from(size < min);
                }
            }
            changes.push(Change::set(
                o.id,
                seized_core::arrangement::KEY,
                Value::Text(fitted.to_text()),
            ));
            if let Some(page) = o.parent.filter(|p| !pages.contains(p)) {
                pages.push(page);
            }
        }
        drop(derived);
        let n = changes.len();
        if n == 0 {
            return Ok((0, 0));
        }
        let (user, now) = (self.editor(), self.env.now());
        let edit = seized_core::command::Edit {
            user: changes,
            system: pages
                .iter()
                .flat_map(|p| seized_core::page::touch(*p, &user, now))
                .collect(),
        };
        let label = self.i18n.tr("Fit texts in alignment boxes").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_edit(&label, edit)
            .map_err(|e| e.to_string())?;
        Ok((n, small))
    }

    /// A pick of the dock command (GED-031): the first picks the text to dock, the second
    /// its main text, which docks it where it is now.
    pub(crate) fn dock_pick(
        &mut self,
        page: ObjectId,
        p: seized_geom::Point,
        tol: f64,
        first: Option<ObjectId>,
    ) -> Result<(), String> {
        let content = self.page_content(page).ok_or("the page no longer exists")?;
        let Some(hit) = content.hit(p, tol).filter(|it| it.text.is_some()) else {
            self.status = self.i18n.tr("Pick a text").to_string();
            return Ok(());
        };
        let Some(first) = first else {
            self.tools.active = crate::tools::Tool::DockText { text: Some(hit.id) };
            return Ok(());
        };
        if hit.id == first {
            return Ok(());
        }
        // GED-025: a docked text and its main text belong to the same group.
        let doc = &self.session().ok_or("no project is open")?.doc;
        let group = |id| doc.get(id).and_then(seized_core::groups::group_of);
        if group(first) != group(hit.id) {
            self.status = self
                .i18n
                .tr("A docked text and its main text must be in the same group")
                .to_string();
            return Ok(());
        }
        let look = content
            .items
            .iter()
            .find(|it| it.id == first)
            .and_then(|it| it.text.as_ref())
            .ok_or("the text no longer exists")?;
        let main = hit.text.as_ref().expect("a text");
        let changes = text::dock(look, hit.id, main)
            .into_iter()
            .map(|(key, value)| Change::SetProp {
                id: first,
                key: key.into(),
                slot: 0,
                value,
            })
            .collect();
        self.tools.cancel();
        let label = self.i18n.tr("Dock text").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Undocks the selected texts: each returns to where it was before (GED-031).
    pub fn undock_texts(&mut self) -> Result<(), String> {
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes: Vec<Change> = self
            .element_selection
            .ids
            .iter()
            .filter(|id| doc.get(**id).and_then(text::docked_to).is_some())
            .flat_map(|id| {
                text::undock()
                    .into_iter()
                    .map(|(key, value)| Change::SetProp {
                        id: *id,
                        key: key.into(),
                        slot: 0,
                        value,
                    })
            })
            .collect();
        let label = self.i18n.tr("Undock text").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Sets the dialog's properties on text `id` as one undoable step.
    fn change_text(
        &mut self,
        id: ObjectId,
        props: Vec<(&'static str, Option<Value>)>,
    ) -> Result<(), String> {
        let page = self
            .session()
            .and_then(|s| s.doc.get(id))
            .and_then(|o| o.parent)
            .ok_or("the text no longer exists")?;
        let changes = props
            .into_iter()
            .map(|(key, value)| Change::SetProp {
                id,
                key: key.into(),
                slot: 0,
                value,
            })
            .collect();
        let label = self.i18n.tr("Text properties").to_string();
        self.commit_on_page(page, label, changes)
    }
}

#[cfg(test)]
mod placed_tests {
    use crate::actions::tests::test_state;
    use seized_core::arrangement::{Arrangement, KEY, PlacedProperty};
    use seized_core::format::Choice;
    use seized_core::symbol::{Placeholder, VariantName};
    use seized_core::text::BoxRules;
    use seized_core::value::{MlText, Value};

    #[test]
    fn the_layer_comes_first_in_format() {
        // NEWS-008 AC: a text's properties list Layer first in its group; the text dialog
        // carries the layer too.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let (id, c) = seized_core::text::new_text(
            page,
            seized_geom::Point::new(10.0, 10.0),
            [(seized_core::text::CONTENT_KEY, Value::Text("x".into()))],
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![c])
            .unwrap();
        let rows = crate::property_panel::rows_for(
            &s,
            crate::property_panel::GridDoc::Project,
            seized_core::props::class::TEXT,
            &[id],
            crate::property_panel::Mode::All,
        );
        let layer = rows
            .iter()
            .position(|(d, _)| d.key == seized_core::layers::LAYER_KEY)
            .expect("texts have a layer");
        let category = &rows[layer].0.category;
        let first = rows
            .iter()
            .position(|(d, _)| &d.category == category)
            .unwrap();
        assert_eq!(first, layer, "Layer leads {category}");
        s.open_text(id);
        let Some(crate::state::Dialog::Text(mut d)) = s.dialog.take() else {
            panic!("the text dialog opens")
        };
        assert_eq!(d.layer, None);
        d.layer = Some(seized_core::layers::GRAPHICS);
        assert!(d.props().contains(&(
            seized_core::layers::LAYER_KEY,
            Some(Value::Int(seized_core::layers::GRAPHICS))
        )));
    }

    #[test]
    fn placed_property_texts_fit_and_show_as_qr_codes() {
        // DEV-054: the fit command shrinks a placed component's property text into its
        // alignment box; shown as a QR code, the value is drawn as one in the box.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k1 = s
            .place_symbol(
                page,
                seized_geom::Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                VariantName::A,
            )
            .unwrap();
        let mut p = PlacedProperty::of(&Placeholder {
            property: seized_core::function::FUNCTION_TEXT_KEY.into(),
            slot: 0,
            at: seized_geom::Point::new(0.0, -10.0),
            align: 0,
            angle: 0.0,
            rotated: None,
        });
        p.align_box = Some(BoxRules {
            width: 10.0,
            height: 3.0,
            width_fixed: true,
            height_fixed: true,
            fitting: true,
            ..Default::default()
        });
        let a = Arrangement {
            variant: VariantName::A,
            properties: vec![p],
        };
        let text = Value::MlText(MlText::single(
            s.lang.clone(),
            "a rather long function text",
        ));
        s.set_property(
            &[k1],
            seized_core::function::FUNCTION_TEXT_KEY,
            0,
            Some(text),
        )
        .unwrap();
        s.set_property(&[k1], KEY, 0, Some(Value::Text(a.to_text())))
            .unwrap();
        s.focus_page(page);
        let (n, _) = s.fit_texts().unwrap();
        assert_eq!(n, 1);
        let stored = |s: &crate::state::AppState| {
            Arrangement::from_text(s.session().unwrap().doc.get(k1).unwrap().text(KEY)).unwrap()
        };
        let size = stored(&s).properties[0].size.expect("fitted");
        assert!(size < 2.5, "{size}");
        // As a QR code: an item with the value in the box, no text.
        let mut qr = stored(&s);
        qr.properties[0].display = seized_core::form::Display::Qr.code();
        s.set_property(&[k1], KEY, 0, Some(Value::Text(qr.to_text())))
            .unwrap();
        let content = s.page_content(page).unwrap();
        assert!(
            content
                .items
                .iter()
                .any(|it| it.qr.as_deref() == Some("a rather long function text"))
        );
    }
}
