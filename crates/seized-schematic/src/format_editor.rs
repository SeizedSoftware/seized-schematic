//! The format editor (T3.19; spec EDT-050…053, UI-034; ADR-0031): the elements of a block
//! format chosen from the properties of the formatted object and the levels it reaches,
//! ordered, each with its options, separators and the comment; the result previewed on a
//! concrete object.
//!
//! The same editor makes block property formats (an object's own, the project's per kind
//! of function, a symbol's) and the device navigator's tree format.

use egui::RichText;
use seized_core::block_format::{
    BlockFormat, Element, Hide, Language, Level, Operator, Options, PropertyElement, Replacement,
    TableChoice,
};
use seized_core::object::ObjectId;
use seized_core::props::{PropertyRegistry, class};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// What the editor's format is for.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Format property `key[slot]` of objects: their own formats, or the project's.
    Objects {
        ids: Vec<ObjectId>,
        key: String,
        slot: u16,
    },
    /// The device navigator's format for functions (UI-034).
    DeviceTree,
    /// The display format of the definition `name` in the open Configure segment definitions
    /// dialog (PRE-006), `format` as it is there.
    SegmentDefinition { name: String, format: String },
    /// The property reference planned for `variable` of placeholder object `placeholder` in
    /// the open properties of `segment` (PRE-015), `format` as it is there.
    PlannedValue {
        segment: ObjectId,
        placeholder: String,
        variable: String,
        format: String,
    },
    /// A format of file or folder names of the open PDF export dialog (PAGE-046), `format`
    /// as it is there.
    PdfNames {
        which: crate::pdf_files_ui::NameFormat,
        format: String,
    },
}

/// An entry of the available elements.
#[derive(Debug, Clone, PartialEq)]
pub enum Available {
    /// A level: entered to reach its properties.
    Level(Level),
    Property(String),
    Separator,
    /// A separator that parts folders (PAGE-046).
    Folder,
    /// A constant of a calculation (MD-043).
    Number,
    /// An operator: the format is then calculated (MD-043).
    Operator(Operator),
}

/// The category filter of the available properties (EDT-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Category {
    #[default]
    All,
    Data,
    Settings,
}

impl Category {
    const ALL: [Category; 3] = [Category::All, Category::Data, Category::Settings];

    fn label(self) -> &'static str {
        match self {
            Category::All => "All",
            Category::Data => "Data",
            Category::Settings => "Settings",
        }
    }

    /// Whether a property of `category` passes: settings are the formats and settings,
    /// data the rest.
    fn passes(self, category: &str) -> bool {
        let c = category.to_lowercase();
        let setting = c.contains("format") || c.contains("setting");
        match self {
            Category::All => true,
            Category::Data => !setting,
            Category::Settings => setting,
        }
    }
}

/// The editor's state.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatEditor {
    /// The class of the formatted objects.
    pub class: String,
    pub format: BlockFormat,
    /// The levels entered among the available elements.
    pub path: Vec<Level>,
    pub available: Option<Available>,
    /// The selected element.
    pub selected: Option<usize>,
    pub find: String,
    pub category: Category,
    /// The object the preview and the Value column show.
    pub marked: Option<ObjectId>,
    /// Tabulators are allowed: in tree formats, not in block properties (EDT-053).
    pub tabs: bool,
    /// The format names files or folders: directory separators are offered (PAGE-046).
    pub folders: bool,
    pub error: Option<String>,
}

impl FormatEditor {
    pub fn new(class: &str, format: BlockFormat, marked: Option<ObjectId>, tabs: bool) -> Self {
        FormatEditor {
            class: class.to_string(),
            format,
            path: Vec::new(),
            available: None,
            selected: None,
            find: String::new(),
            category: Category::All,
            marked,
            tabs,
            folders: false,
            error: None,
        }
    }

    /// The class whose properties the available elements list: the last level's.
    pub fn current_class(&self) -> &str {
        self.path.last().map_or(self.class.as_str(), |l| l.class())
    }

    /// Adds `a` after the selected element (at the end without one) and selects it; a level
    /// is entered instead.
    pub fn add(&mut self, a: &Available) {
        let element = match a {
            Available::Level(l) => {
                self.path.push(*l);
                self.available = None;
                return;
            }
            Available::Property(key) => Element::Property(PropertyElement {
                path: self.path.clone(),
                key: key.clone(),
                slot: 0,
                options: Options::default(),
            }),
            Available::Separator => Element::Separator { text: " ".into() },
            Available::Folder => Element::Separator { text: "\\".into() },
            Available::Number => Element::Number { value: 0.0 },
            Available::Operator(op) => Element::Operator { op: *op },
        };
        let at = self
            .selected
            .map_or(self.format.elements.len(), |k| k + 1)
            .min(self.format.elements.len());
        self.format.elements.insert(at, element);
        self.selected = Some(at);
    }

    /// Moves the selected element up (`-1`) or down (`1`): the output order (EDT-050).
    pub fn move_selected(&mut self, delta: isize) {
        let Some(k) = self.selected else {
            return;
        };
        let to = k as isize + delta;
        if to < 0 || to as usize >= self.format.elements.len() {
            return;
        }
        self.format.elements.swap(k, to as usize);
        self.selected = Some(to as usize);
    }

    pub fn remove_selected(&mut self) {
        if let Some(k) = self.selected.filter(|k| *k < self.format.elements.len()) {
            self.format.elements.remove(k);
            self.selected =
                (!self.format.elements.is_empty()).then(|| k.min(self.format.elements.len() - 1));
        }
    }

    /// What OK refuses: a tabulator in a block property (EDT-053).
    pub fn check(&self) -> Result<(), String> {
        let tab = self
            .format
            .elements
            .iter()
            .any(|e| matches!(e, Element::Separator { text } if text.contains('\t')));
        if tab && !self.tabs {
            return Err("A tabulator cannot be used in block properties".into());
        }
        Ok(())
    }
}

/// Whether property `key` holds a block format: an object's own or the project's.
pub fn is_format_key(key: &str) -> bool {
    key == seized_core::block_format::FORMAT_KEY
        || key.starts_with("block_property_format_")
        || key == seized_core::revision::MARKER_TEMPLATE_KEY
}

/// The class a format in property `key` of a `owner` object formats.
pub fn formatted_class(owner: &str, key: &str) -> String {
    match (owner, key) {
        (class::PROJECT, "block_property_format_page") => class::PAGE.into(),
        (class::PROJECT, _) => seized_core::function::CLASS.into(),
        (owner, _) => owner.into(),
    }
}

/// `text` with tabulators and line breaks written `\t` and `\n`, as separators are edited.
pub fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

/// The separator text written with `\t`, `\n` and `\\`.
pub fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// A short description of format `f` for table cells: its elements' names (UI-034: the cell
/// shows the format).
pub fn summary(f: &BlockFormat, class: &str, i: &I18n) -> String {
    f.elements
        .iter()
        .map(|e| match e {
            Element::Property(p) => element_name(p, class, i),
            Element::Separator { text } => format!("\"{}\"", escape(text)),
            Element::Number { value } => value.to_string(),
            Element::Operator { op } => op.symbol().into(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A property element's name: its levels and property, `Page > Full page name`.
fn element_name(p: &PropertyElement, class: &str, i: &I18n) -> String {
    let reg = PropertyRegistry::shared();
    let owner = p.path.last().map_or(class, |l| l.class());
    let name = reg
        .get(owner, &p.key)
        .map_or(p.key.clone(), |d| i.tr(&d.name).to_string());
    let name = if p.slot > 0 {
        format!("{name} [{}]", p.slot)
    } else {
        name
    };
    p.path
        .iter()
        .map(|l| i.tr(&l.label()).to_string())
        .chain(std::iter::once(name))
        .collect::<Vec<_>>()
        .join(" > ")
}

/// The options that differ from the defaults, shortly (the Format column).
fn options_summary(o: &Options, i: &I18n) -> String {
    let d = Options::default();
    let mut out = Vec::new();
    if o.min_digits > 0 {
        let fill: String = std::iter::repeat_n(o.filler, usize::from(o.min_digits)).collect();
        out.push(if o.pad_left {
            format!("{fill}x")
        } else {
            format!("x{fill}")
        });
    }
    if o.hide != Hide::Never {
        out.push(i.tr(hide_label(o.hide)).to_string());
    }
    if o.table != TableChoice::None {
        out.push(i.tr("Replacement texts").to_string());
    }
    if o.language != d.language {
        out.push(language_label(&o.language, i));
    }
    if o.compare_to_parent {
        out.push(i.tr("Compare to parent level").to_string());
    }
    out.join(", ")
}

fn hide_label(h: Hide) -> &'static str {
    match h {
        Hide::Never => "Never hide",
        Hide::Empty => "Hide if empty",
        Hide::HasValue => "Hide if it has the value",
        Hide::LacksValue => "Hide if it lacks the value",
        Hide::PreviousHidden => "Hide if the previous is hidden",
        Hide::PreviousShown => "Hide if the previous is shown",
    }
}

fn language_label(l: &Language, i: &I18n) -> String {
    match l {
        Language::Variable => i.tr("One language (variable)").into(),
        Language::AllDisplayed => i.tr("All displayed languages").into(),
        Language::Displayed(n) => format!("{} {n}", i.tr("Displayed language")),
        Language::Neutral => i.tr("Language-neutral").into(),
        Language::Specific(code) => format!("{} {code}", i.tr("Language")),
        Language::Source => i.tr("Source language").into(),
    }
}

impl AppState {
    /// Opens the format editor on `target` with its current format.
    pub fn open_format_editor(&mut self, target: Target) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let (class, text, marked, tabs) = match &target {
            Target::Objects { ids, key, slot } => {
                let first = ids
                    .first()
                    .and_then(|id| s.doc.get(*id))
                    .ok_or("nothing is selected")?;
                let class = formatted_class(&first.class, key);
                // The preview shows an object of the formatted kind: the owner itself, or for
                // a project format the first object that takes it.
                let marked = if first.class == class {
                    Some(first.id)
                } else {
                    s.doc
                        .iter()
                        .find(|o| {
                            o.class == class
                                && seized_core::block_format::project_format_key(o)
                                    == Some(key.as_str())
                        })
                        .map(|o| o.id)
                };
                let text = first
                    .props
                    .get(key, *slot)
                    .and_then(Value::as_text)
                    .unwrap_or("")
                    .to_string();
                (class, text, marked, false)
            }
            Target::DeviceTree => {
                let marked = s
                    .doc
                    .of_class(seized_core::function::CLASS)
                    .next()
                    .map(|o| o.id);
                (
                    seized_core::function::CLASS.to_string(),
                    self.settings
                        .text(seized_core::device_tree::FORMAT_SETTING)
                        .to_string(),
                    marked,
                    true,
                )
            }
            Target::SegmentDefinition { name, format } => {
                use seized_core::segments as sg;
                let marked = s
                    .doc
                    .of_class(sg::CLASS)
                    .find(|o| o.text(sg::DEFINITION_KEY) == name)
                    .map(|o| o.id);
                (sg::CLASS.to_string(), format.clone(), marked, true)
            }
            Target::PlannedValue {
                segment, format, ..
            } => (
                seized_core::segments::CLASS.to_string(),
                format.clone(),
                Some(*segment),
                true,
            ),
            Target::PdfNames { which, format } => {
                // The preview shows an object the export may take.
                let marked = s.doc.of_class(which.class()).next().map(|o| o.id);
                (which.class().to_string(), format.clone(), marked, false)
            }
        };
        let format = if text.trim().is_empty() {
            BlockFormat::default()
        } else {
            BlockFormat::from_text(&text).map_err(|e| format!("The format does not read: {e}"))?
        };
        let mut editor = FormatEditor::new(&class, format, marked, tabs);
        editor.folders = matches!(target, Target::PdfNames { .. });
        self.format_editor = Some(Box::new((target, editor)));
        Ok(())
    }

    /// Stores the editor's format at `target`; an empty format removes it.
    pub fn apply_format(&mut self, target: &Target, format: &BlockFormat) -> Result<(), String> {
        let empty = format == &BlockFormat::default();
        let value = (!empty).then(|| Value::Text(format.to_text()));
        match target {
            Target::Objects { ids, key, slot } => self.set_property(ids, key, *slot, value),
            Target::DeviceTree => self.set_setting(
                seized_core::device_tree::FORMAT_SETTING,
                value.unwrap_or(Value::Text(String::new())),
            ),
            Target::SegmentDefinition { name, .. } => {
                if let Some(crate::state::Dialog::SegmentDefinitions(d)) = self.dialog.as_mut()
                    && let Some(d) = d.definition_mut(name)
                {
                    d.format = if empty {
                        String::new()
                    } else {
                        format.to_text()
                    };
                }
                Ok(())
            }
            Target::PdfNames { which, .. } => {
                if let Some(crate::state::Dialog::ExportPdf(d)) = self.dialog.as_mut() {
                    let format = if empty {
                        String::new()
                    } else {
                        format.to_text()
                    };
                    d.values.set_format(*which, format);
                }
                Ok(())
            }
            Target::PlannedValue {
                placeholder,
                variable,
                ..
            } => {
                use seized_core::planning_macro::Planned;
                if let Some(crate::state::Dialog::Segment(d)) = self.dialog.as_mut() {
                    let value = if empty {
                        Planned::Text(String::new())
                    } else {
                        Planned::Property {
                            format: format.to_text(),
                        }
                    };
                    crate::segment_tabs_ui::plan_value(d, placeholder, variable, value);
                }
                Ok(())
            }
        }
    }
}

/// Draws the format editor opened by [`AppState::open_format_editor`], applying it on OK.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut open) = state.format_editor.take() else {
        return;
    };
    let (target, ed) = &mut *open;
    match editor_ui(state, ctx, ed) {
        Some(true) => {
            if let Err(e) = state.apply_format(target, &ed.format) {
                ed.error = Some(e);
                state.format_editor = Some(open);
            }
        }
        Some(false) => {}
        None => state.format_editor = Some(open),
    }
}

/// The editor window: `Some(true)` on OK (the format checked), `Some(false)` on Cancel.
pub fn editor_ui(state: &mut AppState, ctx: &egui::Context, ed: &mut FormatEditor) -> Option<bool> {
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Format"))
        .collapsible(false)
        .default_width(760.0)
        .show(ctx, |ui| {
            ui.columns(2, |cols| {
                available_ui(state, &mut cols[0], &i, ed);
                selected_ui(state, &mut cols[1], &i, ed);
            });
            ui.separator();
            options_ui(ui, &i, ed);
            ui.separator();
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Comment"));
                ui.text_edit_singleline(&mut ed.format.comment)
                    .labelled_by(l.id);
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Preview"));
                let preview = preview(state, ed);
                ui.label(RichText::new(preview).monospace());
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Copy format")).clicked() {
                    state.block_format_clipboard = Some(ed.format.clone());
                }
                let paste = state.block_format_clipboard.clone();
                if ui
                    .add_enabled(paste.is_some(), egui::Button::new(i.tr("Paste format")))
                    .clicked()
                    && let Some(f) = paste
                {
                    ed.format = f;
                    ed.selected = None;
                }
            });
            if let Some(e) = &ed.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    match answer {
        Some(true) => match ed.check() {
            Ok(()) => Some(true),
            Err(e) => {
                ed.error = Some(e);
                None
            }
        },
        other => other,
    }
}

/// The format's result on the marked object; a dash without one.
fn preview(state: &AppState, ed: &FormatEditor) -> String {
    let (Some(ctx), Some(id)) = (state.derived(), ed.marked) else {
        return "-".into();
    };
    ctx.doc
        .get(id)
        .map_or_else(|| "-".into(), |o| ed.format.evaluate(&ctx, o))
}

/// The value one element gives on the marked object (EDT-051: the Value column).
fn element_value(state: &AppState, ed: &FormatEditor, e: &Element) -> String {
    let single = BlockFormat {
        elements: vec![e.clone()],
        table: ed.format.table.clone(),
        ..Default::default()
    };
    let (Some(ctx), Some(id)) = (state.derived(), ed.marked) else {
        return String::new();
    };
    ctx.doc
        .get(id)
        .map(|o| single.evaluate(&ctx, o))
        .unwrap_or_default()
}

/// The available elements: the navigation path, the levels reachable from it, the
/// properties of its class, and the separator (EDT-051).
fn available_ui(state: &AppState, ui: &mut egui::Ui, i: &I18n, ed: &mut FormatEditor) {
    ui.strong(i.tr("Available elements"));
    // The path, from the formatted object (EDT-051: the navigation path).
    let root = PropertyRegistry::shared()
        .class(&ed.class)
        .next()
        .map_or(ed.class.clone(), |_| class_label(&ed.class, i));
    let path: Vec<String> = std::iter::once(root)
        .chain(ed.path.iter().map(|l| i.tr(&l.label()).to_string()))
        .collect();
    ui.label(path.join(" > "));
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !ed.path.is_empty(),
                egui::Button::new(i.tr("Previous level")),
            )
            .clicked()
        {
            ed.path.pop();
            ed.available = None;
        }
        let next = matches!(ed.available, Some(Available::Level(_)));
        if ui
            .add_enabled(next, egui::Button::new(i.tr("Next level")))
            .clicked()
            && let Some(a) = ed.available.clone()
        {
            ed.add(&a);
        }
        let addable = matches!(
            ed.available,
            Some(
                Available::Property(_)
                    | Available::Separator
                    | Available::Folder
                    | Available::Number
                    | Available::Operator(_)
            )
        );
        if ui
            .add_enabled(addable, egui::Button::new(i.tr("Add")))
            .clicked()
            && let Some(a) = ed.available.clone()
        {
            ed.add(&a);
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut ed.find).labelled_by(l.id);
        egui::ComboBox::from_id_salt("format_category")
            .selected_text(i.tr(ed.category.label()))
            .show_ui(ui, |ui| {
                for c in Category::ALL {
                    ui.selectable_value(&mut ed.category, c, i.tr(c.label()));
                }
            });
    });
    // Levels reachable from where the path ends; the object they reach in brackets.
    let reached = |level: Level| -> Option<String> {
        let ctx = state.derived()?;
        let mut o = ctx.doc.get(ed.marked?)?;
        for l in &ed.path {
            o = l.reach(&ctx, o)?;
        }
        let target = level.reach(&ctx, o)?;
        let shown = match target.class.as_str() {
            class::PAGE => seized_core::page::PageRef(target).full_name(&ctx.pages),
            class::PROJECT => target.text("project_name").to_string(),
            c if c == seized_core::function::CLASS => {
                seized_core::function::Function(target).device_tag(&ctx.completion.syntax)
            }
            _ => target
                .text(seized_core::identifier_db::IDENTIFIER_KEY)
                .to_string(),
        };
        (!shown.is_empty()).then_some(shown)
    };
    // The 50 subordinate device, subordinate 3D part placement and device group levels are
    // offered as far as the marked object has such objects, plus the next free index (all 50 without a
    // marked object would bury the other levels).
    let mut levels: Vec<(Level, Option<String>)> = Vec::new();
    for l in Level::from_class(ed.current_class()) {
        if let Some(prev) = l.previous()
            && !levels
                .last()
                .is_some_and(|(p, r)| *p == prev && r.is_some())
        {
            continue;
        }
        levels.push((l, reached(l)));
    }
    let needle = ed.find.trim().to_lowercase();
    egui::ScrollArea::vertical()
        .id_salt("format_available")
        .max_height(260.0)
        .show(ui, |ui| {
            for (level, reached) in levels {
                let name = i.tr(&level.label()).to_string();
                if !needle.is_empty() && !name.to_lowercase().contains(&needle) {
                    continue;
                }
                let shown = match reached {
                    Some(t) => format!("{name} [{t}] >"),
                    None => format!("{name} >"),
                };
                let a = Available::Level(level);
                let r = ui.selectable_label(ed.available.as_ref() == Some(&a), shown);
                if r.double_clicked() {
                    ed.add(&a);
                } else if r.clicked() {
                    ed.available = Some(a);
                }
            }
            // The separator, then what a calculation is made of (MD-043).
            let mut fixed = vec![
                (Available::Separator, i.tr("Separator").to_string()),
                (Available::Number, i.tr("Number").to_string()),
            ];
            if ed.folders {
                let label = i.tr("Directory separator").to_string();
                fixed.insert(1, (Available::Folder, label));
            }
            fixed.extend(Operator::ALL.map(|op| {
                (
                    Available::Operator(op),
                    format!("{} {}", i.tr("Operator"), op.symbol()),
                )
            }));
            for (a, label) in fixed {
                let r = ui.selectable_label(ed.available.as_ref() == Some(&a), label);
                if r.double_clicked() {
                    ed.add(&a);
                } else if r.clicked() {
                    ed.available = Some(a);
                }
            }
            let mut defs: Vec<_> = PropertyRegistry::shared()
                .class(ed.current_class())
                .filter(|d| ed.category.passes(&d.category))
                .filter(|d| {
                    needle.is_empty()
                        || i.tr(&d.name).to_lowercase().contains(&needle)
                        || d.key.contains(&needle)
                })
                .collect();
            defs.sort_by_key(|d| i.tr(&d.name).to_lowercase());
            for d in defs.into_iter().take(200) {
                let a = Available::Property(d.key.clone());
                let r = ui
                    .selectable_label(ed.available.as_ref() == Some(&a), i.tr(&d.name).to_string());
                if r.double_clicked() {
                    ed.add(&a);
                } else if r.clicked() {
                    ed.available = Some(a);
                }
            }
        });
}

fn class_label(class: &str, i: &I18n) -> String {
    match class {
        class::PAGE => i.tr("Page").into(),
        class::PROJECT => i.tr("Project").into(),
        c if c == seized_core::function::CLASS => i.tr("Function").into(),
        seized_core::segments::CLASS => i.tr("Segment").into(),
        seized_core::layout_space::CLASS => i.tr("Layout space").into(),
        other => other.into(),
    }
}

/// The selected elements with their format and value, reordered and removed (EDT-050).
fn selected_ui(state: &AppState, ui: &mut egui::Ui, i: &I18n, ed: &mut FormatEditor) {
    ui.strong(i.tr("Selected elements"));
    ui.horizontal(|ui| {
        let some = ed.selected.is_some();
        if ui
            .add_enabled(some, egui::Button::new(i.tr("Up")))
            .clicked()
        {
            ed.move_selected(-1);
        }
        if ui
            .add_enabled(some, egui::Button::new(i.tr("Down")))
            .clicked()
        {
            ed.move_selected(1);
        }
        if ui
            .add_enabled(some, egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            ed.remove_selected();
        }
    });
    let rows: Vec<(String, String, String)> = ed
        .format
        .elements
        .iter()
        .map(|e| match e {
            Element::Property(p) => (
                element_name(p, &ed.class, i),
                options_summary(&p.options, i),
                element_value(state, ed, e),
            ),
            Element::Separator { text } if ed.folders && text == "\\" => (
                i.tr("Directory separator").to_string(),
                String::new(),
                String::new(),
            ),
            Element::Separator { text } => (
                i.tr("Separator").to_string(),
                format!("\"{}\"", escape(text)),
                String::new(),
            ),
            Element::Number { value } => {
                (i.tr("Number").to_string(), String::new(), value.to_string())
            }
            Element::Operator { op } => (
                i.tr("Operator").to_string(),
                String::new(),
                op.symbol().to_string(),
            ),
        })
        .collect();
    egui::ScrollArea::vertical()
        .id_salt("format_selected")
        .max_height(260.0)
        .show(ui, |ui| {
            egui::Grid::new("format_selected_grid")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(i.tr("Name"));
                    ui.strong(i.tr("Format"));
                    ui.strong(i.tr("Value"));
                    ui.end_row();
                    for (k, (name, format, value)) in rows.into_iter().enumerate() {
                        if ui.selectable_label(ed.selected == Some(k), name).clicked() {
                            ed.selected = Some(k);
                        }
                        ui.label(format);
                        ui.label(value);
                        ui.end_row();
                    }
                });
        });
}

/// The options of the selected element (EDT-052, EDT-053).
fn options_ui(ui: &mut egui::Ui, i: &I18n, ed: &mut FormatEditor) {
    // MD-043: a format with an operator is calculated; its result's decimals.
    if ed
        .format
        .elements
        .iter()
        .any(|e| matches!(e, Element::Operator { .. }))
    {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Decimal places"));
            ui.add(egui::DragValue::new(&mut ed.format.rounding.decimals).range(0..=9))
                .labelled_by(l.id);
            ui.checkbox(&mut ed.format.rounding.variable, i.tr("Variable decimals"));
        });
    }
    let Some(k) = ed.selected else {
        ui.weak(i.tr("Select an element to set its format."));
        return;
    };
    let local = &mut ed.format.table;
    match ed.format.elements.get_mut(k) {
        Some(Element::Separator { text }) => {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Separator"));
                let mut shown = escape(text);
                if ui
                    .text_edit_singleline(&mut shown)
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("\\t is a tabulator, \\n a line break"))
                    .changed()
                {
                    *text = unescape(&shown);
                }
                for (label, add) in [("Blank", " "), ("Tabulator", "\t"), ("Line break", "\n")] {
                    if ui.button(format!("+ {}", i.tr(label))).clicked() {
                        text.push_str(add);
                    }
                }
            });
        }
        Some(Element::Property(p)) => property_options_ui(ui, i, &mut p.options, local),
        Some(Element::Number { value }) => {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Number"));
                ui.add(egui::DragValue::new(value).speed(0.1).max_decimals(6))
                    .labelled_by(l.id);
            });
        }
        Some(Element::Operator { op }) => {
            ui.horizontal(|ui| {
                ui.label(i.tr("Operator"));
                for o in Operator::ALL {
                    ui.selectable_value(op, o, o.symbol());
                }
            });
        }
        None => {}
    }
}

fn property_options_ui(ui: &mut egui::Ui, i: &I18n, o: &mut Options, local: &mut Vec<Replacement>) {
    egui::Grid::new("format_options")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Minimum digits"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut o.min_digits).range(0..=99))
                    .labelled_by(l.id);
                let f = ui.label(i.tr("Filler"));
                let mut filler = o.filler.to_string();
                if ui
                    .add(egui::TextEdit::singleline(&mut filler).desired_width(24.0))
                    .labelled_by(f.id)
                    .changed()
                    && let Some(c) = filler.chars().last()
                {
                    o.filler = c;
                }
                ui.radio_value(&mut o.pad_left, true, i.tr("Pad left"));
                ui.radio_value(&mut o.pad_left, false, i.tr("Pad right"));
            });
            ui.end_row();
            let l = ui.label(i.tr("Hide"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("format_hide")
                    .selected_text(i.tr(hide_label(o.hide)))
                    .show_ui(ui, |ui| {
                        for h in [
                            Hide::Never,
                            Hide::Empty,
                            Hide::HasValue,
                            Hide::LacksValue,
                            Hide::PreviousHidden,
                            Hide::PreviousShown,
                        ] {
                            ui.selectable_value(&mut o.hide, h, i.tr(hide_label(h)));
                        }
                    })
                    .response
                    .labelled_by(l.id);
                if matches!(o.hide, Hide::HasValue | Hide::LacksValue) {
                    let v = ui.label(i.tr("Value"));
                    ui.text_edit_singleline(&mut o.hide_value).labelled_by(v.id);
                }
            });
            ui.end_row();
            ui.label("");
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut o.hide_separator_before,
                    i.tr("Hide the preceding separator"),
                );
                ui.checkbox(
                    &mut o.hide_separator_after,
                    i.tr("Hide the following separator"),
                );
            });
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut o.compare_to_parent, i.tr("Compare to parent level"));
            ui.end_row();
            ui.label("");
            ui.horizontal(|ui| {
                ui.checkbox(&mut o.as_text, i.tr("Show values as text"));
                if o.as_text {
                    let l = ui.label(i.tr("Language"));
                    ui.add(egui::TextEdit::singleline(&mut o.text_language).desired_width(40.0))
                        .labelled_by(l.id);
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("Replacement texts"));
            ui.horizontal(|ui| {
                let shown = match o.table {
                    TableChoice::None => i.tr("None").to_string(),
                    TableChoice::Local => i.tr("Local table").to_string(),
                    TableChoice::Project(n) => format!("{} {n}", i.tr("Table")),
                };
                egui::ComboBox::from_id_salt("format_table")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut o.table, TableChoice::None, i.tr("None"));
                        ui.selectable_value(&mut o.table, TableChoice::Local, i.tr("Local table"));
                        if !matches!(o.table, TableChoice::Project(_))
                            && ui.selectable_label(false, i.tr("Project table")).clicked()
                        {
                            o.table = TableChoice::Project(1);
                        }
                    })
                    .response
                    .labelled_by(l.id);
                if let TableChoice::Project(n) = &mut o.table {
                    ui.add(egui::DragValue::new(n).range(1..=100));
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("Language"));
            ui.horizontal(|ui| {
                let choices = [
                    Language::Variable,
                    Language::AllDisplayed,
                    Language::Displayed(1),
                    Language::Neutral,
                    Language::Specific("en".into()),
                    Language::Source,
                ];
                let same = |a: &Language, b: &Language| {
                    std::mem::discriminant(a) == std::mem::discriminant(b)
                };
                egui::ComboBox::from_id_salt("format_language")
                    .selected_text(language_label(&o.language, i))
                    .show_ui(ui, |ui| {
                        for c in choices {
                            let label = match &c {
                                Language::Displayed(_) => i.tr("Displayed language").to_string(),
                                Language::Specific(_) => i.tr("Specific language").to_string(),
                                other => language_label(other, i),
                            };
                            if ui.selectable_label(same(&o.language, &c), label).clicked()
                                && !same(&o.language, &c)
                            {
                                o.language = c;
                            }
                        }
                    })
                    .response
                    .labelled_by(l.id);
                match &mut o.language {
                    Language::Displayed(n) => {
                        ui.add(egui::DragValue::new(n).range(1..=5));
                    }
                    Language::Specific(code) => {
                        ui.add(egui::TextEdit::singleline(code).desired_width(40.0));
                    }
                    _ => {}
                }
            });
            ui.end_row();
        });
    if o.table == TableChoice::Local {
        ui.label(i.tr("Local table"));
        rows_ui(ui, i, "format_local_table", local);
    }
}

/// A replacement text table: value and text per row, rows added and removed (EDT-049).
pub fn rows_ui(ui: &mut egui::Ui, i: &I18n, salt: &str, rows: &mut Vec<Replacement>) {
    let mut remove = None;
    egui::Grid::new(salt).num_columns(3).show(ui, |ui| {
        ui.strong(i.tr("Value"));
        ui.strong(i.tr("Replacement text"));
        ui.end_row();
        for (k, r) in rows.iter_mut().enumerate() {
            ui.add(egui::TextEdit::singleline(&mut r.value).desired_width(120.0));
            ui.add(egui::TextEdit::singleline(&mut r.text).desired_width(160.0));
            if ui.small_button("×").on_hover_text(i.tr("Remove")).clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        rows.remove(k);
    }
    if ui.button(i.tr("Add row")).clicked() {
        rows.push(Replacement {
            value: String::new(),
            text: String::new(),
        });
    }
}

/// The project's replacement text table `slot` being edited (EDT-049).
#[derive(Debug, Clone, PartialEq)]
pub struct TableDialog {
    pub project: ObjectId,
    pub slot: u16,
    pub rows: Vec<Replacement>,
    pub error: Option<String>,
}

impl AppState {
    /// Opens the project's replacement text table `slot`.
    pub fn open_replacement_table(&mut self, project: ObjectId, slot: u16) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let text = s
            .doc
            .get(project)
            .and_then(|o| {
                o.props
                    .get(seized_core::block_format::REPLACEMENT_KEY, slot)
            })
            .and_then(Value::as_text)
            .unwrap_or("");
        let table = if text.trim().is_empty() {
            seized_core::block_format::Table::default()
        } else {
            seized_core::block_format::Table::from_text(text)
                .map_err(|e| format!("The table does not read: {e}"))?
        };
        self.replacement_table = Some(TableDialog {
            project,
            slot,
            rows: table.rows,
            error: None,
        });
        Ok(())
    }
}

/// Draws the replacement text table opened by [`AppState::open_replacement_table`].
pub fn table_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.replacement_table.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(format!("{} {}", i.tr("Replacement texts"), d.slot))
        .id(egui::Id::unique("replacement_texts"))
        .collapsible(false)
        .show(ctx, |ui| {
            rows_ui(ui, &i, "replacement_table", &mut d.rows);
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    match answer {
        Some(true) => {
            let rows: Vec<Replacement> = d
                .rows
                .iter()
                .filter(|r| !r.value.is_empty() || !r.text.is_empty())
                .cloned()
                .collect();
            let value = (!rows.is_empty())
                .then(|| Value::Text(seized_core::block_format::Table { rows }.to_text()));
            if let Err(e) = state.set_property(
                &[d.project],
                seized_core::block_format::REPLACEMENT_KEY,
                d.slot,
                value,
            ) {
                d.error = Some(e);
                state.replacement_table = Some(d);
            }
        }
        Some(false) => {}
        None => state.replacement_table = Some(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separators_are_edited_with_escapes() {
        for t in ["a\tb", "\n\n", "x\\y", ", "] {
            assert_eq!(unescape(&escape(t)), t);
        }
        assert_eq!(unescape("\\n\\t"), "\n\t");
    }

    #[test]
    fn elements_are_added_ordered_and_removed() {
        let mut ed = FormatEditor::new(
            seized_core::function::CLASS,
            BlockFormat::default(),
            None,
            false,
        );
        ed.add(&Available::Property("dt_full".into()));
        ed.add(&Available::Separator);
        // A level is entered: what is added next is read there.
        ed.add(&Available::Level(Level::Page));
        assert_eq!(ed.current_class(), class::PAGE);
        ed.add(&Available::Property("page_name_full".into()));
        let keys = |ed: &FormatEditor| -> Vec<String> {
            ed.format
                .elements
                .iter()
                .map(|e| match e {
                    Element::Property(p) => format!("{:?}{}", p.path, p.key),
                    Element::Separator { .. } => "sep".into(),
                    Element::Number { value } => value.to_string(),
                    Element::Operator { op } => op.symbol().into(),
                })
                .collect()
        };
        assert_eq!(keys(&ed), ["[]dt_full", "sep", "[Page]page_name_full"]);
        ed.selected = Some(2);
        ed.move_selected(-1);
        ed.move_selected(-1);
        assert_eq!(keys(&ed), ["[Page]page_name_full", "[]dt_full", "sep"]);
        ed.remove_selected();
        assert_eq!(keys(&ed), ["[]dt_full", "sep"]);
        // MD-043: numbers and operators are added like the other elements.
        ed.selected = Some(1);
        ed.add(&Available::Operator(Operator::Divide));
        ed.add(&Available::Number);
        assert_eq!(keys(&ed), ["[]dt_full", "sep", "/", "0"]);
        // EDT-053: a tabulator is refused in block properties, allowed in tree formats.
        ed.format.elements[1] = Element::Separator { text: "\t".into() };
        assert!(ed.check().is_err());
        ed.tabs = true;
        assert!(ed.check().is_ok());
    }
}
