//! Auxiliary objects and annotations in the desktop (T10.35; spec HWS-020, HWS-021): the
//! document panel adds auxiliary points, lines, planes and coordinate systems by typed
//! points or by clicks, snaps the selected part or auxiliary object onto one of their snap
//! points (an offset constraint follows), and starts Annotation, whose clicks take a key point
//! and the place of the text; the 3D view draws them.

use eframe::egui;
use seized_core::harness_auxiliary::{self as ax, Kind};
use seized_core::harness_manipulate as hm;
use seized_core::object::ObjectId;
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::handles3d::{self, PREVIEW};
use crate::harness_aim_ui::{Aim, On};
use crate::harness_library_ui::Ask;
use crate::state::AppState;
use crate::viewport3d::Mark3d;

/// What the Auxiliary section holds between frames.
#[derive(Debug, Clone, PartialEq)]
pub struct AuxDraft {
    pub kind: Kind,
    pub at: [String; 3],
    pub end: [String; 3],
    pub aux: Option<ObjectId>,
    pub target: usize,
}

/// What clicks place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Auxiliary(Kind),
    Annotation,
}

/// An auxiliary object or annotation being placed by clicks (T14.23).
#[derive(Debug, Clone)]
pub struct Aid {
    what: What,
    /// The point clicked first, and the object it is on.
    first: Option<(Vec3, Option<ObjectId>)>,
    text: String,
    message: Option<String>,
}

impl Aid {
    pub(crate) fn first(&self) -> Option<Vec3> {
        self.first.map(|f| f.0)
    }
}

impl What {
    fn label(self) -> &'static str {
        match self {
            What::Auxiliary(k) => k.label(),
            What::Annotation => "Annotation",
        }
    }

    fn asks(self, first: bool) -> &'static str {
        match (self, first) {
            (What::Auxiliary(Kind::Point), _) => "Click where the point goes",
            (What::Auxiliary(Kind::CoordinateSystem), _) => {
                "Click where the coordinate system goes"
            }
            (What::Auxiliary(Kind::Line), true) => "Click where the line starts",
            (What::Auxiliary(Kind::Line), false) => "Click where the line ends",
            (What::Auxiliary(Kind::Plane), true) => "Click a corner of the plane",
            (What::Auxiliary(Kind::Plane), false) => "Click the opposite corner",
            (What::Annotation, true) => {
                "Click the point of an object it is about, or free space for a note without a line"
            }
            (What::Annotation, false) => "Click where the text goes",
        }
    }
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

    /// Adds annotation `text` at `at` (HWS-021), with a leader line to a point of an object
    /// when given.
    pub fn annotate_harness(
        &mut self,
        text: &str,
        at: [f64; 3],
        target: Option<(ObjectId, [f64; 3])>,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, c) = ax::annotate(self.project_doc()?, document, text, at, target)?;
        self.harness_project_commit("Annotation", vec![c])?;
        Ok(id)
    }

    /// Starts placing `what` by clicks.
    pub fn start_harness_aid(&mut self, what: What) -> Result<(), String> {
        self.required_harness_document()?;
        self.harness_command_anew(move |s| s.start_harness_aid(what));
        self.harness_aid = Some(Aid {
            what,
            first: None,
            text: String::new(),
            message: None,
        });
        Ok(())
    }

    /// The object `aim` is on.
    fn harness_aimed_at(&self, aim: &Aim) -> Option<ObjectId> {
        use seized_core::harness_paths::End;
        match aim.on {
            On::Free | On::Pin(End::Free(_)) => None,
            On::Surface { on, .. } | On::Auxiliary(on) => Some(on),
            On::Mounting { target, .. } => Some(target),
            On::Pin(End::Pin { placement, .. }) => Some(placement),
            On::Pin(End::Aux(id)) => Some(id),
            On::KeyPoint => {
                let document = self.open_harness_document_id()?;
                let doc = self.project_doc().ok()?;
                seized_core::harness_measure::owned_key_points(doc, document)
                    .into_iter()
                    .find(|(_, p)| (*p - aim.at).length() < 1e-6)
                    .map(|(id, _)| id)
            }
        }
    }

    /// Takes the 3D view's click while something is placed by clicks. `true` when taken.
    pub(crate) fn take_harness_aid_click(&mut self) -> bool {
        if self.harness_aid.is_none() || self.open_harness_document_id().is_none() {
            return false;
        }
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let last = self.harness_last_point();
        let r = match self.harness_aim(&c, last) {
            Some(aim) => self.harness_aid_click(&aim),
            None => Err("Nothing there to take a point on".into()),
        };
        if let Some(a) = &mut self.harness_aid {
            a.message = r.err();
        }
        true
    }

    fn harness_aid_click(&mut self, aim: &Aim) -> Result<(), String> {
        let on = self.harness_aimed_at(aim);
        let a = self.harness_aid.clone().ok_or("No command is waiting")?;
        let two = match a.what {
            What::Auxiliary(k) => matches!(k, Kind::Line | Kind::Plane),
            // HWS-021: clicked once in free space, a note without a line.
            What::Annotation => on.is_some(),
        };
        let at = |p: Vec3| [p.x, p.y, p.z];
        match (a.what, a.first) {
            (_, None) if two => {
                if let Some(a) = &mut self.harness_aid {
                    a.first = Some((aim.at, on));
                }
                return Ok(());
            }
            (What::Annotation, first) => {
                let target = first.and_then(|(p, on)| Some((on?, at(p))));
                self.annotate_harness(&a.text, aim.point(), target)?;
            }
            (What::Auxiliary(kind), first) => {
                let (from, on) = first.unwrap_or((aim.at, on));
                let document = self.required_harness_document()?;
                let (id, c) = ax::add(document, kind, at(from), first.map(|_| aim.point()))?;
                let mut cs = vec![c];
                // HWS-020: put on an object, it follows it.
                if let Some(on) = on {
                    let doc = self.project_doc()?;
                    let tie = hm::add_constraints(doc, document, on, &[id], hm::OFFSET, 0.0)?;
                    cs.extend(tie);
                }
                self.harness_project_commit(kind.label(), cs)?;
            }
        }
        // Ready for the next one.
        if let Some(a) = &mut self.harness_aid {
            a.first = None;
        }
        Ok(())
    }

    /// What the next click would make.
    pub(crate) fn harness_aid_marks(&self, out: &mut Vec<Mark3d>, aim: Option<&Aim>) {
        let Some(a) = &self.harness_aid else { return };
        let (Some((from, _)), Some(aim)) = (a.first, aim) else {
            return;
        };
        let to = aim.at;
        if a.what == What::Auxiliary(Kind::Plane) {
            let (x, y) = (v3(to.x, from.y, from.z), v3(from.x, to.y, from.z));
            let opposite = v3(to.x, to.y, from.z);
            out.push(Mark3d::Line {
                points: vec![from, x, opposite, y, from],
                color: PREVIEW,
                width: 2.0,
            });
        } else {
            handles3d::measured(out, &[from, to]);
        }
    }

    /// The meshes of document `document`'s auxiliary objects, and a small cube where each
    /// annotation's text begins: its text and leader line are drawn over the scene.
    pub(crate) fn harness_auxiliary_meshes(&self, document: ObjectId) -> Vec<(ObjectId, Mesh)> {
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        let own = ax::auxiliaries(doc, document)
            .into_iter()
            .flat_map(|o| ax::meshes(o).into_iter().map(|m| (o.id, m)));
        let notes = ax::annotations(doc, document).into_iter().map(|a| {
            let [x, y, z] = hm::origin(doc, a);
            let (at, h) = (v3(x, y, z), v3(1.0, 1.0, 1.0));
            (a.id, Mesh::cuboid(at - h, at + h, LEADER_COLOR))
        });
        own.chain(notes).collect()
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
                if crate::widgets::add_button(ui, i.tr("Add"), true) {
                    let (kind, at, end) = (d.kind, d.at.clone(), d.end.clone());
                    asks.push(Box::new(move |s: &mut AppState| {
                        let second = matches!(kind, Kind::Line | Kind::Plane)
                            .then(|| point(&end))
                            .transpose()?;
                        s.add_harness_auxiliary(kind, point(&at)?, second).map(drop)
                    }));
                }
                if ui.button(i.tr("By clicks")).clicked() {
                    let what = What::Auxiliary(d.kind);
                    asks.push(Box::new(move |s: &mut AppState| s.start_harness_aid(what)));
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
                        })
                        .response
                        .accessible_name(i.tr("Auxiliary object"));
                    if let Some(a) = chosen.map(|k| auxes[k]) {
                        let names = ax::snap_names(a);
                        let text = names.get(d.target).copied().unwrap_or_default();
                        egui::ComboBox::from_id_salt(("harness_aux_target", document))
                            .selected_text(i.tr(text))
                            .show_ui(ui, |ui| {
                                for (k, n) in names.iter().enumerate() {
                                    ui.selectable_value(&mut d.target, k, i.tr(n));
                                }
                            })
                            .response
                            .accessible_name(i.tr("Snap point"));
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
            if ui.button(i.tr("Annotation")).clicked() {
                asks.push(Box::new(|s: &mut AppState| {
                    s.start_harness_aid(What::Annotation)
                }));
            }
            for a in ax::annotations(doc, document) {
                ui.label(format!(
                    "{}{}",
                    a.text(ax::TEXT_KEY),
                    if ax::leader(doc, a).is_some() {
                        " *"
                    } else {
                        ""
                    }
                ));
            }
        });
}

/// The command bar of what is placed by clicks.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut a) = state.harness_aid.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr(a.what.label()))
        .id(egui::Id::unique("harness_aid"))
        .open(&mut open)
        .resizable(false)
        .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
        .show(ctx, |ui| {
            if a.what == What::Annotation {
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Text"));
                    ui.add(crate::widgets::text_field(&mut a.text, 200.0))
                        .labelled_by(l.id);
                });
            }
            ui.label(i.tr(a.what.asks(a.first.is_none())));
            if let Some(m) = &a.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if open {
        state.harness_aid = Some(a);
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    for (id, desc, what) in [
        (
            "harness.auxiliary_point",
            "Put an auxiliary point where is clicked",
            What::Auxiliary(Kind::Point),
        ),
        (
            "harness.auxiliary_line",
            "Draw an auxiliary line between two clicks",
            What::Auxiliary(Kind::Line),
        ),
        (
            "harness.auxiliary_plane",
            "Draw an auxiliary plane from corner to corner",
            What::Auxiliary(Kind::Plane),
        ),
        (
            "harness.auxiliary_system",
            "Put an auxiliary coordinate system where is clicked",
            What::Auxiliary(Kind::CoordinateSystem),
        ),
        (
            "harness.annotation",
            "Write a note in the 3D document, with a line to what it is about or without one",
            What::Annotation,
        ),
    ] {
        r.register(
            ActionDef::new(id, what.label(), desc)
                .scope(KeyScope::View3d)
                .ui_only(),
            move |s: &mut AppState, _| s.start_harness_aid(what).map_err(ActionError::Failed),
        );
    }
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
        s.annotate_harness(
            "Check pin 1",
            [10.0, 10.0, 10.0],
            Some((part, [50.0, 10.0, 0.0])),
        )
        .unwrap();
        s.annotate_harness("General note", [0.0, 80.0, 0.0], None)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let notes = ax::annotations(doc, ws);
        assert_eq!(
            notes
                .iter()
                .filter(|a| ax::leader(doc, a).is_some())
                .count(),
            1
        );
        assert_eq!(notes.len(), 2);
        // The plane and both annotations can be picked.
        assert_eq!(s.harness_auxiliary_meshes(ws).len(), 1 + 2);
    }
}
