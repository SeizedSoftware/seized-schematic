//! Patterns, alignment and copied shapes in the desktop (T10.36; spec HPRJ-061, HPRJ-070,
//! HPRJ-072): the document panel's Patterns and alignment section creates a pattern of the
//! selected parts, lists the patterns with Delete (whole pattern) and Delete node only, places
//! the first selected object's face on the second's (N flips it) or its origin on the
//! second's, and copies the first selected path's shape onto the second.

use eframe::egui;
use seized_core::harness_align::{self as al, Face};
use seized_core::harness_pattern::{self as pt, Pattern};
use seized_core::object::ObjectId;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// What the section holds between frames.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternDraft {
    pub counts: [String; 3],
    pub distance: [String; 3],
    pub prefix: String,
    pub separator: String,
    pub first: String,
    pub source_face: usize,
    pub target_face: usize,
    pub flip: bool,
    pub source_reversed: bool,
    pub target_reversed: bool,
}

impl Default for PatternDraft {
    fn default() -> Self {
        let p = Pattern::default();
        PatternDraft {
            counts: p.counts.map(|c| c.to_string()),
            distance: p.distance.map(|d| d.to_string()),
            prefix: p.prefix,
            separator: p.separator,
            first: p.first.to_string(),
            source_face: 1,
            target_face: 0,
            flip: false,
            source_reversed: false,
            target_reversed: false,
        }
    }
}

impl PatternDraft {
    fn pattern(&self) -> Result<Pattern, String> {
        let whole = |t: &str| {
            t.trim()
                .parse::<usize>()
                .map_err(|_| format!("{t} is no whole number"))
        };
        let dec = |t: &str| {
            t.trim()
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| format!("{t} is no number"))
        };
        Ok(Pattern {
            counts: [
                whole(&self.counts[0])?,
                whole(&self.counts[1])?,
                whole(&self.counts[2])?,
            ],
            distance: [
                dec(&self.distance[0])?,
                dec(&self.distance[1])?,
                dec(&self.distance[2])?,
            ],
            prefix: self.prefix.clone(),
            separator: self.separator.clone(),
            first: whole(&self.first)?,
        })
    }
}

impl AppState {
    /// Create pattern (HPRJ-061) of `sources` in the open document.
    pub fn create_harness_pattern(
        &mut self,
        sources: &[ObjectId],
        p: &Pattern,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, cs) = pt::create(self.project_doc()?, document, sources, p)?;
        self.harness_project_commit("Create pattern", cs)?;
        Ok(id)
    }

    /// Delete of a pattern (HPRJ-061): `whole` removes every member with the node, else
    /// only the node goes and the members stay on their own.
    pub fn delete_harness_pattern(&mut self, pattern: ObjectId, whole: bool) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let cs = if whole {
            let member = pt::members(doc, document, pattern)
                .into_iter()
                .next()
                .ok_or("The pattern has no members")?;
            pt::delete_whole(doc, document, member)
        } else {
            pt::delete_node(doc, document, pattern)
        };
        self.harness_project_commit("Delete pattern", cs)
    }

    fn box_of(&self, id: ObjectId) -> Result<([f64; 3], [f64; 3]), String> {
        let doc = self.project_doc()?;
        let o = doc.get(id).ok_or("No such object")?;
        let (lo, hi) = self.harness_bounds(doc, o);
        Ok(([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]))
    }

    /// Place surface on surface (HPRJ-070): `source`'s face `sf` against `target`'s `tf`.
    pub fn align_harness_surfaces(
        &mut self,
        source: ObjectId,
        sf: Face,
        target: ObjectId,
        tf: Face,
        flip: bool,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let (sb, tb) = (self.box_of(source)?, self.box_of(target)?);
        let cs =
            al::surface_on_surface(self.project_doc()?, document, source, sb, sf, tb, tf, flip)?;
        self.harness_project_commit("Place surface on surface", cs)
    }

    /// Place point on point (HPRJ-070): `source`'s origin onto `target`'s.
    pub fn align_harness_points(
        &mut self,
        source: ObjectId,
        target: ObjectId,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let origin = |id: ObjectId| {
            doc.get(id)
                .map(|o| seized_core::harness_manipulate::origin(doc, o))
                .ok_or("No such object")
        };
        let cs = al::point_on_point(doc, document, source, origin(source)?, origin(target)?)?;
        self.harness_project_commit("Place point on point", cs)
    }

    /// Copy and paste shape (HPRJ-072).
    pub fn copy_harness_shape(
        &mut self,
        source: ObjectId,
        source_reversed: bool,
        target: ObjectId,
        target_reversed: bool,
    ) -> Result<(), String> {
        let cs = al::copy_shape(
            self.project_doc()?,
            source,
            source_reversed,
            target,
            target_reversed,
        )?;
        self.harness_project_commit("Paste shape", cs)
    }
}

/// The Patterns and alignment section of the document panel.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    d: &mut PatternDraft,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let selected = state.selection3d.clone();
    egui::CollapsingHeader::new(i.tr("Patterns and alignment"))
        .id_salt(("harness_patterns", document))
        .show(ui, |ui| {
            egui::Grid::new(("harness_pattern_grid", document)).show(ui, |ui| {
                ui.label(i.tr("Number"));
                for t in d.counts.iter_mut() {
                    ui.add(egui::TextEdit::singleline(t).desired_width(30.0));
                }
                ui.end_row();
                ui.label(i.tr("Distance (mm)"));
                for t in d.distance.iter_mut() {
                    ui.add(egui::TextEdit::singleline(t).desired_width(30.0));
                }
                ui.end_row();
                ui.label(i.tr("Naming"));
                ui.add(egui::TextEdit::singleline(&mut d.prefix).desired_width(30.0));
                ui.add(egui::TextEdit::singleline(&mut d.separator).desired_width(20.0));
                ui.add(egui::TextEdit::singleline(&mut d.first).desired_width(30.0));
                ui.end_row();
            });
            if ui
                .add_enabled(
                    !selected.is_empty(),
                    egui::Button::new(i.tr("Create pattern")),
                )
                .clicked()
            {
                let (p, sel) = (d.pattern(), selected.clone());
                asks.push(Box::new(move |s: &mut AppState| {
                    s.create_harness_pattern(&sel, &p?).map(drop)
                }));
            }
            for p in pt::patterns(doc, document) {
                let id = p.id;
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "{} ({})",
                        p.text(pt::NAME_KEY),
                        pt::members(doc, document, id).len()
                    ));
                    if ui.small_button(i.tr("Delete")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.delete_harness_pattern(id, true)
                        }));
                    }
                    if ui.small_button(i.tr("Delete node only")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.delete_harness_pattern(id, false)
                        }));
                    }
                });
            }
            ui.separator();
            // HPRJ-070: the first selected object goes onto the second.
            let pair = (selected.len() == 2).then(|| (selected[0], selected[1]));
            ui.horizontal(|ui| {
                for (v, salt) in [(&mut d.source_face, "src"), (&mut d.target_face, "dst")] {
                    egui::ComboBox::from_id_salt(("harness_face", salt, document))
                        .selected_text(Face::ALL[*v].label())
                        .width(40.0)
                        .show_ui(ui, |ui| {
                            for (k, f) in Face::ALL.iter().enumerate() {
                                ui.selectable_value(v, k, f.label());
                            }
                        })
                        .response
                        .accessible_name(i.tr("Face"));
                }
                // N flips the face (HPRJ-070).
                if ui.input(|k| k.key_pressed(egui::Key::N))
                    && !ui.ctx().egui_wants_keyboard_input()
                {
                    d.flip = !d.flip;
                }
                ui.checkbox(&mut d.flip, i.tr("Flip (N)"));
                if ui
                    .add_enabled(
                        pair.is_some(),
                        egui::Button::new(i.tr("Place surface on surface")),
                    )
                    .clicked()
                    && let Some((a, b)) = pair
                {
                    let (sf, tf, flip) =
                        (Face::ALL[d.source_face], Face::ALL[d.target_face], d.flip);
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.align_harness_surfaces(a, sf, b, tf, flip)
                    }));
                }
                if ui
                    .add_enabled(
                        pair.is_some(),
                        egui::Button::new(i.tr("Place point on point")),
                    )
                    .clicked()
                    && let Some((a, b)) = pair
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.align_harness_points(a, b)
                    }));
                }
            });
            // HPRJ-072: the first selected path's shape onto the second.
            ui.horizontal(|ui| {
                ui.checkbox(&mut d.source_reversed, i.tr("Source from its end"));
                ui.checkbox(&mut d.target_reversed, i.tr("Target from its end"));
                if ui
                    .add_enabled(pair.is_some(), egui::Button::new(i.tr("Copy shape")))
                    .clicked()
                    && let Some((a, b)) = pair
                {
                    let (sr, tr) = (d.source_reversed, d.target_reversed);
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.copy_harness_shape(a, sr, b, tr)
                    }));
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_doc as hd;
    use seized_core::harness_manipulate as hm;
    use seized_core::harness_navigator::At;
    use seized_core::harness_paths::{self as hpa, PathKind};
    use seized_core::harness_project as hpj;
    use seized_geom::view3d::v3;

    fn setup(tmp: &std::path::Path) -> (crate::actions::tests::Checked, ObjectId) {
        let mut s = test_state(tmp);
        let lib = s.create_harness_library(tmp, "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.join("work"),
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
        (s, ws)
    }

    #[test]
    fn a_pattern_of_three_by_two_and_its_node_deleted() {
        // HPRJ-061 AC.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, ws) = setup(tmp.path());
        let c = s
            .place_harness_part(
                ws,
                crate::harness_place_ui::Source::Library,
                "C-1",
                "",
                At::Free([0.0; 3]),
            )
            .unwrap();
        let p = Pattern {
            counts: [3, 2, 1],
            distance: [30.0, -40.0, 0.0],
            prefix: "X".into(),
            separator: "-".into(),
            first: 10,
        };
        let node = s.create_harness_pattern(&[c], &p).unwrap();
        let doc = &s.session().unwrap().doc;
        let members = pt::members(doc, ws, node);
        assert_eq!(members.len(), 6);
        let names: Vec<&str> = members
            .iter()
            .map(|m| doc.get(*m).unwrap().text(hd::NAME_KEY))
            .collect();
        assert!(
            names.contains(&"X-10") && names.contains(&"X-14"),
            "{names:?}"
        );
        assert!(
            members
                .iter()
                .any(|m| hd::position(doc.get(*m).unwrap()) == [60.0, -40.0, 0.0])
        );
        // A member does not move alone, nor is it patterned again; the node moves them all.
        assert!(
            s.move_harness_objects(&[c], [1.0, 0.0, 0.0], false)
                .is_err()
        );
        assert!(s.create_harness_pattern(&[c], &p).is_err());
        s.move_harness_objects(&[node], [0.0, 0.0, 5.0], false)
            .unwrap();
        assert_eq!(
            hd::position(s.session().unwrap().doc.get(c).unwrap()),
            [0.0, 0.0, 5.0]
        );
        // Delete node only: six independent connectors remain.
        s.delete_harness_pattern(node, false).unwrap();
        let doc = &s.session().unwrap().doc;
        let placed: Vec<_> = doc
            .children(ws)
            .filter(|o| o.class == hd::PLACEMENT_CLASS)
            .collect();
        assert_eq!(placed.len(), 6);
        assert!(placed.iter().all(|o| pt::pattern_of(o).is_none()));
        assert!(pt::patterns(doc, ws).is_empty());
        s.move_harness_objects(&[c], [1.0, 0.0, 0.0], false)
            .unwrap();
        // Deleting a member of a pattern deletes the pattern with its originals.
        let p2 = Pattern {
            counts: [2, 1, 1],
            ..Pattern::default()
        };
        let node = s.create_harness_pattern(&[c], &p2).unwrap();
        s.delete_harness_pattern(node, true).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.children(ws)
                .filter(|o| o.class == hd::PLACEMENT_CLASS)
                .count(),
            5
        );
    }

    #[test]
    fn faces_aligned_and_flipped_and_a_shape_copied() {
        // HPRJ-070, HPRJ-072 AC.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, ws) = setup(tmp.path());
        let a = s
            .place_harness_part(
                ws,
                crate::harness_place_ui::Source::Library,
                "C-1",
                "",
                At::Free([0.0; 3]),
            )
            .unwrap();
        let b = s
            .place_harness_part(
                ws,
                crate::harness_place_ui::Source::Library,
                "C-1",
                "",
                At::Free([100.0, 0.0, 0.0]),
            )
            .unwrap();
        // A's +X face against B's -X face: no turn, A moves next to B.
        let (sb, tb) = (s.box_of(a).unwrap(), s.box_of(b).unwrap());
        s.align_harness_surfaces(a, Face::ALL[1], b, Face::ALL[0], false)
            .unwrap();
        let na = s.box_of(a).unwrap();
        assert!((na.1[0] - tb.0[0]).abs() < 1e-9, "{na:?} {tb:?}");
        assert!((na.1[0] - na.0[0] - (sb.1[0] - sb.0[0])).abs() < 1e-9);
        // N flips: A turns half round to face the same way as B's face.
        s.align_harness_surfaces(a, Face::ALL[1], b, Face::ALL[0], true)
            .unwrap();
        let o = s.session().unwrap().doc.get(a).unwrap().clone();
        let x = hm::orientation(&o).rotate(v3(1.0, 0.0, 0.0));
        assert!((x.x + 1.0).abs() < 1e-9, "{x:?}");
        // Point on point: A's origin on B's.
        s.align_harness_points(a, b).unwrap();
        assert_eq!(
            hd::position(s.session().unwrap().doc.get(a).unwrap()),
            [100.0, 0.0, 0.0]
        );
        // HPRJ-072: a 4-point bundle's shape copied to another bundle.
        let draw = |s: &mut AppState, pts: &[[f64; 3]]| {
            s.start_harness_path(PathKind::Bundle).unwrap();
            for p in pts {
                s.harness_path_point(*p).unwrap();
            }
            s.finish_harness_path(None).unwrap()
        };
        let src = draw(
            &mut s,
            &[
                [0.0; 3],
                [10.0, 0.0, 0.0],
                [10.0, 10.0, 0.0],
                [20.0, 10.0, 0.0],
            ],
        );
        let dst = draw(&mut s, &[[0.0, 100.0, 0.0], [50.0, 100.0, 0.0]]);
        s.copy_harness_shape(src, false, dst, false).unwrap();
        let doc = &s.session().unwrap().doc;
        let pts = |id: ObjectId| -> Vec<[f64; 3]> {
            hpa::points(doc, doc.get(id).unwrap())
                .iter()
                .map(|p| [p.at.x, p.at.y, p.at.z])
                .collect()
        };
        let (ps, pd) = (pts(src), pts(dst));
        assert_eq!(ps.len(), pd.len());
        for (p, q) in ps.iter().zip(&pd) {
            assert_eq!([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [0.0, 100.0, 0.0]);
        }
        let short = draw(&mut s, &[[0.0; 3], [1.0, 0.0, 0.0]]);
        assert!(s.copy_harness_shape(short, false, dst, false).is_err());
    }
}
