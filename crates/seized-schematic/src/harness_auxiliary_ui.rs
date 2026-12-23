//! Auxiliary objects and annotations in the desktop (T10.35; spec HWS-020, HWS-021): the
//! document panel adds auxiliary points, lines, planes and coordinate systems by typed
//! points, snaps the selected part or auxiliary object onto one of their snap points (an
//! offset constraint follows), and adds annotations, with a leader line to the selected
//! object or without one; the 3D view draws them.

use eframe::egui;
use seized_core::harness_auxiliary::{self as ax, Kind};
use seized_core::harness_manipulate as hm;
use seized_core::object::ObjectId;
use seized_geom::view3d::{Mesh, v3};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// What the Auxiliary section holds between frames.
#[derive(Debug, Clone, PartialEq)]
pub struct AuxDraft {
    pub kind: Kind,
    pub at: [String; 3],
    pub end: [String; 3],
    pub aux: Option<ObjectId>,
    pub target: usize,
    pub text: String,
    pub leader: bool,
}

impl Default for AuxDraft {
    fn default() -> Self {
        let zero = || ["0".into(), "0".into(), "0".into()];
        AuxDraft {
            kind: Kind::Point,
            at: zero(),
            end: zero(),
            aux: None,
            target: 0,
            text: String::new(),
            leader: true,
        }
    }
}

fn point(t: &[String; 3]) -> Result<[f64; 3], String> {
    let n = |s: &str| {
        s.trim()
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| format!("{s} is no number"))
    };
    Ok([n(&t[0])?, n(&t[1])?, n(&t[2])?])
}

const LEADER_COLOR: [f32; 4] = [0.9, 0.6, 0.1, 1.0];

impl AppState {
    /// Adds an auxiliary object of `kind` to the open document (HWS-020).
    pub fn add_harness_auxiliary(
        &mut self,
        kind: Kind,
        at: [f64; 3],
        end: Option<[f64; 3]>,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, c) = ax::add(document, kind, at, end)?;
        self.harness_project_commit(kind.label(), vec![c])?;
        Ok(id)
    }

    /// Snaps object `id` onto snap point `target` of auxiliary object `aux` (HWS-020).
    pub fn snap_harness_object(
        &mut self,
        id: ObjectId,
        aux: ObjectId,
        target: usize,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = ax::snap_to(self.project_doc()?, document, id, aux, target)?;
        self.harness_project_commit("Snap", cs)
    }

    /// Adds annotation `text` at `at` (HWS-021), with a leader line to object `target`'s
    /// origin when given.
    pub fn annotate_harness(
        &mut self,
        text: &str,
        at: [f64; 3],
        target: Option<ObjectId>,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let target = match target {
            Some(t) => {
                let o = doc.get(t).ok_or("No such object")?;
                let p = if o.class == ax::CLASS {
                    ax::snap_targets(o)[0]
                } else {
                    hm::origin(doc, o)
                };
                Some((t, p))
            }
            None => None,
        };
        let (id, c) = ax::annotate(document, text, at, target)?;
        self.harness_project_commit("Annotation", vec![c])?;
        Ok(id)
    }

    /// The meshes of document `document`'s auxiliary objects and annotation leader lines.
    pub(crate) fn harness_auxiliary_meshes(&self, document: ObjectId) -> Vec<Mesh> {
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        let mut out: Vec<Mesh> = ax::auxiliaries(doc, document)
            .into_iter()
            .flat_map(ax::meshes)
            .collect();
        for a in ax::annotations(doc, document) {
            let v = |p: [f64; 3]| v3(p[0], p[1], p[2]);
            let at = seized_core::harness_auxiliary::TEXT_AT_KEYS.map(|k| {
                a.get(k)
                    .and_then(seized_core::value::Value::as_dec)
                    .unwrap_or(0.0)
            });
            out.push(Mesh::cuboid(
                v3(at[0] - 1.0, at[1] - 1.0, at[2] - 1.0),
                v3(at[0] + 1.0, at[1] + 1.0, at[2] + 1.0),
                LEADER_COLOR,
            ));
            if let Some((p, q)) = ax::leader(a) {
                out.push(Mesh::tube(&[v(p), v(q)], 0.3, 6, LEADER_COLOR));
            }
        }
        out
    }
}

/// The Auxiliary section of the document panel (HWS-020, HWS-021).
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    d: &mut AuxDraft,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let selected = state.selection3d.first().copied();
    egui::CollapsingHeader::new(i.tr("Auxiliary objects and annotations"))
        .id_salt(("harness_auxiliary", document))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for k in Kind::ALL {
                    ui.radio_value(&mut d.kind, k, i.tr(k.label()));
                }
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Point"));
                for t in d.at.iter_mut() {
                    ui.add(egui::TextEdit::singleline(t).desired_width(40.0));
                }
                if matches!(d.kind, Kind::Line | Kind::Plane) {
                    ui.label(i.tr("Second point"));
                    for t in d.end.iter_mut() {
                        ui.add(egui::TextEdit::singleline(t).desired_width(40.0));
                    }
                }
                if ui.button(i.tr("Add")).clicked() {
                    let (kind, at, end) = (d.kind, d.at.clone(), d.end.clone());
                    asks.push(Box::new(move |s: &mut AppState| {
                        let second = matches!(kind, Kind::Line | Kind::Plane)
                            .then(|| point(&end))
                            .transpose()?;
                        s.add_harness_auxiliary(kind, point(&at)?, second).map(drop)
                    }));
                }
            });
            // Snapping the selected object onto an auxiliary object's snap point.
            let auxes = ax::auxiliaries(doc, document);
            if !auxes.is_empty() {
                ui.horizontal(|ui| {
                    let name = |o: &seized_core::object::Object| {
                        Kind::of(o.text(ax::KIND_KEY))
                            .map(|k| i.tr(k.label()).to_string())
                            .unwrap_or_default()
                    };
                    let chosen = d.aux.and_then(|a| auxes.iter().position(|o| o.id == a));
                    egui::ComboBox::from_id_salt(("harness_aux_pick", document))
                        .selected_text(
                            chosen
                                .map(|k| format!("{} {}", name(auxes[k]), k + 1))
                                .unwrap_or_default(),
                        )
                        .show_ui(ui, |ui| {
                            for (k, o) in auxes.iter().enumerate() {
                                let label = format!("{} {}", name(o), k + 1);
                                if ui.selectable_label(d.aux == Some(o.id), label).clicked() {
                                    d.aux = Some(o.id);
                                    d.target = 0;
                                }
                            }
                        });
                    if let Some(a) = chosen.map(|k| auxes[k]) {
                        let n = ax::snap_targets(a).len();
                        ui.add(egui::DragValue::new(&mut d.target).range(0..=n.saturating_sub(1)));
                        let target = d.target;
                        let aux = a.id;
                        if ui
                            .add_enabled(
                                selected.is_some(),
                                egui::Button::new(i.tr("Snap selected")),
                            )
                            .clicked()
                            && let Some(id) = selected
                        {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.snap_harness_object(id, aux, target)
                            }));
                        }
                    }
                });
            }
            // HWS-021: an annotation at the typed point.
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut d.text)
                        .hint_text(i.tr("Annotation"))
                        .desired_width(120.0),
                );
                ui.checkbox(&mut d.leader, i.tr("Leader line to the selected object"));
                if ui.button(i.tr("Annotate")).clicked() {
                    let (text, at) = (d.text.clone(), d.at.clone());
                    let target = if d.leader { selected } else { None };
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.annotate_harness(&text, point(&at)?, target).map(drop)
                    }));
                }
            });
            for a in ax::annotations(doc, document) {
                ui.label(format!(
                    "{}{}",
                    a.text(ax::TEXT_KEY),
                    if ax::leader(a).is_some() { " *" } else { "" }
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_doc as hd;
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;

    #[test]
    fn a_part_snapped_to_a_plane_edge_midpoint_is_constrained_and_annotations() {
        // HWS-020, HWS-021 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        crate::harness_place_ui::tests::library_connector(&mut s, "C-1");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let part = s
            .place_harness_part(
                ws,
                crate::harness_place_ui::Source::Library,
                "C-1",
                "",
                At::Free([300.0, 300.0, 0.0]),
            )
            .unwrap();
        let plane = s
            .add_harness_auxiliary(Kind::Plane, [0.0, 0.0, 0.0], Some([100.0, 50.0, 0.0]))
            .unwrap();
        // Snap points: 4 corners, the centre, then the edge midpoints from the first edge.
        s.snap_harness_object(part, plane, 5).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(part).unwrap()), [50.0, 0.0, 0.0]);
        let constraints = hm::constraints(doc, ws);
        assert_eq!(constraints.len(), 1);
        assert_eq!(hm::ends(constraints[0]), Some((plane, part)));
        assert_eq!(constraints[0].text(hm::CONSTRAINT_KIND_KEY), hm::OFFSET);
        // The plane is the master: moving it takes the part along.
        s.move_harness_objects(&[plane], [0.0, 10.0, 0.0], false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(part).unwrap()), [50.0, 10.0, 0.0]);
        s.annotate_harness("Check pin 1", [10.0, 10.0, 10.0], Some(part))
            .unwrap();
        s.annotate_harness("General note", [0.0, 80.0, 0.0], None)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let notes = ax::annotations(doc, ws);
        assert_eq!(notes.iter().filter(|a| ax::leader(a).is_some()).count(), 1);
        assert_eq!(notes.len(), 2);
        // Planes, parts' annotations and leaders are drawn.
        assert_eq!(s.harness_auxiliary_meshes(ws).len(), 1 + 2 + 1);
    }
}
