//! The form editor (T5.16, ADR-0075; spec MD-025, MD-035…040, MD-044): forms of the forms
//! folder opened as pages of a form-editing project beside the real one, edited with the
//! graphical editor's tools and the form's own elements (placeholder texts, special texts,
//! dynamic areas, next-form insertion points), checked and written back one file per form.
//! Closing saves every open form and makes the real project current again (MD-025).

use std::path::PathBuf;

use eframe::egui;
use seized_core::block_format::{BlockFormat, Element, PropertyElement};
use seized_core::command::Change;
use seized_core::form::{self, Area, AreaKind, Form, NextForm, PlaceholderText, SpecialText};
use seized_core::form_page;
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::page::PageRef;
use seized_core::props::{PropertyRegistry, class};
use seized_geom::{Point, Shape};
use seized_store::forms_store;

use crate::i18n::I18n;
use crate::state::AppState;

/// The form editor while forms are open.
#[derive(Debug, Clone, PartialEq)]
pub struct FormEditor {
    /// The editing project's file.
    pub editing: PathBuf,
    /// The project to return to.
    pub real: PathBuf,
}

/// An element placed by clicks (ADR-0075).
#[derive(Debug, Clone, PartialEq)]
pub enum FormItem {
    Placeholder(PlaceholderText),
    Special(SpecialText),
    NextForm(NextForm),
    /// A title block field of the plot frame being edited (ADR-0076): height and source.
    FrameField(f64, seized_core::plot_frame::Source),
    /// A column (true) or row text of the plot frame being edited (MD-037): the next index.
    FramePathText(bool),
    /// What is placed on the outline being edited (ADR-0250).
    Outline(crate::outline_ui::OutlineItem),
}

impl FormItem {
    pub fn label(&self) -> &'static str {
        match self {
            FormItem::Placeholder(_) => "Placeholder text",
            FormItem::Special(_) => "Special text",
            FormItem::NextForm(_) => "Insertion point of next form",
            FormItem::FrameField(..) => "Title block field",
            FormItem::FramePathText(true) => "Column text",
            FormItem::FramePathText(false) => "Row text",
            FormItem::Outline(item) => item.label(),
        }
    }

    /// What the status line asks for.
    pub fn prompt(&self) -> &'static str {
        match self {
            FormItem::Outline(item) => item.prompt(),
            _ => "Pick where it goes",
        }
    }

    /// What is drawn at the cursor while it is placed.
    pub fn preview(&self, cursor: Point) -> Vec<Shape> {
        match self {
            FormItem::Outline(item) => item.preview(cursor),
            _ => vec![Shape::Circle {
                center: cursor,
                radius: 0.5,
            }],
        }
    }

    /// The change placing it; none for what [`AppState::insert_form_item`] works out from
    /// the page.
    fn change(&self, page: ObjectId, at: Point) -> Option<Change> {
        Some(match self {
            FormItem::Placeholder(p) => {
                form_page::new_placeholder(page, &PlaceholderText { at, ..p.clone() })
            }
            FormItem::Special(s) => form_page::new_special(page, &SpecialText { at, ..s.clone() }),
            FormItem::NextForm(n) => form_page::new_next_form(page, &NextForm { at, ..n.clone() }),
            FormItem::FrameField(height, source) => {
                seized_core::frame_page::new_field(page, at, *height, source.clone())
            }
            FormItem::FramePathText(_) | FormItem::Outline(_) => return None,
        })
    }
}

/// The New form dialog (MD-035): name and form type; the properties dialog follows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewFormDialog {
    pub name: String,
    pub form_type: String,
    pub error: Option<String>,
}

/// The Open form dialog: the forms of the forms folder, several to open.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OpenFormDialog {
    pub names: Vec<String>,
    pub chosen: Vec<String>,
    /// The chosen forms are printed (PAGE-054) rather than only opened.
    pub print: bool,
    pub error: Option<String>,
}

/// The Copy form dialog (MD-035): one form, copied under a new name and opened.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CopyFormDialog {
    pub names: Vec<String>,
    pub source: String,
    pub target: String,
    pub error: Option<String>,
}

/// The form properties dialog (MD-038): the form's header on its page.
#[derive(Debug, Clone, PartialEq)]
pub struct FormPropertiesDialog {
    pub page: ObjectId,
    pub form: Form,
    /// "Combine in a line by", one property key per line (MD-051).
    pub combine: String,
    /// The symbols the graphic assignments may name (MD-041): the libraries of the project
    /// the forms are edited for.
    pub symbols: Vec<LibraryChoice>,
    /// The element of the page description format selected (MD-038: one at a time).
    pub description_selected: Option<usize>,
    pub error: Option<String>,
}

/// A library a graphic assignment may name, with its symbols (number, name, variants).
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryChoice {
    pub name: String,
    pub symbols: Vec<(u32, String, Vec<seized_core::symbol::VariantName>)>,
}

/// The placeholder text dialog (MD-036): Placement (data element, property, format) and
/// Format (size, alignment, angle, summation, alignment box, display).
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceholderDialog {
    /// The element edited; none: a new one, placed by clicks after OK.
    pub target: Option<ObjectId>,
    pub form_type: String,
    pub p: PlaceholderText,
    /// The placeholder selection's find field (MD-036): property names containing it.
    pub find: String,
    /// The category the property list is limited to; empty: all.
    pub category: String,
    pub format_editing: Option<Box<crate::format_editor::FormatEditor>>,
    pub error: Option<String>,
}

/// The special text dialog (MD-037): a project or page property.
#[derive(Debug, Clone, PartialEq)]
pub struct SpecialDialog {
    pub target: Option<ObjectId>,
    pub s: SpecialText,
    pub find: String,
    pub error: Option<String>,
}

/// The insertion point of next form dialog (MD-040).
#[derive(Debug, Clone, PartialEq)]
pub struct NextFormDialog {
    pub target: Option<ObjectId>,
    /// The main form's type, limiting the next form's (MD-027).
    pub main_type: String,
    pub n: NextForm,
    /// The forms of the chosen report type.
    pub forms: Vec<String>,
    /// The sort properties, one per line.
    pub sort: String,
    pub error: Option<String>,
}

/// The dynamic area dialog (MD-039): its options and the placeholder texts assigned to it.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaDialog {
    pub target: ObjectId,
    pub area: Area,
    pub placeholders: Vec<String>,
    pub error: Option<String>,
}

/// Messages of a form check (MD-044), to read or save as a log.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormMessages {
    pub messages: Vec<String>,
    pub error: Option<String>,
}

/// A new placeholder: the first data element of `form_type`, its first listed property.
pub fn default_placeholder(form_type: &str) -> PlaceholderText {
    let element = form::form_type(form_type)
        .and_then(|t| t.elements.first())
        .map_or_else(String::new, |e| e.key.clone());
    PlaceholderText {
        at: Point::new(0.0, 0.0),
        element,
        index: 0,
        format: BlockFormat::default(),
        size: 2.5,
        align: 0,
        angle: 0.0,
        summation: form::Summation::None.code(),
        add_up_in_row: false,
        replace_identical: false,
        all_connections: false,
        form_positions: 0,
        alignment_box: None,
        display: form::Display::Text.code(),
        graphic: None,
    }
}

/// A format of the single property `key` (index `slot`).
pub fn property_format(key: &str, slot: u16) -> BlockFormat {
    BlockFormat {
        elements: vec![Element::Property(PropertyElement {
            path: Vec::new(),
            key: key.into(),
            slot,
            options: Default::default(),
        })],
        ..Default::default()
    }
}

/// The single property a format shows when it is just one, as the placeholder selection
/// offers it.
fn single_property(f: &BlockFormat) -> Option<&str> {
    match f.elements.as_slice() {
        [Element::Property(p)] if p.path.is_empty() => Some(&p.key),
        _ => None,
    }
}

impl AppState {
    fn form_editing_dir(&self) -> PathBuf {
        self.config.root.join("form-editing")
    }

    /// Whether the form-editing project is the current one.
    pub fn editing_forms(&self) -> bool {
        match (&self.form_editor, &self.project) {
            (Some(e), Some(p)) => p.path == e.editing,
            _ => false,
        }
    }

    /// Makes the form-editing project current, creating it beside the open project
    /// (ADR-0075): forms need an open project (MD-025), whose settings they edit with.
    fn enter_form_editor(&mut self) -> Result<(), String> {
        if let Some(e) = &self.form_editor {
            let editing = e.editing.clone();
            return self.make_current(&editing);
        }
        let dir = self.form_editing_dir();
        let (editing, real) =
            self.create_editing_project(&dir, "Forms", "forms are edited beside a project")?;
        self.form_editor = Some(FormEditor { editing, real });
        Ok(())
    }

    /// The page of the form-editing project holding form `name`.
    pub fn form_page(&self, name: &str) -> Option<ObjectId> {
        if !self.editing_forms() {
            return None;
        }
        let doc = &self.session()?.doc;
        doc.of_class(class::PAGE)
            .find(|p| PageRef(p).name() == name && !p.text(form_page::FORM_KEY).is_empty())
            .map(|p| p.id)
    }

    /// The selected page when it is a form being edited.
    pub fn current_form_page(&self) -> Option<ObjectId> {
        if !self.editing_forms() {
            return None;
        }
        let page = self.selected_page?;
        let o = self.session()?.doc.get(page)?;
        (!o.text(form_page::FORM_KEY).is_empty()).then_some(page)
    }

    /// The type of the form on the selected page.
    pub fn current_form_type(&self) -> Option<String> {
        let page = self.current_form_page()?;
        form_page::header_of(&self.session()?.doc, page)
            .ok()
            .map(|f| f.form_type)
    }

    /// The forms of the forms folder, the delivered ones installed first (ADR-0191) so
    /// they can be opened, edited and copied there. A folder that cannot be written still
    /// lists what it has; reports fall back on the built-in forms.
    pub fn form_names(&self) -> Vec<String> {
        let _ = forms_store::install_delivered(&self.forms_dir);
        forms_store::list(&self.forms_dir)
    }

    /// Opens forms `names` of the forms folder, one page each; the first is shown. A form
    /// open already is shown as it is.
    pub fn open_forms(&mut self, names: &[String]) -> Result<(), String> {
        let forms: Vec<Form> = names
            .iter()
            .map(|n| forms_store::load(&self.forms_dir, n))
            .collect::<Result<_, _>>()?;
        self.enter_form_editor()?;
        let mut first = None;
        for f in &forms {
            let page = match self.form_page(&f.name) {
                Some(p) => p,
                None => self.open_form_page(f)?,
            };
            first.get_or_insert(page);
        }
        if let Some(page) = first {
            self.open_page(page);
        }
        Ok(())
    }

    /// Opens forms `names` and the print dialog on their pages (PAGE-054): their preview and
    /// printing are the editing project's pages'.
    pub fn print_forms(&mut self, names: &[String]) -> Result<(), String> {
        if names.is_empty() {
            return Err("Choose the forms to print".into());
        }
        self.open_forms(names)?;
        let pages: Vec<ObjectId> = names.iter().filter_map(|n| self.form_page(n)).collect();
        self.extra_selection = pages.into_iter().collect();
        self.dialog = Some(crate::state::Dialog::Print(Box::new(self.print_dialog())));
        Ok(())
    }

    /// Opens `form` as a page of the form-editing project; its id.
    fn open_form_page(&mut self, form: &Form) -> Result<ObjectId, String> {
        let (creator, now, st) = self.page_making();
        let lang = self.lang.clone();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let spec = seized_core::page::NewPage {
            name: form.name.clone(),
            page_type: seized_core::PageType::Graphics,
            description: Some((
                seized_core::value::Lang::new(""),
                form::form_type(&form.form_type)
                    .map_or_else(|| form.form_type.clone(), |t| t.name.clone()),
            )),
            structure: Vec::new(),
            grid_mm: Some(seized_core::PageType::Graphics.default_grid_mm()),
            plot_frame: None,
            document: None,
            creator,
            now,
        };
        let (id, mut changes) = seized_core::page::create_page(&p.session.doc, p.root, &spec, &st)
            .map_err(|e| e.to_string())?;
        changes.extend(form_page::page_changes(id, form, &lang));
        p.session
            .commit_permanent(changes)
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// Creates form `name` of type `form_type` from the standard template (MD-025: no
    /// template question), stores its file and opens it (MD-035); its page.
    pub fn new_form(&mut self, name: &str, form_type: &str) -> Result<ObjectId, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter the form's name".into());
        }
        if form::form_type(form_type).is_none() {
            return Err("Choose the form type".into());
        }
        if forms_store::file(&self.forms_dir, name).exists() {
            return Err(format!("A form {name} exists already"));
        }
        let form = Form::new(name, form_type);
        forms_store::save(&self.forms_dir, &form)?;
        self.open_forms(&[name.to_string()])?;
        self.form_page(name).ok_or("the form did not open".into())
    }

    /// Copies form `source` as `target` with everything it holds, and opens the copy
    /// (MD-035); the original is unchanged.
    pub fn copy_form(&mut self, source: &str, target: &str) -> Result<(), String> {
        let target = target.trim();
        if target.is_empty() {
            return Err("Enter the copy's name".into());
        }
        if forms_store::file(&self.forms_dir, target).exists() {
            return Err(format!("A form {target} exists already"));
        }
        let mut form = forms_store::load(&self.forms_dir, source)?;
        form.name = target.to_string();
        forms_store::save(&self.forms_dir, &form)?;
        self.open_forms(&[target.to_string()])
    }

    /// The forms open in the editor: page and form as drawn, in page order.
    fn open_form_list(&self) -> Result<Vec<(ObjectId, Form)>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut pages: Vec<&seized_core::object::Object> = doc
            .of_class(class::PAGE)
            .filter(|p| !p.text(form_page::FORM_KEY).is_empty())
            .collect();
        pages.sort_by_key(|p| p.id);
        pages
            .into_iter()
            .map(|p| Ok((p.id, form_page::form_of(doc, p.id, &self.lang)?)))
            .collect()
    }

    /// Checks every open form, repairing what the check repairs, and writes it to the forms
    /// folder (MD-025); the check's messages, each led by its form's name.
    pub fn save_forms(&mut self) -> Result<Vec<String>, String> {
        self.check_master_data_right()?;
        let e = self
            .form_editor
            .clone()
            .ok_or("the form editor is not open")?;
        if !self.editing_forms() {
            self.make_current(&e.editing)?;
        }
        let mut messages = Vec::new();
        for (page, mut form) in self.open_form_list()? {
            form.graphics
                .labels
                .extend(self.macro_property_labels(page));
            let doc = &self.session().ok_or("no project is open")?.doc;
            for (kind, n) in form_page::not_kept(doc, page) {
                messages.push(format!("{}: {n} × {kind} not kept in forms", form.name));
            }
            messages.extend(
                form.check()
                    .into_iter()
                    .map(|m| format!("{}: {m}", form.name)),
            );
            // EDT-058: the definitions of the user-defined properties it uses go with it.
            form.properties.clear();
            form.properties = self.used_property_configurations(&form.to_toml()?);
            let file = forms_store::save(&self.forms_dir, &form)?;
            // MD-005: the preview image beside the file.
            // NEWS-021: preview images need their own right.
            if self.may(seized_core::rights::GENERATE_PREVIEW_IMAGES)
                && let Err(e) =
                    self.write_preview(page, &crate::image_export_ui::preview_path(&file))
            {
                messages.push(format!("{}: {e}", form.name));
            }
        }
        Ok(messages)
    }

    /// The property texts of the macro-inserted functions on form page `page`, as the page
    /// shows them (MD-025: symbols become plain graphics without their property texts;
    /// macros keep theirs).
    fn macro_property_labels(&self, page: ObjectId) -> Vec<seized_core::symbol::Label> {
        use seized_core::format::Choice;
        let (Some(content), Some(doc)) = (self.page_content(page), self.session().map(|s| &s.doc))
        else {
            return Vec::new();
        };
        content
            .items
            .iter()
            .filter(|it| it.placed.is_some())
            .filter(|it| {
                doc.get(it.id).is_some_and(|o| {
                    o.class == seized_core::function::CLASS
                        && seized_core::macros::placed_of(doc, o).is_some()
                })
            })
            .filter_map(|it| {
                let look = it.text.as_ref()?;
                Some(seized_core::symbol::Label {
                    text: look.lines.join("\n"),
                    at: look.at,
                    size: look.size,
                    align: look.alignment.code(),
                })
            })
            .collect()
    }

    /// Checks the form on the selected page without changing it (MD-044).
    pub fn check_current_form(&self) -> Result<Vec<String>, String> {
        let page = self.current_form_page().ok_or("Open a form first")?;
        let mut form = form_page::form_of(
            &self.session().ok_or("no project is open")?.doc,
            page,
            &self.lang,
        )?;
        Ok(form.check())
    }

    /// Saves every open form and closes the editor (MD-025): its project goes and the real
    /// project is current again; the check's messages.
    pub fn close_form_editor(&mut self) -> Result<Vec<String>, String> {
        let messages = self.save_forms()?;
        let e = self
            .form_editor
            .take()
            .ok_or("the form editor is not open")?;
        let dir = self.form_editing_dir();
        self.close_editing_project(&e.editing, &e.real, &dir)?;
        Ok(messages)
    }

    /// The form properties dialog of the form on the selected page (MD-038).
    pub fn form_properties_dialog(&self) -> Result<FormPropertiesDialog, String> {
        let page = self.current_form_page().ok_or("Open a form first")?;
        let form = form_page::header_of(&self.session().ok_or("no project is open")?.doc, page)?;
        Ok(FormPropertiesDialog {
            page,
            combine: form.combine_by.join("\n"),
            form,
            symbols: self.form_symbol_choices(),
            description_selected: None,
            error: None,
        })
    }

    /// The symbol libraries of the project the forms are edited for (MD-041: only symbols
    /// of libraries stored in the project are selectable), with their symbols.
    pub fn form_symbol_choices(&self) -> Vec<LibraryChoice> {
        use seized_core::project_symbols;
        let Some(real) = self.form_editor.as_ref().map(|e| e.real.clone()) else {
            return Vec::new();
        };
        let Some(p) = self.open_projects().find(|p| p.path == real) else {
            return Vec::new();
        };
        let doc = &p.session.doc;
        project_symbols::libraries(doc)
            .into_iter()
            .map(|l| LibraryChoice {
                symbols: project_symbols::symbols(doc, l.id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|s| {
                        (
                            s.number,
                            s.name.clone(),
                            s.variants.keys().copied().collect(),
                        )
                    })
                    .collect(),
                name: l.name,
            })
            .collect()
    }

    /// Stores the edited header (MD-038). The name stays the file's.
    pub fn apply_form_properties(&mut self, d: &FormPropertiesDialog) -> Result<(), String> {
        if form::form_type(&d.form.form_type).is_none() {
            return Err("Choose the form type".into());
        }
        if d.form.row_height == 0.0 {
            return Err("The row height may not be 0".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let name = form_page::header_of(doc, d.page)?.name;
        let form = Form {
            name,
            combine_by: d
                .combine
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect(),
            ..d.form.clone()
        };
        let label = self.i18n.tr("Form properties").to_string();
        self.commit_on_page(d.page, label, vec![form_page::set_header(d.page, &form)])
    }

    /// Inserts `item` at `at` on form page `page` (MD-036, MD-037, MD-040).
    pub fn insert_form_item(
        &mut self,
        page: ObjectId,
        at: Point,
        item: &FormItem,
    ) -> Result<(), String> {
        if let FormItem::Outline(item) = item {
            return self.insert_outline_item(page, at, item);
        }
        let label = self.i18n.tr(item.label()).to_string();
        let change = match item {
            // MD-037: a new column or row text designates the next path without one.
            FormItem::FramePathText(column) => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let texts: Vec<seized_core::frame_page::PathText> = doc
                    .children(page)
                    .filter_map(seized_core::frame_page::path_text)
                    .map(|(t, _)| t)
                    .filter(|t| t.column == *column)
                    .collect();
                let index = (0..)
                    .find(|k| texts.iter().all(|t| t.index != *k))
                    .unwrap_or(0);
                let height = texts.first().map_or(2.2, |t| t.height);
                seized_core::frame_page::new_path_text(
                    page,
                    at,
                    seized_core::frame_page::PathText {
                        column: *column,
                        index,
                        height,
                    },
                )
            }
            _ => item.change(page, at).ok_or("Nothing to insert")?,
        };
        self.commit_on_page(page, label, vec![change])
    }

    /// Inserts a dynamic area of `kind` with rectangle `shape` on form page `page` (MD-039).
    /// A form with areas is dynamic.
    pub fn insert_form_area(
        &mut self,
        page: ObjectId,
        kind: AreaKind,
        shape: &Shape,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut header = form_page::header_of(doc, page)?;
        let blank = Area {
            kind: kind.code(),
            top: 0.0,
            height: 0.0,
            reuse_for_new_column: false,
            no_line_feed: false,
            sort_headers: 0,
            new_column_per_device: false,
            left: 0.0,
            width: 0.0,
            distribution: 0,
            condition: Default::default(),
        };
        let area = form_page::area_from(&blank, shape);
        let mut changes = vec![form_page::new_area(page, &area)];
        if header.handling() != form::Handling::Dynamic {
            header.handling = form::Handling::Dynamic.code();
            changes.push(form_page::set_header(page, &header));
        }
        let label = self.i18n.tr(kind.name()).to_string();
        self.commit_on_page(page, label, changes)
    }

    /// The dialog editing form element `id` on a double-click (MD-036, MD-037, MD-039,
    /// MD-040); none for other elements.
    pub fn form_element_dialog(&self, id: ObjectId) -> Option<crate::state::Dialog> {
        use crate::state::Dialog;
        let doc = &self.session()?.doc;
        let o = doc.get(id)?;
        // ADR-0076: a plot frame's title block field opens its dialog too.
        if o.class == seized_core::frame_page::FIELD_CLASS {
            return self.field_dialog(id).map(Dialog::FrameField);
        }
        // ADR-0250: so do an outline's definition points and NC records.
        if seized_core::outline_page::is_outline_element(o) {
            return self.outline_element_dialog(id);
        }
        let page = o.parent?;
        let form_type = form_page::header_of(doc, page).ok()?.form_type;
        Some(match o.class.as_str() {
            form_page::PLACEHOLDER_CLASS => Dialog::FormPlaceholder(Box::new(PlaceholderDialog {
                target: Some(id),
                form_type,
                p: form_page::placeholder(o).ok()?,
                find: String::new(),
                category: String::new(),
                format_editing: None,
                error: None,
            })),
            form_page::SPECIAL_CLASS => Dialog::FormSpecial(SpecialDialog {
                target: Some(id),
                s: form_page::special(o).ok()?,
                find: String::new(),
                error: None,
            }),
            form_page::NEXT_FORM_CLASS => {
                let n = form_page::next_form(o).ok()?;
                Dialog::FormNextForm(Box::new(NextFormDialog {
                    target: Some(id),
                    forms: self.forms_named(&n.report_type),
                    sort: n.sort.join("\n"),
                    main_type: form_type,
                    n,
                    error: None,
                }))
            }
            form_page::AREA_CLASS => {
                let area = form_page::area(o).ok()?;
                let placeholders = form_page::in_area(doc, page, id)
                    .into_iter()
                    .filter_map(|p| form_page::label(doc.get(p)?, &form_type))
                    .collect();
                Dialog::FormArea(AreaDialog {
                    target: id,
                    area,
                    placeholders,
                    error: None,
                })
            }
            _ => return None,
        })
    }

    /// The master forms of type `report_type` (MD-040: the next form is chosen from them).
    pub(crate) fn forms_named(&self, report_type: &str) -> Vec<String> {
        self.form_names()
            .into_iter()
            .filter(|n| {
                forms_store::load(&self.forms_dir, n).is_ok_and(|f| f.form_type == report_type)
            })
            .collect()
    }

    /// Stores the data of form element `id`, keeping its position (or `p`'s for an
    /// element read with one).
    fn replace_form_element<T: serde::Serialize>(
        &mut self,
        id: ObjectId,
        value: &T,
        at: Point,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("The element is gone")?;
        let page = o.parent.ok_or("The element is on no page")?;
        let changes = form_page::replace(o, value, Shape::Point { at });
        let label = self.i18n.tr("Form element").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Applies the placeholder dialog: the element changed, or the placing started.
    pub fn apply_placeholder(&mut self, d: &PlaceholderDialog) -> Result<(), String> {
        if d.p.format.elements.is_empty() {
            return Err("Choose the property the placeholder shows".into());
        }
        let ok = form::form_type(&d.form_type)
            .is_some_and(|t| t.elements.iter().any(|e| e.key == d.p.element));
        if !ok {
            return Err("Choose a data element of the form type".into());
        }
        match d.target {
            Some(id) => self.replace_form_element(id, &d.p, d.p.at),
            None => {
                self.start_tool(crate::tools::Tool::FormElement(Box::new(
                    FormItem::Placeholder(d.p.clone()),
                )));
                Ok(())
            }
        }
    }

    /// Applies the special text dialog (MD-037). The last chosen property is suggested again.
    pub fn apply_special(&mut self, d: &SpecialDialog) -> Result<(), String> {
        if d.s.key.is_empty() {
            return Err("Choose the property".into());
        }
        self.last_special_text = Some(d.s.clone());
        match d.target {
            Some(id) => self.replace_form_element(id, &d.s, d.s.at),
            None => {
                self.start_tool(crate::tools::Tool::FormElement(Box::new(
                    FormItem::Special(d.s.clone()),
                )));
                Ok(())
            }
        }
    }

    /// Applies the next form dialog (MD-040).
    pub fn apply_next_form(&mut self, d: &NextFormDialog) -> Result<(), String> {
        if !form::next_form_types(&d.main_type).contains(&d.n.report_type.as_str()) {
            return Err("Choose a report type the main form allows".into());
        }
        if d.n.form.is_empty() {
            return Err("Choose the next form".into());
        }
        let n = NextForm {
            sort: d
                .sort
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect(),
            ..d.n.clone()
        };
        match d.target {
            Some(id) => self.replace_form_element(id, &n, n.at),
            None => {
                self.start_tool(crate::tools::Tool::FormElement(Box::new(
                    FormItem::NextForm(n),
                )));
                Ok(())
            }
        }
    }

    /// Applies the area dialog (MD-039): its options; its extent stays its rectangle's.
    pub fn apply_area(&mut self, d: &AreaDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(d.target).ok_or("The area is gone")?;
        let page = o.parent.ok_or("The area is on no page")?;
        let change = form_page::edit::<Area>(o, |a| {
            *a = Area {
                top: a.top,
                height: a.height,
                left: a.left,
                width: a.width,
                ..d.area.clone()
            };
        })?;
        let label = self.i18n.tr("Dynamic area").to_string();
        self.commit_on_page(page, label, vec![change])
    }

    /// "Assign objects to area" (MD-039): the selected placeholder texts move into the
    /// selected area.
    pub fn assign_to_form_area(&mut self) -> Result<(), String> {
        let page = self.current_form_page().ok_or("Open a form first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let selected = self.selection();
        let areas: Vec<ObjectId> = selected
            .iter()
            .copied()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == form_page::AREA_CLASS)
            })
            .collect();
        let [area] = areas.as_slice() else {
            return Err("Select the placeholder texts and one dynamic area".into());
        };
        let changes = form_page::assign_to_area(doc, &selected, *area)?;
        let label = self.i18n.tr("Assign objects to area").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// "Select associated objects" (MD-039): the selected area's placeholder texts become
    /// the selection.
    pub fn select_area_objects(&mut self) -> Result<(), String> {
        let page = self.current_form_page().ok_or("Open a form first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let area = self
            .selection()
            .into_iter()
            .find(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == form_page::AREA_CLASS)
            })
            .ok_or("Select a dynamic area")?;
        let ids = form_page::in_area(doc, page, area);
        self.extra_selection = ids.into_iter().collect();
        Ok(())
    }

    /// The mark commands (MD-039): the area of `kind` and its placeholder texts selected.
    pub fn mark_form_area(&mut self, kind: AreaKind) -> Result<(), String> {
        let page = self.current_form_page().ok_or("Open a form first")?;
        let ids = form_page::mark(&self.session().ok_or("no project is open")?.doc, page, kind);
        if ids.is_empty() {
            return Err(format!("The form has no {}", kind.name()));
        }
        self.extra_selection = ids.into_iter().collect();
        Ok(())
    }

    /// The placeholder dialog for a new placeholder on the selected form.
    pub fn new_placeholder_dialog(&self) -> Result<PlaceholderDialog, String> {
        let form_type = self.current_form_type().ok_or("Open a form first")?;
        Ok(PlaceholderDialog {
            target: None,
            p: default_placeholder(&form_type),
            form_type,
            find: String::new(),
            category: String::new(),
            format_editing: None,
            error: None,
        })
    }

    /// The special text dialog for a new one: the last chosen property and settings
    /// suggested again (MD-037).
    pub fn new_special_dialog(&self) -> Result<SpecialDialog, String> {
        self.current_form_page().ok_or("Open a form first")?;
        Ok(SpecialDialog {
            target: None,
            s: self.last_special_text.clone().unwrap_or(SpecialText {
                at: Point::new(0.0, 0.0),
                page: false,
                key: String::new(),
                size: 2.5,
                align: 0,
            }),
            find: String::new(),
            error: None,
        })
    }

    /// The next form dialog for a new insertion point (MD-040).
    pub fn new_next_form_dialog(&self) -> Result<NextFormDialog, String> {
        let main_type = self.current_form_type().ok_or("Open a form first")?;
        let report_type = form::next_form_types(&main_type)
            .first()
            .copied()
            .unwrap_or_default()
            .to_string();
        Ok(NextFormDialog {
            target: None,
            forms: self.forms_named(&report_type),
            n: NextForm {
                at: Point::new(0.0, 0.0),
                report_type,
                form: String::new(),
                filter: None,
                sort: Vec::new(),
                new_page: true,
            },
            main_type,
            sort: String::new(),
            error: None,
        })
    }
}

/// The New form dialog; true when it closes.
pub fn new_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut NewFormDialog,
) -> bool {
    egui::Grid::new("new_form").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Form type"));
        form_type_combo(ui, i, "new_form_type", &mut d.form_type).labelled_by(l.id);
        ui.end_row();
    });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.new_form(&d.name, &d.form_type) {
            Ok(_) => {
                // MD-035: the properties dialog opens on a new form.
                match state.form_properties_dialog() {
                    Ok(p) => state.dialog = Some(crate::state::Dialog::FormProperties(Box::new(p))),
                    Err(e) => state.status = e,
                }
                true
            }
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

fn form_type_combo(ui: &mut egui::Ui, i: &I18n, salt: &str, value: &mut String) -> egui::Response {
    let shown = form::form_type(value).map_or_else(String::new, |t| i.tr(&t.name).to_string());
    egui::ComboBox::from_id_salt(salt)
        .selected_text(shown)
        .width(260.0)
        .show_ui(ui, |ui| {
            for t in form::form_types() {
                ui.selectable_value(value, t.key.clone(), i.tr(&t.name));
            }
        })
        .response
}

/// The Open form dialog; true when it closes.
pub fn open_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut OpenFormDialog,
) -> bool {
    if d.names.is_empty() {
        ui.label(i.tr("The forms folder has no forms"));
    }
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            for n in &d.names {
                let mut on = d.chosen.contains(n);
                if ui.checkbox(&mut on, n).changed() {
                    d.chosen.retain(|c| c != n);
                    if on {
                        d.chosen.push(n.clone());
                    }
                }
            }
        });
    crate::backstage::show_error(ui, &d.error);
    let ok = if d.print { "Print" } else { "Open" };
    match crate::app::ok_cancel(ui, i, ok) {
        Some(true) if d.print => match state.print_forms(&d.chosen) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(true) => match state.open_forms(&d.chosen) {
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

/// The Copy form dialog; true when it closes.
pub fn copy_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut CopyFormDialog,
) -> bool {
    egui::Grid::new("copy_form").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Form"));
        egui::ComboBox::from_id_salt("copy_form_source")
            .selected_text(d.source.clone())
            .show_ui(ui, |ui| {
                for n in &d.names {
                    ui.selectable_value(&mut d.source, n.clone(), n);
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("New name"));
        ui.text_edit_singleline(&mut d.target).labelled_by(l.id);
        ui.end_row();
    });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Copy") {
        Some(true) => match state.copy_form(&d.source, &d.target) {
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

/// The form properties dialog (MD-038); true when it closes.
pub fn properties_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut FormPropertiesDialog,
) -> bool {
    let f = &mut d.form;
    egui::Grid::new("form_properties")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("Name"));
            ui.label(&f.name);
            ui.end_row();
            let l = ui.label(i.tr("Form type"));
            form_type_combo(ui, i, "form_properties_type", &mut f.form_type).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Description"));
            ui.text_edit_singleline(&mut f.description)
                .labelled_by(l.id);
            ui.end_row();
            choice_row(
                ui,
                i,
                "Form handling",
                "form_handling",
                &mut f.handling,
                form::Handling::ALL,
            );
            choice_row(
                ui,
                i,
                "Orientation",
                "form_orientation",
                &mut f.orientation,
                form::Orientation::ALL,
            );
            for (label, v) in [("Columns", &mut f.columns), ("Rows", &mut f.rows)] {
                let l = ui.label(i.tr(label));
                ui.add(egui::DragValue::new(v).range(1..=500))
                    .labelled_by(l.id);
                ui.end_row();
            }
            for (label, v) in [
                ("Column width", &mut f.column_width),
                ("Row height", &mut f.row_height),
            ] {
                let l = ui.label(i.tr(label));
                ui.add(egui::DragValue::new(v).speed(0.5).suffix(" mm"))
                    .labelled_by(l.id);
                ui.end_row();
            }
            ui.label("");
            ui.checkbox(&mut f.adapt_row_height, i.tr("Adapt row height"));
            ui.checkbox(
                &mut f.replace_variable_values,
                i.tr("Replace variable values with text"),
            );
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut f.row_frames, i.tr("Frame around every row"));
            ui.end_row();
            // TRM-016: terminal diagrams and terminal-connection diagrams only.
            if matches!(
                f.form_type.as_str(),
                "terminal_diagram" | "terminal_connection_diagram"
            ) {
                ui.label("");
                ui.checkbox(
                    &mut f.point_specific,
                    i.tr("Connection point-specific output"),
                );
                ui.end_row();
            }
            // PDAT-056: the revision overview only.
            if f.form_type == seized_core::report::REVISION_OVERVIEW {
                ui.label("");
                ui.checkbox(&mut f.deleted_pages, i.tr("Output deleted pages"));
                ui.end_row();
            }
            // MD-033: the steps of connection diagrams.
            if form::CONNECTION_DIAGRAM_TYPES.contains(&f.form_type.as_str()) {
                let cd = &mut f.connection_diagram;
                for (side, name) in [(0, "external"), (1, "internal")] {
                    let l = ui.label(i.tr(&format!("Number of steps {name}")));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut cd.steps[side]).range(0..=99))
                            .on_hover_text(i.tr("0: the three steps the placeholders have"))
                            .labelled_by(l.id);
                        ui.label(i.tr("Interval"));
                        ui.add(
                            egui::DragValue::new(&mut cd.interval[side])
                                .range(-500.0..=500.0)
                                .suffix(" mm"),
                        );
                        ui.checkbox(&mut cd.table[side], i.tr("Targets in table form"));
                    });
                    ui.end_row();
                }
                for (v, label) in [
                    (&mut cd.all_targets, "Display all targets"),
                    (
                        &mut cd.connected_only_targets,
                        "Output only connected connection points at targets",
                    ),
                    (
                        &mut cd.track_all_devices,
                        "Target tracking across all devices",
                    ),
                ] {
                    ui.label("");
                    ui.checkbox(v, i.tr(label));
                    ui.end_row();
                }
                if f.form_type == "device_connection_diagram" {
                    ui.label("");
                    ui.checkbox(
                        &mut cd.connected_only_device,
                        i.tr("Output only connected connection points"),
                    );
                    ui.end_row();
                }
            }
            let l = ui.label(i.tr("Combine in a line by"));
            ui.add(crate::widgets::multiline(&mut d.combine))
                .on_hover_text(i.tr("One property per line"))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Separator for multiple entries"));
            ui.text_edit_singleline(&mut f.multiple_separator)
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Range separator"));
            ui.text_edit_singleline(&mut f.range_separator)
                .labelled_by(l.id);
            ui.end_row();
        });
    egui::CollapsingHeader::new(i.tr("Graphic assignments"))
        .id_salt("form_graphic_assignments")
        .show(ui, |ui| assignments_ui(ui, i, &d.symbols, &mut d.form));
    // EDT-049: the form's replacement tables, before the project's of the same index.
    egui::CollapsingHeader::new(i.tr("Replacement tables"))
        .id_salt("form_replacement_tables")
        .show(ui, |ui| {
            for n in 1..=form::FORM_TABLES {
                let has = d.form.tables.contains_key(&n);
                let mut on = has;
                ui.checkbox(&mut on, format!("{} {n}", i.tr("Table")));
                if on && !has {
                    d.form.tables.insert(n, Default::default());
                } else if !on && has {
                    d.form.tables.remove(&n);
                }
                if let Some(t) = d.form.tables.get_mut(&n) {
                    crate::format_editor::rows_ui(ui, i, &format!("form_table_{n}"), &mut t.rows);
                }
            }
        });
    egui::CollapsingHeader::new(i.tr("Format for automatic page description"))
        .id_salt("form_page_description")
        .show(ui, |ui| {
            use seized_core::form::DescriptionElement;
            let elements = &mut d.form.page_description;
            let kinds = DescriptionElement::kinds();
            description_ui(ui, i, &mut d.description_selected, elements, &kinds);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Separator between header objects"));
                let text = egui::TextEdit::singleline(&mut d.form.header_separator);
                ui.add(text.desired_width(60.0)).labelled_by(l.id);
            });
        });
    sub_forms_ui(state, ui, i, &mut d.form);
    conductors_ui(ui, i, &mut d.form);
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_form_properties(d) {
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

fn choice_row<C: Choice + PartialEq + Copy + 'static>(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    salt: &str,
    code: &mut i64,
    all: &[C],
) {
    let l = ui.label(i.tr(label));
    let current = C::from_code(*code);
    egui::ComboBox::from_id_salt(salt)
        .selected_text(i.tr(current.name()))
        .show_ui(ui, |ui| {
            for c in all {
                if ui.selectable_label(*c == current, i.tr(c.name())).clicked() {
                    *code = c.code();
                }
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
}

/// Which graphic a placeholder shows instead of text (MD-041).
fn graphic_source_ui(ui: &mut egui::Ui, i: &I18n, g: &mut Option<form::GraphicSource>) {
    use form::GraphicSource as G;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Graphic"));
        let shown = match g {
            None => i.tr("None (text)").to_string(),
            Some(G::Index(_)) => i.tr("Assignment: index to graphic").to_string(),
            Some(G::Definition) => i
                .tr("Assignment: function definition to graphic")
                .to_string(),
            Some(G::Property(_)) => i.tr("Assignment: property/value to graphic").to_string(),
            Some(G::Symbol) => i.tr("Symbol graphic").to_string(),
            Some(G::PartMacro) => i.tr("Macro of the part").to_string(),
        };
        egui::ComboBox::from_id_salt("placeholder_graphic")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(g, None, i.tr("None (text)"));
                if ui
                    .selectable_label(
                        matches!(g, Some(G::Index(_))),
                        i.tr("Assignment: index to graphic"),
                    )
                    .clicked()
                {
                    *g = Some(G::Index(1));
                }
                ui.selectable_value(
                    g,
                    Some(G::Definition),
                    i.tr("Assignment: function definition to graphic"),
                );
                if ui
                    .selectable_label(
                        matches!(g, Some(G::Property(_))),
                        i.tr("Assignment: property/value to graphic"),
                    )
                    .clicked()
                {
                    *g = Some(G::Property(1));
                }
                ui.selectable_value(g, Some(G::Symbol), i.tr("Symbol graphic"));
                ui.selectable_value(g, Some(G::PartMacro), i.tr("Macro of the part"));
            })
            .response
            .labelled_by(l.id);
        match g {
            Some(G::Index(n)) => {
                ui.add(egui::DragValue::new(n).range(1..=100));
            }
            Some(G::Property(n)) => {
                ui.add(egui::DragValue::new(n).range(1..=10));
            }
            _ => {}
        }
    });
}

/// A symbol of the project's libraries chosen for an assignment row (MD-041): library,
/// symbol and one of its variants.
fn graphic_ref_ui(
    ui: &mut egui::Ui,
    salt: &str,
    symbols: &[LibraryChoice],
    g: &mut form::GraphicRef,
) {
    egui::ComboBox::from_id_salt((salt, "lib"))
        .selected_text(g.library.clone())
        .width(110.0)
        .show_ui(ui, |ui| {
            for l in symbols {
                ui.selectable_value(&mut g.library, l.name.clone(), &l.name);
            }
        });
    let lib = symbols.iter().find(|l| l.name == g.library);
    let name = lib
        .and_then(|l| l.symbols.iter().find(|s| s.0 == g.symbol))
        .map_or_else(|| g.symbol.to_string(), |s| format!("{} {}", s.0, s.1));
    egui::ComboBox::from_id_salt((salt, "symbol"))
        .selected_text(name)
        .width(150.0)
        .show_ui(ui, |ui| {
            for (n, label, _) in lib.map(|l| l.symbols.as_slice()).unwrap_or_default() {
                ui.selectable_value(&mut g.symbol, *n, format!("{n} {label}"));
            }
        });
    let variants = lib
        .and_then(|l| l.symbols.iter().find(|s| s.0 == g.symbol))
        .map(|s| s.2.clone())
        .unwrap_or_default();
    egui::ComboBox::from_id_salt((salt, "variant"))
        .selected_text(g.variant.label())
        .width(60.0)
        .show_ui(ui, |ui| {
            for v in variants {
                ui.selectable_value(&mut g.variant, v, v.label());
            }
        });
}

/// The format for automatic page descriptions (MD-038): the available elements on the
/// left, the selected ones on the right with their parameters, moved one at a time; the
/// separator between header objects always comes last.
/// The conditional forms of a dynamic form (MD-029, MD-042), each with its filter (a
/// function filter scheme); output in this order.
fn sub_forms_ui(state: &AppState, ui: &mut egui::Ui, i: &I18n, f: &mut Form) {
    if f.handling() == form::Handling::Dynamic {
        egui::CollapsingHeader::new(i.tr("Conditional forms"))
            .id_salt("form_sub_forms")
            .show(ui, |ui| {
                let forms: Vec<String> = state
                    .forms_named(&f.form_type)
                    .into_iter()
                    .filter(|n| *n != f.name)
                    .collect();
                let schemes: Vec<(String, seized_core::filter::Filter)> = state
                    .function_filter
                    .schemes
                    .iter()
                    .filter_map(|s| {
                        seized_core::filter::Filter::from_values(&s.values)
                            .ok()
                            .map(|x| (s.name.clone(), x))
                    })
                    .collect();
                let mut remove = None;
                for (n, sub) in f.sub_forms.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(("sub_form", n))
                            .selected_text(sub.form.clone())
                            .show_ui(ui, |ui| {
                                for name in &forms {
                                    ui.selectable_value(&mut sub.form, name.clone(), name);
                                }
                            });
                        let shown = schemes
                            .iter()
                            .find(|(_, x)| *x == sub.filter)
                            .map_or_else(|| i.tr("(own filter)").to_string(), |(n, _)| n.clone());
                        egui::ComboBox::from_id_salt(("sub_filter", n))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for (name, x) in &schemes {
                                    if ui.selectable_label(*x == sub.filter, name).clicked() {
                                        sub.filter = x.clone();
                                    }
                                }
                            });
                        if ui.small_button(i.tr("Delete")).clicked() {
                            remove = Some(n);
                        }
                    });
                }
                if let Some(n) = remove {
                    f.sub_forms.remove(n);
                }
                if ui
                    .add_enabled(!forms.is_empty(), egui::Button::new(i.tr("New")))
                    .clicked()
                {
                    f.sub_forms.push(form::SubForm {
                        form: forms[0].clone(),
                        filter: Default::default(),
                    });
                }
            });
    }
}

/// The "Connections" table of cable diagram forms (MD-052): per conductor its source and
/// target designation and its colour or number.
fn conductors_ui(ui: &mut egui::Ui, i: &I18n, f: &mut Form) {
    if !form::CONDUCTOR_FORM_TYPES.contains(&f.form_type.as_str()) {
        return;
    }
    egui::CollapsingHeader::new(i.tr("Connections"))
        .id_salt("form_conductors")
        .show(ui, |ui| {
            let mut remove = None;
            egui::Grid::new("form_conductors_grid")
                .num_columns(4)
                .show(ui, |ui| {
                    ui.strong(i.tr("Source designation"));
                    ui.strong(i.tr("Target designation"));
                    ui.strong(i.tr("Connection color / number"));
                    ui.end_row();
                    for (n, c) in f.connections.iter_mut().enumerate() {
                        for v in [&mut c.source, &mut c.target, &mut c.connection] {
                            ui.add(egui::TextEdit::singleline(v).desired_width(90.0));
                        }
                        if ui.small_button(i.tr("Delete")).clicked() {
                            remove = Some(n);
                        }
                        ui.end_row();
                    }
                });
            if let Some(n) = remove {
                f.connections.remove(n);
            }
            if ui.button(i.tr("New")).clicked() {
                f.connections.push(Default::default());
            }
        });
}

/// A description put together from elements: those of `kinds` to choose from, and `elements`,
/// the ones chosen (MD-041).
pub(crate) fn description_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    selected: &mut Option<usize>,
    elements: &mut Vec<seized_core::form::DescriptionElement>,
    kinds: &[seized_core::form::DescriptionElement],
) {
    use seized_core::form::DescriptionElement as E;
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        ui.label(i.tr("Available"));
        for e in kinds {
            if ui.button(format!("{} ▶", i.tr(e.name()))).clicked() {
                elements.push(e.clone());
                *selected = Some(elements.len() - 1);
            }
        }
        let ui = &mut cols[1];
        ui.label(i.tr("Selected"));
        for (k, e) in elements.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(*selected == Some(k), i.tr(e.name()))
                    .clicked()
                {
                    *selected = Some(k);
                }
                match e {
                    E::FormProperty { key } => {
                        const KEYS: [(&str, &str); 3] = [
                            ("name", "Name"),
                            ("description", "Description"),
                            ("form_type", "Form type"),
                        ];
                        let shown = KEYS
                            .iter()
                            .find(|(v, _)| v == key)
                            .map_or("Description", |(_, l)| *l);
                        egui::ComboBox::from_id_salt(("description_form_key", k))
                            .selected_text(i.tr(shown))
                            .show_ui(ui, |ui| {
                                for (v, label) in KEYS {
                                    ui.selectable_value(key, v.to_string(), i.tr(label));
                                }
                            });
                    }
                    E::HeaderName { length } => {
                        ui.add(egui::DragValue::new(length).range(0..=200))
                            .on_hover_text(i.tr("Length; 0 takes the whole name"));
                    }
                    E::HeaderProperty { key } => {
                        ui.add(
                            egui::TextEdit::singleline(key)
                                .hint_text(i.tr("Property"))
                                .desired_width(140.0),
                        );
                    }
                    E::Separator { text, length } => {
                        ui.add(egui::TextEdit::singleline(text).desired_width(40.0));
                        ui.add(egui::DragValue::new(length).range(0..=200))
                            .on_hover_text(i.tr("Length; 0 takes the text as written"));
                    }
                    _ => {}
                }
            });
        }
        ui.horizontal(|ui| {
            let n = elements.len();
            let at = selected.filter(|k| *k < n);
            if ui
                .add_enabled(at.is_some_and(|k| k > 0), egui::Button::new("⏶"))
                .clicked()
                && let Some(k) = at
            {
                elements.swap(k, k - 1);
                *selected = Some(k - 1);
            }
            if ui
                .add_enabled(at.is_some_and(|k| k + 1 < n), egui::Button::new("⏷"))
                .clicked()
                && let Some(k) = at
            {
                elements.swap(k, k + 1);
                *selected = Some(k + 1);
            }
            if ui
                .add_enabled(
                    at.is_some(),
                    egui::Button::new(format!("◀ {}", i.tr("Remove"))),
                )
                .clicked()
                && let Some(k) = at
            {
                elements.remove(k);
                *selected = None;
            }
        });
    });
}

/// The three assignment tables of the form properties (MD-041).
fn assignments_ui(ui: &mut egui::Ui, i: &I18n, symbols: &[LibraryChoice], f: &mut Form) {
    let first = || form::GraphicRef {
        library: symbols.first().map_or_else(String::new, |l| l.name.clone()),
        symbol: symbols
            .first()
            .and_then(|l| l.symbols.first())
            .map_or(0, |s| s.0),
        variant: seized_core::symbol::VariantName::A,
    };
    if symbols.is_empty() {
        ui.label(i.tr("The project holds no symbol libraries"));
    }
    ui.strong(i.tr("Assignment: index to graphic"));
    let mut remove = None;
    egui::Grid::new("form_index_graphics")
        .num_columns(6)
        .show(ui, |ui| {
            for (k, r) in f.index_graphics.iter_mut().enumerate() {
                ui.add(egui::DragValue::new(&mut r.index).range(1..=100));
                graphic_ref_ui(ui, &format!("ig{k}"), symbols, &mut r.graphic);
                ui.text_edit_singleline(&mut r.description);
                if ui.small_button("×").on_hover_text(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        f.index_graphics.remove(k);
    }
    if ui.button(i.tr("Add row")).clicked() {
        let next = f.index_graphics.iter().map(|r| r.index).max().unwrap_or(0) + 1;
        f.index_graphics.push(form::IndexGraphic {
            index: next.min(100),
            description: String::new(),
            graphic: first(),
        });
    }
    ui.separator();
    ui.strong(i.tr("Assignment: property/value to graphic"));
    let mut remove = None;
    egui::Grid::new("form_property_graphics")
        .num_columns(7)
        .show(ui, |ui| {
            for (k, r) in f.property_graphics.iter_mut().enumerate() {
                ui.add(egui::DragValue::new(&mut r.slot).range(1..=10));
                ui.add(
                    egui::TextEdit::singleline(&mut r.property)
                        .hint_text(i.tr("Property"))
                        .desired_width(120.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut r.value)
                        .hint_text(i.tr("Value"))
                        .desired_width(60.0),
                );
                graphic_ref_ui(ui, &format!("pg{k}"), symbols, &mut r.graphic);
                if ui.small_button("×").on_hover_text(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        f.property_graphics.remove(k);
    }
    if ui.button(i.tr("Add row")).clicked() {
        f.property_graphics.push(form::PropertyGraphic {
            slot: 1,
            property: String::new(),
            value: String::new(),
            description: String::new(),
            graphic: first(),
        });
    }
    ui.separator();
    ui.strong(i.tr("Assignment: function definition to graphic"));
    let mut remove = None;
    egui::Grid::new("form_definition_graphics")
        .num_columns(5)
        .show(ui, |ui| {
            for (k, r) in f.definition_graphics.iter_mut().enumerate() {
                ui.add(
                    egui::TextEdit::singleline(&mut r.definition)
                        .hint_text(i.tr("Function definition"))
                        .desired_width(200.0),
                );
                graphic_ref_ui(ui, &format!("dg{k}"), symbols, &mut r.graphic);
                if ui.small_button("×").on_hover_text(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        f.definition_graphics.remove(k);
    }
    if ui.button(i.tr("Add row")).clicked() {
        f.definition_graphics.push(form::DefinitionGraphic {
            definition: String::new(),
            description: String::new(),
            graphic: first(),
        });
    }
}

/// The listed properties of `class` whose names contain `find` (MD-036: no operators or
/// wildcards; empty finds all), of `category` when one is chosen.
pub fn find_properties(class: &str, find: &str, category: &str) -> Vec<(String, String)> {
    let find = find.trim().to_lowercase();
    PropertyRegistry::shared()
        .listed(class)
        .filter(|d| category.is_empty() || d.category == category)
        .filter(|d| find.is_empty() || d.name.to_lowercase().contains(&find))
        .map(|d| (d.key.clone(), d.name.clone()))
        .collect()
}

/// The placeholder text dialog (MD-036); true when it closes.
pub fn placeholder_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PlaceholderDialog,
) -> bool {
    let class_of = form::element_class(&d.form_type, &d.p.element);
    if let Some(mut ed) = d.format_editing.take() {
        match crate::format_editor::editor_ui(state, ui.ctx(), &mut ed) {
            Some(true) => d.p.format = ed.format.clone(),
            Some(false) => {}
            None => d.format_editing = Some(ed),
        }
        return false;
    }
    let title =
        form::form_type(&d.form_type).map_or_else(String::new, |t| i.tr(&t.name).to_string());
    ui.strong(title);
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        ui.label(i.tr("Data element"));
        egui::ScrollArea::vertical()
            .id_salt("placeholder_elements")
            .max_height(220.0)
            .show(ui, |ui| {
                for e in form::form_type(&d.form_type)
                    .map(|t| t.elements.as_slice())
                    .unwrap_or_default()
                {
                    let label = if e.header {
                        format!("{} ({})", i.tr(&e.name), i.tr("header object"))
                    } else {
                        i.tr(&e.name).to_string()
                    };
                    if ui.selectable_label(d.p.element == e.key, label).clicked()
                        && d.p.element != e.key
                    {
                        d.p.element = e.key.clone();
                        d.p.format = BlockFormat::default();
                        d.p.index = u16::from(e.indexed);
                    }
                }
            });
        let indexed = form::form_type(&d.form_type)
            .and_then(|t| t.elements.iter().find(|e| e.key == d.p.element))
            .is_some_and(|e| e.indexed);
        if indexed {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Index"));
                ui.add(egui::DragValue::new(&mut d.p.index).range(1..=100))
                    .labelled_by(l.id);
            });
        }
        let ui = &mut cols[1];
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Find"));
            ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        });
        let mut categories: Vec<String> = PropertyRegistry::shared()
            .listed(class_of)
            .map(|p| p.category.clone())
            .collect();
        categories.sort();
        categories.dedup();
        egui::ComboBox::from_id_salt("placeholder_category")
            .selected_text(if d.category.is_empty() {
                i.tr("All").to_string()
            } else {
                i.tr(&d.category).to_string()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.category, String::new(), i.tr("All"));
                for c in &categories {
                    ui.selectable_value(&mut d.category, c.clone(), i.tr(c));
                }
            });
        let current = single_property(&d.p.format).map(str::to_string);
        egui::ScrollArea::vertical()
            .id_salt("placeholder_properties")
            .max_height(220.0)
            .show(ui, |ui| {
                for (key, name) in find_properties(class_of, &d.find, &d.category) {
                    if ui
                        .selectable_label(current.as_deref() == Some(key.as_str()), i.tr(&name))
                        .clicked()
                    {
                        d.p.format = property_format(&key, 0);
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Properties formatted/calculated"));
        ui.label(crate::format_editor::summary(&d.p.format, class_of, i));
        if ui
            .button("…")
            .on_hover_text(i.tr("Edit the format"))
            .clicked()
        {
            d.format_editing = Some(Box::new(crate::format_editor::FormatEditor::new(
                class_of,
                d.p.format.clone(),
                None,
                false,
            )));
        }
    });
    graphic_source_ui(ui, i, &mut d.p.graphic);
    ui.separator();
    ui.strong(i.tr("Format"));
    egui::Grid::new("placeholder_format")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Text size"));
            ui.add(
                egui::DragValue::new(&mut d.p.size)
                    .range(0.5..=50.0)
                    .speed(0.1)
                    .suffix(" mm"),
            )
            .labelled_by(l.id);
            ui.end_row();
            choice_row(
                ui,
                i,
                "Alignment",
                "placeholder_align",
                &mut d.p.align,
                seized_core::text::Alignment::ALL,
            );
            let l = ui.label(i.tr("Angle"));
            ui.add(
                egui::DragValue::new(&mut d.p.angle)
                    .range(-360.0..=360.0)
                    .suffix("°"),
            )
            .labelled_by(l.id);
            ui.end_row();
            choice_row(
                ui,
                i,
                "Summation",
                "placeholder_sum",
                &mut d.p.summation,
                form::Summation::ALL,
            );
            choice_row(
                ui,
                i,
                "Display",
                "placeholder_display",
                &mut d.p.display,
                form::Display::ALL,
            );
            ui.label("");
            ui.checkbox(&mut d.p.add_up_in_row, i.tr("Add up in a row"));
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut d.p.replace_identical, i.tr("Replace identical text"));
            ui.end_row();
            // MD-032, MD-049: what a cable chart shows.
            if d.p.element.starts_with("cable_chart_data_area") {
                ui.label("");
                ui.checkbox(&mut d.p.all_connections, i.tr("Display all connections"));
                ui.end_row();
            }
            if d.p.by_form_position() {
                let l = ui.label(i.tr("Form position"));
                ui.horizontal(|ui| {
                    for (bit, name) in ["A", "B", "C", "D"].into_iter().enumerate() {
                        let mut on = d.p.form_positions & (1 << bit) != 0;
                        if ui.checkbox(&mut on, name).labelled_by(l.id).changed() {
                            d.p.form_positions ^= 1 << bit;
                        }
                    }
                })
                .response
                .on_hover_text(i.tr("None chosen shows all four"));
                ui.end_row();
            }
            ui.label("");
            let mut boxed = d.p.alignment_box.is_some();
            if ui.checkbox(&mut boxed, i.tr("Alignment box")).changed() {
                d.p.alignment_box = boxed.then_some(form::AlignmentBox {
                    width: 30.0,
                    height: d.p.size * 1.5,
                    remove_breaks: false,
                    draw: false,
                    wrap: false,
                });
            }
            ui.end_row();
            if let Some(b) = d.p.alignment_box.as_mut() {
                for (label, v) in [("Width", &mut b.width), ("Height", &mut b.height)] {
                    let l = ui.label(i.tr(label));
                    ui.add(egui::DragValue::new(v).range(0.0..=1000.0).suffix(" mm"))
                        .labelled_by(l.id);
                    ui.end_row();
                }
                ui.label("");
                ui.checkbox(&mut b.remove_breaks, i.tr("Remove line breaks"));
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut b.draw, i.tr("Draw the box"));
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut b.wrap, i.tr("Wrap at blanks and hyphens"));
                ui.end_row();
            }
        });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_placeholder(d) {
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

/// The special text dialog (MD-037); true when it closes.
pub fn special_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SpecialDialog,
) -> bool {
    ui.horizontal(|ui| {
        ui.radio_value(&mut d.s.page, false, i.tr("Project property"));
        ui.radio_value(&mut d.s.page, true, i.tr("Page property"));
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
    });
    let class_of = if d.s.page {
        class::PAGE
    } else {
        class::PROJECT
    };
    egui::ScrollArea::vertical()
        .max_height(260.0)
        .show(ui, |ui| {
            for (key, name) in find_properties(class_of, &d.find, "") {
                if ui.selectable_label(d.s.key == key, i.tr(&name)).clicked() {
                    d.s.key = key;
                }
            }
        });
    egui::Grid::new("special_format")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Text size"));
            ui.add(
                egui::DragValue::new(&mut d.s.size)
                    .range(0.5..=50.0)
                    .speed(0.1)
                    .suffix(" mm"),
            )
            .labelled_by(l.id);
            ui.end_row();
            choice_row(
                ui,
                i,
                "Alignment",
                "special_align",
                &mut d.s.align,
                seized_core::text::Alignment::ALL,
            );
        });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_special(d) {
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

/// The insertion point of next form dialog (MD-040); true when it closes.
pub fn next_form_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut NextFormDialog,
) -> bool {
    egui::Grid::new("next_form").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Report type"));
        let mut chosen = d.n.report_type.clone();
        egui::ComboBox::from_id_salt("next_form_type")
            .selected_text(
                form::form_type(&chosen).map_or_else(String::new, |t| i.tr(&t.name).to_string()),
            )
            .show_ui(ui, |ui| {
                for t in form::next_form_types(&d.main_type) {
                    let name = form::form_type(t).map_or(t, |f| f.name.as_str());
                    ui.selectable_value(&mut chosen, t.to_string(), i.tr(name));
                }
            })
            .response
            .labelled_by(l.id);
        // MD-040: another report type clears the form, filter, sorting and new page.
        if chosen != d.n.report_type {
            d.n = NextForm {
                at: d.n.at,
                report_type: chosen.clone(),
                form: String::new(),
                filter: None,
                sort: Vec::new(),
                new_page: true,
            };
            d.sort.clear();
            d.forms = state_forms(state, &chosen);
        }
        ui.end_row();
        let l = ui.label(i.tr("Form"));
        egui::ComboBox::from_id_salt("next_form_form")
            .selected_text(d.n.form.clone())
            .show_ui(ui, |ui| {
                for f in &d.forms {
                    ui.selectable_value(&mut d.n.form, f.clone(), f);
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Sorting"));
        ui.add(crate::widgets::multiline(&mut d.sort))
            .on_hover_text(i.tr("One property per line"))
            .labelled_by(l.id);
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut d.n.new_page, i.tr("New page"));
        ui.end_row();
    });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_next_form(d) {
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

fn state_forms(state: &AppState, report_type: &str) -> Vec<String> {
    state.forms_named(report_type)
}

/// The dynamic area dialog (MD-039); true when it closes.
pub fn area_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut AreaDialog,
) -> bool {
    let a = &mut d.area;
    let kind = a.kind();
    egui::Grid::new("form_area").num_columns(2).show(ui, |ui| {
        ui.label(i.tr("Area"));
        ui.label(i.tr(kind.name()));
        ui.end_row();
        if matches!(kind, AreaKind::Header | AreaKind::DataHeader) {
            ui.label("");
            ui.checkbox(
                &mut a.reuse_for_new_column,
                i.tr("Repeat in each new column"),
            );
            ui.end_row();
        }
        if kind == AreaKind::DataHeader {
            ui.label("");
            ui.checkbox(&mut a.no_line_feed, i.tr("Without line feed"));
            ui.end_row();
            let l = ui.label(i.tr("Data headers for the first sorting properties"));
            ui.add(egui::DragValue::new(&mut a.sort_headers).range(0..=10))
                .labelled_by(l.id);
            ui.end_row();
        }
        if kind == AreaKind::Data {
            ui.label("");
            ui.checkbox(
                &mut a.new_column_per_device,
                i.tr("New column per function"),
            );
            ui.end_row();
        }
        // MD-042: when a conditional area is output.
        if kind == AreaKind::Conditional {
            let c = &mut a.condition;
            choice_row(
                ui,
                i,
                "Condition",
                "form_area_trigger",
                &mut c.trigger,
                &form::Trigger::DRAWN,
            );
            match c.trigger() {
                form::Trigger::PropertyChanged => {
                    // The change-of-property list: the properties, comma-separated.
                    let l = ui.label(i.tr("Properties"));
                    let mut text = c.properties.join(", ");
                    if ui
                        .text_edit_singleline(&mut text)
                        .labelled_by(l.id)
                        .changed()
                    {
                        c.properties = text
                            .split(',')
                            .map(str::trim)
                            .filter(|k| !k.is_empty())
                            .map(String::from)
                            .collect();
                    }
                    ui.end_row();
                }
                form::Trigger::EveryNthLine => {
                    let l = ui.label(i.tr("Line interval"));
                    ui.add(egui::DragValue::new(&mut c.every).range(1..=999))
                        .labelled_by(l.id);
                    ui.end_row();
                }
                _ => {}
            }
            ui.label("");
            ui.checkbox(&mut c.adjust_height, i.tr("Adjust height"))
                .on_hover_text(i.tr("The area takes the height of a data row"));
            ui.end_row();
        }
        choice_row(
            ui,
            i,
            "Distribution",
            "form_area_distribution",
            &mut a.distribution,
            form::Distribution::ALL,
        );
    });
    ui.separator();
    ui.strong(i.tr("Placeholder texts"));
    egui::ScrollArea::vertical()
        .max_height(200.0)
        .show(ui, |ui| {
            if d.placeholders.is_empty() {
                ui.label(i.tr("None"));
            }
            for p in &d.placeholders {
                ui.label(p);
            }
        });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_area(d) {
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

/// The messages of a form check (MD-044), with saving them as a log; true when it closes.
pub fn messages_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut FormMessages,
) -> bool {
    if d.messages.is_empty() {
        ui.label(i.tr("The form has no errors"));
    }
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            for m in &d.messages {
                ui.label(m);
            }
        });
    crate::backstage::show_error(ui, &d.error);
    let mut close = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!d.messages.is_empty(), egui::Button::new(i.tr("Save log…")))
            .clicked()
            && let Some(path) = state.picker.save_file(
                &state.forms_dir,
                "form-check.txt",
                crate::picker::FileKind::Log,
            )
        {
            let mut text = d.messages.join("\n");
            text.push('\n');
            if let Err(e) = std::fs::write(&path, text) {
                d.error = Some(format!("{}: {e}", path.display()));
            }
        }
        if ui.button(i.tr("Close")).clicked() {
            close = true;
        }
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use seized_core::report::{self, Output};
    use seized_core::value::Value;

    fn state(tmp: &std::path::Path) -> Checked {
        let mut s = test_state(tmp);
        let forms = tmp.join("forms");
        s.set_setting("user.forms_dir", Value::Text(forms.display().to_string()))
            .unwrap();
        s.create_project(tmp, "P").unwrap();
        assert_eq!(s.forms_dir, forms, "never the home folder");
        s
    }

    #[test]
    fn closing_the_editor_saves_the_form_and_removes_its_page() {
        // MD-025 acceptance: the temporary page disappears and the form file is saved.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let real = s.project.as_ref().unwrap().path.clone();
        let page = s.new_form("Parts", report::PARTS_LIST).unwrap();
        assert!(s.editing_forms());
        assert_eq!(s.current_form_page(), Some(page));
        let mut d = s.form_properties_dialog().unwrap();
        d.form.rows = 12;
        d.combine = "part.part_number\n".into();
        s.apply_form_properties(&d).unwrap();
        s.insert_form_item(
            page,
            Point::new(20.0, 200.0),
            &FormItem::Placeholder(PlaceholderText {
                format: property_format("part.part_number", 0),
                ..default_placeholder(report::PARTS_LIST)
            }),
        )
        .unwrap();
        let messages = s.close_form_editor().unwrap();
        assert!(messages.is_empty(), "{messages:?}");
        assert!(!s.editing_forms());
        assert_eq!(s.project.as_ref().unwrap().path, real);
        assert!(!s.form_editing_dir().exists());
        let f = forms_store::load(&s.forms_dir, "Parts").unwrap();
        assert_eq!(f.rows, 12);
        assert_eq!(f.combine_by, ["part.part_number"]);
        assert_eq!(f.placeholders.len(), 1);
        assert_eq!(f.placeholders[0].at, Point::new(20.0, 200.0));
        let doc = &s.session().unwrap().doc;
        assert!(
            doc.of_class(class::PAGE)
                .all(|p| p.text(form_page::FORM_KEY).is_empty())
        );
    }

    #[test]
    fn a_copied_form_opens_and_the_original_stays() {
        // MD-035 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let mut f = Form::new("Parts", report::PARTS_LIST);
        f.rows = 7;
        forms_store::save(&s.forms_dir, &f).unwrap();
        assert!(s.copy_form("Parts", "Parts").is_err(), "the name is taken");
        s.copy_form("Parts", "Parts 2").unwrap();
        let page = s.form_page("Parts 2").unwrap();
        assert_eq!(s.current_form_page(), Some(page));
        let mut d = s.form_properties_dialog().unwrap();
        d.form.rows = 9;
        s.apply_form_properties(&d).unwrap();
        s.close_form_editor().unwrap();
        assert_eq!(forms_store::load(&s.forms_dir, "Parts").unwrap().rows, 7);
        assert_eq!(forms_store::load(&s.forms_dir, "Parts 2").unwrap().rows, 9);
    }

    #[test]
    fn the_find_field_filters_property_names() {
        // MD-036 acceptance: "rev" shows only matching properties.
        let all = find_properties(class::PAGE, "", "");
        let found = find_properties(class::PAGE, "rev", "");
        assert!(!found.is_empty());
        assert!(found.len() < all.len());
        assert!(found.iter().all(|(_, n)| n.to_lowercase().contains("rev")));
    }

    #[test]
    fn areas_make_the_form_dynamic_and_take_their_placeholders() {
        // MD-039: an area drawn by two corners; assigning and selecting associated objects.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let page = s.new_form("Parts", report::PARTS_LIST).unwrap();
        s.insert_form_area(
            page,
            AreaKind::Data,
            &Shape::Rectangle {
                corner: Point::new(10.0, 200.0),
                width: 180.0,
                height: 10.0,
                angle: 0.0,
            },
        )
        .unwrap();
        let p = PlaceholderText {
            format: property_format("part.part_number", 0),
            ..default_placeholder(report::PARTS_LIST)
        };
        s.insert_form_item(
            page,
            Point::new(20.0, 100.0),
            &FormItem::Placeholder(p.clone()),
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let area = doc
            .children(page)
            .find(|o| o.class == form_page::AREA_CLASS)
            .unwrap()
            .id;
        let ph = doc
            .children(page)
            .find(|o| o.class == form_page::PLACEHOLDER_CLASS)
            .unwrap()
            .id;
        s.extra_selection = [area, ph].into_iter().collect();
        s.assign_to_form_area().unwrap();
        s.extra_selection = [area].into_iter().collect();
        s.select_area_objects().unwrap();
        assert_eq!(s.selection(), [ph]);
        s.mark_form_area(AreaKind::Data).unwrap();
        assert_eq!(s.selection().len(), 2);
        assert!(s.mark_form_area(AreaKind::Footer).is_err());
        let f = form_page::form_of(&s.session().unwrap().doc, page, &s.lang).unwrap();
        assert_eq!(f.handling(), form::Handling::Dynamic);
        assert_eq!(f.areas[0].top, 210.0);
        // MD-039: the area's dialog lists its placeholder texts.
        let Some(crate::state::Dialog::FormArea(d)) = s.form_element_dialog(area) else {
            panic!("the area dialog opens")
        };
        assert_eq!(d.placeholders.len(), 1);
    }

    #[test]
    fn a_next_form_takes_only_types_the_main_form_allows() {
        // MD-040 acceptance: another report type resets the chosen form (the dialog does),
        // and the main form's type limits the choice.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        forms_store::save(&s.forms_dir, &Form::new("Summary", "summarized_parts_list")).unwrap();
        s.new_form("Cables", "cable_overview").unwrap();
        let mut d = s.new_next_form_dialog().unwrap();
        assert_eq!(d.n.report_type, "summarized_parts_list");
        assert_eq!(d.forms, ["Summarized parts list", "Summary"]);
        d.n.form = "Summary".into();
        s.apply_next_form(&d).unwrap();
        assert!(matches!(s.tools.active, crate::tools::Tool::FormElement(_)));
        d.n.report_type = "terminal_diagram".into();
        assert!(s.apply_next_form(&d).is_err());
    }

    #[test]
    fn checking_reports_what_closing_repairs() {
        // MD-044, MD-049: a subtotal in the data area is reported, and reset on saving.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let page = s.new_form("Parts", report::PARTS_LIST).unwrap();
        s.insert_form_area(
            page,
            AreaKind::Data,
            &Shape::Rectangle {
                corner: Point::new(10.0, 200.0),
                width: 180.0,
                height: 10.0,
                angle: 0.0,
            },
        )
        .unwrap();
        let p = PlaceholderText {
            format: property_format("part.part_number", 0),
            summation: form::Summation::Subtotal.code(),
            ..default_placeholder(report::PARTS_LIST)
        };
        s.insert_form_item(page, Point::new(20.0, 205.0), &FormItem::Placeholder(p))
            .unwrap();
        assert_eq!(s.check_current_form().unwrap().len(), 1);
        let messages = s.close_form_editor().unwrap();
        assert_eq!(messages.len(), 1);
        assert!(messages[0].starts_with("Parts: "));
        let f = forms_store::load(&s.forms_dir, "Parts").unwrap();
        assert_eq!(f.placeholders[0].summation(), form::Summation::None);
    }

    #[test]
    fn graphic_assignments_name_the_projects_symbols_and_are_saved() {
        // MD-041: only symbols of libraries stored in the project are offered; the rows
        // and a placeholder of index 2 reach the form file.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let page = s.new_form("Terminals", "terminal_diagram").unwrap();
        let mut d = s.form_properties_dialog().unwrap();
        let lib = d
            .symbols
            .iter()
            .find(|l| l.name == "IEC_Symbol")
            .expect("the project's library is offered");
        let (number, _, variants) = lib.symbols[0].clone();
        d.form.index_graphics.push(form::IndexGraphic {
            index: 2,
            description: "Screw".into(),
            graphic: form::GraphicRef {
                library: "IEC_Symbol".into(),
                symbol: number,
                variant: variants[0],
            },
        });
        s.apply_form_properties(&d).unwrap();
        let mut p = default_placeholder("terminal_diagram");
        p.graphic = Some(form::GraphicSource::Index(2));
        p.format = property_format("function_definition_key", 0);
        s.insert_form_item(page, Point::new(10.0, 10.0), &FormItem::Placeholder(p))
            .unwrap();
        let ph = s
            .session()
            .unwrap()
            .doc
            .children(page)
            .find(|o| o.class == form_page::PLACEHOLDER_CLASS)
            .unwrap()
            .id;
        let label = form_page::label(
            s.session().unwrap().doc.get(ph).unwrap(),
            "terminal_diagram",
        );
        assert!(label.unwrap().contains("index to graphic [2]"));
        s.close_form_editor().unwrap();
        let f = forms_store::load(&s.forms_dir, "Terminals").unwrap();
        assert_eq!(f.index_graphics.len(), 1);
        assert_eq!(
            f.placeholders[0].graphic,
            Some(form::GraphicSource::Index(2))
        );
    }

    #[test]
    fn a_symbol_placed_on_a_form_is_saved_as_plain_graphics() {
        // MD-025: symbols turn into plain graphics, without their property texts.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let page = s.new_form("Parts", report::PARTS_LIST).unwrap();
        s.place_symbol(
            page,
            Point::new(50.0, 50.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        let messages = s.close_form_editor().unwrap();
        assert!(messages.is_empty(), "{messages:?}");
        let f = forms_store::load(&s.forms_dir, "Parts").unwrap();
        assert!(!f.graphics.shapes.is_empty());
    }

    #[test]
    fn a_macro_placed_on_a_form_keeps_its_property_texts() {
        // MD-025: a macro inserted into a form keeps its property texts, which a symbol
        // placed on its own loses.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let real_page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.selected_page = Some(real_page);
        let k = s
            .place_symbol(
                real_page,
                Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.element_selection.page = Some(real_page);
        s.element_selection.ids = [k].into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(crate::state::Dialog::SaveMacro(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.name = "Coil".into();
        d.dir = tmp.path().join("macros").display().to_string();
        d.handle = Point::new(100.0, 200.0);
        s.save_macro(&d, false).unwrap();
        let file = tmp.path().join("macros").join("Coil.sschwm");
        let labels = |s: &mut AppState, name: &str, with_macro: bool| {
            let page = s.new_form(name, report::PARTS_LIST).unwrap();
            if with_macro {
                s.insert_macro(&file, 'A').unwrap();
                s.pick_point(page, Point::new(50.0, 50.0), false).unwrap();
                s.inserting = None;
                s.tools.cancel();
            } else {
                s.place_symbol(
                    page,
                    Point::new(50.0, 50.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            }
            let messages = s.close_form_editor().unwrap();
            assert!(messages.is_empty(), "{messages:?}");
            forms_store::load(&s.forms_dir, name)
                .unwrap()
                .graphics
                .labels
                .into_iter()
                .map(|l| l.text)
                .collect::<Vec<_>>()
        };
        let plain = labels(&mut s, "Plain", false);
        let from_macro = labels(&mut s, "Macro", true);
        assert!(from_macro.len() > plain.len(), "{plain:?} / {from_macro:?}");
        assert!(
            from_macro.iter().any(|t| t.starts_with('-')),
            "{from_macro:?}"
        );
    }

    #[test]
    fn a_changed_column_shows_in_the_regenerated_report() {
        // T5.16 AC: a form's column changed in the editor shows once the report is updated
        // (MD-011: confirming the output settings stores the form from the pool).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let real_page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                real_page,
                Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let mut central = seized_core::object::Document::new();
        let db = seized_core::parts::new_database("C");
        let root = db.id;
        central.insert(db);
        let (_, Change::Insert(mut part)) =
            seized_core::parts::new_part(&central, root, "SIE.123", "").unwrap()
        else {
            panic!()
        };
        part.props
            .insert_raw("part.type_number", 0, Value::Text("3RT2015".into()));
        central.insert(part);
        let doc = &s.session().unwrap().doc;
        let mut c = seized_core::part_reference::store_parts(
            doc,
            &central,
            &[("SIE.123".into(), String::new())],
        )
        .unwrap();
        c.extend(
            seized_core::part_reference::set_rows(
                doc,
                k,
                &[seized_core::part_reference::Row::new("SIE.123", "")],
            )
            .unwrap(),
        );
        s.project.as_mut().unwrap().session.commit("p", c).unwrap();
        // A parts list form with the part number in its column.
        let page = s.new_form("Parts", report::PARTS_LIST).unwrap();
        let p = PlaceholderText {
            element: "part".into(),
            format: property_format("part.part_number", 0),
            ..default_placeholder(report::PARTS_LIST)
        };
        s.insert_form_item(page, Point::new(20.0, 250.0), &FormItem::Placeholder(p))
            .unwrap();
        s.close_form_editor().unwrap();
        s.save_report_output(
            report::PARTS_LIST,
            &Output {
                form: "Parts".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let blocks = s
            .generate_report(&crate::reports_ui::NewReport {
                report_type: report::PARTS_LIST.into(),
                start: "50".into(),
                structure: Vec::new(),
                form: None,
                settings: Default::default(),
                template: None,
                embedded: None,
                source_project: String::new(),
            })
            .unwrap();
        let texts = |s: &Checked| -> Vec<String> {
            let doc = &s.session().unwrap().doc;
            report::pages_of(doc, blocks[0])
                .iter()
                .flat_map(|p| doc.children(p.id))
                .filter(|o| o.class == class::TEXT)
                .map(|o| seized_core::text::content_of(o, &s.lang))
                .collect()
        };
        assert!(
            texts(&s).contains(&"SIE.123".to_string()),
            "{:?}",
            texts(&s)
        );
        // The column now shows the type number.
        s.open_forms(&["Parts".into()]).unwrap();
        let page = s.form_page("Parts").unwrap();
        let ph = s
            .session()
            .unwrap()
            .doc
            .children(page)
            .find(|o| o.class == form_page::PLACEHOLDER_CLASS)
            .unwrap()
            .id;
        let Some(crate::state::Dialog::FormPlaceholder(mut d)) = s.form_element_dialog(ph) else {
            panic!("the placeholder dialog opens")
        };
        d.p.format = property_format("part.type_number", 0);
        s.apply_placeholder(&d).unwrap();
        s.close_form_editor().unwrap();
        s.save_report_output(
            report::PARTS_LIST,
            &Output {
                form: "Parts".into(),
                ..Default::default()
            },
        )
        .unwrap();
        s.update_report(blocks[0]).unwrap();
        let after = texts(&s);
        assert!(after.contains(&"3RT2015".to_string()), "{after:?}");
        assert!(!after.contains(&"SIE.123".to_string()), "{after:?}");
    }
}
