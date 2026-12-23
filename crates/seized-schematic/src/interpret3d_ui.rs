//! Automatic interpretation of enclosure logic in the application (T8.14, ADR-0132; spec
//! P3D-034): the selected imported items ranked against the project's template enclosures,
//! the chosen template applied.

use seized_core::interpret3d as ip;
use seized_core::object::{Document, Object, ObjectId};

use crate::state::AppState;

impl AppState {
    fn interpret_bounds<'a>(
        &'a self,
        doc: &'a Document,
    ) -> impl Fn(&Object) -> Option<(seized_geom::view3d::Vec3, seized_geom::view3d::Vec3)> + 'a
    {
        move |o: &Object| {
            self.models3d
                .get(o.text(seized_core::placement3d::MODEL_KEY))
                .and_then(|m| m.bounds())
                .or_else(|| seized_core::collision3d::stored_bounds(doc, o))
        }
    }

    /// Automatic interpretation (P3D-034): the templates ranked for the selected items, kept
    /// for the results list.
    pub fn interpret_selection(&mut self) -> Result<usize, String> {
        let new = self.selection3d.clone();
        if new.is_empty() {
            return Err("Select the imported items".into());
        }
        let ranked = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let candidates: Vec<ObjectId> = ip::templates(doc, &new).iter().map(|o| o.id).collect();
            if candidates.is_empty() {
                return Err("The project has no enclosure to take as a template".into());
            }
            let bounds = self.interpret_bounds(doc);
            ip::rank(doc, &new, &candidates, &bounds)
        };
        let n = ranked.len();
        self.interpret_results = ranked;
        Ok(n)
    }

    /// OK in the matching results (P3D-034): `template` applied to the selected items; the
    /// unassigned ones stay selected for manual definition.
    pub fn apply_interpretation(&mut self, template: ObjectId) -> Result<ip::Applied, String> {
        let new = self.selection3d.clone();
        let (applied, changes) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let bounds = self.interpret_bounds(doc);
            ip::apply(doc, &new, template, &bounds)?
        };
        let label = self.i18n.tr("Automatic interpretation").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        self.interpret_results.clear();
        self.selection3d = applied.unassigned.clone();
        Ok(applied)
    }
}

#[cfg(test)]
mod tests {
    use seized_core::mechanics3d::EnclosureType;
    use seized_core::placement3d as p3;

    #[test]
    fn the_selection_is_interpreted_from_the_best_template() {
        // P3D-034 through the application: a copy of an enclosure's panel, imported apart,
        // takes the panel definition and surface of the best-ranked template.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        let other = s.new_layout_space().unwrap();
        let free = s.place_free_panel(other, (744.0, 944.0, 3.0)).unwrap();
        assert!(s.interpret_selection().is_err(), "nothing selected");
        s.selection3d = vec![free];
        assert_eq!(s.interpret_selection().unwrap(), 1);
        let best = s.interpret_results[0].template;
        let applied = s.apply_interpretation(best).unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(free).unwrap();
        assert_eq!(o.parent, Some(applied.enclosure));
        assert_eq!(o.text(p3::NAME_KEY), "Mounting panel");
        assert!(s.interpret_results.is_empty());
    }
}
