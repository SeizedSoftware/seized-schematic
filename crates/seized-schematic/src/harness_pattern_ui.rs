//! Patterns of placed parts in the desktop (T10.36, T14.23; spec HPRJ-061): the document
//! panel's Patterns section makes a pattern of the selected parts, drawn as it would be while
//! it is set, its rows and columns turned with a ring; and lists the patterns with Delete
//! (whole pattern) and Delete node only.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_pattern::{self as pt, Accessories};
use seized_core::object::ObjectId;
use seized_geom::design::Pattern;
use seized_geom::view3d::{Vec3, v3};

use crate::handles3d::{self, PREVIEW};
use crate::harness_library_ui::Ask;
use crate::harness_scene_ui::Shapes;
use crate::state::AppState;
use crate::viewport3d::{Dragged, Mark3d};

/// What the section holds between frames.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternDraft {
    pub pattern: Pattern,
    pub accessories: Accessories,
    /// The settings are open: the copies are drawn and the ring is there.
    pub open: bool,
}

impl Default for PatternDraft {
    fn default() -> Self {
        PatternDraft {
            pattern: pt::default_pattern(),
            accessories: Accessories::default(),
            open: false,
        }
    }
}

impl AppState {
    /// Create pattern (HPRJ-061) of `sources` in the open document.
    pub fn create_harness_pattern(
        &mut self,
        sources: &[ObjectId],
        p: &Pattern,
        accessories: Accessories,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, cs) = pt::create(self.project_doc()?, document, sources, p, accessories)?;
        self.harness_project_commit("Create pattern", cs)?;
        Ok(id)
    }

    /// Delete of a pattern (HPRJ-061): `whole` removes every member with the node, else
    /// only the node goes and the members stay on their own.
    pub fn delete_harness_pattern(&mut self, pattern: ObjectId, whole: bool) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let ids = if whole {
            pt::members(doc, document, pattern)
        } else {
            vec![pattern]
        };
        let cs = seized_core::harness_delete::delete(doc, document, &ids);
        self.harness_project_commit("Delete pattern", cs)
    }

    /// The pattern being set and the place of its first part: while the section is open and
    /// parts that can be patterned are selected.
    pub(crate) fn harness_pattern_set(&self) -> Option<(&Pattern, Vec3)> {
        let d = &self.harness_panel.as_ref()?.patterns;
        let doc = self.project_doc().ok().filter(|_| d.open)?;
        let mut parts = self.selection3d.iter().filter_map(|id| doc.get(*id));
        let first = parts.clone().next()?;
        if !parts.all(pt::patternable) {
            return None;
        }
        let [x, y, z] = hd::position(first);
        Some((&d.pattern, v3(x, y, z)))
    }

    /// Lets go of the ring: the rows and columns are turned.
    pub(crate) fn turn_harness_pattern(&mut self, d: &Dragged) {
        let turned = self
            .harness_pattern_set()
            .and_then(|(p, at)| handles3d::pattern_turn(at, p.rotation, d));
        if let (Some(deg), Some(p)) = (turned, &mut self.harness_panel) {
            p.patterns.pattern.rotation = deg;
        }
    }

    /// The copies where they would be, `ring` being the drag of the ring so far.
    pub(crate) fn harness_pattern_marks(
        &self,
        out: &mut Vec<Mark3d>,
        shapes: &Shapes,
        ring: Option<&Dragged>,
    ) {
        let Some((p, at)) = self.harness_pattern_set() else {
            return;
        };
        let mut p = p.clone();
        if let Some(deg) = ring.and_then(|d| handles3d::pattern_turn(at, p.rotation, d)) {
            p.rotation = deg;
            out.push(handles3d::text(at, format!("{deg:.1}°")));
        }
        for d in p.cells().unwrap_or_default().into_iter().skip(1) {
            let edges = shapes.of(&self.selection3d).flat_map(|s| s.edges());
            handles3d::lines(out, edges.map(|(a, b)| (*a + d, *b + d)), PREVIEW);
        }
    }
}

/// The Patterns section of the document panel.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    d: &mut PatternDraft,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    d.open = false;
    egui::CollapsingHeader::new(i.tr("Patterns"))
        .id_salt(("harness_patterns", document))
        .show(ui, |ui| {
            d.open = true;
            crate::harness_window3d_tools_ui::pattern_fields(ui, i, &mut d.pattern);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut d.accessories.mandatory, i.tr("Mandatory accessories"));
                ui.checkbox(&mut d.accessories.optional, i.tr("Optional accessories"));
            });
            let selected = state.selection3d.clone();
            let create = egui::Button::new(i.tr("Create pattern"));
            if ui.add_enabled(!selected.is_empty(), create).clicked() {
                let (p, accessories) = (d.pattern.clone(), d.accessories);
                asks.push(Box::new(move |s: &mut AppState| {
                    let id = s.create_harness_pattern(&selected, &p, accessories)?;
                    s.selection3d = vec![id];
                    Ok(())
                }));
            }
            for p in pt::patterns(doc, document) {
                let id = p.id;
                ui.horizontal(|ui| {
                    let name = p.text(pt::NAME_KEY);
                    let members = pt::members(doc, document, id).len();
                    ui.label(format!("{name} ({members})"));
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
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;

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
            offsets: [30.0, -40.0, 0.0],
            prefix: "X".into(),
            separator: "-".into(),
            start: 10,
            ..Pattern::default()
        };
        let node = s
            .create_harness_pattern(&[c], &p, Accessories::default())
            .unwrap();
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
        assert!(
            s.create_harness_pattern(&[c], &p, Accessories::default())
                .is_err()
        );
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
        let node = s
            .create_harness_pattern(&[c], &p2, Accessories::default())
            .unwrap();
        let doc = s.project_doc().unwrap();
        let copy = pt::members(doc, ws, node).into_iter().find(|m| *m != c);
        // Replacing one of them is refused, deleting one takes them all.
        assert!(s.replace_harness_objects(&[c], "C-1", "").is_err());
        s.selection3d = vec![copy.unwrap()];
        s.delete_harness_selection().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.children(ws)
                .filter(|o| o.class == hd::PLACEMENT_CLASS)
                .count(),
            5
        );
    }

    #[test]
    fn the_accessories_of_a_part_come_along_when_asked() {
        // HPRJ-061: Mandatory and Optional accessory inclusion.
        use seized_core::harness_accessories as ac;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, ws) = setup(tmp.path());
        let library = crate::harness_place_ui::Source::Library;
        let c = s
            .place_harness_part(ws, library, "C-1", "", At::Free([0.0; 3]))
            .unwrap();
        let doc = s.project_doc().unwrap();
        let (_, a) = ac::attach(doc, ws, (c, None), "C-1", "", "2").unwrap();
        s.harness_project_commit("accessory", vec![a]).unwrap();
        let mut accessories = Accessories {
            mandatory: true,
            optional: false,
        };
        for (optional, n) in [(false, 0), (true, 1)] {
            accessories.optional = optional;
            let p = pt::default_pattern();
            let node = s.create_harness_pattern(&[c], &p, accessories).unwrap();
            let doc = s.project_doc().unwrap();
            let members = pt::members(doc, ws, node);
            let copy = members.into_iter().find(|m| *m != c).unwrap();
            assert_eq!(ac::of_host(doc, ws, copy).len(), n);
            s.undo(1).unwrap();
        }
    }
}
