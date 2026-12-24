//! Reports in the app (T5.18, ADR-0067; spec RPT-020, RPT-022, RPT-023, RPT-027, RPT-028,
//! MD-011): the Reports dialog with its tree of report types, blocks and pages, new reports
//! through Select report, updating and deleting blocks, and the output-to-pages settings
//! with the project copy of the chosen form.

use eframe::egui;
use seized_core::form::{self, Form};
use seized_core::identifier::{Block, PAGE_BLOCKS};
use seized_core::object::ObjectId;
use seized_core::page::PageRef;
use seized_core::report::{self, Output};
use seized_core::report_template;
use seized_core::value::Value;
use seized_geom::Point;

use crate::i18n::I18n;
use crate::state::AppState;

/// A new report being chosen (RPT-023, RPT-027).
#[derive(Debug, Clone, PartialEq)]
pub struct NewReport {
    pub report_type: String,
    /// The start page's name; empty appends after the last page.
    pub start: String,
    pub structure: Vec<(Block, String)>,
    /// A form deviating from the output settings' (RPT-024, RPT-028): the blocks then update
    /// with it.
    pub form: Option<String>,
    /// The report's filter, sorting, page break and page description (RPT-024, RPT-019).
    pub settings: report::ReportSettings,
    /// The template it is generated from (RPT-029), named on its blocks.
    pub template: Option<String>,
    /// An embedded report (RPT-017): the page it is placed on, its form's origin there, and
    /// whether only that page's devices are reported (RPT-023).
    pub embedded: Option<(ObjectId, seized_geom::Point, bool)>,
    /// RPT-034: the project the data come from, by path; empty: the open project.
    pub source_project: String,
}

impl NewReport {
    /// The new report template `t` asks for (RPT-029).
    pub fn of_template(t: &report_template::Template) -> NewReport {
        NewReport {
            report_type: t.report_type.clone(),
            start: t.start.clone(),
            structure: t.structure(),
            form: (!t.form.is_empty()).then(|| t.form.clone()),
            settings: t.settings.clone(),
            template: Some(t.name.clone()),
            embedded: None,
            source_project: t.source_project.clone(),
        }
    }

    /// The template of this new report, named `name` (RPT-029: a template from scratch).
    pub fn to_template(&self, name: String) -> report_template::Template {
        let mut t = report_template::Template {
            name,
            report_type: self.report_type.clone(),
            start: self.start.trim().to_string(),
            form: self.form.clone().unwrap_or_default(),
            settings: self.settings.clone(),
            source_project: self.source_project.trim().to_string(),
            ..Default::default()
        };
        t.set_structure(&self.structure);
        t
    }
}

/// The Reports dialog (RPT-022).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReportsDialog {
    pub selected: Option<ObjectId>,
    pub new: Option<NewReport>,
    /// The output-to-pages settings being edited: report type and its output.
    pub output: Option<(String, Output)>,
    pub error: Option<String>,
    /// The devices manual selection offers for the new report (RPT-026), once asked for,
    /// with the report type they are of.
    pub available: Option<(String, Vec<String>)>,
    /// The selected report template (RPT-029).
    pub template: Option<ObjectId>,
    /// Reports of templates that are gone, after project reports (RPT-032).
    pub orphans: Vec<ObjectId>,
    /// The existing project a report project would overwrite, until confirmed (RPT-034).
    pub overwrite: Option<std::path::PathBuf>,
    /// An embedded report reports only the devices of its page (RPT-023).
    pub current_page: bool,
    /// The dialog closes so the report can be placed on the page (RPT-017).
    pub placing: bool,
    /// RPT-026, GED-085: the mounting panel a wiring diagram's devices are chosen from, and
    /// whether devices already reported are hidden.
    pub panel: Option<ObjectId>,
    pub hide_reported: bool,
    /// The new report is placed by hand on the page being edited (RPT-023), as a wiring
    /// diagram whose devices come from a mounting panel must be (RPT-026).
    pub manual_placement: bool,
    /// RPT-026: the prompt offering that, open for the panel chosen without it.
    pub ask_manual: bool,
}

impl AppState {
    /// Form `name`: the project's copy, else the master file (ADR-0066).
    /// The changes storing `f` in the project (ADR-0066); dated as its pool file when it is
    /// the pool's (ADR-0085).
    fn form_copy(
        &self,
        doc: &seized_core::object::Document,
        f: &Form,
    ) -> Result<Vec<seized_core::command::Change>, String> {
        use seized_core::master_data::{Category, Data};
        let mut changes = match self.master_data_folders().load(Category::Form, &f.name) {
            Ok(Some(item)) if item.data == Data::Form(Box::new(f.clone())) => {
                self.store_item(doc, &item)?
            }
            _ => form::store_copy(doc, f)?,
        };
        // MD-029: a main form's conditional forms are stored with it (one level).
        for sub in &f.sub_forms {
            if sub.form == f.name {
                continue;
            }
            match self.master_data_folders().load(Category::Form, &sub.form) {
                Ok(Some(item)) => changes.extend(self.store_item(doc, &item)?),
                // Not in the pool: the project's copy, if any, stays as it is.
                Ok(None) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(changes)
    }

    /// Stores a copy of pool form `name` in the project when it has none (EDT-012: what a
    /// project setting or a component names must be in the project to be drawn).
    pub fn adopt_form(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Ok(());
        };
        if name.is_empty() || form::project_copy(doc, name).is_some() {
            return Ok(());
        }
        let Ok(f) = seized_store::forms_store::load(&self.forms_dir, name) else {
            return Ok(());
        };
        let changes = self.form_copy(doc, &f)?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit("Store form", changes)
            .map_err(|e| e.to_string())
    }

    /// The source project at `path` (RPT-034), opened read-only so others keep editing it;
    /// none for an empty path or the open project itself.
    pub fn report_source(
        &self,
        path: &str,
    ) -> Result<Option<seized_store::project_file::OpenProject>, String> {
        let path = path.trim();
        if path.is_empty()
            || self
                .project
                .as_ref()
                .is_some_and(|p| p.path.as_os_str() == path)
        {
            return Ok(None);
        }
        seized_store::project_file::open(
            std::path::Path::new(path),
            seized_store::project_file::OpenMode::ReadOnly,
            self.env.as_ref(),
        )
        .map(Some)
        .map_err(|e| format!("Source project {path}: {e}"))
    }

    pub fn report_form(&self, name: &str) -> Result<Form, String> {
        if let Some(f) = self
            .session()
            .and_then(|s| form::project_copy(&s.doc, name))
        {
            return Ok(f);
        }
        // ADR-0191: a delivered form is there even when the forms folder lost its file.
        seized_store::forms_store::load(&self.forms_dir, name)
            .or_else(|e| seized_core::form_starter::named(name).cloned().ok_or(e))
    }

    /// The form a report of `report_type` uses (RPT-028): the block's own when it updates
    /// with it, else the output settings' for the block's scope (RPT-020: the partial-output
    /// form for a block of one scope).
    fn form_for(&self, report_type: &str, block: Option<ObjectId>) -> Result<Form, String> {
        let b = block.and_then(|b| self.session()?.doc.get(b));
        let own = b
            .filter(|b| matches!(b.get(report::USE_FORM_KEY), Some(Value::Bool(true))))
            .map(|b| b.text(report::FORM_KEY).to_string());
        let scope = b.map(report::scope_of).unwrap_or_default();
        let name = match own {
            Some(n) => n,
            None => report::output(&self.settings, report_type)
                .form_for(report_type, &scope)
                .to_string(),
        };
        if name.is_empty() {
            // ADR-0191: a project that has chosen no form reports with the delivered one
            // of the type, so a first report needs no setting up.
            return seized_core::form_starter::of_type(report_type)
                .map(|f| self.report_form(&f.name))
                .unwrap_or_else(|| {
                    Err("Choose a form for this report type in Output to pages".into())
                });
        }
        self.report_form(&name)
    }

    /// Hangs `reports` on the cursor, one after the other (RPT-017, GED-082), each as the
    /// outline of its form; every click generates one there.
    pub fn start_placing_reports(&mut self, reports: Vec<NewReport>) -> Result<(), String> {
        let Some(n) = reports.first() else {
            return Ok(());
        };
        let form = self.form_to_place(n)?;
        // The area its rows fill, below and beside the origin.
        let mut outline = form.graphics.shapes.clone();
        outline.push(seized_geom::Shape::Rectangle {
            corner: form.origin,
            width: form.column_width * f64::from(form.columns),
            height: -form.row_height * f64::from(form.rows),
            angle: 0.0,
        });
        // A form is drawn as on its page, so its content is far from the page's corner.
        let to_cursor = seized_geom::Transform::translate(Point::ORIGIN - form.top_left());
        let outline = outline.iter().map(|s| s.transform(&to_cursor)).collect();
        self.start_tool(crate::tools::Tool::PlaceReport { reports, outline });
        Ok(())
    }

    fn form_to_place(&mut self, n: &NewReport) -> Result<Form, String> {
        match n.form.as_deref().filter(|f| !f.is_empty()) {
            Some(name) => self.report_form(name),
            None => self.form_for(&n.report_type, None),
        }
    }

    /// Generates the first of the `reports` on the cursor with its form's top left at `at`
    /// on `page`; the next one then hangs there, or the command ends (RPT-017).
    pub(crate) fn place_report(
        &mut self,
        page: ObjectId,
        at: Point,
        mut reports: Vec<NewReport>,
    ) -> Result<(), String> {
        self.tools.cancel();
        if reports.is_empty() {
            return Ok(());
        }
        let mut n = reports.remove(0);
        let current = n.embedded.is_some_and(|(_, _, c)| c);
        let to = Point::ORIGIN + (at - self.form_to_place(&n)?.top_left());
        n.embedded = Some((page, to, current));
        self.generate_report(&n)?;
        self.start_placing_reports(reports)
    }

    /// The schematic macros of the project's parts as graphics, when one of `forms` or a
    /// form following one draws them (PRE-035). A macro that cannot be drawn is reported and
    /// left out.
    fn part_graphics(&mut self, forms: &[&Form]) -> Result<report::PartGraphics, String> {
        use seized_core::form::GraphicSource;
        let draws = |f: &Form| {
            f.placeholders
                .iter()
                .any(|p| p.graphic == Some(GraphicSource::PartMacro))
        };
        let next = |f: &Form| {
            f.next_forms
                .iter()
                .any(|n| self.report_form(&n.form).is_ok_and(|f| draws(&f)))
        };
        let mut out = report::PartGraphics::new();
        if !forms.iter().any(|f| draws(f) || next(f)) {
            return Ok(out);
        }
        let macros: Vec<_> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            doc.of_class(seized_core::parts::CLASS)
                .filter_map(|p| {
                    let (number, variant) = (
                        p.text(seized_core::parts::NUMBER_KEY),
                        p.text(seized_core::parts::VARIANT_KEY),
                    );
                    let key = seized_core::form_fill::part_graphic_key(number, variant);
                    Some((key, number.to_string(), self.macro_of_part(p)?))
                })
                .collect()
        };
        for (key, number, (file, letter)) in macros {
            let drawn = match letter {
                Some(l) => Ok(l),
                None => seized_store::macro_file::variants(&file)
                    .and_then(|v| Ok(v.first().ok_or("The macro has no variants")?.letter)),
            }
            .and_then(|l| self.macro_drawing(&file, l));
            match drawn {
                Ok(v) => {
                    out.insert(key, v);
                }
                Err(e) => self.report_error(format!("{number}: {e}")),
            }
        }
        Ok(out)
    }

    fn report_stamp(&mut self, forms: &[&Form]) -> Result<report::Stamp, String> {
        let part_graphics = self.part_graphics(forms)?;
        Ok(report::Stamp {
            part_graphics,
            creator: self.editor(),
            now: self.env.now(),
            lang: self.lang.clone(),
            identical: self.settings.text(report::IDENTICAL_SETTING),
            record_settings: report::RecordSettings::from_settings(&self.settings),
            replace_connections: (
                self.settings.text(report::REPLACE_INDIVIDUAL_SETTING),
                self.settings.text(report::REPLACE_CABLE_SETTING),
            ),
            variable_values: seized_core::settings::translations(
                &self.settings.text(report::VARIABLE_VALUES_SETTING),
                &self.source_lang(),
            )
            .get(&self.lang, &self.source_lang())
            .unwrap_or_default()
            .to_string(),
        })
    }

    /// Generates a new report (RPT-027): its blocks and pages, the form stored in the project.
    pub fn generate_report(&mut self, n: &NewReport) -> Result<Vec<ObjectId>, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        // PAGE-006: the counting runs first when the project says so, so the table of
        // contents shows its results.
        if n.report_type == report::TABLE_OF_CONTENTS
            && self
                .settings
                .bool(seized_core::page::COUNT_BEFORE_TOC_SETTING)
            && !self
                .settings
                .text(seized_core::page::COUNT_PROPERTY_SETTING)
                .trim()
                .is_empty()
        {
            self.count_pages_per_property()?;
        }
        // RPT-024, RPT-028: a deviating form, from the pool as it is now, else the project's.
        let form = match n.form.as_deref().filter(|f| !f.is_empty()) {
            Some(name) => {
                let f = if seized_store::forms_store::file(&self.forms_dir, name).exists() {
                    seized_store::forms_store::load(&self.forms_dir, name)?
                } else {
                    self.report_form(name)?
                };
                if f.form_type != n.report_type {
                    return Err(format!("Form {} is no {} form", f.name, n.report_type));
                }
                f
            }
            None => self.form_for(&n.report_type, None)?,
        };
        let output = report::output(&self.settings, &n.report_type);
        // RPT-020: blocks of one scope use the partial-output form when the type has one.
        let partial = if report::PARTIAL_FORM_TYPES.contains(&n.report_type.as_str())
            && !output.partial_form.is_empty()
        {
            Some(self.report_form(&output.partial_form)?)
        } else {
            None
        };
        let own: Vec<Form> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            seized_core::report::own_forms(doc, &n.report_type)
        }
        .into_iter()
        .map(|name| {
            if seized_store::forms_store::file(&self.forms_dir, &name).exists() {
                seized_store::forms_store::load(&self.forms_dir, &name)
            } else {
                self.report_form(&name)
            }
        })
        .collect::<Result<_, _>>()?;
        let forms: Vec<&Form> = [&form].into_iter().chain(&partial).chain(&own).collect();
        let stamp = self.report_stamp(&forms)?;
        let st = self.page_structure.clone();
        // RPT-034: the source project, read-only and only while generating.
        let source = self.report_source(&n.source_project)?;
        let (changes, blocks) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let ctx = match &source {
                Some(p) => self.derived_of(&p.session.doc, self.lang.clone()),
                None => self.derived().ok_or("no project is open")?,
            }
            .for_reports(&self.settings);
            let req = report::Request {
                report_type: n.report_type.clone(),
                form: &form,
                partial_form: partial.as_ref(),
                own_forms: &own,
                output,
                start_structure: n
                    .structure
                    .iter()
                    .filter(|(_, v)| !v.is_empty())
                    .cloned()
                    .collect(),
                start_name: (!n.start.trim().is_empty()).then(|| n.start.trim().to_string()),
                use_form: n.form.as_deref().is_some_and(|f| !f.is_empty()),
                settings: n.settings.clone(),
                identical: stamp.identical,
                group_offset: u32::try_from(self.settings.int(report::GROUP_OFFSET_SETTING))
                    .unwrap_or(0),
                part_graphics: &stamp.part_graphics,
                record_settings: stamp.record_settings,
                replace_connections: stamp.replace_connections.clone(),
                variable_values: stamp.variable_values.clone(),
                creator: stamp.creator,
                now: stamp.now,
                lang: stamp.lang,
            };
            let mut changes = self.form_copy(doc, &form)?;
            if let Some(p) = partial.as_ref().filter(|p| p.name != form.name) {
                changes.extend(self.form_copy(doc, p)?);
            }
            // RPT-028: the forms strip and plug definitions name, from the pool as it is.
            for f in &own {
                if f.name != form.name {
                    changes.extend(self.form_copy(doc, f)?);
                }
            }
            let (mut c, blocks) = match n.embedded {
                Some((page, at, current)) => {
                    let (c, b) = report::generate_embedded(doc, &ctx, &req, page, at, current)?;
                    (c, vec![b])
                }
                None => report::generate(doc, &st, &ctx, &req)?,
            };
            if source.is_some() {
                report::with_source(&mut c, &blocks, n.source_project.trim());
            }
            // RPT-029: the blocks name their template, so generating it again replaces them.
            if let Some(name) = &n.template {
                for ch in &mut c {
                    if let seized_core::command::Change::Insert(o) = ch
                        && blocks.contains(&o.id)
                    {
                        o.props.insert_raw(
                            report_template::TEMPLATE_KEY,
                            0,
                            Value::Text(name.clone()),
                        );
                    }
                }
            }
            changes.extend(c);
            (changes, blocks)
        };
        let label = self.i18n.tr("New report").to_string();
        self.commit_report(&label, changes)?;
        Ok(blocks)
    }

    /// Stores report template `t` (RPT-029); one of its type and name is replaced only
    /// with `overwrite`, else the caller asks.
    pub fn save_template(
        &mut self,
        t: &report_template::Template,
        overwrite: bool,
    ) -> Result<ObjectId, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) = match report_template::find(doc, &t.report_type, &t.name) {
            Some(id) if overwrite => (id, t.changes(id)),
            Some(_) => {
                return Err(format!(
                    "A template {} of this report type exists; overwrite it?",
                    t.name
                ));
            }
            None => {
                let project = doc
                    .of_class(seized_core::props::class::PROJECT)
                    .next()
                    .ok_or("no project")?
                    .id;
                let o = t.object(project);
                (o.id, vec![seized_core::command::Change::Insert(o)])
            }
        };
        let label = self.i18n.tr("Save report template").to_string();
        self.commit_report(&label, changes)?;
        Ok(id)
    }

    /// The template report block `block` was made with, named by the next running number
    /// (RPT-029, RPT-023: a template from a block).
    pub fn template_of_block(&self, block: ObjectId) -> Result<report_template::Template, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let b = doc.get(block).ok_or("The report block is gone")?;
        let mut t = report_template::Template::of_block(b);
        t.name = report_template::next_name(doc, &t.report_type);
        Ok(t)
    }

    /// Deletes report template `id`; its reports stay (RPT-029).
    pub fn delete_template(&mut self, id: ObjectId) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr("Delete report template").to_string();
        self.commit_report(&label, vec![seized_core::command::Change::Remove(id)])
    }

    /// Generates every template of `report_type` (RPT-029: generating from one generates all
    /// of its type, which would otherwise overwrite each other), only the active ones with
    /// `only_active` (RPT-032: project reports); the reports of those templates are replaced.
    pub fn generate_templates(
        &mut self,
        report_type: &str,
        only_active: bool,
    ) -> Result<Vec<ObjectId>, String> {
        let fmt = self.display_format();
        let (old, templates) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            // RPT-030: a template the project's filter rules out is never generated.
            let templates: Vec<report_template::Template> = report_template::templates(doc)
                .into_iter()
                .map(|(_, t)| t)
                .filter(|t| t.report_type == report_type && (t.active || !only_active))
                .filter(|t| t.applies(doc, &fmt))
                .collect();
            let old: Vec<ObjectId> = report_template::blocks_of_type(doc, report_type)
                .iter()
                .filter(|b| {
                    templates
                        .iter()
                        .any(|t| t.name == b.text(report_template::TEMPLATE_KEY))
                })
                .map(|b| b.id)
                .collect();
            (old, templates)
        };
        // PRJ-076: a report starting outside the user's working section stays as it is.
        let (old, kept): (Vec<_>, Vec<_>) =
            old.into_iter().partition(|b| self.report_in_section(*b));
        let kept: Vec<String> = kept
            .iter()
            .filter_map(|b| self.session()?.doc.get(*b))
            .map(|b| b.text(report_template::TEMPLATE_KEY).to_string())
            .collect();
        for b in old {
            self.delete_report(b)?;
        }
        let mut made = Vec::new();
        for t in templates.iter().filter(|t| !kept.contains(&t.name)) {
            made.extend(self.generate_report(&NewReport::of_template(t))?);
        }
        Ok(made)
    }

    /// Generate project reports (RPT-032): report type by type in the generation order
    /// (RPT-020, the table of contents last, so it lists the pages made before it), every
    /// live block not regenerated is updated and the active templates are generated anew.
    /// Returns the blocks whose template is gone, for the user to delete.
    pub fn generate_project_reports(&mut self) -> Result<Vec<ObjectId>, String> {
        // P3D-054: the views first, enclosure legends list what they show.
        self.generate_template_views()?;
        let order = report::type_order(&self.settings);
        let fmt = self.display_format();
        let (types, others) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let active: Vec<report_template::Template> = report_template::templates(doc)
                .into_iter()
                .map(|(_, t)| t)
                .filter(|t| t.active && t.applies(doc, &fmt))
                .collect();
            let others: Vec<(String, ObjectId)> = report::report_blocks(doc)
                .into_iter()
                .filter(|b| {
                    let t = b.text(report_template::TEMPLATE_KEY);
                    t.is_empty()
                        || !active
                            .iter()
                            .any(|a| a.name == t && a.report_type == b.text(report::TYPE_KEY))
                })
                // PRJ-076: a report block starting in the user's working section.
                .filter(|b| self.report_in_section(b.id))
                .map(|b| (b.text(report::TYPE_KEY).to_string(), b.id))
                .collect();
            (report_template::active_types(doc, &order, &fmt), others)
        };
        self.progress.expect(others.len() + types.len());
        for t in &order {
            for (_, b) in others.iter().filter(|(x, _)| x == t) {
                self.update_report(*b)?;
                self.progress.step(t)?;
            }
            if types.contains(t) {
                self.generate_templates(t, true)?;
                self.progress.step(t)?;
            }
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        Ok(report_template::orphans(doc))
    }

    /// Printing and exporting run the project reports first when the user setting says so
    /// (MAC-025); a read-only project or one without reports is left as it is.
    pub fn update_reports_for_output(&mut self) -> Result<(), String> {
        if !self.settings.bool(report::UPDATE_ON_OUTPUT_SETTING) || !self.can_edit() {
            return Ok(());
        }
        let any = self.session().is_some_and(|s| {
            !report::report_blocks(&s.doc).is_empty()
                || !report_template::templates(&s.doc).is_empty()
        });
        if any {
            self.generate_project_reports()?;
        }
        Ok(())
    }

    /// Sets the source project of every template (RPT-034: "select source project" on the
    /// project node; an empty path removes it); the number changed.
    pub fn set_templates_source(&mut self, source: &str) -> Result<usize, String> {
        let source = source.trim();
        let changed: Vec<report_template::Template> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            report_template::templates(doc)
                .into_iter()
                .map(|(_, t)| t)
                .filter(|t| t.source_project != source)
                .map(|t| report_template::Template {
                    source_project: source.to_string(),
                    ..t
                })
                .collect()
        };
        for t in &changed {
            self.save_template(t, true)?;
        }
        Ok(changed.len())
    }

    /// Generates a report project from the open project (RPT-034): a copy of its header
    /// data at `<dir>/<name>`, without pages, opened in its place; each of its templates
    /// reads the old project unless it names a source already (so a source may itself be a
    /// report project); then the project reports. The old project is only read while
    /// reporting, so it stays free for others. A project already there goes to the trash with
    /// `overwrite` and is refused otherwise. Returns the blocks of removed templates.
    pub fn generate_report_project(
        &mut self,
        dir: &std::path::Path,
        name: &str,
        overwrite: bool,
    ) -> Result<Vec<ObjectId>, String> {
        use seized_store::basic_project::{self, CopyScope, CreateOptions};
        let source = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let target = dir.join(format!(
            "{}.{}",
            name.trim(),
            seized_store::project_file::PROJECT_EXT
        ));
        if seized_store::documents::same_path(&target, &source) {
            return Err("A report project cannot overwrite the project it reports".into());
        }
        if overwrite {
            self.close_path(&target);
        }
        seized_store::project_file::make_room(dir, name.trim(), overwrite, self.env.as_ref())
            .map_err(|e| e.to_string())?;
        let copy = basic_project::copy_project(
            &source,
            dir,
            name.trim(),
            CopyScope::HeaderOnly,
            &CreateOptions::default(),
            self.env.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        let path = copy.path.clone();
        drop(copy);
        if let Ok(mut db) = self.management_db() {
            db.add_project(&path).map_err(|e| e.to_string())?;
        }
        self.open_project_confirmed(&path, seized_store::project_file::OpenMode::Default)?;
        let unset: Vec<report_template::Template> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            report_template::templates(doc)
                .into_iter()
                .map(|(_, t)| t)
                .filter(|t| t.source_project.is_empty())
                .collect()
        };
        let from = source.display().to_string();
        for t in unset {
            self.save_template(
                &report_template::Template {
                    source_project: from.clone(),
                    ..t
                },
                true,
            )?;
        }
        self.generate_project_reports()
    }

    /// Exports `templates` to an XML file the user names (RPT-031).
    pub fn export_templates(&self, templates: &[report_template::Template]) -> Result<(), String> {
        let name = match templates {
            [t] => format!("{}_{}.xml", t.report_type, t.name),
            _ => "report_templates.xml".into(),
        };
        let Some(file) =
            self.picker
                .save_file(&self.projects_dir, &name, crate::picker::FileKind::Xml)
        else {
            return Ok(());
        };
        std::fs::write(&file, seized_store::report_template_xml::to_xml(templates))
            .map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Imports the templates of an XML file the user picks (RPT-031); one whose type and name
    /// the project has takes the next running number. Returns how many were imported.
    pub fn import_templates(&mut self) -> Result<usize, String> {
        let Some(file) = self
            .picker
            .open_file(&self.projects_dir, crate::picker::FileKind::Xml)
        else {
            return Ok(0);
        };
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let templates = seized_store::report_template_xml::from_xml(&text)?;
        for mut t in templates.clone() {
            let doc = &self.session().ok_or("no project is open")?.doc;
            if t.name.is_empty() || report_template::find(doc, &t.report_type, &t.name).is_some() {
                t.name = report_template::next_name(doc, &t.report_type);
            }
            self.save_template(&t, false)?;
        }
        Ok(templates.len())
    }

    /// Whether report `block` belongs to the user's working section (PRJ-076): its first
    /// page does. A block is updated as a whole or not at all.
    fn report_in_section(&self, block: ObjectId) -> bool {
        if self.section_cache.is_none() {
            return true;
        }
        let Some(s) = self.session() else {
            return true;
        };
        let pages: Vec<ObjectId> = match s.doc.get(block).and_then(report::embedded_page) {
            Some(page) => vec![page],
            None => report::pages_of(&s.doc, block)
                .iter()
                .map(|p| p.id)
                .collect(),
        };
        self.pages_in_order()
            .into_iter()
            .find(|p| pages.contains(p))
            .is_none_or(|p| self.in_section(p))
    }

    /// Updates each of `blocks`, telling a long run's agent how far it is (MCP-012).
    pub fn update_reports(&mut self, blocks: &[ObjectId]) -> Result<(), String> {
        self.progress.expect(blocks.len());
        for b in blocks {
            self.update_report(*b)?;
            self.progress.step("report")?;
        }
        Ok(())
    }

    /// Updates report block `block` (RPT-022) with the current data.
    pub fn update_report(&mut self, block: ObjectId) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        if !self.report_in_section(block) {
            return Err("The report starts outside your working section".into());
        }
        let report_type = self
            .session()
            .and_then(|s| s.doc.get(block))
            .map(|b| b.text(report::TYPE_KEY).to_string())
            .ok_or("The report block is gone")?;
        let form = self.form_for(&report_type, Some(block))?;
        let output = report::output(&self.settings, &report_type);
        let stamp = self.report_stamp(&[&form])?;
        let st = self.page_structure.clone();
        // The block's pages are made anew: its open pages open again by name.
        let tabs = crate::dock::page_tabs(&self.dock);
        let reopen: Vec<(String, bool)> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            report::pages_of(doc, block)
                .into_iter()
                .filter(|p| tabs.contains(&p.id))
                .map(|p| {
                    (
                        PageRef(p).name().to_string(),
                        self.selected_page == Some(p.id),
                    )
                })
                .collect()
        };
        let source_path = self
            .session()
            .and_then(|s| s.doc.get(block))
            .map(|b| report::source_project_of(b).to_string())
            .unwrap_or_default();
        let source = self.report_source(&source_path)?;
        let changes = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let ctx = match &source {
                Some(p) => self.derived_of(&p.session.doc, self.lang.clone()),
                None => self.derived().ok_or("no project is open")?,
            }
            .for_reports(&self.settings);
            let (removal, mut pages) =
                report::update(doc, &st, &ctx, block, &form, &output, &stamp)?;
            report::with_source(&mut pages, &[block], &source_path);
            let mut all = removal;
            all.extend(pages);
            all
        };
        let label = self.i18n.tr("Update report").to_string();
        self.commit_report(&label, changes)?;
        let made: Vec<(String, ObjectId)> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            report::pages_of(doc, block)
                .into_iter()
                .map(|p| (PageRef(p).name().to_string(), p.id))
                .collect()
        };
        let mut current = None;
        for (name, was_current) in reopen {
            if let Some((_, id)) = made.iter().find(|(n, _)| *n == name) {
                self.open_page(*id);
                if was_current {
                    current = Some(*id);
                }
            }
        }
        if let Some(id) = current {
            self.open_page(id);
        }
        Ok(())
    }

    /// Global editing from report pages (EDT-061): with the user's setting on, a report
    /// entry opens the object it was read from (a page's properties, a function's or
    /// connection's global properties, the part in the parts editor), and the entry's
    /// report block is updated once the dialog closes. False when the entry has no such
    /// source, so its placeholder text opens instead.
    pub fn edit_report_source(&mut self, text: ObjectId) -> bool {
        use seized_core::props::class;
        if !self.settings.bool(report::GLOBAL_EDITING_SETTING) || !self.can_edit() {
            return false;
        }
        let Some((source, kind, number, block)) = self.session().and_then(|s| {
            let doc = &s.doc;
            let t = doc.get(text)?;
            let src = report::source_of(doc, t)?;
            let block = t.parent.and_then(|p| doc.get(p)).and_then(report::block_of);
            Some((
                src.id,
                src.class.clone(),
                src.text(seized_core::parts::NUMBER_KEY).to_string(),
                block,
            ))
        }) else {
            return false;
        };
        match kind.as_str() {
            class::PAGE => self.dialog = self.page_properties_for(vec![source]),
            k if k == seized_core::function::CLASS => self.open_component_global(source),
            k if k == seized_core::connection::CLASS => self.open_connection_global(source),
            k if k == seized_core::parts::CLASS => {
                if self.open_parts_editor().is_err() {
                    return false;
                }
                if let Some(ed) = self.parts_editor.as_mut() {
                    ed.find = number.clone();
                    ed.found = Some(number);
                }
            }
            // Forms, plot frames, symbols and the like are no sources to edit (EDT-061).
            _ => return false,
        }
        self.report_refresh = block;
        true
    }

    /// Updates the report block a global edit started from, once its dialog has closed
    /// (EDT-061); failures go to the status line.
    pub fn refresh_edited_report(&mut self) {
        if self.dialog.is_some() || self.parts_editor.is_some() {
            return;
        }
        if let Some(block) = self.report_refresh.take()
            && let Err(e) = self.update_report(block)
        {
            self.status = e;
        }
    }

    /// Deletes report block `block` with its pages (RPT-022).
    pub fn delete_report(&mut self, block: ObjectId) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let changes = report::delete(&self.session().ok_or("no project is open")?.doc, block);
        let label = self.i18n.tr("Delete report").to_string();
        self.commit_report(&label, changes)
    }

    /// The devices report type `report_type` lists (RPT-026: what manual selection offers),
    /// read with the form its output settings name, else a blank one.
    pub fn report_devices(&self, report_type: &str) -> Result<Vec<String>, String> {
        let form = self
            .form_for(report_type, None)
            .unwrap_or_else(|_| Form::new("", report_type));
        let ctx = self.derived().ok_or("no project is open")?;
        let settings = report::RecordSettings::from_settings(&self.settings);
        Ok(report::devices(&ctx, report_type, &settings, &form))
    }

    /// Number of pages / Page names per property (PAGE-006): pages compared by the project's
    /// counting property learn their count, names and counter. Returns the pages changed.
    pub fn count_pages_per_property(&mut self) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let key = self
            .settings
            .text(seized_core::page::COUNT_PROPERTY_SETTING)
            .trim()
            .to_string();
        if key.is_empty() {
            return Err(
                "Choose the property pages are counted by in the project's page settings".into(),
            );
        }
        let changes = {
            let ctx = self.derived().ok_or("no project is open")?;
            seized_core::page::count_per_property(&ctx, &key)
        };
        let mut touched: Vec<ObjectId> = changes
            .iter()
            .filter_map(|c| match c {
                seized_core::command::Change::SetProp { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        touched.dedup();
        if !changes.is_empty() {
            let label = self
                .i18n
                .tr("Number of pages / Page names per property")
                .to_string();
            self.commit_report(&label, changes)?;
        }
        self.status = format!("Counted pages: {} changed", touched.len());
        Ok(touched.len())
    }

    fn commit_report(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(label, changes).map_err(|e| e.to_string())
    }

    /// The page to open for report page `page` (RPT-032, EDT-061): with the user's setting
    /// on and the page not open yet, its report is updated first and its page of the same
    /// name opens; else the page itself. A failed update leaves the page as it was and says
    /// why on the status line.
    pub fn updated_on_open(&mut self, page: ObjectId) -> ObjectId {
        if !self.settings.bool(report::UPDATE_ON_OPEN_SETTING)
            || !self.can_edit()
            || crate::dock::page_tabs(&self.dock).contains(&page)
        {
            return page;
        }
        let Some((block, name)) = self.session().and_then(|s| {
            let p = s.doc.get(page)?;
            Some((report::block_of(p)?, PageRef(p).name().to_string()))
        }) else {
            return page;
        };
        if let Err(e) = self.update_report(block) {
            self.status = e;
            return page;
        }
        self.session()
            .and_then(|s| {
                report::pages_of(&s.doc, block)
                    .into_iter()
                    .find(|p| PageRef(p).name() == name)
                    .map(|p| p.id)
            })
            .unwrap_or(page)
    }

    /// Freezes report block `block` (RPT-033).
    pub fn freeze_report(&mut self, block: ObjectId) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let edit = report::freeze(&self.session().ok_or("no project is open")?.doc, block)?;
        let label = self.i18n.tr("Freeze report").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_edit(&label, edit)
            .map_err(|e| e.to_string())
    }

    /// Stores the output-to-pages settings of `report_type` (RPT-020, MD-011), and the
    /// chosen form in the project: the pool's file as it is now (MD-011: confirming stores
    /// the form, so a form edited since replaces the project's copy), else the copy the
    /// project has.
    pub fn save_report_output(&mut self, report_type: &str, o: &Output) -> Result<(), String> {
        // RPT-020: the partial-output form is stored as the main form is.
        for name in [&o.form, &o.partial_form] {
            if name.is_empty() {
                continue;
            }
            let form = if seized_store::forms_store::file(&self.forms_dir, name).exists() {
                seized_store::forms_store::load(&self.forms_dir, name)?
            } else {
                self.report_form(name)?
            };
            if form.form_type != report_type {
                return Err(format!("Form {} is no {report_type} form", form.name));
            }
            let changes =
                self.form_copy(&self.session().ok_or("no project is open")?.doc, &form)?;
            let label = self.i18n.tr("Output to pages").to_string();
            self.commit_report(&label, changes)?;
        }
        let v = report::with_output(&self.settings, report_type, o.clone());
        self.set_setting(report::OUTPUT_SETTING, v)
    }

    /// The forms offered for `report_type` (MD-011): the master files and the project's copies
    /// of that type.
    pub fn forms_of_type(&self, report_type: &str) -> Vec<String> {
        let mut names: Vec<String> = seized_store::forms_store::list(&self.forms_dir)
            .into_iter()
            .filter(|n| {
                seized_store::forms_store::load(&self.forms_dir, n)
                    .is_ok_and(|f| f.form_type == report_type)
            })
            .collect();
        // ADR-0191: the delivered forms are offered whether or not their files exist yet.
        for f in seized_core::form_starter::delivered() {
            if f.form_type == report_type && !names.contains(&f.name) {
                names.push(f.name.clone());
            }
        }
        if let Some(s) = self.session() {
            for o in s.doc.of_class(form::CLASS) {
                if o.text("form_type") == report_type {
                    let n = o.text(form::NAME_KEY).to_string();
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
            }
        }
        names.sort();
        names
    }
}

fn type_name(key: &str) -> String {
    form::form_type(key).map_or_else(|| key.to_string(), |t| t.name.clone())
}

/// The Reports dialog (RPT-022); true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ReportsDialog) -> bool {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let mut open_page = None;
    // The tree: report type, its blocks, their pages.
    egui::ScrollArea::vertical()
        .id_salt("reports_tree")
        .max_height(320.0)
        .show(ui, |ui| {
            let blocks = report::report_blocks(doc);
            // RPT-022: the project heads the tree.
            let project = state
                .project
                .as_ref()
                .and_then(|p| p.path.file_stem())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if blocks.is_empty() {
                ui.strong(project.clone());
                ui.weak(i.tr("No reports yet"));
            }
            // RPT-022, RPT-034: a node per source project, the open project's on top.
            let mut sources: Vec<&str> = blocks
                .iter()
                .map(|b| report::source_project_of(b))
                .collect();
            sources.sort_by_key(|s| (!s.is_empty(), *s));
            sources.dedup();
            for source in sources {
                let name = if source.is_empty() {
                    project.clone()
                } else {
                    std::path::Path::new(source)
                        .file_stem()
                        .map_or_else(|| source.to_string(), |n| n.to_string_lossy().to_string())
                };
                ui.strong(name).on_hover_text(source);
                let mut types: Vec<String> = blocks
                    .iter()
                    .filter(|b| report::source_project_of(b) == source)
                    .map(|b| b.text(report::TYPE_KEY).to_string())
                    .collect();
                types.sort();
                types.dedup();
                for t in types {
                    egui::CollapsingHeader::new(i.tr(&type_name(&t)))
                        .id_salt(("report_type", source, &t))
                        .default_open(true)
                        .show(ui, |ui| {
                            for b in blocks.iter().filter(|b| {
                                b.text(report::TYPE_KEY) == t
                                    && report::source_project_of(b) == source
                            }) {
                                let scope = b.text(report::SCOPE_KEY).replace('\n', " ");
                                // RPT-017, RPT-022: an embedded report under the page it is on.
                                let embedded = report::embedded_page(b)
                                    .and_then(|p| doc.get(p))
                                    .map(|p| PageRef(p).full_name(&state.page_structure));
                                let label = match embedded {
                                    Some(page) => format!("{} {page}", i.tr("Embedded on")),
                                    None if scope.is_empty() => i.tr("Total").to_string(),
                                    None => scope,
                                };
                                let r = ui.selectable_label(d.selected == Some(b.id), label);
                                if r.clicked() {
                                    d.selected = Some(b.id);
                                }
                                ui.indent(("report_pages", b.id), |ui| {
                                    let mut pages: Vec<(String, ObjectId)> =
                                        report::pages_of(doc, b.id)
                                            .iter()
                                            .map(|p| {
                                                (PageRef(p).full_name(&state.page_structure), p.id)
                                            })
                                            .collect();
                                    pages.sort_by(|a, b| {
                                        seized_core::page::NaturalKey::new(&a.0)
                                            .cmp(&seized_core::page::NaturalKey::new(&b.0))
                                    });
                                    for (name, id) in pages {
                                        if ui.link(name).clicked() {
                                            open_page = Some(id);
                                        }
                                    }
                                });
                            }
                        });
                }
            }
        });
    // The selected block's properties.
    if let Some(b) = d.selected.and_then(|id| doc.get(id)) {
        let fmt = state.display_format();
        egui::Grid::new("report_block_props")
            .num_columns(2)
            .show(ui, |ui| {
                for (label, key) in [
                    ("Form", report::FORM_KEY),
                    ("Source project", report::SOURCE_PROJECT_KEY),
                    ("Creator", "creator"),
                    ("Creation date", "creation_date"),
                    ("Start page", report::START_KEY),
                ] {
                    ui.label(i.tr(label));
                    ui.label(b.get(key).map(|v| v.display(&fmt)).unwrap_or_default());
                    ui.end_row();
                }
            });
    }
    ui.separator();
    let selected = d.selected;
    let mut result: Result<(), String> = Ok(());
    ui.horizontal(|ui| {
        if ui.button(i.tr("New…")).clicked() {
            d.new = Some(NewReport {
                report_type: report::PARTS_LIST.into(),
                start: String::new(),
                structure: Vec::new(),
                form: None,
                // CAB-032: the project's defaults for cable-related parts.
                settings: report::ReportSettings {
                    cables: report::CableParts::from_settings(&state.settings),
                    ..Default::default()
                },
                template: None,
                embedded: None,
                source_project: String::new(),
            });
        }
        if ui
            .add_enabled(selected.is_some(), egui::Button::new(i.tr("Update")))
            .clicked()
            && let Some(b) = selected
        {
            result = state.update_report(b);
        }
        if ui
            .add_enabled(selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(b) = selected
        {
            result = state.delete_report(b);
            d.selected = None;
        }
        // RPT-033: a frozen block leaves the reports; its pages stay as they are.
        if ui
            .add_enabled(selected.is_some(), egui::Button::new(i.tr("Freeze")))
            .on_hover_text(i.tr(
                "The pages stay as they are and are no longer updated; the report leaves this list",
            ))
            .clicked()
            && let Some(b) = selected
        {
            result = state.freeze_report(b);
            d.selected = None;
        }
        // RPT-022: the project's report settings (parts, display and output).
        if ui.button(i.tr("Report settings…")).clicked() {
            state.settings_ui.open = true;
            state.settings_ui.search = "Reports".into();
        }
        if ui.button(i.tr("Output to pages…")).clicked() {
            let t = report::PARTS_LIST.to_string();
            let o = report::output(&state.settings, &t);
            d.output = Some((t, o));
        }
    });
    if let Err(e) = result {
        d.error = Some(e);
    }
    ui.separator();
    templates_ui(state, ui, i, d);
    new_report(state, ui, i, d);
    output_settings(state, ui, i, d);
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    if let Some(p) = open_page {
        state.open_page(p);
        return true;
    }
    if std::mem::take(&mut d.placing) {
        return true;
    }
    ui.button(i.tr("Close")).clicked()
}

/// Select report (RPT-023) and the start page (RPT-019).
fn new_report(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ReportsDialog) {
    let ReportsDialog {
        new: Some(n),
        available,
        panel,
        hide_reported,
        manual_placement,
        ask_manual,
        ..
    } = d
    else {
        return;
    };
    ui.separator();
    ui.strong(i.tr("New report"));
    // RPT-019: the start page's structure, typed or picked from the identifiers.
    for b in PAGE_BLOCKS
        .iter()
        .filter(|b| state.page_structure.identifying.contains(b))
    {
        if !n.structure.iter().any(|(x, _)| x == b) {
            n.structure.push((*b, String::new()));
        }
    }
    n.structure
        .retain(|(b, _)| state.page_structure.identifying.contains(b));
    let syntax = state.page_structure.syntax.clone();
    if let Some(block) = crate::app::structure_editor(
        ui,
        i,
        &mut n.structure,
        &syntax,
        &mut state.picked_identifier,
    ) {
        state.identifier_picker = Some(crate::filter_ui::IdentifierPicker::new(block));
    }
    egui::Grid::new("new_report").num_columns(2).show(ui, |ui| {
        // RPT-023, RPT-034: the project the data come from; empty, the open one.
        let l = ui.label(i.tr("Source project"));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut n.source_project).desired_width(300.0))
                .labelled_by(l.id)
                .on_hover_text(i.tr("Empty: the open project"));
            if ui
                .button("…")
                .on_hover_text(i.tr("Choose the source project"))
                .clicked()
                && let Some(p) = state.picker.pick_project(&state.projects_dir)
            {
                n.source_project = p.display().to_string();
            }
        });
        ui.end_row();
        let l = ui.label(i.tr("Report type"));
        egui::ComboBox::from_id_salt("new_report_type")
            .selected_text(i.tr(&type_name(&n.report_type)))
            .show_ui(ui, |ui| {
                for t in report::RESOLVED_TYPES {
                    ui.selectable_value(&mut n.report_type, t.to_string(), i.tr(&type_name(t)));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Start page"));
        ui.text_edit_singleline(&mut n.start)
            .labelled_by(l.id)
            .on_hover_text(i.tr("Empty: after the last page"));
        ui.end_row();
        // RPT-024, RPT-028: a form deviating from the output settings'.
        let forms = state.forms_of_type(&n.report_type);
        let l = ui.label(i.tr("Form"));
        let shown = n
            .form
            .clone()
            .unwrap_or_else(|| i.tr("(from the settings)").to_string());
        egui::ComboBox::from_id_salt("new_report_form")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut n.form, None, i.tr("(from the settings)"));
                for f in &forms {
                    ui.selectable_value(&mut n.form, Some(f.clone()), f);
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        // FLU-038: the delivered schemes of the type fill in the filter, sorting and page
        // break below.
        let schemes = seized_core::fluid_schemes::reports(&n.report_type);
        if !schemes.is_empty() {
            let l = ui.label(i.tr("Scheme"));
            let current = schemes
                .iter()
                .find(|(_, s)| *s == n.settings)
                .map_or("(none)", |(name, _)| *name);
            egui::ComboBox::from_id_salt("new_report_scheme")
                .selected_text(i.tr(current))
                .show_ui(ui, |ui| {
                    for (name, settings) in &schemes {
                        if ui.selectable_label(*name == current, i.tr(name)).clicked() {
                            n.settings = settings.clone();
                            state.report_filter_name = None;
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        }
        // RPT-024: a filter scheme of the parts data.
        let l = ui.label(i.tr("Filter"));
        let mut chosen = state.report_filter_name.clone().unwrap_or_default();
        egui::ComboBox::from_id_salt("new_report_filter")
            .selected_text(if !chosen.is_empty() {
                chosen.clone()
            } else if n.settings.filter.is_some() {
                i.tr("(as set)").to_string()
            } else {
                i.tr("Not activated").to_string()
            })
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut chosen, String::new(), i.tr("Not activated"))
                    .clicked()
                {
                    n.settings.filter = None;
                }
                for name in state.parts_filter.schemes.names() {
                    ui.selectable_value(&mut chosen, name.to_string(), name);
                }
            })
            .response
            .labelled_by(l.id);
        if state.report_filter_name.clone().unwrap_or_default() != chosen {
            n.settings.filter = state
                .parts_filter
                .schemes
                .get(&chosen)
                .and_then(|s| seized_core::filter::Filter::from_values(&s.values).ok());
            state.report_filter_name = (!chosen.is_empty()).then_some(chosen);
        }
        ui.end_row();
        // RPT-025: sorting, page-break and numbering-restart properties, one key a line.
        for (label, list) in [
            ("Sorting", &mut n.settings.sorting),
            ("Page break", &mut n.settings.page_break),
            ("Numbering restart", &mut n.settings.numbering_restart),
        ] {
            let l = ui.label(i.tr(label));
            let mut text = list.join("\n");
            if ui
                .add(crate::widgets::multiline(&mut text))
                .on_hover_text(i.tr("One property per line"))
                .labelled_by(l.id)
                .changed()
            {
                *list = text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            ui.end_row();
        }
        // RPT-026: devices chosen for another report type are no choice for this one.
        if available.as_ref().is_some_and(|(t, _)| *t != n.report_type) {
            *available = None;
            n.settings.selection.clear();
        }
        // RPT-024, RPT-026: the device level of function-related reports.
        if report::is_function_related(&n.report_type) {
            let l = ui.label(i.tr("Device filter"));
            let current = state.report_device_filter_name.clone().unwrap_or_default();
            let mut chosen = current.clone();
            egui::ComboBox::from_id_salt("new_report_device_filter")
                .selected_text(if chosen.is_empty() {
                    i.tr("Not activated").to_string()
                } else {
                    chosen.clone()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, String::new(), i.tr("Not activated"));
                    for name in state.parts_filter.schemes.names() {
                        ui.selectable_value(&mut chosen, name.to_string(), name);
                    }
                })
                .response
                .on_hover_text(i.tr("Tested on each device; off while devices are selected"))
                .labelled_by(l.id);
            if current != chosen {
                n.settings.device_filter = state
                    .parts_filter
                    .schemes
                    .get(&chosen)
                    .and_then(|s| seized_core::filter::Filter::from_values(&s.values).ok());
                state.report_device_filter_name = (!chosen.is_empty()).then_some(chosen);
            }
            ui.end_row();
            let l = ui.label(i.tr("Device sorting"));
            let mut text = n.settings.device_sorting.join("\n");
            if ui
                .add(crate::widgets::multiline(&mut text))
                .on_hover_text(i.tr("One property per line"))
                .labelled_by(l.id)
                .changed()
            {
                n.settings.device_sorting = text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            ui.end_row();
            // RPT-026, GED-085: a wiring diagram's devices from a mounting panel, in panel
            // order.
            let panels = state.mounting_panels();
            if seized_core::report_panel::WIRING_TYPES.contains(&n.report_type.as_str())
                && !panels.is_empty()
            {
                let l = ui.label(i.tr("Mounting panel"));
                let mut select = false;
                ui.horizontal(|ui| {
                    let shown = panel
                        .and_then(|p| panels.iter().find(|(id, _)| *id == p))
                        .map_or_else(|| i.tr("(none)").to_string(), |(_, dt)| dt.clone());
                    egui::ComboBox::from_id_salt("new_report_panel")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(panel, None, i.tr("(none)"));
                            for (id, dt) in &panels {
                                ui.selectable_value(panel, Some(*id), dt);
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.checkbox(hide_reported, i.tr("Hide devices already reported"));
                    if ui
                        .add_enabled(
                            panel.is_some(),
                            egui::Button::new(i.tr("Select from panel")),
                        )
                        .clicked()
                    {
                        select = *manual_placement;
                        *ask_manual = !*manual_placement;
                    }
                });
                ui.end_row();
                if *ask_manual {
                    ui.label("");
                    ui.vertical(|ui| {
                        ui.label(i.tr(
                            "A mounting panel's devices need manual placement and manual selection. Switch both on?",
                        ));
                        ui.horizontal(|ui| {
                            if ui.button(i.tr("Yes")).clicked() {
                                *manual_placement = true;
                                *ask_manual = false;
                                select = true;
                            }
                            if ui.button(i.tr("No")).clicked() {
                                *ask_manual = false;
                            }
                        });
                    });
                    ui.end_row();
                }
                if select && let Some(p) = *panel {
                    match state.panel_report_devices(&n.report_type, p, *hide_reported) {
                        Ok(v) => {
                            n.settings.selection = v.clone();
                            *available = Some((n.report_type.clone(), v));
                        }
                        Err(e) => state.status = e,
                    }
                }
            }
            ui.label(i.tr("Manual selection"));
            // P3D-046: the placements with a mounting list are offered at once.
            if available.is_none() && n.report_type == seized_core::mounting_list::MOUNTING_LIST {
                let v = state.report_devices(&n.report_type).unwrap_or_default();
                *available = Some((n.report_type.clone(), v));
            }
            ui.vertical(|ui| match available.as_ref() {
                Some((_, devices)) if devices.is_empty() => {
                    ui.weak(i.tr("Nothing to select"));
                }
                None => {
                    if ui.button(i.tr("Select devices…")).clicked() {
                        match state.report_devices(&n.report_type) {
                            Ok(v) => *available = Some((n.report_type.clone(), v)),
                            Err(e) => state.status = e,
                        }
                    }
                }
                Some((_, devices)) => {
                    egui::ScrollArea::vertical()
                        .id_salt("new_report_selection")
                        .max_height(160.0)
                        .show(ui, |ui| {
                            for dev in devices {
                                let mut on = n.settings.selection.contains(dev);
                                if ui.checkbox(&mut on, dev).changed() {
                                    if on {
                                        n.settings.selection.push(dev.clone());
                                    } else {
                                        n.settings.selection.retain(|x| x != dev);
                                    }
                                }
                            }
                        });
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Sort")).clicked() {
                            n.settings.selection.sort_by(|a, b| {
                                seized_core::page::NaturalKey::new(a)
                                    .cmp(&seized_core::page::NaturalKey::new(b))
                            });
                        }
                        if ui.button(i.tr("Clear")).clicked() {
                            n.settings.selection.clear();
                        }
                    });
                }
            });
            ui.end_row();
        }
        // CAB-032: the cable-related parts of part reports.
        if [report::PARTS_LIST, report::SUMMARIZED_PARTS_LIST].contains(&n.report_type.as_str()) {
            ui.label(i.tr("Cable-related parts"));
            ui.vertical(|ui| {
                let c = &mut n.settings.cables;
                ui.checkbox(&mut c.cables, i.tr("Cable parts"));
                ui.checkbox(&mut c.project_parts, i.tr("Cable project parts"));
                ui.checkbox(&mut c.connections, i.tr("Connection parts"));
                ui.checkbox(&mut c.cable_connections, i.tr("Cable connection parts"));
            });
            ui.end_row();
        }
        // RPT-019: a typed page description, else the form's automatic one.
        let l = ui.label(i.tr("Page description"));
        let mut text = n.settings.description.clone().unwrap_or_default();
        if ui
            .text_edit_singleline(&mut text)
            .on_hover_text(i.tr("Empty: the form's automatic page description"))
            .labelled_by(l.id)
            .changed()
        {
            n.settings.description = (!text.trim().is_empty()).then(|| text.trim().to_string());
        }
        ui.end_row();
    });
    let mut close = false;
    ui.checkbox(manual_placement, i.tr("Manual placement"))
        .on_hover_text(
            i.tr("Placed by hand on the page being edited instead of on pages of its own"),
        );
    ui.horizontal(|ui| {
        let generate = egui::Button::new(i.tr("Generate"));
        if ui.add_enabled(!*manual_placement, generate).clicked() {
            let n = n.clone();
            match state.generate_report(&n) {
                Ok(blocks) => {
                    d.selected = blocks.first().copied();
                    d.error = None;
                    close = true;
                }
                Err(e) => d.error = Some(e),
            }
        }
        // RPT-017, RPT-023: placed on the page being edited, as an embedded report.
        let page = state.selected_page;
        if ui
            .add_enabled(page.is_some(), egui::Button::new(i.tr("Place on page")))
            .on_hover_text(i.tr("Pick where the report's form begins on the page being edited"))
            .clicked()
            && let Some(page) = page
        {
            let mut n = n.clone();
            n.embedded = Some((page, Point::ORIGIN, d.current_page));
            match state.start_placing_reports(vec![n]) {
                Ok(()) => {
                    d.placing = true;
                    close = true;
                }
                Err(e) => d.error = Some(e),
            }
        }
        ui.add_enabled(
            page.is_some(),
            egui::Checkbox::new(&mut d.current_page, i.tr("Current page only")),
        )
        .on_hover_text(i.tr("Only the devices on that page are reported"));
        // RPT-029: the settings kept as a template, by the next running number.
        if ui.button(i.tr("Save as template")).clicked() {
            let name = state
                .session()
                .map(|s| report_template::next_name(&s.doc, &n.report_type))
                .unwrap_or_default();
            match state.save_template(&n.to_template(name), false) {
                Ok(id) => {
                    d.template = Some(id);
                    d.error = None;
                    close = true;
                }
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Cancel")).clicked() {
            close = true;
        }
    });
    if close {
        d.new = None;
    }
}

/// The Templates part of the Reports dialog (RPT-029, RPT-031, RPT-032): the project's
/// templates by report type, each active or not, with their commands.
fn templates_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ReportsDialog) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let all = report_template::templates(doc);
    ui.strong(i.tr("Templates"));
    let mut toggled: Option<(ObjectId, report_template::Template)> = None;
    egui::ScrollArea::vertical()
        .id_salt("report_templates")
        .max_height(160.0)
        .show(ui, |ui| {
            if all.is_empty() {
                ui.weak(i.tr("No templates yet"));
            }
            let mut last_type = String::new();
            for (id, t) in &all {
                if t.report_type != last_type {
                    ui.label(i.tr(&type_name(&t.report_type)));
                    last_type = t.report_type.clone();
                }
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    let mut active = t.active;
                    if ui
                        .checkbox(&mut active, "")
                        .on_hover_text(i.tr("Project reports generate it"))
                        .changed()
                    {
                        toggled = Some((
                            *id,
                            report_template::Template {
                                active,
                                ..t.clone()
                            },
                        ));
                    }
                    if ui
                        .selectable_label(d.template == Some(*id), &t.name)
                        .clicked()
                    {
                        d.template = Some(*id);
                    }
                });
            }
        });
    let mut result: Result<(), String> = Ok(());
    if let Some((_, t)) = &toggled {
        result = state.save_template(t, true).map(|_| ());
    }
    let selected = d
        .template
        .and_then(|id| all.iter().find(|(x, _)| *x == id))
        .cloned();
    // RPT-030: the project filter, taken from the project filter schemes; a project not
    // meeting it makes the template inactive.
    if let Some((_, t)) = &selected {
        let none = i.tr("None").to_string();
        let current = state
            .project_filter
            .schemes
            .iter()
            .find(|s| {
                t.project_filter.as_ref().is_some_and(|f| {
                    seized_core::filter::Filter::from_values(&s.values).as_ref() == Ok(f)
                })
            })
            .map_or_else(
                || {
                    if t.project_filter.is_some() {
                        i.tr("(own)").to_string()
                    } else {
                        none.clone()
                    }
                },
                |s| s.name.clone(),
            );
        let mut pick: Option<Option<seized_core::filter::Filter>> = None;
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Project filter"));
            egui::ComboBox::from_id_salt("template_project_filter")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(t.project_filter.is_none(), &none)
                        .clicked()
                    {
                        pick = Some(None);
                    }
                    for s in state.project_filter.schemes.iter() {
                        if ui.selectable_label(false, &s.name).clicked() {
                            pick = Some(seized_core::filter::Filter::from_values(&s.values).ok());
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            let doc = state.session().map(|s| &s.doc);
            let applies = doc.is_none_or(|d| t.applies(d, &state.display_format()));
            ui.label(if applies {
                i.tr("Template active")
            } else {
                i.tr("Template inactive: the project does not meet the filter")
            });
        });
        if let Some(f) = pick {
            let changed = report_template::Template {
                project_filter: f,
                ..t.clone()
            };
            result = state.save_template(&changed, true).map(|_| ());
        }
        // RPT-034: the template's source project.
        let mut source: Option<String> = None;
        ui.horizontal(|ui| {
            ui.label(i.tr("Source project"));
            if t.source_project.is_empty() {
                ui.weak(i.tr("The open project"));
            } else {
                ui.label(&t.source_project);
            }
            if ui
                .button("…")
                .on_hover_text(i.tr("Choose the source project"))
                .clicked()
                && let Some(p) = state.picker.pick_project(&state.projects_dir)
            {
                source = Some(p.display().to_string());
            }
            if ui
                .add_enabled(
                    !t.source_project.is_empty(),
                    egui::Button::new(i.tr("Remove")),
                )
                .clicked()
            {
                source = Some(String::new());
            }
        });
        if let Some(s) = source {
            let changed = report_template::Template {
                source_project: s,
                ..t.clone()
            };
            result = state.save_template(&changed, true).map(|_| ());
        }
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                d.selected.is_some(),
                egui::Button::new(i.tr("Template from block")),
            )
            .clicked()
            && let Some(b) = d.selected
        {
            result = state
                .template_of_block(b)
                .and_then(|t| state.save_template(&t, false))
                .map(|id| d.template = Some(id));
        }
        if ui
            .add_enabled(
                selected.is_some(),
                egui::Button::new(i.tr("Generate report")),
            )
            .clicked()
            && let Some((_, t)) = &selected
        {
            result = state.generate_templates(&t.report_type, false).map(|_| ());
        }
        if ui
            .add_enabled(
                selected.is_some(),
                egui::Button::new(i.tr("Delete template")),
            )
            .clicked()
            && let Some((id, _)) = &selected
        {
            result = state.delete_template(*id);
            d.template = None;
        }
        if ui
            .add_enabled(selected.is_some(), egui::Button::new(i.tr("Export…")))
            .clicked()
            && let Some((_, t)) = &selected
        {
            result = state.export_templates(std::slice::from_ref(t));
        }
        if ui.button(i.tr("Import…")).clicked() {
            result = state.import_templates().map(|_| ());
        }
    });
    ui.horizontal(|ui| {
        if ui.button(i.tr("Generate project reports")).clicked() {
            match state.generate_project_reports() {
                Ok(orphans) => d.orphans = orphans,
                Err(e) => result = Err(e),
            }
        }
        // RPT-034: every template's source at once, or none.
        if ui
            .add_enabled(
                !all.is_empty(),
                egui::Button::new(i.tr("Select source project…")),
            )
            .clicked()
            && let Some(p) = state.picker.pick_project(&state.projects_dir)
        {
            result = state
                .set_templates_source(&p.display().to_string())
                .map(|_| ());
        }
        if ui
            .add_enabled(
                all.iter().any(|(_, t)| !t.source_project.is_empty()),
                egui::Button::new(i.tr("Remove source projects")),
            )
            .clicked()
        {
            result = state.set_templates_source("").map(|_| ());
        }
        if ui
            .add_enabled(
                !all.is_empty(),
                egui::Button::new(i.tr("Generate report project…")),
            )
            .clicked()
            && let Some(dir) = state.picker.pick_folder(&state.projects_dir)
        {
            // Named after the open project.
            let name = format!(
                "{}_reports",
                state
                    .project
                    .as_ref()
                    .and_then(|p| p.path.file_stem())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            );
            let path = dir.join(format!(
                "{name}.{}",
                seized_store::project_file::PROJECT_EXT
            ));
            if path.exists() {
                d.overwrite = Some(path);
            } else {
                match state.generate_report_project(&dir, &name, false) {
                    Ok(orphans) => d.orphans = orphans,
                    Err(e) => result = Err(e),
                }
            }
        }
        if ui
            .add_enabled(
                !all.is_empty(),
                egui::Button::new(i.tr("Overwrite a report project…")),
            )
            .clicked()
            && let Some(p) = state.picker.pick_project(&state.projects_dir)
        {
            d.overwrite = Some(p);
        }
    });
    if let Some(path) = d.overwrite.clone() {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!(
                "{} {}",
                i.tr("This project exists. Everything in it is replaced by the reports:"),
                path.display()
            ),
        );
        ui.horizontal(|ui| {
            if ui.button(i.tr("Overwrite")).clicked() {
                d.overwrite = None;
                let dir = path.parent().unwrap_or(std::path::Path::new(""));
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                match state.generate_report_project(dir, &name, true) {
                    Ok(orphans) => d.orphans = orphans,
                    Err(e) => result = Err(e),
                }
            }
            if ui.button(i.tr("Keep it")).clicked() {
                d.overwrite = None;
            }
        });
    }
    // RPT-032: reports whose template is gone may be deleted.
    if !d.orphans.is_empty() {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            i.tr("Some reports were made from templates that no longer exist."),
        );
        ui.horizontal(|ui| {
            if ui.button(i.tr("Delete these reports")).clicked() {
                for b in std::mem::take(&mut d.orphans) {
                    if let Err(e) = state.delete_report(b) {
                        result = Err(e);
                    }
                }
            }
            if ui.button(i.tr("Keep them")).clicked() {
                d.orphans.clear();
            }
        });
    }
    if let Err(e) = result {
        d.error = Some(e);
    }
}

/// The structure identifiers pages are sorted by, and how much of each counts (RPT-018).
pub(crate) fn sorting_blocks(ui: &mut egui::Ui, i: &I18n, sorting: &mut report::Sorting) {
    for b in PAGE_BLOCKS
        .iter()
        .filter(|b| **b != Block::ObjectIdentifier)
    {
        let mut on = sorting.blocks.iter().any(|k| k == b.key());
        ui.horizontal(|ui| {
            if ui.checkbox(&mut on, i.tr(b.label())).changed() {
                sorting.blocks.retain(|k| k != b.key());
                if on {
                    sorting.blocks.push(b.key().into());
                }
            }
            // RPT-018: how much of the identifier sorts.
            if on {
                let d = sorting.depths.entry(b.key().to_string()).or_default();
                egui::ComboBox::from_id_salt(("report_depth", b.key()))
                    .selected_text(i.tr(depth_label(*d)))
                    .show_ui(ui, |ui| {
                        for x in [report::Depth::Full, report::Depth::Main, report::Depth::Sub] {
                            ui.selectable_value(d, x, i.tr(depth_label(x)));
                        }
                    });
            }
        });
    }
}

/// The output-to-pages settings of a report type (RPT-020, MD-011).
fn output_settings(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ReportsDialog) {
    let Some((t, o)) = d.output.as_mut() else {
        return;
    };
    ui.separator();
    ui.strong(i.tr("Output to pages"));
    // Each report type keeps its own output settings: choosing another shows its.
    let mut chosen = t.clone();
    let l = ui.label(i.tr("Report type"));
    egui::ComboBox::from_id_salt("report_output_type")
        .selected_text(i.tr(&type_name(t)))
        .show_ui(ui, |ui| {
            // CAB-033: cable assignment diagrams take no output-to-pages settings.
            for x in report::RESOLVED_TYPES
                .into_iter()
                .filter(|x| *x != seized_core::report_connections::CABLE_ASSIGNMENT_DIAGRAM)
            {
                ui.selectable_value(&mut chosen, x.to_string(), i.tr(&type_name(x)));
            }
        })
        .response
        .labelled_by(l.id);
    if chosen != *t {
        *o = report::output(&state.settings, &chosen);
        *t = chosen;
    }
    // RPT-020: the row order is the order project reports generate in.
    let order = report::type_order(&state.settings);
    let place = order.iter().position(|x| x == t).map_or(0, |k| k + 1);
    ui.horizontal(|ui| {
        ui.label(format!(
            "{} {place}/{}",
            i.tr("Generation order"),
            order.len()
        ));
        for (label, up) in [("Move up", true), ("Move down", false)] {
            if ui.small_button(i.tr(label)).clicked() {
                let v = report::moved(&order, t, up);
                if let Err(e) =
                    state.set_setting(report::TYPE_ORDER_SETTING, Value::Text(v.join("\n")))
                {
                    d.error = Some(e);
                }
            }
        }
    });
    let forms = state.forms_of_type(t);
    let source_target = report::SOURCE_TARGET_TYPES.contains(&t.as_str());
    egui::Grid::new("report_output")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Form"));
            egui::ComboBox::from_id_salt("report_output_form")
                .selected_text(o.form.clone())
                .show_ui(ui, |ui| {
                    for f in &forms {
                        ui.selectable_value(&mut o.form, f.clone(), f);
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            // RPT-020: the form of sub-outputs, for the types that have one.
            if report::PARTIAL_FORM_TYPES.contains(&t.as_str()) {
                let l = ui.label(i.tr("Partial-output form"));
                egui::ComboBox::from_id_salt("report_output_partial_form")
                    .selected_text(o.partial_form.clone())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut o.partial_form, String::new(), i.tr("None"));
                        for f in &forms {
                            ui.selectable_value(&mut o.partial_form, f.clone(), f);
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
            }
            // RPT-020, MD-002: the form's project copy follows the pool on opening.
            ui.label("");
            ui.checkbox(&mut o.synchronize, i.tr("Synchronize"))
                .on_hover_text(i.tr(
                    "Opening the project updates this form from the forms folder, with master data synchronization on",
                ));
            ui.end_row();
            // RPT-020: devices sharing pages, and the rows a device needs to start on one.
            ui.label("");
            ui.checkbox(&mut o.combine, i.tr("Combine"))
                .on_hover_text(i.tr("Several devices share a page; off, each starts a page"));
            ui.end_row();
            let l = ui.label(i.tr("Minimum rows on page"));
            ui.add_enabled(
                o.combine,
                egui::DragValue::new(&mut o.min_rows).range(0..=999),
            )
            .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Hide structure identifier if identical"));
            egui::ComboBox::from_id_salt("report_output_hide_identical")
                .selected_text(i.tr(o.hide_identical.label()))
                .show_ui(ui, |ui| {
                    for h in report::HideIdentical::ALL {
                        ui.selectable_value(&mut o.hide_identical, h, i.tr(h.label()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Page sorting"));
            ui.vertical(|ui| {
                // RPT-018: output group and object identifier sorting combine with nothing
                // else.
                if ui
                    .checkbox(&mut o.sorting.output_group, i.tr("Output group"))
                    .changed()
                    && o.sorting.output_group
                {
                    o.sorting.object_identifier = false;
                }
                if ui
                    .checkbox(&mut o.sorting.object_identifier, i.tr("Object identifier"))
                    .on_hover_text(i.tr(
                        "One block per object: its pages take it as their object identifier, with only the document type of the start page",
                    ))
                    .changed()
                    && o.sorting.object_identifier
                {
                    o.sorting.output_group = false;
                }
                if o.sorting.output_group || o.sorting.object_identifier {
                    return;
                }
                ui.checkbox(&mut o.sorting.use_placement, i.tr("Use placement"))
                    .on_hover_text(i.tr(
                        "The identifiers of the page the device lies on count, not the device's",
                    ));
                if source_target {
                    ui.checkbox(
                        &mut o.sorting.use_source_target,
                        i.tr("Use source/target"),
                    )
                    .on_hover_text(i.tr(
                        "The identifiers of the source and target count, so a cable whose ends differ appears under each",
                    ));
                }
                ui.checkbox(&mut o.sorting.total, i.tr("Total"));
                sorting_blocks(ui, i, &mut o.sorting);
            });
            ui.end_row();
            let l = ui.label(i.tr("Subpage"));
            egui::ComboBox::from_id_salt("report_output_subpage")
                .selected_text(i.tr(subpage_label(&o.subpage)))
                .show_ui(ui, |ui| {
                    for k in ["none", "lower", "upper", "number"] {
                        ui.selectable_value(&mut o.subpage, k.to_string(), i.tr(subpage_label(k)));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut o.from_first, i.tr("From first page"));
            ui.end_row();
            for (label, v) in [("Blank pages", &mut o.blank), ("Round", &mut o.round)] {
                let l = ui.label(i.tr(label));
                ui.add(egui::DragValue::new(v).range(0..=1000))
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    let mut close = false;
    ui.horizontal(|ui| match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let (t, o) = (t.clone(), o.clone());
            match state.save_report_output(&t, &o) {
                Ok(()) => close = true,
                Err(e) => d.error = Some(e),
            }
        }
        Some(false) => close = true,
        None => {}
    });
    if close {
        d.output = None;
    }
}

fn depth_label(d: report::Depth) -> &'static str {
    match d {
        report::Depth::Full => "Full",
        report::Depth::Main => "Main identifier",
        report::Depth::Sub => "Sub-identifier",
    }
}

fn subpage_label(k: &str) -> &'static str {
    match k {
        "lower" => "Alphabetical lower case (1.a)",
        "upper" => "Alphabetical upper case (1.A)",
        "number" => "Numeric (1.1)",
        _ => "No subpages",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    /// A page with a device with a part at each of `xs` (parts P100, P200, …).
    fn devices_with_parts(s: &mut AppState, xs: &[f64]) {
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        for &x in xs {
            let k = s
                .place_symbol(
                    page,
                    Point::new(x, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            let mut central = seized_core::object::Document::new();
            let db = seized_core::parts::new_database("C");
            let root = db.id;
            central.insert(db);
            let (_, seized_core::command::Change::Insert(p)) =
                seized_core::parts::new_part(&central, root, &format!("P{x}"), "").unwrap()
            else {
                panic!()
            };
            central.insert(p);
            let doc = &s.session().unwrap().doc;
            let mut c = seized_core::part_reference::store_parts(
                doc,
                &central,
                &[(format!("P{x}"), String::new())],
            )
            .unwrap();
            c.extend(
                seized_core::part_reference::set_rows(
                    doc,
                    k,
                    &[seized_core::part_reference::Row::new(&format!("P{x}"), "")],
                )
                .unwrap(),
            );
            s.project.as_mut().unwrap().session.commit("p", c).unwrap();
        }
    }

    /// A project whose parts lists use form "Parts", one record per page, showing the
    /// part number.
    fn parts_project(tmp: &std::path::Path) -> crate::actions::tests::Checked {
        let mut s = test_state(tmp);
        let forms = tmp.join("forms");
        s.set_setting("user.forms_dir", Value::Text(forms.display().to_string()))
            .unwrap();
        s.create_project(tmp, "P").unwrap();
        let mut f = Form::new("Parts", report::PARTS_LIST);
        f.rows = 1;
        // The part number at (20, 250).
        f.placeholders.push(form::PlaceholderText {
            at: Point::new(20.0, 250.0),
            element: "part".into(),
            format: crate::form_editor::property_format(seized_core::parts::NUMBER_KEY, 0),
            ..crate::form_editor::default_placeholder(report::PARTS_LIST)
        });
        seized_store::forms_store::save(&s.forms_dir, &f).unwrap();
        let o = Output {
            form: "Parts".into(),
            ..Default::default()
        };
        s.save_report_output(report::PARTS_LIST, &o).unwrap();
        s
    }

    #[test]
    fn the_reports_action_updates_only_the_types_of_the_pages_named() {
        // AUTO-038 acceptance: reports /TYPE:PAGES /PAGENAME1:… refreshes only the
        // reports of those pages' types.
        use seized_core::action::{ActionContext, Channel};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = parts_project(tmp.path());
        devices_with_parts(&mut s, &[100.0]);
        let report = |s: &mut AppState, ty: &str, start: &str| {
            s.generate_report(&NewReport {
                report_type: ty.into(),
                start: start.into(),
                structure: Vec::new(),
                form: None,
                settings: Default::default(),
                template: None,
                embedded: None,
                source_project: String::new(),
            })
            .unwrap()[0]
        };
        // A second report type with its own form.
        let mut f = Form::new("Summary", report::SUMMARIZED_PARTS_LIST);
        f.rows = 1;
        f.placeholders.push(form::PlaceholderText {
            at: Point::new(20.0, 250.0),
            element: "part".into(),
            format: crate::form_editor::property_format(seized_core::parts::NUMBER_KEY, 0),
            ..crate::form_editor::default_placeholder(report::SUMMARIZED_PARTS_LIST)
        });
        seized_store::forms_store::save(&s.forms_dir, &f).unwrap();
        let o = Output {
            form: "Summary".into(),
            ..Default::default()
        };
        s.save_report_output(report::SUMMARIZED_PARTS_LIST, &o)
            .unwrap();
        let parts = report(&mut s, report::PARTS_LIST, "50");
        let devices = report(&mut s, report::SUMMARIZED_PARTS_LIST, "60");
        let page_of = |s: &AppState, b| report::pages_of(&s.session().unwrap().doc, b)[0].id;
        let (parts_page, devices_page) = (page_of(&s, parts), page_of(&s, devices));
        let name = seized_core::page::PageRef(s.session().unwrap().doc.get(parts_page).unwrap())
            .full_name(&s.page_structure);
        let mut c = ActionContext::from([("TYPE", "PAGES"), ("PAGENAME1", name.as_str())]);
        s.run_action(Some(Channel::CommandLine), "reports", &mut c)
            .unwrap();
        assert_ne!(
            page_of(&s, parts),
            parts_page,
            "the parts list was made anew"
        );
        assert_eq!(
            page_of(&s, devices),
            devices_page,
            "the device tag list was left"
        );
        // NEWS-027 AC: the report-only update of the whole project changes only report
        // pages.
        let others = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            let mut v: Vec<seized_core::object::Object> = doc
                .of_class(seized_core::props::class::PAGE)
                .filter(|p| p.text(report::PAGE_BLOCK_KEY).is_empty())
                .flat_map(|p| std::iter::once(p.clone()).chain(doc.children(p.id).cloned()))
                .collect();
            v.sort_by_key(|o| o.id);
            v
        };
        let before = others(&s);
        assert!(!before.is_empty(), "the project has schematic pages");
        let mut c = ActionContext::from([("TYPE", "UPDATEPROJECT")]);
        s.run_action(Some(Channel::CommandLine), "reports", &mut c)
            .unwrap();
        assert_ne!(page_of(&s, devices), devices_page);
        assert_eq!(others(&s), before, "no other page changed");
    }

    #[test]
    fn a_report_page_is_updated_as_it_opens_with_the_users_setting() {
        // RPT-032, EDT-061: off, opening a report page leaves it; on, its report is updated
        // first and its page of the same name opens.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = parts_project(tmp.path());
        devices_with_parts(&mut s, &[100.0]);
        let blocks = s
            .generate_report(&NewReport {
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
        let first = |s: &AppState| report::pages_of(&s.session().unwrap().doc, blocks[0])[0].id;
        let page = first(&s);
        s.open_page(page);
        assert!(s.open_pages().contains(&page), "off: the page as it is");
        crate::dock::prune_pages(&mut s.dock, |id| id != page);
        s.set_setting(report::UPDATE_ON_OPEN_SETTING, Value::Bool(true))
            .unwrap();
        s.open_page(page);
        let made = first(&s);
        assert_ne!(made, page, "the report was made anew");
        assert!(s.open_pages().contains(&made));
        // Already open, it is not updated again.
        s.open_page(made);
        assert_eq!(first(&s), made);
    }

    #[test]
    fn an_embedded_report_copied_with_its_device_belongs_to_the_copy() {
        // RPT-017: copying a device together with its function-related embedded report
        // keeps the relationship: the copy's report is a block of its own on the page,
        // moved with the copies, selecting the copied device, and filled at once.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = parts_project(tmp.path());
        devices_with_parts(&mut s, &[100.0]);
        let doc = |s: &AppState| s.session().unwrap().doc.clone();
        let page = doc(&s)
            .of_class(seized_core::props::class::PAGE)
            .find(|p| PageRef(p).name() == "1")
            .unwrap()
            .id;
        let device = s.report_devices(report::PARTS_LIST).unwrap();
        assert_eq!(device.len(), 1);
        let settings = report::ReportSettings {
            selection: device.clone(),
            ..Default::default()
        };
        let blocks = s
            .generate_report(&NewReport {
                report_type: report::PARTS_LIST.into(),
                start: String::new(),
                structure: Vec::new(),
                form: None,
                settings,
                template: None,
                embedded: Some((page, Point::new(30.0, 40.0), false)),
                source_project: String::new(),
            })
            .unwrap();
        let block = blocks[0];
        let k = doc(&s)
            .children(page)
            .find(|o| o.class == seized_core::function::CLASS)
            .unwrap()
            .id;
        let mut ids: Vec<ObjectId> = report::embedded_objects(&doc(&s), block)
            .iter()
            .map(|o| o.id)
            .collect();
        let made = ids.len();
        ids.push(k);
        s.element_selection.page = Some(page);
        s.element_selection.ids = ids.into_iter().collect();
        s.duplicate_elements(page, Point::new(0.0, -100.0), 2)
            .unwrap();
        let d = doc(&s);
        let copy = report::report_blocks(&d)
            .into_iter()
            .find(|b| b.id != block)
            .expect("the copy's own report")
            .clone();
        assert_eq!(report::embedded_page(&copy), Some(page));
        assert_eq!(copy.text(report::EMBEDDED_AT_KEY), "30 -60");
        let selected = report::ReportSettings::of_block(&copy).selection;
        assert_eq!(selected.len(), 1);
        assert_ne!(selected, device, "the copied device, numbered anew");
        assert!(
            s.report_devices(report::PARTS_LIST)
                .unwrap()
                .contains(&selected[0])
        );
        assert_eq!(
            report::embedded_objects(&d, copy.id).len(),
            made,
            "filled at once, as the original"
        );
        assert_eq!(report::embedded_objects(&d, block).len(), made);
        // The same for a macro holding a device with its report.
        s.element_selection.page = Some(page);
        let mut ids: Vec<ObjectId> = report::embedded_objects(&doc(&s), block)
            .iter()
            .map(|o| o.id)
            .collect();
        ids.push(k);
        s.element_selection.ids = ids.into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(crate::state::Dialog::SaveMacro(mut m)) = s.dialog.take() else {
            panic!()
        };
        m.name = "WithReport".into();
        m.dir = tmp.path().join("macros").display().to_string();
        s.save_macro(&m, false).unwrap();
        let before: Vec<ObjectId> = report::report_blocks(&doc(&s))
            .iter()
            .map(|b| b.id)
            .collect();
        s.insert_macro(&tmp.path().join("macros").join("WithReport.sschwm"), 'A')
            .unwrap();
        s.pick_point(page, Point::new(300.0, 100.0), false).unwrap();
        let d = doc(&s);
        let new: Vec<&seized_core::object::Object> = report::report_blocks(&d)
            .into_iter()
            .filter(|b| !before.contains(&b.id))
            .collect();
        assert_eq!(new.len(), 1, "the macro's report comes along");
        let inserted = new[0];
        assert_eq!(report::embedded_page(inserted), Some(page));
        assert_eq!(report::embedded_objects(&d, inserted.id).len(), made);
        let selected = report::ReportSettings::of_block(inserted).selection;
        assert!(
            s.report_devices(report::PARTS_LIST)
                .unwrap()
                .contains(&selected[0])
        );
    }

    #[test]
    fn an_embedded_report_is_placed_updated_and_deleted_on_its_page() {
        // RPT-017 acceptance: placed on the page being edited, listed as a report, updated
        // with the others, not frozen, deleted with its objects. RPT-023: with the current
        // page option only that page's devices are reported.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = parts_project(tmp.path());
        devices_with_parts(&mut s, &[100.0, 200.0]);
        // One more device with a part, on a page of its own.
        let other = s
            .create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let page = s
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::props::class::PAGE)
            .find(|p| PageRef(p).name() == "1")
            .unwrap()
            .id;
        let new = NewReport {
            report_type: report::PARTS_LIST.into(),
            start: String::new(),
            structure: Vec::new(),
            form: None,
            settings: Default::default(),
            template: None,
            embedded: Some((page, Point::new(0.0, 0.0), false)),
            source_project: String::new(),
        };
        s.start_placing_reports(vec![new.clone()]).unwrap();
        s.pick_point(page, Point::new(30.0, 40.0), false).unwrap();
        assert!(
            matches!(s.tools.active, crate::tools::Tool::Idle),
            "placed once"
        );
        let doc = |s: &AppState| s.session().unwrap().doc.clone();
        let block = report::report_blocks(&doc(&s))[0].id;
        let objects = |s: &AppState| {
            let d = doc(s);
            report::embedded_objects(&d, block)
                .iter()
                .map(|o| o.id)
                .collect::<Vec<_>>()
        };
        let made = objects(&s);
        assert!(!made.is_empty());
        assert!(
            report::pages_of(&doc(&s), block).is_empty(),
            "no report page"
        );
        // The form's text at (20, 250) on its own page lies 30, 40 further on this one.
        let texts: Vec<seized_geom::Point> = {
            let d = doc(&s);
            report::embedded_objects(&d, block)
                .iter()
                .filter(|o| o.class == seized_core::props::class::TEXT)
                .filter_map(|o| match o.get(seized_core::graphics::GEOMETRY_KEY) {
                    Some(Value::Shape(seized_geom::Shape::Point { at })) => Some(*at),
                    _ => None,
                })
                .collect()
        };
        assert!(texts.contains(&Point::new(50.0, 290.0)), "{texts:?}");
        // Updated with the reports: made anew where it is.
        s.update_report(block).unwrap();
        assert_eq!(objects(&s).len(), made.len());
        assert!(objects(&s).iter().all(|id| !made.contains(id)));
        assert!(
            s.freeze_report(block).is_err(),
            "embedded reports are not frozen"
        );
        // RPT-017: a copy of the page takes the report as its own.
        s.copy_pages_to(&[page], &[]).unwrap();
        let Some(crate::state::Dialog::PastePages(mut d)) = s.dialog.take() else {
            panic!("paste dialog")
        };
        d.rows[0].name = "9".into();
        s.paste_pages(&d).unwrap();
        let copied = report::report_blocks(&doc(&s))
            .into_iter()
            .find(|b| b.id != block)
            .map(|b| b.id)
            .expect("the copy's own report");
        let copy_objects = report::embedded_objects(&doc(&s), copied).len();
        assert_eq!(copy_objects, made.len());
        s.delete_report(block).unwrap();
        assert_eq!(
            report::embedded_objects(&doc(&s), copied).len(),
            copy_objects,
            "the copy's report stays"
        );
        s.delete_report(copied).unwrap();
        assert!(report::embedded_objects(&doc(&s), block).is_empty());
        let left = doc(&s)
            .children(page)
            .filter(|o| !o.text(report::EMBEDDED_BLOCK_KEY).is_empty())
            .count();
        assert_eq!(left, 0, "its objects are gone");
        // The current page option: the page without devices reports none.
        let n = NewReport {
            embedded: Some((other, Point::new(0.0, 0.0), true)),
            source_project: String::new(),
            ..new.clone()
        };
        let blocks = s.generate_report(&n).unwrap();
        let on_other = report::embedded_objects(&doc(&s), blocks[0])
            .iter()
            .filter(|o| o.class == seized_core::props::class::TEXT)
            .filter(|o| !seized_core::text::content_of(o, &s.lang).is_empty())
            .count();
        let all = s
            .generate_report(&NewReport {
                embedded: Some((other, Point::new(0.0, 0.0), false)),
                source_project: String::new(),
                ..new
            })
            .unwrap();
        let unfiltered = report::embedded_objects(&doc(&s), all[0])
            .iter()
            .filter(|o| o.class == seized_core::props::class::TEXT)
            .filter(|o| !seized_core::text::content_of(o, &s.lang).is_empty())
            .count();
        assert!(on_other < unfiltered, "{on_other} < {unfiltered}");
    }

    #[test]
    fn templates_generate_all_of_their_type_and_project_reports_update_the_rest() {
        // RPT-029 acceptance: two templates of one type; generating from one runs both,
        // replacing what they made before. RPT-032: project reports generate the active
        // templates and update the other reports; a report whose template is gone is
        // offered for deletion.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = parts_project(tmp.path());
        devices_with_parts(&mut s, &[100.0, 200.0]);
        let doc = |s: &AppState| s.session().unwrap().doc.clone();
        let new = NewReport {
            report_type: report::PARTS_LIST.into(),
            start: "50".into(),
            structure: Vec::new(),
            form: None,
            settings: Default::default(),
            template: None,
            embedded: None,
            source_project: String::new(),
        };
        let first = s
            .save_template(&new.to_template("0001".into()), false)
            .unwrap();
        assert!(
            s.save_template(&new.to_template("0001".into()), false)
                .is_err(),
            "the same name asks first"
        );
        let mut second = new.clone();
        second.start = "60".into();
        s.save_template(&second.to_template("0002".into()), false)
            .unwrap();
        let made = s.generate_templates(report::PARTS_LIST, false).unwrap();
        assert_eq!(made.len(), 2, "both templates ran");
        let blocks = |s: &AppState| report::report_blocks(&doc(s)).len();
        assert_eq!(blocks(&s), 2);
        s.generate_templates(report::PARTS_LIST, false).unwrap();
        assert_eq!(blocks(&s), 2, "replaced, not added");
        // A report of no template, and a template made from a block.
        let own = s
            .generate_report(&NewReport {
                start: "70".into(),
                ..new.clone()
            })
            .unwrap();
        let t = s.template_of_block(own[0]).unwrap();
        assert_eq!((t.name.as_str(), t.start.as_str()), ("0003", "70"));
        // Inactive templates are left out of project reports; the other report is updated.
        let mut off = report_template::Template::of(doc(&s).get(first).unwrap()).unwrap();
        off.active = false;
        s.save_template(&off, true).unwrap();
        assert!(s.generate_project_reports().unwrap().is_empty());
        assert_eq!(blocks(&s), 3, "the two of the type and the one of none");
        // A template deleted: its reports are offered for deletion.
        s.delete_template(first).unwrap();
        let orphans = s.generate_project_reports().unwrap();
        assert_eq!(orphans.len(), 1);
        assert_eq!(
            doc(&s)
                .get(orphans[0])
                .unwrap()
                .text(report_template::TEMPLATE_KEY),
            "0001"
        );
    }

    #[test]
    fn a_report_project_reports_its_source_which_stays_unlocked() {
        // RPT-034 AC: a report project generated from a schematic project reports the
        // schematic's data; the schematic stays unlocked. The blocks and pages name their
        // source, the tree groups by it, and updating reads it again.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = parts_project(tmp.path());
        devices_with_parts(&mut s, &[100.0, 200.0]);
        let schematic = s.project.as_ref().unwrap().path.clone();
        let new = NewReport {
            report_type: report::PARTS_LIST.into(),
            start: "50".into(),
            structure: Vec::new(),
            form: None,
            settings: Default::default(),
            template: None,
            embedded: None,
            source_project: String::new(),
        };
        s.save_template(&new.to_template("0001".into()), false)
            .unwrap();
        let out = tmp.path().join("reports");
        std::fs::create_dir_all(&out).unwrap();
        s.generate_report_project(&out, "R", false).unwrap();
        // An existing one is overwritten only when confirmed, and never the source itself.
        let first = s.session().unwrap().doc.clone();
        s.close_project();
        s.open_project_confirmed(&schematic, seized_store::project_file::OpenMode::Default)
            .unwrap();
        assert!(s.generate_report_project(&out, "R", false).is_err());
        let own = schematic.file_stem().unwrap().to_string_lossy().to_string();
        assert!(
            s.generate_report_project(schematic.parent().unwrap(), &own, true)
                .is_err()
        );
        assert!(schematic.is_file());
        s.generate_report_project(&out, "R", true).unwrap();
        let root = |doc: &seized_core::object::Document| {
            doc.of_class(seized_core::props::class::PROJECT)
                .next()
                .unwrap()
                .id
        };
        assert_ne!(root(&first), root(&s.session().unwrap().doc));
        let open = s.project.as_ref().unwrap().path.clone();
        assert_ne!(open, schematic, "the report project is open");
        let doc = s.session().unwrap().doc.clone();
        let source = schematic.display().to_string();
        let blocks = report::report_blocks(&doc);
        assert_eq!(blocks.len(), 1);
        assert_eq!(report::source_project_of(blocks[0]), source);
        let pages = report::pages_of(&doc, blocks[0].id);
        assert_eq!(pages.len(), 2, "a page per part of the schematic");
        assert!(
            pages
                .iter()
                .all(|p| p.text(report::PAGE_SOURCE_PROJECT_KEY) == source)
        );
        let texts: Vec<String> = pages
            .iter()
            .flat_map(|p| doc.children(p.id))
            .filter(|o| o.class == seized_core::props::class::TEXT)
            .map(|o| seized_core::text::content_of(o, &s.lang))
            .collect();
        assert!(texts.contains(&"P100".to_string()) && texts.contains(&"P200".to_string()));
        let t = report_template::templates(&doc);
        assert_eq!(t[0].1.source_project, source);
        // Generating left no lock on it: closed here, another user can take it exclusively.
        s.close_path(&schematic);
        let other = seized_store::project_file::open(
            &schematic,
            seized_store::project_file::OpenMode::Exclusive,
            s.env.as_ref(),
        );
        assert!(other.is_ok(), "{:?}", other.err());
        drop(other);
        // Updating reads the source again while another user edits it.
        let editing = seized_store::project_file::open(
            &schematic,
            seized_store::project_file::OpenMode::Default,
            s.env.as_ref(),
        )
        .unwrap();
        let block = blocks[0].id;
        s.update_report(block).unwrap();
        drop(editing);
        let doc = s.session().unwrap().doc.clone();
        assert_eq!(report::pages_of(&doc, block).len(), 2);
        assert!(
            report::pages_of(&doc, block)
                .iter()
                .all(|p| p.text(report::PAGE_SOURCE_PROJECT_KEY) == source)
        );
        // The template's source can be removed for all at once.
        assert_eq!(s.set_templates_source("").unwrap(), 1);
    }

    #[test]
    fn exporting_updates_the_reports_when_the_user_setting_says_so() {
        // MAC-025: "Update reports when printing/exporting" runs the project reports, its
        // templates included, before the pages are written.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = parts_project(tmp.path());
        devices_with_parts(&mut s, &[100.0]);
        let new = NewReport {
            report_type: report::PARTS_LIST.into(),
            start: "50".into(),
            structure: Vec::new(),
            form: None,
            settings: Default::default(),
            template: None,
            embedded: None,
            source_project: String::new(),
        };
        s.save_template(&new.to_template("0001".into()), false)
            .unwrap();
        let blocks = |s: &AppState| report::report_blocks(&s.session().unwrap().doc).len();
        let mut d = s.pdf_dialog();
        d.entire_project = true;
        d.file = tmp.path().join("a.pdf").display().to_string();
        s.export_pdf(&d).unwrap();
        assert_eq!(blocks(&s), 0, "off: left as it is");
        s.set_setting(report::UPDATE_ON_OUTPUT_SETTING, Value::Bool(true))
            .unwrap();
        s.export_pdf(&d).unwrap();
        assert_eq!(blocks(&s), 1, "the template's report made first");
    }

    #[test]
    fn a_parts_list_is_generated_updated_and_deleted_from_the_app() {
        // MD-011 acceptance: the form chosen for the report type is stored in the project;
        // RPT-022: a block is updated and deleted; T5.18 AC: the parts list spans pages.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let forms = tmp.path().join("forms");
        s.set_setting("user.forms_dir", Value::Text(forms.display().to_string()))
            .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        assert_eq!(s.forms_dir, forms, "never the home folder");
        let mut f = Form::new("Parts", report::PARTS_LIST);
        f.rows = 1;
        seized_store::forms_store::save(&s.forms_dir, &f).unwrap();
        // The pool's form, and the delivered one of the type (ADR-0191).
        assert_eq!(s.forms_of_type(report::PARTS_LIST), ["Parts", "Parts list"]);
        let new = NewReport {
            report_type: report::PARTS_LIST.into(),
            start: "50".into(),
            structure: Vec::new(),
            form: None,
            settings: Default::default(),
            template: None,
            embedded: None,
            source_project: String::new(),
        };
        // ADR-0191: a project that has chosen no form reports with the delivered one.
        let delivered = s.generate_report(&new).unwrap();
        assert!(form::project_copy(&s.session().unwrap().doc, "Parts list").is_some());
        s.delete_report(delivered[0]).unwrap();
        let o = Output {
            form: "Parts".into(),
            ..Default::default()
        };
        s.save_report_output(report::PARTS_LIST, &o).unwrap();
        assert!(form::project_copy(&s.session().unwrap().doc, "Parts").is_some());
        // Two devices with parts.
        devices_with_parts(&mut s, &[100.0, 200.0]);
        let blocks = s.generate_report(&new).unwrap();
        let pages = |s: &AppState| report::pages_of(&s.session().unwrap().doc, blocks[0]).len();
        assert_eq!(pages(&s), 2, "one record per page");
        s.update_report(blocks[0]).unwrap();
        assert_eq!(pages(&s), 2);
        s.delete_report(blocks[0]).unwrap();
        assert_eq!(pages(&s), 0);
        // RPT-033 acceptance: a frozen block leaves the reports; its pages stay, flagged,
        // and project reports leave them as they are.
        let blocks = s.generate_report(&new).unwrap();
        s.freeze_report(blocks[0]).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(report::report_blocks(doc).is_empty());
        let frozen: Vec<_> = doc
            .of_class(seized_core::props::class::PAGE)
            .filter(|p| report::is_frozen(p))
            .map(|p| p.id)
            .collect();
        assert_eq!(frozen.len(), 2);
        let before = s.session().unwrap().doc.clone();
        s.generate_project_reports().unwrap();
        for p in frozen {
            assert_eq!(
                s.session().unwrap().doc.get(p).unwrap(),
                before.get(p).unwrap()
            );
        }
        let stats = s.page_statistics().unwrap();
        assert_eq!(stats.rows.iter().map(|r| r.frozen).sum::<usize>(), 2);
    }

    #[test]
    fn a_table_of_contents_counts_pages_first_and_pads_their_names() {
        // PAGE-006: the counting runs before a table of contents when the project says so;
        // PAGE-005: page names are padded to the minimum length in reports only.
        use seized_core::block_format::{BlockFormat, Element, PropertyElement};
        use seized_core::form::{Display, PlaceholderText, Summation};
        use seized_core::format::Choice as _;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let forms = tmp.path().join("forms");
        s.set_setting("user.forms_dir", Value::Text(forms.display().to_string()))
            .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        for (k, v) in [
            (
                seized_core::page::COUNT_PROPERTY_SETTING,
                Value::Text("page_type".into()),
            ),
            (
                seized_core::page::COUNT_BEFORE_TOC_SETTING,
                Value::Bool(true),
            ),
            (seized_core::page::MIN_NAME_LENGTH_SETTING, Value::Int(3)),
        ] {
            s.set_setting(k, v).unwrap();
        }
        for name in ["1", "2"] {
            s.create_page(name, seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap();
        }
        let mut f = Form::new("Contents", report::TABLE_OF_CONTENTS);
        f.rows = 5;
        f.row_height = 5.0;
        f.placeholders.push(PlaceholderText {
            at: seized_geom::pt(20.0, 250.0),
            element: "page".into(),
            index: 0,
            format: BlockFormat {
                elements: vec![Element::Property(PropertyElement {
                    path: Vec::new(),
                    key: "page_name".into(),
                    slot: 0,
                    options: Default::default(),
                })],
                ..Default::default()
            },
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        });
        seized_store::forms_store::save(&forms, &f).unwrap();
        s.save_report_output(
            report::TABLE_OF_CONTENTS,
            &Output {
                form: "Contents".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let blocks = s
            .generate_report(&NewReport {
                report_type: report::TABLE_OF_CONTENTS.into(),
                start: "50".into(),
                structure: Vec::new(),
                form: None,
                settings: Default::default(),
                template: None,
                embedded: None,
                source_project: String::new(),
            })
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let page = |name: &str| {
            doc.of_class(seized_core::props::class::PAGE)
                .find(|p| p.text("page_name") == name)
                .unwrap()
        };
        assert_eq!(
            page("2").get(seized_core::page::COUNT_KEY),
            Some(&Value::Int(2)),
            "counted before the table of contents"
        );
        assert_eq!(page("2").text(seized_core::page::NAMES_KEY), "1, 2");
        let texts: Vec<String> = report::pages_of(doc, blocks[0])
            .into_iter()
            .flat_map(|p| doc.children(p.id))
            .filter_map(|t| {
                t.get(seized_core::text::CONTENT_KEY)
                    .and_then(Value::as_ml)
                    .and_then(|m| m.get_exact(&s.lang))
                    .map(str::to_string)
            })
            .collect();
        assert!(texts.contains(&"001".to_string()), "{texts:?}");
        assert!(texts.contains(&"002".to_string()), "{texts:?}");
        // The pages themselves keep their names.
        assert_eq!(page("1").text("page_name"), "1");
        // EDT-036, EDT-061: each entry knows the page it was read from, and the page its
        // entries.
        let entries = report::entries_of(doc, page("2").id);
        assert_eq!(entries.len(), 1);
        assert_eq!(
            report::source_of(doc, entries[0]).map(|p| p.id),
            Some(page("2").id)
        );
    }

    #[test]
    fn a_dt_changed_in_a_device_tag_list_changes_the_schematic() {
        // EDT-061 acceptance: changing a DT in a DT list updates schematic pages; the list
        // is updated once the dialog closes, and its open page opens again.
        use seized_core::block_format::{BlockFormat, Element, PropertyElement};
        use seized_core::form::{Display, PlaceholderText, Summation};
        use seized_core::format::Choice as _;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let forms = tmp.path().join("forms");
        s.set_setting("user.forms_dir", Value::Text(forms.display().to_string()))
            .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                page,
                Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "dt",
                vec![seized_core::command::Change::set(
                    k,
                    "device_identifier",
                    Value::Text("K1".into()),
                )],
            )
            .unwrap();
        let mut f = Form::new("DT list", report::DEVICE_TAG_LIST);
        f.rows = 5;
        f.row_height = 5.0;
        f.placeholders.push(PlaceholderText {
            at: seized_geom::pt(20.0, 250.0),
            element: "function".into(),
            index: 0,
            format: BlockFormat {
                elements: vec![Element::Property(PropertyElement {
                    path: Vec::new(),
                    key: seized_core::derived::DT_FULL_KEY.into(),
                    slot: 0,
                    options: Default::default(),
                })],
                ..Default::default()
            },
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        });
        seized_store::forms_store::save(&forms, &f).unwrap();
        s.save_report_output(
            report::DEVICE_TAG_LIST,
            &Output {
                form: "DT list".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let blocks = s
            .generate_report(&NewReport {
                report_type: report::DEVICE_TAG_LIST.into(),
                start: "50".into(),
                structure: Vec::new(),
                form: None,
                settings: Default::default(),
                template: None,
                embedded: None,
                source_project: String::new(),
            })
            .unwrap();
        let entry_text = |s: &AppState| -> Vec<String> {
            let doc = &s.session().unwrap().doc;
            report::entries_of(doc, k)
                .into_iter()
                .map(|t| seized_core::text::content_of(t, &s.lang))
                .collect()
        };
        assert_eq!(entry_text(&s), ["-K1"]);
        let list_page = report::pages_of(&s.session().unwrap().doc, blocks[0])[0].id;
        // PAGE-043: in a PDF the entry jumps to K1 on the schematic page.
        let mut prepared = s.prepare_output(&[page, list_page], false).unwrap();
        s.add_jumps(&mut prepared, false, &std::collections::HashMap::new());
        let list = prepared.iter().find(|p| p.id == list_page).unwrap();
        assert!(
            list.jumps.iter().any(|j| j.page == page),
            "{:?}",
            list.jumps
        );
        s.open_page(list_page);
        let entry = report::entries_of(&s.session().unwrap().doc, k)[0].id;
        assert!(
            s.edit_report_source(entry),
            "the function's global properties"
        );
        s.refresh_edited_report();
        assert_eq!(
            entry_text(&s),
            ["-K1"],
            "nothing updates while the dialog is open"
        );
        let Some(crate::state::Dialog::Component(mut d)) = s.dialog.take() else {
            panic!("the component dialog opens");
        };
        assert!(d.global);
        d.displayed = "-K7".into();
        assert!(s.apply_component(&d).unwrap());
        s.refresh_edited_report();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(k).unwrap().text("device_identifier"), "K7");
        assert_eq!(entry_text(&s), ["-K7"], "the list follows");
        let reopened = report::pages_of(doc, blocks[0])[0].id;
        assert_ne!(reopened, list_page, "the update made the page anew");
        assert!(crate::dock::page_tabs(&s.dock).contains(&reopened));
        assert_eq!(s.selected_page, Some(reopened));
        // Off, the placeholder text opens instead.
        s.set_setting(report::GLOBAL_EDITING_SETTING, Value::Bool(false))
            .unwrap();
        let entry = report::entries_of(&s.session().unwrap().doc, k)[0].id;
        assert!(!s.edit_report_source(entry));
    }

    #[test]
    fn a_deviating_form_is_kept_by_its_blocks() {
        // RPT-024, RPT-028: a form chosen at creation sets the block's form and its "update
        // using this form" flag; one of another type is refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let forms = tmp.path().join("forms");
        s.set_setting("user.forms_dir", Value::Text(forms.display().to_string()))
            .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        seized_store::forms_store::save(&forms, &Form::new("Standard", report::PARTS_LIST))
            .unwrap();
        seized_store::forms_store::save(&forms, &Form::new("Other", report::PARTS_LIST)).unwrap();
        seized_store::forms_store::save(&forms, &Form::new("Cables", "cable_overview")).unwrap();
        s.save_report_output(
            report::PARTS_LIST,
            &Output {
                form: "Standard".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let mut n = NewReport {
            report_type: report::PARTS_LIST.into(),
            start: "50".into(),
            structure: Vec::new(),
            form: Some("Cables".into()),
            settings: Default::default(),
            template: None,
            embedded: None,
            source_project: String::new(),
        };
        assert!(s.generate_report(&n).is_err(), "a form of another type");
        n.form = Some("Other".into());
        let blocks = s.generate_report(&n).unwrap();
        let b = s.session().unwrap().doc.get(blocks[0]).unwrap();
        assert_eq!(b.text(report::FORM_KEY), "Other");
        assert_eq!(b.get(report::USE_FORM_KEY), Some(&Value::Bool(true)));
        s.update_report(blocks[0]).unwrap();
        let b = s.session().unwrap().doc.get(blocks[0]).unwrap();
        assert_eq!(b.text(report::FORM_KEY), "Other", "updates keep it");
    }
}
