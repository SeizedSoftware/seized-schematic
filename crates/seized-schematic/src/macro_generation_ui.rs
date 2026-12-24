//! Automatic macro generation (T6.8; spec MAC-008, MD-012): Generate macros automatically
//! writes a macro file for every prepared macro of a macro project (each name of each
//! defining box, each page macro name, each layout space) into the macros folder; Prepare for automatic
//! generation activates the boxes' handles and groups boxes with their content.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::macro_box as mb;
use seized_core::macros::{Kind, Variant};
use seized_core::object::{Object, ObjectId};
use seized_geom::{Point, Shape};
use seized_store::macro_file::{self, SaveError};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The Generate macros automatically dialog.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GenerateDialog {
    /// Overwrite existing macros (MAC-008): else a variant already in its file stays.
    pub overwrite: bool,
    /// Only the selected boxes and pages.
    pub selection_only: bool,
    pub error: Option<String>,
}

/// What Prepare for automatic generation does (MAC-008, AUTO-044).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Preparation {
    /// Each box and its content made a group.
    pub group_boxes: bool,
    /// The content of each page of a page macro made a group.
    pub group_pages: bool,
    /// Activate handles: the default handle where none is active.
    pub handles: bool,
}

/// The Prepare for automatic generation dialog (MAC-008).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PrepareDialog {
    pub what: Preparation,
    pub selection_only: bool,
    pub error: Option<String>,
}

/// What a generation run did, file by file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Generated {
    pub written: Vec<PathBuf>,
    /// Existing variants left as they were (no overwriting).
    pub kept: Vec<PathBuf>,
    pub failed: Vec<String>,
}

/// The folders macros of a kind are generated into (AUTO-044); without one, the macros
/// folder.
#[derive(Debug, Clone, Default)]
pub struct Folders {
    /// Window and symbol macros.
    pub windows: Option<PathBuf>,
    pub pages: Option<PathBuf>,
}

impl Folders {
    fn of(&self, kind: Kind) -> Option<&Path> {
        match kind {
            Kind::Page => self.pages.as_deref(),
            _ => self.windows.as_deref(),
        }
    }
}

impl AppState {
    /// The project's pages in page order.
    pub(crate) fn pages_in_order(&self) -> Vec<ObjectId> {
        self.session()
            .map(|s| {
                seized_core::page::pages(&s.doc, &self.page_structure)
                    .into_iter()
                    .map(|p| p.id())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The boxes, pages and layout spaces a "selection only" run covers: the selected elements'
    /// boxes on the page shown, the pages selected in the page navigator and the layout spaces
    /// selected in theirs.
    fn generation_selection(&self) -> Vec<ObjectId> {
        let mut out: Vec<ObjectId> = self
            .element_selection
            .page
            .map(|p| self.selected_elements(p))
            .unwrap_or_default()
            .into_iter()
            .filter(mb::is)
            .map(|o| o.id)
            .collect();
        out.extend(self.selection());
        if let Some(doc) = self.session().map(|s| &s.doc) {
            let is_space = |id: &ObjectId| {
                let o = doc.get(*id);
                o.is_some_and(|o| o.class == seized_core::layout_space::CLASS)
            };
            out.extend(self.selection3d.iter().copied().filter(is_space));
        }
        out
    }

    /// Generate macros automatically (MAC-008): every macro of the macro project's prepared
    /// boxes and page macro names, or of `only`, written into the macros folder (a name's
    /// path below it) or the `folders` of their kind; an existing variant is kept unless `overwrite`. Schematic macros carry
    /// the project's standard for generating them (MD-012). The results go to the system
    /// messages under one message.
    pub fn generate_macros(
        &mut self,
        only: Option<&[ObjectId]>,
        overwrite: bool,
        folders: &Folders,
    ) -> Result<Generated, String> {
        if !self.is_macro_project() {
            return Err("Macros are generated in macro projects".into());
        }
        let pages = self.pages_in_order();
        let (jobs, problems) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            mb::jobs(doc, &pages, only)
        };
        let company = self
            .settings
            .text(seized_core::part_macro::GENERATION_COMPANY_SETTING)
            .trim()
            .to_string();
        let standard = if company.is_empty() {
            self.settings
                .text(seized_core::part_macro::GENERATION_STANDARD_SETTING)
                .trim()
                .to_string()
        } else {
            String::new()
        };
        let mut out = Generated {
            failed: problems,
            ..Default::default()
        };
        let mut notes = Vec::new();
        for job in jobs {
            let (dir, stem) =
                self.macro_target(&job.name, folders.of(job.kind).unwrap_or(&self.macros_dir));
            let path = macro_file::path_of(&dir, &stem, job.kind);
            let mut variant = Variant::new(job.letter);
            variant.representation = job.representation;
            variant.description = job.description.clone();
            if !matches!(job.kind, Kind::Page | Kind::Layout3d) {
                variant.company_standard = company.clone();
                variant.standard = standard.clone();
            }
            let result = match (job.kind, job.page) {
                (Kind::Page, _) => {
                    self.write_page_macro(&job.objects, &path, &stem, variant, overwrite)
                }
                (Kind::Layout3d, _) => {
                    let what = (job.letter, job.description.as_str());
                    self.generate_3d_macro(job.objects[0], &path, &job.name, what, overwrite)
                        .map(|c| notes.extend(c))
                }
                (_, Some(page)) => {
                    let elements = self.job_elements(&job.objects);
                    let handle = job.handle.unwrap_or_else(|| lower_left(&elements));
                    self.write_macro(
                        page, &elements, &path, &stem, job.kind, variant, handle, overwrite,
                    )
                }
                (_, None) => Err(SaveError::Failed("The macro lies on no page".into())),
            };
            match result {
                Ok(()) => out.written.push(path),
                Err(SaveError::Exists(_)) => out.kept.push(path),
                Err(SaveError::Failed(e)) => out.failed.push(format!("{}: {e}", job.name)),
            }
        }
        self.commit_sizes_3d("Generate macros automatically", notes)?;
        self.log_generation(&out);
        Ok(out)
    }

    /// The folder and file name a macro name with an optional path writes to: relative
    /// paths below `folder`, the extension left to the macro's kind.
    fn macro_target(&self, name: &str, folder: &Path) -> (PathBuf, String) {
        let p = Path::new(name.trim());
        let stem = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let dir = match p.parent().filter(|d| !d.as_os_str().is_empty()) {
            Some(d) if d.is_absolute() => d.to_path_buf(),
            Some(d) => folder.join(d),
            None => folder.to_path_buf(),
        };
        (dir, stem)
    }

    /// The elements of a job's objects (the content's page elements and the box).
    fn job_elements(&self, ids: &[ObjectId]) -> Vec<Object> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        ids.iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| seized_core::graphics::is_element(o))
            .cloned()
            .collect()
    }

    /// The generation's results in the system messages (MAC-008).
    fn log_generation(&mut self, g: &Generated) {
        use seized_store::system_log::{Severity, modules};
        let head = format!(
            "{}: {} {}, {} {}, {} {}",
            self.i18n.tr("Generate macros automatically"),
            g.written.len(),
            self.i18n.tr("written"),
            g.kept.len(),
            self.i18n.tr("kept (existing, not overwritten)"),
            g.failed.len(),
            self.i18n.tr("failed"),
        );
        let severity = if g.failed.is_empty() {
            Severity::Note
        } else {
            Severity::Error
        };
        let parent = self.log_message(modules::APPLICATION, 1, severity, &head, None);
        for p in &g.written {
            let t = format!("{} {}", self.i18n.tr("Written:"), p.display());
            self.log_message(modules::APPLICATION, 2, Severity::Note, &t, parent);
        }
        for p in &g.kept {
            let t = format!(
                "{} {}",
                self.i18n.tr("Exists, not overwritten:"),
                p.display()
            );
            self.log_message(modules::APPLICATION, 2, Severity::Warning, &t, parent);
        }
        for e in &g.failed {
            self.log_message(modules::APPLICATION, 2, Severity::Error, e, parent);
        }
    }

    /// Prepare for automatic generation (MAC-008), one step: `what` done to the prepared
    /// boxes and the page macros' pages (or those among `only`). Returns how many boxes and
    /// pages changed.
    pub fn prepare_macros(
        &mut self,
        only: Option<&[ObjectId]>,
        what: Preparation,
    ) -> Result<usize, String> {
        let pages = self.pages_in_order();
        let grouping = self.settings.bool(seized_core::groups::GROUPING_SETTING);
        let (changes, n) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let boxes: Vec<&Object> = pages
                .iter()
                .flat_map(|p| mb::on_page(doc, *p))
                .filter(|b| only.is_none_or(|o| o.contains(&b.id)))
                .filter(|b| mb::usage(b).editable())
                .collect();
            let ids: Vec<ObjectId> = boxes.iter().map(|b| b.id).collect();
            let mut changes = if what.handles {
                mb::activate_handles(doc, &ids)
            } else {
                Vec::new()
            };
            let mut touched: std::collections::HashSet<ObjectId> = changes
                .iter()
                .map(seized_core::command::Change::target)
                .collect();
            // What becomes one group: the box or page macro page, its page and its elements.
            let mut groups: Vec<(ObjectId, ObjectId, Vec<ObjectId>)> = Vec::new();
            // A page grouped whole takes the groups of its boxes in: one group an element.
            let paged = |page: ObjectId| {
                what.group_pages
                    && only.is_none_or(|o| o.contains(&page))
                    && doc.get(page).is_some_and(|p| {
                        !p.text(seized_core::macros::PAGE_MACRO_NAME_KEY)
                            .trim()
                            .is_empty()
                    })
            };
            if what.group_boxes {
                for b in &boxes {
                    let Some(page) = b.parent.filter(|p| !paged(*p)) else {
                        continue;
                    };
                    let mut elements = mb::members(doc, b);
                    elements.push(b.id);
                    groups.push((b.id, page, elements));
                }
            }
            for page in pages.iter().copied().filter(|p| paged(*p)) {
                let elements = self
                    .page_content(page)
                    .map(|c| c.items.iter().map(|it| it.id).collect())
                    .unwrap_or_default();
                groups.push((page, page, elements));
            }
            for (id, page, elements) in groups {
                // MAC-008: a box holding what makes a device becomes a device group; its
                // functions in one already, a plain group around it keeps them one.
                let device = id != page
                    && seized_core::groups::check_device_group(doc, &elements).is_ok()
                    && elements
                        .iter()
                        .all(|e| seized_core::groups::device_group_of(doc, *e).is_none());
                let mut units: Vec<ObjectId> = elements
                    .into_iter()
                    .map(|m| seized_core::groups::unit_of(doc, m, grouping))
                    .collect();
                units.sort();
                units.dedup();
                // Already one group (or nothing beside the box): nothing to do.
                if units.len() < 2 {
                    continue;
                }
                let (_, c) = if device {
                    seized_core::groups::device_group(doc, page, &units)
                } else {
                    seized_core::groups::group(page, &units, None)
                };
                changes.extend(c);
                touched.insert(id);
            }
            (changes, touched.len())
        };
        if !changes.is_empty() {
            let p = self.project.as_mut().ok_or("no project is open")?;
            let label = self.i18n.tr("Prepare for automatic generation").to_string();
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }
}

/// The lower left corner of `elements`: a macro's handle when its box has none active.
fn lower_left(elements: &[Object]) -> Point {
    let bounds = elements
        .iter()
        .filter_map(seized_core::graphics::shape_of)
        .map(Shape::bounds)
        .reduce(|a, b| a.union(b));
    bounds.map_or(Point::new(0.0, 0.0), |b| b.min)
}

/// Generate macros automatically; true when it closes.
pub fn generate_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut GenerateDialog,
) -> bool {
    ui.label(format!(
        "{} {}",
        i.tr("Target directory:"),
        state.macros_dir.display()
    ));
    ui.checkbox(&mut d.overwrite, i.tr("Overwrite existing macros"));
    ui.checkbox(
        &mut d.selection_only,
        i.tr("Only the selected macro boxes, pages and layout spaces"),
    );
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Generate") {
        Some(true) => {
            let only = d.selection_only.then(|| state.generation_selection());
            match state.generate_macros(only.as_deref(), d.overwrite, &Folders::default()) {
                Ok(g) => {
                    state.status = format!(
                        "{} {} / {} {}",
                        i.tr("Macros generated:"),
                        g.written.len(),
                        i.tr("kept:"),
                        g.kept.len()
                    );
                    true
                }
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

/// Prepare for automatic generation; true when it closes.
pub fn prepare_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PrepareDialog,
) -> bool {
    ui.checkbox(
        &mut d.what.group_boxes,
        i.tr("Group macro boxes and associated objects"),
    );
    ui.checkbox(
        &mut d.what.group_pages,
        i.tr("Group the content of page macros"),
    );
    ui.checkbox(&mut d.what.handles, i.tr("Activate handles"));
    ui.checkbox(
        &mut d.selection_only,
        i.tr("Only the selected macro boxes and pages"),
    );
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let only = d.selection_only.then(|| state.generation_selection());
            match state.prepare_macros(only.as_deref(), d.what) {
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

/// Opens the generation dialogs.
impl AppState {
    pub fn open_generate_macros(&mut self) {
        self.dialog = Some(Dialog::GenerateMacros(GenerateDialog::default()));
    }

    pub fn open_prepare_macros(&mut self) {
        self.dialog = Some(Dialog::PrepareMacros(PrepareDialog {
            what: Preparation {
                handles: true,
                ..Default::default()
            },
            ..Default::default()
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_core::value::Value;

    #[test]
    fn a_box_holding_a_device_is_prepared_as_a_device_group() {
        // MAC-008: "creates a device group when the content qualifies".
        use seized_core::command::Change;
        use seized_core::function::{MAIN_KEY, REPRESENTATION_KEY, Representation};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        let ids: Vec<ObjectId> = [60.0, 100.0, 260.0, 300.0]
            .into_iter()
            .map(|x| {
                s.place_symbol(
                    page,
                    Point::new(x, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap()
            })
            .collect();
        let mut changes: Vec<Change> = ids
            .iter()
            .map(|id| Change::set(*id, MAIN_KEY, Value::Bool(true)))
            .collect();
        // The first box holds a device's two main functions, the second two devices.
        changes.push(Change::set(
            ids[1],
            REPRESENTATION_KEY,
            Value::Int(Representation::PairCrossReference.code()),
        ));
        for x in [40.0, 240.0] {
            let shape = Shape::Rectangle {
                corner: Point::new(x, 150.0),
                width: 100.0,
                height: 100.0,
                angle: 0.0,
            };
            changes.push(mb::new(page, shape, mb::Usage::Defining).1);
        }
        let session = &mut s.project.as_mut().unwrap().session;
        session.commit("content", changes).unwrap();
        let what = Preparation {
            group_boxes: true,
            ..Default::default()
        };
        assert_eq!(s.prepare_macros(None, what).unwrap(), 2);
        let doc = &s.session().unwrap().doc;
        let device = |id| seized_core::groups::device_group_of(doc, id);
        assert!(device(ids[0]).is_some());
        assert_eq!(device(ids[0]), device(ids[1]));
        assert_eq!(device(ids[2]), None);
        assert_eq!(
            seized_core::groups::unit_of(doc, ids[2], true),
            seized_core::groups::unit_of(doc, ids[3], true),
            "a plain group"
        );
        assert_eq!(s.prepare_macros(None, what).unwrap(), 0, "only once");
    }

    #[test]
    fn ten_boxes_generate_ten_macros_and_a_second_run_keeps_them() {
        // MAC-008 AC (T6.8): 10 macros from 10 boxes; a second run without overwrite leaves
        // the files untouched and logs it. MD-012: the generation standard is written into
        // the schematic macros. "b.sschsm" makes a symbol macro.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        assert!(!reg.is_enabled(&s, "macros.generate"));
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        s.set_setting(
            seized_core::part_macro::GENERATION_STANDARD_SETTING,
            Value::Text("nfpa_inch".into()),
        )
        .unwrap();
        for k in 0..10 {
            let x = 10.0 + 38.0 * f64::from(k);
            s.insert_box(
                page,
                crate::tools::BoxKind::Macro,
                Shape::Rectangle {
                    corner: Point::new(x, 150.0),
                    width: 30.0,
                    height: 60.0,
                    angle: 0.0,
                },
            )
            .unwrap();
            let Some(Dialog::MacroBox(mut d)) = s.dialog.take() else {
                panic!()
            };
            d.name = if k == 1 {
                "sub/b.sschsm".into()
            } else {
                format!("m{k}")
            };
            s.apply_macro_box(&d).unwrap();
            s.place_symbol(
                page,
                Point::new(x + 15.0, 190.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        }
        assert!(reg.is_enabled(&s, "macros.generate"));
        reg.execute(&mut s, "macros.prepare", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::PrepareMacros(p)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(s.prepare_macros(None, p.what).unwrap(), 10);
        // AUTO-044 GroupPageMacros: only a page that is a page macro, and only once.
        let pages = Preparation {
            group_pages: true,
            ..Default::default()
        };
        assert_eq!(s.prepare_macros(None, pages).unwrap(), 0);
        let g = s.generate_macros(None, false, &Folders::default()).unwrap();
        assert_eq!(g.written.len(), 10, "{:?}", g.failed);
        assert!(g.failed.is_empty());
        let symbol = s.macros_dir.join("sub").join("b.sschsm");
        assert!(symbol.is_file(), "a symbol macro below its path");
        let variant = &macro_file::variants(&s.macros_dir.join("m0.sschwm")).unwrap()[0];
        assert_eq!(variant.standard, "nfpa_inch");
        let loaded = macro_file::load(&s.macros_dir.join("m0.sschwm"), 'A').unwrap();
        let stored_box = loaded.objects.iter().find(|o| mb::is(o)).unwrap();
        assert_eq!(mb::usage(stored_box), mb::Usage::Referencing);
        assert!(
            loaded
                .objects
                .iter()
                .any(|o| o.class == seized_core::function::CLASS),
            "the content"
        );
        let before = std::fs::metadata(&symbol).unwrap().modified().unwrap();
        let again = s.generate_macros(None, false, &Folders::default()).unwrap();
        assert!(again.written.is_empty());
        assert_eq!(again.kept.len(), 10);
        assert_eq!(
            std::fs::metadata(&symbol).unwrap().modified().unwrap(),
            before
        );
        let logged = s
            .system_log
            .as_ref()
            .unwrap()
            .entries(None)
            .unwrap()
            .into_iter()
            .filter(|e| e.text.starts_with("Exists, not overwritten:"))
            .count();
        assert_eq!(logged, 10);
        assert_eq!(
            s.generate_macros(None, true, &Folders::default())
                .unwrap()
                .written
                .len(),
            10
        );
        // AUTO-044: the action writes where WINDOWMACRODIR says.
        let out = tmp.path().join("windows");
        let mut c = ActionContext::from([("WINDOWMACRODIR", out.to_str().unwrap())]);
        s.run_action(
            Some(seized_core::action::Channel::CommandLine),
            "generatemacros",
            &mut c,
        )
        .unwrap();
        assert!(out.join("m0.sschwm").is_file());
        assert!(out.join("sub").join("b.sschsm").is_file());

        // AUTO-044 GroupPageMacros: the content of a page macro's page becomes one group.
        let mut second = s.session().unwrap().doc.get(page).unwrap().clone();
        second.id = ObjectId::new();
        second
            .props
            .insert_raw("page_name", 0, Value::Text("2".into()));
        let name = Value::Text("Page".into());
        let key = seized_core::macros::PAGE_MACRO_NAME_KEY;
        second.props.insert_raw(key, 0, name);
        let change = seized_core::command::Change::Insert(second.clone());
        let second = second.id;
        let session = &mut s.project.as_mut().unwrap().session;
        session.commit("page", vec![change]).unwrap();
        let file = s.macros_dir.join("m0.sschwm");
        let first = s
            .place_macro(&file, 'A', second, Point::new(100.0, 100.0))
            .unwrap();
        s.place_macro(&file, 'A', second, Point::new(200.0, 100.0))
            .unwrap();
        // AUTO-044 UpdateMacros: the placed macro selected, or all of them.
        let update = |s: &mut AppState, ids: &[ObjectId]| {
            s.element_selection.ids = ids.iter().copied().collect();
            let mut c = ActionContext::from([("AutoAssignLastUsedRecord", "1")]);
            s.run_action(
                Some(seized_core::action::Channel::CommandLine),
                "UpdateMacros",
                &mut c,
            )
            .unwrap();
            c.get(seized_core::action::RESULT).unwrap().to_string()
        };
        assert_eq!(update(&mut s, &first), "1");
        assert_eq!(update(&mut s, &[]), "2");
        assert_eq!(s.prepare_macros(None, pages).unwrap(), 1);
        assert_eq!(s.prepare_macros(None, pages).unwrap(), 0, "only once");
    }
}
