//! The placement history and bookmarks (T10.39; spec HPRJ-029, HPRJ-030): parts placed in
//! the open document this session and the user's bookmarked parts, each placed again from
//! the part navigator without searching the library.

use eframe::egui;
use seized_core::harness_bookmarks::{self as hb, PartKey};
use seized_core::object::{Document, ObjectId};
use seized_core::parts;

use crate::harness_library_ui::Ask;
use crate::harness_place_ui::{PartNavigator, Source};
use crate::i18n::I18n;
use crate::state::AppState;

/// Where the bookmarks would sit among the settings: resetting settings under a prefix of
/// it deletes them (HPRJ-030).
pub(crate) const BOOKMARKS_PATH: &str = "user.harness.bookmarks";

impl AppState {
    /// The user's bookmarks (HPRJ-030), opened (made when there are none) on first use.
    pub(crate) fn harness_bookmarks_db(
        &mut self,
    ) -> Result<&mut seized_store::parts_store::PartsDb, String> {
        if self.harness_bookmarks.is_none() {
            self.harness_bookmarks = Some(seized_store::harness_bookmarks::open(
                &self.config,
                &self.env.user(),
            )?);
        }
        Ok(self.harness_bookmarks.as_mut().expect("opened above"))
    }

    /// The parts a part to place is read from: the open library, the user's bookmarks
    /// (opened by [`Self::harness_bookmarks_db`] first) or the project's own copies.
    pub(crate) fn harness_part_source(&self, from: Source) -> Result<&Document, String> {
        match from {
            Source::Library => self.library_doc(),
            Source::Bookmarks => self
                .harness_bookmarks
                .as_ref()
                .map(|b| &b.session.doc)
                .ok_or_else(|| "The bookmarks are not open".into()),
            Source::Project => self.project_doc(),
            Source::Prototype => self
                .harness_prototype
                .as_ref()
                .map(|p| &p.source.0)
                .ok_or_else(|| "No prototype is in hand".into()),
        }
    }

    /// Notes part `number`/`variant` of the project placed in `document` (HPRJ-029).
    pub(crate) fn record_harness_placement(
        &mut self,
        document: ObjectId,
        number: &str,
        variant: &str,
    ) {
        let Some(part) = self
            .session()
            .and_then(|s| seized_core::part_reference::stored(&s.doc, number, variant))
            .cloned()
        else {
            return;
        };
        if let Some(p) = self
            .harness_panel
            .as_mut()
            .filter(|p| p.document == Some(document))
        {
            p.history.record(&part);
        }
    }

    /// Add to bookmarks (HPRJ-030): part `number`/`variant` of `from`.
    pub fn add_harness_bookmark(
        &mut self,
        from: Source,
        number: &str,
        variant: &str,
    ) -> Result<(), String> {
        self.harness_bookmarks_db()?;
        let marks = self.harness_bookmarks.as_ref().expect("opened above");
        let changes = hb::add(
            &marks.session.doc,
            marks.root,
            self.harness_part_source(from)?,
            number,
            variant,
        )?;
        let marks = self.harness_bookmarks.as_mut().expect("opened above");
        marks
            .session
            .commit("Add bookmark", changes)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Add bookmarks (HPRJ-030): the library parts chosen; those that are bookmarks stay so.
    pub(crate) fn add_harness_bookmarks(&mut self, parts: &[PartKey]) -> Result<(), String> {
        for (n, v) in parts {
            let marks = self.harness_bookmarks_db()?;
            if parts::find(&marks.session.doc, n, v).is_none() {
                self.add_harness_bookmark(Source::Library, n, v)?;
            }
        }
        Ok(())
    }

    /// Add to bookmarks for the selected placed parts (HPRJ-030, Ctrl+B).
    pub fn bookmark_selected_harness_parts(&mut self) -> Result<usize, String> {
        let doc = self.project_doc()?;
        let keys: Vec<PartKey> = self
            .selection3d
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter_map(hb::placed_part)
            .collect();
        if keys.is_empty() {
            return Err("Select placed parts to bookmark".into());
        }
        for (n, v) in &keys {
            self.add_harness_bookmark(Source::Project, n, v)?;
        }
        Ok(keys.len())
    }

    /// Delete bookmark (HPRJ-030).
    pub fn delete_harness_bookmark(&mut self, number: &str, variant: &str) -> Result<(), String> {
        let marks = self.harness_bookmarks_db()?;
        let changes = hb::remove(&marks.session.doc, number, variant)?;
        marks
            .session
            .commit("Delete bookmark", changes)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// What is wanted of a part listed.
#[derive(Clone, Copy, PartialEq)]
enum Want {
    Place,
    Delete,
}

/// One list of parts to place: a row per part, chosen by a click; a double-click or its menu
/// places it. The menu deletes the row's bookmark.
fn rows(
    ui: &mut egui::Ui,
    i: &I18n,
    nav: &mut PartNavigator,
    from: Source,
    keys: &[(PartKey, String)],
) -> Option<Want> {
    let mut want = None;
    egui::Grid::new(("harness_nav_rows", from == Source::Bookmarks))
        .striped(true)
        .show(ui, |ui| {
            for (key, description) in keys {
                let on = nav.from == from && nav.chosen.as_ref() == Some(key);
                let r = ui.selectable_label(on, &key.0);
                if r.clicked() || r.double_clicked() || r.secondary_clicked() {
                    nav.choose(key.clone(), from);
                }
                if r.double_clicked() {
                    want = Some(Want::Place);
                }
                r.context_menu(|ui| {
                    if ui.button(i.tr("Place")).clicked() {
                        want = Some(Want::Place);
                        ui.close();
                    }
                    if from == Source::Bookmarks && ui.button(i.tr("Delete")).clicked() {
                        want = Some(Want::Delete);
                        ui.close();
                    }
                });
                ui.label(&key.1);
                ui.label(description);
                ui.end_row();
            }
        });
    want
}

/// The Place button of a list, for the part chosen in it.
fn place_button(ui: &mut egui::Ui, i: &I18n, chosen: bool, want: &mut Option<Want>) {
    let r = ui.add_enabled(chosen, egui::Button::new(i.tr("Place")));
    if r.on_hover_text(i.tr("Places the part the way its type is placed"))
        .clicked()
    {
        *want = Some(Want::Place);
    }
}

fn described(doc: &Document, key: &PartKey) -> (PartKey, String) {
    let d = parts::find(doc, &key.0, &key.1)
        .map(|o| o.text("part.description").to_string())
        .unwrap_or_default();
    (key.clone(), d)
}

/// The navigator's Placement history and Bookmarks sections (HPRJ-029, HPRJ-030). `true` when
/// the part now chosen is to be placed.
pub fn sections(
    state: &AppState,
    ui: &mut egui::Ui,
    nav: &mut PartNavigator,
    asks: &mut Vec<Ask>,
) -> bool {
    let i = state.i18n.clone();
    let document = state.open_harness_document_id();
    let history: Vec<PartKey> = state
        .harness_panel
        .as_ref()
        .filter(|p| p.document.is_some() && p.document == document)
        .map(|p| p.history.0.clone())
        .unwrap_or_default();
    let mut place = false;
    egui::CollapsingHeader::new(format!("{} ({})", i.tr("Placement history"), history.len()))
        .id_salt("harness_nav_history")
        .show(ui, |ui| {
            let Ok(doc) = state.project_doc() else { return };
            let keys: Vec<_> = history.iter().map(|k| described(doc, k)).collect();
            let mut want = rows(ui, &i, nav, Source::Project, &keys);
            let chosen = nav.from == Source::Project && nav.chosen.is_some();
            place_button(ui, &i, chosen && document.is_some(), &mut want);
            place |= want == Some(Want::Place);
        });
    let Some(marks) = state.harness_bookmarks.as_ref() else {
        return place;
    };
    let doc = &marks.session.doc;
    let keys: Vec<_> = hb::list(doc)
        .into_iter()
        .map(|o| {
            let p = parts::Part(o);
            described(doc, &(p.number().to_string(), p.variant().to_string()))
        })
        .collect();
    egui::CollapsingHeader::new(format!("{} ({})", i.tr("Bookmarks"), keys.len()))
        .id_salt("harness_nav_bookmarks")
        .show(ui, |ui| {
            let mut want = rows(ui, &i, nav, Source::Bookmarks, &keys);
            let chosen = nav.chosen.clone().filter(|_| nav.from == Source::Bookmarks);
            ui.horizontal(|ui| {
                place_button(ui, &i, chosen.is_some() && document.is_some(), &mut want);
                let library = state.library_doc().is_ok();
                if ui
                    .add_enabled(library, egui::Button::new(i.tr("Add bookmarks")))
                    .on_hover_text(i.tr("Choose parts of the open library, with Ctrl several"))
                    .clicked()
                {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.choose_part(crate::harness_chooser_ui::Purpose::Bookmark)
                    }));
                }
                let delete = egui::Button::new(i.tr("Delete"));
                let pressed = ui.input(|k| k.key_pressed(egui::Key::Delete))
                    && !ui.ctx().egui_wants_keyboard_input();
                if ui.add_enabled(chosen.is_some(), delete).clicked() || pressed {
                    want = Some(Want::Delete);
                }
            });
            match (want, chosen) {
                (Some(Want::Place), _) => place = true,
                (Some(Want::Delete), Some((n, v))) => {
                    nav.chosen = None;
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.delete_harness_bookmark(&n, &v)
                    }));
                }
                _ => {}
            }
        });
    place
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::harness_place_ui::tests::library_connector;
    use crate::viewport3d::Click;
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;
    use seized_geom::view3d::v3;

    fn workspace(s: &AppState) -> ObjectId {
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id
    }

    fn click(s: &mut AppState, x: f64, y: f64) {
        s.view3d.clicked = Some(Click {
            origin: v3(x, y, 100.0),
            dir: v3(0.0, 0.0, -1.0),
            ctrl: false,
            alt: false,
            shift: false,
            screen: egui::Pos2::ZERO,
        });
    }

    #[test]
    fn placed_again_from_history_bookmarked_across_libraries_and_a_chain_measured() {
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
        library_connector(&mut s, "C-1");
        let ws = workspace(&s);
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0, 0.0, 0.0]))
            .unwrap();
        // HPRJ-029 AC: the connector is in the history and placed again from it.
        let history = |s: &AppState| s.harness_panel.as_ref().unwrap().history.0.clone();
        assert_eq!(history(&s), vec![("C-1".to_string(), String::new())]);
        s.harness_navigator = Some(PartNavigator {
            chosen: Some(("C-1".into(), String::new())),
            from: Source::Project,
            armed: true,
            ..PartNavigator::default()
        });
        click(&mut s, 300.0, 0.0);
        assert!(s.take_harness_place_click());
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.children(ws)
                .filter(|o| o.class == seized_core::harness_doc::PLACEMENT_CLASS)
                .count(),
            2
        );
        // The history is the open document's: reopened, it is empty.
        s.open_harness_document(ws).unwrap();
        assert!(history(&s).is_empty());

        // HPRJ-030 AC: Ctrl+B on the placed part bookmarks it.
        s.selection3d = vec![x1];
        assert_eq!(s.bookmark_selected_harness_parts().unwrap(), 1);
        assert!(s.bookmark_selected_harness_parts().is_err());
        // Another project with another library, which has no C-1.
        let other = tmp.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let lib2 = s.create_harness_library(&other, "Lib2", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work2"),
            "Bike",
            &["A".to_string()],
            Some(&lib2.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        assert!(parts::find(s.library_doc().unwrap(), "C-1", "").is_none());
        let ws2 = workspace(&s);
        s.open_harness_document(ws2).unwrap();
        // The bookmarks come back from their file.
        s.harness_bookmarks = None;
        let x = s
            .place_harness_part(ws2, Source::Bookmarks, "C-1", "", At::Free([0.0; 3]))
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(doc.get(x).is_some());
        let copy = seized_core::part_reference::stored(doc, "C-1", "").unwrap();
        assert_eq!(seized_core::harness_pins::pins(doc, copy.id).len(), 2);
        s.delete_harness_bookmark("C-1", "").unwrap();
        assert!(hb::list(&s.harness_bookmarks.as_ref().unwrap().session.doc).is_empty());

        // HPRJ-087 AC: a chain of three points measured on the ground shows the total.
        s.harness_navigator = None;
        let m = &mut s.harness_panel.as_mut().unwrap().measure;
        m.active = true;
        m.links.continued = true;
        for (x, y) in [(500.0, 0.0), (530.0, 40.0), (530.0, 50.0)] {
            click(&mut s, x, y);
            assert!(s.take_harness_measure_click());
        }
        let m = &s.harness_panel.as_ref().unwrap().measure;
        assert_eq!(seized_geom::primitives::chain(&m.links.points).1, 60.0);
        // Stopped, it is gone and clicks select again.
        s.harness_panel.as_mut().unwrap().measure.stop();
        click(&mut s, 0.0, 0.0);
        assert!(!s.take_harness_measure_click());

        // Resetting the settings deletes the bookmarks.
        s.add_harness_bookmark(Source::Project, "C-1", "").unwrap();
        let file = seized_store::harness_bookmarks::path(&s.config, &s.env.user());
        assert!(file.exists());
        s.reset_settings("user.").unwrap();
        assert!(!file.exists() && s.harness_bookmarks.is_none());
    }
}
