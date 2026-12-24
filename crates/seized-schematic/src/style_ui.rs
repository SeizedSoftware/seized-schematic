//! The style library's materials and hatches (T10.29, ADR-0164; spec HLIB-038, HLIB-039,
//! HPRJ-075, HDOC-045): the Style library panel (Create, Edit, Copy, Delete), the material
//! and hatch editors with their previews, the material row of a selected object with Reset,
//! and materials painted onto meshes (ADR-0287).

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_style::{self as st, Hatch, HatchLine, MapKind, Material, Outline};
use seized_core::object::{Document, Object, ObjectId};
use seized_geom::primitives::Placement;
use seized_geom::texture::{Image, Relief, Surface};
use seized_geom::view3d::Mesh;

use crate::harness_library_ui::Ask;
use crate::state::AppState;
use crate::widgets::text_field;

thread_local! {
    /// Decoded texture images by their file's hash, so one image is on the graphics card
    /// once, however many materials show it.
    static IMAGES: RefCell<HashMap<u64, Option<Arc<Image>>>> = RefCell::new(HashMap::new());
    /// Materials ready to be drawn, by their stored definition's hash.
    static LOOKS: RefCell<HashMap<u64, Option<Painted>>> = RefCell::new(HashMap::new());
}

fn hash(v: &(impl Hash + ?Sized)) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

fn decoded(bytes: &[u8]) -> Option<Arc<Image>> {
    IMAGES.with(|c| {
        c.borrow_mut()
            .entry(hash(bytes))
            .or_insert_with(|| {
                let img = image::load_from_memory(bytes).ok()?.to_rgba8();
                Some(Arc::new(Image {
                    width: img.width(),
                    height: img.height(),
                    pixels: img.pixels().map(|p| p.0).collect(),
                }))
            })
            .clone()
    })
}

/// A material ready to be drawn.
#[derive(Debug, Clone)]
struct Painted {
    color: [f32; 4],
    surface: Surface,
}

impl Painted {
    fn new(m: &Material) -> Painted {
        let image = |name: &str| m.texture(name).and_then(|b| decoded(&b));
        Painted {
            color: m.color(),
            surface: Surface {
                diffuse: m.diffuse,
                ambient: m.ambient,
                emissive: m.emissive,
                specular: m.specular,
                exponent: m.exponent as f32,
                image: m.diffuse_map.as_deref().and_then(image),
                relief: m.second_map.as_ref().and_then(|(kind, name)| {
                    let i = image(name)?;
                    Some(match kind {
                        MapKind::Normal => Relief::Normal(i),
                        MapKind::Reflection => Relief::Reflection(i),
                    })
                }),
                frame: Placement::default(),
            },
        }
    }
}

/// Paints meshes in the materials of `doc`'s objects while a scene is put together. A
/// definition holds its images, so each is looked at once for a scene, not once for every
/// body that shows it.
pub struct Painter<'a> {
    doc: &'a Document,
    seen: RefCell<HashMap<*const str, Option<Painted>>>,
}

impl<'a> Painter<'a> {
    pub fn new(doc: &'a Document) -> Painter<'a> {
        Painter {
            doc,
            seen: RefCell::default(),
        }
    }

    /// Draws `m` in the material of `o` (ADR-0287) and says whether it has one. The images
    /// stay where they are in the coordinates that `frame` places; a see-through body stays
    /// at least so.
    pub fn paint(&self, m: &mut Mesh, o: &Object, frame: &Placement) -> bool {
        let Some(text) = st::material_text(self.doc, o) else {
            return false;
        };
        let look = self
            .seen
            .borrow_mut()
            .entry(std::ptr::from_ref(text))
            .or_insert_with(|| {
                LOOKS.with(|l| {
                    l.borrow_mut()
                        .entry(hash(text))
                        .or_insert_with(|| {
                            let m: Material = serde_json::from_str(text).ok()?;
                            Some(Painted::new(&m))
                        })
                        .clone()
                })
            })
            .clone();
        let Some(p) = look else { return false };
        let alpha = m.color[3] * p.color[3];
        m.color = [p.color[0], p.color[1], p.color[2], alpha];
        m.surface = Some(Surface {
            frame: frame.inverse(),
            ..p.surface
        });
        true
    }
}

/// What the style editor is editing.
#[derive(Debug, Clone, Default)]
pub enum Editing {
    #[default]
    Nothing,
    /// A library material or hatch, by id (none: a new one), or a document object's own copy.
    Material {
        target: Target,
        name: String,
        material: Material,
    },
    Hatch {
        target: Target,
        name: String,
        hatch: Hatch,
    },
}

/// Where the editor's OK goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    New,
    Library(ObjectId),
    /// A document object's own copy (HPRJ-075, HDOC-045).
    Own(ObjectId),
}

/// The styles of a window: the list of the Style library, and the editor.
#[derive(Default)]
pub struct StylePanel {
    pub editing: Editing,
    /// The style chosen in the list.
    pub selected: Option<ObjectId>,
    pub message: Option<String>,
    /// The edited material on a ball, as long as it stays as it is.
    preview: Option<(Material, egui::TextureHandle)>,
}

impl std::fmt::Debug for StylePanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A picture on the graphics card has nothing to print.
        f.debug_struct("StylePanel")
            .field("editing", &self.editing)
            .field("selected", &self.selected)
            .field("message", &self.message)
            .finish_non_exhaustive()
    }
}

/// Whose objects styles are assigned to and edited in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Home {
    /// The open library's parts and their windows.
    Library,
    /// The project's documents (HPRJ-075, HDOC-045).
    Project,
    /// This nailboard or cable drawing alone (HDOC-045).
    Drawing(ObjectId),
}

impl Home {
    fn doc(self, s: &AppState) -> Option<&Document> {
        match self {
            Home::Library => s.library_doc().ok(),
            Home::Project | Home::Drawing(_) => s.project_doc().ok(),
        }
    }

    /// The styles of the window in front.
    fn panel(self, s: &mut AppState) -> Option<&mut StylePanel> {
        match self {
            Home::Library => s.harness_window.as_mut().map(|w| &mut w.styles),
            Home::Project => s.harness_panel.as_mut().map(|p| &mut p.styles),
            Home::Drawing(_) => Some(&mut s.board_styles),
        }
    }

    pub fn commit(self, s: &mut AppState, changes: Vec<Change>) -> Result<(), String> {
        match self {
            Home::Library => s.library_commit("Assign style", changes),
            Home::Project => s.harness_project_commit("Assign style", changes),
            Home::Drawing(board) => s.commit_drawing_style(board, changes),
        }
    }

    /// The names of the styles of class `class` to choose from: a project offers the open
    /// library's beside its own.
    fn styles(self, s: &AppState, class: &str) -> Vec<String> {
        let library = s.library_doc().ok();
        let mut names: Vec<String> = self
            .doc(s)
            .into_iter()
            .chain(library)
            .flat_map(|d| st::styles(d, class))
            .map(|o| o.text(st::NAME_KEY).to_string())
            .collect();
        names.sort();
        names.dedup();
        names
    }
}

impl AppState {
    /// OK in the style editor: a new style, a library style saved, or a document object's
    /// own copy.
    pub fn save_style(&mut self, editing: &Editing) -> Result<(), String> {
        match editing {
            Editing::Nothing => Ok(()),
            Editing::Material {
                target,
                name,
                material,
                ..
            } => {
                material.check()?;
                self.save_style_to(*target, st::MATERIAL_CLASS, name, material, |id, m| {
                    st::edit_own_material(id, m)
                })
            }
            Editing::Hatch {
                target,
                name,
                hatch,
            } => {
                hatch.check()?;
                self.save_style_to(*target, st::HATCH_CLASS, name, hatch, |id, h| {
                    st::edit_own_hatch(id, h)
                })
            }
        }
    }

    fn save_style_to<T: serde::Serialize>(
        &mut self,
        target: Target,
        class: &str,
        name: &str,
        def: &T,
        own: impl Fn(ObjectId, &T) -> Result<Change, String>,
    ) -> Result<(), String> {
        match target {
            Target::New => {
                let lib = self
                    .harness_library
                    .as_ref()
                    .ok_or("Open a harness library first")?;
                let (_, c) = st::create(&lib.db.session.doc, lib.db.root, class, name, def)?;
                self.library_commit("Create style", vec![c])
            }
            Target::Library(id) => self.library_commit("Edit style", vec![st::save(id, def)]),
            Target::Own(id) => {
                let c = own(id, def)?;
                let o = self.project_doc()?.get(id).ok_or("No such object")?;
                let home = match o.parent {
                    Some(board) if o.class == st::DRAWING_CLASS => Home::Drawing(board),
                    _ => Home::Project,
                };
                home.commit(self, vec![c])
            }
        }
    }
}

impl AppState {
    /// Assigns style `name` of class `class` to object `id` of `home`; one a project lacks
    /// is brought from the library, whose own is not changed by editing it here.
    pub fn assign_style(
        &mut self,
        home: Home,
        id: ObjectId,
        class: &str,
        name: &str,
    ) -> Result<(), String> {
        let doc = home.doc(self).ok_or("No project")?;
        let o = doc.get(id).ok_or("No such object")?;
        let mut cs = st::assign(o, class, name);
        if home != Home::Library
            && let Ok(library) = self.library_doc()
        {
            cs.extend(st::bring(doc, library, class, name));
        }
        home.commit(self, cs)
    }

    /// Object `of` gets a hatch of its own on drawing `board`, or loses it (HDOC-045).
    pub fn set_drawing_hatch(
        &mut self,
        board: ObjectId,
        of: ObjectId,
        own: bool,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let change = match st::on_drawing(doc, board, of) {
            None if own => st::add_to_drawing(doc, board, of)?,
            Some(here) if !own => Change::Remove(here.id),
            _ => return Ok(()),
        };
        self.commit_drawing_style(board, vec![change])
    }

    /// `changes` to the styles of drawing `board`, which is drawn again. A hatch changes how
    /// many elements an object has, so the selection goes to all the objects' elements.
    fn commit_drawing_style(
        &mut self,
        board: ObjectId,
        changes: Vec<Change>,
    ) -> Result<(), String> {
        use seized_core::harness_board::source_of;
        let chosen: Vec<ObjectId> = {
            let doc = self.project_doc()?;
            let ids = self.element_selection.ids.iter();
            ids.filter_map(|e| source_of(doc.get(*e)?)).collect()
        };
        self.board_step(board, "Assign style", |_, _| Ok(changes))?;
        let page = self.board_page(board)?;
        if self.element_selection.page == Some(page) {
            self.element_selection.ids = seized_core::graphics::elements(self.project_doc()?, page)
                .into_iter()
                .filter(|e| source_of(e).is_some_and(|s| chosen.contains(&s)))
                .map(|e| e.id)
                .collect();
        }
        Ok(())
    }

    /// Browse at a material's textures (HLIB-038): the chosen image is embedded in the
    /// material being edited, in place of one of the same name.
    fn browse_texture(&mut self, home: Home) -> Result<(), String> {
        let Some(path) = self
            .picker
            .open_file(&self.projects_dir, crate::picker::FileKind::Image)
        else {
            return Ok(());
        };
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        // What the program cannot draw is refused here, not found out in the scene.
        decoded(&bytes).ok_or_else(|| {
            let why = self.i18n.tr("The image cannot be read");
            format!("{}: {why}", path.display())
        })?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(Editing::Material { material, .. }) = home.panel(self).map(|p| &mut p.editing) {
            material.textures.retain(|t| t.name != name);
            material.textures.push(st::Texture {
                name,
                data: seized_core::base64::encode(&bytes),
            });
        }
        Ok(())
    }
}

/// The Style library page (HLIB-038, HLIB-039): its materials and hatches with Edit, Copy
/// and Delete, Create, and the open editor.
pub fn library_panel(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    p: &mut StylePanel,
    asks: &mut Vec<Ask>,
) {
    for (class, label) in [
        (st::MATERIAL_CLASS, "Materials"),
        (st::HATCH_CLASS, "Hatches"),
    ] {
        ui.strong(i.tr(label));
        for o in st::styles(doc, class) {
            ui.horizontal(|ui| {
                let name = o.text(st::NAME_KEY);
                let r = ui.selectable_label(p.selected == Some(o.id), name);
                if r.clicked() {
                    p.selected = Some(o.id);
                    r.request_focus();
                }
                let del = r.has_focus()
                    && p.selected == Some(o.id)
                    && ui.input(|k| k.key_pressed(egui::Key::Delete));
                if r.double_clicked() {
                    p.editing = editing_for(o, Target::Library(o.id));
                }
                commands(ui, i, o, p, asks);
                r.context_menu(|ui| commands(ui, i, o, p, asks));
                if del {
                    asks.push(delete(o.id));
                }
            });
        }
    }
    ui.horizontal(|ui| {
        ui.label(i.tr("Create"));
        if ui.button(i.tr("Material")).clicked() {
            p.editing = Editing::Material {
                target: Target::New,
                name: String::new(),
                material: Material::default(),
            };
        }
        if ui.button(i.tr("Hatch")).clicked() {
            p.editing = Editing::Hatch {
                target: Target::New,
                name: String::new(),
                hatch: Hatch::default(),
            };
        }
    });
    editor(ui, i, Home::Library, p, asks);
}

/// The hatch of object `o` on drawing `board` alone (HDOC-045): whether it has one there, its
/// choice and its editor. Nothing for what is drawn without a hatch.
pub fn drawing_hatch(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    board: ObjectId,
    o: &Object,
    p: &mut StylePanel,
    asks: &mut Vec<Ask>,
) {
    use seized_core::harness_doc as hd;
    use seized_core::harness_paths::PathKind;
    let hatched = o.class == seized_core::harness_protection::CLASS
        || (o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) != PathKind::Wire.key());
    if !hatched {
        return;
    }
    let i = &state.i18n;
    let here = st::on_drawing(doc, board, o.id);
    let mut own = here.is_some();
    if ui
        .checkbox(&mut own, i.tr("Own hatch on this drawing"))
        .changed()
    {
        let of = o.id;
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_drawing_hatch(board, of, own)
        }));
    }
    if let Some(here) = here {
        // What was being edited for another object goes with its selection.
        if let Editing::Material { target, .. } | Editing::Hatch { target, .. } = &p.editing
            && *target != Target::Own(here.id)
        {
            p.editing = Editing::Nothing;
        }
        let home = Home::Drawing(board);
        style_row(ui, i, state, home, here, st::HATCH_CLASS, Some(p), asks);
        editor(ui, i, home, p, asks);
    }
}

fn delete(id: ObjectId) -> Ask {
    Box::new(move |s: &mut AppState| s.library_commit("Delete style", vec![Change::Remove(id)]))
}

/// Edit, Copy and Delete of style `o` of the library, beside its name and in its context
/// menu, which closes by itself at a click.
fn commands(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &Object,
    p: &mut StylePanel,
    asks: &mut Vec<Ask>,
) {
    let id = o.id;
    if ui.small_button(i.tr("Edit")).clicked() {
        p.editing = editing_for(o, Target::Library(id));
    }
    if ui.small_button(i.tr("Copy")).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            let (_, c) = st::copy(s.library_doc()?, id)?;
            s.library_commit("Copy style", vec![c])
        }));
    }
    if ui.small_button(i.tr("Delete")).clicked() {
        asks.push(delete(id));
    }
}

/// The editor of style object `o` (a library style or its copy to give a document object).
pub fn editing_for(o: &Object, target: Target) -> Editing {
    let name = o.text(st::NAME_KEY).to_string();
    if o.class == st::MATERIAL_CLASS {
        Editing::Material {
            target,
            name,
            material: st::material(o).unwrap_or_default(),
        }
    } else {
        Editing::Hatch {
            target,
            name,
            hatch: st::hatch(o).unwrap_or_default(),
        }
    }
}

fn rgb(ui: &mut egui::Ui, label: &str, c: &mut [f32; 3]) {
    let l = ui.label(label).id;
    ui.color_edit_button_rgb(c).labelled_by(l);
    ui.end_row();
}

/// The open editor (HLIB-038, HLIB-039, HPRJ-075, HDOC-045): its fields, live preview and
/// OK / Cancel.
pub fn editor(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    home: Home,
    p: &mut StylePanel,
    asks: &mut Vec<Ask>,
) {
    let mut done = None;
    match &mut p.editing {
        Editing::Nothing => return,
        Editing::Material {
            target,
            name,
            material: m,
        } => {
            ui.separator();
            ui.strong(i.tr("Material"));
            egui::Grid::new("material_editor").show(ui, |ui| {
                let l = ui.label(i.tr("Name")).id;
                ui.add_enabled(*target == Target::New, text_field(name, 180.0))
                    .labelled_by(l);
                ui.end_row();
                rgb(ui, i.tr("Diffuse color"), &mut m.diffuse);
                rgb(ui, i.tr("Ambient color"), &mut m.ambient);
                rgb(ui, i.tr("Emissive color"), &mut m.emissive);
                rgb(ui, i.tr("Specular color"), &mut m.specular);
                let l = ui.label(i.tr("Specular exponent")).id;
                ui.add(egui::DragValue::new(&mut m.exponent).range(0.0..=128.0))
                    .labelled_by(l);
                ui.end_row();
                let l = ui.label(i.tr("Transparency")).id;
                ui.add(egui::Slider::new(&mut m.transparency, 0.0..=1.0))
                    .labelled_by(l);
                ui.end_row();
            });
            ui.label(i.tr("Textures"));
            let mut remove = None;
            for (k, t) in m.textures.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(&t.name);
                    if ui.small_button(i.tr("Delete")).clicked() {
                        remove = Some(k);
                    }
                });
            }
            if let Some(k) = remove {
                let gone = m.textures.remove(k).name;
                if m.diffuse_map.as_ref() == Some(&gone) {
                    m.diffuse_map = None;
                }
                if m.second_map.as_ref().is_some_and(|(_, n)| *n == gone) {
                    m.second_map = None;
                }
            }
            if ui.button(i.tr("Browse…")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    let done = s.browse_texture(home);
                    if let Some(p) = home.panel(s) {
                        p.message = done.err();
                    }
                    Ok(())
                }));
            }
            let names: Vec<String> = m.textures.iter().map(|t| t.name.clone()).collect();
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Diffuse map")).id;
                egui::ComboBox::from_id_salt("diffuse_map")
                    .selected_text(m.diffuse_map.clone().unwrap_or_default())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut m.diffuse_map, None, i.tr("None"));
                        for n in &names {
                            ui.selectable_value(&mut m.diffuse_map, Some(n.clone()), n);
                        }
                    })
                    .response
                    .labelled_by(l);
            });
            ui.horizontal(|ui| {
                for (kind, label) in [
                    (MapKind::Normal, "Normal map"),
                    (MapKind::Reflection, "Reflection map"),
                ] {
                    let l = ui.label(i.tr(label)).id;
                    let current = m
                        .second_map
                        .as_ref()
                        .filter(|(k, _)| *k == kind)
                        .map(|(_, n)| n.clone());
                    egui::ComboBox::from_id_salt(label)
                        .selected_text(current.clone().unwrap_or_default())
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(current.is_none(), i.tr("None"))
                                .clicked()
                                && current.is_some()
                            {
                                m.second_map = None;
                            }
                            for n in &names {
                                if ui
                                    .selectable_label(current.as_ref() == Some(n), n)
                                    .clicked()
                                {
                                    // HLIB-038: a normal map or a reflection map, not both.
                                    m.second_map = Some((kind, n.clone()));
                                }
                            }
                        })
                        .response
                        .labelled_by(l);
                }
            });
            ball(ui, i, m, &mut p.preview);
        }
        Editing::Hatch {
            target,
            name,
            hatch: h,
        } => {
            ui.separator();
            ui.strong(i.tr("Hatch"));
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name")).id;
                ui.add_enabled(*target == Target::New, text_field(name, 180.0))
                    .labelled_by(l);
            });
            let mut on = h.outline.is_some();
            if ui.checkbox(&mut on, i.tr("Outline")).changed() {
                h.outline = on.then_some(Outline {
                    shape: st::OutlineShape::Circle,
                    distance: 10.0,
                    width: 3.0,
                    height: 3.0,
                    thickness: 0.25,
                    offset: 1.0,
                    baseline: false,
                });
            }
            if let Some(o) = &mut h.outline {
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("outline_shape")
                        .selected_text(i.tr(o.shape.label()))
                        .show_ui(ui, |ui| {
                            for s in st::OutlineShape::ALL {
                                ui.selectable_value(&mut o.shape, s, i.tr(s.label()));
                            }
                        })
                        .response
                        .accessible_name(i.tr("Outline"));
                    for (label, v) in [
                        ("Distance", &mut o.distance),
                        ("Width", &mut o.width),
                        ("Height", &mut o.height),
                        ("Thickness", &mut o.thickness),
                        ("Offset", &mut o.offset),
                    ] {
                        let l = ui.label(i.tr(label)).id;
                        ui.add(egui::DragValue::new(v).speed(0.1).range(0.0..=1000.0))
                            .labelled_by(l);
                    }
                    ui.checkbox(&mut o.baseline, i.tr("Baseline"));
                });
            }
            for (label, line) in [("First line", &mut h.first), ("Second line", &mut h.second)] {
                let mut on = line.is_some();
                if ui.checkbox(&mut on, i.tr(label)).changed() {
                    *line = on.then_some(HatchLine {
                        angle: 45.0,
                        distance: 3.0,
                        thickness: 0.18,
                        offset: 0.0,
                    });
                }
                if let Some(l) = line {
                    ui.horizontal_wrapped(|ui| {
                        for (label, v, lo, hi) in [
                            ("Angle", &mut l.angle, -180.0, 180.0),
                            ("Distance", &mut l.distance, 0.0, 1000.0),
                            ("Thickness", &mut l.thickness, 0.0, 10.0),
                            ("Offset", &mut l.offset, -1000.0, 1000.0),
                        ] {
                            let l = ui.label(i.tr(label)).id;
                            ui.add(egui::DragValue::new(v).speed(0.1).range(lo..=hi))
                                .labelled_by(l);
                        }
                    });
                }
            }
            // The live preview over a rectangle standing for the path.
            let (r, painter) = ui.allocate_painter(egui::vec2(300.0, 80.0), egui::Sense::hover());
            let rect = r.rect;
            painter.rect_filled(rect, 0.0, egui::Color32::WHITE);
            let k = rect.width() / 110.0;
            let to = |p: seized_geom::Point| {
                egui::pos2(
                    rect.left() + (p.x as f32 + 5.0) * k,
                    rect.center().y - p.y as f32 * k,
                )
            };
            for (s, thick) in st::preview(h) {
                let stroke = egui::Stroke::new((thick as f32 * k).max(1.0), egui::Color32::BLACK);
                match s {
                    seized_geom::Shape::Circle { center, radius } => {
                        painter.circle_stroke(to(center), radius as f32 * k, stroke);
                    }
                    other => {
                        for run in other.flatten(0.1) {
                            painter
                                .add(egui::Shape::line(run.into_iter().map(to).collect(), stroke));
                        }
                    }
                }
            }
        }
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("OK")).clicked() {
            done = Some(true);
        }
        if ui.button(i.tr("Cancel")).clicked() {
            done = Some(false);
        }
    });
    if let Some(m) = &p.message {
        ui.colored_label(ui.visuals().warn_fg_color, m);
    }
    match done {
        Some(true) => {
            let editing = p.editing.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                // What cannot be saved stays in the editor, with the reason.
                let done = s.save_style(&editing);
                let Some(p) = home.panel(s) else { return done };
                if done.is_ok() {
                    p.editing = Editing::Nothing;
                }
                p.message = done.err();
                Ok(())
            }));
        }
        Some(false) => {
            p.editing = Editing::Nothing;
            p.message = None;
        }
        None => {}
    }
}

/// The live preview of a material (HLIB-038): a ball in it, over a checker so that
/// transparency shows.
fn ball(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    m: &Material,
    drawn: &mut Option<(Material, egui::TextureHandle)>,
) {
    const SIZE: u32 = 96;
    if drawn.as_ref().is_none_or(|(of, _)| of != m) {
        let look = Painted::new(m);
        let img = look.surface.ball(SIZE, look.color[3]);
        let size = [SIZE as usize; 2];
        let img = egui::ColorImage::from_rgba_unmultiplied(size, img.pixels.as_flattened());
        let t = ui
            .ctx()
            .load_texture("material_preview", img, egui::TextureOptions::LINEAR);
        *drawn = Some((m.clone(), t));
    }
    let Some((_, t)) = drawn else { return };
    let (r, painter) = ui.allocate_painter(egui::Vec2::splat(SIZE as f32), egui::Sense::hover());
    let cell = r.rect.width() / 6.0;
    for k in 0..36 {
        let (x, y) = (k % 6, k / 6);
        let at = r.rect.min + egui::vec2(x as f32, y as f32) * cell;
        let g = if (x + y) % 2 == 0 { 200 } else { 120 };
        let square = egui::Rect::from_min_size(at, egui::Vec2::splat(cell));
        painter.rect_filled(square, 0.0, egui::Color32::from_gray(g));
    }
    let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(t.id(), r.rect, whole, egui::Color32::WHITE);
    r.on_hover_text(i.tr("Preview"));
}

/// The row of the material or hatch (`class`) of object `o` of `home` (HLIB-038, HLIB-039,
/// HPRJ-075): the style chosen by its name, Edit (an own copy, where `edit` holds the
/// editor) and Reset.
#[allow(clippy::too_many_arguments)]
pub fn style_row(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    state: &AppState,
    home: Home,
    o: &Object,
    class: &'static str,
    edit: Option<&mut StylePanel>,
    asks: &mut Vec<Ask>,
) {
    let id = o.id;
    let hatch = class == st::HATCH_CLASS;
    let (name, own) = st::assigned(o, class);
    let current = if own { i.tr("(own)") } else { name };
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(if hatch { "Hatch" } else { "Material" })).id;
        egui::ComboBox::from_id_salt(("style_row", class, id))
            .selected_text(current)
            .show_ui(ui, |ui| {
                for n in home.styles(state, class) {
                    if ui.selectable_label(!own && name == n, &n).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.assign_style(home, id, class, &n)
                        }));
                    }
                }
            })
            .response
            .labelled_by(l);
        if let Some(panel) = edit
            && let Some(doc) = home.doc(state)
            && ui.small_button(i.tr("Edit")).clicked()
        {
            let target = Target::Own(id);
            panel.editing = if hatch {
                Editing::Hatch {
                    target,
                    name: name.to_string(),
                    hatch: st::hatch_of(doc, o).unwrap_or_default(),
                }
            } else {
                Editing::Material {
                    target,
                    name: name.to_string(),
                    material: st::material_of(doc, o).unwrap_or_default(),
                }
            };
        }
        let reset = st::reset(o, class);
        if !reset.is_empty() && ui.small_button(i.tr("Reset")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| home.commit(s, reset)));
        }
    });
}
