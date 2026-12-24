//! Surface protections in the app (T10.48; spec HWS-028 … HWS-030, HPRJ-084, HPRJ-090):
//! for a selected bundle, the part chosen in the part navigator placed over it as a
//! protection, and the protections covering it with Stretch (onto a second selected
//! bundle), Shrink (off this one) and flexible tubing's fill; for a selected part,
//! non-graphical shrink tubing with its overlaps; the protections drawn over their bundles.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_paths as hpa;
use seized_core::harness_protection::{self as pr, Shrink};
use seized_core::object::{Document, ObjectId};
use seized_core::value::Value;
use seized_geom::view3d::Mesh;

use crate::harness_library_ui::Ask;
use crate::state::AppState;
use crate::style_ui::Painter;

const PROTECTION_COLOR: [f32; 4] = [0.15, 0.55, 0.3, 0.9];

impl AppState {
    /// A surface protection (the navigator's part) over bundle `on` (HPRJ-090).
    pub fn place_harness_protection(&mut self, on: ObjectId) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (n, v) = self.store_navigator_part()?;
        let doc = self.project_doc()?;
        let part = seized_core::part_reference::stored(doc, &n, &v)
            .ok_or("The part is not in the project")?;
        let (id, c) = pr::place(doc, document, part, on)?;
        self.harness_project_commit("Surface protection", vec![c])?;
        Ok(id)
    }

    /// Stretch or Shrink surface protection (HPRJ-084).
    pub fn reshape_harness_protection(
        &mut self,
        id: ObjectId,
        bundle: ObjectId,
        stretch: bool,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cs = if stretch {
            pr::stretch(doc, id, bundle)?
        } else {
            pr::shrink(doc, id, bundle)?
        };
        self.harness_project_commit(if stretch { "Stretch" } else { "Shrink" }, cs)
    }

    /// While a protection is stretched and shrunk, a click on a bundle puts it onto that
    /// bundle or takes it off it (HPRJ-084). `true` when the click was taken.
    pub(crate) fn take_harness_reshape_click(&mut self) -> bool {
        let Some(id) = self.harness_reshape else {
            return false;
        };
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let under = self.harness_objects_under(&c);
        let r = self.project_doc().and_then(|doc| {
            // The protection lies round the bundle and is met before it.
            let bundle = under
                .iter()
                .find(|b| {
                    doc.get(**b)
                        .is_some_and(|o| o.text(hd::PATH_KIND_KEY) == "bundle")
                })
                .ok_or("Click a bundle")?;
            let o = doc.get(id).ok_or("Choose a surface protection")?;
            Ok((*bundle, !pr::bundles(o).contains(bundle)))
        });
        let r = r.and_then(|(b, stretch)| self.reshape_harness_protection(id, b, stretch));
        // Shrunk off its last bundle it is gone.
        if self.project_doc().is_ok_and(|d| d.get(id).is_none()) {
            self.harness_reshape = None;
        }
        self.harness_report(r);
        true
    }

    /// Non-graphical shrink tubing (the navigator's part) on placed part `host` (HWS-030).
    pub fn attach_harness_shrink(&mut self, host: ObjectId, s: Shrink) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let (n, v) = self.store_navigator_part()?;
        let doc = self.project_doc()?;
        let part = seized_core::part_reference::stored(doc, &n, &v)
            .ok_or("The part is not in the project")?;
        let (_, c) = pr::attach_shrink(doc, document, host, part, s)?;
        self.harness_project_commit("Shrink tubing", vec![c])
    }
}

/// The protections of `document` as tubes over their bundles' segments, a little wider
/// than the bundles, in the material of the protection or else of its part (HLIB-038).
pub fn meshes(doc: &Document, document: ObjectId, painter: &Painter) -> Vec<(ObjectId, Mesh)> {
    let mut out = Vec::new();
    for p in doc.children(document).filter(|o| o.class == pr::CLASS) {
        let part =
            seized_core::part_reference::stored(doc, p.text(pr::PART_KEY), p.text(pr::VARIANT_KEY));
        for s in pr::covers(p) {
            let Some(b) = doc.get(s.organizer) else {
                continue;
            };
            let Some(line) = seized_core::harness_course::segment(doc, b, s.index) else {
                continue;
            };
            let r = b
                .get(hpa::DIAMETER_KEY)
                .and_then(Value::as_dec)
                .unwrap_or(hpa::DEFAULT_BUNDLE_DIAMETER)
                / 2.0
                + 1.0;
            let mut m = Mesh::tube(&line, r, 10, PROTECTION_COLOR);
            let _ = painter.paint(&mut m, p, &Default::default())
                || part.is_some_and(|o| painter.paint(&mut m, o, &Default::default()));
            out.push((p.id, m));
        }
    }
    out
}

/// The document panel's Surface protections section.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    styles: &mut crate::style_ui::StylePanel,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let Some(o) = state.selection3d.first().and_then(|id| doc.get(*id)) else {
        return;
    };
    let id = o.id;
    let bundle = o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "bundle";
    if o.class == pr::CLASS {
        egui::CollapsingHeader::new(i.tr("Surface protections"))
            .id_salt(("harness_protections", id))
            .default_open(true)
            .show(ui, |ui| {
                ui.label(o.text(pr::PART_KEY));
                for b in pr::bundles(o).iter().filter_map(|b| doc.get(*b)) {
                    ui.label(format!("- {}", b.text(hd::NAME_KEY)));
                }
                crate::harness_organizers_ui::fixed_length(
                    state.harness_snaps_lengths(),
                    ui,
                    i,
                    doc,
                    o,
                    asks,
                );
                let on = state.harness_reshape == Some(id);
                let r = ui
                    .selectable_label(on, i.tr("Stretch and shrink"))
                    .on_hover_text(i.tr("Click bundles beside it to cover them, or its first or last bundle to uncover it"));
                if r.clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.harness_clicks_anew();
                        s.harness_reshape = (!on).then_some(id);
                        Ok(())
                    }));
                }
            });
        return;
    }
    if !bundle && o.class != hd::PLACEMENT_CLASS {
        return;
    }
    egui::CollapsingHeader::new(i.tr("Surface protections"))
        .id_salt(("harness_protections", id))
        .show(ui, |ui| {
            if bundle {
                if ui
                    .button(i.tr("Surface protection"))
                    .on_hover_text(i.tr("The part chosen in the part navigator"))
                    .clicked()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.place_harness_protection(id).map(drop)
                    }));
                }
                // A second selected bundle to stretch onto.
                let other = state.selection3d.get(1).copied().filter(|b| {
                    doc.get(*b)
                        .is_some_and(|x| x.text(hd::PATH_KIND_KEY) == "bundle")
                });
                for p in doc
                    .children(document)
                    .filter(|p| p.class == pr::CLASS && pr::bundles(p).contains(&id))
                {
                    let pid = p.id;
                    ui.horizontal(|ui| {
                        ui.label(p.text(pr::PART_KEY));
                        if let Some(f) = pr::filled(doc, p) {
                            ui.label(format!("{} {f:.0} %", i.tr("Currently filled")));
                        }
                        if let Some(b) = other
                            && ui.button(i.tr("Stretch")).clicked()
                        {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.reshape_harness_protection(pid, b, true)
                            }));
                        }
                        if ui.button(i.tr("Shrink")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.reshape_harness_protection(pid, id, false)
                            }));
                        }
                    });
                    use seized_core::harness_style as st;
                    for class in [st::MATERIAL_CLASS, st::HATCH_CLASS] {
                        let home = crate::style_ui::Home::Project;
                        let edit = Some(&mut *styles);
                        crate::style_ui::style_row(ui, i, state, home, p, class, edit, asks);
                    }
                }
            } else {
                let salt = egui::Id::unique(("harness_shrink", id));
                let (mut length, mut overlapping, mut outer, mut inner): (f64, bool, f64, f64) = ui
                    .data_mut(|x| x.get_temp(salt))
                    .unwrap_or((40.0, true, 10.0, 10.0));
                egui::Grid::new(("harness_shrink_grid", id)).show(ui, |ui| {
                    ui.label(i.tr("Length"));
                    ui.add(
                        egui::DragValue::new(&mut length)
                            .range(0.0..=10_000.0)
                            .suffix(" mm"),
                    );
                    ui.end_row();
                    ui.label(i.tr("Overlapping component"));
                    ui.checkbox(&mut overlapping, "");
                    ui.end_row();
                    ui.label(i.tr("Outer overlap length"));
                    ui.add(
                        egui::DragValue::new(&mut outer)
                            .range(0.0..=10_000.0)
                            .suffix(" mm"),
                    );
                    ui.end_row();
                    ui.label(i.tr("Inner overlap length"));
                    ui.add(
                        egui::DragValue::new(&mut inner)
                            .range(0.0..=10_000.0)
                            .suffix(" mm"),
                    );
                    ui.end_row();
                });
                ui.data_mut(|x| x.insert_temp(salt, (length, overlapping, outer, inner)));
                if ui.button(i.tr("Shrink tubing")).clicked() {
                    let s = Shrink {
                        length,
                        overlapping,
                        outer,
                        inner,
                    };
                    asks.push(Box::new(move |st: &mut AppState| {
                        st.attach_harness_shrink(id, s)
                    }));
                }
                for t in doc.children(document).filter(|t| {
                    t.class == pr::SHRINK_CLASS && ObjectId::parse(t.text(pr::HOST_KEY)) == Some(id)
                }) {
                    ui.label(format!("- {}", t.text(pr::PART_KEY)));
                }
            }
        });
}
