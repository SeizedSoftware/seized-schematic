//! The manufacturing data export / labeling dialog (T5.28, ADR-0083; spec RPT-036 to
//! RPT-044): the scheme with its header, label and footer, file and parts settings, and the
//! run over the page navigator's selection.

use std::path::PathBuf;

use eframe::egui;
use seized_core::labeling::{
    self as lb, Calculation, Element, FileType, Length, Part, Property, RunOptions, Scheme,
};
use seized_core::object::ObjectId;
use seized_core::scheme::{SchemeOrigin, SchemeSet};

use crate::i18n::I18n;
use crate::state::AppState;

/// The labeling schemes: the shipped ones, the first as Default.
pub fn default_schemes() -> SchemeSet {
    let shipped = lb::shipped();
    let mut set = SchemeSet::new(lb::SCHEME_GROUP, shipped[0].1.to_values());
    set.merge(
        shipped
            .into_iter()
            .skip(1)
            .map(|(name, s)| seized_core::scheme::Scheme {
                name: name.into(),
                description: s.description.clone(),
                origin: SchemeOrigin::Shipped,
                values: s.to_values(),
            }),
    );
    set
}

/// The dialog's tabs (RPT-038, RPT-041, RPT-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    Header,
    #[default]
    Label,
    Footer,
    File,
    Parts,
}

impl Tab {
    const ALL: [Tab; 5] = [Tab::Header, Tab::Label, Tab::Footer, Tab::File, Tab::Parts];

    fn label(self) -> &'static str {
        match self {
            Tab::Header => "Header",
            Tab::Label => "Label",
            Tab::Footer => "Footer",
            Tab::File => "File",
            Tab::Parts => "Parts",
        }
    }

    fn part(self) -> Option<Part> {
        match self {
            Tab::Header => Some(Part::Header),
            Tab::Label => Some(Part::Label),
            Tab::Footer => Some(Part::Footer),
            Tab::File | Tab::Parts => None,
        }
    }
}

/// A new scheme being named (RPT-036): its report type is fixed once made.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewScheme {
    pub name: String,
    pub description: String,
    pub report_type: String,
}

/// The dialog's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LabelingDialog {
    /// The scheme chosen, by name.
    pub scheme: String,
    /// Its settings as edited.
    pub edit: Scheme,
    pub tab: Tab,
    /// The selected element of the tab's list.
    pub selected: Option<usize>,
    /// The property chooser's search text and category (RPT-039).
    pub find: String,
    pub category: String,
    pub new: Option<NewScheme>,
    /// The output language; none: all displayed languages (RPT-044).
    pub lang: Option<String>,
    pub label_repeats: usize,
    pub total_repeats: usize,
    /// The whole project, whatever pages are selected (AUTO-035: the `label` action).
    pub whole_project: bool,
    /// Which records are output and in what order (AUTO-035: the `label` action).
    pub records: seized_core::report::ReportSettings,
    /// Export and start the application (RPT-044).
    pub start: bool,
    pub error: Option<String>,
    pub message: Option<String>,
}

impl AppState {
    /// The labeling dialog on the scheme used last, else the Default.
    pub fn labeling_dialog(&self) -> LabelingDialog {
        let last = self.settings.text(LAST_SETTING);
        let name = if self.labeling_schemes.get(&last).is_some() {
            last
        } else {
            seized_core::scheme::DEFAULT_SCHEME.to_string()
        };
        LabelingDialog {
            edit: self.labeling_scheme(&name),
            scheme: name,
            label_repeats: 1,
            total_repeats: 1,
            lang: Some(self.lang.0.clone()),
            ..Default::default()
        }
    }

    /// Scheme `name`'s settings (the Default's when it does not read).
    pub fn labeling_scheme(&self, name: &str) -> Scheme {
        self.labeling_schemes
            .get(name)
            .and_then(|s| Scheme::from_values(&s.values).ok())
            .unwrap_or_default()
    }

    /// Saves `scheme` as user scheme `name` (shipped ones are read-only).
    pub fn save_labeling_scheme(&mut self, name: &str, scheme: &Scheme) -> Result<(), String> {
        self.labeling_schemes
            .save(name, scheme.to_values())
            .map_err(|e| e.to_string())?;
        self.save_scheme_set(&self.labeling_schemes)
    }

    /// Makes user scheme `n` (RPT-036).
    pub fn new_labeling_scheme(&mut self, n: &NewScheme) -> Result<(), String> {
        if seized_core::form::form_type(&n.report_type).is_none() {
            return Err("Choose a report type".into());
        }
        let scheme = Scheme::new(&n.report_type, &n.description);
        self.labeling_schemes
            .create(
                &n.name,
                &n.description,
                SchemeOrigin::User,
                scheme.to_values(),
            )
            .map_err(|e| e.to_string())?;
        self.save_scheme_set(&self.labeling_schemes)
    }

    /// The records of `d` within the page navigator's selection (RPT-044): those on
    /// selected pages, all with no page selected or with `whole_project`.
    fn labeling_records<'a>(
        &self,
        ctx: &seized_core::derived::Context<'a>,
        d: &LabelingDialog,
    ) -> Vec<seized_core::form_fill::Record<'a>> {
        let base = seized_core::report::RecordSettings::from_settings(&self.settings);
        let records = lb::records(ctx, &d.edit, &base, &d.records);
        if d.whole_project {
            return records;
        }
        let pages: Vec<ObjectId> = self
            .selection()
            .into_iter()
            .filter(|id| {
                ctx.doc
                    .get(*id)
                    .is_some_and(|o| o.class == seized_core::props::class::PAGE)
            })
            .collect();
        if pages.is_empty() {
            return records;
        }
        records
            .into_iter()
            .filter(|r| {
                r.objects.values().flatten().any(|o| {
                    seized_core::find::page_of(ctx.doc, o).is_some_and(|p| pages.contains(&p))
                })
            })
            .collect()
    }

    /// The pages of `d`'s scheme and how many labels they hold; `actions` answers the
    /// scheme's action elements (RPT-037).
    fn labeling_pages(
        &self,
        d: &LabelingDialog,
        actions: &mut lb::ActionHook<'_>,
    ) -> Result<(Vec<lb::Page>, usize), String> {
        let scheme = &d.edit;
        let langs: Vec<seized_core::value::Lang> = match &d.lang {
            Some(l) => vec![seized_core::value::Lang::new(l)],
            None => self
                .derived()
                .ok_or("no project is open")?
                .displayed_languages(),
        };
        let contexts: Vec<seized_core::derived::Context<'_>> = langs
            .into_iter()
            .map(|l| self.derived_in(l))
            .collect::<Option<_>>()
            .ok_or("no project is open")?;
        let records = self.labeling_records(&contexts[0], d);
        let o = RunOptions {
            label_repeats: d.label_repeats.max(1),
            total_repeats: d.total_repeats.max(1),
        };
        let pages = lb::run(&contexts, scheme, &records, &o, actions);
        Ok((pages, records.len() * o.label_repeats * o.total_repeats))
    }

    /// Runs `d`'s scheme into its target file (RPT-044); returns the file and the labels
    /// written. The scheme's action elements (RPT-037) run their actions (script-declared
    /// ones too, ADR-0093) with the label's values so far as parameters; the `result` is
    /// the element's text. The labels are made twice: once to learn the calls, which need
    /// the state while the project data is not borrowed, then with their answers.
    pub fn run_labeling(&mut self, d: &LabelingDialog) -> Result<(PathBuf, usize), String> {
        let scheme = &d.edit;
        let problems = scheme.check();
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        let target = self.labeling_target(scheme)?;
        type Call = (String, Vec<(String, String)>);
        let mut answers: std::collections::HashMap<Call, String> = Default::default();
        if scheme
            .label
            .iter()
            .any(|e| matches!(e, Element::Action { .. }))
        {
            let mut calls: Vec<Call> = Vec::new();
            self.labeling_pages(d, &mut |name, values| {
                let call = (name.to_string(), values.to_vec());
                if !calls.contains(&call) {
                    calls.push(call);
                }
                String::new()
            })?;
            for call in calls {
                let mut c: seized_core::action::ActionContext = call.1.iter().cloned().collect();
                self.run_action(Some(seized_core::action::Channel::Script), &call.0, &mut c)
                    .map_err(|e| format!("{}: {e}", call.0))?;
                let result = c.get(seized_core::action::RESULT).unwrap_or("").to_string();
                answers.insert(call, result);
            }
        }
        let (pages, n) = self.labeling_pages(d, &mut |name, values| {
            answers
                .get(&(name.to_string(), values.to_vec()))
                .cloned()
                .unwrap_or_default()
        })?;
        let break_at_dt = scheme
            .footer
            .iter()
            .any(|e| matches!(e, Element::PageBreakAtDt));
        let umlauts = |t: String| {
            if scheme.file.umlauts {
                t
            } else {
                lb::without_umlauts(&t)
            }
        };
        let bytes = match scheme.file.file_type {
            FileType::Text => seized_io::list_file::encode(
                &umlauts(lb::to_text(scheme, &pages)),
                scheme.file.charset,
            ),
            FileType::Xml => umlauts(lb::to_xml(scheme, &pages)).into_bytes(),
            FileType::Spreadsheet if !scheme.file.template.trim().is_empty() => {
                // RPT-042: the template filled at its markers, the output language's sheet.
                let template = std::fs::read(scheme.file.template.trim())
                    .map_err(|e| format!("{}: {e}", scheme.file.template))?;
                let values: Vec<seized_io::workbook_template::PageValues> = pages
                    .iter()
                    .map(|p| {
                        let (header, labels, footer) = lb::sections(p);
                        seized_io::workbook_template::PageValues {
                            name: if break_at_dt {
                                p.name.clone()
                            } else {
                                String::new()
                            },
                            header,
                            labels,
                            footer,
                            ..seized_io::workbook_template::PageValues::default()
                        }
                    })
                    .collect();
                let mut langs: Vec<String> = d.lang.iter().cloned().collect();
                langs.push(self.lang.0.clone());
                langs.push(self.settings.text("user.gui.alt_language"));
                seized_io::workbook_template::fill(&template, &values, &langs)?
            }
            FileType::Spreadsheet => {
                // A sheet per page; the label titles head the first sheet.
                let sheets: Vec<(String, Vec<Vec<String>>)> = pages
                    .iter()
                    .enumerate()
                    .map(|(k, p)| {
                        let mut rows = lb::cells(p);
                        if k == 0 {
                            rows.insert(0, lb::titles(scheme));
                        }
                        let name = if p.name.is_empty() {
                            format!("{}", k + 1)
                        } else {
                            p.name.clone()
                        };
                        (name, rows)
                    })
                    .collect();
                seized_io::list_file::write_xlsx(&sheets)
            }
        };
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&target, bytes).map_err(|e| format!("{}: {e}", target.display()))?;
        Ok((target, n))
    }

    /// The scheme's target file, its variables replaced: `$(PROJECT)` is the project's
    /// folder, `$(DOC)` the documents folder; a relative path lies in the project's folder.
    fn labeling_target(&self, scheme: &Scheme) -> Result<PathBuf, String> {
        let project = self.project.as_ref().ok_or("no project is open")?;
        let dir = project
            .db_path()
            .parent()
            .map(PathBuf::from)
            .unwrap_or_default();
        let mut name = scheme.file.target.trim().to_string();
        if name.is_empty() {
            name = format!("labeling.{}", scheme.file.file_type.extension());
        }
        let name = name
            .replace("$(PROJECT)", &dir.to_string_lossy())
            .replace("$(DOC)", &self.projects_dir.to_string_lossy());
        let path = PathBuf::from(name);
        Ok(if path.is_absolute() {
            path
        } else {
            dir.join(path)
        })
    }
}

/// The user setting naming the scheme used last.
pub const LAST_SETTING: &str = "user.labeling.scheme";

/// The elements one may add to `part` (RPT-037).
fn available(report_type: &str, part: Part) -> Vec<(&'static str, Element)> {
    let element = seized_core::form::form_type(report_type)
        .and_then(|t| t.elements.first())
        .map(|e| e.key.clone())
        .unwrap_or_else(|| "record".into());
    let all = vec![
        (
            "Property",
            Element::Property(Property::of(&element, seized_core::derived::DT_FULL_KEY)),
        ),
        ("Separator", Element::Separator { text: " ".into() }),
        ("Line break", Element::LineBreak),
        ("Page break", Element::PageBreak),
        ("Page break at device tag change", Element::PageBreakAtDt),
        (
            "Calculation",
            Element::Calculation(Calculation {
                element,
                index: 1,
                expression: String::new(),
                min_digits: 0,
                filler: '0',
                decimals: 0,
                variable: true,
                length: Length::Unlimited,
                title: String::new(),
            }),
        ),
        (
            "Action",
            Element::Action {
                name: String::new(),
            },
        ),
    ];
    all.into_iter()
        .filter(|(_, e)| e.allowed_in(part))
        .collect()
}

fn list_of(s: &mut Scheme, part: Part) -> &mut Vec<Element> {
    match part {
        Part::Header => &mut s.header,
        Part::Label => &mut s.label,
        Part::Footer => &mut s.footer,
    }
}

/// The dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut LabelingDialog,
) -> bool {
    let mut close = false;
    scheme_row(state, ui, i, d);
    if let Some(n) = d.new.as_mut() {
        let mut done = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(i.tr("New scheme"));
            egui::Grid::new("labeling_new")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Name"));
                    ui.text_edit_singleline(&mut n.name).labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Description"));
                    ui.text_edit_singleline(&mut n.description)
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Report type"));
                    let current = seized_core::form::form_type(&n.report_type)
                        .map_or_else(String::new, |t| i.tr(&t.name).to_string());
                    egui::ComboBox::from_id_salt("labeling_new_type")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for t in seized_core::form::form_types() {
                                ui.selectable_value(
                                    &mut n.report_type,
                                    t.key.clone(),
                                    i.tr(&t.name),
                                );
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                });
            done = crate::app::ok_cancel(ui, i, "OK");
        });
        match done {
            Some(true) => {
                let n = n.clone();
                match state.new_labeling_scheme(&n) {
                    Ok(()) => {
                        d.scheme = n.name.trim().to_string();
                        d.edit = state.labeling_scheme(&d.scheme);
                        d.new = None;
                    }
                    Err(e) => d.error = Some(e),
                }
            }
            Some(false) => d.new = None,
            None => {}
        }
    }
    ui.horizontal(|ui| {
        ui.label(i.tr("Report type"));
        let name = seized_core::form::form_type(&d.edit.report_type)
            .map_or_else(|| d.edit.report_type.clone(), |t| i.tr(&t.name).to_string());
        ui.strong(name);
    });
    ui.horizontal(|ui| {
        for t in Tab::ALL {
            if ui.selectable_label(d.tab == t, i.tr(t.label())).clicked() {
                d.tab = t;
                d.selected = None;
            }
        }
    });
    ui.separator();
    match d.tab.part() {
        Some(part) => elements_tab(state, ui, i, d, part),
        None if d.tab == Tab::File => file_tab(state, ui, i, d),
        None => parts_tab(ui, i, d),
    }
    ui.separator();
    run_row(state, ui, i, d);
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if let Some(m) = &d.message {
        ui.label(m);
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("Export")).clicked() {
            d.error = None;
            match state.run_labeling(d) {
                Ok((file, n)) => {
                    d.message = Some(format!(
                        "{n} {} {}",
                        i.tr("labels written to"),
                        file.display()
                    ));
                    if d.start {
                        state.launch = Some(format!("file://{}", file.display()));
                    }
                    if let Err(e) = state.set_setting(
                        LAST_SETTING,
                        seized_core::value::Value::Text(d.scheme.clone()),
                    ) {
                        state.report_error(e);
                    }
                }
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Close")).clicked() {
            close = true;
        }
    });
    close
}

/// The scheme drop-down with New, Save and Delete (RPT-036).
fn scheme_row(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut LabelingDialog) {
    let shipped = state
        .labeling_schemes
        .get(&d.scheme)
        .is_none_or(|s| s.origin.read_only());
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Settings"));
        let mut chosen = None;
        egui::ComboBox::from_id_salt("labeling_scheme")
            .selected_text(&d.scheme)
            .show_ui(ui, |ui| {
                for name in state.labeling_schemes.names() {
                    if ui.selectable_label(d.scheme == name, name).clicked() {
                        chosen = Some(name.to_string());
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if let Some(name) = chosen {
            d.edit = state.labeling_scheme(&name);
            d.scheme = name;
            d.selected = None;
        }
        if ui.button(i.tr("New…")).clicked() {
            d.new = Some(NewScheme {
                report_type: d.edit.report_type.clone(),
                ..Default::default()
            });
        }
        if ui
            .add_enabled(!shipped, egui::Button::new(i.tr("Save")))
            .on_disabled_hover_text(i.tr("Shipped schemes are read-only; make a new one"))
            .clicked()
        {
            let (name, edit) = (d.scheme.clone(), d.edit.clone());
            d.error = state.save_labeling_scheme(&name, &edit).err();
        }
        if ui
            .add_enabled(!shipped, egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            let r = state
                .labeling_schemes
                .delete(&d.scheme)
                .map_err(|e| e.to_string())
                .and_then(|_| state.save_scheme_set(&state.labeling_schemes));
            match r {
                Ok(()) => {
                    d.scheme = seized_core::scheme::DEFAULT_SCHEME.into();
                    d.edit = state.labeling_scheme(&d.scheme);
                }
                Err(e) => d.error = Some(e),
            }
        }
    });
    if !d.edit.description.is_empty() {
        ui.weak(&d.edit.description);
    }
}

/// Header, label or footer: available and selected elements, the selected one's settings
/// (RPT-038).
fn elements_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut LabelingDialog, part: Part) {
    let report_type = d.edit.report_type.clone();
    let spreadsheet = d.edit.file.file_type == FileType::Spreadsheet;
    match part {
        Part::Header => {
            ui.add_enabled(
                !spreadsheet,
                egui::Checkbox::new(&mut d.edit.header_all_pages, i.tr("Use for all pages")),
            );
        }
        Part::Footer => {
            ui.add_enabled(
                !spreadsheet,
                egui::Checkbox::new(&mut d.edit.footer_all_pages, i.tr("Use for all pages")),
            );
        }
        Part::Label => {
            egui::Grid::new("labeling_label")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Number of adjacent labels"));
                    ui.add(egui::DragValue::new(&mut d.edit.adjacent).range(1..=100))
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Separator between labels"));
                    ui.text_edit_singleline(&mut d.edit.adjacent_separator)
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Rows of labels per page"));
                    ui.add(egui::DragValue::new(&mut d.edit.rows_per_page).range(1..=lb::MAX_ROWS))
                        .labelled_by(l.id);
                    ui.end_row();
                });
        }
    }
    ui.columns(2, |cols| {
        cols[0].label(i.tr("Available"));
        for (name, e) in available(&report_type, part) {
            if cols[0].button(i.tr(name)).clicked() {
                let list = list_of(&mut d.edit, part);
                list.push(e);
                d.selected = Some(list.len() - 1);
            }
        }
        cols[1].label(i.tr("Selected"));
        let list = list_of(&mut d.edit, part);
        let mut action: Option<(usize, i32)> = None;
        for (k, e) in list.iter().enumerate() {
            cols[1].horizontal(|ui| {
                if ui
                    .selectable_label(d.selected == Some(k), e.symbol())
                    .clicked()
                {
                    d.selected = Some(k);
                }
                if ui.small_button("⏶").clicked() {
                    action = Some((k, -1));
                }
                if ui.small_button("⏷").clicked() {
                    action = Some((k, 1));
                }
                if ui.small_button("✖").clicked() {
                    action = Some((k, 0));
                }
            });
        }
        if let Some((k, by)) = action {
            match by {
                0 => {
                    list.remove(k);
                    d.selected = None;
                }
                -1 if k > 0 => {
                    list.swap(k, k - 1);
                    d.selected = Some(k - 1);
                }
                1 if k + 1 < list.len() => {
                    list.swap(k, k + 1);
                    d.selected = Some(k + 1);
                }
                _ => {}
            }
        }
    });
    let (find, category) = (&mut d.find, &mut d.category);
    let Some(k) = d.selected else { return };
    let Some(e) = list_of(&mut d.edit, part).get_mut(k) else {
        return;
    };
    ui.separator();
    element_settings(state, ui, i, &report_type, e, find, category);
}

/// The data elements of `report_type`, for the element choice.
fn data_elements(report_type: &str) -> Vec<(String, String)> {
    seized_core::form::form_type(report_type)
        .map(|t| {
            t.elements
                .iter()
                .map(|e| (e.key.clone(), e.name.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn element_choice(
    ui: &mut egui::Ui,
    i: &I18n,
    report_type: &str,
    element: &mut String,
    index: &mut u16,
) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Element"));
        let elements = data_elements(report_type);
        let current = elements
            .iter()
            .find(|(k, _)| k == element)
            .map_or_else(|| element.clone(), |(_, n)| i.tr(n).to_string());
        egui::ComboBox::from_id_salt("labeling_element")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (k, n) in &elements {
                    ui.selectable_value(element, k.clone(), i.tr(n));
                }
            })
            .response
            .labelled_by(l.id);
        let l = ui.label(i.tr("Index"));
        ui.add(egui::DragValue::new(index).range(0..=10))
            .labelled_by(l.id)
            .on_hover_text(i.tr("0: every object of the element, joined by the separator"));
    });
}

fn length_ui(ui: &mut egui::Ui, i: &I18n, length: &mut Length) {
    ui.horizontal(|ui| {
        let (mut mode, mut chars, mut right) = match *length {
            Length::Unlimited => (0, 10, false),
            Length::Limited { chars } => (1, chars, false),
            Length::Fixed { chars, right } => (2, chars, right),
        };
        ui.radio_value(&mut mode, 0, i.tr("Unlimited"));
        ui.radio_value(&mut mode, 1, i.tr("Limited"));
        ui.radio_value(&mut mode, 2, i.tr("Fixed"));
        if mode > 0 {
            let l = ui.label(i.tr("Number of characters"));
            ui.add(egui::DragValue::new(&mut chars).range(1..=10_000))
                .labelled_by(l.id);
        }
        if mode == 2 {
            ui.checkbox(&mut right, i.tr("Right-aligned"));
        }
        *length = match mode {
            0 => Length::Unlimited,
            1 => Length::Limited { chars },
            _ => Length::Fixed { chars, right },
        };
    });
}

/// The selected element's settings: the property dialog (RPT-039), the separator dialog,
/// the calculation (RPT-040) and the action's extension name.
fn element_settings(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    report_type: &str,
    e: &mut Element,
    find: &mut String,
    category: &mut String,
) {
    match e {
        Element::Property(p) => {
            element_choice(ui, i, report_type, &mut p.element, &mut p.index);
            property_chooser(state, ui, i, report_type, p, find, category);
            length_ui(ui, i, &mut p.length);
            ui.horizontal(|ui| {
                ui.checkbox(&mut p.line_breaks, i.tr("Apply line breaks"));
                let l = ui.label(i.tr("Separator for index 0"));
                ui.add(egui::TextEdit::singleline(&mut p.separator).desired_width(60.0))
                    .labelled_by(l.id);
                let l = ui.label(i.tr("Column title"));
                ui.text_edit_singleline(&mut p.title).labelled_by(l.id);
            });
            // RPT-039: the value/unit level, and the total of a summarized part's records.
            egui::Grid::new("labeling_value_unit")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.strong(i.tr("Value / unit"));
                    ui.end_row();
                    crate::widgets::value_unit_rows(
                        ui,
                        i,
                        "labeling_unit",
                        &mut p.unit,
                        &mut p.decimals,
                        &mut p.variable_decimals,
                        &mut p.zero_blank,
                    );
                });
            if report_type == seized_core::report::SUMMARIZED_PARTS_LIST {
                ui.checkbox(&mut p.sum_in_line, i.tr("Summation in one line"))
                    .on_hover_text(
                        i.tr("The total over the part's records, e.g. the total cable length"),
                    );
            }
        }
        Element::Separator { text } => {
            ui.horizontal(|ui| {
                if ui.button(i.tr("Blank")).clicked() {
                    *text = " ".into();
                }
                if ui.button(i.tr("Tab")).clicked() {
                    *text = "\t".into();
                }
                if ui.button(i.tr("Line break")).clicked() {
                    *text = "\n".into();
                }
                let l = ui.label(i.tr("Other characters"));
                ui.text_edit_singleline(text).labelled_by(l.id);
                ui.weak(format!("{} {}", text.chars().count(), i.tr("characters")));
            });
        }
        Element::Calculation(c) => {
            element_choice(ui, i, report_type, &mut c.element, &mut c.index);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Calculation"));
                ui.add(egui::TextEdit::singleline(&mut c.expression).desired_width(320.0))
                    .labelled_by(l.id)
                    .on_hover_text(i.tr(
                        "Property keys, numbers, + - * / and parentheses, e.g. part.price * (100 - 10) / 100",
                    ));
            });
            if let Err(err) = lb::Expr::parse(&c.expression) {
                ui.colored_label(ui.visuals().error_fg_color, err);
            }
            egui::Grid::new("labeling_calc")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Minimum digits before the decimal point"));
                    ui.add(egui::DragValue::new(&mut c.min_digits).range(0..=30))
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Filler character"));
                    let mut filler = c.filler.to_string();
                    if ui
                        .add(egui::TextEdit::singleline(&mut filler).desired_width(30.0))
                        .labelled_by(l.id)
                        .changed()
                        && let Some(ch) = filler.chars().last()
                    {
                        c.filler = ch;
                    }
                    ui.end_row();
                    let l = ui.label(i.tr("Decimal places"));
                    ui.add(egui::DragValue::new(&mut c.decimals).range(0..=12))
                        .labelled_by(l.id);
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut c.variable, i.tr("Decimal places, variable"));
                    ui.end_row();
                    let l = ui.label(i.tr("Column title"));
                    ui.text_edit_singleline(&mut c.title).labelled_by(l.id);
                    ui.end_row();
                });
            length_ui(ui, i, &mut c.length);
        }
        Element::Action { name } => {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Extension"));
                ui.text_edit_singleline(name).labelled_by(l.id);
            });
        }
        Element::LineBreak | Element::PageBreak | Element::PageBreakAtDt => {
            ui.weak(i.tr("This element has no settings."));
        }
    }
}

/// The property list of the element's class with a category selector and a search box
/// matching names and keys (RPT-039).
fn property_chooser(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    report_type: &str,
    p: &mut Property,
    find: &mut String,
    category: &mut String,
) {
    // RPT-036: without a project (schemes managed from the user settings) the standard
    // properties are offered.
    let reg: &seized_core::props::PropertyRegistry = match state.session() {
        Some(s) => &s.registry,
        None => seized_core::props::PropertyRegistry::shared(),
    };
    let class = seized_core::form::element_class(report_type, &p.element);
    let props: Vec<_> = reg.listed(class).collect();
    let mut categories: Vec<String> = props.iter().map(|d| d.category.clone()).collect();
    categories.sort();
    categories.dedup();
    let key = p.heading();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Property"));
        ui.strong(&key).labelled_by(l.id);
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Category"));
        let all = i.tr("All").to_string();
        egui::ComboBox::from_id_salt("labeling_category")
            .selected_text(if category.is_empty() {
                all.clone()
            } else {
                category.clone()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(category, String::new(), all);
                for c in &categories {
                    ui.selectable_value(category, c.clone(), c);
                }
            })
            .response
            .labelled_by(l.id);
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(find).labelled_by(l.id);
    });
    let needle = find.to_lowercase();
    egui::ScrollArea::vertical()
        .id_salt("labeling_props")
        .max_height(140.0)
        .show(ui, |ui| {
            for d in props.iter().filter(|d| {
                (category.is_empty() || d.category == *category)
                    && (needle.is_empty()
                        || d.name.to_lowercase().contains(&needle)
                        || d.key.contains(&needle))
            }) {
                if ui
                    .selectable_label(d.key == key, format!("{} ({})", i.tr(&d.name), d.key))
                    .clicked()
                {
                    p.format = seized_core::block_format::BlockFormat::of_property(&d.key);
                }
            }
        });
}

/// The file tab (RPT-041).
fn file_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut LabelingDialog) {
    let f = &mut d.edit.file;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("File type"));
        for t in FileType::ALL {
            ui.radio_value(&mut f.file_type, t, i.tr(t.label()))
                .labelled_by(l.id);
        }
    });
    egui::Grid::new("labeling_file")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Target file"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut f.target).labelled_by(l.id);
                if ui.small_button("$(PROJECT)").clicked() {
                    f.target.insert_str(0, "$(PROJECT)/");
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("Template"));
            ui.add_enabled_ui(f.file_type == FileType::Spreadsheet, |ui| {
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut f.template).labelled_by(l.id);
                    if ui.button("…").clicked()
                        && let Some(p) = state
                            .picker
                            .open_file(&state.projects_dir, crate::picker::FileKind::Workbook)
                    {
                        f.template = p.to_string_lossy().into_owned();
                    }
                });
            });
            ui.end_row();
            let l = ui.label(i.tr("Character set"));
            ui.add_enabled_ui(f.file_type == FileType::Text, |ui| {
                egui::ComboBox::from_id_salt("labeling_charset")
                    .selected_text(i.tr(f.charset.label()))
                    .show_ui(ui, |ui| {
                        for c in seized_core::plc_list_format::Charset::ALL {
                            ui.selectable_value(&mut f.charset, c, i.tr(c.label()));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut f.umlauts, i.tr("Allow umlauts"));
            ui.end_row();
        });
}

/// The parts tab (RPT-043, PART-025).
fn parts_tab(ui: &mut egui::Ui, i: &I18n, d: &mut LabelingDialog) {
    let p = &mut d.edit.parts;
    let parts_report = matches!(
        d.edit.report_type.as_str(),
        seized_core::report::PARTS_LIST | seized_core::report::SUMMARIZED_PARTS_LIST
    );
    ui.add_enabled_ui(parts_report, |ui| {
        ui.checkbox(&mut p.break_up_assemblies, i.tr("Break up assemblies"));
        ui.checkbox(&mut p.break_up_modules, i.tr("Break up modules"));
        ui.add_enabled_ui(p.break_up_assemblies || p.break_up_modules, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Up to level"));
                ui.add(egui::DragValue::new(&mut p.level).range(1..=20))
                    .labelled_by(l.id);
            });
        });
        ui.checkbox(&mut p.combine, i.tr("Combine parts of a device"));
    });
    ui.label(i.tr("Include parts"));
    for c in seized_core::bom::Category::ALL {
        let mut on = p.include.is_empty() || p.include.iter().any(|k| k == c.key());
        if ui.checkbox(&mut on, i.tr(c.label())).changed() {
            if p.include.is_empty() {
                p.include = seized_core::bom::Category::ALL
                    .iter()
                    .map(|c| c.key().to_string())
                    .collect();
            }
            if on {
                p.include.push(c.key().to_string());
            } else {
                p.include.retain(|k| k != c.key());
            }
        }
    }
    // CAB-070: both apply on top of the categories.
    ui.checkbox(&mut p.harness_assembly, i.tr("Wire harness assembly parts"));
    ui.checkbox(
        &mut p.harness_components,
        i.tr("Wire harness component parts"),
    );
}

/// Language, repetitions and the output type (RPT-044).
fn run_row(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut LabelingDialog) {
    egui::Grid::new("labeling_run")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Language"));
            let all = i.tr("All displayed languages").to_string();
            egui::ComboBox::from_id_salt("labeling_lang")
                .selected_text(d.lang.clone().unwrap_or_else(|| all.clone()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.lang, None, all);
                    for l in crate::i18n::I18n::languages() {
                        ui.selectable_value(&mut d.lang, Some(l.to_string()), l);
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Repetitions per label"));
            ui.add(egui::DragValue::new(&mut d.label_repeats).range(1..=1000))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Repetitions of total output"));
            ui.add(egui::DragValue::new(&mut d.total_repeats).range(1..=1000))
                .labelled_by(l.id);
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut d.start, i.tr("Export and start application"));
            ui.end_row();
        });
    let pages = state
        .selection()
        .into_iter()
        .filter(|id| {
            state
                .session()
                .and_then(|s| s.doc.get(*id))
                .is_some_and(|o| o.class == seized_core::props::class::PAGE)
        })
        .count();
    ui.weak(if pages == 0 {
        i.tr("Scope: the whole project").to_string()
    } else {
        format!("{} {pages}", i.tr("Scope: selected pages:"))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_wire_label_list_is_exported_through_a_scheme() {
        // T5.28 AC: a wire label list export; RPT-036: a new scheme keeps its report type.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        for x in [40.0, 80.0] {
            for y in [200.0, 160.0] {
                s.place_symbol(
                    page,
                    seized_geom::Point::new(x, y),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            }
        }
        s.update_connections(true).unwrap();
        let wires = seized_core::connection::connections(&s.session().unwrap().doc).count();
        assert_eq!(wires, 2);
        s.new_labeling_scheme(&NewScheme {
            name: "Mine".into(),
            description: "test".into(),
            report_type: "terminal_diagram".into(),
        })
        .unwrap();
        assert_eq!(s.labeling_scheme("Mine").report_type, "terminal_diagram");
        let mut d = s.labeling_dialog();
        d.scheme = "Wire labels".into();
        d.edit = s.labeling_scheme("Wire labels");
        assert_eq!(d.edit.report_type, "connection_list");
        d.edit.file.target = "wires.txt".into();
        let (file, n) = s.run_labeling(&d).unwrap();
        assert_eq!(n, wires);
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().all(|l| l.contains(" / ")), "{text}");
        // As a workbook and as XML.
        d.edit.file.file_type = FileType::Spreadsheet;
        d.edit.file.target = "wires.xlsx".into();
        let (file, _) = s.run_labeling(&d).unwrap();
        let rows = seized_io::list_file::read_xlsx(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(rows[0], lb::titles(&d.edit));
        // Through a template with language sheets (RPT-042): the dialog language's is filled.
        let template = tmp.path().join("template.xlsx");
        let marked = |name: &str| {
            (
                name.to_string(),
                vec![vec![seized_io::workbook_template::LABEL_MARKER.to_string()]],
            )
        };
        std::fs::write(
            &template,
            seized_io::list_file::write_xlsx(&[marked("de"), marked("en")]),
        )
        .unwrap();
        d.edit.file.template = template.to_string_lossy().into_owned();
        d.lang = Some("de".into());
        d.edit.file.target = "wires_template.xlsx".into();
        let (file, _) = s.run_labeling(&d).unwrap();
        let rows = seized_io::list_file::read_xlsx(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(rows.len(), 2, "the first (de) sheet holds the two wires");
        // A cell per value: the separator is the spreadsheet's to format.
        assert_eq!(rows[0].len(), 2);
        assert!(rows[0].iter().all(|c| c.starts_with('-')), "{:?}", rows[0]);
        d.edit.file.template.clear();
        d.edit.file.file_type = FileType::Xml;
        d.edit.file.target = "wires.xml".into();
        let (file, _) = s.run_labeling(&d).unwrap();
        assert!(std::fs::read_to_string(file).unwrap().contains("<labeling"));
        // RPT-037, ADR-0093: an action element runs a script's action with the label's
        // values; its result is the element's text.
        let script = tmp.path().join("label.rhai");
        std::fs::write(
            &script,
            "/// @action Mark\nfn mark(context) { #{ result: \"marked\" } }",
        )
        .unwrap();
        s.load_script(&script, false).unwrap();
        d.edit.label.push(Element::Separator { text: " ".into() });
        d.edit.label.push(Element::Action {
            name: "Mark".into(),
        });
        d.edit.file.file_type = FileType::Text;
        d.edit.file.target = "wires_marked.txt".into();
        let (file, _) = s.run_labeling(&d).unwrap();
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.lines().all(|l| l.ends_with(" marked")), "{text}");
        // An action that fails stops the export.
        d.edit.label.push(Element::Action {
            name: "NoSuchAction".into(),
        });
        assert!(s.run_labeling(&d).is_err());
    }
}
