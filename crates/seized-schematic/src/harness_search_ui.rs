//! Finding and viewing in harness 3D documents (T10.38 part 1; spec HPRJ-027, HPRJ-031,
//! HPRJ-067, HPRJ-081): the tree view filter, the global search with Add to selection and
//! Zoom to, Fit, the predefined views, and the switches for control points and auxiliary
//! objects.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_search::{self as hs, Field, Hit, Order};
use seized_core::object::{Document, ObjectId};
use seized_geom::view3d::{Viewpoint, v3};

use crate::harness_library_ui::Ask;
use crate::state::AppState;
use crate::widgets;

/// What the section holds between frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchDraft {
    /// The tree view filter (HPRJ-027).
    pub filter: String,
    pub search: Search,
    /// HPRJ-081: off shows only path ends; auxiliary objects off hides them.
    pub hide_control_points: bool,
    pub hide_auxiliary: bool,
    /// The coordinate systems, handles and mounting points of the parts are drawn.
    pub show_frames: bool,
}

/// The global search as it is typed, and what it found (HPRJ-031).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Search {
    category: Option<&'static str>,
    field: Option<Field>,
    value: String,
    /// The column the results are sorted by, and whether backwards.
    order: (Order, bool),
    results: Vec<Hit>,
}

/// Where is searched: the open 3D document or a drawing.
pub struct Place<'a> {
    pub doc: &'a Document,
    /// Every object there.
    pub all: &'a dyn Fn() -> Vec<Hit>,
    pub selected: &'a dyn Fn(&[ObjectId]) -> bool,
    /// Selects objects, or adds them to the selection.
    pub select: fn(&mut AppState, &[ObjectId], bool) -> Result<(), String>,
    pub zoom: fn(&mut AppState, &[ObjectId]) -> Result<(), String>,
    /// The menu of a found object.
    pub menu: &'a dyn Fn(&mut egui::Ui, &Hit, &mut Vec<Ask>),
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

impl AppState {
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
                ui.checkbox(&mut d.show_frames, i.tr("Coordinate systems of parts"))
                    .on_hover_text(i.tr(
                        "The coordinate systems, handles and mounting points of the library parts",
                    ));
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
            let Some(document) = state.open_harness_document_id() else {
                return;
            };
            let place = Place {
                doc,
                all: &|| hs::of_document(doc, document),
                selected: &|ids| ids.iter().any(|id| state.selection3d.contains(id)),
                select: |s, ids, add| {
                    s.select_harness_results(ids, add);
                    Ok(())
                },
                zoom: |s, ids| s.zoom_to_harness(ids),
                menu: &|ui, hit, asks| crate::harness_menu_ui::menu(state, ui, i, hit.object, asks),
            };
            search(ui, i, &mut d.search, &place, asks);
        });
}

/// The global search (HPRJ-031): a category and a field holding a value, and the table of what
/// was found.
pub fn search(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut Search,
    place: &Place<'_>,
    asks: &mut Vec<Ask>,
) {
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("harness_search_category")
            .selected_text(i.tr(d.category.unwrap_or("Any type")))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.category, None, i.tr("Any type"));
                let mut offered = Vec::new();
                for h in (place.all)() {
                    if !offered.contains(&h.category) {
                        offered.push(h.category);
                        ui.selectable_value(&mut d.category, Some(h.category), i.tr(h.category));
                    }
                }
            })
            .response
            .accessible_name(i.tr("Type"));
        let field = d.field.unwrap_or(Field::Name);
        egui::ComboBox::from_id_salt("harness_search_field")
            .selected_text(i.tr(field.label()))
            .show_ui(ui, |ui| {
                for f in Field::ALL {
                    if ui.selectable_label(f == field, i.tr(f.label())).clicked() {
                        d.field = Some(f);
                    }
                }
            })
            .response
            .accessible_name(i.tr("Property"));
        let typed = ui
            .add(widgets::text_field(&mut d.value, 100.0))
            .accessible_name(i.tr("Search for"));
        let enter = typed.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter));
        if ui.button(i.tr("Search")).clicked() || enter {
            d.results = hs::search(place.doc, (place.all)(), d.category, field, &d.value);
            hs::sort(&mut d.results, d.order.0, d.order.1);
        }
    });
    d.results.retain(|h| place.doc.get(h.object).is_some());
    if d.results.is_empty() {
        return;
    }
    let select = place.select;
    ui.horizontal(|ui| {
        for (label, add) in [("Select", false), ("Add to selection set", true)] {
            if ui.button(i.tr(label)).clicked() {
                let ids: Vec<ObjectId> = d.results.iter().flat_map(|h| h.ids.clone()).collect();
                asks.push(Box::new(move |s: &mut AppState| select(s, &ids, add)));
            }
        }
    });
    let mut order = d.order;
    egui::ScrollArea::vertical()
        .id_salt("harness_search_results")
        .max_height(240.0)
        .show(ui, |ui| {
            egui::Grid::new("harness_search_table")
                .striped(true)
                .show(ui, |ui| {
                    for (o, label) in [
                        (Order::Category, "Part category"),
                        (Order::Name, "Name"),
                        (Order::PartNumber, "Part number"),
                    ] {
                        let own = order.0 == o;
                        let mark = match (own, order.1) {
                            (true, false) => " ⏶",
                            (true, true) => " ⏷",
                            _ => "",
                        };
                        let head = format!("{}{mark}", i.tr(label));
                        if ui.selectable_label(own, head).clicked() {
                            order = (o, own && !order.1);
                        }
                    }
                    ui.end_row();
                    for h in &d.results {
                        result(ui, i, h, place, asks);
                    }
                });
        });
    if order != d.order {
        d.order = order;
        hs::sort(&mut d.results, order.0, order.1);
    }
}

/// One found object: a click selects it, a double click zooms to it too.
fn result(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    h: &Hit,
    place: &Place<'_>,
    asks: &mut Vec<Ask>,
) {
    let (select, zoom) = (place.select, place.zoom);
    let on = (place.selected)(&h.ids);
    for text in [i.tr(h.category), &h.name, &h.number] {
        let r = ui.selectable_label(on, text);
        if r.clicked() || r.secondary_clicked() && !on {
            let ids = h.ids.clone();
            let near = r.double_clicked();
            asks.push(Box::new(move |s: &mut AppState| {
                select(s, &ids, false)?;
                if near { zoom(s, &ids) } else { Ok(()) }
            }));
        }
        r.context_menu(|ui| (place.menu)(ui, h, asks));
    }
    ui.end_row();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_navigator::At;
    use seized_core::harness_project as hpj;
    use seized_core::harness_tree as ht;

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
        let tree = ht::tree(doc, ws);
        let filtered = ht::filter(doc, tree.clone(), &names(a));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].nodes[0].row, ht::Row::Object(a));
        assert_eq!(ht::filter(doc, tree, "").len(), 2);
        // Connector type and part number holding "te".
        let all = hs::of_document(doc, ws);
        let kind = Some("Connectable objects");
        let mut hits = hs::search(doc, all.clone(), kind, Field::PartNumber, "te");
        let found: Vec<ObjectId> = hits.iter().map(|h| h.object).collect();
        assert_eq!(found, vec![a]);
        // By a column, and backwards.
        hits = hs::search(doc, all.clone(), kind, Field::Name, "");
        hs::sort(&mut hits, Order::PartNumber, false);
        let numbers = |h: &[Hit]| h.iter().map(|h| h.number.clone()).collect::<Vec<_>>();
        assert_eq!(numbers(&hits), ["AMP-7", "TE-100"]);
        hs::sort(&mut hits, Order::PartNumber, true);
        assert_eq!(numbers(&hits), ["TE-100", "AMP-7"]);
        // The number a customer has for the part finds it too.
        let part = hd::stored_part(doc, doc.get(b).unwrap()).unwrap().id;
        let kind = seized_core::harness_part::NumberType::Internal;
        let (_, c) = seized_core::harness_part::new_external_number(part, kind, "ACME", "77-B");
        s.harness_project_commit_system("number", vec![c]).unwrap();
        let doc = s.project_doc().unwrap();
        let hits = hs::search(doc, all, None, Field::PartNumber, "77-b");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].object, b);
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
