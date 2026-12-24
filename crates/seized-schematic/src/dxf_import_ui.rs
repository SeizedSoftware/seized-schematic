//! DXF/DWG import (T2.26; spec PAGE-029, PAGE-030, PAGE-031, PAGE-034; ADR-0017): drawings
//! become new graphics pages, or one is placed on an open page with the mouse. The scheme's
//! maps are read backwards (CAD layer, colour and line type to internal ones); scaling and
//! position come from the formatting options or the scheme's fixed values, and very large
//! drawings may keep 1:1 and set the page scale instead.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::command::Change;
use seized_core::format::{Choice, Fill};
use seized_core::groups;
use seized_core::identifier::Block;
use seized_core::layers::{self, Layers};
use seized_core::object::{Object, ObjectId};
use seized_core::page::{self, PageRef};
use seized_core::value::{Lang, MlText, Value};
use seized_core::{PageType, graphics, text};
use seized_geom::{Point, Shape};
use seized_io::dxf::{self, Drawn, Imported, Maps};

use crate::dxf_ui::{CONVERTER_SETTING, DxfScheme, ImportOptions, Limits, oda_convert};
use crate::i18n::I18n;
use crate::state::AppState;
use crate::tools::{Align, Tool};

/// How the drawing is scaled (PAGE-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scaling {
    /// Shrunk to the sheet when it is larger, else 1:1.
    Automatic,
    Manual,
    /// Always 1:1.
    None,
}

/// Where the drawing's lower left lands (PAGE-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    /// Centred on the sheet.
    Center,
    /// At the sheet's origin.
    BottomLeft,
    Manual,
}

/// The formatting options (PAGE-031): scaling, position and drawing limits.
#[derive(Debug, Clone, PartialEq)]
pub struct Formatting {
    pub scaling: Scaling,
    pub position: Position,
    /// Horizontal and vertical factor (Manual).
    pub factor: (f64, f64),
    /// The lower left in mm (Manual).
    pub at: Point,
    /// One factor for both axes.
    pub keep_aspect: bool,
    /// Where the drawing's limits come from.
    pub limits: Limits,
}

impl Formatting {
    /// The scheme's choice (PAGE-034): the dialog starts automatic and centred; without the
    /// dialog the fixed factors and position apply.
    pub fn of(o: &ImportOptions) -> Formatting {
        let (scaling, position) = if o.scaling_dialog {
            (Scaling::Automatic, Position::Center)
        } else {
            (Scaling::Manual, Position::Manual)
        };
        Formatting {
            scaling,
            position,
            factor: o.factor,
            at: Point::new(o.position.0, o.position.1),
            keep_aspect: (o.factor.0 - o.factor.1).abs() < 1e-12,
            limits: o.limits,
        }
    }

    /// The drawing's limits (lower left, upper right).
    pub fn limits(&self, d: &Imported) -> Option<(Point, Point)> {
        self.limits.of(d)
    }

    /// The factors applied to limits `(lo, hi)` on a sheet of `sheet` mm.
    pub fn factors(&self, (lo, hi): (Point, Point), sheet: (f64, f64)) -> (f64, f64) {
        match self.scaling {
            Scaling::None => (1.0, 1.0),
            Scaling::Manual if self.keep_aspect => (self.factor.0, self.factor.0),
            Scaling::Manual => self.factor,
            Scaling::Automatic => {
                let (w, h) = (hi.x - lo.x, hi.y - lo.y);
                let fit = [(w, sheet.0), (h, sheet.1)]
                    .into_iter()
                    .filter(|(d, _)| *d > 1e-9)
                    .map(|(d, s)| s / d)
                    .fold(1.0, f64::min);
                (fit, fit)
            }
        }
    }

    /// Factors and offset placing limits `(lo, hi)` on a sheet of `sheet` mm: a point `p`
    /// lands at `p * factor + offset`.
    pub fn placement(&self, limits: (Point, Point), sheet: (f64, f64)) -> ((f64, f64), Point) {
        let (lo, hi) = limits;
        let f = self.factors(limits, sheet);
        let size = ((hi.x - lo.x) * f.0, (hi.y - lo.y) * f.1);
        let target = match self.position {
            Position::Center => Point::new((sheet.0 - size.0) / 2.0, (sheet.1 - size.1) / 2.0),
            Position::BottomLeft => Point::ORIGIN,
            Position::Manual => self.at,
        };
        (f, Point::new(target.x - lo.x * f.0, target.y - lo.y * f.1))
    }

    /// The width and height the drawing gets.
    pub fn size(&self, limits: (Point, Point), sheet: (f64, f64)) -> (f64, f64) {
        let (lo, hi) = limits;
        let f = self.factors(limits, sheet);
        ((hi.x - lo.x) * f.0, (hi.y - lo.y) * f.1)
    }
}

/// The page scale 1:n holding limits `(lo, hi)` at 1:1 in a plot frame of `frame` mm
/// (PAGE-034, adapt page scale): 1, else the next of 2, 5, 10, 20, 50, ...
pub fn adapted_scale((lo, hi): (Point, Point), frame: (f64, f64)) -> f64 {
    let need = ((hi.x - lo.x) / frame.0).max((hi.y - lo.y) / frame.1);
    if need <= 1.0 + 1e-9 {
        return 1.0;
    }
    let mut decade = 1.0;
    loop {
        for step in [1.0, 2.0, 5.0] {
            let n = step * decade;
            if n + 1e-9 >= need {
                return n;
            }
        }
        decade *= 10.0;
    }
}

/// Files in page order (PAGE-029): numerically by the first number in their names (names
/// without one after them, alphanumerically), or alphanumerically.
pub fn sort_files(files: &mut [PathBuf], numeric: bool) {
    let name = |p: &PathBuf| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let number = |p: &PathBuf| -> Option<u64> {
        let n = name(p);
        let digits: String = n
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    };
    if numeric {
        files.sort_by(|a, b| {
            match (number(a), number(b)) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| name(a).cmp(&name(b)))
        });
    } else {
        files.sort_by_key(name);
    }
}

/// One drawing to import, with the page it becomes.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub file: PathBuf,
    pub imported: Imported,
    /// The page's identifiers (new pages), at first the selected page's.
    pub structure: Vec<(Block, String)>,
    /// The page name (new pages).
    pub page: String,
    /// An existing page of that name is replaced.
    pub overwrite: bool,
}

/// What the import makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// New graphics pages (PAGE-029).
    Pages,
    /// The drawing follows the cursor until placed on an open page (PAGE-030).
    Insert,
}

/// The import dialog (PAGE-029, PAGE-030) with the formatting options (PAGE-031).
#[derive(Debug, Clone, PartialEq)]
pub struct DxfImportDialog {
    pub target: Target,
    pub scheme: String,
    pub values: DxfScheme,
    pub drawings: Vec<Drawing>,
    /// The row and block an identifier is being picked for (PDAT-013 picker).
    pub picking: Option<(usize, Block)>,
    pub format: Formatting,
    /// The sheet (mm) the formatting refers to: the new page's frame or the open page's.
    pub sheet: (f64, f64),
    pub error: Option<String>,
}

impl DxfImportDialog {
    /// Page names from the scheme's start page and increment, in its order.
    pub fn renumber(&mut self) {
        let mut files: Vec<PathBuf> = self.drawings.iter().map(|d| d.file.clone()).collect();
        sort_files(&mut files, self.values.import.numeric);
        let o = &self.values.import;
        let mut drawings = std::mem::take(&mut self.drawings);
        for (k, f) in files.iter().enumerate() {
            let at = drawings
                .iter()
                .position(|d| &d.file == f)
                .expect("same files");
            let mut d = drawings.swap_remove(at);
            d.page = (o.start_page + k as i64 * o.increment).to_string();
            self.drawings.push(d);
        }
    }
}

/// Reads a DXF, or a DWG through the converter (ADR-0017).
pub(crate) fn read_drawing(file: &Path, converter: &str, i: &I18n) -> Result<Imported, String> {
    let bytes = dxf_bytes(file, converter, i)?;
    dxf::import(&bytes).map_err(|e| format!("{}: {e}", file.display()))
}

/// What a DXF holds, or the DXF the converter makes of a DWG.
pub(crate) fn dxf_bytes(file: &Path, converter: &str, i: &I18n) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let dwg = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dwg"));
    if dwg {
        if converter.trim().is_empty() {
            return Err(i
                .tr("DWG needs a converter: set it in the settings (Interfaces)")
                .to_string());
        }
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default();
        oda_convert(converter, &name, &bytes, "DXF", "R2018")
    } else {
        Ok(bytes)
    }
}

/// The internal layer of every CAD layer the elements use, with the changes that create the
/// missing ones (PAGE-035 read backwards): the scheme's mapping, else a layer of that name,
/// else a new layer of that name with the CAD colour. Elements on frozen or hidden CAD
/// layers are skipped with `ignore_hidden`; else a new layer for them is hidden and locked.
fn layer_ids(
    layers: &Layers,
    project: ObjectId,
    maps: &Maps,
    drawings: &[&Imported],
    ignore_hidden: bool,
) -> (BTreeMap<String, i64>, Vec<Change>) {
    let template = layers
        .get(layers::GRAPHICS)
        .expect("the graphics layer is standard")
        .clone();
    let mut ids = BTreeMap::new();
    let mut changes = Vec::new();
    let mut next = layers.next_user_id();
    for d in drawings {
        for e in &d.elements {
            let cad = d.layers.iter().find(|l| l.name == e.layer);
            if ids.contains_key(&e.layer) || (ignore_hidden && cad.is_some_and(|l| !l.on)) {
                continue;
            }
            let internal = maps.internal_layer(&e.layer).unwrap_or(&e.layer);
            if let Some(l) = layers.by_name(internal) {
                ids.insert(e.layer.clone(), l.id);
                continue;
            }
            let name: String = e
                .layer
                .chars()
                .map(|c| {
                    if c.is_control() || layers::FORBIDDEN.contains(c) {
                        '_'
                    } else {
                        c
                    }
                })
                .take(255)
                .collect();
            let (_, mut made) = layers::create(layers, project, &template);
            for c in &mut made {
                let Change::Insert(o) = c else { continue };
                o.props.insert_raw(layers::ID_KEY, 0, Value::Int(next));
                o.props
                    .insert_raw(layers::NAME_KEY, 0, Value::Text(name.clone()));
                if let Some(l) = cad {
                    o.props.insert_raw(
                        seized_core::format::COLOR_KEY,
                        0,
                        Value::Int(i64::from(maps.internal_color(l.color))),
                    );
                    if !l.on {
                        o.props
                            .insert_raw(layers::VISIBLE_KEY, 0, Value::Bool(false));
                        o.props.insert_raw(layers::LOCKED_KEY, 0, Value::Bool(true));
                    }
                }
            }
            changes.extend(made);
            ids.insert(e.layer.clone(), next);
            next += 1;
        }
    }
    (ids, changes)
}

/// The name of `file` without its folder and ending.
fn stem(file: &std::path::Path) -> String {
    file.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The objects of `elements` on `page` (their layers in `ids`).
pub(crate) fn objects(
    page: ObjectId,
    elements: &[dxf::Element],
    ids: &BTreeMap<String, i64>,
    maps: &Maps,
) -> Vec<Object> {
    elements
        .iter()
        .filter_map(|e| {
            let (_, change) = match &e.drawn {
                Drawn::Shape(s) => graphics::new_element(page, s.clone()),
                Drawn::Fill(p) => graphics::new_element(page, Shape::polyline(p.clone(), true)),
                Drawn::Text {
                    value,
                    at,
                    height,
                    angle,
                    alignment,
                } => text::new_text(
                    page,
                    *at,
                    [
                        (
                            text::CONTENT_KEY,
                            // CAD texts are not translated: language-neutral.
                            Value::MlText(MlText::single(Lang::new(""), value.clone())),
                        ),
                        (text::SIZE_KEY, Value::Coord(*height)),
                        (text::ANGLE_KEY, Value::Dec(*angle)),
                        (text::ALIGNMENT_KEY, Value::Int(*alignment)),
                    ],
                ),
            };
            let Change::Insert(mut o) = change else {
                return None;
            };
            let mut set = |k: &'static str, v: Value| o.props.insert_raw(k, 0, v);
            if let Some(id) = ids.get(&e.layer) {
                set(layers::LAYER_KEY, Value::Int(*id));
            }
            if let Some(c) = e.color {
                set(
                    seized_core::format::COLOR_KEY,
                    Value::Int(i64::from(maps.internal_color(c))),
                );
            }
            if !matches!(e.drawn, Drawn::Text { .. }) {
                if let Some(t) = maps.internal_line_type(&e.line_type) {
                    set(seized_core::format::LINE_TYPE_KEY, Value::Int(t.code()));
                }
                if let Some(w) = e.weight {
                    set(graphics::LINE_THICKNESS_KEY, Value::Coord(w));
                }
            }
            if matches!(e.drawn, Drawn::Fill(_)) {
                set(
                    seized_core::format::FILL_KEY,
                    Value::Int(Fill::Solid.code()),
                );
            }
            Some(o)
        })
        .collect()
}

impl AppState {
    /// The page the drawing is inserted on: the selected page if it is open, else the first
    /// open page.
    fn insert_page(&self) -> Option<ObjectId> {
        let open = self.open_pages();
        self.selected_page
            .filter(|p| open.contains(p))
            .or_else(|| open.first().copied())
    }

    /// Asks for DXF/DWG files (PAGE-029) or one file (PAGE-030), then the import dialog.
    pub fn ask_import_dxf(&mut self, target: Target) -> Result<(), String> {
        let scheme = seized_core::scheme::DEFAULT_SCHEME.to_string();
        let values = self
            .dxf_schemes
            .get(&scheme)
            .map(|s| DxfScheme::from_values(&s.values))
            .unwrap_or_default();
        let dir = values.import.dir.trim();
        let start = if dir.is_empty() {
            self.projects_dir.clone()
        } else {
            PathBuf::from(
                self.project_path_vars()
                    .expand(dir)
                    .unwrap_or_else(|_| dir.to_string()),
            )
        };
        let kind = crate::picker::FileKind::Cad;
        let files = match target {
            Target::Pages => self.picker.open_files(&start, kind),
            Target::Insert => self.picker.open_file(&start, kind).into_iter().collect(),
        };
        if files.is_empty() {
            return Ok(());
        }
        let d = self.dxf_import_dialog(scheme, values, files, target)?;
        self.dialog = Some(crate::state::Dialog::ImportDxf(Box::new(d)));
        Ok(())
    }

    /// The import dialog for `files`, read and numbered.
    pub fn dxf_import_dialog(
        &self,
        scheme: String,
        values: DxfScheme,
        files: Vec<PathBuf>,
        target: Target,
    ) -> Result<DxfImportDialog, String> {
        let converter = self.settings.text(CONVERTER_SETTING);
        let selected = self
            .selected_page
            .and_then(|id| self.session()?.doc.get(id));
        let structure = self.structure_of(selected);
        let drawings = files
            .into_iter()
            .map(|file| {
                Ok(Drawing {
                    imported: read_drawing(&file, &converter, &self.i18n)?,
                    file,
                    structure: structure.clone(),
                    page: String::new(),
                    overwrite: false,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let sheet = match target {
            Target::Insert => {
                let page = self.insert_page().ok_or("no page is open")?;
                self.session()
                    .and_then(|s| Some(PageRef(s.doc.get(page)?).sheet_mm(&s.doc)))
                    .ok_or("no page is open")?
            }
            // The plot frame new pages get.
            Target::Pages => {
                let name = self.settings.text("project.page.plot_frame");
                let doc = &self.session().ok_or("no project is open")?.doc;
                seized_core::plot_frame::named(doc, &name).size_mm
            }
        };
        let mut d = DxfImportDialog {
            target,
            scheme,
            format: Formatting::of(&values.import),
            values,
            drawings,
            picking: None,
            sheet,
            error: None,
        };
        d.renumber();
        Ok(d)
    }

    /// The drawings' elements with the scheme's layers, frozen and hidden ones left out
    /// unless the scheme keeps them; creates the missing layers as one step.
    fn cad_layers(&mut self, d: &DxfImportDialog) -> Result<BTreeMap<String, i64>, String> {
        let p = self.project.as_mut().ok_or("no project is open")?;
        let layers = Layers::of(&p.session.doc);
        let drawings: Vec<&Imported> = d.drawings.iter().map(|d| &d.imported).collect();
        let (ids, changes) = layer_ids(
            &layers,
            p.root,
            &d.values.maps,
            &drawings,
            d.values.import.ignore_hidden,
        );
        if !changes.is_empty() {
            p.session
                .commit("Import layers", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(ids)
    }

    /// The drawing's elements as they are placed: hidden layers dropped if the scheme says
    /// so, scaled and moved by `factor` and `offset`.
    fn placed(
        d: &DxfImportDialog,
        imported: &Imported,
        factor: (f64, f64),
        offset: Point,
    ) -> Vec<dxf::Element> {
        let hidden: BTreeSet<&str> = imported
            .layers
            .iter()
            .filter(|l| !l.on)
            .map(|l| l.name.as_str())
            .collect();
        imported
            .transformed(factor, offset)
            .into_iter()
            .filter(|e| !(d.values.import.ignore_hidden && hidden.contains(e.layer.as_str())))
            .collect()
    }

    /// Inserts drawing `file` into `page` without the dialog (AUTO-030): its coordinates
    /// times `scale` plus `offset` (mm), through import scheme `scheme`. Returns the
    /// elements placed.
    pub fn insert_dxf_at(
        &mut self,
        file: &std::path::Path,
        scheme: &str,
        page: ObjectId,
        scale: (f64, f64),
        offset: Point,
    ) -> Result<usize, String> {
        let values = self
            .dxf_schemes
            .get(scheme)
            .map(|s| DxfScheme::from_values(&s.values))
            .ok_or_else(|| format!("There is no DXF/DWG scheme '{scheme}'"))?;
        self.open_page(page);
        let d = self.dxf_import_dialog(
            scheme.to_string(),
            values,
            vec![file.to_path_buf()],
            Target::Insert,
        )?;
        let dr = d.drawings.first().ok_or("no drawing")?;
        let elements = Self::placed(&d, &dr.imported, scale, offset);
        let ids = self.cad_layers(&d)?;
        let mut objects = objects(ObjectId::new(), &elements, &ids, &d.values.maps);
        if objects.is_empty() {
            return Err("the drawing is empty".into());
        }
        let n = objects.len();
        if self.board_of_page(page).is_some() {
            groups::block_of(&mut objects, &stem(file));
        }
        self.inserting = Some(crate::macro_ui::Insertion::drawing(objects));
        self.unattended(|s| s.place_clipboard(page, Point::new(0.0, 0.0)))?;
        Ok(n)
    }

    /// Imports the dialog's drawings as new graphics pages (PAGE-029); returns them.
    pub fn import_dxf_pages(&mut self, d: &DxfImportDialog) -> Result<Vec<ObjectId>, String> {
        // Every name is checked before anything changes.
        let mut replaced = Vec::new();
        {
            let s = self.session().ok_or("no project is open")?;
            let mut seen = BTreeSet::new();
            for dr in &d.drawings {
                let full = page::full_name_for(&dr.page, &dr.structure, &self.page_structure)
                    .map_err(|e| e.to_string())?;
                if !seen.insert(full.clone()) {
                    return Err(format!(
                        "{} {full}",
                        self.i18n.tr("Two drawings become page")
                    ));
                }
                match page::find_by_full_name(&s.doc, &full, None, &self.page_structure) {
                    Some(id) if dr.overwrite => replaced.push(id),
                    Some(_) => {
                        return Err(format!(
                            "{full}: {}",
                            self.i18n
                                .tr("the page exists; tick Overwrite to replace it")
                        ));
                    }
                    None => {}
                }
            }
        }
        if !replaced.is_empty() {
            self.delete_pages(&replaced)?;
        }
        let ids = self.cad_layers(d)?;
        let label = self.i18n.tr("Import drawing").to_string();
        let mut pages = Vec::new();
        for dr in &d.drawings {
            let description = stem(&dr.file);
            let page = self.create_page_with(
                &dr.page,
                PageType::Graphics,
                &description,
                &dr.structure,
                None,
            )?;
            let frame = self
                .session()
                .and_then(|s| Some(seized_core::plot_frame::of(&s.doc, s.doc.get(page)?).size_mm))
                .ok_or("the page was not created")?;
            let mut changes = Vec::new();
            let (factor, offset) = match d.format.limits(&dr.imported) {
                // PAGE-034: 1:1, centred, the page scale set to hold it.
                Some(limits) if d.values.import.adapt_page_scale => {
                    let n = adapted_scale(limits, frame);
                    if n != 1.0 {
                        changes.push(Change::SetProp {
                            id: page,
                            key: "scale".into(),
                            slot: 0,
                            value: Some(Value::Dec(n)),
                        });
                    }
                    let center = Formatting {
                        scaling: Scaling::None,
                        position: Position::Center,
                        ..d.format.clone()
                    };
                    center.placement(limits, seized_core::coords::sheet_mm(frame, n))
                }
                Some(limits) => d.format.placement(limits, frame),
                None => ((1.0, 1.0), Point::ORIGIN),
            };
            let elements = Self::placed(d, &dr.imported, factor, offset);
            changes.extend(
                objects(page, &elements, &ids, &d.values.maps)
                    .into_iter()
                    .map(Change::Insert),
            );
            self.commit_on_page(page, label.clone(), changes)?;
            pages.push(page);
        }
        self.status = format!("{} {}", pages.len(), self.i18n.tr("page(s) imported"));
        Ok(pages)
    }

    /// The drawing follows the cursor until a point on an open page is picked (PAGE-030).
    pub fn insert_dxf(&mut self, d: &DxfImportDialog) -> Result<(), String> {
        let dr = d.drawings.first().ok_or("no drawing")?;
        let limits = d
            .format
            .limits(&dr.imported)
            .ok_or("the drawing is empty")?;
        let (factor, offset) = d.format.placement(limits, d.sheet);
        let elements = Self::placed(d, &dr.imported, factor, offset);
        let ids = self.cad_layers(d)?;
        // The page is set when the copies are placed.
        let mut objects = objects(ObjectId::new(), &elements, &ids, &d.values.maps);
        if objects.is_empty() {
            return Err("the drawing is empty".into());
        }
        // HDOC-036: on a harness drawing the file is one free symbol of its name.
        if self
            .selected_page
            .and_then(|p| self.board_of_page(p))
            .is_some()
        {
            groups::block_of(&mut objects, &stem(&dr.file));
        }
        let anchor = Point::new(
            limits.0.x * factor.0 + offset.x,
            limits.0.y * factor.1 + offset.y,
        );
        self.inserting = Some(crate::macro_ui::Insertion::drawing(objects));
        self.start_tool(Tool::Place {
            anchor,
            align: Align::Free,
        });
        Ok(())
    }
}

/// The dialog; true when it closes.
pub fn dxf_import_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DxfImportDialog,
) -> bool {
    egui::Grid::new("dxf_import").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Scheme"));
        let before = d.scheme.clone();
        egui::ComboBox::from_id_salt("dxf_import_scheme")
            .selected_text(&d.scheme)
            .show_ui(ui, |ui| {
                for n in state.dxf_schemes.names() {
                    ui.selectable_value(&mut d.scheme, n.to_string(), n);
                }
            })
            .response
            .labelled_by(l.id);
        if d.scheme != before {
            d.values = state
                .dxf_schemes
                .get(&d.scheme)
                .map(|s| DxfScheme::from_values(&s.values))
                .unwrap_or_default();
            d.format = Formatting::of(&d.values.import);
            d.renumber();
        }
        ui.end_row();
    });
    if d.target == Target::Pages {
        // An identifier picked for a row (PDAT-013) goes into it.
        if let Some((row, block)) = d.picking
            && let Some((b, value)) = state.picked_identifier.take()
        {
            if b == block
                && let Some((_, v)) = d
                    .drawings
                    .get_mut(row)
                    .and_then(|dr| dr.structure.iter_mut().find(|(x, _)| *x == b))
            {
                *v = value;
            }
            d.picking = None;
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(i.tr("Assign pages"));
            if ui
                .button(i.tr("Number"))
                .on_hover_text(i.tr("Name the pages from the start page by the increment"))
                .clicked()
            {
                d.renumber();
            }
        });
        let syntax = state.page_structure.syntax.clone();
        let blocks: Vec<Block> = d
            .drawings
            .first()
            .map(|dr| dr.structure.iter().map(|(b, _)| *b).collect())
            .unwrap_or_default();
        egui::Grid::new("dxf_import_pages")
            .num_columns(3 + blocks.len())
            .striped(true)
            .show(ui, |ui| {
                ui.strong(i.tr("Source"));
                for b in &blocks {
                    ui.strong(format!("{} ({})", i.tr(b.label()), syntax.sign(*b)))
                        .on_hover_text(i.tr(b.label()));
                }
                ui.strong(i.tr("Page"));
                ui.strong(i.tr("Overwrite"));
                ui.end_row();
                for (k, dr) in d.drawings.iter_mut().enumerate() {
                    let name = dr
                        .file
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let l = ui.label(&name);
                    // PAGE-029: identifier pickers per row.
                    for (block, value) in dr.structure.iter_mut() {
                        ui.push_id((k, block.key()), |ui| {
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(value).desired_width(56.0))
                                    .labelled_by(l.id);
                                if ui
                                    .small_button("…")
                                    .on_hover_text(i.tr("Select an identifier of this project"))
                                    .clicked()
                                {
                                    d.picking = Some((k, *block));
                                    state.identifier_picker =
                                        Some(crate::filter_ui::IdentifierPicker::new(*block));
                                }
                            });
                        });
                    }
                    ui.push_id(k, |ui| {
                        ui.text_edit_singleline(&mut dr.page).labelled_by(l.id);
                    });
                    ui.push_id(("ow", k), |ui| {
                        let shown = format!("{} {}", i.tr("Overwrite"), dr.page);
                        ui.add(egui::Checkbox::without_text(&mut dr.overwrite))
                            .widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::CheckBox,
                                    true,
                                    dr.overwrite,
                                    &shown,
                                )
                            });
                    });
                    ui.end_row();
                }
            });
    }
    if d.values.import.scaling_dialog {
        ui.separator();
        formatting_ui(ui, i, d);
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let result = match d.target {
                Target::Pages => state.import_dxf_pages(d).map(drop),
                Target::Insert => state.insert_dxf(d),
            };
            match result {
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

/// The formatting options (PAGE-031) for the first drawing.
fn formatting_ui(ui: &mut egui::Ui, i: &I18n, d: &mut DxfImportDialog) {
    let limits = d
        .drawings
        .first()
        .and_then(|dr| d.format.limits(&dr.imported));
    let f = &mut d.format;
    ui.horizontal(|ui| {
        ui.label(i.tr("Scaling"));
        ui.radio_value(&mut f.scaling, Scaling::Automatic, i.tr("Automatic"));
        ui.radio_value(&mut f.scaling, Scaling::Manual, i.tr("Manual"));
        ui.radio_value(&mut f.scaling, Scaling::None, i.tr("None"));
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Position"));
        ui.radio_value(&mut f.position, Position::Center, i.tr("Center"));
        ui.radio_value(&mut f.position, Position::BottomLeft, i.tr("Bottom left"));
        ui.radio_value(&mut f.position, Position::Manual, i.tr("Manual"));
    });
    let manual = f.scaling == Scaling::Manual;
    egui::Grid::new("dxf_import_format")
        .num_columns(3)
        .show(ui, |ui| {
            ui.label("");
            ui.label(i.tr("Horizontal"));
            ui.label(i.tr("Vertical"));
            ui.end_row();
            // The factors in force (automatic and none show theirs).
            let shown = limits.map_or(f.factor, |l| f.factors(l, d.sheet));
            let l = ui.label(i.tr("Scaling"));
            let mut x = shown.0;
            let mut y = shown.1;
            let rx = ui.add_enabled(
                manual,
                egui::DragValue::new(&mut x)
                    .speed(0.01)
                    .range(0.0001..=10000.0),
            );
            let ry = ui.add_enabled(
                manual && !f.keep_aspect,
                egui::DragValue::new(&mut y)
                    .speed(0.01)
                    .range(0.0001..=10000.0),
            );
            rx.labelled_by(l.id);
            ry.labelled_by(l.id);
            if manual {
                f.factor = (x, if f.keep_aspect { x } else { y });
            }
            ui.end_row();
            let l = ui.label(i.tr("Position"));
            let at_manual = f.position == Position::Manual;
            ui.add_enabled(at_manual, egui::DragValue::new(&mut f.at.x).suffix(" mm"))
                .labelled_by(l.id);
            ui.add_enabled(at_manual, egui::DragValue::new(&mut f.at.y).suffix(" mm"))
                .labelled_by(l.id);
            ui.end_row();
            if let Some(limits) = limits {
                // PAGE-031: the resulting size; typing it sets the factors.
                let (lo, hi) = limits;
                let (w0, h0) = (hi.x - lo.x, hi.y - lo.y);
                let (mut w, mut h) = f.size(limits, d.sheet);
                let l = ui.label(i.tr("Width / height"));
                let rw = ui
                    .add_enabled(manual, egui::DragValue::new(&mut w).suffix(" mm"))
                    .labelled_by(l.id);
                let rh = ui
                    .add_enabled(manual, egui::DragValue::new(&mut h).suffix(" mm"))
                    .labelled_by(l.id);
                if manual && rw.changed() && w0 > 1e-9 {
                    f.factor.0 = w / w0;
                    if f.keep_aspect {
                        f.factor.1 = f.factor.0;
                    }
                }
                if manual && rh.changed() && h0 > 1e-9 {
                    f.factor.1 = h / h0;
                    if f.keep_aspect {
                        f.factor.0 = f.factor.1;
                    }
                }
                ui.end_row();
            }
        });
    ui.checkbox(&mut f.keep_aspect, i.tr("Keep aspect ratio"));
    crate::dxf_ui::limits_ui(ui, i, &mut f.limits);
    if let (Some(limits), Some(dr)) = (limits, d.drawings.first()) {
        preview(ui, d.sheet, &d.format, limits, &dr.imported);
    }
}

/// Most elements the preview draws: enough to recognise a drawing, quick to show.
const PREVIEW_ELEMENTS: usize = 4000;

/// The drawing as it will be placed in the sheet (PAGE-031: the preview in the plot frame):
/// the sheet's outline, the elements and the drawing's limits.
fn preview(
    ui: &mut egui::Ui,
    sheet: (f64, f64),
    format: &Formatting,
    limits: (Point, Point),
    imported: &Imported,
) {
    let width = 300.0_f32;
    let k = width / sheet.0.max(1.0) as f32;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, (sheet.1 as f32 * k).max(1.0)),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect.expand(1.0));
    let (f, offset) = format.placement(limits, sheet);
    let at = |p: Point| {
        let q = Point::new(p.x * f.0 + offset.x, p.y * f.1 + offset.y);
        egui::pos2(rect.min.x + q.x as f32 * k, rect.max.y - q.y as f32 * k)
    };
    let v = ui.visuals();
    painter.rect_filled(rect, 0.0, v.extreme_bg_color);
    painter.rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0, v.weak_text_color()),
        egui::StrokeKind::Inside,
    );
    let ink = egui::Stroke::new(1.0, v.text_color());
    // Flattened coarsely: a preview pixel is many millimetres.
    let tol = (1.0 / f64::from(k)) / f.0.abs().max(1e-9);
    for e in imported.elements.iter().take(PREVIEW_ELEMENTS) {
        let lines = match &e.drawn {
            Drawn::Shape(s) => s.flatten(tol),
            Drawn::Fill(p) => vec![p.clone()],
            Drawn::Text { at: p, .. } => vec![vec![*p, *p]],
        };
        for line in lines {
            let pts: Vec<egui::Pos2> = line.into_iter().map(at).collect();
            painter.add(egui::Shape::line(pts, ink));
        }
    }
    painter.rect_stroke(
        egui::Rect::from_two_pos(at(limits.0), at(limits.1)),
        0.0,
        egui::Stroke::new(1.0, v.selection.bg_fill),
        egui::StrokeKind::Middle,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::pt;

    fn manual(factor: (f64, f64)) -> Formatting {
        Formatting {
            scaling: Scaling::Manual,
            position: Position::BottomLeft,
            factor,
            at: Point::ORIGIN,
            keep_aspect: false,
            limits: Limits::Coordinates,
        }
    }

    #[test]
    fn doubling_the_manual_scale_doubles_width_and_height() {
        // PAGE-031 acceptance.
        let limits = (pt(10.0, 20.0), pt(110.0, 70.0));
        let sheet = (420.0, 297.0);
        assert_eq!(manual((1.0, 1.0)).size(limits, sheet), (100.0, 50.0));
        assert_eq!(manual((2.0, 2.0)).size(limits, sheet), (200.0, 100.0));
        let (f, offset) = manual((2.0, 2.0)).placement(limits, sheet);
        assert_eq!(
            (f, offset),
            ((2.0, 2.0), pt(-20.0, -40.0)),
            "lower left at 0, 0"
        );
    }

    #[test]
    fn automatic_scaling_shrinks_only_drawings_larger_than_the_sheet() {
        let auto = Formatting {
            scaling: Scaling::Automatic,
            position: Position::Center,
            ..manual((1.0, 1.0))
        };
        let sheet = (400.0, 200.0);
        let small = (pt(0.0, 0.0), pt(100.0, 50.0));
        assert_eq!(auto.factors(small, sheet), (1.0, 1.0));
        let (_, offset) = auto.placement(small, sheet);
        assert_eq!(offset, pt(150.0, 75.0), "centred");
        let wide = (pt(0.0, 0.0), pt(800.0, 100.0));
        assert_eq!(auto.factors(wide, sheet), (0.5, 0.5));
    }

    #[test]
    fn the_page_scale_adapts_in_steps_of_one_two_five() {
        let frame = (420.0, 297.0);
        let at = |w: f64, h: f64| adapted_scale((pt(0.0, 0.0), pt(w, h)), frame);
        assert_eq!(at(400.0, 200.0), 1.0);
        assert_eq!(at(800.0, 200.0), 2.0);
        assert_eq!(at(1500.0, 200.0), 5.0);
        assert_eq!(at(100.0, 2000.0), 10.0);
        assert_eq!(at(42_000.0, 0.0), 100.0);
    }

    #[test]
    fn files_sort_by_number_then_by_name() {
        let mut files: Vec<PathBuf> = ["plan10.dxf", "b.dxf", "plan2.dxf", "a.dxf", "plan1.dwg"]
            .iter()
            .map(PathBuf::from)
            .collect();
        sort_files(&mut files, true);
        let names: Vec<_> = files.iter().map(|f| f.to_string_lossy()).collect();
        assert_eq!(
            names,
            ["plan1.dwg", "plan2.dxf", "plan10.dxf", "a.dxf", "b.dxf"]
        );
        sort_files(&mut files, false);
        let names: Vec<_> = files.iter().map(|f| f.to_string_lossy()).collect();
        assert_eq!(
            names,
            ["a.dxf", "b.dxf", "plan1.dwg", "plan10.dxf", "plan2.dxf"]
        );
    }
}
