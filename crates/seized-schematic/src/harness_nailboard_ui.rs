//! Nailboards in the desktop (T10.12, ADR-0158; spec HDOC-001, HDOC-003, HDOC-008, HDOC-031,
//! HDOC-036): the create wizard from the Nailboards node or an open workspace or workdesk,
//! the nailboard's 1:1 page, the Drawing source panel with Add, Remove, the status and
//! Update, and the bending radius rule. Printing and the PDF and DXF export are the page's.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::harness_groups as hg;
use seized_core::harness_nailboard::{self as nb, Source};
use seized_core::harness_project::{self as hpj, DocKind};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_project_ui::now;
use crate::state::AppState;

/// The create wizard (HDOC-008).
#[derive(Debug, Clone, PartialEq)]
pub struct NewNailboard {
    /// The variant the nailboard is made in.
    pub parent: ObjectId,
    pub name: String,
    pub open_after: bool,
    /// Started from this open 3D document: its harnesses only, all preselected, no
    /// configuration step.
    pub from_document: Option<ObjectId>,
    pub chosen: BTreeSet<Source>,
    pub step: usize,
}

/// The wizard's steps (HDOC-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Name,
    Base,
    Harnesses,
    ElectricalConfiguration,
    DisplayConfiguration,
}

impl NewNailboard {
    /// The steps shown: started from an open document, the electrical configuration step
    /// is skipped (the current configuration is used).
    pub fn steps(&self) -> Vec<Step> {
        let mut v = vec![Step::Name, Step::Base, Step::Harnesses];
        if self.from_document.is_none() {
            v.push(Step::ElectricalConfiguration);
        }
        v.push(Step::DisplayConfiguration);
        v
    }
}

impl AppState {
    /// The wizard started from the open workspace or workdesk (HDOC-008): all its harnesses
    /// preselected.
    pub fn nailboard_wizard_from_open(&self) -> Result<NewNailboard, String> {
        let d = self.required_harness_document()?;
        let doc = &self.session().ok_or("No project is open")?.doc;
        let parent = doc.get(d).and_then(|o| o.parent).ok_or("No variant")?;
        let chosen = hg::harnesses(doc, d)
            .iter()
            .map(|h| Source {
                document: d,
                harness: h.id,
            })
            .collect();
        Ok(NewNailboard {
            parent,
            name: hpj::next_name(doc, parent, DocKind::Nailboard),
            open_after: true,
            from_document: Some(d),
            chosen,
            step: 0,
        })
    }

    /// The wizard started from a variant's Nailboards node: nothing preselected.
    pub fn nailboard_wizard_in(&self, parent: ObjectId) -> Result<NewNailboard, String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        Ok(NewNailboard {
            parent,
            name: hpj::next_name(doc, parent, DocKind::Nailboard),
            open_after: true,
            from_document: None,
            chosen: BTreeSet::new(),
            step: 0,
        })
    }

    /// Finish (HDOC-008): the nailboard document, its 1:1 page, its sources and the derived
    /// content.
    pub fn create_nailboard(&mut self, w: &NewNailboard) -> Result<ObjectId, String> {
        if w.chosen.is_empty() {
            return Err("Choose at least one wire harness".into());
        }
        let sources: Vec<Source> = w.chosen.iter().copied().collect();
        self.create_board(
            DocKind::Nailboard,
            w.parent,
            &w.name,
            &sources,
            w.open_after,
        )
    }

    /// Create cable drawing (T10.72; HDOC-008~): from every cable unit of the project's
    /// workspaces and workdesks, without a configuration step, in the variant of the open 3D
    /// document; opened.
    pub fn create_cable_drawing(&mut self, name: &str) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let parent = doc
            .get(document)
            .and_then(|d| d.parent)
            .ok_or("The document is in no variant")?;
        let sources: Vec<Source> = doc
            .of_class(hpj::DOCUMENT_CLASS)
            .filter(|d| hpj::kind(d).is_some_and(|k| k.is_3d()))
            .flat_map(|d| {
                seized_core::harness_cable_units::units(doc, d.id)
                    .into_iter()
                    .map(move |u| Source {
                        document: d.id,
                        harness: u.id,
                    })
            })
            .collect();
        if sources.is_empty() {
            return Err("The project has no cable units".into());
        }
        self.create_board(DocKind::CableDrawing, parent, name, &sources, true)
    }

    /// A 2D document of `kind` in variant `parent` named `name` with `sources`, its 1:1 page
    /// and its first derivation (ADR-0158).
    fn create_board(
        &mut self,
        kind: DocKind,
        parent: ObjectId,
        name: &str,
        sources: &[Source],
        open_after: bool,
    ) -> Result<ObjectId, String> {
        let id = self.add_harness_document(parent, kind, name, false)?;
        let doc = &self.session().ok_or("No project is open")?.doc;
        let root = doc
            .of_class(seized_core::props::class::PROJECT)
            .next()
            .ok_or("No project")?
            .id;
        let spec = seized_core::page::NewPage {
            name: doc
                .get(id)
                .map(|o| o.text(hpj::NAME_KEY).to_string())
                .unwrap_or_default(),
            page_type: seized_core::page::PageType::Graphics,
            description: None,
            structure: Vec::new(),
            grid_mm: None,
            plot_frame: None,
            document: None,
            creator: self.editor(),
            now: now(),
        };
        let (page, mut changes) =
            seized_core::page::create_page(doc, root, &spec, &self.page_structure)
                .map_err(|e| e.to_string())?;
        // 1:1 (ADR-0158): a 500 mm segment is 500 mm on paper and in the DXF.
        changes.push(seized_core::command::Change::set(
            page,
            "scale",
            Value::Dec(1.0),
        ));
        changes.push(seized_core::command::Change::set(
            id,
            nb::PAGE_KEY,
            Value::Text(page.0.to_string()),
        ));
        let o = doc.get(id).ok_or("The drawing is gone")?;
        changes.push(nb::set_sources(doc, o, sources)?);
        let label = match kind {
            DocKind::CableDrawing => "Create cable drawing",
            _ => "Create nailboard",
        };
        self.harness_project_commit(label, changes)?;
        self.update_nailboard(id)?;
        if open_after {
            self.open_nailboard(id)?;
        }
        Ok(id)
    }

    /// Opens nailboard `id`: its page in the editor, with its Drawing source panel.
    pub fn open_nailboard(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let page = doc
            .get(id)
            .map(|o| o.text(nb::PAGE_KEY))
            .and_then(ObjectId::parse)
            .ok_or("The nailboard has no page")?;
        self.open_page(page);
        self.harness_nailboard = Some(id);
        Ok(())
    }

    /// Update (ADR-0158): the page content derived again from the sources.
    pub fn update_nailboard(&mut self, id: ObjectId) -> Result<(), String> {
        // HDOC-027: the notes files read again, so their tables show what they say now.
        let doc = &self.session().ok_or("No project is open")?.doc;
        if let Some(page) = doc
            .get(id)
            .and_then(|o| ObjectId::parse(o.text(nb::PAGE_KEY)))
        {
            let read = |f: &str| std::fs::read_to_string(f).ok();
            let changes = seized_core::harness_board_tables::reread_notes(doc, page, &read);
            if !changes.is_empty() {
                self.harness_project_commit("Drawing notes", changes)?;
            }
        }
        let doc = &self.session().ok_or("No project is open")?.doc;
        let o = doc.get(id).ok_or("No such nailboard")?;
        let changes = nb::update(doc, o, &self.settings, now())?;
        self.harness_project_commit("Update nailboard", changes)
    }

    /// Add and Remove (HDOC-003): the nailboard's sources become `want`, and the drawing is
    /// updated at once.
    pub fn set_nailboard_sources(&mut self, id: ObjectId, want: &[Source]) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let o = doc.get(id).ok_or("No such nailboard")?;
        let c = nb::set_sources(doc, o, want)?;
        self.harness_project_commit("Drawing source", vec![c])?;
        self.update_nailboard(id)
    }

    /// Sets the bending radius of control point `cp` on nailboard `id` (HDOC-031).
    pub fn set_nailboard_radius(
        &mut self,
        id: ObjectId,
        cp: ObjectId,
        r: f64,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let o = doc.get(id).ok_or("No such nailboard")?;
        let c = nb::set_radius(doc, o, cp, r)?;
        self.harness_project_commit("Bending radius", vec![c])
    }
}

/// The create wizard (HDOC-008).
pub fn wizard(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_new_nailboard.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut finish = false;
    let mut error = None;
    let steps = w.steps();
    let step = steps[w.step.min(steps.len() - 1)];
    egui::Window::new(i.tr("Create nailboard"))
        .id(egui::Id::unique("harness_nailboard_wizard"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            let Some(s) = state.session() else { return };
            let doc = &s.doc;
            match step {
                Step::Name => {
                    ui.horizontal(|ui| {
                        ui.label(i.tr("Name"));
                        ui.text_edit_singleline(&mut w.name);
                    });
                    ui.checkbox(&mut w.open_after, i.tr("Open after creation"));
                }
                Step::Base => {
                    let _ = ui.radio(true, i.tr("Default settings"));
                    ui.add_enabled(false, egui::RadioButton::new(false, i.tr("Template")))
                        .on_disabled_hover_text(i.tr("Nailboard templates come with a later task"));
                }
                Step::Harnesses => {
                    // From an open document only its harnesses; from the project node any
                    // workspace's or workdesk's, one kind per nailboard.
                    let docs: Vec<ObjectId> = match w.from_document {
                        Some(d) => vec![d],
                        None => doc
                            .of_class(hpj::DOCUMENT_CLASS)
                            .filter(|d| hpj::kind(d).is_some_and(DocKind::is_3d))
                            .map(|d| d.id)
                            .collect(),
                    };
                    let all: Vec<Source> = docs
                        .iter()
                        .flat_map(|d| {
                            hg::harnesses(doc, *d).into_iter().map(move |h| Source {
                                document: *d,
                                harness: h.id,
                            })
                        })
                        .collect();
                    let mut every = !all.is_empty() && all.iter().all(|x| w.chosen.contains(x));
                    if ui.checkbox(&mut every, i.tr("All")).changed() {
                        w.chosen = if every {
                            all.iter().copied().collect()
                        } else {
                            BTreeSet::new()
                        };
                    }
                    for src in &all {
                        let name = |id: ObjectId, key: &str| {
                            doc.get(id)
                                .map(|o| o.text(key).to_string())
                                .unwrap_or_default()
                        };
                        let label = format!(
                            "{} ({})",
                            name(src.harness, seized_core::harness_doc::NAME_KEY),
                            name(src.document, hpj::NAME_KEY)
                        );
                        let mut on = w.chosen.contains(src);
                        if ui.checkbox(&mut on, label).changed() {
                            if on {
                                w.chosen.insert(*src);
                            } else {
                                w.chosen.remove(src);
                            }
                        }
                    }
                    if all.is_empty() {
                        ui.weak(i.tr("No wire harnesses to derive from"));
                    }
                }
                Step::ElectricalConfiguration => {
                    ui.label(i.tr("Electrical configuration"));
                    let _ = ui.radio(true, i.tr("Not specified"));
                }
                Step::DisplayConfiguration => {
                    ui.label(i.tr("Display configuration"));
                    let _ = ui.radio(true, i.tr("Default"));
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(w.step > 0, egui::Button::new(i.tr("Back")))
                    .clicked()
                {
                    w.step -= 1;
                }
                if w.step + 1 < steps.len() {
                    if ui.button(i.tr("Next")).clicked() {
                        w.step += 1;
                    }
                } else if ui.button(i.tr("Finish")).clicked() {
                    finish = true;
                }
            });
        });
    if finish {
        match state.create_nailboard(&w) {
            Ok(_) => return,
            Err(e) => error = Some(e),
        }
    }
    if let Some(e) = error {
        state.report_error(e);
    }
    if open {
        state.harness_new_nailboard = Some(w);
    }
}

/// The Drawing source panel of the open nailboard (HDOC-003).
pub fn sources_panel(state: &mut AppState, ctx: &egui::Context) {
    let Some(id) = state.harness_nailboard else {
        return;
    };
    let Some(s) = state.session() else { return };
    let doc = &s.doc;
    let Some(o) = doc.get(id) else {
        state.harness_nailboard = None;
        return;
    };
    let i = state.i18n.clone();
    let fmt = state.display_format();
    let have = nb::sources(o);
    let offered = nb::offered(doc, o);
    let out_of_date = nb::outdated(doc, o);
    let updated = o
        .get(nb::UPDATED_KEY)
        .map(|v| v.display(&fmt))
        .unwrap_or_default();
    let name = |id: ObjectId, key: &str| {
        doc.get(id)
            .map(|o| o.text(key).to_string())
            .unwrap_or_default()
    };
    // HDOC-031: the bundle control points of the sources, with their radii.
    let own = nb::radii(o);
    let points: Vec<(ObjectId, String, f64, Option<f64>)> = have
        .iter()
        .flat_map(|src| seized_core::harness_groups::members(doc, src.document, src.harness))
        .filter_map(|m| doc.get(m))
        .filter(|p| p.text(seized_core::harness_doc::PATH_KIND_KEY) == "bundle")
        .flat_map(|b| {
            seized_core::harness_paths::control_points(doc, b.id)
                .into_iter()
                .enumerate()
                .map(|(k, c)| {
                    (
                        c.id,
                        format!("{} {}", b.text(seized_core::harness_doc::NAME_KEY), k + 1),
                        nb::original_radius(doc, c.id),
                        own.get(&c.id).copied(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let mut radius: Option<(ObjectId, f64)> = None;
    let mut want: Option<Vec<Source>> = None;
    let mut update = false;
    let mut open = true;
    egui::Window::new(format!(
        "{} – {}",
        i.tr("Drawing source"),
        o.text(hpj::NAME_KEY)
    ))
    .id(egui::Id::unique("harness_nailboard_sources"))
    .open(&mut open)
    .show(ctx, |ui| {
        egui::Grid::new("nailboard_sources")
            .striped(true)
            .show(ui, |ui| {
                for h in ["Name", "Source", "Status", "Last drawing update", ""] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for src in &have {
                    ui.label(name(src.harness, seized_core::harness_doc::NAME_KEY));
                    ui.label(name(src.document, hpj::NAME_KEY));
                    if out_of_date {
                        ui.colored_label(ui.visuals().error_fg_color, i.tr("Out of date"));
                    } else {
                        ui.label(i.tr("Up to date"));
                    }
                    ui.label(&updated);
                    if ui.small_button(i.tr("Remove")).clicked() {
                        want = Some(have.iter().copied().filter(|x| x != src).collect());
                    }
                    ui.end_row();
                }
            });
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("nailboard_add")
                .selected_text(i.tr("Add"))
                .show_ui(ui, |ui| {
                    for src in &offered {
                        let label = format!(
                            "{} ({})",
                            name(src.harness, seized_core::harness_doc::NAME_KEY),
                            name(src.document, hpj::NAME_KEY)
                        );
                        if ui.selectable_label(false, label).clicked() {
                            let mut v = have.clone();
                            v.push(*src);
                            want = Some(v);
                        }
                    }
                });
            // HDOC-050: Update asks first; it replaces the derived drawing.
            let confirm = egui::Id::unique(("harness_nailboard_confirm", id));
            let asking = ui.data(|d| d.get_temp::<bool>(confirm)).unwrap_or(false);
            if asking {
                ui.label(i.tr("Update the drawing from its source?"));
                if ui.button(i.tr("Yes")).clicked() {
                    update = true;
                    ui.data_mut(|d| d.remove::<bool>(confirm));
                }
                if ui.button(i.tr("No")).clicked() {
                    ui.data_mut(|d| d.remove::<bool>(confirm));
                }
            } else if ui
                .add_enabled(out_of_date, egui::Button::new(i.tr("Update")))
                .clicked()
            {
                ui.data_mut(|d| d.insert_temp(confirm, true));
            }
        });
        if !points.is_empty() {
            egui::CollapsingHeader::new(i.tr("Bending radii")).show(ui, |ui| {
                egui::Grid::new("nailboard_radii")
                    .striped(true)
                    .show(ui, |ui| {
                        for h in ["Point", "Original bending radius", "Bending radius"] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for (cp, label, original, mine) in &points {
                            ui.label(label);
                            ui.label(format!("{original:.1} mm"));
                            let mut v = mine.unwrap_or(*original);
                            if ui
                                .add(
                                    egui::DragValue::new(&mut v)
                                        .range(0.0..=10_000.0)
                                        .suffix(" mm"),
                                )
                                .changed()
                            {
                                radius = Some((*cp, v));
                            }
                            ui.end_row();
                        }
                    });
            });
        }
    });
    let r = match (want, update, radius) {
        (Some(v), _, _) => state.set_nailboard_sources(id, &v),
        (None, true, _) => state.update_nailboard(id),
        (None, false, Some((cp, v))) => state.set_nailboard_radius(id, cp, v),
        _ => Ok(()),
    };
    if let Err(e) = r {
        state.report_error(e);
    }
    if !open {
        state.harness_nailboard = None;
    }
}

/// Registers the nailboard actions.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "harness.nailboard_create",
            "Create nailboard",
            "Derive a nailboard from the harnesses of the open workspace or workdesk",
        ),
        |s: &mut AppState, _| {
            let w = s
                .nailboard_wizard_from_open()
                .map_err(ActionError::Failed)?;
            s.harness_new_nailboard = Some(w);
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "harness.cable_drawing_create",
            "Create cable drawing",
            "Derive a cable drawing from the cable units of the project's workspaces and workdesks",
        ),
        |s: &mut AppState, _| {
            s.create_cable_drawing("CD")
                .map(drop)
                .map_err(ActionError::Failed)
        },
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::{self as hpa, Draft, End, PathKind};
    use seized_geom::harness_path::Interpolation;

    /// A harness project whose workspace holds harness WH1: a bundle of 500 mm and 300 mm
    /// segments; and a second harness WH2.
    pub(crate) fn project(
        tmp: &std::path::Path,
    ) -> (crate::actions::tests::Checked, ObjectId, ObjectId) {
        let mut s = test_state(tmp);
        s.create_harness_project(
            &tmp.join("w"),
            "Car",
            &["A".to_string()],
            None,
            seized_core::harness_project::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let mut d = Draft::new(PathKind::Bundle, Interpolation::RoundedCorners);
        d.start = Some(End::Free([0.0; 3]));
        d.points = vec![[300.0, 0.0, 400.0]];
        let doc = &s.session().unwrap().doc;
        let (b, cs) = hpa::finish(doc, ws, &d, End::Free([300.0, 300.0, 400.0]), None).unwrap();
        s.project.as_mut().unwrap().session.commit("b", cs).unwrap();
        let h1 = s.create_wire_harness().unwrap();
        s.assign_wire_harness(b, Some(h1)).unwrap();
        s.create_wire_harness().unwrap();
        (s, ws, b)
    }

    /// The project of [`project`] with a nailboard of both harnesses, open.
    pub(crate) fn with_nailboard(
        tmp: &std::path::Path,
    ) -> (crate::actions::tests::Checked, ObjectId) {
        let (mut s, _, _) = project(tmp);
        let w = s.nailboard_wizard_from_open().unwrap();
        let id = s.create_nailboard(&w).unwrap();
        (s, id)
    }

    #[test]
    fn from_the_open_workspace_the_wizard_preselects_and_skips() {
        // T10.12 AC: created from the open workspace, the configuration step is skipped and
        // every harness preselected.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, ws, b) = project(tmp.path());
        let w = s.nailboard_wizard_from_open().unwrap();
        assert_eq!(w.chosen.len(), 2);
        assert!(!w.steps().contains(&Step::ElectricalConfiguration));
        let v = s.session().unwrap().doc.get(ws).unwrap().parent.unwrap();
        assert!(
            s.nailboard_wizard_in(v)
                .unwrap()
                .steps()
                .contains(&Step::ElectricalConfiguration)
        );
        let id = s.create_nailboard(&w).unwrap();
        assert_eq!(s.harness_nailboard, Some(id));
        let doc = &s.session().unwrap().doc;
        assert!(!nb::outdated(doc, doc.get(id).unwrap()));
        // T10.12 AC: a 500 mm segment measures 500 mm in the exported DXF.
        let mut d = s.dxf_dialog();
        d.entire_project = true;
        d.dir = tmp.path().join("cad").display().to_string();
        let files = s.export_dxf(&d).unwrap();
        let cad = dxf_crate::Drawing::load_file(&files[0]).unwrap();
        let lengths: Vec<f64> = cad
            .entities()
            .filter_map(|e| match &e.specific {
                dxf_crate::entities::EntityType::Line(l) => {
                    Some(((l.p2.x - l.p1.x).powi(2) + (l.p2.y - l.p1.y).powi(2)).sqrt())
                }
                _ => None,
            })
            .collect();
        assert!(
            lengths.iter().any(|l| (l - 500.0).abs() < 1e-6),
            "{lengths:?}"
        );
        // And in the PDF: the page is 1:1, the text searchable.
        let mut p = s.pdf_dialog();
        p.entire_project = true;
        p.file = tmp.path().join("nb.pdf").display().to_string();
        let (file, n) = s.export_pdf(&p).unwrap();
        assert_eq!(n, 1);
        let bytes = std::fs::read(file).unwrap();
        assert!(bytes.windows(10).any(|w| w == b"/ToUnicode"));
        // T10.12 AC: editing the workspace turns the nailboard out of date; Update mends it.
        let cp = hpa::control_points(&s.session().unwrap().doc, b)[0].id;
        s.set_harness_object_text(cp, hpa::CP_POSITION_KEYS[0], "350")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(nb::outdated(doc, doc.get(id).unwrap()));
        s.update_nailboard(id).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(!nb::outdated(doc, doc.get(id).unwrap()));
        // T10.12 AC: a bending radius below the original is refused.
        s.set_harness_object_text(b, hpa::RADIUS_KEY, "25").unwrap();
        assert!(s.set_nailboard_radius(id, cp, 10.0).is_err());
        assert!(s.set_nailboard_radius(id, cp, 30.0).is_ok());
    }

    #[test]
    fn a_cable_drawing_is_made_from_the_projects_cable_units() {
        // T10.72: no configuration step; the cable units of the workspaces and workdesks.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, ws, b) = project(tmp.path());
        assert!(s.create_cable_drawing("CD").is_err(), "no cable units yet");
        let doc = &s.session().unwrap().doc;
        let (u, mut cs) = seized_core::harness_cable_units::ensure(doc, ws, "CU1");
        let mut scratch = doc.clone();
        seized_core::command::apply_raw(&mut scratch, cs.clone());
        if let Ok(c) = seized_core::harness_cable_units::add(&scratch, ws, u, &[b]) {
            cs.push(c);
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("unit", cs)
            .unwrap();
        let cd = s.create_cable_drawing("CD").unwrap();
        assert_eq!(s.harness_nailboard, Some(cd));
        let doc = &s.session().unwrap().doc;
        let o = doc.get(cd).unwrap();
        assert!(nb::is_cable_drawing(o));
        assert_eq!(nb::sources(o).len(), 1);
        assert!(!nb::outdated(doc, o));
        // Open in the project structure shows its page, as it does a nailboard's.
        s.harness_nailboard = None;
        use seized_core::harness_project::{Command, Node};
        s.run_harness_command(&Node::Document(cd), Command::Open)
            .unwrap();
        assert_eq!(s.harness_nailboard, Some(cd));
    }

    #[test]
    fn revisions_promote_batch_update_and_document_files_from_the_structure_tab() {
        // T10.73 AC (HPRJ-013, HPRJ-014, HPRJ-015, HPRJ-049).
        use seized_core::harness_project::{Command, Node};
        use seized_core::harness_revisions as hr;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, n) = with_nailboard(tmp.path());
        s.show_harness_structure();
        let doc = &s.session().unwrap().doc;
        let ws = nb::sources(doc.get(n).unwrap())[0].document;
        let v = doc.get(ws).unwrap().parent.unwrap();
        // Editing the workspace makes the nailboard out of date; Update on the Nailboards
        // node makes it current.
        let doc = &s.session().unwrap().doc;
        let (_, cs) = hpa::finish(
            doc,
            ws,
            &{
                let mut d = Draft::new(PathKind::Bundle, Interpolation::RoundedCorners);
                d.start = Some(End::Free([0.0, 0.0, 900.0]));
                d
            },
            End::Free([100.0, 0.0, 900.0]),
            None,
        )
        .unwrap();
        s.project.as_mut().unwrap().session.commit("b", cs).unwrap();
        let b2 = s
            .session()
            .unwrap()
            .doc
            .children(ws)
            .filter(|o| o.class == seized_core::harness_doc::PATH_CLASS)
            .last()
            .unwrap()
            .id;
        let h1 = seized_core::harness_groups::harnesses(&s.session().unwrap().doc, ws)[0].id;
        s.assign_wire_harness(b2, Some(h1)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(nb::outdated(doc, doc.get(n).unwrap()));
        s.run_harness_command(&Node::Group(v, DocKind::Nailboard), Command::Update)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(!nb::outdated(doc, doc.get(n).unwrap()));
        // Revising the workspace revises its nailboard: two [1.0] documents, read-only.
        s.run_harness_command(&Node::Document(ws), Command::CreateRevision)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let r = hr::revisions(doc, ws)[0].id;
        assert_eq!(hr::documents(doc, r).len(), 2);
        let rws = hr::documents(doc, r)
            .into_iter()
            .find(|d| hpj::kind(d) == Some(DocKind::Workspace))
            .unwrap()
            .id;
        assert!(s.set_harness_node_text(rws, hpj::NAME_KEY, "X").is_err());
        // Delete it and revise again: [1.1].
        s.run_harness_command(&Node::Revision(r), Command::Delete)
            .unwrap();
        s.run_harness_command(&Node::Document(ws), Command::CreateRevision)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let r = hr::revisions(doc, ws)[0].id;
        assert!(doc.get(r).unwrap().text(hpj::NAME_KEY).ends_with("[1.1]"));
        let rws = hr::documents(doc, r)
            .into_iter()
            .find(|d| hpj::kind(d) == Some(DocKind::Workspace))
            .unwrap()
            .id;
        // Promote: an editable copy in the Workspaces node; the revision stays.
        let before = hpj::documents(doc, v, DocKind::Workspace).len();
        s.run_harness_command(&Node::Document(rws), Command::Promote)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hpj::documents(doc, v, DocKind::Workspace).len(), before + 1);
        assert!(doc.get(rws).is_some());
        // Export and import: named with an index.
        let file = tmp.path().join("ws.json");
        s.harness_structure.as_mut().unwrap().name = file.display().to_string();
        s.run_harness_command(&Node::Document(ws), Command::Export)
            .unwrap();
        s.harness_structure.as_mut().unwrap().name = file.display().to_string();
        s.run_harness_command(&Node::Group(v, DocKind::Workspace), Command::Import)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hpj::documents(doc, v, DocKind::Workspace).len(), before + 2);
    }
}
