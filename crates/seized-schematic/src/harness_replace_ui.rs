//! Replacing and updating parts in the app (T10.52, T14.23; spec HPRJ-063, HPRJ-064). Replace
//! puts the part chosen in the part navigator in the place of the selected objects of one
//! kind; what the new part lacks is listed in a window. Update parts from library lists the
//! parts the library holds newer, takes the ticked ones with Update and lists the replaced ones
//! and, struck through in the error colour with their reasons, the ones not replaced.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_replace::{self as rp, Updated};
use seized_core::object::ObjectId;

use crate::state::AppState;

impl AppState {
    /// Replace (HPRJ-063): the selected objects by the navigator's part, all or none.
    pub fn replace_harness_selection(&mut self) -> Result<(), String> {
        let ids = self.selection3d.clone();
        if ids.is_empty() {
            return Err("Select what to replace".into());
        }
        let (n, v) = self.store_navigator_part()?;
        self.replace_harness_objects(&ids, &n, &v)
    }

    /// Objects `ids` by part `n` (`v`) of the project, all or none.
    pub fn replace_harness_objects(
        &mut self,
        ids: &[ObjectId],
        n: &str,
        v: &str,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let kinds: Vec<Option<seized_core::harness_library::ItemType>> = ids
            .iter()
            .filter_map(|i| doc.get(*i))
            .map(hd::item_type)
            .collect();
        if kinds.windows(2).any(|w| w[0] != w[1]) {
            return Err("Replace objects of one kind at a time".into());
        }
        // HPRJ-061: a pattern's members stay alike.
        let (nodes, members) = seized_core::harness_pattern::whole(doc, document, ids);
        if !nodes.is_empty() && !members.iter().all(|m| ids.contains(m)) {
            return Err("Replace all parts of a pattern, or delete its node first".into());
        }
        let part = seized_core::part_reference::stored(doc, n, v)
            .ok_or("The part is not in the project")?
            .clone();
        let mut work = doc.clone();
        let mut changes = Vec::new();
        for id in ids {
            let cs = match rp::replace(&work, document, *id, &part) {
                Ok(cs) => cs,
                Err(needs) => {
                    let of = work
                        .get(*id)
                        .map_or("", |o| o.text(hd::NAME_KEY))
                        .to_string();
                    let e = format!("Data mismatch for {of}: {n} needs {}", needs.join(", "));
                    self.harness_mismatch = Some(DataMismatch {
                        of,
                        part: n.into(),
                        needs,
                    });
                    return Err(e);
                }
            };
            seized_core::command::apply_raw(&mut work, cs.clone());
            changes.extend(cs);
        }
        self.harness_project_commit_system("Replace", changes)
    }

    /// Update parts from library (HPRJ-064): the parts `wanted`, each with its objects or
    /// not at all.
    pub fn update_harness_parts(
        &mut self,
        wanted: &[(String, String)],
    ) -> Result<Vec<Updated>, String> {
        let library = self.library_doc()?.clone();
        let (result, cs) = rp::update(self.project_doc()?, &library, wanted)?;
        if !cs.is_empty() {
            self.harness_project_commit_system("Update parts from library", cs)?;
        }
        Ok(result)
    }
}

/// What the part to replace with lacks (HPRJ-063), for its window.
#[derive(Debug, Clone, PartialEq)]
pub struct DataMismatch {
    of: String,
    part: String,
    needs: rp::Mismatch,
}

/// Replace: data mismatch, which only informs.
pub fn mismatch_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(m) = &state.harness_mismatch else {
        return;
    };
    let i = &state.i18n;
    let (mut open, mut close) = (true, false);
    egui::Window::new(i.tr("Replace: data mismatch"))
        .id(egui::Id::unique("harness_mismatch"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(format!("{} {}", i.tr("Not replaced:"), m.of));
            ui.label(format!("{} {}", i.tr("What is missing in part"), m.part));
            for n in &m.needs {
                ui.label(format!("• {n}"));
            }
            close = ui.button(i.tr("OK")).clicked();
        });
    if !open || close {
        state.harness_mismatch = None;
    }
}

/// Update parts from library: the parts left unticked and the last update's outcome.
#[derive(Debug, Clone, Default)]
pub struct Updating {
    unticked: Vec<(String, String)>,
    result: Vec<Updated>,
    message: Option<String>,
}

/// The window of Update parts from library (HPRJ-064).
pub fn update_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut p) = state.harness_updating.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (outdated, closed) = match (state.project_doc(), state.library_doc()) {
        (Ok(doc), Ok(library)) => (rp::outdated(doc, library), None),
        (Err(e), _) | (_, Err(e)) => (Vec::new(), Some(e)),
    };
    let (mut open, mut start) = (true, false);
    egui::Window::new(i.tr("Update parts from library"))
        .id(egui::Id::unique("harness_update_parts"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            for key in &outdated {
                let mut on = !p.unticked.contains(key);
                let label = format!("{} {}", key.0, key.1);
                if ui.checkbox(&mut on, label).changed() {
                    if on {
                        p.unticked.retain(|k| k != key);
                    } else {
                        p.unticked.push(key.clone());
                    }
                }
            }
            if let Some(m) = closed.as_ref().or(p.message.as_ref()) {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            } else if outdated.is_empty() {
                ui.label(i.tr("Every part is up to date"));
            }
            for u in &p.result {
                let text = egui::RichText::new(format!("{} {}", u.number, u.variant));
                if u.replaced() {
                    ui.label(text);
                } else {
                    ui.label(text.strikethrough().color(ui.visuals().error_fg_color))
                        .on_hover_text(u.problems.join("\n"));
                }
            }
            let any = outdated.iter().any(|k| !p.unticked.contains(k));
            start = ui
                .add_enabled(any, egui::Button::new(i.tr("Update")))
                .clicked();
        });
    if start {
        p.message = None;
        let wanted: Vec<_> = outdated
            .into_iter()
            .filter(|k| !p.unticked.contains(k))
            .collect();
        match state.update_harness_parts(&wanted) {
            Ok(r) => p.result = r,
            Err(e) => p.message = Some(e),
        }
    }
    state.harness_updating = open.then_some(p);
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    r.register(
        ActionDef::new(
            "harness.replace",
            "Replace",
            "Put the part chosen in the part navigator in the place of the selected objects",
        )
        .scope(KeyScope::View3d),
        |s: &mut AppState, _| s.replace_harness_selection().map_err(ActionError::Failed),
    );
    r.register(
        ActionDef::new(
            "harness.update_parts",
            "Update parts from library",
            "Take the parts that are newer in the library into the project, with what uses them",
        )
        .scope(KeyScope::View3d),
        |s: &mut AppState, _| {
            s.required_harness_document().map_err(ActionError::Failed)?;
            s.harness_updating = Some(Updating::default());
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::harness_place_ui::{PartNavigator, Source, tests::library_connector};
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;

    #[test]
    fn a_connector_replaced_from_the_navigator_and_nothing_to_update() {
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
        library_connector(&mut s, "C-2");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0; 3]))
            .unwrap();
        assert!(s.replace_harness_selection().is_err());
        s.selection3d = vec![x1];
        s.harness_navigator = Some(PartNavigator {
            chosen: Some(("C-2".into(), String::new())),
            ..Default::default()
        });
        s.replace_harness_selection().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(x1).unwrap().text(hd::PART_KEY), "C-2");
        assert!(rp::outdated(doc, s.library_doc().unwrap()).is_empty());
        assert!(s.update_harness_parts(&[]).unwrap().is_empty());
    }
}
