//! The Interconnect devices dialog (T7.7; spec FLU-013, CON-033): free mode. Per side a
//! device and its connection points; the points chosen on both sides are connected
//! pairwise by unplaced connections, as cable connections when a cable DT is given.

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::connection::End;
use seized_core::identifier::DEVICE_BLOCKS;
use seized_core::interconnect;

use crate::state::AppState;

/// One side of the dialog: its device and the points chosen, in order of choice.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Side {
    pub device: String,
    pub chosen: Vec<End>,
}

/// The dialog's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Interconnect {
    pub source: Side,
    pub target: Side,
    /// The cable DT; empty: wire connections.
    pub cable: String,
    /// FLU-012: single-line-point mode, for this connection definition point.
    pub point: Option<seized_core::object::ObjectId>,
}

impl AppState {
    /// Opens Interconnect devices, the source pre-filled with the device of the function
    /// selected in a navigator or the editor, if any (FLU-013).
    pub fn open_interconnect(&mut self) {
        // FLU-013: from a definition point on a single-line connection, its mode.
        let point = self.element_selection.ids.iter().copied().find(|id| {
            self.session().is_some_and(|s| {
                s.doc
                    .get(*id)
                    .is_some_and(|o| o.class == seized_core::definition_point::CLASS)
                    && seized_core::multi_line::single_line_connection(&s.doc, *id).is_some()
            })
        });
        if let Some(point) = point {
            let doc = &self.session().expect("checked").doc;
            let k = seized_core::multi_line::single_line_connection(doc, point).expect("checked");
            let dt = |e: Option<End>| {
                e.and_then(|e| doc.get(e.function))
                    .map(|f| seized_core::device_tag::shown(doc, f, &self.completion()))
                    .unwrap_or_default()
            };
            let (source, target) = (dt(k.source()), dt(k.target()));
            self.interconnect = Some(Interconnect {
                source: Side {
                    device: source,
                    chosen: Vec::new(),
                },
                target: Side {
                    device: target,
                    chosen: Vec::new(),
                },
                cable: String::new(),
                point: Some(point),
            });
            return;
        }
        let device = self
            .element_selection
            .ids
            .iter()
            .next()
            .and_then(|id| self.session()?.doc.get(*id))
            .filter(|o| o.class == seized_core::function::CLASS)
            .map(|o| seized_core::function::Function(o).device_tag(&self.completion().syntax))
            .unwrap_or_default();
        self.interconnect = Some(Interconnect {
            source: Side {
                device,
                chosen: Vec::new(),
            },
            ..Default::default()
        });
    }

    /// Generate connections (FLU-013): the chosen points paired in order of choice.
    /// Returns how many connections were made.
    pub fn generate_interconnections(&mut self, d: &Interconnect) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        // FLU-012: the pairs go to the definition point; the update makes them connections.
        if let Some(point) = d.point {
            let (n, change) = seized_core::multi_line::add_pairs(
                doc,
                &c,
                point,
                &d.source.chosen,
                &d.target.chosen,
            )?;
            let page = doc
                .get(point)
                .and_then(|o| o.parent)
                .ok_or("The definition point lies on no page")?;
            let label = self.i18n.tr("Interconnect devices").to_string();
            self.commit_on_page(page, label, vec![change])?;
            return Ok(n);
        }
        let cable = if d.cable.trim().is_empty() {
            None
        } else {
            Some(
                c.syntax
                    .parse_tag(d.cable.trim(), &DEVICE_BLOCKS)
                    .map_err(|e| e.to_string())?
                    .blocks,
            )
        };
        let s = self.session().ok_or("no project is open")?;
        let g = interconnect::generate(
            doc,
            &c,
            &d.source.chosen,
            &d.target.chosen,
            cable.as_deref(),
            &s.connections,
        )?;
        let n = g.connections.len();
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr("Interconnect devices").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, g.changes)
            .map_err(|e| e.to_string())?;
        Ok(n)
    }

    /// InterconnectDevices: `Source` and `Target` full DTs, `SourcePoints` and
    /// `TargetPoints` designations separated by `;` (empty: all free points), `Cable`.
    fn interconnect_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let doc = &self
            .session()
            .ok_or_else(|| ActionError::Failed("no project is open".into()))?
            .doc;
        let comp = self.completion();
        let side = |device: &str, points: &str| -> Result<Side, ActionError> {
            let all = interconnect::device_points(doc, &comp, device);
            if all.is_empty() {
                return Err(ActionError::InvalidArgument(format!(
                    "{device} has no connection points"
                )));
            }
            let wanted: Vec<&str> = points
                .split(';')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect();
            let chosen = if wanted.is_empty() {
                all.iter().filter(|p| !p.connected).map(|p| p.end).collect()
            } else {
                wanted
                    .iter()
                    .map(|w| {
                        all.iter()
                            .find(|p| p.designation == *w)
                            .map(|p| p.end)
                            .ok_or_else(|| {
                                ActionError::InvalidArgument(format!("{device} has no point {w}"))
                            })
                    })
                    .collect::<Result<_, _>>()?
            };
            Ok(Side {
                device: device.into(),
                chosen,
            })
        };
        let d = Interconnect {
            source: side(
                c.get("Source").unwrap_or_default(),
                c.get("SourcePoints").unwrap_or_default(),
            )?,
            target: side(
                c.get("Target").unwrap_or_default(),
                c.get("TargetPoints").unwrap_or_default(),
            )?,
            cable: c.get("Cable").unwrap_or_default().to_string(),
            point: None,
        };
        let n = self
            .generate_interconnections(&d)
            .map_err(ActionError::Failed)?;
        c.set("Connections", n.to_string());
        Ok(())
    }
}

/// One side's table: its device field and points, a click adding a free point to the
/// chosen ones or taking it out.
fn side_ui(
    ui: &mut egui::Ui,
    state: &AppState,
    label: &str,
    id: &str,
    side: &mut Side,
    point: Option<seized_core::object::ObjectId>,
) {
    let i = &state.i18n;
    let doc = state.session().map(|s| &s.doc);
    let c = state.completion();
    ui.vertical(|ui| {
        ui.strong(i.tr(label));
        let points = match point {
            // FLU-013: the single-line connection fixes the devices.
            Some(p) => {
                ui.label(&side.device);
                doc.and_then(|d| seized_core::multi_line::offered(d, &c, p))
                    .map(|(l, r)| if id == "source" { l } else { r })
                    .unwrap_or_default()
            }
            None => {
                let devices = doc
                    .map(|d| interconnect::devices(d, &c))
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt(("interconnect_device", id))
                    .selected_text(side.device.clone())
                    .show_ui(ui, |ui| {
                        for d in &devices {
                            if ui
                                .selectable_value(&mut side.device, d.clone(), d)
                                .changed()
                            {
                                side.chosen.clear();
                            }
                        }
                    });
                doc.map(|d| interconnect::device_points(d, &c, &side.device))
                    .unwrap_or_default()
            }
        };
        egui::ScrollArea::vertical()
            .id_salt(("interconnect_points", id))
            .max_height(240.0)
            .show(ui, |ui| {
                egui::Grid::new(("interconnect_grid", id))
                    .striped(true)
                    .num_columns(3)
                    .show(ui, |ui| {
                        ui.strong(i.tr("Function"));
                        ui.strong(i.tr("Connection point"));
                        ui.strong("#");
                        ui.end_row();
                        for p in &points {
                            ui.label(&p.function);
                            let order = side.chosen.iter().position(|e| *e == p.end);
                            let r = ui.add_enabled(
                                !p.connected,
                                egui::Button::selectable(order.is_some(), &p.designation),
                            );
                            if r.clicked() {
                                match order {
                                    Some(k) => {
                                        side.chosen.remove(k);
                                    }
                                    None => side.chosen.push(p.end),
                                }
                            }
                            ui.label(order.map_or_else(String::new, |k| (k + 1).to_string()));
                            ui.end_row();
                        }
                    });
            });
        ui.label(
            i.tr("{0} selected")
                .replace("{0}", &side.chosen.len().to_string()),
        );
    });
}

/// The Interconnect devices window (FLU-013).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.interconnect.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut generate, mut close) = (false, false);
    egui::Window::new(i.tr("Interconnect devices"))
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                side_ui(ui, state, "Source", "source", &mut d.source, d.point);
                ui.separator();
                side_ui(ui, state, "Target", "target", &mut d.target, d.point);
            });
            // FLU-013: no cable is created from a single-line connection definition point.
            if d.point.is_none() {
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Cable DT"));
                    ui.text_edit_singleline(&mut d.cable)
                        .labelled_by(l.id)
                        .on_hover_text(
                            i.tr("Empty: wire connections; a new DT creates an unplaced cable"),
                        );
                });
            }
            ui.horizontal(|ui| {
                generate = ui
                    .add_enabled(
                        state.can_edit(),
                        egui::Button::new(i.tr("Generate connections")),
                    )
                    .clicked();
                close = ui.button(i.tr("Close")).clicked();
            });
        });
    if close {
        state.interconnect = None;
        return;
    }
    if generate {
        match state.generate_interconnections(&d) {
            Ok(n) => {
                state.status = i
                    .tr("{0} connections generated")
                    .replace("{0}", &n.to_string());
                d.source.chosen.clear();
                d.target.chosen.clear();
            }
            Err(e) => state.status = e,
        }
    }
    state.interconnect = Some(d);
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.interconnect_devices",
            "Interconnect devices",
            "Generate unplaced connections between the connection points of two devices",
        ),
        |s: &mut AppState, _| {
            s.open_interconnect();
            Ok(())
        },
    );
    r.enabled_when("data.interconnect_devices", |s| s.can_edit());
    const PARAMS: &[Param] = &[
        Param::required("Source", "The source device's full DT"),
        Param::required("Target", "The target device's full DT"),
        Param::optional(
            "SourcePoints",
            "Connection point designations, separated by semicolons; empty: every free point",
            "",
        ),
        Param::optional(
            "TargetPoints",
            "Connection point designations, separated by semicolons; empty: every free point",
            "",
        ),
        Param::optional("Cable", "The cable DT; empty: wire connections", ""),
    ];
    r.register(
        seized_core::action::ActionDef::new(
            "InterconnectDevices",
            "Interconnect devices",
            "Connect the connection points of two devices pairwise by unplaced connections",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.interconnect_action(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_core::symbol::VariantName;

    #[test]
    fn three_points_left_two_right_give_two_unplaced_connections() {
        // FLU-013 acceptance: 3 left, 2 right, generate: 2 connections, unplaced.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        // Two terminal strips of three terminals apart, unconnected.
        for (dt, x) in [("X1", 40.0), ("X2", 200.0)] {
            for k in 0..3 {
                let id = s
                    .place_symbol(
                        page,
                        seized_geom::Point::new(x + 20.0 * k as f64, 100.0 + 60.0 * k as f64),
                        "IEC_Symbol",
                        23,
                        VariantName::A,
                    )
                    .unwrap();
                s.project
                    .as_mut()
                    .unwrap()
                    .session
                    .commit(
                        "t",
                        vec![seized_core::command::Change::set(
                            id,
                            seized_core::identifier::Block::Device.key(),
                            seized_core::value::Value::Text(dt.into()),
                        )],
                    )
                    .unwrap();
            }
        }
        let before = seized_core::connection::connections(&s.session().unwrap().doc).count();
        let doc = &s.session().unwrap().doc;
        let left: Vec<_> = interconnect::device_points(doc, &s.completion(), "-X1");
        let right: Vec<_> = interconnect::device_points(doc, &s.completion(), "-X2");
        let d = Interconnect {
            source: Side {
                device: "-X1".into(),
                chosen: left.iter().take(3).map(|p| p.end).collect(),
            },
            target: Side {
                device: "-X2".into(),
                chosen: right.iter().take(2).map(|p| p.end).collect(),
            },
            cable: String::new(),
            point: None,
        };
        assert_eq!(s.generate_interconnections(&d).unwrap(), 2);
        let doc = &s.session().unwrap().doc;
        let unplaced = seized_core::connection::connections(doc)
            .filter(|k| seized_core::unplaced::is_unplaced(k.0))
            .count();
        assert_eq!(unplaced, 2);
        assert_eq!(
            seized_core::connection::connections(doc).count(),
            before + 2
        );
        // The script action: a cable W1 created, one connection.
        let mut c = ActionContext::from([
            ("Source", "-X1"),
            ("Target", "-X2"),
            ("SourcePoints", ""),
            ("TargetPoints", ""),
            ("Cable", "-W1"),
        ]);
        s.run_action(Some(Channel::Script), "InterconnectDevices", &mut c)
            .unwrap();
        assert!(c.get("Connections").is_some_and(|n| n != "0"));
        let doc = &s.session().unwrap().doc;
        assert_eq!(seized_core::cable::cables(doc, &s.completion()).len(), 1);
        s.open_interconnect();
        assert!(s.interconnect.is_some());
    }

    #[test]
    fn two_pin_pairs_at_a_single_line_point_give_two_multi_line_connections() {
        // FLU-012 acceptance: two pin pairs defined at a single-line connection definition
        // point list two "Multi-line (automatic)" connections; removing the pairs removes
        // them.
        use seized_core::command::Change;
        use seized_core::connection::Administration;
        use seized_core::identifier::Block;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicSingleLine, "", "", "")
            .unwrap();
        let lib = seized_core::symbol_starter::SINGLE_LINE_NAME;
        let put = |s: &mut AppState, number: u32, y: f64, dt: &str| {
            let id = s
                .place_symbol(
                    page,
                    seized_geom::Point::new(60.0, y),
                    lib,
                    number,
                    VariantName::A,
                )
                .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "t",
                    vec![Change::set(id, Block::Device.key(), Value::Text(dt.into()))],
                )
                .unwrap();
            id
        };
        let f1 = put(&mut s, 14, 200.0, "F1");
        let x1 = put(&mut s, 23, 120.0, "X1");
        // The definition point on the line between them.
        let doc = &s.session().unwrap().doc;
        let (point, ch) = seized_core::definition_point::place(
            doc,
            page,
            seized_geom::Point::new(60.0, 160.0),
            5.0,
            None,
            &[],
        )
        .unwrap()
        .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("dp", ch)
            .unwrap();
        // The devices' unplaced multi-line functions: two pins each.
        let root = s
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        for (f, dt) in [(f1, "F1"), (x1, "X1")] {
            let doc = &s.session().unwrap().doc;
            let key = seized_core::function::Function(doc.get(f).unwrap())
                .definition_key()
                .to_string();
            for _ in 0..2 {
                let doc = &s.session().unwrap().doc;
                let (_, mut ch) = seized_core::function::create(
                    doc,
                    root,
                    &key,
                    &[(Block::Device, dt.into())],
                    &s.completion(),
                )
                .unwrap();
                if let Some(Change::Insert(o)) = ch.first_mut() {
                    o.props
                        .insert_raw(seized_core::function::MAIN_KEY, 0, Value::Bool(false));
                }
                s.project
                    .as_mut()
                    .unwrap()
                    .session
                    .commit("pin", ch)
                    .unwrap();
            }
        }
        s.element_selection.page = Some(page);
        s.element_selection.ids = [point].into_iter().collect();
        s.open_interconnect();
        let d = s.interconnect.clone().unwrap();
        assert_eq!(d.point, Some(point), "the single-line-point mode");
        let doc = &s.session().unwrap().doc;
        let (left, right) = seized_core::multi_line::offered(doc, &s.completion(), point).unwrap();
        assert!(
            left.len() >= 2 && right.len() >= 2,
            "{} {}",
            left.len(),
            right.len()
        );
        let d = Interconnect {
            source: Side {
                chosen: vec![left[0].end, left[1].end],
                ..d.source
            },
            target: Side {
                chosen: vec![right[0].end, right[1].end],
                ..d.target
            },
            ..d
        };
        assert_eq!(s.generate_interconnections(&d).unwrap(), 2);
        let count = |s: &AppState| {
            seized_core::connection::connections(&s.session().unwrap().doc)
                .filter(|k| k.administration() == Administration::MultiLine)
                .count()
        };
        assert_eq!(count(&s), 2);
        // The same points again are refused.
        assert!(s.generate_interconnections(&d).is_err());
        // Without pairs, they go.
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("x", vec![seized_core::multi_line::set_pairs(point, &[])])
            .unwrap();
        assert_eq!(count(&s), 0);
    }
}
