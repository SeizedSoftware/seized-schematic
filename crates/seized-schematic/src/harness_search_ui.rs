//! Finding and viewing in harness 3D documents (T10.38 part 1; spec HPRJ-027, HPRJ-031,
//! HPRJ-067, HPRJ-081): the tree view filter, the global search with Add to selection and
//! Zoom to, Fit, the predefined views, and the switches for control points and auxiliary
//! objects.

use eframe::egui;
use seized_core::harness_doc::{self as hd, Category};
use seized_core::harness_search::{self as hs, Field, Order};
use seized_core::object::ObjectId;
use seized_geom::view3d::{Viewpoint, v3};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// What the section holds between frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchDraft {
    /// The tree view filter (HPRJ-027).
    pub filter: String,
    pub category: Option<Category>,
    pub field: Option<Field>,
    pub value: String,
    pub order: Order,
    pub results: Vec<ObjectId>,
    /// HPRJ-081: off shows only path ends; auxiliary objects off hides them.
    pub hide_control_points: bool,
    pub hide_auxiliary: bool,
}

/// The points of a path marked in the view (HPRJ-081): its ends, and its control points
/// unless `ends_only`.
pub fn marked_points(
    pts: &[seized_geom::harness_path::ControlPoint],
    ends_only: bool,
) -> Vec<seized_geom::view3d::Vec3> {
    let last = pts.len().saturating_sub(1);
    pts.iter()
        .enumerate()
        .filter(|(k, _)| !ends_only || *k == 0 || *k == last)
        .map(|(_, p)| p.at)
        .collect()
}

/// The saved views of the open harness document (HPRJ-066): one row per tile with Add
/// current view, Use view, the name, the four toggles and Delete; F2 to F9 over the 3D view
/// use the first eight.
pub fn views_section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    asks: &mut Vec<Ask>,
) {
    use seized_core::saved_views3d as sv;
    use seized_core::value::Value;
    let Ok(doc) = state.project_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Views"))
        .id_salt(("harness_views", document))
        .show(ui, |ui| {
            for n in 1..=sv::TILES {
                let view = sv::on_tile(doc, document, n);
                ui.horizontal_wrapped(|ui| {
                    let key = if n <= sv::KEYED_TILES {
                        format!("F{}", n + 1)
                    } else {
                        n.to_string()
                    };
                    ui.label(key);
                    if ui.small_button(i.tr("Add current view")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| s.save_layout_view(n)));
                    }
                    let Some(v) = view else {
                        ui.label(i.tr("empty"));
                        return;
                    };
                    let mut name = v.text(sv::NAME_KEY).to_string();
                    if ui
                        .add(egui::TextEdit::singleline(&mut name).desired_width(80.0))
                        .lost_focus()
                        && name != v.text(sv::NAME_KEY)
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_layout_view(n, sv::NAME_KEY, Value::Text(name))
                        }));
                    }
                    if ui.small_button(i.tr("Use view")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| s.use_layout_view(n)));
                    }
                    for (key, label, on) in [
                        (sv::USE_ANGLE_KEY, "Set camera", sv::uses_angle(v)),
                        (
                            sv::USE_VISIBILITY_KEY,
                            "Set visibility",
                            sv::uses_visibility(v),
                        ),
                        (
                            sv::USE_CUTTING_KEY,
                            "Set cutting planes",
                            sv::uses_cutting(v),
                        ),
                        (
                            sv::USE_HIGHLIGHT_KEY,
                            "Highlighted permanently",
                            sv::uses_highlight(v),
                        ),
                    ] {
                        let mut x = on;
                        if ui.checkbox(&mut x, i.tr(label)).changed() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.set_layout_view(n, key, Value::Bool(x))
                            }));
                        }
                    }
                    if ui.small_button(i.tr("Delete view")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| s.delete_layout_view(n)));
                    }
                });
            }
        });
}

/// F2 to F9 over the 3D view (HPRJ-066): the tile to use, if one was pressed.
pub fn view_key(ctx: &egui::Context, over_view: bool) -> Option<i64> {
    if !over_view || ctx.egui_wants_keyboard_input() {
        return None;
    }
    use egui::Key::*;
    ctx.input(|k| {
        [F2, F3, F4, F5, F6, F7, F8, F9]
            .iter()
            .position(|key| k.key_pressed(*key))
            .map(|p| p as i64 + 1)
    })
}

/// The categories the search offers, in tree order.
const CATEGORIES: [Category; 10] = [
    Category::WireHarnesses,
    Category::ConnectableObjects,
    Category::SpecialComponents,
    Category::Wires,
    Category::Cables,
    Category::Bundles,
    Category::SurfaceProtections,
    Category::Parts,
    Category::Accessories,
    Category::Other,
];

impl AppState {
    /// The global search (HPRJ-031) in the open document.
    pub fn harness_search(
        &self,
        category: Option<Category>,
        field: Field,
        value: &str,
        order: Order,
    ) -> Result<Vec<ObjectId>, String> {
        let document = self.required_harness_document()?;
        let cats: Vec<Category> = category.into_iter().collect();
        Ok(hs::search(
            self.project_doc()?,
            document,
            &cats,
            field,
            value,
            order,
        ))
    }

    /// The search results selected (HPRJ-031): added to the selection, or replacing it.
    pub fn select_harness_results(&mut self, ids: &[ObjectId], add: bool) {
        if !add {
            self.selection3d.clear();
        }
        for id in ids {
            if !self.selection3d.contains(id) {
                self.selection3d.push(*id);
            }
        }
    }

    /// Zoom to (HPRJ-031, HPRJ-067): the camera takes in objects `ids`.
    pub fn zoom_to_harness(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = self.project_doc()?;
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for o in ids.iter().filter_map(|id| doc.get(*id)) {
            let (a, b) = if o.class == hd::PLACEMENT_CLASS {
                let (a, b) = self.harness_bounds(doc, o);
                ([a.x, a.y, a.z], [b.x, b.y, b.z])
            } else {
                let p = seized_core::harness_manipulate::origin(doc, o);
                (p, p)
            };
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        }
        if lo[0] > hi[0] {
            return Err("Nothing to zoom to".into());
        }
        self.view3d
            .zoom_to(v3(lo[0], lo[1], lo[2]), v3(hi[0], hi[1], hi[2]));
        Ok(())
    }
}

/// The Find and view section of the document panel.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut SearchDraft,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Find and view"))
        .id_salt("harness_find")
        .show(ui, |ui| {
            // HPRJ-067: Fit, Zoom to and the predefined views.
            ui.horizontal_wrapped(|ui| {
                if ui.button(i.tr("Fit")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.view3d.fit_all();
                        Ok(())
                    }));
                }
                if ui.button(i.tr("Zoom to selection")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        let sel = s.selection3d.clone();
                        s.zoom_to_harness(&sel)
                    }));
                }
                for p in [
                    Viewpoint::SouthWest,
                    Viewpoint::Top,
                    Viewpoint::Bottom,
                    Viewpoint::Right,
                    Viewpoint::Left,
                    Viewpoint::Front,
                    Viewpoint::Rear,
                ] {
                    if ui.small_button(i.tr(p.label())).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.view3d_go_to(p.view());
                            Ok(())
                        }));
                    }
                }
            });
            ui.horizontal(|ui| {
                let mut on = !d.hide_control_points;
                if ui.checkbox(&mut on, i.tr("Show control points")).changed() {
                    d.hide_control_points = !on;
                }
                let mut on = !d.hide_auxiliary;
                if ui
                    .checkbox(&mut on, i.tr("Show auxiliary objects"))
                    .changed()
                {
                    d.hide_auxiliary = !on;
                }
            });
            ui.separator();
            // HPRJ-027: the tree view filter.
            ui.horizontal(|ui| {
                ui.label(i.tr("Filter in Tree view"));
                ui.add(egui::TextEdit::singleline(&mut d.filter).desired_width(120.0));
                if ui.small_button("x").clicked() {
                    d.filter.clear();
                }
            });
            // HPRJ-031: type AND field holds value.
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("harness_search_category")
                    .selected_text(
                        d.category
                            .map(|c| i.tr(c.label()).to_string())
                            .unwrap_or_else(|| i.tr("Any type").to_string()),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.category, None, i.tr("Any type"));
                        for c in CATEGORIES {
                            ui.selectable_value(&mut d.category, Some(c), i.tr(c.label()));
                        }
                    });
                let field = d.field.unwrap_or(Field::Name);
                egui::ComboBox::from_id_salt("harness_search_field")
                    .selected_text(i.tr(field.label()))
                    .show_ui(ui, |ui| {
                        for f in Field::ALL {
                            if ui.selectable_label(f == field, i.tr(f.label())).clicked() {
                                d.field = Some(f);
                            }
                        }
                    });
                ui.add(egui::TextEdit::singleline(&mut d.value).desired_width(100.0));
                if ui.button(i.tr("Search")).clicked()
                    && let Ok(r) = state.harness_search(d.category, field, &d.value, d.order)
                {
                    d.results = r;
                }
            });
            if !d.results.is_empty() {
                ui.horizontal(|ui| {
                    for (o, label) in [
                        (Order::Category, "Part category"),
                        (Order::Name, "Name"),
                        (Order::PartNumber, "Part number"),
                    ] {
                        if ui.selectable_label(d.order == o, i.tr(label)).clicked() {
                            d.order = o;
                            if let Ok(r) = state.harness_search(
                                d.category,
                                d.field.unwrap_or(Field::Name),
                                &d.value,
                                o,
                            ) {
                                d.results = r;
                            }
                        }
                    }
                    let found = d.results.clone();
                    if ui.button(i.tr("Select")).clicked() {
                        let found = found.clone();
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.select_harness_results(&found, false);
                            Ok(())
                        }));
                    }
                    if ui.button(i.tr("Add to selection set")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.select_harness_results(&found, true);
                            Ok(())
                        }));
                    }
                });
                for id in d.results.clone() {
                    let Some(o) = doc.get(id) else { continue };
                    let r = ui.selectable_label(
                        state.selection3d.contains(&id),
                        format!("{}  {}", o.text(hd::NAME_KEY), o.text(hd::PART_KEY)),
                    );
                    // A double-click zooms to the object and selects it.
                    if r.double_clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.select_harness_results(&[id], false);
                            s.zoom_to_harness(&[id])
                        }));
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;

    #[test]
    fn the_tree_filter_the_search_and_zoom() {
        // HPRJ-027, HPRJ-031 AC.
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
        crate::harness_place_ui::tests::library_connector(&mut s, "TE-100");
        crate::harness_place_ui::tests::library_connector(&mut s, "AMP-7");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let a = s
            .place_harness_part(
                ws,
                crate::harness_place_ui::Source::Library,
                "TE-100",
                "",
                At::Free([0.0; 3]),
            )
            .unwrap();
        let b = s
            .place_harness_part(
                ws,
                crate::harness_place_ui::Source::Library,
                "AMP-7",
                "",
                At::Free([200.0, 0.0, 0.0]),
            )
            .unwrap();
        s.start_harness_path(seized_core::harness_paths::PathKind::Bundle)
            .unwrap();
        s.harness_path_point([0.0, 50.0, 0.0]).unwrap();
        s.harness_path_point([10.0, 50.0, 0.0]).unwrap();
        s.finish_harness_path(None).unwrap();
        let doc = s.project_doc().unwrap();
        // The filter keeps only categories with a matching name.
        let names = |id: ObjectId| doc.get(id).unwrap().text(hd::NAME_KEY).to_string();
        let filtered = hs::filter_tree(doc, hd::tree(doc, ws), &names(a));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].rows, vec![a]);
        assert_eq!(hs::filter_tree(doc, hd::tree(doc, ws), "").len(), 2);
        // Connector type and part number holding "te".
        let found = s
            .harness_search(
                Some(Category::ConnectableObjects),
                Field::PartNumber,
                "te",
                Order::Name,
            )
            .unwrap();
        assert_eq!(found, vec![a]);
        s.selection3d = vec![b];
        s.select_harness_results(&found, true);
        assert_eq!(s.selection3d, vec![b, a], "added to the selection set");
        s.select_harness_results(&found, false);
        assert_eq!(s.selection3d, vec![a]);
        s.zoom_to_harness(&found).unwrap();
        assert!(s.zoom_to_harness(&[]).is_err());
        // HPRJ-081: with control points off only the path ends are marked.
        s.start_harness_path(seized_core::harness_paths::PathKind::Bundle)
            .unwrap();
        for p in [
            [0.0, 90.0, 0.0],
            [5.0, 90.0, 0.0],
            [5.0, 95.0, 0.0],
            [9.0, 95.0, 0.0],
        ] {
            s.harness_path_point(p).unwrap();
        }
        let path = s.finish_harness_path(None).unwrap();
        let doc = s.project_doc().unwrap();
        let pts = seized_core::harness_paths::points(doc, doc.get(path).unwrap());
        assert_eq!(marked_points(&pts, false).len(), 4);
        assert_eq!(marked_points(&pts, true), vec![pts[0].at, pts[3].at]);
    }

    #[test]
    fn a_view_without_visibility_leaves_it_and_one_with_highlights_restores_them() {
        // HPRJ-066 AC.
        use seized_core::saved_views3d as sv;
        use seized_core::value::Value;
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
        let hidden = |s: &AppState| hd::hidden(s.project_doc().unwrap().get(a).unwrap());
        let lit = |s: &AppState| hd::highlighted(s.project_doc().unwrap().get(a).unwrap());
        // Saved with A shown and highlighted; its visibility toggle off.
        s.selection3d = vec![a];
        s.highlight_harness_selection(true, None).unwrap();
        s.save_layout_view(1).unwrap();
        s.set_layout_view(1, sv::USE_VISIBILITY_KEY, Value::Bool(false))
            .unwrap();
        // Later A is hidden and its highlight removed.
        s.toggle_harness_state(a, hd::HIDDEN_KEY).unwrap();
        s.remove_harness_highlights().unwrap();
        s.use_layout_view(1).unwrap();
        assert!(hidden(&s), "visibility unchanged");
        assert!(lit(&s), "the highlight is restored");
        // With visibility on, A is shown again.
        s.set_layout_view(1, sv::USE_VISIBILITY_KEY, Value::Bool(true))
            .unwrap();
        s.use_layout_view(1).unwrap();
        assert!(!hidden(&s));
        // A view's stored ids survive compression.
        let (cs, n) = sv::compress(s.project_doc().unwrap());
        assert!(cs.is_empty() && n == 0);
    }
}
