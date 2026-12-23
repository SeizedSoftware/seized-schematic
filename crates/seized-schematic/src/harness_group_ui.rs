//! Wire harnesses in the desktop (T10.11; spec HWS-032, HPRJ-092): Create, the Wire
//! harness drop-down of the General section with automatic propagation, Propagate, the
//! separator in the Advanced section, Delete (the Del key on a harness), and moving and
//! rotating a whole harness from its properties.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_groups as hg;
use seized_core::object::{Document, Object, ObjectId};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

impl AppState {
    fn wire_harness_commit(
        &mut self,
        what: &str,
        f: impl FnOnce(&Document, ObjectId) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let changes = f(&self.session().ok_or("No project is open")?.doc, document)?;
        self.harness_project_commit(what, changes)
    }

    /// Create (HWS-032): a harness named by the document's template.
    pub fn create_wire_harness(&mut self) -> Result<ObjectId, String> {
        let mut made = None;
        self.wire_harness_commit("Create wire harness", |doc, d| {
            let (id, c) = hg::create(doc, d, None)?;
            made = Some(id);
            Ok(vec![c])
        })?;
        let id = made.expect("created");
        self.selection3d = vec![id];
        Ok(id)
    }

    /// The Wire harness drop-down (HWS-032): object `id` joins `h` (none: leaves its
    /// harness), with everything connected when the document propagates automatically.
    pub fn assign_wire_harness(&mut self, id: ObjectId, h: Option<ObjectId>) -> Result<(), String> {
        self.wire_harness_commit("Wire harness", |doc, d| {
            Ok(hg::assign(doc, d, id, h, hg::auto_propagate(doc, d)))
        })
    }

    /// Propagate (HWS-032): the selected object's harness to everything connected to it.
    pub fn propagate_wire_harness(&mut self) -> Result<(), String> {
        let id = *self.selection3d.first().ok_or("Select an object")?;
        self.wire_harness_commit("Propagate wire harness", |doc, d| hg::propagate(doc, d, id))
    }

    /// Delete (HWS-032): harness `h` goes and every object forgets it.
    pub fn delete_wire_harness(&mut self, h: ObjectId) -> Result<(), String> {
        self.wire_harness_commit("Delete wire harness", |doc, d| Ok(hg::delete(doc, d, h)))?;
        self.selection3d.retain(|x| *x != h);
        Ok(())
    }

    /// Move (HWS-032): harness `h` by `delta`.
    pub fn move_wire_harness(&mut self, h: ObjectId, delta: [f64; 3]) -> Result<(), String> {
        self.wire_harness_commit("Move wire harness", |doc, d| {
            Ok(hg::move_by(doc, d, h, delta))
        })
    }

    /// Rotate (HWS-032): harness `h` about global axis `axis` by `degrees`.
    pub fn rotate_wire_harness(
        &mut self,
        h: ObjectId,
        axis: usize,
        degrees: f64,
    ) -> Result<(), String> {
        self.wire_harness_commit("Rotate wire harness", |doc, d| {
            Ok(hg::rotate(doc, d, h, axis, degrees))
        })
    }
}

/// The Wire harness row of the General section (HWS-032).
pub fn harness_row(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    o: &Object,
    asks: &mut Vec<Ask>,
) {
    let Some(document) = o.parent else { return };
    let list = hg::harnesses(doc, document);
    let current = hg::harness_of(doc, o);
    let shown = current
        .and_then(|h| doc.get(h))
        .map_or(String::new(), |h| h.text(hd::NAME_KEY).to_string());
    ui.label(i.tr("Wire harness"));
    let mut chosen = current;
    egui::ComboBox::from_id_salt(("harness_member", o.id))
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut chosen, None, i.tr("(none)"));
            for h in &list {
                ui.selectable_value(&mut chosen, Some(h.id), h.text(hd::NAME_KEY));
            }
        });
    if chosen != current {
        let id = o.id;
        asks.push(Box::new(move |s: &mut AppState| {
            s.assign_wire_harness(id, chosen)
        }));
    }
    ui.end_row();
}

/// The Advanced section of a placed part: the wire harness separator (HWS-032).
pub fn advanced_section(ui: &mut egui::Ui, i: &crate::i18n::I18n, o: &Object, asks: &mut Vec<Ask>) {
    if o.class != hd::PLACEMENT_CLASS {
        ui.weak(i.tr("Nothing here for this object yet."));
        return;
    }
    let mut on = hg::separator(o);
    if ui
        .checkbox(&mut on, i.tr("Wire harness separator"))
        .on_hover_text(i.tr("Stops wire harness propagation at this object"))
        .changed()
    {
        let id = o.id;
        let t = on.to_string();
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_harness_object_text(id, hg::SEPARATOR_KEY, &t)
        }));
    }
}

/// A harness's section (HWS-032): its member count, Move by a typed offset and Rotate about
/// a global axis through its bounding box.
pub fn harness_section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    o: &Object,
    asks: &mut Vec<Ask>,
) {
    let Some(document) = o.parent else { return };
    let h = o.id;
    ui.label(format!(
        "{}: {}",
        i.tr("Members"),
        hg::members(doc, document, h).len()
    ));
    let mem = ui.ctx().data_mut(|d| {
        d.get_temp::<[String; 5]>(egui::Id::unique(("harness_move", h)))
            .unwrap_or_else(|| ["0".into(), "0".into(), "0".into(), "2".into(), "90".into()])
    });
    let mut v = mem.clone();
    let num = |t: &str| t.trim().replace(',', ".").parse::<f64>().ok();
    ui.horizontal(|ui| {
        for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
            ui.label(*axis);
            ui.add(egui::TextEdit::singleline(&mut v[k]).desired_width(45.0));
        }
        if ui.button(i.tr("Move")).clicked() {
            let d = [0, 1, 2].map(|k| num(&v[k]).unwrap_or(0.0));
            asks.push(Box::new(move |s: &mut AppState| s.move_wire_harness(h, d)));
        }
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Axis"));
        egui::ComboBox::from_id_salt(("harness_axis", h))
            .selected_text(match v[3].as_str() {
                "0" => "X",
                "1" => "Y",
                _ => "Z",
            })
            .show_ui(ui, |ui| {
                for (k, n) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.selectable_value(&mut v[3], k.to_string(), *n);
                }
            });
        ui.add(egui::TextEdit::singleline(&mut v[4]).desired_width(45.0));
        ui.label("°");
        if ui.button(i.tr("Rotate")).clicked() {
            let axis = v[3].parse().unwrap_or(2);
            let deg = num(&v[4]).unwrap_or(0.0);
            asks.push(Box::new(move |s: &mut AppState| {
                s.rotate_wire_harness(h, axis, deg)
            }));
        }
    });
    if v != mem {
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique(("harness_move", h)), v));
    }
}

/// The Del key on a selected harness deletes it (HWS-032).
pub fn keys(state: &mut AppState, ctx: &egui::Context) {
    if ctx.egui_wants_keyboard_input() || !ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
        return;
    }
    let harness = state.selection3d.first().copied().filter(|id| {
        state
            .session()
            .and_then(|s| s.doc.get(*id))
            .is_some_and(|o| o.class == hg::HARNESS_CLASS)
    });
    if let Some(h) = harness
        && let Err(e) = state.delete_wire_harness(h)
        && let Some(p) = &mut state.harness_panel
    {
        p.message = Some(e);
    }
}

/// Registers the wire harness actions.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "harness.wire_harness_create",
            "Create wire harness",
            "Create a wire harness in the open 3D document",
        ),
        |s: &mut AppState, _| {
            s.create_wire_harness()
                .map(drop)
                .map_err(ActionError::Failed)
        },
    );
    r.register(
        ActionDef::new(
            "harness.wire_harness_propagate",
            "Propagate wire harness",
            "Give everything connected to the selected object its wire harness",
        ),
        |s: &mut AppState, _| s.propagate_wire_harness().map_err(ActionError::Failed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;

    #[test]
    fn harnesses_from_the_properties() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = tmp.path().join("h.json");
        let f = seized_core::harness_exchange::File {
            functions: vec![
                seized_core::harness_exchange::FileFunction {
                    dt: "-X1".into(),
                    points: vec!["1".into()],
                    ..Default::default()
                },
                seized_core::harness_exchange::FileFunction {
                    dt: "-X2".into(),
                    points: vec!["1".into()],
                    ..Default::default()
                },
            ],
            connections: vec![seized_core::harness_exchange::FileConnection {
                source: seized_core::harness_exchange::FileEnd {
                    dt: "-X1".into(),
                    point: "1".into(),
                },
                target: seized_core::harness_exchange::FileEnd {
                    dt: "-X2".into(),
                    point: "1".into(),
                },
                ..Default::default()
            }],
            ..Default::default()
        };
        std::fs::write(&file, f.write()).unwrap();
        s.new_harness_project_from_schematic(&tmp.path().join("w"), "Car", &file)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s.place_from_hub("-X1", At::Free([0.0; 3])).unwrap();
        s.place_from_hub("-X2", At::Free([100.0, 0.0, 0.0]))
            .unwrap();
        let h = s.create_wire_harness().unwrap();
        // T10.11 AC: assigning one connector takes the connected wire and connector along.
        s.assign_wire_harness(x1, Some(h)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hg::members(doc, ws, h).len(), 3);
        s.move_wire_harness(h, [0.0, 0.0, 5.0]).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(x1).unwrap())[2], 5.0);
        s.delete_wire_harness(h).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(hg::harnesses(doc, ws).is_empty());
        assert!(doc.children(ws).all(|o| o.text(hg::MEMBER_KEY).is_empty()));
    }
}
