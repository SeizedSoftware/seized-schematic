//! The editor of libraries and configurator projects (ECM-004, ECM-005, ECC-009): its
//! attributes, the libraries it imports with the graph of their relations, and its notes.
//! And the list of libraries to tick that the wizards and this editor share.

use eframe::egui;

use crate::config_workbench_ui::{Ask, name_field, notes_section, report};
use crate::state::AppState;
use seized_core::command::Change;
use seized_core::config_component as cc;
use seized_core::config_model::{self as cm, AssemblyKind, Tier};
use seized_core::object::{Document, ObjectId};
use seized_core::value::Value;

/// A library's or project's attributes while its editor is open.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AssemblyDraft {
    pub name: String,
    pub comment: String,
    /// A library's reuse tier, its key; empty: none given.
    pub tier: String,
    pub imports: Vec<String>,
}

impl AssemblyDraft {
    pub(crate) fn of(doc: &Document, id: ObjectId) -> Option<AssemblyDraft> {
        let a = doc.get(id).filter(|o| o.class == cm::ASSEMBLY_CLASS)?;
        Some(AssemblyDraft {
            name: cm::name(a).to_string(),
            comment: a.text(cm::COMMENT_KEY).to_string(),
            tier: a.text(cm::TIER_KEY).to_string(),
            imports: cm::imports(a),
        })
    }
}

/// The libraries `chosen` brings along without being chosen themselves.
fn needed(doc: &Document, chosen: &[String]) -> Vec<String> {
    cm::with_dependencies(doc, chosen)
        .into_iter()
        .filter(|n| !chosen.contains(n))
        .collect()
}

/// A tick for every library but `own` (ECM-004): those the ticked ones depend on are marked
/// as needed and cannot be taken off alone; all system or all own libraries go with one
/// click.
pub(crate) fn library_ticks(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    own: &str,
    signs: bool,
    chosen: &mut Vec<String>,
) {
    let system: Vec<String> = cm::SYSTEM_LIBRARIES
        .iter()
        .map(|l| l.name.to_string())
        .collect();
    let model: Vec<String> = cm::assemblies(doc, AssemblyKind::Library)
        .iter()
        .map(|l| cm::name(l).to_string())
        .filter(|n| n != own)
        .collect();
    ui.horizontal_wrapped(|ui| {
        for (label, all) in [
            ("All system libraries", &system),
            ("All own libraries", &model),
        ] {
            if ui.small_button(i.tr(label)).clicked() {
                let missing: Vec<String> = all
                    .iter()
                    .filter(|n| !chosen.contains(n))
                    .cloned()
                    .collect();
                // A second click takes them off again.
                if missing.is_empty() {
                    chosen.retain(|n| !all.contains(n));
                } else {
                    chosen.extend(missing);
                }
            }
        }
    });
    let needed = needed(doc, chosen);
    ui.horizontal_wrapped(|ui| {
        for l in system.iter().chain(&model) {
            let is_system = signs && cm::system_library(l).is_some();
            let label = if is_system {
                format!("⚙ {l}")
            } else {
                l.clone()
            };
            if needed.contains(l) {
                let mut on = true;
                ui.add_enabled(
                    false,
                    egui::Checkbox::new(&mut on, format!("{label} ({})", i.tr("needed"))),
                )
                .on_disabled_hover_text(i.tr("A library ticked here depends on it"));
                continue;
            }
            let mut on = chosen.contains(l);
            let mut r = ui.checkbox(&mut on, label);
            if is_system {
                r = r.on_hover_text(i.tr("System library"));
            }
            if r.changed() {
                chosen.retain(|x| x != l);
                if on {
                    chosen.push(l.clone());
                }
            }
        }
    });
}

/// The relations between the libraries of `edges` (ECM-004), drawn left to right from what
/// imports to what is imported.
pub(crate) fn graph(ui: &mut egui::Ui, edges: &[(String, String)]) {
    if edges.is_empty() {
        return;
    }
    let columns = cm::graph_columns(edges);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let ink = ui.visuals().text_color();
    let line = egui::Stroke::new(1.0, ui.visuals().weak_text_color());
    let pad = egui::vec2(8.0, 4.0);
    let gap = egui::vec2(48.0, 12.0);
    let laid: Vec<Vec<(String, std::sync::Arc<egui::Galley>)>> = columns
        .into_iter()
        .map(|c| {
            c.into_iter()
                .map(|n| {
                    let g = ui.painter().layout_no_wrap(n.clone(), font.clone(), ink);
                    (n, g)
                })
                .collect()
        })
        .collect();
    let height = laid
        .iter()
        .flatten()
        .map(|(_, g)| g.size().y)
        .fold(0.0, f32::max)
        + 2.0 * pad.y;
    let widths: Vec<f32> = laid
        .iter()
        .map(|c| c.iter().map(|(_, g)| g.size().x).fold(0.0, f32::max) + 2.0 * pad.x)
        .collect();
    let rows = laid.iter().map(Vec::len).max().unwrap_or(0) as f32;
    let column = |n: &str| laid.iter().position(|c| c.iter().any(|(m, _)| m == n));
    // Whether a relation passes a column: it then runs in a lane of its own below the boxes.
    let passes = |a: &str, b: &str| {
        column(a)
            .zip(column(b))
            .is_some_and(|(a, b)| b.abs_diff(a) > 1)
    };
    let lanes = edges.iter().filter(|(a, b)| passes(a, b)).count() as f32;
    const LANE: f32 = 8.0;
    let size = egui::vec2(
        widths.iter().sum::<f32>() + gap.x * (widths.len() as f32 - 1.0),
        rows * (height + gap.y) - gap.y + lanes * LANE,
    ) + egui::Vec2::splat(2.0);
    egui::ScrollArea::horizontal()
        .id_salt("config_import_graph")
        .show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let mut boxes: std::collections::BTreeMap<&str, egui::Rect> =
                std::collections::BTreeMap::new();
            let mut x = area.left() + 1.0;
            for (c, w) in laid.iter().zip(&widths) {
                for (k, (n, _)) in c.iter().enumerate() {
                    let y = area.top() + 1.0 + k as f32 * (height + gap.y);
                    boxes.insert(
                        n,
                        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(*w, height)),
                    );
                }
                x += w + gap.x;
            }
            let mut lane = area.top() + 1.0 + rows * (height + gap.y) - gap.y;
            for (na, nb) in edges {
                let (Some(a), Some(b)) = (boxes.get(na.as_str()), boxes.get(nb.as_str())) else {
                    continue;
                };
                let (from, to) = (a.right_center(), b.left_center());
                let mut path = vec![from];
                if passes(na, nb) {
                    lane += LANE;
                    let (down, up) = (from.x + gap.x * 0.25, to.x - gap.x * 0.4);
                    path.extend([
                        egui::pos2(down, from.y),
                        egui::pos2(down, lane),
                        egui::pos2(up, lane),
                        egui::pos2(up, to.y),
                    ]);
                }
                let along = (to - *path.last().expect("the start")).normalized();
                path.push(to);
                ui.painter().add(egui::Shape::line(path, line));
                let side = along.rot90();
                ui.painter().add(egui::Shape::convex_polygon(
                    vec![
                        to,
                        to - along * 7.0 + side * 3.0,
                        to - along * 7.0 - side * 3.0,
                    ],
                    line.color,
                    egui::Stroke::NONE,
                ));
            }
            for (n, g) in laid.iter().flatten() {
                let r = boxes[n.as_str()];
                ui.painter().rect(
                    r,
                    3.0,
                    ui.visuals().faint_bg_color,
                    line,
                    egui::StrokeKind::Inside,
                );
                ui.painter().galley(r.min + pad, g.clone(), ink);
                // What a screen reader and the tests find of the drawing.
                ui.interact(r, ui.scope_id().with(("graph", n)), egui::Sense::hover())
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Label, true, format!("Library {n}"))
                    });
            }
        });
}

impl AppState {
    /// Whether the editor of library or project `id` has edits not saved.
    pub(crate) fn config_assembly_dirty(&self, id: ObjectId) -> bool {
        self.config_workbench
            .as_ref()
            .and_then(|w| w.assemblies.get(&id))
            .is_some_and(|d| {
                self.config_doc()
                    .and_then(|doc| AssemblyDraft::of(doc, id))
                    .is_some_and(|saved| saved != *d)
            })
    }

    /// Save of the library or project editor: the draft in one step, then the model written.
    pub fn save_config_assembly(&mut self, id: ObjectId) -> Result<(), String> {
        let draft = self
            .workbench()?
            .assemblies
            .get(&id)
            .cloned()
            .ok_or("The editor is not open")?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let saved = AssemblyDraft::of(doc, id).ok_or("It is gone already")?;
        let mut cs = Vec::new();
        // The imports first: they are checked against the name the model has now.
        if draft.imports != saved.imports {
            cs.push(cm::set_imports(doc, id, &draft.imports)?);
        }
        if draft.name.trim() != saved.name {
            cs.extend(cc::rename(doc, id, &draft.name)?);
        }
        for (k, new, old) in [
            (cm::COMMENT_KEY, &draft.comment, &saved.comment),
            (cm::TIER_KEY, &draft.tier, &saved.tier),
        ] {
            if new != old {
                cs.push(Change::set(id, k, Value::Text(new.clone())));
            }
        }
        if !cs.is_empty() {
            self.config_commit("Edit library or project", cs)?;
        }
        let fresh = self.config_doc().and_then(|doc| AssemblyDraft::of(doc, id));
        if let Some(fresh) = fresh {
            self.workbench()?.assemblies.insert(id, fresh);
        }
        self.write_config_model()
    }
}

/// The editor of library or project `id`.
pub fn editor(state: &mut AppState, ui: &mut egui::Ui, id: ObjectId) {
    const PAGES: [&str; 3] = ["Attributes", "Imported libraries", "Notes"];
    let mut asks: Vec<Ask> = Vec::new();
    let i = state.i18n.clone();
    let dirty = state.config_assembly_dirty(id);
    let signs = state
        .settings
        .bool(seized_core::config_prefs::DECORATORS_SETTING);
    let notes = state.config_note_look();
    let Some(w) = state.config_workbench.as_mut() else {
        return;
    };
    let Some(doc) = w.model.as_ref().map(|m| &m.session.doc) else {
        return;
    };
    let Some((saved, a)) = AssemblyDraft::of(doc, id).zip(doc.get(id)) else {
        ui.label(i.tr("The editor's component is not open"));
        return;
    };
    let library = cm::kind(a) == Some(AssemblyKind::Library);
    let d = w.assemblies.entry(id).or_insert_with(|| saved.clone());
    let pages = w.pages.entry(id).or_default();
    ui.horizontal(|ui| {
        pages.bar(ui, &i, &PAGES.map(Some));
        ui.separator();
        if ui
            .add_enabled(dirty, egui::Button::new(i.tr("Save")))
            .clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| s.save_config_assembly(id)));
        }
        if ui.button(i.tr("Close")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.close_config_editor(id);
                Ok(())
            }));
        }
    });
    ui.separator();
    for page in pages.shown(ui, &i) {
        if pages.several() {
            ui.strong(i.tr(PAGES[page]));
        }
        match page {
            0 => {
                egui::Grid::new(("config_assembly", id))
                    .num_columns(2)
                    .show(ui, |ui| {
                        let l = ui.label(i.tr("Name"));
                        let problem = a.parent.and_then(|p| {
                            cc::name_problem(doc, p, cm::ASSEMBLY_CLASS, &d.name, Some(id))
                        });
                        name_field(ui, &mut d.name, problem).labelled_by(l.id);
                        ui.end_row();
                        let l = ui.label(i.tr("Comment"));
                        ui.text_edit_singleline(&mut d.comment).labelled_by(l.id);
                        ui.end_row();
                        if library {
                            // ECC-009: how far the library is meant to be reused.
                            let shown = |k: &str| {
                                i.tr(Tier::of(k).map_or("Not given", Tier::label))
                                    .to_string()
                            };
                            let l = ui.label(i.tr("Reuse"));
                            egui::ComboBox::from_id_salt(("config_tier", id))
                                .selected_text(shown(&d.tier))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut d.tier, String::new(), shown(""));
                                    for t in Tier::ALL {
                                        ui.selectable_value(
                                            &mut d.tier,
                                            t.key().to_string(),
                                            shown(t.key()),
                                        );
                                    }
                                })
                                .response
                                .labelled_by(l.id);
                            ui.end_row();
                        }
                    });
                if library {
                    for (_, p) in cm::tier_problems(doc).into_iter().filter(|(x, _)| *x == id) {
                        ui.colored_label(ui.visuals().warn_fg_color, p);
                    }
                }
            }
            1 => {
                library_ticks(ui, &i, doc, &saved.name, signs, &mut d.imports);
                ui.checkbox(&mut w.imports_direct_only, i.tr("Directly imported only"));
                // As ticked, not as saved.
                let mut edges: Vec<(String, String)> = d
                    .imports
                    .iter()
                    .map(|n| (d.name.clone(), n.clone()))
                    .collect();
                if !w.imports_direct_only {
                    for n in cm::with_dependencies(doc, &d.imports) {
                        if let Some(l) = cm::library_named(doc, &n) {
                            edges.extend(cm::imports(l).into_iter().map(|t| (n.clone(), t)));
                        }
                    }
                }
                graph(ui, &edges);
            }
            _ => notes_section(ui, &i, doc, id, &notes, &mut w.notes, &mut asks),
        }
    }
    report(state, asks);
}
