//! Logic objects and inserted items in a library part's 3D window (T10.21, ADR-0160; spec
//! HLIB-052, HLIB-053, HLIB-054): the Handles and Leading part commands, control points on
//! a leading path, inserting library items into assemblies and devices, and the properties
//! of main handles, leading paths and clip points.

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_part_logic::{self as lg, InsertKind};
use seized_core::harness_window3d as w3;
use seized_core::object::ObjectId;
use seized_core::parts;
use seized_core::value::Value;
use seized_geom::design::Aux;
use seized_geom::leading;
use seized_geom::primitives::Placement;
use seized_geom::view3d::Vec3;

use crate::harness_chooser_ui::{Chooser, Purpose};
use crate::harness_library_ui::Ask;
use crate::harness_window3d_tools_ui::Tool;
use crate::harness_window3d_ui::Window3d;
use crate::state::AppState;
use crate::widgets::kept;

impl AppState {
    /// Inserts library item `number`/`variant` into the open window's part (HLIB-053), at
    /// `at` unless it is non-graphical.
    pub fn insert_window3d_item(
        &mut self,
        kind: InsertKind,
        number: &str,
        variant: &str,
        at: &Placement,
    ) -> Result<ObjectId, String> {
        let part = self
            .harness_w3d
            .as_ref()
            .map(|w| w.part)
            .ok_or("Open a 3D window")?;
        let doc = self.library_doc()?;
        let item = parts::find(doc, number, variant)
            .ok_or_else(|| format!("{number} is not in the library"))?
            .id;
        let (id, cs) = lg::insert(doc, part, kind, item, at)?;
        self.window3d_commit("Insert item", cs)?;
        if let Some(w) = &mut self.harness_w3d {
            w.selection = vec![id];
        }
        Ok(id)
    }

    /// Takes the item the component navigator chose (HLIB-053): the next click places it, a
    /// non-graphical one needs no place.
    pub fn start_window3d_insert(
        &mut self,
        kind: InsertKind,
        number: &str,
        variant: &str,
    ) -> Result<(), String> {
        if kind == InsertKind::NonGraphical {
            return self
                .insert_window3d_item(kind, number, variant, &Placement::default())
                .map(drop);
        }
        let w = self.harness_w3d.as_mut().ok_or("Open a 3D window")?;
        w.tools.insert = (number.into(), variant.into());
        w.tools.tool = Tool::Insert { kind };
        Ok(())
    }

    /// A control point on leading path `path` where the world point `p` is nearest it
    /// (HLIB-052).
    pub fn add_window3d_control_point(&mut self, path: ObjectId, p: Vec3) -> Result<(), String> {
        let doc = self.library_doc()?;
        let o = doc.get(path).ok_or("No such path")?;
        let Some(Aux::LeadingPath {
            mut points,
            diameter,
            min_radius,
            max_bundle,
            min_bundle,
        }) = w3::aux(o)
        else {
            return Err("Click on a leading path".into());
        };
        let local = w3::world(doc, o).inverse().apply(p);
        leading::insert_control_point(&mut points, local).ok_or("The path has no segments")?;
        let a = Aux::LeadingPath {
            points,
            diameter,
            min_radius,
            max_bundle,
            min_bundle,
        };
        let json = serde_json::to_string(&a).map_err(|e| e.to_string())?;
        self.window3d_commit(
            "Control point",
            vec![Change::set(path, w3::AUX_KEY, Value::Text(json))],
        )
    }
}

/// The Handles, Leading part and Insert commands.
pub fn commands(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut Window3d,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    crate::harness_window3d_pins_ui::commands(ui, i, doc, w, ask);
    let t = &mut w.tools;
    ui.horizontal_wrapped(|ui| {
        for (label, template) in [
            (
                "Main handle",
                Aux::MainHandle {
                    mounting: Vec::new(),
                },
            ),
            ("Handle", Aux::Handle),
            ("Mounting point", Aux::MountingPoint),
        ] {
            if ui.small_button(i.tr(label)).clicked() {
                t.tool = Tool::Aux {
                    template,
                    pts: Vec::new(),
                };
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui.small_button(i.tr("Leading path")).clicked() {
            t.tool = Tool::Path { pts: Vec::new() };
        }
        if ui.small_button(i.tr("Control point")).clicked() {
            t.tool = Tool::ControlPoint;
        }
        if ui.small_button(i.tr("Clip point")).clicked() {
            t.tool = Tool::Aux {
                template: Aux::ClipPoint {
                    radius: 0.0,
                    max_bundle: t.path[2],
                    min_bundle: t.path[3],
                },
                pts: Vec::new(),
            };
        }
    });
    ui.horizontal(|ui| {
        for (k, label) in ["Diameter", "Min. bending radius"].iter().enumerate() {
            let l = ui.label(i.tr(label)).id;
            ui.add(egui::DragValue::new(&mut t.path[k]).range(0.0..=10_000.0))
                .labelled_by(l);
        }
    });
    // HLIB-053: library items into assemblies and devices.
    let host = doc
        .get(w.part)
        .and_then(seized_core::harness_library::item_type);
    if matches!(
        host,
        Some(
            seized_core::harness_library::ItemType::Assembly
                | seized_core::harness_library::ItemType::Device
        )
    ) {
        ui.horizontal_wrapped(|ui| {
            for kind in InsertKind::ALL {
                if ui.small_button(i.tr(kind.label())).clicked() {
                    w.chooser = Some(Chooser::new(Purpose::Insert(w.part, kind)));
                }
            }
        });
    }
}

fn changed(r: &egui::Response) -> bool {
    r.drag_stopped() || (r.changed() && !r.dragged())
}

/// The properties of an inserted item (HLIB-053, HPRT-029): what it is, and for a
/// non-graphical wire or surface protection its length.
pub fn insert_properties(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &seized_core::object::Document,
    o: &seized_core::object::Object,
    ask: &mut Option<Ask>,
) {
    use seized_core::harness_part_logic as lg;
    let Some(ins) = lg::inserted(o) else { return };
    ui.label(i.tr("Part number"));
    ui.label(if ins.variant.is_empty() {
        ins.number.clone()
    } else {
        format!("{} / {}", ins.number, ins.variant)
    });
    ui.end_row();
    let uncountable = seized_core::parts::find(doc, &ins.number, &ins.variant)
        .and_then(seized_core::harness_library::item_type)
        .is_some_and(|t| t.is_uncountable());
    if ins.graphical || !uncountable {
        return;
    }
    let l = ui.label(i.tr("Length (mm)")).id;
    let mut v = ins.length.unwrap_or(0.0);
    if changed(
        &ui.add(egui::DragValue::new(&mut v).range(0.0..=1.0e7))
            .labelled_by(l),
    ) && v > 0.0
    {
        let id = o.id;
        *ask = Some(Box::new(move |s: &mut AppState| {
            let c = lg::set_length(s.library_doc()?, id, v)?;
            s.window3d_commit("Length", vec![c])
        }));
    }
    ui.end_row();
}

/// The properties of a main handle, leading path or clip point (HLIB-052, HLIB-054); other
/// auxiliary objects are `harness_window3d_ui`'s.
pub fn properties(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    id: ObjectId,
    a: &Aux,
    ask: &mut Option<Ask>,
) -> bool {
    let mut e = a.clone();
    let mut done = false;
    match &mut e {
        Aux::MainHandle { mounting } => {
            // HLIB-054: the named mounting points it attaches to, one per line.
            let l = ui.label(i.tr("Mounting points")).id;
            let mut text = mounting.join("\n");
            if kept(ui, (id, "mounting"), &mut text, |ui, t| {
                ui.add(crate::widgets::multiline(t).desired_rows(3))
                    .labelled_by(l)
            }) {
                *mounting = text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(String::from)
                    .collect();
                done = true;
            }
            ui.end_row();
        }
        Aux::LeadingPath {
            points,
            diameter,
            min_radius,
            max_bundle,
            min_bundle,
        } => {
            for (label, v) in [
                ("Diameter", diameter),
                ("Min. bending radius", min_radius),
                ("Max. bundle diameter", max_bundle),
                ("Min. bundle diameter", min_bundle),
            ] {
                let l = ui.label(i.tr(label)).id;
                done |= changed(
                    &ui.add(egui::DragValue::new(v).range(0.0..=10_000.0))
                        .labelled_by(l),
                );
                ui.end_row();
            }
            ui.label(i.tr("Length"));
            ui.label(format!("{:.1}", leading::length(points)));
            ui.end_row();
            let tight = leading::tight_bends(points, *min_radius).len();
            if tight > 0 {
                ui.label(i.tr("Tight bends"));
                ui.colored_label(ui.visuals().warn_fg_color, tight.to_string());
                ui.end_row();
            }
        }
        Aux::ClipPoint {
            radius,
            max_bundle,
            min_bundle,
        } => {
            for (label, v) in [
                ("Radius", radius),
                ("Max. bundle diameter", max_bundle),
                ("Min. bundle diameter", min_bundle),
            ] {
                let l = ui.label(i.tr(label)).id;
                done |= changed(
                    &ui.add(egui::DragValue::new(v).range(0.0..=10_000.0))
                        .labelled_by(l),
                );
                ui.end_row();
            }
        }
        _ => return false,
    }
    if done && e != *a {
        *ask = Some(Box::new(move |s: &mut AppState| {
            let json = serde_json::to_string(&e).map_err(|x| x.to_string())?;
            s.window3d_commit(
                "Logic object",
                vec![Change::set(id, w3::AUX_KEY, Value::Text(json))],
            )
        }));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library::{self as hl, ItemType};
    use seized_core::harness_part as hp;
    use seized_geom::view3d::v3;

    #[test]
    fn a_leading_path_with_a_control_point_and_an_item_in_a_device() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        {
            let l = s.harness_library.as_mut().unwrap();
            let mut cats = hl::categories(&l.db.session.doc);
            for (n, t) in [
                ("Leading", ItemType::LeadingPart),
                ("Devices", ItemType::Device),
                ("Labels", ItemType::Part),
            ] {
                cats = hl::add_category(&cats, &[], n, t).unwrap();
            }
            let c = Change::set(
                l.db.root,
                hl::CATEGORIES_KEY,
                Value::Text(hl::categories_text(&cats)),
            );
            l.db.session.commit("cats", vec![c]).unwrap();
        }
        let data = |n: &str, c: &str| hp::NewItem {
            number: n.into(),
            category: c.into(),
            ..hp::NewItem::default()
        };
        let lead = s
            .create_harness_item(ItemType::LeadingPart, &data("L-1", "Leading"))
            .unwrap();
        let dev = s
            .create_harness_item(ItemType::Device, &data("D-1", "Devices"))
            .unwrap();
        s.create_harness_item(ItemType::Part, &data("LBL", "Labels"))
            .unwrap();
        // A path drawn by points and Finish, then a control point clicked onto it.
        s.open_part_window3d(lead).unwrap();
        s.harness_w3d.as_mut().unwrap().tools.tool = Tool::Path { pts: Vec::new() };
        for p in [v3(0.0, 0.0, 0.0), v3(20.0, 0.0, 0.0)] {
            s.window3d_point(p).unwrap();
        }
        s.finish_window3d_path().unwrap();
        let path = s.harness_w3d.as_ref().unwrap().selection[0];
        s.harness_w3d.as_mut().unwrap().tools.tool = Tool::ControlPoint;
        let c = crate::viewport3d::Click {
            origin: v3(5.0, 0.0, 50.0),
            dir: v3(0.0, 0.0, -1.0),
            ctrl: false,
            alt: false,
            shift: false,
            screen: egui::Pos2::ZERO,
        };
        assert!(s.take_window3d_tool_click(&c));
        assert_eq!(s.harness_w3d.as_ref().unwrap().message, None);
        let doc = s.library_doc().unwrap();
        let Some(Aux::LeadingPath { points, .. }) = w3::aux(doc.get(path).unwrap()) else {
            panic!("a leading path")
        };
        assert_eq!(points.len(), 3);
        assert!((points[1].x - 5.0).abs() < 1e-9);
        // A non-graphical label in the device: in the tree, not drawn.
        s.open_part_window3d(dev).unwrap();
        let id = s
            .insert_window3d_item(InsertKind::NonGraphical, "LBL", "", &Placement::default())
            .unwrap();
        let doc = s.library_doc().unwrap();
        assert!(w3::objects(doc, dev).iter().any(|o| o.id == id));
        assert!(w3::meshes(doc, dev, [1.0; 4]).is_empty());
    }
}
