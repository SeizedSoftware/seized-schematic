//! The style library's materials and hatches (T10.29, ADR-0164; spec HLIB-038, HLIB-039,
//! HPRJ-075, HDOC-045): the Style library panel (Create, Edit, Copy, Delete), the material
//! and hatch editors with their previews, the material row of a selected object with Reset,
//! and materials painted onto meshes (colour, transparency, a diffuse map baked in).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_style::{self as st, Hatch, HatchLine, MapKind, Material, Outline};
use seized_core::object::{Document, Object, ObjectId};
use seized_geom::texture::Image;
use seized_geom::view3d::Mesh;

use crate::harness_library_ui::Ask;
use crate::state::AppState;
use crate::widgets::text_field;

thread_local! {
    /// Decoded texture images by their embedded data's hash: decoding each frame would be
    /// slow, and a texture's data never changes under its hash.
    static IMAGES: RefCell<HashMap<u64, Option<Rc<Image>>>> = RefCell::new(HashMap::new());
}

fn decoded(bytes: &[u8]) -> Option<Rc<Image>> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    let key = h.finish();
    IMAGES.with(|c| {
        c.borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                let img = image::load_from_memory(bytes).ok()?.to_rgba8();
                Some(Rc::new(Image {
                    width: img.width(),
                    height: img.height(),
                    pixels: img.pixels().map(|p| p.0).collect(),
                }))
            })
            .clone()
    })
}

/// Mesh `m` drawn in material `mat` (ADR-0164): its colour and transparency, its diffuse
/// map baked into the vertices.
pub fn paint(m: &mut Mesh, mat: &Material) {
    m.color = mat.color();
    if let Some(img) = mat.diffuse_image().and_then(|b| decoded(&b)) {
        seized_geom::texture::bake(m, &img);
    }
}

/// What the style editor is editing.
#[derive(Debug, Default)]
pub enum Editing {
    #[default]
    Nothing,
    /// A library material or hatch, by id (none: a new one), or a document object's own copy.
    Material {
        target: Target,
        name: String,
        material: Material,
        texture_file: String,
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

/// The Style library panel's state.
#[derive(Debug, Default)]
pub struct StylePanel {
    pub editing: Editing,
    pub message: Option<String>,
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
                commit_project(self, vec![c])
            }
        }
    }
}

/// The Style library panel (HLIB-038, HLIB-039): its materials and hatches with Edit, Copy
/// and Delete, Create, and the open editor.
pub fn library_panel(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    p: &mut StylePanel,
    asks: &mut Vec<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Style library"))
        .id_salt("style_library")
        .show(ui, |ui| {
            for (class, label) in [
                (st::MATERIAL_CLASS, "Materials"),
                (st::HATCH_CLASS, "Hatches"),
            ] {
                ui.strong(i.tr(label));
                for o in st::styles(doc, class) {
                    let id = o.id;
                    ui.horizontal(|ui| {
                        ui.label(o.text(st::NAME_KEY));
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
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.library_commit("Delete style", vec![Change::Remove(id)])
                            }));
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
                        texture_file: String::new(),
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
            editor(ui, i, p, asks);
        });
}

/// The editor of style object `o` (a library style or its copy to give a document object).
pub fn editing_for(o: &Object, target: Target) -> Editing {
    let name = o.text(st::NAME_KEY).to_string();
    if o.class == st::MATERIAL_CLASS {
        Editing::Material {
            target,
            name,
            material: st::material(o).unwrap_or_default(),
            texture_file: String::new(),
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
    ui.label(label);
    ui.color_edit_button_rgb(c);
    ui.end_row();
}

/// The open editor (HLIB-038, HLIB-039, HPRJ-075, HDOC-045): its fields, live preview and
/// OK / Cancel.
pub fn editor(ui: &mut egui::Ui, i: &crate::i18n::I18n, p: &mut StylePanel, asks: &mut Vec<Ask>) {
    let mut done = None;
    match &mut p.editing {
        Editing::Nothing => return,
        Editing::Material {
            target,
            name,
            material: m,
            texture_file,
        } => {
            ui.separator();
            ui.strong(i.tr("Material"));
            egui::Grid::new("material_editor").show(ui, |ui| {
                ui.label(i.tr("Name"));
                ui.add_enabled(*target == Target::New, text_field(name, 180.0));
                ui.end_row();
                rgb(ui, i.tr("Diffuse color"), &mut m.diffuse);
                rgb(ui, i.tr("Ambient color"), &mut m.ambient);
                rgb(ui, i.tr("Emissive color"), &mut m.emissive);
                rgb(ui, i.tr("Specular color"), &mut m.specular);
                ui.label(i.tr("Specular exponent"));
                ui.add(egui::DragValue::new(&mut m.exponent).range(0.0..=128.0));
                ui.end_row();
                ui.label(i.tr("Transparency"));
                ui.add(egui::Slider::new(&mut m.transparency, 0.0..=1.0));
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
            ui.horizontal(|ui| {
                ui.add(text_field(texture_file, 160.0));
                if ui.button(i.tr("Browse")).clicked() {
                    let path = std::path::PathBuf::from(texture_file.trim());
                    match std::fs::read(&path) {
                        Ok(bytes) => m.textures.push(st::Texture {
                            name: path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                            data: seized_core::base64::encode(&bytes),
                        }),
                        Err(e) => p.message = Some(format!("{}: {e}", path.display())),
                    }
                }
            });
            let names: Vec<String> = m.textures.iter().map(|t| t.name.clone()).collect();
            ui.horizontal(|ui| {
                ui.label(i.tr("Diffuse map"));
                egui::ComboBox::from_id_salt("diffuse_map")
                    .selected_text(m.diffuse_map.clone().unwrap_or_default())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut m.diffuse_map, None, i.tr("None"));
                        for n in &names {
                            ui.selectable_value(&mut m.diffuse_map, Some(n.clone()), n);
                        }
                    });
            });
            ui.horizontal(|ui| {
                for (kind, label) in [
                    (MapKind::Normal, "Normal map"),
                    (MapKind::Reflection, "Reflection map"),
                ] {
                    ui.label(i.tr(label));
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
                        });
                }
            });
            // The live preview: the colour as drawn, over a checker so transparency shows.
            let (r, painter) = ui.allocate_painter(egui::vec2(120.0, 40.0), egui::Sense::hover());
            let rect = r.rect;
            for k in 0..6 {
                let x = rect.left() + rect.width() * k as f32 / 6.0;
                let cell = egui::Rect::from_min_size(
                    egui::pos2(x, rect.top()),
                    egui::vec2(rect.width() / 6.0, rect.height()),
                );
                let g = if k % 2 == 0 { 200 } else { 120 };
                painter.rect_filled(cell, 0.0, egui::Color32::from_gray(g));
            }
            let [cr, cg, cb, ca] = m.color();
            painter.rect_filled(
                rect,
                4.0,
                egui::Color32::from_rgba_unmultiplied(
                    (cr * 255.0) as u8,
                    (cg * 255.0) as u8,
                    (cb * 255.0) as u8,
                    (ca * 255.0) as u8,
                ),
            );
        }
        Editing::Hatch {
            target,
            name,
            hatch: h,
        } => {
            ui.separator();
            ui.strong(i.tr("Hatch"));
            ui.horizontal(|ui| {
                ui.label(i.tr("Name"));
                ui.add_enabled(*target == Target::New, text_field(name, 180.0));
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
                        });
                    for (label, v) in [
                        ("Distance", &mut o.distance),
                        ("Width", &mut o.width),
                        ("Height", &mut o.height),
                        ("Thickness", &mut o.thickness),
                        ("Offset", &mut o.offset),
                    ] {
                        ui.label(i.tr(label));
                        ui.add(egui::DragValue::new(v).speed(0.1).range(0.0..=1000.0));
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
                            ui.label(i.tr(label));
                            ui.add(egui::DragValue::new(v).speed(0.1).range(lo..=hi));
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
            let editing = std::mem::take(&mut p.editing);
            asks.push(Box::new(move |s: &mut AppState| s.save_style(&editing)));
        }
        Some(false) => p.editing = Editing::Nothing,
        None => {}
    }
}

/// The material row of object `o` (HLIB-038, HPRJ-075): the material it shows, chosen among
/// `doc`'s styles, Edit (its own copy, in documents: `edit` holds the editor) and Reset.
/// `commit` applies the changes to the document `o` lives in.
pub fn material_row(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    o: &Object,
    edit: Option<&mut StylePanel>,
    asks: &mut Vec<Ask>,
    commit: fn(&mut AppState, Vec<Change>) -> Result<(), String>,
) {
    let id = o.id;
    let current = if o.get(st::OWN_MATERIAL_KEY).is_some() {
        i.tr("(own)").to_string()
    } else {
        o.text(st::MATERIAL_KEY).to_string()
    };
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Material")).id;
        egui::ComboBox::from_id_salt(("material_row", id))
            .selected_text(current)
            .show_ui(ui, |ui| {
                for m in st::styles(doc, st::MATERIAL_CLASS) {
                    let name = m.text(st::NAME_KEY).to_string();
                    if ui
                        .selectable_label(o.text(st::MATERIAL_KEY) == name, &name)
                        .clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            commit(s, vec![st::assign_material(id, &name)])
                        }));
                    }
                }
            })
            .response
            .labelled_by(l);
        if let Some(panel) = edit
            && ui.small_button(i.tr("Edit")).clicked()
        {
            panel.editing = Editing::Material {
                target: Target::Own(id),
                name: String::new(),
                material: st::material_of(doc, o).unwrap_or_default(),
                texture_file: String::new(),
            };
        }
        let reset = st::reset_material(o);
        if !reset.is_empty() && ui.small_button(i.tr("Reset")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| commit(s, reset)));
        }
    });
}

/// Commits `changes` to the open project (a document object's material).
pub fn commit_project(s: &mut AppState, changes: Vec<Change>) -> Result<(), String> {
    s.harness_project_commit("Material", changes)
}

/// Commits `changes` to the open library (a 3D window object's material).
pub fn commit_library(s: &mut AppState, changes: Vec<Change>) -> Result<(), String> {
    s.library_commit("Material", changes)
}
