//! The plot frame editor (T5.17, ADR-0076; spec MD-046): plot frames of the plot frames
//! folder opened as pages of a frame-editing project beside the real one, their title
//! blocks edited with the graphical editor's tools and title block fields, written back
//! one file per frame. Closing saves every open frame and makes the real project current
//! again, as the form editor does (ADR-0075).

use std::path::PathBuf;

use eframe::egui;
use seized_core::frame_page;
use seized_core::object::ObjectId;
use seized_core::page::PageRef;
use seized_core::plot_frame::{self, Axis, Numbering, PlotFrame, Source};
use seized_core::props::{PropertyRegistry, class};
use seized_store::plot_frames_store;

use crate::i18n::I18n;
use crate::state::AppState;

/// The plot frame editor while frames are open.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotFrameEditor {
    pub editing: PathBuf,
    pub real: PathBuf,
}

/// The New, Open and Copy plot frame dialogs (MD-046).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FramesDialog {
    pub kind: FramesKind,
    pub names: Vec<String>,
    /// Open: the frames chosen; Copy: the source first.
    pub chosen: Vec<String>,
    /// New and Copy: the new frame's name.
    pub name: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FramesKind {
    #[default]
    Open,
    New,
    Copy,
    /// The chosen frames printed (PAGE-054).
    Print,
}

/// The plot frame properties dialog (MD-046, MD-047).
#[derive(Debug, Clone, PartialEq)]
pub struct FramePropertiesDialog {
    pub page: ObjectId,
    pub frame: PlotFrame,
    pub error: Option<String>,
}

/// The title block field dialog: what a field shows and how high.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldDialog {
    /// The field edited; none: a new one, placed by clicks after OK.
    pub target: Option<ObjectId>,
    pub height: f64,
    pub source: Source,
    pub find: String,
    pub error: Option<String>,
}

impl AppState {
    fn frame_editing_dir(&self) -> PathBuf {
        self.config.root.join("plot-frame-editing")
    }

    /// Whether the frame-editing project is the current one.
    pub fn editing_plot_frames(&self) -> bool {
        match (&self.plot_frame_editor, &self.project) {
            (Some(e), Some(p)) => p.path == e.editing,
            _ => false,
        }
    }

    fn enter_plot_frame_editor(&mut self) -> Result<(), String> {
        if let Some(e) = &self.plot_frame_editor {
            let editing = e.editing.clone();
            return self.make_current(&editing);
        }
        let dir = self.frame_editing_dir();
        let (editing, real) = self.create_editing_project(
            &dir,
            "Plot frames",
            "plot frames are edited beside a project",
        )?;
        self.plot_frame_editor = Some(PlotFrameEditor { editing, real });
        Ok(())
    }

    /// The frames of the plot frames folder, the delivered ones installed first.
    pub fn plot_frame_files(&mut self) -> Vec<String> {
        if let Err(e) = plot_frames_store::install_delivered(&self.plot_frames_dir) {
            self.report_error(format!("Installing the delivered plot frames failed: {e}"));
        }
        plot_frames_store::list(&self.plot_frames_dir)
    }

    /// The page of the frame-editing project holding frame `name`.
    pub fn plot_frame_page(&self, name: &str) -> Option<ObjectId> {
        if !self.editing_plot_frames() {
            return None;
        }
        let doc = &self.session()?.doc;
        doc.of_class(class::PAGE)
            .find(|p| PageRef(p).name() == name && frame_page::is_frame_page(p))
            .map(|p| p.id)
    }

    /// The selected page when it is a frame being edited.
    pub fn current_plot_frame_page(&self) -> Option<ObjectId> {
        if !self.editing_plot_frames() {
            return None;
        }
        let page = self.selected_page?;
        frame_page::is_frame_page(self.session()?.doc.get(page)?).then_some(page)
    }

    /// Opens frames `names` of the plot frames folder, one page each; the first is shown.
    pub fn open_plot_frames(&mut self, names: &[String]) -> Result<(), String> {
        if names.is_empty() {
            return Err("Choose the plot frames to open".into());
        }
        let frames: Vec<PlotFrame> = names
            .iter()
            .map(|n| plot_frames_store::load(&self.plot_frames_dir, n))
            .collect::<Result<_, _>>()?;
        self.enter_plot_frame_editor()?;
        let mut first = None;
        for f in &frames {
            let page = match self.plot_frame_page(&f.name) {
                Some(p) => p,
                None => self.open_plot_frame_page(f)?,
            };
            first.get_or_insert(page);
        }
        if let Some(page) = first {
            self.open_page(page);
        }
        Ok(())
    }

    fn open_plot_frame_page(&mut self, frame: &PlotFrame) -> Result<ObjectId, String> {
        let (creator, now, st) = self.page_making();
        let lang = self.lang.clone();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let spec = seized_core::page::NewPage {
            name: frame.name.clone(),
            page_type: seized_core::PageType::Graphics,
            description: Some((seized_core::value::Lang::new(""), frame.description.clone())),
            structure: Vec::new(),
            grid_mm: Some(seized_core::PageType::Graphics.default_grid_mm()),
            plot_frame: None,
            document: None,
            creator,
            now,
        };
        let (id, mut changes) = seized_core::page::create_page(&p.session.doc, p.root, &spec, &st)
            .map_err(|e| e.to_string())?;
        p.session
            .commit_permanent(std::mem::take(&mut changes))
            .map_err(|e| e.to_string())?;
        let c = frame_page::page_changes(&p.session.doc, id, frame, &lang)?;
        p.session.commit_permanent(c).map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// Creates frame `name` from the standard template (MD-025: the delivered default frame,
    /// no question asked), stores its file and opens it (MD-046); its page.
    pub fn new_plot_frame(&mut self, name: &str) -> Result<ObjectId, String> {
        let name = name.trim();
        check_name(name)?;
        if plot_frames_store::file(&self.plot_frames_dir, name).exists() {
            return Err(format!("A plot frame {name} exists already"));
        }
        let frame = PlotFrame {
            name: name.to_string(),
            description: String::new(),
            ..plot_frame::built_in()[0].clone()
        };
        plot_frames_store::save(&self.plot_frames_dir, &frame)?;
        self.open_plot_frames(&[name.to_string()])?;
        self.plot_frame_page(name)
            .ok_or("the plot frame did not open".into())
    }

    /// Copies frame `source` as `target` and opens the copy (MD-046).
    pub fn copy_plot_frame(&mut self, source: &str, target: &str) -> Result<(), String> {
        let target = target.trim();
        check_name(target)?;
        if plot_frames_store::file(&self.plot_frames_dir, target).exists() {
            return Err(format!("A plot frame {target} exists already"));
        }
        let mut frame = plot_frames_store::load(&self.plot_frames_dir, source)?;
        frame.name = target.to_string();
        plot_frames_store::save(&self.plot_frames_dir, &frame)?;
        self.open_plot_frames(&[target.to_string()])
    }

    /// Writes every open frame to the plot frames folder; what it could not keep, led by
    /// each frame's name.
    pub fn save_plot_frames(&mut self) -> Result<Vec<String>, String> {
        self.check_master_data_right()?;
        let e = self
            .plot_frame_editor
            .clone()
            .ok_or("the plot frame editor is not open")?;
        if !self.editing_plot_frames() {
            self.make_current(&e.editing)?;
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut pages: Vec<ObjectId> = doc
            .of_class(class::PAGE)
            .filter(|p| frame_page::is_frame_page(p))
            .map(|p| p.id)
            .collect();
        pages.sort();
        let mut messages = Vec::new();
        for page in pages {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let mut frame = frame_page::frame_of(doc, page, &self.lang)?;
            for (kind, n) in frame_page::not_kept(doc, page) {
                messages.push(format!(
                    "{}: {n} × {kind} not kept in plot frames",
                    frame.name
                ));
            }
            // EDT-058: the definitions of the user-defined properties it uses go with it.
            frame.properties = self.used_property_configurations(&frame.to_toml()?);
            let file = plot_frames_store::save(&self.plot_frames_dir, &frame)?;
            // MD-005: the preview image beside the file.
            // NEWS-021: preview images need their own right.
            if self.may(seized_core::rights::GENERATE_PREVIEW_IMAGES)
                && let Err(e) =
                    self.write_preview(page, &crate::image_export_ui::preview_path(&file))
            {
                messages.push(format!("{}: {e}", frame.name));
            }
        }
        Ok(messages)
    }

    /// Saves every open frame and closes the editor (MD-025); the messages of saving.
    pub fn close_plot_frame_editor(&mut self) -> Result<Vec<String>, String> {
        let messages = self.save_plot_frames()?;
        let e = self
            .plot_frame_editor
            .take()
            .ok_or("the plot frame editor is not open")?;
        let dir = self.frame_editing_dir();
        self.close_editing_project(&e.editing, &e.real, &dir)?;
        Ok(messages)
    }

    /// The properties dialog of the frame on the selected page (MD-046).
    pub fn frame_properties_dialog(&self) -> Result<FramePropertiesDialog, String> {
        let page = self
            .current_plot_frame_page()
            .ok_or("Open a plot frame first")?;
        let frame = frame_page::header_of(&self.session().ok_or("no project is open")?.doc, page)?;
        Ok(FramePropertiesDialog {
            page,
            frame,
            error: None,
        })
    }

    /// Stores the edited properties (MD-046); the page shows them at once. The name stays the
    /// file's.
    pub fn apply_frame_properties(&mut self, d: &FramePropertiesDialog) -> Result<(), String> {
        let (w, h) = d.frame.size_mm;
        if w < 10.0 || h < 10.0 {
            return Err("The sheet must be at least 10 mm wide and high".into());
        }
        if d.frame.columns.count == 0 || d.frame.rows.count == 0 {
            return Err("A plot frame has at least one column and one row".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let name = frame_page::header_of(doc, d.page)?.name;
        let frame = PlotFrame {
            name,
            ..d.frame.clone()
        };
        let changes = frame_page::set_header(doc, d.page, &frame)?;
        let label = self.i18n.tr("Plot frame properties").to_string();
        self.commit_on_page(d.page, label, changes)
    }

    /// The field dialog for a new title block field.
    pub fn new_field_dialog(&self) -> Result<FieldDialog, String> {
        self.current_plot_frame_page()
            .ok_or("Open a plot frame first")?;
        Ok(FieldDialog {
            target: None,
            height: 3.5,
            source: Source::Page("page_description".into()),
            find: String::new(),
            error: None,
        })
    }

    /// The field dialog of field element `id` on a double-click.
    pub fn field_dialog(&self, id: ObjectId) -> Option<FieldDialog> {
        let o = self.session()?.doc.get(id)?;
        let f = frame_page::field(o)?;
        Some(FieldDialog {
            target: Some(id),
            height: f.height,
            source: f.source,
            find: String::new(),
            error: None,
        })
    }

    /// Applies the field dialog: the field changed, or the placing started.
    pub fn apply_field(&mut self, d: &FieldDialog) -> Result<(), String> {
        if property_of(&d.source).is_some_and(|(_, k)| k.is_empty()) {
            return Err("Choose the property".into());
        }
        if d.height <= 0.0 {
            return Err("The text height must be more than 0".into());
        }
        match d.target {
            Some(id) => {
                let page = self
                    .session()
                    .and_then(|s| s.doc.get(id)?.parent)
                    .ok_or("The field is gone")?;
                let label = self.i18n.tr("Title block field").to_string();
                self.commit_on_page(
                    page,
                    label,
                    vec![frame_page::set_field(id, d.height, &d.source)],
                )
            }
            None => {
                self.start_tool(crate::tools::Tool::FormElement(Box::new(
                    crate::form_editor::FormItem::FrameField(d.height, d.source.clone()),
                )));
                Ok(())
            }
        }
    }
}

impl AppState {
    /// Opens frames `names` and the print dialog on their pages (PAGE-054).
    pub fn print_plot_frames(&mut self, names: &[String]) -> Result<(), String> {
        self.open_plot_frames(names)?;
        let pages: Vec<ObjectId> = names
            .iter()
            .filter_map(|n| self.plot_frame_page(n))
            .collect();
        self.extra_selection = pages.into_iter().collect();
        self.dialog = Some(crate::state::Dialog::Print(Box::new(self.print_dialog())));
        Ok(())
    }

    /// "Place column and row text again" (MD-037): the frame's column and row texts on the
    /// selected page replaced by one per path, exactly at the edges.
    pub fn replace_path_texts(&mut self) -> Result<(), String> {
        let page = self
            .current_plot_frame_page()
            .ok_or("Open a plot frame first")?;
        let changes =
            frame_page::replace_path_texts(&self.session().ok_or("no project is open")?.doc, page)?;
        let label = self.i18n.tr("Place column and row texts again").to_string();
        self.commit_on_page(page, label, changes)
    }
}

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Enter the plot frame's name".into());
    }
    if name.starts_with(frame_page::EDIT_PREFIX) || name.contains(['/', '\\']) {
        return Err(format!("{name} is no valid plot frame name"));
    }
    Ok(())
}

/// The New, Open and Copy plot frame dialogs; true when it closes.
pub fn frames_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut FramesDialog,
) -> bool {
    match d.kind {
        FramesKind::Open | FramesKind::Print => {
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
        }
        FramesKind::Copy => {
            let mut source = d.chosen.first().cloned().unwrap_or_default();
            egui::ComboBox::from_id_salt("copy_frame_source")
                .selected_text(source.clone())
                .show_ui(ui, |ui| {
                    for n in &d.names {
                        ui.selectable_value(&mut source, n.clone(), n);
                    }
                });
            d.chosen = vec![source];
        }
        FramesKind::New => {}
    }
    if matches!(d.kind, FramesKind::New | FramesKind::Copy) {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
        });
    }
    crate::backstage::show_error(ui, &d.error);
    let ok = match d.kind {
        FramesKind::Open => "Open",
        FramesKind::New => "OK",
        FramesKind::Copy => "Copy",
        FramesKind::Print => "Print",
    };
    match crate::app::ok_cancel(ui, i, ok) {
        Some(true) => {
            let r = match d.kind {
                FramesKind::Open => state.open_plot_frames(&d.chosen),
                FramesKind::Print => state.print_plot_frames(&d.chosen),
                FramesKind::Copy => {
                    let source = d.chosen.first().cloned().unwrap_or_default();
                    state.copy_plot_frame(&source, &d.name)
                }
                FramesKind::New => state.new_plot_frame(&d.name).map(|_| {
                    // MD-046: the properties dialog opens on a new frame.
                    match state.frame_properties_dialog() {
                        Ok(p) => {
                            state.dialog = Some(crate::state::Dialog::FrameProperties(Box::new(p)))
                        }
                        Err(e) => state.status = e,
                    }
                }),
            };
            match r {
                Ok(()) => true,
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

fn axis_ui(ui: &mut egui::Ui, i: &I18n, salt: &str, label: &str, a: &mut Axis) {
    ui.label(i.tr(label));
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut a.count).range(1..=200))
            .on_hover_text(i.tr("How many"));
        egui::ComboBox::from_id_salt(salt)
            .selected_text(i.tr(numbering_name(a.numbering)))
            .show_ui(ui, |ui| {
                for n in [Numbering::Numeric, Numbering::Letters, Numbering::None] {
                    ui.selectable_value(&mut a.numbering, n, i.tr(numbering_name(n)));
                }
            });
        ui.label(i.tr("Start value"));
        ui.add(egui::DragValue::new(&mut a.start).range(0..=100_000));
        ui.checkbox(&mut a.inverse, i.tr("Inverse numbering"));
    });
    ui.end_row();
}

fn numbering_name(n: Numbering) -> &'static str {
    match n {
        Numbering::Numeric => "Numeric",
        Numbering::Letters => "Alphanumeric",
        Numbering::None => "No format",
    }
}

/// The plot frame properties dialog (MD-046, MD-047); true when it closes.
pub fn properties_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut FramePropertiesDialog,
) -> bool {
    let f = &mut d.frame;
    egui::Grid::new("frame_properties")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("Name"));
            ui.label(&f.name);
            ui.end_row();
            let l = ui.label(i.tr("Description"));
            ui.text_edit_singleline(&mut f.description)
                .labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Sheet size"));
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut f.size_mm.0)
                        .range(10.0..=5000.0)
                        .suffix(" mm"),
                );
                ui.label("×");
                ui.add(
                    egui::DragValue::new(&mut f.size_mm.1)
                        .range(10.0..=5000.0)
                        .suffix(" mm"),
                );
            });
            ui.end_row();
            axis_ui(ui, i, "frame_columns", "Columns", &mut f.columns);
            axis_ui(ui, i, "frame_rows", "Rows", &mut f.rows);
            ui.label(i.tr("Reporting direction"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut f.vertical, true, i.tr("Vertical (IEC)"));
                ui.radio_value(&mut f.vertical, false, i.tr("Horizontal (NFPA)"));
            });
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut f.gost, i.tr("DT search direction conforming to GOST"));
            ui.end_row();
            ui.label("");
            ui.checkbox(
                &mut f.adopt_only_from_boxes,
                i.tr("DT adoption only from boxes"),
            );
            ui.end_row();
            // MD-047: its non-logic pages count in path numbering over logic pages.
            ui.label("");
            ui.checkbox(
                &mut f.non_logical_paths,
                i.tr("Show column designation on non-logical pages"),
            );
            ui.end_row();
            for (label, v) in [
                ("Automatic property texts: Y in the path", &mut f.auto_y),
                ("Automatic property texts: X in the path", &mut f.auto_x),
            ] {
                ui.label(i.tr(label));
                ui.horizontal(|ui| {
                    let mut on = v.is_some();
                    if ui.checkbox(&mut on, "").changed() {
                        *v = on.then_some(v.unwrap_or(0.0));
                    }
                    if let Some(x) = v.as_mut() {
                        ui.add(egui::DragValue::new(x).range(0.0..=5000.0).suffix(" mm"));
                    }
                });
                ui.end_row();
            }
        });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_frame_properties(d) {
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

/// The class and key of the property source `s` shows, if it shows one.
fn property_of(s: &Source) -> Option<(&'static str, &str)> {
    match s {
        Source::Page(k) => Some((class::PAGE, k)),
        Source::Project(k) => Some((class::PROJECT, k)),
        Source::Segment(k) => Some((seized_core::segments::CLASS, k)),
        Source::Caption(_) | Source::FullName | Source::Sheet => None,
    }
}

/// The title block field dialog; true when it closes.
pub fn field_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut FieldDialog,
) -> bool {
    let kinds: [(&str, Source); 5] = [
        ("Page property", Source::Page(String::new())),
        ("Project property", Source::Project(String::new())),
        ("Segment property", Source::Segment(String::new())),
        ("Full page name", Source::FullName),
        ("Sheet", Source::Sheet),
    ];
    ui.horizontal(|ui| {
        for (label, s) in &kinds {
            let same = std::mem::discriminant(s) == std::mem::discriminant(&d.source);
            if ui.selectable_label(same, i.tr(label)).clicked() && !same {
                d.source = s.clone();
            }
        }
    });
    if let Some((c, key)) = property_of(&d.source).map(|(c, k)| (c, k.to_string())) {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Find"));
            ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        });
        let find = d.find.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .max_height(240.0)
            .show(ui, |ui| {
                for p in PropertyRegistry::shared().listed(c) {
                    if !find.is_empty() && !p.name.to_lowercase().contains(&find) {
                        continue;
                    }
                    if ui.selectable_label(key == p.key, i.tr(&p.name)).clicked() {
                        d.source = match &d.source {
                            Source::Page(_) => Source::Page(p.key.clone()),
                            Source::Segment(_) => Source::Segment(p.key.clone()),
                            _ => Source::Project(p.key.clone()),
                        };
                    }
                }
            });
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Text height"));
        ui.add(
            egui::DragValue::new(&mut d.height)
                .range(0.5..=50.0)
                .speed(0.1)
                .suffix(" mm"),
        )
        .labelled_by(l.id);
    });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_field(d) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use seized_core::value::Value;
    use seized_geom::Point;

    fn state(tmp: &std::path::Path) -> Checked {
        let mut s = test_state(tmp);
        let dir = tmp.join("frames");
        s.set_setting(
            "user.plot_frames_dir",
            Value::Text(dir.display().to_string()),
        )
        .unwrap();
        s.create_project(tmp, "P").unwrap();
        assert_eq!(s.plot_frames_dir, dir, "never the home folder");
        s
    }

    #[test]
    fn a_new_frame_is_edited_saved_and_used_by_a_page() {
        // MD-046: New stores the frame and opens it; its properties show at once; closing
        // saves the file; a page of the project then takes it (ADR-0076).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let real = s.project.as_ref().unwrap().path.clone();
        let mut delivered: Vec<_> = plot_frame::built_in()
            .iter()
            .map(|f| f.name.clone())
            .collect();
        delivered.sort();
        assert_eq!(s.plot_frame_files(), delivered);
        let page = s.new_plot_frame("Mine").unwrap();
        assert!(s.editing_plot_frames());
        let mut d = s.frame_properties_dialog().unwrap();
        d.frame.columns.count = 8;
        d.frame.rows.numbering = Numbering::Numeric;
        s.apply_frame_properties(&d).unwrap();
        {
            let doc = &s.session().unwrap().doc;
            let shown = plot_frame::of(doc, doc.get(page).unwrap());
            assert_eq!(shown.columns.count, 8, "the page shows the change at once");
            assert!(plot_frame::frames(doc).iter().all(|n| !n.starts_with('~')));
        }
        // A field of the page's description, placed in the title block.
        let mut f = s.new_field_dialog().unwrap();
        f.source = Source::Project("project_name".into());
        s.apply_field(&f).unwrap();
        s.pick_point(page, Point::new(300.0, 20.0), false).unwrap();
        let messages = s.close_plot_frame_editor().unwrap();
        assert!(messages.is_empty(), "{messages:?}");
        assert_eq!(s.project.as_ref().unwrap().path, real);
        let saved = plot_frames_store::load(&s.plot_frames_dir, "Mine").unwrap();
        assert_eq!(saved.columns.count, 8);
        // MD-005: the preview image beside the file.
        let preview = crate::image_export_ui::preview_path(&plot_frames_store::file(
            &s.plot_frames_dir,
            "Mine",
        ));
        let png = std::fs::read(&preview).unwrap();
        assert!(png.starts_with(b"\x89PNG"), "a PNG preview");
        let a3 = &plot_frame::built_in()[0];
        assert_eq!(saved.lines.len(), a3.lines.len());
        assert_eq!(saved.fields.len(), a3.fields.len() + 1);
        assert!(saved.fields.iter().any(|f| f.at == Point::new(300.0, 20.0)
            && f.source == Source::Project("project_name".into())));
        // The project takes the frame from the folder.
        s.set_setting(
            plot_frame::STANDARD_FRAME_SETTING,
            Value::Text("Mine".into()),
        )
        .unwrap();
        let p = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(plot_frame::of(doc, doc.get(p).unwrap()).columns.count, 8);
    }

    #[test]
    fn a_copied_frame_opens_and_the_original_stays() {
        // MD-046 acceptance for copying; a new frame shows the origin of its sheet.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.plot_frame_files();
        assert!(s.copy_plot_frame("A4 portrait", "A4 portrait").is_err());
        assert!(s.copy_plot_frame("A4 portrait", "~edit:x").is_err());
        s.copy_plot_frame("A4 portrait", "Tall").unwrap();
        let page = s.plot_frame_page("Tall").unwrap();
        assert_eq!(s.current_plot_frame_page(), Some(page));
        let mut d = s.frame_properties_dialog().unwrap();
        d.frame.size_mm = (210.0, 400.0);
        s.apply_frame_properties(&d).unwrap();
        s.close_plot_frame_editor().unwrap();
        assert_eq!(
            plot_frames_store::load(&s.plot_frames_dir, "A4 portrait")
                .unwrap()
                .size_mm,
            (210.0, 297.0)
        );
        assert_eq!(
            plot_frames_store::load(&s.plot_frames_dir, "Tall")
                .unwrap()
                .size_mm,
            (210.0, 400.0)
        );
    }
}
