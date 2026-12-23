//! A library part's 2D windows in the desktop (T10.23, ADR-0160; spec HLIB-057, HLIB-058,
//! HLIB-059, HLIB-060, HLIB-064): the page editor's canvas and drawing commands over the
//! library document, one tab per window (Ctrl+F2 adds one, Ctrl+Shift+F2 removes it); the
//! background and global grid with the five grid modes; selection, move, rotate, mirror
//! and scale through the editor's commands, groups, horizontal and vertical flips, the
//! stacking order and the fits; the properties panel.

use eframe::egui;
use indexmap::IndexSet;
use seized_core::command::Change;
use seized_core::graphics::{self, Restack};
use seized_core::harness_window2d::{self as w2, GridMode};
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::{Point, Shape, Transform, pt};

use crate::curves::Curve;
use crate::harness_library_ui::Ask;
use crate::state::AppState;
use crate::tools::{Outcome, Tool};

/// The commands the page editor has no counterpart for (HLIB-060).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Extra {
    #[default]
    None,
    /// A dimensionless point per click.
    Point,
    /// A rectangular grid: corner, width point, height point.
    Grid(Vec<Point>),
    /// An ellipse by its axes: centre, end of the major axis, minor half-axis.
    Ellipse(Vec<Point>),
    /// A text at each click (HLIB-061).
    Text,
    /// An annotation (HLIB-061): its base, then where its note stands; a leader joins them.
    Annotation(Vec<Point>),
    /// A table (HLIB-062): its top-left, then its bottom-right corner.
    Table(Vec<Point>),
}

/// The table settings new tables take (HLIB-062), and the file they import from.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableDraft {
    pub table: seized_core::harness_table::Table,
    pub file: String,
    pub separator: String,
    pub ignore: String,
    /// Column and row ranges as typed, e.g. "5-10"; empty takes all.
    pub columns: String,
    pub rows: String,
}

fn range(t: &str) -> Option<(usize, usize)> {
    let (a, b) = t.split_once('-')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

impl TableDraft {
    /// Reads the draft's file into its cells (HLIB-062).
    pub fn import(&mut self) -> Result<(), String> {
        let text = std::fs::read_to_string(self.file.trim())
            .map_err(|e| format!("{}: {e}", self.file.trim()))?;
        let how = seized_core::harness_table::Import {
            separator: match self.separator.as_str() {
                "" | "tab" | "\\t" => '\t',
                s => s.chars().next().unwrap_or(';'),
            },
            ignore: self.ignore.chars().next(),
            columns: range(&self.columns),
            rows: range(&self.rows),
        };
        self.table.cells = seized_core::harness_table::import(&text, &how);
        if self.table.cells.is_empty() {
            return Err("The range holds no cells".into());
        }
        Ok(())
    }
}

/// An open part's 2D windows.
#[derive(Default)]
pub struct Window2d {
    pub part: ObjectId,
    pub window: ObjectId,
    pub view: crate::canvas::CanvasView,
    pub tool: Tool,
    pub extra: Extra,
    pub selection: IndexSet<ObjectId>,
    pub rows: usize,
    pub columns: usize,
    pub scale_factor: f64,
    /// The text new texts and annotations get (HLIB-061).
    pub text: String,
    pub table: TableDraft,
    /// The DXF or DWG file the drawing goes to or comes from (HLIB-063).
    pub drawing_file: String,
    /// The formula editor open on a text (HDOC-017) or a wire symbol element's property
    /// (HPRT-039).
    pub formula: Option<FormulaEdit>,
    /// The symbol derivation's options (HPRT-045) and the view chosen.
    pub derivation: seized_core::harness_symbol::Derivation,
    pub derivation_view: usize,
    pub message: Option<String>,
}

/// A formula being edited: for an element's text (no property) or one of its driven
/// properties, ending in the type that needs.
pub struct FormulaEdit {
    pub target: ObjectId,
    pub property: Option<&'static str>,
    pub want: seized_core::formula::Type,
    pub formula: seized_core::formula::Formula,
}

/// The views a symbol is derived in (HPRT-045): looking down Z, along Y and along X.
const VIEWS: [(&str, [f64; 3], [f64; 3]); 3] = [
    ("Top", [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
    ("Front", [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
    ("Side", [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
];

impl AppState {
    /// Opens part `part`'s 2D windows (HLIB-057), adding the first when it has none.
    pub fn open_part_window2d(&mut self, part: ObjectId) -> Result<(), String> {
        let doc = self.library_doc()?;
        doc.get(part).ok_or("No such part")?;
        let window = match w2::windows(doc, part).first() {
            Some(w) => w.id,
            None => self.add_window2d(part)?,
        };
        self.harness_w2d = Some(Window2d {
            part,
            window,
            rows: 2,
            columns: 2,
            scale_factor: 2.0,
            ..Window2d::default()
        });
        Ok(())
    }

    /// Adds a 2D window to part `part` (Ctrl+F2) and shows it.
    pub fn add_window2d(&mut self, part: ObjectId) -> Result<ObjectId, String> {
        let (id, c) = w2::add_window(self.library_doc()?, part);
        self.library_commit("Add 2D window", vec![c])?;
        if let Some(w) = &mut self.harness_w2d {
            w.window = id;
            w.selection.clear();
        }
        Ok(id)
    }

    /// Removes the shown 2D window (Ctrl+Shift+F2); another one of the part is shown.
    pub fn remove_window2d(&mut self) -> Result<(), String> {
        let w = self.harness_w2d.as_ref().ok_or("Open the 2D windows")?;
        let (part, window) = (w.part, w.window);
        let cs = w2::remove_window(self.library_doc()?, window)?;
        self.library_commit("Remove 2D window", cs)?;
        let next = w2::windows(self.library_doc()?, part).first().map(|o| o.id);
        match next {
            Some(n) => {
                if let Some(w) = &mut self.harness_w2d {
                    w.window = n;
                    w.selection.clear();
                }
            }
            None => self.harness_w2d = None,
        }
        Ok(())
    }

    fn window2d(&self) -> Result<(ObjectId, Vec<ObjectId>), String> {
        let w = self.harness_w2d.as_ref().ok_or("Open the 2D windows")?;
        Ok((w.window, w.selection.iter().copied().collect()))
    }

    /// Adds `shapes` to the shown window as elements (HLIB-060).
    pub fn draw_window2d(&mut self, shapes: Vec<Shape>) -> Result<Vec<ObjectId>, String> {
        let (window, _) = self.window2d()?;
        let (ids, cs): (Vec<ObjectId>, Vec<Change>) = shapes
            .into_iter()
            .map(|s| graphics::new_element(window, s))
            .unzip();
        self.library_commit("Draw", cs)?;
        Ok(ids)
    }

    /// Transforms the selection (HLIB-058: Move, Rotate, Mirror, Scale).
    pub fn transform_window2d(&mut self, t: &Transform) -> Result<(), String> {
        let (_, sel) = self.window2d()?;
        if sel.is_empty() {
            return Err("Select objects first".into());
        }
        let cs = w2::transform(self.library_doc()?, &sel, t);
        self.library_commit("Edit", cs)
    }

    /// Flip horizontal or vertical (HLIB-058).
    pub fn flip_window2d(&mut self, horizontal: bool) -> Result<(), String> {
        let (_, sel) = self.window2d()?;
        let cs = w2::flip(self.library_doc()?, &sel, horizontal)?;
        self.library_commit("Flip", cs)
    }

    /// Group (at least two objects) and Ungroup (HLIB-058).
    pub fn group_window2d(&mut self) -> Result<ObjectId, String> {
        let (window, sel) = self.window2d()?;
        if sel.len() < 2 {
            return Err("Select at least two objects to group".into());
        }
        let (g, cs) = seized_core::groups::group(window, &sel, None);
        self.library_commit("Group", cs)?;
        if let Some(w) = &mut self.harness_w2d {
            w.selection = [g].into_iter().collect();
        }
        Ok(g)
    }

    pub fn ungroup_window2d(&mut self) -> Result<(), String> {
        let (_, sel) = self.window2d()?;
        let cs = w2::ungroup(self.library_doc()?, &sel)?;
        self.library_commit("Ungroup", cs)?;
        if let Some(w) = &mut self.harness_w2d {
            w.selection.clear();
        }
        Ok(())
    }

    /// Merge group (HPRT-047).
    pub fn merge_window2d(&mut self) -> Result<ObjectId, String> {
        let (window, sel) = self.window2d()?;
        let (g, cs) = w2::merge(self.library_doc()?, window, &sel)?;
        self.library_commit("Merge group", cs)?;
        if let Some(w) = &mut self.harness_w2d {
            w.selection = [g].into_iter().collect();
        }
        Ok(g)
    }

    /// Explode symbol (HPRT-046, HPRT-047): the selected merged groups become editable.
    pub fn explode_window2d(&mut self) -> Result<(), String> {
        let (_, sel) = self.window2d()?;
        let doc = self.library_doc()?;
        let cs = sel
            .iter()
            .map(|id| w2::explode(doc, *id))
            .collect::<Result<Vec<_>, _>>()?;
        self.library_commit("Explode symbol", cs)
    }

    /// Symbol derivation (HPRT-045) into the shown window with the window's options.
    pub fn derive_window2d(&mut self) -> Result<ObjectId, String> {
        let w = self.harness_w2d.as_ref().ok_or("Open the 2D windows")?;
        let (part, window, d) = (w.part, w.window, w.derivation.clone());
        let (g, cs) = seized_core::harness_symbol::derive(self.library_doc()?, part, window, &d)?;
        self.library_commit("Symbol derivation", cs)?;
        Ok(g)
    }

    /// The stacking order (HLIB-058).
    pub fn restack_window2d(&mut self, how: Restack) -> Result<(), String> {
        let (window, sel) = self.window2d()?;
        let doc = self.library_doc()?;
        let cs = graphics::restack(doc, window, &w2::resolve(doc, &sel), how);
        self.library_commit("Arrange", cs)
    }

    /// Deletes the selection with the groups it empties.
    pub fn delete_window2d(&mut self) -> Result<(), String> {
        let (window, sel) = self.window2d()?;
        let doc = self.library_doc()?;
        let gone: std::collections::HashSet<ObjectId> =
            w2::resolve(doc, &sel).into_iter().collect();
        let mut cs: Vec<Change> = gone.iter().map(|id| Change::Remove(*id)).collect();
        cs.extend(
            seized_core::groups::emptied(doc, window, &gone)
                .into_iter()
                .map(Change::Remove),
        );
        self.library_commit("Delete", cs)?;
        if let Some(w) = &mut self.harness_w2d {
            w.selection.clear();
        }
        Ok(())
    }

    /// A click in the shown window (HLIB-058, HLIB-060): the running command takes it (snapped
    /// by the grid mode), else it selects what is under it; Ctrl adds or removes.
    pub fn click_window2d(
        &mut self,
        p: Point,
        hovered: Option<ObjectId>,
        ctrl: bool,
    ) -> Result<(), String> {
        let w = self.harness_w2d.as_ref().ok_or("Open the 2D windows")?;
        let doc = self.library_doc()?;
        let wo = doc.get(w.window).ok_or("No such 2D window")?;
        let p = w2::snap(
            wo,
            p,
            &w2::key_points(doc, w.window),
            w.view.tolerance_mm() * 3.0,
        );
        let (rows, columns, factor) = (w.rows, w.columns, w.scale_factor);
        let w = self.harness_w2d.as_mut().expect("open");
        match &mut w.extra {
            Extra::Point => return self.draw_window2d(vec![Shape::Point { at: p }]).map(drop),
            Extra::Grid(pts) => {
                pts.push(p);
                if pts.len() == 3 {
                    let s = w2::grid_shapes(pts[0], pts[1], pts[2], rows, columns);
                    pts.clear();
                    return self
                        .draw_window2d(s.ok_or("The grid needs a width and a height")?)
                        .map(drop);
                }
                return Ok(());
            }
            Extra::Ellipse(pts) => {
                pts.push(p);
                if pts.len() == 3 {
                    let s = w2::ellipse(pts[0], pts[1], pts[2]);
                    pts.clear();
                    return self
                        .draw_window2d(vec![s.ok_or("The ellipse needs both axes")?])
                        .map(drop);
                }
                return Ok(());
            }
            Extra::Text => {
                let text = w.text.clone();
                return self.add_window2d_text(p, &text).map(drop);
            }
            Extra::Annotation(pts) => {
                pts.push(p);
                if pts.len() == 2 {
                    let (base, note) = (pts[0], pts[1]);
                    pts.clear();
                    let text = w.text.clone();
                    return self.add_window2d_annotation(base, note, &text).map(drop);
                }
                return Ok(());
            }
            Extra::Table(pts) => {
                pts.push(p);
                if pts.len() == 2 {
                    let (a, b) = (pts[0], pts[1]);
                    pts.clear();
                    let mut t = w.table.table.clone();
                    if t.cells.is_empty() {
                        t = seized_core::harness_table::Table {
                            cells: seized_core::harness_table::Table::empty(rows, columns).cells,
                            ..t
                        };
                    }
                    let (window, _) = self.window2d()?;
                    let (g, cs) = seized_core::harness_table::add(window, &t, a, b);
                    self.library_commit("Table", cs)?;
                    if let Some(w) = &mut self.harness_w2d {
                        w.selection = [g].into_iter().collect();
                    }
                }
                return Ok(());
            }
            Extra::None => {}
        }
        if w.tool == Tool::Idle {
            let selectable = hovered.filter(|id| doc_flag(self, *id, w2::SELECTABLE_KEY));
            let w = self.harness_w2d.as_mut().expect("open");
            match (selectable, ctrl) {
                (Some(id), true) => {
                    if !w.selection.shift_remove(&id) {
                        w.selection.insert(id);
                    }
                }
                (Some(id), false) => w.selection = [id].into_iter().collect(),
                (None, false) => w.selection.clear(),
                (None, true) => {}
            }
            return Ok(());
        }
        match w.tool.pick(p) {
            Outcome::Draw(shapes) => self.draw_window2d(shapes).map(drop),
            Outcome::Transform(t) => self.transform_window2d(&t),
            Outcome::AskScale(origin) => self.transform_window2d(&Transform::scale(factor, origin)),
            Outcome::Select(a, b) => {
                let r = seized_geom::Rect::from_corners(a, b);
                let doc = self.library_doc()?;
                let (window, _) = self.window2d()?;
                let inside: IndexSet<ObjectId> = graphics::elements(doc, window)
                    .into_iter()
                    .filter(|o| graphics::shape_of(o).is_some_and(|s| s.inside(r)))
                    .map(|o| seized_core::groups::unit_of(doc, o.id, true))
                    .collect();
                if let Some(w) = &mut self.harness_w2d {
                    w.selection = inside;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// A text at `p` (HLIB-061).
    pub fn add_window2d_text(&mut self, p: Point, text: &str) -> Result<ObjectId, String> {
        let (window, _) = self.window2d()?;
        let (id, c) = seized_core::text::new_text(
            window,
            p,
            [(
                seized_core::text::CONTENT_KEY,
                Value::Text(text.to_string()),
            )],
        );
        self.library_commit("Text", vec![c])?;
        Ok(id)
    }

    /// An annotation (HLIB-061): the note's text at `note`, a leader from `base` to it, both
    /// grouped so they move together.
    pub fn add_window2d_annotation(
        &mut self,
        base: Point,
        note: Point,
        text: &str,
    ) -> Result<ObjectId, String> {
        let (window, _) = self.window2d()?;
        let (t, ct) = seized_core::text::new_text(
            window,
            note,
            [(
                seized_core::text::CONTENT_KEY,
                Value::Text(text.to_string()),
            )],
        );
        let (l, cl) = graphics::new_element(window, Shape::Line { a: base, b: note });
        let (g, cg) = seized_core::groups::group(window, &[t, l], None);
        let mut cs = vec![ct, cl];
        cs.extend(cg);
        self.library_commit("Annotation", cs)?;
        Ok(g)
    }

    /// Exports the shown 2D window to DXF, or DWG through the converter (HLIB-063, ADR-0017).
    pub fn export_window2d(&mut self, file: &std::path::Path) -> Result<(), String> {
        use seized_io::dxf;
        let (window, _) = self.window2d()?;
        let doc = self.library_doc()?;
        let display = self.display_format();
        let languages = self.display_languages();
        let content = seized_io::scene::content_of(
            doc,
            window,
            &seized_io::scene::SceneOptions {
                settings: &self.settings,
                languages: &languages,
                project: None,
                display: &display,
                show_invisible: false,
                empty_text: None,
                edit_background: false,
            },
        )
        .ok_or("No such 2D window")?;
        let layers: Vec<dxf::LayerInfo> = seized_core::layers::Layers::of(doc)
            .iter()
            .map(|l| dxf::LayerInfo {
                id: l.id,
                name: l.name.clone(),
                color: l.color,
                visible: l.visible,
                print: l.print,
            })
            .collect();
        let page = dxf::ExportPage {
            content: &content,
            // HLIB-059: the background is not part of the drawing.
            frame: None,
            layers: &layers,
            fonts: Default::default(),
            blocks: Default::default(),
            symbols: Default::default(),
            invisible_attributes: false,
            frame_block: false,
        };
        let maps = dxf::Maps::default();
        // HLIB-063: the 2010 format.
        let version = dxf::VERSIONS
            .iter()
            .find(|v| v.0 == "R2010")
            .map(|v| v.1)
            .expect("R2010 is offered");
        let bytes = dxf::export(&page, version, &maps, &mut |_| None)?;
        let dwg = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dwg"));
        let bytes = if dwg {
            let converter = self.settings.text(crate::dxf_ui::CONVERTER_SETTING);
            if converter.trim().is_empty() {
                return Err("DWG needs a converter: set it in the settings (Interfaces)".into());
            }
            let name = file.with_extension("dxf");
            let name = name
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            crate::dxf_ui::oda_convert(&converter, &name, &bytes, "DWG", "ACAD2010")?
        } else {
            bytes
        };
        std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Imports a DXF or DWG drawing into the shown 2D window at its place (HLIB-063); the
    /// imported elements keep only the common properties. Returns how many came in.
    pub fn import_window2d(&mut self, file: &std::path::Path) -> Result<usize, String> {
        let (window, _) = self.window2d()?;
        let converter = self.settings.text(crate::dxf_ui::CONVERTER_SETTING);
        let drawing = crate::dxf_import_ui::read_drawing(file, &converter, &self.i18n)?;
        let objs = crate::dxf_import_ui::objects(
            window,
            &drawing.elements,
            &Default::default(),
            &seized_io::dxf::Maps::default(),
        );
        let n = objs.len();
        // HPRT-046: one symbol named after the file, merged until exploded.
        let ids: Vec<ObjectId> = objs
            .iter()
            .filter(|o| seized_core::groups::group_of(o).is_none())
            .map(|o| o.id)
            .collect();
        let mut cs: Vec<Change> = objs.into_iter().map(Change::Insert).collect();
        if !ids.is_empty() {
            cs.extend(w2::imported_symbol(window, &ids, file).1);
        }
        self.library_commit("Import drawing", cs)?;
        Ok(n)
    }

    /// Sets a property of the window or of an element.
    fn set_window2d(&mut self, id: ObjectId, key: &'static str, v: Value) -> Result<(), String> {
        // HPRT-047: nothing in a merged group is edited.
        w2::check_editable(self.library_doc()?, &[id])?;
        self.library_commit("Property", vec![Change::set(id, key, v)])
    }
}

fn doc_flag(s: &AppState, id: ObjectId, key: &str) -> bool {
    s.library_doc()
        .ok()
        .and_then(|d| d.get(id))
        .is_some_and(|o| o.get(key).and_then(Value::as_bool) != Some(false))
}

/// The sheet the canvas draws: the window's background, without a frame.
fn sheet(size: (f64, f64)) -> seized_io::scene::FrameView {
    let mut frame = seized_core::plot_frame::built_in()[0].clone();
    frame.size_mm = size;
    frame.columns.count = 0;
    frame.rows.count = 0;
    frame.lines.clear();
    frame.fields.clear();
    let path_texts = frame.default_path_texts();
    seized_io::scene::FrameView {
        frame: std::rc::Rc::new(frame),
        scale: 1.0,
        size_mm: size,
        columns: Vec::new(),
        rows: Vec::new(),
        path_texts,
        fields: Vec::new(),
    }
}

/// The 2D windows' window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_w2d.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut asks: Vec<Ask> = Vec::new();
    let mut click: Option<(Point, Option<ObjectId>, bool)> = None;
    if !ctx.egui_wants_keyboard_input() {
        ctx.input(|inp| {
            if inp.key_pressed(egui::Key::F2) && inp.modifiers.command {
                let part = w.part;
                if inp.modifiers.shift {
                    asks.push(Box::new(|s: &mut AppState| s.remove_window2d()));
                } else {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.add_window2d(part).map(drop)
                    }));
                }
            }
            if inp.key_pressed(egui::Key::Escape) {
                w.tool = Tool::Idle;
                w.extra = Extra::None;
            }
            if inp.key_pressed(egui::Key::Space) {
                let shapes = w.tool.complete();
                if !shapes.is_empty() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.draw_window2d(shapes).map(drop)
                    }));
                }
            }
            if inp.key_pressed(egui::Key::Delete) && !w.selection.is_empty() {
                asks.push(Box::new(|s: &mut AppState| s.delete_window2d()));
            }
        });
    }
    egui::Window::new(i.tr("2D windows"))
        .id(egui::Id::unique("harness_window2d"))
        .open(&mut open)
        .default_size([760.0, 520.0])
        .show(ctx, |ui| {
            let Ok(doc) = state.library_doc() else { return };
            // The window tabs (HLIB-057).
            ui.horizontal(|ui| {
                for o in w2::windows(doc, w.part) {
                    if ui
                        .selectable_label(o.id == w.window, o.text(w2::NAME_KEY))
                        .clicked()
                    {
                        w.window = o.id;
                        w.selection.clear();
                    }
                }
                let part = w.part;
                if ui.small_button("+").on_hover_text("Ctrl+F2").clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.add_window2d(part).map(drop)
                    }));
                }
                if ui
                    .small_button("−")
                    .on_hover_text("Ctrl+Shift+F2")
                    .clicked()
                {
                    asks.push(Box::new(|s: &mut AppState| s.remove_window2d()));
                }
            });
            let Some(wo) = doc.get(w.window) else { return };
            // The commands (HLIB-058, HLIB-060).
            ui.horizontal_wrapped(|ui| {
                let mut start = |t: Tool| {
                    w.tool = t;
                    w.extra = Extra::None;
                };
                if ui.small_button(i.tr("Pointer")).clicked() {
                    start(Tool::Idle);
                }
                for (label, t) in [
                    ("Line", Tool::Line { start: None }),
                    (
                        "Polyline",
                        Tool::Polyline {
                            points: Vec::new(),
                            closed: false,
                        },
                    ),
                    (
                        "Polygon",
                        Tool::Polyline {
                            points: Vec::new(),
                            closed: true,
                        },
                    ),
                    (
                        "Rectangle",
                        Tool::Rectangle {
                            first: None,
                            from_center: false,
                        },
                    ),
                    ("Circle", Tool::Curve(Curve::Circle { center: None })),
                    (
                        "Circle through three points",
                        Tool::Curve(Curve::Circle3 { points: Vec::new() }),
                    ),
                    (
                        "Arc about centre",
                        Tool::Curve(Curve::ArcCenter {
                            center: None,
                            radius: None,
                            start: None,
                            sector: false,
                        }),
                    ),
                    (
                        "Arc through three points",
                        Tool::Curve(Curve::Arc3 { points: Vec::new() }),
                    ),
                    ("Spline", Tool::Curve(Curve::Spline { points: Vec::new() })),
                    ("Select area", Tool::SelectArea { first: None }),
                    ("Move", Tool::Move { base: None }),
                    ("Rotate", Tool::Rotate { pivot: None }),
                    ("Mirror", Tool::Mirror { first: None }),
                    ("Scale", Tool::Scale),
                ] {
                    if ui.small_button(i.tr(label)).clicked() {
                        start(t);
                    }
                }
                for (label, e) in [
                    ("Point", Extra::Point),
                    ("Grid", Extra::Grid(Vec::new())),
                    ("Ellipse", Extra::Ellipse(Vec::new())),
                    ("Text", Extra::Text),
                    ("Annotation", Extra::Annotation(Vec::new())),
                    ("Table", Extra::Table(Vec::new())),
                ] {
                    if ui.small_button(i.tr(label)).clicked() {
                        w.tool = Tool::Idle;
                        w.extra = e;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(i.tr("Text"));
                ui.add(egui::TextEdit::singleline(&mut w.text).desired_width(120.0));
                ui.label(i.tr("Rows"));
                ui.add(egui::DragValue::new(&mut w.rows).range(1..=200));
                ui.label(i.tr("Columns"));
                ui.add(egui::DragValue::new(&mut w.columns).range(1..=200));
                ui.label(i.tr("Scale factor"));
                ui.add(
                    egui::DragValue::new(&mut w.scale_factor)
                        .range(0.01..=100.0)
                        .speed(0.01),
                );
                for (label, ask) in [
                    (
                        "Group",
                        Box::new(|s: &mut AppState| s.group_window2d().map(drop)) as Ask,
                    ),
                    ("Ungroup", Box::new(|s: &mut AppState| s.ungroup_window2d())),
                    (
                        "Merge group",
                        Box::new(|s: &mut AppState| s.merge_window2d().map(drop)),
                    ),
                    (
                        "Explode symbol",
                        Box::new(|s: &mut AppState| s.explode_window2d()),
                    ),
                    (
                        "Flip horizontally",
                        Box::new(|s: &mut AppState| s.flip_window2d(true)),
                    ),
                    (
                        "Flip vertically",
                        Box::new(|s: &mut AppState| s.flip_window2d(false)),
                    ),
                    (
                        "Bring to front",
                        Box::new(|s: &mut AppState| s.restack_window2d(Restack::Front)),
                    ),
                    (
                        "Bring forward",
                        Box::new(|s: &mut AppState| s.restack_window2d(Restack::Forward)),
                    ),
                    (
                        "Send backward",
                        Box::new(|s: &mut AppState| s.restack_window2d(Restack::Backward)),
                    ),
                    (
                        "Send to back",
                        Box::new(|s: &mut AppState| s.restack_window2d(Restack::Back)),
                    ),
                ] {
                    if ui.small_button(i.tr(label)).clicked() {
                        asks.push(ask);
                    }
                }
                if ui.small_button(i.tr("Fit")).clicked() {
                    w.view.request_fit();
                }
                // HLIB-063: the drawing to and from DXF or DWG.
                ui.add(egui::TextEdit::singleline(&mut w.drawing_file).desired_width(120.0))
                    .on_hover_text(i.tr("DXF or DWG file"));
                let f = std::path::PathBuf::from(w.drawing_file.trim());
                if ui.small_button(i.tr("Export drawing")).clicked() {
                    let f = f.clone();
                    asks.push(Box::new(move |s: &mut AppState| s.export_window2d(&f)));
                }
                if ui.small_button(i.tr("Import drawing")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.import_window2d(&f).map(drop)
                    }));
                }
            });
            // Table settings and import (HLIB-062).
            if matches!(w.extra, Extra::Table(_)) {
                let d = &mut w.table;
                ui.horizontal_wrapped(|ui| {
                    let mut title = d.table.title.clone().unwrap_or_default();
                    let mut note = d.table.note.clone().unwrap_or_default();
                    ui.label(i.tr("Title"));
                    ui.add(egui::TextEdit::singleline(&mut title).desired_width(90.0));
                    ui.label(i.tr("Note"));
                    ui.add(egui::TextEdit::singleline(&mut note).desired_width(90.0));
                    d.table.title = (!title.is_empty()).then_some(title);
                    d.table.note = (!note.is_empty()).then_some(note);
                    ui.checkbox(&mut d.table.header, i.tr("Use header"));
                    ui.checkbox(&mut d.table.sorted, i.tr("Sort"));
                    ui.checkbox(&mut d.table.numeric_sort, i.tr("Numeric sorting"));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(i.tr("File"));
                    ui.add(egui::TextEdit::singleline(&mut d.file).desired_width(140.0));
                    for (label, v, wid) in [
                        ("Separator", &mut d.separator, 24.0),
                        ("Ignore lines starting with", &mut d.ignore, 24.0),
                        ("Columns", &mut d.columns, 48.0),
                        ("Rows", &mut d.rows, 48.0),
                    ] {
                        ui.label(i.tr(label));
                        ui.add(egui::TextEdit::singleline(v).desired_width(wid));
                    }
                    if ui.button(i.tr("Import")).clicked() {
                        w.message = d.import().err();
                    }
                    ui.label(format!("{} × {}", d.table.cells.len(), d.table.columns()));
                });
            }
            // Background and grid (HLIB-059).
            let ((bw, bh), shown) = w2::background(wo);
            let ((gx, gy), mode) = w2::grid(wo);
            let id = w.window;
            ui.horizontal_wrapped(|ui| {
                ui.label(i.tr("Background"));
                for (name, pw, ph) in w2::PRESETS {
                    if ui.small_button(name).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_window2d(id, w2::WIDTH_KEY, Value::Dec(pw))?;
                            s.set_window2d(id, w2::HEIGHT_KEY, Value::Dec(ph))
                        }));
                    }
                }
                for (key, v) in [
                    (w2::WIDTH_KEY, bw),
                    (w2::HEIGHT_KEY, bh),
                    (w2::GRID_X_KEY, gx),
                    (w2::GRID_Y_KEY, gy),
                ] {
                    let mut x = v;
                    let r = ui.add(egui::DragValue::new(&mut x).range(0.0..=10_000.0));
                    if (r.drag_stopped() || (r.changed() && !r.dragged())) && x != v {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_window2d(id, key, Value::Dec(x))
                        }));
                    }
                }
                let mut b = shown;
                if ui.checkbox(&mut b, i.tr("Show background")).changed() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_window2d(id, w2::BACKGROUND_SHOWN_KEY, Value::Bool(b))
                    }));
                }
            });
            // HPRT-042: the connecting point, never created or removed, only moved and turned.
            let (cp, cp_rot) = w2::connecting_point(wo);
            ui.horizontal_wrapped(|ui| {
                ui.label(i.tr("Connecting point"));
                for (key, v) in [
                    (w2::CP_X_KEY, cp.x),
                    (w2::CP_Y_KEY, cp.y),
                    (w2::CP_ROTATION_KEY, cp_rot),
                ] {
                    let mut x = v;
                    let r = ui.add(egui::DragValue::new(&mut x));
                    if (r.drag_stopped() || (r.changed() && !r.dragged())) && x != v {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_window2d(id, key, Value::Dec(x))
                        }));
                    }
                }
            });
            // HPRT-044: which uses this window is the default for; Part > Defaults.
            let uses = w2::defaults_of(doc, id);
            ui.horizontal_wrapped(|ui| {
                ui.label(i.tr("Default for"));
                for u in w2::Use::ALL {
                    if ui
                        .selectable_label(uses.contains(&u), i.tr(u.label()))
                        .clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            let c = w2::set_default(s.library_doc()?, id, u)?;
                            s.library_commit("Default window", vec![c])
                        }));
                    }
                }
                if uses.is_empty() {
                    ui.weak(i.tr("(no default use)"));
                }
            });
            points_panel(ui, &i, doc, id, &mut asks);
            ui.horizontal_wrapped(|ui| {
                for m in GridMode::ALL {
                    if ui.selectable_label(m == mode, i.tr(m.label())).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_window2d(id, w2::GRID_MODE_KEY, Value::Text(m.key().into()))
                        }));
                    }
                }
            });
            // The properties of the selection (HLIB-064), a text's formula (HDOC-017), a
            // wire symbol element's driven properties (HPRT-039); nothing of a merged group
            // (HPRT-047).
            if let Some(sel) = w.selection.first().copied()
                && let Some(o) = doc.get(sel)
            {
                if let Err(e) = w2::check_editable(doc, &[sel]) {
                    ui.weak(i.tr(&e));
                } else {
                    properties(ui, &i, o, &mut asks);
                    if o.class == seized_core::props::class::TEXT
                        && w.formula.is_none()
                        && ui.small_button(i.tr("Formula…")).clicked()
                    {
                        w.formula = Some(FormulaEdit {
                            target: sel,
                            property: None,
                            want: seized_core::formula::Type::Text,
                            formula: seized_core::formula::Formula::of(o).unwrap_or_default(),
                        });
                    }
                    let wire_symbol = doc
                        .get(w.part)
                        .and_then(seized_core::harness_library::item_type)
                        == Some(seized_core::harness_library::ItemType::WireSymbol);
                    if wire_symbol {
                        driven_properties(ui, &i, o, &mut w.formula, &mut asks);
                    }
                }
            }
            if let Some(edit) = &mut w.formula {
                let (target, property) = (edit.target, edit.property);
                match crate::formula_ui::editor(ui, &i, doc, &mut edit.formula, edit.want) {
                    Some(true) => {
                        let f = edit.formula.clone();
                        asks.push(Box::new(move |s: &mut AppState| match property {
                            None => s.set_window2d(
                                target,
                                seized_core::formula::FORMULA_KEY,
                                f.to_value(),
                            ),
                            Some(p) => {
                                let doc = s.library_doc()?;
                                let o = doc.get(target).ok_or("The element is gone")?;
                                let c = seized_core::harness_symbol::set_formula(o, p, Some(f))?;
                                s.library_commit("Formula", vec![c])
                            }
                        }));
                        w.formula = None;
                    }
                    Some(false) => w.formula = None,
                    None => {}
                }
            }
            derivation_panel(ui, &i, &mut w, &mut asks);
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
            // The drawing.
            let display = state.display_format();
            let languages = state.display_languages();
            let Some(mut content) = seized_io::scene::content_of(
                doc,
                w.window,
                &seized_io::scene::SceneOptions {
                    settings: &state.settings,
                    languages: &languages,
                    project: None,
                    display: &display,
                    show_invisible: false,
                    empty_text: None,
                    edit_background: false,
                },
            ) else {
                return;
            };
            // ADR-0163: texts with a formula show its value, here with the part as its
            // context (the library has no document or project).
            let part = doc.get(w.part);
            for it in &mut content.items {
                if let (Some(look), Some(o)) = (&mut it.text, doc.get(it.id))
                    && let Some(f) = seized_core::formula::Formula::of(o)
                {
                    let env = seized_core::formula::Env {
                        doc,
                        object: Some(o),
                        part,
                        document: None,
                        project: None,
                        format: &display,
                    };
                    look.lines = vec![seized_core::formula::show(&f, &env)];
                }
            }
            w.view.grid_mm = gx.max(gy).max(0.01) as f32;
            w.view.show_grid = w2::grid_shown(wo);
            w.view.snap_grid = false;
            let cursor = w.view.cursor_mm.map(|c| pt(f64::from(c.x), f64::from(c.y)));
            let subject: Vec<Shape> =
                w2::resolve(doc, &w.selection.iter().copied().collect::<Vec<_>>())
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .filter_map(graphics::shape_of)
                    .cloned()
                    .collect();
            let mut overlay = cursor
                .map(|c| w.tool.preview(c, &subject))
                .unwrap_or_default();
            // The connecting point (HPRT-042) and the end and clip points (HPRT-027) as
            // arrows, never part of the drawing; a clip point ringed.
            {
                let (p, a) = w2::connecting_point(wo);
                overlay.extend(arrow(p, a));
                for o in seized_core::harness_points2d::points(doc, w.part) {
                    if o.parent != Some(wo.id) {
                        continue;
                    }
                    use seized_core::harness_points2d as p2;
                    let (p, a) = p2::placement(o);
                    let size = o.get(p2::SIZE_KEY).and_then(Value::as_dec).unwrap_or(0.5);
                    match o.text(p2::KIND_KEY) {
                        p2::CLIP => {
                            overlay.extend(arrow(p, a));
                            overlay.push(Shape::Circle {
                                center: p,
                                radius: 2.0,
                            });
                        }
                        // HPRT-041: round or square, of the 3D pin's size.
                        p2::PIN if o.text(p2::SHAPE_KEY) == "square" => {
                            overlay.push(Shape::rect(
                                pt(p.x - size, p.y - size),
                                pt(p.x + size, p.y + size),
                            ));
                        }
                        p2::PIN => overlay.push(Shape::Circle {
                            center: p,
                            radius: size,
                        }),
                        // HPRT-043: a cross.
                        p2::DIMENSION => {
                            overlay.push(Shape::Line {
                                a: pt(p.x - 1.5, p.y - 1.5),
                                b: pt(p.x + 1.5, p.y + 1.5),
                            });
                            overlay.push(Shape::Line {
                                a: pt(p.x - 1.5, p.y + 1.5),
                                b: pt(p.x + 1.5, p.y - 1.5),
                            });
                        }
                        _ => overlay.extend(arrow(p, a)),
                    }
                }
            }
            let tracked: Vec<Shape> = Vec::new();
            let none_arrows = [];
            let none_marks = [];
            let images = std::collections::HashMap::new();
            let fonts = std::collections::HashMap::new();
            let scene = crate::canvas::Scene {
                content: &content,
                overlay: &overlay,
                tracked: (&tracked, egui::Color32::TRANSPARENT),
                selected: &w.selection,
                agent_marked: &[],
                unit_of: &|id| id,
                window: None,
                base: None,
                background: seized_core::color::Background::from_key(
                    &state.settings.text("user.graphics.background"),
                ),
                crosshairs: false,
                insertion_points: false,
                point_arrows: &none_arrows,
                qr_shift_jis: false,
                images: &images,
                greeking: state.settings.int(seized_core::settings::GREEKING_SETTING) as f32,
                text_box_mm: None,
                fonts: &fonts,
                message_marks: &none_marks,
            };
            let size = if shown { (bw, bh) } else { (0.0, 0.0) };
            let (response, hovered) = w.view.show(ui, &sheet(size), &scene);
            if response.clicked()
                && let Some(c) = w.view.cursor_mm
            {
                let ctrl = ui.input(|k| k.modifiers.command);
                click = Some((pt(f64::from(c.x), f64::from(c.y)), hovered, ctrl));
            }
        });
    if !open {
        return;
    }
    state.harness_w2d = Some(w);
    let mut message = None;
    if let Some((p, hovered, ctrl)) = click {
        message = state.click_window2d(p, hovered, ctrl).err();
    }
    for a in asks {
        if let Err(e) = a(state) {
            message = Some(e);
        }
    }
    if let Some(w) = &mut state.harness_w2d {
        w.message = message;
    }
}

/// The properties panel (HLIB-064): name and flags, position, rotation and scale.
fn properties(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &seized_core::object::Object,
    asks: &mut Vec<Ask>,
) {
    let id = o.id;
    egui::CollapsingHeader::new(i.tr("Properties"))
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("w2d_props").show(ui, |ui| {
                ui.label(i.tr("Name"));
                let mut name = o.text(w2::ELEMENT_NAME_KEY).to_string();
                if ui.text_edit_singleline(&mut name).lost_focus()
                    && name != o.text(w2::ELEMENT_NAME_KEY)
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_window2d(id, w2::ELEMENT_NAME_KEY, Value::Text(name))
                    }));
                }
                ui.end_row();
                for (key, label) in [
                    (w2::SELECTABLE_KEY, "Selectable"),
                    (w2::HIGHLIGHTABLE_KEY, "Highlightable"),
                ] {
                    let mut on = o.get(key).and_then(Value::as_bool) != Some(false);
                    ui.label(i.tr(label));
                    if ui.checkbox(&mut on, "").changed() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_window2d(id, key, Value::Bool(on))
                        }));
                    }
                    ui.end_row();
                }
                if let Some(shape) = graphics::shape_of(o) {
                    let b = shape.bounds();
                    ui.label(i.tr("Position"));
                    ui.label(format!("{:.2} {:.2}", b.min.x, b.min.y));
                    ui.end_row();
                }
                let (r, sc) = w2::rotation_and_scale(o);
                let (mut r2, mut s2) = (r, sc);
                ui.label(i.tr("Rotation"));
                let rr = ui.add(egui::DragValue::new(&mut r2).suffix("°"));
                ui.end_row();
                ui.label(i.tr("Scale"));
                let rs = ui.add(
                    egui::DragValue::new(&mut s2)
                        .range(0.01..=100.0)
                        .speed(0.01),
                );
                ui.end_row();
                let done = |x: &egui::Response| x.drag_stopped() || (x.changed() && !x.dragged());
                if (done(&rr) || done(&rs)) && (r2 != r || s2 != sc) {
                    asks.push(Box::new(move |s: &mut AppState| {
                        let cs = w2::set_rotation_and_scale(s.library_doc()?, id, r2, s2)?;
                        s.library_commit("Rotate and scale", cs)
                    }));
                }
            });
        });
}

/// A wire symbol element's formula-driven properties (HPRT-039): assigned ones in blue,
/// unassigned in grey; Edit opens the formula editor ending in the property's type, Clear
/// removes the formula.
fn driven_properties(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &seized_core::object::Object,
    editing: &mut Option<FormulaEdit>,
    asks: &mut Vec<Ask>,
) {
    use seized_core::harness_symbol as hs;
    let set = hs::formulas(o);
    egui::Grid::new("w2d_driven").show(ui, |ui| {
        for (key, name, ty) in hs::driven(o) {
            let assigned = set.get(key);
            let color = if assigned.is_some() {
                egui::Color32::from_rgb(60, 120, 220)
            } else {
                egui::Color32::GRAY
            };
            ui.colored_label(color, i.tr(name));
            ui.label(assigned.map(|f| f.describe()).unwrap_or_default());
            if editing.is_none() && ui.small_button(i.tr("Edit")).clicked() {
                *editing = Some(FormulaEdit {
                    target: o.id,
                    property: Some(key),
                    want: ty,
                    formula: assigned.cloned().unwrap_or_default(),
                });
            }
            if assigned.is_some() && ui.small_button(i.tr("Clear")).clicked() {
                let id = o.id;
                asks.push(Box::new(move |s: &mut AppState| {
                    let doc = s.library_doc()?;
                    let c = hs::set_formula(doc.get(id).ok_or("The element is gone")?, key, None)?;
                    s.library_commit("Clear formula", vec![c])
                }));
            }
            ui.end_row();
        }
    });
}

/// Symbol derivation (HPRT-045): the view, the lines and what is shown on request, then
/// Derive (the result is merged).
fn derivation_panel(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut Window2d,
    asks: &mut Vec<Ask>,
) {
    use seized_core::harness_symbol::LineStyle;
    egui::CollapsingHeader::new(i.tr("Symbol derivation"))
        .id_salt("w2d_derivation")
        .show(ui, |ui| {
            let d = &mut w.derivation;
            ui.horizontal(|ui| {
                for (k, (name, toward, right)) in VIEWS.iter().enumerate() {
                    if ui
                        .selectable_label(w.derivation_view == k, i.tr(name))
                        .clicked()
                    {
                        w.derivation_view = k;
                        let v = |a: &[f64; 3]| seized_geom::view3d::v3(a[0], a[1], a[2]);
                        d.basis = seized_geom::projection::Basis::facing(v(toward), v(right));
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                let mut on = d.visible.is_some();
                if ui.checkbox(&mut on, i.tr("Visible lines")).changed() {
                    d.visible = on.then_some(LineStyle {
                        color: 0,
                        line_type: 0,
                        width: 0.25,
                    });
                }
                let mut on = d.hidden.is_some();
                if ui.checkbox(&mut on, i.tr("Hidden lines")).changed() {
                    d.hidden = on.then_some(LineStyle {
                        color: 8,
                        line_type: 2,
                        width: 0.18,
                    });
                }
                for (style, label) in [(&mut d.visible, "Visible"), (&mut d.hidden, "Hidden")] {
                    if let Some(st) = style {
                        ui.label(i.tr(label));
                        ui.add(egui::DragValue::new(&mut st.color).range(0..=255))
                            .on_hover_text(i.tr("Colour"));
                        ui.add(egui::DragValue::new(&mut st.line_type).range(0..=20))
                            .on_hover_text(i.tr("Line type"));
                        ui.add(
                            egui::DragValue::new(&mut st.width)
                                .range(0.0..=5.0)
                                .speed(0.01),
                        )
                        .on_hover_text(i.tr("Line width"));
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut d.respect_visibility, i.tr("Respect visibility"));
                ui.checkbox(&mut d.pins, i.tr("Show pins"));
                ui.checkbox(&mut d.control_points, i.tr("Show control points"));
                ui.checkbox(&mut d.end_points, i.tr("Show end points"));
                ui.checkbox(&mut d.clip_points, i.tr("Show clip points"));
                ui.checkbox(&mut d.leading_paths, i.tr("Show leading paths"));
            });
            if ui.button(i.tr("Derive")).clicked() {
                asks.push(Box::new(|s: &mut AppState| s.derive_window2d().map(drop)));
            }
        });
}

/// The window's points (HPRT-028, HPRT-041, HPRT-043): each moved and turned in its
/// fields; custom dimension points also renamed, given a customized length and deleted, and
/// added here.
fn points_panel(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &seized_core::object::Document,
    window: seized_core::object::ObjectId,
    asks: &mut Vec<Ask>,
) {
    use seized_core::harness_points2d as p2;
    let points = p2::in_window(doc, window);
    egui::CollapsingHeader::new(format!("{} ({})", i.tr("Points"), points.len()))
        .id_salt("w2d_points")
        .show(ui, |ui| {
            egui::Grid::new("w2d_points_grid")
                .striped(true)
                .show(ui, |ui| {
                    for o in points {
                        let id = o.id;
                        let custom = o.text(p2::KIND_KEY) == p2::DIMENSION;
                        if custom {
                            let mut name = o.text(p2::NAME_KEY).to_string();
                            let r =
                                ui.add(egui::TextEdit::singleline(&mut name).desired_width(80.0));
                            if r.lost_focus() && name != o.text(p2::NAME_KEY) {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    let c = p2::rename(s.library_doc()?, id, &name)?;
                                    s.library_commit("Rename point", vec![c])
                                }));
                            }
                        } else {
                            ui.label(o.text(p2::NAME_KEY));
                        }
                        let (at, rot) = p2::placement(o);
                        let mut v = [at.x, at.y, rot];
                        let mut done = false;
                        for x in &mut v {
                            let r = ui.add(egui::DragValue::new(x).speed(0.5));
                            done |= r.drag_stopped() || (r.changed() && !r.dragged());
                        }
                        if done && v != [at.x, at.y, rot] {
                            asks.push(Box::new(move |s: &mut AppState| {
                                let cs = p2::move_to(s.library_doc()?, id, pt(v[0], v[1]), v[2])?;
                                s.library_commit("Move point", cs)
                            }));
                        }
                        if custom {
                            ui.label(format!("{} {:.1}", i.tr("Length"), p2::length(doc, o)));
                            let mut l = p2::placed_length(doc, o);
                            let r = ui
                                .add(egui::DragValue::new(&mut l).speed(0.5))
                                .on_hover_text(i.tr("Customized length"));
                            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.library_commit(
                                        "Customized length",
                                        vec![seized_core::command::Change::set(
                                            id,
                                            p2::CUSTOM_LENGTH_KEY,
                                            Value::Quantity(seized_core::units::Quantity::in_base(
                                                seized_core::units::UnitGroup::Length,
                                                l,
                                            )),
                                        )],
                                    )
                                }));
                            }
                            if ui.small_button("🗑").clicked() {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    let c = p2::remove(s.library_doc()?, id)?;
                                    s.library_commit("Delete point", vec![c])
                                }));
                            }
                        }
                        ui.end_row();
                    }
                });
            if ui.button(i.tr("Add dimension point")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    let (_, c) =
                        p2::add_dimension_point(s.library_doc()?, window, pt(0.0, 0.0), "")?;
                    s.library_commit("Dimension point", vec![c])
                }));
            }
        });
}

/// An arrow from `p` pointing along `degrees`, 8 mm long.
fn arrow(p: seized_geom::Point, degrees: f64) -> [Shape; 3] {
    let d = pt(degrees.to_radians().cos(), degrees.to_radians().sin());
    let n = pt(-d.y, d.x);
    let tip = p + d * 8.0;
    [
        Shape::Line { a: p, b: tip },
        Shape::Line {
            a: tip,
            b: tip - d * 2.0 + n * 1.2,
        },
        Shape::Line {
            a: tip,
            b: tip - d * 2.0 - n * 1.2,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part as hp;

    #[test]
    fn windows_drawing_with_the_editor_commands_and_the_arc_through_three_points() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        // T10.23 AC: a second 2D window is added.
        s.add_window2d(part).unwrap();
        assert_eq!(w2::windows(s.library_doc().unwrap(), part).len(), 2);
        // A rectangle by two clicks.
        s.harness_w2d.as_mut().unwrap().tool = Tool::Rectangle {
            first: None,
            from_center: false,
        };
        s.click_window2d(pt(0.0, 0.0), None, false).unwrap();
        s.click_window2d(pt(10.0, 5.0), None, false).unwrap();
        let (window, _) = s.window2d().unwrap();
        let rect = graphics::elements(s.library_doc().unwrap(), window)[0].id;
        // T10.23 AC: an arc through three points spans the first two.
        s.harness_w2d.as_mut().unwrap().tool = Tool::Curve(Curve::Arc3 { points: Vec::new() });
        for p in [pt(20.0, 0.0), pt(30.0, 0.0), pt(25.0, 4.0)] {
            s.click_window2d(p, None, false).unwrap();
        }
        let doc = s.library_doc().unwrap();
        let arc = graphics::elements(doc, window)
            .into_iter()
            .filter_map(graphics::shape_of)
            .find_map(|sh| match sh {
                Shape::Arc(a) => Some(*a),
                _ => None,
            })
            .unwrap();
        let ends = [arc.start_point(), arc.end_point()];
        for want in [pt(20.0, 0.0), pt(30.0, 0.0)] {
            assert!(ends.iter().any(|e| (*e - want).length() < 1e-6), "{ends:?}");
        }
        // Select the rectangle, scale it 2 by the properties: it doubles.
        s.harness_w2d.as_mut().unwrap().tool = Tool::Idle;
        s.click_window2d(pt(5.0, 0.0), Some(rect), false).unwrap();
        let cs = w2::set_rotation_and_scale(s.library_doc().unwrap(), rect, 0.0, 2.0).unwrap();
        s.library_commit("scale", cs).unwrap();
        let b = graphics::shape_of(s.library_doc().unwrap().get(rect).unwrap())
            .unwrap()
            .bounds();
        assert!((b.width() - 20.0).abs() < 1e-9);
        // An ellipse by its axes and a grid; the stack and the flip work on the selection.
        s.harness_w2d.as_mut().unwrap().extra = Extra::Grid(Vec::new());
        for p in [pt(0.0, 20.0), pt(30.0, 20.0), pt(0.0, 40.0)] {
            s.click_window2d(p, None, false).unwrap();
        }
        s.harness_w2d.as_mut().unwrap().extra = Extra::None;
        s.restack_window2d(Restack::Front).unwrap();
        s.flip_window2d(false).unwrap();
        let n = graphics::elements(s.library_doc().unwrap(), window).len();
        // Rectangle, arc, grid outline with one inner row and column line.
        assert_eq!(n, 5);
        s.delete_window2d().unwrap();
        assert_eq!(
            graphics::elements(s.library_doc().unwrap(), window).len(),
            4
        );
        s.remove_window2d().unwrap();
        assert_eq!(w2::windows(s.library_doc().unwrap(), part).len(), 1);
    }

    #[test]
    fn a_table_from_a_csv_range_with_header_and_note() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        let csv = tmp.path().join("pins.csv");
        std::fs::write(&csv, "No;Name;Color\n1;A;red\n2;B;blue\n3;C;green\n").unwrap();
        let w = s.harness_w2d.as_mut().unwrap();
        w.table = TableDraft {
            file: csv.display().to_string(),
            separator: ";".into(),
            columns: "2-3".into(),
            rows: "1-3".into(),
            ..TableDraft::default()
        };
        w.table.table.header = true;
        w.table.table.note = Some("Colours per DIN".into());
        w.table.import().unwrap();
        assert_eq!(w.table.table.cells.len(), 3);
        w.extra = Extra::Table(Vec::new());
        s.click_window2d(pt(0.0, 40.0), None, false).unwrap();
        s.click_window2d(pt(40.0, 10.0), None, false).unwrap();
        let g = *s.harness_w2d.as_ref().unwrap().selection.first().unwrap();
        let doc = s.library_doc().unwrap();
        let t = seized_core::harness_table::of(doc, g).unwrap();
        assert!(t.header && t.note.is_some());
        assert_eq!(t.cells[0], ["Name", "Color"]);
        // The group holds the cell texts, the note and the lines.
        let texts = seized_core::groups::members(doc, g)
            .into_iter()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == seized_core::props::class::TEXT)
            })
            .count();
        assert_eq!(texts, 7);
    }

    #[test]
    fn a_drawing_exported_to_dxf_and_reimported_keeps_its_entity_count() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        s.draw_window2d(vec![
            Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(10.0, 0.0),
            },
            Shape::Circle {
                center: pt(5.0, 5.0),
                radius: 2.0,
            },
            Shape::rect(pt(0.0, 0.0), pt(10.0, 10.0)),
        ])
        .unwrap();
        s.add_window2d_text(pt(1.0, 12.0), "Label").unwrap();
        let file = tmp.path().join("c1.dxf");
        s.export_window2d(&file).unwrap();
        // T10.24 AC: re-imported into a new window, the entity count is the same.
        s.add_window2d(part).unwrap();
        assert_eq!(s.import_window2d(&file).unwrap(), 4);
        let (window, _) = s.window2d().unwrap();
        assert_eq!(
            graphics::elements(s.library_doc().unwrap(), window).len(),
            4
        );
        assert!(s.export_window2d(&tmp.path().join("c1.dwg")).is_err());
    }

    #[test]
    fn merging_exploding_and_deriving_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "P-1".into(),
            category: "Parts".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Part, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        let ids = s
            .draw_window2d(vec![
                Shape::Line {
                    a: pt(0.0, 0.0),
                    b: pt(5.0, 0.0),
                },
                Shape::Line {
                    a: pt(0.0, 5.0),
                    b: pt(5.0, 5.0),
                },
            ])
            .unwrap();
        s.harness_w2d.as_mut().unwrap().selection = ids.iter().copied().collect();
        let g = s.merge_window2d().unwrap();
        // HPRT-047: a merged group's lines take no edits and it is not ungrouped.
        assert!(
            s.set_window2d(
                ids[0],
                seized_core::graphics::LINE_THICKNESS_KEY,
                Value::Coord(1.0)
            )
            .is_err()
        );
        assert!(s.ungroup_window2d().is_err());
        s.explode_window2d().unwrap();
        s.set_window2d(
            ids[0],
            seized_core::graphics::LINE_THICKNESS_KEY,
            Value::Coord(1.0),
        )
        .unwrap();
        assert!(!w2::is_merged(s.library_doc().unwrap().get(g).unwrap()));
        // A part with nothing in its 3D window has nothing to derive; with a body it does.
        assert!(s.derive_window2d().is_err());
        let (_, cs) = seized_core::harness_window3d::add_primitive(
            part,
            &seized_geom::primitives::Primitive::Cuboid {
                dx: 10.0,
                dy: 10.0,
                dz: 10.0,
            },
            &seized_geom::primitives::Placement::default(),
            "Body",
        )
        .unwrap();
        s.library_commit("body", cs).unwrap();
        let d = s.derive_window2d().unwrap();
        assert!(w2::is_merged(s.library_doc().unwrap().get(d).unwrap()));
    }

    #[test]
    fn texts_annotations_and_a_formula_text() {
        use seized_core::formula::{Formula, Scope, Step, Type};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        s.harness_w2d.as_mut().unwrap().text = "Note".into();
        s.harness_w2d.as_mut().unwrap().extra = Extra::Annotation(Vec::new());
        s.click_window2d(pt(0.0, 0.0), None, false).unwrap();
        s.click_window2d(pt(20.0, 10.0), None, false).unwrap();
        s.harness_w2d.as_mut().unwrap().extra = Extra::Text;
        s.click_window2d(pt(5.0, 30.0), None, false).unwrap();
        let (window, _) = s.window2d().unwrap();
        let doc = s.library_doc().unwrap();
        let texts: Vec<_> = graphics::elements(doc, window)
            .into_iter()
            .filter(|o| o.class == seized_core::props::class::TEXT)
            .map(|o| o.id)
            .collect();
        assert_eq!(texts.len(), 2);
        // The annotation's text and leader form one group.
        assert_eq!(
            doc.iter()
                .filter(|o| seized_core::groups::is_group(o) && o.parent == Some(window))
                .count(),
            1
        );
        // A text bound to the part number: shown evaluated with the part as context.
        let f = Formula {
            steps: vec![
                Step::Property {
                    scope: Scope::Part,
                    key: seized_core::parts::NUMBER_KEY.into(),
                    name: "Part number".into(),
                    ty: Type::Text,
                },
                Step::Prefix("No. ".into()),
            ],
        };
        assert!(f.complete(Type::Text));
        s.set_window2d(texts[1], seized_core::formula::FORMULA_KEY, f.to_value())
            .unwrap();
        let doc = s.library_doc().unwrap();
        let o = doc.get(texts[1]).unwrap();
        let fmt = s.display_format();
        let env = seized_core::formula::Env {
            doc,
            object: Some(o),
            part: doc.get(part),
            document: None,
            project: None,
            format: &fmt,
        };
        assert_eq!(
            seized_core::formula::show(&Formula::of(o).unwrap(), &env),
            "No. C-1"
        );
    }
}
