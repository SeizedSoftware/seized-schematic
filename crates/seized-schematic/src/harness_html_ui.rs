//! Export to an HTML file (HPRJ-051): the dialog that asks which 3D documents go into the
//! file and what comes with them, and the page's data taken from the project.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::harness_cutting as hc;
use seized_core::harness_doc as hd;
use seized_core::harness_doc_exchange as hx;
use seized_core::harness_exchange_prefs as xp;
use seized_core::harness_groups as hg;
use seized_core::harness_instructions as hi;
use seized_core::harness_paths::PathKind;
use seized_core::harness_prefs::HTML_DIR_SETTING;
use seized_core::harness_project as hpj;
use seized_core::harness_rich as rich;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::saved_views3d as sv;
use seized_core::value::Value;
use seized_geom::view3d::{Camera, Vec3, v3};
use seized_io::html3d;

use crate::state::AppState;
use crate::widgets::text_field;

/// The dialog's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HtmlExport {
    pub name: String,
    pub location: String,
    pub documents: BTreeSet<ObjectId>,
    pub message: Option<String>,
    pub what: Contents,
}

/// What goes into the file beside the models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contents {
    pub views: bool,
    pub instructions: bool,
}

impl Default for Contents {
    fn default() -> Self {
        Contents {
            views: true,
            instructions: true,
        }
    }
}

/// The numbers the page knows a document's objects by, and what its cutting planes need.
struct Numbers<'a> {
    of: BTreeMap<ObjectId, usize>,
    /// Each placement's box: the planes' sliders span what is shown of them.
    boxes: &'a [(ObjectId, Vec3, Vec3)],
}

/// What a view or a step restores of a scene.
struct Kept<'a> {
    camera: Option<Camera>,
    hidden: Option<Vec<ObjectId>>,
    lit: Option<Vec<ObjectId>>,
    cutting: Option<&'a str>,
}

impl Numbers<'_> {
    fn list(&self, ids: &[ObjectId]) -> Vec<usize> {
        ids.iter()
            .filter_map(|id| self.of.get(id).copied())
            .collect()
    }

    /// `kept` as the page takes it. `hidden` are the objects hidden where it does not say.
    fn scene(&self, name: &str, kept: &Kept, hidden: &[ObjectId]) -> html3d::Scene {
        let off = kept.hidden.as_deref().unwrap_or(hidden);
        html3d::Scene {
            name: name.to_string(),
            camera: kept.camera.as_ref().map(html3d::Eye::from),
            hidden: kept.hidden.as_deref().map(|v| self.list(v)),
            lit: kept.lit.as_deref().map(|v| self.list(v)),
            planes: kept.cutting.and_then(hc::copied).map(|(on, planes)| {
                if on {
                    self.planes(&planes, off)
                } else {
                    Vec::new()
                }
            }),
        }
    }

    fn planes(&self, planes: &[hc::Plane], hidden: &[ObjectId]) -> Vec<[f64; 4]> {
        let around = self
            .boxes
            .iter()
            .filter(|(id, ..)| !hidden.contains(id))
            .map(|(_, lo, hi)| (*lo, *hi))
            .reduce(union);
        let Some((lo, hi)) = around else {
            return Vec::new();
        };
        planes
            .iter()
            .map(|p| {
                let [x, y, z] = p.normal;
                [x, y, z, hc::offset(p, lo, hi)]
            })
            .collect()
    }
}

fn union(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> (Vec3, Vec3) {
    let (lo, hi) = (a.0, a.1);
    (
        v3(lo.x.min(b.0.x), lo.y.min(b.0.y), lo.z.min(b.0.z)),
        v3(hi.x.max(b.1.x), hi.y.max(b.1.y), hi.z.max(b.1.z)),
    )
}

/// The 3D documents of the project with their variants' names, in the structure's order.
fn documents(doc: &Document) -> Vec<(String, Vec<&Object>)> {
    hpj::variants(doc)
        .into_iter()
        .map(|v| {
            let of = hpj::Flavour::of(doc)
                .groups()
                .iter()
                .filter(|k| k.is_3d())
                .flat_map(|k| hpj::documents(doc, v.id, *k))
                .collect();
            (v.text(hpj::NAME_KEY).to_string(), of)
        })
        .collect()
}

impl AppState {
    /// Opens the dialog with `chosen` ticked; the file is named after the only one of them,
    /// else after the project.
    pub fn start_harness_html(&mut self, chosen: &[ObjectId]) -> Result<(), String> {
        let doc = self.project_doc()?;
        let name = match chosen {
            [one] => doc
                .get(*one)
                .map_or_else(String::new, |o| o.text(hpj::NAME_KEY).to_string()),
            _ => self.project_name(),
        };
        self.harness_html = Some(HtmlExport {
            name,
            location: self.harness_dir(HTML_DIR_SETTING).display().to_string(),
            documents: chosen.iter().copied().collect(),
            ..HtmlExport::default()
        });
        Ok(())
    }

    /// Writes the 3D documents `chosen` of the project as one offline page (HPRJ-051).
    pub fn export_harness_html(
        &self,
        chosen: &[ObjectId],
        what: Contents,
        path: &Path,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let mut models = Vec::new();
        for (variant, of) in documents(doc) {
            for d in of.iter().filter(|d| chosen.contains(&d.id)) {
                models.push(self.html_model(d, &variant, what));
            }
        }
        if models.is_empty() {
            return Err("Choose at least one 3D document".into());
        }
        let title = match &models[..] {
            [one] => format!("{} – {}", self.project_name(), one.name),
            _ => self.project_name(),
        };
        let flat = self.settings.text(xp::HTML_ENGINE_SETTING) == xp::HTML_ENGINES[1];
        let cube = serde_json::to_value(seized_core::markup::cube()).map_err(|e| e.to_string())?;
        let text = |t: &str| self.i18n.tr(t).to_string();
        let page = html3d::page(&title, self.i18n.lang(), &models, &cube, text, flat);
        std::fs::write(path, page).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// 3D document `d` of variant `group` for the page.
    fn html_model(&self, d: &Object, group: &str, what: Contents) -> html3d::Model {
        let doc = self.project_doc().expect("a project is open");
        let document = d.id;
        // What is hidden goes along too: a view or a step may show it.
        let hidden = sv::hidden_items(doc, document);
        let mut whole = doc.clone();
        seized_core::command::apply_raw(&mut whole, sv::visibility_to(doc, document, &[]));
        let solids = self.document_solids(&whole, document);
        let mut of: BTreeMap<ObjectId, usize> = BTreeMap::new();
        let mut boxes: Vec<(ObjectId, Vec3, Vec3)> = Vec::new();
        let mut owner = Vec::new();
        for s in &solids {
            let id = s.item.unwrap_or(document);
            let next = of.len();
            owner.push(*of.entry(id).or_insert(next));
            if doc.get(id).is_some_and(|o| o.class == hd::PLACEMENT_CLASS)
                && let Some((lo, hi)) = s.positions.iter().map(|p| (*p, *p)).reduce(union)
            {
                boxes.push((id, lo, hi));
            }
        }
        let mut ids: Vec<(usize, ObjectId)> = of.iter().map(|(id, k)| (*k, *id)).collect();
        ids.sort_unstable();
        let objects = ids
            .iter()
            .filter_map(|(_, id)| Some(self.html_properties(doc, doc.get(*id)?)));
        let uncut = ids.iter().filter(|(_, id)| {
            // The planes cut parts; wires and bundles stay whole.
            !doc.get(*id)
                .is_some_and(|o| o.class == hd::PLACEMENT_CLASS && hx::allow_cutting(o))
        });
        let numbers = Numbers {
            of: of.clone(),
            boxes: &boxes,
        };
        let cutting = hc::view_copy(d);
        let now = Kept {
            camera: self.html_camera(document),
            hidden: Some(hidden.clone()),
            lit: Some(sv::highlighted_items(doc, document)),
            cutting: cutting.as_text(),
        };
        let views = sv::views(doc, document).into_iter().map(|v| {
            let kept = Kept {
                camera: sv::uses_angle(v).then(|| sv::camera(v)).flatten(),
                hidden: sv::uses_visibility(v).then(|| sv::stored_hidden(v)),
                lit: sv::uses_highlight(v)
                    .then(|| sv::parse_ids(v.text(sv::HIGHLIGHTED_ITEMS_KEY))),
                cutting: sv::uses_cutting(v)
                    .then(|| v.get(hc::VIEW_PLANES_KEY).and_then(Value::as_text))
                    .flatten(),
            };
            numbers.scene(v.text(sv::NAME_KEY), &kept, &hidden)
        });
        let step = |s: &Object| html3d::Step {
            text: rich::lines(s.text(hi::DETAILS_KEY)),
            done: hi::is_done(s),
            scene: numbers.scene(
                s.text(hi::NAME_KEY),
                &Kept {
                    camera: hi::camera(s),
                    hidden: hi::uses(s, 1).then(|| sv::parse_ids(s.text(hi::HIDDEN_KEY))),
                    lit: hi::uses(s, 3).then(|| sv::parse_ids(s.text(hi::HIGHLIGHTED_KEY))),
                    cutting: hi::uses(s, 2).then(|| s.text(hi::CUTTING_KEY)),
                },
                &hidden,
            ),
        };
        let scenarios = hi::scenarios(doc, document)
            .into_iter()
            .map(|sc| html3d::Scenario {
                name: sc.text(hi::NAME_KEY).to_string(),
                text: rich::lines(sc.text(hi::DETAILS_KEY)),
                steps: hi::steps(doc, sc.id).into_iter().map(step).collect(),
            });
        let name = d.text(hpj::NAME_KEY);
        html3d::Model {
            name: name.to_string(),
            group: group.to_string(),
            gltf: seized_io::export3d::gltf(name, &solids, false),
            owner,
            objects: objects.collect(),
            whole: uncut.map(|(k, _)| *k).collect(),
            now: numbers.scene("", &now, &hidden),
            views: if what.views {
                views.collect()
            } else {
                Vec::new()
            },
            scenarios: if what.instructions {
                scenarios.collect()
            } else {
                Vec::new()
            },
        }
    }

    /// Where the window of `document` looks from; none when it has no window.
    fn html_camera(&self, document: ObjectId) -> Option<Camera> {
        std::iter::once(&self.view3d)
            .chain(self.views3d.values())
            .find(|v| v.layout_space == Some(document))
            .map(|v| v.camera)
    }

    fn html_properties(&self, doc: &Document, o: &Object) -> html3d::Properties {
        let kind = hd::item_type(o)
            .map(|t| t.label())
            .or_else(|| PathKind::of(o).map(|k| k.label()));
        let harness = hg::harness_of(doc, o).and_then(|h| doc.get(h));
        let rows = [
            ("Part number", o.text(hd::PART_KEY)),
            ("Variant", o.text(hd::VARIANT_KEY)),
            ("Type", kind.map_or("", |k| self.i18n.tr(k))),
            ("Wire harness", harness.map_or("", |h| h.text(hd::NAME_KEY))),
        ];
        html3d::Properties {
            name: o.text(hd::NAME_KEY).to_string(),
            rows: rows
                .into_iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| (self.i18n.tr(k).to_string(), v.to_string()))
                .collect(),
        }
    }

    /// Where the dialog's file goes.
    fn html_target(w: &HtmlExport) -> Result<PathBuf, String> {
        let name: String = w
            .name
            .trim()
            .chars()
            .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
            .collect();
        if name.is_empty() {
            return Err("Enter a name for the file".into());
        }
        let name = match name.to_lowercase().ends_with(".html") {
            true => name,
            false => format!("{name}.html"),
        };
        let folder = PathBuf::from(w.location.trim());
        if !folder.is_dir() {
            return Err(format!("There is no folder {}", folder.display()));
        }
        Ok(folder.join(name))
    }
}

/// Registers the action.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "harness.export_html",
            "Export to HTML file",
            "Write 3D documents with their views and work instructions as one page for a browser",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            if !s.is_harness_project() {
                return Err(ActionError::Failed("Open a harness project first".into()));
            }
            // The open document when it is a 3D one; the dialog has the others.
            let open: Vec<ObjectId> = s.open_harness_document_id().into_iter().collect();
            s.start_harness_html(&open).map_err(ActionError::Failed)
        },
    );
}

/// The dialog (HPRJ-051).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_html.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut open, mut export, mut settings) = (true, false, Vec::new());
    egui::Window::new(i.tr("Export to HTML file"))
        .id(egui::Id::unique("harness_html"))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("harness_html_target").show(ui, |ui| {
                let l = ui.label(i.tr("Folder"));
                ui.horizontal(|ui| {
                    ui.add(text_field(&mut w.location, 280.0)).labelled_by(l.id);
                    if ui.button(i.tr("Browse…")).clicked()
                        && let Some(d) = state.picker.pick_folder(Path::new(&w.location))
                    {
                        w.location = d.display().to_string();
                    }
                });
                ui.end_row();
                let l = ui.label(i.tr("File name"));
                ui.add(text_field(&mut w.name, 280.0)).labelled_by(l.id);
                ui.end_row();
                for (label, key, values) in [
                    ("Paths in 3D exports", xp::PATHS_SETTING, &xp::PATHS[..]),
                    (
                        "Drawing of HTML files",
                        xp::HTML_ENGINE_SETTING,
                        &xp::HTML_ENGINES[..],
                    ),
                ] {
                    let l = ui.label(i.tr(label));
                    let now = state.settings.text(key);
                    egui::ComboBox::from_id_salt(key)
                        .selected_text(i.tr(&now))
                        .show_ui(ui, |ui| {
                            for v in values {
                                if ui.selectable_label(now == *v, i.tr(v)).clicked() {
                                    settings.push((key, v.to_string()));
                                }
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                }
            });
            ui.checkbox(&mut w.what.views, i.tr("With the saved views"));
            ui.checkbox(&mut w.what.instructions, i.tr("With the work instructions"));
            ui.separator();
            ui.strong(i.tr("Documents"));
            if let Ok(doc) = state.project_doc() {
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        for (variant, of) in documents(doc) {
                            let ids: Vec<ObjectId> = of.iter().map(|d| d.id).collect();
                            let on = ids.iter().filter(|d| w.documents.contains(d)).count();
                            let mut all = on == ids.len() && on > 0;
                            let some = on > 0 && !all;
                            let row = egui::Checkbox::new(&mut all, variant).indeterminate(some);
                            if ui.add_enabled(!ids.is_empty(), row).changed() {
                                if all {
                                    w.documents.extend(ids);
                                } else {
                                    w.documents.retain(|d| !ids.contains(d));
                                }
                            }
                            ui.indent("harness_html_documents", |ui| {
                                for d in of {
                                    let mut on = w.documents.contains(&d.id);
                                    if ui.checkbox(&mut on, d.text(hpj::NAME_KEY)).changed() {
                                        if on {
                                            w.documents.insert(d.id);
                                        } else {
                                            w.documents.remove(&d.id);
                                        }
                                    }
                                }
                            });
                        }
                    });
            }
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(m));
            }
            let chosen = egui::Button::new(i.tr("Export"));
            export = ui.add_enabled(!w.documents.is_empty(), chosen).clicked();
        });
    for (key, v) in settings {
        w.message = state.set_setting(key, Value::Text(v)).err();
    }
    if export {
        let ids: Vec<ObjectId> = w.documents.iter().copied().collect();
        let done = AppState::html_target(&w).and_then(|to| {
            state.export_harness_html(&ids, w.what, &to)?;
            Ok(to)
        });
        match done {
            Ok(to) => {
                state.status = format!("{}: {}", i.tr("Exported"), to.display());
                open = false;
            }
            Err(e) => w.message = Some(e),
        }
    }
    if open {
        state.harness_html = Some(w);
    }
}
