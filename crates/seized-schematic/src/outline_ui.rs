//! The outline editor (T8.22, ADR-0125, ADR-0250; spec MD-054…059, MFG-006, MFG-036):
//! outlines of the macros folder opened as pages of an outline-editing project beside the
//! real one, as plot frames are (ADR-0076). Every tool of the graphical editor draws, turns
//! and flips them; the origin, the outline definition points and the NC records with their
//! drill holes and fins are elements placed with clicks and edited with a double-click.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionDef, ActionRegistry, Effect};
use seized_core::command::Change;
use seized_core::machining::ExportKind;
use seized_core::nc_machines::ToolKind;
use seized_core::object::ObjectId;
use seized_core::outline::{self as ol, Approach, Kind, NcRecord, Outline, PointKind};
use seized_core::outline_page as op;
use seized_core::page::PageRef;
use seized_core::props::class;
use seized_core::value::Value;
use seized_geom::{Point, Shape};
use seized_store::outline_file;

use crate::form_editor::FormItem;
use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use crate::tools::Tool;

/// The outline editor while outlines are open.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineEditor {
    pub editing: PathBuf,
    pub real: PathBuf,
    /// The file each page was opened from.
    pub files: BTreeMap<ObjectId, PathBuf>,
}

/// What is placed on an outline page with a click.
#[derive(Debug, Clone, PartialEq)]
pub enum OutlineItem {
    /// The origin goes there (MD-055).
    Origin,
    /// Outline definition points, one per click, numbered on (MD-055).
    Point(PointKind),
    /// The direction of the guide rail just placed at the point: a second click.
    Direction(ObjectId, Point),
    /// The start point of a new NC record (MD-058).
    Record(NcRecord),
    /// A drill hole of a diameter in a machine's record.
    Drill(String, f64),
    /// A fin of a width in a machine's record (MFG-006).
    Fin(String, f64),
}

impl OutlineItem {
    pub fn label(&self) -> &'static str {
        match self {
            OutlineItem::Origin => "Outline origin",
            OutlineItem::Point(_) => "Outline definition point",
            OutlineItem::Direction(..) => "Guide rail direction",
            OutlineItem::Record(_) => "NC record",
            OutlineItem::Drill(..) => "Drill hole",
            OutlineItem::Fin(..) => "Fin",
        }
    }

    /// What the status line asks for.
    pub fn prompt(&self) -> &'static str {
        match self {
            OutlineItem::Record(_) => "Pick the start point on a straight segment",
            OutlineItem::Fin(..) => "Pick the fin's middle on a straight segment",
            OutlineItem::Direction(..) => "Pick the direction",
            _ => "Pick where it goes",
        }
    }

    /// What is drawn at the cursor.
    pub fn preview(&self, cursor: Point) -> Vec<Shape> {
        let circle = |radius: f64| {
            vec![Shape::Circle {
                center: cursor,
                radius,
            }]
        };
        match self {
            OutlineItem::Origin => circle(1.5),
            OutlineItem::Point(_) => circle(0.5),
            OutlineItem::Direction(_, from) => vec![Shape::Line {
                a: *from,
                b: cursor,
            }],
            OutlineItem::Record(r) => circle((r.cutter / 2.0).max(0.6)),
            OutlineItem::Drill(_, d) | OutlineItem::Fin(_, d) => circle(d / 2.0),
        }
    }
}

/// The machines NC records are for (MD-058).
pub const MACHINES: [ExportKind; 3] = [
    ExportKind::PerforexBc,
    ExportKind::PerforexLc,
    ExportKind::Steinhauer,
];

fn machine_label(key: &str) -> &str {
    MACHINES
        .iter()
        .find(|k| k.key() == key)
        .map_or(key, |k| k.label())
}

/// The dialogs of the outline editor.
#[derive(Debug, Clone, PartialEq)]
pub enum OutlineDialog {
    /// The outline files of the macros folder, several to open.
    Open {
        files: Vec<PathBuf>,
        chosen: Vec<PathBuf>,
        error: Option<String>,
    },
    /// New (MD-056): the type, which stays, the folder and the name.
    New {
        kind: Kind,
        name: String,
        dir: String,
        description: String,
        error: Option<String>,
    },
    /// Copy one file under a new name; the copy opens.
    Copy {
        files: Vec<PathBuf>,
        source: PathBuf,
        name: String,
        dir: String,
        error: Option<String>,
    },
    Properties {
        page: ObjectId,
        file: PathBuf,
        header: op::Header,
    },
    /// Generate drilling patterns/outlines (MFG-036).
    Import {
        file: String,
        machine: String,
        dir: String,
        error: Option<String>,
    },
    /// An outline definition point (MD-055): its data and what it shows.
    Point(Box<PointDialog>),
    /// The NC outline record dialog (MD-058); no target: a new one, placed by a click.
    Record {
        target: Option<ObjectId>,
        record: NcRecord,
        error: Option<String>,
    },
    /// Generate drill hole or fin (MD-058, MFG-006), or the size of a placed one.
    Size {
        target: Option<ObjectId>,
        drill: bool,
        machine: String,
        size: f64,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PointDialog {
    pub id: ObjectId,
    pub point: ol::DefinitionPoint,
    /// The subcounter can be chosen: the page has more than one point of the kind.
    pub several: bool,
    pub display_tab: bool,
    pub display: crate::arrangement_ui::Display,
    pub error: Option<String>,
}

impl OutlineDialog {
    pub fn title(&self) -> &'static str {
        match self {
            OutlineDialog::Open { .. } => "Open outline",
            OutlineDialog::New { .. } => "New outline",
            OutlineDialog::Copy { .. } => "Copy outline",
            OutlineDialog::Properties { .. } => "Outline properties",
            OutlineDialog::Import { .. } => "Generate drilling patterns/outlines",
            OutlineDialog::Point(_) => "Outline definition point",
            OutlineDialog::Record { .. } => "NC outline record",
            OutlineDialog::Size { drill: true, .. } => "Generate drill hole",
            OutlineDialog::Size { .. } => "Generate fin",
        }
    }
}

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Enter the outline's name".into());
    }
    if name.contains(['/', '\\']) {
        return Err(format!("{name} is no valid outline name"));
    }
    Ok(())
}

impl AppState {
    fn outline_editing_dir(&self) -> PathBuf {
        self.config.root.join("outline-editing")
    }

    /// Whether the outline-editing project is the current one.
    pub fn editing_outlines(&self) -> bool {
        match (&self.outline_editor, &self.project) {
            (Some(e), Some(p)) => p.path == e.editing,
            _ => false,
        }
    }

    fn enter_outline_editor(&mut self) -> Result<(), String> {
        if let Some(e) = &self.outline_editor {
            let editing = e.editing.clone();
            return self.make_current(&editing);
        }
        let dir = self.outline_editing_dir();
        let (editing, real) =
            self.create_editing_project(&dir, "Outlines", "outlines are edited beside a project")?;
        self.outline_editor = Some(OutlineEditor {
            editing,
            real,
            files: BTreeMap::new(),
        });
        Ok(())
    }

    /// The outlines of the macros folder.
    pub fn outline_files(&self) -> Vec<PathBuf> {
        outline_file::list(&self.macros_dir)
    }

    /// The selected page when it is an outline being edited, with its header.
    pub fn current_outline(&self) -> Option<(ObjectId, op::Header)> {
        if !self.editing_outlines() {
            return None;
        }
        let page = self.selected_page?;
        Some((page, op::header_of(&self.session()?.doc, page)?))
    }

    fn outline_page_of_kind(&self, kind: Kind, why: &str) -> Result<ObjectId, String> {
        match self.current_outline() {
            Some((page, h)) if h.kind == kind => Ok(page),
            Some(_) => Err(why.into()),
            None => Err("Open an outline first".into()),
        }
    }

    /// Opens the outline files `paths`, one page each; the first is shown (MD-054, MD-056:
    /// files dropped on the page navigator open the same way).
    pub fn open_outlines(&mut self, paths: &[PathBuf]) -> Result<(), String> {
        if paths.is_empty() {
            return Err("Choose the outlines to open".into());
        }
        let outlines: Vec<(PathBuf, Outline)> = paths
            .iter()
            .map(|p| Ok((p.clone(), outline_file::load(p)?)))
            .collect::<Result<_, String>>()?;
        self.enter_outline_editor()?;
        let mut first = None;
        for (path, o) in &outlines {
            let open = self.outline_editor.as_ref().and_then(|e| {
                let page = e.files.iter().find(|(_, f)| *f == path)?.0;
                self.session()?.doc.get(*page)?;
                Some(*page)
            });
            let page = match open {
                Some(p) => p,
                None => self.open_outline_page(path, o)?,
            };
            first.get_or_insert(page);
        }
        if let Some(page) = first {
            self.open_page(page);
        }
        Ok(())
    }

    fn open_outline_page(&mut self, path: &Path, o: &Outline) -> Result<ObjectId, String> {
        let (creator, now, st) = self.page_making();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("The file has no name")?;
        // Outlines of different types or folders may share a name.
        let taken = |n: &str| {
            let mut pages = p.session.doc.of_class(class::PAGE);
            pages.any(|q| PageRef(q).name() == n)
        };
        let name = std::iter::once(stem.to_string())
            .chain((2..).map(|k| format!("{stem} ({k})")))
            .find(|n| !taken(n))
            .expect("an endless list has a free name");
        let spec = seized_core::page::NewPage {
            name,
            page_type: seized_core::PageType::Graphics,
            description: Some((
                seized_core::value::Lang::new(""),
                o.kind().label().to_string(),
            )),
            structure: Vec::new(),
            grid_mm: Some(seized_core::PageType::Graphics.default_grid_mm()),
            plot_frame: None,
            document: None,
            creator,
            now,
        };
        let (id, changes) = seized_core::page::create_page(&p.session.doc, p.root, &spec, &st)
            .map_err(|e| e.to_string())?;
        p.session
            .commit_permanent(changes)
            .map_err(|e| e.to_string())?;
        p.session
            .commit_permanent(op::page_changes(id, o))
            .map_err(|e| e.to_string())?;
        if let Some(e) = &mut self.outline_editor {
            e.files.insert(id, path.to_path_buf());
        }
        Ok(id)
    }

    /// Creates an empty outline of `kind` (MD-056), stores its file and opens it.
    pub fn new_outline(
        &mut self,
        dir: &Path,
        name: &str,
        kind: Kind,
        description: &str,
    ) -> Result<(), String> {
        check_name(name.trim())?;
        let path = outline_file::path_of(dir, name, kind);
        let mut o = Outline::new(kind);
        o.description = description.trim().to_string();
        outline_file::save(&path, &o, false)?;
        self.open_outlines(&[path])
    }

    /// Writes every open outline to its file; what could not be kept and what the check
    /// finds (MD-059), led by each file's name.
    pub fn save_outlines(&mut self) -> Result<Vec<String>, String> {
        self.check_master_data_right()?;
        let e = self
            .outline_editor
            .clone()
            .ok_or("the outline editor is not open")?;
        if !self.editing_outlines() {
            self.make_current(&e.editing)?;
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut messages = Vec::new();
        for (page, path) in &e.files {
            // A page deleted in the editor leaves its file as it is.
            if doc.get(*page).is_none() {
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let o = op::outline_of(doc, *page)?;
            outline_file::save(path, &o, true)?;
            for (kind, n) in op::not_kept(doc, *page) {
                messages.push(format!("{name}: {n} × {kind} not kept in outlines"));
            }
            messages.extend(ol::check(&o).into_iter().map(|m| format!("{name}: {m}")));
        }
        Ok(messages)
    }

    /// Saves every open outline and closes the editor; the messages of saving.
    pub fn close_outline_editor(&mut self) -> Result<Vec<String>, String> {
        let messages = self.save_outlines()?;
        let e = self
            .outline_editor
            .take()
            .ok_or("the outline editor is not open")?;
        let dir = self.outline_editing_dir();
        self.close_editing_project(&e.editing, &e.real, &dir)?;
        Ok(messages)
    }

    /// Check (MD-059) of the outline on the selected page.
    pub fn check_outline(&self) -> Result<Vec<String>, String> {
        let (page, _) = self.current_outline().ok_or("Open an outline first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut out = ol::check(&op::outline_of(doc, page)?);
        for (kind, n) in op::not_kept(doc, page) {
            out.push(format!("{n} × {kind} not kept in outlines"));
        }
        Ok(out)
    }

    /// Clean up (MD-059) of the outline on the selected page.
    pub fn clean_up_outline(&mut self) -> Result<(), String> {
        let (page, _) = self.current_outline().ok_or("Open an outline first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (changes, n) = op::clean_up(doc, page);
        let label = self.i18n.tr("Clean up outline").to_string();
        self.commit_on_page(page, label, changes)?;
        self.status = format!("{n} {}", self.i18n.tr("elements removed"));
        Ok(())
    }

    /// The tools of machine `key`'s default scheme (MD-058, MFG-008).
    fn nc_tools(&self, key: &str) -> Vec<seized_core::nc_machines::Tool> {
        use seized_core::machining::Scheme;
        let Some(kind) = MACHINES.into_iter().find(|k| k.key() == key) else {
            return Vec::new();
        };
        match self.machining_scheme(kind, "") {
            Ok(Scheme::PerforexBc(s) | Scheme::PerforexLc(s)) => s.tools,
            Ok(Scheme::Steinhauer(s)) => s.tools,
            _ => Vec::new(),
        }
    }

    /// The diameters machine `key` has as milling cutters, or as drills and thread cutters,
    /// ascending: the only ones offered (MD-058).
    pub fn nc_diameters(&self, key: &str, cutters: bool) -> Vec<f64> {
        let mut out: Vec<f64> = self
            .nc_tools(key)
            .iter()
            .filter(|t| (t.kind() == ToolKind::MillingCutter) == cutters)
            .map(|t| t.diameter)
            .collect();
        out.sort_by(f64::total_cmp);
        out.dedup();
        out
    }

    /// Inserts `item` at `at` on outline page `page`; a refused place leaves the tool
    /// waiting for another (MD-058).
    pub fn insert_outline_item(
        &mut self,
        page: ObjectId,
        at: Point,
        item: &OutlineItem,
    ) -> Result<(), String> {
        let label = self.i18n.tr(item.label()).to_string();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let header = op::header_of(doc, page).ok_or("Open an outline first")?;
        let back = at - header.offset;
        let mut next = None;
        let mut status = None;
        let changes = match item {
            OutlineItem::Origin => {
                let origin = doc
                    .children(page)
                    .find(|o| o.class == op::ORIGIN_CLASS)
                    .ok_or("The outline's origin is gone; undo its deletion")?;
                next = Some(Tool::Idle);
                vec![seized_core::graphics::set_shape(
                    origin.id,
                    Shape::Point { at },
                )]
            }
            OutlineItem::Point(kind) => {
                let p = op::next_point(doc, page, *kind, at, 0.0)?;
                status = Some(op::point_warning(doc, page, &p).unwrap_or_else(|| p.name()));
                let c = op::new_point(page, &p);
                if let (PointKind::GuideRailAligned, Change::Insert(o)) = (kind, &c) {
                    next = Some(outline_tool(OutlineItem::Direction(o.id, at)));
                }
                vec![c]
            }
            OutlineItem::Direction(id, from) => {
                if from.distance(at) < 1e-6 {
                    return Err("Pick the direction away from the point".into());
                }
                next = Some(outline_tool(OutlineItem::Point(
                    PointKind::GuideRailAligned,
                )));
                let d = (at - *from).angle();
                vec![Change::set(*id, op::DIRECTION_KEY, Value::Dec(d))]
            }
            OutlineItem::Record(r) => {
                let mut o = op::outline_of(doc, page)?;
                let start = back;
                ol::add_record(&mut o, NcRecord { start, ..r.clone() })?;
                next = Some(Tool::Idle);
                vec![
                    op::new_record(
                        page,
                        &NcRecord {
                            start: at,
                            ..r.clone()
                        },
                    ),
                    op::show_record(page, &r.machine),
                ]
            }
            OutlineItem::Drill(machine, d) => vec![op::new_drill(page, machine, at, *d)],
            OutlineItem::Fin(machine, w) => {
                ol::add_fin(&mut op::outline_of(doc, page)?, machine, back, *w)?;
                vec![op::new_fin(page, machine, at, *w)]
            }
        };
        self.commit_on_page(page, label, changes)?;
        if let Some(s) = status {
            self.status = s;
        }
        if let Some(t) = next {
            self.start_tool(t);
        }
        Ok(())
    }

    /// The dialog editing element `id` of an outline on a double-click.
    pub fn outline_element_dialog(&self, id: ObjectId) -> Option<Dialog> {
        let doc = &self.session()?.doc;
        let o = doc.get(id)?;
        let error = None;
        let d = if let Some(point) = op::point(o) {
            let all = op::points(doc, o.parent?);
            OutlineDialog::Point(Box::new(PointDialog {
                id,
                several: all.iter().filter(|(_, p)| p.kind == point.kind).count() > 1,
                point,
                display_tab: false,
                display: self.element_display(o, op::POINT_CLASS)?,
                error,
            }))
        } else if let Some(record) = op::record(o) {
            OutlineDialog::Record {
                target: Some(id),
                record,
                error,
            }
        } else {
            let (machine, size) = op::size_of(o)?;
            OutlineDialog::Size {
                target: Some(id),
                drill: o.class == op::DRILL_CLASS,
                machine,
                size,
                error,
            }
        };
        Some(Dialog::Outline(Box::new(d)))
    }

    /// The dialog of a new NC record (MD-058): the first machine without one.
    pub fn new_record_dialog(&self) -> Result<OutlineDialog, String> {
        let page = self.outline_page_of_kind(Kind::Nc, "NC records are for NC outlines")?;
        let there = op::machines(&self.session().ok_or("no project is open")?.doc, page);
        let machine = MACHINES
            .iter()
            .map(|k| k.key())
            .find(|k| !there.iter().any(|m| m == k))
            .ok_or("The outline has an NC record for every machine")?;
        Ok(OutlineDialog::Record {
            target: None,
            record: NcRecord {
                machine: machine.to_string(),
                description: String::new(),
                cutter: self
                    .nc_diameters(machine, true)
                    .first()
                    .copied()
                    .unwrap_or(0.0),
                approach: Approach::TangentialArc,
                start: Point::ORIGIN,
                drills: Vec::new(),
                fins: Vec::new(),
            },
            error: None,
        })
    }

    /// The Generate drill hole or Generate fin dialog for the record shown.
    pub fn new_size_dialog(&self, drill: bool) -> Result<OutlineDialog, String> {
        let page = self.outline_page_of_kind(Kind::Nc, "NC records are for NC outlines")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let machine = op::shown_record(doc, page).ok_or("Generate an NC record first")?;
        let size = if drill {
            *self
                .nc_diameters(&machine, false)
                .first()
                .ok_or_else(|| format!("{} has no drills", machine_label(&machine)))?
        } else {
            4.0
        };
        Ok(OutlineDialog::Size {
            target: None,
            drill,
            machine,
            size,
            error: None,
        })
    }

    /// Next or Previous record (MFG-006).
    pub fn show_neighbour_record(&mut self, forward: bool) -> Result<(), String> {
        let page = self.outline_page_of_kind(Kind::Nc, "NC records are for NC outlines")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let machine =
            op::neighbour_record(doc, page, forward).ok_or("The outline has no other NC record")?;
        // What is looked at is no step to undo.
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_permanent(vec![op::show_record(page, &machine)])
            .map_err(|e| e.to_string())?;
        self.status = machine_label(&machine).to_string();
        Ok(())
    }

    /// Generate drilling patterns/outlines (MFG-036): an outline file becomes an NC outline
    /// of `dir`, named after the file, with its record for `machine`, and opens; an item
    /// file a drilling pattern of the parts database with the file's name. The messages.
    pub fn import_nc_file(
        &mut self,
        path: &Path,
        machine: &str,
        dir: &Path,
    ) -> Result<Vec<String>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let program = seized_io::nc_import::parse(&text)?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("The file has no name")?;
        match seized_io::nc_import::import(&program, machine)? {
            seized_io::nc_import::Imported::Outline(o, refused) => {
                let to = outline_file::path_of(dir, name, Kind::Nc);
                outline_file::save(&to, &o, false)?;
                self.open_outlines(&[to])?;
                Ok(refused.into_iter().collect())
            }
            seized_io::nc_import::Imported::Holes(holes) => {
                let threads: Vec<f64> = self
                    .nc_tools(machine)
                    .iter()
                    .filter(|t| t.kind() == ToolKind::ThreadCutter)
                    .map(|t| t.diameter)
                    .collect();
                let g = seized_core::drilling_frame::of_holes(name, &holes, &threads);
                let db = self.parts_database()?;
                let changes =
                    seized_core::drilling_frame::pattern_changes(&db.session.doc, db.root, &g);
                db.session
                    .commit("Generate drilling patterns", changes)
                    .map_err(|e| e.to_string())?;
                self.status = format!(
                    "{} {name}: {} {}",
                    self.i18n.tr("Drilling pattern"),
                    holes.len(),
                    self.i18n.tr("holes read")
                );
                Ok(Vec::new())
            }
        }
    }

    /// Applies dialog `d` on OK.
    fn apply_outline_dialog(&mut self, d: &OutlineDialog) -> Result<(), String> {
        let label = self.i18n.tr(d.title()).to_string();
        match d {
            OutlineDialog::Open { chosen, .. } => self.open_outlines(chosen),
            OutlineDialog::New {
                kind,
                name,
                dir,
                description,
                ..
            } => self.new_outline(Path::new(dir.trim()), name, *kind, description),
            OutlineDialog::Copy {
                source, name, dir, ..
            } => {
                check_name(name.trim())?;
                let to = outline_file::copy(source, Path::new(dir.trim()), name)?;
                self.open_outlines(&[to])
            }
            OutlineDialog::Properties { page, header, .. } => {
                self.commit_on_page(*page, label, vec![op::set_header(*page, header)])
            }
            OutlineDialog::Import {
                file, machine, dir, ..
            } => {
                let messages =
                    self.import_nc_file(Path::new(file.trim()), machine, Path::new(dir.trim()))?;
                if let Some(m) = messages.into_iter().next() {
                    self.status = m;
                }
                Ok(())
            }
            OutlineDialog::Point(d) => self.apply_outline_point(d, label),
            OutlineDialog::Record { target, record, .. } => match target {
                None => {
                    let page =
                        self.outline_page_of_kind(Kind::Nc, "NC records are for NC outlines")?;
                    let doc = &self.session().ok_or("no project is open")?.doc;
                    if op::machines(doc, page).contains(&record.machine) {
                        return Err(format!(
                            "The outline already has an NC record for {}",
                            machine_label(&record.machine)
                        ));
                    }
                    self.start_tool(outline_tool(OutlineItem::Record(record.clone())));
                    Ok(())
                }
                Some(id) => {
                    let doc = &self.session().ok_or("no project is open")?.doc;
                    let o = doc.get(*id).ok_or("The NC record is gone")?;
                    let page = o.parent.ok_or("The NC record is gone")?;
                    let own = op::record(o).map(|r| r.machine);
                    if own.as_ref() != Some(&record.machine)
                        && op::machines(doc, page).contains(&record.machine)
                    {
                        return Err(format!(
                            "The outline already has an NC record for {}",
                            machine_label(&record.machine)
                        ));
                    }
                    let changes = op::set_record(doc, *id, record);
                    self.commit_on_page(page, label, changes)
                }
            },
            OutlineDialog::Size {
                target,
                drill,
                machine,
                size,
                ..
            } => {
                if *size <= 0.0 {
                    return Err("A fin needs a width".into());
                }
                match target {
                    None => {
                        let (m, s) = (machine.clone(), *size);
                        self.start_tool(outline_tool(if *drill {
                            OutlineItem::Drill(m, s)
                        } else {
                            OutlineItem::Fin(m, s)
                        }));
                        Ok(())
                    }
                    Some(id) => {
                        let doc = &self.session().ok_or("no project is open")?.doc;
                        let o = doc.get(*id).ok_or("The element is gone")?;
                        let page = o.parent.ok_or("The element is gone")?;
                        let changes = op::set_size(o, *size).into_iter().collect();
                        self.commit_on_page(page, label, changes)
                    }
                }
            }
        }
    }

    fn apply_outline_point(&mut self, d: &PointDialog, label: String) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(d.id).ok_or("The definition point is gone")?;
        let page = o.parent.ok_or("The definition point is gone")?;
        let p = &d.point;
        let taken = op::points(doc, page)
            .iter()
            .any(|(id, q)| *id != d.id && (q.kind, q.counter, q.sub) == (p.kind, p.counter, p.sub));
        if taken {
            return Err(format!("There is already a {}", p.name()));
        }
        let mut changes = vec![Change::set(
            d.id,
            op::COUNTER_KEY,
            Value::Int(p.counter.into()),
        )];
        if p.kind.paired() {
            changes.push(Change::set(
                d.id,
                op::SUBCOUNTER_KEY,
                Value::Int(p.sub.into()),
            ));
        }
        if let Some(a) = p.direction {
            changes.push(Change::set(d.id, op::DIRECTION_KEY, Value::Dec(a)));
        }
        changes.extend(d.display.changes(o));
        self.commit_on_page(page, label, changes)
    }
}

fn outline_tool(item: OutlineItem) -> Tool {
    Tool::FormElement(Box::new(FormItem::Outline(item)))
}

fn file_label(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn text_row(ui: &mut egui::Ui, i: &I18n, label: &str, v: &mut String) {
    let l = ui.label(i.tr(label));
    ui.text_edit_singleline(v).labelled_by(l.id);
    ui.end_row();
}

fn folder_row(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, label: &str, v: &mut String) {
    let l = ui.label(i.tr(label));
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(v).desired_width(300.0))
            .labelled_by(l.id);
        if ui
            .button("…")
            .accessible_name(format!("{} …", i.tr(label)))
            .clicked()
            && let Some(p) = state.picker.pick_folder(Path::new(v.trim()))
        {
            *v = p.display().to_string();
        }
    });
    ui.end_row();
}

fn machine_row(ui: &mut egui::Ui, i: &I18n, machine: &mut String) -> bool {
    let before = machine.clone();
    ui.label(i.tr("Machine"));
    egui::ComboBox::from_id_salt("outline_machine")
        .selected_text(i.tr(machine_label(machine)))
        .show_ui(ui, |ui| {
            for k in MACHINES {
                ui.selectable_value(machine, k.key().to_string(), i.tr(k.label()));
            }
        });
    ui.end_row();
    *machine != before
}

fn diameters_row(ui: &mut egui::Ui, i: &I18n, label: &str, all: &[f64], v: &mut f64) {
    ui.label(i.tr(label));
    egui::ComboBox::from_id_salt("outline_diameter")
        .selected_text(format!("Ø {v} mm"))
        .show_ui(ui, |ui| {
            for d in all {
                ui.selectable_value(v, *d, format!("Ø {d} mm"));
            }
        });
    ui.end_row();
}

/// The outline editor's dialogs; true when the dialog closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut OutlineDialog) -> bool {
    let mut ok = "OK";
    match d {
        OutlineDialog::Open { files, chosen, .. } => {
            ok = "Open";
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    if files.is_empty() {
                        ui.label(i.tr("The macros folder holds no outlines"));
                    }
                    for f in files.iter() {
                        let mut on = chosen.contains(f);
                        if ui.checkbox(&mut on, file_label(f)).changed() {
                            chosen.retain(|c| c != f);
                            if on {
                                chosen.push(f.clone());
                            }
                        }
                    }
                });
        }
        OutlineDialog::New {
            kind,
            name,
            dir,
            description,
            ..
        } => {
            egui::Grid::new("new_outline")
                .num_columns(2)
                .show(ui, |ui| {
                    // MD-054: fixed from here on.
                    ui.label(i.tr("Outline type"));
                    egui::ComboBox::from_id_salt("outline_kind")
                        .selected_text(i.tr(kind.label()))
                        .show_ui(ui, |ui| {
                            for k in [Kind::Extrusion, Kind::Nc, Kind::Form] {
                                ui.selectable_value(kind, k, i.tr(k.label()));
                            }
                        });
                    ui.end_row();
                    text_row(ui, i, "Name", name);
                    folder_row(state, ui, i, "Directory", dir);
                    text_row(ui, i, "Description", description);
                });
        }
        OutlineDialog::Copy {
            files,
            source,
            name,
            dir,
            ..
        } => {
            ok = "Copy";
            egui::Grid::new("copy_outline")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(i.tr("Outline"));
                    egui::ComboBox::from_id_salt("copy_outline_source")
                        .selected_text(file_label(source))
                        .show_ui(ui, |ui| {
                            for f in files.iter() {
                                ui.selectable_value(source, f.clone(), file_label(f));
                            }
                        });
                    ui.end_row();
                    text_row(ui, i, "Name", name);
                    folder_row(state, ui, i, "Directory", dir);
                });
        }
        OutlineDialog::Properties { file, header, .. } => {
            egui::Grid::new("outline_properties")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(i.tr("File"));
                    ui.label(file.display().to_string());
                    ui.end_row();
                    ui.label(i.tr("Outline type"));
                    ui.label(i.tr(header.kind.label()));
                    ui.end_row();
                    text_row(ui, i, "Description", &mut header.description);
                });
        }
        OutlineDialog::Import {
            file, machine, dir, ..
        } => {
            egui::Grid::new("import_nc").num_columns(2).show(ui, |ui| {
                let l = ui.label(i.tr("NC file"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(file).desired_width(300.0))
                        .labelled_by(l.id);
                    if ui
                        .button("…")
                        .accessible_name(format!("{} …", i.tr("NC file")))
                        .clicked()
                        && let Some(p) = state
                            .picker
                            .open_file_masks(Path::new(file.trim()), &["*.*".to_string()])
                    {
                        *file = p.display().to_string();
                    }
                });
                ui.end_row();
                machine_row(ui, i, machine);
                folder_row(state, ui, i, "Directory for outlines (NC data)", dir);
            });
        }
        OutlineDialog::Point(d) => point_ui(state, ui, i, d),
        OutlineDialog::Record { record, .. } => {
            egui::Grid::new("nc_record").num_columns(2).show(ui, |ui| {
                let changed = machine_row(ui, i, &mut record.machine);
                text_row(ui, i, "Description", &mut record.description);
                let cutters = state.nc_diameters(&record.machine, true);
                if changed {
                    record.cutter = cutters.first().copied().unwrap_or(0.0);
                }
                // MD-058: only some machines mill.
                if !cutters.is_empty() {
                    diameters_row(ui, i, "Milling cutter", &cutters, &mut record.cutter);
                }
                ui.label(i.tr("Approach process"));
                ui.vertical(|ui| {
                    let distance = match record.approach {
                        Approach::Straight(d) => Some(d),
                        Approach::TangentialArc => None,
                    };
                    if ui
                        .radio(distance.is_none(), i.tr("Tangential arc approach"))
                        .clicked()
                    {
                        record.approach = Approach::TangentialArc;
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .radio(distance.is_some(), i.tr("Vertical straight approach"))
                            .clicked()
                            && distance.is_none()
                        {
                            record.approach = Approach::Straight(5.0);
                        }
                        if let Approach::Straight(d) = &mut record.approach {
                            ui.label(i.tr("Distance"));
                            ui.add(egui::DragValue::new(d).range(0.0..=100.0).suffix(" mm"));
                        }
                    });
                });
                ui.end_row();
            });
        }
        OutlineDialog::Size {
            drill,
            machine,
            size,
            ..
        } => {
            egui::Grid::new("nc_size").num_columns(2).show(ui, |ui| {
                ui.label(i.tr("Machine"));
                ui.label(i.tr(machine_label(machine)));
                ui.end_row();
                if *drill {
                    let all = state.nc_diameters(machine, false);
                    diameters_row(ui, i, "Diameter", &all, size);
                } else {
                    let l = ui.label(i.tr("Fin width"));
                    ui.add(egui::DragValue::new(size).range(0.1..=50.0).suffix(" mm"))
                        .labelled_by(l.id);
                    ui.end_row();
                }
            });
        }
    }
    let error = match d {
        OutlineDialog::Open { error, .. }
        | OutlineDialog::New { error, .. }
        | OutlineDialog::Copy { error, .. }
        | OutlineDialog::Import { error, .. }
        | OutlineDialog::Record { error, .. }
        | OutlineDialog::Size { error, .. } => error.clone(),
        OutlineDialog::Point(d) => d.error.clone(),
        OutlineDialog::Properties { .. } => None,
    };
    crate::backstage::show_error(ui, &error);
    match crate::app::ok_cancel(ui, i, ok) {
        Some(true) => match state.apply_outline_dialog(d) {
            Ok(()) => true,
            Err(e) => {
                match d {
                    OutlineDialog::Open { error, .. }
                    | OutlineDialog::New { error, .. }
                    | OutlineDialog::Copy { error, .. }
                    | OutlineDialog::Import { error, .. }
                    | OutlineDialog::Record { error, .. }
                    | OutlineDialog::Size { error, .. } => *error = Some(e),
                    OutlineDialog::Point(d) => d.error = Some(e),
                    OutlineDialog::Properties { .. } => state.status = e,
                }
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The definition point's tabs (MD-055).
fn point_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PointDialog) {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.display_tab, false, i.tr("Data"));
        ui.selectable_value(&mut d.display_tab, true, i.tr("Display"));
    });
    ui.separator();
    if d.display_tab {
        let lang = state.lang.clone();
        let languages = state.translation_languages();
        let asked = crate::arrangement_ui::tab_ui(ui, i, &lang, &languages, &mut d.display, 0);
        if let Some(crate::arrangement_ui::Request::Save(name, default)) = asked
            && let Err(e) = state.save_named_arrangement(&mut d.display, &name, default)
        {
            d.error = Some(e);
        }
        return;
    }
    egui::Grid::new("outline_point")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("Definition point"));
            ui.label(i.tr(d.point.kind.label()));
            ui.end_row();
            let l = ui.label(i.tr("Counter"));
            ui.add(egui::DragValue::new(&mut d.point.counter).range(1..=9999))
                .labelled_by(l.id);
            ui.end_row();
            if d.point.kind.paired() {
                let l = ui.label(i.tr("Subcounter"));
                ui.add_enabled(
                    d.several,
                    egui::DragValue::new(&mut d.point.sub).range(1..=2),
                )
                .labelled_by(l.id);
                ui.end_row();
            }
            if let Some(a) = &mut d.point.direction {
                let l = ui.label(i.tr("Direction"));
                ui.add(egui::DragValue::new(a).range(-360.0..=360.0).suffix("°"))
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
}

fn show(s: &mut AppState, d: OutlineDialog) {
    s.dialog = Some(Dialog::Outline(Box::new(d)));
}

fn show_messages(s: &mut AppState, messages: Vec<String>) {
    if !messages.is_empty() {
        s.dialog = Some(Dialog::FormMessages(crate::form_editor::FormMessages {
            messages,
            error: None,
        }));
    }
}

/// The insert commands of the definition points (MD-055, the Logic group).
pub const POINT_ACTIONS: [(&str, &str, PointKind); 7] = [
    (
        "insert.outline_guide_rail",
        "Guide rail",
        PointKind::GuideRail,
    ),
    (
        "insert.outline_guide_rail_aligned",
        "Guide rail with alignment",
        PointKind::GuideRailAligned,
    ),
    (
        "insert.outline_mounting_surface",
        "Mounting surface",
        PointKind::MountingSurface,
    ),
    (
        "insert.outline_mounting_surface_nc",
        "Mounting surface NC",
        PointKind::MountingSurfaceNc,
    ),
    (
        "insert.outline_field_size",
        "Field size",
        PointKind::FieldSize,
    ),
    (
        "insert.outline_comb_front",
        "Wiring comb front",
        PointKind::WiringCombFront,
    ),
    (
        "insert.outline_comb_rear",
        "Wiring comb rear",
        PointKind::WiringCombRear,
    ),
];

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionError;
    let fail: fn(String) -> ActionError = ActionError::Failed;
    r.register(
        ActionDef::new(
            "master.outlines",
            "Open outline…",
            "Open extrusion outlines, NC outlines and copper forms of the macros folder",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            let files = s.outline_files();
            show(
                s,
                OutlineDialog::Open {
                    files,
                    chosen: Vec::new(),
                    error: None,
                },
            );
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "master.new_outline",
            "New outline…",
            "Create an outline of a type that stays and open it",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            let d = OutlineDialog::New {
                kind: Kind::Extrusion,
                name: String::new(),
                dir: s.macros_dir.display().to_string(),
                description: String::new(),
                error: None,
            };
            show(s, d);
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "master.copy_outline",
            "Copy outline…",
            "Copy an outline under a new name and open the copy",
        )
        .ui_only(),
        move |s: &mut AppState, _| {
            let files = s.outline_files();
            let source = files
                .first()
                .cloned()
                .ok_or_else(|| fail("The macros folder holds no outlines".into()))?;
            let d = OutlineDialog::Copy {
                files,
                source,
                name: String::new(),
                dir: s.macros_dir.display().to_string(),
                error: None,
            };
            show(s, d);
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "master.import_nc_file",
            "Generate drilling patterns/outlines…",
            "Read a Perforex/Secarex file as a user outline or a drilling pattern",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            let d = OutlineDialog::Import {
                file: String::new(),
                machine: MACHINES[0].key().to_string(),
                dir: s.macros_dir.display().to_string(),
                error: None,
            };
            show(s, d);
            Ok(())
        },
    );
    for id in [
        "master.outlines",
        "master.new_outline",
        "master.copy_outline",
        "master.import_nc_file",
    ] {
        r.enabled_when(id, AppState::has_project);
    }
    r.register(
        ActionDef::new(
            "master.outline_properties",
            "Outline properties…",
            "The file, type and description of the outline being edited",
        )
        .ui_only(),
        move |s: &mut AppState, _| {
            let (page, header) = s
                .current_outline()
                .ok_or_else(|| fail("Open an outline first".into()))?;
            let files = s.outline_editor.as_ref().map(|e| &e.files);
            let file = files.and_then(|f| f.get(&page)).cloned();
            show(
                s,
                OutlineDialog::Properties {
                    page,
                    file: file.unwrap_or_default(),
                    header,
                },
            );
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "master.save_outlines",
            "Save outlines",
            "Write the open outlines into their files",
        )
        .effect(Effect::External),
        move |s: &mut AppState, _| {
            let messages = s.save_outlines().map_err(fail)?;
            show_messages(s, messages);
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "master.close_outline_editor",
            "Close outline editor",
            "Save the open outlines, close them and return to the project",
        )
        .ui_only(),
        move |s: &mut AppState, _| {
            let messages = s.close_outline_editor().map_err(fail)?;
            show_messages(s, messages);
            Ok(())
        },
    );
    for id in ["master.save_outlines", "master.close_outline_editor"] {
        r.enabled_when(id, |s| s.outline_editor.is_some());
    }
    r.register(
        ActionDef::new(
            "master.check_outline",
            "Check outline",
            "Check that the outline is closed, without duplicates, illegal elements and nesting",
        )
        .effect(Effect::Read),
        move |s: &mut AppState, _| {
            let messages = s.check_outline().map_err(fail)?;
            if messages.is_empty() {
                s.status = s.i18n.tr("The outline is correct").to_string();
            }
            show_messages(s, messages);
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "master.clean_up_outline",
            "Clean up outline",
            "Remove what an outline must not have (splines, ellipses) and dissolve blocks",
        )
        .effect(Effect::Edit),
        move |s: &mut AppState, _| s.clean_up_outline().map_err(fail),
    );
    for id in [
        "master.outline_properties",
        "master.check_outline",
        "master.clean_up_outline",
    ] {
        r.enabled_when(id, |s| s.current_outline().is_some());
    }
    for (id, label, kind) in POINT_ACTIONS {
        r.register(
            ActionDef::new(id, label, "Place outline definition points of this kind").ui_only(),
            move |s: &mut AppState, _| {
                s.outline_page_of_kind(
                    Kind::Extrusion,
                    "Outline definition points are for extrusion outlines",
                )
                .map_err(fail)?;
                s.start_tool(outline_tool(OutlineItem::Point(kind)));
                Ok(())
            },
        );
        r.enabled_when(id, |s| {
            s.current_outline()
                .is_some_and(|(_, h)| h.kind == Kind::Extrusion)
        });
    }
    r.register(
        ActionDef::new(
            "edit.move_outline_origin",
            "Move outline origin",
            "Pick where the origin of the outline goes",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.start_tool(outline_tool(OutlineItem::Origin));
            Ok(())
        },
    );
    r.enabled_when("edit.move_outline_origin", |s| {
        s.current_outline().is_some()
    });
    r.register(
        ActionDef::new(
            "insert.nc_record",
            "Generate NC record…",
            "Generate a machine's milling program for the NC outline from a start point",
        )
        .ui_only(),
        move |s: &mut AppState, _| {
            let d = s.new_record_dialog().map_err(fail)?;
            show(s, d);
            Ok(())
        },
    );
    for (id, label, tip, drill) in [
        (
            "insert.nc_drill",
            "Generate drill hole…",
            "Add drill holes of the machine's diameters to the NC record shown",
            true,
        ),
        (
            "insert.nc_fin",
            "Generate fin…",
            "Add bridges left in the cut to the NC record shown",
            false,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, tip).ui_only(),
            move |s: &mut AppState, _| {
                let d = s.new_size_dialog(drill).map_err(fail)?;
                show(s, d);
                Ok(())
            },
        );
    }
    for (id, label, tip, forward) in [
        (
            "view.next_nc_record",
            "Next NC record",
            "Show the NC record of the next machine",
            true,
        ),
        (
            "view.previous_nc_record",
            "Previous NC record",
            "Show the NC record of the previous machine",
            false,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, tip).ui_only(),
            move |s: &mut AppState, _| s.show_neighbour_record(forward).map_err(fail),
        );
    }
    for id in [
        "insert.nc_record",
        "insert.nc_drill",
        "insert.nc_fin",
        "view.next_nc_record",
        "view.previous_nc_record",
    ] {
        r.enabled_when(id, |s| {
            s.current_outline().is_some_and(|(_, h)| h.kind == Kind::Nc)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::pt;

    fn drawn(s: &mut AppState, shape: Shape) -> ObjectId {
        let (page, _) = s.current_outline().unwrap();
        let (id, c) = seized_core::graphics::new_element(page, shape);
        s.commit_on_page(page, "Draw".into(), vec![c]).unwrap();
        id
    }

    fn click(s: &mut AppState, x: f64, y: f64) -> Result<(), String> {
        let (page, h) = s.current_outline().unwrap();
        let Tool::FormElement(item) = s.tools.active.clone() else {
            panic!("no tool waits for a click");
        };
        s.insert_form_item(page, pt(x, y) + h.offset, &item)
    }

    #[test]
    fn an_extrusion_outline_is_drawn_flipped_and_saved() {
        // MD-054…056, MD-059 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.macros_dir = tmp.path().join("macros");
        let dir = s.macros_dir.clone();
        let real = s.project.as_ref().unwrap().path.clone();
        assert!(s.new_outline(&dir, "", Kind::Extrusion, "").is_err());
        s.new_outline(&dir, "Profile", Kind::Extrusion, "35 mm")
            .unwrap();
        let (page, h) = s.current_outline().unwrap();
        let off = h.offset;
        let r = drawn(
            &mut s,
            Shape::Rectangle {
                corner: off,
                width: 100.0,
                height: 50.0,
                angle: 0.0,
            },
        );
        // MD-055 AC: counter-clockwise on an outer outline is warned at once.
        s.start_tool(outline_tool(OutlineItem::Point(PointKind::MountingSurface)));
        click(&mut s, 90.0, 50.0).unwrap();
        click(&mut s, 10.0, 50.0).unwrap();
        assert!(s.status.contains("counter-clockwise"), "{}", s.status);
        // A second click gives a guide rail its direction.
        s.start_tool(outline_tool(OutlineItem::Point(
            PointKind::GuideRailAligned,
        )));
        click(&mut s, 50.0, 0.0).unwrap();
        click(&mut s, 50.0, -20.0).unwrap();
        assert!(matches!(&s.tools.active, Tool::FormElement(_)), "goes on");
        let doc = &s.session().unwrap().doc;
        let points = op::points(doc, page);
        assert_eq!(points[2].1.direction, Some(-90.0));
        // MD-056 AC: flip with copy leaves the original and its mirror image.
        s.start_tool(Tool::Idle);
        s.element_selection.page = Some(page);
        s.element_selection.ids = [r].into_iter().collect();
        let axis = seized_geom::Transform::mirror(off, off + pt(0.0, 1.0));
        s.transform_elements(page, &axis, true).unwrap();
        let o = op::outline_of(&s.session().unwrap().doc, page).unwrap();
        assert_eq!(o.elements.len(), 2);
        assert!(s.check_outline().unwrap().len() == 1, "the warned pair");
        // MD-059 AC: Clean up removes a spline; the file is written on closing.
        drawn(
            &mut s,
            Shape::Spline {
                start: off,
                c1: off + pt(5.0, 5.0),
                c2: off + pt(9.0, 5.0),
                end: off + pt(20.0, 0.0),
            },
        );
        assert_eq!(s.check_outline().unwrap().len(), 2);
        s.clean_up_outline().unwrap();
        s.close_outline_editor().unwrap();
        assert_eq!(s.project.as_ref().unwrap().path, real);
        let files = outline_file::list(&dir);
        let o = outline_file::load(&files[0]).unwrap();
        assert_eq!((o.elements.len(), o.points.len()), (2, 3));
        assert_eq!(o.description, "35 mm");
        // Opened again it is the same outline.
        s.open_outlines(&files).unwrap();
        s.close_outline_editor().unwrap();
        assert_eq!(outline_file::load(&files[0]).unwrap(), o);
    }

    #[test]
    fn nc_records_take_their_machine_s_tools_and_refuse_corners() {
        // MD-058 AC, MFG-006 AC, MFG-036 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.macros_dir = tmp.path().join("macros");
        let nc = tmp.path().join("Slot.nc");
        std::fs::write(&nc, "G0 X50 Y0 D3\nG1 X100\nG1 Y50\nG1 X0\nG1 Y0\nG1 X50\n").unwrap();
        let dir = s.macros_dir.clone();
        s.import_nc_file(&nc, "perforex_bc", &dir).unwrap();
        let (page, _) = s.current_outline().unwrap();
        // The next record is for the next machine; the first one's is refused.
        let OutlineDialog::Record { record, .. } = s.new_record_dialog().unwrap() else {
            unreachable!()
        };
        assert_eq!(record.machine, "perforex_lc");
        let mut same = OutlineDialog::Record {
            target: None,
            record: NcRecord {
                machine: "perforex_bc".into(),
                ..record.clone()
            },
            error: None,
        };
        assert!(s.apply_outline_dialog(&same).is_err());
        if let OutlineDialog::Record { record, .. } = &mut same {
            record.machine = "steinhauer".into();
        }
        s.apply_outline_dialog(&same).unwrap();
        // MFG-006 AC: half a millimetre from a corner is refused, the tool stays.
        let e = click(&mut s, 0.5, 0.0).unwrap_err();
        assert!(e.contains("corner"), "{e}");
        assert!(matches!(&s.tools.active, Tool::FormElement(_)));
        click(&mut s, 50.0, 0.0).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(op::shown_record(doc, page).as_deref(), Some("steinhauer"));
        // Only the machine's own diameters are offered.
        let OutlineDialog::Size { size, .. } = s.new_size_dialog(true).unwrap() else {
            unreachable!()
        };
        assert!(s.nc_diameters("steinhauer", false).contains(&size));
        s.start_tool(outline_tool(OutlineItem::Drill("steinhauer".into(), size)));
        click(&mut s, 10.0, 10.0).unwrap();
        s.start_tool(outline_tool(OutlineItem::Fin("steinhauer".into(), 4.0)));
        assert!(click(&mut s, 30.0, 30.0).is_err(), "not on the outline");
        click(&mut s, 100.0, 25.0).unwrap();
        s.show_neighbour_record(true).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(op::shown_record(doc, page).as_deref(), Some("perforex_bc"));
        s.close_outline_editor().unwrap();
        let o = outline_file::load(&outline_file::list(&dir)[0]).unwrap();
        assert_eq!(o.records.len(), 2);
        assert_eq!((o.records[1].drills.len(), o.records[1].fins.len()), (1, 1));
    }
}
