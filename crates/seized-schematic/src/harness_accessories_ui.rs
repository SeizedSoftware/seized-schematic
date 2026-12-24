//! Ties, labels and accessories (T10.46; spec HWS-012, HWS-013, HWS-017, HWS-019,
//! HPRJ-083): the Accessories dialog after placing a library part with accessories,
//! mandatory ones ticked; ties and labels (the part chosen in the part navigator) on a
//! selected path at a length or offset from one of its points; Repeat cable tie by a count
//! or a spacing, the one typed last winning; the navigator's part attached to the
//! selection as a non-graphical or graphical accessory.

use eframe::egui;
use seized_core::command::apply_raw;
use seized_core::harness_accessories::{self as ac, Choice};
use seized_core::harness_doc as hd;
use seized_core::harness_library::ItemType;
use seized_core::harness_paths as hpa;
use seized_core::harness_ties::{self as ti, Repeat};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::state::AppState;
use crate::widgets::text_field;

/// The Accessories dialog (HWS-017): the part they serve and the choices, ticked or not.
#[derive(Debug, Clone)]
pub struct AccessoryDialog {
    pub host: ObjectId,
    pub choices: Vec<(Choice, bool)>,
    pub message: Option<String>,
}

/// Repeat cable tie's inputs (HPRJ-089): count and spacing as typed, and which came last.
#[derive(Debug, Clone, Default)]
pub struct RepeatDraft {
    pub count: String,
    pub spacing: String,
    pub count_last: bool,
}

impl RepeatDraft {
    /// The one typed last.
    pub fn repeat(&self) -> Result<Repeat, String> {
        let n = |t: &str| t.trim().replace(',', ".");
        if self.count_last {
            n(&self.count)
                .parse()
                .map(Repeat::Count)
                .map_err(|_| "Enter the number of ties".into())
        } else {
            n(&self.spacing)
                .parse()
                .map(Repeat::Spacing)
                .map_err(|_| "Enter the spacing in mm".into())
        }
    }
}

impl AppState {
    /// Cable tie or label (HWS-012, HWS-013): the navigator's part on `path` at `length`,
    /// or offset from control point `from` (`forward`, mm).
    pub fn place_harness_tie(
        &mut self,
        path: ObjectId,
        at: Result<f64, (ObjectId, bool, f64)>,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (n, v) = self.store_navigator_part()?;
        let doc = self.project_doc()?;
        let part = seized_core::part_reference::stored(doc, &n, &v)
            .ok_or("The part is not in the project")?;
        let (id, cs) = match at {
            Ok(length) => ti::place(doc, document, part, path, length)?,
            Err((cp, forward, distance)) => {
                ti::place_from_point(doc, document, part, cp, forward, distance)?
            }
        };
        self.harness_project_commit("Cable tie", cs)?;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// Repeat cable tie (HPRJ-083).
    pub fn repeat_harness_tie(&mut self, tie: ObjectId, r: Repeat) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let (cs, on_points) = ti::repeat(self.project_doc()?, document, tie, r)?;
        self.harness_project_commit("Repeat cable tie", cs)?;
        match on_points.first() {
            Some(k) => Err(format!(
                "Tie {k} sits on a control point: another number or spacing avoids it"
            )),
            None => Ok(()),
        }
    }

    /// Opens the Accessories dialog (HWS-017) for placement `host` when its library part
    /// has accessories.
    pub fn offer_harness_accessories(&mut self, host: ObjectId, number: &str, variant: &str) {
        let Ok(lib) = self.library_doc() else { return };
        let Some(part) = seized_core::parts::find(lib, number, variant) else {
            return;
        };
        let choices: Vec<(Choice, bool)> = ac::choices(lib, part.id)
            .into_iter()
            .map(|c| {
                let m = c.mandatory;
                (c, m)
            })
            .collect();
        if !choices.is_empty() {
            self.harness_accessory_dialog = Some(AccessoryDialog {
                host,
                choices,
                message: None,
            });
        }
    }

    /// The Accessories dialog's OK (HWS-017): the ticked accessories, stored from the
    /// library, on the host: graphical ones placed, the others non-graphical.
    pub fn accept_harness_accessories(
        &mut self,
        host: ObjectId,
        ticked: &[Choice],
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let wanted: Vec<(String, String)> = ticked
            .iter()
            .map(|c| (c.number.clone(), c.variant.clone()))
            .collect();
        let stored = seized_core::part_reference::store_parts(
            self.project_doc()?,
            self.library_doc()?,
            &wanted,
        )?;
        let mut work = self.project_doc()?.clone();
        let mut changes = stored.clone();
        apply_raw(&mut work, stored);
        for c in ticked {
            if c.graphical {
                let part = seized_core::part_reference::stored(&work, &c.number, &c.variant)
                    .ok_or("The accessory is not in the project")?
                    .clone();
                let (_, cs) = ac::attach_graphical(&work, document, host, &part)?;
                apply_raw(&mut work, cs.clone());
                changes.extend(cs);
            } else {
                let (_, ch) = ac::attach(
                    &work,
                    document,
                    (host, None),
                    &c.number,
                    &c.variant,
                    &c.amount,
                )?;
                apply_raw(&mut work, vec![ch.clone()]);
                changes.push(ch);
            }
        }
        self.harness_project_commit("Accessories", changes)
    }

    /// The navigator's part as an accessory of `host`, or of one of its pins (HWS-019): graphical (placed with a
    /// placed host) or not.
    pub fn attach_harness_accessory(
        &mut self,
        host: ObjectId,
        pin: Option<ObjectId>,
        graphical: bool,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (n, v) = self.store_navigator_part()?;
        let doc = self.project_doc()?;
        if graphical {
            let part = seized_core::part_reference::stored(doc, &n, &v)
                .ok_or("The part is not in the project")?;
            let (id, cs) = ac::attach_graphical(doc, document, host, part)?;
            self.harness_project_commit("Graphical accessory", cs)?;
            Ok(id)
        } else {
            let (id, c) = ac::attach(doc, document, (host, pin), &n, &v, "1")?;
            self.harness_project_commit("Accessory", vec![c])?;
            Ok(id)
        }
    }
}

/// The Accessories dialog (HWS-017).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.harness_accessory_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut ok = false;
    egui::Window::new(i.tr("Accessories"))
        .id(egui::Id::unique("harness_accessories_dialog"))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("harness_accessories_choices").show(ui, |ui| {
                ui.strong(i.tr("Part number"));
                ui.strong(i.tr("Number/units"));
                ui.strong(i.tr("Place graphically"));
                ui.end_row();
                for (c, on) in d.choices.iter_mut() {
                    ui.checkbox(on, &c.number);
                    ui.add(text_field(&mut c.amount, 70.0))
                        .accessible_name(i.tr("Number/units"));
                    // HLIB-075: the part's own choice is where this placement starts.
                    ui.checkbox(&mut c.graphical, "")
                        .accessible_name(i.tr("Place graphically"));
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Select all")).clicked() {
                    d.choices.iter_mut().for_each(|(_, on)| *on = true);
                }
                if ui.button(i.tr("Select none")).clicked() {
                    d.choices.iter_mut().for_each(|(_, on)| *on = false);
                }
                ok = ui.button(i.tr("OK")).clicked();
            });
            if let Some(m) = &d.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if ok {
        let ticked: Vec<Choice> = d
            .choices
            .iter()
            .filter(|(_, on)| *on)
            .map(|(c, _)| c.clone())
            .collect();
        match state.accept_harness_accessories(d.host, &ticked) {
            Ok(()) => return,
            Err(e) => d.message = Some(e),
        }
    }
    if open {
        state.harness_accessory_dialog = Some(d);
    }
}

/// The document panel's ties and accessories section (HWS-012, HWS-013, HWS-019,
/// HPRJ-083) for the selection.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(o) = state.selection3d.first().and_then(|id| doc.get(*id)) else {
        return;
    };
    let id = o.id;
    egui::CollapsingHeader::new(i.tr("Ties, labels and accessories"))
        .id_salt(("harness_ties", id))
        .show(ui, |ui| {
            // A path: a tie or label at a length along it, or from one of its points.
            if o.class == hd::PATH_CLASS {
                let salt = egui::Id::unique(("harness_tie_at", id));
                let mut length: f64 = ui.data_mut(|x| x.get_temp(salt)).unwrap_or(0.0);
                ui.horizontal(|ui| {
                    ui.label(i.tr("Cable tie or label at"));
                    ui.add(
                        egui::DragValue::new(&mut length)
                            .range(0.0..=1e6)
                            .suffix(" mm"),
                    );
                    if ui
                        .button(i.tr("Place"))
                        .on_hover_text(i.tr("The part chosen in the part navigator"))
                        .clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.place_harness_tie(id, Ok(length)).map(drop)
                        }));
                    }
                });
                ui.data_mut(|x| x.insert_temp(salt, length));
                // HWS-012, HWS-013: offset from the chosen control point, within its segment.
                let point = state
                    .chosen_harness_point()
                    .filter(|(p, _)| p.path == id && p.k > 0)
                    .and_then(|(p, _)| hpa::control_points(doc, id).get(p.k - 1).map(|c| c.id));
                if let Some(cp) = point {
                    let salt = salt.with("offset");
                    let mut offset: f64 = ui.data_mut(|x| x.get_temp(salt)).unwrap_or(10.0);
                    ui.horizontal(|ui| {
                        ui.label(i.tr("From the chosen point"))
                            .on_hover_text(i.tr("Below zero: towards the start of the path"));
                        ui.add(egui::DragValue::new(&mut offset).suffix(" mm"));
                        if ui.button(i.tr("Place at this distance")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.place_harness_tie(id, Err((cp, offset > 0.0, offset.abs())))
                                    .map(drop)
                            }));
                        }
                    });
                    ui.data_mut(|x| x.insert_temp(salt, offset));
                }
                let length_now = ti::length(doc, o);
                ui.label(format!("{} {length_now:.1} mm", i.tr("Path length")));
            }
            // A cable tie on a path: Repeat.
            if hd::item_type(o) == Some(ItemType::CableTie) && !o.text(ti::ON_PATH_KEY).is_empty() {
                let salt = egui::Id::unique(("harness_repeat", id));
                let mut r: RepeatDraft = ui.data_mut(|x| x.get_temp(salt)).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(i.tr("Number of ties"));
                    if ui.add(text_field(&mut r.count, 40.0)).changed() {
                        r.count_last = true;
                    }
                    ui.label(i.tr("Spacing"));
                    if ui.add(text_field(&mut r.spacing, 50.0)).changed() {
                        r.count_last = false;
                    }
                    if ui.button(i.tr("Repeat cable tie")).clicked() {
                        let rep = r.repeat();
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.repeat_harness_tie(id, rep?)
                        }));
                    }
                });
                ui.data_mut(|x| x.insert_temp(salt, r));
                if let Some(l) = o.get(ti::AT_LENGTH_KEY).and_then(Value::as_dec) {
                    ui.label(format!("{} {l:.1} mm", i.tr("Position on path")));
                }
            }
            // A label: its text there and what each of its variables stands for (HPRT-032).
            if hd::item_type(o) == Some(ItemType::Label) {
                egui::Grid::new(("harness_label", id)).show(ui, |ui| {
                    ui.label(i.tr("Label text"));
                    ui.strong(ti::label_text(doc, o));
                    ui.end_row();
                    for (name, value) in ti::label_values(doc, o) {
                        ui.label(i.tr(name));
                        ui.label(value);
                        ui.end_row();
                    }
                });
            }
            // Any object: the navigator's part as an accessory.
            ui.horizontal(|ui| {
                if ui.button(i.tr("Attach accessory")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.attach_harness_accessory(id, None, false).map(drop)
                    }));
                }
                if o.class == hd::PLACEMENT_CLASS
                    && ui.button(i.tr("Attach graphical accessory")).clicked()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.attach_harness_accessory(id, None, true).map(drop)
                    }));
                }
            });
            for a in ac::of_host(doc, state.open_harness_document_id().unwrap_or(id), id) {
                let name = if a.class == ac::CLASS {
                    a.text(ac::PART_KEY).to_string()
                } else {
                    a.text(hd::NAME_KEY).to_string()
                };
                ui.label(format!("- {name}"));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::harness_place_ui::{PartNavigator, Source, tests::library_connector};
    use seized_core::harness_navigator::At;
    use seized_core::harness_part as hp;
    use seized_core::harness_part_extras as px;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;

    #[test]
    fn accessories_offered_on_placing_and_ties_repeated_from_the_app() {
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
        let item = |s: &mut AppState, n: &str, t: ItemType, c: &str| {
            s.create_harness_item(
                t,
                &hp::NewItem {
                    number: n.into(),
                    category: c.into(),
                    ..Default::default()
                },
            )
            .unwrap()
        };
        item(&mut s, "M-1", ItemType::Part, "Manuals");
        item(&mut s, "M-2", ItemType::Part, "Manuals");
        item(&mut s, "TIE", ItemType::CableTie, "Ties");
        // C-1 has two manuals; M-2 is optional.
        let c1 = seized_core::parts::find(s.library_doc().unwrap(), "C-1", "")
            .unwrap()
            .id;
        for m in ["M-1", "M-2"] {
            let (link, c) = px::add_accessory(s.library_doc().unwrap(), c1, m, "", "1").unwrap();
            s.library_commit("acc", vec![c]).unwrap();
            if m == "M-2" {
                s.library_commit(
                    "optional",
                    vec![seized_core::command::Change::set(
                        link,
                        px::LINK_MANDATORY_KEY,
                        Value::Bool(false),
                    )],
                )
                .unwrap();
            }
        }
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0; 3]))
            .unwrap();
        // HWS-017 AC: the dialog opens with only the mandatory manual ticked.
        let d = s.harness_accessory_dialog.clone().unwrap();
        assert_eq!(d.host, x1);
        let ticked: Vec<(&str, bool)> = d
            .choices
            .iter()
            .map(|(c, on)| (c.number.as_str(), *on))
            .collect();
        assert_eq!(ticked, vec![("M-1", true), ("M-2", false)]);
        let chosen: Vec<Choice> = d
            .choices
            .iter()
            .filter(|(_, on)| *on)
            .map(|(c, _)| c.clone())
            .collect();
        s.accept_harness_accessories(x1, &chosen).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(ac::of_host(doc, ws, x1).len(), 1);
        // A tie from the navigator on a 300 mm bundle, repeated four times.
        s.start_harness_path(PathKind::Bundle).unwrap();
        for p in [[0.0, 100.0, 0.0], [150.0, 100.0, 0.0], [300.0, 100.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        let b = s.finish_harness_path(None).unwrap();
        s.harness_navigator = Some(PartNavigator {
            chosen: Some(("TIE".into(), String::new())),
            ..Default::default()
        });
        let tie = s.place_harness_tie(b, Ok(10.0)).unwrap();
        let r = RepeatDraft {
            count: "4".into(),
            spacing: "100".into(),
            count_last: true,
        };
        s.repeat_harness_tie(tie, r.repeat().unwrap()).unwrap();
        let doc = &s.session().unwrap().doc;
        let ties = doc
            .children(ws)
            .filter(|o| hd::item_type(o) == Some(ItemType::CableTie))
            .count();
        assert_eq!(ties, 4);
        // The spacing typed last would win instead.
        let r = RepeatDraft {
            count_last: false,
            ..r
        };
        assert_eq!(r.repeat().unwrap(), Repeat::Spacing(100.0));
    }
}
