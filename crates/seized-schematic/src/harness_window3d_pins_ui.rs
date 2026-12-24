//! Pins in a library part's 3D window (T14.25, ADR-0154, ADR-0160; spec HLIB-050): the
//! commands for single, grouped, ribbon grouped and connection pins, what the properties
//! panel shows of them, and the mapping of the contained parts' pins to a connection pin.

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_part_logic as lg;
use seized_core::harness_pins as pn;
use seized_core::harness_prefs::PinLook;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::parts;
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::harness_window3d_tools_ui::Tool;
use crate::harness_window3d_ui::Window3d;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::{kept, text_field};

/// The mapping being edited: the connection pin and the pins ticked.
#[derive(Debug, Clone, PartialEq)]
pub struct Mapping {
    pub pin: ObjectId,
    pub ticked: Vec<ObjectId>,
}

/// The connectable objects inserted into part `part`, each with its pins (a grouped pin and
/// its members included).
fn contained(doc: &Document, part: ObjectId) -> Vec<(String, Vec<&Object>)> {
    lg::contents(doc, part)
        .into_iter()
        .filter_map(|(_, ins)| parts::find(doc, &ins.number, &ins.variant))
        .filter(|p| {
            matches!(
                hl::item_type(p),
                Some(ItemType::Connector | ItemType::ConnectableObject | ItemType::Terminal)
            )
        })
        .fold(Vec::new(), |mut out: Vec<(String, Vec<&Object>)>, p| {
            // The same connector inserted twice has one set of pins in the library.
            let number = parts::Part(p).number().to_string();
            if !out.iter().any(|(n, _)| *n == number) {
                out.push((number, pn::pins(doc, p.id)));
            }
            out
        })
}

impl AppState {
    /// Adds a grouped pin, or a ribbon grouped one of a size, to the open window's part; its
    /// single pins become the group's.
    pub fn add_window3d_group(&mut self, ribbon: Option<([f64; 3], bool)>) -> Result<(), String> {
        let part = self.open_window3d_part().ok_or("Open a 3D window")?;
        let (id, cs) = pn::add_group(self.library_doc()?, part, ribbon)?;
        let cs = PinLook::of(&self.settings).dress(cs);
        self.window3d_commit("Grouped pin", cs)?;
        if let Some(w) = &mut self.harness_w3d {
            w.selection = vec![id];
        }
        Ok(())
    }

    /// Adds the connection pin and opens its mapping.
    pub fn add_window3d_connection_pin(&mut self) -> Result<(), String> {
        let part = self.open_window3d_part().ok_or("Open a 3D window")?;
        let doc = self.library_doc()?;
        let o = doc.get(part).ok_or("No such part")?;
        let (id, c) = pn::add_connection_pin(doc, o, &[])?;
        let cs = PinLook::of(&self.settings).dress(vec![c]);
        self.window3d_commit("Connection pin", cs)?;
        if let Some(w) = &mut self.harness_w3d {
            w.selection = vec![id];
            w.mapping = Some(Mapping {
                pin: id,
                ticked: Vec::new(),
            });
        }
        Ok(())
    }

    pub fn map_window3d_pins(&mut self, m: &Mapping) -> Result<(), String> {
        self.window3d_commit("Pin mapping", vec![pn::set_mapped(m.pin, &m.ticked)])
    }
}

/// The Pins commands.
pub fn commands(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    w: &mut Window3d,
    ask: &mut Option<Ask>,
) {
    let host = doc.get(w.part).and_then(hl::item_type);
    let t = &mut w.tools;
    ui.horizontal_wrapped(|ui| {
        if ui.small_button(i.tr("Pin")).clicked() {
            t.tool = Tool::Pin;
        }
        if ui.small_button(i.tr("Grouped pin")).clicked() {
            *ask = Some(Box::new(|s: &mut AppState| s.add_window3d_group(None)));
        }
        if ui.small_button(i.tr("Ribbon grouped pin")).clicked() {
            let ribbon = (t.ribbon, t.inline);
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.add_window3d_group(Some(ribbon))
            }));
        }
        if matches!(host, Some(ItemType::Assembly | ItemType::Device))
            && ui.small_button(i.tr("Connection pin")).clicked()
        {
            *ask = Some(Box::new(|s: &mut AppState| s.add_window3d_connection_pin()));
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Pin radius")).id;
        ui.add(egui::DragValue::new(&mut t.pin_radius).range(0.01..=1000.0))
            .labelled_by(l);
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Ribbon"));
        for (v, tip) in t.ribbon.iter_mut().zip(["Width", "Height", "Length"]) {
            ui.add(egui::DragValue::new(v).range(0.01..=1000.0))
                .accessible_name(i.tr(tip))
                .on_hover_text(i.tr(tip));
        }
        ui.checkbox(&mut t.inline, i.tr("Inline")).on_hover_text(
            i.tr("A ribbon cable passes through an inline pin and never ends on it"),
        );
    });
}

/// The general section of pin `o` (HLIB-050): its designation, radius or size, colour and
/// mapping; the wire settings are the part editor's.
pub fn properties(ui: &mut egui::Ui, i: &I18n, o: &Object, ask: &mut Option<Ask>) {
    let id = o.id;
    let kind = pn::kind(o);
    let mut set = |key: &'static str, v: Value| {
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.window3d_commit("Pin", vec![Change::set(id, key, v)])
        }));
    };
    let l = ui.label(i.tr("Pin designation")).id;
    let mut t = o.text(pn::DESIGNATION_KEY).to_string();
    if kept(ui, (id, "pin"), &mut t, |ui, t| {
        ui.add(text_field(t, 80.0)).labelled_by(l)
    }) {
        set(pn::DESIGNATION_KEY, Value::Text(t.trim().into()));
    }
    ui.end_row();
    let sizes: &[(&'static str, &str)] = match kind {
        pn::PinKind::Single => &[(pn::RADIUS_KEY, "Radius")],
        pn::PinKind::RibbonGrouped => &[
            (pn::WIDTH_KEY, "Width"),
            (pn::HEIGHT_KEY, "Height"),
            (pn::LENGTH_KEY, "Length"),
        ],
        pn::PinKind::Grouped | pn::PinKind::Connection => &[],
    };
    for (key, label) in sizes {
        let l = ui.label(i.tr(label)).id;
        let mut v = o.get(key).and_then(Value::as_dec).unwrap_or(0.0);
        let r = ui
            .add(
                egui::DragValue::new(&mut v)
                    .range(0.01..=1000.0)
                    .speed(0.05),
            )
            .labelled_by(l);
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            set(key, Value::Dec(v));
        }
        ui.end_row();
    }
    if kind == pn::PinKind::RibbonGrouped {
        let mut on = o.get(pn::INLINE_KEY).and_then(Value::as_bool) == Some(true);
        ui.label("");
        if ui.checkbox(&mut on, i.tr("Inline")).changed() {
            set(pn::INLINE_KEY, Value::Bool(on));
        }
        ui.end_row();
    }
    ui.label(i.tr("Color"));
    let mut color = o.text(pn::COLOR_KEY).to_string();
    if crate::harness_window3d_ui::color_field(ui, i, &mut color) {
        set(pn::COLOR_KEY, Value::Text(color));
    }
    ui.end_row();
    if kind == pn::PinKind::Connection {
        ui.label(i.tr("Mapped pins"));
        ui.horizontal(|ui| {
            let ticked = pn::mapped(o);
            ui.label(ticked.len().to_string());
            if ui.small_button(i.tr("Edit")).clicked() {
                *ask = Some(Box::new(move |s: &mut AppState| {
                    if let Some(w) = &mut s.harness_w3d {
                        w.mapping = Some(Mapping { pin: id, ticked });
                    }
                    Ok(())
                }));
            }
        });
        ui.end_row();
    }
}

/// The mapping dialog: single pins of the contained connectable objects, or a whole object.
pub fn mapping(
    ctx: &egui::Context,
    i: &I18n,
    doc: &Document,
    w: &mut Window3d,
    ask: &mut Option<Ask>,
) {
    let part = w.part;
    let Some(m) = &mut w.mapping else { return };
    let (mut open, mut ok) = (true, false);
    egui::Window::new(i.tr("Pin mapping"))
        .id(egui::Id::unique("harness_pin_mapping"))
        .open(&mut open)
        .default_width(280.0)
        .show(ctx, |ui| {
            let all = contained(doc, part);
            if all.is_empty() {
                ui.label(i.tr("This part contains no connectable objects"));
            }
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for (number, pins) in &all {
                        let mut whole =
                            !pins.is_empty() && pins.iter().all(|p| m.ticked.contains(&p.id));
                        if ui.checkbox(&mut whole, number.as_str()).changed() {
                            m.ticked.retain(|t| !pins.iter().any(|p| p.id == *t));
                            if whole {
                                m.ticked.extend(pins.iter().map(|p| p.id));
                            }
                        }
                        ui.indent(number, |ui| {
                            for p in pins {
                                let name = if pn::kind(p).is_container() {
                                    i.tr("Grouped pin").to_string()
                                } else {
                                    p.text(pn::DESIGNATION_KEY).to_string()
                                };
                                let mut on = m.ticked.contains(&p.id);
                                let label = format!("{number}: {name}");
                                if ui.checkbox(&mut on, label).changed() {
                                    m.ticked.retain(|t| *t != p.id);
                                    if on {
                                        m.ticked.push(p.id);
                                    }
                                }
                            }
                        });
                    }
                });
            ok = ui.button(i.tr("OK")).clicked();
        });
    if ok {
        let m = m.clone();
        *ask = Some(Box::new(move |s: &mut AppState| s.map_window3d_pins(&m)));
    }
    if ok || !open {
        w.mapping = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_part as hp;
    use seized_geom::primitives::Placement;

    #[test]
    fn a_connection_pin_maps_a_whole_connector_of_the_assembly() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let mut make = |t: ItemType, n: &str, c: &str| {
            let data = hp::NewItem {
                number: n.into(),
                category: c.into(),
                ..hp::NewItem::default()
            };
            s.create_harness_item(t, &data).unwrap()
        };
        let con = make(ItemType::Connector, "C-1", "Connectors");
        let asm = make(ItemType::Assembly, "A-1", "Assemblies");
        s.open_part_window3d(con).unwrap();
        for x in [0.0, 2.0] {
            s.harness_w3d.as_mut().unwrap().tools.tool = Tool::Pin;
            let p = seized_geom::view3d::v3(x, 0.0, 0.0);
            s.window3d_point(p).unwrap();
        }
        // HLIB-050 AC: a connector has no connection pin; a second grouped pin is refused.
        assert!(s.add_window3d_connection_pin().is_err());
        s.open_part_window3d(asm).unwrap();
        s.insert_window3d_item(
            lg::InsertKind::Connectable,
            "C-1",
            "",
            &Placement::default(),
        )
        .unwrap();
        s.add_window3d_connection_pin().unwrap();
        let mut m = s.harness_w3d.as_ref().unwrap().mapping.clone().unwrap();
        let doc = s.library_doc().unwrap();
        let all = contained(doc, asm);
        assert_eq!(all.len(), 1);
        m.ticked = all[0].1.iter().map(|p| p.id).collect();
        s.map_window3d_pins(&m).unwrap();
        let doc = s.library_doc().unwrap();
        assert_eq!(pn::mapped(doc.get(m.pin).unwrap()).len(), 2);
        s.open_part_window3d(con).unwrap();
        s.add_window3d_group(None).unwrap();
        assert!(s.add_window3d_group(Some(([1.0; 3], true))).is_err());
    }

    #[test]
    fn new_pins_follow_the_settings_and_the_highlighted_one_is_larger() {
        // HLIB-067, HDOC-064.
        use seized_core::harness_prefs as prefs;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let mut set = |k: &str, v: Value| s.settings.set(k, v).unwrap();
        set(prefs::PIN_PREFIX_SETTING, Value::Text("P".into()));
        set(prefs::PIN_COLOR_SETTING, Value::Text("#00ff00".into()));
        set(prefs::PIN_SIZE_SETTING, Value::Dec(3.0));
        set(prefs::UP_AXIS_SETTING, Value::Text("y".into()));
        set(prefs::PLANES_SETTING, Value::Bool(true));
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let con = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window3d(con).unwrap();
        s.harness_w3d.as_mut().unwrap().tools.tool = Tool::Pin;
        s.window3d_point(seized_geom::view3d::v3(0.0, 0.0, 0.0))
            .unwrap();
        let pin = s.harness_w3d.as_ref().unwrap().selection[0];
        let o = s.library_doc().unwrap().get(pin).unwrap();
        assert_eq!(o.text(pn::DESIGNATION_KEY), "P1");
        assert_eq!(o.text(pn::COLOR_KEY), "#00ff00");
        s.sync_view3d();
        assert!(s.view3d.camera.y_up);
        assert_eq!(s.view3d.planes, Some(100.0));
        let (lo, hi) = s.view3d.scene.meshes.last().unwrap().bounds().unwrap();
        assert!((hi.x - lo.x - 4.8).abs() < 1e-9, "selected: {lo:?} {hi:?}");
        s.harness_w3d.as_mut().unwrap().selection.clear();
        s.sync_view3d();
        let (lo, hi) = s.view3d.scene.meshes.last().unwrap().bounds().unwrap();
        assert!((hi.x - lo.x - 3.0).abs() < 1e-9, "at rest: {lo:?} {hi:?}");
    }
}
