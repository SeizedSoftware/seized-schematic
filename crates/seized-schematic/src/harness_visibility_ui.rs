//! Visibility and highlighting of harness 3D documents in the desktop (T10.37; spec
//! HPRJ-065, HPRJ-079): how each object is drawn (hidden, ghosted in interactive visibility,
//! highlighted in its colour, selected, or plain), isolation of the selection, interactive
//! visibility where a click shows a hidden object again, Show all, Hide all but selected,
//! permanent highlights with project colours and Show whole path, and the tooltip under the
//! mouse.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_visibility as vis;
use seized_core::object::{Object, ObjectId};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

pub const SELECTED_COLOR: [f32; 4] = [0.95, 0.55, 0.1, 1.0];
/// The default permanent and mouse-over highlight colour (HPRJ-079).
pub const HIGHLIGHT_COLOR: [f32; 4] = [0.2, 0.7, 0.95, 1.0];
/// How opaque a hidden object is in interactive visibility (HPRJ-065).
const GHOST_ALPHA: f32 = 0.25;

/// How an object is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    Hidden,
    /// Hidden, shown see-through while interactive visibility is on.
    Ghost,
    Normal,
    Highlighted([f32; 4]),
    Selected,
}

impl Look {
    /// The colour of an object of colour `base` drawn so; none when it is not drawn.
    pub fn color(self, base: [f32; 4]) -> Option<[f32; 4]> {
        match self {
            Look::Hidden => None,
            Look::Ghost => Some([base[0], base[1], base[2], GHOST_ALPHA]),
            Look::Normal => Some(base),
            Look::Highlighted(c) => Some(c),
            Look::Selected => Some(SELECTED_COLOR),
        }
    }

    /// Whether a click can pick an object drawn so.
    pub fn pickable(self) -> bool {
        self != Look::Hidden
    }
}

/// Everything that decides how the objects of the open document are drawn.
#[derive(Debug, Clone, Default)]
pub struct Looks {
    /// Isolation (HPRJ-065): only these are drawn.
    pub isolated: Option<Vec<ObjectId>>,
    /// Interactive visibility (HPRJ-065): hidden objects drawn see-through.
    pub interactive: bool,
    pub selected: Vec<ObjectId>,
    pub hovered: Option<ObjectId>,
    pub highlighted: Vec<(ObjectId, Option<[u8; 3]>)>,
}

impl Looks {
    pub fn of(&self, o: &Object) -> Look {
        if self.isolated.as_ref().is_some_and(|i| !i.contains(&o.id)) {
            return Look::Hidden;
        }
        if hd::hidden(o) {
            return if self.interactive {
                Look::Ghost
            } else {
                Look::Hidden
            };
        }
        if self.selected.contains(&o.id) {
            return Look::Selected;
        }
        if let Some((_, c)) = self.highlighted.iter().find(|(id, _)| *id == o.id) {
            return Look::Highlighted(c.map_or(HIGHLIGHT_COLOR, |c| {
                [
                    f32::from(c[0]) / 255.0,
                    f32::from(c[1]) / 255.0,
                    f32::from(c[2]) / 255.0,
                    1.0,
                ]
            }));
        }
        if self.hovered == Some(o.id) {
            return Look::Highlighted(HIGHLIGHT_COLOR);
        }
        Look::Normal
    }
}

/// The view states of the open document (HPRJ-065): not saved with it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewState {
    pub isolated: Option<Vec<ObjectId>>,
    pub interactive: bool,
    /// The project colour a new highlight takes; none: the default colour.
    pub color: Option<String>,
    pub new_color: (String, String),
}

impl AppState {
    /// How the objects of document `document` are drawn now.
    pub(crate) fn harness_looks(&self, document: ObjectId) -> Looks {
        let panel = self.harness_panel.as_ref();
        Looks {
            isolated: panel.and_then(|p| p.view.isolated.clone()),
            interactive: panel.is_some_and(|p| p.view.interactive),
            selected: self.selection3d.clone(),
            hovered: panel
                .and_then(|p| p.hovered)
                .filter(|_| self.settings.bool(vis::HOVER_SETTING)),
            highlighted: self
                .project_doc()
                .map(|doc| {
                    vis::highlighted(doc, document, self.settings.bool(vis::WHOLE_PATH_SETTING))
                })
                .unwrap_or_default(),
        }
    }

    /// Show all (HPRJ-065).
    pub fn show_all_harness(&mut self) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = vis::show_all(self.project_doc()?, document);
        self.harness_project_commit("Show all", cs)
    }

    /// Hide all but selected (HPRJ-065).
    pub fn hide_all_harness_but_selected(&mut self) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = vis::hide_all_but(self.project_doc()?, document, &self.selection3d);
        self.harness_project_commit("Hide all but selected", cs)
    }

    /// Isolation (HPRJ-065): on with the selection, or off again.
    pub fn toggle_harness_isolation(&mut self) -> Result<(), String> {
        let selected = self.selection3d.clone();
        let p = self
            .harness_panel
            .as_mut()
            .ok_or("Open a workspace or workdesk first")?;
        p.view.isolated = match p.view.isolated.take() {
            Some(_) => None,
            None if selected.is_empty() => return Err("Select what to isolate".into()),
            None => Some(selected),
        };
        Ok(())
    }

    /// A click on hidden object `id` in interactive visibility (HPRJ-065): shown for good.
    pub fn reveal_harness_object(&mut self, id: ObjectId) -> Result<(), String> {
        let c = seized_core::command::Change::set(
            id,
            hd::HIDDEN_KEY,
            seized_core::value::Value::Bool(false),
        );
        self.harness_project_commit("Show", vec![c])
    }

    /// Highlight permanently (HPRJ-079) the selection, in project colour `color` when given,
    /// or remove its highlight.
    pub fn highlight_harness_selection(
        &mut self,
        on: bool,
        color: Option<&str>,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cs = self
            .selection3d
            .iter()
            .filter_map(|id| doc.get(*id))
            .flat_map(|o| vis::set_highlight(o, on, color))
            .collect();
        self.harness_project_commit("Highlight", cs)
    }

    /// Remove all highlights (HPRJ-079).
    pub fn remove_harness_highlights(&mut self) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = vis::remove_all_highlights(self.project_doc()?, document);
        self.harness_project_commit("Remove all highlights", cs)
    }

    /// Defines project highlight colour `name` as `hex` (HPRJ-079).
    pub fn define_harness_highlight_color(&mut self, name: &str, hex: &str) -> Result<(), String> {
        let c = vis::define_color(self.project_doc()?, name, hex)?;
        self.harness_project_commit("Highlight colour", vec![c])
    }
}

/// The Visibility section of the document panel (HPRJ-065, HPRJ-079).
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    v: &mut ViewState,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Visibility and highlighting"))
        .id_salt("harness_visibility")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button(i.tr("Show all")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.show_all_harness()));
                }
                if ui.button(i.tr("Hide all but selected")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.hide_all_harness_but_selected()
                    }));
                }
                let isolating = v.isolated.is_some();
                if ui.selectable_label(isolating, i.tr("Isolation")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.toggle_harness_isolation()));
                }
                ui.checkbox(&mut v.interactive, i.tr("Interactive visibility"));
                // HPRJ-065: Esc ends interactive visibility.
                if v.interactive && ui.input(|k| k.key_pressed(egui::Key::Escape)) {
                    v.interactive = false;
                }
            });
            let colors = vis::colors(doc);
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("harness_highlight_color")
                    .selected_text(
                        v.color
                            .clone()
                            .unwrap_or_else(|| i.tr("Default").to_string()),
                    )
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(v.color.is_none(), i.tr("Default"))
                            .clicked()
                        {
                            v.color = None;
                        }
                        for (n, _) in &colors {
                            if ui
                                .selectable_label(v.color.as_deref() == Some(n), n)
                                .clicked()
                            {
                                v.color = Some(n.clone());
                            }
                        }
                    });
                if ui.button(i.tr("Highlight permanently")).clicked() {
                    let c = v.color.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.highlight_harness_selection(true, c.as_deref())
                    }));
                }
                if ui.button(i.tr("Remove highlight")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.highlight_harness_selection(false, None)
                    }));
                }
                if ui.button(i.tr("Remove all highlights")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.remove_harness_highlights()));
                }
            });
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut v.new_color.0)
                        .hint_text(i.tr("Colour name"))
                        .desired_width(80.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut v.new_color.1)
                        .hint_text("#rrggbb")
                        .desired_width(60.0),
                );
                if ui.button(i.tr("Define colour")).clicked() {
                    let (n, h) = v.new_color.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.define_harness_highlight_color(&n, &h)
                    }));
                }
            });
        });
}

/// The tooltip of the object under the mouse (HPRJ-079), when highlighting is on.
pub fn tooltip(state: &AppState) -> Option<String> {
    if !state.settings.bool(vis::HOVER_SETTING) {
        return None;
    }
    let id = state.harness_panel.as_ref()?.hovered?;
    let doc = state.project_doc().ok()?;
    Some(vis::tooltip(doc, doc.get(id)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_navigator::At;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;
    use seized_core::value::Value;

    #[test]
    fn interactive_visibility_isolation_and_whole_path_highlighting() {
        // T10.37 AC.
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
        let look = |s: &AppState, id: ObjectId| {
            let doc = s.project_doc().unwrap();
            s.harness_looks(ws).of(doc.get(id).unwrap())
        };
        // HPRJ-065: hide all but A; interactive visibility ghosts B; a click shows it for good.
        s.selection3d = vec![a];
        s.hide_all_harness_but_selected().unwrap();
        s.selection3d.clear();
        assert_eq!(look(&s, b), Look::Hidden);
        s.harness_panel.as_mut().unwrap().view.interactive = true;
        assert_eq!(look(&s, b), Look::Ghost);
        s.reveal_harness_object(b).unwrap();
        s.harness_panel.as_mut().unwrap().view.interactive = false;
        assert_eq!(look(&s, b), Look::Normal, "it stays visible after Esc");
        // Isolation shows only the selection, and ends again.
        s.selection3d = vec![a];
        s.toggle_harness_isolation().unwrap();
        assert_eq!(look(&s, b), Look::Hidden);
        s.toggle_harness_isolation().unwrap();
        assert_eq!(look(&s, b), Look::Normal);
        s.show_all_harness().unwrap();
        // HPRJ-079: a wire permanently highlighted with whole path on keeps its bundle lit.
        s.start_harness_path(PathKind::Bundle).unwrap();
        s.harness_path_point([0.0, 50.0, 0.0]).unwrap();
        s.harness_path_point([100.0, 50.0, 0.0]).unwrap();
        let bundle = s.finish_harness_path(None).unwrap();
        s.start_harness_path(PathKind::Wire).unwrap();
        let p1 = s.add_harness_aux_pin([0.0, 50.0, 0.0]).unwrap();
        s.harness_path_end(seized_core::harness_paths::End::Aux(p1))
            .unwrap();
        let p2 = s.add_harness_aux_pin([100.0, 50.0, 0.0]).unwrap();
        let wire = s
            .harness_path_end(seized_core::harness_paths::End::Aux(p2))
            .unwrap()
            .unwrap();
        // The wire runs in the bundle.
        let route = format!("{} 0", bundle.0);
        s.harness_project_commit(
            "route",
            vec![seized_core::command::Change::set(
                wire,
                seized_core::harness_routing::ROUTED_KEY,
                Value::Text(route),
            )],
        )
        .unwrap();
        s.define_harness_highlight_color("Check", "#ff0000")
            .unwrap();
        s.selection3d = vec![wire];
        s.highlight_harness_selection(true, Some("Check")).unwrap();
        s.selection3d.clear();
        assert_eq!(look(&s, bundle), Look::Normal, "whole path is off");
        s.settings
            .set(vis::WHOLE_PATH_SETTING, Value::Bool(true))
            .unwrap();
        assert_eq!(look(&s, bundle), Look::Highlighted([1.0, 0.0, 0.0, 1.0]));
        assert_eq!(look(&s, wire), Look::Highlighted([1.0, 0.0, 0.0, 1.0]));
        s.remove_harness_highlights().unwrap();
        assert_eq!(look(&s, bundle), Look::Normal);
        // The tooltip names the part and its pins.
        let doc = s.project_doc().unwrap();
        assert!(vis::tooltip(doc, doc.get(a).unwrap()).contains("2 pins"));
    }
}
